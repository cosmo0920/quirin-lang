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

//! `source.task-mutex.v1` without the turn protocol (card
//! `MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION`).
//!
//! [`crate::task_mutex_c_emit`] publishes one certificate per path under two
//! child placements and emits a program that realises one of them. A program
//! whose tasks run together realises other orders, so this module emits it
//! only after checking those orders too.
//!
//! # Which interleavings are covered
//!
//! Take one checked path. Each task has the events the path gives it, in that
//! order. An **interleaving** is any merge of those sequences in which
//!
//! * a child performs nothing before its `Spawn`;
//! * a `Lock` is performed only while no guard holds the generation;
//! * a `Join` is performed only after the child's `Complete`.
//!
//! [`covered_interleavings`] establishes, for the normal path and for the
//! failure path of every fallible site, that [`check_task_mutex_share`] admits
//! each of them. There are two grounds, and [`Ground`] says which one a path
//! has:
//!
//! * [`check_discipline`] admits the path. `QCore.TaskMutexAdmission`'s
//!   `everyOrderOfADisciplinedPathIsAdmitted` then covers every interleaving,
//!   for a path of any size. The enumeration is still run when it fits in
//!   [`MAX_INTERLEAVINGS`], as an independent check of the same statement, and
//!   a disagreement refuses the program.
//! * The enumeration alone, for a path the discipline refuses. Each
//!   interleaving is checked; a refused one, a point at which no task can
//!   continue, or more than [`MAX_INTERLEAVINGS`] refuse the program. The Lean
//!   twin is `QCore.TaskMutexInterleaving`: `everyInterleavingIsExplored` says
//!   that no interleaving is missed, so `everyInterleavingIsAdmitted`.
//!
//! [`emit_task_mutex_disciplined_c11`] accepts the first ground only.
//!
//! # What that does not say
//!
//! It is a statement about event orders. That the C program
//! performs only those orders is a premise: C11 gives a program whose
//! conflicting accesses are ordered by its mutexes, creations and joins an
//! interleaving semantics, and each statement is taken to perform the event it
//! is rendered from. A task waiting for a mutex performs no event, so waiting
//! time, fairness and spurious failure are outside the model. A native run
//! shows one schedule on one host; [`realised_interleaving`] says which.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::mutex_invariant::{GuardId, MutexId};
use crate::scoped_tasks::ROOT_TASK;
use crate::task_mutex_c_emit::{
    TaskMutexEmissionRefusal, TaskMutexOutcome, TaskMutexProgram, emit_without_turns,
    observed_line, plan, refused_line, result_line,
};
use crate::task_mutex_discipline::{DisciplineRefusal, check_discipline};
use crate::task_mutex_share::{
    ComposedEvent, ComposedTask, TaskMutexShareCertificate, TaskMutexShareRefusal,
    check_task_mutex_share,
};

const ROOT: ComposedTask = ROOT_TASK as ComposedTask;

/// The most interleavings that are enumerated for one program, over all its
/// paths. Each is checked on its own, so the bound is on checking time. A path
/// that does not fit in what is left of it is not enumerated: the discipline
/// covers it, or the program is refused.
pub const MAX_INTERLEAVINGS: usize = 20_000;

/// The interleavings of one path, enumerated and every one admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enumerated {
    pub interleavings: usize,
    /// How many of them pass a point at which a task's next event is a `Lock`
    /// of a generation another task holds.
    pub contended: usize,
    /// How many reaches by a sharer their certificates record, over all of
    /// them: each interleaving's certificate lists its own.
    pub mediated_reaches: usize,
}

/// Why every interleaving of a path is admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The path passes [`check_discipline`]. `cross_check` is the enumeration
    /// that agreed, or `None` when the path has more interleavings than were
    /// left to enumerate.
    Discipline { cross_check: Option<Enumerated> },
    /// The discipline refuses the path and the enumeration admits it.
    Enumeration {
        enumerated: Enumerated,
        undisciplined: DisciplineRefusal,
    },
}

/// One path and the ground on which its interleavings are covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathCoverage {
    pub outcome: TaskMutexOutcome,
    /// The checked events of the path.
    pub events: usize,
    pub ground: Ground,
}

impl PathCoverage {
    /// The enumeration, when it was run.
    #[must_use]
    pub const fn enumerated(&self) -> Option<Enumerated> {
        match self.ground {
            Ground::Discipline { cross_check } => cross_check,
            Ground::Enumeration { enumerated, .. } => Some(enumerated),
        }
    }
}

impl fmt::Display for PathCoverage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} event(s), ", self.outcome, self.events)?;
        match self.ground {
            Ground::Discipline { .. } => f.write_str("disciplined; ")?,
            Ground::Enumeration { .. } => f.write_str("not disciplined; ")?,
        }
        match self.enumerated() {
            Some(enumerated) => write!(
                f,
                "{} interleaving(s) enumerated and admitted",
                enumerated.interleavings
            ),
            None => f.write_str("interleavings not enumerated"),
        }
    }
}

/// Why no concurrent program is emitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterleavingRefusal {
    /// The serial backend's own gate: the certificates or the shape.
    Program(TaskMutexEmissionRefusal),
    /// The caller accepts the discipline only, and it does not hold.
    Undisciplined {
        outcome: TaskMutexOutcome,
        refusal: DisciplineRefusal,
    },
    /// The discipline does not hold, and there are more interleavings than
    /// [`MAX_INTERLEAVINGS`].
    OverBound {
        outcome: TaskMutexOutcome,
        bound: usize,
        undisciplined: DisciplineRefusal,
    },
    /// After `performed`, work remains and no task can perform its next event.
    Stuck {
        outcome: TaskMutexOutcome,
        performed: Vec<ComposedEvent>,
    },
    /// The composed check refuses this interleaving.
    Refused {
        outcome: TaskMutexOutcome,
        interleaving: Vec<ComposedEvent>,
        refusal: TaskMutexShareRefusal,
    },
}

/// The concurrent program and the coverage of the interleavings it allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConcurrentEmission {
    pub c_source: String,
    pub coverage: Vec<PathCoverage>,
}

/// What orders the tasks. Lean twin: `QCore.TaskMutexInterleaving.Sync`.
#[derive(Clone, Debug)]
struct Sync {
    held: BTreeMap<MutexId, GuardId>,
    started: BTreeSet<ComposedTask>,
    completed: BTreeSet<ComposedTask>,
}

impl Sync {
    fn new() -> Self {
        Self {
            held: BTreeMap::new(),
            started: BTreeSet::from([ROOT]),
            completed: BTreeSet::new(),
        }
    }

    /// Whether the event's task can perform it now. Lean twin: `enabled`.
    fn enabled(&self, event: &ComposedEvent) -> bool {
        self.started.contains(&event.actor())
            && match event {
                ComposedEvent::Lock { mutex, .. } => !self.held.contains_key(mutex),
                ComposedEvent::Join { child, .. } => self.completed.contains(child),
                _ => true,
            }
    }

    /// Whether the event's task has started and waits for a held generation.
    fn waits(&self, event: &ComposedEvent) -> bool {
        self.started.contains(&event.actor())
            && matches!(event, ComposedEvent::Lock { mutex, .. } if self.held.contains_key(mutex))
    }

    /// Lean twin: `advance`.
    fn advance(&mut self, event: &ComposedEvent) {
        match event {
            ComposedEvent::Lock { mutex, guard, .. } => {
                self.held.insert(*mutex, *guard);
            }
            ComposedEvent::Unlock { guard, .. } => self.held.retain(|_, held| held != guard),
            ComposedEvent::Spawn { child, .. } => {
                self.started.insert(*child);
            }
            ComposedEvent::Complete { child } => {
                self.completed.insert(*child);
            }
            _ => {}
        }
    }
}

/// Each task's own events, in order, with their positions in `trace`.
type Threads<'a> = Vec<Vec<(usize, &'a ComposedEvent)>>;

/// Lean twin: `threadsOf`.
fn threads(trace: &[ComposedEvent]) -> Threads<'_> {
    let mut order: Vec<ComposedTask> = Vec::new();
    let mut threads: Threads<'_> = Vec::new();
    for (index, event) in trace.iter().enumerate() {
        let actor = event.actor();
        let position = order
            .iter()
            .position(|task| *task == actor)
            .unwrap_or_else(|| {
                order.push(actor);
                threads.push(Vec::new());
                order.len() - 1
            });
        threads[position].push((index, event));
    }
    threads
}

/// One exploration's position.
struct Explorer<'a, F> {
    threads: Threads<'a>,
    next: Vec<usize>,
    performed: Vec<ComposedEvent>,
    remaining: usize,
    visit: F,
}

impl<F, E> Explorer<'_, F>
where
    F: FnMut(&[ComposedEvent], Reached) -> Result<(), E>,
{
    fn explore(&mut self, sync: &Sync, contended: bool) -> Result<(), E> {
        if self.remaining == 0 {
            return (self.visit)(&self.performed, Reached::End { contended });
        }
        let heads: Vec<(usize, &ComposedEvent)> = self
            .threads
            .iter()
            .zip(&self.next)
            .enumerate()
            .filter_map(|(thread, (events, next))| events.get(*next).map(|(_, e)| (thread, *e)))
            .collect();
        let contended = contended || heads.iter().any(|(_, event)| sync.waits(event));
        let mut moved = false;
        for (thread, event) in heads {
            if !sync.enabled(event) {
                continue;
            }
            moved = true;
            let mut after = sync.clone();
            after.advance(event);
            self.performed.push(event.clone());
            self.next[thread] += 1;
            self.remaining -= 1;
            self.explore(&after, contended)?;
            self.remaining += 1;
            self.next[thread] -= 1;
            self.performed.pop();
        }
        if moved {
            Ok(())
        } else {
            (self.visit)(&self.performed, Reached::Stuck)
        }
    }
}

/// Where an exploration stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    End { contended: bool },
    Stuck,
}

/// Visit every interleaving of `trace`, and every point at which none can
/// continue. Lean twin: `explore` and `neverStuck`.
pub(crate) fn for_each_interleaving<E>(
    trace: &[ComposedEvent],
    visit: impl FnMut(&[ComposedEvent], Reached) -> Result<(), E>,
) -> Result<(), E> {
    let threads = threads(trace);
    Explorer {
        next: vec![0; threads.len()],
        threads,
        performed: Vec::with_capacity(trace.len()),
        remaining: trace.len(),
        visit,
    }
    .explore(&Sync::new(), false)
}

/// Every interleaving of `trace`, or `None` when one is stuck or there are
/// more than `bound`.
#[must_use]
pub fn interleavings(trace: &[ComposedEvent], bound: usize) -> Option<Vec<Vec<ComposedEvent>>> {
    let mut all = Vec::new();
    for_each_interleaving(trace, |performed, reached| {
        if reached == Reached::Stuck || all.len() == bound {
            return Err(());
        }
        all.push(performed.to_vec());
        Ok(())
    })
    .ok()?;
    Some(all)
}

/// The program's paths: the normal exit and each fallible site's failure.
fn paths(program: &TaskMutexProgram) -> impl Iterator<Item = (TaskMutexOutcome, &[ComposedEvent])> {
    std::iter::once((TaskMutexOutcome::Normal, program.normal.events.as_slice())).chain(
        program
            .failures
            .iter()
            .enumerate()
            .map(|(site, trace)| (TaskMutexOutcome::SiteFails(site), trace.events.as_slice())),
    )
}

/// Establish that every interleaving of every path is admitted, or refuse the
/// program.
pub fn covered_interleavings(
    program: &TaskMutexProgram,
) -> Result<Vec<PathCoverage>, InterleavingRefusal> {
    covered_within(program, MAX_INTERLEAVINGS, check_task_mutex_share)
}

fn covered_within(
    program: &TaskMutexProgram,
    bound: usize,
    check: impl Fn(&[ComposedEvent]) -> Result<TaskMutexShareCertificate, TaskMutexShareRefusal>,
) -> Result<Vec<PathCoverage>, InterleavingRefusal> {
    plan(program).map_err(InterleavingRefusal::Program)?;
    let mut left = bound;
    let mut coverage = Vec::new();
    for (outcome, trace) in paths(program) {
        let enumerated = enumerated_within(outcome, trace, left, &check)?;
        left -= enumerated.map_or(0, |enumerated| enumerated.interleavings);
        let ground = match (check_discipline(trace), enumerated) {
            (Ok(()), cross_check) => Ground::Discipline { cross_check },
            (Err(undisciplined), Some(enumerated)) => Ground::Enumeration {
                enumerated,
                undisciplined,
            },
            (Err(undisciplined), None) => {
                return Err(InterleavingRefusal::OverBound {
                    outcome,
                    bound,
                    undisciplined,
                });
            }
        };
        coverage.push(PathCoverage {
            outcome,
            events: trace.len(),
            ground,
        });
    }
    Ok(coverage)
}

/// Check every interleaving of one path, or `None` when there are more than
/// `bound`. A stuck or refused one refuses the program, whatever the
/// discipline says of the path.
fn enumerated_within(
    outcome: TaskMutexOutcome,
    trace: &[ComposedEvent],
    bound: usize,
    check: &impl Fn(&[ComposedEvent]) -> Result<TaskMutexShareCertificate, TaskMutexShareRefusal>,
) -> Result<Option<Enumerated>, InterleavingRefusal> {
    // Counted first, so that no interleaving is checked of a path that has too
    // many.
    let mut total = 0usize;
    let counted = for_each_interleaving(trace, |performed, reached| {
        if reached == Reached::Stuck {
            return Err(Some(performed.to_vec()));
        }
        total += 1;
        if total > bound { Err(None) } else { Ok(()) }
    });
    match counted {
        Ok(()) => {}
        Err(None) => return Ok(None),
        Err(Some(performed)) => return Err(InterleavingRefusal::Stuck { outcome, performed }),
    }
    let mut enumerated = Enumerated {
        interleavings: 0,
        contended: 0,
        mediated_reaches: 0,
    };
    for_each_interleaving(trace, |interleaving, reached| {
        let certificate = check(interleaving).map_err(|refusal| InterleavingRefusal::Refused {
            outcome,
            interleaving: interleaving.to_vec(),
            refusal,
        })?;
        enumerated.interleavings += 1;
        enumerated.mediated_reaches += certificate.mediated_reaches.len();
        enumerated.contended += usize::from(reached == Reached::End { contended: true });
        Ok(())
    })?;
    Ok(Some(enumerated))
}

/// Emit the program whose tasks run together, or refuse. The serial program of
/// [`crate::task_mutex_c_emit::emit_task_mutex_c11`] is not affected.
pub fn emit_task_mutex_concurrent_c11(
    program: &TaskMutexProgram,
) -> Result<ConcurrentEmission, InterleavingRefusal> {
    let coverage = covered_interleavings(program)?;
    let enumerated = coverage.iter().all(|path| path.enumerated().is_some());
    let c_source = emit_without_turns(program, enumerated).map_err(InterleavingRefusal::Program)?;
    Ok(ConcurrentEmission { c_source, coverage })
}

/// The same emission for a program every path of which passes
/// [`check_discipline`]; any other is refused with the premise that fails. The
/// compile option for concurrent tasks uses this one.
pub fn emit_task_mutex_disciplined_c11(
    program: &TaskMutexProgram,
) -> Result<ConcurrentEmission, InterleavingRefusal> {
    plan(program).map_err(InterleavingRefusal::Program)?;
    require_discipline(program)?;
    emit_task_mutex_concurrent_c11(program)
}

/// Every path passes [`check_discipline`]. A failure path that `plan` admits is
/// a prefix of the normal one and its release, so today the normal path decides;
/// this does not rely on it.
fn require_discipline(program: &TaskMutexProgram) -> Result<(), InterleavingRefusal> {
    for (outcome, trace) in paths(program) {
        check_discipline(trace)
            .map_err(|refusal| InterleavingRefusal::Undisciplined { outcome, refusal })?;
    }
    Ok(())
}

/// Why a run's lines are not one of the program's interleavings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnrealisedRun {
    Program(TaskMutexEmissionRefusal),
    /// No task's next event logs the line at this index in the state the
    /// earlier lines leave, or the synchronization does not allow it there.
    Line {
        line: usize,
    },
    /// The run stopped before its path did.
    Unfinished,
}

/// One thing a task does next: a checked event, or a line about the run.
enum Step<'a> {
    Event(usize, &'a ComposedEvent),
    Line(String),
}

/// The interleaving of `outcome`'s path that a run of the concurrent program
/// logged, with every value a read or write logged required to be the value
/// that interleaving gives it.
///
/// One order is not the log's own: a creation is logged after the thread
/// exists, so the child's first lines may come before it. The creation is
/// placed where the child's first line shows that it had happened.
pub fn realised_interleaving(
    program: &TaskMutexProgram,
    outcome: TaskMutexOutcome,
    lines: &[String],
) -> Result<Vec<ComposedEvent>, UnrealisedRun> {
    let plan = plan(program).map_err(UnrealisedRun::Program)?;
    let missing = |site| UnrealisedRun::Program(TaskMutexEmissionRefusal::NoSuchSite { site });
    let (trace, failing) = match outcome {
        TaskMutexOutcome::Normal => (&program.normal.events, None),
        TaskMutexOutcome::SiteFails(site) => (
            &program.failures.get(site).ok_or(missing(site))?.events,
            Some(*plan.sites.get(site).ok_or(missing(site))?),
        ),
    };
    let failed = failing.map(|index| &program.normal.events[index]);
    let mut steps: Vec<Vec<Step<'_>>> = threads(trace)
        .into_iter()
        .map(|events| {
            events
                .into_iter()
                .map(|(index, event)| Step::Event(index, event))
                .collect()
        })
        .collect();
    // The creator's thread is first: only it can perform a path's first event.
    if steps.is_empty() {
        steps.push(Vec::new());
    }
    if let (Some(index), Some(operation)) = (failing, failed) {
        let at = steps[0]
            .iter()
            .position(|step| matches!(step, Step::Event(own, _) if *own >= index))
            .unwrap_or(steps[0].len());
        steps[0].insert(at, Step::Line(refused_line(operation)));
    }
    steps[0].push(Step::Line(result_line(program, failed)));

    let mut next = vec![0usize; steps.len()];
    let mut sync = Sync::new();
    let mut payloads = BTreeMap::new();
    let mut realised = Vec::with_capacity(trace.len());
    // Lines of creations already placed.
    let mut owed: Option<String> = None;
    'lines: for (at, line) in lines.iter().enumerate() {
        // A scope logs nothing: the creator enters or exits it as soon as its
        // own order allows.
        while let Some(Step::Event(_, event)) = steps[0].get(next[0])
            && matches!(
                event,
                ComposedEvent::EnterScope { .. } | ComposedEvent::ExitScope { .. }
            )
        {
            realised.push((*event).clone());
            next[0] += 1;
        }
        if owed.as_ref() == Some(line) {
            owed = None;
            continue;
        }
        // While a creation's own line is owed, the creator logs nothing else.
        for thread in usize::from(owed.is_some())..steps.len() {
            let mut after = payloads.clone();
            match steps[thread].get(next[thread]) {
                Some(Step::Line(own)) if own == line => {}
                Some(Step::Event(index, event))
                    if observed_line(program, *index, event, &mut after).as_ref() == Some(line) =>
                {
                    if !sync.started.contains(&event.actor()) {
                        // The creator's next event must be this child's
                        // creation, whose own line is still to come.
                        match steps[0].get(next[0]) {
                            Some(Step::Event(
                                own,
                                creation @ ComposedEvent::Spawn { child, .. },
                            )) if owed.is_none() && *child == event.actor() => {
                                owed = observed_line(program, *own, creation, &mut after);
                                sync.advance(creation);
                                realised.push((*creation).clone());
                                next[0] += 1;
                            }
                            _ => continue,
                        }
                    }
                    if !sync.enabled(event) {
                        return Err(UnrealisedRun::Line { line: at });
                    }
                    sync.advance(event);
                    realised.push((*event).clone());
                    payloads = after;
                }
                _ => continue,
            }
            next[thread] += 1;
            continue 'lines;
        }
        return Err(UnrealisedRun::Line { line: at });
    }
    if owed.is_some() || next.iter().zip(&steps).any(|(next, own)| *next < own.len()) {
        return Err(UnrealisedRun::Unfinished);
    }
    Ok(realised)
}

#[cfg(test)]
#[path = "../tests/unit/task_mutex_interleaving.rs"]
mod tests;
