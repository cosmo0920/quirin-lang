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

//! Card **CROSS-MODULE-POINTER-USE-SUMMARY** — per-unit pointer-place use
//! summaries with fail-closed open causes and SHA-256 replay verification.
//!
//! Per `docs/plans/fragment-linking/README.md`, each translation unit exports a
//! [`UnitPointerPlaceSummary`] recording, for every shared
//! [`PointerPlaceIdentity`], every observed [`PlaceUseKind`] (`Store`, `Read`,
//! `Borrow`, `Release`, `Escape`) together with its [`GuardContext`]
//! (mutex/lock set or unguarded) and [`ThreadContext`] (main/init, worker, or
//! unknown), bound to a deterministic SHA-256 digest (`summary_digest`) checked
//! by [`verify_summary_replay`].
//!
//! Any access or construct the extractor cannot read
//! ([`SummaryOpenCause::UnreadableMacro`], [`SummaryOpenCause::InlineAsm`],
//! [`SummaryOpenCause::IndirectCall`],
//! [`SummaryOpenCause::OpaquePointerArith`],
//! [`SummaryOpenCause::RecordCast`], [`SummaryOpenCause::UnparsedBody`],
//! [`SummaryOpenCause::DigestMismatch`]) marks the place and unit summary
//! [`SummaryStanding::Open`] fail-closed. Merging and exporting are monotonic:
//! they never drop an observed use and never hide an open cause.
//!
//! Lean 4 parity: `proof/QCore/PointerPlaceSummary.lean` audited by
//! `proof/AuditPointerPlaceSummary.lean`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::pointer_place_identity::PointerPlaceIdentity;

/// Domain separation prefix for canonical [`UnitPointerPlaceSummary`] SHA-256
/// digests.
const SUMMARY_DIGEST_DOMAIN: &[u8] = b"quirin-pointer-place-summary/1\0";

/// Classification of one use of a shared pointer place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlaceUseKind {
    /// Writes a pointer value into the shared place.
    Store,
    /// Reads/dereferences the pointer value stored in the shared place.
    Read,
    /// Borrows the pointer value without transferring ownership.
    Borrow,
    /// Releases/frees/consumes the pointer value held in the shared place.
    Release,
    /// Escapes the pointer value to an untracked sink or external boundary.
    Escape,
}

impl PlaceUseKind {
    /// Canonical stable wire label for digesting and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Read => "read",
            Self::Borrow => "borrow",
            Self::Release => "release",
            Self::Escape => "escape",
        }
    }
}

impl fmt::Display for PlaceUseKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lock/mutex guard context proven at a pointer use site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GuardContext {
    /// Accessed without any proven lock/mutex held.
    Unguarded,
    /// Accessed while holding the exact non-empty set of named locks/mutexes.
    Guarded(BTreeSet<String>),
}

impl GuardContext {
    /// Construct a guarded context from an iterator of lock/mutex identifiers.
    ///
    /// Fail-closed: if no non-empty lock name is supplied, returns
    /// [`GuardContext::Unguarded`].
    #[must_use]
    pub fn guarded<I, S>(locks: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let normalized: BTreeSet<String> = locks
            .into_iter()
            .map(Into::into)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if normalized.is_empty() {
            Self::Unguarded
        } else {
            Self::Guarded(normalized)
        }
    }

    /// Returns `true` iff at least one named lock/mutex is proven held.
    #[must_use]
    pub fn is_guarded(&self) -> bool {
        match self {
            Self::Unguarded => false,
            Self::Guarded(locks) => !locks.is_empty(),
        }
    }
}

/// Thread execution context at a pointer use site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ThreadContext {
    /// Single-threaded initialization or main thread before worker launch /
    /// after join.
    MainInit,
    /// Concurrent worker thread context.
    Worker,
    /// Thread context could not be established (fail-closed).
    Unknown,
}

impl ThreadContext {
    /// Canonical stable wire label for digesting and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MainInit => "main_init",
            Self::Worker => "worker",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for ThreadContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Fail-closed cause marking a place or unit pointer-use summary as **Open**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SummaryOpenCause {
    /// An access depended on a macro expansion the extractor could not read.
    UnreadableMacro,
    /// Inline assembly (`asm` / `__asm__`) may access or mutate pointer places.
    InlineAsm,
    /// An indirect call (function pointer / callback) has unread place effects.
    IndirectCall,
    /// Opaque pointer arithmetic obscured the accessed place.
    OpaquePointerArith,
    /// A record cast obscured the accessed field or record type.
    RecordCast,
    /// A function body could not be parsed or was absent during extraction.
    UnparsedBody,
    /// Summary replay verification failed or unit metadata disagreed on merge.
    DigestMismatch,
}

impl SummaryOpenCause {
    /// All open-cause variants in canonical order.
    pub const ALL: [Self; 7] = [
        Self::UnreadableMacro,
        Self::InlineAsm,
        Self::IndirectCall,
        Self::OpaquePointerArith,
        Self::RecordCast,
        Self::UnparsedBody,
        Self::DigestMismatch,
    ];

    /// Canonical stable wire label for digesting and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnreadableMacro => "unreadable_macro",
            Self::InlineAsm => "inline_asm",
            Self::IndirectCall => "indirect_call",
            Self::OpaquePointerArith => "opaque_pointer_arith",
            Self::RecordCast => "record_cast",
            Self::UnparsedBody => "unparsed_body",
            Self::DigestMismatch => "digest_mismatch",
        }
    }
}

impl fmt::Display for SummaryOpenCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a place or unit summary is closed or marked fail-closed **Open**.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SummaryStanding {
    /// Every access in scope was read with no blocking open cause.
    #[default]
    Closed,
    /// Fail-closed open mark carrying every blocking [`SummaryOpenCause`].
    Open(BTreeSet<SummaryOpenCause>),
}

impl SummaryStanding {
    /// Construct an `Open` standing from a single cause.
    #[must_use]
    pub fn open_single(cause: SummaryOpenCause) -> Self {
        let mut causes = BTreeSet::new();
        causes.insert(cause);
        Self::Open(causes)
    }

    /// Construct a standing from a set of causes (`Closed` iff empty).
    #[must_use]
    pub fn from_causes(causes: BTreeSet<SummaryOpenCause>) -> Self {
        if causes.is_empty() {
            Self::Closed
        } else {
            Self::Open(causes)
        }
    }

    /// Returns `true` iff this standing is `Open` (with at least one cause).
    #[must_use]
    pub fn is_open(&self) -> bool {
        match self {
            Self::Closed => false,
            Self::Open(causes) => !causes.is_empty(),
        }
    }

    /// Returns `true` iff this standing is `Closed`.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        !self.is_open()
    }

    /// Returns the set of open causes (empty when `Closed`).
    #[must_use]
    pub fn causes(&self) -> BTreeSet<SummaryOpenCause> {
        match self {
            Self::Closed => BTreeSet::new(),
            Self::Open(causes) => causes.clone(),
        }
    }

    /// Add one [`SummaryOpenCause`], irreversibly marking this standing `Open`.
    pub fn add_cause(&mut self, cause: SummaryOpenCause) {
        match self {
            Self::Closed => {
                *self = Self::open_single(cause);
            }
            Self::Open(causes) => {
                causes.insert(cause);
            }
        }
    }

    /// Commutative, associative, monotonic join where `Open` is strictly
    /// absorbing and no open cause is ever hidden.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut causes = self.causes();
        causes.extend(other.causes());
        Self::from_causes(causes)
    }
}

/// One observed use of a shared pointer place inside a translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlaceUseSite {
    /// Function name where the use occurred.
    pub function: String,
    /// Source line number of the use site.
    pub line: u32,
    /// Kind of pointer use (`Store`, `Read`, `Borrow`, `Release`, `Escape`).
    pub kind: PlaceUseKind,
    /// Proven lock/mutex guard context or `Unguarded`.
    pub guard: GuardContext,
    /// Thread execution context (`MainInit`, `Worker`, `Unknown`).
    pub thread: ThreadContext,
    /// SHA-256 digest of the source fragment / body containing this use.
    pub source_digest: String,
}

/// Per-place summary entry within a unit, preserving all observed uses and the
/// place's [`SummaryStanding`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceUseSummaryEntry {
    /// Canonical cross-unit identity of the pointer place.
    pub place: PointerPlaceIdentity,
    /// Canonically ordered, deduplicated set of observed uses.
    pub uses: BTreeSet<PlaceUseSite>,
    /// Place-level standing (`Closed` or `Open(causes)`).
    pub standing: SummaryStanding,
}

impl PlaceUseSummaryEntry {
    /// Create a new closed entry for `place` with no recorded uses yet.
    #[must_use]
    pub fn new(place: PointerPlaceIdentity) -> Self {
        Self {
            place,
            uses: BTreeSet::new(),
            standing: SummaryStanding::Closed,
        }
    }

    /// Record a use site without clearing any existing `Open` standing.
    pub fn record_use(&mut self, use_site: PlaceUseSite) {
        self.uses.insert(use_site);
    }

    /// Mark this place `Open` with `cause` without dropping any recorded uses.
    pub fn mark_open(&mut self, cause: SummaryOpenCause) {
        self.standing.add_cause(cause);
    }

    /// Merge two entries for the same place, unioning all uses and all open
    /// causes. If the underlying `PointerPlaceIdentity` values differ despite
    /// sharing a key, marks the merged entry `Open(DigestMismatch)` fail-closed.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut uses = self.uses.clone();
        uses.extend(other.uses.iter().cloned());
        let mut standing = self.standing.merge(&other.standing);
        if self.place != other.place {
            standing.add_cause(SummaryOpenCause::DigestMismatch);
        }
        Self {
            place: self.place.clone(),
            uses,
            standing,
        }
    }
}

/// Fail-closed refusal returned by [`verify_summary_replay`] when a unit
/// summary's `summary_digest` does not match its recomputed canonical SHA-256
/// digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryReplayRefusal {
    /// Unit whose summary failed replay verification.
    pub unit_id: String,
    /// Digest recorded in the summary.
    pub recorded_digest: String,
    /// Canonical digest recomputed from the summary's contents.
    pub recomputed_digest: String,
    /// Always [`SummaryOpenCause::DigestMismatch`].
    pub cause: SummaryOpenCause,
}

impl fmt::Display for SummaryReplayRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "summary replay digest mismatch for unit `{}`: recorded `{}` != recomputed `{}` ({})",
            self.unit_id, self.recorded_digest, self.recomputed_digest, self.cause
        )
    }
}

impl std::error::Error for SummaryReplayRefusal {}

/// Per-unit pointer-place use summary bound to a canonical SHA-256 digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPointerPlaceSummary {
    /// Stable translation unit identifier.
    pub unit_id: String,
    /// Target triple / ABI identity.
    pub target: String,
    /// Compile / link configuration identity.
    pub config_id: String,
    /// Per-place summaries keyed by `PointerPlaceIdentity::canonical_key()`.
    pub places: BTreeMap<String, PlaceUseSummaryEntry>,
    /// Unit-wide standing (`Open` if any unit-level or place-level open cause
    /// was recorded).
    pub unit_standing: SummaryStanding,
    /// Canonical SHA-256 hex digest over unit metadata, places, uses, and
    /// open causes.
    pub summary_digest: String,
}

impl UnitPointerPlaceSummary {
    /// Create a new empty, closed unit summary with a valid initial SHA-256
    /// `summary_digest`.
    #[must_use]
    pub fn new(
        unit_id: impl Into<String>,
        target: impl Into<String>,
        config_id: impl Into<String>,
    ) -> Self {
        let mut summary = Self {
            unit_id: unit_id.into(),
            target: target.into(),
            config_id: config_id.into(),
            places: BTreeMap::new(),
            unit_standing: SummaryStanding::Closed,
            summary_digest: String::new(),
        };
        summary.recompute_digest();
        summary
    }

    /// Record an observed pointer use for `place`. Never clears an existing
    /// `Open` standing at either the place or unit level.
    pub fn record_use(&mut self, place: PointerPlaceIdentity, use_site: PlaceUseSite) {
        let key = place.canonical_key().to_owned();
        let entry = self
            .places
            .entry(key)
            .or_insert_with(|| PlaceUseSummaryEntry::new(place.clone()));
        if entry.place != place {
            entry.mark_open(SummaryOpenCause::DigestMismatch);
            self.unit_standing
                .add_cause(SummaryOpenCause::DigestMismatch);
        }
        entry.record_use(use_site);
        self.recompute_digest();
    }

    /// Mark a specific `place` (and therefore the unit summary) as **Open**
    /// with `cause`. Preserves all previously recorded uses.
    pub fn mark_place_open(&mut self, place: PointerPlaceIdentity, cause: SummaryOpenCause) {
        let key = place.canonical_key().to_owned();
        let entry = self
            .places
            .entry(key)
            .or_insert_with(|| PlaceUseSummaryEntry::new(place.clone()));
        if entry.place != place {
            entry.mark_open(SummaryOpenCause::DigestMismatch);
            self.unit_standing
                .add_cause(SummaryOpenCause::DigestMismatch);
        }
        entry.mark_open(cause);
        self.unit_standing.add_cause(cause);
        self.recompute_digest();
    }

    /// Mark the entire unit summary as **Open** with `cause` (e.g. for
    /// unit-wide inline assembly or an unparsed function body). Preserves all
    /// previously recorded uses.
    pub fn mark_unit_open(&mut self, cause: SummaryOpenCause) {
        self.unit_standing.add_cause(cause);
        self.recompute_digest();
    }

    /// Effective standing of the unit summary: merges `unit_standing` with
    /// every per-place standing so no open cause can ever be hidden.
    #[must_use]
    pub fn effective_standing(&self) -> SummaryStanding {
        self.places
            .values()
            .fold(self.unit_standing.clone(), |acc, entry| {
                acc.merge(&entry.standing)
            })
    }

    /// Effective standing for a single place key within this unit: merges the
    /// unit-wide standing with the place's own standing (if present).
    #[must_use]
    pub fn effective_place_standing(&self, canonical_key: &str) -> SummaryStanding {
        match self.places.get(canonical_key) {
            Some(entry) => self.unit_standing.merge(&entry.standing),
            None => self.unit_standing.clone(),
        }
    }

    /// Returns `true` iff any open cause is present at the unit or place level.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.effective_standing().is_open()
    }

    /// Export a canonically digested copy of this unit summary, preserving
    /// every place, use site, and open cause.
    #[must_use]
    pub fn export(&self) -> Self {
        let mut exported = self.clone();
        exported.unit_standing = exported.effective_standing();
        exported.recompute_digest();
        exported
    }

    /// Merge two summaries for the same unit monotonically: unions all places,
    /// all uses, and all open causes, and recomputes `summary_digest`.
    ///
    /// Fail-closed: if `unit_id`, `target`, or `config_id` differ, or if
    /// either input fails [`verify_summary_replay`], adds
    /// [`SummaryOpenCause::DigestMismatch`] while still preserving every use
    /// and open cause from both inputs.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut places = self.places.clone();
        for (key, entry) in &other.places {
            places
                .entry(key.clone())
                .and_modify(|existing| *existing = existing.merge(entry))
                .or_insert_with(|| entry.clone());
        }

        let mut unit_standing = self.effective_standing().merge(&other.effective_standing());
        if self.unit_id != other.unit_id
            || self.target != other.target
            || self.config_id != other.config_id
            || verify_summary_replay(self).is_err()
            || verify_summary_replay(other).is_err()
        {
            unit_standing.add_cause(SummaryOpenCause::DigestMismatch);
        }

        let mut merged = Self {
            unit_id: self.unit_id.clone(),
            target: self.target.clone(),
            config_id: self.config_id.clone(),
            places,
            unit_standing,
            summary_digest: String::new(),
        };
        merged.recompute_digest();
        merged
    }

    /// Recompute and store `summary_digest` from the canonical representation.
    pub fn recompute_digest(&mut self) {
        self.summary_digest = compute_summary_digest(self);
    }
}

/// Cross-unit merged pointer-place use summary over a set of translation units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedPointerPlaceSummary {
    /// Sorted list of contributing translation unit IDs.
    pub units: BTreeSet<String>,
    /// Merged per-place summaries keyed by `PointerPlaceIdentity::canonical_key()`.
    pub places: BTreeMap<String, PlaceUseSummaryEntry>,
    /// Overall standing across all merged units (`Open` if any unit or place
    /// was open, or if any unit failed replay verification).
    pub standing: SummaryStanding,
    /// Canonical SHA-256 hex digest of the merged summary.
    pub merged_digest: String,
}

impl MergedPointerPlaceSummary {
    /// Returns `true` iff any open cause is present anywhere in the merged
    /// summary.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.standing.is_open() || self.places.values().any(|entry| entry.standing.is_open())
    }
}

/// Merge an arbitrary slice of per-unit [`UnitPointerPlaceSummary`] values into
/// an order-independent [`MergedPointerPlaceSummary`].
///
/// Never drops a use and never hides an open cause. If any input unit fails
/// [`verify_summary_replay`], or if two units disagree on `target` or
/// `config_id`, marks the merged summary `Open(DigestMismatch)` fail-closed.
#[must_use]
pub fn merge_unit_summaries(summaries: &[UnitPointerPlaceSummary]) -> MergedPointerPlaceSummary {
    let mut units = BTreeSet::new();
    let mut places = BTreeMap::<String, PlaceUseSummaryEntry>::new();
    let mut standing = SummaryStanding::Closed;
    let mut expected_target: Option<&str> = None;
    let mut expected_config: Option<&str> = None;

    for summary in summaries {
        units.insert(summary.unit_id.clone());
        standing = standing.merge(&summary.effective_standing());

        if verify_summary_replay(summary).is_err() {
            standing.add_cause(SummaryOpenCause::DigestMismatch);
        }

        match expected_target {
            None => expected_target = Some(summary.target.as_str()),
            Some(prev) if prev != summary.target => {
                standing.add_cause(SummaryOpenCause::DigestMismatch);
            }
            Some(_) => {}
        }
        match expected_config {
            None => expected_config = Some(summary.config_id.as_str()),
            Some(prev) if prev != summary.config_id => {
                standing.add_cause(SummaryOpenCause::DigestMismatch);
            }
            Some(_) => {}
        }

        for (key, entry) in &summary.places {
            let mut propagated = entry.clone();
            propagated.standing = propagated.standing.merge(&summary.unit_standing);
            places
                .entry(key.clone())
                .and_modify(|existing| *existing = existing.merge(&propagated))
                .or_insert(propagated);
        }
    }

    let merged_digest = compute_merged_digest(&units, &places, &standing);
    MergedPointerPlaceSummary {
        units,
        places,
        standing,
        merged_digest,
    }
}

/// Verify that `summary.summary_digest` matches the canonical SHA-256 digest
/// recomputed from `summary`'s contents.
///
/// Fails closed with [`SummaryReplayRefusal`] carrying
/// [`SummaryOpenCause::DigestMismatch`] on any tamper, truncation, empty
/// digest, or drift.
pub fn verify_summary_replay(
    summary: &UnitPointerPlaceSummary,
) -> Result<(), SummaryReplayRefusal> {
    let recomputed = compute_summary_digest(summary);
    if !summary.summary_digest.is_empty() && summary.summary_digest == recomputed {
        Ok(())
    } else {
        Err(SummaryReplayRefusal {
            unit_id: summary.unit_id.clone(),
            recorded_digest: summary.summary_digest.clone(),
            recomputed_digest: recomputed,
            cause: SummaryOpenCause::DigestMismatch,
        })
    }
}

/// Compute the deterministic canonical SHA-256 hex digest for a
/// [`UnitPointerPlaceSummary`].
#[must_use]
pub fn compute_summary_digest(summary: &UnitPointerPlaceSummary) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(SUMMARY_DIGEST_DOMAIN);
    encode_str(&mut buf, &summary.unit_id);
    encode_str(&mut buf, &summary.target);
    encode_str(&mut buf, &summary.config_id);
    encode_standing(&mut buf, &summary.unit_standing);
    encode_usize(&mut buf, summary.places.len());
    for (key, entry) in &summary.places {
        encode_str(&mut buf, key);
        encode_str(&mut buf, entry.place.canonical_key());
        encode_standing(&mut buf, &entry.standing);
        encode_usize(&mut buf, entry.uses.len());
        for use_site in &entry.uses {
            encode_use_site(&mut buf, use_site);
        }
    }
    qcore_schemas::sha256_hex(&buf)
}

fn compute_merged_digest(
    units: &BTreeSet<String>,
    places: &BTreeMap<String, PlaceUseSummaryEntry>,
    standing: &SummaryStanding,
) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"quirin-merged-pointer-place-summary/1\0");
    encode_usize(&mut buf, units.len());
    for unit in units {
        encode_str(&mut buf, unit);
    }
    encode_standing(&mut buf, standing);
    encode_usize(&mut buf, places.len());
    for (key, entry) in places {
        encode_str(&mut buf, key);
        encode_str(&mut buf, entry.place.canonical_key());
        encode_standing(&mut buf, &entry.standing);
        encode_usize(&mut buf, entry.uses.len());
        for use_site in &entry.uses {
            encode_use_site(&mut buf, use_site);
        }
    }
    qcore_schemas::sha256_hex(&buf)
}

fn encode_usize(buf: &mut Vec<u8>, n: usize) {
    buf.extend_from_slice(&(n as u64).to_le_bytes());
}

fn encode_str(buf: &mut Vec<u8>, s: &str) {
    encode_usize(buf, s.len());
    buf.extend_from_slice(s.as_bytes());
}

fn encode_standing(buf: &mut Vec<u8>, standing: &SummaryStanding) {
    match standing {
        SummaryStanding::Closed => {
            buf.push(0);
        }
        SummaryStanding::Open(causes) => {
            buf.push(1);
            encode_usize(buf, causes.len());
            for cause in causes {
                encode_str(buf, cause.as_str());
            }
        }
    }
}

fn encode_use_site(buf: &mut Vec<u8>, use_site: &PlaceUseSite) {
    encode_str(buf, &use_site.function);
    buf.extend_from_slice(&use_site.line.to_le_bytes());
    encode_str(buf, use_site.kind.as_str());
    match &use_site.guard {
        GuardContext::Unguarded => {
            buf.push(0);
        }
        GuardContext::Guarded(locks) => {
            buf.push(1);
            encode_usize(buf, locks.len());
            for lock in locks {
                encode_str(buf, lock);
            }
        }
    }
    encode_str(buf, use_site.thread.as_str());
    encode_str(buf, &use_site.source_digest);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointer_place_identity::{
        CompleteRecordLayout, FieldPathStep, GlobalLinkage, GlobalPlaceEvidence,
        RecordFieldPlaceEvidence, RecordKind, RelocationKind, UnitRecordLayouts,
        match_global_place, match_record_field_place,
    };

    fn sample_record_place() -> PointerPlaceIdentity {
        let mut layouts = UnitRecordLayouts::new();
        layouts.insert_complete(CompleteRecordLayout::from_canonical_text(
            "struct flb_chunk",
            RecordKind::Struct,
            false,
            "0 | struct flb_chunk\n0 |   void * buf\n[sizeof=8, align=8]",
            8,
            8,
            BTreeSet::new(),
        ));
        let ev = |unit: &str| RecordFieldPlaceEvidence {
            unit_id: unit.to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            config_id: "cfg-default".to_owned(),
            record_tag: "struct flb_chunk".to_owned(),
            field_path: vec![FieldPathStep {
                field_name: "buf".to_owned(),
                enclosing_record_tag: "struct flb_chunk".to_owned(),
                offset_bytes: 0,
                size_bytes: 8,
                canonical_type: "void *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: layouts.clone(),
        };
        match_record_field_place(&ev("producer.c"), &ev("consumer.c"))
            .expect("matching record field place should succeed")
    }

    fn sample_global_place() -> PointerPlaceIdentity {
        let ev = |unit: &str| GlobalPlaceEvidence {
            unit_id: unit.to_owned(),
            symbol: "g_shared_ctx".to_owned(),
            home_unit: "ctx_home.c".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            config_id: "cfg-default".to_owned(),
            canonical_type: "void *".to_owned(),
            size_bytes: 8,
            linkage: GlobalLinkage::ExternalStrong,
            external_definition_count: 1,
            relocation: RelocationKind::StaticLinked,
            referenced_records: BTreeSet::new(),
            layouts: UnitRecordLayouts::new(),
        };
        match_global_place(&ev("ctx_home.c"), &ev("worker.c"))
            .expect("matching global place should succeed")
    }

    fn sample_use(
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
            source_digest: qcore_schemas::sha256_hex(format!("{function}:{line}").as_bytes()),
        }
    }

    #[test]
    fn positive_control_all_use_kinds_guards_threads_closed_and_replay_verified() {
        let record_place = sample_record_place();
        let global_place = sample_global_place();

        let mut summary =
            UnitPointerPlaceSummary::new("unit_a.c", "x86_64-unknown-linux-gnu", "cfg-default");

        let store_use = sample_use(
            "chunk_init",
            10,
            PlaceUseKind::Store,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let read_use = sample_use(
            "chunk_read",
            25,
            PlaceUseKind::Read,
            GuardContext::guarded(["chunk_mutex"]),
            ThreadContext::Worker,
        );
        let borrow_use = sample_use(
            "chunk_peek",
            40,
            PlaceUseKind::Borrow,
            GuardContext::guarded(["chunk_mutex", "queue_lock"]),
            ThreadContext::Worker,
        );
        let release_use = sample_use(
            "chunk_destroy",
            60,
            PlaceUseKind::Release,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let escape_use = sample_use(
            "ctx_publish",
            85,
            PlaceUseKind::Escape,
            GuardContext::Unguarded,
            ThreadContext::Unknown,
        );

        summary.record_use(record_place.clone(), store_use.clone());
        summary.record_use(record_place.clone(), read_use.clone());
        summary.record_use(record_place.clone(), borrow_use.clone());
        summary.record_use(record_place.clone(), release_use.clone());
        summary.record_use(global_place.clone(), escape_use.clone());

        assert!(!summary.is_open());
        assert_eq!(summary.effective_standing(), SummaryStanding::Closed);
        assert_eq!(summary.summary_digest.len(), 64);
        assert!(verify_summary_replay(&summary).is_ok());

        let exported = summary.export();
        assert_eq!(exported, summary);
        assert!(verify_summary_replay(&exported).is_ok());

        let record_entry = exported
            .places
            .get(record_place.canonical_key())
            .expect("record place present");
        assert_eq!(record_entry.uses.len(), 4);
        assert!(record_entry.uses.contains(&store_use));
        assert!(record_entry.uses.contains(&read_use));
        assert!(record_entry.uses.contains(&borrow_use));
        assert!(record_entry.uses.contains(&release_use));
        assert!(record_entry.standing.is_closed());

        let global_entry = exported
            .places
            .get(global_place.canonical_key())
            .expect("global place present");
        assert_eq!(global_entry.uses.len(), 1);
        assert!(global_entry.uses.contains(&escape_use));
        assert!(global_entry.standing.is_closed());
    }

    #[test]
    fn guard_context_empty_lock_set_fails_closed_to_unguarded() {
        let empty = GuardContext::guarded(Vec::<String>::new());
        assert_eq!(empty, GuardContext::Unguarded);
        assert!(!empty.is_guarded());

        let whitespace_only = GuardContext::guarded(["   ", "\t"]);
        assert_eq!(whitespace_only, GuardContext::Unguarded);
        assert!(!whitespace_only.is_guarded());

        let held = GuardContext::guarded(["mtx_a"]);
        assert!(held.is_guarded());
    }

    #[test]
    fn fail_closed_control_unreadable_macro() {
        let place = sample_record_place();
        let mut summary =
            UnitPointerPlaceSummary::new("macro_unit.c", "x86_64-unknown-linux-gnu", "cfg-default");
        summary.mark_place_open(place.clone(), SummaryOpenCause::UnreadableMacro);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_standing()
                .causes()
                .contains(&SummaryOpenCause::UnreadableMacro)
        );
        assert!(
            summary
                .effective_place_standing(place.canonical_key())
                .causes()
                .contains(&SummaryOpenCause::UnreadableMacro)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_inline_asm() {
        let place = sample_record_place();
        let mut summary =
            UnitPointerPlaceSummary::new("asm_unit.c", "x86_64-unknown-linux-gnu", "cfg-default");
        summary.record_use(
            place.clone(),
            sample_use(
                "asm_fn",
                12,
                PlaceUseKind::Read,
                GuardContext::Unguarded,
                ThreadContext::Worker,
            ),
        );
        summary.mark_unit_open(SummaryOpenCause::InlineAsm);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_place_standing(place.canonical_key())
                .causes()
                .contains(&SummaryOpenCause::InlineAsm)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_indirect_call() {
        let place = sample_record_place();
        let mut summary = UnitPointerPlaceSummary::new(
            "indirect_unit.c",
            "x86_64-unknown-linux-gnu",
            "cfg-default",
        );
        summary.mark_place_open(place.clone(), SummaryOpenCause::IndirectCall);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_standing()
                .causes()
                .contains(&SummaryOpenCause::IndirectCall)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_opaque_pointer_arith() {
        let place = sample_record_place();
        let mut summary = UnitPointerPlaceSummary::new(
            "ptr_arith_unit.c",
            "x86_64-unknown-linux-gnu",
            "cfg-default",
        );
        summary.mark_place_open(place.clone(), SummaryOpenCause::OpaquePointerArith);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_standing()
                .causes()
                .contains(&SummaryOpenCause::OpaquePointerArith)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_record_cast() {
        let place = sample_record_place();
        let mut summary =
            UnitPointerPlaceSummary::new("cast_unit.c", "x86_64-unknown-linux-gnu", "cfg-default");
        summary.mark_place_open(place.clone(), SummaryOpenCause::RecordCast);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_standing()
                .causes()
                .contains(&SummaryOpenCause::RecordCast)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_unparsed_body() {
        let mut summary = UnitPointerPlaceSummary::new(
            "unparsed_unit.c",
            "x86_64-unknown-linux-gnu",
            "cfg-default",
        );
        summary.mark_unit_open(SummaryOpenCause::UnparsedBody);

        assert!(summary.is_open());
        assert!(
            summary
                .effective_standing()
                .causes()
                .contains(&SummaryOpenCause::UnparsedBody)
        );
        assert!(verify_summary_replay(&summary).is_ok());
    }

    #[test]
    fn fail_closed_control_digest_mismatch_refuses_replay_and_opens_merge() {
        let place = sample_record_place();
        let mut summary = UnitPointerPlaceSummary::new(
            "tampered_unit.c",
            "x86_64-unknown-linux-gnu",
            "cfg-default",
        );
        summary.record_use(
            place.clone(),
            sample_use(
                "store_fn",
                7,
                PlaceUseKind::Store,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );
        assert!(verify_summary_replay(&summary).is_ok());

        // Tamper with the digest directly.
        summary.summary_digest = "0".repeat(64);
        let refusal =
            verify_summary_replay(&summary).expect_err("tampered summary digest must fail closed");
        assert_eq!(refusal.cause, SummaryOpenCause::DigestMismatch);
        assert_eq!(refusal.unit_id, "tampered_unit.c");

        // Merging a tampered unit summary must mark the merged result Open(DigestMismatch)
        // while preserving all uses.
        let clean =
            UnitPointerPlaceSummary::new("clean_unit.c", "x86_64-unknown-linux-gnu", "cfg-default");
        let merged = merge_unit_summaries(&[clean, summary]);
        assert!(merged.is_open());
        assert!(
            merged
                .standing
                .causes()
                .contains(&SummaryOpenCause::DigestMismatch)
        );
        assert_eq!(
            merged
                .places
                .get(place.canonical_key())
                .expect("use preserved despite replay failure")
                .uses
                .len(),
            1
        );
    }

    #[test]
    fn every_open_cause_variant_keeps_summary_open_even_after_new_uses() {
        let place = sample_record_place();
        for cause in SummaryOpenCause::ALL {
            let mut summary = UnitPointerPlaceSummary::new(
                format!("unit_{}.c", cause.as_str()),
                "x86_64-unknown-linux-gnu",
                "cfg-default",
            );
            summary.mark_place_open(place.clone(), cause);
            // Adding a clean use afterward must NEVER close the summary.
            summary.record_use(
                place.clone(),
                sample_use(
                    "later_clean_read",
                    99,
                    PlaceUseKind::Read,
                    GuardContext::guarded(["mtx"]),
                    ThreadContext::Worker,
                ),
            );
            assert!(
                summary.is_open(),
                "cause {cause} must keep summary open after recording a new use"
            );
            assert!(summary.effective_standing().causes().contains(&cause));
            assert_eq!(
                summary
                    .places
                    .get(place.canonical_key())
                    .expect("place present")
                    .uses
                    .len(),
                1
            );
        }
    }

    #[test]
    fn merge_never_drops_uses_or_hides_open_causes_and_is_order_independent() {
        let place = sample_record_place();

        let mut producer =
            UnitPointerPlaceSummary::new("producer.c", "x86_64-unknown-linux-gnu", "cfg-default");
        let store_use = sample_use(
            "produce",
            15,
            PlaceUseKind::Store,
            GuardContext::guarded(["lock_a"]),
            ThreadContext::MainInit,
        );
        producer.record_use(place.clone(), store_use.clone());

        let mut consumer =
            UnitPointerPlaceSummary::new("consumer.c", "x86_64-unknown-linux-gnu", "cfg-default");
        let release_use = sample_use(
            "consume",
            42,
            PlaceUseKind::Release,
            GuardContext::guarded(["lock_a"]),
            ThreadContext::Worker,
        );
        consumer.record_use(place.clone(), release_use.clone());
        consumer.mark_place_open(place.clone(), SummaryOpenCause::IndirectCall);

        let merged_ab = merge_unit_summaries(&[producer.clone(), consumer.clone()]);
        let merged_ba = merge_unit_summaries(&[consumer, producer]);

        assert_eq!(merged_ab, merged_ba);
        assert!(merged_ab.is_open());
        assert!(
            merged_ab
                .standing
                .causes()
                .contains(&SummaryOpenCause::IndirectCall)
        );

        let entry = merged_ab
            .places
            .get(place.canonical_key())
            .expect("merged place present");
        assert!(entry.uses.contains(&store_use));
        assert!(entry.uses.contains(&release_use));
        assert!(entry.standing.is_open());
        assert!(
            entry
                .standing
                .causes()
                .contains(&SummaryOpenCause::IndirectCall)
        );
    }
}
