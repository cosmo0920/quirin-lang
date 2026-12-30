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

//! Card **FQ-25** (follow-up OWNED-NULLABLE-NULL-CONSTANT-ACTUAL, gateway rule
//! 122): a null pointer constant at a `resource_owned(p, nullable)` position
//! designates no object.
//!
//! Contract specification §C04.2: `resource_owned(p, n)` requires live
//! tracked custody at `p` "unless modeled NULL under `nullable`", and the
//! caller keeps that custody. The flow's `Owned` check reads only a place
//! actual, so `onig_search(reg, s, e, s, e, 0, 0)` was refused "arguments do
//! not match resource contract" although its region position is nullable.
//!
//! ## The reading
//!
//! A position is read as **no object** when, and only when:
//!
//! 1. it is declared `resource_owned(p, nullable)` (never `nonnull`, never
//!    another mode);
//! 2. it is a heap position that no other clause of the declaration names:
//!    no resource kind (a `descriptor` position's `0` is a descriptor), not the
//!    parameter of a reallocated, removed or derived result, not the owner of
//!    a stored or removed position, no container, counted-user, link,
//!    link-precondition, confined-write, interior or failure-use clause;
//! 3. the callee is a declaration of the plain function map under its own
//!    name: a minted callee (a retaining declaration's custody contract, a
//!    disposition class, a hold) keeps its positions, since clauses outside
//!    [`ResourceFunctionContract`] may name them (the classifier's guard);
//! 4. its actual is one of §C04.5.1's structural spellings of the pointer
//!    literal `0` (`0`, an integer suffix, matched parentheses, the exact
//!    `(void *)` cast: [`null_pointer_constant_spelling`]), which C11
//!    6.3.2.3p3 makes a null pointer constant at a pointer parameter. Every
//!    other spelling (`NULL` unexpanded, `(char *) 0`, `0x0`, a variable that
//!    may be null) is read as before.
//!
//! Such a position checks nothing and moves nothing: the classifier reads it
//! as `resource_borrowed` with no place ([`borrowed_at`]), exactly what card
//! CURRENT-CONTEXT-NEW-TRIAGE's static-held positions do. Every other
//! position keeps its old check, so the reading is a strict widening of the
//! old admission and never reaches a refusal it did not replace.
//!
//! Lean parity: `proof/QCore/OwnedNullableNullConstant.lean`
//! (`AuditOwnedNullableNullConstant.lean`), bound by
//! `tests/vectors/owned_null_constant.vectors.json`.
//!
//! [`null_pointer_constant_spelling`]: crate::legacy_c::literal_premise::null_pointer_constant_spelling

use qcore_schemas::contract::{
    ContainerEffect, ResourceCarrier, ResourceFunctionContract, ResourceParameterMode,
    ResourceReturnMode,
};

/// The declared mode of a position, as the reading classes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionMode {
    /// `resource_owned(p, nullable)`.
    OwnedNullable,
    /// `resource_owned(p, nonnull)`.
    OwnedNonnull,
    /// Every other mode.
    OtherMode,
}

/// The actual, as the structural recogniser classes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActualClass {
    /// A §C04.5.1 spelling of the pointer literal `0`.
    NullConstant,
    /// Anything else.
    Other,
}

/// How the position is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The actual designates no object: the position checks nothing.
    NoObject,
    /// The position is read as before this card.
    AsBefore,
}

/// One position: its mode, whether a kind or another clause names it, and
/// the actual's class (`PositionInput` of the Lean module).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PositionInput {
    pub mode: PositionMode,
    pub named: bool,
    pub actual: ActualClass,
}

/// `readPosition` of `QCore.OwnedNullableNullConstant`.
#[must_use]
pub fn read_position(input: PositionInput) -> Reading {
    match input {
        PositionInput {
            mode: PositionMode::OwnedNullable,
            named: false,
            actual: ActualClass::NullConstant,
        } => Reading::NoObject,
        _ => Reading::AsBefore,
    }
}

/// The class of the declared mode at `index`.
#[must_use]
pub fn position_mode(contract: &ResourceFunctionContract, index: usize) -> PositionMode {
    match contract.parameters.get(index) {
        Some(ResourceParameterMode::Owned { nullable: true }) => PositionMode::OwnedNullable,
        Some(ResourceParameterMode::Owned { nullable: false }) => PositionMode::OwnedNonnull,
        _ => PositionMode::OtherMode,
    }
}

/// Whether a resource kind or any clause other than the position's own
/// custody mode names `index`. Unknown means named: a clause this list does
/// not know of cannot make a position plain.
#[must_use]
pub fn named_elsewhere(contract: &ResourceFunctionContract, index: usize) -> bool {
    let result = match contract.result {
        ResourceReturnMode::Removed { parameter, .. }
        | ResourceReturnMode::Reallocated { parameter, .. }
        | ResourceReturnMode::Derived { parameter, .. }
        | ResourceReturnMode::ArenaOrOwned {
            arena_param: parameter,
            ..
        } => parameter == index,
        ResourceReturnMode::None | ResourceReturnMode::Owned { .. } => false,
    };
    let owner = contract.parameters.iter().any(|mode| {
        matches!(
            mode,
            ResourceParameterMode::Stored { owner_parameter, .. }
                | ResourceParameterMode::Removed { owner_parameter, .. }
                if *owner_parameter == index
        )
    });
    let container = contract.container_effects.iter().any(|(position, effect)| {
        *position == index
            || matches!(effect, ContainerEffect::Published { container_parameter }
                if *container_parameter == index)
    });
    let users = &contract.counted_users;
    result
        || owner
        || container
        // Non-pointer kinds (integer `descriptor` where `0` is a valid fd, and
        // in-place storage kinds) do not have NULL as their absent sentinel;
        // pointer-carried kinds (`onigmo_region`, `stream`, `addrinfo`, ...)
        // do, so a null pointer constant at `resource_owned(p, nullable)`
        // designates no object.
        || contract
            .parameter_kinds
            .get(&index)
            .is_some_and(|kind| !matches!(kind.carrier(), ResourceCarrier::Pointer))
        || users.effects.contains_key(&index)
        || users.exits.iter().any(|exit| exit.parameter == index)
        || contract.link_members.contains_key(&index)
        || contract.link_preconditions.contains_key(&index)
        || contract.failure_uses.contains(&index)
        || contract.confined_writes.contains(&index)
        || contract
            .interior_limited
            .iter()
            .any(|effect| effect.parameter() == index)
}

/// The positions of one call read as no object, in order. `raw` is the call's
/// actuals as spelled; with none, no position is.
#[must_use]
pub fn null_positions(
    contract: &ResourceFunctionContract,
    raw: Option<&[&[&str]]>,
    is_null_constant: impl Fn(&[&str]) -> bool,
) -> Vec<usize> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    (0..contract.parameters.len())
        .filter(|&index| {
            let Some(actual) = raw.get(index) else {
                return false;
            };
            let input = PositionInput {
                mode: position_mode(contract, index),
                named: named_elsewhere(contract, index),
                actual: if is_null_constant(actual) {
                    ActualClass::NullConstant
                } else {
                    ActualClass::Other
                },
            };
            read_position(input) == Reading::NoObject
        })
        .collect()
}

/// The contract with each of `positions` read as `resource_borrowed`.
#[must_use]
pub fn borrowed_at(
    mut contract: ResourceFunctionContract,
    positions: &[usize],
) -> ResourceFunctionContract {
    for &position in positions {
        contract.parameters[position] = ResourceParameterMode::Borrowed;
    }
    contract
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::decision_vectors;
    use crate::legacy_c::literal_premise::null_pointer_constant_spelling;
    use qcore_schemas::contract::{ResourceKind, UserEffect, UserOperation};

    fn parse_mode(name: &str) -> PositionMode {
        match name {
            "ownedNullable" => PositionMode::OwnedNullable,
            "ownedNonnull" => PositionMode::OwnedNonnull,
            "otherMode" => PositionMode::OtherMode,
            other => panic!("unknown PositionMode `{other}`"),
        }
    }

    fn parse_actual(name: &str) -> ActualClass {
        match name {
            "nullConstant" => ActualClass::NullConstant,
            "other" => ActualClass::Other,
            other => panic!("unknown ActualClass `{other}`"),
        }
    }

    fn parse_reading(name: &str) -> Reading {
        match name {
            "noObject" => Reading::NoObject,
            "asBefore" => Reading::AsBefore,
            other => panic!("unknown Reading `{other}`"),
        }
    }

    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/owned_null_constant.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "position",
            |row| {
                read_position(PositionInput {
                    mode: parse_mode(row.str("mode")),
                    named: row.bool("named"),
                    actual: parse_actual(row.str("actual")),
                })
            },
            |row| parse_reading(row.expected_str()),
        );
        assert_eq!(rows.len(), 7);
        harness.finish();
    }

    fn contract(parameters: Vec<ResourceParameterMode>) -> ResourceFunctionContract {
        ResourceFunctionContract {
            parameters,
            ..ResourceFunctionContract::default()
        }
    }

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    fn positions(contract: &ResourceFunctionContract, actuals: &[&str]) -> Vec<usize> {
        let spelled = actuals.iter().map(|a| words(a)).collect::<Vec<_>>();
        let raw = spelled.iter().map(Vec::as_slice).collect::<Vec<_>>();
        null_positions(contract, Some(&raw), null_pointer_constant_spelling)
    }

    const NULLABLE: ResourceParameterMode = ResourceParameterMode::Owned { nullable: true };
    const NONNULL: ResourceParameterMode = ResourceParameterMode::Owned { nullable: false };

    /// The §C04.5.1 spellings are read as no object at a plain nullable
    /// owned position; every other spelling is not.
    #[test]
    fn the_spellings_at_a_plain_nullable_position() {
        let declared = contract(vec![NONNULL, NULLABLE]);
        for spelling in [
            "0",
            "0L",
            "0UL",
            "( 0 )",
            "( void * ) 0",
            "( ( void * ) 0 )",
            "( void * ) ( 0 )",
            "( void * ) 0L",
        ] {
            assert_eq!(positions(&declared, &["r", spelling]), [1], "{spelling}");
        }
        for spelling in [
            "region",
            "NULL",
            "( char * ) 0",
            "( const void * ) 0",
            "( void * ) 1",
            "( void * ) p",
            "0x0",
            "00",
            "0 + 0",
            "- 0",
            "1",
            "f ( )",
        ] {
            assert!(
                positions(&declared, &["r", spelling]).is_empty(),
                "{spelling}"
            );
        }
    }

    /// A nonnull position, every other mode and a missing actual keep their
    /// reading.
    #[test]
    fn other_modes_are_read_as_before() {
        let declared = contract(vec![
            NONNULL,
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Consumed { nullable: true },
            ResourceParameterMode::Released { nullable: true },
            ResourceParameterMode::Out { nullable: true },
        ]);
        assert!(positions(&declared, &["0", "0", "0", "0", "0"]).is_empty());
        let nullable = contract(vec![NULLABLE]);
        assert!(null_positions(&nullable, None, null_pointer_constant_spelling).is_empty());
        assert!(positions(&nullable, &[]).is_empty());
    }

    /// A position any other clause or a kind names keeps its reading.
    #[test]
    fn a_named_position_is_read_as_before() {
        let mut kinded = contract(vec![NULLABLE]);
        kinded.parameter_kinds.insert(0, ResourceKind::Descriptor);
        assert!(positions(&kinded, &["0"]).is_empty());

        let mut pointer_kinded = contract(vec![NULLABLE]);
        pointer_kinded
            .parameter_kinds
            .insert(0, ResourceKind::OnigmoRegion);
        assert_eq!(positions(&pointer_kinded, &["0"]), [0]);
        assert_eq!(positions(&pointer_kinded, &["( void * ) 0"]), [0]);

        let mut reallocated = contract(vec![NULLABLE, ResourceParameterMode::Borrowed]);
        reallocated.result = ResourceReturnMode::Reallocated {
            parameter: 0,
            nullable: true,
        };
        assert!(positions(&reallocated, &["0", "n"]).is_empty());

        let owner = contract(vec![
            NULLABLE,
            ResourceParameterMode::Stored {
                owner_parameter: 0,
                nullable: false,
            },
        ]);
        assert!(positions(&owner, &["0", "c"]).is_empty());

        let mut counted = contract(vec![NULLABLE]);
        counted.counted_users.effects.insert(
            0,
            UserOperation {
                effect: UserEffect::ReleaseCheck,
                counter: "users".to_owned(),
            },
        );
        assert!(positions(&counted, &["0"]).is_empty());

        let mut confined = contract(vec![NULLABLE]);
        confined.confined_writes.insert(0);
        assert!(positions(&confined, &["0"]).is_empty());

        let mut published = contract(vec![NULLABLE, ResourceParameterMode::Borrowed]);
        published.container_effects.insert(
            1,
            ContainerEffect::Published {
                container_parameter: 0,
            },
        );
        assert!(positions(&published, &["0", "e"]).is_empty());
    }

    /// The admitted position is read as borrowed; the others keep their mode.
    #[test]
    fn borrowed_at_rewrites_only_the_named_positions() {
        let declared = contract(vec![NONNULL, NULLABLE, NULLABLE]);
        let rewritten = borrowed_at(declared, &[2]);
        assert_eq!(
            rewritten.parameters,
            [NONNULL, NULLABLE, ResourceParameterMode::Borrowed]
        );
    }
}
