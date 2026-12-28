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
//!   creator's, and each task it is lent to holds one equal positive share,
//!   which authorizes reads. How much authority may be outstanding at once is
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
    TaskInstructionKind, TaskModule, TaskTerminatorKind,
};
use crate::task_trace_relation::{ObservedEvent, ObservedOutcome};
use std::collections::{BTreeMap, BTreeSet};

/// One step in a generation's life. Every variant that names a generation
/// other than `Create` is a use of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LivenessFact {
    /// The creator (always the root task) starts a new generation.
    Create { generation: ResourceId },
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
            Self::Access { task, .. } | Self::Write { task, .. } | Self::Destroy { task, .. } => {
                task
            }
            Self::MoveBack { child, .. } => child,
            Self::Create { .. }
            | Self::Spawn { .. }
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
            LivenessFact::Create { generation } => {
                if !created.insert(generation) {
                    return Err(LivenessRefusal::ReusedGeneration(generation));
                }
                unordered.extend(spawned.iter().map(|&task| (generation, task)));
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
    holders: BTreeMap<u32, BTreeSet<u32>>,
    current: BTreeMap<ResourceId, Phase>,
    /// The phase each borrower was lent. Its reads stay in that phase.
    lent: BTreeMap<(TaskId, ResourceId), u32>,
    /// The last identity given to a phase after a generation's first.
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
    fn open(&mut self, id: u32, generation: ResourceId) -> Phase {
        let phase = Phase {
            id,
            written: false,
            lent: false,
            returned: false,
        };
        self.generation_of.insert(id, generation);
        // The root task is 0 in both vocabularies.
        self.holders.insert(id, BTreeSet::from([0]));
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
        self.last = self
            .last
            .checked_add(1)
            .ok_or(LivenessRefusal::IdentityOutOfRange)?;
        Ok(self.open(self.last, generation))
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
        if let LivenessFact::Create { generation } = *fact {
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
            LivenessFact::Create { generation } => {
                phases.open(narrow(generation)?, generation);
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
        program.initial_custody.insert(resource, 0);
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
/// A generation's first phase carries the generation's own number, and one
/// that is never written or moved has no other. A certificate's `destroyed_resources`
/// are these phases: all but a generation's last ended without ending it.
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
    /// A spawned worker is not a single block of reads, and of writes and
    /// drops of what was moved into it.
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

/// What a worker inside the shape does with its Buffer parameters, each named
/// by its position.
struct WorkerShape {
    uses: Vec<(WorkerUse, usize)>,
    /// The parameter it returns, if its result is a Buffer.
    returns: Option<usize>,
}

#[derive(Clone, Copy)]
enum WorkerUse {
    Read,
    Write,
    Drop,
}

/// A worker inside the shape: scalar parameters, `i32` read loans and owned
/// `i32` Buffers, no errors, one block that reads, writes and drops its
/// parameters and returns a scalar or an owned one.
fn worker_shape(function: &TaskFunction) -> Option<WorkerShape> {
    let scalar = |ty: &ScalarType| {
        matches!(
            ty,
            ScalarType::Unit | ScalarType::I32 | ScalarType::Fixed(_)
        )
    };
    let owned = |ty: &ScalarType| *ty == ScalarType::OWNED_BUFFER;
    let held = |ty: &ScalarType| owned(ty) || *ty == ScalarType::READ_LOAN;
    if !function.errors.is_empty()
        || function.blocks.len() != 1
        || !(scalar(&function.result) || owned(&function.result))
        || !function
            .parameters
            .iter()
            .all(|(_, ty)| scalar(ty) || held(ty))
    {
        return None;
    }
    let buffer = |slot: SlotId| {
        function
            .parameters
            .iter()
            .position(|(name, ty)| *name == slot && held(ty))
    };
    let block = function.blocks.get(&function.entry)?;
    let mut uses = Vec::new();
    for instruction in &block.instructions {
        uses.push(match &instruction.kind {
            TaskInstructionKind::ReadBuffer { buffer: slot, .. } => {
                (WorkerUse::Read, buffer(*slot)?)
            }
            TaskInstructionKind::WriteBuffer {
                buffer: slot,
                value,
            } if copies_scalar(value, &buffer) => (WorkerUse::Write, buffer(*slot)?),
            TaskInstructionKind::DropBuffer { buffer: slot } => (WorkerUse::Drop, buffer(*slot)?),
            TaskInstructionKind::BindScalar { value, .. } if copies_scalar(value, &buffer) => {
                continue;
            }
            _ => return None,
        });
    }
    let returns = match &block.terminator.kind {
        TaskTerminatorKind::Return {
            value: ScalarOperand::Move(slot),
        } if owned(&function.result) => Some(buffer(*slot)?),
        TaskTerminatorKind::Return { value }
            if scalar(&function.result) && copies_scalar(value, &buffer) =>
        {
            None
        }
        _ => return None,
    };
    Some(WorkerShape { uses, returns })
}

/// A scalar operand that does not name a Buffer binding.
fn copies_scalar<T>(value: &ScalarOperand, buffer: &impl Fn(SlotId) -> Option<T>) -> bool {
    match value {
        ScalarOperand::Unit | ScalarOperand::I32(_) | ScalarOperand::Fixed { .. } => true,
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
    returns: Option<ResourceId>,
}

#[derive(Clone)]
struct Walk {
    block: BlockId,
    visited: BTreeSet<BlockId>,
    path: LivenessPath,
    /// Slot to generation. An entry outlives its generation on purpose.
    buffers: BTreeMap<SlotId, ResourceId>,
    handles: BTreeMap<SlotId, Child>,
    /// Join outcome slot to the generation it carries.
    outcomes: BTreeMap<SlotId, ResourceId>,
    next_generation: ResourceId,
    next_child: TaskId,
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
    if !entry.blocks.values().any(|block| {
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
                initial: ScalarOperand::I32(_),
                value_slot,
                success,
                allocation_error,
            } => {
                let mut failed = walk.clone();
                failed.block = *allocation_error;
                failed.path.choices.push(PathChoice::Allocation(false));
                walk.block = *success;
                walk.path.choices.push(PathChoice::Allocation(true));
                let generation = walk.next_generation;
                walk.next_generation += 1;
                walk.path.facts.push(LivenessFact::Create { generation });
                if walk.buffers.insert(*value_slot, generation).is_some() {
                    return Err(outside("rebound buffer slot"));
                }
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
                let shape = module
                    .functions
                    .get(worker)
                    .and_then(worker_shape)
                    .ok_or(ShapeBoundary::Worker(*worker))?;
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
                let generation = |position: usize| {
                    captured
                        .get(position)
                        .copied()
                        .flatten()
                        .ok_or(ShapeBoundary::Worker(*worker))
                };
                let task = walk.next_child;
                let mut facts = Vec::new();
                for &(usage, position) in &shape.uses {
                    let generation = generation(position)?;
                    facts.push(match usage {
                        WorkerUse::Read => LivenessFact::Access { task, generation },
                        WorkerUse::Write => LivenessFact::Write { task, generation },
                        WorkerUse::Drop => LivenessFact::Destroy { task, generation },
                    });
                }
                let returns = shape.returns.map(generation).transpose()?;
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
                let child = Child {
                    task,
                    lent,
                    facts,
                    returns,
                };
                if walk.handles.insert(*handle_slot, child).is_some() {
                    return Err(outside("rebound handle slot"));
                }
                pending.extend([failed, walk]);
            }
            _ => return Err(outside("terminator")),
        }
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
                if let Some(generation) = child.returns {
                    // It comes back under the join's name alone: the one it
                    // was moved from stands for nothing now.
                    self.buffers.retain(|_, named| *named != generation);
                    self.path.facts.push(LivenessFact::MoveBack {
                        child: task,
                        generation,
                    });
                    if let Some(slot) = outcome_slot
                        && self.outcomes.insert(*slot, generation).is_some()
                    {
                        return Err(outside("rebound outcome slot"));
                    }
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
            } => {
                if let Some(&generation) = self.outcomes.get(result_slot)
                    && self.buffers.insert(*value_slot, generation).is_some()
                {
                    return Err(outside("rebound buffer slot"));
                }
            }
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
/// it owned it, and a child of this shape owns only what it was given. One it
/// was lent, or only read or wrote, counts as no move, so the checker refuses
/// that use as unauthorized.
fn moved_into(events: &[ObservedEvent], child: TaskId) -> BTreeSet<ResourceId> {
    let mut moved = BTreeSet::new();
    let mut lent = BTreeSet::new();
    for event in events {
        match event {
            ObservedEvent::Dropped { task, buffer }
            | ObservedEvent::Completed {
                task,
                outcome: ObservedOutcome::Buffer(buffer),
            } if *task == child => {
                moved.insert(*buffer);
            }
            ObservedEvent::Loaned { borrower, buffer } if *borrower == child => {
                lent.insert(*buffer);
            }
            _ => {}
        }
    }
    moved.difference(&lent).copied().collect()
}

/// Read an observed trace into the alphabet. An event that touches a
/// generation in a way the alphabet cannot say, or a failed join, refuses the
/// whole trace. A refused allocation or creation and a scalar result name no
/// generation and contribute no fact.
pub fn facts_of_trace(events: &[ObservedEvent]) -> Result<Vec<LivenessFact>, ShapeBoundary> {
    let mut facts = Vec::new();
    for (index, event) in events.iter().enumerate() {
        facts.push(match event {
            ObservedEvent::Allocated {
                task: ROOT_TASK,
                buffer,
                ..
            } => LivenessFact::Create {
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
            ObservedEvent::Read { task, buffer, .. } => LivenessFact::Access {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::Written { task, buffer, .. } => LivenessFact::Write {
                task: *task,
                generation: *buffer,
            },
            ObservedEvent::Completed {
                task,
                outcome: ObservedOutcome::Buffer(buffer),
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
            ObservedEvent::Allocated { .. }
            | ObservedEvent::JoinFailed { .. }
            | ObservedEvent::Completed { .. } => return Err(ShapeBoundary::ObservedEvent(index)),
        });
    }
    Ok(facts)
}

#[cfg(test)]
#[path = "../tests/unit/generation_liveness.rs"]
mod tests;
