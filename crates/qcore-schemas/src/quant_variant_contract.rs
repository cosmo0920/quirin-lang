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

//! Schema for inline `quant variant { ... };` contract blocks (card **QV3**).
//!
//! A `quant variant` contract partitions the returned integer space into
//! pairwise-disjoint, exhaustive [`ReturnRelation`] arms, each carrying a
//! [`QuantVariantFragment`] describing the subject parameter's postcondition on
//! that return path, alongside the [`ResourceFunctionContract`] governing all
//! non-subject parameters.
//!
//! Partition validation reuses [`ReturnRelation`]'s exact breakpoint semantics
//! from [`crate::relational_post`], and edge selection fails closed (`None`)
//! whenever an edge meets no arm or meets arms with disagreeing fragments.

use serde::{Deserialize, Serialize};

use crate::contract::ResourceFunctionContract;
use crate::relational_post::ReturnRelation;

/// Per-arm effect fragment in a `quant variant` contract block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantVariantFragment {
    /// No subject-parameter obligation or initialization on this return path.
    None,
    /// Subject parameter `param` transfers or retains resource custody on this
    /// return path.
    Custody { param: usize },
    /// Subject out-parameter `param` receives fresh resource custody on this
    /// return path (possibly null when `nullable` is true).
    Out { param: usize, nullable: bool },
    /// Subject pointer parameter `param` is initialized (written) on this
    /// return path without transferring resource custody.
    Written { param: usize },
}

/// One arm of a `quant variant` contract: a return-value relation and the
/// fragment that holds when the call returns a value in that set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct QuantVariantArm {
    pub relation: ReturnRelation,
    pub fragment: QuantVariantFragment,
}

/// Parsed and validated schema representation of a `quant variant { ... };`
/// contract block.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QuantVariantContract {
    /// Index of the primary custody/out/written parameter, if any.
    pub subject_param: Option<usize>,
    /// Partition arms over the return value.
    pub arms: Vec<QuantVariantArm>,
    /// Base contract carrying the non-subject borrowed modes and `None` return.
    pub base_contract: ResourceFunctionContract,
}

impl QuantVariantContract {
    /// Validate that `self.arms` is non-empty, pairwise disjoint, and
    /// exhaustive across return values (reusing [`ReturnRelation`] breakpoint
    /// semantics).
    pub fn validate_partition(&self) -> Result<(), String> {
        if self.arms.is_empty() {
            return Err("quant variant contract has no arms".to_string());
        }

        for (i, left) in self.arms.iter().enumerate() {
            for (j, right) in self.arms.iter().enumerate().skip(i + 1) {
                if left.relation.meets(right.relation) {
                    return Err(format!(
                        "quant variant arms {i} ({} {}) and {j} ({} {}) overlap",
                        left.relation.op.spelling(),
                        left.relation.constant,
                        right.relation.op.spelling(),
                        right.relation.constant,
                    ));
                }
            }
        }

        for arm in &self.arms {
            let k = i128::from(arm.relation.constant);
            for sample in [k - 1, k, k + 1] {
                if !self
                    .arms
                    .iter()
                    .any(|candidate| candidate.relation.holds(sample))
                {
                    return Err(format!(
                        "quant variant arms are not exhaustive: uncovered return value {sample}"
                    ));
                }
            }
        }

        Ok(())
    }

    /// Select the unique [`QuantVariantFragment`] implied by `edge`.
    ///
    /// Finds all arms whose relation meets `edge`. Returns `Some(fragment)` if
    /// and only if at least one arm meets `edge` and every intersecting arm
    /// carries an identical fragment; otherwise returns `None` (fail-closed).
    #[must_use]
    pub fn select_for_edge(&self, edge: ReturnRelation) -> Option<&QuantVariantFragment> {
        let mut reachable = self
            .arms
            .iter()
            .filter(|arm| arm.relation.meets(edge))
            .map(|arm| &arm.fragment);
        let first = reachable.next()?;
        reachable.all(|other| other == first).then_some(first)
    }

    /// Whether any arm introduces or transfers a live resource obligation
    /// (`Custody` or `Out`).
    #[must_use]
    pub fn has_live_obligation(&self) -> bool {
        self.arms.iter().any(|arm| {
            matches!(
                arm.fragment,
                QuantVariantFragment::Custody { .. } | QuantVariantFragment::Out { .. }
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{ResourceParameterMode, ResourceReturnMode};
    use crate::relational_post::RelationOp;

    fn rel(op: RelationOp, constant: i64) -> ReturnRelation {
        ReturnRelation::new(op, constant)
    }

    fn base_contract(arity: usize) -> ResourceFunctionContract {
        ResourceFunctionContract::new(
            std::iter::repeat_n(ResourceParameterMode::Borrowed, arity),
            ResourceReturnMode::None,
        )
    }

    fn make_contract(
        subject_param: Option<usize>,
        arms: Vec<(RelationOp, i64, QuantVariantFragment)>,
    ) -> QuantVariantContract {
        QuantVariantContract {
            subject_param,
            arms: arms
                .into_iter()
                .map(|(op, c, fragment)| QuantVariantArm {
                    relation: rel(op, c),
                    fragment,
                })
                .collect(),
            base_contract: base_contract(subject_param.map_or(0, |p| p + 1)),
        }
    }

    #[test]
    fn validate_partition_accepts_eq_ne_zero() {
        let contract = make_contract(
            Some(0),
            vec![
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Custody { param: 0 },
                ),
                (RelationOp::Ne, 0, QuantVariantFragment::None),
            ],
        );
        assert_eq!(contract.validate_partition(), Ok(()));
    }

    #[test]
    fn validate_partition_accepts_trichotomy_around_zero() {
        let contract = make_contract(
            Some(1),
            vec![
                (RelationOp::Lt, 0, QuantVariantFragment::None),
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Out {
                        param: 1,
                        nullable: false,
                    },
                ),
                (
                    RelationOp::Gt,
                    0,
                    QuantVariantFragment::Written { param: 1 },
                ),
            ],
        );
        assert_eq!(contract.validate_partition(), Ok(()));
    }

    #[test]
    fn validate_partition_accepts_multi_constant_partition() {
        let contract = make_contract(
            Some(0),
            vec![
                (RelationOp::Lt, 0, QuantVariantFragment::None),
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Custody { param: 0 },
                ),
                (
                    RelationOp::Eq,
                    1,
                    QuantVariantFragment::Written { param: 0 },
                ),
                (RelationOp::Gt, 1, QuantVariantFragment::None),
            ],
        );
        assert_eq!(contract.validate_partition(), Ok(()));
    }

    #[test]
    fn validate_partition_rejects_empty_arms() {
        let contract = make_contract(None, vec![]);
        let err = contract
            .validate_partition()
            .expect_err("empty arms must fail");
        assert!(err.contains("no arms"), "unexpected error: {err}");
    }

    #[test]
    fn validate_partition_rejects_overlapping_arms() {
        let contract = make_contract(
            Some(0),
            vec![
                (
                    RelationOp::Le,
                    0,
                    QuantVariantFragment::Custody { param: 0 },
                ),
                (RelationOp::Ge, 0, QuantVariantFragment::None),
            ],
        );
        let err = contract
            .validate_partition()
            .expect_err("overlapping arms must fail");
        assert!(err.contains("overlap"), "unexpected error: {err}");
    }

    #[test]
    fn validate_partition_rejects_incomplete_partition_missing_zero() {
        let contract = make_contract(
            Some(0),
            vec![
                (RelationOp::Lt, 0, QuantVariantFragment::None),
                (
                    RelationOp::Gt,
                    0,
                    QuantVariantFragment::Custody { param: 0 },
                ),
            ],
        );
        let err = contract
            .validate_partition()
            .expect_err("incomplete partition must fail");
        assert!(err.contains("not exhaustive"), "unexpected error: {err}");
        assert!(err.contains('0'), "expected uncovered value 0 in: {err}");
    }

    #[test]
    fn validate_partition_rejects_incomplete_partition_with_gap() {
        let contract = make_contract(
            Some(0),
            vec![
                (RelationOp::Le, 0, QuantVariantFragment::None),
                (
                    RelationOp::Gt,
                    2,
                    QuantVariantFragment::Written { param: 0 },
                ),
            ],
        );
        let err = contract
            .validate_partition()
            .expect_err("partition with gap must fail");
        assert!(err.contains("not exhaustive"), "unexpected error: {err}");
    }

    #[test]
    fn select_for_edge_exact_narrower_and_ambiguous() {
        let custody = QuantVariantFragment::Custody { param: 0 };
        let none = QuantVariantFragment::None;
        let contract = make_contract(
            Some(0),
            vec![(RelationOp::Eq, 0, custody), (RelationOp::Ne, 0, none)],
        );

        // Exact arm matches.
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Eq, 0)),
            Some(&custody)
        );
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Ne, 0)),
            Some(&none)
        );

        // Narrower edges contained within `ne 0`.
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Lt, 0)),
            Some(&none)
        );
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Gt, 0)),
            Some(&none)
        );
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Eq, -1)),
            Some(&none)
        );

        // Ambiguous edges crossing both `eq 0` and `ne 0` fail closed.
        assert_eq!(contract.select_for_edge(rel(RelationOp::Ge, 0)), None);
        assert_eq!(contract.select_for_edge(rel(RelationOp::Le, 0)), None);
        assert_eq!(contract.select_for_edge(rel(RelationOp::Ne, 5)), None);
    }

    #[test]
    fn select_for_edge_merges_when_intersecting_arms_agree() {
        let none = QuantVariantFragment::None;
        let out = QuantVariantFragment::Out {
            param: 1,
            nullable: true,
        };
        let contract = make_contract(
            Some(1),
            vec![
                (RelationOp::Lt, 0, none),
                (RelationOp::Eq, 0, out),
                (RelationOp::Gt, 0, none),
            ],
        );

        // `ne 0` meets both `lt 0` and `gt 0`, which agree on `None`.
        assert_eq!(
            contract.select_for_edge(rel(RelationOp::Ne, 0)),
            Some(&none)
        );
        // `ge 0` meets `eq 0` (`Out`) and `gt 0` (`None`), so it fails closed.
        assert_eq!(contract.select_for_edge(rel(RelationOp::Ge, 0)), None);
    }

    #[test]
    fn select_for_edge_returns_none_when_no_arm_meets_edge() {
        let contract = make_contract(
            Some(0),
            vec![(
                RelationOp::Eq,
                0,
                QuantVariantFragment::Custody { param: 0 },
            )],
        );
        assert_eq!(contract.select_for_edge(rel(RelationOp::Gt, 0)), None);
    }

    #[test]
    fn has_live_obligation_distinguishes_custody_and_out_from_written_and_none() {
        let custody_contract = make_contract(
            Some(0),
            vec![
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Custody { param: 0 },
                ),
                (RelationOp::Ne, 0, QuantVariantFragment::None),
            ],
        );
        assert!(custody_contract.has_live_obligation());

        let out_contract = make_contract(
            Some(0),
            vec![
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Out {
                        param: 0,
                        nullable: false,
                    },
                ),
                (RelationOp::Ne, 0, QuantVariantFragment::None),
            ],
        );
        assert!(out_contract.has_live_obligation());

        let written_only = make_contract(
            Some(0),
            vec![
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Written { param: 0 },
                ),
                (RelationOp::Ne, 0, QuantVariantFragment::None),
            ],
        );
        assert!(!written_only.has_live_obligation());

        let none_only = make_contract(
            None,
            vec![
                (RelationOp::Eq, 0, QuantVariantFragment::None),
                (RelationOp::Ne, 0, QuantVariantFragment::None),
            ],
        );
        assert!(!none_only.has_live_obligation());
    }

    #[test]
    fn serde_roundtrip_preserves_contract() {
        let contract = make_contract(
            Some(1),
            vec![
                (RelationOp::Lt, 0, QuantVariantFragment::None),
                (
                    RelationOp::Eq,
                    0,
                    QuantVariantFragment::Out {
                        param: 1,
                        nullable: true,
                    },
                ),
                (
                    RelationOp::Gt,
                    0,
                    QuantVariantFragment::Written { param: 1 },
                ),
            ],
        );
        let json = serde_json::to_string(&contract).expect("serialize");
        let parsed: QuantVariantContract = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, contract);
    }
}
