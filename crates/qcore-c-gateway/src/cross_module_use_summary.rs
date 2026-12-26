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

//! Cross-module per-place pointer use summaries (Card CMP2:
//! `CROSS-MODULE-POINTER-USE-SUMMARY`).
//!
//! Each translation unit exports, for every named shared pointer place, either:
//! - a canonical, digest-bound [`PlaceUseSummary::Closed`] listing every
//!   observed `Store`, `Read`, `Borrow`, `Release`, and `Escape` event with its
//!   guard and thread context; or
//! - a strictly absorbing [`PlaceUseSummary::Open`] mark carrying every
//!   [`OpenCause`] that prevented complete observation of that place.
//!
//! Merging summaries across units forms a commutative, associative join
//! semilattice where `Open` is strictly absorbing (fail-closed): adding a unit
//! or merging additional closed observations can never turn an `Open` place
//! back into `Closed`.

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Domain separation prefix for canonical `PlaceUseSummary::Closed` digests.
const SUMMARY_DIGEST_DOMAIN: &[u8] = b"quirin-cross-module-place-use-summary/1\0";

/// Classification of a single pointer use on a shared place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointerUseKind {
    Store,
    Read,
    Borrow,
    Release,
    Escape,
}

/// Thread-synchronization context observed at a pointer use site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ThreadContext {
    SingleThreaded,
    MutexHeld(String),
    UnsynchronizedMultiThread,
}

/// Path guard and thread context active when a pointer use occurs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UseGuardContext {
    pub guard_condition: Option<String>,
    pub thread_context: ThreadContext,
}

/// A single digest-bound pointer use event on a shared place in a unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PointerUseEvent {
    pub unit_label: String,
    pub function: String,
    pub line: usize,
    pub kind: PointerUseKind,
    pub guard: UseGuardContext,
    pub source_digest: String,
}

/// Fail-closed reason why a place's use summary cannot be closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OpenCause {
    UnreadAccess,
    PointerCast,
    UnionOrBitfield,
    OpaqueCallee,
    IndirectAlias,
    UnsynchronizedMultiThread,
    MissingUnit,
    RuntimeLoadedPlugin,
}

/// Per-place pointer use summary: either a complete canonical event set or an
/// absorbing open mark recording every blocking cause.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceUseSummary {
    Closed {
        events: Vec<PointerUseEvent>,
        summary_digest: String,
    },
    Open {
        causes: BTreeSet<OpenCause>,
    },
}

impl PlaceUseSummary {
    /// Constructs a canonical `Closed` summary by sorting and deduplicating
    /// `events` and computing `summary_digest` via `qcore_schemas::sha256_hex`.
    pub fn closed(mut events: Vec<PointerUseEvent>) -> Self {
        events.sort();
        events.dedup();
        let summary_digest = compute_summary_digest(&events);
        Self::Closed {
            events,
            summary_digest,
        }
    }

    /// Constructs an absorbing `Open` summary with a single [`OpenCause`].
    pub fn open(cause: OpenCause) -> Self {
        let mut causes = BTreeSet::new();
        causes.insert(cause);
        Self::Open { causes }
    }

    /// Returns `true` if this summary is `Open`.
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open { .. })
    }

    /// Commutative, associative join where `Open` is strictly absorbing:
    /// - `Open(c1) ⊔ Closed(_) = Open(c1)`
    /// - `Closed(_) ⊔ Open(c2) = Open(c2)`
    /// - `Open(c1) ⊔ Open(c2) = Open(c1 ∪ c2)`
    /// - `Closed(e1) ⊔ Closed(e2) = Closed(e1 ∪ e2)` (canonically sorted,
    ///   deduplicated, and re-digested)
    pub fn merge(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (Self::Open { causes: c1 }, Self::Open { causes: c2 }) => {
                let mut causes = c1.clone();
                causes.extend(c2.iter().copied());
                Self::Open { causes }
            }
            (Self::Open { causes }, Self::Closed { .. })
            | (Self::Closed { .. }, Self::Open { causes }) => Self::Open {
                causes: causes.clone(),
            },
            (Self::Closed { events: e1, .. }, Self::Closed { events: e2, .. }) => {
                let mut merged = Vec::with_capacity(e1.len() + e2.len());
                merged.extend(e1.iter().cloned());
                merged.extend(e2.iter().cloned());
                Self::closed(merged)
            }
        }
    }
}

/// All per-place pointer use summaries exported by a single translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitPlaceSummaries {
    pub unit_label: String,
    pub unit_digest: String,
    pub places: BTreeMap<String, PlaceUseSummary>,
}

impl UnitPlaceSummaries {
    /// Creates an empty per-unit summary table.
    pub fn new(unit_label: impl Into<String>, unit_digest: impl Into<String>) -> Self {
        Self {
            unit_label: unit_label.into(),
            unit_digest: unit_digest.into(),
            places: BTreeMap::new(),
        }
    }

    /// Records a pointer use event for `place_id`.
    ///
    /// If `place_id` is already `Open`, the absorbing `Open` mark is preserved.
    pub fn record_event(&mut self, place_id: impl Into<String>, event: PointerUseEvent) {
        let place_id = place_id.into();
        let incoming = PlaceUseSummary::closed(vec![event]);
        let updated = match self.places.get(&place_id) {
            Some(existing) => PlaceUseSummary::merge(existing, &incoming),
            None => incoming,
        };
        self.places.insert(place_id, updated);
    }

    /// Marks `place_id` as `Open` with `cause`.
    ///
    /// If `place_id` is already `Open`, `cause` is unioned into its cause set.
    /// If `place_id` was `Closed`, it transitions irreversibly to `Open`.
    pub fn mark_open(&mut self, place_id: impl Into<String>, cause: OpenCause) {
        let place_id = place_id.into();
        let incoming = PlaceUseSummary::open(cause);
        let updated = match self.places.get(&place_id) {
            Some(existing) => PlaceUseSummary::merge(existing, &incoming),
            None => incoming,
        };
        self.places.insert(place_id, updated);
    }

    /// Merges per-place summaries across an arbitrary sequence of translation
    /// units, producing an order-independent map from place ID to merged
    /// [`PlaceUseSummary`].
    pub fn merge_units<I, U>(units: I) -> BTreeMap<String, PlaceUseSummary>
    where
        I: IntoIterator<Item = U>,
        U: Borrow<UnitPlaceSummaries>,
    {
        let mut merged: BTreeMap<String, PlaceUseSummary> = BTreeMap::new();
        for unit in units {
            for (place_id, summary) in &unit.borrow().places {
                let next = match merged.get(place_id) {
                    Some(existing) => PlaceUseSummary::merge(existing, summary),
                    None => match summary {
                        PlaceUseSummary::Closed { events, .. } => {
                            PlaceUseSummary::closed(events.clone())
                        }
                        PlaceUseSummary::Open { causes } => PlaceUseSummary::Open {
                            causes: causes.clone(),
                        },
                    },
                };
                merged.insert(place_id.clone(), next);
            }
        }
        merged
    }
}

fn push_len_prefixed_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

fn compute_summary_digest(canonical_events: &[PointerUseEvent]) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(SUMMARY_DIGEST_DOMAIN);
    buf.extend_from_slice(&(canonical_events.len() as u64).to_le_bytes());
    for event in canonical_events {
        push_len_prefixed_str(&mut buf, &event.unit_label);
        push_len_prefixed_str(&mut buf, &event.function);
        buf.extend_from_slice(&(event.line as u64).to_le_bytes());
        let kind_tag: u8 = match event.kind {
            PointerUseKind::Store => 0,
            PointerUseKind::Read => 1,
            PointerUseKind::Borrow => 2,
            PointerUseKind::Release => 3,
            PointerUseKind::Escape => 4,
        };
        buf.push(kind_tag);
        match &event.guard.guard_condition {
            None => buf.push(0),
            Some(cond) => {
                buf.push(1);
                push_len_prefixed_str(&mut buf, cond);
            }
        }
        match &event.guard.thread_context {
            ThreadContext::SingleThreaded => buf.push(0),
            ThreadContext::MutexHeld(lock_name) => {
                buf.push(1);
                push_len_prefixed_str(&mut buf, lock_name);
            }
            ThreadContext::UnsynchronizedMultiThread => buf.push(2),
        }
        push_len_prefixed_str(&mut buf, &event.source_digest);
    }
    qcore_schemas::sha256_hex(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_event(
        unit_label: &str,
        function: &str,
        line: usize,
        kind: PointerUseKind,
        guard_condition: Option<&str>,
        thread_context: ThreadContext,
        source_digest: &str,
    ) -> PointerUseEvent {
        PointerUseEvent {
            unit_label: unit_label.to_string(),
            function: function.to_string(),
            line,
            kind,
            guard: UseGuardContext {
                guard_condition: guard_condition.map(str::to_string),
                thread_context,
            },
            source_digest: source_digest.to_string(),
        }
    }

    fn assert_open_cause_control(cause: OpenCause) {
        let open = PlaceUseSummary::open(cause);
        assert!(open.is_open());
        assert_eq!(
            open,
            PlaceUseSummary::Open {
                causes: BTreeSet::from([cause]),
            }
        );

        let closed = PlaceUseSummary::closed(vec![sample_event(
            "unit_a.c",
            "init_ctx",
            42,
            PointerUseKind::Store,
            Some("ctx != NULL"),
            ThreadContext::SingleThreaded,
            "digest_a",
        )]);
        assert!(!closed.is_open());

        // Open absorbs Closed in both directions.
        assert_eq!(PlaceUseSummary::merge(&open, &closed), open);
        assert_eq!(PlaceUseSummary::merge(&closed, &open), open);

        // Recording an event after mark_open preserves Open in UnitPlaceSummaries.
        let mut unit = UnitPlaceSummaries::new("unit_a.c", "unit_digest_a");
        unit.mark_open("struct ctx::buf", cause);
        unit.record_event(
            "struct ctx::buf",
            sample_event(
                "unit_a.c",
                "free_ctx",
                88,
                PointerUseKind::Release,
                None,
                ThreadContext::SingleThreaded,
                "digest_a",
            ),
        );
        assert_eq!(unit.places.get("struct ctx::buf"), Some(&open));
    }

    #[test]
    fn open_cause_control_unread_access() {
        assert_open_cause_control(OpenCause::UnreadAccess);
    }

    #[test]
    fn open_cause_control_pointer_cast() {
        assert_open_cause_control(OpenCause::PointerCast);
    }

    #[test]
    fn open_cause_control_union_or_bitfield() {
        assert_open_cause_control(OpenCause::UnionOrBitfield);
    }

    #[test]
    fn open_cause_control_opaque_callee() {
        assert_open_cause_control(OpenCause::OpaqueCallee);
    }

    #[test]
    fn open_cause_control_indirect_alias() {
        assert_open_cause_control(OpenCause::IndirectAlias);
    }

    #[test]
    fn open_cause_control_unsynchronized_multi_thread() {
        assert_open_cause_control(OpenCause::UnsynchronizedMultiThread);
    }

    #[test]
    fn open_cause_control_missing_unit() {
        assert_open_cause_control(OpenCause::MissingUnit);
    }

    #[test]
    fn open_cause_control_runtime_loaded_plugin() {
        assert_open_cause_control(OpenCause::RuntimeLoadedPlugin);
    }

    #[test]
    fn merge_is_commutative_for_closed_and_open() {
        let e1 = sample_event(
            "producer.c",
            "alloc_field",
            10,
            PointerUseKind::Store,
            None,
            ThreadContext::SingleThreaded,
            "sha_prod",
        );
        let e2 = sample_event(
            "consumer.c",
            "release_field",
            55,
            PointerUseKind::Release,
            Some("owner == 1"),
            ThreadContext::MutexHeld("ctx->lock".to_string()),
            "sha_cons",
        );

        let c1 = PlaceUseSummary::closed(vec![e1]);
        let c2 = PlaceUseSummary::closed(vec![e2]);
        let o1 = PlaceUseSummary::open(OpenCause::PointerCast);
        let o2 = PlaceUseSummary::open(OpenCause::OpaqueCallee);

        assert_eq!(
            PlaceUseSummary::merge(&c1, &c2),
            PlaceUseSummary::merge(&c2, &c1)
        );
        assert_eq!(
            PlaceUseSummary::merge(&c1, &o1),
            PlaceUseSummary::merge(&o1, &c1)
        );
        assert_eq!(
            PlaceUseSummary::merge(&o1, &o2),
            PlaceUseSummary::merge(&o2, &o1)
        );
    }

    #[test]
    fn merge_is_associative_across_all_combinations() {
        let c1 = PlaceUseSummary::closed(vec![sample_event(
            "a.c",
            "f_a",
            12,
            PointerUseKind::Store,
            None,
            ThreadContext::SingleThreaded,
            "d_a",
        )]);
        let c2 = PlaceUseSummary::closed(vec![sample_event(
            "b.c",
            "f_b",
            24,
            PointerUseKind::Borrow,
            Some("ready"),
            ThreadContext::MutexHeld("mu".to_string()),
            "d_b",
        )]);
        let c3 = PlaceUseSummary::closed(vec![sample_event(
            "c.c",
            "f_c",
            36,
            PointerUseKind::Release,
            None,
            ThreadContext::SingleThreaded,
            "d_c",
        )]);
        let o1 = PlaceUseSummary::open(OpenCause::IndirectAlias);
        let o2 = PlaceUseSummary::open(OpenCause::MissingUnit);

        let samples = [c1, c2, c3, o1, o2];
        for a in &samples {
            for b in &samples {
                for c in &samples {
                    let left = PlaceUseSummary::merge(&PlaceUseSummary::merge(a, b), c);
                    let right = PlaceUseSummary::merge(a, &PlaceUseSummary::merge(b, c));
                    assert_eq!(left, right);
                }
            }
        }
    }

    #[test]
    fn open_is_strictly_absorbing_in_both_orders_and_unions_causes() {
        let closed = PlaceUseSummary::closed(vec![sample_event(
            "u.c",
            "fn_u",
            5,
            PointerUseKind::Read,
            None,
            ThreadContext::SingleThreaded,
            "du",
        )]);
        let o1 = PlaceUseSummary::open(OpenCause::UnreadAccess);
        let o2 = PlaceUseSummary::open(OpenCause::UnionOrBitfield);

        assert_eq!(PlaceUseSummary::merge(&o1, &closed), o1);
        assert_eq!(PlaceUseSummary::merge(&closed, &o1), o1);

        let both = PlaceUseSummary::merge(&o1, &o2);
        assert!(both.is_open());
        assert_eq!(
            both,
            PlaceUseSummary::Open {
                causes: BTreeSet::from([OpenCause::UnreadAccess, OpenCause::UnionOrBitfield]),
            }
        );
        assert_eq!(PlaceUseSummary::merge(&both, &closed), both);
        assert_eq!(PlaceUseSummary::merge(&closed, &both), both);
    }

    #[test]
    fn closed_digest_is_stable_under_event_reordering_and_duplicates() {
        let e1 = sample_event(
            "a.c",
            "store_it",
            11,
            PointerUseKind::Store,
            Some("ok"),
            ThreadContext::SingleThreaded,
            "sha_a",
        );
        let e2 = sample_event(
            "b.c",
            "read_it",
            22,
            PointerUseKind::Read,
            None,
            ThreadContext::MutexHeld("g_lock".to_string()),
            "sha_b",
        );
        let e3 = sample_event(
            "c.c",
            "escape_it",
            33,
            PointerUseKind::Escape,
            Some("flag != 0"),
            ThreadContext::UnsynchronizedMultiThread,
            "sha_c",
        );

        let s_forward = PlaceUseSummary::closed(vec![e1.clone(), e2.clone(), e3.clone()]);
        let s_reverse = PlaceUseSummary::closed(vec![e3.clone(), e2.clone(), e1.clone()]);
        let s_with_dups = PlaceUseSummary::closed(vec![e2.clone(), e1.clone(), e3.clone(), e1, e2]);

        assert_eq!(s_forward, s_reverse);
        assert_eq!(s_forward, s_with_dups);

        match &s_forward {
            PlaceUseSummary::Closed {
                events,
                summary_digest,
            } => {
                assert_eq!(events.len(), 3);
                assert_eq!(summary_digest.len(), 64);
            }
            PlaceUseSummary::Open { .. } => panic!("expected Closed summary"),
        }
    }

    #[test]
    fn closed_digest_changes_on_any_event_field_mutation() {
        let base = sample_event(
            "u.c",
            "f",
            10,
            PointerUseKind::Store,
            Some("g"),
            ThreadContext::MutexHeld("m".to_string()),
            "dig",
        );
        let base_summary = PlaceUseSummary::closed(vec![base.clone()]);

        let variants = [
            PointerUseEvent {
                unit_label: "u2.c".to_string(),
                ..base.clone()
            },
            PointerUseEvent {
                function: "f2".to_string(),
                ..base.clone()
            },
            PointerUseEvent {
                line: 11,
                ..base.clone()
            },
            PointerUseEvent {
                kind: PointerUseKind::Release,
                ..base.clone()
            },
            PointerUseEvent {
                guard: UseGuardContext {
                    guard_condition: None,
                    thread_context: base.guard.thread_context.clone(),
                },
                ..base.clone()
            },
            PointerUseEvent {
                guard: UseGuardContext {
                    guard_condition: base.guard.guard_condition.clone(),
                    thread_context: ThreadContext::SingleThreaded,
                },
                ..base.clone()
            },
            PointerUseEvent {
                source_digest: "dig2".to_string(),
                ..base
            },
        ];

        let PlaceUseSummary::Closed {
            summary_digest: base_digest,
            ..
        } = base_summary
        else {
            panic!("expected Closed");
        };

        for mutated in variants {
            let PlaceUseSummary::Closed {
                summary_digest: mutated_digest,
                ..
            } = PlaceUseSummary::closed(vec![mutated])
            else {
                panic!("expected Closed");
            };
            assert_ne!(base_digest, mutated_digest);
        }
    }

    #[test]
    fn unit_place_summaries_record_mark_open_and_merge_units_order_independent() {
        let mut u1 = UnitPlaceSummaries::new("u1.c", "u1_digest");
        u1.record_event(
            "struct s::p",
            sample_event(
                "u1.c",
                "create",
                14,
                PointerUseKind::Store,
                None,
                ThreadContext::SingleThreaded,
                "u1_digest",
            ),
        );
        u1.record_event(
            "struct s::q",
            sample_event(
                "u1.c",
                "peek",
                20,
                PointerUseKind::Borrow,
                Some("p != NULL"),
                ThreadContext::MutexHeld("s_mu".to_string()),
                "u1_digest",
            ),
        );

        let mut u2 = UnitPlaceSummaries::new("u2.c", "u2_digest");
        u2.record_event(
            "struct s::p",
            sample_event(
                "u2.c",
                "destroy",
                45,
                PointerUseKind::Release,
                None,
                ThreadContext::SingleThreaded,
                "u2_digest",
            ),
        );
        u2.mark_open("struct s::q", OpenCause::OpaqueCallee);
        u2.mark_open("struct s::q", OpenCause::RuntimeLoadedPlugin);

        let merged_12 = UnitPlaceSummaries::merge_units([&u1, &u2]);
        let merged_21 = UnitPlaceSummaries::merge_units([&u2, &u1]);
        assert_eq!(merged_12, merged_21);

        match merged_12.get("struct s::p") {
            Some(PlaceUseSummary::Closed { events, .. }) => assert_eq!(events.len(), 2),
            other => panic!("expected Closed with 2 events, got {other:?}"),
        }
        assert_eq!(
            merged_12.get("struct s::q"),
            Some(&PlaceUseSummary::Open {
                causes: BTreeSet::from([OpenCause::OpaqueCallee, OpenCause::RuntimeLoadedPlugin,]),
            })
        );
    }

    #[test]
    fn serde_json_round_trip_for_all_types() {
        let mut unit = UnitPlaceSummaries::new("alpha.c", "alpha_sha");
        unit.record_event(
            "global::ptr",
            sample_event(
                "alpha.c",
                "alpha_store",
                7,
                PointerUseKind::Store,
                Some("cond"),
                ThreadContext::MutexHeld("lock_a".to_string()),
                "alpha_sha",
            ),
        );
        unit.record_event(
            "global::ptr",
            sample_event(
                "alpha.c",
                "alpha_escape",
                9,
                PointerUseKind::Escape,
                None,
                ThreadContext::UnsynchronizedMultiThread,
                "alpha_sha",
            ),
        );
        unit.mark_open("struct x::y", OpenCause::PointerCast);
        unit.mark_open("struct x::y", OpenCause::MissingUnit);

        let json = serde_json::to_string(&unit).expect("serialize to json");
        let decoded: UnitPlaceSummaries =
            serde_json::from_str(&json).expect("deserialize from json");
        assert_eq!(decoded, unit);
    }

    #[test]
    fn postcard_round_trip_for_all_types() {
        let mut unit = UnitPlaceSummaries::new("beta.c", "beta_sha");
        unit.record_event(
            "struct node::next",
            sample_event(
                "beta.c",
                "link_node",
                31,
                PointerUseKind::Borrow,
                Some("node != NULL"),
                ThreadContext::SingleThreaded,
                "beta_sha",
            ),
        );
        unit.mark_open("struct node::opaque", OpenCause::IndirectAlias);
        unit.mark_open("struct node::opaque", OpenCause::UnionOrBitfield);

        let bytes = postcard::to_allocvec(&unit).expect("serialize to postcard");
        let decoded: UnitPlaceSummaries =
            postcard::from_bytes(&bytes).expect("deserialize from postcard");
        assert_eq!(decoded, unit);
    }
}
