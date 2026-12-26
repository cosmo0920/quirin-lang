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

//! The task route's `own<Buffer>` shared under a checked mutex, with **both
//! ledgers checking one trace** (card CONF-10, the first slice of
//! `MUTEX-SHARE-CROSS-TASK-BUFFER`).
//!
//! Card `MUTEX-SHARE-CROSS` (wave 32) let a `protected N` payload cross into a
//! child task under a verified generation, but only on the mutex route, whose
//! model has no owned Buffer, no reservation, no completion and no creator
//! join. The task route's [`ScopedTaskLedger`] has all of those and no mutex.
//! The two composed by mutual exclusion: a module was on one route or the
//! other. This module is the composition, at the model level: one composed
//! trace whose every event is handed to **both** unedited checkers.
//!
//! * The [`ScopedTaskLedger`] decides custody: the Buffer's allocation and
//!   release, the scope, the reservation and commit of every creation, the
//!   child's completion and the creator's join. It is called through its
//!   public API exactly as the task route calls it, and it is not edited.
//! * [`check_mutex_invariant_program`] decides the protocol: the generation's
//!   creation over the Buffer's payload, every critical section, every reach
//!   of the payload by any task, and the quiescence of every destruction. The
//!   projected program is built from the same events, in the same order, and
//!   the checker is not edited either.
//!
//! What neither checker can see is decided here, by four composition rules,
//! each refusing only, each a pure function bound to `QCore.TaskMutexShare` by
//! the `task_mutex_share.vectors.json` decision vectors:
//!
//! 1. **The share gate** ([`share_gate`]). A creation that declares a share of
//!    Buffer `b` under generation `m` is admitted only when `m` is a live
//!    generation of this trace (*absent* otherwise), `m` protects `b` itself
//!    (*mismatched* otherwise), and the creator holds `b`'s custody in the
//!    ledger (otherwise there is nothing of the creator's to share). The
//!    ledger cannot see a generation; the mutex checker cannot see a
//!    declaration.
//! 2. **The reach gate** ([`reach_gate`]). A task reaches a Buffer as its
//!    ledger custodian, or through a share its own creation declared, or not
//!    at all. The custodian's reach is a ledger act *and* a mutex access; a
//!    sharer's reach is a mutex access only — the ledger grants the sharer
//!    nothing, which is the point: a mutex share parks no custody and no read
//!    or write authority with the child.
//! 3. **The release gate** ([`release_gate`]). While any share of `b` is
//!    outstanding — from the creation until the creator's successful join of
//!    that child — `b` may not be dropped and its generation may not be
//!    destroyed. This pins custody with the lender for the share's whole
//!    lifetime, on the read loan's and the write lease's footing
//!    (spawn..join), independently of which interleaving the trace records.
//! 4. **Activity and completion.** Every event's acting task must be active in
//!    the ledger (a mutex-only event by a completed or joined task is
//!    refused), and a trace ends with every child joined, every Buffer
//!    dropped, every generation destroyed and every scope exited.
//!
//! A trace is admitted exactly when the ledger admits every ledger act, the
//! four rules admit every event, and the mutex checker certifies the whole
//! projection. Any refusal refuses the trace; there is no partial admission.
//!
//! # What this slice does not do
//!
//! It is the **model-level** composition. When card CONF-10 landed, no source
//! text on the task route spelled a mutex, a guard or a `share … under …`
//! capture. Card CONF-12 supplies that source half in
//! `qcore_frontend::source_task_mutex`: every CFG path of a task-route entry
//! (the success path and each allocation and spawn failure edge, under two
//! child placements) lowers to a trace of this alphabet checked by
//! [`check_task_mutex_share`], the judgment admits
//! `(OwnedBuffer, ShareUnderMutex)` through `TransferClass`'s `mediated_under`
//! direction, and [`crate::transfer::MUTEX_SHARING_GAP`] reads
//! `requestable: true`. Its code is unchanged by that card. Card
//! `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE` adds the certificate recheck
//! ([`recheck_task_mutex_share_certificate`]) and renders the admitted traces
//! in [`crate::task_mutex_c_emit`]. No statement is made about contention,
//! data races or the C memory model. The Buffer's payload is one whole-payload
//! atom ([`payload`]): the task route's Buffer has no extent and its reads and
//! writes are whole-payload, so no finer footprint is representable.
use std::collections::{BTreeMap, BTreeSet};

use crate::mutex_invariant::{
    AccessFootprint, AccessKind, CertificateRecheckError, FULL_ACCESS, GuardId, InvariantId,
    InvariantWitness, MutexId, MutexInvariantCertificate, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, ShareGrant, check_mutex_invariant_program,
    recheck_mutex_invariant_certificate,
};
use crate::scoped_tasks::{
    Custodian, ROOT_TASK, ResourceState, ScopedTaskLedger, TaskLedgerError, TaskOutcome, TaskState,
};

/// A task of the composed trace. The mutex model's task identity; the ledger's
/// is its widening, so the two name the same task.
pub type ComposedTask = u32;
/// A Buffer of the composed trace: the ledger's resource and the mutex model's
/// shared resource are the same identity.
pub type BufferId = u32;
/// A `thread scope` of the composed trace.
pub type ComposedScope = u32;

/// The extent of the one footprint a task-route Buffer has: its whole payload,
/// as a single atom. The task route's Buffer has no declared extent and every
/// read and write it performs is whole-payload.
pub const PAYLOAD_EXTENT: u32 = 1;

/// The whole-payload footprint of a Buffer.
#[must_use]
pub const fn payload(buffer: BufferId) -> AccessFootprint {
    AccessFootprint::new(buffer, 0, PAYLOAD_EXTENT)
}

/// One declared mutex share at a creation: `share BUFFER under MUTEX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MutexShare {
    pub buffer: BufferId,
    pub mutex: MutexId,
}

/// The two whole-payload accesses the task route has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BufferAccess {
    Read,
    Write,
}

impl BufferAccess {
    const fn kind(self) -> AccessKind {
        match self {
            BufferAccess::Read => AccessKind::Read,
            BufferAccess::Write => AccessKind::Write,
        }
    }
}

/// One event of the composed trace. The alphabet is closed: every event is
/// projected to the ledger, to the mutex model, or to both, by
/// [`check_task_mutex_share`] and [`project_mutex_program`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposedEvent {
    /// The root task allocates an owned Buffer. Ledger: `acquire`. Mutex
    /// model: the root's initial full authority over the payload.
    Acquire { buffer: BufferId },
    /// Ledger: `enter_scope`. No mutex event.
    EnterScope {
        task: ComposedTask,
        scope: ComposedScope,
    },
    /// Ledger: `exit_scope`. No mutex event.
    ExitScope {
        task: ComposedTask,
        scope: ComposedScope,
    },
    /// `let MUTEX = mutex guards BUFFER;` — the custodian parks the payload
    /// under a new generation. Ledger: the exclusive-authority check
    /// (`use_resource`). Mutex model: `CreateMutex`.
    Protect {
        task: ComposedTask,
        mutex: MutexId,
        buffer: BufferId,
        invariant: InvariantId,
    },
    /// A creation, with its declared mutex shares. Ledger: `reserve` (no
    /// custody moves) then `commit`. Mutex model: `Spawn`.
    Spawn {
        parent: ComposedTask,
        scope: ComposedScope,
        child: ComposedTask,
        shares: Vec<MutexShare>,
    },
    /// Mutex model only: `Lock`.
    Lock {
        task: ComposedTask,
        mutex: MutexId,
        guard: GuardId,
    },
    /// Mutex model only: `OpenInvariant`.
    OpenInvariant { task: ComposedTask, guard: GuardId },
    /// Mutex model only: `CloseInvariant`.
    CloseInvariant {
        task: ComposedTask,
        guard: GuardId,
        witness: InvariantWitness,
    },
    /// Mutex model only: `Unlock`.
    Unlock { task: ComposedTask, guard: GuardId },
    /// A whole-payload read or write. For the ledger custodian: `read_resource`
    /// or `use_resource`, and the mutex access. For a sharer: the mutex access
    /// only.
    Access {
        task: ComposedTask,
        buffer: BufferId,
        access: BufferAccess,
        guard: Option<GuardId>,
    },
    /// The child finishes. Ledger: `complete` with a unit outcome and no
    /// custody. No mutex event (the model's join checks quiescence).
    Complete { child: ComposedTask },
    /// The creator's join. Ledger: `join`. Mutex model: `Join`.
    Join {
        parent: ComposedTask,
        child: ComposedTask,
    },
    /// The generation's destruction. Mutex model: `DestroyMutex`.
    Unprotect { task: ComposedTask, mutex: MutexId },
    /// The Buffer's release. Ledger: `drop_resource`. Mutex model: `Destroy`.
    Drop {
        task: ComposedTask,
        buffer: BufferId,
    },
}

impl ComposedEvent {
    /// The task this event is performed by.
    #[must_use]
    pub const fn actor(&self) -> ComposedTask {
        match self {
            ComposedEvent::Acquire { .. } => ROOT_TASK as ComposedTask,
            ComposedEvent::EnterScope { task, .. }
            | ComposedEvent::ExitScope { task, .. }
            | ComposedEvent::Protect { task, .. }
            | ComposedEvent::Lock { task, .. }
            | ComposedEvent::OpenInvariant { task, .. }
            | ComposedEvent::CloseInvariant { task, .. }
            | ComposedEvent::Unlock { task, .. }
            | ComposedEvent::Access { task, .. }
            | ComposedEvent::Unprotect { task, .. }
            | ComposedEvent::Drop { task, .. } => *task,
            ComposedEvent::Spawn { parent, .. } | ComposedEvent::Join { parent, .. } => *parent,
            ComposedEvent::Complete { child } => *child,
        }
    }
}

/// The share gate's answer. Its Lean twin is `QCore.TaskMutexShare.shareGate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShareGate {
    Admit,
    /// The named generation is not a live generation of this trace.
    Absent,
    /// The named generation protects some other Buffer.
    Mismatched,
    /// The creator does not hold the Buffer's custody in the ledger.
    NoCustody,
}

/// Rule 1. Checked in this order, so a refusal names the first missing
/// premise: the generation, then its footprint, then the custody.
#[must_use]
pub const fn share_gate(live: bool, protects_buffer: bool, creator_custody: bool) -> ShareGate {
    if !live {
        ShareGate::Absent
    } else if !protects_buffer {
        ShareGate::Mismatched
    } else if !creator_custody {
        ShareGate::NoCustody
    } else {
        ShareGate::Admit
    }
}

/// The reach gate's answer. Its Lean twin is `QCore.TaskMutexShare.reachGate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReachGate {
    /// The ledger custodian: a ledger act and a mutex access.
    Custodian,
    /// A sharer: a mutex access only.
    Mediated,
    /// Neither: refused.
    Undeclared,
}

/// Rule 2. Custody takes precedence: a custodian that also holds a share
/// (impossible here, since only a custodian declares a share and only for a
/// child) is still answered as the custodian, so its reach stays a ledger act.
#[must_use]
pub const fn reach_gate(custodian: bool, declared_share: bool) -> ReachGate {
    if custodian {
        ReachGate::Custodian
    } else if declared_share {
        ReachGate::Mediated
    } else {
        ReachGate::Undeclared
    }
}

/// Rule 3: a Buffer, or the generation over it, is released only while no
/// share of it is outstanding. Its Lean twin is
/// `QCore.TaskMutexShare.releaseGate`.
#[must_use]
pub const fn release_gate(share_outstanding: bool) -> bool {
    !share_outstanding
}

/// A composition rule's refusal: what neither checker can see.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CompositionRule {
    /// Rule 4: the acting task is not active in the ledger.
    TaskNotActive { task: ComposedTask },
    /// A creation declares two shares of one Buffer.
    DuplicateShare { buffer: BufferId },
    /// Rule 1, absent.
    ShareProtocolAbsent { buffer: BufferId, mutex: MutexId },
    /// Rule 1, mismatched.
    ShareProtocolMismatched { buffer: BufferId, mutex: MutexId },
    /// Rule 1, no custody.
    ShareWithoutCustody { buffer: BufferId },
    /// Rule 2.
    UndeclaredReach {
        task: ComposedTask,
        buffer: BufferId,
    },
    /// Rule 3, the Buffer.
    DropWhileShared { buffer: BufferId },
    /// Rule 3, the generation.
    UnprotectWhileShared { mutex: MutexId },
    /// A generation identity reused while live in this trace.
    GenerationNotFresh { mutex: MutexId },
    /// Rule 4, at the end of the trace.
    Unfinished(UnfinishedWork),
}

/// What a trace left undone at its end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnfinishedWork {
    ChildNotJoined { child: ComposedTask },
    BufferNotDropped { buffer: BufferId },
    GenerationNotDestroyed { mutex: MutexId },
    ScopeNotExited { scope: ComposedScope },
}

/// Why a composed trace is refused. Fail-closed: any one refuses the trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskMutexShareRefusal {
    /// The unedited ledger refused the ledger act of event `event`.
    Ledger {
        event: usize,
        error: TaskLedgerError,
    },
    /// A composition rule refused event `event`, or the end of the trace.
    Composition {
        event: Option<usize>,
        rule: CompositionRule,
    },
    /// The unedited mutex checker refused the projected program.
    Mutex(Vec<MutexInvariantDiagnostic>),
}

/// One admitted share: who declared it, to whom, over what.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AdmittedShare {
    pub event: usize,
    pub parent: ComposedTask,
    pub child: ComposedTask,
    pub share: MutexShare,
}

/// One reach the ledger did not see because it was mediated by a share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MediatedReach {
    pub event: usize,
    pub task: ComposedTask,
    pub buffer: BufferId,
    pub access: BufferAccess,
    pub guard: Option<GuardId>,
}

/// The certificate of an admitted composed trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMutexShareCertificate {
    /// The mutex checker's own certificate over the projection.
    pub mutex: MutexInvariantCertificate,
    /// The events of the composed trace.
    pub composed_events: usize,
    /// How many ledger acts the trace performed (each admitted).
    pub ledger_acts: usize,
    /// Every admitted share, in trace order.
    pub shares: Vec<AdmittedShare>,
    /// Every reach by a sharer, in trace order. The mutex certificate is what
    /// says each was guarded; the ledger never saw them.
    pub mediated_reaches: Vec<MediatedReach>,
}

/// The mutex projection of a composed trace: the program the unedited checker
/// is given. Positionwise — every composed event contributes at most one mutex
/// event, in order — and total over the alphabet.
#[must_use]
pub fn project_mutex_program(trace: &[ComposedEvent]) -> MutexInvariantProgram {
    let mut program = MutexInvariantProgram::default();
    for event in trace {
        if let ComposedEvent::Acquire { buffer } = event {
            program
                .initial_custody
                .insert(*buffer, ROOT_TASK as ComposedTask);
            program.initial_shares.push(ShareGrant {
                task: ROOT_TASK as ComposedTask,
                footprint: payload(*buffer),
                share: FULL_ACCESS,
            });
        }
        if let Some(projected) = project_mutex_event(event) {
            program.events.push(projected);
        }
    }
    program
}

/// One composed event's mutex event, if it has one.
#[must_use]
pub fn project_mutex_event(event: &ComposedEvent) -> Option<MutexInvariantEvent> {
    Some(match event {
        ComposedEvent::Acquire { .. }
        | ComposedEvent::EnterScope { .. }
        | ComposedEvent::ExitScope { .. }
        | ComposedEvent::Complete { .. } => return None,
        ComposedEvent::Protect {
            task,
            mutex,
            buffer,
            invariant,
        } => MutexInvariantEvent::CreateMutex {
            task: *task,
            mutex: *mutex,
            protects: vec![payload(*buffer)],
            invariant: *invariant,
        },
        ComposedEvent::Spawn { parent, child, .. } => MutexInvariantEvent::Spawn {
            parent: *parent,
            child: *child,
        },
        ComposedEvent::Lock { task, mutex, guard } => MutexInvariantEvent::Lock {
            task: *task,
            mutex: *mutex,
            guard: *guard,
        },
        ComposedEvent::OpenInvariant { task, guard } => MutexInvariantEvent::OpenInvariant {
            task: *task,
            guard: *guard,
        },
        ComposedEvent::CloseInvariant {
            task,
            guard,
            witness,
        } => MutexInvariantEvent::CloseInvariant {
            task: *task,
            guard: *guard,
            witness: *witness,
        },
        ComposedEvent::Unlock { task, guard } => MutexInvariantEvent::Unlock {
            task: *task,
            guard: *guard,
        },
        ComposedEvent::Access {
            task,
            buffer,
            access,
            guard,
        } => MutexInvariantEvent::Access {
            task: *task,
            footprint: payload(*buffer),
            kind: access.kind(),
            guard: *guard,
        },
        ComposedEvent::Join { parent, child } => MutexInvariantEvent::Join {
            parent: *parent,
            child: *child,
        },
        ComposedEvent::Unprotect { task, mutex } => MutexInvariantEvent::DestroyMutex {
            task: *task,
            mutex: *mutex,
        },
        ComposedEvent::Drop { task, buffer } => MutexInvariantEvent::Destroy {
            task: *task,
            resource: *buffer,
        },
    })
}

/// The composition's own state: what neither checker records.
#[derive(Default)]
struct Composition {
    /// Live generations of this trace and the Buffer each protects.
    generations: BTreeMap<MutexId, BufferId>,
    /// Outstanding shares, by the child that holds them.
    shares: BTreeMap<ComposedTask, Vec<MutexShare>>,
    /// Every Buffer this trace acquired.
    buffers: BTreeSet<BufferId>,
    /// Every child this trace created.
    children: BTreeSet<ComposedTask>,
    /// Scopes entered and not yet exited.
    open_scopes: BTreeSet<ComposedScope>,
}

impl Composition {
    fn outstanding(&self, matches: impl Fn(&MutexShare) -> bool) -> bool {
        self.shares.values().flatten().any(matches)
    }

    fn declared(&self, task: ComposedTask, buffer: BufferId) -> bool {
        self.shares
            .get(&task)
            .is_some_and(|shares| shares.iter().any(|share| share.buffer == buffer))
    }
}

fn custodian(ledger: &ScopedTaskLedger, task: ComposedTask, buffer: BufferId) -> bool {
    ledger.resource_state(u64::from(buffer))
        == Some(ResourceState::Live(Custodian::Task(u64::from(task))))
}

/// Check one composed trace against both ledgers and the four composition
/// rules. Admitted only when every one of them admits.
pub fn check_task_mutex_share(
    trace: &[ComposedEvent],
) -> Result<TaskMutexShareCertificate, TaskMutexShareRefusal> {
    let mut ledger = ScopedTaskLedger::default();
    let mut composition = Composition::default();
    let mut ledger_acts = 0usize;
    let mut shares = Vec::new();
    let mut mediated_reaches = Vec::new();

    for (index, event) in trace.iter().enumerate() {
        let refuse = |rule| TaskMutexShareRefusal::Composition {
            event: Some(index),
            rule,
        };
        let ledger_error = |error| TaskMutexShareRefusal::Ledger {
            event: index,
            error,
        };
        let actor = event.actor();
        if ledger.task_state(u64::from(actor)) != Some(TaskState::Active) {
            return Err(refuse(CompositionRule::TaskNotActive { task: actor }));
        }
        match event {
            ComposedEvent::Acquire { buffer } => {
                ledger
                    .acquire(u64::from(actor), u64::from(*buffer))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
                composition.buffers.insert(*buffer);
            }
            ComposedEvent::EnterScope { task, scope } => {
                ledger
                    .enter_scope(u64::from(*task), u64::from(*scope))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
                composition.open_scopes.insert(*scope);
            }
            ComposedEvent::ExitScope { task, scope } => {
                ledger
                    .exit_scope(u64::from(*task), u64::from(*scope))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
                composition.open_scopes.remove(scope);
            }
            ComposedEvent::Protect {
                task,
                mutex,
                buffer,
                ..
            } => {
                ledger
                    .use_resource(u64::from(*task), u64::from(*buffer))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
                if composition.generations.contains_key(mutex) {
                    return Err(refuse(CompositionRule::GenerationNotFresh {
                        mutex: *mutex,
                    }));
                }
                composition.generations.insert(*mutex, *buffer);
            }
            ComposedEvent::Spawn {
                parent,
                scope,
                child,
                shares: declared,
            } => {
                let mut seen = BTreeSet::new();
                for share in declared {
                    if !seen.insert(share.buffer) {
                        return Err(refuse(CompositionRule::DuplicateShare {
                            buffer: share.buffer,
                        }));
                    }
                    let protected = composition.generations.get(&share.mutex);
                    match share_gate(
                        protected.is_some(),
                        protected == Some(&share.buffer),
                        custodian(&ledger, *parent, share.buffer),
                    ) {
                        ShareGate::Admit => {}
                        ShareGate::Absent => {
                            return Err(refuse(CompositionRule::ShareProtocolAbsent {
                                buffer: share.buffer,
                                mutex: share.mutex,
                            }));
                        }
                        ShareGate::Mismatched => {
                            return Err(refuse(CompositionRule::ShareProtocolMismatched {
                                buffer: share.buffer,
                                mutex: share.mutex,
                            }));
                        }
                        ShareGate::NoCustody => {
                            return Err(refuse(CompositionRule::ShareWithoutCustody {
                                buffer: share.buffer,
                            }));
                        }
                    }
                }
                // No custody moves: a mutex share parks nothing with the child.
                // Reservation and handle are both named by the child, which the
                // ledger requires fresh.
                let (parent64, child64) = (u64::from(*parent), u64::from(*child));
                ledger
                    .reserve(parent64, u64::from(*scope), child64, &[])
                    .map_err(ledger_error)?;
                ledger
                    .commit(parent64, child64, child64, child64)
                    .map_err(ledger_error)?;
                ledger_acts += 2;
                composition.children.insert(*child);
                composition.shares.insert(*child, declared.clone());
                shares.extend(declared.iter().map(|share| AdmittedShare {
                    event: index,
                    parent: *parent,
                    child: *child,
                    share: *share,
                }));
            }
            ComposedEvent::Lock { .. }
            | ComposedEvent::OpenInvariant { .. }
            | ComposedEvent::CloseInvariant { .. }
            | ComposedEvent::Unlock { .. } => {}
            ComposedEvent::Access {
                task,
                buffer,
                access,
                guard,
            } => match reach_gate(
                custodian(&ledger, *task, *buffer),
                composition.declared(*task, *buffer),
            ) {
                ReachGate::Custodian => {
                    let (task64, buffer64) = (u64::from(*task), u64::from(*buffer));
                    match access {
                        BufferAccess::Read => ledger.read_resource(task64, buffer64),
                        BufferAccess::Write => ledger.use_resource(task64, buffer64),
                    }
                    .map_err(ledger_error)?;
                    ledger_acts += 1;
                }
                ReachGate::Mediated => mediated_reaches.push(MediatedReach {
                    event: index,
                    task: *task,
                    buffer: *buffer,
                    access: *access,
                    guard: *guard,
                }),
                ReachGate::Undeclared => {
                    return Err(refuse(CompositionRule::UndeclaredReach {
                        task: *task,
                        buffer: *buffer,
                    }));
                }
            },
            ComposedEvent::Complete { child } => {
                ledger
                    .complete(u64::from(*child), TaskOutcome::Unit, &[])
                    .map_err(ledger_error)?;
                ledger_acts += 1;
            }
            ComposedEvent::Join { parent, child } => {
                ledger
                    .join(u64::from(*parent), u64::from(*child))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
                // Only the creator's successful join closes a share.
                composition.shares.remove(child);
            }
            ComposedEvent::Unprotect { mutex, .. } => {
                if !release_gate(composition.outstanding(|share| share.mutex == *mutex)) {
                    return Err(refuse(CompositionRule::UnprotectWhileShared {
                        mutex: *mutex,
                    }));
                }
                composition.generations.remove(mutex);
            }
            ComposedEvent::Drop { task, buffer } => {
                if !release_gate(composition.outstanding(|share| share.buffer == *buffer)) {
                    return Err(refuse(CompositionRule::DropWhileShared { buffer: *buffer }));
                }
                ledger
                    .drop_resource(u64::from(*task), u64::from(*buffer))
                    .map_err(ledger_error)?;
                ledger_acts += 1;
            }
        }
    }

    let unfinished = |work| TaskMutexShareRefusal::Composition {
        event: None,
        rule: CompositionRule::Unfinished(work),
    };
    for child in &composition.children {
        if ledger.task_state(u64::from(*child)) != Some(TaskState::Joined) {
            return Err(unfinished(UnfinishedWork::ChildNotJoined { child: *child }));
        }
    }
    for buffer in &composition.buffers {
        if ledger.resource_state(u64::from(*buffer)) != Some(ResourceState::Dropped) {
            return Err(unfinished(UnfinishedWork::BufferNotDropped {
                buffer: *buffer,
            }));
        }
    }
    if let Some(mutex) = composition.generations.keys().next() {
        return Err(unfinished(UnfinishedWork::GenerationNotDestroyed {
            mutex: *mutex,
        }));
    }
    if let Some(scope) = composition.open_scopes.iter().next() {
        return Err(unfinished(UnfinishedWork::ScopeNotExited { scope: *scope }));
    }

    let mutex = check_mutex_invariant_program(&project_mutex_program(trace))
        .map_err(TaskMutexShareRefusal::Mutex)?;
    Ok(TaskMutexShareCertificate {
        mutex,
        composed_events: trace.len(),
        ledger_acts,
        shares,
        mediated_reaches,
    })
}

/// Why a published [`TaskMutexShareCertificate`] does not hold of its trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskMutexShareRecheckError {
    /// The custody kernel refuses the event at this index.
    KernelRefuses { event: usize },
    /// The kernel ends with a Buffer in custody, a live generation or an
    /// outstanding share.
    KernelUnfinished,
    /// A field of the certificate is not the one the kernel derives.
    FieldMismatch { field: &'static str },
    /// The mutex certificate does not recheck over the projection.
    Mutex(Vec<CertificateRecheckError>),
    /// The composed check refuses the trace.
    Refused(TaskMutexShareRefusal),
}

/// Recheck a published certificate against its trace.
///
/// Two derivations are required to agree with it. The first is a second,
/// separate implementation of the custody kernel — `QCore.TaskMutexShare.kstep`
/// over association lists, sharing no state and no code with
/// [`check_task_mutex_share`] except the three gates Lean binds — which
/// derives the event count, the ledger acts, the shares and the mediated
/// reaches. The second is the mutex model's own recheck over the projection.
/// The ledger's scope and completion rules are not in the kernel, so the
/// composed check is run again as well.
pub fn recheck_task_mutex_share_certificate(
    trace: &[ComposedEvent],
    certificate: &TaskMutexShareCertificate,
) -> Result<(), TaskMutexShareRecheckError> {
    use TaskMutexShareRecheckError as Error;
    let mut custody: Vec<(BufferId, ComposedTask)> = Vec::new();
    let mut generations: Vec<(MutexId, BufferId)> = Vec::new();
    let mut outstanding: Vec<(ComposedTask, MutexShare)> = Vec::new();
    let mut ledger_acts = 0usize;
    let mut shares = Vec::new();
    let mut mediated = Vec::new();
    for (index, event) in trace.iter().enumerate() {
        let refuses = Error::KernelRefuses { event: index };
        ledger_acts += match event {
            ComposedEvent::Acquire { buffer } => {
                custody.push((*buffer, ROOT_TASK as ComposedTask));
                1
            }
            ComposedEvent::EnterScope { .. }
            | ComposedEvent::ExitScope { .. }
            | ComposedEvent::Complete { .. } => 1,
            ComposedEvent::Protect {
                task,
                mutex,
                buffer,
                ..
            } => {
                if !custody.contains(&(*buffer, *task))
                    || generations.iter().any(|(live, _)| live == mutex)
                {
                    return Err(refuses);
                }
                generations.push((*mutex, *buffer));
                1
            }
            ComposedEvent::Spawn {
                parent,
                child,
                shares: declared,
                ..
            } => {
                for share in declared {
                    let gate = share_gate(
                        generations.iter().any(|(live, _)| *live == share.mutex),
                        generations.contains(&(share.mutex, share.buffer)),
                        custody.contains(&(share.buffer, *parent)),
                    );
                    if gate != ShareGate::Admit {
                        return Err(refuses);
                    }
                    shares.push(AdmittedShare {
                        event: index,
                        parent: *parent,
                        child: *child,
                        share: *share,
                    });
                }
                outstanding.extend(declared.iter().map(|share| (*child, *share)));
                2
            }
            ComposedEvent::Lock { .. }
            | ComposedEvent::OpenInvariant { .. }
            | ComposedEvent::CloseInvariant { .. }
            | ComposedEvent::Unlock { .. } => 0,
            ComposedEvent::Access {
                task,
                buffer,
                access,
                guard,
            } => match reach_gate(
                custody.contains(&(*buffer, *task)),
                outstanding
                    .iter()
                    .any(|(holder, share)| holder == task && share.buffer == *buffer),
            ) {
                ReachGate::Custodian => 1,
                ReachGate::Mediated => {
                    mediated.push(MediatedReach {
                        event: index,
                        task: *task,
                        buffer: *buffer,
                        access: *access,
                        guard: *guard,
                    });
                    0
                }
                ReachGate::Undeclared => return Err(refuses),
            },
            ComposedEvent::Join { child, .. } => {
                outstanding.retain(|(holder, _)| holder != child);
                1
            }
            ComposedEvent::Unprotect { mutex, .. } => {
                if !release_gate(outstanding.iter().any(|(_, share)| share.mutex == *mutex)) {
                    return Err(refuses);
                }
                generations.retain(|(live, _)| live != mutex);
                0
            }
            ComposedEvent::Drop { task, buffer } => {
                if !release_gate(outstanding.iter().any(|(_, share)| share.buffer == *buffer))
                    || !custody.contains(&(*buffer, *task))
                {
                    return Err(refuses);
                }
                custody.retain(|(live, _)| live != buffer);
                1
            }
        };
    }
    if !(custody.is_empty() && generations.is_empty() && outstanding.is_empty()) {
        return Err(Error::KernelUnfinished);
    }
    for (field, agrees) in [
        (
            "composed_events",
            trace.len() == certificate.composed_events,
        ),
        ("ledger_acts", ledger_acts == certificate.ledger_acts),
        ("shares", shares == certificate.shares),
        ("mediated_reaches", mediated == certificate.mediated_reaches),
    ] {
        if !agrees {
            return Err(Error::FieldMismatch { field });
        }
    }
    recheck_mutex_invariant_certificate(&project_mutex_program(trace), &certificate.mutex)
        .map_err(Error::Mutex)?;
    match check_task_mutex_share(trace) {
        Ok(derived) if derived == *certificate => Ok(()),
        Ok(_) => Err(Error::FieldMismatch {
            field: "certificate",
        }),
        Err(refusal) => Err(Error::Refused(refusal)),
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_mutex_share.rs"]
mod tests;
