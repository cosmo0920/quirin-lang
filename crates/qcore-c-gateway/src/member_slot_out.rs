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

//! Member-slot out-parameter admission (`MEMBER-EFFECT-STORES`, Card U5).
//!
//! Models storing a callee's `resource_out` allocation into a struct member
//! slot `&obj->field` (as in `cmt_mpack_consume_string_tag(..., &opts->description)`
//! and `rd_kafka_gzip_compress(..., &ciov->iov_base)`).
//!
//! Mirrors `QCore.MemberSlotOutParam`:
//! - Admits transfer to `obj` (`Safe`, no orphan local obligation) iff `obj` is
//!   live and `field` is `Uninit` or `Null` prior to the call.
//! - Refuses writing into an `Owned` field as `OverwriteLeak` (`Unsafe`).
//! - Refuses writing through a `Released` object as `UseAfterRelease` (`Unsafe`).
//! - Refuses any `Unknown` object liveness or field state fail-closed (`Unknown`,
//!   never assuming `NULL` or liveness).

/// Liveness state of the owning struct object `obj` at the call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjState {
    Live,
    Released,
    Unknown,
}

/// Custody state of the member slot `obj->field` immediately before the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberSlotState {
    Uninit,
    Null,
    Owned,
    Unknown,
}

/// Verdict class associated with a member-slot out-parameter decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberOutVerdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Decision of the `MEMBER-EFFECT-STORES` gate for `&obj->field`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberOutOutcome {
    /// Ownership transfers to `obj` (discharged by `obj`'s destructor); no
    /// orphan local obligation is created.
    TransferToObj,
    /// Refused (`Unsafe`): `obj->field` already holds an owned allocation and
    /// overwriting it without prior release leaks it.
    OverwriteLeak,
    /// Refused (`Unsafe`): `obj` has already been released/destroyed.
    UseAfterRelease,
    /// Refused fail-closed (`Unknown`): `obj->field` prior state is unknown.
    FieldStateUnknown,
    /// Refused fail-closed (`Unknown`): `obj` liveness is unknown.
    ObjLivenessUnknown,
}

impl MemberOutOutcome {
    /// Maps a gate outcome to its verdict class (`QCore.MemberSlotOutParam.verdictOf`).
    #[must_use]
    pub const fn verdict(self) -> MemberOutVerdict {
        match self {
            Self::TransferToObj => MemberOutVerdict::Safe,
            Self::OverwriteLeak | Self::UseAfterRelease => MemberOutVerdict::Unsafe,
            Self::FieldStateUnknown | Self::ObjLivenessUnknown => MemberOutVerdict::Unknown,
        }
    }

    /// Stable machine-readable diagnostic reason for non-`Safe` outcomes.
    #[must_use]
    pub const fn refusal_code(self) -> Option<&'static str> {
        match self {
            Self::TransferToObj => None,
            Self::OverwriteLeak => Some("member-slot-overwrite-leak"),
            Self::UseAfterRelease => Some("member-slot-use-after-release"),
            Self::FieldStateUnknown => Some("member-slot-state-unknown"),
            Self::ObjLivenessUnknown => Some("member-slot-obj-liveness-unknown"),
        }
    }
}

/// Evaluates storing a callee's `resource_out` allocation into `&obj->field`.
///
/// Mirrors `QCore.MemberSlotOutParam.evaluate`.
#[must_use]
pub const fn evaluate_member_slot_out(obj: ObjState, field: MemberSlotState) -> MemberOutOutcome {
    match obj {
        ObjState::Released => MemberOutOutcome::UseAfterRelease,
        ObjState::Unknown => MemberOutOutcome::ObjLivenessUnknown,
        ObjState::Live => match field {
            MemberSlotState::Uninit | MemberSlotState::Null => MemberOutOutcome::TransferToObj,
            MemberSlotState::Owned => MemberOutOutcome::OverwriteLeak,
            MemberSlotState::Unknown => MemberOutOutcome::FieldStateUnknown,
        },
    }
}

/// One row of the shared Rust/Lean decision table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecisionVector {
    pub obj: ObjState,
    pub field: MemberSlotState,
    pub expected: MemberOutOutcome,
    pub verdict: MemberOutVerdict,
}

/// Exhaustive 12-entry decision table shared with
/// `QCore.MemberSlotOutParam.decisionVectors`.
pub const DECISION_VECTORS: [DecisionVector; 12] = [
    DecisionVector {
        obj: ObjState::Live,
        field: MemberSlotState::Uninit,
        expected: MemberOutOutcome::TransferToObj,
        verdict: MemberOutVerdict::Safe,
    },
    DecisionVector {
        obj: ObjState::Live,
        field: MemberSlotState::Null,
        expected: MemberOutOutcome::TransferToObj,
        verdict: MemberOutVerdict::Safe,
    },
    DecisionVector {
        obj: ObjState::Live,
        field: MemberSlotState::Owned,
        expected: MemberOutOutcome::OverwriteLeak,
        verdict: MemberOutVerdict::Unsafe,
    },
    DecisionVector {
        obj: ObjState::Live,
        field: MemberSlotState::Unknown,
        expected: MemberOutOutcome::FieldStateUnknown,
        verdict: MemberOutVerdict::Unknown,
    },
    DecisionVector {
        obj: ObjState::Released,
        field: MemberSlotState::Uninit,
        expected: MemberOutOutcome::UseAfterRelease,
        verdict: MemberOutVerdict::Unsafe,
    },
    DecisionVector {
        obj: ObjState::Released,
        field: MemberSlotState::Null,
        expected: MemberOutOutcome::UseAfterRelease,
        verdict: MemberOutVerdict::Unsafe,
    },
    DecisionVector {
        obj: ObjState::Released,
        field: MemberSlotState::Owned,
        expected: MemberOutOutcome::UseAfterRelease,
        verdict: MemberOutVerdict::Unsafe,
    },
    DecisionVector {
        obj: ObjState::Released,
        field: MemberSlotState::Unknown,
        expected: MemberOutOutcome::UseAfterRelease,
        verdict: MemberOutVerdict::Unsafe,
    },
    DecisionVector {
        obj: ObjState::Unknown,
        field: MemberSlotState::Uninit,
        expected: MemberOutOutcome::ObjLivenessUnknown,
        verdict: MemberOutVerdict::Unknown,
    },
    DecisionVector {
        obj: ObjState::Unknown,
        field: MemberSlotState::Null,
        expected: MemberOutOutcome::ObjLivenessUnknown,
        verdict: MemberOutVerdict::Unknown,
    },
    DecisionVector {
        obj: ObjState::Unknown,
        field: MemberSlotState::Owned,
        expected: MemberOutOutcome::ObjLivenessUnknown,
        verdict: MemberOutVerdict::Unknown,
    },
    DecisionVector {
        obj: ObjState::Unknown,
        field: MemberSlotState::Unknown,
        expected: MemberOutOutcome::ObjLivenessUnknown,
        verdict: MemberOutVerdict::Unknown,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_match_lean_model() {
        for vector in DECISION_VECTORS {
            let actual = evaluate_member_slot_out(vector.obj, vector.field);
            assert_eq!(
                actual, vector.expected,
                "mismatch for ({:?}, {:?})",
                vector.obj, vector.field
            );
            assert_eq!(
                actual.verdict(),
                vector.verdict,
                "verdict mismatch for ({:?}, {:?})",
                vector.obj,
                vector.field
            );
        }
    }

    #[test]
    fn safe_iff_live_and_uninit_or_null() {
        let objs = [ObjState::Live, ObjState::Released, ObjState::Unknown];
        let fields = [
            MemberSlotState::Uninit,
            MemberSlotState::Null,
            MemberSlotState::Owned,
            MemberSlotState::Unknown,
        ];
        for obj in objs {
            for field in fields {
                let outcome = evaluate_member_slot_out(obj, field);
                let is_safe = outcome.verdict() == MemberOutVerdict::Safe;
                let expected_safe = obj == ObjState::Live
                    && matches!(field, MemberSlotState::Uninit | MemberSlotState::Null);
                assert_eq!(is_safe, expected_safe, "for ({obj:?}, {field:?})");
                assert_eq!(outcome.refusal_code().is_none(), expected_safe);
            }
        }
    }

    #[test]
    fn owned_field_refused_as_overwrite_leak() {
        let outcome = evaluate_member_slot_out(ObjState::Live, MemberSlotState::Owned);
        assert_eq!(outcome, MemberOutOutcome::OverwriteLeak);
        assert_eq!(outcome.verdict(), MemberOutVerdict::Unsafe);
        assert_eq!(outcome.refusal_code(), Some("member-slot-overwrite-leak"));
    }

    #[test]
    fn unknown_field_refused_fail_closed() {
        let outcome = evaluate_member_slot_out(ObjState::Live, MemberSlotState::Unknown);
        assert_eq!(outcome, MemberOutOutcome::FieldStateUnknown);
        assert_eq!(outcome.verdict(), MemberOutVerdict::Unknown);
        assert_eq!(outcome.refusal_code(), Some("member-slot-state-unknown"));
    }

    #[test]
    fn released_object_always_use_after_release() {
        for field in [
            MemberSlotState::Uninit,
            MemberSlotState::Null,
            MemberSlotState::Owned,
            MemberSlotState::Unknown,
        ] {
            let outcome = evaluate_member_slot_out(ObjState::Released, field);
            assert_eq!(outcome, MemberOutOutcome::UseAfterRelease);
            assert_eq!(outcome.verdict(), MemberOutVerdict::Unsafe);
            assert_eq!(
                outcome.refusal_code(),
                Some("member-slot-use-after-release")
            );
        }
    }

    #[test]
    fn unknown_object_always_fail_closed() {
        for field in [
            MemberSlotState::Uninit,
            MemberSlotState::Null,
            MemberSlotState::Owned,
            MemberSlotState::Unknown,
        ] {
            let outcome = evaluate_member_slot_out(ObjState::Unknown, field);
            assert_eq!(outcome, MemberOutOutcome::ObjLivenessUnknown);
            assert_eq!(outcome.verdict(), MemberOutVerdict::Unknown);
            assert_eq!(
                outcome.refusal_code(),
                Some("member-slot-obj-liveness-unknown")
            );
        }
    }
}
