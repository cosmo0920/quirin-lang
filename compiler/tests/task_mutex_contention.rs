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

//! Card `MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION`: the native
//! program of `source.task-mutex.v1` without its turn protocol.
//!
//! * Its text is emitted only when every interleaving it allows is admitted:
//!   by the enumeration, or, for a module with too many of them, by the
//!   task-mutex discipline alone (`qcore_core::task_mutex_interleaving`).
//! * Every run is replayed: the lines it logged are one of those
//!   interleavings, with the values that interleaving gives.
//! * On Linux a harness makes one task hold a generation until another has
//!   tried to take it and failed, in each order, so the runs do contend. They
//!   are repeated under ASan/UBSan and ThreadSanitizer.
//!
//! A run is an observation of one schedule on one host. What holds of every
//! interleaving is the result of the enumeration or of the discipline's
//! theorem, and it is about the checked events and not about the C text.

#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

#[path = "../../tests/support/task_mutex_observation.rs"]
mod task_mutex_observation;

#[path = "../../tests/support/task_mutex_native.rs"]
mod task_mutex_native;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_mutex_c_emit::{TaskMutexOutcome, TaskMutexProgram};
use qcore_core::task_mutex_interleaving::{
    MAX_INTERLEAVINGS, emit_task_mutex_concurrent_c11, emit_task_mutex_disciplined_c11,
    interleavings, realised_interleaving,
};
use qcore_core::task_mutex_share::{ComposedEvent, check_task_mutex_share};
use qcore_frontend::source_task_mutex::PathExit;
use task_mutex_native::{Failing, injected, native};

const CT46: &str = include_str!("fixtures/task_mutex_share/ct46_task_buffer.qr");

/// Two workers and their creator, all taking one generation.
const TRIO: &str = "#import std.concurrency;
concurrency checked;

fn painter(cell: shared<Buffer>) -> unit {
    with lock cell as g { open g; write cell with g; close g; }
}

fn main() -> unit effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let a = qcore_buffer_new(7)?;
    let m = mutex guards a;
    thread scope s {
        let first = spawn s painter(share a under m)?;
        let second = spawn s painter(share a under m)?;
        with lock m as g { read a with g; }
        join move second;
        join move first;
    }
    drop a;
    return;
}
";

/// Five workers of two sections each beside a creator of three, over two
/// generations: far more interleavings than are enumerated.
const CROWD: &str = "#import std.concurrency;
concurrency checked;

fn painter(cell: shared<Buffer>) -> unit {
    with lock cell as g { open g; read cell with g; write cell with g; close g; }
    with lock cell as h { read cell with h; }
}

fn mixer(left: shared<Buffer>, right: shared<Buffer>) -> unit {
    with lock right as g { read right with g; }
    with lock left as g { open g; write left with g; close g; }
}

fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let a = qcore_buffer_new(7)?;
    let b = qcore_buffer_new(11)?;
    let m = mutex guards a;
    let n = mutex guards b;
    thread scope s {
        let first = spawn s painter(share a under m)?;
        let second = spawn s painter(share a under m)?;
        let third = spawn s mixer(share a under m, share b under n)?;
        with lock m as g { read a with g; }
        let fourth = spawn s mixer(share b under n, share a under m)?;
        let fifth = spawn s painter(share b under n)?;
        with lock n as g { open g; write b with g; close g; }
        with lock m as g { open g; write a with g; close g; }
        join move second;
        join move first;
        join move fifth;
        join move fourth;
        join move third;
    }
    drop b;
    drop a;
    return 0;
}
";

/// The checked program and the ordinal of each fallible site among the
/// attempts of its own kind.
fn program(source: &str) -> (TaskMutexProgram, Vec<(TaskMutexOutcome, Failing)>) {
    let module = compile_files(
        &[SourceFile {
            path: "task_mutex.qr".into(),
            source: source.into(),
        }],
        &CompileOptions::default(),
    )
    .expect("admitted");
    // The published program is still the serial one.
    assert!(module.c_source.unwrap().contains("qcore_turn_await"));
    let checked = module.checked.as_task_mutex_share().expect("this route");
    let (mut allocations, mut creations) = (0, 0);
    let mut runs = vec![(TaskMutexOutcome::Normal, Failing::Nothing)];
    for (site, exit) in checked.lowered.fallible_sites.iter().enumerate() {
        let failing = match exit {
            PathExit::AllocationFailed(_) => {
                allocations += 1;
                Failing::Allocation(allocations)
            }
            PathExit::SpawnFailed(_) => {
                creations += 1;
                Failing::Creation(creations)
            }
            PathExit::Normal => unreachable!("not a site"),
        };
        runs.push((TaskMutexOutcome::SiteFails(site), failing));
    }
    (checked.program().expect("a normal path"), runs)
}

fn trace_of(program: &TaskMutexProgram, outcome: TaskMutexOutcome) -> &[ComposedEvent] {
    match outcome {
        TaskMutexOutcome::Normal => &program.normal.events,
        TaskMutexOutcome::SiteFails(site) => &program.failures[site].events,
    }
}

/// The interleaving a run logged, required to be one of those that were
/// checked and to be admitted itself.
fn replayed(
    program: &TaskMutexProgram,
    outcome: TaskMutexOutcome,
    lines: &[String],
) -> Vec<ComposedEvent> {
    let realised = realised_interleaving(program, outcome, lines)
        .unwrap_or_else(|error| panic!("{outcome:?}: {error:?}\n{}", lines.join("\n")));
    check_task_mutex_share(&realised).expect("an admitted interleaving");
    let all = interleavings(trace_of(program, outcome), MAX_INTERLEAVINGS).unwrap();
    assert!(all.contains(&realised));
    realised
}

/// CT46's interleavings are the ones Lean decides, in the same order.
#[test]
fn ct46s_interleavings_are_the_ones_lean_decides() {
    const PROOF: &str = include_str!("../../proof/QCore/TaskMutexInterleaving.lean");
    const AUDIT: &str = include_str!("../../proof/AuditTaskMutexInterleaving.lean");
    let (program, _) = program(CT46);
    let between = |name: &str| -> Vec<String> {
        let (_, rest) = PROOF.split_once(&format!("-- BEGIN {name}\n")).unwrap();
        let (literal, _) = rest.split_once(&format!("-- END {name}")).unwrap();
        literal
            .lines()
            .filter_map(|line| line.trim().strip_prefix("["))
            .filter(|line| line.contains("]"))
            .map(|line| line.split("]").next().unwrap().to_owned())
            .collect()
    };
    let orders: Vec<String> = interleavings(&program.normal.events, MAX_INTERLEAVINGS)
        .unwrap()
        .iter()
        .map(|order| {
            let actors: Vec<String> = order.iter().map(|e| e.actor().to_string()).collect();
            actors.join(", ")
        })
        .collect();
    assert_eq!(orders, between("ct46Orders"));
    for theorem in [
        "everyInterleavingIsExplored",
        "everyInterleavingIsAdmitted",
        "aReachablePointIsNotStuck",
        "acquisitionsAreSeparatedByARelease",
        "ct46InterleavingOrders",
        "ct46EveryInterleavingIsAdmitted",
        "ct46TasksContend",
    ] {
        let line = format!("#print axioms QCore.TaskMutexInterleaving.{theorem}");
        assert!(AUDIT.contains(&line), "{theorem} must be audited");
    }
}

/// Every path of both modules, each fallible site made to fail, run freely on
/// this host.
#[test]
fn every_free_run_is_a_checked_interleaving() {
    for source in [CT46, TRIO] {
        let (program, runs) = program(source);
        let emission = emit_task_mutex_concurrent_c11(&program).expect("every order is admitted");
        println!("{:?}", emission.coverage);
        assert!(emission.coverage[0].enumerated().unwrap().contended > 0);
        for (outcome, failing) in runs {
            let instrumented = injected(
                &task_mutex_observation::instrument(&emission.c_source),
                failing,
            );
            for sanitized in [false, true] {
                replayed(&program, outcome, &native(&instrumented, sanitized));
            }
        }
    }
}

/// The order a run of a module with too many interleavings to enumerate
/// logged: each task's own events in their order, admitted by the checkers.
fn replayed_beyond_the_bound(
    program: &TaskMutexProgram,
    outcome: TaskMutexOutcome,
    lines: &[String],
) -> Vec<ComposedEvent> {
    let realised = realised_interleaving(program, outcome, lines)
        .unwrap_or_else(|error| panic!("{outcome:?}: {error:?}\n{}", lines.join("\n")));
    check_task_mutex_share(&realised).expect("an admitted interleaving");
    realised
}

/// A module with more interleavings than are enumerated is emitted on the
/// discipline. Every path runs freely, plainly and under ASan/UBSan, and logs
/// an order the checkers admit. Each run is one schedule of very many.
#[test]
fn a_module_over_the_bound_runs_admitted_orders() {
    let (program, runs) = program(CROWD);
    let emission = emit_task_mutex_disciplined_c11(&program).expect("disciplined");
    for path in &emission.coverage {
        println!("{path}");
    }
    assert_eq!(emission.coverage[0].enumerated(), None);
    assert!(interleavings(&program.normal.events, MAX_INTERLEAVINGS).is_none());
    for (outcome, failing) in runs {
        let instrumented = injected(
            &task_mutex_observation::instrument(&emission.c_source),
            failing,
        );
        for sanitized in [false, true] {
            replayed_beyond_the_bound(&program, outcome, &native(&instrumented, sanitized));
        }
    }
}

#[cfg(target_os = "linux")]
mod contention {
    use super::*;
    use qcore_core::task_mutex_c_emit::emit_task_mutex_c11;

    /// The C11 mutex on the pthread one, with a rendezvous. The task
    /// `HARNESS_FIRST` (0 the creator, N the Nth created) takes a generation
    /// first, and the first holder keeps it until another task's
    /// `pthread_mutex_trylock` has found it held; that task then waits in
    /// `pthread_mutex_lock`. Every harness variable is a relaxed atomic, so
    /// the harness orders nothing that ThreadSanitizer could take for the
    /// program's own synchronization. The count of failed attempts is printed
    /// at exit.
    const RENDEZVOUS: &str = r#"
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <threads.h>
#include <time.h>
_Static_assert(sizeof(mtx_t) >= sizeof(pthread_mutex_t), "mtx_t holds a pthread mutex");
_Static_assert(_Alignof(mtx_t) >= _Alignof(pthread_mutex_t), "mtx_t aligns a pthread mutex");
static _Thread_local int harness_task;
static atomic_int harness_first_held, harness_waits;
static int harness_created;
struct harness_start { int (*worker)(void *); void *argument; int task; };
static struct harness_start harness_starts[8];
static void harness_await(atomic_int *flag) {
    const struct timespec tick = {0, 1000000L};
    for (int polls = 0; polls < HARNESS_POLLS
            && !atomic_load_explicit(flag, memory_order_relaxed); ++polls)
        (void)thrd_sleep(&tick, NULL);
}
__attribute__((unused)) static int harness_lock(mtx_t *generation, const char *name) {
    pthread_mutex_t *mutex = (pthread_mutex_t *)(void *)generation;
    if (strcmp(name, "&qcore_turn_lock") != 0) {
        if (harness_task != HARNESS_FIRST) harness_await(&harness_first_held);
        if (pthread_mutex_trylock(mutex) == 0) {
            if (!atomic_exchange_explicit(&harness_first_held, 1, memory_order_relaxed))
                harness_await(&harness_waits);
            return thrd_success;
        }
        (void)atomic_fetch_add_explicit(&harness_waits, 1, memory_order_relaxed);
    }
    return pthread_mutex_lock(mutex) == 0 ? thrd_success : thrd_error;
}
static int harness_entry(void *opaque) {
    const struct harness_start *start = opaque;
    harness_task = start->task;
    return start->worker(start->argument);
}
static int harness_create(thrd_t *thread, int (*worker)(void *), void *argument) {
    struct harness_start *start = &harness_starts[harness_created++];
    start->worker = worker;
    start->argument = argument;
    start->task = harness_created;
    return thrd_create(thread, harness_entry, start);
}
__attribute__((destructor)) static void harness_report(void) {
    (void)printf("harness waits %d\n", atomic_load_explicit(&harness_waits, memory_order_relaxed));
}
#define QCORE_TASK_CREATE harness_create
#define mtx_init(m, kind) \
    ((void)(kind), pthread_mutex_init((pthread_mutex_t *)(void *)(m), NULL) ? thrd_error : thrd_success)
#define mtx_lock(m) harness_lock((m), #m)
#define mtx_unlock(m) (pthread_mutex_unlock((pthread_mutex_t *)(void *)(m)) ? thrd_error : thrd_success)
#define mtx_destroy(m) ((void)pthread_mutex_destroy((pthread_mutex_t *)(void *)(m)))
"#;

    /// `c` under the rendezvous. Each wait gives up after `polls`
    /// milliseconds, so a run in which nothing contends ends and says so.
    fn rendezvous(c: &str, first: u32, polls: u32) -> String {
        format!(
            "#define HARNESS_FIRST {first}\n#define HARNESS_POLLS {polls}\n{RENDEZVOUS}{}",
            task_mutex_observation::instrument(c)
        )
    }

    /// The program's own lines and the number of failed attempts.
    fn split(mut lines: Vec<String>) -> (Vec<String>, u32) {
        let last = lines.pop().expect("the harness's line");
        let waits = last.strip_prefix("harness waits ").expect("a count");
        (lines, waits.parse().unwrap())
    }

    fn first_acquirer(trace: &[ComposedEvent]) -> u32 {
        trace
            .iter()
            .find_map(|event| match event {
                ComposedEvent::Lock { task, .. } => Some(*task),
                _ => None,
            })
            .expect("a section")
    }

    /// Every task in turn holds the generation while another waits for it, in
    /// a plain, an ASan/UBSan and a ThreadSanitizer build. Each run is a
    /// checked interleaving, and ThreadSanitizer reports nothing.
    #[test]
    fn two_tasks_contend_for_one_generation() {
        for (name, source, tasks) in [("ct46", CT46, 2), ("trio", TRIO, 3)] {
            let (program, _) = program(source);
            let c = emit_task_mutex_concurrent_c11(&program).unwrap().c_source;
            let mut orders = std::collections::BTreeSet::new();
            for first in 0..tasks {
                let text = rendezvous(&c, first, 30_000);
                let tsan =
                    thread_sanitizer::run(&format!("contend-{name}-{first}"), &text, true).unwrap();
                assert_eq!(tsan.races, 0, "{}", tsan.stderr);
                assert!(tsan.clean, "{:?}\n{}", tsan.signal, tsan.stderr);
                for output in [
                    native(&text, false),
                    native(&text, true),
                    tsan.stdout.lines().map(str::to_owned).collect(),
                ] {
                    let (lines, waits) = split(output);
                    println!("{name}, {first} first: {waits} failed attempts");
                    assert!(waits > 0, "nothing contended");
                    let realised = replayed(&program, TaskMutexOutcome::Normal, &lines);
                    assert_eq!(first_acquirer(&realised), first);
                    orders.insert(first_acquirer(&realised));
                }
            }
            assert_eq!(orders.len(), tasks as usize);
        }
    }

    /// The first task to lock the generation that `task` locks first.
    fn first_acquirer_beside(trace: &[ComposedEvent], task: u32) -> u32 {
        let locks = || {
            trace.iter().filter_map(|event| match event {
                ComposedEvent::Lock { task, mutex, .. } => Some((*task, *mutex)),
                _ => None,
            })
        };
        let (_, own) = locks().find(|(by, _)| *by == task).expect("a section");
        locks().find(|(_, mutex)| *mutex == own).unwrap().0
    }

    /// The same with a module of six tasks whose interleavings are not
    /// enumerated. The creator, or one of the three workers created before the
    /// creator's first section, is the first to take its generation and holds
    /// it while another task waits; the other two workers do not exist until
    /// that section is over. The module has two generations, and the
    /// harness holds the first task before its lock is logged, so a lock of
    /// the other generation may stand earlier in the log.
    /// ThreadSanitizer reports nothing about these schedules; it says nothing
    /// about the others.
    #[test]
    fn tasks_contend_beyond_the_bound() {
        let (program, _) = program(CROWD);
        let c = emit_task_mutex_disciplined_c11(&program).unwrap().c_source;
        let mut orders = std::collections::BTreeSet::new();
        for first in 0..4 {
            let text = rendezvous(&c, first, 30_000);
            let tsan =
                thread_sanitizer::run(&format!("contend-crowd-{first}"), &text, true).unwrap();
            assert_eq!(tsan.races, 0, "{}", tsan.stderr);
            assert!(tsan.clean, "{:?}\n{}", tsan.signal, tsan.stderr);
            for output in [
                native(&text, false),
                native(&text, true),
                tsan.stdout.lines().map(str::to_owned).collect(),
            ] {
                let (lines, waits) = split(output);
                println!("crowd, {first} first: {waits} failed attempts");
                assert!(waits > 0, "nothing contended");
                let realised =
                    replayed_beyond_the_bound(&program, TaskMutexOutcome::Normal, &lines);
                assert_eq!(first_acquirer_beside(&realised, first), first);
                orders.insert(format!("{realised:?}"));
            }
        }
        assert!(orders.len() >= 4);
    }

    /// The witness's control: the serial program under the same harness. No
    /// task ever finds the generation held.
    #[test]
    fn the_serial_program_never_contends() {
        let (program, _) = program(CT46);
        let c = emit_task_mutex_c11(&program).unwrap();
        let (lines, waits) = split(native(&rendezvous(&c, 1, 50), false));
        assert_eq!(waits, 0);
        assert_eq!(
            replayed(&program, TaskMutexOutcome::Normal, &lines),
            program.normal.events
        );
    }

    /// The detector's control: the emitted text with a lock removed. First
    /// every acquisition and release of the generation, then the creator's
    /// alone. Nothing else changes, and the race left must be reported.
    ///
    /// The child starts 50 ms late. Without that, 1 of 300 runs reported
    /// nothing: the two accesses fell together, which ThreadSanitizer can
    /// miss. The sleep is not intercepted, so it orders nothing for it.
    #[test]
    fn a_removed_lock_is_reported() {
        let (program, _) = program(CT46);
        let c = emit_task_mutex_concurrent_c11(&program).unwrap().c_source;
        let unlocked = |text: &str| {
            let mut edited = text.to_owned();
            for operation in ["mtx_lock", "mtx_unlock"] {
                let call = format!("if ({operation}(&m1) != thrd_success)");
                assert_eq!(edited.matches(&call).count(), text.matches(&call).count());
                assert!(edited.contains(&call));
                edited = edited.replace(&call, "if (0)");
            }
            edited
        };
        let (definitions, main) = c.split_once("int main(void)").expect("one entry");
        for (what, text) in [
            ("every", unlocked(&c)),
            (
                "creator",
                format!("{definitions}int main(void){}", unlocked(main)),
            ),
        ] {
            let run = thread_sanitizer::Row {
                tag: &format!("contend-unlocked-{what}"),
                source: &rendezvous(&text, 1, 200),
                hold: Some((1, 50)),
                ..Default::default()
            }
            .execute()
            .unwrap();
            assert!(run.races > 0, "{what}: the removed lock was not reported");
            // The race is the child's write against the creator's reach.
            for function in ["qcore_task_mutex_child_1", "main"] {
                assert!(run.stderr.contains(function), "{}", run.stderr);
            }
        }
    }
}
