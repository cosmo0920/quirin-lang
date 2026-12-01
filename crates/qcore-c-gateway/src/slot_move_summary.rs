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

//! Card **SLOT-MOVE-SUMMARY-INFERENCE** (gateway rule 12x, amended): the
//! slot-move summary of a helper that forwards its own slot formal to slot
//! movers.
//!
//! A formal the body names only as whole actuals at slot-moving positions
//! (rule 12x's caller's slot passed through) leaves the helper's own body
//! with nothing to decide: each forwarded call moves the caller's object, not
//! one of the helper's. Before this card the helper then published an
//! ordinary W4 summary with the formal `Borrowed`, which says nothing of the
//! move, so a caller handing it a slot rule 12x's table refuses (a literal,
//! a borrowed child, a NULL slot under `nonnull`) read `Safe`, and a helper
//! forwarding the formal to it refused every slot-moving call.
//!
//! [`decide`] reads, for every formal, the mentions the body makes of it:
//!
//! * a formal whose every mention, at least one, is a whole actual at a
//!   slot-moving position ([`Mention::Forward`]) is **passed through**;
//! * a body with no passed-through formal publishes as before
//!   ([`Publication::Ordinary`]);
//! * otherwise the body publishes exactly one thing: its W4-validated
//!   summary with `resource_slot_moved(s, n)` on each passed-through formal
//!   ([`Publication::SlotMove`]), where `n` is `nullable` only when every
//!   forwarded position is; or **nothing** ([`Publication::Nothing`]) when
//!   the body does not validate, or lies in a recursive component (whose
//!   members would assume one another's summary unguarded).
//!
//! A caller then decides the helper's call with rule 12x's table, the
//! co-actual refusal and the alias invalidation, as for a declared slot
//! mover. `QCore.SlotMoveSummary` proves that the forwarded calls have the
//! declared clause's effect (`the_summary_agrees_with_the_declared_clause`)
//! and is bound to this module by [`SUMMARY_VECTORS`].

use qcore_schemas::slot_move::SlotMove;

use crate::slot_move_borrow::{SlotEvent, SlotState, slot_replay};

/// One mention of a formal in the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mention {
    /// A whole actual at a slot-moving position of a callee whose slot-move
    /// clause (declared or summarised) states `nullable`.
    Forward { nullable: bool },
    /// Anything else: a read, a store, a test, an alias, a non-moving call.
    Other,
}

/// Whether a formal is passed through, and the summary's nullability:
/// `Some(n)` only when there is a mention and every mention forwards it.
#[must_use]
pub fn forwarded(mentions: &[Mention]) -> Option<bool> {
    if mentions.is_empty() {
        return None;
    }
    mentions
        .iter()
        .try_fold(true, |nullable, mention| match mention {
            Mention::Forward { nullable: here } => Some(nullable && *here),
            Mention::Other => None,
        })
}

/// What a body publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Publication {
    /// No formal is passed through: the ordinary routes, unchanged.
    Ordinary,
    /// A formal is passed through and the body cannot carry the move: no
    /// summary at all, so callers see an uncontracted callee.
    Nothing,
    /// The validated summary with these slot moves.
    SlotMove(Vec<SlotMove>),
}

/// The publication of a body whose formals are mentioned as `formals`.
/// `validated`: the body's W4 summary validated with every passed-through
/// formal `Borrowed`. `recursive`: the body lies in a recursive component.
#[must_use]
pub fn decide(formals: &[Vec<Mention>], recursive: bool, validated: bool) -> Publication {
    let moves = formals
        .iter()
        .enumerate()
        .filter_map(|(slot, mentions)| {
            forwarded(mentions).map(|nullable| SlotMove {
                slot,
                nullable,
                result: false,
            })
        })
        .collect::<Vec<_>>();
    if moves.is_empty() {
        Publication::Ordinary
    } else if recursive || !validated {
        Publication::Nothing
    } else {
        Publication::SlotMove(moves)
    }
}

/// The vectors' spelling of a mention list: `"n"` a nullable forward, `"f"`
/// a nonnull forward, `"o"` any other mention.
#[cfg(test)]
fn spelled(text: &str) -> Vec<Mention> {
    text.chars()
        .map(|c| match c {
            'n' => Mention::Forward { nullable: true },
            'f' => Mention::Forward { nullable: false },
            _ => Mention::Other,
        })
        .collect()
}

/// `(formals' mentions, recursive, validated, publication)`, the publication
/// spelled `"ordinary"`, `"nothing"`, or the slot moves as `slot:n|f`
/// joined by `,`. Shared with `QCore.SlotMoveSummary`
/// (`summary_vectors_hold`).
pub const SUMMARY_VECTORS: [(&[&str], bool, bool, &str); 12] = [
    // `void g(char **buf) { sm_cat(buf, "x"); sm_cat(buf, "y"); }`
    (&["nn"], false, true, "0:n"),
    // A nonnull mover among the forwards: the summary is nonnull.
    (&["nf"], false, true, "0:f"),
    // The slot is the second formal; the first is never mentioned.
    (&["", "n"], false, true, "1:n"),
    // Two slots.
    (&["n", "f"], false, true, "0:n,1:f"),
    // A read, store, test or alias of the slot: no slot is passed through.
    (&["no"], false, true, "ordinary"),
    (&["o"], false, true, "ordinary"),
    // Never mentioned: nothing passed through.
    (&[""], false, true, "ordinary"),
    // Passed through, but the body does not validate.
    (&["n"], false, false, "nothing"),
    // Passed through, in a recursive component.
    (&["n"], true, true, "nothing"),
    // One slot passed through and another formal read otherwise.
    (&["n", "o"], false, true, "0:n"),
    (&["n", "o"], false, false, "nothing"),
    (&["o", "o"], true, false, "ordinary"),
];

/// `(path before the helper's call, the forwarded calls' failure pattern)`,
/// shared with `QCore.SlotMoveSummary` (`agreement_vectors_hold`): the
/// forwarded moves replay exactly as the one declared move, failed only when
/// every forwarded call failed (`the_summary_agrees_with_the_declared_clause`).
pub const AGREEMENT_VECTORS: [(&[SlotEvent], &[bool]); 6] = [
    (
        &[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 1)],
        &[false, false],
    ),
    (
        &[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 1)],
        &[true, true],
    ),
    (
        &[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 1)],
        &[true, false],
    ),
    (
        &[
            SlotEvent::Bind(0, 1),
            SlotEvent::Bind(1, 1),
            SlotEvent::Bind(2, 2),
        ],
        &[false, true, false],
    ),
    (&[SlotEvent::Bind(1, 1)], &[false, false]),
    (&[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 1)], &[false]),
];

/// The replay of `path`, then the forwarded calls of `outs` on slot `0`.
#[must_use]
pub fn forwarded_replay(path: &[SlotEvent], outs: &[bool]) -> SlotState {
    let mut events = path.to_vec();
    events.extend(
        outs.iter()
            .map(|&failed| SlotEvent::Move { slot: 0, failed }),
    );
    slot_replay(&events)
}

/// The replay of `path`, then the one declared move on slot `0`.
#[must_use]
pub fn declared_replay(path: &[SlotEvent], outs: &[bool]) -> SlotState {
    let mut events = path.to_vec();
    events.push(SlotEvent::Move {
        slot: 0,
        failed: outs.iter().all(|failed| *failed),
    });
    slot_replay(&events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agreement_vectors_hold() {
        for (path, outs) in AGREEMENT_VECTORS {
            assert_eq!(
                forwarded_replay(path, outs),
                declared_replay(path, outs),
                "{path:?} {outs:?}"
            );
        }
        // The vectors exercise a refusal, an invalidation and the failure arm.
        assert!(forwarded_replay(AGREEMENT_VECTORS[4].0, AGREEMENT_VECTORS[4].1).refused);
        assert!(
            forwarded_replay(AGREEMENT_VECTORS[0].0, AGREEMENT_VECTORS[0].1)
                .invalid
                .contains(&1)
        );
        assert!(
            forwarded_replay(AGREEMENT_VECTORS[1].0, AGREEMENT_VECTORS[1].1)
                .invalid
                .is_empty()
        );
    }

    fn render(publication: &Publication) -> String {
        match publication {
            Publication::Ordinary => "ordinary".to_owned(),
            Publication::Nothing => "nothing".to_owned(),
            Publication::SlotMove(moves) => moves
                .iter()
                .map(|m| format!("{}:{}", m.slot, if m.nullable { "n" } else { "f" }))
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    #[test]
    fn summary_vectors_hold() {
        for (formals, recursive, validated, expected) in SUMMARY_VECTORS {
            let formals = formals.iter().map(|f| spelled(f)).collect::<Vec<_>>();
            assert_eq!(
                render(&decide(&formals, recursive, validated)),
                expected,
                "{formals:?} {recursive} {validated}"
            );
        }
    }

    #[test]
    fn a_summary_never_states_nullable_unless_every_forward_does() {
        for text in [
            "", "n", "f", "o", "nn", "nf", "fn", "no", "on", "nnf", "nno",
        ] {
            let mentions = spelled(text);
            if let Some(nullable) = forwarded(&mentions) {
                assert!(!mentions.is_empty());
                assert!(
                    mentions
                        .iter()
                        .all(|m| matches!(m, Mention::Forward { .. }))
                );
                assert_eq!(
                    nullable,
                    mentions
                        .iter()
                        .all(|m| *m == Mention::Forward { nullable: true })
                );
            }
        }
    }
}
