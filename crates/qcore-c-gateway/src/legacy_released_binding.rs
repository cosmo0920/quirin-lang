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
//! * **Release / consumption through null** ([`release_status`], cards
//!   LOOP-NULL-STORE-AFTER-RELEASE and LOOP-NULL-STORE-ESCAPE): a release
//!   (`Released { nullable: true }`) or consumption (`Consumed { nullable: true }`)
//!   whose contract accepts null, made through a maybe-null, known, identity
//!   binding `source -> {site}`, is the same case split as the non-null edge.
//!   On every path where `site` carries the action's terminal bit (`RELEASED`
//!   for a release, `ESCAPED` for a consumption), `source` is not bound to it
//!   (no `(source, site)` pair in `released_bindings` / `escaped_bindings`), so
//!   `source` is null there and the action is a no-op; on every other path
//!   `site` does not carry that bit. The check therefore reads the status with
//!   that bit stripped, under [`strips_status_bit`]'s premises. This is the
//!   loop back edge of `for (...) { k_free(p); p = NULL; }` and
//!   `for (...) { k_take(p); p = NULL; }`: the store's null fact reaches the
//!   head as the absent pair, and the next iteration's release or consumption
//!   no longer accuses. A non-null contract, a pointer that is never null, or
//!   a summary generation keeps the status whole.
//!
//! Soundness: `RELEASED` (respectively `ESCAPED`) is stripped only when no
//! reaching path binds `source` to `site` while `site` is `RELEASED`
//! (respectively `ESCAPED`). Omitting `p = NULL`, partially clearing `p`, or
//! acting through an un-cleared alias `q` all keep `(var, site)` in
//! `released_bindings` / `escaped_bindings` and preserve `DoubleRelease` /
//! `CustodyConflict`.
//!
//! The Lean model is `QCore.ReleasedBindingCorrelation`
//! (`proof/QCore/ReleasedBindingCorrelation.lean`); [`REFINE_VECTORS`] and
//! [`RELEASE_VECTORS`] are shared with it.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    AbstractPointer, AbstractState, CONTAINED, ESCAPED, LIVE, LegacyInstruction, RELEASED,
};

/// Whether `site` transitioned to `bit` (`RELEASED` or `ESCAPED`) during this
/// transfer (either gaining `bit` or losing `LIVE | CONTAINED` into `bit`).
const fn newly_marked(before: Option<u8>, after: u8, bit: u8) -> bool {
    if after & bit == 0 {
        return false;
    }
    match before {
        None => true,
        Some(prev) => {
            (prev & bit == 0)
                || ((prev & (LIVE | CONTAINED) != 0) && (after & (LIVE | CONTAINED) == 0))
        }
    }
}

/// Decision predicate (`QCore.ReleasedBindingCorrelation.stripsReleased`):
/// whether a non-null refinement or null-accepting action on `source -> {site}`
/// may strip `bit` (`RELEASED` or `ESCAPED`) from `resources[site]`.
const fn strips_status_bit(
    site_is_summary: bool,
    status: u8,
    bit: u8,
    bound_while_bit: bool,
) -> bool {
    !site_is_summary && !bound_while_bit && (status & bit) != 0 && (status & !bit) != 0
}

/// Decision predicate (`QCore.ReleasedBindingCorrelation.stripsReleased`):
/// whether a non-null refinement of `source -> {site}` may strip `RELEASED`
/// from `resources[site]`.
#[cfg(test)]
pub(super) const fn strips_released(
    site_is_summary: bool,
    status: u8,
    bound_while_released: bool,
) -> bool {
    strips_status_bit(site_is_summary, status, RELEASED, bound_while_released)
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
/// cards LOOP-NULL-STORE-AFTER-RELEASE and LOOP-NULL-STORE-ESCAPE): whether a
/// release or consumption through `source -> {site}` reads `site`'s status
/// with its terminal bit (`RELEASED` for a release, `ESCAPED` for an escape)
/// stripped. Only under a contract that accepts null, through a binding that
/// may be null, and only where the non-null refinement itself would strip
/// ([`strips_status_bit`]).
pub(super) const fn release_strips(
    nullable: bool,
    _escape: bool,
    may_be_null: bool,
    refine_strips: bool,
) -> bool {
    nullable && may_be_null && refine_strips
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
    (true, true, true, true, true),
];

/// The status a release or escape through `source` reads for `site` (cards
/// LOOP-NULL-STORE-AFTER-RELEASE and LOOP-NULL-STORE-ESCAPE). `pointer` is
/// `source`'s binding before the action: known, identity, with `site` its only
/// target (the caller has already refused every other shape). Returns `status`
/// unchanged unless [`release_strips`] holds, then `status` without `RELEASED`
/// (for a release) or `ESCAPED` (for an escape). The state is not changed:
/// the action itself writes the site's new status, and the post-transfer hook
/// re-marks every binding to the newly released/escaped site.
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
    let (bit, bound_while_bit) = if escape {
        (
            ESCAPED,
            state.escaped_bindings.contains(&(source.to_owned(), site)),
        )
    } else {
        (
            RELEASED,
            state.released_bindings.contains(&(source.to_owned(), site)),
        )
    };
    let refine = strips_status_bit(
        crate::loop_generations::is_summary(site),
        status,
        bit,
        bound_while_bit,
    );
    if single && release_strips(nullable, escape, pointer.may_be_null, refine) {
        status & !bit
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

/// Conservatively record all sites carrying `bit` (`RELEASED` or `ESCAPED`)
/// that `pointer` may denote for `var`.
fn record_pointer_for_bit(
    bindings: &mut BTreeSet<(String, usize)>,
    var: &str,
    pointer: &AbstractPointer,
    resources: &BTreeMap<usize, u8>,
    bit: u8,
) {
    if pointer.unknown {
        for (&site, &status) in resources {
            if status & bit != 0 {
                bindings.insert((var.to_owned(), site));
            }
        }
    } else {
        for &site in &pointer.targets {
            if resources.get(&site).is_some_and(|s| s & bit != 0) {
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
    state
        .escaped_bindings
        .extend(incoming.escaped_bindings.iter().cloned());
    state.escaped_bindings.retain(|(var, site)| {
        state.pointers.contains_key(var)
            && state.resources.get(site).is_some_and(|s| s & ESCAPED != 0)
    });
}

fn transfer_bindings(
    instruction: &LegacyInstruction,
    before_pointers: &BTreeMap<String, AbstractPointer>,
    before_resources: &BTreeMap<usize, u8>,
    before_bindings: &BTreeSet<(String, usize)>,
    output: &AbstractState,
    bit: u8,
) -> BTreeSet<(String, usize)> {
    let mut bindings = before_bindings.clone();

    // 1. Any site newly transitioned to `bit` marks every binding that
    //    currently points to it (or is unknown).
    for (&site, &after_status) in &output.resources {
        if newly_marked(before_resources.get(&site).copied(), after_status, bit) {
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
            // known), so it carries no released/escaped bindings.
        }
        LegacyInstruction::Alias {
            destination,
            source,
        } => {
            if let Some(pointer) = output.pointers.get(destination) {
                if pointer.unknown {
                    record_pointer_for_bit(
                        &mut bindings,
                        destination,
                        pointer,
                        &output.resources,
                        bit,
                    );
                } else {
                    let source_tracked = before_pointers.contains_key(source);
                    for &site in &pointer.targets {
                        let source_had = if source_tracked {
                            before_bindings.contains(&(source.clone(), site))
                        } else {
                            output.resources.get(&site).is_some_and(|s| s & bit != 0)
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
                    record_pointer_for_bit(&mut bindings, var, pointer, &output.resources, bit);
                }
            }
        }
    }

    // 3. Keep the domain invariant: only currently bound vars and sites
    //    carrying `bit` remain.
    bindings.retain(|(var, site)| {
        output.pointers.contains_key(var)
            && output.resources.get(site).is_some_and(|s| s & bit != 0)
    });
    bindings
}

/// Post-transfer hook, run after `transfer_dispatch`.
pub(super) fn transfer(
    instruction: &LegacyInstruction,
    before_pointers: &BTreeMap<String, AbstractPointer>,
    before_resources: &BTreeMap<usize, u8>,
    before_released_bindings: &BTreeSet<(String, usize)>,
    before_escaped_bindings: &BTreeSet<(String, usize)>,
    output: &mut AbstractState,
) {
    let released = transfer_bindings(
        instruction,
        before_pointers,
        before_resources,
        before_released_bindings,
        output,
        RELEASED,
    );
    let escaped = transfer_bindings(
        instruction,
        before_pointers,
        before_resources,
        before_escaped_bindings,
        output,
        ESCAPED,
    );
    output.released_bindings = released;
    output.escaped_bindings = escaped;
}

/// Non-null edge refinement hook, called from `refine_pointer_null` on the
/// `assume_null == false` edge of a decided single-target, known, identity
/// binding `source -> {site}`.
pub(super) fn refine_non_null(state: &mut AbstractState, source: &str, site: usize) {
    let summary = crate::loop_generations::is_summary(site);
    let bound_while_released = state.released_bindings.contains(&(source.to_owned(), site));
    let bound_while_escaped = state.escaped_bindings.contains(&(source.to_owned(), site));
    let Some(status) = state.resources.get_mut(&site) else {
        return;
    };
    if strips_status_bit(summary, *status, RELEASED, bound_while_released) {
        *status &= !RELEASED;
        state.released_bindings.retain(|(_, s)| *s != site);
    }
    if strips_status_bit(summary, *status, ESCAPED, bound_while_escaped) {
        *status &= !ESCAPED;
        state.escaped_bindings.retain(|(_, s)| *s != site);
    }
}

/// Remove every entry for `site` when `site` is removed on a null edge.
pub(super) fn remove_site(state: &mut AbstractState, site: usize) {
    state.released_bindings.retain(|(_, s)| *s != site);
    state.escaped_bindings.retain(|(_, s)| *s != site);
}

fn rename_bindings(bindings: &mut BTreeSet<(String, usize)>, from: usize, into: usize) {
    let mut updated = BTreeSet::new();
    let mut changed = false;
    for (var, site) in bindings.iter() {
        if *site == from {
            updated.insert((var.clone(), into));
            changed = true;
        } else {
            updated.insert((var.clone(), *site));
        }
    }
    if changed {
        *bindings = updated;
    }
}

/// Rename `from` to `into` across `released_bindings` and `escaped_bindings`
/// during loop-generation shifting.
pub(crate) fn rename(state: &mut AbstractState, from: usize, into: usize) {
    rename_bindings(&mut state.released_bindings, from, into);
    rename_bindings(&mut state.escaped_bindings, from, into);
}

#[cfg(test)]
#[path = "../tests/unit/legacy_released_binding.rs"]
mod tests;
