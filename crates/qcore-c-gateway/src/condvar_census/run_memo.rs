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

//! Card **SYNC-PREPASS-WALL-TIME**: the C5 path reader's callee memo.
//!
//! A test root's run (no step budget) reads every callee once per incoming
//! state, and every test root reads the engine's callees again from the
//! start: the same callee is entered again and again from the same state
//! (states that differ only in the caller's locals, which a callee never sees,
//! and roots that reach the same library code). On Fluent Bit's 110
//! `tests/internal` files this made the 10p/10q pre-pass run for hours.
//!
//! What an unbudgeted callee run computes is a function of:
//!
//! * the callee and its entry [`Global`] (it starts with empty locals);
//! * the call stack, only through its length (the depth refusal) and which
//!   functions the callee may reach are on it (the recursion refusal): the
//!   reader enters only relevant callees, so the key keeps the stack's
//!   members among the callee's relevant direct-call closure, itself
//!   included;
//! * the root's published names (a destroy's release test reads them);
//! * the program and tables, fixed for the whole census.
//!
//! The root itself is always on the stack, so a callee never runs as the root
//! and the reader's root-only steps (scope ends, publication) never run inside
//! one. A run's only effects outside its result are its releases (and, with
//! lifecycle roles, its lifecycle-call readings): the memo records every
//! release call of a run, nested runs included, and a stored result replays
//! them through the same `C5::release`, whose union into the current root's
//! readings is idempotent and order-free. So every root's readings, and every
//! verdict decided from them, are exactly those of the unmemoized reader.
//!
//! The memo is used only while the run has no step budget and no lifecycle
//! roles: a budgeted run (a spawned entry's, a lifecycle clause check's)
//! charges every statement it steps, so skipping a repeated callee would move
//! where its budget runs out, and lifecycle-call readings are not recorded for
//! replay. Stored results are dropped whole past [`STORED_STATES_LIMIT`]; a
//! dropped result is only read again.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::{Global, PState, Val};

/// One callee result: every state it returns with, and the returned value.
pub(super) type Exits = BTreeSet<(Global, Option<Val>)>;

/// One release call of a run: `(definition, token index, what, states)`.
pub(super) type ReleaseCall = (usize, usize, String, BTreeSet<PState>);

/// Stored exit states past which the memo drops every stored result (a
/// memory bound only; dropping changes nothing but the time).
pub(super) const STORED_STATES_LIMIT: usize = 500_000;

thread_local! {
    static DISABLED: Cell<bool> = const { Cell::new(false) };
    static HITS: Cell<usize> = const { Cell::new(0) };
}

/// A stored callee run.
pub(super) struct Entry {
    pub(super) exits: Exits,
    pub(super) releases: Vec<ReleaseCall>,
}

/// `(callee, stack length, stack members the callee may reach)`.
pub(super) type Key = (usize, usize, Vec<usize>);

/// Per key, per entry state, the stored run.
type Runs = BTreeMap<Key, BTreeMap<Global, Rc<Entry>>>;

/// The callee memo of one census: shared by its test roots.
#[derive(Default)]
pub(super) struct RunMemo {
    /// Per relevant definition, its relevant direct callees.
    graph: BTreeMap<usize, Vec<usize>>,
    /// Per definition, its relevant direct-call closure, itself included.
    closure: BTreeMap<usize, Rc<BTreeSet<usize>>>,
    /// Per published-name set, per key, per entry state.
    results: BTreeMap<BTreeSet<String>, Runs>,
    stored: usize,
    /// The release calls of every run in progress, innermost last.
    logs: Vec<Vec<ReleaseCall>>,
}

impl RunMemo {
    /// A memo over the program's direct calls among its relevant functions.
    pub(super) fn new(direct: &[BTreeSet<usize>], relevant: &BTreeSet<usize>) -> Self {
        let graph = relevant
            .iter()
            .map(|id| {
                let callees = direct[*id]
                    .iter()
                    .copied()
                    .filter(|callee| relevant.contains(callee))
                    .collect();
                (*id, callees)
            })
            .collect();
        Self {
            graph,
            ..Self::default()
        }
    }

    /// Whether a run with this budget and these roles may use the memo.
    pub(super) fn applies(budget: Option<usize>, lifecycle: bool) -> bool {
        budget.is_none() && !lifecycle && !DISABLED.with(Cell::get)
    }

    fn closure(&mut self, definition: usize) -> Rc<BTreeSet<usize>> {
        if let Some(found) = self.closure.get(&definition) {
            return Rc::clone(found);
        }
        let mut seen = BTreeSet::from([definition]);
        let mut work = vec![definition];
        while let Some(id) = work.pop() {
            for callee in self.graph.get(&id).into_iter().flatten() {
                if seen.insert(*callee) {
                    work.push(*callee);
                }
            }
        }
        let seen = Rc::new(seen);
        self.closure.insert(definition, Rc::clone(&seen));
        seen
    }

    /// The key of a run of `definition` entered with this stack.
    pub(super) fn key(&mut self, definition: usize, stack: &[usize]) -> Key {
        let closure = self.closure(definition);
        let mut members = stack
            .iter()
            .copied()
            .filter(|id| closure.contains(id))
            .collect::<Vec<_>>();
        members.sort_unstable();
        members.dedup();
        (definition, stack.len(), members)
    }

    pub(super) fn get(
        &self,
        published: &BTreeSet<String>,
        key: &Key,
        global: &Global,
    ) -> Option<Rc<Entry>> {
        let entry = Rc::clone(self.results.get(published)?.get(key)?.get(global)?);
        HITS.with(|hits| hits.set(hits.get() + 1));
        Some(entry)
    }

    /// Begin recording a run's release calls.
    pub(super) fn begin(&mut self) {
        self.logs.push(Vec::new());
    }

    /// End the innermost run's recording: its release calls, which also
    /// belong to the run that called it.
    pub(super) fn end(&mut self) -> Vec<ReleaseCall> {
        let log = self.logs.pop().unwrap_or_default();
        if let Some(parent) = self.logs.last_mut() {
            parent.extend(log.iter().cloned());
        }
        log
    }

    /// Record a release call of the runs in progress.
    pub(super) fn record(&mut self, call: impl FnOnce() -> ReleaseCall) {
        if let Some(log) = self.logs.last_mut() {
            log.push(call());
        }
    }

    pub(super) fn insert(
        &mut self,
        published: &BTreeSet<String>,
        key: Key,
        global: Global,
        entry: Entry,
    ) {
        self.stored += entry.exits.len().max(1);
        if self.stored > STORED_STATES_LIMIT {
            self.results.clear();
            self.stored = entry.exits.len().max(1);
        }
        self.results
            .entry(published.clone())
            .or_default()
            .entry(key)
            .or_default()
            .insert(global, Rc::new(entry));
    }
}

/// Run `f` with the memo off on this thread (the identity tests compare the
/// census with and without it).
#[doc(hidden)]
pub fn without_run_memo<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            DISABLED.with(|disabled| disabled.set(self.0));
        }
    }
    let _restore = Restore(DISABLED.with(|disabled| disabled.replace(true)));
    f()
}

/// How many repeated callee runs the memo has answered on this thread (the
/// identity tests assert that a fixture exercises it).
#[doc(hidden)]
#[must_use]
pub fn run_memo_hits() -> usize {
    HITS.with(Cell::get)
}

/// One expression's states after a call, each distinct state once.
///
/// Every consumer of an expression's states reads them as a set: the
/// statement reader inserts each into a state set, a release or lifecycle
/// reading unions over them, and each later call of the expression is a
/// function of its state alone. So a duplicate adds nothing but another
/// identical run of every later call (and a product of duplicates across the
/// expression's calls). Only an unbudgeted run may drop one: a budgeted run
/// charges each duplicate's later callee steps.
pub(super) fn distinct<T: Ord>(states: Vec<T>) -> Vec<T> {
    if states.len() < 2 {
        return states;
    }
    states
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
