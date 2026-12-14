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

//! Card **CB-1** (custody breakage: out-parameter as ownership sink; gateway
//! rule 74q): a refused store through an unsanctioned out slot withholds the
//! custody of every identity the stored value may be.
//!
//! # The mechanism this module repairs
//!
//! `*out = v;` where no out-parameter contract or validated summary in force
//! sanctions `*out` is refused (`store through `*out` without an
//! out-parameter contract`, [`super::reject_unsanctioned_store`]): the store
//! may have handed `v`'s identity to the caller, so its custody is no longer
//! decided by this projection. The refused hand-on rule (card
//! W44-LEAK-PIN-AUDIT, `legacy_refused_operands.rs`) is what withdraws `v`'s
//! leak at the next exit, but it reads only the stored binding's **targets**.
//! A binding the state join widened past `MAX_ALIAS_TARGETS` sites has none
//! (`unknown`, targets cleared), so the refused store withdrew nothing and the
//! exit accused every live site `v` may have been: a provisional `Unsafe`
//! resting on the effect the refusal declined to decide.
//! Fluent Bit's `cm_utils_variant_convert` (26af7778,
//! `plugins/processor_content_modifier/cm_utils.c:159-447`) assigns a fresh
//! variant to `tmp` on some twenty branches and ends with `*output_value =
//! tmp; return FLB_TRUE;`; its row read `Unsafe` with leaks at that `return`.
//!
//! # The rule
//!
//! At the refused store, every **live** identity the stored value may be
//! carries an unresolved effect from there on: the binding's targets, and,
//! for an `unknown` binding, every live identity of the state (an unknown
//! binding may be any of them, as [`super::mark_unresolved_effect`] reads
//! one). The set is withdrawn through `refused_operands::withdraw`, the
//! refused hand-on rule's own cascade.
//!
//! # Direction
//!
//! The rule only **adds** sites to `unresolved_effect_sites`, so it only
//! withdraws an accusation: it never discharges an obligation, never makes a
//! report, and fires only beside the store's own `Unsupported` refusal, so
//! the function keeps that refusal and cannot become `Safe` through it. A
//! released, escaped or contained identity is not live and is untouched, so a
//! second release or a use after release of it stays reported. A store of the
//! null constant (`Clear`) or of an unbound value hands on nothing. The
//! callers are untouched: a caller of a declared disposition reads the
//! declaration (rule 11r), and a caller of an undeclared function keeps
//! `call to uncontracted function`, because a body with the refusal publishes
//! no summary.
//!
//! The Lean model is `QCore.UnsanctionedStoreSink`; [`SINK_VECTORS`] are its
//! `sinkVectors`, run against [`stored_sites`] itself.

use std::collections::BTreeSet;

use super::{AbstractPointer, AbstractState, LIVE};

/// The identities a refused store of `value` may have handed on: the live
/// targets of a known binding, and every live identity of `state` for an
/// `unknown` one. `None` (an unbound value) hands on nothing.
pub(super) fn stored_sites(
    state: &AbstractState,
    value: Option<&AbstractPointer>,
) -> BTreeSet<usize> {
    let Some(pointer) = value else {
        return BTreeSet::new();
    };
    let live = |site: &usize| {
        state
            .resources
            .get(site)
            .is_some_and(|status| status & LIVE != 0)
    };
    if pointer.unknown {
        state.resources.keys().copied().filter(live).collect()
    } else {
        pointer.targets.iter().copied().filter(live).collect()
    }
}

/// The hook: read before the refusal poisons the bindings, applied after it.
pub(super) fn withhold(state: &mut AbstractState, sites: &BTreeSet<usize>) {
    if !sites.is_empty() {
        super::refused_operands::withdraw(state, sites);
    }
}

/// The sink vectors shared with `proof/QCore/UnsanctionedStoreSink.lean`
/// (`sinkVectors`): `(label, live sites, released sites, stored binding,
/// withheld sites)`. A binding is `None` (unbound), `Some((targets, false))`
/// (known) or `Some((targets, true))` (unknown, targets cleared by the join).
#[cfg(test)]
pub(crate) type SinkVector = (
    &'static str,
    &'static [usize],
    &'static [usize],
    Option<(&'static [usize], bool)>,
    &'static [usize],
);

#[cfg(test)]
pub(crate) const SINK_VECTORS: &[SinkVector] = &[
    // The cm_utils_variant_convert shape: a widened binding, every live site.
    ("widened", &[1, 2, 3], &[], Some((&[], true)), &[1, 2, 3]),
    // A widened binding leaves a released site alone.
    (
        "widened-beside-released",
        &[1, 2],
        &[3],
        Some((&[], true)),
        &[1, 2],
    ),
    // A known binding: its live targets only, another live site keeps its leak.
    ("known", &[1, 2], &[], Some((&[1], false)), &[1]),
    (
        "known-two",
        &[1, 2, 3],
        &[],
        Some((&[1, 2], false)),
        &[1, 2],
    ),
    // A known binding to a released site hands on nothing live.
    ("known-released", &[2], &[1], Some((&[1], false)), &[]),
    // An unbound value (`*out = q`, `q` untracked) hands on nothing.
    ("unbound", &[1], &[], None, &[]),
    // Nothing live.
    ("empty", &[], &[], Some((&[], true)), &[]),
];

#[cfg(test)]
#[path = "../tests/unit/legacy_unsanctioned_store_sink.rs"]
mod tests;
