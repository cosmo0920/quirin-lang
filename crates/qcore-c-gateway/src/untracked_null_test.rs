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

//! Card **CG10-BOUND-ROOT-NULLABLE-OR-TRACKED** (gateway rule 77a): the null
//! test of a pointer local whose value can denote no tracked identity on any
//! path reaching the test.
//!
//! ## The gap
//!
//! Rule 14n reads a possibly-null borrowed alias (`r = p->q`) at an access,
//! and rule 11d reads it as an untracked root once it is known non-null. The
//! null test between them took rule 10b's arm for an unknown binding: it
//! narrows the binding, but reports the identity (`UnknownAlias r`) and marks
//! both edges unmodelled, so rule 11d then refused every later access. Rule 77
//! decides the test for a local whose every value is a load from a formal rule
//! 5b's return premise answers for; a formal that is also handed to a contracted
//! `Borrowed` position, a call result or an interior address is no such root.
//!
//! ## The premise ([`decide`])
//!
//! Read off the state entering the test, not off the writes:
//!
//! 1. the name is **eligible**: an automatic object-pointer local rule 11d
//!    reads (declared once, every reference naming it, never address-taken), so
//!    no other lvalue rebinds it;
//! 2. its binding has **no target**, is `unknown`, of the identity derivation,
//!    and the state widened nothing;
//! 3. no place **rooted** at it is bound;
//! 4. **no path reaching the test was refused** (`unmodeled`): no custody
//!    position or uncontracted call received an untracked object;
//! 5. **no path reaching the test tracks any custody**: no resource of any
//!    status, no frame-interior member, retention, registration or borrow.
//!
//! Condition 5 is what answers rule 10b's concern. An unknown binding may be a
//! read through a tracked owner (`r = t->next` after `t->next = c`), whose
//! identity the binding forgot; where nothing was ever tracked there is no
//! identity to forget, and an object acquired later is distinct from every
//! value the local already holds.
//!
//! ## What it decides
//!
//! The narrowing rule 10b's arm already applied stands, without its report and
//! without its unmodelled mark. Nothing else moves. It is **no null-safety
//! proof**: an access the test does not dominate meets a join that is possibly
//! null again and is read, if at all, under rule 14n's recorded premise.
//!
//! `QCore.UntrackedNullTest` is the same function.

/// The facts of the state entering a null test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Rule 11d's eligible root, and an automatic local.
    pub(crate) eligible: bool,
    /// No target, `unknown`, the identity derivation, an unwidened state.
    pub(crate) target_free: bool,
    /// A place rooted at the name carries a binding.
    pub(crate) rooted: bool,
    /// Some reaching path was refused or left an unresolved effect.
    pub(crate) path_refused: bool,
    /// Some reaching path tracks custody (a resource, live or not, a
    /// frame-interior member, a retention, a registration, a borrow).
    pub(crate) tracks: bool,
}

/// The decision, naming the first premise that fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// The test is decided: no identity refusal, no unmodelled edge.
    Decided,
    Ineligible,
    Bound,
    RootedPlace,
    PathRefused,
    /// A resource is tracked: the unknown value may be one of its aliases.
    Tracks,
}

impl Decision {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Decided => "decided",
            Self::Ineligible => "ineligible",
            Self::Bound => "bound",
            Self::RootedPlace => "rootedPlace",
            Self::PathRefused => "pathRefused",
            Self::Tracks => "tracks",
        }
    }
}

/// `QCore.UntrackedNullTest.decide`.
#[must_use]
pub(crate) fn decide(facts: Facts) -> Decision {
    if !facts.eligible {
        Decision::Ineligible
    } else if !facts.target_free {
        Decision::Bound
    } else if facts.rooted {
        Decision::RootedPlace
    } else if facts.path_refused {
        Decision::PathRefused
    } else if facts.tracks {
        Decision::Tracks
    } else {
        Decision::Decided
    }
}

/// Card **CG10-UNTRACKED-ALIAS-RETURN**: the facts of the state entering
/// `return name;` (`EscapeIfOwned`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReturnFacts {
    /// Rule 77a's five state facts for the local entering the `return`.
    pub(crate) base: Facts,
    /// Every write of the local is a load of a member or element, a null
    /// pointer constant, a literal or a copy of another such local
    /// ([`crate::borrowed_path_local::loads_only`]).
    pub(crate) loaded: bool,
    /// Whether the function's contract in force claims an owned-return custody
    /// result (`Owned`, `Removed`, `Reallocated`, or `ArenaOrOwned`).
    pub(crate) owned_return_contract: bool,
}

/// Card **CG10-UNTRACKED-ALIAS-RETURN**: the decision for `return name;`,
/// naming the first premise that fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReturnDecision {
    /// The return escapes nothing: no identity refusal, no unmodelled mark.
    Decided,
    /// One of rule 77a's five premises failed.
    Base(Decision),
    /// Some write is no load: an interior address (rule 5j), pointer
    /// arithmetic, a call's result, or a load rooted at a static or
    /// thread-local object (rule 54).
    NotLoaded,
    /// The function has an owned-return custody contract: an untracked alias
    /// cannot satisfy an owned-return obligation.
    OwnedReturnContract,
}

/// `QCore.UntrackedNullTest.decideReturn`.
#[must_use]
pub(crate) fn decide_return(facts: ReturnFacts) -> ReturnDecision {
    match decide(facts.base) {
        Decision::Decided => {
            if !facts.loaded {
                ReturnDecision::NotLoaded
            } else if facts.owned_return_contract {
                ReturnDecision::OwnedReturnContract
            } else {
                ReturnDecision::Decided
            }
        }
        refusal => ReturnDecision::Base(refusal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of the shared table, the one Lean evaluates.
    #[test]
    fn the_shared_vectors_hold() {
        let file: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/vectors/untracked_null_test.vectors.json"
        ))
        .expect("the vector file parses");
        let rows = file["tables"][0]["vectors"].as_array().expect("rows");
        assert_eq!(rows.len(), 32, "the table is exhaustive");
        for row in rows {
            let fact = |name: &str| row["input"][name].as_bool().expect("a boolean fact");
            let facts = Facts {
                eligible: fact("eligible"),
                target_free: fact("targetFree"),
                rooted: fact("rooted"),
                path_refused: fact("pathRefused"),
                tracks: fact("tracks"),
            };
            assert_eq!(
                decide(facts).code(),
                row["expected"].as_str().expect("an expected code"),
                "{}",
                row["id"]
            );
        }
    }

    /// Exhaustive check of all 128 combinations of `ReturnFacts`: decided
    /// exactly when all five rule 77a premises hold, the local holds only
    /// loads and the function has no owned-return custody contract.
    #[test]
    fn return_decision_holds_exhaustively() {
        let mut decided_count = 0usize;
        for bits in 0u8..128 {
            let base = Facts {
                eligible: (bits & 1) != 0,
                target_free: (bits & 2) != 0,
                rooted: (bits & 4) != 0,
                path_refused: (bits & 8) != 0,
                tracks: (bits & 16) != 0,
            };
            let owned_return_contract = (bits & 32) != 0;
            let loaded = (bits & 64) != 0;
            let answer = decide_return(ReturnFacts {
                base,
                loaded,
                owned_return_contract,
            });
            let expected_decided = base.eligible
                && base.target_free
                && !base.rooted
                && !base.path_refused
                && !base.tracks
                && loaded
                && !owned_return_contract;
            assert_eq!(answer == ReturnDecision::Decided, expected_decided);
            if expected_decided {
                decided_count += 1;
            }
            if decide(base) == Decision::Decided {
                if !loaded {
                    assert_eq!(answer, ReturnDecision::NotLoaded);
                } else if owned_return_contract {
                    assert_eq!(answer, ReturnDecision::OwnedReturnContract);
                }
            }
        }
        assert_eq!(decided_count, 1);
    }
}
