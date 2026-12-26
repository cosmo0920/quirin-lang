// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card **QV5**: Contract-loader validation and lowering for `quant variant { ... };`
//! blocks on `extern fn` declarations.
//!
//! This module validates a parsed `quant variant` block against its enclosing
//! declaration context and lowers it into a [`LoweredQuantVariant`] whose
//! structure maps 1:1 to `qcore_schemas::quant_variant_contract`:
//!
//! * [`LoweredQuantVariant`] -> `QuantVariantContract`
//! * [`LoweredVariantArm`] -> `QuantVariantArm`
//! * [`LoweredVariantFragment`] -> `VariantFragment`
//!
//! All checks are **fail-closed**: invalid return types, conflicting clauses,
//! unknown or mis-typed parameters, multi-subject arm sets, overlapping arms,
//! or non-exhaustive partitions over `i32` are rejected with a descriptive
//! error.

use qcore_schemas::contract::{
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use serde::{Deserialize, Serialize};

/// One parsed arm of a `quant variant { ... };` block, pairing a return-code
/// relation with its per-arm effect fragment.
///
/// Maps 1:1 from the frontend's parsed `quant_variant_block` arm AST.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantArmInput {
    pub relation: ReturnRelation,
    pub fragment: VariantFragmentInput,
}

/// The effect fragment declared on a single `quant variant` arm.
///
/// Maps 1:1 from the frontend's parsed fragment AST before parameter-name
/// resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariantFragmentInput {
    /// No custody or write effect on this return arm.
    None,
    /// Custody effect on the named mutable-pointer parameter.
    Custody(String),
    /// Out-pointer slot initialization with fresh custody on the named
    /// out-pointer-slot parameter.
    Out { param: String, nullable: bool },
    /// Plain-data initialization write through the named mutable-pointer
    /// parameter (no custody transfer).
    Written(String),
}

/// Minimal parameter signature metadata needed to validate `quant variant`
/// parameter references against an `extern fn` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamSig {
    pub name: String,
    pub is_mut_ptr: bool,
    pub is_out_ptr_slot: bool,
}

/// Enclosing `extern fn` declaration context for `quant variant` validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclContext {
    pub fn_name: String,
    pub return_is_signed_int: bool,
    pub params: Vec<ParamSig>,
    pub has_no_return: bool,
    pub has_existing_relational: bool,
}

/// Resolved per-arm effect fragment.
///
/// Maps 1:1 to `qcore_schemas::quant_variant_contract::VariantFragment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoweredVariantFragment {
    /// No custody or write effect on this return arm.
    None,
    /// Custody effect on the resolved subject parameter at `param_index`.
    Custody { param_index: usize },
    /// Out-pointer slot initialization with fresh custody at `param_index`.
    Out { param_index: usize, nullable: bool },
    /// Plain-data write initialization at `param_index`.
    Written { param_index: usize },
}

/// One validated and resolved arm of a `quant variant` block.
///
/// Maps 1:1 to `qcore_schemas::quant_variant_contract::QuantVariantArm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LoweredVariantArm {
    pub relation: ReturnRelation,
    pub fragment: LoweredVariantFragment,
}

/// Validated and lowered `quant variant` block ready for conversion into
/// `qcore_schemas::quant_variant_contract::QuantVariantContract`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LoweredQuantVariant {
    /// Index of the single subject parameter referenced across all non-`None`
    /// arms, or `None` if every arm has [`LoweredVariantFragment::None`].
    pub subject_param: Option<usize>,
    /// Pairwise-disjoint, exhaustive arms in declaration order.
    pub arms: Vec<LoweredVariantArm>,
    /// Base [`ResourceFunctionContract`] with [`ResourceParameterMode::Borrowed`]
    /// for every non-subject parameter (and [`ResourceParameterMode::Borrowed`]
    /// as the neutral placeholder for the subject parameter, whose per-arm
    /// disposition lives in [`Self::arms`]) and [`ResourceReturnMode::None`].
    pub base_contract: ResourceFunctionContract,
}

/// Validate and lower a parsed `quant variant { ... };` block on an `extern fn`
/// declaration into a [`LoweredQuantVariant`].
///
/// Fails closed with a descriptive error if:
/// * the declaration does not return a signed integer;
/// * the declaration is marked `no_return`;
/// * the declaration already carries relational `resource_on_return` clauses;
/// * `arms` is empty;
/// * any arm's return-code constant does not fit in `i32`;
/// * any arm names an unknown (or ambiguously duplicated) parameter;
/// * any arm's parameter fails its required pointer-kind check (`Custody` and
///   `Written` require `is_mut_ptr`; `Out` requires `is_out_ptr_slot`);
/// * non-`None` arms reference more than one subject parameter;
/// * any two arms overlap (checked via [`ReturnRelation::meets`]); or
/// * the arms do not form an exhaustive partition over `i32`.
pub fn lower_quant_variant_block(
    ctx: &DeclContext,
    arms: &[VariantArmInput],
) -> Result<LoweredQuantVariant, String> {
    if !ctx.return_is_signed_int {
        return Err(format!(
            "quant variant on `{}`: return type must be a signed integer",
            ctx.fn_name
        ));
    }
    if ctx.has_no_return {
        return Err(format!(
            "quant variant on `{}`: cannot be combined with `no_return`",
            ctx.fn_name
        ));
    }
    if ctx.has_existing_relational {
        return Err(format!(
            "quant variant on `{}`: cannot be combined with existing relational \
             `resource_on_return` clauses",
            ctx.fn_name
        ));
    }
    if arms.is_empty() {
        return Err(format!(
            "quant variant on `{}`: requires at least one arm",
            ctx.fn_name
        ));
    }

    let mut subject: Option<(usize, &str)> = None;
    let mut lowered_arms = Vec::with_capacity(arms.len());

    for (idx, arm) in arms.iter().enumerate() {
        if i32::try_from(arm.relation.constant).is_err() {
            return Err(format!(
                "quant variant on `{}`: arm #{idx} (`{} {}`) has constant outside `i32`",
                ctx.fn_name,
                format_op(arm.relation.op),
                arm.relation.constant
            ));
        }

        let (fragment, arm_param) = match &arm.fragment {
            VariantFragmentInput::None => (LoweredVariantFragment::None, None),
            VariantFragmentInput::Custody(name) => {
                let (param_index, sig) = resolve_param(ctx, name)?;
                if !sig.is_mut_ptr {
                    return Err(format!(
                        "quant variant on `{}`: custody parameter `{name}` must be a mutable pointer",
                        ctx.fn_name
                    ));
                }
                (
                    LoweredVariantFragment::Custody { param_index },
                    Some((param_index, name.as_str())),
                )
            }
            VariantFragmentInput::Out { param, nullable } => {
                let (param_index, sig) = resolve_param(ctx, param)?;
                if !sig.is_out_ptr_slot {
                    return Err(format!(
                        "quant variant on `{}`: out parameter `{param}` must be an out-pointer slot",
                        ctx.fn_name
                    ));
                }
                (
                    LoweredVariantFragment::Out {
                        param_index,
                        nullable: *nullable,
                    },
                    Some((param_index, param.as_str())),
                )
            }
            VariantFragmentInput::Written(name) => {
                let (param_index, sig) = resolve_param(ctx, name)?;
                if !sig.is_mut_ptr {
                    return Err(format!(
                        "quant variant on `{}`: written parameter `{name}` must be a mutable pointer",
                        ctx.fn_name
                    ));
                }
                (
                    LoweredVariantFragment::Written { param_index },
                    Some((param_index, name.as_str())),
                )
            }
        };

        if let Some((param_index, param_name)) = arm_param {
            match subject {
                None => subject = Some((param_index, param_name)),
                Some((existing_idx, existing_name)) if existing_idx != param_index => {
                    return Err(format!(
                        "quant variant on `{}`: conflicting subject parameters `{existing_name}` \
                         and `{param_name}`; all non-None arms must reference a single subject \
                         parameter",
                        ctx.fn_name
                    ));
                }
                Some(_) => {}
            }
        }

        lowered_arms.push(LoweredVariantArm {
            relation: arm.relation,
            fragment,
        });
    }

    if let Some((left_idx, right_idx)) = first_overlapping_pair(&lowered_arms) {
        let left = lowered_arms[left_idx].relation;
        let right = lowered_arms[right_idx].relation;
        return Err(format!(
            "quant variant on `{}`: arms #{left_idx} (`{} {}`) and #{right_idx} (`{} {}`) overlap",
            ctx.fn_name,
            format_op(left.op),
            left.constant,
            format_op(right.op),
            right.constant
        ));
    }

    if let Some(missing) = first_uncovered_sample(&lowered_arms) {
        return Err(format!(
            "quant variant on `{}`: arms are not exhaustive over `i32` (return value `{missing}` \
             is not covered by any arm)",
            ctx.fn_name
        ));
    }

    let base_contract = ResourceFunctionContract::new(
        std::iter::repeat_n(ResourceParameterMode::Borrowed, ctx.params.len()),
        ResourceReturnMode::None,
    );

    Ok(LoweredQuantVariant {
        subject_param: subject.map(|(idx, _)| idx),
        arms: lowered_arms,
        base_contract,
    })
}

fn format_op(op: RelationOp) -> &'static str {
    op.spelling()
}

fn resolve_param<'a>(ctx: &'a DeclContext, name: &str) -> Result<(usize, &'a ParamSig), String> {
    let mut matches = ctx
        .params
        .iter()
        .enumerate()
        .filter(|(_, p)| p.name == name);
    let first = matches.next().ok_or_else(|| {
        format!(
            "quant variant on `{}`: unknown parameter `{name}`",
            ctx.fn_name
        )
    })?;
    if matches.next().is_some() {
        return Err(format!(
            "quant variant on `{}`: ambiguous duplicate parameter `{name}`",
            ctx.fn_name
        ));
    }
    Ok(first)
}

/// Returns the first pair `(i, j)` with `i < j` whose relations share a value
/// according to [`ReturnRelation::meets`].
fn first_overlapping_pair(arms: &[LoweredVariantArm]) -> Option<(usize, usize)> {
    for (i, left) in arms.iter().enumerate() {
        for (j, right) in arms.iter().enumerate().skip(i + 1) {
            if left.relation.meets(right.relation) {
                return Some((i, j));
            }
        }
    }
    None
}

/// Checks whether the arms cover every integer using the breakpoint partition
/// `{k - 1, k, k + 1}` for each arm constant `k`, matching
/// `RelationalContract::total`.
fn first_uncovered_sample(arms: &[LoweredVariantArm]) -> Option<i128> {
    arms.iter()
        .flat_map(|arm| {
            let k = i128::from(arm.relation.constant);
            [k - 1, k, k + 1]
        })
        .find(|&value| !arms.iter().any(|arm| arm.relation.holds(value)))
}

/// Fragment kind configurable in a `quant variant` custody trait (§C04.23).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraitFragmentKind {
    None,
    Custody,
    OutNonnull,
    OutNullable,
    Written,
}

impl TraitFragmentKind {
    fn into_input(self, subject: &str) -> VariantFragmentInput {
        match self {
            Self::None => VariantFragmentInput::None,
            Self::Custody => VariantFragmentInput::Custody(subject.to_string()),
            Self::OutNonnull => VariantFragmentInput::Out {
                param: subject.to_string(),
                nullable: false,
            },
            Self::OutNullable => VariantFragmentInput::Out {
                param: subject.to_string(),
                nullable: true,
            },
            Self::Written => VariantFragmentInput::Written(subject.to_string()),
        }
    }
}

/// One item in a `quant variant` custody trait definition (§C04.23).
///
/// * `value: None` denotes a required item that every `impl` must supply.
/// * `value: Some(v)` denotes a default item; an `impl` may override it only
///   when `overwritable` is `true` and `sealed` is `false`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuantVariantTraitItem<T> {
    pub value: Option<T>,
    pub overwritable: bool,
    pub sealed: bool,
}

impl<T> QuantVariantTraitItem<T> {
    /// A required item with no default.
    #[must_use]
    pub const fn required() -> Self {
        Self {
            value: None,
            overwritable: false,
            sealed: false,
        }
    }

    /// A non-overwritable default item.
    #[must_use]
    pub const fn default_fixed(value: T) -> Self {
        Self {
            value: Some(value),
            overwritable: false,
            sealed: false,
        }
    }

    /// A default item marked `quant #overwritable;`.
    #[must_use]
    pub const fn default_overwritable(value: T) -> Self {
        Self {
            value: Some(value),
            overwritable: true,
            sealed: false,
        }
    }

    /// A default item explicitly marked `#sealed`.
    #[must_use]
    pub const fn default_sealed(value: T) -> Self {
        Self {
            value: Some(value),
            overwritable: false,
            sealed: true,
        }
    }
}

/// Custody trait definition (§C04.23) configuring a two-arm `quant variant`
/// contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuantVariantTraitDef {
    pub subject: QuantVariantTraitItem<String>,
    pub success_op: QuantVariantTraitItem<RelationOp>,
    pub success_code: QuantVariantTraitItem<i64>,
    pub success_fragment: QuantVariantTraitItem<TraitFragmentKind>,
    pub failure_fragment: QuantVariantTraitItem<TraitFragmentKind>,
}

/// Per-function `impl` overrides and `#sealed` flags for a
/// [`QuantVariantTraitDef`] (§C04.23).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuantVariantTraitImpl {
    pub subject: Option<String>,
    pub subject_sealed: bool,
    pub success_op: Option<RelationOp>,
    pub success_op_sealed: bool,
    pub success_code: Option<i64>,
    pub success_code_sealed: bool,
    pub success_fragment: Option<TraitFragmentKind>,
    pub success_fragment_sealed: bool,
    pub failure_fragment: Option<TraitFragmentKind>,
    pub failure_fragment_sealed: bool,
}

/// Elaborate a `quant variant` custody trait definition and per-function
/// `impl` (§C04.23) into two complementary [`VariantArmInput`]s (`success_op`
/// and `success_op.negated()`) ready for [`lower_quant_variant_block`].
///
/// Enforces §C04.23 fail-closed rules:
/// * missing required item -> error;
/// * override of a non-overwritable default -> error;
/// * `#sealed` on a required item supply -> error;
/// * override of a sealed item -> error.
pub fn elaborate_quant_variant_trait(
    def: &QuantVariantTraitDef,
    imp: &QuantVariantTraitImpl,
) -> Result<Vec<VariantArmInput>, String> {
    let subject = resolve_trait_item("subject", &def.subject, &imp.subject, imp.subject_sealed)?;
    let success_op = resolve_trait_item(
        "success_op",
        &def.success_op,
        &imp.success_op,
        imp.success_op_sealed,
    )?;
    let success_code = resolve_trait_item(
        "success_code",
        &def.success_code,
        &imp.success_code,
        imp.success_code_sealed,
    )?;
    let success_fragment = resolve_trait_item(
        "success_fragment",
        &def.success_fragment,
        &imp.success_fragment,
        imp.success_fragment_sealed,
    )?;
    let failure_fragment = resolve_trait_item(
        "failure_fragment",
        &def.failure_fragment,
        &imp.failure_fragment,
        imp.failure_fragment_sealed,
    )?;

    let success_rel = ReturnRelation::new(success_op, success_code);
    let failure_rel = ReturnRelation::new(success_op.negated(), success_code);

    Ok(vec![
        VariantArmInput {
            relation: success_rel,
            fragment: success_fragment.into_input(&subject),
        },
        VariantArmInput {
            relation: failure_rel,
            fragment: failure_fragment.into_input(&subject),
        },
    ])
}

fn resolve_trait_item<T: Clone>(
    item_name: &str,
    def_item: &QuantVariantTraitItem<T>,
    impl_value: &Option<T>,
    impl_sealed: bool,
) -> Result<T, String> {
    if def_item.value.is_none() && def_item.overwritable {
        return Err(format!(
            "quant variant trait: required item `{item_name}` cannot be marked `overwritable`"
        ));
    }
    if def_item.value.is_none() && def_item.sealed {
        return Err(format!(
            "quant variant trait: required item `{item_name}` cannot be marked `#sealed`"
        ));
    }
    if def_item.overwritable && def_item.sealed {
        return Err(format!(
            "quant variant trait: item `{item_name}` cannot be both `overwritable` and `#sealed`"
        ));
    }

    match &def_item.value {
        None => {
            if impl_sealed {
                return Err(format!(
                    "quant variant trait: `#sealed` is not permitted on required item supply \
                     `{item_name}`"
                ));
            }
            impl_value
                .clone()
                .ok_or_else(|| format!("quant variant trait: missing required item `{item_name}`"))
        }
        Some(default_val) => match impl_value {
            None => {
                if impl_sealed {
                    return Err(format!(
                        "quant variant trait: `#sealed` on item `{item_name}` requires an \
                         override value"
                    ));
                }
                Ok(default_val.clone())
            }
            Some(override_val) => {
                if def_item.sealed {
                    return Err(format!(
                        "quant variant trait: cannot override sealed item `{item_name}`"
                    ));
                }
                if !def_item.overwritable {
                    return Err(format!(
                        "quant variant trait: cannot override non-overwritable default item \
                         `{item_name}`"
                    ));
                }
                Ok(override_val.clone())
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(op: RelationOp, constant: i64) -> ReturnRelation {
        ReturnRelation::new(op, constant)
    }

    fn param(name: &str, is_mut_ptr: bool, is_out_ptr_slot: bool) -> ParamSig {
        ParamSig {
            name: name.to_string(),
            is_mut_ptr,
            is_out_ptr_slot,
        }
    }

    fn base_ctx(fn_name: &str, params: Vec<ParamSig>) -> DeclContext {
        DeclContext {
            fn_name: fn_name.to_string(),
            return_is_signed_int: true,
            params,
            has_no_return: false,
            has_existing_relational: false,
        }
    }

    #[test]
    fn lowers_valid_two_arm_custody_block() {
        let ctx = base_ctx(
            "queue_push",
            vec![param("q", true, false), param("item", true, false)],
        );
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("item".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let lowered = lower_quant_variant_block(&ctx, &arms).expect("valid 2-arm block");
        assert_eq!(lowered.subject_param, Some(1));
        assert_eq!(
            lowered.arms,
            vec![
                LoweredVariantArm {
                    relation: rel(RelationOp::Eq, 0),
                    fragment: LoweredVariantFragment::Custody { param_index: 1 },
                },
                LoweredVariantArm {
                    relation: rel(RelationOp::Ne, 0),
                    fragment: LoweredVariantFragment::None,
                },
            ]
        );
        assert_eq!(
            lowered.base_contract,
            ResourceFunctionContract::new(
                [
                    ResourceParameterMode::Borrowed,
                    ResourceParameterMode::Borrowed,
                ],
                ResourceReturnMode::None
            )
        );
    }

    #[test]
    fn lowers_valid_three_arm_partition() {
        let ctx = base_ctx(
            "parse_step",
            vec![
                param("ctx", false, false),
                param("buf", true, false),
                param("len", false, false),
            ],
        );
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Lt, 0),
                fragment: VariantFragmentInput::None,
            },
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("buf".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Gt, 0),
                fragment: VariantFragmentInput::Custody("buf".to_string()),
            },
        ];

        let lowered = lower_quant_variant_block(&ctx, &arms).expect("valid 3-arm partition");
        assert_eq!(lowered.subject_param, Some(1));
        assert_eq!(lowered.arms.len(), 3);
        assert_eq!(
            lowered.base_contract.parameters,
            vec![
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ]
        );
        assert_eq!(lowered.base_contract.result, ResourceReturnMode::None);
    }

    #[test]
    fn lowers_valid_out_slot_block() {
        let ctx = base_ctx(
            "getaddrinfo",
            vec![param("node", false, false), param("res", true, true)],
        );
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Out {
                    param: "res".to_string(),
                    nullable: false,
                },
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let lowered = lower_quant_variant_block(&ctx, &arms).expect("valid out-slot block");
        assert_eq!(lowered.subject_param, Some(1));
        assert_eq!(
            lowered.arms[0].fragment,
            LoweredVariantFragment::Out {
                param_index: 1,
                nullable: false,
            }
        );
        assert_eq!(lowered.arms[1].fragment, LoweredVariantFragment::None);
        assert_eq!(lowered.base_contract.result, ResourceReturnMode::None);
    }

    #[test]
    fn lowers_valid_written_slot_block() {
        let ctx = base_ctx(
            "clock_gettime",
            vec![param("clk_id", false, false), param("tp", true, false)],
        );
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Written("tp".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let lowered = lower_quant_variant_block(&ctx, &arms).expect("valid written block");
        assert_eq!(lowered.subject_param, Some(1));
        assert_eq!(
            lowered.arms[0].fragment,
            LoweredVariantFragment::Written { param_index: 1 }
        );
        assert_eq!(lowered.arms[1].fragment, LoweredVariantFragment::None);
        assert_eq!(
            lowered.base_contract.parameters,
            vec![
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ]
        );
    }

    #[test]
    fn rejects_non_signed_int_return() {
        let mut ctx = base_ctx("unsigned_fn", vec![param("p", true, false)]);
        ctx.return_is_signed_int = false;
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("p".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("signed integer"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_has_no_return() {
        let mut ctx = base_ctx("abort_like", vec![param("p", true, false)]);
        ctx.has_no_return = true;
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::None,
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("no_return"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_existing_relational_clauses() {
        let mut ctx = base_ctx("dual_rel", vec![param("p", true, false)]);
        ctx.has_existing_relational = true;
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("p".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(
            err.contains("existing relational"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_empty_arms() {
        let ctx = base_ctx("empty_arms", vec![param("p", true, false)]);
        let err = lower_quant_variant_block(&ctx, &[]).unwrap_err();
        assert!(err.contains("at least one arm"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_unknown_parameter() {
        let ctx = base_ctx("unknown_p", vec![param("p", true, false)]);
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("missing".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("unknown parameter"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_non_pointer_parameter_for_custody_out_and_written() {
        let ctx = base_ctx(
            "bad_ptrs",
            vec![
                param("scalar", false, false),
                param("mut_only", true, false),
            ],
        );

        let custody_arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("scalar".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];
        let err = lower_quant_variant_block(&ctx, &custody_arms).unwrap_err();
        assert!(err.contains("mutable pointer"), "unexpected error: {err}");

        let out_arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Out {
                    param: "mut_only".to_string(),
                    nullable: true,
                },
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];
        let err = lower_quant_variant_block(&ctx, &out_arms).unwrap_err();
        assert!(err.contains("out-pointer slot"), "unexpected error: {err}");

        let written_arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Written("scalar".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::None,
            },
        ];
        let err = lower_quant_variant_block(&ctx, &written_arms).unwrap_err();
        assert!(err.contains("mutable pointer"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_conflicting_subject_parameters() {
        let ctx = base_ctx(
            "two_subjects",
            vec![param("a", true, false), param("b", true, false)],
        );
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, 0),
                fragment: VariantFragmentInput::Custody("a".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, 0),
                fragment: VariantFragmentInput::Written("b".to_string()),
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(
            err.contains("conflicting subject parameters"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_overlapping_arms() {
        let ctx = base_ctx("overlap_fn", vec![param("p", true, false)]);
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Le, 0),
                fragment: VariantFragmentInput::Custody("p".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ge, 0),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("overlap"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_non_exhaustive_arms() {
        let ctx = base_ctx("gap_fn", vec![param("p", true, false)]);
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Lt, 0),
                fragment: VariantFragmentInput::None,
            },
            VariantArmInput {
                relation: rel(RelationOp::Gt, 0),
                fragment: VariantFragmentInput::Custody("p".to_string()),
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("not exhaustive"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_constant_outside_i32() {
        let ctx = base_ctx("wide_const", vec![param("p", true, false)]);
        let arms = vec![
            VariantArmInput {
                relation: rel(RelationOp::Eq, i64::from(i32::MAX) + 1),
                fragment: VariantFragmentInput::Custody("p".to_string()),
            },
            VariantArmInput {
                relation: rel(RelationOp::Ne, i64::from(i32::MAX) + 1),
                fragment: VariantFragmentInput::None,
            },
        ];

        let err = lower_quant_variant_block(&ctx, &arms).unwrap_err();
        assert!(err.contains("outside `i32`"), "unexpected error: {err}");
    }

    fn sample_trait_def() -> QuantVariantTraitDef {
        QuantVariantTraitDef {
            subject: QuantVariantTraitItem::required(),
            success_op: QuantVariantTraitItem::default_overwritable(RelationOp::Eq),
            success_code: QuantVariantTraitItem::default_overwritable(0),
            success_fragment: QuantVariantTraitItem::default_sealed(TraitFragmentKind::OutNonnull),
            failure_fragment: QuantVariantTraitItem::default_fixed(TraitFragmentKind::None),
        }
    }

    #[test]
    fn trait_elaboration_uses_defaults_and_lowers() {
        let def = sample_trait_def();
        let imp = QuantVariantTraitImpl {
            subject: Some("res".to_string()),
            ..QuantVariantTraitImpl::default()
        };

        let arms = elaborate_quant_variant_trait(&def, &imp).expect("valid default elaboration");
        assert_eq!(
            arms,
            vec![
                VariantArmInput {
                    relation: rel(RelationOp::Eq, 0),
                    fragment: VariantFragmentInput::Out {
                        param: "res".to_string(),
                        nullable: false,
                    },
                },
                VariantArmInput {
                    relation: rel(RelationOp::Ne, 0),
                    fragment: VariantFragmentInput::None,
                },
            ]
        );

        let ctx = base_ctx("posix_open_out", vec![param("res", true, true)]);
        let lowered = lower_quant_variant_block(&ctx, &arms).expect("lowered from trait");
        assert_eq!(lowered.subject_param, Some(0));
        assert_eq!(
            lowered.arms[0].fragment,
            LoweredVariantFragment::Out {
                param_index: 0,
                nullable: false,
            }
        );
    }

    #[test]
    fn trait_elaboration_accepts_valid_override() {
        let def = sample_trait_def();
        let imp = QuantVariantTraitImpl {
            subject: Some("out_ptr".to_string()),
            success_op: Some(RelationOp::Ge),
            success_code: Some(1),
            success_code_sealed: true,
            ..QuantVariantTraitImpl::default()
        };

        let arms = elaborate_quant_variant_trait(&def, &imp).expect("valid override");
        assert_eq!(arms[0].relation, rel(RelationOp::Ge, 1));
        assert_eq!(arms[1].relation, rel(RelationOp::Lt, 1));
        assert_eq!(
            arms[0].fragment,
            VariantFragmentInput::Out {
                param: "out_ptr".to_string(),
                nullable: false,
            }
        );
        assert_eq!(arms[1].fragment, VariantFragmentInput::None);
    }

    #[test]
    fn trait_elaboration_refuses_sealed_and_non_overwritable_default_overrides() {
        let def = sample_trait_def();

        let override_sealed = QuantVariantTraitImpl {
            subject: Some("res".to_string()),
            success_fragment: Some(TraitFragmentKind::OutNullable),
            ..QuantVariantTraitImpl::default()
        };
        let err = elaborate_quant_variant_trait(&def, &override_sealed).unwrap_err();
        assert!(err.contains("sealed"), "unexpected error: {err}");

        let override_fixed = QuantVariantTraitImpl {
            subject: Some("res".to_string()),
            failure_fragment: Some(TraitFragmentKind::Written),
            ..QuantVariantTraitImpl::default()
        };
        let err = elaborate_quant_variant_trait(&def, &override_fixed).unwrap_err();
        assert!(err.contains("non-overwritable"), "unexpected error: {err}");
    }

    #[test]
    fn trait_elaboration_refuses_missing_required_and_sealed_on_required() {
        let def = sample_trait_def();

        let missing_required = QuantVariantTraitImpl::default();
        let err = elaborate_quant_variant_trait(&def, &missing_required).unwrap_err();
        assert!(err.contains("missing required"), "unexpected error: {err}");

        let sealed_required = QuantVariantTraitImpl {
            subject: Some("res".to_string()),
            subject_sealed: true,
            ..QuantVariantTraitImpl::default()
        };
        let err = elaborate_quant_variant_trait(&def, &sealed_required).unwrap_err();
        assert!(
            err.contains("#sealed") && err.contains("required"),
            "unexpected error: {err}"
        );
    }
}
