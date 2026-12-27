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

//! Card `OBS-REORDERING-SPAWN-RECORD`: the runtime logs a creation after
//! `thrd_create` returns, so the new worker may write to `stdout` before its
//! own `QCORE_TASK_SPAWN` record. The record stands inside that worker's window,
//! and the root's own steps order everything the root really orders.
//!
//! The delays below gate one thread on another, so each forces its schedule
//! rather than hoping for it. The gates use relaxed atomics, which add no
//! happens-before edge that could hide a race from ThreadSanitizer. Neither the
//! gates nor the loops are a coverage claim.

use super::*;
use qcore_core::obs_reordering::AdmittedReordering;

const HEAD: &str = "#import std.concurrency;
#import std.io;
#import std.fmt;
concurrency checked;
";

/// The reported program: one worker, one line, both on `stdout`.
const LEAF: &str = r#"
fn worker(x: i32) -> i32 effects { io } { x |> print dec; return x; }
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    thread scope s { let h = spawn s worker(copy x)?; let r = join move h?; return r; }
}
"#;

/// Two workers of the root whose lives overlap, with a root line before the
/// first creation, between the creations, while both live, after the first join
/// and after the second.
const ROOT: &str = r#"
fn elder(x: i32) -> i32 effects { io } { print dec 11; print dec 12; return x; }
fn younger(x: i32) -> i32 effects { io } { print dec 21; return x; }
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    print dec 1;
    thread scope s {
        let a = spawn s elder(copy x)?;
        print dec 2;
        match spawn s younger(copy x) {
            Result::Ok { value: b } => {
                print dec 3;
                let r = join move a?;
                print dec 4;
                let q = join move b?;
                print dec 9;
                return r;
            }
            Result::Err { error: e } => { print dec 8; let r = join move a?; return r; }
        }
    }
}
"#;

/// The same at depth two: `outer` writes on each side of its child's life.
const NESTED: &str = r#"
fn inner(x: i32) -> i32 effects { io } { print dec 20; return x; }
fn outer(x: i32) -> i32 effects { io, spawn, join, may_block } {
    print dec 10;
    thread scope t {
        match spawn t inner(copy x) {
            Result::Ok { value: h } => {
                print dec 13;
                let v = join move h?;
                print dec 14;
                return v;
            }
            Result::Err { error: e } => { print dec 18; return 0; }
        }
    }
}
fn later(x: i32) -> i32 effects { io } { print dec 30; return x; }
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    print dec 1;
    thread scope s {
        let a = spawn s outer(copy x)?;
        match spawn s later(copy x) {
            Result::Ok { value: b } => { let r = join move a?; let q = join move b?; return r; }
            Result::Err { error: e } => { let r = join move a?; return r; }
        }
    }
}
"#;

/// Before the call: the creator waits, then creates.
const BEFORE_THE_CALL: &str = r#"
#include <threads.h>
static int qcore_pause(void) {
    for (int i = 0; i < 2000; ++i) thrd_yield();
    return 0;
}
#define QCORE_TASK_CREATE(thread, start, record) \
    ((void)qcore_pause(), thrd_create((thread), (start), (record)))
"#;

/// After the call, on the creator's side: `thrd_create` has returned, and the
/// creator logs nothing until the whole child has run.
const CREATOR_HELD: &str = r#"
#include <stdatomic.h>
#include <threads.h>
struct qcore_held { thrd_start_t start; void *record; atomic_int done; };
static struct qcore_held qcore_held[64];
static atomic_uint qcore_held_count;
static int qcore_held_run(void *opaque) {
    struct qcore_held *held = opaque;
    int status = held->start(held->record);
    atomic_store_explicit(&held->done, 1, memory_order_relaxed);
    return status;
}
static int qcore_held_create(thrd_t *thread, thrd_start_t start, void *record) {
    struct qcore_held *held =
        &qcore_held[atomic_fetch_add_explicit(&qcore_held_count, 1, memory_order_relaxed)];
    held->start = start;
    held->record = record;
    int status = thrd_create(thread, qcore_held_run, held);
    if (status == thrd_success)
        while (!atomic_load_explicit(&held->done, memory_order_relaxed)) thrd_yield();
    return status;
}
#define QCORE_TASK_CREATE(thread, start, record) qcore_held_create((thread), (start), (record))
"#;

/// After the call, on the child's side: no worker runs before the root first
/// joins, so every creation is logged first.
const CHILD_HELD: &str = r#"
#include <stdatomic.h>
#include <threads.h>
static atomic_int qcore_joining;
static int qcore_task_trampoline(void *);
static int qcore_wait_for_join(void *record) {
    while (!atomic_load_explicit(&qcore_joining, memory_order_relaxed)) thrd_yield();
    return qcore_task_trampoline(record);
}
#define QCORE_TASK_CREATE(thread, start, record) \
    ((void)(start), thrd_create((thread), qcore_wait_for_join, (record)))
#define QCORE_TASK_JOIN(thread, status) \
    (atomic_store_explicit(&qcore_joining, 1, memory_order_relaxed), thrd_join((thread), (status)))
"#;

const SCHEDULES: [(&str, &str, usize); 4] = [
    ("free", "", 64),
    ("before-the-call", BEFORE_THE_CALL, 4),
    ("creator-held", CREATOR_HELD, 8),
    ("child-held", CHILD_HELD, 8),
];

fn compiled(body: &str) -> CompiledModule {
    compile(&format!("{HEAD}{body}"))
}

fn stdout_order(observation: &ComposedTaskObservation) -> AdmittedReordering {
    observation.admitted_reordering(Stream::Out).unwrap()
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap()
}

/// Both extremes of the race, and what lies between: the creation record and
/// the worker's line in either order, each a correct run and each admitted.
#[test]
fn a_worker_may_write_before_or_after_its_own_creation_record() {
    let module = compiled(LEAF);
    let observation = reference(&module);
    for (schedule, prelude, runs) in SCHEDULES {
        let built = build_text(
            &format!("creation-leaf-{schedule}"),
            &format!("{prelude}{}", native_text(&module)),
        );
        for index in 0..runs {
            let (out, _) = run(&built);
            match schedule {
                "creator-held" => assert_eq!(first_line(&out), "5", "{out}"),
                "child-held" => assert_eq!(first_line(&out), "QCORE_TASK_SPAWN 1 0", "{out}"),
                _ => {}
            }
            observation
                .compare_stream(Stream::Out, &out)
                .unwrap_or_else(|e| panic!("{schedule} run {index}: {e}\n{out}"));
        }
    }
}

/// One step of a task, written by hand from the source and the runtime. The
/// scheduler below knows nothing of windows, steps or addresses.
enum Op {
    Write(&'static str),
    Create(usize),
    Join(usize),
}
use Op::{Create, Join, Write};

/// Every `stdout` some schedule performs: a task runs once created, a join waits
/// for the whole of the joined task, and nothing else orders two tasks. Task 0
/// is the root.
fn performed_streams(tasks: &[Vec<Op>]) -> BTreeSet<String> {
    // Per task, the next step; `None` before its creation.
    let mut start = vec![None; tasks.len()];
    start[0] = Some(0usize);
    let mut seen = BTreeSet::new();
    let mut pending = vec![(start, String::new())];
    let mut streams = BTreeSet::new();
    while let Some((at, text)) = pending.pop() {
        if !seen.insert((at.clone(), text.clone())) {
            continue;
        }
        let ended = |task: usize| at[task] == Some(tasks[task].len());
        if ended(0) {
            streams.insert(text);
            continue;
        }
        for task in 0..tasks.len() {
            let Some(op) = at[task].and_then(|step| tasks[task].get(step)) else {
                continue;
            };
            let (mut next, mut written) = (at.clone(), text.clone());
            match op {
                Write(line) => written = format!("{written}{line}\n"),
                Create(child) => next[*child] = Some(0),
                Join(child) if ended(*child) => {}
                Join(_) => continue,
            }
            next[task] = next[task].map(|step| step + 1);
            pending.push((next, written));
        }
    }
    streams
}

/// The runtime logs a creation after the call that performs it.
fn root_model() -> Vec<Vec<Op>> {
    vec![
        vec![
            Write("1"),
            Create(1),
            Write("QCORE_TASK_SPAWN 1 0"),
            Write("2"),
            Create(2),
            Write("QCORE_TASK_SPAWN 2 1"),
            Write("3"),
            Join(1),
            Write("QCORE_TASK_RESULT 1 I32 5"),
            Write("QCORE_TASK_JOIN 1"),
            Write("4"),
            Join(2),
            Write("QCORE_TASK_RESULT 2 I32 5"),
            Write("QCORE_TASK_JOIN 2"),
            Write("9"),
            Write("QCORE_TASK_RESULT 0 I32 5"),
        ],
        vec![Write("11"), Write("12")],
        vec![Write("21")],
    ]
}

fn nested_model() -> Vec<Vec<Op>> {
    vec![
        vec![
            Write("1"),
            Create(1),
            Write("QCORE_TASK_SPAWN 1 1"),
            Create(2),
            Write("QCORE_TASK_SPAWN 2 2"),
            Join(1),
            Write("QCORE_TASK_SPAWN 257 0"),
            Write("QCORE_TASK_RESULT 257 I32 5"),
            Write("QCORE_TASK_JOIN 257"),
            Write("QCORE_TASK_RESULT 1 I32 5"),
            Write("QCORE_TASK_JOIN 1"),
            Join(2),
            Write("QCORE_TASK_RESULT 2 I32 5"),
            Write("QCORE_TASK_JOIN 2"),
            Write("QCORE_TASK_RESULT 0 I32 5"),
        ],
        vec![Write("10"), Create(3), Write("13"), Join(3), Write("14")],
        vec![Write("30")],
        vec![Write("20")],
    ]
}

/// **The relation is the happens-before order, no looser and no stricter**, on
/// these two programs: the streams it admits are the streams the schedules of a
/// separate, hand-written model perform. And every one-line move out of that set
/// is refused.
#[test]
fn the_admitted_streams_are_exactly_the_performed_ones() {
    for (name, body, model, count) in [
        ("root", ROOT, root_model(), 108),
        ("nested", NESTED, nested_model(), 290),
    ] {
        let order = stdout_order(&reference(&compiled(body)));
        let performed = performed_streams(&model);
        let admitted: BTreeSet<String> =
            order.admitted_streams(4096).unwrap().into_iter().collect();
        assert_eq!(admitted, performed, "{name}");
        assert_eq!(admitted.len(), count, "{name}");

        let declared = order.declared_text();
        let lines: Vec<&str> = declared.lines().collect();
        let mut refused = 0;
        for from in 0..lines.len() {
            for to in 0..lines.len() {
                let mut moved = lines.clone();
                let line = moved.remove(from);
                moved.insert(to, line);
                let text: String = moved.iter().map(|line| format!("{line}\n")).collect();
                let verdict = order.compare_text(&text);
                assert_eq!(verdict.is_ok(), performed.contains(&text), "{name}: {text}");
                refused += usize::from(verdict.is_err());
            }
        }
        assert!(refused > 100, "{name}: {refused}");
    }
}

/// The declared stream with `line` moved to stand directly before `before`.
fn moved(text: &str, line: &str, before: &str) -> String {
    let mut all: Vec<&str> = text.lines().collect();
    let from = all.iter().position(|l| *l == line).unwrap();
    let taken = all.remove(from);
    let to = all.iter().position(|l| *l == before).unwrap();
    all.insert(to, taken);
    all.iter().map(|line| format!("{line}\n")).collect()
}

/// The orders that must stay refused, by name. The barrier this card removed
/// refused the first two; a creation record moved into its worker's window with
/// no step of the root would admit them. Windows alone admit every code 6 row.
#[test]
fn an_order_no_schedule_performs_is_refused() {
    let root = stdout_order(&reference(&compiled(ROOT)));
    let nested = stdout_order(&reference(&compiled(NESTED)));
    let by_windows =
        |order: &AdmittedReordering| AdmittedReordering::declare(order.records().to_vec()).unwrap();
    let last = "QCORE_TASK_RESULT 0 I32 5";
    let second = "QCORE_TASK_RESULT 2 I32 5";
    for (order, line, before, code, why) in [
        (
            &root,
            "21",
            "QCORE_TASK_SPAWN 1 0",
            6,
            "past an earlier creation record",
        ),
        (
            &nested,
            "30",
            "QCORE_TASK_SPAWN 1 1",
            6,
            "the same, past a nesting worker",
        ),
        (
            &root,
            "21",
            "2",
            6,
            "before its creation, an elder sibling live",
        ),
        (
            &root,
            "12",
            "4",
            6,
            "after its join was logged, a sibling live",
        ),
        (
            &root,
            "12",
            second,
            6,
            "after the root's line past its join",
        ),
        (&root, "11", "1", 4, "before anything was created"),
        (&root, "21", last, 4, "after the last join"),
        (&nested, "20", "10", 6, "nested, before its creation"),
        (
            &nested,
            "20",
            "QCORE_TASK_SPAWN 2 2",
            6,
            "nested, after its join",
        ),
        (
            &nested,
            "20",
            second,
            6,
            "nested, after the root joined its creator",
        ),
        (&nested, "20", "1", 4, "nested, before anything was created"),
        (&nested, "20", last, 4, "nested, after the last join"),
    ] {
        let text = moved(&order.declared_text(), line, before);
        let refusal = order.compare_text(&text).unwrap_err();
        assert_eq!(refusal.code(), code, "{why}: {refusal}\n{text}");
        let windows_alone = by_windows(order).compare_text(&text);
        assert_eq!(windows_alone.is_ok(), code == 6, "{why}");
    }
}

#[derive(Clone, Copy)]
enum Side {
    Before,
    After,
}

/// The emitted C with the one write of `value` taken out and put back beside the
/// write of `beside`: the same lines, performed by the wrong thread at the wrong
/// time.
fn misplaced(text: &str, value: &str, side: Side, beside: &str) -> String {
    let write_of = |value: &str| {
        let found: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("QCORE_IO_WRITE(") && l.contains(&format!("INT32_C({value})")))
            .collect();
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        found[0]
    };
    let (line, anchor) = (write_of(value), write_of(beside));
    let pair = match side {
        Side::Before => format!("{line}\n{anchor}"),
        Side::After => format!("{anchor}\n{line}"),
    };
    text.replacen(line, "", 1).replacen(anchor, &pair, 1)
}

/// Every schedule of every program admits the native stream, and a program
/// edited to write a line outside its life is refused under every schedule.
#[test]
fn native_streams_are_admitted_and_misplaced_lines_refused_under_every_delay() {
    use Side::{After, Before};
    for (name, body, wrong) in [
        (
            "root",
            ROOT,
            [
                ("21", Before, "2", 6),
                ("12", After, "4", 6),
                ("11", Before, "1", 4),
            ],
        ),
        (
            "nested",
            NESTED,
            [
                ("20", Before, "10", 6),
                ("20", After, "14", 6),
                ("20", Before, "1", 4),
            ],
        ),
    ] {
        let module = compiled(body);
        let observation = reference(&module);
        let text = native_text(&module);
        for (schedule, prelude, runs) in SCHEDULES {
            let built = build_text(
                &format!("creation-{name}-{schedule}"),
                &format!("{prelude}{text}"),
            );
            let mut distinct = BTreeSet::new();
            for index in 0..runs {
                let (out, _) = run(&built);
                observation
                    .compare_stream(Stream::Out, &out)
                    .unwrap_or_else(|e| panic!("{name} {schedule} run {index}: {e}\n{out}"));
                distinct.insert(out);
            }
            // Reported, never asserted.
            println!("{name} {schedule}: {runs} runs, {} orders", distinct.len());
            for (value, side, beside, code) in wrong {
                let built = build_text(
                    &format!("creation-{name}-{schedule}-wrong"),
                    &format!("{prelude}{}", misplaced(&text, value, side, beside)),
                );
                let (out, _) = run(&built);
                let refusal = observation.compare_stream(Stream::Out, &out).unwrap_err();
                assert_eq!(refusal.code(), code, "{name} {schedule} {value}: {out}");
            }
        }
    }
}

/// Refuse the creation of the task with this identity; perform every other.
fn refusing(identity: u64) -> String {
    format!(
        "#include <threads.h>
#define QCORE_TASK_CREATE(thread, start, record) \\
    ((record)->identity == {identity} ? thrd_error : thrd_create((thread), (start), (record)))
"
    )
}

/// **Why the record is not logged before the call.** Only `thrd_create` says
/// whether a task exists. As emitted, a creation that failed is logged as
/// `QCORE_TASK_CREATE_FAILED` and never as a spawn. With the log moved ahead of
/// the call, the same failure is observed as a spawn, and the reference run of
/// that failure refuses it.
#[test]
fn a_failed_creation_is_never_observed_as_a_spawn() {
    let log = "    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_TASK_SPAWN,
        record->identity, (uint64_t)worker_id, INT64_C(0), (const char *)0);
";
    let call = "    if (QCORE_TASK_CREATE(";
    let module = compiled(ROOT);
    let composed = module.checked.as_composed_tasks().unwrap();
    let text = native_text(&module);
    assert_eq!(
        (text.matches(log).count(), text.matches(call).count()),
        (1, 1)
    );
    let early = text
        .replacen(log, "", 1)
        .replacen(call, &format!("{log}{call}"), 1);
    // The first creation, whose failure ends the program at its error edge, and
    // the second, whose failure the program handles.
    for (identity, outcomes, spawns) in [(1, vec![false], 0), (2, vec![true, false], 1)] {
        let observation = execute_with_source_lines(
            composed.tasks(),
            &TaskExecutionScript {
                spawn_outcomes: outcomes,
                ..TaskExecutionScript::default()
            },
            &BTreeMap::new(),
            composed.sites(),
        )
        .unwrap();
        for (name, body, logged) in [("late", &text, spawns), ("early", &early, spawns + 1)] {
            let built = build_text(
                &format!("creation-refused-{name}-{identity}"),
                &format!("{}{body}", refusing(identity)),
            );
            for _ in 0..8 {
                let (out, _) = run(&built);
                assert_eq!(out.matches("QCORE_TASK_SPAWN ").count(), logged, "{out}");
                assert_eq!(out.matches("QCORE_TASK_CREATE_FAILED ").count(), 1, "{out}");
                let verdict = observation.compare_stream(Stream::Out, &out);
                assert_eq!(verdict.is_ok(), name == "late", "{name} {identity}: {out}");
            }
        }
    }
}

/// A join that fails closes no life: the workers may still write after it, and
/// nothing the root writes later is ordered after their lines.
#[test]
fn a_worker_the_root_never_joined_precedes_nothing() {
    let module = compiled(ROOT);
    let composed = module.checked.as_composed_tasks().unwrap();
    let observation = execute_with_source_lines(
        composed.tasks(),
        &TaskExecutionScript {
            join_outcomes: vec![false],
            ..TaskExecutionScript::default()
        },
        &BTreeMap::new(),
        composed.sites(),
    )
    .unwrap();
    assert!(observation.collects.is_empty());
    let order = stdout_order(&observation);
    let failed = "QCORE_TASK_JOIN_FAILED 1";
    let declared = order.declared_text();
    assert_eq!(declared.lines().last(), Some(failed));
    let late = format!("{}12\n", declared.replacen("12\n", "", 1));
    order.compare_text(&late).unwrap();
    let early = moved(&declared, "11", "QCORE_TASK_SPAWN 1 0");
    order.compare_text(&early).unwrap();
    // What precedes its creation still does.
    let refused = moved(&declared, "21", "QCORE_TASK_SPAWN 1 0");
    assert_eq!(order.compare_text(&refused).unwrap_err().code(), 6);
}

/// One run of each program under each schedule, no race reported.
#[cfg(target_os = "linux")]
#[test]
fn every_delay_runs_clean_under_thread_sanitizer() {
    for (name, body) in [("leaf", LEAF), ("root", ROOT), ("nested", NESTED)] {
        let module = compiled(body);
        let observation = reference(&module);
        for (schedule, prelude, _) in SCHEDULES {
            let run = thread_sanitizer::run(
                &format!("creation-{name}-{schedule}"),
                &format!("{prelude}{}", native_text(&module)),
                true,
            )
            .unwrap();
            assert!(run.clean, "{name} {schedule}: {}", run.stderr);
            observation
                .compare_stream(Stream::Out, &run.stdout)
                .unwrap_or_else(|e| panic!("{name} {schedule}: {e}\n{}", run.stdout));
        }
    }
}
