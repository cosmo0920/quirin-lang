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

//! Card **OUT-PARAM-ON-RETURN-INIT** (gateway rule 123, contract
//! specification §C04.13.3): a return-correlated write discharges the source
//! review's possibly-missing initialization of `x` only on a branch whose
//! condition proves the written relation.
//!
//! A declaration states `resource_on_return(OP, K, resource_written(p))`: on
//! every normal return whose value `v` satisfies `v OP K` the callee stored a
//! value into the whole object `p` designates. A call `f(..., &x, ...)` at
//! that position, with the result read on a branch edge whose condition
//! proves the relation `E`, initializes `x` on that edge when, and only when:
//!
//! 1. the declaration stands (its custody entry is in force for this arity,
//!    and a relational one is not withdrawn);
//! 2. the actual is exactly `&x`, with no conversion but a qualification
//!    (`NoOp`) cast, so the callee's pointee type is `x`'s own and the write
//!    covers `x` whole;
//! 3. the result reaches the condition directly (`f(...) == K`) or through a
//!    status witness: an automatic, non-`volatile` local of the function
//!    whose address is never taken, assigned the call's result with no
//!    conversion and not written since (rule 11r's discipline, narrowed);
//! 4. `E` implies the written relation: no value satisfying `E` lies outside
//!    `OP K` ([`ReturnRelation::implies`], exact).
//!
//! Every other edge, a discarded or overwritten result, a different constant,
//! a use before the test and a use on the failing branch keep `x` missing.
//! Model: `QCore.ReturnCorrelatedWrite`, bound by
//! `tests/vectors/return_correlated_write.vectors.json`.

use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

/// The facts about one written position at one call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteSite {
    /// Premise 1: the declaration stands.
    pub stands: bool,
    /// Premise 2: the actual is exactly `&x`.
    pub exact_actual: bool,
    /// Premise 3: the result reaches the condition directly or through a
    /// protected status witness.
    pub witness: bool,
}

/// Whether the edge proving `edge` (or no edge: the result is not tested)
/// discharges the write stated under `fact`.
#[must_use]
pub fn discharges(site: WriteSite, edge: Option<ReturnRelation>, fact: ReturnRelation) -> bool {
    match edge {
        Some(edge) => site.stands && site.exact_actual && site.witness && edge.implies(fact),
        None => false,
    }
}

/// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: whether a written-on-return
/// relation `fact` remains sound when the call's return value is read through
/// a narrowing integer conversion to a type representing `[lo, hi]`.
///
/// Under C11 §6.3.1.3p1, every value in `[lo, hi]` maps to itself under the
/// conversion, so `narrow(v) != k` implies `v != k` whenever `lo <= k <= hi`.
/// Every other operator (in particular `==`, `<`, `<=`, `>`, `>=`) and any
/// constant outside `[lo, hi]` is refused fail-closed.
#[must_use]
pub fn narrowed_fact_admitted(fact: ReturnRelation, lo: i64, hi: i64) -> bool {
    fact.op == RelationOp::Ne && lo <= fact.constant && fact.constant <= hi
}

/// Full rule 123 decision including optional byte-count whole-object check
/// (`count_ok`) and optional narrowing bounds (`narrowed: Option<(i64, i64)>`).
#[must_use]
pub fn discharges_counted(
    site: WriteSite,
    count_ok: bool,
    narrowed: Option<(i64, i64)>,
    edge: Option<ReturnRelation>,
    fact: ReturnRelation,
) -> bool {
    let narrowing_ok = match narrowed {
        None => true,
        Some((lo, hi)) => narrowed_fact_admitted(fact, lo, hi),
    };
    count_ok && narrowing_ok && discharges(site, edge, fact)
}

/// The possibly-missing bit of `x` after the edge: the rule only removes.
#[must_use]
pub fn missing_after(
    missing: bool,
    site: WriteSite,
    edge: Option<ReturnRelation>,
    fact: ReturnRelation,
) -> bool {
    missing && !discharges(site, edge, fact)
}

/// Card **RETURN-CORRELATED-WRITE-BODY-CHECK**: one modeled return exit of a
/// function body checked against a declared
/// `resource_on_return(OP, K, resource_written(p))` fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnExit {
    /// Whether `*p` was stored on every path reaching this exit (or via a
    /// confirmed return-correlated helper whose relation is implied by `fact`).
    pub written: bool,
    /// Statically known constant returned by this exit, if any. `None` means
    /// the returned value is dynamic / unknown.
    pub ret_val: Option<i64>,
}

/// Whether a single modeled return exit upholds `fact`: either `*p` was
/// written on this exit, or the returned value is statically known to lie
/// outside `fact`.
#[must_use]
pub fn return_exit_confirms(exit: ReturnExit, fact: ReturnRelation) -> bool {
    if exit.written {
        return true;
    }
    match exit.ret_val {
        Some(v) => !fact.holds(i128::from(v)),
        None => false,
    }
}

/// Whether a declared `resource_on_return(OP, K, resource_written(p))` fact
/// stands in this translation unit.
///
/// External / non-defining units (`!defined_in_unit`) keep the declared fact.
/// In a defining unit (`defined_in_unit`), the fact is withdrawn fail-closed
/// unless the body is modeled, has at least one return exit, and every exit
/// confirms `fact`.
#[must_use]
pub fn body_confirms(
    defined_in_unit: bool,
    modeled: bool,
    exits: &[ReturnExit],
    fact: ReturnRelation,
) -> bool {
    if !defined_in_unit {
        return true;
    }
    modeled && !exits.is_empty() && exits.iter().all(|&exit| return_exit_confirms(exit, fact))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;
    use qcore_schemas::relational_post::RelationOp;

    const SITE: WriteSite = WriteSite {
        stands: true,
        exact_actual: true,
        witness: true,
    };

    fn rel(op: RelationOp, k: i64) -> ReturnRelation {
        ReturnRelation::new(op, k)
    }

    fn op(text: &str) -> RelationOp {
        RelationOp::from_spelling(text).unwrap_or_else(|| panic!("unknown Op `{text}`"))
    }

    fn relation(row: &decision_vectors::VectorRow, prefix: &str) -> ReturnRelation {
        ReturnRelation::new(
            op(row.str(&format!("{prefix}_op"))),
            i64::try_from(row.int(&format!("{prefix}_k"))).expect("constant fits i64"),
        )
    }

    /// `QCore.ReturnCorrelatedWrite.dischargesArgs` and `impliesArgs`, bound
    /// through `tests/vectors/return_correlated_write.vectors.json`.
    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/return_correlated_write.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "discharges",
            |row| {
                let site = WriteSite {
                    stands: row.bool("stands"),
                    exact_actual: row.bool("exact_actual"),
                    witness: row.bool("witness"),
                };
                let edge = row.bool("tested").then(|| relation(row, "edge"));
                discharges(site, edge, relation(row, "fact"))
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 15);
        let rows = harness.assert_table(
            "implies",
            |row| relation(row, "edge").implies(relation(row, "fact")),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 108);
        let rows = harness.assert_table(
            "narrowed_fact_admitted",
            |row| {
                let lo = i64::try_from(row.int("lo")).expect("lo fits i64");
                let hi = i64::try_from(row.int("hi")).expect("hi fits i64");
                narrowed_fact_admitted(relation(row, "fact"), lo, hi)
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 8);
        let rows = harness.assert_table(
            "discharges_counted",
            |row| {
                let site = WriteSite {
                    stands: row.bool("stands"),
                    exact_actual: row.bool("exact_actual"),
                    witness: row.bool("witness"),
                };
                let count_ok = row.bool("count_ok");
                let narrowed = row.bool("is_narrowed").then(|| {
                    (
                        i64::try_from(row.int("lo")).expect("lo fits i64"),
                        i64::try_from(row.int("hi")).expect("hi fits i64"),
                    )
                });
                let edge = row.bool("tested").then(|| relation(row, "edge"));
                discharges_counted(site, count_ok, narrowed, edge, relation(row, "fact"))
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 6);
        harness.finish();
    }

    #[test]
    fn implies_matches_a_dense_window() {
        for left in RelationOp::ALL {
            for right in RelationOp::ALL {
                for a in -3..=3 {
                    for b in -3..=3 {
                        let (l, r) = (rel(left, a), rel(right, b));
                        let dense = (-10..=10).all(|x| !l.holds(x) || r.holds(x));
                        assert_eq!(l.implies(r), dense, "{l:?} {r:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_proving_edge_discharges() {
        let ok = rel(RelationOp::Eq, 0);
        assert!(!missing_after(true, SITE, Some(ok), ok));
        assert!(missing_after(true, SITE, Some(ok.negated()), ok));
        assert!(missing_after(true, SITE, None, ok));
        assert!(missing_after(true, SITE, Some(rel(RelationOp::Eq, 1)), ok));
        assert!(missing_after(true, SITE, Some(rel(RelationOp::Ge, 0)), ok));
        for site in [
            WriteSite {
                stands: false,
                ..SITE
            },
            WriteSite {
                exact_actual: false,
                ..SITE
            },
            WriteSite {
                witness: false,
                ..SITE
            },
        ] {
            assert!(missing_after(true, site, Some(ok), ok));
        }
        assert!(!missing_after(false, SITE, None, ok));
    }

    /// `QCore.ReturnCorrelatedWriteBodyCheck.returnExitConfirmsArgs` and
    /// `bodyConfirmsSingleArgs`, bound through
    /// `tests/vectors/return_correlated_write_body_check.vectors.json`.
    #[test]
    fn body_check_decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/return_correlated_write_body_check.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "return_exit_confirms",
            |row| {
                let exit = ReturnExit {
                    written: row.bool("written"),
                    ret_val: row
                        .bool("known_ret")
                        .then(|| i64::try_from(row.int("ret_val")).expect("ret_val fits i64")),
                };
                return_exit_confirms(exit, relation(row, "fact"))
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 11);
        let rows = harness.assert_table(
            "body_confirms_single",
            |row| {
                let exit = ReturnExit {
                    written: row.bool("written"),
                    ret_val: row
                        .bool("known_ret")
                        .then(|| i64::try_from(row.int("ret_val")).expect("ret_val fits i64")),
                };
                let exits = if row.bool("non_empty") {
                    vec![exit]
                } else {
                    Vec::new()
                };
                body_confirms(
                    row.bool("defined_in_unit"),
                    row.bool("modeled"),
                    &exits,
                    relation(row, "fact"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 7);
        harness.finish();
    }

    #[test]
    fn body_confirms_multi_exit_and_fail_closed() {
        let eq0 = rel(RelationOp::Eq, 0);
        // `return -1;` without write + `*p = v; return 0;` confirms `eq 0`.
        assert!(body_confirms(
            true,
            true,
            &[
                ReturnExit {
                    written: false,
                    ret_val: Some(-1),
                },
                ReturnExit {
                    written: true,
                    ret_val: Some(0),
                },
            ],
            eq0,
        ));
        // One branch returns `0` without writing `*p` -> withdrawn.
        assert!(!body_confirms(
            true,
            true,
            &[
                ReturnExit {
                    written: false,
                    ret_val: Some(0),
                },
                ReturnExit {
                    written: true,
                    ret_val: Some(0),
                },
            ],
            eq0,
        ));
        // Dynamic `return rc;` without writing `*p` -> withdrawn.
        assert!(!body_confirms(
            true,
            true,
            &[
                ReturnExit {
                    written: false,
                    ret_val: None,
                },
                ReturnExit {
                    written: true,
                    ret_val: Some(0),
                },
            ],
            eq0,
        ));
        // Unmodeled control flow or empty exits -> withdrawn in defining unit.
        assert!(!body_confirms(true, false, &[], eq0));
        assert!(!body_confirms(true, true, &[], eq0));
        // External / non-defining unit keeps the declared fact.
        assert!(body_confirms(false, false, &[], eq0));
    }
}
