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

//! Unblock Card U4 — contract specification §C04.17.2:
//! Intrusive Refcount Acquire (`resource_reference_acquired`).
//!
//! Standalone data model, clause parser/validator, and reference-count state
//! machine mirroring `proof/QCore/IntrusiveRefcountAcquire.lean`
//! (`QCore.IntrusiveRefcountAcquire`).
//!
//! ```text
//! ensures normal resource_reference_acquired(p);
//! ```
//!
//! Semantics (fail-closed):
//! * `acquire` requires a live handle (`count >= 1`) and increments the
//!   caller-held reference count by 1 (`n -> n + 1`). Calling `acquire` on
//!   `count == 0` transitions to [`RefStatus::InvalidAcquire`] (`Unsafe`).
//! * `drop` decrements a live handle (`n + 1 -> n`). A drop is a final release
//!   iff the post-drop count is `0` (pre-drop `count == 1`). Calling `drop` on
//!   `count == 0` transitions to [`RefStatus::Underflow`] (`Unsafe`).
//! * Any non-zero count remaining at exit is a leak (`ExitOutcome::Leak(n)`,
//!   refused as `Unsafe`).
//! * Any unknown operation transitions to [`RefStatus::Unknown`] (`Unknown`),
//!   and every non-active status is sticky.

/// Predicate name for §C04.17.2 intrusive refcount acquisition.
pub const REFCOUNT_ACQUIRE_PREDICATE: &str = "resource_reference_acquired";

/// Validated `resource_reference_acquired(p)` clause bound to a parameter index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefcountAcquireClause {
    pub param_index: usize,
}

/// Fail-closed verdict matching `QCore.IntrusiveRefcountAcquire.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unsafe,
    Unknown,
}

/// Sticky status of an intrusive reference-counted handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefStatus {
    Active,
    Underflow,
    InvalidAcquire,
    Unknown,
}

/// State of a caller-held intrusive reference-counted handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefState {
    pub count: usize,
    pub status: RefStatus,
}

impl RefState {
    /// Freshly acquired handle starting live with count 1.
    pub const fn initial() -> Self {
        Self {
            count: 1,
            status: RefStatus::Active,
        }
    }

    /// Construct an active handle with an explicit starting count.
    pub const fn active(count: usize) -> Self {
        Self {
            count,
            status: RefStatus::Active,
        }
    }
}

/// Reference-count operations in the §C04.17.2 state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefOp {
    Acquire,
    Drop,
    UnknownOp,
}

/// Detailed exit classification matching `QCore.IntrusiveRefcountAcquire.ExitOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExitOutcome {
    Safe,
    Leak(usize),
    DoubleDrop,
    AcquireAfterRelease,
    Unknown,
}

/// Returns `true` iff `ty` is a valid depth-one pointer type (QCore canonical
/// `ptr<mut, T>` / `ptr<const, T>` where `T` is not itself a `ptr<...>`, or a
/// single-indirection C pointer `T *`).
fn is_depth_one_pointer_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(inner) = trimmed
        .strip_prefix("ptr<")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        let Some((qual, pointee)) = inner.split_once(',') else {
            return false;
        };
        let qual = qual.trim();
        let pointee = pointee.trim();
        if (qual != "mut" && qual != "const") || pointee.is_empty() {
            return false;
        }
        return !pointee.starts_with("ptr<") && !pointee.contains('*');
    }

    // Also admit single-indirection C pointer spellings such as `struct foo *`
    // or `void *`, while rejecting double pointers (`**`) and non-pointers.
    if let Some(base) = trimmed.strip_suffix('*') {
        let base = base.trim();
        return !base.is_empty() && !base.contains('*');
    }

    false
}

/// Returns `true` iff `ident` is a valid C/QCore parameter identifier.
fn is_valid_identifier(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parse and validate a §C04.17.2 `resource_reference_acquired(p)` clause.
///
/// Accepts either the full postcondition form:
/// `ensures normal resource_reference_acquired(p);`
/// or the bare predicate form:
/// `resource_reference_acquired(p)`
///
/// Rejects (fail-closed):
/// * mismatched `param_names` / `param_types` lengths,
/// * any predicate other than `resource_reference_acquired`,
/// * missing or extra arguments (including `nullable` / `nonnull`),
/// * unknown parameter names,
/// * non-pointer or multi-indirection (`**` / `ptr<_, ptr<...>>`) parameter types.
pub fn parse_refcount_acquire_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<RefcountAcquireClause, String> {
    if param_names.len() != param_types.len() {
        return Err(format!(
            "parameter metadata mismatch: {} names vs {} types",
            param_names.len(),
            param_types.len()
        ));
    }

    let mut rest = text.trim();
    if let Some(after_semicolon) = rest.strip_suffix(';') {
        rest = after_semicolon.trim();
    }

    // Strip optional `ensures normal` prefix.
    if let Some(after_ensures) = rest.strip_prefix("ensures") {
        let after_ensures_trimmed = after_ensures.trim_start();
        if after_ensures_trimmed.len() == after_ensures.len() {
            return Err(format!(
                "expected `{REFCOUNT_ACQUIRE_PREDICATE}(p)`, got `{text}`"
            ));
        }
        let Some(after_normal) = after_ensures_trimmed.strip_prefix("normal") else {
            return Err(format!(
                "only `ensures normal {REFCOUNT_ACQUIRE_PREDICATE}(p)` is admitted"
            ));
        };
        let after_normal_trimmed = after_normal.trim_start();
        if after_normal_trimmed.len() == after_normal.len() {
            return Err(format!(
                "expected whitespace after `ensures normal` in `{text}`"
            ));
        }
        rest = after_normal_trimmed;
    }

    let Some(after_pred) = rest.strip_prefix(REFCOUNT_ACQUIRE_PREDICATE) else {
        return Err(format!(
            "expected `{REFCOUNT_ACQUIRE_PREDICATE}(p)`, got `{rest}`"
        ));
    };

    let after_pred = after_pred.trim_start();
    let Some(inside) = after_pred
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    else {
        return Err(format!(
            "malformed argument list in `{REFCOUNT_ACQUIRE_PREDICATE}` clause"
        ));
    };

    if inside.contains(',') {
        return Err(format!(
            "`{REFCOUNT_ACQUIRE_PREDICATE}` takes exactly one parameter name, got `{inside}`"
        ));
    }

    let param_name = inside.trim();
    if !is_valid_identifier(param_name) {
        return Err(format!(
            "invalid parameter name `{param_name}` in `{REFCOUNT_ACQUIRE_PREDICATE}`"
        ));
    }

    let Some(param_index) = param_names.iter().position(|&name| name == param_name) else {
        return Err(format!(
            "unknown parameter `{param_name}` in `{REFCOUNT_ACQUIRE_PREDICATE}`"
        ));
    };

    let param_type = param_types[param_index];
    if !is_depth_one_pointer_type(param_type) {
        return Err(format!(
            "parameter `{param_name}` must be a depth-one pointer, got `{param_type}`"
        ));
    }

    Ok(RefcountAcquireClause { param_index })
}

/// Single state-machine transition mirroring `QCore.IntrusiveRefcountAcquire.step`.
pub fn step(state: RefState, op: RefOp) -> RefState {
    if state.status != RefStatus::Active {
        return state;
    }
    match op {
        RefOp::Acquire => {
            if state.count == 0 {
                RefState {
                    count: 0,
                    status: RefStatus::InvalidAcquire,
                }
            } else {
                match state.count.checked_add(1) {
                    Some(next) => RefState {
                        count: next,
                        status: RefStatus::Active,
                    },
                    None => RefState {
                        count: state.count,
                        status: RefStatus::Unknown,
                    },
                }
            }
        }
        RefOp::Drop => {
            if state.count == 0 {
                RefState {
                    count: 0,
                    status: RefStatus::Underflow,
                }
            } else {
                RefState {
                    count: state.count - 1,
                    status: RefStatus::Active,
                }
            }
        }
        RefOp::UnknownOp => RefState {
            count: state.count,
            status: RefStatus::Unknown,
        },
    }
}

/// Replay a sequence of operations from `initial`.
pub fn replay(initial: RefState, ops: &[RefOp]) -> RefState {
    ops.iter().copied().fold(initial, step)
}

/// Returns `true` iff `op` is a valid drop that discharges the final reference (`1 -> 0`).
pub const fn is_final_release(state: RefState, op: RefOp) -> bool {
    matches!(
        (state.status, op, state.count),
        (RefStatus::Active, RefOp::Drop, 1)
    )
}

/// Classify the handle state at function exit.
pub const fn exit_outcome(state: RefState) -> ExitOutcome {
    match state.status {
        RefStatus::Active => {
            if state.count == 0 {
                ExitOutcome::Safe
            } else {
                ExitOutcome::Leak(state.count)
            }
        }
        RefStatus::Underflow => ExitOutcome::DoubleDrop,
        RefStatus::InvalidAcquire => ExitOutcome::AcquireAfterRelease,
        RefStatus::Unknown => ExitOutcome::Unknown,
    }
}

/// Fail-closed exit verdict.
pub const fn exit_verdict(state: RefState) -> Verdict {
    match exit_outcome(state) {
        ExitOutcome::Safe => Verdict::Safe,
        ExitOutcome::Leak(_) | ExitOutcome::DoubleDrop | ExitOutcome::AcquireAfterRelease => {
            Verdict::Unsafe
        }
        ExitOutcome::Unknown => Verdict::Unknown,
    }
}

/// Decision-table row mirrored with `QCore.IntrusiveRefcountAcquire.decisionVectors`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecisionVector {
    pub initial_count: usize,
    pub ops: &'static [RefOp],
    pub expected_count: usize,
    pub expected_outcome: ExitOutcome,
    pub expected_verdict: Verdict,
}

/// Shared decision vectors matching `QCore.IntrusiveRefcountAcquire.decisionVectors`.
pub const DECISION_VECTORS: &[DecisionVector] = &[
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::Safe,
        expected_verdict: Verdict::Safe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Acquire, RefOp::Drop, RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::Safe,
        expected_verdict: Verdict::Safe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[
            RefOp::Acquire,
            RefOp::Acquire,
            RefOp::Drop,
            RefOp::Drop,
            RefOp::Drop,
        ],
        expected_count: 0,
        expected_outcome: ExitOutcome::Safe,
        expected_verdict: Verdict::Safe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Acquire, RefOp::Drop],
        expected_count: 1,
        expected_outcome: ExitOutcome::Leak(1),
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Acquire],
        expected_count: 2,
        expected_outcome: ExitOutcome::Leak(2),
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[],
        expected_count: 1,
        expected_outcome: ExitOutcome::Leak(1),
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 0,
        ops: &[RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::DoubleDrop,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Drop, RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::DoubleDrop,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Acquire, RefOp::Drop, RefOp::Drop, RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::DoubleDrop,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 0,
        ops: &[RefOp::Acquire],
        expected_count: 0,
        expected_outcome: ExitOutcome::AcquireAfterRelease,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Drop, RefOp::Acquire],
        expected_count: 0,
        expected_outcome: ExitOutcome::AcquireAfterRelease,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Drop, RefOp::Acquire, RefOp::Drop],
        expected_count: 0,
        expected_outcome: ExitOutcome::AcquireAfterRelease,
        expected_verdict: Verdict::Unsafe,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::UnknownOp, RefOp::Drop],
        expected_count: 1,
        expected_outcome: ExitOutcome::Unknown,
        expected_verdict: Verdict::Unknown,
    },
    DecisionVector {
        initial_count: 1,
        ops: &[RefOp::Acquire, RefOp::UnknownOp, RefOp::Drop, RefOp::Drop],
        expected_count: 2,
        expected_outcome: ExitOutcome::Unknown,
        expected_verdict: Verdict::Unknown,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bare_and_full_clauses() {
        let names = ["ctx", "block"];
        let types = ["ptr<const, u8>", "ptr<mut, u8>"];

        assert_eq!(
            parse_refcount_acquire_clause("resource_reference_acquired(block)", &names, &types),
            Ok(RefcountAcquireClause { param_index: 1 })
        );
        assert_eq!(
            parse_refcount_acquire_clause(
                "  ensures   normal   resource_reference_acquired( ctx ) ; ",
                &names,
                &types
            ),
            Ok(RefcountAcquireClause { param_index: 0 })
        );
    }

    #[test]
    fn parse_accepts_c_depth_one_pointer_type() {
        let names = ["record"];
        let types = ["struct flb_mp_chunk_record *"];

        assert_eq!(
            parse_refcount_acquire_clause(
                "ensures normal resource_reference_acquired(record);",
                &names,
                &types
            ),
            Ok(RefcountAcquireClause { param_index: 0 })
        );
    }

    #[test]
    fn parse_rejects_extra_args_and_wrong_predicate() {
        let names = ["p"];
        let types = ["ptr<mut, u8>"];

        assert!(
            parse_refcount_acquire_clause(
                "resource_reference_acquired(p, nullable)",
                &names,
                &types
            )
            .is_err()
        );
        assert!(
            parse_refcount_acquire_clause("resource_reference_dropped(p)", &names, &types).is_err()
        );
        assert!(
            parse_refcount_acquire_clause("resource_reference_acquired()", &names, &types).is_err()
        );
        assert!(
            parse_refcount_acquire_clause(
                "ensures exceptional resource_reference_acquired(p);",
                &names,
                &types
            )
            .is_err()
        );
    }

    #[test]
    fn parse_rejects_unknown_param_and_bad_types() {
        let names = ["n", "pp", "qpp"];
        let types = ["i32", "void **", "ptr<mut, ptr<mut, u8>>"];

        assert!(
            parse_refcount_acquire_clause("resource_reference_acquired(missing)", &names, &types)
                .is_err()
        );
        assert!(
            parse_refcount_acquire_clause("resource_reference_acquired(n)", &names, &types)
                .is_err()
        );
        assert!(
            parse_refcount_acquire_clause("resource_reference_acquired(pp)", &names, &types)
                .is_err()
        );
        assert!(
            parse_refcount_acquire_clause("resource_reference_acquired(qpp)", &names, &types)
                .is_err()
        );
        assert!(
            parse_refcount_acquire_clause(
                "resource_reference_acquired(n)",
                &["n"],
                &["i32", "ptr<mut, u8>"]
            )
            .is_err()
        );
    }

    #[test]
    fn acquire_requires_live_handle_and_increments_count() {
        let s1 = step(RefState::initial(), RefOp::Acquire);
        assert_eq!(s1, RefState::active(2));

        let s2 = step(s1, RefOp::Acquire);
        assert_eq!(s2, RefState::active(3));

        let dead = step(RefState::active(0), RefOp::Acquire);
        assert_eq!(
            dead,
            RefState {
                count: 0,
                status: RefStatus::InvalidAcquire
            }
        );
        assert_eq!(exit_outcome(dead), ExitOutcome::AcquireAfterRelease);
        assert_eq!(exit_verdict(dead), Verdict::Unsafe);
    }

    #[test]
    fn acquire_then_two_drops_discharges_cleanly() {
        let final_state = replay(
            RefState::initial(),
            &[RefOp::Acquire, RefOp::Drop, RefOp::Drop],
        );
        assert_eq!(final_state, RefState::active(0));
        assert_eq!(exit_outcome(final_state), ExitOutcome::Safe);
        assert_eq!(exit_verdict(final_state), Verdict::Safe);
    }

    #[test]
    fn acquire_then_one_drop_leaks_and_is_refused() {
        let final_state = replay(RefState::initial(), &[RefOp::Acquire, RefOp::Drop]);
        assert_eq!(final_state, RefState::active(1));
        assert_eq!(exit_outcome(final_state), ExitOutcome::Leak(1));
        assert_eq!(exit_verdict(final_state), Verdict::Unsafe);
    }

    #[test]
    fn drop_on_zero_is_refused_as_unsafe() {
        let underflow = step(RefState::active(0), RefOp::Drop);
        assert_eq!(
            underflow,
            RefState {
                count: 0,
                status: RefStatus::Underflow
            }
        );
        assert_eq!(exit_outcome(underflow), ExitOutcome::DoubleDrop);
        assert_eq!(exit_verdict(underflow), Verdict::Unsafe);
    }

    #[test]
    fn final_release_predicate_matches_zero_transition() {
        assert!(is_final_release(RefState::active(1), RefOp::Drop));
        assert!(!is_final_release(RefState::active(2), RefOp::Drop));
        assert!(!is_final_release(RefState::active(0), RefOp::Drop));
        assert!(!is_final_release(RefState::active(1), RefOp::Acquire));
        assert!(!is_final_release(
            RefState {
                count: 1,
                status: RefStatus::Unknown
            },
            RefOp::Drop
        ));
    }

    #[test]
    fn lean_decision_vectors_all_hold() {
        for (idx, vec) in DECISION_VECTORS.iter().enumerate() {
            let final_state = replay(RefState::active(vec.initial_count), vec.ops);
            assert_eq!(
                final_state.count, vec.expected_count,
                "vector {idx}: count mismatch"
            );
            assert_eq!(
                exit_outcome(final_state),
                vec.expected_outcome,
                "vector {idx}: outcome mismatch"
            );
            assert_eq!(
                exit_verdict(final_state),
                vec.expected_verdict,
                "vector {idx}: verdict mismatch"
            );
        }
    }
}
