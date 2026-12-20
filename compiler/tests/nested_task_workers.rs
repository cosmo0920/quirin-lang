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

//! Card CONF-15 (`CONF-NESTED-WORKERS`): a spawned worker that opens its own
//! thread scope is admitted on the scoped-task route as
//! `ScopedNestedTasksV1`. The worker's own body is checked by the rules the
//! entry's is — every scope it opens is exited and every child it creates is
//! joined before it exits — and the ledger's completion guard refuses a task
//! with an unjoined child (`completion_admitted`, bound to
//! `QCore.NestedTaskWorkers.canComplete` below). Each admitted program here is
//! compiled, run natively and compared byte for byte with the reference run of
//! its own checked module; each refusal is a named boundary.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "../../tests/support/diagnostic_sink.rs"]
mod diagnostic_sink;

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::scoped_tasks::{TaskOutcome, completion_admitted};
use qcore_core::task_execution::{
    NESTED_ORDINAL_LIMIT, TaskExecutionObservation, TaskExecutionScript, execute_task_module,
    nested_child_identity, render_task_observation,
};

const HEAD: &str = "#import std.concurrency; concurrency checked;\n";

/// A copy chain: the entry spawns `outer`, which opens its own scope, spawns
/// `inner` and joins it before it returns.
const COPY_CHAIN: &str = r#"
fn inner(x: i32) -> i32 { return x; }
fn outer(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t inner(copy x) {
            Result::Ok { value: h } => {
                let v = join move h?;
                return v;
            }
            Result::Err { error: refused } => {
                return 0;
            }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s {
        let h = spawn s outer(copy x)?;
        let r = join move h?;
        return r;
    }
}
"#;

/// An owned Buffer moved down two levels and back up: custody crosses a
/// nested creation and a nested join.
const OWNED_CHAIN: &str = r#"
fn inner(buffer: own<Buffer> use one) -> own<Buffer> { return move buffer; }
fn outer(buffer: own<Buffer> use one) -> own<Buffer> effects { spawn, join, may_block } {
    thread scope t {
        match spawn t inner(move buffer) {
            Result::Ok { value: h } => {
                let back = join move h?;
                return move back;
            }
            Result::Err { error: refused } => {
                return move buffer;
            }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(42)?;
    thread scope s {
        match spawn s outer(move buffer) {
            Result::Ok { value: handle } => {
                let returned = join move handle?;
                let value = qcore_buffer_read(returned);
                drop returned;
                return value;
            }
            Result::Err { error: failure } => {
                let value = qcore_buffer_read(buffer);
                drop buffer;
                return value;
            }
        }
    }
}
"#;

/// Two workers, each with two children of its own that allocate, read and
/// drop a Buffer: four grandchildren whose threads may run in any order, and
/// whose events must still reach standard output in one order.
const FAN_OUT: &str = r#"
fn leaf(x: i32) -> i32 effects { alloc, throws<AllocError> } {
    let local = qcore_buffer_new(x)?;
    let seen = qcore_buffer_read(local);
    drop local;
    return seen;
}
fn branch(x: i32) -> i32 effects { spawn, join, may_block } {
    let y = 7;
    thread scope t {
        match spawn t leaf(copy x) {
            Result::Ok { value: first } => {
                match spawn t leaf(copy y) {
                    Result::Ok { value: second } => {
                        match join move first {
                            Result::Ok { value: a } => {
                                match join move second {
                                    Result::Ok { value: b } => { return b; }
                                    Result::Err { error: lost } => { return a; }
                                }
                            }
                            Result::Err { error: lost } => {
                                match join move second {
                                    Result::Ok { value: b } => { return b; }
                                    Result::Err { error: lost2 } => { return 0; }
                                }
                            }
                        }
                    }
                    Result::Err { error: refused } => {
                        match join move first {
                            Result::Ok { value: a } => { return a; }
                            Result::Err { error: lost } => { return 0; }
                        }
                    }
                }
            }
            Result::Err { error: refused } => {
                return 0;
            }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    let z = 9;
    thread scope s {
        let left = spawn s branch(copy x)?;
        match spawn s branch(copy z) {
            Result::Ok { value: right } => {
                let a = join move left?;
                let b = join move right?;
                return b;
            }
            Result::Err { error: refused } => {
                let a = join move left?;
                return a;
            }
        }
    }
}
"#;

/// The deepest chain the identity scheme admits: four spawns from the entry.
const DEPTH_FOUR: &str = r#"
fn w4(x: i32) -> i32 { return x; }
fn w3(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w4(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}
fn w2(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w3(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}
fn w1(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w2(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    thread scope s { let h = spawn s w1(copy x)?; let r = join move h?; return r; }
}
"#;

fn source(body: &str) -> String {
    format!("{HEAD}{body}")
}

fn compile(body: &str) -> qcore_compiler::CompiledModule {
    compile_files(
        &[SourceFile::new("nested-tasks.qr", source(body))],
        &CompileOptions::default(),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"))
}

fn refused(text: &str, fragment: &str) -> String {
    let errors = compile_files(
        &[SourceFile::new("nested-tasks.qr", text)],
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|error| error.message.contains(fragment)),
        "expected `{fragment}` in {errors:?}"
    );
    errors[0].code.to_string()
}

fn reference(
    module: &qcore_compiler::CompiledModule,
    spawns: Vec<bool>,
) -> TaskExecutionObservation {
    execute_task_module(
        module.checked.as_scoped_tasks().unwrap(),
        &TaskExecutionScript {
            spawn_outcomes: spawns,
            allocation_outcomes: vec![],
            join_outcomes: vec![],
        },
    )
    .unwrap()
}

#[test]
fn a_worker_that_opens_its_own_scope_is_admitted_as_the_nested_profile() {
    for body in [COPY_CHAIN, OWNED_CHAIN, FAN_OUT, DEPTH_FOUR] {
        let module = compile(body);
        assert_eq!(
            module.execution_profile,
            SourceExecutionProfile::ScopedNestedTasksV1
        );
        let c = module.c_source.as_ref().unwrap();
        assert!(
            c.contains("qcore_task_diag"),
            "the nested runtime is emitted"
        );
        assert!(c.contains("#define QCORE_TASK_DIAG_CAPACITY "));
    }
}

#[test]
fn the_reference_names_nested_tasks_hierarchically_and_joins_them_inside_their_creator() {
    let observation = reference(&compile(COPY_CHAIN), vec![]);
    assert_eq!(observation.root_outcome, TaskOutcome::I32(42));
    let rendered = render_task_observation(&observation);
    // The grandchild is task 257, the first child of task 1, and its whole
    // creation-to-join history sits inside task 1's, before task 1's result.
    let spawn = rendered.find("QCORE_TASK_SPAWN 257").expect(&rendered);
    let join = rendered.find("QCORE_TASK_JOIN 257").expect(&rendered);
    let outer_result = rendered.find("QCORE_TASK_RESULT 1 ").expect(&rendered);
    let outer_join = rendered.find("QCORE_TASK_JOIN 1\n").expect(&rendered);
    assert!(
        spawn < join && join < outer_result && outer_result < outer_join,
        "{rendered}"
    );
    let fan = render_task_observation(&reference(&compile(FAN_OUT), vec![]));
    for task in ["1", "2", "257", "258", "513", "514"] {
        assert!(fan.contains(&format!("QCORE_TASK_JOIN {task}\n")), "{fan}");
    }
    let deep = render_task_observation(&reference(&compile(DEPTH_FOUR), vec![]));
    assert!(deep.contains("QCORE_TASK_SPAWN 16843009 "), "{deep}");
}

#[test]
fn a_failed_nested_creation_takes_the_workers_own_error_edge() {
    let observation = reference(&compile(COPY_CHAIN), vec![true, false]);
    assert_eq!(observation.root_outcome, TaskOutcome::I32(0));
    let rendered = render_task_observation(&observation);
    assert!(!rendered.contains("QCORE_TASK_SPAWN 257"), "{rendered}");
}

#[test]
fn the_f02_trace_relation_refuses_a_nested_observation_rather_than_flatten_it() {
    // Premise P3 of `task_trace_relation` (every child's parent is the root)
    // is re-checked against the observation, never assumed: a nested run is
    // outside F02's relational comparison and is compared byte for byte.
    let observation = reference(&compile(COPY_CHAIN), vec![]);
    assert!(qcore_core::task_trace_relation::AdmittedCausalOrder::derive(&observation).is_err());
}

#[test]
fn leaf_only_modules_keep_their_runtime_bytes() {
    let leaf = source(
        r#"
fn worker(x: i32) -> i32 { return x; }
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s { let h = spawn s worker(copy x)?; let r = join move h?; return r; }
}
"#,
    );
    let module = compile_files(
        &[SourceFile::new("leaf.qr", &leaf)],
        &CompileOptions::default(),
    )
    .unwrap();
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ScopedCopyTasksV1
    );
    let c = module.c_source.as_ref().unwrap();
    assert!(!c.contains("qcore_task_diag"));
    assert!(!c.contains("QCORE_TASK_DIAG_CAPACITY"));
}

#[test]
fn a_worker_that_leaves_its_child_unjoined_is_refused() {
    let unjoined = source(
        r#"
fn inner(x: i32) -> i32 { return x; }
fn outer(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t inner(copy x) {
            Result::Ok { value: h } => { return 1; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return r; }
}
"#,
    );
    // The worker's own exit rule refuses the unjoined child at the worker's
    // return: the scope it opened is busy with an unjoined handle.
    assert_eq!(refused(&unjoined, "ScopeBusy("), "Q600");
}

#[test]
fn a_worker_that_propagates_its_own_creation_failure_is_refused() {
    // `SpawnError` stays the creator's: a worker cannot declare it, so a
    // nested creation is matched, never `?`-propagated.
    let propagating = source(
        r#"
fn inner(x: i32) -> i32 { return x; }
fn outer(x: i32) -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    thread scope t { let h = spawn t inner(copy x)?; let v = join move h?; return v; }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return r; }
}
"#,
    );
    assert_eq!(
        refused(&propagating, "SpawnError is reserved for task creation"),
        "Q600"
    );
}

#[test]
fn recursive_task_creation_is_refused() {
    let direct = source(
        r#"
fn outer(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t outer(copy x) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return r; }
}
"#,
    );
    assert_eq!(
        refused(&direct, "creates itself through a cycle of spawns"),
        "Q600"
    );
    let mutual = source(
        r#"
fn ping(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t pong(copy x) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn pong(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t ping(copy x) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    thread scope s { let h = spawn s ping(copy x)?; let r = join move h?; return r; }
}
"#,
    );
    assert_eq!(
        refused(&mutual, "creates itself through a cycle of spawns"),
        "Q600"
    );
}

#[test]
fn a_chain_five_spawns_deep_is_refused() {
    let five = source(&DEPTH_FOUR.replace(
        "fn w4(x: i32) -> i32 { return x; }",
        "fn w5(x: i32) -> i32 { return x; }
fn w4(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w5(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}",
    ));
    assert_eq!(refused(&five, "more than 4 spawns deep"), "Q600");
}

#[test]
fn nested_workers_outside_the_rendered_surface_are_refused_by_name() {
    let wide = source(
        r#"
fn inner(x: i64) -> i64 { return x; }
fn outer(x: i64) -> i64 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t inner(copy x) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return x; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x: i64 = 42;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return 0; }
}
"#,
    );
    assert_eq!(refused(&wide, "CONF-NESTED-WORKERS-SURFACE"), "Q600");
}

#[test]
fn the_composed_route_keeps_the_leaf_rule() {
    let printing = format!(
        "#import std.concurrency;\n#import std.io;\n#import std.fmt;\nconcurrency checked;\n{}",
        COPY_CHAIN.replace(
            "fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {\n    let x = 42;",
            "fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {\n    let x = 42;\n    x |> print dec;",
        )
    );
    refused(
        &printing,
        "spawned workers must be first-order leaf functions",
    );
}

#[test]
fn nested_identity_and_completion_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/nested_task_workers.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.NestedTaskWorkers");
    let mut harness = file.harness();
    let complete = harness.assert_table(
        "can_complete",
        |row| {
            completion_admitted(
                row.nat("open_scopes") as usize,
                row.nat("pending_reservations") as usize,
                row.nat("unjoined_children") as usize,
            )
        },
        |row| row.expected_bool(),
    );
    assert_eq!(complete.len(), 9);
    let identity = harness.assert_table(
        "child_identity",
        |row| nested_child_identity(row.nat("parent"), row.nat("ordinal")),
        |row| Some(row.expected_nat()),
    );
    assert_eq!(identity.len(), 9);
    let admitted = harness.assert_table(
        "ordinal_admitted",
        |row| nested_child_identity(0, row.nat("ordinal")).is_some(),
        |row| row.expected_bool(),
    );
    assert_eq!(admitted.len(), 7);
    harness.finish();
    assert_eq!(NESTED_ORDINAL_LIMIT, 255);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native {
    use super::*;
    use std::fs;
    use std::process::{Command, Output};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    const TRACK_BUFFER: &str = r#"
#include <stdio.h>
#include <stdlib.h>
static void *buffer_alloc(size_t size) { void *p = malloc(size); fprintf(stderr, "BUFFER_ALLOC %p\n", p); return p; }
static void buffer_free(void *p) { fprintf(stderr, "BUFFER_FREE %p\n", p); free(p); }
#define QCORE_BUFFER_MALLOC buffer_alloc
#define QCORE_BUFFER_FREE buffer_free
"#;

    /// Every creation by a non-root task fails: deterministic under any
    /// schedule, because it is decided by the child's own identity.
    const NESTED_CREATE_FAILS: &str = r#"
#include <threads.h>
#define QCORE_TASK_CREATE(thread, start, record) \
    (((struct qcore_task_start_record *)(record))->identity > 255 ? thrd_error \
        : thrd_create((thread), (start), (record)))
"#;

    fn run(module: &qcore_compiler::CompiledModule, header: Option<&str>) -> Output {
        let directory = std::env::temp_dir().join(format!(
            "qcore-nested-native-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let c = directory.join("module.c");
        let executable = directory.join("module");
        fs::write(
            &c,
            diagnostic_sink::instrument(module.c_source.as_ref().unwrap()),
        )
        .unwrap();
        let mut compiler =
            Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()));
        compiler.args(["-std=c11", "-pthread", "-Wall", "-Wextra", "-Werror"]);
        if cfg!(target_os = "macos") {
            compiler.arg("-I").arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/apple-threads"
            ));
        }
        if let Some(header) = header {
            let path = directory.join("fault.h");
            fs::write(&path, header).unwrap();
            compiler.arg("-include").arg(path);
        }
        let compiled = compiler
            .arg(&c)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&compiled.stderr),
            c.display()
        );
        let output = Command::new(executable).output().unwrap();
        fs::remove_dir_all(directory).unwrap();
        output
    }

    fn matches(module: &qcore_compiler::CompiledModule, output: &Output, spawns: Vec<bool>) {
        let observation = reference(module, spawns);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            render_task_observation(&observation)
        );
    }

    fn balanced(output: &Output, expected: usize) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut allocated = stderr
            .lines()
            .filter_map(|line| line.strip_prefix("BUFFER_ALLOC "))
            .collect::<Vec<_>>();
        let mut freed = stderr
            .lines()
            .filter_map(|line| line.strip_prefix("BUFFER_FREE "))
            .collect::<Vec<_>>();
        assert_eq!(allocated.len(), expected, "{stderr}");
        allocated.sort_unstable();
        freed.sort_unstable();
        assert_eq!(allocated, freed, "{stderr}");
    }

    #[test]
    fn nested_programs_run_natively_and_match_their_reference_byte_for_byte() {
        for (body, buffers) in [
            (COPY_CHAIN, 0),
            (OWNED_CHAIN, 1),
            (FAN_OUT, 4),
            (DEPTH_FOUR, 0),
        ] {
            let module = compile(body);
            // Several runs: the grandchildren's threads interleave freely, and
            // the observation must not depend on how.
            for _ in 0..5 {
                let output = run(&module, Some(TRACK_BUFFER));
                matches(&module, &output, vec![]);
                balanced(&output, buffers);
            }
        }
    }

    #[test]
    fn a_failed_nested_creation_matches_the_reference_natively() {
        let module = compile(COPY_CHAIN);
        let output = run(&module, Some(NESTED_CREATE_FAILS));
        matches(&module, &output, vec![true, false]);
        let module = compile(OWNED_CHAIN);
        let output = run(
            &module,
            Some(&format!("{TRACK_BUFFER}\n{NESTED_CREATE_FAILS}")),
        );
        matches(&module, &output, vec![true, false]);
        balanced(&output, 1);
    }
}
