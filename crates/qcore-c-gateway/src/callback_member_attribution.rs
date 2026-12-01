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

//! Card **W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS** (gateway rule 12k
//! amended): the pure decisions of the callback-member re-attribution.
//!
//! A borrowed-only declaration that states a member invocation
//! (`resource_callback_member_invoked`, C04.19.3, rule 12n), such as ChunkIO's
//! `cio_chunk_down`, is withheld from the function map (rule 12t). Rule 12n
//! decides its call over the run's closed set of stores into the member. Where
//! the call's actual is a member path (`cio_chunk_down(ic->chunk)`) the
//! lexical gate refused the statement first, and where the call sits in a
//! branch condition the condition routes refused it. In both places the call
//! is refused whatever its actuals: the leaf named the access or the
//! condition, not the open member set that decides it.
//!
//! The re-attribution names rule 12n's refusal instead. It is never an
//! admission: the node stays `Unknown` with the same writes, so no verdict
//! moves. The Parser hooks are in `legacy_uncontracted_access.rs` (the
//! statement and whole-call return forms, beside rule 12k's uncontracted
//! callee) and `legacy_callback_member_attribution.rs` (the branch form).
//!
//! The Lean model is `QCore.CallbackMemberAttribution`.

use qcore_schemas::callback::CallbackClause;
use qcore_schemas::contract::{ResourceFunctionContract, ResourceParameterMode};
use qcore_schemas::retained_by::RetainingContract;

use crate::callback_contracts::{
    EFFECTFUL, MEMBER_OPEN, REQUIREMENT_UNFOLDED, UNCONTRACTED, UNDECIDED, WITHDRAWN,
};

/// The reasons a member invocation's own decision refuses with (rules 12n,
/// 13u, 13y, 74j). A refusal with any other reason keeps the older text.
pub const MEMBER_REASONS: [&str; 6] = [
    MEMBER_OPEN,
    UNCONTRACTED,
    EFFECTFUL,
    UNDECIDED,
    WITHDRAWN,
    REQUIREMENT_UNFOLDED,
];

/// Whether `declared` is a **borrowed-only member-invocation declaration**:
/// every parameter `Borrowed`, no result, no other contract clause, and
/// besides its custody contract only member invocations through a parameter.
/// Any other clause (a retention, a registry, a member-path state, a
/// reference, a hand-off, an arm, a cell, a constructed state, a withdrawn
/// clause family) is a custody effect the re-attribution does not read.
#[must_use]
pub fn member_only(declared: &RetainingContract) -> bool {
    let borrowed = ResourceFunctionContract {
        parameters: vec![ResourceParameterMode::Borrowed; declared.contract.parameters.len()],
        ..ResourceFunctionContract::default()
    };
    if declared.contract != borrowed || declared.callbacks.is_empty() {
        return false;
    }
    if !declared.callbacks.iter().all(|clause| {
        matches!(
            clause,
            CallbackClause::MemberInvoked {
                object: qcore_schemas::callback::MemberObject::Parameter { .. },
                ..
            }
        )
    }) {
        return false;
    }
    let mut plain = RetainingContract::custody_only(borrowed);
    plain.callbacks.clone_from(&declared.callbacks);
    plain == *declared
}

/// Whether `description` is rule 12n's refusal of a call of `callee` itself
/// (`call to `F`: DETAIL (REASON)`, `crate::callback_contracts::refusal`),
/// with one of [`MEMBER_REASONS`].
#[must_use]
pub fn member_refusal_of(callee: &str, description: &str) -> bool {
    let Some(rest) = description.strip_prefix(&format!("call to `{callee}`: ")) else {
        return false;
    };
    MEMBER_REASONS
        .iter()
        .any(|reason| rest.ends_with(&format!(" ({reason})")))
}

/// What the re-attribution knows about one refused call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// The callee has a contract in the function map (or a summary) in force.
    pub contracted: bool,
    /// A review or pin hold withholds the callee (its verdict is `Pending`).
    pub held: bool,
    /// The statement reads a tracked descriptor.
    pub reads_descriptor: bool,
    /// The callee's withheld declaration is [`member_only`].
    pub member_only: bool,
    /// The reading (every memory-reading actual read as at a `Borrowed`
    /// position) is refused with [`member_refusal_of`] the same callee.
    pub member_refused: bool,
}

/// The decision: name rule 12n's refusal exactly when every premise holds.
#[must_use]
pub const fn attributes(site: Site) -> bool {
    !site.contracted
        && !site.held
        && !site.reads_descriptor
        && site.member_only
        && site.member_refused
}

/// [`attributes`]' decision table, shared with
/// `QCore.CallbackMemberAttribution.attributionVectors` entry for entry:
/// `(contracted, held, reads_descriptor, member_only, member_refused,
/// attributed)`.
pub const ATTRIBUTION_VECTORS: &[(bool, bool, bool, bool, bool, bool)] = &[
    (false, false, false, true, true, true),
    // A custody-effecting or otherwise wider declaration keeps the text.
    (false, false, false, false, true, false),
    // A reading that is not the member refusal (an unrecognised actual, an
    // admission, another refusal) keeps the text.
    (false, false, false, true, false, false),
    (true, false, false, true, true, false),
    (false, true, false, true, true, false),
    (false, false, true, true, true, false),
    (false, false, false, false, false, false),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribution_vectors_hold() {
        for &(contracted, held, reads_descriptor, member_only, member_refused, expected) in
            ATTRIBUTION_VECTORS
        {
            assert_eq!(
                attributes(Site {
                    contracted,
                    held,
                    reads_descriptor,
                    member_only,
                    member_refused,
                }),
                expected
            );
        }
    }

    #[test]
    fn the_member_refusal_is_read_by_callee_and_reason() {
        let open = crate::callback_contracts::refusal("cio_chunk_down", "x y", MEMBER_OPEN);
        assert!(member_refusal_of("cio_chunk_down", &open));
        assert!(!member_refusal_of("cio_chunk_up_force", &open));
        let drop = crate::callback_contracts::refusal(
            "cio_chunk_down",
            "x",
            crate::callback_contracts::BESIDE_DROP,
        );
        assert!(!member_refusal_of("cio_chunk_down", &drop));
        assert!(!member_refusal_of(
            "cio_chunk_down",
            "call to uncontracted function `cio_chunk_down`"
        ));
        assert!(!member_refusal_of(
            "cio_chunk_down",
            "indirect memory access is outside the resource projection"
        ));
    }
}
