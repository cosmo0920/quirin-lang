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

//! Card **CROSS-MODULE-POINTER-LINK** — opt-in, fail-closed join of
//! [`UnitPointerPlaceSummary`] records over a closed set of linked translation
//! units for a shared [`PointerPlaceIdentity`].
//!
//! Per `docs/plans/fragment-linking/README.md` and
//! `docs/reports/cross-module-pointer-census-linked/README.md`, this module
//! decides a [`PointerPlaceIdentity`] **only** when:
//!
//! 1. Opt-in linking is explicitly enabled (`LinkPointerPlaceConfig::enabled == true`);
//!    when disabled, batch linking is a byte-identical no-op.
//! 2. Every unit able to name the place in the declared closed world supplies a
//!    replay-verified ([`verify_summary_replay`]) [`SummaryStanding::Closed`]
//!    summary matching the place's target and configuration. Any `Open` unit,
//!    missing unit, digest mismatch, or runtime-loaded plugin
//!    (`has_runtime_plugins == true`) able to name the place stays `Unknown`.
//! 3. General-purpose records (`mk_ptr_t.data`, `rd_chariov_s.ptr`,
//!    `mk_list.next`, `cfl_list.next`, `list_head.next`, `iovec.iov_base`, etc.)
//!    are refused fail-closed (`Unknown`) because they name one field shared by
//!    many unrelated objects.
//! 4. **First slice:** a non-union C `struct` record field where a single unit
//!    both stores and releases (owns) the pointer and every other unit only
//!    reads or borrows it — with no escapes, no cross-unit release, and no
//!    conflicting unguarded concurrent writes — discharges to [`Verdict::Safe`].
//!    Cross-unit accusations stay [`Verdict::Unknown`] until one concrete path
//!    and one concrete object are shown (never false-positive
//!    [`Verdict::Unsafe`]).
//!
//! Lean 4 parity: `proof/QCore/PointerPlaceLink.lean` audited by
//! `proof/AuditPointerPlaceLink.lean` (including monotonicity under unit
//! addition `adding_unit_never_promotes_unknown_to_safe`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};

use crate::pointer_place_identity::PointerPlaceIdentity;
use crate::pointer_place_summary::{
    GuardContext, PlaceUseKind, PlaceUseSite, SummaryOpenCause, ThreadContext,
    UnitPointerPlaceSummary, verify_summary_replay,
};

/// Built-in denylist of general-purpose record tags whose pointer fields name
/// unrelated objects across a codebase (per
/// `docs/reports/cross-module-pointer-census-linked/README.md`).
const GENERAL_PURPOSE_RECORD_TAGS: &[&str] = &[
    "mk_ptr_t",
    "rd_chariov_s",
    "mk_list",
    "cfl_list",
    "list_head",
    "iovec",
    "rd_buf_t",
    "rd_slice_t",
];

/// Built-in denylist of `(record_tag, leaf_field)` pairs for general-purpose
/// records.
const GENERAL_PURPOSE_RECORD_FIELDS: &[(&str, &str)] = &[
    ("mk_ptr_t", "data"),
    ("rd_chariov_s", "ptr"),
    ("mk_list", "next"),
    ("mk_list", "prev"),
    ("cfl_list", "next"),
    ("cfl_list", "prev"),
    ("list_head", "next"),
    ("list_head", "prev"),
    ("iovec", "iov_base"),
];

/// Opt-in configuration for joining per-unit [`UnitPointerPlaceSummary`]
/// records across a closed set of linked translation units.
///
/// Defaults to `enabled: false`, preserving byte-identical behavior on all
/// existing routes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPointerPlaceConfig {
    /// Master opt-in switch. When `false`, linking is a byte-identical no-op.
    pub enabled: bool,
    /// Whether runtime-loaded plugins (`dlopen` / shared objects) may be loaded
    /// and could name or mutate the place outside `closed_units`.
    pub has_runtime_plugins: bool,
    /// Declared closed set of translation unit identifiers able to name the
    /// place. Every unit in this set must provide a replay-verified `Closed`
    /// summary.
    pub closed_units: BTreeSet<String>,
    /// Additional caller-supplied general-purpose record tags (`struct foo` or
    /// `foo`) or record-field patterns (`foo.bar` / `struct foo::bar`) to
    /// refuse fail-closed on top of the built-in denylist.
    pub extra_general_purpose_records: BTreeSet<String>,
}

impl LinkPointerPlaceConfig {
    /// Construct an enabled closed-world configuration for `closed_units` with
    /// no runtime plugins and no extra denylist entries.
    #[must_use]
    pub fn enabled_closed_world<I, S>(closed_units: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            enabled: true,
            has_runtime_plugins: false,
            closed_units: closed_units.into_iter().map(Into::into).collect(),
            extra_general_purpose_records: BTreeSet::new(),
        }
    }
}

/// Structured fail-closed refusal reason explaining why a
/// [`PointerPlaceIdentity`] remained [`Verdict::Unknown`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointerPlaceLinkRefusal {
    /// Opt-in cross-module pointer linking is disabled (`enabled == false`).
    OptInDisabled,
    /// A runtime-loaded plugin (`dlopen` / shared object) can name the place
    /// outside the closed set of linked units.
    RuntimePluginCanNamePlace,
    /// Place kind is outside the first slice (currently only non-union
    /// `RecordField` places are admitted).
    UnsupportedPlaceKind { kind: String },
    /// General-purpose record or generic container field (`mk_ptr_t.data`,
    /// `rd_chariov_s.ptr`, `mk_list.next`, etc.) refused fail-closed.
    GeneralPurposeRecordRefused {
        record_tag: String,
        field_path: String,
    },
    /// Declared `closed_units` set is empty.
    EmptyClosedUnitSet,
    /// One or more translation units declared in `closed_units` are missing
    /// from the supplied unit summaries.
    MissingUnitsInClosedSet { missing_units: Vec<String> },
    /// A unit summary failed canonical SHA-256 replay verification
    /// (`verify_summary_replay`).
    DigestVerificationFailed { unit_id: String },
    /// Duplicate unit summaries with differing contents were supplied for the
    /// same `unit_id`.
    DuplicateUnitSummary { unit_id: String },
    /// A unit summary's `target` or `config_id` disagrees with the place
    /// identity.
    TargetOrConfigMismatch { unit_id: String },
    /// At least one unit able to name the place has an `Open` summary
    /// (carrying its blocking [`SummaryOpenCause`]s).
    OpenUnitSummary {
        unit_id: String,
        causes: Vec<SummaryOpenCause>,
    },
    /// One or more units escape the pointer value held in the place.
    PlaceEscapes { units: Vec<String> },
    /// No unit in the closed world stores into the place.
    NoOwnerUnit,
    /// More than one unit stores into the place (outside the single-owner
    /// first slice).
    MultipleStoringUnits { units: Vec<String> },
    /// The single storing unit never releases the place, and no release is
    /// established in the first slice.
    NoReleasingUnit { owner_unit: String },
    /// A unit other than the storing owner releases the place, or multiple
    /// units release it (cross-unit / conflicting release stays `Unknown`).
    CrossUnitRelease {
        owner_unit: String,
        releasing_units: Vec<String>,
    },
    /// Concurrent or unknown-thread accesses lack a proven common lock/mutex
    /// guard across all uses of the place.
    UnguardedConcurrentAccess { units: Vec<String> },
    /// Cross-unit accusation cannot be promoted to `Unsafe` until one concrete
    /// path and one concrete object are shown.
    CrossUnitAccusationUnproved { detail: String },
}

impl fmt::Display for PointerPlaceLinkRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OptInDisabled => f.write_str("cross-module pointer linking is disabled"),
            Self::RuntimePluginCanNamePlace => {
                f.write_str("runtime-loaded plugin can name pointer place outside closed world")
            }
            Self::UnsupportedPlaceKind { kind } => {
                write!(f, "pointer place kind `{kind}` is outside the first slice")
            }
            Self::GeneralPurposeRecordRefused {
                record_tag,
                field_path,
            } => write!(
                f,
                "general-purpose record `{record_tag}.{field_path}` is refused fail-closed"
            ),
            Self::EmptyClosedUnitSet => {
                f.write_str("closed_units set is empty; cannot establish closed world")
            }
            Self::MissingUnitsInClosedSet { missing_units } => write!(
                f,
                "missing unit summaries in closed world: {}",
                missing_units.join(", ")
            ),
            Self::DigestVerificationFailed { unit_id } => write!(
                f,
                "summary SHA-256 replay verification failed for unit `{unit_id}`"
            ),
            Self::DuplicateUnitSummary { unit_id } => {
                write!(f, "conflicting duplicate summary for unit `{unit_id}`")
            }
            Self::TargetOrConfigMismatch { unit_id } => write!(
                f,
                "unit `{unit_id}` target or config_id disagrees with pointer place identity"
            ),
            Self::OpenUnitSummary { unit_id, causes } => {
                let labels: Vec<&str> = causes.iter().map(|c| c.as_str()).collect();
                write!(
                    f,
                    "unit `{unit_id}` has Open summary ({})",
                    labels.join(", ")
                )
            }
            Self::PlaceEscapes { units } => {
                write!(f, "pointer place escapes in unit(s): {}", units.join(", "))
            }
            Self::NoOwnerUnit => f.write_str("no storing owner unit found in closed world"),
            Self::MultipleStoringUnits { units } => write!(
                f,
                "multiple units store into pointer place: {}",
                units.join(", ")
            ),
            Self::NoReleasingUnit { owner_unit } => write!(
                f,
                "storing owner unit `{owner_unit}` does not release pointer place"
            ),
            Self::CrossUnitRelease {
                owner_unit,
                releasing_units,
            } => write!(
                f,
                "cross-unit or conflicting release for owner `{owner_unit}` by: {}",
                releasing_units.join(", ")
            ),
            Self::UnguardedConcurrentAccess { units } => write!(
                f,
                "unguarded or disjointly locked concurrent access in unit(s): {}",
                units.join(", ")
            ),
            Self::CrossUnitAccusationUnproved { detail } => {
                write!(f, "unproved cross-unit accusation stays Unknown: {detail}")
            }
        }
    }
}

/// Outcome of joining per-unit pointer-place summaries for one
/// [`PointerPlaceIdentity`].
///
/// Hard invariant: `verdict` is strictly [`Verdict::Safe`] or
/// [`Verdict::Unknown`] — this linker **never** publishes [`Verdict::Unsafe`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerPlaceLinkDecision {
    /// Canonical key of the decided [`PointerPlaceIdentity`].
    pub place_key: String,
    /// Link verdict: [`Verdict::Safe`] iff all closed-world first-slice
    /// conditions hold; otherwise [`Verdict::Unknown`]. Never [`Verdict::Unsafe`].
    pub verdict: Verdict,
    /// The single unit that both stores and releases the place when `Safe`.
    pub owner_unit: Option<String>,
    /// Units that only read or borrow the place when `Safe`.
    pub reader_units: BTreeSet<String>,
    /// Structured refusal reason when `verdict == Verdict::Unknown`.
    pub refusal: Option<PointerPlaceLinkRefusal>,
}

impl PointerPlaceLinkDecision {
    fn safe(place_key: String, owner_unit: String, reader_units: BTreeSet<String>) -> Self {
        Self {
            place_key,
            verdict: Verdict::Safe,
            owner_unit: Some(owner_unit),
            reader_units,
            refusal: None,
        }
    }

    fn unknown(place_key: String, refusal: PointerPlaceLinkRefusal) -> Self {
        Self {
            place_key,
            verdict: Verdict::Unknown,
            owner_unit: None,
            reader_units: BTreeSet::new(),
            refusal: Some(refusal),
        }
    }

    /// Returns `true` iff this place discharged to [`Verdict::Safe`].
    #[must_use]
    pub const fn is_safe(&self) -> bool {
        matches!(self.verdict, Verdict::Safe)
    }

    /// Returns `true` iff this place remained fail-closed [`Verdict::Unknown`].
    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        matches!(self.verdict, Verdict::Unknown)
    }

    /// Returns the structured refusal reason when [`Verdict::Unknown`].
    #[must_use]
    pub const fn refusal(&self) -> Option<&PointerPlaceLinkRefusal> {
        self.refusal.as_ref()
    }
}

/// Normalize a C record tag by stripping a leading `struct ` or `union `
/// keyword and surrounding whitespace.
fn normalize_record_tag(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("struct ")
        .or_else(|| trimmed.strip_prefix("union "))
        .map_or(trimmed, str::trim)
}

/// Returns `true` iff `place` names a general-purpose record or generic
/// container field (`mk_ptr_t.data`, `rd_chariov_s.ptr`, `mk_list.next`, etc.)
/// that must be refused fail-closed.
#[must_use]
pub fn is_general_purpose_record(
    place: &PointerPlaceIdentity,
    extra_denylist: &BTreeSet<String>,
) -> bool {
    let PointerPlaceIdentity::RecordField {
        record_tag,
        field_path,
        ..
    } = place
    else {
        return false;
    };

    let norm_tag = normalize_record_tag(record_tag);
    if GENERAL_PURPOSE_RECORD_TAGS.contains(&norm_tag) {
        return true;
    }

    let joined_dot = field_path.join(".");
    let leaf_field = field_path.last().map(String::as_str).unwrap_or("");
    if GENERAL_PURPOSE_RECORD_FIELDS
        .iter()
        .any(|(tag, field)| *tag == norm_tag && (*field == leaf_field || *field == joined_dot))
    {
        return true;
    }

    let dotted_full = format!("{norm_tag}.{joined_dot}");
    let colon_full = format!("{norm_tag}::{joined_dot}");
    let dotted_leaf = format!("{norm_tag}.{leaf_field}");

    for entry in extra_denylist {
        let norm_entry = normalize_record_tag(entry);
        if norm_entry == norm_tag
            || norm_entry == dotted_full
            || norm_entry == colon_full
            || norm_entry == dotted_leaf
        {
            return true;
        }
    }

    false
}

/// Check whether all observed uses of a place across all units are
/// synchronized: either every use executes in [`ThreadContext::MainInit`], or
/// every use holds a [`GuardContext::Guarded`] lock set with a non-empty
/// common intersection.
///
/// This predicate is strictly antitone under adding uses or units: once
/// `false`, adding another unit can never make it `true`.
fn uses_are_synchronized(all_sites: &[&PlaceUseSite]) -> bool {
    if all_sites.is_empty() {
        return true;
    }
    if all_sites
        .iter()
        .all(|site| site.thread == ThreadContext::MainInit)
    {
        return true;
    }

    let mut common_locks: Option<BTreeSet<&str>> = None;
    for site in all_sites {
        match &site.guard {
            GuardContext::Unguarded => return false,
            GuardContext::Guarded(locks) if locks.is_empty() => return false,
            GuardContext::Guarded(locks) => {
                let current: BTreeSet<&str> = locks.iter().map(String::as_str).collect();
                common_locks = Some(match common_locks {
                    None => current,
                    Some(prev) => prev.intersection(&current).copied().collect(),
                });
            }
        }
    }
    common_locks.is_some_and(|locks| !locks.is_empty())
}

/// Opt-in single-place wrapper that returns `None` immediately when
/// `config.enabled == false` (byte-identical no-op).
#[must_use]
pub fn link_pointer_place_opt(
    config: &LinkPointerPlaceConfig,
    place: &PointerPlaceIdentity,
    summaries: &[UnitPointerPlaceSummary],
) -> Option<PointerPlaceLinkDecision> {
    if !config.enabled {
        return None;
    }
    Some(link_pointer_place(config, place, summaries))
}

/// Opt-in batch join over multiple [`PointerPlaceIdentity`] values.
///
/// When `config.enabled == false`, returns an empty [`BTreeMap`] immediately
/// without inspecting any summaries (byte-identical no-op).
#[must_use]
pub fn link_pointer_places(
    config: &LinkPointerPlaceConfig,
    places: &[PointerPlaceIdentity],
    summaries: &[UnitPointerPlaceSummary],
) -> BTreeMap<String, PointerPlaceLinkDecision> {
    if !config.enabled {
        return BTreeMap::new();
    }
    let mut out = BTreeMap::new();
    for place in places {
        let decision = link_pointer_place(config, place, summaries);
        out.insert(place.canonical_key().to_owned(), decision);
    }
    out
}

/// Join per-unit [`UnitPointerPlaceSummary`] records over a closed set of
/// linked units to decide one [`PointerPlaceIdentity`].
///
/// Discharges to [`Verdict::Safe`] **only** when every fail-closed closed-world
/// and first-slice single-owner condition holds; otherwise returns
/// [`Verdict::Unknown`] with a structured [`PointerPlaceLinkRefusal`]. Never
/// returns [`Verdict::Unsafe`].
#[must_use]
pub fn link_pointer_place(
    config: &LinkPointerPlaceConfig,
    place: &PointerPlaceIdentity,
    summaries: &[UnitPointerPlaceSummary],
) -> PointerPlaceLinkDecision {
    let place_key = place.canonical_key().to_owned();

    // 1. Opt-in gate.
    if !config.enabled {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::OptInDisabled,
        );
    }

    // 2. Runtime plugins (`dlopen` / shared objects) can name the place.
    if config.has_runtime_plugins {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::RuntimePluginCanNamePlace,
        );
    }

    // 3. First slice admits only record-field places.
    let (record_tag, field_path, place_target, place_config_id) = match place {
        PointerPlaceIdentity::RecordField {
            record_tag,
            field_path,
            target,
            config_id,
            ..
        } => (record_tag, field_path, target.as_str(), config_id.as_str()),
        PointerPlaceIdentity::Global { .. } => {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::UnsupportedPlaceKind {
                    kind: "global".to_owned(),
                },
            );
        }
    };

    // 4. General-purpose records are refused fail-closed.
    if is_general_purpose_record(place, &config.extra_general_purpose_records) {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::GeneralPurposeRecordRefused {
                record_tag: record_tag.clone(),
                field_path: field_path.join("."),
            },
        );
    }

    // 5. Closed world must be non-empty.
    if config.closed_units.is_empty() {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::EmptyClosedUnitSet,
        );
    }

    // 6. Index and replay-verify every supplied summary deterministically.
    let mut by_unit: BTreeMap<&str, &UnitPointerPlaceSummary> = BTreeMap::new();
    for summary in summaries {
        if verify_summary_replay(summary).is_err() {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::DigestVerificationFailed {
                    unit_id: summary.unit_id.clone(),
                },
            );
        }
        if summary.target != place_target || summary.config_id != place_config_id {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::TargetOrConfigMismatch {
                    unit_id: summary.unit_id.clone(),
                },
            );
        }
        if let Some(existing) = by_unit.insert(summary.unit_id.as_str(), summary)
            && *existing != *summary
        {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::DuplicateUnitSummary {
                    unit_id: summary.unit_id.clone(),
                },
            );
        }
    }

    // 7. Every unit in `closed_units` must be present.
    let missing_units: Vec<String> = config
        .closed_units
        .iter()
        .filter(|unit| !by_unit.contains_key(unit.as_str()))
        .cloned()
        .collect();
    if !missing_units.is_empty() {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::MissingUnitsInClosedSet { missing_units },
        );
    }

    // 8. Every linked unit must have a Closed standing for this place, and
    //    every recorded entry for `place_key` must match `place` exactly.
    let mut escaping_units: Vec<String> = Vec::new();
    let mut storing_units: Vec<String> = Vec::new();
    let mut releasing_units: Vec<String> = Vec::new();
    let mut reader_units: BTreeSet<String> = BTreeSet::new();
    let mut all_sites: Vec<&PlaceUseSite> = Vec::new();
    let mut participating_units: Vec<String> = Vec::new();

    for (&unit_id, summary) in &by_unit {
        let standing = summary.effective_place_standing(&place_key);
        if standing.is_open() {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::OpenUnitSummary {
                    unit_id: unit_id.to_owned(),
                    causes: standing.causes().into_iter().collect(),
                },
            );
        }

        let Some(entry) = summary.places.get(&place_key) else {
            continue;
        };

        if entry.place != *place {
            return PointerPlaceLinkDecision::unknown(
                place_key,
                PointerPlaceLinkRefusal::OpenUnitSummary {
                    unit_id: unit_id.to_owned(),
                    causes: vec![SummaryOpenCause::DigestMismatch],
                },
            );
        }

        if entry.uses.is_empty() {
            continue;
        }

        participating_units.push(unit_id.to_owned());

        let mut has_store = false;
        let mut has_release = false;
        let mut has_escape = false;
        let mut has_read_or_borrow = false;

        for site in &entry.uses {
            all_sites.push(site);
            match site.kind {
                PlaceUseKind::Store => has_store = true,
                PlaceUseKind::Release => has_release = true,
                PlaceUseKind::Escape => has_escape = true,
                PlaceUseKind::Read | PlaceUseKind::Borrow => has_read_or_borrow = true,
            }
        }

        if has_escape {
            escaping_units.push(unit_id.to_owned());
        }
        if has_store {
            storing_units.push(unit_id.to_owned());
        }
        if has_release {
            releasing_units.push(unit_id.to_owned());
        }
        if has_read_or_borrow && !has_store && !has_release && !has_escape {
            reader_units.insert(unit_id.to_owned());
        }
    }

    // 9. Refusal checks in deterministic order.
    if !escaping_units.is_empty() {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::PlaceEscapes {
                units: escaping_units,
            },
        );
    }

    if storing_units.is_empty() {
        return PointerPlaceLinkDecision::unknown(place_key, PointerPlaceLinkRefusal::NoOwnerUnit);
    }

    if storing_units.len() > 1 {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::MultipleStoringUnits {
                units: storing_units,
            },
        );
    }

    let owner_unit = storing_units.remove(0);

    if releasing_units.is_empty() {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::NoReleasingUnit { owner_unit },
        );
    }

    if releasing_units.len() != 1 || releasing_units[0] != owner_unit {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::CrossUnitRelease {
                owner_unit,
                releasing_units,
            },
        );
    }

    if !uses_are_synchronized(&all_sites) {
        return PointerPlaceLinkDecision::unknown(
            place_key,
            PointerPlaceLinkRefusal::UnguardedConcurrentAccess {
                units: participating_units,
            },
        );
    }

    PointerPlaceLinkDecision::safe(place_key, owner_unit, reader_units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointer_place_identity::{
        CompleteRecordLayout, FieldPathStep, GlobalLinkage, GlobalPlaceEvidence,
        RecordFieldPlaceEvidence, RecordKind, RelocationKind, UnitRecordLayouts,
        match_global_place, match_record_field_place,
    };

    const TARGET: &str = "x86_64-unknown-linux-gnu";
    const CONFIG_ID: &str = "cfg-default";

    fn make_record_place(record_tag: &str, field_name: &str) -> PointerPlaceIdentity {
        let mut layouts = UnitRecordLayouts::new();
        let layout_text =
            format!("0 | {record_tag}\n0 |   void * {field_name}\n[sizeof=8, align=8]");
        layouts.insert_complete(CompleteRecordLayout::from_canonical_text(
            record_tag,
            RecordKind::Struct,
            false,
            layout_text,
            8,
            8,
            BTreeSet::new(),
        ));
        let ev = |unit: &str| RecordFieldPlaceEvidence {
            unit_id: unit.to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG_ID.to_owned(),
            record_tag: record_tag.to_owned(),
            field_path: vec![FieldPathStep {
                field_name: field_name.to_owned(),
                enclosing_record_tag: record_tag.to_owned(),
                offset_bytes: 0,
                size_bytes: 8,
                canonical_type: "void *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: layouts.clone(),
        };
        match_record_field_place(&ev("owner.c"), &ev("reader.c"))
            .expect("matching record field place should succeed")
    }

    fn make_global_place(symbol: &str) -> PointerPlaceIdentity {
        let ev = |unit: &str| GlobalPlaceEvidence {
            unit_id: unit.to_owned(),
            symbol: symbol.to_owned(),
            home_unit: "home.c".to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG_ID.to_owned(),
            canonical_type: "void *".to_owned(),
            size_bytes: 8,
            linkage: GlobalLinkage::ExternalStrong,
            external_definition_count: 1,
            relocation: RelocationKind::StaticLinked,
            referenced_records: BTreeSet::new(),
            layouts: UnitRecordLayouts::new(),
        };
        match_global_place(&ev("home.c"), &ev("reader.c"))
            .expect("matching global place should succeed")
    }

    fn use_site(
        function: &str,
        line: u32,
        kind: PlaceUseKind,
        guard: GuardContext,
        thread: ThreadContext,
    ) -> PlaceUseSite {
        PlaceUseSite {
            function: function.to_owned(),
            line,
            kind,
            guard,
            thread,
            source_digest: format!("sha256-{function}-{line}"),
        }
    }

    fn make_unit(unit_id: &str) -> UnitPointerPlaceSummary {
        UnitPointerPlaceSummary::new(unit_id, TARGET, CONFIG_ID)
    }

    fn owner_summary(
        unit_id: &str,
        place: &PointerPlaceIdentity,
        guard: GuardContext,
        thread: ThreadContext,
    ) -> UnitPointerPlaceSummary {
        let mut s = make_unit(unit_id);
        s.record_use(
            place.clone(),
            use_site("init_field", 10, PlaceUseKind::Store, guard.clone(), thread),
        );
        s.record_use(
            place.clone(),
            use_site("free_field", 42, PlaceUseKind::Release, guard, thread),
        );
        s
    }

    fn reader_summary(
        unit_id: &str,
        place: &PointerPlaceIdentity,
        guard: GuardContext,
        thread: ThreadContext,
    ) -> UnitPointerPlaceSummary {
        let mut s = make_unit(unit_id);
        s.record_use(
            place.clone(),
            use_site(
                "inspect_field",
                20,
                PlaceUseKind::Read,
                guard.clone(),
                thread,
            ),
        );
        s.record_use(
            place.clone(),
            use_site("borrow_field", 28, PlaceUseKind::Borrow, guard, thread),
        );
        s
    }

    #[test]
    fn opt_in_off_is_byte_identical_noop() {
        let place = make_record_place("struct rd_kafka_broker_s", "rkb_logname");
        let owner = owner_summary(
            "rdkafka_broker.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let reader = reader_summary(
            "rdkafka_log.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let summaries = vec![owner, reader];

        let cfg = LinkPointerPlaceConfig {
            enabled: false,
            has_runtime_plugins: false,
            closed_units: ["rdkafka_broker.c", "rdkafka_log.c"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            extra_general_purpose_records: BTreeSet::new(),
        };

        assert!(link_pointer_places(&cfg, std::slice::from_ref(&place), &summaries).is_empty());
        assert_eq!(link_pointer_place_opt(&cfg, &place, &summaries), None);

        let decision = link_pointer_place(&cfg, &place, &summaries);
        assert!(decision.is_unknown());
        assert_eq!(decision.verdict, Verdict::Unknown);
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::OptInDisabled)
        );
    }

    #[test]
    fn single_owner_with_cross_unit_readers_discharges_safe_main_init() {
        let place = make_record_place("struct rd_kafka_broker_s", "rkb_logname");
        let owner = owner_summary(
            "rdkafka_broker.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let reader_a = reader_summary(
            "rdkafka_log.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let reader_b = reader_summary(
            "rdkafka_stats.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let unrelated = make_unit("rdkafka_misc.c");

        let cfg = LinkPointerPlaceConfig::enabled_closed_world([
            "rdkafka_broker.c",
            "rdkafka_log.c",
            "rdkafka_stats.c",
            "rdkafka_misc.c",
        ]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader_a, reader_b, unrelated]);

        assert!(decision.is_safe());
        assert_eq!(decision.verdict, Verdict::Safe);
        assert_eq!(decision.owner_unit.as_deref(), Some("rdkafka_broker.c"));
        assert_eq!(
            decision.reader_units,
            ["rdkafka_log.c", "rdkafka_stats.c"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
        assert_eq!(decision.refusal(), None);
    }

    #[test]
    fn single_owner_with_guarded_worker_readers_discharges_safe() {
        let place = make_record_place("struct rd_kafka_msgbatch_s", "rktp");
        let lock = GuardContext::guarded(["rkb_lock"]);
        let owner = owner_summary("rdkafka_msg.c", &place, lock.clone(), ThreadContext::Worker);
        let reader = reader_summary(
            "rdkafka_broker.c",
            &place,
            GuardContext::guarded(["rkb_lock", "extra_lock"]),
            ThreadContext::Worker,
        );

        let cfg =
            LinkPointerPlaceConfig::enabled_closed_world(["rdkafka_msg.c", "rdkafka_broker.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_safe());
        assert_eq!(decision.verdict, Verdict::Safe);
        assert_eq!(decision.owner_unit.as_deref(), Some("rdkafka_msg.c"));
    }

    #[test]
    fn open_unit_summary_stays_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "flb_chunk.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut reader = reader_summary(
            "flb_out.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        reader.mark_place_open(place.clone(), SummaryOpenCause::RecordCast);

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_out.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_unknown());
        assert_eq!(decision.verdict, Verdict::Unknown);
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::OpenUnitSummary {
                unit_id: "flb_out.c".to_owned(),
                causes: vec![SummaryOpenCause::RecordCast],
            })
        );
    }

    #[test]
    fn unit_wide_open_cause_stays_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "flb_chunk.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut unrelated = make_unit("flb_asm.c");
        unrelated.mark_unit_open(SummaryOpenCause::InlineAsm);

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_asm.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, unrelated]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::OpenUnitSummary {
                unit_id: "flb_asm.c".to_owned(),
                causes: vec![SummaryOpenCause::InlineAsm],
            })
        );
    }

    #[test]
    fn missing_unit_in_closed_world_stays_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "flb_chunk.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world([
            "flb_chunk.c",
            "z_missing.c",
            "a_missing.c",
        ]);
        let decision = link_pointer_place(&cfg, &place, &[owner]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::MissingUnitsInClosedSet {
                missing_units: vec!["a_missing.c".to_owned(), "z_missing.c".to_owned()],
            })
        );
    }

    #[test]
    fn runtime_plugins_stay_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "flb_chunk.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let reader = reader_summary(
            "flb_out.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut cfg = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_out.c"]);
        cfg.has_runtime_plugins = true;

        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::RuntimePluginCanNamePlace)
        );
    }

    #[test]
    fn general_purpose_records_are_refused_fail_closed() {
        let cases = [
            ("struct mk_ptr_t", "data"),
            ("struct rd_chariov_s", "ptr"),
            ("struct mk_list", "next"),
            ("struct cfl_list", "next"),
            ("struct list_head", "prev"),
            ("struct iovec", "iov_base"),
        ];

        for (tag, field) in cases {
            let place = make_record_place(tag, field);
            let owner = owner_summary(
                "owner.c",
                &place,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            );
            let reader = reader_summary(
                "reader.c",
                &place,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            );
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "reader.c"]);
            let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
            assert!(
                decision.is_unknown(),
                "expected {tag}.{field} to be refused fail-closed"
            );
            assert_eq!(
                decision.refusal(),
                Some(&PointerPlaceLinkRefusal::GeneralPurposeRecordRefused {
                    record_tag: tag.to_owned(),
                    field_path: field.to_owned(),
                })
            );
        }
    }

    #[test]
    fn extra_general_purpose_record_denylist_refuses_place() {
        let place = make_record_place("struct custom_any_buf", "ptr");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c"]);
        cfg.extra_general_purpose_records
            .insert("custom_any_buf.ptr".to_owned());

        let decision = link_pointer_place(&cfg, &place, &[owner]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::GeneralPurposeRecordRefused {
                record_tag: "struct custom_any_buf".to_owned(),
                field_path: "ptr".to_owned(),
            })
        );
    }

    #[test]
    fn cross_unit_release_stays_unknown_never_unsafe() {
        let place = make_record_place("struct flb_task", "payload");
        let mut storer = make_unit("producer.c");
        storer.record_use(
            place.clone(),
            use_site(
                "make_task",
                12,
                PlaceUseKind::Store,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );
        let mut releaser = make_unit("consumer.c");
        releaser.record_use(
            place.clone(),
            use_site(
                "destroy_task",
                33,
                PlaceUseKind::Release,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["producer.c", "consumer.c"]);
        let decision = link_pointer_place(&cfg, &place, &[storer, releaser]);
        assert!(decision.is_unknown());
        assert_ne!(decision.verdict, Verdict::Unsafe);
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::CrossUnitRelease {
                owner_unit: "producer.c".to_owned(),
                releasing_units: vec!["consumer.c".to_owned()],
            })
        );
    }

    #[test]
    fn conflicting_store_in_second_unit_stays_unknown() {
        let place = make_record_place("struct flb_task", "payload");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut writer2 = make_unit("writer2.c");
        writer2.record_use(
            place.clone(),
            use_site(
                "overwrite",
                15,
                PlaceUseKind::Store,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "writer2.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, writer2]);
        assert!(decision.is_unknown());
        assert_ne!(decision.verdict, Verdict::Unsafe);
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::MultipleStoringUnits {
                units: vec!["owner.c".to_owned(), "writer2.c".to_owned()],
            })
        );
    }

    #[test]
    fn unguarded_worker_access_stays_unknown() {
        let place = make_record_place("struct flb_task", "payload");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::guarded(["task_mtx"]),
            ThreadContext::Worker,
        );
        let reader = reader_summary(
            "worker.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::Worker,
        );

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "worker.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::UnguardedConcurrentAccess {
                units: vec!["owner.c".to_owned(), "worker.c".to_owned()],
            })
        );
    }

    #[test]
    fn disjoint_locks_on_worker_threads_stay_unknown() {
        let place = make_record_place("struct flb_task", "payload");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::guarded(["mtx_a"]),
            ThreadContext::Worker,
        );
        let reader = reader_summary(
            "worker.c",
            &place,
            GuardContext::guarded(["mtx_b"]),
            ThreadContext::Worker,
        );

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "worker.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_unknown());
        assert!(matches!(
            decision.refusal(),
            Some(PointerPlaceLinkRefusal::UnguardedConcurrentAccess { .. })
        ));
    }

    #[test]
    fn tampered_summary_digest_stays_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let mut owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        owner.summary_digest = "0000deadbeef".to_owned();

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::DigestVerificationFailed {
                unit_id: "owner.c".to_owned(),
            })
        );
    }

    #[test]
    fn escape_stays_unknown() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let mut escaper = make_unit("escaper.c");
        escaper.record_use(
            place.clone(),
            use_site(
                "leak_ptr",
                99,
                PlaceUseKind::Escape,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );

        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "escaper.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, escaper]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::PlaceEscapes {
                units: vec!["escaper.c".to_owned()],
            })
        );
    }

    #[test]
    fn global_place_outside_first_slice_stays_unknown() {
        let place = make_global_place("g_shared_ctx");
        let owner = owner_summary(
            "home.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["home.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::UnsupportedPlaceKind {
                kind: "global".to_owned(),
            })
        );
    }

    #[test]
    fn monotonicity_adding_unit_never_promotes_unknown_to_safe() {
        let place = make_record_place("struct flb_chunk", "buf");
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );

        let extra_candidates = [
            make_unit("extra_empty.c"),
            reader_summary(
                "extra_reader.c",
                &place,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
            owner_summary(
                "extra_owner.c",
                &place,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
            {
                let mut open = make_unit("extra_open.c");
                open.mark_unit_open(SummaryOpenCause::IndirectCall);
                open
            },
        ];

        // Construct a suite of Unknown base configurations (every irreversible
        // blocker with an owner present).
        let mut unknown_cases: Vec<(&str, LinkPointerPlaceConfig, Vec<UnitPointerPlaceSummary>)> =
            Vec::new();

        // 1. Runtime plugins.
        {
            let mut cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c"]);
            cfg.has_runtime_plugins = true;
            unknown_cases.push(("runtime_plugins", cfg, vec![owner.clone()]));
        }

        // 2. Open unit.
        {
            let mut bad = make_unit("bad.c");
            bad.mark_place_open(place.clone(), SummaryOpenCause::UnreadableMacro);
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "bad.c"]);
            unknown_cases.push(("open_unit", cfg, vec![owner.clone(), bad]));
        }

        // 3. Conflicting store.
        {
            let mut second_store = make_unit("second_store.c");
            second_store.record_use(
                place.clone(),
                use_site(
                    "store2",
                    5,
                    PlaceUseKind::Store,
                    GuardContext::Unguarded,
                    ThreadContext::MainInit,
                ),
            );
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "second_store.c"]);
            unknown_cases.push(("conflicting_store", cfg, vec![owner.clone(), second_store]));
        }

        // 4. Cross-unit release.
        {
            let mut second_rel = make_unit("second_rel.c");
            second_rel.record_use(
                place.clone(),
                use_site(
                    "rel2",
                    7,
                    PlaceUseKind::Release,
                    GuardContext::Unguarded,
                    ThreadContext::MainInit,
                ),
            );
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "second_rel.c"]);
            unknown_cases.push(("cross_unit_release", cfg, vec![owner.clone(), second_rel]));
        }

        // 5. Escape.
        {
            let mut esc = make_unit("esc.c");
            esc.record_use(
                place.clone(),
                use_site(
                    "esc",
                    9,
                    PlaceUseKind::Escape,
                    GuardContext::Unguarded,
                    ThreadContext::MainInit,
                ),
            );
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "esc.c"]);
            unknown_cases.push(("escape", cfg, vec![owner.clone(), esc]));
        }

        // 6. Unguarded worker access.
        {
            let worker = reader_summary(
                "worker.c",
                &place,
                GuardContext::Unguarded,
                ThreadContext::Worker,
            );
            let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "worker.c"]);
            unknown_cases.push(("unguarded_worker", cfg, vec![owner.clone(), worker]));
        }

        for (label, base_cfg, base_summaries) in unknown_cases {
            let before = link_pointer_place(&base_cfg, &place, &base_summaries);
            assert!(
                before.is_unknown(),
                "precondition failed: base case `{label}` must be Unknown"
            );

            for extra in &extra_candidates {
                let mut next_cfg = base_cfg.clone();
                next_cfg.closed_units.insert(extra.unit_id.clone());
                let mut next_summaries = base_summaries.clone();
                next_summaries.push(extra.clone());

                let after = link_pointer_place(&next_cfg, &place, &next_summaries);
                assert!(
                    after.is_unknown(),
                    "monotonicity violated for `{label}` after adding `{}`: got {:?}",
                    extra.unit_id,
                    after
                );
                assert_ne!(after.verdict, Verdict::Unsafe);
            }
        }
    }
}
