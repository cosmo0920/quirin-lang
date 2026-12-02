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

//! Card **SLOT-POINTEE-RESULT-STORED-BACK** (gateway rule 12x, amended):
//! Fluent Bit's idiom
//!
//! ```c
//! tmp = flb_sds_printf(&s, fmt, ...);
//! if (!tmp) { ...; }
//! s = tmp;
//! ```
//!
//! Rule 12x (amended by CFL-SDS-PRINTF-SLOT-MOVE-FORMS) binds `tmp` as a
//! borrow of `s`'s object: the slot pointee result is `*s` after the call,
//! or NULL. While that borrow lives, nothing has changed `s` since the call
//! (rule 12y ends it at any change), so on an arm where `tmp` is proven
//! non-null, `tmp == s` and `s = tmp` stores the slot's own value back into
//! it. That store is a **no-op for custody**: `s` keeps its identity and its
//! one obligation, every other borrow of `s` stays as it was, and `tmp`'s
//! borrow ends (a later read of it is refused, `interior-borrow-ended`).
//!
//! Every other store keeps the earlier reading (the slot's name rebound to a
//! binding that owns nothing, whose release or escape is refused): a
//! possibly-NULL result, a borrow of another slot, a rule 12y borrow that is
//! not the slot's value (an interior view), a borrow the slot's change
//! already ended, or a slot that no longer holds exactly that one identity.
//!
//! The model is `QCore.SlotPointeeStoredBack`, bound by
//! [`STORED_BACK_VECTORS`] and [`STORED_BACK_TRACE_VECTORS`]. The route-G
//! hook is `legacy_slot_pointee_stored_back.rs`.

use crate::slot_move_forms::{FormsEvent, FormsState, forms_step};

/// What the stored name `R` holds, at `L = R`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredSource {
    /// Every borrow record `R` holds is a slot pointee result of `L` itself
    /// (rule 12x amended), still live.
    OwnSlotPointee,
    /// Anything else: no borrow, a borrow of another name, a rule 12y
    /// borrowed result (an interior view), a mix.
    Other,
}

/// What `L = R` becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreBackOutcome {
    /// A no-op for custody: `L` keeps its identity and obligation, `R`'s
    /// borrow ends.
    NoOp,
    /// The earlier reading (an ordinary rebinding of `L`).
    Ordinary,
}

/// The store-back decision. `non_null`: `R` is proven non-null on this arm.
/// `one_identity`: `L` holds exactly one live tracked identity, as its
/// identity, and `R`'s binding targets exactly it.
#[must_use]
pub const fn decide_store_back(
    source: StoredSource,
    non_null: bool,
    one_identity: bool,
) -> StoreBackOutcome {
    match (source, non_null, one_identity) {
        (StoredSource::OwnSlotPointee, true, true) => StoreBackOutcome::NoOp,
        _ => StoreBackOutcome::Ordinary,
    }
}

/// `(source, non_null, one_identity, outcome)`, shared with
/// `QCore.SlotPointeeStoredBack` (`stored_back_vectors_hold`).
pub const STORED_BACK_VECTORS: [(StoredSource, bool, bool, StoreBackOutcome); 8] = [
    (
        StoredSource::OwnSlotPointee,
        true,
        true,
        StoreBackOutcome::NoOp,
    ),
    (
        StoredSource::OwnSlotPointee,
        true,
        false,
        StoreBackOutcome::Ordinary,
    ),
    (
        StoredSource::OwnSlotPointee,
        false,
        true,
        StoreBackOutcome::Ordinary,
    ),
    (
        StoredSource::OwnSlotPointee,
        false,
        false,
        StoreBackOutcome::Ordinary,
    ),
    (StoredSource::Other, true, true, StoreBackOutcome::Ordinary),
    (StoredSource::Other, true, false, StoreBackOutcome::Ordinary),
    (StoredSource::Other, false, true, StoreBackOutcome::Ordinary),
    (
        StoredSource::Other,
        false,
        false,
        StoreBackOutcome::Ordinary,
    ),
];

/// One event of the replay: r108's events over the slot (name 0), plus the
/// store of `name` back into the slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredBackEvent {
    Forms(FormsEvent),
    /// `slot = name`, `non_null` when the arm proves `name` non-null.
    StoreBack {
        name: u8,
        non_null: bool,
    },
}

/// Apply one event. A store back of a live, non-null borrow ends that
/// borrow and changes nothing else; any other store back is not this rule's,
/// and the replay marks the path undecided (`refused`).
pub fn stored_back_step(state: &mut FormsState, event: StoredBackEvent) {
    match event {
        StoredBackEvent::Forms(event) => forms_step(state, event),
        StoredBackEvent::StoreBack { name, non_null } => {
            let source = if state.borrows.contains(&name) {
                StoredSource::OwnSlotPointee
            } else {
                StoredSource::Other
            };
            match decide_store_back(source, non_null, true) {
                StoreBackOutcome::NoOp => {
                    state.borrows.remove(&name);
                    state.ended.insert(name);
                }
                StoreBackOutcome::Ordinary => state.refused = true,
            }
        }
    }
}

/// Replay a path from the empty state.
#[must_use]
pub fn stored_back_replay(events: &[StoredBackEvent]) -> FormsState {
    let mut state = FormsState::default();
    for event in events {
        stored_back_step(&mut state, *event);
    }
    state
}

const fn call(result: Option<u8>) -> StoredBackEvent {
    StoredBackEvent::Forms(FormsEvent::Call { result, reads: &[] })
}

/// `(path, refused)`, shared with `QCore.SlotPointeeStoredBack`
/// (`stored_back_trace_vectors_hold`).
pub const STORED_BACK_TRACE_VECTORS: [(&[StoredBackEvent], bool); 9] = [
    // `tmp = printf(&s, ...); if (!tmp) ...; s = tmp; destroy(s);`: admitted.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            StoredBackEvent::Forms(FormsEvent::Change),
        ],
        false,
    ),
    // The same, twice (the loop's second iteration).
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
        ],
        false,
    ),
    // `tmp = printf(&s, ...); s = tmp;` untested: refused.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: false,
            },
        ],
        true,
    ),
    // `tmp = printf(&s, ...); printf(&s, "y"); s = tmp;`: refused.
    (
        &[
            call(Some(1)),
            call(None),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
        ],
        true,
    ),
    // `s = other;` (no borrow of the slot): refused.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 2,
                non_null: true,
            },
        ],
        true,
    ),
    // `s = tmp; use(tmp);`: the stored-back borrow ended, refused.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            StoredBackEvent::Forms(FormsEvent::Use(1)),
        ],
        true,
    ),
    // `s = tmp; use(s);`: the slot itself is read after, admitted.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            StoredBackEvent::Forms(FormsEvent::Use(0)),
        ],
        false,
    ),
    // `s = tmp; s = tmp;`: the second store reads an ended borrow, refused.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
        ],
        true,
    ),
    // `s = tmp; return tmp;`: refused.
    (
        &[
            call(Some(1)),
            StoredBackEvent::StoreBack {
                name: 1,
                non_null: true,
            },
            StoredBackEvent::Forms(FormsEvent::Consume(1)),
        ],
        true,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_back_vectors_hold() {
        for (source, non_null, one, expected) in STORED_BACK_VECTORS {
            assert_eq!(
                decide_store_back(source, non_null, one),
                expected,
                "{source:?} {non_null} {one}"
            );
        }
    }

    #[test]
    fn stored_back_trace_vectors_hold() {
        for (path, refused) in STORED_BACK_TRACE_VECTORS {
            assert_eq!(stored_back_replay(path).refused, refused, "{path:?}");
        }
    }

    #[test]
    fn a_no_op_needs_all_three() {
        for (source, non_null, one, outcome) in STORED_BACK_VECTORS {
            assert_eq!(
                outcome == StoreBackOutcome::NoOp,
                source == StoredSource::OwnSlotPointee && non_null && one,
            );
        }
    }

    #[test]
    fn the_forms_events_are_unchanged() {
        for (path, _) in crate::slot_move_forms::FORMS_TRACE_VECTORS {
            let mut ours = FormsState::default();
            let mut theirs = FormsState::default();
            for event in path {
                stored_back_step(&mut ours, StoredBackEvent::Forms(*event));
                forms_step(&mut theirs, *event);
            }
            assert_eq!(ours, theirs, "{path:?}");
        }
    }
}
