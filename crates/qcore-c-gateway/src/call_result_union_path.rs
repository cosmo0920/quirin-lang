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

//! Card **W44-CALL-RESULT-UNION-PATH**: storing an owned call result into
//!
//! 1. a plain (non-union) single-pointer member of a `struct` holding an inline
//!    aggregate (`alteration->user = rd_strdup(username)` in
//!    `rd_kafka_UserScramCredentialDeletion_new`), or
//! 2. a single-pointer member reached through a named `union` member of a
//!    `struct` (`b->u.str = rd_strdup(s)` or
//!    `rko->rko_u.err.errstr = rd_strdup(buf)` in `rd_kafka_q_op_err`), under
//!    whole-body single-arm exclusivity and no address-taking of the union.
//!
//! Neither route alters [`crate::typed_field_access::TypedAccessModel::record_definition_is_complete`]
//! or [`crate::typed_field_access::record_body_refusal`]; every existing shared
//! consumer keeps its exact answer. Only the aggregate store
//! ([`crate::aggregate_store`]) consults these facts, and only for single-star
//! pointer members under O04-B08's flow-sensitive owner and field-link premises.
//!
//! Soundness boundaries (fail-closed):
//!
//! * A top-level `union` tag is never admitted (`single_struct_def = false`).
//! * An ambiguous `struct` (more than one definition in the unit) is refused.
//! * Any top-level bitfield (`:`), `=`, unbalanced `{`/`}`, or unparsed
//!   parenthesised member refuses the record.
//! * Members of an *anonymous* inline union are never admitted; only top-level
//!   plain pointer members of the enclosing `struct` (disjoint by C11 6.7.2.1p15)
//!   are admitted.
//! * For a union path `BASE->U.LEAF` or `BASE->U.ARM.LEAF`, every evaluated
//!   mention of `BASE->U` in the function body must select the exact same union
//!   arm, must not access a `struct` arm as a whole (`BASE->U.ARM = ...`), and
//!   must never take the address `&BASE->U...`. Any second arm, bare union
//!   access, or address-of refuses every path through `BASE->U`.
//!
//! The Lean 4 parity model is `QCore.CallResultUnionPath`, bound to the two
//! decision functions below by `tests/vectors/call_result_union_path.vectors.json`.

use std::collections::{BTreeMap, BTreeSet};

use crate::typed_field_access::{TypedAccessModel, is_name};

/// Whether a single-pointer member is a typed pointer (`char *`, `list_t *`,
/// `struct s *`) or literal `void *` (store-only, matching card ALIAS-AGGREGATE).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SinglePointerKind {
    Typed,
    Void,
}

/// A parsed `struct` arm inside a `union` (`struct { ... } err;`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StructArmInfo {
    /// Single-pointer members of this `struct` arm, mapped to their kind.
    pub(crate) pointer_fields: BTreeMap<String, SinglePointerKind>,
    /// All top-level plain member names declared in this `struct` arm.
    pub(crate) all_fields: BTreeSet<String>,
}

/// Parsed arms of a `union` (either inline `union { ... } u;` or named
/// `union TAG { ... };`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnionBodyInfo {
    /// Direct single-pointer arms (`char *str;`, `list_t *list;`, `void *p;`).
    pub(crate) direct_pointer_arms: BTreeMap<String, SinglePointerKind>,
    /// Inline `struct` arms (`struct [TAG] { ... } err;`).
    pub(crate) inline_struct_arms: BTreeMap<String, StructArmInfo>,
    /// Named `struct TAG arm;` arms, mapped to `TAG`.
    pub(crate) named_struct_arms: BTreeMap<String, String>,
}

/// Aggregate-store-only reading of a `struct` body that contains one or more
/// inline aggregates (`struct`/`union`/`enum` `{ ... }`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct InlineAggregateRecord {
    /// Top-level plain single-pointer members (disjoint from every inline
    /// aggregate by C11 6.7.2.1p15).
    pub(crate) plain_pointer_fields: BTreeMap<String, SinglePointerKind>,
    /// Named inline `union [TAG] { ... } u;` members of this `struct`.
    pub(crate) inline_unions: BTreeMap<String, UnionBodyInfo>,
    /// Named `union TAG u;` members of this `struct`, mapped to `TAG`.
    pub(crate) named_unions: BTreeMap<String, String>,
}

/// An admitted union-path target on a specific local base in a function body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnionPathTarget {
    pub(crate) opaque_pointer: bool,
}

/// Decision 1 (bound to `QCore.CallResultUnionPath.admitsPlain`):
/// a plain single-pointer member of a `struct` holding an inline aggregate.
pub(crate) const fn admits_plain_member_in_inline_union_record(
    single_struct_def: bool,
    body_valid: bool,
    plain_single_pointer: bool,
) -> bool {
    single_struct_def && body_valid && plain_single_pointer
}

/// Decision 2 (bound to `QCore.CallResultUnionPath.admitsUnionPath`):
/// a single-pointer member reached through a named `union` member under
/// whole-body single-arm exclusivity and no address-taking.
pub(crate) const fn admits_union_path_member(
    single_struct_def: bool,
    body_valid: bool,
    union_path_single_pointer: bool,
    exclusive_arm_in_body: bool,
    no_address_taken: bool,
) -> bool {
    single_struct_def
        && body_valid
        && union_path_single_pointer
        && exclusive_arm_in_body
        && no_address_taken
}

/// Compute all admitted union-path targets for `base` (whose `struct` tag is
/// `tag`) over `body`, skipping `unevaluated` token spans.
///
/// Returned keys are the field-path suffix after `BASE->`: either `"U.LEAF"`
/// or `"U.ARM.LEAF"`.
pub(crate) fn exclusive_union_paths_for_base(
    body: &[&str],
    base: &str,
    tag: &str,
    model: &TypedAccessModel,
    unevaluated: &[(usize, usize)],
) -> BTreeMap<String, UnionPathTarget> {
    let mut out = BTreeMap::new();
    let single_struct_def = model.is_single_struct_definition(tag);
    let body_valid = model.record_readable_for_aggregate_store(tag);
    if !single_struct_def || !body_valid {
        return out;
    }
    let union_members = model.struct_union_members(tag);
    if union_members.is_empty() {
        return out;
    }

    for (union_name, union_info) in union_members {
        let analysis = analyze_union_member_uses(body, base, &union_name, unevaluated);
        if !analysis.no_address_taken || analysis.conflict {
            continue;
        }
        let Some(active_arm) = analysis.single_arm else {
            continue;
        };

        // Case A: direct single-pointer arm `BASE -> U . LEAF`
        if let Some(&kind) = union_info.direct_pointer_arms.get(active_arm) {
            let exclusive = !analysis.arm_has_sub_selection && !analysis.arm_has_mutation_op;
            if admits_union_path_member(
                single_struct_def,
                body_valid,
                true,
                exclusive,
                analysis.no_address_taken,
            ) {
                out.insert(
                    format!("{union_name}.{active_arm}"),
                    UnionPathTarget {
                        opaque_pointer: kind == SinglePointerKind::Void,
                    },
                );
            }
            continue;
        }

        // Case B: struct arm `BASE -> U . ARM . LEAF`
        // Every mention of `BASE->U.ARM` must be followed by `. <known_field>`,
        // never bare `BASE->U.ARM` (which could overwrite the whole struct arm).
        if analysis.bare_arm_use {
            continue;
        }

        if let Some(struct_arm) = union_info.inline_struct_arms.get(active_arm) {
            let all_known = analysis
                .sub_fields
                .iter()
                .all(|sub| struct_arm.all_fields.contains(*sub));
            if !all_known {
                continue;
            }
            for (leaf, &kind) in &struct_arm.pointer_fields {
                let leaf_clean = !analysis.sub_fields_with_suffix_or_mut.contains(leaf.as_str());
                if admits_union_path_member(
                    single_struct_def,
                    body_valid,
                    true,
                    leaf_clean,
                    analysis.no_address_taken,
                ) {
                    out.insert(
                        format!("{union_name}.{active_arm}.{leaf}"),
                        UnionPathTarget {
                            opaque_pointer: kind == SinglePointerKind::Void,
                        },
                    );
                }
            }
        } else if let Some(arm_tag) = union_info.named_struct_arms.get(active_arm)
            && model.record_definition_is_complete(arm_tag)
        {
            let all_known = analysis.sub_fields.iter().all(|sub| {
                model.borrowable_field(arm_tag, sub) || model.addressable_field(arm_tag, sub)
            });
            if !all_known {
                continue;
            }
            for sub in &analysis.sub_fields {
                let kind = if model.single_pointer_field(arm_tag, sub)
                    || model.defined_alias_pointer_field(arm_tag, sub)
                {
                    Some(SinglePointerKind::Typed)
                } else if model.void_pointer_field(arm_tag, sub) {
                    Some(SinglePointerKind::Void)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    let leaf_clean = !analysis.sub_fields_with_suffix_or_mut.contains(*sub);
                    if admits_union_path_member(
                        single_struct_def,
                        body_valid,
                        true,
                        leaf_clean,
                        analysis.no_address_taken,
                    ) {
                        out.insert(
                            format!("{union_name}.{active_arm}.{sub}"),
                            UnionPathTarget {
                                opaque_pointer: kind == SinglePointerKind::Void,
                            },
                        );
                    }
                }
            }
        }
    }

    out
}

struct UnionUseAnalysis<'a> {
    no_address_taken: bool,
    conflict: bool,
    single_arm: Option<&'a str>,
    bare_arm_use: bool,
    arm_has_sub_selection: bool,
    arm_has_mutation_op: bool,
    sub_fields: BTreeSet<&'a str>,
    sub_fields_with_suffix_or_mut: BTreeSet<&'a str>,
}

fn analyze_union_member_uses<'a>(
    body: &[&'a str],
    base: &str,
    union_name: &str,
    unevaluated: &[(usize, usize)],
) -> UnionUseAnalysis<'a> {
    let mut no_address_taken = true;
    let mut conflict = false;
    let mut single_arm: Option<&'a str> = None;
    let mut bare_arm_use = false;
    let mut arm_has_sub_selection = false;
    let mut arm_has_mutation_op = false;
    let mut sub_fields: BTreeSet<&'a str> = BTreeSet::new();
    let mut sub_fields_with_suffix_or_mut: BTreeSet<&'a str> = BTreeSet::new();

    for index in 0..body.len() {
        if body[index] != base
            || unevaluated
                .iter()
                .any(|(start, end)| (*start..*end).contains(&index))
        {
            continue;
        }
        if body.get(index + 1) != Some(&"-")
            || body.get(index + 2) != Some(&">")
            || body.get(index + 3) != Some(&union_name)
        {
            continue;
        }
        // Any `&BASE->U...` takes an interior pointer into the union.
        if crate::ampersand_runs::ends_in_address(body, index) {
            no_address_taken = false;
        }
        // Must select a member of the union: `BASE -> U . ARM`.
        let Some(".") = body.get(index + 4).copied() else {
            conflict = true;
            continue;
        };
        let Some(arm) = body.get(index + 5).copied().filter(|t| is_name(t)) else {
            conflict = true;
            continue;
        };
        match single_arm {
            None => single_arm = Some(arm),
            Some(existing) if existing == arm => {}
            Some(_) => {
                conflict = true;
                continue;
            }
        }
        // Inspect what follows `BASE -> U . ARM` at `index + 6`.
        match body.get(index + 6).copied() {
            Some(".") => {
                arm_has_sub_selection = true;
                let Some(sub) = body.get(index + 7).copied().filter(|t| is_name(t)) else {
                    conflict = true;
                    continue;
                };
                sub_fields.insert(sub);
                if has_disallowed_postfix(body, index + 8) {
                    sub_fields_with_suffix_or_mut.insert(sub);
                }
            }
            Some("[") => {
                arm_has_sub_selection = true;
                bare_arm_use = true;
            }
            Some("-") if body.get(index + 7) == Some(&">") => {
                arm_has_sub_selection = true;
                bare_arm_use = true;
            }
            _ => {
                bare_arm_use = true;
                if has_disallowed_postfix(body, index + 6) {
                    arm_has_mutation_op = true;
                }
            }
        }
    }

    UnionUseAnalysis {
        no_address_taken,
        conflict,
        single_arm,
        bare_arm_use,
        arm_has_sub_selection,
        arm_has_mutation_op,
        sub_fields,
        sub_fields_with_suffix_or_mut,
    }
}

/// Whether the tokens starting at `after` represent a postfix dereference,
/// subscript, member selection, increment/decrement, or compound assignment.
fn has_disallowed_postfix(body: &[&str], after: usize) -> bool {
    let next = body.get(after).copied();
    let next2 = body.get(after + 1).copied();
    match (next, next2) {
        (Some("."), _) | (Some("["), _) => true,
        (Some("-"), Some(">")) => true,
        (Some("+"), Some("+")) | (Some("-"), Some("-")) => true,
        (
            Some("+")
            | Some("-")
            | Some("*")
            | Some("/")
            | Some("%")
            | Some("&")
            | Some("|")
            | Some("^"),
            Some("="),
        ) => true,
        (Some("<"), Some("<")) | (Some(">"), Some(">")) if body.get(after + 2) == Some(&"=") => {
            true
        }
        _ => false,
    }
}

/// Split `tokens` on `;` at brace depth 0, returning `None` if braces are
/// unbalanced.
pub(crate) fn split_top_level_members<'s, 'a>(tokens: &'s [&'a str]) -> Option<Vec<&'s [&'a str]>> {
    let mut members = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        match *token {
            "{" => depth += 1,
            "}" => {
                depth = depth.checked_sub(1)?;
            }
            ";" if depth == 0 => {
                if start < index {
                    members.push(&tokens[start..index]);
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    // Trailing tokens after the last `;` are malformed inside a struct/union body.
    if start < tokens.len() {
        return None;
    }
    Some(members)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shared `decision-vectors/1` rows (`QCore.CallResultUnionPath`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/call_result_union_path.vectors.json"
        ));
        let mut harness = vf.harness();
        let plain_rows = harness.assert_table(
            "admits_plain_member",
            |row| {
                admits_plain_member_in_inline_union_record(
                    row.bool("single_struct_def"),
                    row.bool("body_valid"),
                    row.bool("plain_single_pointer"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(plain_rows.len(), 8);

        let union_rows = harness.assert_table(
            "admits_union_path_member",
            |row| {
                admits_union_path_member(
                    row.bool("single_struct_def"),
                    row.bool("body_valid"),
                    row.bool("union_path_single_pointer"),
                    row.bool("exclusive_arm_in_body"),
                    row.bool("no_address_taken"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(union_rows.len(), 7);
        harness.finish();
    }
}
