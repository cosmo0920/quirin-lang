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

//! Binding-status correlation for `RELEASED` sites across null-cleared joins.
//!
//! When a pointer `p` is conditionally released and then cleared to `NULL`
//! (`if (cond) { release(p); p = NULL; }`), the non-relational pointwise join
//! merges `pointers["p"]` to `{ targets: {site}, may_be_null: true }` and
//! `resources[site]` to `LIVE | RELEASED`. A subsequent non-null guard
//! (`if (p)` or `if (key_matches && p)`) narrows `p.may_be_null = false`,
//! but without correlating `p` with `site`'s `RELEASED` bit, `resources[site]`
//! retains `RELEASED` and a release inside the guard falsely reports
//! `DoubleRelease`.
//!
//! This module tracks [`super::AbstractState::released_bindings`]: the set of
//! `(var, site)` pairs for which some reaching path binds `var` to `site` (or
//! `unknown`) while `site` carries `RELEASED`.
//!
//! * **Mark** ([`mark_released`]): when `site` becomes `RELEASED`, every
//!   binding whose `targets` contain `site` or whose `unknown` flag is set is
//!   recorded.
//! * **Transfer** ([`transfer`]): after a node's transfer, any newly-released
//!   site marks all live bindings to it; any overwritten variable drops its old
//!   pairs (`Clear` adds nothing; `Alias` copies pairs from `source`; any other
//!   rebind conservatively records all `RELEASED` targets of its new binding).
//! * **Join** ([`join`]): pure set union, restricted to currently bound
//!   variables and currently `RELEASED` sites.
//! * **Refine** ([`refine_non_null`]): on the non-null edge of a decided
//!   single-target, known, identity null test `source -> {site}` (never a
//!   summary generation), if `(source, site)` is absent from
//!   `released_bindings` and `resources[site]` carries both `RELEASED` and a
//!   non-`RELEASED` bit, `RELEASED` is stripped from `resources[site]` on that
//!   edge (and `( _, site )` removed from `released_bindings`).
//!
//! * **Release through null** ([`release_status`], card
//!   LOOP-NULL-STORE-AFTER-RELEASE): a release whose contract accepts null
//!   (`k_free(p)` with `Released { nullable: true }`) through a maybe-null,
//!   known, identity binding `source -> {site}` is the same case split as the
//!   non-null edge. On every path where `site` is `RELEASED`, `source` is not
//!   bound to it (no `(source, site)` pair), so `source` is null there and the
//!   release is a no-op; on every other path `site` is not `RELEASED`. The
//!   double-release check therefore reads the status with `RELEASED`
//!   stripped, under exactly [`strips_released`]'s premises. This is the
//!   loop back edge of `for (...) { k_free(p); p = NULL; }`: the store's null
//!   fact reaches the head as the absent pair, and the next iteration's
//!   release no longer accuses. An escape (consumption), a non-null contract,
//!   a pointer that is never null, or a summary generation keeps the status
//!   whole.
//!
//! Soundness: `RELEASED` is stripped only when no reaching path binds `source`
//! to `site` while `site` is `RELEASED`. Omitting `p = NULL`, partially
//! clearing `p`, or releasing through an un-cleared alias `q` all keep
//! `(var, site)` in `released_bindings` and preserve `DoubleRelease`.
//!
//! The Lean model is `QCore.ReleasedBindingCorrelation`
//! (`proof/QCore/ReleasedBindingCorrelation.lean`); [`REFINE_VECTORS`] is
//! shared with it.

use std::collections::{BTreeMap, BTreeSet};

use super::{AbstractPointer, AbstractState, CONTAINED, LIVE, LegacyInstruction, RELEASED};

/// Whether `site` transitioned to `RELEASED` during this transfer (either
/// gaining `RELEASED` or losing `LIVE | CONTAINED` into `RELEASED`).
const fn newly_released(before: Option<u8>, after: u8) -> bool {
    if after & RELEASED == 0 {
        return false;
    }
    match before {
        None => true,
        Some(prev) => {
            (prev & RELEASED == 0)
                || ((prev & (LIVE | CONTAINED) != 0) && (after & (LIVE | CONTAINED) == 0))
        }
    }
}

/// Decision predicate (`QCore.ReleasedBindingCorrelation.stripsReleased`):
/// whether a non-null refinement of `source -> {site}` may strip `RELEASED`
/// from `resources[site]`.
pub(super) const fn strips_released(
    site_is_summary: bool,
    status: u8,
    bound_while_released: bool,
) -> bool {
    !site_is_summary
        && !bound_while_released
        && (status & RELEASED) != 0
        && (status & !RELEASED) != 0
}

/// `(site_is_summary, has_released, has_other_status, bound_while_released, strips)`,
/// shared with `QCore.ReleasedBindingCorrelation.refineVectors` row by row.
#[cfg(test)]
pub(crate) const REFINE_VECTORS: [(bool, bool, bool, bool, bool); 16] = [
    (false, false, false, false, false),
    (false, false, false, true, false),
    (false, false, true, false, false),
    (false, false, true, true, false),
    (false, true, false, false, false),
    (false, true, false, true, false),
    (false, true, true, false, true),
    (false, true, true, true, false),
    (true, false, false, false, false),
    (true, false, false, true, false),
    (true, false, true, false, false),
    (true, false, true, true, false),
    (true, true, false, false, false),
    (true, true, false, true, false),
    (true, true, true, false, false),
    (true, true, true, true, false),
];

/// Decision predicate (`QCore.ReleasedBindingCorrelation.releaseStrips`,
/// card LOOP-NULL-STORE-AFTER-RELEASE): whether a release through
/// `source -> {site}` reads `site`'s status with `RELEASED` stripped. Only a
/// release (never an escape) under a contract that accepts null, through a
/// binding that may be null, and only where the non-null refinement itself
/// would strip ([`strips_released`]).
pub(super) const fn release_strips(
    nullable: bool,
    escape: bool,
    may_be_null: bool,
    refine_strips: bool,
) -> bool {
    nullable && !escape && may_be_null && refine_strips
}

/// `(nullable, escape, may_be_null, refine_strips, strips)`, shared with
/// `QCore.ReleasedBindingCorrelation.releaseVectors` row by row.
#[cfg(test)]
pub(crate) const RELEASE_VECTORS: [(bool, bool, bool, bool, bool); 16] = [
    (false, false, false, false, false),
    (false, false, false, true, false),
    (false, false, true, false, false),
    (false, false, true, true, false),
    (false, true, false, false, false),
    (false, true, false, true, false),
    (false, true, true, false, false),
    (false, true, true, true, false),
    (true, false, false, false, false),
    (true, false, false, true, false),
    (true, false, true, false, false),
    (true, false, true, true, true),
    (true, true, false, false, false),
    (true, true, false, true, false),
    (true, true, true, false, false),
    (true, true, true, true, false),
];

/// The status a release or escape through `source` reads for `site` (card
/// LOOP-NULL-STORE-AFTER-RELEASE). `pointer` is `source`'s binding before
/// the action: known, identity, with `site` its only target (the caller has
/// already refused every other shape). Returns `status` unchanged unless
/// [`release_strips`] holds, then `status` without `RELEASED`. The state is
/// not changed: the action itself writes the site's new status, and the
/// post-transfer hook re-marks every binding to the newly released site.
pub(super) fn release_status(
    state: &AbstractState,
    source: &str,
    pointer: &AbstractPointer,
    site: usize,
    status: u8,
    nullable: bool,
    escape: bool,
) -> u8 {
    let single = !pointer.unknown
        && pointer.derivation.is_identity()
        && pointer.targets.len() == 1
        && pointer.targets.contains(&site);
    let bound_while_released = state.released_bindings.contains(&(source.to_owned(), site));
    let refine = strips_released(
        crate::loop_generations::is_summary(site),
        status,
        bound_while_released,
    );
    if single && release_strips(nullable, escape, pointer.may_be_null, refine) {
        status & !RELEASED
    } else {
        status
    }
}

/// Record every binding currently targeting `site` (or `unknown`) as bound
/// while `site` is `RELEASED`.
pub(super) fn mark_released(state: &mut AbstractState, site: usize) {
    for (var, pointer) in &state.pointers {
        if pointer.unknown || pointer.targets.contains(&site) {
            state.released_bindings.insert((var.clone(), site));
        }
    }
}

/// Conservatively record all `RELEASED` sites that `pointer` may denote for
/// `var`.
fn record_pointer_released(
    bindings: &mut BTreeSet<(String, usize)>,
    var: &str,
    pointer: &AbstractPointer,
    resources: &BTreeMap<usize, u8>,
) {
    if pointer.unknown {
        for (&site, &status) in resources {
            if status & RELEASED != 0 {
                bindings.insert((var.to_owned(), site));
            }
        }
    } else {
        for &site in &pointer.targets {
            if resources.get(&site).is_some_and(|s| s & RELEASED != 0) {
                bindings.insert((var.to_owned(), site));
            }
        }
    }
}

/// Join hook, run after the pointer and resource joins in
/// [`super::AbstractState::join`].
pub(super) fn join(state: &mut AbstractState, incoming: &AbstractState) {
    state
        .released_bindings
        .extend(incoming.released_bindings.iter().cloned());
    state.released_bindings.retain(|(var, site)| {
        state.pointers.contains_key(var)
            && state.resources.get(site).is_some_and(|s| s & RELEASED != 0)
    });
}

/// Post-transfer hook, run after `transfer_dispatch`.
pub(super) fn transfer(
    instruction: &LegacyInstruction,
    before_pointers: &BTreeMap<String, AbstractPointer>,
    before_resources: &BTreeMap<usize, u8>,
    before_bindings: &BTreeSet<(String, usize)>,
    output: &mut AbstractState,
) {
    let mut bindings = before_bindings.clone();

    // 1. Any site newly transitioned to RELEASED marks every binding that
    //    currently points to it (or is unknown).
    for (&site, &after_status) in &output.resources {
        if newly_released(before_resources.get(&site).copied(), after_status) {
            for (var, pointer) in &output.pointers {
                if pointer.unknown || pointer.targets.contains(&site) {
                    bindings.insert((var.clone(), site));
                }
            }
        }
    }

    // 2. Overwritten / rebound variables drop their previous pairs and adopt
    //    only what their new value can denote.
    let mut rebound = super::rebound_names(instruction)
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    match instruction {
        LegacyInstruction::Clear { destination } | LegacyInstruction::Alias { destination, .. } => {
            rebound.insert(destination.clone());
        }
        _ => {}
    }

    for var in &rebound {
        bindings.retain(|(name, _)| name != var);
    }

    match instruction {
        LegacyInstruction::Clear { .. } => {
            // `Clear` binds the destination to the null constant (no targets,
            // known), so it carries no released bindings.
        }
        LegacyInstruction::Alias {
            destination,
            source,
        } => {
            if let Some(pointer) = output.pointers.get(destination) {
                if pointer.unknown {
                    record_pointer_released(&mut bindings, destination, pointer, &output.resources);
                } else {
                    let source_tracked = before_pointers.contains_key(source);
                    for &site in &pointer.targets {
                        let source_had = if source_tracked {
                            before_bindings.contains(&(source.clone(), site))
                        } else {
                            output
                                .resources
                                .get(&site)
                                .is_some_and(|s| s & RELEASED != 0)
                        };
                        if source_had {
                            bindings.insert((destination.clone(), site));
                        }
                    }
                }
            }
        }
        _ => {
            for var in &rebound {
                if let Some(pointer) = output.pointers.get(var) {
                    record_pointer_released(&mut bindings, var, pointer, &output.resources);
                }
            }
        }
    }

    // 3. Keep the domain invariant: only currently bound vars and RELEASED
    //    sites remain.
    bindings.retain(|(var, site)| {
        output.pointers.contains_key(var)
            && output
                .resources
                .get(site)
                .is_some_and(|s| s & RELEASED != 0)
    });
    output.released_bindings = bindings;
}

/// Non-null edge refinement hook, called from `refine_pointer_null` on the
/// `assume_null == false` edge of a decided single-target, known, identity
/// binding `source -> {site}`.
pub(super) fn refine_non_null(state: &mut AbstractState, source: &str, site: usize) {
    let summary = crate::loop_generations::is_summary(site);
    let bound_while_released = state.released_bindings.contains(&(source.to_owned(), site));
    let Some(status) = state.resources.get_mut(&site) else {
        return;
    };
    if strips_released(summary, *status, bound_while_released) {
        *status &= !RELEASED;
        state.released_bindings.retain(|(_, s)| *s != site);
    }
}

/// Remove every entry for `site` when `site` is removed on a null edge.
pub(super) fn remove_site(state: &mut AbstractState, site: usize) {
    state.released_bindings.retain(|(_, s)| *s != site);
}

/// Rename `from` to `into` across `released_bindings` during loop-generation
/// shifting.
pub(crate) fn rename(state: &mut AbstractState, from: usize, into: usize) {
    let mut updated = BTreeSet::new();
    let mut changed = false;
    for (var, site) in &state.released_bindings {
        if *site == from {
            updated.insert((var.clone(), into));
            changed = true;
        } else {
            updated.insert((var.clone(), *site));
        }
    }
    if changed {
        state.released_bindings = updated;
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_released_binding.rs"]
mod tests;
