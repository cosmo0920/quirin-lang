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

//! Card **RUST-SIDE-CONTRACT-MIGRATION** (user decision of 2026-11-29, "we
//! must migrate Rust side only contracts or mechanism to contracts side if
//! possible"; gateway rule 10q as amended): the condvar census's six C
//! library thread-synchronization roles are read from the
//! `resource_thread_sync` declarations, not from a Rust name table.
//!
//! Until this card the census's closed table (`FLUENT_BIT_SYNC`) named the
//! functions it reads as a join, a wait, a timed wait, a signal, a condvar
//! initialisation and a condvar destruction (`pthread_join`,
//! `pthread_cond_wait`, `pthread_cond_timedwait`, `pthread_cond_signal`,
//! `pthread_cond_init`, `pthread_cond_destroy`). The same facts were already
//! declared, reviewed and pinned in quirin-provider-libc's
//! `libc/pthread_sync.qv` (card W47-CONDVAR-JOIN-PUBLICATION), one
//! `requires resource_thread_sync(OBJECT[, MUTEX], OPERATION);` per function.
//! [`ThreadSyncRoles::from_declared`] binds each role to the one function
//! whose declaration names its operation; the census then reads exactly the
//! names it read before (the card's probe and parity runs show it).
//!
//! The binding is total or refused, never partial:
//!
//! - every condvar role needs **exactly one** declaring function: none
//!   ([`RoleRefusal::Undeclared`]) or two ([`RoleRefusal::Ambiguous`])
//!   refuses the whole binding;
//! - the `Join` role (card **STD-MODULES-C11-THRD-JOIN**) needs **one or
//!   more** declaring functions (so POSIX `pthread_join` and C11 `thrd_join`
//!   bind together): none refuses with [`RoleRefusal::Undeclared`];
//! - the census reads fixed argument positions (the condvar or the thread is
//!   the first argument, a wait's mutex the second), so any declaration whose
//!   clause binds other positions refuses it ([`RoleRefusal::Positions`]).
//!
//! A refused binding gives the census no tables: the caller reports the
//! refusal and reads nothing, so no call is ever read with a role it was not
//! declared to have. Moving a fact is not changing it: the six names and the
//! positions are those the Rust table held. `QCore.ThreadSyncRoleBinding`
//! models [`bind`] with [`BINDING_VECTORS`].

use std::collections::BTreeMap;

use qcore_contract::contract_loader::{DeclaredThreadSync, ThreadSyncOperation};

/// The six roles, in a fixed order, with the operation each is bound from,
/// whether a wait's mutex is read at the second argument, and whether more
/// than one spelling may declare the role (`Join` binds both POSIX
/// `pthread_join` and C11 `thrd_join`, card STD-MODULES-C11-THRD-JOIN).
pub const ROLE_OPERATIONS: [(ThreadSyncOperation, bool, bool); 6] = [
    (ThreadSyncOperation::Join, false, true),
    (ThreadSyncOperation::CondWait, true, false),
    (ThreadSyncOperation::CondTimedWait, true, false),
    (ThreadSyncOperation::CondSignal, false, false),
    (ThreadSyncOperation::CondInit, false, false),
    (ThreadSyncOperation::CondDestroy, false, false),
];

/// Why the roles cannot be bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleRefusal {
    /// No declaration names the operation.
    Undeclared(ThreadSyncOperation),
    /// Two or more functions declare the operation.
    Ambiguous(ThreadSyncOperation, Vec<String>),
    /// The declaration binds argument positions the census does not read.
    Positions(ThreadSyncOperation, String),
}

impl RoleRefusal {
    /// The refusal's stable key.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Undeclared(_) => "thread-sync-role-undeclared",
            Self::Ambiguous(..) => "thread-sync-role-ambiguous",
            Self::Positions(..) => "thread-sync-role-positions",
        }
    }
}

impl std::fmt::Display for RoleRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Undeclared(operation) => {
                write!(f, "{}: no declaration states `{operation:?}`", self.key())
            }
            Self::Ambiguous(operation, functions) => write!(
                f,
                "{}: `{operation:?}` is declared by {}",
                self.key(),
                functions.join(", ")
            ),
            Self::Positions(operation, function) => write!(
                f,
                "{}: `{function}` states `{operation:?}` at argument positions the census does \
                 not read",
                self.key()
            ),
        }
    }
}

/// The census's C library thread-synchronization roles, each bound from its
/// declaration. `joins` holds one or more bound join spellings (e.g.
/// `pthread_join` and C11 `thrd_join`), sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSyncRoles {
    pub joins: Vec<String>,
    pub wait: String,
    pub timed_wait: String,
    pub signal: String,
    pub cond_init: String,
    pub cond_destroy: String,
}

/// One declaration as [`bind`] reads it: `(function, operation, object
/// parameter, mutex parameter)`.
pub type DeclaredRole = (String, ThreadSyncOperation, usize, Option<usize>);

/// Bind every role from `declared`, total or refused (the module docs).
pub fn bind(declared: &[DeclaredRole]) -> Result<[Vec<String>; 6], RoleRefusal> {
    let mut bound: Vec<Vec<String>> = Vec::with_capacity(ROLE_OPERATIONS.len());
    for (operation, waits, multi) in ROLE_OPERATIONS {
        let matching = declared
            .iter()
            .filter(|(_, op, _, _)| *op == operation)
            .collect::<Vec<_>>();
        if matching.is_empty() {
            return Err(RoleRefusal::Undeclared(operation));
        }
        if !multi && matching.len() > 1 {
            let mut functions = matching
                .iter()
                .map(|(function, ..)| function.clone())
                .collect::<Vec<_>>();
            functions.sort();
            return Err(RoleRefusal::Ambiguous(operation, functions));
        }
        let expected_mutex = waits.then_some(1);
        for (function, _, parameter, mutex) in &matching {
            if *parameter != 0 || *mutex != expected_mutex {
                return Err(RoleRefusal::Positions(operation, function.clone()));
            }
        }
        let mut functions = matching
            .into_iter()
            .map(|(function, ..)| function.clone())
            .collect::<Vec<_>>();
        functions.sort();
        bound.push(functions);
    }
    Ok(bound.try_into().expect("one entry per role"))
}

impl ThreadSyncRoles {
    /// Whether `name` is one of the bound join spellings (`pthread_join`,
    /// `thrd_join`, ...).
    #[must_use]
    pub fn is_join(&self, name: &str) -> bool {
        self.joins.iter().any(|join| join == name)
    }

    /// The roles the thread-synchronization declarations `declared` (as
    /// `contract_loader::thread_sync_obligations` returns them) state.
    pub fn from_declared(
        declared: &BTreeMap<String, DeclaredThreadSync>,
    ) -> Result<Self, RoleRefusal> {
        let rows = declared
            .iter()
            .map(|(function, d)| (function.clone(), d.operation, d.parameter, d.mutex))
            .collect::<Vec<_>>();
        let [joins, wait, timed_wait, signal, cond_init, cond_destroy] = bind(&rows)?;
        Ok(Self {
            joins,
            wait: wait.into_iter().next().expect("single wait role"),
            timed_wait: timed_wait
                .into_iter()
                .next()
                .expect("single timed_wait role"),
            signal: signal.into_iter().next().expect("single signal role"),
            cond_init: cond_init.into_iter().next().expect("single cond_init role"),
            cond_destroy: cond_destroy
                .into_iter()
                .next()
                .expect("single cond_destroy role"),
        })
    }
}

/// One binding vector: `(case, declarations, expected)`.
pub type BindingVector = (
    &'static str,
    &'static [(&'static str, ThreadSyncOperation, usize, Option<usize>)],
    &'static str,
);

/// `(case, declarations, expected)`: `expected` is the bound join and wait
/// names, or the refusal key. Shared with `QCore.ThreadSyncRoleBinding`
/// (`bindingVectors`).
pub const BINDING_VECTORS: &[BindingVector] = &[
    (
        "the six declarations",
        &[
            ("j", ThreadSyncOperation::Join, 0, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "j w",
    ),
    (
        "a role missing",
        &[
            ("j", ThreadSyncOperation::Join, 0, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "thread-sync-role-undeclared",
    ),
    (
        "a role declared twice",
        &[
            ("j", ThreadSyncOperation::Join, 0, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("w2", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "thread-sync-role-ambiguous",
    ),
    (
        "a wait's mutex elsewhere",
        &[
            ("j", ThreadSyncOperation::Join, 0, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(2)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "thread-sync-role-positions",
    ),
    (
        "a join of the second argument",
        &[
            ("j", ThreadSyncOperation::Join, 1, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "thread-sync-role-positions",
    ),
    (
        "posix and c11 joins",
        &[
            ("j1", ThreadSyncOperation::Join, 0, None),
            ("j2", ThreadSyncOperation::Join, 0, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "j1,j2 w",
    ),
    (
        "second join at wrong position",
        &[
            ("j1", ThreadSyncOperation::Join, 0, None),
            ("j2", ThreadSyncOperation::Join, 1, None),
            ("w", ThreadSyncOperation::CondWait, 0, Some(1)),
            ("t", ThreadSyncOperation::CondTimedWait, 0, Some(1)),
            ("s", ThreadSyncOperation::CondSignal, 0, None),
            ("i", ThreadSyncOperation::CondInit, 0, None),
            ("d", ThreadSyncOperation::CondDestroy, 0, None),
        ],
        "thread-sync-role-positions",
    ),
];

#[cfg(test)]
#[path = "../../tests/unit/condvar_declared_roles.rs"]
mod tests;
