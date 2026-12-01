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

//! Card **CROSS-UNIT-OBLIGATION-CARRY** (rule 4c, amended): a W4 home row's
//! residual rule-package obligations cross one import.
//!
//! Before this card the exporter withheld a `Safe` home row carrying a
//! package obligation (card ARM-OBLIGATIONS): the import had no slot for it,
//! so the caller's row would have shed it. Now:
//!
//! * **Export** ([`residual`]): a home row crosses only when it is `Safe`,
//!   has no diagnostic and carries no open obligation (an open obligation
//!   already keeps it out of `Safe`); its named premises are its residual
//!   obligations, and the export carries them.
//! * **Slot**: the caller's environment holds them per imported name
//!   (`ResourceContracts::cross_unit_import_obligations`), restricted with
//!   the import to the homes the caller holds.
//! * **Check** ([`agrees`]): the certificate check replays every held home
//!   and compares the slot with the replayed rows' premises, exactly, as it
//!   compares the contracts and identities. A slot that drops, adds or
//!   changes a premise (a stale home, a missing premise) refuses the import,
//!   and so does a replayed home row that is no longer `Safe` or now carries
//!   an open obligation. A home whose environment itself holds an import
//!   obligation is refused like any other imported home dependency (one hop).
//! * **Carriage** ([`carried`]): every unit analysis carries each held
//!   import's premises into its frame, attributed to the imported name
//!   (card ARM-OBLIGATIONS-UNIT-GRAIN's declaration grain), so every row
//!   whose derivation reaches the import lists them among its assumptions.
//!   A premise is never replayed in the caller's context: it is carried.
//!
//! `QCore.CrossUnitObligationCarry` models the law; [`EXPORT_VECTORS`] and
//! [`CHECK_VECTORS`] are its `exportVectors` and `checkVectors`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{CrossUnitObligation, ResourceContracts};

use crate::arm_obligations::{Carriage, Carried};

/// The residual obligations an exported home row carries: its named
/// premises, or `None` when the row cannot cross (not `Safe`, a diagnostic,
/// or an open obligation).
pub(crate) fn residual(
    row: &crate::legacy_c::LegacyFunctionSummary,
) -> Option<BTreeSet<CrossUnitObligation>> {
    decide(
        row.status == crate::legacy_c::AnalysisStatus::Safe,
        row.diagnostics.is_empty(),
        &row.rule_obligations,
    )
}

/// [`residual`]'s decision (`QCore.CrossUnitObligationCarry.exportOf`).
pub(crate) fn decide(
    safe: bool,
    clean: bool,
    carried: &Carried,
) -> Option<BTreeSet<CrossUnitObligation>> {
    (safe && clean && carried.open.is_empty()).then(|| {
        carried
            .premises
            .iter()
            .map(|carriage| CrossUnitObligation {
                rule: carriage.rule.clone(),
                name: carriage.name.clone(),
            })
            .collect()
    })
}

/// Whether an import slot equals the replayed homes' residual obligations
/// (the slot condition of `QCore.CrossUnitObligationCarry.check`). Only nonempty sets are held.
pub(crate) fn agrees(
    slot: &BTreeMap<String, BTreeSet<CrossUnitObligation>>,
    replayed: &BTreeMap<String, BTreeSet<CrossUnitObligation>>,
) -> bool {
    let held = |map: &BTreeMap<String, BTreeSet<CrossUnitObligation>>| {
        map.iter()
            .filter(|(_, set)| !set.is_empty())
            .map(|(name, set)| (name.clone(), set.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    held(slot) == held(replayed)
}

/// The carriage of every held import's residual obligations, attributed to
/// the imported name, for a unit frame
/// (`arm_obligations::Frame::carry_declarations`).
pub(crate) fn carried(environment: &ResourceContracts) -> BTreeMap<String, Carried> {
    environment
        .carried_import_obligations()
        .into_iter()
        .map(|(name, obligations)| {
            (
                name.clone(),
                Carried {
                    premises: obligations
                        .iter()
                        .map(|obligation| Carriage {
                            rule: obligation.rule.clone(),
                            name: obligation.name.clone(),
                        })
                        .collect(),
                    open: BTreeSet::new(),
                },
            )
        })
        .collect()
}

/// One `EXPORT_VECTORS` row.
#[cfg(test)]
pub(crate) type ExportVector = (
    bool,
    bool,
    bool,
    &'static [&'static str],
    Option<&'static [&'static str]>,
);

/// `QCore.CrossUnitObligationCarry.exportVectors`: (home row `Safe`, no
/// diagnostic, carries an open obligation, its premises) and the premises
/// the export carries (`None`: withheld).
#[cfg(test)]
pub(crate) const EXPORT_VECTORS: &[ExportVector] = &[
    (true, true, false, &[], Some(&[])),
    (true, true, false, &["p"], Some(&["p"])),
    (true, true, false, &["p", "q"], Some(&["p", "q"])),
    (true, true, true, &["p"], None),
    (true, false, false, &["p"], None),
    (false, true, false, &["p"], None),
    (false, false, true, &[], None),
];

/// `QCore.CrossUnitObligationCarry.checkVectors`: the import slot and the
/// replayed home's premises for one name, and whether the check accepts.
#[cfg(test)]
pub(crate) const CHECK_VECTORS: &[(&[&str], &[&str], bool)] = &[
    (&[], &[], true),
    (&["p"], &["p"], true),
    (&["p", "q"], &["p", "q"], true),
    (&[], &["p"], false),
    (&["p"], &[], false),
    (&["p"], &["q"], false),
    (&["p"], &["p", "q"], false),
];

#[cfg(test)]
#[path = "../tests/unit/cross_unit_carry.rs"]
mod tests;
