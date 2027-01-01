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

//! Card **W44-CONDITION-CALL-ASSIGNMENT**: admission predicate for condition-call
//! assignments `(DEST = CALL(...))` in branch/loop/switch controlling expressions.
//!
//! Extends the plain-local rule of `legacy_condition_desugar.rs` to admit
//! additional non-custody destinations for **resource-free** call results only:
//!
//! * a declared scalar, single-level pointer, or opaque (`void *` / typedef)
//!   automatic local ([`DestinationKind::Local`]);
//! * a non-custody scalar or pointer formal parameter
//!   ([`DestinationKind::NonCustodyFormal`]) — never protected, fixed, or `Out`;
//! * a typed scalar dereference `*out` ([`DestinationKind::TypedScalarDeref`])
//!   or typed scalar struct member `p->f` / `s.f` / `(&s)->f`
//!   ([`DestinationKind::TypedScalarMember`]), strictly for `ResourceReturnMode::None`
//!   call results.
//!
//! Custody/owned call results into non-local destinations, descriptor names
//! outside their own sentinel split, custody formals, union/untyped/pointer-member
//! destinations, and destinations re-read in the same operand stay strictly
//! fail-closed.
//!
//! Lean companion: `proof/QCore/ConditionCallAssignment.lean`.

use crate::call_instantiation::ResultClass;

/// Classification of the left-hand side `DEST` of `(DEST = CALL(...))`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DestinationKind {
    /// Declared scalar, single-level pointer, or opaque (`void *` / typedef)
    /// automatic local (non-formal, non-descriptor).
    Local,
    /// Declared scalar or pointer formal parameter that is not protected,
    /// fixed, own-out, or a descriptor name.
    NonCustodyFormal,
    /// Typed scalar dereference `*out` where `out` is a declared single-level
    /// scalar pointer (not an own-out formal or descriptor).
    TypedScalarDeref,
    /// Typed scalar member of a complete, unambiguous, non-union struct
    /// (`p->f`, `s.f`, `(&s)->f`, `p[i].f`, etc.).
    TypedScalarMember,
    /// A formal parameter that is protected, fixed, or own-out.
    CustodyFormal,
    /// A tracked descriptor name, or a destination mentioning one.
    Descriptor,
    /// A union member, pointer member, untyped/undeclared destination, or
    /// unsupported assignment shape.
    UnionOrUntyped,
}

/// Admission decision for one `(DEST = CALL(...))` condition operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Admit as a local binding (existing route, including CG04 split).
    AdmitLocal,
    /// Admit as a non-custody formal binding (resource-free call results only).
    AdmitFormal,
    /// Admit as a checked scalar store after a `ResultClass::None` call;
    /// the residual replaces the assignment group with a neutral scalar literal.
    AdmitScalarStore,
    /// Refuse: malformed, union, pointer-member, or untyped destination.
    RefuseShape,
    /// Refuse: custody formal, descriptor outside sentinel split, or re-read
    /// in the same operand (unsequenced).
    RefuseDestination,
    /// Refuse: custody/owned (or non-scalar) call result for this destination.
    RefuseCustodyResult,
}

impl Decision {
    #[cfg(test)]
    pub(crate) const fn is_admitted(self) -> bool {
        matches!(
            self,
            Self::AdmitLocal | Self::AdmitFormal | Self::AdmitScalarStore
        )
    }
}

/// Decide whether `(DEST = CALL(...))` is admitted for the given destination
/// kind, call result class, split status, and operand re-read flag.
///
/// Mirrors `QCore.ConditionCallAssignment.decide` row for row.
pub(crate) fn decide(
    destination: DestinationKind,
    result: ResultClass,
    has_split: bool,
    sentinel_split: bool,
    reread_in_operand: bool,
) -> Decision {
    if matches!(destination, DestinationKind::UnionOrUntyped) {
        return Decision::RefuseShape;
    }
    if reread_in_operand {
        return Decision::RefuseDestination;
    }
    match destination {
        DestinationKind::UnionOrUntyped => Decision::RefuseShape,
        DestinationKind::CustodyFormal => Decision::RefuseDestination,
        DestinationKind::Descriptor => {
            if sentinel_split && !result.resource_free() {
                Decision::AdmitLocal
            } else {
                Decision::RefuseDestination
            }
        }
        DestinationKind::Local => {
            if result.resource_free() || has_split {
                Decision::AdmitLocal
            } else {
                Decision::RefuseCustodyResult
            }
        }
        DestinationKind::NonCustodyFormal => {
            if result.resource_free() {
                Decision::AdmitFormal
            } else {
                Decision::RefuseCustodyResult
            }
        }
        DestinationKind::TypedScalarDeref | DestinationKind::TypedScalarMember => {
            if matches!(result, ResultClass::None) {
                Decision::AdmitScalarStore
            } else {
                Decision::RefuseCustodyResult
            }
        }
    }
}

/// Shared decision vector table checked against `QCore.ConditionCallAssignment.vectors`.
#[cfg(test)]
pub(crate) const VECTORS: &[(DestinationKind, ResultClass, bool, bool, bool, Decision)] = &[
    // Plain / opaque locals
    (
        DestinationKind::Local,
        ResultClass::None,
        false,
        false,
        false,
        Decision::AdmitLocal,
    ),
    (
        DestinationKind::Local,
        ResultClass::Derived,
        false,
        false,
        false,
        Decision::AdmitLocal,
    ),
    (
        DestinationKind::Local,
        ResultClass::Owned,
        true,
        false,
        false,
        Decision::AdmitLocal,
    ),
    (
        DestinationKind::Local,
        ResultClass::Owned,
        false,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::Local,
        ResultClass::None,
        false,
        false,
        true,
        Decision::RefuseDestination,
    ),
    // Non-custody formals: resource-free only, never owned, never re-read
    (
        DestinationKind::NonCustodyFormal,
        ResultClass::None,
        false,
        false,
        false,
        Decision::AdmitFormal,
    ),
    (
        DestinationKind::NonCustodyFormal,
        ResultClass::Derived,
        false,
        false,
        false,
        Decision::AdmitFormal,
    ),
    (
        DestinationKind::NonCustodyFormal,
        ResultClass::Owned,
        true,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::NonCustodyFormal,
        ResultClass::Reallocated,
        true,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::NonCustodyFormal,
        ResultClass::None,
        false,
        false,
        true,
        Decision::RefuseDestination,
    ),
    // Typed scalar deref & member: strictly ResultClass::None, never Derived/Owned, never re-read
    (
        DestinationKind::TypedScalarDeref,
        ResultClass::None,
        false,
        false,
        false,
        Decision::AdmitScalarStore,
    ),
    (
        DestinationKind::TypedScalarDeref,
        ResultClass::Derived,
        false,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::TypedScalarDeref,
        ResultClass::Owned,
        true,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::TypedScalarDeref,
        ResultClass::None,
        false,
        false,
        true,
        Decision::RefuseDestination,
    ),
    (
        DestinationKind::TypedScalarMember,
        ResultClass::None,
        false,
        false,
        false,
        Decision::AdmitScalarStore,
    ),
    (
        DestinationKind::TypedScalarMember,
        ResultClass::Derived,
        false,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::TypedScalarMember,
        ResultClass::Owned,
        true,
        false,
        false,
        Decision::RefuseCustodyResult,
    ),
    (
        DestinationKind::TypedScalarMember,
        ResultClass::None,
        false,
        false,
        true,
        Decision::RefuseDestination,
    ),
    // Fail-closed destinations
    (
        DestinationKind::CustodyFormal,
        ResultClass::None,
        false,
        false,
        false,
        Decision::RefuseDestination,
    ),
    (
        DestinationKind::Descriptor,
        ResultClass::None,
        false,
        false,
        false,
        Decision::RefuseDestination,
    ),
    (
        DestinationKind::Descriptor,
        ResultClass::Owned,
        true,
        true,
        false,
        Decision::AdmitLocal,
    ),
    (
        DestinationKind::UnionOrUntyped,
        ResultClass::None,
        false,
        false,
        false,
        Decision::RefuseShape,
    ),
];

#[cfg(test)]
mod tests {
    use super::{Decision, DestinationKind, VECTORS, decide};
    use crate::call_instantiation::ResultClass;

    #[test]
    fn shared_decision_vectors_hold() {
        for &(dest, result, has_split, sentinel_split, reread, expected) in VECTORS {
            assert_eq!(
                decide(dest, result, has_split, sentinel_split, reread),
                expected,
                "dest={dest:?} result={result:?} split={has_split} sentinel={sentinel_split} reread={reread}"
            );
        }
    }

    #[test]
    fn reread_and_fail_closed_destinations_never_admit() {
        let all_dests = [
            DestinationKind::Local,
            DestinationKind::NonCustodyFormal,
            DestinationKind::TypedScalarDeref,
            DestinationKind::TypedScalarMember,
            DestinationKind::CustodyFormal,
            DestinationKind::Descriptor,
            DestinationKind::UnionOrUntyped,
        ];
        let all_results = [
            ResultClass::None,
            ResultClass::Derived,
            ResultClass::Owned,
            ResultClass::Reallocated,
            ResultClass::Removed,
            ResultClass::ArenaOrOwned,
        ];
        for dest in all_dests {
            for result in all_results {
                for has_split in [false, true] {
                    for sentinel_split in [false, true] {
                        assert!(
                            !decide(dest, result, has_split, sentinel_split, true).is_admitted()
                        );
                        if matches!(
                            dest,
                            DestinationKind::CustodyFormal | DestinationKind::UnionOrUntyped
                        ) {
                            assert!(
                                !decide(dest, result, has_split, sentinel_split, false)
                                    .is_admitted()
                            );
                        }
                        if matches!(
                            dest,
                            DestinationKind::TypedScalarDeref | DestinationKind::TypedScalarMember
                        ) && result != ResultClass::None
                        {
                            assert_eq!(
                                decide(dest, result, has_split, sentinel_split, false),
                                Decision::RefuseCustodyResult
                            );
                        }
                    }
                }
            }
        }
    }
}
