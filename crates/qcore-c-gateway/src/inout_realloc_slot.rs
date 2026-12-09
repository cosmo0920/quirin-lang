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

//! Card **R134-5** (gateway rule 117): in-out reallocated buffer slot.
//!
//! Pure decisions for a function whose pointer-to-pointer (or typedef'd
//! pointer-to-buffer, e.g. `flb_sds_t *buffer`) formal `p` is used only as an
//! in-out reallocated buffer slot:
//!
//! * `*p = f(*p, ...)` where `f` has `ResourceReturnMode::Reallocated` at `*p`
//!   (direct slot reallocation);
//! * `tmp = f(*p, ...)` with `*p = tmp` (temp-guarded slot reallocation);
//! * null tests and `Borrowed` reads of `*p`.
//!
//! Any other mention of `p` (escaping `p`, storing `p`, aliasing `p`, freeing
//! or consuming `*p`, returning `*p`, member/index access on `p`) is
//! [`SlotMention::Other`] and disqualifies the formal.
//!
//! Inside the body, `*p` is lowered to a tracked slot local initialized with a
//! live non-null entry identity `s0` (the caller's owned object). At every
//! normal exit, [`decide_exit`] checks what `*p` holds:
//!
//! * [`SlotExitState::OneLiveNonNull`] (with `site_is_live && !held_elsewhere`):
//!   the slot discharges that one live identity as returned-via-slot to the
//!   caller ([`SlotExitOutcome::Discharge`]).
//! * [`SlotExitState::NullOrEmpty`]: the slot holds nothing; no identity is
//!   exempted, so any still-live `s0` (e.g. after `*p = flb_sds_cat(*p, ...)`
//!   failed and overwrote `*p` with `NULL` while `flb_sds_cat` left `s0` owned)
//!   is reported as `Leak` (`Unsafe`), and if no site is live the exit refuses
//!   fail-closed ([`SlotExitOutcome::NoDischarge`]).
//! * [`SlotExitState::Other`]: refused fail-closed (`Unknown`,
//!   [`SlotExitOutcome::Refuse`]).
//!
//! When a non-recursive body validates `Safe` with zero diagnostics and no
//! returned custody, [`decide_publication`] publishes a derived
//! `resource_slot_moved(p, nonnull)` summary (reusing rule 12x's
//! `RetainingContract` and caller-side transfer at `&local`). A body that
//! leaks (`Unsafe`), refuses (`Unknown`), or is recursive publishes nothing.
//!
//! Shared with Lean (`QCore.InOutReallocSlot`) through [`MENTION_VECTORS`],
//! [`EXIT_VECTORS`], and [`PUBLICATION_VECTORS`].

use qcore_schemas::slot_move::SlotMove;

/// One mention of a formal parameter `p` in a function body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotMention {
    /// `*p = f(*p, ...)` where `f` is `Reallocated` at `*p` with no co-actual
    /// mention of `p`.
    DirectRealloc { nullable: bool },
    /// `f(*p, ...)` where `f` is `Reallocated` at `*p` with no co-actual
    /// mention of `p` (e.g. `tmp = f(*p, ...)`).
    ReadRealloc { nullable: bool },
    /// `*p = rhs` (storing a value into the slot, e.g. `*p = tmp`).
    SlotStore,
    /// A null test (`*p == NULL`, `*p != NULL`, `!*p`) or a `Borrowed` actual
    /// reading `*p`.
    SlotRead,
    /// Any other mention of `p` (bare `p`, escape, alias, release/consume of
    /// `*p`, `return *p`, member/index access).
    Other,
}

/// Maximum number of reallocating calls on one in-out slot formal admitted by
/// rule 117 (matches `MAX_ALIAS_TARGETS = 8` in `legacy_transfer.rs`, avoiding
/// worklist blowup on multi-branch reallocation loops such as
/// `json_append_escaped_string` with 10 `flb_sds_cat` sites).
pub const MAX_SLOT_REALLOCS: usize = 8;

/// Whether `mentions` qualifies a formal as an in-out reallocated slot:
/// between 1 and [`MAX_SLOT_REALLOCS`] `DirectRealloc`/`ReadRealloc` mentions,
/// and no `Other`.
#[must_use]
pub fn classify_formal(mentions: &[SlotMention]) -> bool {
    let mut realloc_count = 0usize;
    for mention in mentions {
        match mention {
            SlotMention::DirectRealloc { .. } | SlotMention::ReadRealloc { .. } => {
                realloc_count += 1;
                if realloc_count > MAX_SLOT_REALLOCS {
                    return false;
                }
            }
            SlotMention::SlotStore | SlotMention::SlotRead => {}
            SlotMention::Other => return false,
        }
    }
    realloc_count > 0
}

/// What the synthetic slot local holds at a normal exit of the function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotExitState {
    /// Exactly one non-null identity-derived tracked site.
    OneLiveNonNull {
        site_is_live: bool,
        held_elsewhere: bool,
    },
    /// Known empty / NULL binding (`!unknown && targets.is_empty()`).
    NullOrEmpty,
    /// Unknown, possibly-null, multiple targets, derived, or unbound.
    Other,
}

/// Decision at a normal exit for one in-out reallocated slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotExitOutcome {
    /// Exempt the slot's single live identity from leak reporting (it is
    /// returned to the caller through `*p`).
    Discharge,
    /// Do not exempt any identity (any live `s0` is reported as a `Leak`; if
    /// no site is live, the adapter refuses fail-closed).
    NoDischarge,
    /// Refuse the exit fail-closed (`inout-realloc-slot-undecided`, `Unknown`).
    Refuse,
}

/// Decide exit discharge for one in-out reallocated slot.
#[must_use]
pub const fn decide_exit(state: SlotExitState) -> SlotExitOutcome {
    match state {
        SlotExitState::OneLiveNonNull {
            site_is_live: true,
            held_elsewhere: false,
        } => SlotExitOutcome::Discharge,
        SlotExitState::NullOrEmpty => SlotExitOutcome::NoDischarge,
        SlotExitState::OneLiveNonNull { .. } | SlotExitState::Other => SlotExitOutcome::Refuse,
    }
}

/// What W4 publishes for a function body with respect to rule 117.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotPublication {
    /// No formal is an in-out reallocated slot: ordinary routes apply.
    Ordinary,
    /// At least one formal is an in-out reallocated slot, but the body is
    /// recursive or did not validate `Safe`: publish nothing.
    Nothing,
    /// Non-recursive body validated `Safe`: publish `resource_slot_moved(slot, nonnull)`.
    SlotMove(Vec<SlotMove>),
}

/// Decide W4 summary publication for a function whose formals have `mentions`.
#[must_use]
pub fn decide_publication(
    formals: &[Vec<SlotMention>],
    recursive: bool,
    validated: bool,
) -> SlotPublication {
    let moves = formals
        .iter()
        .enumerate()
        .filter_map(|(slot, mentions)| {
            classify_formal(mentions).then_some(SlotMove {
                slot,
                nullable: false,
                result: false,
            })
        })
        .collect::<Vec<_>>();
    if moves.is_empty() {
        SlotPublication::Ordinary
    } else if recursive || !validated {
        SlotPublication::Nothing
    } else {
        SlotPublication::SlotMove(moves)
    }
}

/// Mention spelling for shared Rust/Lean vectors:
/// `'d'` = `DirectRealloc { nullable: true }`,
/// `'D'` = `DirectRealloc { nullable: false }`,
/// `'r'` = `ReadRealloc { nullable: true }`,
/// `'R'` = `ReadRealloc { nullable: false }`,
/// `'s'` = `SlotStore`,
/// `'q'` = `SlotRead`,
/// `'o'` = `Other`.
#[cfg(test)]
fn spelled(text: &str) -> Vec<SlotMention> {
    text.chars()
        .map(|c| match c {
            'd' => SlotMention::DirectRealloc { nullable: true },
            'D' => SlotMention::DirectRealloc { nullable: false },
            'r' => SlotMention::ReadRealloc { nullable: true },
            'R' => SlotMention::ReadRealloc { nullable: false },
            's' => SlotMention::SlotStore,
            'q' => SlotMention::SlotRead,
            _ => SlotMention::Other,
        })
        .collect()
}

/// `(mentions, eligible)` shared with `QCore.InOutReallocSlot`
/// (`mention_vectors_hold`).
pub const MENTION_VECTORS: [(&str, bool); 11] = [
    ("dq", true),
    ("D", true),
    ("rs", true),
    ("rsq", true),
    ("Rsq", true),
    ("dddddddd", true),
    ("ddddddddd", false),
    ("q", false),
    ("sq", false),
    ("", false),
    ("dqo", false),
];

/// `(exit_state, outcome)` shared with `QCore.InOutReallocSlot`
/// (`exit_vectors_hold`).
pub const EXIT_VECTORS: [(SlotExitState, SlotExitOutcome); 6] = [
    (
        SlotExitState::OneLiveNonNull {
            site_is_live: true,
            held_elsewhere: false,
        },
        SlotExitOutcome::Discharge,
    ),
    (
        SlotExitState::OneLiveNonNull {
            site_is_live: false,
            held_elsewhere: false,
        },
        SlotExitOutcome::Refuse,
    ),
    (
        SlotExitState::OneLiveNonNull {
            site_is_live: true,
            held_elsewhere: true,
        },
        SlotExitOutcome::Refuse,
    ),
    (
        SlotExitState::OneLiveNonNull {
            site_is_live: false,
            held_elsewhere: true,
        },
        SlotExitOutcome::Refuse,
    ),
    (SlotExitState::NullOrEmpty, SlotExitOutcome::NoDischarge),
    (SlotExitState::Other, SlotExitOutcome::Refuse),
];

/// `(formals, recursive, validated, publication)` shared with
/// `QCore.InOutReallocSlot` (`publication_vectors_hold`).
pub const PUBLICATION_VECTORS: [(&[&str], bool, bool, &str); 9] = [
    (&["rs"], false, true, "0:f"),
    (&["D"], false, true, "0:f"),
    (&["", "rsq"], false, true, "1:f"),
    (&["rs", "D"], false, true, "0:f,1:f"),
    (&["dq"], false, false, "nothing"),
    (&["rs"], true, true, "nothing"),
    (&["rso"], false, true, "ordinary"),
    (&["q"], false, true, "ordinary"),
    (&[""], false, true, "ordinary"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mention_vectors_match() {
        for (text, expected) in MENTION_VECTORS {
            assert_eq!(classify_formal(&spelled(text)), expected, "{text}");
        }
    }

    #[test]
    fn exit_vectors_match() {
        for (state, expected) in EXIT_VECTORS {
            assert_eq!(decide_exit(state), expected, "{state:?}");
        }
    }

    #[test]
    fn publication_vectors_match() {
        for (formals, recursive, validated, expected) in PUBLICATION_VECTORS {
            let parsed = formals.iter().map(|s| spelled(s)).collect::<Vec<_>>();
            let actual = match decide_publication(&parsed, recursive, validated) {
                SlotPublication::Ordinary => "ordinary".to_owned(),
                SlotPublication::Nothing => "nothing".to_owned(),
                SlotPublication::SlotMove(moves) => moves
                    .into_iter()
                    .map(|m| format!("{}:{}", m.slot, if m.nullable { 'n' } else { 'f' }))
                    .collect::<Vec<_>>()
                    .join(","),
            };
            assert_eq!(actual, expected, "{formals:?} {recursive} {validated}");
        }
    }
}
