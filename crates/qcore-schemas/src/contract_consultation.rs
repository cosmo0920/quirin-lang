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

//! Card **VERDICT-CONTRACT-DEPENDENCIES** (gateway rule 13f): the names a
//! resource environment was asked for while a consumer kept a log.
//!
//! A [`crate::contract::ResourceContracts`] lookup by name
//! ([`crate::contract::ResourceContracts::contract`],
//! [`crate::contract::ResourceContracts::relational_contract`],
//! [`crate::contract::ResourceContracts::retaining_contract`]) notes the name
//! it was asked for, and whether it found a declaration, in the log of the
//! current thread when one is open. Nothing is noted when none is open, which
//! is every caller but the audit's dependency recording. The log is evidence
//! only: no lookup reads it, so it cannot change what a lookup returns, and a
//! consumer that never opens one sees exactly the environment it saw before.
//!
//! Logs nest: [`open`] starts a fresh log and hands back the enclosing one,
//! [`close`] restores it and returns what the inner log noted. A consumer that
//! reads a whole map ([`crate::contract::ResourceContracts::functions`] and the
//! side tables) and then decides about one name records it with [`note`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Cheap copy-on-write snapshot of the thread's consultation log, returned by
/// [`snapshot`] and handed back to [`restore`].
pub type ConsultedSnapshot = Option<Arc<Consulted>>;

/// Card **OP-STATE-FOLD-PER-ROW-READS** (gateway rule 14e): one read of a
/// constructor's stated result state: the declaration that stated it and the
/// member (`TAG.PATH`) read; no member is every member it states. A read of a
/// discriminant carries the values the work decided over.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateRead {
    pub declaration: String,
    pub member: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecidedValues>,
}

/// The values a discriminant was decided to hold, and the bits its reader
/// clears before it compares one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecidedValues {
    pub values: BTreeSet<i64>,
    pub mask: u64,
}

/// What one log noted: every name looked up, by whether the lookup found a
/// declaration in the environment it was asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consulted {
    /// Names whose lookup found a contract.
    pub found: BTreeSet<String>,
    /// Names whose lookup found none.
    pub missed: BTreeSet<String>,
    /// Card NULL-SAFETY-PROPERTY (gateway rule 14n): the named null premises
    /// (`null-deref:FUNCTION:LINE:VARIABLE`) the logged work relied on.
    pub null_premises: BTreeSet<String>,
    /// Card HANDOFF-CANDIDATE-OWN-CALLBACKS: declarations a decided callback
    /// invocation read (its candidates, and a composed candidate's own inner
    /// candidates), which the body need not spell.
    pub relied: BTreeSet<String>,
    /// Card OP-STATE-FOLD-PER-ROW-READS (gateway rule 14e): the stated result
    /// states the logged work read. Never rolled back ([`restore`]): a row
    /// whose read was dropped would keep a verdict the run's stores void.
    pub state_reads: BTreeSet<StateRead>,
}

impl Consulted {
    /// Add every name `other` noted.
    pub fn absorb(&mut self, other: &Self) {
        self.found.extend(other.found.iter().cloned());
        self.missed.extend(other.missed.iter().cloned());
        self.null_premises
            .extend(other.null_premises.iter().cloned());
        self.relied.extend(other.relied.iter().cloned());
        self.state_reads.extend(other.state_reads.iter().cloned());
    }

    /// Whether the log noted nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
            && self.missed.is_empty()
            && self.null_premises.is_empty()
            && self.relied.is_empty()
            && self.state_reads.is_empty()
    }
}

/// Card NULL-SAFETY-PROPERTY (gateway rule 14n): note that the current work
/// relied on the named null premise `name`, when a log is open.
pub fn note_null_premise(name: &str) {
    LOG.with(|log| {
        if let Some(current) = log.borrow_mut().as_mut()
            && !current.null_premises.contains(name)
        {
            Arc::make_mut(current).null_premises.insert(name.to_owned());
        }
    });
}

/// Card HANDOFF-CANDIDATE-OWN-CALLBACKS: note that the current work relied
/// on the declaration `name` through a decided callback invocation (the
/// body need not spell it), when a log is open.
pub fn note_relied(name: &str) {
    LOG.with(|log| {
        if let Some(current) = log.borrow_mut().as_mut()
            && !current.relied.contains(name)
        {
            Arc::make_mut(current).relied.insert(name.to_owned());
        }
    });
}

/// Card OP-STATE-FOLD-PER-ROW-READS (gateway rule 14e): note that the current
/// work read a constructor's stated state, when a log is open.
pub fn note_state_read(read: &StateRead) {
    LOG.with(|log| {
        if let Some(current) = log.borrow_mut().as_mut()
            && !current.state_reads.contains(read)
        {
            Arc::make_mut(current).state_reads.insert(read.clone());
        }
    });
}

thread_local! {
    static LOG: RefCell<Option<Arc<Consulted>>> = const { RefCell::new(None) };
}

/// Start a fresh log on this thread and return the enclosing one (if any),
/// which the matching [`close`] restores.
#[must_use]
pub fn open() -> Option<Consulted> {
    LOG.with(|log| {
        log.borrow_mut()
            .replace(Arc::new(Consulted::default()))
            .map(Arc::unwrap_or_clone)
    })
}

/// End the current log, restore `enclosing`, and return what the ended log
/// noted (empty when none was open).
pub fn close(enclosing: Option<Consulted>) -> Consulted {
    LOG.with(|log| {
        std::mem::replace(&mut *log.borrow_mut(), enclosing.map(Arc::new))
            .map(Arc::unwrap_or_clone)
            .unwrap_or_default()
    })
}

/// Add `consulted` to the current log, when one is open (an inner log's
/// names are the enclosing consumer's consultations too).
pub fn absorb(consulted: &Consulted) {
    if consulted.is_empty() {
        return;
    }
    LOG.with(|log| {
        if let Some(current) = log.borrow_mut().as_mut() {
            Arc::make_mut(current).absorb(consulted);
        }
    });
}

/// Note one lookup of `name` in the current log, when one is open.
pub fn note(name: &str, found: bool) {
    LOG.with(|log| {
        let mut log = log.borrow_mut();
        let Some(current) = log.as_mut() else {
            return;
        };
        let already = if found {
            current.found.contains(name)
        } else {
            current.missed.contains(name)
        };
        if !already {
            let set = if found {
                &mut Arc::make_mut(current).found
            } else {
                &mut Arc::make_mut(current).missed
            };
            set.insert(name.to_owned());
        }
    });
}

/// Whether a log is open on this thread.
#[must_use]
pub fn is_open() -> bool {
    LOG.with(|log| log.borrow().is_some())
}

/// A copy-on-write snapshot of the current log on this thread (`None` when
/// none is open), for a classification probe to hand back to [`restore`] if it
/// declines. O(1) (`Arc::clone`).
#[must_use]
pub fn snapshot() -> ConsultedSnapshot {
    LOG.with(|log| log.borrow().clone())
}

/// Restore the current log on this thread to `saved` (`None` when none was
/// open at [`snapshot`]), dropping every consultation noted since the snapshot
/// but the state reads, which stay. O(1) (`Arc::clone`) when there is none.
pub fn restore(saved: &ConsultedSnapshot) {
    LOG.with(|log| {
        let mut log = log.borrow_mut();
        let since = std::mem::replace(&mut *log, saved.clone());
        if let Some(since) = since
            && !since.state_reads.is_empty()
            && let Some(current) = log.as_mut()
            && !since.state_reads.is_subset(&current.state_reads)
        {
            Arc::make_mut(current)
                .state_reads
                .extend(since.state_reads.iter().cloned());
        }
    });
}

/// RAII guard for a scoped contract consultation probe (card
/// **GAPO-DECLINED-PROBE-CONSULTATIONS**, gateway rules 13f and 15x).
///
/// Captures a copy-on-write snapshot of the thread's active consultation log
/// on entry ([`Self::enter`]). Calling [`Self::commit`] keeps every
/// consultation noted inside the scope (merging them into the enclosing
/// log); dropping the guard without committing (or calling
/// [`Self::rollback`]) restores the pre-scope snapshot, discarding the
/// declined probe's lookups while preserving rule 14e `state_reads`.
/// Scopes nest cleanly: committing an inner scope keeps its lookups in the
/// enclosing scope, while rolling back an inner scope discards only the
/// inner scope's lookups.
#[must_use = "commit a ConsultationScope on admission or drop/rollback on decline"]
pub struct ConsultationScope {
    saved: Option<ConsultedSnapshot>,
}

impl ConsultationScope {
    /// Open a consultation scope, snapshotting the thread's current log.
    pub fn enter() -> Self {
        Self {
            saved: Some(snapshot()),
        }
    }

    /// Commit this scope: keep every consultation noted since [`Self::enter`]
    /// in the enclosing log.
    pub fn commit(mut self) {
        self.saved = None;
    }

    /// Explicitly roll back this scope: discard consultations noted since
    /// [`Self::enter`] (preserving rule 14e `state_reads`). Equivalent to
    /// dropping the guard without committing.
    pub fn rollback(self) {
        drop(self);
    }
}

impl Drop for ConsultationScope {
    fn drop(&mut self) {
        if let Some(saved) = self.saved.take() {
            restore(&saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{ResourceApiKind, ResourceContracts};

    #[test]
    fn consultation_scope_nests_commit_and_rollback() {
        let contracts = ResourceContracts::new([
            ("outer_kept", ResourceApiKind::Release),
            ("inner_kept", ResourceApiKind::Neutral),
            ("inner_dropped", ResourceApiKind::Neutral),
            ("outer_dropped", ResourceApiKind::Neutral),
        ]);
        // No-op when no log is open.
        {
            let scope = ConsultationScope::enter();
            assert!(contracts.contract("outer_dropped").is_some());
            scope.rollback();
        }
        assert!(!is_open());

        let enclosing = open();
        {
            let outer = ConsultationScope::enter();
            assert!(contracts.contract("outer_kept").is_some());
            {
                let inner_commit = ConsultationScope::enter();
                assert!(contracts.contract("inner_kept").is_some());
                inner_commit.commit();
            }
            {
                let _inner_drop = ConsultationScope::enter();
                assert!(contracts.contract("inner_dropped").is_some());
                assert!(contracts.contract("missed_inner").is_none());
                // Dropped without commit: rolls back inner only.
            }
            outer.commit();
        }
        {
            let outer_drop = ConsultationScope::enter();
            assert!(contracts.contract("outer_dropped").is_some());
            {
                let inner_commit = ConsultationScope::enter();
                assert!(contracts.contract("inner_dropped").is_some());
                inner_commit.commit();
            }
            outer_drop.rollback();
        }
        let logged = close(enclosing);
        assert_eq!(
            logged.found,
            BTreeSet::from(["outer_kept".to_owned(), "inner_kept".to_owned()])
        );
        assert!(logged.missed.is_empty());
    }

    #[test]
    fn a_lookup_is_noted_only_while_a_log_is_open_and_logs_nest() {
        let contracts = ResourceContracts::new([("free", ResourceApiKind::Release)]);
        assert!(contracts.contract("free").is_some());
        assert!(!is_open());
        let outer = open();
        assert!(outer.is_none());
        assert!(contracts.contract("free").is_some());
        let enclosing = open();
        assert!(contracts.contract("absent").is_none());
        let inner = close(enclosing);
        assert_eq!(inner.missed, BTreeSet::from(["absent".to_owned()]));
        assert!(inner.found.is_empty());
        absorb(&inner);
        let all = close(outer);
        assert_eq!(all.found, BTreeSet::from(["free".to_owned()]));
        assert_eq!(all.missed, BTreeSet::from(["absent".to_owned()]));
        assert!(!is_open());
        // Nothing is noted once every log is closed.
        assert!(contracts.contract("free").is_some());
        assert!(close(None).is_empty());
    }

    #[test]
    fn snapshot_and_restore_drop_declined_consultations() {
        let contracts = ResourceContracts::new([
            ("free", ResourceApiKind::Release),
            ("realloc", ResourceApiKind::Neutral),
        ]);
        let outer = open();
        assert!(contracts.contract("free").is_some());
        let saved = snapshot();
        assert!(contracts.contract("realloc").is_some());
        assert!(contracts.contract("missing").is_none());
        note_null_premise("null-deref:f:1:p");
        note_relied("cb");
        let read = StateRead {
            declaration: "op_new".to_owned(),
            member: Some("op.cb".to_owned()),
            decided: None,
        };
        note_state_read(&read);
        restore(&saved);
        let all = close(outer);
        assert_eq!(all.found, BTreeSet::from(["free".to_owned()]));
        assert!(all.missed.is_empty());
        assert!(all.null_premises.is_empty());
        assert!(all.relied.is_empty());
        // Card OP-STATE-FOLD-PER-ROW-READS: a state read outlives the probe.
        assert_eq!(all.state_reads, BTreeSet::from([read]));
    }
}
