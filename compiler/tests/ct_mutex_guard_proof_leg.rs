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

//! CTP-3 — the named runners behind the `proof`-stage evidence for all eleven
//! `mutex_guard` CT cases (`CT26`–`CT34`, `CT46`, `CT48`), binding each case's
//! own `case.qr` fixture through the checked mutex event list
//! (`source.mutex.guard.v1`) to `QCore.CtMutexGuardProofs` (over
//! `QCore.Concurrency.MutexInvariant` and `QCore.MutexShareCross`, audited in
//! `proof/AuditCtMutexGuardProofs.lean`).
//!
//! Binding route (b): new binding pattern through the checked mutex event list,
//! analogous to CT07's ledger binding (`compiler/tests/ct07_proof_leg.rs`).
//! Each test:
//!
//! 1. parses, elaborates, and lowers the case's own `case.qr` fixture through
//!    the real `source.mutex.guard.v1` pipeline (`lower_source_mutex`) and runs
//!    `check_mutex_invariant_program`;
//! 2. transcribes the lowered `MutexInvariantProgram` total-or-reject into the
//!    Lean `QCore.CtMutexGuardProofs.MutexProgram` vocabulary;
//! 3. recomputes `mixProgram` with wrapping `u64` arithmetic and asserts it
//!    equals the Lean-decided digest pin (`ct<N>_events_digest`, cross-checked
//!    by `compiler/tests/proof_leg_digests.rs`);
//! 4. runs the clause-for-clause Rust transcription of `runProgram` (calling
//!    `step`, `stepRanked`, and `stepGrowProtection`) on the artifact and
//!    verifies the Accept or Reject outcome at the exact failing event;
//! 5. runs controls through the exact same pipeline and decision procedure to
//!    show the binding is non-vacuous in both directions.

use qcore_core::mutex_invariant::{
    AccessKind as CoreAccessKind, FULL_ACCESS, InvariantWitness, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, SyncWitness, check_mutex_invariant_program,
    recheck_mutex_invariant_certificate,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_mutex::{LoweredMutexModule, has_source_mutex, lower_source_mutex};

// Case fixtures (each named explicitly for `ct_corpus.rs` liveness check).
const CT26_SOURCE: &str = include_str!("fixtures/ct/CT26/case.qr");
const CT27_SOURCE: &str = include_str!("fixtures/ct/CT27/case.qr");
const CT28_SOURCE: &str = include_str!("fixtures/ct/CT28/case.qr");
const CT29_SOURCE: &str = include_str!("fixtures/ct/CT29/case.qr");
const CT30_SOURCE: &str = include_str!("fixtures/ct/CT30/case.qr");
const CT31_SOURCE: &str = include_str!("fixtures/ct/CT31/case.qr");
const CT32_SOURCE: &str = include_str!("fixtures/ct/CT32/case.qr");
const CT33_SOURCE: &str = include_str!("fixtures/ct/CT33/case.qr");
const CT34_SOURCE: &str = include_str!("fixtures/ct/CT34/case.qr");
const CT46_SOURCE: &str = include_str!("fixtures/ct/CT46/case.qr");
const CT48_SOURCE: &str = include_str!("fixtures/ct/CT48/case.qr");

// Control fixtures from the cases' own directories.
const CT27_CONTROL_DISJOINT: &str = include_str!("fixtures/ct/CT27/disjoint_payloads.qr");
const CT28_CONTROL_CHILD_UNLOCKS: &str = include_str!("fixtures/ct/CT28/child_unlocks.qr");
const CT28_CONTROL_OWN_ACQ: &str = include_str!("fixtures/ct/CT28/own_acquisition.qr");
const CT29_CONTROL_RESTORED: &str = include_str!("fixtures/ct/CT29/restored.qr");
const CT30_CONTROL_RELEASED: &str = include_str!("fixtures/ct/CT30/released.qr");
const CT31_CONTROL_PERFORMED: &str = include_str!("fixtures/ct/CT31/performed.qr");
const CT32_CONTROL_JOINED_OUTSIDE: &str = include_str!("fixtures/ct/CT32/joined_outside.qr");
const CT33_CONTROL_ASCENDING: &str = include_str!("fixtures/ct/CT33/ascending_nesting.qr");
const CT34_CONTROL_UNPROTECTED: &str = include_str!("fixtures/ct/CT34/growth_onto_unprotected.qr");
const CT34_CONTROL_OWN_FOOTPRINT: &str =
    include_str!("fixtures/ct/CT34/growth_over_own_footprint.qr");
const CT46_CONTROL_UNGUARDED: &str = include_str!("fixtures/ct/CT46/unguarded_reach.qr");
const CT48_CONTROL_REASSERTED: &str = include_str!("fixtures/ct/CT48/reasserted.qr");

// Lean-decided digest pins from `proof/QCore/CtMutexGuardProofs.lean`,
// cross-checked by `compiler/tests/proof_leg_digests.rs`.
const CT26_LEAN_EVENTS_DIGEST: u64 = 999107394932924613;
const CT27_LEAN_EVENTS_DIGEST: u64 = 2427145948759929792;
const CT28_LEAN_EVENTS_DIGEST: u64 = 3408338593977955664;
const CT29_LEAN_EVENTS_DIGEST: u64 = 14093852257028481752;
const CT30_LEAN_EVENTS_DIGEST: u64 = 6063228393365410407;
const CT31_LEAN_EVENTS_DIGEST: u64 = 6949562274363697198;
const CT32_LEAN_EVENTS_DIGEST: u64 = 4722591694399154071;
const CT33_LEAN_EVENTS_DIGEST: u64 = 7564927226733478397;
const CT34_LEAN_EVENTS_DIGEST: u64 = 10691955771763149692;
const CT46_LEAN_EVENTS_DIGEST: u64 = 1744169200633422751;
const CT48_LEAN_EVENTS_DIGEST: u64 = 11750004117811620213;

/* -------------------------------------------- the Lean vocabulary, clause
for clause: `QCore.Concurrency.MutexInvariant` and `QCore.CtMutexGuardProofs`. */

const MODEL_FULL_ACCESS: u64 = 1024;
const MIX_SEED: u64 = 1469598103934665603;
const MIX_MUL: u64 = 1000003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Footprint {
    resource: u64,
    start: u64,
    stop: u64,
}

impl Footprint {
    fn valid(self) -> bool {
        self.start < self.stop
    }

    fn overlaps(self, other: Self) -> bool {
        self.resource == other.resource && self.start < other.stop && other.start < self.stop
    }

    fn contains(self, other: Self) -> bool {
        self.resource == other.resource && self.start <= other.start && other.stop <= self.stop
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AccessKind {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Closed,
    Opened,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Custodian {
    Task(u64),
    Mutex(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holding {
    custodian: Custodian,
    footprint: Footprint,
    share: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MutexRecord {
    id: u64,
    protects: Vec<Footprint>,
    invariant: u64,
    invariants: Vec<u64>,
    creator: u64,
    holder: Option<u64>,
    waiters: Vec<u64>,
    released_by: Vec<u64>,
    observed: Vec<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GuardRecord {
    id: u64,
    mutex: u64,
    holder: u64,
    phase: Phase,
    borrows: Vec<u64>,
    /// Every live fact with the interval it is about.
    facts: Vec<(u64, Footprint)>,
    /// The intervals written or grown over since `open`.
    written: Vec<Footprint>,
}

impl GuardRecord {
    /// `closeEffect`: the facts about an overwritten interval end with the region.
    fn close(&mut self) {
        self.phase = Phase::Closed;
        let written = std::mem::take(&mut self.written);
        self.facts
            .retain(|(_, about)| !written.iter().any(|w| w.overlaps(*about)));
    }

    /// A write, or a growth: the facts about that interval end now.
    fn overwrite(&mut self, footprint: Footprint) {
        self.written.insert(0, footprint);
        self.facts.retain(|(_, about)| !footprint.overlaps(*about));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    active_tasks: Vec<u64>,
    terminal_tasks: Vec<u64>,
    parents: Vec<(u64, u64)>,
    joined_by: Vec<(u64, u64)>,
    mutexes: Vec<MutexRecord>,
    destroyed_mutexes: Vec<u64>,
    minted_mutexes: Vec<u64>,
    guards: Vec<GuardRecord>,
    minted_guards: Vec<u64>,
    holdings: Vec<Holding>,
    custody: Vec<(u64, u64)>,
    destroyed_resources: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Witness {
    SpawnEdge(u64),
    JoinEdge(u64),
    MutexHandoff(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ProgramEvent {
    Spawn {
        parent: u64,
        child: u64,
    },
    Join {
        parent: u64,
        child: u64,
    },
    CreateMutex {
        task: u64,
        mutex: u64,
        protects: Vec<Footprint>,
        invariant: u64,
    },
    DestroyMutex {
        task: u64,
        mutex: u64,
    },
    RegisterWaiter {
        task: u64,
        mutex: u64,
    },
    Lock {
        task: u64,
        mutex: u64,
        guard: u64,
    },
    Unlock {
        task: u64,
        guard: u64,
    },
    ErrorExit {
        task: u64,
        guard: u64,
    },
    OpenInvariant {
        task: u64,
        guard: u64,
    },
    CloseInvariant {
        task: u64,
        guard: u64,
        invariant: u64,
    },
    CloseUnwritten {
        task: u64,
        guard: u64,
    },
    Access {
        task: u64,
        footprint: Footprint,
        kind: AccessKind,
        guard: Option<u64>,
    },
    BorrowUnderGuard {
        task: u64,
        guard: u64,
        footprint: Footprint,
        borrow: u64,
    },
    EndBorrow {
        task: u64,
        borrow: u64,
    },
    AssertFact {
        task: u64,
        guard: u64,
        footprint: Footprint,
        fact: u64,
    },
    UseFact {
        task: u64,
        fact: u64,
    },
    TransferCustody {
        sender: u64,
        receiver: u64,
        resource: u64,
        via: Witness,
    },
    Destroy {
        task: u64,
        resource: u64,
    },
    ExtendProtection {
        task: u64,
        mutex: u64,
        footprint: Footprint,
    },
    UnsupportedConstruct {
        task: u64,
    },
    GrowProtection {
        task: u64,
        guard: u64,
        footprint: Footprint,
        invariant: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MutexProgram {
    initial_resources: Vec<Footprint>,
    lock_ranks: Vec<(u64, u64)>,
    events: Vec<ProgramEvent>,
}

fn erase_first<T: PartialEq>(list: &mut Vec<T>, item: &T) {
    if let Some(pos) = list.iter().position(|x| x == item) {
        list.remove(pos);
    }
}

impl State {
    fn initial(resources: &[Footprint]) -> Self {
        Self {
            active_tasks: vec![0],
            terminal_tasks: Vec::new(),
            parents: Vec::new(),
            joined_by: Vec::new(),
            mutexes: Vec::new(),
            destroyed_mutexes: Vec::new(),
            minted_mutexes: Vec::new(),
            guards: Vec::new(),
            minted_guards: Vec::new(),
            holdings: resources
                .iter()
                .copied()
                .map(|footprint| Holding {
                    custodian: Custodian::Task(0),
                    footprint,
                    share: MODEL_FULL_ACCESS,
                })
                .collect(),
            custody: resources.iter().map(|f| (f.resource, 0)).collect(),
            destroyed_resources: Vec::new(),
        }
    }

    fn act(&self, task: u64) -> bool {
        self.active_tasks.contains(&task) && !self.terminal_tasks.contains(&task)
    }

    fn mutex_of(&self, mutex: u64) -> Option<&MutexRecord> {
        self.mutexes.iter().find(|r| r.id == mutex)
    }

    fn guard_of(&self, guard: u64) -> Option<&GuardRecord> {
        self.guards.iter().find(|r| r.id == guard)
    }

    fn authority_total(&self) -> u64 {
        self.holdings.iter().map(|h| h.share).sum()
    }

    fn protector_of(&self, f: Footprint) -> Option<u64> {
        self.mutexes
            .iter()
            .find(|r| r.protects.iter().any(|declared| declared.overlaps(f)))
            .map(|r| r.id)
    }

    fn parked_over(&self, f: Footprint) -> bool {
        self.holdings.iter().any(|h| match h.custodian {
            Custodian::Task(_) => false,
            Custodian::Mutex(_) => h.footprint.overlaps(f),
        })
    }

    fn holds_full(&self, task: u64, f: Footprint) -> bool {
        self.holdings.iter().any(|h| {
            h.custodian == Custodian::Task(task) && h.footprint == f && h.share == MODEL_FULL_ACCESS
        })
    }

    fn task_share(&self, task: u64, f: Footprint) -> u64 {
        self.holdings
            .iter()
            .filter(|h| h.custodian == Custodian::Task(task) && h.footprint.contains(f))
            .map(|h| h.share)
            .sum()
    }

    fn derivable(&self, sender: u64, receiver: u64, resource: u64, via: Witness) -> bool {
        match via {
            Witness::SpawnEdge(child) => {
                child == receiver
                    && self.parents.contains(&(receiver, sender))
                    && !self.terminal_tasks.contains(&receiver)
            }
            Witness::JoinEdge(child) => {
                child == sender && self.joined_by.contains(&(sender, receiver))
            }
            Witness::MutexHandoff(m) => self.mutex_of(m).is_some_and(|r| {
                r.protects.iter().any(|f| f.resource == resource)
                    && r.observed.contains(&(receiver, sender))
            }),
        }
    }
}

fn rank_of(rs: &[(u64, u64)], mutex: u64) -> Option<u64> {
    rs.iter().find(|(m, _)| *m == mutex).map(|(_, r)| *r)
}

fn held_mutexes(s: &State, task: u64) -> Vec<u64> {
    s.guards
        .iter()
        .filter(|g| g.holder == task)
        .map(|g| g.mutex)
        .collect()
}

fn rank_admits(rs: &[(u64, u64)], s: &State, task: u64, mutex: u64) -> bool {
    let Some(r) = rank_of(rs, mutex) else {
        return false;
    };
    held_mutexes(s, task)
        .into_iter()
        .all(|held| rank_of(rs, held).is_some_and(|hr| hr < r))
}

fn step_base(s: &State, event: &ProgramEvent) -> Option<State> {
    match event {
        ProgramEvent::Spawn { parent, child } => {
            if s.act(*parent)
                && !s.active_tasks.contains(child)
                && !s.terminal_tasks.contains(child)
            {
                let mut next = s.clone();
                next.active_tasks.insert(0, *child);
                next.parents.insert(0, (*child, *parent));
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::Join { parent, child } => {
            if s.act(*parent)
                && s.act(*child)
                && s.parents.contains(&(*child, *parent))
                && s.guards
                    .iter()
                    .all(|g| g.holder != *parent && g.holder != *child)
            {
                let mut next = s.clone();
                next.terminal_tasks.insert(0, *child);
                erase_first(&mut next.active_tasks, child);
                next.joined_by.insert(0, (*child, *parent));
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::CreateMutex {
            task,
            mutex,
            protects,
            invariant,
        } => {
            if s.act(*task)
                && !s.minted_mutexes.contains(mutex)
                && !protects.is_empty()
                && protects.iter().all(|f| f.valid())
                && protects.iter().all(|f| !s.parked_over(*f))
                && protects.iter().all(|f| s.holds_full(*task, *f))
            {
                let mut next = s.clone();
                next.mutexes.insert(
                    0,
                    MutexRecord {
                        id: *mutex,
                        protects: protects.clone(),
                        invariant: *invariant,
                        invariants: vec![*invariant],
                        creator: *task,
                        holder: None,
                        waiters: Vec::new(),
                        released_by: Vec::new(),
                        observed: Vec::new(),
                    },
                );
                next.minted_mutexes.insert(0, *mutex);
                for h in &mut next.holdings {
                    if h.custodian == Custodian::Task(*task) && protects.contains(&h.footprint) {
                        h.custodian = Custodian::Mutex(*mutex);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::DestroyMutex { task, mutex } => {
            if s.act(*task)
                && !s.destroyed_mutexes.contains(mutex)
                && s.mutex_of(*mutex).is_some_and(|r| {
                    r.holder.is_none() && r.waiters.is_empty() && r.creator == *task
                })
                && s.guards.iter().all(|g| g.mutex != *mutex)
            {
                let mut next = s.clone();
                next.mutexes.retain(|r| r.id != *mutex);
                next.destroyed_mutexes.insert(0, *mutex);
                for h in &mut next.holdings {
                    if h.custodian == Custodian::Mutex(*mutex) {
                        h.custodian = Custodian::Task(*task);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::RegisterWaiter { task, mutex } => {
            if s.act(*task) && !s.destroyed_mutexes.contains(mutex) && s.mutex_of(*mutex).is_some()
            {
                let mut next = s.clone();
                for r in &mut next.mutexes {
                    if r.id == *mutex {
                        r.waiters.insert(0, *task);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::Lock { task, mutex, guard } => {
            if s.act(*task)
                && !s.destroyed_mutexes.contains(mutex)
                && s.mutex_of(*mutex).is_some_and(|r| r.holder.is_none())
                && !s.minted_guards.contains(guard)
            {
                let mut next = s.clone();
                for r in &mut next.mutexes {
                    if r.id == *mutex {
                        r.holder = Some(*guard);
                        r.waiters.retain(|waiter| waiter != task);
                        let mut obs: Vec<(u64, u64)> =
                            r.released_by.iter().map(|x| (*task, *x)).collect();
                        obs.extend_from_slice(&r.observed);
                        r.observed = obs;
                    }
                }
                next.minted_guards.insert(0, *guard);
                next.guards.insert(
                    0,
                    GuardRecord {
                        id: *guard,
                        mutex: *mutex,
                        holder: *task,
                        phase: Phase::Closed,
                        borrows: Vec::new(),
                        facts: Vec::new(),
                        written: Vec::new(),
                    },
                );
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::Unlock { task, guard } | ProgramEvent::ErrorExit { task, guard } => {
            if s.act(*task)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task && g.phase == Phase::Closed && g.borrows.is_empty()
                })
            {
                let mut next = s.clone();
                next.guards.retain(|g| g.id != *guard);
                for r in &mut next.mutexes {
                    if r.holder == Some(*guard) {
                        r.holder = None;
                        r.released_by.insert(0, *task);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::OpenInvariant { task, guard } => {
            if s.act(*task)
                && s.guard_of(*guard)
                    .is_some_and(|g| g.holder == *task && g.phase == Phase::Closed)
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard {
                        g.phase = Phase::Opened;
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::CloseInvariant {
            task,
            guard,
            invariant,
        } => {
            if s.act(*task)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task
                        && g.phase == Phase::Opened
                        && s.mutex_of(g.mutex)
                            .is_some_and(|m| m.invariant == *invariant)
                })
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard {
                        g.close();
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::CloseUnwritten { task, guard } => {
            if s.act(*task)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task && g.phase == Phase::Opened && g.written.is_empty()
                })
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard {
                        g.close();
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::Access {
            task,
            footprint,
            kind,
            guard: None,
        } => {
            let share_ok = match kind {
                AccessKind::Write => s.task_share(*task, *footprint) == MODEL_FULL_ACCESS,
                AccessKind::Read => s.task_share(*task, *footprint) > 0,
            };
            if s.act(*task)
                && !s.destroyed_resources.contains(&footprint.resource)
                && footprint.valid()
                && s.protector_of(*footprint).is_none()
                && share_ok
            {
                Some(s.clone())
            } else {
                None
            }
        }
        ProgramEvent::Access {
            task,
            footprint,
            kind,
            guard: Some(guard),
        } => {
            if s.act(*task)
                && !s.destroyed_resources.contains(&footprint.resource)
                && footprint.valid()
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task
                        && s.protector_of(*footprint) == Some(g.mutex)
                        && s.mutex_of(g.mutex)
                            .is_some_and(|m| m.protects.iter().any(|p| p.contains(*footprint)))
                        && (*kind == AccessKind::Read || g.phase == Phase::Opened)
                })
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard && *kind == AccessKind::Write {
                        g.overwrite(*footprint);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::BorrowUnderGuard {
            task,
            guard,
            footprint,
            borrow,
        } => {
            if s.act(*task)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task
                        && s.mutex_of(g.mutex)
                            .is_some_and(|m| m.protects.iter().any(|p| p.contains(*footprint)))
                })
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard {
                        g.borrows.insert(0, *borrow);
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::EndBorrow { task, borrow } => {
            if s.act(*task) {
                let mut next = s.clone();
                for g in &mut next.guards {
                    erase_first(&mut g.borrows, borrow);
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::AssertFact {
            task,
            guard,
            footprint,
            fact,
        } => {
            if s.act(*task)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task
                        && s.mutex_of(g.mutex)
                            .is_some_and(|m| m.protects.iter().any(|p| p.contains(*footprint)))
                })
            {
                let mut next = s.clone();
                for g in &mut next.guards {
                    if g.id == *guard {
                        g.facts.insert(0, (*fact, *footprint));
                    }
                }
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::UseFact { task, fact } => {
            if s.act(*task)
                && s.guards
                    .iter()
                    .any(|g| g.holder == *task && g.facts.iter().any(|(f, _)| f == fact))
            {
                Some(s.clone())
            } else {
                None
            }
        }
        ProgramEvent::TransferCustody {
            sender,
            receiver,
            resource,
            via,
        } => {
            if s.act(*receiver)
                && !s.destroyed_resources.contains(resource)
                && s.custody.contains(&(*resource, *sender))
                && s.derivable(*sender, *receiver, *resource, *via)
            {
                let mut next = s.clone();
                next.custody.retain(|(res, _)| res != resource);
                next.custody.insert(0, (*resource, *receiver));
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::Destroy { task, resource } => {
            let outstanding = s.holdings.iter().any(|h| {
                h.footprint.resource == *resource
                    && match h.custodian {
                        Custodian::Task(t) => t != *task && h.share > 0,
                        Custodian::Mutex(_) => true,
                    }
            });
            if s.act(*task)
                && !s.destroyed_resources.contains(resource)
                && s.custody.contains(&(*resource, *task))
                && !s
                    .mutexes
                    .iter()
                    .any(|m| m.protects.iter().any(|f| f.resource == *resource))
                && !outstanding
            {
                let mut next = s.clone();
                next.destroyed_resources.insert(0, *resource);
                next.custody.retain(|(res, _)| res != resource);
                Some(next)
            } else {
                None
            }
        }
        ProgramEvent::ExtendProtection { .. } | ProgramEvent::UnsupportedConstruct { .. } => None,
        ProgramEvent::GrowProtection {
            task,
            guard,
            footprint,
            invariant,
        } => {
            let can_grow = s.act(*task)
                && footprint.valid()
                && !s.destroyed_resources.contains(&footprint.resource)
                && s.guard_of(*guard).is_some_and(|g| {
                    g.holder == *task
                        && g.phase == Phase::Opened
                        && s.mutex_of(g.mutex).is_some_and(|m| {
                            m.creator == *task && !m.invariants.contains(invariant)
                        })
                })
                && s.protector_of(*footprint).is_none()
                && !s.parked_over(*footprint)
                && s.holds_full(*task, *footprint);
            if !can_grow {
                return None;
            }
            let mutex = s.guard_of(*guard)?.mutex;
            let mut next = s.clone();
            for r in &mut next.mutexes {
                if r.id == mutex {
                    r.protects.push(*footprint);
                    r.invariant = *invariant;
                    r.invariants.insert(0, *invariant);
                }
            }
            for g in &mut next.guards {
                if g.id == *guard {
                    g.overwrite(*footprint);
                }
            }
            for h in &mut next.holdings {
                if h.custodian == Custodian::Task(*task) && h.footprint == *footprint {
                    h.custodian = Custodian::Mutex(mutex);
                }
            }
            Some(next)
        }
    }
}

fn step_program(rs: &[(u64, u64)], s: &State, event: &ProgramEvent) -> Option<State> {
    if !rs.is_empty()
        && let ProgramEvent::Lock { task, mutex, .. } = event
        && !rank_admits(rs, s, *task, *mutex)
    {
        return None;
    }
    step_base(s, event)
}

fn run_program(rs: &[(u64, u64)], start: &State, events: &[ProgramEvent]) -> Option<State> {
    let mut state = start.clone();
    for event in events {
        state = step_program(rs, &state, event)?;
    }
    Some(state)
}

/* ------------------------------------------- Digest (matches `mixProgram`) */

fn mix_word(acc: u64, word: u64) -> u64 {
    acc.wrapping_mul(MIX_MUL).wrapping_add(word).wrapping_add(1)
}

fn mix_words(acc: u64, words: &[u64]) -> u64 {
    words.iter().copied().fold(acc, mix_word)
}

fn encode_footprint(f: Footprint) -> [u64; 3] {
    [f.resource, f.start, f.stop]
}

fn encode_event(event: &ProgramEvent) -> Vec<u64> {
    match event {
        ProgramEvent::Spawn { parent, child } => vec![1, *parent, *child],
        ProgramEvent::Join { parent, child } => vec![2, *parent, *child],
        ProgramEvent::CreateMutex {
            task,
            mutex,
            protects,
            invariant,
        } => {
            let mut v = vec![3, *task, *mutex, *invariant, protects.len() as u64];
            for f in protects {
                v.extend(encode_footprint(*f));
            }
            v
        }
        ProgramEvent::DestroyMutex { task, mutex } => vec![4, *task, *mutex],
        ProgramEvent::RegisterWaiter { task, mutex } => vec![5, *task, *mutex],
        ProgramEvent::Lock { task, mutex, guard } => vec![6, *task, *mutex, *guard],
        ProgramEvent::Unlock { task, guard } => vec![7, *task, *guard],
        ProgramEvent::ErrorExit { task, guard } => vec![8, *task, *guard],
        ProgramEvent::OpenInvariant { task, guard } => vec![9, *task, *guard],
        ProgramEvent::CloseInvariant {
            task,
            guard,
            invariant,
        } => vec![10, *task, *guard, *invariant],
        ProgramEvent::CloseUnwritten { task, guard } => vec![11, *task, *guard],
        ProgramEvent::Access {
            task,
            footprint,
            kind,
            guard,
        } => vec![
            12,
            *task,
            footprint.resource,
            footprint.start,
            footprint.stop,
            match kind {
                AccessKind::Read => 0,
                AccessKind::Write => 1,
            },
            match guard {
                None => 0,
                Some(g) => *g + 1,
            },
        ],
        ProgramEvent::BorrowUnderGuard {
            task,
            guard,
            footprint,
            borrow,
        } => vec![
            13,
            *task,
            *guard,
            footprint.resource,
            footprint.start,
            footprint.stop,
            *borrow,
        ],
        ProgramEvent::EndBorrow { task, borrow } => vec![14, *task, *borrow],
        ProgramEvent::AssertFact {
            task,
            guard,
            footprint,
            fact,
        } => vec![
            15,
            *task,
            *guard,
            footprint.resource,
            footprint.start,
            footprint.stop,
            *fact,
        ],
        ProgramEvent::UseFact { task, fact } => vec![16, *task, *fact],
        ProgramEvent::TransferCustody {
            sender,
            receiver,
            resource,
            via,
        } => {
            let mut v = vec![17, *sender, *receiver, *resource];
            match via {
                Witness::SpawnEdge(c) => v.extend([0, *c]),
                Witness::JoinEdge(c) => v.extend([1, *c]),
                Witness::MutexHandoff(m) => v.extend([2, *m]),
            }
            v
        }
        ProgramEvent::Destroy { task, resource } => vec![18, *task, *resource],
        ProgramEvent::ExtendProtection {
            task,
            mutex,
            footprint,
        } => vec![
            19,
            *task,
            *mutex,
            footprint.resource,
            footprint.start,
            footprint.stop,
        ],
        ProgramEvent::UnsupportedConstruct { task } => vec![20, *task],
        ProgramEvent::GrowProtection {
            task,
            guard,
            footprint,
            invariant,
        } => vec![
            21,
            *task,
            *guard,
            footprint.resource,
            footprint.start,
            footprint.stop,
            *invariant,
        ],
    }
}

fn mix_program(program: &MutexProgram) -> u64 {
    let mut acc = mix_words(MIX_SEED, &[100, program.initial_resources.len() as u64]);
    for f in &program.initial_resources {
        acc = mix_words(acc, &encode_footprint(*f));
    }
    acc = mix_words(acc, &[200, program.lock_ranks.len() as u64]);
    for (m, r) in &program.lock_ranks {
        acc = mix_words(acc, &[*m, *r]);
    }
    acc = mix_words(acc, &[300, program.events.len() as u64]);
    for event in &program.events {
        acc = mix_words(acc, &encode_event(event));
    }
    acc
}

/* ------------------------------------------- Real pipeline & transcription */

fn lower_fixture(source: &str) -> LoweredMutexModule {
    let parsed = parse_source_program(source).expect("fixture must parse");
    assert!(
        has_source_mutex(&parsed),
        "fixture must select source.mutex.guard.v1"
    );
    let typed = elaborate_source(&parsed).expect("fixture must elaborate");
    lower_source_mutex(&parsed, &typed, "main").expect("fixture must lower")
}

/// Total-or-reject transcription from the compiler's `MutexInvariantProgram`
/// into the Lean model's `MutexProgram`. Any unmodeled event, non-root initial
/// share, or custody mismatch returns `Err` (fail-closed).
fn transcribe(program: &MutexInvariantProgram) -> Result<MutexProgram, String> {
    let mut initial_resources = Vec::with_capacity(program.initial_shares.len());
    for grant in &program.initial_shares {
        if grant.task != 0 || grant.share != FULL_ACCESS {
            return Err(format!("non-standard initial share: {grant:?}"));
        }
        let fp = Footprint {
            resource: u64::from(grant.footprint.resource),
            start: u64::from(grant.footprint.start),
            stop: u64::from(grant.footprint.end),
        };
        if program.initial_custody.get(&grant.footprint.resource) != Some(&0) {
            return Err(format!("missing root custody for resource {}", fp.resource));
        }
        initial_resources.push(fp);
    }
    if program.initial_custody.len() != initial_resources.len() {
        return Err("initial_custody / initial_shares cardinality mismatch".to_owned());
    }
    let lock_ranks: Vec<(u64, u64)> = program
        .lock_ranks
        .iter()
        .map(|(m, r)| (u64::from(*m), u64::from(*r)))
        .collect();

    let mut events = Vec::with_capacity(program.events.len());
    for event in &program.events {
        let converted = match event {
            MutexInvariantEvent::Spawn { parent, child } => ProgramEvent::Spawn {
                parent: u64::from(*parent),
                child: u64::from(*child),
            },
            MutexInvariantEvent::Join { parent, child } => ProgramEvent::Join {
                parent: u64::from(*parent),
                child: u64::from(*child),
            },
            MutexInvariantEvent::GuardLocalJoin { .. } => {
                return Err("GuardLocalJoin is outside this binding".to_owned());
            }
            MutexInvariantEvent::TryLockBusy { .. } => {
                return Err("TryLockBusy is outside this binding".to_owned());
            }
            MutexInvariantEvent::CondvarWait { .. } => {
                return Err("CondvarWait is outside this binding".to_owned());
            }
            MutexInvariantEvent::CreateMutex {
                task,
                mutex,
                protects,
                invariant,
            } => ProgramEvent::CreateMutex {
                task: u64::from(*task),
                mutex: u64::from(*mutex),
                protects: protects
                    .iter()
                    .map(|f| Footprint {
                        resource: u64::from(f.resource),
                        start: u64::from(f.start),
                        stop: u64::from(f.end),
                    })
                    .collect(),
                invariant: u64::from(*invariant),
            },
            MutexInvariantEvent::DestroyMutex { task, mutex } => ProgramEvent::DestroyMutex {
                task: u64::from(*task),
                mutex: u64::from(*mutex),
            },
            MutexInvariantEvent::RegisterWaiter { task, mutex } => ProgramEvent::RegisterWaiter {
                task: u64::from(*task),
                mutex: u64::from(*mutex),
            },
            MutexInvariantEvent::Lock { task, mutex, guard } => ProgramEvent::Lock {
                task: u64::from(*task),
                mutex: u64::from(*mutex),
                guard: u64::from(*guard),
            },
            MutexInvariantEvent::Unlock { task, guard } => ProgramEvent::Unlock {
                task: u64::from(*task),
                guard: u64::from(*guard),
            },
            MutexInvariantEvent::ErrorExit { task, guard, .. } => ProgramEvent::ErrorExit {
                task: u64::from(*task),
                guard: u64::from(*guard),
            },
            MutexInvariantEvent::OpenInvariant { task, guard } => ProgramEvent::OpenInvariant {
                task: u64::from(*task),
                guard: u64::from(*guard),
            },
            MutexInvariantEvent::CloseInvariant {
                task,
                guard,
                witness: InvariantWitness::Declared { invariant },
            } => ProgramEvent::CloseInvariant {
                task: u64::from(*task),
                guard: u64::from(*guard),
                invariant: u64::from(*invariant),
            },
            MutexInvariantEvent::CloseInvariant {
                task,
                guard,
                witness: InvariantWitness::NoWriteOccurred,
            } => ProgramEvent::CloseUnwritten {
                task: u64::from(*task),
                guard: u64::from(*guard),
            },
            MutexInvariantEvent::Access {
                task,
                footprint,
                kind,
                guard,
            } => {
                let kind = match kind {
                    CoreAccessKind::Read => AccessKind::Read,
                    CoreAccessKind::Write => AccessKind::Write,
                    CoreAccessKind::AtomicRead | CoreAccessKind::AtomicWrite => {
                        return Err(format!("atomic access {kind:?} is outside MutexInvariant"));
                    }
                };
                ProgramEvent::Access {
                    task: u64::from(*task),
                    footprint: Footprint {
                        resource: u64::from(footprint.resource),
                        start: u64::from(footprint.start),
                        stop: u64::from(footprint.end),
                    },
                    kind,
                    guard: guard.map(u64::from),
                }
            }
            MutexInvariantEvent::BorrowUnderGuard {
                task,
                guard,
                footprint,
                borrow,
            } => ProgramEvent::BorrowUnderGuard {
                task: u64::from(*task),
                guard: u64::from(*guard),
                footprint: Footprint {
                    resource: u64::from(footprint.resource),
                    start: u64::from(footprint.start),
                    stop: u64::from(footprint.end),
                },
                borrow: u64::from(*borrow),
            },
            MutexInvariantEvent::EndBorrow { task, borrow } => ProgramEvent::EndBorrow {
                task: u64::from(*task),
                borrow: u64::from(*borrow),
            },
            MutexInvariantEvent::AssertFact {
                task,
                guard,
                footprint,
                fact,
            } => ProgramEvent::AssertFact {
                task: u64::from(*task),
                guard: u64::from(*guard),
                footprint: Footprint {
                    resource: u64::from(footprint.resource),
                    start: u64::from(footprint.start),
                    stop: u64::from(footprint.end),
                },
                fact: u64::from(*fact),
            },
            MutexInvariantEvent::UseFact { task, fact } => ProgramEvent::UseFact {
                task: u64::from(*task),
                fact: u64::from(*fact),
            },
            MutexInvariantEvent::TransferCustody {
                from,
                to,
                resource,
                via,
            } => ProgramEvent::TransferCustody {
                sender: u64::from(*from),
                receiver: u64::from(*to),
                resource: u64::from(*resource),
                via: match via {
                    SyncWitness::SpawnEdge { child } => Witness::SpawnEdge(u64::from(*child)),
                    SyncWitness::JoinEdge { child } => Witness::JoinEdge(u64::from(*child)),
                    SyncWitness::MutexHandoff { mutex } => Witness::MutexHandoff(u64::from(*mutex)),
                },
            },
            MutexInvariantEvent::Destroy { task, resource } => ProgramEvent::Destroy {
                task: u64::from(*task),
                resource: u64::from(*resource),
            },
            MutexInvariantEvent::ExtendProtection {
                task,
                mutex,
                footprint,
            } => ProgramEvent::ExtendProtection {
                task: u64::from(*task),
                mutex: u64::from(*mutex),
                footprint: Footprint {
                    resource: u64::from(footprint.resource),
                    start: u64::from(footprint.start),
                    stop: u64::from(footprint.end),
                },
            },
            MutexInvariantEvent::UnsupportedConstruct { task, .. } => {
                ProgramEvent::UnsupportedConstruct {
                    task: u64::from(*task),
                }
            }
            MutexInvariantEvent::GrowProtection {
                task,
                guard,
                footprint,
                invariant,
            } => ProgramEvent::GrowProtection {
                task: u64::from(*task),
                guard: u64::from(*guard),
                footprint: Footprint {
                    resource: u64::from(footprint.resource),
                    start: u64::from(footprint.start),
                    stop: u64::from(footprint.end),
                },
                invariant: u64::from(*invariant),
            },
        };
        events.push(converted);
    }

    Ok(MutexProgram {
        initial_resources,
        lock_ranks,
        events,
    })
}

fn assert_reject_leg(
    case_id: &str,
    case_source: &str,
    expected_digest: u64,
    failing_event_index: usize,
    check_primary_diag: impl FnOnce(&[MutexInvariantDiagnostic]),
    admitted_control_source: &str,
) {
    let lowered = lower_fixture(case_source);
    let diagnostics = check_mutex_invariant_program(&lowered.program)
        .expect_err("reject case must be refused by CheckedMutexInvariantV1");
    check_primary_diag(&diagnostics);

    let program = transcribe(&lowered.program).expect("case must transcribe cleanly");
    let digest = mix_program(&program);
    assert_eq!(
        digest, expected_digest,
        "{case_id}: lowered program digest must equal the Lean-proved pin"
    );

    let start = State::initial(&program.initial_resources);
    let mid = run_program(
        &program.lock_ranks,
        &start,
        &program.events[..failing_event_index],
    )
    .expect("prefix before the offending event must be admitted in the Lean model");
    assert!(
        step_program(
            &program.lock_ranks,
            &mid,
            &program.events[failing_event_index]
        )
        .is_none(),
        "{case_id}: offending event at index {failing_event_index} must be refused in the Lean model"
    );
    assert!(
        run_program(&program.lock_ranks, &start, &program.events).is_none(),
        "{case_id}: whole program must be refused in the Lean model"
    );

    // Control: nearby admitted fixture must pass BOTH Rust checker and Lean model.
    let control_lowered = lower_fixture(admitted_control_source);
    let cert = check_mutex_invariant_program(&control_lowered.program)
        .expect("admitted control must pass CheckedMutexInvariantV1");
    recheck_mutex_invariant_certificate(&control_lowered.program, &cert)
        .expect("admitted control certificate must recheck");
    let control_program =
        transcribe(&control_lowered.program).expect("admitted control must transcribe");
    assert_ne!(
        mix_program(&control_program),
        expected_digest,
        "{case_id}: control must have a distinct digest"
    );
    let control_start = State::initial(&control_program.initial_resources);
    let control_final = run_program(
        &control_program.lock_ranks,
        &control_start,
        &control_program.events,
    )
    .expect("admitted control must run to Some in the Lean model");
    assert_eq!(
        control_final.authority_total(),
        control_start.authority_total(),
        "{case_id}: admitted control must conserve authority"
    );
    assert!(control_final.guards.is_empty());
    assert!(control_final.mutexes.is_empty());
}

/* ------------------------------------------- The 11 case-bound proof legs */

#[test]
fn ct26_artifact_is_the_lean_proved_same_mutex_sections_shape() {
    let lowered = lower_fixture(CT26_SOURCE);
    let cert = check_mutex_invariant_program(&lowered.program).expect("CT26 must be accepted");
    recheck_mutex_invariant_certificate(&lowered.program, &cert)
        .expect("CT26 certificate must recheck");

    let program = transcribe(&lowered.program).expect("CT26 must transcribe");
    assert_eq!(mix_program(&program), CT26_LEAN_EVENTS_DIGEST);

    let start = State::initial(&program.initial_resources);
    let final_state = run_program(&program.lock_ranks, &start, &program.events)
        .expect("CT26 must run to Some in the Lean model");
    assert_eq!(final_state.authority_total(), start.authority_total());
    assert!(final_state.guards.is_empty());
    assert!(final_state.mutexes.is_empty());
    assert_eq!(final_state.destroyed_resources, vec![1]);

    // Control: an unguarded read of the protected payload refuses in BOTH Rust and Lean.
    let unguarded_control = "#import std.concurrency;\n\
        fn main() -> unit {\n\
            thread scope s {\n\
                let buf = protected 4;\n\
                let m = mutex guards buf;\n\
                read buf;\n\
            }\n\
        }";
    let ctrl = lower_fixture(unguarded_control);
    assert!(check_mutex_invariant_program(&ctrl.program).is_err());
    let ctrl_prog = transcribe(&ctrl.program).expect("control must transcribe");
    assert_ne!(mix_program(&ctrl_prog), CT26_LEAN_EVENTS_DIGEST);
    assert!(
        run_program(
            &ctrl_prog.lock_ranks,
            &State::initial(&ctrl_prog.initial_resources),
            &ctrl_prog.events
        )
        .is_none()
    );
}

#[test]
fn ct27_artifact_is_the_lean_proved_duplicate_protector_refusal() {
    assert_reject_leg(
        "CT27",
        CT27_SOURCE,
        CT27_LEAN_EVENTS_DIGEST,
        1,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::FootprintAlreadyProtected { event: 1, mutex: 2 })
            ));
        },
        CT27_CONTROL_DISJOINT,
    );
}

#[test]
fn ct28_artifact_is_the_lean_proved_guard_affinity_refusal() {
    assert_reject_leg(
        "CT28",
        CT28_SOURCE,
        CT28_LEAN_EVENTS_DIGEST,
        3,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::WrongGuardAffinity {
                    event: 3,
                    guard: 1,
                    task: 1
                })
            ));
        },
        CT28_CONTROL_OWN_ACQ,
    );

    // Second negative control (`child_unlocks.qr`): child closing creator's guard also refuses.
    let unlock_ctrl = lower_fixture(CT28_CONTROL_CHILD_UNLOCKS);
    let diags = check_mutex_invariant_program(&unlock_ctrl.program)
        .expect_err("child_unlocks control must be refused");
    assert!(matches!(
        diags.first(),
        Some(MutexInvariantDiagnostic::WrongGuardAffinity {
            event: 3,
            guard: 1,
            task: 1
        })
    ));
    let ctrl_prog = transcribe(&unlock_ctrl.program).expect("control must transcribe");
    assert_ne!(mix_program(&ctrl_prog), CT28_LEAN_EVENTS_DIGEST);
    assert!(
        run_program(
            &ctrl_prog.lock_ranks,
            &State::initial(&ctrl_prog.initial_resources),
            &ctrl_prog.events
        )
        .is_none()
    );
}

#[test]
fn ct29_artifact_is_the_lean_proved_open_invariant_error_exit_refusal() {
    assert_reject_leg(
        "CT29",
        CT29_SOURCE,
        CT29_LEAN_EVENTS_DIGEST,
        4,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::InvariantOpenAtErrorExit { event: 4, guard: 1 })
            ));
        },
        CT29_CONTROL_RESTORED,
    );
}

#[test]
fn ct30_artifact_is_the_lean_proved_guard_borrow_escape_refusal() {
    assert_reject_leg(
        "CT30",
        CT30_SOURCE,
        CT30_LEAN_EVENTS_DIGEST,
        3,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::GuardBorrowEscape {
                    event: 3,
                    guard: 1,
                    borrow: 1
                })
            ));
        },
        CT30_CONTROL_RELEASED,
    );
}

#[test]
fn ct31_artifact_is_the_lean_proved_waiter_destruction_refusal() {
    assert_reject_leg(
        "CT31",
        CT31_SOURCE,
        CT31_LEAN_EVENTS_DIGEST,
        4,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::NonquiescentMutexDestruction { event: 4, mutex: 1 })
            ));
        },
        CT31_CONTROL_PERFORMED,
    );
}

#[test]
fn ct32_artifact_is_the_lean_proved_join_while_guard_held_refusal() {
    assert_reject_leg(
        "CT32",
        CT32_SOURCE,
        CT32_LEAN_EVENTS_DIGEST,
        4,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::JoinWhileGuardHeld { event: 4, task: 0 })
            ));
        },
        CT32_CONTROL_JOINED_OUTSIDE,
    );
}

#[test]
fn ct33_artifact_is_the_lean_proved_lock_rank_cycle_refusal() {
    assert_reject_leg(
        "CT33",
        CT33_SOURCE,
        CT33_LEAN_EVENTS_DIGEST,
        7,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::LockRankViolation {
                    event: 7,
                    mutex: 1,
                    rank: 1,
                    held_guard: 3,
                    held_mutex: 2,
                    held_rank: 2
                })
            ));
        },
        CT33_CONTROL_ASCENDING,
    );
}

#[test]
fn ct34_artifact_is_the_lean_proved_protected_growth_refusal() {
    assert_reject_leg(
        "CT34",
        CT34_SOURCE,
        CT34_LEAN_EVENTS_DIGEST,
        4,
        |diags| {
            assert!(diags.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::FootprintAlreadyProtected { event: 4, mutex: 1 }
            )));
        },
        CT34_CONTROL_UNPROTECTED,
    );

    // Second negative control (`growth_over_own_footprint.qr`): W4 also refuses growing onto own footprint.
    let own_ctrl = lower_fixture(CT34_CONTROL_OWN_FOOTPRINT);
    let diags = check_mutex_invariant_program(&own_ctrl.program)
        .expect_err("growth_over_own_footprint control must be refused");
    assert!(diags.iter().any(|d| matches!(
        d,
        MutexInvariantDiagnostic::FootprintAlreadyProtected { event: 4, mutex: 1 }
    )));
    let ctrl_prog = transcribe(&own_ctrl.program).expect("control must transcribe");
    assert_ne!(mix_program(&ctrl_prog), CT34_LEAN_EVENTS_DIGEST);
    assert!(
        run_program(
            &ctrl_prog.lock_ranks,
            &State::initial(&ctrl_prog.initial_resources),
            &ctrl_prog.events
        )
        .is_none()
    );
}

#[test]
fn ct46_artifact_is_the_lean_proved_mutex_crossing_shape() {
    let lowered = lower_fixture(CT46_SOURCE);
    let cert = check_mutex_invariant_program(&lowered.program).expect("CT46 must be accepted");
    recheck_mutex_invariant_certificate(&lowered.program, &cert)
        .expect("CT46 certificate must recheck");

    let program = transcribe(&lowered.program).expect("CT46 must transcribe");
    assert_eq!(mix_program(&program), CT46_LEAN_EVENTS_DIGEST);

    let start = State::initial(&program.initial_resources);
    let final_state = run_program(&program.lock_ranks, &start, &program.events)
        .expect("CT46 must run to Some in the Lean model");
    assert_eq!(final_state.authority_total(), start.authority_total());
    assert!(final_state.guards.is_empty());
    assert!(final_state.mutexes.is_empty());
    assert_eq!(final_state.destroyed_resources, vec![1]);

    // Verify both accesses (child write at 4, creator read at 9) hold a live guard over mutex 1.
    let mut state = start;
    let mut guarded_reaches = Vec::new();
    for event in &program.events {
        if let ProgramEvent::Access {
            task,
            footprint,
            guard,
            ..
        } = event
        {
            let guard_id = guard.expect("every CT46 reach must name a guard");
            let record = state.guard_of(guard_id).expect("guard must be live");
            assert_eq!(record.holder, *task);
            assert_eq!(state.protector_of(*footprint), Some(record.mutex));
            guarded_reaches.push((*task, record.mutex));
        }
        state = step_program(&program.lock_ranks, &state, event).expect("step must succeed");
    }
    assert_eq!(guarded_reaches, vec![(1, 1), (0, 1)]);

    // Control (`unguarded_reach.qr`): child unguarded reach refuses in BOTH Rust and Lean.
    let unguarded = lower_fixture(CT46_CONTROL_UNGUARDED);
    let diags = check_mutex_invariant_program(&unguarded.program)
        .expect_err("unguarded_reach control must be refused");
    assert!(matches!(
        diags.first(),
        Some(MutexInvariantDiagnostic::UnguardedProtectedAccess { .. })
    ));
    let ctrl_prog = transcribe(&unguarded.program).expect("control must transcribe");
    assert_ne!(mix_program(&ctrl_prog), CT46_LEAN_EVENTS_DIGEST);
    assert!(
        run_program(
            &ctrl_prog.lock_ranks,
            &State::initial(&ctrl_prog.initial_resources),
            &ctrl_prog.events
        )
        .is_none()
    );
}

#[test]
fn ct48_artifact_is_the_lean_proved_stale_fact_refusal() {
    assert_reject_leg(
        "CT48",
        CT48_SOURCE,
        CT48_LEAN_EVENTS_DIGEST,
        5,
        |diags| {
            assert!(matches!(
                diags.first(),
                Some(MutexInvariantDiagnostic::StaleProtectedFact { event: 5, fact: 2 })
            ));
        },
        CT48_CONTROL_REASSERTED,
    );
}
