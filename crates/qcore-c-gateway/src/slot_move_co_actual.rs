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

//! Card **W46-SDS-CAT-SAFE-IN-PLACE-REALLOC** (gateway rule 12x, amended):
//! a slot move whose call hands the callee the slot's old object again.
//!
//! A slot move (`resource_slot_moved(s, n)`, contract specification §C04.15)
//! may free the object `*s` designates and write a new one back. The
//! aliases of the old object die at the call on every outcome. Rule 12x
//! refuses a read of such an alias **after** the call; this module refuses
//! one **at** the call: another actual of the same call (`sm_cat(&b, b)`,
//! `sm_cat(&b, old)`) names the object the call may move, so the callee may
//! read it after it freed it. No declaration says in which order the callee
//! reads its other parameters and moves the slot, so the call is refused
//! (`slot-move-alias`, `Unknown`), never accused: the callee may read the
//! actual first, or tolerate a source inside the old object (`cfl_sds_cat`
//! does at Fluent Bit `046accf6`), and the vocabulary cannot state either.
//!
//! The decision composes after rule 12x's table ([`decide_co_actuals`]): it
//! only ever turns a move into a refusal, so it never admits what the table
//! refused. The model is `QCore.SlotMoveCoActual`, bound by
//! [`CO_ACTUAL_VECTORS`] and [`CO_ACTUAL_TRACE_VECTORS`].

use crate::slot_move_borrow::{SlotEvent, SlotOutcome, SlotState, slot_step};

/// The refusal's key, shared with the after-call alias refusal of rule 12x.
pub const CO_ACTUAL: &str = "slot-move-alias";

/// Rule 12x amended: the call-site outcome once the call's other actuals are
/// read. `aliased`: another actual names the identity the slot holds.
#[must_use]
pub const fn decide_co_actuals(outcome: SlotOutcome, aliased: bool) -> SlotOutcome {
    match outcome {
        SlotOutcome::Move if aliased => SlotOutcome::Refuse,
        other => other,
    }
}

/// `(rule 12x's outcome, aliased, outcome)`, shared with
/// `QCore.SlotMoveCoActual` (`co_actual_vectors_hold`).
pub const CO_ACTUAL_VECTORS: [(SlotOutcome, bool, SlotOutcome); 6] = [
    (SlotOutcome::Move, false, SlotOutcome::Move),
    (SlotOutcome::Move, true, SlotOutcome::Refuse),
    (SlotOutcome::Nothing, false, SlotOutcome::Nothing),
    (SlotOutcome::Nothing, true, SlotOutcome::Nothing),
    (SlotOutcome::Refuse, false, SlotOutcome::Refuse),
    (SlotOutcome::Refuse, true, SlotOutcome::Refuse),
];

/// The replay of one slot-moving call over [`SlotState`]: `reads` are the
/// names the call's other actuals mention. When one is bound to the slot's
/// identity the call is refused; otherwise it is rule 12x's move.
pub fn co_actual_call(state: &mut SlotState, slot: u8, reads: &[u8]) {
    let aliased = state
        .bound
        .get(&slot)
        .is_some_and(|site| reads.iter().any(|read| state.bound.get(read) == Some(site)));
    if aliased {
        state.refused = true;
    } else {
        slot_step(
            state,
            SlotEvent::Move {
                slot,
                failed: false,
            },
        );
    }
}

/// `(path, slot, reads, refused)`: replay `path`, then one call moving
/// `slot` with `reads` as its other actuals. Shared with
/// `QCore.SlotMoveCoActual` (`co_actual_trace_vectors_hold`).
pub const CO_ACTUAL_TRACE_VECTORS: [(&[SlotEvent], u8, &[u8], bool); 5] = [
    // `sm_cat(&b, b)`: the slot itself read at its own call.
    (&[SlotEvent::Bind(0, 1)], 0, &[0], true),
    // `sm_cat(&b, old)`: an alias of the slot's object.
    (
        &[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 1)],
        0,
        &[1],
        true,
    ),
    // `sm_cat(&b, other)`: another object.
    (
        &[SlotEvent::Bind(0, 1), SlotEvent::Bind(1, 2)],
        0,
        &[1],
        false,
    ),
    // `sm_cat(&b, "x")`: nothing read.
    (&[SlotEvent::Bind(0, 1)], 0, &[], false),
    // An alias rebound to another object before the call is no alias.
    (
        &[
            SlotEvent::Bind(0, 1),
            SlotEvent::Bind(1, 1),
            SlotEvent::Bind(1, 2),
        ],
        0,
        &[1],
        false,
    ),
];

/// The names a call actual mentions: every identifier token, at any depth.
/// A name inside a cast, a parenthesis, an arithmetic expression or a nested
/// call counts, so no spelling of the slot's object escapes the test (the
/// refusing direction; a type keyword or a callee is never bound to an
/// identity, so it cannot alias one).
#[must_use]
pub fn mentioned_names(words: &[&str]) -> Vec<String> {
    let mut names = words
        .iter()
        .filter(|word| is_identifier(word))
        .map(|word| (*word).to_owned())
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    names
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// The first of `names` the predicate `aliases` holds for (a name bound to
/// the slot's identity), or `None`.
pub fn first_alias(names: &[String], aliases: impl Fn(&str) -> bool) -> Option<&str> {
    names.iter().map(String::as_str).find(|name| aliases(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot_move_borrow::{SLOT_VECTORS, decide_slot, slot_replay};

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
        for (path, slot, reads, refused) in CO_ACTUAL_TRACE_VECTORS {
            let mut state = slot_replay(path);
            co_actual_call(&mut state, slot, reads);
            assert_eq!(state.refused, refused, "{path:?} {slot} {reads:?}");
        }
    }

    #[test]
    fn the_amendment_never_admits_what_rule_12x_refused() {
        for (binding, nullable, _) in SLOT_VECTORS {
            for aliased in [false, true] {
                let outcome = decide_slot(binding, nullable);
                let composed = decide_co_actuals(outcome, aliased);
                assert!(
                    composed == outcome || composed == SlotOutcome::Refuse,
                    "{binding:?} {nullable} {aliased}"
                );
            }
        }
    }

    #[test]
    fn every_identifier_of_an_actual_is_mentioned() {
        assert_eq!(mentioned_names(&["b"]), ["b"]);
        assert_eq!(
            mentioned_names(&["(", "const", "char", "*", ")", "old"]),
            ["char", "const", "old"]
        );
        assert_eq!(mentioned_names(&["b", "+", "1"]), ["b"]);
        assert_eq!(mentioned_names(&["id", "(", "b", ")"]), ["b", "id"]);
        assert!(mentioned_names(&["__qcore_literal__"]) == ["__qcore_literal__"]);
        assert!(mentioned_names(&["8"]).is_empty());
    }
}
