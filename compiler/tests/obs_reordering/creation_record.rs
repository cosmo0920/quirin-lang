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
fn one(x: i32) -> i32 effects { io } { print dec 11; print dec 12; return x; }
fn two(x: i32) -> i32 effects { io } { print dec 21; return x; }
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    print dec 1;
    thread scope s {
        let a = spawn s one(copy x)?;
        print dec 2;
        match spawn s two(copy x) {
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
#include <time.h>
#define QCORE_TASK_CREATE(thread, start, record) \
    (thrd_sleep(&(struct timespec){.tv_nsec = 2000000}, NULL), \
     thrd_create((thread), (start), (record)))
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
