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

//! Card **CUSTODY-BREAKAGE-OUT-PARAMETER-SINK**: per-site delivery observation
//! for a sanctioned out slot holding a join of mutually exclusive fresh sites.
//!
//! # The mechanism this module repairs
//!
//! When a function declares a return-code out-parameter disposition (e.g.
//! `ne 0 -> resource_out(o, nullable)`, `eq 0 -> resource_borrowed(o)`),
//! rule 12s(2)'s class row sanctions `*o` and validates each return class.
//! When more than `MAX_ALIAS_TARGETS` (8) mutually exclusive branches each
//! allocate a fresh resource into a local `t` and converge on `*o = t; return 1;`,
//! two caps rejected the body:
//!
//! 1. `AbstractState::join` widened `t` past 8 targets to `unknown` (clearing
//!    `targets` and emitting `alias set exceeded 8 targets and was widened`).
//! 2. `observe_out_slot` treated any multi-target out slot (`targets.len() > 1`)
//!    as `OutSlotValue::Ambiguous`, even when every target was a fresh, live,
//!    mutually exclusive site delivered exactly once.
//!
//! # The rule
//!
//! During a sanctioned out-slot analysis (`track_co_live == true`), every
//! acquisition (or container removal becoming `LIVE`) records `(min(a, b), max(a, b))`
//! in `AbstractState::co_live` for every site `a` already `LIVE` in the state
//! (including `(s, s)` if `s` is re-acquired while already live). Across a join
//! of mutually exclusive branches, `co_live` is the union of the branch sets, so
//! sites acquired on disjoint arms are **not** marked co-live.
//!
//! When joining a binding in a sanctioned out-slot analysis whose target set
//! exceeds `MAX_ALIAS_TARGETS` (up to `MAX_MUTUALLY_EXCLUSIVE_OUT_TARGETS = 64`),
//! widening is deferred iff the binding is known (`!unknown`), carries an
//! identity derivation, and its targets are pairwise non-co-live. Any co-live
//! pair, unknown binding, derived pointer, or count past the bound immediately
//! falls back to the existing fail-closed widening.
//!
//! At an exit, `observe_multi_site` observes a multi-target sanctioned out slot
//! as `OutSlotValue::MutuallyExclusiveSites` iff the binding is known, carries
//! an identity derivation, its targets are pairwise non-co-live, and none
//! carries an indexed collection. `out_slots_match` then checks every delivered
//! site individually: kind match, `SiteDisposition::Live`, nullability,
//! freshness (not a caller parameter site), and disjointness across all
//! claimed out slots and return values. `exempt_sites` likewise exempts a
//! multi-target out slot only when its targets are pairwise mutually exclusive,
//! so a path where two targets are simultaneously live (one leaked) is never
//! exempted.
//!
//! The Lean model is `QCore.WidenedOutSlotDelivery`; its per-slot decision
//! `slotDeliverable` and [`slot_deliverable`] are run against the same
//! single-source rows, `tests/vectors/widened_out_slot_delivery.vectors.json`.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    AbstractPointer, AbstractState, DeliveredSite, EntryCustody, LIVE, LegacyCfg, OutSlotValue,
    ResourceKind, TransferContext, carries_collection, kind_of, site_disposition,
};

/// Upper bound on mutually exclusive fresh sites kept without widening during
/// a sanctioned out-slot analysis. Past this bound, the ordinary fail-closed
/// widening applies.
pub(super) const MAX_MUTUALLY_EXCLUSIVE_OUT_TARGETS: usize = 64;

/// Canonical ordered pair `(min(a, b), max(a, b))`.
pub(super) fn canonical_pair(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Record that `site` is becoming `LIVE` alongside every site already `LIVE`
/// in `state` (including `(site, site)` on self-reacquisition).
///
/// No-op when `state.track_co_live` is `false` (every unsanctioned analysis),
/// preserving their states and work-list schedules unchanged.
pub(super) fn record_co_live(state: &mut AbstractState, site: usize) {
    if !state.track_co_live {
        return;
    }
    for (&existing, &status) in &state.resources {
        if status & LIVE != 0 {
            state.co_live.insert(canonical_pair(existing, site));
        }
    }
}

/// Record pairwise co-liveness among sites already `LIVE` in the entry state.
pub(super) fn record_initial_co_live(state: &mut AbstractState) {
    if !state.track_co_live {
        return;
    }
    let live: Vec<usize> = state
        .resources
        .iter()
        .filter_map(|(&site, &status)| (status & LIVE != 0).then_some(site))
        .collect();
    for (idx, &a) in live.iter().enumerate() {
        for &b in &live[idx + 1..] {
            state.co_live.insert(canonical_pair(a, b));
        }
    }
}

/// The entry state of one analysis. The work list and rule 84's replay (its
/// premise P3) both start here, so the replay cannot miss the co-live tracking
/// of a sanctioned out-slot analysis.
pub(in super::super) fn entry_state(
    entry: &EntryCustody,
    context: &TransferContext<'_>,
) -> AbstractState {
    let mut state = entry.state.clone();
    if !context.sanctioned.is_empty() {
        state.track_co_live = true;
        record_initial_co_live(&mut state);
    }
    state
}

/// Join one edge's output into its successor's incoming state, for the work
/// list and rule 84's replay alike.
pub(in super::super) fn join_edge(
    current: &mut AbstractState,
    edge_output: &AbstractState,
    cfg: &LegacyCfg,
    context: &TransferContext<'_>,
) -> bool {
    current.join_with_options(
        edge_output,
        &cfg.traversal.scalars,
        &cfg.traversal.descriptor_names,
        !context.sanctioned.is_empty(),
    )
}

/// Whether no two sites in `targets` (and no site with itself) were ever
/// simultaneously live on any reaching path.
pub(super) fn are_mutually_exclusive(
    co_live: &BTreeSet<(usize, usize)>,
    targets: &BTreeSet<usize>,
) -> bool {
    for &a in targets {
        if co_live.contains(&(a, a)) {
            return false;
        }
        for &b in targets.range((std::ops::Bound::Excluded(a), std::ops::Bound::Unbounded)) {
            if co_live.contains(&(a, b)) {
                return false;
            }
        }
    }
    true
}

/// Whether `AbstractState::join` may keep `pointer.targets` past
/// `MAX_ALIAS_TARGETS` during a sanctioned out-slot analysis without widening.
pub(super) fn can_defer_widening(
    pointer: &AbstractPointer,
    co_live: &BTreeSet<(usize, usize)>,
) -> bool {
    !pointer.unknown
        && pointer.derivation.is_identity()
        && pointer.targets.len() <= MAX_MUTUALLY_EXCLUSIVE_OUT_TARGETS
        && are_mutually_exclusive(co_live, &pointer.targets)
}

/// Whether `EntryCustody::exempt_sites` may exempt `pointer.targets` as
/// delivered through a sanctioned out slot.
///
/// Single-site and null pointers keep the existing rule; a multi-target out
/// slot is exempted only when its binding is known, identity-derived, and
/// pairwise mutually exclusive (never simultaneously live on any path).
pub(super) fn exemptible_out_pointer(state: &AbstractState, pointer: &AbstractPointer) -> bool {
    if pointer.targets.len() <= 1 {
        return true;
    }
    !pointer.unknown
        && pointer.derivation.is_identity()
        && are_mutually_exclusive(&state.co_live, &pointer.targets)
}

/// Per-site observation of a multi-target sanctioned out slot (`targets.len() > 1`).
///
/// Returns `OutSlotValue::MutuallyExclusiveSites` iff the binding is known,
/// identity-derived, pairwise mutually exclusive, and no target carries an
/// indexed collection; otherwise `OutSlotValue::Ambiguous` (fail-closed).
pub(super) fn observe_multi_site(
    state: &AbstractState,
    pointer: &AbstractPointer,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> OutSlotValue {
    if pointer.unknown
        || !pointer.derivation.is_identity()
        || pointer.targets.is_empty()
        || !are_mutually_exclusive(&state.co_live, &pointer.targets)
        || pointer
            .targets
            .iter()
            .any(|site| carries_collection(state, *site))
    {
        return OutSlotValue::Ambiguous;
    }
    let delivered = pointer
        .targets
        .iter()
        .copied()
        .map(|site| DeliveredSite {
            site,
            nullable: pointer.may_be_null || state.nullable_sites.contains(&site),
            disposition: site_disposition(state, site),
            kind: kind_of(kinds, site),
        })
        .collect();
    OutSlotValue::MutuallyExclusiveSites(delivered)
}

/// Pure query struct matching `QCore.WidenedOutSlotDelivery.SlotQuery`
/// and the single-source vectors `widened_out_slot_delivery.vectors.json`.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct SlotQuery {
    pub(super) sanctioned: bool,
    pub(super) known: bool,
    pub(super) identity_derivation: bool,
    pub(super) non_empty: bool,
    pub(super) mutually_exclusive: bool,
    pub(super) all_live: bool,
    pub(super) all_fresh: bool,
    pub(super) all_kind_match: bool,
    pub(super) nullability_ok: bool,
    pub(super) disjoint_claims: bool,
}

/// Pure boolean decision matching `QCore.WidenedOutSlotDelivery.slotDeliverable`
/// and the single-source vectors `widened_out_slot_delivery.vectors.json`.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn slot_deliverable(q: &SlotQuery) -> bool {
    q.sanctioned
        && q.known
        && q.identity_derivation
        && q.non_empty
        && q.mutually_exclusive
        && q.all_live
        && q.all_fresh
        && q.all_kind_match
        && q.nullability_ok
        && q.disjoint_claims
}

#[cfg(test)]
#[path = "../tests/unit/legacy_widened_out_slot.rs"]
mod tests;
