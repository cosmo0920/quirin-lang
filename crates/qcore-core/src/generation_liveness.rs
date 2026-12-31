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
//! Cards `CONF-LIFETIME-SOURCE-LOWERING` and `CONF-LIFETIME-SOURCE-SHAPES`
//! (requirement row R01): the scoped-task
//! route's Buffer generations, lowered onto
//! [`crate::concurrency::check_concurrent`].
//!
//! [`TaskModule`] paths and native observations are both read into one small
//! alphabet, [`LivenessFact`], and [`check_facts`] decides a fact list by
//! handing the *unedited* checker a [`ConcurrentProgram`]. Two callers:
//!
//! * [`check_module`] enumerates **every** path of an admitted module (each
//!   allocation and creation, succeeding and failing) and checks each one.
//!   [`crate::task_execution::check_task_module`] runs it after its own
//!   checks, so it is an additional obligation and never a replacement: a
//!   refusal here refuses the module, and a module outside the shape keeps the
//!   verdict it had, with [`GenerationLiveness::NotClaimed`] beside it.
//! * [`facts_of_trace`] reads an observed native trace, whose facts must pass
//!   the same check **and** be one of the checked paths
//!   ([`LivenessEvidence::path_of`]).
//!
//! A slot keeps naming its generation after the generation is destroyed. That
//! is deliberate: a stale use reaches the checker and is refused there as
//! `DeadResource`, instead of being lost as an unbound name.
//!
//! What the lowering derives, and what stays a premise:
//!
//! * **Unique lifetime identities** are derived: a generation created twice is
//!   refused ([`LivenessRefusal::ReusedGeneration`]). An address is never an
//!   identity here; one address may carry many generations.
//! * **Initial authority** is derived from the lends: every generation is the
//!   creator's, that is the task that created it, and each task it is lent to
//!   holds one equal positive share, which authorizes reads. How much authority may be outstanding at once is
//!   still [`crate::scoped_tasks::ScopedTaskLedger`]'s decision, not this
//!   one's.
//! * **Write authority** is reconstructed (card `CONF-LIFETIME-SOURCE-SHAPES`).
//!   The checker's shares never change during a program, and a write needs the
//!   whole of one. So a generation's life is cut into **authority phases**,
//!   each its own checker resource: the root alone holds a phase it writes in,
//!   and a phase that is lent is read-only. Going from one to the other ends
//!   the old phase with the checker's own `Destroy`, which is refused unless
//!   every task the phase was lent to is joined and every access to it is
//!   ordered before. A generation never written has one phase, its own number.
//!   Accesses in different phases are never compared by the checker, so
//!   `check_windows` adds the one ordering this could hide: a borrower must
//!   be created after the last write of what it is lent.
//! * **Custody** follows a Buffer moved into a worker and back. The checker
//!   does not tie an access to custody, so each custodian gets a phase of its
//!   own: a move ends the root's phase and opens one in which the worker is
//!   the only holder, handed over with `TransferCustody`. Whatever the root
//!   does with the generation before it is handed back and the worker joined
//!   is then refused by the checker itself. The `synchronized` flag is derived
//!   and never assumed: a move is an edge only as part of the creation of its
//!   worker, and the way back only as the worker's last act before its join.
//! * **A worker's own generation** starts in a phase that is the worker's alone,
//!   and only its return brings it to the root. Its identity is the worker's
//!   number and the worker's own count, so the root cannot name it before the
//!   join; if a run shows it doing so, the use has no creation or no authority.
//!   A worker with an allocation has a path for each outcome, and the creator's
//!   path continues on the edge that outcome takes.
//! * That the facts are what the source and the emitted C mean stays a
//!   correspondence maintained by tests, not a refinement theorem.
//!
//! The Lean twin is `QCore.GenerationLiveness`, bound by
//! `generation_liveness.vectors.json`.

use crate::concurrency::{
    AccessFootprint, AccessKind, AccessPermission, ConcurrencyCertificate, ConcurrencyDiagnostic,
    ConcurrentEvent, ConcurrentProgram, FULL_ACCESS, check_concurrent,
};
use crate::scoped_tasks::{ROOT_TASK, ResourceId, TaskId};
use crate::task_execution::{
    BUFFER_PAYLOAD_BYTES, BlockId, FunctionId, ScalarOperand, ScalarType, SlotId, TaskFunction,
    TaskInstructionKind, TaskModule, TaskTerminatorKind, TaskValueOperand, TaskValueOperation,
};
use crate::task_trace_relation::{ObservedEvent, ObservedOutcome};
use std::collections::{BTreeMap, BTreeSet};

/// One step in a generation's life. Every variant that names a generation
/// other than `Create` is a use of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LivenessFact {
    /// `task`, the root or a worker, starts a new generation and sets its
    /// payload. It is the generation's first custodian.
    Create {
        task: TaskId,
        generation: ResourceId,
    },
    /// `task`, the custodian, replaces the payload.
    Write {
        task: TaskId,
        generation: ResourceId,
    },
    /// The root creates `child`.
    Spawn { child: TaskId },
    /// The root moves `generation` into `child` as part of creating it.
    Move {
        child: TaskId,
        generation: ResourceId,
    },
    /// `child` completes with `generation` as its result, for the root to
    /// take at the join.
    MoveBack {
        child: TaskId,
        generation: ResourceId,
    },
    /// The root lends `generation` to `borrower` for spawn..join. The root
    /// reads the object to do so.
    Lend {
        borrower: TaskId,
        generation: ResourceId,
    },
    /// `task` reads the payload.
    Access {
        task: TaskId,
        generation: ResourceId,
    },
    /// The root collects `child`, which has finished.
    Join { child: TaskId },
    /// The root takes a joined borrower's share back, reading the object.
    Return {
        borrower: TaskId,
        generation: ResourceId,
    },
    /// `task` ends the generation.
    Destroy {
        task: TaskId,
        generation: ResourceId,
    },
}

impl LivenessFact {
    /// The task whose program order this fact belongs to.
    pub fn actor(self) -> TaskId {
        match self {
            Self::Create { task, .. }
            | Self::Access { task, .. }
            | Self::Write { task, .. }
            | Self::Destroy { task, .. } => task,
            Self::MoveBack { child, .. } => child,
            Self::Spawn { .. }
            | Self::Move { .. }
            | Self::Lend { .. }
            | Self::Join { .. }
            | Self::Return { .. } => ROOT_TASK,
        }
    }

    fn used_generation(self) -> Option<ResourceId> {
        match self {
            Self::Lend { generation, .. }
            | Self::Access { generation, .. }
            | Self::Write { generation, .. }
            | Self::Move { generation, .. }
            | Self::MoveBack { generation, .. }
            | Self::Return { generation, .. }
            | Self::Destroy { generation, .. } => Some(generation),
            Self::Create { .. } | Self::Spawn { .. } | Self::Join { .. } => None,
        }
    }
}

/// Why a fact list has no liveness certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LivenessRefusal {
    /// A second creation of one lifetime identity, e.g. because an address was
    /// used as the identity.
    ReusedGeneration(ResourceId),
    /// A use with no earlier creation.
    UncreatedGeneration(ResourceId),
    /// A lend to a task that is not running, has already acted or was created
    /// before the payload it is lent was last written; or a return from one
    /// that is not joined or was never lent the generation.
    LendOutsideWindow {
        borrower: TaskId,
        generation: ResourceId,
    },
    /// The concurrency checker's own refusal, unedited. Its resources are
    /// authority phases ([`authority_phases`]).
    Concurrency(Vec<ConcurrencyDiagnostic>),
    /// A generation created and never destroyed.
    UndestroyedGeneration(ResourceId),
    /// An identity the checker's 32-bit vocabulary cannot name, or more
    /// holders than there are shares.
    IdentityOutOfRange,
}

impl std::fmt::Display for LivenessRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "generation liveness refused: {self:?}")
    }
}
impl std::error::Error for LivenessRefusal {}

fn narrow(value: u64) -> Result<u32, LivenessRefusal> {
    u32::try_from(value).map_err(|_| LivenessRefusal::IdentityOutOfRange)
}

/// The structural half: identities are created once and before every use, and
/// a lend lies in its borrower's spawn..join window, with no write of the
/// generation (its creation and its return by a worker included) since that
/// spawn.
fn check_windows(facts: &[LivenessFact]) -> Result<(), LivenessRefusal> {
    let mut created = BTreeSet::new();
    let mut spawned = BTreeSet::new();
    let mut joined = BTreeSet::new();
    let mut acted = BTreeSet::new();
    let mut lent = BTreeSet::new();
    // (generation, task): the payload was set after the task was created, so
    // the creation does not order the write before the task's reads.
    let mut unordered = BTreeSet::new();
    for fact in facts {
        if let Some(generation) = fact.used_generation()
            && !created.contains(&generation)
        {
            return Err(LivenessRefusal::UncreatedGeneration(generation));
        }
        let in_window = match *fact {
            LivenessFact::Create { task, generation } => {
                if !created.insert(generation) {
                    return Err(LivenessRefusal::ReusedGeneration(generation));
                }
                unordered.extend(spawned.iter().map(|&task| (generation, task)));
                if task != ROOT_TASK {
                    acted.insert(task);
                }
                true
            }
            LivenessFact::Write { task, generation } => {
                unordered.extend(spawned.iter().map(|&task| (generation, task)));
                if task != ROOT_TASK {
                    acted.insert(task);
                }
                true
            }
            // The worker may have written it, and only its join orders that.
            LivenessFact::MoveBack { generation, .. } => {
                unordered.extend(spawned.iter().map(|&task| (generation, task)));
                true
            }
            // Whether the creation orders a move is the transfer's own flag.
            LivenessFact::Move { .. } => true,
            LivenessFact::Spawn { child } => {
                spawned.insert(child);
                true
            }
            LivenessFact::Join { child } => {
                joined.insert(child);
                true
            }
            LivenessFact::Lend {
                borrower,
                generation,
            } => {
                lent.insert((generation, borrower));
                spawned.contains(&borrower)
                    && !joined.contains(&borrower)
                    && !acted.contains(&borrower)
                    && !unordered.contains(&(generation, borrower))
            }
            LivenessFact::Return {
                borrower,
                generation,
            } => joined.contains(&borrower) && lent.contains(&(generation, borrower)),
            LivenessFact::Access { task, .. } => {
                acted.insert(task);
                true
            }
            LivenessFact::Destroy { .. } => true,
        };
        if !in_window {
            return Err(LivenessRefusal::LendOutsideWindow {
                borrower: match *fact {
                    LivenessFact::Lend { borrower, .. } | LivenessFact::Return { borrower, .. } => {
                        borrower
                    }
                    _ => ROOT_TASK,
                },
                generation: fact.used_generation().unwrap_or_default(),
            });
        }
    }
    Ok(())
}

/// The authority phases of a fact list while it is lowered.
#[derive(Default)]
struct Phases {
    /// Phase to the generation it belongs to.
    generation_of: BTreeMap<u32, ResourceId>,
    /// The task that has custody of a phase from its beginning: the root, or
    /// the worker that created the generation.
    opened_by: BTreeMap<u32, u32>,
    holders: BTreeMap<u32, BTreeSet<u32>>,
    current: BTreeMap<ResourceId, Phase>,
    /// The phase each borrower was lent. Its reads stay in that phase.
    lent: BTreeMap<(TaskId, ResourceId), u32>,
    /// The last identity given to a phase. A generation the root created lends
    /// its own number to its first phase, and no other phase takes it.
    last: u32,
}

#[derive(Clone, Copy)]
struct Phase {
    id: u32,
    written: bool,
    lent: bool,
    /// A worker held it and handed it back.
    returned: bool,
}

impl Phases {
    fn fresh(&mut self) -> Result<u32, LivenessRefusal> {
        self.last = self
            .last
            .checked_add(1)
            .ok_or(LivenessRefusal::IdentityOutOfRange)?;
        Ok(self.last)
    }

    fn open(&mut self, id: u32, generation: ResourceId, task: u32) -> Phase {
        let phase = Phase {
            id,
            written: false,
            lent: false,
            returned: false,
        };
        self.generation_of.insert(id, generation);
        self.opened_by.insert(id, task);
        self.holders.insert(id, BTreeSet::from([task]));
        self.current.insert(generation, phase);
        phase
    }

    fn current(&self, generation: ResourceId) -> Result<Phase, LivenessRefusal> {
        self.current
            .get(&generation)
            .copied()
            .ok_or(LivenessRefusal::UncreatedGeneration(generation))
    }

    /// End the current phase, which the checker decides, and open the next.
    fn advance(
        &mut self,
        generation: ResourceId,
        events: &mut Vec<ConcurrentEvent>,
    ) -> Result<Phase, LivenessRefusal> {
        events.push(ConcurrentEvent::Destroy {
            task: 0,
            resource: self.current(generation)?.id,
        });
        let id = self.fresh()?;
        // The root task is 0 in both vocabularies.
        Ok(self.open(id, generation, 0))
    }

    /// The phase the root uses `generation` in. A worker's phase does not
    /// authorize the root, so one that came back is ended first, which needs
    /// the worker joined. One that did not come back stays the current phase,
    /// and the use is refused in it.
    fn for_root(
        &mut self,
        generation: ResourceId,
        events: &mut Vec<ConcurrentEvent>,
    ) -> Result<Phase, LivenessRefusal> {
        let phase = self.current(generation)?;
        if phase.returned {
            self.advance(generation, events)
        } else {
            Ok(phase)
        }
    }

    /// The phase `task`, not the root, uses `generation` in: the one it was
    /// lent, or the current one, which authorizes its custodian alone.
    fn for_worker(&self, task: TaskId, generation: ResourceId) -> Result<u32, LivenessRefusal> {
        match self.lent.get(&(task, generation)) {
            Some(&phase) => Ok(phase),
            None => Ok(self.current(generation)?.id),
        }
    }
}

fn lower(facts: &[LivenessFact]) -> Result<(ConcurrentProgram, Phases), LivenessRefusal> {
    check_windows(facts)?;
    let mut phases = Phases::default();
    for fact in facts {
        if let LivenessFact::Create {
            task: ROOT_TASK,
            generation,
        } = *fact
        {
            phases.last = phases.last.max(narrow(generation)?);
        }
    }
    let end = narrow(BUFFER_PAYLOAD_BYTES)?;
    let whole = |resource| AccessFootprint::new(resource, 0, end);
    let access = |task: u32, phase: u32, kind| ConcurrentEvent::Access {
        task,
        footprint: whole(phase),
        kind,
        guarded_by: None,
    };
    let mut program = ConcurrentProgram::default();
    let events = &mut program.events;
    // The child whose creation is still being stated.
    let mut creating = None;
    for (index, fact) in facts.iter().enumerate() {
        creating = match *fact {
            LivenessFact::Spawn { child } => Some(child),
            LivenessFact::Move { child, .. } if creating == Some(child) => creating,
            _ => None,
        };
        match *fact {
            LivenessFact::Create {
                task: ROOT_TASK,
                generation,
            } => {
                phases.open(narrow(generation)?, generation, 0);
            }
            // The first phase is the worker's alone, so the root is refused
            // until it is handed back. The payload it sets is a write, and the
            // checker takes one from a running task only.
            LivenessFact::Create { task, generation } => {
                let task = narrow(task)?;
                let id = phases.fresh()?;
                phases.open(id, generation, task);
                events.push(access(task, id, AccessKind::Write));
            }
            LivenessFact::Write { task, generation } if task != ROOT_TASK => {
                let phase = phases.for_worker(task, generation)?;
                events.push(access(narrow(task)?, phase, AccessKind::Write));
            }
            LivenessFact::Write { generation, .. } => {
                let mut phase = phases.for_root(generation, events)?;
                if phase.lent {
                    phase = phases.advance(generation, events)?;
                }
                phase.written = true;
                phases.current.insert(generation, phase);
                events.push(access(0, phase.id, AccessKind::Write));
            }
            LivenessFact::Spawn { child } => events.push(ConcurrentEvent::Spawn {
                parent: 0,
                child: narrow(child)?,
            }),
            LivenessFact::Move { child, generation } => {
                let phase = phases.advance(generation, events)?;
                let to = narrow(child)?;
                phases.holders.insert(phase.id, BTreeSet::from([to]));
                events.push(ConcurrentEvent::TransferCustody {
                    from: 0,
                    to,
                    resource: phase.id,
                    synchronized: creating == Some(child),
                });
            }
            LivenessFact::MoveBack { child, generation } => {
                let mut phase = phases.current(generation)?;
                phase.returned = true;
                phases.current.insert(generation, phase);
                events.push(ConcurrentEvent::TransferCustody {
                    from: narrow(child)?,
                    to: 0,
                    resource: phase.id,
                    synchronized: facts.get(index + 1) == Some(&LivenessFact::Join { child }),
                });
            }
            LivenessFact::Join { child } => events.push(ConcurrentEvent::Join {
                parent: 0,
                child: narrow(child)?,
            }),
            LivenessFact::Lend {
                borrower,
                generation,
            } => {
                let mut phase = phases.for_root(generation, events)?;
                if phase.written {
                    phase = phases.advance(generation, events)?;
                }
                phase.lent = true;
                phases.current.insert(generation, phase);
                phases.lent.insert((borrower, generation), phase.id);
                phases
                    .holders
                    .entry(phase.id)
                    .or_default()
                    .insert(narrow(borrower)?);
                events.push(access(0, phase.id, AccessKind::Read));
            }
            LivenessFact::Return { generation, .. } => {
                let phase = phases.for_root(generation, events)?;
                events.push(access(0, phase.id, AccessKind::Read));
            }
            LivenessFact::Access { task, generation } => {
                let phase = if task == ROOT_TASK {
                    phases.for_root(generation, events)?.id
                } else {
                    phases.for_worker(task, generation)?
                };
                events.push(access(narrow(task)?, phase, AccessKind::Read));
            }
            LivenessFact::Destroy { task, generation } => events.push(ConcurrentEvent::Destroy {
                task: narrow(task)?,
                resource: phases.current(generation)?.id,
            }),
        }
    }
    for (&resource, tasks) in &phases.holders {
        let count = u16::try_from(tasks.len()).map_err(|_| LivenessRefusal::IdentityOutOfRange)?;
        let share = FULL_ACCESS / count;
        if share == 0 {
            return Err(LivenessRefusal::IdentityOutOfRange);
        }
        program
            .initial_custody
            .insert(resource, phases.opened_by[&resource]);
        program
            .permissions
            .extend(tasks.iter().map(|&task| AccessPermission {
                task,
                footprint: whole(resource),
                share,
            }));
    }
    Ok((program, phases))
}

/// The lowering itself: one [`ConcurrentProgram`] per fact list.
pub fn lower_facts(facts: &[LivenessFact]) -> Result<ConcurrentProgram, LivenessRefusal> {
    lower(facts).map(|(program, _)| program)
}

/// The generation each checker resource of the lowered program is a phase of.
/// The first phase of a generation the root created carries the generation's
/// own number, and one that is never written or moved has no other. One a
/// worker created is numbered past those, its own number being too wide. A
/// certificate's `destroyed_resources` are these phases: all but a generation's
/// last ended without ending it.
pub fn authority_phases(
    facts: &[LivenessFact],
) -> Result<BTreeMap<u32, ResourceId>, LivenessRefusal> {
    lower(facts).map(|(_, phases)| phases.generation_of)
}

/// Decide one fact list: the structural half, then `check_concurrent`, then
/// that every created generation was destroyed.
pub fn check_facts(facts: &[LivenessFact]) -> Result<ConcurrencyCertificate, LivenessRefusal> {
    let (program, phases) = lower(facts)?;
    let certificate = check_concurrent(&program).map_err(LivenessRefusal::Concurrency)?;
    match phases
        .generation_of
        .iter()
        .find(|(resource, _)| !certificate.destroyed_resources.contains(resource))
    {
        Some((_, &generation)) => Err(LivenessRefusal::UndestroyedGeneration(generation)),
        None => Ok(certificate),
    }
}

/// Why no liveness claim is made for a module or a trace. Not a verdict about
/// it: the other checkers' results stand unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeBoundary {
    /// The module creates no Buffer, so there is no generation to check.
    NoGeneration,
    /// The entry function uses a form outside the shape.
    Entry(&'static str),
    /// A spawned worker does more than allocate Buffers, read, and write and
    /// drop what it owns.
    Worker(FunctionId),
    /// More paths or steps than the enumeration bound.
    Budget,
    /// An observed event the alphabet does not cover, at its own position.
    ObservedEvent(usize),
}

/// Bounds of the path enumeration. A larger module gets no claim.
pub const MAX_PATHS: usize = 256;
pub const MAX_PATH_FACTS: usize = 1024;

/// The outcome chosen at one branch of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathChoice {
    Allocation(bool),
    Creation(bool),
    /// One of the entry function's fallible scalar computations (`TryCompute`).
    Compute(bool),
    /// One of a worker's own allocations, in the worker's program order.
    WorkerAllocation {
        task: TaskId,
        succeeded: bool,
    },
    /// One of a worker's own fallible scalar computations (`TryCompute`), in
    /// the worker's program order.
    WorkerCompute {
        task: TaskId,
        succeeded: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LivenessPath {
    pub choices: Vec<PathChoice>,
    pub facts: Vec<LivenessFact>,
}

/// One path and the certificate `check_concurrent` issued for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedLivenessPath {
    pub path: LivenessPath,
    pub certificate: ConcurrencyCertificate,
}

/// Every path of one module, each checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LivenessEvidence {
    paths: Vec<CheckedLivenessPath>,
}

impl LivenessEvidence {
    pub fn paths(&self) -> &[CheckedLivenessPath] {
        &self.paths
    }

    /// The checked path an observed run took: the one with the same facts in
    /// each task's own program order. The order *between* tasks is not
    /// compared, because the backend renders a child's facts at its join.
    pub fn path_of(&self, observed: &[LivenessFact]) -> Option<&CheckedLivenessPath> {
        let projections = |facts: &[LivenessFact]| {
            let mut tasks = BTreeMap::<TaskId, Vec<LivenessFact>>::new();
            for fact in facts {
                tasks.entry(fact.actor()).or_default().push(*fact);
            }
            tasks
        };
        let observed = projections(observed);
        self.paths
            .iter()
            .find(|checked| projections(&checked.path.facts) == observed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationLiveness {
    Checked(LivenessEvidence),
    NotClaimed(ShapeBoundary),
}

/// A path the checker refused: the module is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedLivenessPath {
    pub path: LivenessPath,
    pub refusal: LivenessRefusal,
}

/// Lower and check every path of `module`. It reads the module alone, not any
/// other checker's result, so it decides an unchecked module too.
pub fn check_module(module: &TaskModule) -> Result<GenerationLiveness, Box<RefusedLivenessPath>> {
    let paths = match module_paths(module) {
        Ok(paths) => paths,
        Err(boundary) => return Ok(GenerationLiveness::NotClaimed(boundary)),
    };
    let mut checked = Vec::with_capacity(paths.len());
    for path in paths {
        match check_facts(&path.facts) {
            Ok(certificate) => checked.push(CheckedLivenessPath { path, certificate }),
            Err(refusal) => return Err(Box::new(RefusedLivenessPath { path, refusal })),
        }
    }
    Ok(GenerationLiveness::Checked(LivenessEvidence {
        paths: checked,
    }))
}

/// A Buffer a worker holds, as the worker's own code can name it.
#[derive(Clone, Copy)]
enum WorkerBuffer {
    /// A parameter, by its position.
    Given(usize),
    /// What its n-th successful allocation created, from 1.
    Made(u64),
}

#[derive(Clone, Copy)]
enum WorkerUse {
    Create,
    Read,
    Write,
    Drop,
}

/// How a worker ends, with any Buffer it returns (normal return or typed error
/// carrying an owned Buffer).
#[derive(Clone, Copy)]
enum WorkerEnd<T> {
    Value(Option<T>),
    Error(Option<T>),
}

/// One branch choice taken inside a worker.
#[derive(Clone, Copy)]
enum WorkerChoice {
    Allocation(bool),
    Compute(bool),
}

/// One path of a worker inside the shape.
#[derive(Clone)]
struct WorkerPath {
    block: BlockId,
    visited: BTreeSet<BlockId>,
    /// Branch outcomes along this worker path, in program order.
    choices: Vec<WorkerChoice>,
    made: u64,
    buffers: BTreeMap<SlotId, WorkerBuffer>,
    /// The slots known to hold a non-unit scalar payload (`i32` or a
    /// fixed-width scalar type), which is what makes an allocated Buffer a
    /// typed scalar Buffer.
    payload_scalars: BTreeSet<SlotId>,
    uses: Vec<(WorkerUse, WorkerBuffer)>,
}

/// Every path of a worker inside the shape: scalar parameters, typed scalar
/// read loans and owned typed scalar Buffers (`i32` and any §G02t scalar
/// payload); blocks without a cycle that allocate typed scalar Buffers, read,
/// write and drop them and the parameters, perform pure or fallible scalar
/// value computations (`Compute` / `TryCompute`), and return a scalar or an
/// owned Buffer, or raise a payloadless error or an error carrying an owned
/// Buffer. The first path is the one on which every branch succeeds.
fn worker_paths(
    id: FunctionId,
    function: &TaskFunction,
) -> Result<Vec<(WorkerPath, WorkerEnd<WorkerBuffer>)>, ShapeBoundary> {
    let outside = ShapeBoundary::Worker(id);
    let scalar = |ty: &ScalarType| {
        matches!(
            ty,
            ScalarType::Unit | ScalarType::I32 | ScalarType::Fixed(_)
        )
    };
    let payload_scalar = |ty: &ScalarType| matches!(ty, ScalarType::I32 | ScalarType::Fixed(_));
    let owned = |ty: &ScalarType| matches!(ty, ScalarType::OwnedBuffer(_));
    let held = |ty: &ScalarType| matches!(ty, ScalarType::OwnedBuffer(_) | ScalarType::ReadLoan(_));
    if !(scalar(&function.result) || owned(&function.result))
        || !function
            .parameters
            .iter()
            .all(|(_, ty)| scalar(ty) || held(ty))
    {
        return Err(outside);
    }
    let parameters = function.parameters.iter().enumerate();
    let mut finished = Vec::new();
    let mut pending = vec![WorkerPath {
        block: function.entry,
        visited: BTreeSet::new(),
        choices: Vec::new(),
        made: 0,
        buffers: parameters
            .clone()
            .filter(|(_, (_, ty))| held(ty))
            .map(|(position, (slot, _))| (*slot, WorkerBuffer::Given(position)))
            .collect(),
        payload_scalars: parameters
            .filter(|(_, (_, ty))| payload_scalar(ty))
            .map(|(_, (slot, _))| *slot)
            .collect(),
        uses: Vec::new(),
    }];
    while let Some(mut path) = pending.pop() {
        if finished.len() + pending.len() >= MAX_PATHS || path.uses.len() > MAX_PATH_FACTS {
            return Err(ShapeBoundary::Budget);
        }
        let block = function.blocks.get(&path.block).ok_or(outside.clone())?;
        if !path.visited.insert(path.block) {
            return Err(outside);
        }
        for instruction in &block.instructions {
            path.step(&instruction.kind).ok_or(outside.clone())?;
        }
        let buffers = |slot: SlotId| path.buffers.get(&slot).copied();
        match &block.terminator.kind {
            TaskTerminatorKind::Goto { target } => {
                path.block = *target;
                pending.push(path);
            }
            TaskTerminatorKind::TryAllocateBuffer {
                initial,
                value_slot,
                success,
                allocation_error,
            } if path.is_payload_scalar(initial) => {
                let mut failed = path.clone();
                failed.block = *allocation_error;
                failed.choices.push(WorkerChoice::Allocation(false));
                path.block = *success;
                path.choices.push(WorkerChoice::Allocation(true));
                path.made += 1;
                let made = WorkerBuffer::Made(path.made);
                path.uses.push((WorkerUse::Create, made));
                if path.buffers.insert(*value_slot, made).is_some() {
                    return Err(outside);
                }
                pending.extend([failed, path]);
            }
            TaskTerminatorKind::TryCompute {
                slot,
                operation,
                error_slot,
                success,
                error,
            } if path.is_scalar_operation(operation)
                && !path.buffers.contains_key(slot)
                && !path.buffers.contains_key(error_slot) =>
            {
                let mut failed = path.clone();
                failed.block = *error;
                failed.choices.push(WorkerChoice::Compute(false));
                path.block = *success;
                path.choices.push(WorkerChoice::Compute(true));
                path.payload_scalars.insert(*slot);
                pending.extend([failed, path]);
            }
            TaskTerminatorKind::Return {
                value: ScalarOperand::Move(slot),
            } if owned(&function.result) => {
                let returned = buffers(*slot).ok_or(outside.clone())?;
                finished.push((path, WorkerEnd::Value(Some(returned))));
            }
            TaskTerminatorKind::Return { value }
                if scalar(&function.result) && copies_scalar(value, &buffers) =>
            {
                finished.push((path, WorkerEnd::Value(None)));
            }
            TaskTerminatorKind::Raise { payload: None, .. } => {
                finished.push((path, WorkerEnd::Error(None)));
            }
            TaskTerminatorKind::Raise {
                payload: Some(ScalarOperand::Move(slot)),
                ..
            } => {
                let returned = buffers(*slot).ok_or(outside.clone())?;
                finished.push((path, WorkerEnd::Error(Some(returned))));
            }
            _ => return Err(outside),
        }
    }
    Ok(finished)
}

impl WorkerPath {
    fn is_payload_scalar(&self, value: &ScalarOperand) -> bool {
        match value {
            ScalarOperand::I32(_) | ScalarOperand::Fixed { .. } => true,
            ScalarOperand::Slot(slot) => self.payload_scalars.contains(slot),
            _ => false,
        }
    }

    fn is_scalar_operation(&self, operation: &TaskValueOperation) -> bool {
        operation
            .operands()
            .into_iter()
            .all(|operand| match operand {
                TaskValueOperand::Literal { .. } => true,
                TaskValueOperand::Slot(slot) => !self.buffers.contains_key(&slot),
            })
    }

    /// One instruction, or `None` if it is outside the shape.
    fn step(&mut self, instruction: &TaskInstructionKind) -> Option<()> {
        let buffers = |slot: SlotId| self.buffers.get(&slot).copied();
        self.uses.push(match instruction {
            TaskInstructionKind::ReadBuffer { buffer, value_slot } => {
                self.payload_scalars.insert(*value_slot);
                (WorkerUse::Read, buffers(*buffer)?)
            }
            TaskInstructionKind::WriteBuffer { buffer, value }
                if copies_scalar(value, &buffers) =>
            {
                (WorkerUse::Write, buffers(*buffer)?)
            }
            TaskInstructionKind::DropBuffer { buffer } => (WorkerUse::Drop, buffers(*buffer)?),
            TaskInstructionKind::BindScalar { slot, value } if copies_scalar(value, &buffers) => {
                if self.is_payload_scalar(value) {
                    self.payload_scalars.insert(*slot);
                }
                return Some(());
            }
            TaskInstructionKind::Compute { slot, operation }
                if self.is_scalar_operation(operation) && !self.buffers.contains_key(slot) =>
            {
                self.payload_scalars.insert(*slot);
                return Some(());
            }
            _ => return None,
        });
        Some(())
    }
}

/// The identity of `task`'s n-th Buffer, as the reference run and the emitted
/// runtime give it: `task * 2^32 + n`. A worker counts its own, so its
/// identities are apart from every other task's whatever the schedule, and the
/// creator learns one only from the joined result.
fn buffer_identity(task: TaskId, ordinal: u64) -> Option<ResourceId> {
    task.checked_mul(1 << 32)?.checked_add(ordinal)
}

/// A scalar operand that does not name a Buffer binding.
fn copies_scalar<T>(value: &ScalarOperand, buffer: &impl Fn(SlotId) -> Option<T>) -> bool {
    match value {
        ScalarOperand::Unit | ScalarOperand::I32(_) | ScalarOperand::Fixed { .. } => true,
        ScalarOperand::Slot(slot) => buffer(*slot).is_none(),
        _ => false,
    }
}

/// A non-unit scalar operand that does not name a Buffer binding: a valid
/// Buffer payload initializer (`i32`, any fixed-width scalar literal, or a
/// non-buffer scalar slot).
fn copies_payload_scalar<T>(value: &ScalarOperand, buffer: &impl Fn(SlotId) -> Option<T>) -> bool {
    match value {
        ScalarOperand::I32(_) | ScalarOperand::Fixed { .. } => true,
        ScalarOperand::Slot(slot) => buffer(*slot).is_none(),
        _ => false,
    }
}

/// An unjoined child, as its handle names it.
#[derive(Clone)]
struct Child {
    task: TaskId,
    lent: Vec<ResourceId>,
    /// Its own facts, in its program order.
    facts: Vec<LivenessFact>,
    end: WorkerEnd<ResourceId>,
}

#[derive(Clone)]
struct Walk {
    block: BlockId,
    visited: BTreeSet<BlockId>,
    path: LivenessPath,
    /// Slot to generation. An entry outlives its generation on purpose.
    buffers: BTreeMap<SlotId, ResourceId>,
    handles: BTreeMap<SlotId, Child>,
    /// Join outcome slot to how the child ended.
    outcomes: BTreeMap<SlotId, WorkerEnd<ResourceId>>,
    /// Bound typed-error slot to the owned Buffer generation it carries.
    error_payloads: BTreeMap<SlotId, ResourceId>,
    next_generation: ResourceId,
    next_child: TaskId,
}

impl Walk {
    fn is_reserved_slot(&self, slot: &SlotId) -> bool {
        self.buffers.contains_key(slot)
            || self.handles.contains_key(slot)
            || self.outcomes.contains_key(slot)
            || self.error_payloads.contains_key(slot)
    }

    fn is_scalar_operation(&self, operation: &TaskValueOperation) -> bool {
        operation
            .operands()
            .into_iter()
            .all(|operand| match operand {
                TaskValueOperand::Literal { .. } => true,
                TaskValueOperand::Slot(slot) => !self.is_reserved_slot(&slot),
            })
    }
}

fn module_paths(module: &TaskModule) -> Result<Vec<LivenessPath>, ShapeBoundary> {
    let outside = |form: &'static str| ShapeBoundary::Entry(form);
    let entry = module
        .functions
        .get(&module.entry)
        .ok_or(outside("missing entry"))?;
    if !entry.parameters.is_empty() {
        return Err(outside("entry parameter"));
    }
    let blocks = module
        .functions
        .values()
        .flat_map(|function| function.blocks.values());
    if !blocks.into_iter().any(|block| {
        matches!(
            block.terminator.kind,
            TaskTerminatorKind::TryAllocateBuffer { .. }
        )
    }) {
        return Err(ShapeBoundary::NoGeneration);
    }
    let mut finished = Vec::new();
    let mut pending = vec![Walk {
        block: entry.entry,
        visited: BTreeSet::new(),
        path: LivenessPath {
            choices: Vec::new(),
            facts: Vec::new(),
        },
        buffers: BTreeMap::new(),
        handles: BTreeMap::new(),
        outcomes: BTreeMap::new(),
        error_payloads: BTreeMap::new(),
        next_generation: 1,
        next_child: 1,
    }];
    while let Some(mut walk) = pending.pop() {
        if finished.len() + pending.len() >= MAX_PATHS || walk.path.facts.len() > MAX_PATH_FACTS {
            return Err(ShapeBoundary::Budget);
        }
        if !walk.visited.insert(walk.block) {
            return Err(outside("cycle"));
        }
        let block = entry
            .blocks
            .get(&walk.block)
            .ok_or(outside("missing block"))?;
        for instruction in &block.instructions {
            walk.step(&instruction.kind)?;
        }
        let buffers = |slot: SlotId| walk.buffers.get(&slot).copied();
        match &block.terminator.kind {
            TaskTerminatorKind::Goto { target } => {
                walk.block = *target;
                pending.push(walk);
            }
            TaskTerminatorKind::Return { value } if copies_scalar(value, &buffers) => {
                finished.push(walk.path);
            }
            TaskTerminatorKind::Raise { payload: None, .. } => finished.push(walk.path),
            TaskTerminatorKind::TryAllocateBuffer {
                initial,
                value_slot,
                success,
                allocation_error,
            } if copies_payload_scalar(initial, &buffers)
                && match initial {
                    ScalarOperand::Slot(slot) => !walk.is_reserved_slot(slot),
                    _ => true,
                } =>
            {
                let mut failed = walk.clone();
                failed.block = *allocation_error;
                failed.path.choices.push(PathChoice::Allocation(false));
                walk.block = *success;
                walk.path.choices.push(PathChoice::Allocation(true));
                let generation = walk.next_generation;
                walk.next_generation += 1;
                walk.path.facts.push(LivenessFact::Create {
                    task: ROOT_TASK,
                    generation,
                });
                if walk.buffers.insert(*value_slot, generation).is_some() {
                    return Err(outside("rebound buffer slot"));
                }
                pending.extend([failed, walk]);
            }
            TaskTerminatorKind::TryCompute {
                slot,
                operation,
                error_slot,
                success,
                error,
            } if walk.is_scalar_operation(operation)
                && !walk.is_reserved_slot(slot)
                && !walk.is_reserved_slot(error_slot) =>
            {
                let mut failed = walk.clone();
                failed.block = *error;
                failed.path.choices.push(PathChoice::Compute(false));
                walk.block = *success;
                walk.path.choices.push(PathChoice::Compute(true));
                pending.extend([failed, walk]);
            }
            TaskTerminatorKind::TrySpawn {
                worker,
                arguments,
                handle_slot,
                success,
                spawn_error,
                ..
            } => {
                let function = module
                    .functions
                    .get(worker)
                    .ok_or(ShapeBoundary::Worker(*worker))?;
                let shape = worker_paths(*worker, function)?;
                let mut captured = Vec::new();
                let mut lent = Vec::new();
                let mut moved = Vec::new();
                for argument in arguments {
                    captured.push(match argument {
                        ScalarOperand::Loan { slot, .. } => {
                            let generation =
                                buffers(*slot).ok_or(outside("loan of an unbound slot"))?;
                            lent.push(generation);
                            Some(generation)
                        }
                        ScalarOperand::Move(slot) => {
                            let generation =
                                buffers(*slot).ok_or(outside("move of an unbound slot"))?;
                            moved.push(generation);
                            Some(generation)
                        }
                        scalar if copies_scalar(scalar, &buffers) => None,
                        _ => return Err(outside("captured argument")),
                    });
                }
                // The log does not order one creation's moves, so neither does
                // a path.
                moved.sort_unstable();
                let task = walk.next_child;
                let generation = |buffer: WorkerBuffer| {
                    match buffer {
                        WorkerBuffer::Given(position) => captured.get(position).copied().flatten(),
                        WorkerBuffer::Made(ordinal) => buffer_identity(task, ordinal),
                    }
                    .ok_or(ShapeBoundary::Worker(*worker))
                };
                // A failed creation hands nothing over: the slots stay bound,
                // and the creator still holds every generation.
                let mut failed = walk.clone();
                failed.block = *spawn_error;
                failed.path.choices.push(PathChoice::Creation(false));
                walk.block = *success;
                walk.path.choices.push(PathChoice::Creation(true));
                walk.next_child += 1;
                walk.path.facts.push(LivenessFact::Spawn { child: task });
                walk.path
                    .facts
                    .extend(moved.iter().map(|&generation| LivenessFact::Move {
                        child: task,
                        generation,
                    }));
                walk.path
                    .facts
                    .extend(lent.iter().map(|&generation| LivenessFact::Lend {
                        borrower: task,
                        generation,
                    }));
                if walk.handles.contains_key(handle_slot) {
                    return Err(outside("rebound handle slot"));
                }
                pending.push(failed);
                // One path per path of the worker, taken last first, so that
                // the one without a failure is walked first.
                for (path, end) in shape.into_iter().rev() {
                    let mut facts = Vec::new();
                    for &(usage, buffer) in &path.uses {
                        let generation = generation(buffer)?;
                        facts.push(match usage {
                            WorkerUse::Create => LivenessFact::Create { task, generation },
                            WorkerUse::Read => LivenessFact::Access { task, generation },
                            WorkerUse::Write => LivenessFact::Write { task, generation },
                            WorkerUse::Drop => LivenessFact::Destroy { task, generation },
                        });
                    }
                    let end = match end {
                        WorkerEnd::Value(returned) => {
                            WorkerEnd::Value(returned.map(generation).transpose()?)
                        }
                        WorkerEnd::Error(returned) => {
                            WorkerEnd::Error(returned.map(generation).transpose()?)
                        }
                    };
                    let mut taken = walk.clone();
                    taken
                        .path
                        .choices
                        .extend(path.choices.iter().map(|&choice| match choice {
                            WorkerChoice::Allocation(succeeded) => {
                                PathChoice::WorkerAllocation { task, succeeded }
                            }
                            WorkerChoice::Compute(succeeded) => {
                                PathChoice::WorkerCompute { task, succeeded }
                            }
                        }));
                    let child = Child {
                        task,
                        lent: lent.clone(),
                        facts,
                        end,
                    };
                    taken.handles.insert(*handle_slot, child);
                    pending.push(taken);
                }
            }
            // Which edge is taken follows from the child's own path.
            TaskTerminatorKind::TryOutcome {
                result_slot,
                value_slot,
                error_slot,
                success,
                error,
            } => {
                walk.block = match walk.outcomes.get(result_slot).copied() {
                    Some(WorkerEnd::Value(returned)) => {
                        if let Some(generation) = returned
                            && walk.buffers.insert(*value_slot, generation).is_some()
                        {
                            return Err(outside("rebound buffer slot"));
                        }
                        *success
                    }
                    Some(WorkerEnd::Error(returned)) => {
                        if let Some(generation) = returned
                            && walk
                                .error_payloads
                                .insert(*error_slot, generation)
                                .is_some()
                        {
                            return Err(outside("rebound error payload slot"));
                        }
                        *error
                    }
                    None => return Err(outside("unbound outcome slot")),
                };
                pending.push(walk);
            }
            _ => return Err(outside("terminator")),
        }
    }
    // A function that allocates and never runs creates nothing.
    if !finished
        .iter()
        .flat_map(|path| &path.facts)
        .any(|fact| matches!(fact, LivenessFact::Create { .. }))
    {
        return Err(ShapeBoundary::NoGeneration);
    }
    Ok(finished)
}

impl Walk {
    fn step(&mut self, instruction: &TaskInstructionKind) -> Result<(), ShapeBoundary> {
        let outside = |form: &'static str| ShapeBoundary::Entry(form);
        let bound = |slot: &SlotId| {
            self.buffers
                .get(slot)
                .copied()
                .ok_or(outside("unbound buffer slot"))
        };
        match instruction {
            TaskInstructionKind::ReadBuffer { buffer, .. } => {
                let generation = bound(buffer)?;
                self.path.facts.push(LivenessFact::Access {
                    task: ROOT_TASK,
                    generation,
                });
            }
            TaskInstructionKind::WriteBuffer { buffer, value }
                if copies_scalar(value, &|slot| self.buffers.get(&slot)) =>
            {
                let generation = bound(buffer)?;
                self.path.facts.push(LivenessFact::Write {
                    task: ROOT_TASK,
                    generation,
                });
            }
            TaskInstructionKind::DropBuffer { buffer } => {
                let generation = bound(buffer)?;
                self.path.facts.push(LivenessFact::Destroy {
                    task: ROOT_TASK,
                    generation,
                });
            }
            TaskInstructionKind::Join {
                handle,
                outcome_slot,
            } => {
                // The handle stays bound: a second join reaches the checker.
                let child = self
                    .handles
                    .get(handle)
                    .cloned()
                    .ok_or(outside("unbound handle slot"))?;
                let task = child.task;
                self.path.facts.extend(child.facts);
                if let WorkerEnd::Value(Some(generation)) | WorkerEnd::Error(Some(generation)) =
                    child.end
                {
                    // It comes back under the join's name alone: the one it
                    // was moved from stands for nothing now.
                    self.buffers.retain(|_, named| *named != generation);
                    self.path.facts.push(LivenessFact::MoveBack {
                        child: task,
                        generation,
                    });
                }
                if let Some(slot) = outcome_slot
                    && self.outcomes.insert(*slot, child.end).is_some()
                {
                    return Err(outside("rebound outcome slot"));
                }
                self.path.facts.push(LivenessFact::Join { child: task });
                self.path
                    .facts
                    .extend(
                        child
                            .lent
                            .into_iter()
                            .map(|generation| LivenessFact::Return {
                                borrower: task,
                                generation,
                            }),
                    );
            }
            TaskInstructionKind::UnwrapInfallible {
                result_slot,
                value_slot,
            } => match self.outcomes.get(result_slot) {
                Some(&WorkerEnd::Value(Some(generation))) => {
                    if self.buffers.insert(*value_slot, generation).is_some() {
                        return Err(outside("rebound buffer slot"));
                    }
                }
                Some(WorkerEnd::Value(None)) => {}
                Some(WorkerEnd::Error(_)) | None => return Err(outside("unwrapped outcome")),
            },
            TaskInstructionKind::TakeErrorPayload {
                error_slot,
                buffer_slot,
            } => {
                let generation = self
                    .error_payloads
                    .remove(error_slot)
                    .ok_or(outside("unbound error payload slot"))?;
                if self.buffers.insert(*buffer_slot, generation).is_some() {
                    return Err(outside("rebound buffer slot"));
                }
            }
            TaskInstructionKind::Compute { slot, operation }
                if self.is_scalar_operation(operation) && !self.is_reserved_slot(slot) => {}
            TaskInstructionKind::BindScalar { value, .. }
                if copies_scalar(value, &|slot| self.buffers.get(&slot)) => {}
            TaskInstructionKind::EnterScope { .. } | TaskInstructionKind::ExitScope { .. } => {}
            _ => return Err(outside("instruction")),
        }
        Ok(())
    }
}

/// The generations moved into `child`, read from what the child did. The log
/// has no line for a move: a child ends a Buffer's life or returns it only if
/// it owned it, and a child of this shape owns only what it was given and what
/// it created itself. One it was lent, or only read or wrote, counts as no move,
/// so the checker refuses that use as unauthorized.
fn moved_into(events: &[ObservedEvent], child: TaskId) -> BTreeSet<ResourceId> {
    let mut moved = BTreeSet::new();
    let mut otherwise = BTreeSet::new();
    for event in events {
        match event {
            ObservedEvent::Dropped { task, buffer }
            | ObservedEvent::Completed {
                task,
                outcome:
                    ObservedOutcome::Buffer(buffer) | ObservedOutcome::ErrorWithBuffer { buffer, .. },
            } if *task == child => {
                moved.insert(*buffer);
            }
            ObservedEvent::Loaned {
                borrower: task,
                buffer,
            }
            | ObservedEvent::Allocated { task, buffer, .. }
            | ObservedEvent::TypedAllocated { task, buffer, .. }
                if *task == child =>
            {
                otherwise.insert(*buffer);
            }
            _ => {}
        }
    }
    moved.difference(&otherwise).copied().collect()
}

/// Read an observed trace into the alphabet. An event that touches a
/// generation in a way the alphabet cannot say, or a failed join, refuses the
/// whole trace. A refused allocation or creation and a scalar result name no
/// generation and contribute no fact.
///
/// The log does not say who created a task, so a run with nested workers is
/// read as if the root had created them all. A module with one carries no
/// evidence; ask [`LivenessEvidence::path_of`] as well, never these facts alone.
pub fn facts_of_trace(events: &[ObservedEvent]) -> Result<Vec<LivenessFact>, ShapeBoundary> {
    let mut facts = Vec::new();
    for (index, event) in events.iter().enumerate() {
        facts.push(match event {
            ObservedEvent::Allocated { task, buffer, .. }
            | ObservedEvent::TypedAllocated { task, buffer, .. } => LivenessFact::Create {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::Spawned { child, .. } => {
                facts.push(LivenessFact::Spawn { child: *child });
                facts.extend(moved_into(events, *child).into_iter().map(|generation| {
                    LivenessFact::Move {
                        child: *child,
                        generation,
                    }
                }));
                continue;
            }
            ObservedEvent::Loaned { borrower, buffer } => LivenessFact::Lend {
                borrower: *borrower,
                generation: *buffer,
            },
            ObservedEvent::Read { task, buffer, .. }
            | ObservedEvent::TypedRead { task, buffer, .. } => LivenessFact::Access {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::Written { task, buffer, .. }
            | ObservedEvent::TypedWritten { task, buffer, .. } => LivenessFact::Write {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::Completed {
                task,
                outcome:
                    ObservedOutcome::Buffer(buffer) | ObservedOutcome::ErrorWithBuffer { buffer, .. },
            } if *task != ROOT_TASK => LivenessFact::MoveBack {
                child: *task,
                generation: *buffer,
            },
            ObservedEvent::Joined { child } => LivenessFact::Join { child: *child },
            ObservedEvent::Returned { borrower, buffer } => LivenessFact::Return {
                borrower: *borrower,
                generation: *buffer,
            },
            ObservedEvent::Dropped { task, buffer } => LivenessFact::Destroy {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::AllocationFailed { .. } | ObservedEvent::CreationFailed { .. } => {
                continue;
            }
            ObservedEvent::Completed {
                outcome:
                    ObservedOutcome::Unit
                    | ObservedOutcome::I32(_)
                    | ObservedOutcome::Fixed { .. }
                    | ObservedOutcome::Error(_),
                ..
            } => continue,
            ObservedEvent::JoinFailed { .. } | ObservedEvent::Completed { .. } => {
                return Err(ShapeBoundary::ObservedEvent(index));
            }
        });
    }
    Ok(facts)
}

fn is_typed_scalar_label(label: &str) -> bool {
    matches!(
        label,
        "BOOL"
            | "I8"
            | "I16"
            | "I64"
            | "ISIZE"
            | "U8"
            | "U16"
            | "U32"
            | "U64"
            | "USIZE"
            | "F32"
            | "F64"
    )
}

fn is_valid_typed_scalar_value(label: &str, value: &str) -> bool {
    match label {
        "BOOL" => matches!(value, "true" | "false"),
        "U8" | "U16" | "U32" | "U64" | "USIZE" => value.parse::<u64>().is_ok(),
        "I8" | "I16" | "I64" | "ISIZE" => value.parse::<i64>().is_ok(),
        "F32" | "F64" => value == "nan" || value.parse::<u64>().is_ok(),
        _ => false,
    }
}

/// Read a rendered native trace (including typed scalar Buffer payload lines
/// `QCORE_BUFFER_{ALLOC,READ,WRITE} <task> <gen> <TYPE> <value>`) into the
/// liveness fact alphabet. Any line outside the shape (leases, byte accesses,
/// join failures, error-carrying Buffers, records, or malformed lines) refuses
/// the whole trace at its non-empty line index.
pub fn facts_of_rendered_trace(text: &str) -> Result<Vec<LivenessFact>, ShapeBoundary> {
    enum LineEvent {
        Create {
            task: TaskId,
            buffer: ResourceId,
        },
        Read {
            task: TaskId,
            buffer: ResourceId,
        },
        Write {
            task: TaskId,
            buffer: ResourceId,
        },
        Drop {
            task: TaskId,
            buffer: ResourceId,
        },
        Loan {
            borrower: TaskId,
            buffer: ResourceId,
        },
        Return {
            borrower: TaskId,
            buffer: ResourceId,
        },
        Spawn {
            child: TaskId,
        },
        Join {
            child: TaskId,
        },
        MoveBack {
            child: TaskId,
            buffer: ResourceId,
        },
        Skip,
    }

    let parse_u64 = |word: Option<&str>| word.and_then(|s| s.parse::<u64>().ok());
    let parse_i32 = |word: Option<&str>| word.and_then(|s| s.parse::<i32>().ok());
    let parse_payload_tail = |mut rest: std::str::Split<'_, char>| -> bool {
        match (rest.next(), rest.next(), rest.next()) {
            (Some(v), None, None) => parse_i32(Some(v)).is_some(),
            (Some(label), Some(v), None) => {
                is_typed_scalar_label(label) && is_valid_typed_scalar_value(label, v)
            }
            _ => false,
        }
    };

    let mut parsed = Vec::new();
    let mut non_empty_index = 0usize;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let index = non_empty_index;
        non_empty_index += 1;
        let mut words = line.split(' ');
        let tag = words.next().unwrap_or_default();
        let event = match tag {
            "QCORE_BUFFER_ALLOC" => match (parse_u64(words.next()), parse_u64(words.next())) {
                (Some(task), Some(buffer)) if parse_payload_tail(words) => {
                    LineEvent::Create { task, buffer }
                }
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_BUFFER_ALLOC_FAILED" => match (parse_u64(words.next()), words.next()) {
                (Some(_), None) => LineEvent::Skip,
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_BUFFER_READ" => match (parse_u64(words.next()), parse_u64(words.next())) {
                (Some(task), Some(buffer)) if parse_payload_tail(words) => {
                    LineEvent::Read { task, buffer }
                }
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_BUFFER_WRITE" => match (parse_u64(words.next()), parse_u64(words.next())) {
                (Some(task), Some(buffer)) if parse_payload_tail(words) => {
                    LineEvent::Write { task, buffer }
                }
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_BUFFER_DROP" => {
                match (
                    parse_u64(words.next()),
                    parse_u64(words.next()),
                    words.next(),
                ) {
                    (Some(task), Some(buffer), None) => LineEvent::Drop { task, buffer },
                    _ => return Err(ShapeBoundary::ObservedEvent(index)),
                }
            }
            "QCORE_BUFFER_LOAN" => {
                match (
                    parse_u64(words.next()),
                    parse_u64(words.next()),
                    words.next(),
                ) {
                    (Some(borrower), Some(buffer), None) => LineEvent::Loan { borrower, buffer },
                    _ => return Err(ShapeBoundary::ObservedEvent(index)),
                }
            }
            "QCORE_BUFFER_RETURN" => {
                match (
                    parse_u64(words.next()),
                    parse_u64(words.next()),
                    words.next(),
                ) {
                    (Some(borrower), Some(buffer), None) => LineEvent::Return { borrower, buffer },
                    _ => return Err(ShapeBoundary::ObservedEvent(index)),
                }
            }
            "QCORE_TASK_SPAWN" => {
                match (
                    parse_u64(words.next()),
                    parse_u64(words.next()),
                    words.next(),
                ) {
                    (Some(child), Some(_), None) => LineEvent::Spawn { child },
                    _ => return Err(ShapeBoundary::ObservedEvent(index)),
                }
            }
            "QCORE_TASK_CREATE_FAILED" => match (parse_u64(words.next()), words.next()) {
                (Some(_), None) => LineEvent::Skip,
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_TASK_JOIN" => match (parse_u64(words.next()), words.next()) {
                (Some(child), None) => LineEvent::Join { child },
                _ => return Err(ShapeBoundary::ObservedEvent(index)),
            },
            "QCORE_TASK_RESULT" => {
                let Some(task) = parse_u64(words.next()) else {
                    return Err(ShapeBoundary::ObservedEvent(index));
                };
                match words.next() {
                    Some("UNIT") if words.next().is_none() => LineEvent::Skip,
                    Some("I32") if parse_i32(words.next()).is_some() && words.next().is_none() => {
                        LineEvent::Skip
                    }
                    Some("ERROR")
                        if words.next().is_some_and(|t| !t.is_empty())
                            && words.next().is_none() =>
                    {
                        LineEvent::Skip
                    }
                    Some("BUFFER") if task != ROOT_TASK => {
                        match (parse_u64(words.next()), words.next()) {
                            (Some(buffer), None) => LineEvent::MoveBack {
                                child: task,
                                buffer,
                            },
                            _ => return Err(ShapeBoundary::ObservedEvent(index)),
                        }
                    }
                    Some("ERROR_BUFFER") if task != ROOT_TASK => {
                        match (words.next(), parse_u64(words.next()), words.next()) {
                            (Some(tag), Some(buffer), None) if !tag.is_empty() => {
                                LineEvent::MoveBack {
                                    child: task,
                                    buffer,
                                }
                            }
                            _ => return Err(ShapeBoundary::ObservedEvent(index)),
                        }
                    }
                    Some(label)
                        if is_typed_scalar_label(label)
                            && words
                                .next()
                                .is_some_and(|v| is_valid_typed_scalar_value(label, v))
                            && words.next().is_none() =>
                    {
                        LineEvent::Skip
                    }
                    _ => return Err(ShapeBoundary::ObservedEvent(index)),
                }
            }
            _ => return Err(ShapeBoundary::ObservedEvent(index)),
        };
        parsed.push(event);
    }

    let moved_into_child = |child: TaskId| -> BTreeSet<ResourceId> {
        let mut moved = BTreeSet::new();
        let mut otherwise = BTreeSet::new();
        for event in &parsed {
            match *event {
                LineEvent::Drop { task, buffer }
                | LineEvent::MoveBack {
                    child: task,
                    buffer,
                } if task == child => {
                    moved.insert(buffer);
                }
                LineEvent::Loan {
                    borrower: task,
                    buffer,
                }
                | LineEvent::Create { task, buffer }
                    if task == child =>
                {
                    otherwise.insert(buffer);
                }
                _ => {}
            }
        }
        moved.difference(&otherwise).copied().collect()
    };

    let mut facts = Vec::new();
    for event in &parsed {
        match *event {
            LineEvent::Create { task, buffer } => facts.push(LivenessFact::Create {
                task,
                generation: buffer,
            }),
            LineEvent::Read { task, buffer } => facts.push(LivenessFact::Access {
                task,
                generation: buffer,
            }),
            LineEvent::Write { task, buffer } => facts.push(LivenessFact::Write {
                task,
                generation: buffer,
            }),
            LineEvent::Drop { task, buffer } => facts.push(LivenessFact::Destroy {
                task,
                generation: buffer,
            }),
            LineEvent::Loan { borrower, buffer } => facts.push(LivenessFact::Lend {
                borrower,
                generation: buffer,
            }),
            LineEvent::Return { borrower, buffer } => facts.push(LivenessFact::Return {
                borrower,
                generation: buffer,
            }),
            LineEvent::Spawn { child } => {
                facts.push(LivenessFact::Spawn { child });
                facts.extend(
                    moved_into_child(child)
                        .into_iter()
                        .map(|generation| LivenessFact::Move { child, generation }),
                );
            }
            LineEvent::Join { child } => facts.push(LivenessFact::Join { child }),
            LineEvent::MoveBack { child, buffer } => facts.push(LivenessFact::MoveBack {
                child,
                generation: buffer,
            }),
            LineEvent::Skip => {}
        }
    }
    Ok(facts)
}

#[cfg(test)]
#[path = "../tests/unit/generation_liveness.rs"]
mod tests;
