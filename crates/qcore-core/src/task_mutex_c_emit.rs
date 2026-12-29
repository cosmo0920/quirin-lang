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

//! Native C11 backend and reference execution for the task route's
//! `own<Buffer>` shared under a checked mutex (`source.task-mutex.v1`, card
//! `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`).
//!
//! # What is rendered
//!
//! The input is one normal-exit [`ComposedEvent`] trace, with every child's
//! body placed immediately after its spawn, and one trace per fallible site
//! (each allocation and each spawn) for the path on which that site fails.
//! [`plan`] refuses unless every trace's certificate rechecks
//! ([`recheck_task_mutex_share_certificate`]) and the traces have the one
//! shape rendered here:
//!
//! * the fallible sites are exactly the `Acquire`s and `Spawn`s of the normal
//!   trace, in order, one failure trace each;
//! * a child's events are contiguous: `Spawn`, the child's own critical
//!   sections and reaches, its `Complete`; every other event is the creator's;
//! * a failure trace is the normal trace up to its site, followed by the
//!   creator's release only (`Join`, `Unprotect`, `Drop`, `ExitScope`).
//!
//! So each branch of the emitted program is a checked trace, event for event
//! (`QCore.TaskMutexEmission.everyExecutionIsACheckedTrace`).
//!
//! # The realised order
//!
//! Each child is a real C11 thread that acquires and releases the generation
//! itself, through the same `mtx_t` the creator uses. The program realises the
//! **checked** order and no other: after creating a child the creator waits
//! until the child has completed (`qcore_turn_await`), and it reclaims the
//! thread with a real join where the trace joins. A program that let the two
//! run together could realise an interleaving no checker saw. This backend is
//! therefore evidence about acquisition and release pairing, allocation
//! lifetime and the release order of every failure edge, on the hosts it is
//! run on. It is **not** evidence about contention, about any other schedule
//! or about the C memory model — the decision `mutex_c_emit` records for the
//! mutex route, kept here. [`crate::task_mutex_interleaving`] renders the same
//! traces without the turn protocol, and only when it has checked every
//! interleaving that program allows.
//!
//! # Values
//!
//! The checked model has no payload values. The Buffer holds the `i32` its
//! `qcore_buffer_new(INT)` names; a source `write` may name an explicit `i32`
//! literal (`write NAME [with GUARD] = INT;`), recorded in
//! [`TaskMutexProgram::writes`] by its index in the normal trace, or omit it
//! and store the fixed fill derived from the event's position
//! ([`fill_value`]). Both the serial and concurrent C11 programs and
//! [`interpret_task_mutex`] use [`write_value`].
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};

use crate::c_program::{self, Fragment, Section};
use crate::mutex_invariant::{GuardId, MutexId};
use crate::scalar_types::c_i32_constant;
use crate::scoped_tasks::ROOT_TASK;
use crate::task_mutex_share::{
    BufferAccess, BufferId, ComposedEvent, ComposedTask, TaskMutexShareCertificate,
    TaskMutexShareRecheckError, recheck_task_mutex_share_certificate,
};

const ROOT: ComposedTask = ROOT_TASK as ComposedTask;

/// One checked trace and the certificate published for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertifiedTrace {
    pub events: Vec<ComposedEvent>,
    pub certificate: TaskMutexShareCertificate,
}

/// Everything the backend renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMutexProgram {
    /// The normal exit, children placed after their spawns.
    pub normal: CertifiedTrace,
    /// The failure path of each fallible site, in source order.
    pub failures: Vec<CertifiedTrace>,
    /// The value each Buffer is allocated with.
    pub initial: BTreeMap<BufferId, i32>,
    /// Explicit source-spelled `i32` values for `Access { Write }` events,
    /// keyed by event index in `normal.events` (which equals the index in any
    /// failure trace prefix that contains that write). Writes absent from this
    /// map fall back to [`fill_value`].
    pub writes: BTreeMap<usize, i32>,
    /// The entry's `i32` result, or `None` for a `unit` entry.
    pub result: Option<i32>,
}

/// Which of the program's paths an execution takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskMutexOutcome {
    Normal,
    /// The fallible site with this index (source order) fails.
    SiteFails(usize),
}

impl fmt::Display for TaskMutexOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Normal => f.write_str("the normal path"),
            Self::SiteFails(site) => {
                write!(f, "the path on which fallible operation {} fails", site + 1)
            }
        }
    }
}

/// One line per observable event. The reference execution and the emitted
/// program must produce identical sequences.
pub type TaskMutexObservation = Vec<String>;

/// Why the backend refused. There is no partial rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskMutexEmissionRefusal {
    /// A trace's certificate does not recheck. `None` is the normal trace,
    /// `Some(site)` that site's failure trace.
    Unchecked {
        site: Option<usize>,
        error: TaskMutexShareRecheckError,
    },
    /// The failure traces are not one per fallible site.
    FailurePathCount { sites: usize, failures: usize },
    /// An event of the normal trace outside the rendered shape.
    OutsideShape { event: usize },
    /// The failure trace of `site` leaves the normal trace's prefix, or does
    /// something other than release after it.
    FailurePathShape { site: usize },
    /// An allocated Buffer with no initial value, or one allocated twice.
    InitialValue { buffer: BufferId },
    /// An explicit write value whose index does not name a `Write` event of
    /// the normal trace.
    WriteValue { event: usize },
    /// The requested outcome names no fallible site.
    NoSuchSite { site: usize },
}

/// One child's part of the normal trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildSegment {
    pub child: ComposedTask,
    pub spawn: usize,
    pub complete: usize,
}

/// The admitted rendering plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMutexPlan {
    /// The index in the normal trace of each fallible site.
    pub sites: Vec<usize>,
    pub children: Vec<ChildSegment>,
}

/// The value a write at `index` of the normal trace stores when no source
/// value was spelled, identical in both executions. Based at 1000 so that a
/// small allocation literal (CT46's is 7) is not also a fill, which would hide
/// a dropped store.
#[must_use]
pub const fn fill_value(index: usize) -> i32 {
    1000 + (index % 251) as i32
}

/// The value a write at `index` of the normal trace stores: the source-spelled
/// value in [`TaskMutexProgram::writes`] when present, or [`fill_value`].
#[must_use]
pub fn write_value(program: &TaskMutexProgram, index: usize) -> i32 {
    program
        .writes
        .get(&index)
        .copied()
        .unwrap_or_else(|| fill_value(index))
}

/// A child's own event: a critical section's or a reach.
const fn child_event(event: &ComposedEvent) -> bool {
    matches!(
        event,
        ComposedEvent::Lock { .. }
            | ComposedEvent::OpenInvariant { .. }
            | ComposedEvent::CloseInvariant { .. }
            | ComposedEvent::Unlock { .. }
            | ComposedEvent::Access { .. }
    )
}

/// An event of a failure edge's release.
const fn release_event(event: &ComposedEvent) -> bool {
    matches!(
        event,
        ComposedEvent::Join { .. }
            | ComposedEvent::Unprotect { .. }
            | ComposedEvent::Drop { .. }
            | ComposedEvent::ExitScope { .. }
    )
}

/// The children's segments of a normal trace, or the index of the first event
/// outside the rendered shape. Lean twin: `QCore.TaskMutexEmission.contiguous`.
pub fn child_segments(trace: &[ComposedEvent]) -> Result<Vec<ChildSegment>, usize> {
    let mut children = Vec::new();
    let mut open: Option<(ComposedTask, usize)> = None;
    for (index, event) in trace.iter().enumerate() {
        match (open, event) {
            (None, ComposedEvent::Spawn { parent, child, .. })
                if *parent == ROOT && *child != ROOT =>
            {
                open = Some((*child, index));
            }
            (None, ComposedEvent::Spawn { .. } | ComposedEvent::Complete { .. }) => {
                return Err(index);
            }
            (None, event) if event.actor() == ROOT => {}
            (Some((child, spawn)), ComposedEvent::Complete { child: completed })
                if *completed == child =>
            {
                children.push(ChildSegment {
                    child,
                    spawn,
                    complete: index,
                });
                open = None;
            }
            (Some((child, _)), event) if child_event(event) && event.actor() == child => {}
            _ => return Err(index),
        }
    }
    match open {
        Some((_, spawn)) => Err(spawn),
        None => Ok(children),
    }
}

/// Whether `failure` is the normal trace up to `site` followed by the
/// creator's release. Lean twin: `QCore.TaskMutexEmission.edgeOk`.
#[must_use]
pub fn failure_edge(normal: &[ComposedEvent], site: usize, failure: &[ComposedEvent]) -> bool {
    normal.len() >= site
        && failure.len() >= site
        && normal[..site] == failure[..site]
        && failure[site..]
            .iter()
            .all(|event| release_event(event) && event.actor() == ROOT)
}

/// Recheck every certificate and admit the one rendered shape, or refuse.
pub fn plan(program: &TaskMutexProgram) -> Result<TaskMutexPlan, TaskMutexEmissionRefusal> {
    let recheck = |site, trace: &CertifiedTrace| {
        recheck_task_mutex_share_certificate(&trace.events, &trace.certificate)
            .map_err(|error| TaskMutexEmissionRefusal::Unchecked { site, error })
    };
    recheck(None, &program.normal)?;
    for (site, failure) in program.failures.iter().enumerate() {
        recheck(Some(site), failure)?;
    }
    let normal = &program.normal.events;
    let children =
        child_segments(normal).map_err(|event| TaskMutexEmissionRefusal::OutsideShape { event })?;
    let sites: Vec<usize> = normal
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            matches!(
                event,
                ComposedEvent::Acquire { .. } | ComposedEvent::Spawn { .. }
            )
        })
        .map(|(index, _)| index)
        .collect();
    if sites.len() != program.failures.len() {
        return Err(TaskMutexEmissionRefusal::FailurePathCount {
            sites: sites.len(),
            failures: program.failures.len(),
        });
    }
    for (site, (index, failure)) in sites.iter().zip(&program.failures).enumerate() {
        if !failure_edge(normal, *index, &failure.events) {
            return Err(TaskMutexEmissionRefusal::FailurePathShape { site });
        }
    }
    // Every Buffer and generation is one file-scope object, so its identity is
    // used once.
    let mut allocated = BTreeSet::new();
    let mut created = BTreeSet::new();
    for (index, event) in normal.iter().enumerate() {
        match event {
            ComposedEvent::Acquire { buffer }
                if !program.initial.contains_key(buffer) || !allocated.insert(*buffer) =>
            {
                return Err(TaskMutexEmissionRefusal::InitialValue { buffer: *buffer });
            }
            ComposedEvent::Protect { mutex, .. } if !created.insert(*mutex) => {
                return Err(TaskMutexEmissionRefusal::OutsideShape { event: index });
            }
            _ => {}
        }
    }
    for &event in program.writes.keys() {
        if !matches!(
            normal.get(event),
            Some(ComposedEvent::Access {
                access: BufferAccess::Write,
                ..
            })
        ) {
            return Err(TaskMutexEmissionRefusal::WriteValue { event });
        }
    }
    Ok(TaskMutexPlan { sites, children })
}

/// The line of the fallible operation that failed.
pub(crate) fn refused_line(operation: &ComposedEvent) -> String {
    match operation {
        ComposedEvent::Spawn { child, .. } => format!("create-failed {child}"),
        _ => "acquire-failed 0".to_owned(),
    }
}

/// The line `event` logs, if it logs one, and its effect on the payloads.
/// `index` is the event's position in its checked trace, which a write's fill
/// is derived from. A reach of a Buffer with no payload logs no value.
pub(crate) fn observed_line(
    program: &TaskMutexProgram,
    index: usize,
    event: &ComposedEvent,
    payloads: &mut BTreeMap<BufferId, i32>,
) -> Option<String> {
    Some(match event {
        ComposedEvent::Acquire { buffer } => {
            let value = program.initial[buffer];
            payloads.insert(*buffer, value);
            format!("acquire 0 {buffer} {value}")
        }
        // A scope has no runtime object: its entry and exit are the ledger's.
        ComposedEvent::EnterScope { .. } | ComposedEvent::ExitScope { .. } => return None,
        ComposedEvent::Protect { mutex, .. } => format!("create {mutex}"),
        ComposedEvent::Spawn { parent, child, .. } => format!("spawn {parent} {child}"),
        ComposedEvent::Lock { mutex, guard, .. } => format!("lock {mutex} {guard}"),
        ComposedEvent::OpenInvariant { guard, .. } => format!("open {guard}"),
        ComposedEvent::CloseInvariant { guard, .. } => format!("close {guard}"),
        ComposedEvent::Unlock { guard, .. } => format!("unlock {guard}"),
        ComposedEvent::Access {
            task,
            buffer,
            access: BufferAccess::Read,
            ..
        } => match payloads.get(buffer) {
            Some(value) => format!("read {task} {buffer} {value}"),
            None => format!("read {task} {buffer} released"),
        },
        ComposedEvent::Access {
            task,
            buffer,
            access: BufferAccess::Write,
            ..
        } => {
            let value = write_value(program, index);
            payloads.insert(*buffer, value);
            format!("write {task} {buffer} {value}")
        }
        ComposedEvent::Complete { child } => format!("result {child} unit"),
        ComposedEvent::Join { parent, child } => format!("join {parent} {child}"),
        ComposedEvent::Unprotect { mutex, .. } => format!("destroy-mutex {mutex}"),
        ComposedEvent::Drop { task, buffer } => {
            payloads.remove(buffer);
            format!("drop {task} {buffer}")
        }
    })
}

/// The entry result's line for each way the program ends.
pub(crate) fn result_line(program: &TaskMutexProgram, failed: Option<&ComposedEvent>) -> String {
    match (failed, program.result) {
        (Some(ComposedEvent::Acquire { .. }), _) => "result 0 error AllocError".to_owned(),
        (Some(_), _) => "result 0 error SpawnError".to_owned(),
        (None, Some(value)) => format!("result 0 i32 {value}"),
        (None, None) => "result 0 unit".to_owned(),
    }
}

/// Reference execution of one path, computed from the checked traces and not
/// from the emitted text.
pub fn interpret_task_mutex(
    program: &TaskMutexProgram,
    outcome: TaskMutexOutcome,
) -> Result<TaskMutexObservation, TaskMutexEmissionRefusal> {
    let plan = plan(program)?;
    let normal = &program.normal.events;
    let (trace, failing) = match outcome {
        TaskMutexOutcome::Normal => (normal, None),
        TaskMutexOutcome::SiteFails(site) => {
            match (program.failures.get(site), plan.sites.get(site)) {
                (Some(failure), Some(index)) => (&failure.events, Some(*index)),
                _ => return Err(TaskMutexEmissionRefusal::NoSuchSite { site }),
            }
        }
    };
    let mut payloads: BTreeMap<BufferId, i32> = BTreeMap::new();
    let mut lines = TaskMutexObservation::new();
    let refused =
        |lines: &mut TaskMutexObservation, index: usize| lines.push(refused_line(&normal[index]));
    for (index, event) in trace.iter().enumerate() {
        if failing == Some(index) {
            refused(&mut lines, index);
        }
        lines.extend(observed_line(program, index, event, &mut payloads));
    }
    if failing == Some(trace.len()) {
        refused(&mut lines, trace.len());
    }
    lines.push(result_line(program, failing.map(|index| &normal[index])));
    Ok(lines)
}

const INCLUDES: &str = "#include <stdint.h>\n#include <stdlib.h>\n";

const PRELUDE: &str = r#"
/* Generated by qcore_core::task_mutex_c_emit. Every path of this program is a
   trace the composed scoped-task and checked-mutex checkers admitted. */
#ifndef QCORE_BUFFER_MALLOC
#define QCORE_BUFFER_MALLOC malloc
#endif
#ifndef QCORE_BUFFER_FREE
#define QCORE_BUFFER_FREE free
#endif
#ifndef QCORE_TASK_CREATE
#define QCORE_TASK_CREATE thrd_create
#endif
#ifndef QCORE_TASK_JOIN
#define QCORE_TASK_JOIN thrd_join
#endif
/* A primitive the checked model gives no failure edge refused: stop. */
static void qcore_fail(const char *what) {
    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_RUN_OUTCOME,
        UINT64_C(0), UINT64_C(0), INT64_C(1), what);
    abort();
}
"#;

/// The turn protocol that realises the checked order. A child's turn is `0`
/// when it is created, `1` once the creator has recorded the creation and `2`
/// when the child has completed. `thrd_yield` polling, because the portable
/// thread subset has no condition variable.
const TURNS: &str = r#"
static mtx_t qcore_turn_lock;
static void qcore_turn_set(int *turn, int value) {
    if (mtx_lock(&qcore_turn_lock) != thrd_success) qcore_fail("turn lock");
    *turn = value;
    if (mtx_unlock(&qcore_turn_lock) != thrd_success) qcore_fail("turn unlock");
}
static void qcore_turn_await(int *turn, int value) {
    int now;
    for (;;) {
        if (mtx_lock(&qcore_turn_lock) != thrd_success) qcore_fail("turn lock");
        now = *turn;
        if (mtx_unlock(&qcore_turn_lock) != thrd_success) qcore_fail("turn unlock");
        if (now == value) return;
        thrd_yield();
    }
}
"#;

/// How the emitted tasks are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskOrder {
    /// The turn protocol: the checked order and no other.
    Turns,
    /// No protocol: whatever the generations, the creations and the joins
    /// allow. Emitted only through [`crate::task_mutex_interleaving`].
    /// `enumerated` says whether each of those orders was checked on its own.
    Free { enumerated: bool },
}

const ENUMERATED_ORDER: &str = r#"
/* No turn protocol: the tasks run together, ordered only by their mutexes,
   creations and joins. Every interleaving of the checked events that those
   allow was enumerated, and each one was admitted by both checkers. An unlock
   is logged before it is performed, while the generation is still held, so the
   log's order of critical sections is the order in which they ran. */
"#;

const DISCIPLINED_ORDER: &str = r#"
/* No turn protocol: the tasks run together, ordered only by their mutexes,
   creations and joins. The checked events pass the task-mutex discipline, under
   which both checkers admit every interleaving that those allow; the
   interleavings were not enumerated. An unlock is logged before it is
   performed, while the generation is still held, so the log's order of critical
   sections is the order in which they ran. */
"#;

fn log(kind: &str, level: &str, subject: u32, related: u32, value: &str, name: &str) -> String {
    format!(
        "qcore_diagnostic_log(QCORE_LOG_{level}, QCORE_DIAG_{kind}, {subject}, {related}, {value}, {name});"
    )
}

const NO_NAME: &str = "(const char *)0";
const ZERO: &str = "INT64_C(0)";

/// The generation whose section `guard` names in `trace` before `index`.
fn holding(trace: &[ComposedEvent], index: usize, wanted: GuardId) -> Option<MutexId> {
    trace[..index].iter().rev().find_map(|event| match event {
        ComposedEvent::Lock { mutex, guard, .. } if *guard == wanted => Some(*mutex),
        _ => None,
    })
}

/// Render one event that has no control flow. The operation and its log line
/// are written together: the native comparison compares logged events, so the
/// adjacency is what ties a logged acquisition to a real one.
fn render(
    source: &mut String,
    program: &TaskMutexProgram,
    trace: &[ComposedEvent],
    index: usize,
    indent: &str,
    order: TaskOrder,
) -> Result<(), TaskMutexEmissionRefusal> {
    let text = match &trace[index] {
        ComposedEvent::EnterScope { .. } | ComposedEvent::ExitScope { .. } => return Ok(()),
        ComposedEvent::Protect { mutex, .. } => format!(
            "if (mtx_init(&m{mutex}, mtx_plain) != thrd_success) qcore_fail(\"mtx_init\");\n{indent}{}",
            log("MUTEX_CREATE", "DEBUG", *mutex, 0, ZERO, NO_NAME)
        ),
        ComposedEvent::Lock { mutex, guard, .. } => format!(
            "if (mtx_lock(&m{mutex}) != thrd_success) qcore_fail(\"mtx_lock\");\n{indent}{}",
            log("MUTEX_LOCK", "TRACE", *mutex, *guard, ZERO, NO_NAME)
        ),
        ComposedEvent::Unlock { guard, .. } => {
            let mutex = holding(trace, index, *guard)
                .ok_or(TaskMutexEmissionRefusal::OutsideShape { event: index })?;
            let operation =
                format!("if (mtx_unlock(&m{mutex}) != thrd_success) qcore_fail(\"mtx_unlock\");");
            let logged = log("MUTEX_UNLOCK", "TRACE", *guard, 0, ZERO, NO_NAME);
            match order {
                TaskOrder::Turns => format!("{operation}\n{indent}{logged}"),
                TaskOrder::Free { .. } => format!("{logged}\n{indent}{operation}"),
            }
        }
        // Static bookkeeping the mutex model checked; logged so the two
        // observations stay comparable.
        ComposedEvent::OpenInvariant { guard, .. } => {
            log("INVARIANT_OPEN", "TRACE", *guard, 0, ZERO, NO_NAME)
        }
        ComposedEvent::CloseInvariant { guard, .. } => {
            log("INVARIANT_CLOSE", "TRACE", *guard, 0, ZERO, NO_NAME)
        }
        ComposedEvent::Access {
            task,
            buffer,
            access: BufferAccess::Read,
            ..
        } => log(
            "RESOURCE_READ",
            "TRACE",
            *task,
            *buffer,
            &format!("(int64_t)*b{buffer}"),
            NO_NAME,
        ),
        ComposedEvent::Access {
            task,
            buffer,
            access: BufferAccess::Write,
            ..
        } => format!(
            "*b{buffer} = {};\n{indent}{}",
            c_i32_constant(write_value(program, index)),
            log(
                "RESOURCE_WRITE",
                "TRACE",
                *task,
                *buffer,
                &format!("(int64_t)*b{buffer}"),
                NO_NAME
            )
        ),
        ComposedEvent::Join { parent, child } => format!(
            "if (QCORE_TASK_JOIN(qcore_thread_{child}, NULL) != thrd_success) qcore_fail(\"thrd_join\");\n{indent}{}",
            log("TASK_JOIN", "DEBUG", *parent, *child, ZERO, NO_NAME)
        ),
        ComposedEvent::Unprotect { mutex, .. } => format!(
            "mtx_destroy(&m{mutex});\n{indent}{}",
            log("MUTEX_DESTROY", "DEBUG", *mutex, 0, ZERO, NO_NAME)
        ),
        ComposedEvent::Drop { task, buffer } => format!(
            "QCORE_BUFFER_FREE(b{buffer});\n{indent}b{buffer} = NULL;\n{indent}{}",
            log("RESOURCE_RELEASE", "TRACE", *task, *buffer, ZERO, NO_NAME)
        ),
        ComposedEvent::Acquire { .. }
        | ComposedEvent::Spawn { .. }
        | ComposedEvent::Complete { .. } => {
            return Err(TaskMutexEmissionRefusal::OutsideShape { event: index });
        }
    };
    writeln!(source, "{indent}{text}").unwrap();
    Ok(())
}

/// The entry's result line and exit, on the normal path or a failure edge. As
/// on the task route, the process exits 0 and the result line carries the
/// typed outcome.
fn finish(source: &mut String, indent: &str, value: &str, name: &str, turns: bool) {
    writeln!(
        source,
        "{indent}{}",
        log("TASK_RESULT", "DEBUG", 0, 0, value, name)
    )
    .unwrap();
    if turns {
        writeln!(source, "{indent}mtx_destroy(&qcore_turn_lock);").unwrap();
    }
}

/// Emit one C11 translation unit: the normal path, with each fallible site's
/// failure edge as a branch.
pub fn emit_task_mutex_c11(program: &TaskMutexProgram) -> Result<String, TaskMutexEmissionRefusal> {
    emit_ordered(program, TaskOrder::Turns)
}

/// The same program without the turn protocol. It runs interleavings the
/// published certificates do not cover, so its one caller is
/// [`crate::task_mutex_interleaving`], which first establishes that both
/// checkers admit each of them. `enumerated` says whether it did so by
/// checking them one at a time, which the text then states.
pub(crate) fn emit_without_turns(
    program: &TaskMutexProgram,
    enumerated: bool,
) -> Result<String, TaskMutexEmissionRefusal> {
    emit_ordered(program, TaskOrder::Free { enumerated })
}

fn emit_ordered(
    program: &TaskMutexProgram,
    order: TaskOrder,
) -> Result<String, TaskMutexEmissionRefusal> {
    let plan = plan(program)?;
    let normal = &program.normal.events;
    let turns = order == TaskOrder::Turns && !plan.children.is_empty();

    let mut file_scope = String::from("\n");
    for event in normal {
        match event {
            ComposedEvent::Acquire { buffer } => {
                writeln!(file_scope, "static int32_t *b{buffer};").unwrap();
            }
            ComposedEvent::Protect { mutex, .. } => {
                writeln!(file_scope, "static mtx_t m{mutex};").unwrap();
            }
            _ => {}
        }
    }
    for ChildSegment {
        child,
        spawn,
        complete,
    } in &plan.children
    {
        let (awaited, completed) = if turns {
            writeln!(file_scope, "static int qcore_turn_{child};").unwrap();
            (
                format!("    qcore_turn_await(&qcore_turn_{child}, 1);\n"),
                format!("    qcore_turn_set(&qcore_turn_{child}, 2);\n"),
            )
        } else {
            (String::new(), String::new())
        };
        let mut body = String::new();
        for index in spawn + 1..*complete {
            render(&mut body, program, normal, index, "    ", order)?;
        }
        write!(
            file_scope,
            "static int qcore_task_mutex_child_{child}(void *qcore_task_arg) {{\n    \
             (void)qcore_task_arg;\n{awaited}{body}    {}\n{completed}    \
             return 0;\n}}\n",
            log("TASK_RESULT", "DEBUG", *child, 0, ZERO, "\"unit\"")
        )
        .unwrap();
    }

    let mut main = String::new();
    if turns {
        main.push_str(
            "    if (mtx_init(&qcore_turn_lock, mtx_plain) != thrd_success) qcore_fail(\"mtx_init\");\n",
        );
    }
    for ChildSegment { child, .. } in &plan.children {
        // Initialised for MSVC, which cannot see that every joined child was
        // created (C4701, C4703).
        writeln!(main, "    thrd_t qcore_thread_{child} = {{0}};").unwrap();
    }
    let edge = |main: &mut String, at: usize, error: &str| {
        let site = plan
            .sites
            .iter()
            .position(|site| *site == at)
            .ok_or(TaskMutexEmissionRefusal::OutsideShape { event: at })?;
        let failure = &program.failures[site].events;
        for index in at..failure.len() {
            render(main, program, failure, index, "        ", order)?;
        }
        let code = if error == "AllocError" { 1 } else { 2 };
        finish(
            main,
            "        ",
            &format!("INT64_C({code})"),
            &format!("\"{error}\""),
            turns,
        );
        main.push_str("        return 0;\n    }\n");
        Ok(())
    };
    let mut index = 0;
    while index < normal.len() {
        match &normal[index] {
            ComposedEvent::Acquire { buffer } => {
                write!(
                    main,
                    "    b{buffer} = QCORE_BUFFER_MALLOC(sizeof(*b{buffer}));\n    \
                     if (b{buffer} == NULL) {{\n        {}\n",
                    log("RESOURCE_ACQUIRE_FAILED", "TRACE", 0, 0, ZERO, NO_NAME)
                )
                .unwrap();
                edge(&mut main, index, "AllocError")?;
                write!(
                    main,
                    "    *b{buffer} = {};\n    {}\n",
                    c_i32_constant(program.initial[buffer]),
                    log(
                        "RESOURCE_ACQUIRE",
                        "TRACE",
                        0,
                        *buffer,
                        &format!("(int64_t)*b{buffer}"),
                        NO_NAME
                    )
                )
                .unwrap();
            }
            ComposedEvent::Spawn { parent, child, .. } => {
                write!(
                    main,
                    "    if (QCORE_TASK_CREATE(&qcore_thread_{child}, qcore_task_mutex_child_{child}, NULL) != thrd_success) {{\n        {}\n",
                    log("TASK_CREATE_FAILED", "DEBUG", *child, 0, ZERO, NO_NAME)
                )
                .unwrap();
                edge(&mut main, index, "SpawnError")?;
                writeln!(
                    main,
                    "    {}",
                    log("TASK_SPAWN", "DEBUG", *parent, *child, ZERO, NO_NAME)
                )
                .unwrap();
                if turns {
                    write!(
                        main,
                        "    qcore_turn_set(&qcore_turn_{child}, 1);\n    \
                         qcore_turn_await(&qcore_turn_{child}, 2);\n"
                    )
                    .unwrap();
                }
                let segment = plan
                    .children
                    .iter()
                    .find(|segment| segment.spawn == index)
                    .ok_or(TaskMutexEmissionRefusal::OutsideShape { event: index })?;
                index = segment.complete;
            }
            _ => render(&mut main, program, normal, index, "    ", order)?,
        }
        index += 1;
    }
    match program.result {
        Some(value) => finish(
            &mut main,
            "    ",
            &format!("INT64_C({value})"),
            "\"i32\"",
            turns,
        ),
        None => finish(&mut main, "    ", ZERO, "\"unit\"", turns),
    }

    let mut fragments = preamble();
    if turns {
        fragments.push(Fragment::new(Section::Prelude, "task_mutex.turns", TURNS));
    }
    if let TaskOrder::Free { enumerated } = order {
        fragments.push(Fragment::new(
            Section::Prelude,
            "task_mutex.free_order",
            if enumerated {
                ENUMERATED_ORDER
            } else {
                DISCIPLINED_ORDER
            },
        ));
    }
    fragments.push(Fragment::new(
        Section::FileScope,
        "task_mutex.definitions",
        file_scope,
    ));
    Ok(c_program::assemble(
        &fragments,
        &c_program::Entry {
            lead: "\n".to_owned(),
            brace: c_program::BraceStyle::KAndR,
            prologue: String::new(),
            body: main,
            epilogue: "    return 0;\n}\n".to_owned(),
        },
    ))
}

/// The file-scope text this route contributes to a program.
#[must_use]
pub fn preamble() -> Vec<Fragment> {
    vec![
        Fragment::new(
            Section::Compat,
            "c11_threads.compat",
            include_str!("c11_threads_compat.h"),
        ),
        Fragment::new(Section::Includes, "task_mutex.includes", INCLUDES),
        crate::diagnostic_log_c_emit::diagnostic_log_fragment(),
        Fragment::new(Section::Prelude, "task_mutex.prelude", PRELUDE),
    ]
}

#[cfg(test)]
#[path = "../tests/unit/task_mutex_c_emit.rs"]
mod tests;
