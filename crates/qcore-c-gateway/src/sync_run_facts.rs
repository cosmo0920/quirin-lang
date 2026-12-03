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

/// Outcome of one census site for a `(caller, callee)` obligation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunSyncFacts {
    loop_owner_discharged: BTreeSet<(String, String)>,
    thread_sync_discharged: BTreeSet<(String, String)>,
    premises: BTreeSet<String>,
}

fn collect_discharged<'a>(
    sites: impl IntoIterator<Item = (&'a str, &'a str, SiteDecision)>,
) -> BTreeSet<(String, String)> {
    let mut grouped: BTreeMap<(String, String), bool> = BTreeMap::new();
    for (caller, callee, decision) in sites {
        let key = (caller.to_owned(), callee.to_owned());
        let ok = decision == SiteDecision::Discharged;
        grouped
            .entry(key)
            .and_modify(|all_ok| *all_ok &= ok)
            .or_insert(ok);
    }
    grouped
        .into_iter()
        .filter_map(|(key, all_ok)| all_ok.then_some(key))
        .collect()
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
        Self {
            loop_owner_discharged: collect_discharged(loop_owner_sites),
            thread_sync_discharged: collect_discharged(thread_sync_sites),
            premises: premises.into_iter().collect(),
        }
    }

    /// Whether every census site of `(caller, callee)` discharged its `10p`
    /// loop-owner obligation.
    #[must_use]
    pub fn loop_owner_discharged(&self, caller: &str, callee: &str) -> bool {
        self.loop_owner_discharged
            .contains(&(caller.to_owned(), callee.to_owned()))
    }

    /// Whether every census site of `(caller, callee)` discharged its `10q`
    /// thread-synchronization obligation.
    #[must_use]
    pub fn thread_sync_discharged(&self, caller: &str, callee: &str) -> bool {
        self.thread_sync_discharged
            .contains(&(caller.to_owned(), callee.to_owned()))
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
}
