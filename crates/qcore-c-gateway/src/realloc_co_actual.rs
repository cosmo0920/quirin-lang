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

//! Card **FLB-SDS-REALLOC-CONTRACTS** (gateway rule 109): a reallocation
//! whose call hands the callee the reallocated object again.
//!
//! `resource_return_reallocated(p, n)` (contract specification §C04.3) says
//! that a non-null return consumed `p`'s object and a NULL one left it. It
//! does not say in which order the callee reads its other parameters and
//! frees `p`'s object. `flb_sds_cat(s, str, len)` at Fluent Bit 046accf6
//! grows `s` first and reads `str` after (`src/flb_sds.c:128-134`), so a
//! `str` inside `s` is read after it may have been freed; `cfl_sds_cat`
//! tolerates that case and libc `realloc` has no pointer to read. No
//! declaration states either. So, exactly as rule 12x's amendment refuses a
//! slot move whose other actual names the slot's object
//! ([`crate::slot_move_co_actual`]), a reallocating call one of whose other
//! actuals mentions, at any depth, a name bound to the reallocated object's
//! identity is refused (`reallocation-co-actual`, `Unknown`), never accused.
//!
//! The one exclusion is the operand of a parenthesised `sizeof`, which C
//! never evaluates (C11 6.5.3.4p2 for a non-VLA operand; a VLA operand is a
//! type, which binds no identity): `realloc(p, n * sizeof (*p))` reads
//! nothing of `p`'s object.
//!
//! The decision composes after the reallocation's own validation
//! ([`decide_co_actuals`]): it only ever turns a replacement into a refusal,
//! so it never admits what the validation refused. The model is
//! `QCore.ReallocCoActual`, bound by [`CO_ACTUAL_VECTORS`] and
//! [`CO_ACTUAL_TRACE_VECTORS`].

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{ResourceFunctionContract, ResourceReturnMode};

/// The refusal's key.
pub const CO_ACTUAL: &str = "reallocation-co-actual";

/// The reallocation's outcome at a call before its other actuals are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReallocOutcome {
    /// The old object is one live identity: success replaces it once,
    /// failure keeps it.
    Replace,
    /// The validation refused the call.
    Refuse,
}

/// Rule 109: the call-site outcome once the call's other actuals are read.
/// `aliased`: another actual names the reallocated object's identity.
#[must_use]
pub const fn decide_co_actuals(outcome: ReallocOutcome, aliased: bool) -> ReallocOutcome {
    match outcome {
        ReallocOutcome::Replace if aliased => ReallocOutcome::Refuse,
        other => other,
    }
}

/// `(validation outcome, aliased, outcome)`, shared with
/// `QCore.ReallocCoActual` (`co_actual_vectors_hold`).
pub const CO_ACTUAL_VECTORS: [(ReallocOutcome, bool, ReallocOutcome); 4] = [
    (ReallocOutcome::Replace, false, ReallocOutcome::Replace),
    (ReallocOutcome::Replace, true, ReallocOutcome::Refuse),
    (ReallocOutcome::Refuse, false, ReallocOutcome::Refuse),
    (ReallocOutcome::Refuse, true, ReallocOutcome::Refuse),
];

/// A binding event of the replay: name `.0` is bound to identity `.1`.
pub type Bind = (u8, u8);

/// The replay of one reallocating call: `bindings` in order (a later binding
/// of a name replaces an earlier one), the name handed at the reallocated
/// position, and the names the other actuals mention. The call is refused
/// when one of them is bound to the reallocated name's identity.
#[must_use]
pub fn co_actual_refused(bindings: &[Bind], reallocated: u8, reads: &[u8]) -> bool {
    let mut bound = BTreeMap::new();
    for &(name, site) in bindings {
        bound.insert(name, site);
    }
    bound
        .get(&reallocated)
        .is_some_and(|site| reads.iter().any(|read| bound.get(read) == Some(site)))
}

/// `(bindings, reallocated name, reads, refused)`, shared with
/// `QCore.ReallocCoActual` (`co_actual_trace_vectors_hold`).
pub const CO_ACTUAL_TRACE_VECTORS: [(&[Bind], u8, &[u8], bool); 6] = [
    // `flb_sds_cat(s, s, n)`: the reallocated name itself.
    (&[(0, 1)], 0, &[0], true),
    // `old = s; flb_sds_cat(s, old, n)`: an alias of its object.
    (&[(0, 1), (1, 1)], 0, &[1], true),
    // `flb_sds_cat(s, t, n)`: another object.
    (&[(0, 1), (1, 2)], 0, &[1], false),
    // `flb_sds_cat(s, "x", 1)`: nothing read.
    (&[(0, 1)], 0, &[], false),
    // An alias rebound to another object before the call is no alias.
    (&[(0, 1), (1, 1), (1, 2)], 0, &[1], false),
    // An unbound reallocated name binds no identity: the validation decides.
    (&[(1, 1)], 0, &[1], false),
];

/// Card **REALLOC-CO-ACTUAL-TOLERANT-CALLEES**: whether position `index` of a
/// reallocating call must be checked for co-actual aliasing against
/// `reallocated_param`.
///
/// The reallocated parameter itself is never a co-actual. A parameter position
/// explicitly declared `resource_realloc_reads_before_free(p)`
/// (`tolerant_params`) is read/tolerated before the old object is freed (or is
/// a pre-call scalar value) and is skipped. Every other position—including
/// unannotated parameters and variadic tail arguments—is checked fail-closed.
/// Mirrors `QCore.ReallocCoActualTolerant.positionChecked`.
#[must_use]
pub fn position_checked(
    reallocated_param: usize,
    tolerant_params: &BTreeSet<usize>,
    index: usize,
) -> bool {
    index != reallocated_param && !tolerant_params.contains(&index)
}

/// Card **REALLOC-CO-ACTUAL-TOLERANT-CALLEES**: replay of one reallocating
/// call with positional actuals `actual_reads` (`(param_index, names)`) and
/// `tolerant_params` (`resource_realloc_reads_before_free` positions).
/// Mirrors `QCore.ReallocCoActualTolerant.refusedTolerant`.
#[must_use]
pub fn tolerant_co_actual_refused(
    bindings: &[Bind],
    reallocated_param: usize,
    reallocated_name: u8,
    tolerant_params: &[usize],
    actual_reads: &[(usize, &[u8])],
) -> bool {
    let tolerant: BTreeSet<usize> = tolerant_params.iter().copied().collect();
    let checked_reads: Vec<u8> = actual_reads
        .iter()
        .filter(|(idx, _)| position_checked(reallocated_param, &tolerant, *idx))
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    co_actual_refused(bindings, reallocated_name, &checked_reads)
}

/// The names the other actuals of a reallocating call mention, every
/// identifier at any depth outside a parenthesised `sizeof` operand (a member
/// name after `->` or `.` excepted: its base is read instead), or
/// `None` when `raw` (the call's actuals as token texts) is unread. Empty for
/// a contract whose result is not a reallocation.
///
/// Card **REALLOC-CO-ACTUAL-TOLERANT-CALLEES**: positions explicitly declared
/// `resource_realloc_reads_before_free(p)` on `contract` are skipped; all
/// other non-reallocated positions (including variadic tail arguments) remain
/// checked fail-closed.
#[must_use]
pub fn reads(raw: Option<&[&[&str]]>, contract: &ResourceFunctionContract) -> Option<Vec<String>> {
    let ResourceReturnMode::Reallocated { parameter, .. } = contract.result else {
        return Some(Vec::new());
    };
    let raw = raw?;
    let mut names = raw
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            position_checked(parameter, &contract.realloc_reads_before_free, *index)
        })
        .flat_map(|(_, actual)| evaluated_names(actual))
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    Some(names)
}

/// Every identifier token of `actual` outside a parenthesised `sizeof`
/// operand, except a member name after `->` or `.`.
fn evaluated_names(actual: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 0;
    while at < actual.len() {
        if actual[at] == "sizeof" && actual.get(at + 1) == Some(&"(") {
            let mut depth = 0_usize;
            let mut end = at + 1;
            while end < actual.len() {
                match actual[end] {
                    "(" => depth += 1,
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                end += 1;
            }
            at = end + 1;
            continue;
        }
        // A member name after `->` or `.` names no variable: the object it
        // reads is its base's, whose name is read on its own.
        let member = at > 0 && matches!(actual[at - 1], "->" | ".");
        if is_identifier(actual[at]) && !member {
            names.push(actual[at].to_owned());
        }
        at += 1;
    }
    names
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_schemas::contract::ResourceParameterMode;

    #[test]
    fn co_actual_vectors_hold() {
        for (outcome, aliased, expected) in CO_ACTUAL_VECTORS {
            assert_eq!(
                decide_co_actuals(outcome, aliased),
                expected,
                "{outcome:?} {aliased}"
            );
        }
    }

    #[test]
    fn co_actual_trace_vectors_hold() {
        for (bindings, reallocated, reads, refused) in CO_ACTUAL_TRACE_VECTORS {
            assert_eq!(
                co_actual_refused(bindings, reallocated, reads),
                refused,
                "{bindings:?} {reallocated} {reads:?}"
            );
        }
    }

    #[test]
    fn the_rule_never_admits_what_the_validation_refused() {
        for aliased in [false, true] {
            assert_eq!(
                decide_co_actuals(ReallocOutcome::Refuse, aliased),
                ReallocOutcome::Refuse
            );
        }
    }

    fn cat() -> ResourceFunctionContract {
        ResourceFunctionContract::new(
            [
                ResourceParameterMode::Owned { nullable: false },
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true,
            },
        )
    }

    #[test]
    fn the_other_actuals_are_read_at_any_depth() {
        let raw: [&[&str]; 3] = [&["s"], &["(", "const", "char", "*", ")", "old"], &["n"]];
        assert_eq!(
            reads(Some(&raw), &cat()).unwrap(),
            ["char", "const", "n", "old"]
        );
        let raw: [&[&str]; 3] = [&["s"], &["id", "(", "s", "+", "1", ")"], &["1"]];
        assert_eq!(reads(Some(&raw), &cat()).unwrap(), ["id", "s"]);
        // The reallocated position itself is not a co-actual.
        let raw: [&[&str]; 3] = [&["s"], &["__qcore_literal__"], &["1"]];
        assert_eq!(reads(Some(&raw), &cat()).unwrap(), ["__qcore_literal__"]);
        // Unread actuals are no reading.
        assert!(reads(None, &cat()).is_none());
    }

    #[test]
    fn a_parenthesised_sizeof_operand_is_not_evaluated() {
        let raw: [&[&str]; 3] = [
            &["p"],
            &["t"],
            &["n", "*", "sizeof", "(", "*", "p", ")", "+", "m"],
        ];
        assert_eq!(reads(Some(&raw), &cat()).unwrap(), ["m", "n", "t"]);
        // `sizeof *p` without parentheses is read (the refusing direction).
        let raw: [&[&str]; 3] = [&["p"], &["t"], &["sizeof", "*", "p"]];
        assert_eq!(reads(Some(&raw), &cat()).unwrap(), ["p", "sizeof", "t"]);
    }

    #[test]
    fn a_member_name_is_not_a_variable_but_its_base_is() {
        // `flb_sds_cat(uri, endpoint->uri, flb_sds_len(endpoint->uri))`
        // (`plugins/out_kafka/kafka_schema_registry.c:306`).
        let raw: [&[&str]; 3] = [
            &["uri"],
            &["endpoint", "->", "uri"],
            &["flb_sds_len", "(", "endpoint", "->", "uri", ")"],
        ];
        assert_eq!(
            reads(Some(&raw), &cat()).unwrap(),
            ["endpoint", "flb_sds_len"]
        );
        let raw: [&[&str]; 3] = [&["s"], &["o", ".", "s"], &["s", "->", "n"]];
        assert_eq!(reads(Some(&raw), &cat()).unwrap(), ["o", "s"]);
    }

    #[test]
    fn a_contract_without_a_reallocation_reads_nothing() {
        let contract = ResourceFunctionContract::new(
            [ResourceParameterMode::Borrowed],
            ResourceReturnMode::None,
        );
        assert!(reads(None, &contract).unwrap().is_empty());
    }

    #[test]
    fn tolerant_positions_skip_co_actual_reads_while_unannotated_stay_checked() {
        // Tolerating position 1 (`str`) skips `s`/`old` at position 1, while
        // position 2 (`len`) stays checked if not listed.
        let mut tolerant_str = cat();
        tolerant_str.realloc_reads_before_free.insert(1);
        let raw: [&[&str]; 3] = [&["s"], &["s"], &["n"]];
        assert_eq!(reads(Some(&raw), &tolerant_str).unwrap(), ["n"]);
        // Unannotated position 2 naming `s` is still collected.
        let raw_unannotated: [&[&str]; 3] = [&["s"], &["s"], &["flb_sds_len", "(", "s", ")"]];
        assert_eq!(
            reads(Some(&raw_unannotated), &tolerant_str).unwrap(),
            ["flb_sds_len", "s"]
        );
        // Tolerating both 1 and 2 skips both; variadic tail position 3 is still
        // collected fail-closed.
        let mut tolerant_both = tolerant_str.clone();
        tolerant_both.realloc_reads_before_free.insert(2);
        assert!(
            reads(Some(&raw_unannotated), &tolerant_both)
                .unwrap()
                .is_empty()
        );
        let raw_variadic: [&[&str]; 4] = [&["s"], &["s"], &["n"], &["old"]];
        assert_eq!(reads(Some(&raw_variadic), &tolerant_both).unwrap(), ["old"]);
        // Unread actuals stay None (fail-closed) even when tolerant positions
        // are declared.
        assert!(reads(None, &tolerant_both).is_none());
    }

    /// The binds, two scalars, the tolerant positions, the actuals' reads and
    /// the expected decision of one `tolerantTraceVectors` row.
    type TolerantCase<'a> = (
        &'a [Bind],
        usize,
        u8,
        &'a [usize],
        &'a [(usize, &'a [u8])],
        bool,
    );

    #[test]
    fn tolerant_trace_vectors_match_lean_model() {
        // Matches `QCore.ReallocCoActualTolerant.tolerantTraceVectors`.
        let cases: &[TolerantCase<'_>] = &[
            // No tolerance: `cfl_sds_cat(s, s, n)` refused.
            (
                &[(0, 1)],
                0,
                0,
                &[],
                &[(0, &[0]), (1, &[0]), (2, &[])],
                true,
            ),
            // Tolerance on pos 1 (`str`): `cfl_sds_cat(s, s, n)` admitted.
            (
                &[(0, 1)],
                0,
                0,
                &[1],
                &[(0, &[0]), (1, &[0]), (2, &[])],
                false,
            ),
            // Tolerance on pos 1 (`str`): `old = s; cfl_sds_cat(s, old, n)` admitted.
            (
                &[(0, 1), (1, 1)],
                0,
                0,
                &[1],
                &[(0, &[0]), (1, &[1]), (2, &[])],
                false,
            ),
            // Tolerance on pos 1 only: unannotated pos 2 naming `s` still refused.
            (
                &[(0, 1)],
                0,
                0,
                &[1],
                &[(0, &[0]), (1, &[0]), (2, &[0])],
                true,
            ),
            // Tolerance on pos 1 (`len`): `flb_sds_increase(s, n - flb_sds_alloc(s))` admitted.
            (&[(0, 1)], 0, 0, &[1], &[(0, &[0]), (1, &[0])], false),
            // Tolerance on pos 1 and 2: unannotated variadic tail pos 3 naming alias still refused.
            (
                &[(0, 1), (1, 1)],
                0,
                0,
                &[1, 2],
                &[(0, &[0]), (1, &[0]), (2, &[0]), (3, &[1])],
                true,
            ),
        ];
        for &(bindings, rp, name, tolerant, actuals, expected) in cases {
            assert_eq!(
                tolerant_co_actual_refused(bindings, rp, name, tolerant, actuals),
                expected,
                "{bindings:?} rp={rp} name={name} tolerant={tolerant:?} actuals={actuals:?}"
            );
        }
    }
}
