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

//! Run-wide census discharge facts for gateway rules **10p** (`resource_loop_owner`)
//! and **10q** (`resource_thread_sync`), mirroring [`crate::member_run_facts`] (12n).
//!
//! Per-unit resource analysis derives neither thread ownership nor condvar/join
//! synchronization on its own, so without installed [`RunSyncFacts`] every
//! `resource_loop_owner` and `resource_thread_sync` call is refused in
//! [`crate::legacy_literal_premise`]. When `qcore-audit` runs the whole-program
//! loop-owner and condvar/join censuses as a pre-pass (`qcore_audit::sync_prepass`),
//! it installs the resulting [`RunSyncFacts`] on the analysing thread via [`scoped`].
//!
//! Fail-closed admission rule (`QCore.SyncRunFacts`):
//! - A `(caller, callee)` pair is admitted **only** when the census recorded at
//!   least one site for `(caller, callee)` and **every** recorded site for that
//!   pair was [`SiteDecision::Discharged`].
//! - Any single [`SiteDecision::Refused`] or [`SiteDecision::Unresolved`] site,
//!   or an absent pair, or absent run facts (`installed() == None`), refuses.
//! - Admission of `10p`/`10q` never bypasses any other premise on the same callee.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Outcome of one census site for a `(caller, callee)` obligation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteDecision {
    /// Every derived path/context for this site satisfied the obligation.
    Discharged,
    /// At least one derived path/context violated the obligation.
    Refused,
    /// Derivation was incomplete or unresolved on at least one path.
    Unresolved,
}

/// Run-wide `10p` (loop-owner) and `10q` (thread-synchronization) discharge
/// sets derived by a whole-program census pre-pass.
///
/// Both discharged and refused `(caller, callee)` pairs are tracked so that
/// per-unit facts can be merged via [`Self::merge`] / [`Self::merge_all`]
/// without losing fail-closed refusals across units: any pair refused or
/// unresolved in one unit stays refused in the merged facts even if another
/// unit discharged every site it saw for the same pair.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSyncFacts {
    loop_owner_discharged: BTreeSet<(String, String)>,
    #[serde(default)]
    loop_owner_refused: BTreeSet<(String, String)>,
    thread_sync_discharged: BTreeSet<(String, String)>,
    #[serde(default)]
    thread_sync_refused: BTreeSet<(String, String)>,
    premises: BTreeSet<String>,
}

type SitePairSet = BTreeSet<(String, String)>;

fn partition_verdicts<'a>(
    sites: impl IntoIterator<Item = (&'a str, &'a str, SiteDecision)>,
) -> (SitePairSet, SitePairSet) {
    let mut grouped: BTreeMap<(String, String), bool> = BTreeMap::new();
    for (caller, callee, decision) in sites {
        let key = (caller.to_owned(), callee.to_owned());
        let ok = decision == SiteDecision::Discharged;
        grouped
            .entry(key)
            .and_modify(|all_ok| *all_ok &= ok)
            .or_insert(ok);
    }
    let mut discharged = SitePairSet::new();
    let mut refused = SitePairSet::new();
    for (key, all_ok) in grouped {
        if all_ok {
            discharged.insert(key);
        } else {
            refused.insert(key);
        }
    }
    (discharged, refused)
}

fn merge_sets(
    discharged: &mut SitePairSet,
    refused: &mut SitePairSet,
    other_discharged: SitePairSet,
    other_refused: SitePairSet,
) {
    // Refusal is absorbing: a pair refused/unresolved in either side stays
    // refused in the merged facts and is evicted from the discharged set.
    refused.extend(other_refused);
    discharged.extend(other_discharged);
    discharged.retain(|pair| !refused.contains(pair));
}

impl RunSyncFacts {
    /// Build fail-closed run facts from per-site census verdicts.
    ///
    /// A `(caller, callee)` pair is admitted only if it appears at least once
    /// and every site recorded for it is [`SiteDecision::Discharged`].
    #[must_use]
    pub fn from_verdicts<'a>(
        loop_owner_sites: impl IntoIterator<Item = (&'a str, &'a str, SiteDecision)>,
        thread_sync_sites: impl IntoIterator<Item = (&'a str, &'a str, SiteDecision)>,
        premises: impl IntoIterator<Item = String>,
    ) -> Self {
        let (loop_owner_discharged, loop_owner_refused) = partition_verdicts(loop_owner_sites);
        let (thread_sync_discharged, thread_sync_refused) = partition_verdicts(thread_sync_sites);
        Self {
            loop_owner_discharged,
            loop_owner_refused,
            thread_sync_discharged,
            thread_sync_refused,
            premises: premises.into_iter().collect(),
        }
    }

    /// Monotonically merge `other` into `self` while preserving whole-program
    /// fail-closed semantics.
    ///
    /// A `(caller, callee)` pair is discharged in the merged facts if and only
    /// if it was discharged in at least one side and refused/unresolved in
    /// neither side. Refusal is absorbing: once refused in any unit, the pair
    /// remains refused regardless of merge order.
    pub fn merge(&mut self, other: Self) {
        merge_sets(
            &mut self.loop_owner_discharged,
            &mut self.loop_owner_refused,
            other.loop_owner_discharged,
            other.loop_owner_refused,
        );
        merge_sets(
            &mut self.thread_sync_discharged,
            &mut self.thread_sync_refused,
            other.thread_sync_discharged,
            other.thread_sync_refused,
        );
        self.premises.extend(other.premises);
    }

    /// Combine per-unit [`RunSyncFacts`] into whole-program run facts using
    /// [`Self::merge`]. An empty iterator produces [`Self::default`], which
    /// refuses every site.
    #[must_use]
    pub fn merge_all(iter: impl IntoIterator<Item = Self>) -> Self {
        let mut merged = Self::default();
        for facts in iter {
            merged.merge(facts);
        }
        merged
    }

    /// Whether every census site of `(caller, callee)` discharged its `10p`
    /// loop-owner obligation.
    #[must_use]
    pub fn loop_owner_discharged(&self, caller: &str, callee: &str) -> bool {
        let key = (caller.to_owned(), callee.to_owned());
        self.loop_owner_discharged.contains(&key) && !self.loop_owner_refused.contains(&key)
    }

    /// Whether every census site of `(caller, callee)` discharged its `10q`
    /// thread-synchronization obligation.
    #[must_use]
    pub fn thread_sync_discharged(&self, caller: &str, callee: &str) -> bool {
        let key = (caller.to_owned(), callee.to_owned());
        self.thread_sync_discharged.contains(&key) && !self.thread_sync_refused.contains(&key)
    }

    /// Every discharged `10p` `(caller, callee)` pair.
    #[must_use]
    pub fn loop_owner_pairs(&self) -> &BTreeSet<(String, String)> {
        &self.loop_owner_discharged
    }

    /// Every discharged `10q` `(caller, callee)` pair.
    #[must_use]
    pub fn thread_sync_pairs(&self) -> &BTreeSet<(String, String)> {
        &self.thread_sync_discharged
    }

    /// Named premises relied upon by the census pre-pass.
    #[must_use]
    pub fn premises(&self) -> &BTreeSet<String> {
        &self.premises
    }

    /// Stable SHA-256 digest of these run-wide sync facts for manifest/gate
    /// cache invalidation and isolated-worker integrity verification.
    pub fn digest(&self) -> Result<String, String> {
        let bytes =
            postcard::to_allocvec(self).map_err(|e| format!("RunSyncFacts digest encode: {e}"))?;
        Ok(qcore_schemas::sha256_hex(&bytes))
    }
}

thread_local! {
    static INSTALLED: RefCell<Option<Arc<RunSyncFacts>>> = const { RefCell::new(None) };
}

/// Install `facts` on the current thread for the duration of `f`, restoring
/// any previous installation even if `f` panics.
pub fn scoped<T>(facts: Option<Arc<RunSyncFacts>>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<RunSyncFacts>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            INSTALLED.with(|cell| {
                *cell.borrow_mut() = self.0.take();
            });
        }
    }
    let previous = INSTALLED.with(|cell| cell.replace(facts));
    let _restore = Restore(previous);
    f()
}

/// The `RunSyncFacts` installed on the current thread, if any.
#[must_use]
pub fn installed() -> Option<Arc<RunSyncFacts>> {
    INSTALLED.with(|cell| cell.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_absent_facts_refuse_every_site() {
        assert!(installed().is_none());
        let empty = RunSyncFacts::default();
        assert!(!empty.loop_owner_discharged("f", "flb_input_collector_pause"));
        assert!(!empty.thread_sync_discharged("f", "pthread_cond_wait"));
    }

    #[test]
    fn digest_is_deterministic_and_sensitive_to_verdicts() {
        let empty = RunSyncFacts::default();
        let discharged = RunSyncFacts::from_verdicts(
            [("f", "op", SiteDecision::Discharged)],
            [],
            ["p1".to_owned()],
        );
        let refused = RunSyncFacts::from_verdicts(
            [("f", "op", SiteDecision::Refused)],
            [],
            ["p1".to_owned()],
        );
        let d_empty_1 = empty.digest().expect("empty digest");
        let d_empty_2 = RunSyncFacts::default().digest().expect("empty digest 2");
        let d_discharged = discharged.digest().expect("discharged digest");
        let d_refused = refused.digest().expect("refused digest");
        assert_eq!(d_empty_1, d_empty_2);
        assert_ne!(d_empty_1, d_discharged);
        assert_ne!(d_discharged, d_refused);
    }

    #[test]
    fn any_non_discharged_site_refuses_the_pair() {
        let facts = RunSyncFacts::from_verdicts(
            [
                (
                    "ok_fn",
                    "flb_input_collector_pause",
                    SiteDecision::Discharged,
                ),
                (
                    "ok_fn",
                    "flb_input_collector_pause",
                    SiteDecision::Discharged,
                ),
                (
                    "mixed_refused",
                    "flb_input_collector_pause",
                    SiteDecision::Discharged,
                ),
                (
                    "mixed_refused",
                    "flb_input_collector_pause",
                    SiteDecision::Refused,
                ),
                (
                    "mixed_unresolved",
                    "flb_input_collector_resume",
                    SiteDecision::Discharged,
                ),
                (
                    "mixed_unresolved",
                    "flb_input_collector_resume",
                    SiteDecision::Unresolved,
                ),
            ],
            [
                ("waiter", "pthread_cond_wait", SiteDecision::Discharged),
                ("bad_waiter", "pthread_cond_wait", SiteDecision::Discharged),
                ("bad_waiter", "pthread_cond_wait", SiteDecision::Refused),
            ],
            ["P-INSTANCE".into(), "P-SYNC-INSTANCE".into()],
        );
        assert!(facts.loop_owner_discharged("ok_fn", "flb_input_collector_pause"));
        assert!(!facts.loop_owner_discharged("ok_fn", "flb_input_collector_resume"));
        assert!(!facts.loop_owner_discharged("other_fn", "flb_input_collector_pause"));
        assert!(!facts.loop_owner_discharged("mixed_refused", "flb_input_collector_pause"));
        assert!(!facts.loop_owner_discharged("mixed_unresolved", "flb_input_collector_resume"));
        assert!(facts.thread_sync_discharged("waiter", "pthread_cond_wait"));
        assert!(!facts.thread_sync_discharged("bad_waiter", "pthread_cond_wait"));
        assert!(facts.premises().contains("P-INSTANCE"));
        assert!(facts.premises().contains("P-SYNC-INSTANCE"));
    }

    #[test]
    fn scoped_installs_nests_and_restores_on_panic() {
        let outer = Arc::new(RunSyncFacts::from_verdicts(
            [("a", "c1", SiteDecision::Discharged)],
            [],
            [],
        ));
        let inner = Arc::new(RunSyncFacts::from_verdicts(
            [("b", "c2", SiteDecision::Discharged)],
            [],
            [],
        ));
        scoped(Some(outer.clone()), || {
            assert!(installed().unwrap().loop_owner_discharged("a", "c1"));
            let caught = std::panic::catch_unwind(|| {
                scoped(Some(inner.clone()), || {
                    assert!(installed().unwrap().loop_owner_discharged("b", "c2"));
                    assert!(!installed().unwrap().loop_owner_discharged("a", "c1"));
                    panic!("unwind check");
                });
            });
            assert!(caught.is_err());
            assert!(installed().unwrap().loop_owner_discharged("a", "c1"));
            assert!(!installed().unwrap().loop_owner_discharged("b", "c2"));
        });
        assert!(installed().is_none());
    }

    #[test]
    fn serde_json_and_postcard_round_trip() {
        let facts = RunSyncFacts::from_verdicts(
            [
                (
                    "ok_fn",
                    "flb_input_collector_pause",
                    SiteDecision::Discharged,
                ),
                (
                    "bad_fn",
                    "flb_input_collector_resume",
                    SiteDecision::Refused,
                ),
                (
                    "unres_fn",
                    "flb_input_collector_pause",
                    SiteDecision::Unresolved,
                ),
            ],
            [
                ("waiter", "pthread_cond_wait", SiteDecision::Discharged),
                ("bad_waiter", "pthread_cond_wait", SiteDecision::Refused),
            ],
            ["P-INSTANCE".into(), "P-SYNC-INSTANCE".into()],
        );

        let json = serde_json::to_string(&facts).expect("serialize RunSyncFacts to JSON");
        let from_json: RunSyncFacts =
            serde_json::from_str(&json).expect("deserialize RunSyncFacts from JSON");
        assert_eq!(from_json, facts);
        assert!(from_json.loop_owner_discharged("ok_fn", "flb_input_collector_pause"));
        assert!(!from_json.loop_owner_discharged("bad_fn", "flb_input_collector_resume"));
        assert!(!from_json.loop_owner_discharged("unres_fn", "flb_input_collector_pause"));
        assert!(from_json.thread_sync_discharged("waiter", "pthread_cond_wait"));
        assert!(!from_json.thread_sync_discharged("bad_waiter", "pthread_cond_wait"));

        let bytes = postcard::to_stdvec(&facts).expect("serialize RunSyncFacts to postcard");
        let from_postcard: RunSyncFacts =
            postcard::from_bytes(&bytes).expect("deserialize RunSyncFacts from postcard");
        assert_eq!(from_postcard, facts);

        for decision in [
            SiteDecision::Discharged,
            SiteDecision::Refused,
            SiteDecision::Unresolved,
        ] {
            let d_json = serde_json::to_string(&decision).expect("serialize SiteDecision");
            assert_eq!(
                serde_json::from_str::<SiteDecision>(&d_json).expect("deserialize SiteDecision"),
                decision
            );
            let d_bytes = postcard::to_stdvec(&decision).expect("postcard SiteDecision");
            assert_eq!(
                postcard::from_bytes::<SiteDecision>(&d_bytes)
                    .expect("postcard deserialize SiteDecision"),
                decision
            );
        }
    }

    #[test]
    fn merge_disjoint_units_combines_cleanly() {
        let unit_a = RunSyncFacts::from_verdicts(
            [(
                "fn_a",
                "flb_input_collector_pause",
                SiteDecision::Discharged,
            )],
            [("wait_a", "pthread_cond_wait", SiteDecision::Discharged)],
            ["P-INSTANCE".into()],
        );
        let unit_b = RunSyncFacts::from_verdicts(
            [(
                "fn_b",
                "flb_input_collector_resume",
                SiteDecision::Discharged,
            )],
            [("wait_b", "pthread_join", SiteDecision::Discharged)],
            ["P-SYNC-INSTANCE".into()],
        );

        let mut merged = unit_a.clone();
        merged.merge(unit_b.clone());

        assert!(merged.loop_owner_discharged("fn_a", "flb_input_collector_pause"));
        assert!(merged.loop_owner_discharged("fn_b", "flb_input_collector_resume"));
        assert!(merged.thread_sync_discharged("wait_a", "pthread_cond_wait"));
        assert!(merged.thread_sync_discharged("wait_b", "pthread_join"));
        assert!(merged.premises().contains("P-INSTANCE"));
        assert!(merged.premises().contains("P-SYNC-INSTANCE"));
        assert_eq!(RunSyncFacts::merge_all([unit_a, unit_b]), merged);
        assert_eq!(
            RunSyncFacts::merge_all(std::iter::empty()),
            RunSyncFacts::default()
        );
    }

    #[test]
    fn merge_is_fail_closed_and_matches_whole_program_census() {
        let unit_a_loop = [
            ("shared_ok", "pause", SiteDecision::Discharged),
            ("conflict_refused", "pause", SiteDecision::Discharged),
            ("conflict_unresolved", "resume", SiteDecision::Discharged),
            ("only_a", "pause", SiteDecision::Discharged),
        ];
        let unit_a_sync = [
            ("sync_ok", "cond_wait", SiteDecision::Discharged),
            ("sync_conflict", "cond_wait", SiteDecision::Discharged),
        ];
        let unit_b_loop = [
            ("shared_ok", "pause", SiteDecision::Discharged),
            ("conflict_refused", "pause", SiteDecision::Refused),
            ("conflict_unresolved", "resume", SiteDecision::Unresolved),
            ("only_b", "resume", SiteDecision::Discharged),
        ];
        let unit_b_sync = [
            ("sync_ok", "cond_wait", SiteDecision::Discharged),
            ("sync_conflict", "cond_wait", SiteDecision::Unresolved),
        ];

        let unit_a = RunSyncFacts::from_verdicts(unit_a_loop, unit_a_sync, ["P-A".to_owned()]);
        let unit_b = RunSyncFacts::from_verdicts(unit_b_loop, unit_b_sync, ["P-B".to_owned()]);

        let whole_program = RunSyncFacts::from_verdicts(
            unit_a_loop.into_iter().chain(unit_b_loop),
            unit_a_sync.into_iter().chain(unit_b_sync),
            ["P-A".to_owned(), "P-B".to_owned()],
        );

        let merged_ab = RunSyncFacts::merge_all([unit_a.clone(), unit_b.clone()]);
        let merged_ba = RunSyncFacts::merge_all([unit_b, unit_a]);

        assert_eq!(merged_ab, whole_program);
        assert_eq!(merged_ba, whole_program);

        // Discharged pairs stay discharged.
        assert!(merged_ab.loop_owner_discharged("shared_ok", "pause"));
        assert!(merged_ab.loop_owner_discharged("only_a", "pause"));
        assert!(merged_ab.loop_owner_discharged("only_b", "resume"));
        assert!(merged_ab.thread_sync_discharged("sync_ok", "cond_wait"));

        // Any conflicting Refused or Unresolved site in either unit stays refused.
        assert!(!merged_ab.loop_owner_discharged("conflict_refused", "pause"));
        assert!(!merged_ab.loop_owner_discharged("conflict_unresolved", "resume"));
        assert!(!merged_ab.thread_sync_discharged("sync_conflict", "cond_wait"));
        assert!(
            !merged_ab
                .loop_owner_pairs()
                .contains(&("conflict_refused".to_owned(), "pause".to_owned()))
        );
        assert!(
            !merged_ab
                .loop_owner_pairs()
                .contains(&("conflict_unresolved".to_owned(), "resume".to_owned()))
        );
        assert!(
            !merged_ab
                .thread_sync_pairs()
                .contains(&("sync_conflict".to_owned(), "cond_wait".to_owned()))
        );

        // Merging a third unit that discharges the already-refused pair cannot revive it.
        let unit_c = RunSyncFacts::from_verdicts(
            [("conflict_refused", "pause", SiteDecision::Discharged)],
            [("sync_conflict", "cond_wait", SiteDecision::Discharged)],
            [],
        );
        let mut with_c = merged_ab;
        with_c.merge(unit_c);
        assert!(!with_c.loop_owner_discharged("conflict_refused", "pause"));
        assert!(!with_c.thread_sync_discharged("sync_conflict", "cond_wait"));
    }
}
