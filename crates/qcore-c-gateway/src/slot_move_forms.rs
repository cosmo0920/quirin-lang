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

//! Card **CFL-SDS-PRINTF-SLOT-MOVE-FORMS** (gateway rule 12x, amended): the
//! two forms a slot mover such as `cfl_sds_printf(cfl_sds_t *sds, const char
//! *fmt, ...)` needs beside `resource_slot_moved(s, n)` (contract
//! specification §C04.15, §C04.3.6).
//!
//! * **The slot pointee result** (`resource_return_slot_pointee(s)`). The
//!   call returns `*s` after the call, or NULL, and the result owns nothing.
//!   At a call whose slot moved (`&L`, rule 12x's table), a result bound to a
//!   plain name `r` other than `L` is a borrow of `L`'s object (rule 12y's
//!   machinery): reads are admitted while `L` is unchanged, and any later
//!   mutation, release or rebinding of `L` (or any call that may reach it)
//!   ends the borrow, so a later read of `r` is refused
//!   (`interior-borrow-ended`), never accused; a release of `r` is refused as
//!   for every borrow. A discarded result binds nothing. Every other use (a
//!   result stored through a place, returned, tested in place, bound to `L`
//!   itself, or bound where nothing moved) is refused
//!   (`slot-pointee-result-undecided`).
//! * **The borrowed variadic tail** (`resource_variadic_borrowed_tail()`
//!   beside a slot move). The tail's actuals are read during the call only
//!   (rule 11w). A tail actual, like any other actual, that names the slot's
//!   object, or a borrow of it, refuses the call (`slot-move-alias`, rule 12x
//!   amended by W46-SDS-CAT-SAFE-IN-PLACE-REALLOC and here).
//!
//! The decisions only ever add refusals to rule 12x's table
//! ([`decide_result`] composes after it). The model is `QCore.SlotMoveForms`,
//! bound by [`RESULT_VECTORS`] and [`FORMS_TRACE_VECTORS`]. The route-G hooks
//! are `legacy_slot_move_forms.rs`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceContracts;

use crate::slot_move_borrow::SlotOutcome;

/// The refusal key of a slot pointee result the call site cannot bind.
pub const RESULT_UNDECIDED: &str = "slot-pointee-result-undecided";

/// How the call's result is used at the call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultUse {
    /// The call is a whole expression statement.
    Discarded,
    /// `r = call(...)`, `r` a plain name.
    Name,
    /// Anything else: stored through a place, returned, tested in place,
    /// passed on.
    Other,
}

/// What the result becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultOutcome {
    /// Nothing is bound.
    Unbound,
    /// The name is a borrow of the slot's object (rule 12y).
    Borrow,
    /// Refused (`slot-pointee-result-undecided`): `Unknown`.
    Refuse,
}

/// The result decision, composed after rule 12x's table (`outcome`, already
/// amended by the co-actual refusal). `names_slot`: the bound name is the
/// slot's own name `L`.
#[must_use]
pub const fn decide_result(
    outcome: SlotOutcome,
    used: ResultUse,
    names_slot: bool,
) -> ResultOutcome {
    match (outcome, used) {
        (SlotOutcome::Refuse, _) => ResultOutcome::Refuse,
        (_, ResultUse::Discarded) => ResultOutcome::Unbound,
        (SlotOutcome::Move, ResultUse::Name) if !names_slot => ResultOutcome::Borrow,
        _ => ResultOutcome::Refuse,
    }
}

/// `(rule 12x's outcome, use, names the slot, outcome)`, shared with
/// `QCore.SlotMoveForms` (`result_vectors_hold`).
pub const RESULT_VECTORS: [(SlotOutcome, ResultUse, bool, ResultOutcome); 10] = [
    (
        SlotOutcome::Move,
        ResultUse::Discarded,
        false,
        ResultOutcome::Unbound,
    ),
    (
        SlotOutcome::Move,
        ResultUse::Name,
        false,
        ResultOutcome::Borrow,
    ),
    (
        SlotOutcome::Move,
        ResultUse::Name,
        true,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Move,
        ResultUse::Other,
        false,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Nothing,
        ResultUse::Discarded,
        false,
        ResultOutcome::Unbound,
    ),
    (
        SlotOutcome::Nothing,
        ResultUse::Name,
        false,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Nothing,
        ResultUse::Other,
        false,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Refuse,
        ResultUse::Discarded,
        false,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Refuse,
        ResultUse::Name,
        false,
        ResultOutcome::Refuse,
    ),
    (
        SlotOutcome::Refuse,
        ResultUse::Other,
        false,
        ResultOutcome::Refuse,
    ),
];

/// One event of a path, over names (`u8`), for the forms' replay: the slot
/// is name 0, and it holds one object (one obligation) throughout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormsEvent {
    /// `r = f(&slot, …)`: the call moves the slot and binds `r` to its
    /// pointee (a borrow), or refuses when `r` is the slot.
    Call {
        result: Option<u8>,
        reads: &'static [u8],
    },
    /// A read of `name`.
    Use(u8),
    /// Anything that may change the slot: another move, its release, a
    /// store to it, a call that may reach it.
    Change,
    /// A release, a return or a store of `name` through a place.
    Consume(u8),
}

/// The replay's state: the borrows of the slot, the ended names, and whether
/// the path refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormsState {
    pub borrows: BTreeSet<u8>,
    pub ended: BTreeSet<u8>,
    pub refused: bool,
}

/// Apply one event.
pub fn forms_step(state: &mut FormsState, event: FormsEvent) {
    match event {
        FormsEvent::Call { result, reads } => {
            // A read of an ended name, of the slot, or of a borrow of it at
            // the moving call refuses (rule 12x amended).
            if reads.iter().any(|read| {
                *read == 0 || state.borrows.contains(read) || state.ended.contains(read)
            }) {
                state.refused = true;
                return;
            }
            // The call changes the slot: every earlier borrow ends.
            let ended = std::mem::take(&mut state.borrows);
            state.ended.extend(ended);
            match result {
                Some(0) => state.refused = true,
                Some(name) => {
                    state.ended.remove(&name);
                    state.borrows.insert(name);
                }
                None => {}
            }
        }
        FormsEvent::Use(name) => {
            if state.ended.contains(&name) {
                state.refused = true;
            }
        }
        FormsEvent::Change => {
            let ended = std::mem::take(&mut state.borrows);
            state.ended.extend(ended);
        }
        FormsEvent::Consume(name) => {
            if state.borrows.contains(&name) || state.ended.contains(&name) {
                state.refused = true;
            }
        }
    }
}

/// Replay a path from the empty state.
#[must_use]
pub fn forms_replay(events: &[FormsEvent]) -> FormsState {
    let mut state = FormsState::default();
    for event in events {
        forms_step(&mut state, *event);
    }
    state
}

/// `(path, refused)`, shared with `QCore.SlotMoveForms`
/// (`forms_trace_vectors_hold`).
pub const FORMS_TRACE_VECTORS: [(&[FormsEvent], bool); 8] = [
    // `r = printf(&s, "x"); use(r); destroy(s);`: admitted.
    (
        &[
            FormsEvent::Call {
                result: Some(1),
                reads: &[],
            },
            FormsEvent::Use(1),
            FormsEvent::Change,
        ],
        false,
    ),
    // `r = printf(&s, "x"); destroy(s); use(r);`: refused.
    (
        &[
            FormsEvent::Call {
                result: Some(1),
                reads: &[],
            },
            FormsEvent::Change,
            FormsEvent::Use(1),
        ],
        true,
    ),
    // `r = printf(&s, "x"); printf(&s, "y"); use(r);`: refused.
    (
        &[
            FormsEvent::Call {
                result: Some(1),
                reads: &[],
            },
            FormsEvent::Call {
                result: None,
                reads: &[],
            },
            FormsEvent::Use(1),
        ],
        true,
    ),
    // `r = printf(&s, "x"); printf(&s, "%s", r);`: the borrow read at the
    // moving call, refused.
    (
        &[
            FormsEvent::Call {
                result: Some(1),
                reads: &[],
            },
            FormsEvent::Call {
                result: None,
                reads: &[1],
            },
        ],
        true,
    ),
    // `printf(&s, "%s", s);`: the slot's object in the tail, refused.
    (
        &[FormsEvent::Call {
            result: None,
            reads: &[0],
        }],
        true,
    ),
    // `printf(&s, "%d", n);`: a scalar tail, admitted.
    (
        &[FormsEvent::Call {
            result: None,
            reads: &[2],
        }],
        false,
    ),
    // `r = printf(&s, "x"); return r;`: refused.
    (
        &[
            FormsEvent::Call {
                result: Some(1),
                reads: &[],
            },
            FormsEvent::Consume(1),
        ],
        true,
    ),
    // `s = printf(&s, "x");`: refused.
    (
        &[FormsEvent::Call {
            result: Some(0),
            reads: &[],
        }],
        true,
    ),
];

/// The tails `tails` and `borrowed` extended by the minted name of every
/// slot mover declaring a borrowed tail: its call is classified under that
/// name (rule 12t's `retaining_call`), and the arity gate and rule 11w read
/// the tail by the classified callee.
#[must_use]
pub fn minted_tails(
    contracts: &ResourceContracts,
    mut tails: BTreeSet<String>,
    mut borrowed: BTreeSet<String>,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let minted = borrowed
        .iter()
        .filter(|name| {
            contracts
                .retaining_contract(name)
                .is_some_and(|declaration| !declaration.slot_moves.is_empty())
        })
        .map(|name| crate::retained_by::retained_name(name))
        .collect::<Vec<_>>();
    for name in minted {
        tails.insert(name.clone());
        borrowed.insert(name);
    }
    (tails, borrowed)
}

/// The declared parameter count of `callee`: its function-map contract's,
/// or a slot mover's withheld declaration's (rule 11w's tail widening reads
/// the tail after it).
#[must_use]
pub fn named_parameters(contracts: &ResourceContracts, callee: &str) -> Option<usize> {
    contracts
        .contract(callee)
        .or_else(|| {
            contracts
                .retaining_contract(callee)
                .filter(|declaration| !declaration.slot_moves.is_empty())
                .map(|declaration| &declaration.contract)
        })
        .map(|contract| contract.parameters.len())
}

/// Whether `name` holds a borrow taken from the slot `slot` (its record's
/// parent), in `borrows`.
#[must_use]
pub fn borrows_from<B>(
    borrows: &BTreeMap<String, BTreeSet<B>>,
    name: &str,
    parent_of: impl Fn(&B) -> &str,
    slot: &str,
) -> bool {
    borrows
        .get(name)
        .is_some_and(|records| records.iter().any(|record| parent_of(record) == slot))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot_move_borrow::{SLOT_VECTORS, decide_slot};

    #[test]
    fn result_vectors_hold() {
        for (outcome, used, names_slot, expected) in RESULT_VECTORS {
            assert_eq!(
                decide_result(outcome, used, names_slot),
                expected,
                "{outcome:?} {used:?} {names_slot}"
            );
        }
    }

    #[test]
    fn forms_trace_vectors_hold() {
        for (path, refused) in FORMS_TRACE_VECTORS {
            assert_eq!(forms_replay(path).refused, refused, "{path:?}");
        }
    }

    #[test]
    fn the_result_never_admits_what_rule_12x_refused() {
        for (binding, nullable, _) in SLOT_VECTORS {
            let outcome = decide_slot(binding, nullable);
            for used in [ResultUse::Discarded, ResultUse::Name, ResultUse::Other] {
                for names_slot in [false, true] {
                    let decided = decide_result(outcome, used, names_slot);
                    assert!(
                        outcome != SlotOutcome::Refuse || decided == ResultOutcome::Refuse,
                        "{binding:?} {nullable} {used:?} {names_slot}"
                    );
                    assert!(
                        decided != ResultOutcome::Borrow || outcome == SlotOutcome::Move,
                        "{binding:?} {nullable} {used:?} {names_slot}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_borrow_from_the_slot_is_found_by_its_parent() {
        let borrows =
            BTreeMap::from([("r".to_owned(), BTreeSet::from([("s".to_owned(), 1usize)]))]);
        assert!(borrows_from(&borrows, "r", |(parent, _)| parent, "s"));
        assert!(!borrows_from(&borrows, "r", |(parent, _)| parent, "t"));
        assert!(!borrows_from(&borrows, "q", |(parent, _)| parent, "s"));
    }
}
