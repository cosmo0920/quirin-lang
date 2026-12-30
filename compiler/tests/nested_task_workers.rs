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
//!
//! Card `CONF-NESTED-WORKERS-SURFACE` widens the values: fixed-width scalars
//! and value statements, typed Buffer payloads and records cross nested
//! creations and joins, each with its own native byte-identical run, the same
//! run under ASan/UBSan and (Linux) ThreadSanitizer. Raw pointers, closures that
//! spawn, `SpawnError` propagation and the composed-epoch route stay refused, each with
//! a control. The composed std-io route admits nested workers since card
//! `CONF-NESTED-WORKERS-STD-IO`.
//!
//! Card `CONF-NESTED-WORKERS-STACK-CELLS` adds stack cells: lent by a nested
//! worker to its children, and moved out of it. A lent cell is an address into
//! the creator's frame, so its programs also run under AddressSanitizer's
//! stack-use-after-return detection, whose power is shown on a mutated program
//! in which the frame does end first; every way a frame could end, or lose the
//! cell, before the join is refused.
//!
//! Card `CONF-NESTED-WORKERS-CLOSURE-SPAWN` adds leaf closures spawned by a
//! nested worker, in `nested_task_workers/closures.rs`.

#[path = "nested_task_workers/closures.rs"]
mod closures;

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "../../tests/support/diagnostic_sink.rs"]
mod diagnostic_sink;
#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::scoped_tasks::{TaskOutcome, completion_admitted};
use qcore_core::task_c_emit::nested_diagnostics_per_position;
use qcore_core::task_execution::{
    NESTED_ORDINAL_LIMIT, TaskExecutionObservation, TaskExecutionScript, execute_task_module,
    nested_child_identity, nested_surface_admitted, render_task_observation,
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

/// Fixed-width copies and value statements in the entry, a nested worker and
/// its children: signed 64-bit, unsigned 64-bit above `INT64_MAX`, `u8` and
/// `bool` results, each logged at its own type through the ordered queue.
const WIDE_CHAIN: &str = r#"
fn low(x: i64) -> i64 effects { throws<ArithmeticError> } { let y = x - 1; return y; }
fn high(x: u64) -> u64 effects { throws<ArithmeticError> } { let y = x + 1; return y; }
fn small(x: i64, y: i64) -> bool { let b = x < y; return b; }
fn narrow(x: i64) -> u8 effects { throws<ArithmeticError> } { let y = x as u8; return y; }
fn outer(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let base: i64 = -9223372036854775807;
    let big: u64 = 18446744073709551614;
    let doubled = x * 2;
    thread scope t {
        match spawn t low(copy base) {
            Result::Ok { value: a } => {
                match join move a {
                    Result::Ok { value: least } => {
                        match spawn t high(copy big) {
                            Result::Ok { value: b } => {
                                let most = join move b?;
                                match spawn t small(copy least, copy doubled) {
                                    Result::Ok { value: c } => {
                                        let less = join move c?;
                                        match spawn t narrow(copy doubled) {
                                            Result::Ok { value: d } => {
                                                let byte = join move d?;
                                                let wide = byte as i64;
                                                let sum = wide + doubled;
                                                return sum;
                                            }
                                            Result::Err { error: e } => { return doubled; }
                                        }
                                    }
                                    Result::Err { error: e } => { return doubled; }
                                }
                            }
                            Result::Err { error: e } => { return doubled; }
                        }
                    }
                    Result::Err { error: lost } => { return x; }
                }
            }
            Result::Err { error: refused } => { return x; }
        }
    }
}
fn main() -> i32 effects { throws<ArithmeticError>, throws<SpawnError>, spawn, join, may_block } {
    let x: i64 = 21;
    thread scope s {
        let h = spawn s outer(copy x)?;
        let r = join move h?;
        let n = r as i32;
        return n;
    }
}
"#;

/// A grandchild whose value statement faults: its `ArithmeticError` is an
/// ordinary worker error, collected by the nested worker, propagated from
/// there by `?` and collected again by the entry.
const WIDE_FAULT: &str = r#"
fn add(x: i64, y: i64) -> i64 effects { throws<ArithmeticError> } { let z = x + y; return z; }
fn outer(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let step: i64 = 1;
    thread scope t {
        match spawn t add(copy x, copy step) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return x; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x: i64 = 9223372036854775807;
    thread scope s {
        let h = spawn s outer(copy x)?;
        match join move h {
            Result::Ok { value: v } => { return 0; }
            Result::Err { error: fault } => { return 7; }
        }
    }
}
"#;

/// Float copies: a result is traced as its bit pattern.
const FLOAT_CHAIN: &str = r#"
fn half(x: f64) -> f64 { let two: f64 = 2.0; let y = x / two; return y; }
fn outer(x: f64) -> f64 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t half(copy x) {
            Result::Ok { value: h } => { let v = join move h?; let w = v + x; return w; }
            Result::Err { error: refused } => { return x; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x: f64 = 3.0;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return 0; }
}
"#;

/// Typed Buffer payloads: a `Buffer<u64>` moves two levels down and back and
/// is written on the way, while the nested worker lends its own `Buffer<i64>`
/// to a reader and its two halves to two writers.
const TYPED_BUFFERS: &str = r#"
fn bump(b: own<Buffer<u64>> use one) -> own<Buffer<u64>> {
    let u = qcore_buffer_write(b, 18446744073709551615);
    let v = qcore_buffer_read(b);
    return move b;
}
fn peek(r: borrow<Buffer<i64>>) -> i64 { let v = qcore_buffer_read(r); return v; }
fn poke(l: lend<Buffer<i64>>) -> unit { let u = qcore_buffer_write(l, 0, 9); return; }
fn outer(b: own<Buffer<u64>> use one) -> own<Buffer<u64>> effects { spawn, join, may_block } {
    thread scope t {
        match spawn t bump(move b) {
            Result::Ok { value: h } => {
                let back = join move h?;
                return move back;
            }
            Result::Err { error: refused } => { return move b; }
        }
    }
}
fn lender(x: i64) -> i64 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let own = qcore_buffer_new(x)?;
    thread scope t {
        match spawn t peek(read own share FULL) {
            Result::Ok { value: r } => {
                let seen = join move r?;
                match spawn t poke(lend own 0..4) {
                    Result::Ok { value: first } => {
                        match spawn t poke(lend own 4..8) {
                            Result::Ok { value: second } => {
                                join move first;
                                join move second;
                                let after = qcore_buffer_read(own);
                                drop own;
                                return after;
                            }
                            Result::Err { error: e } => { join move first; drop own; return seen; }
                        }
                    }
                    Result::Err { error: e } => { drop own; return seen; }
                }
            }
            Result::Err { error: refused } => { drop own; return x; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed: u64 = 5;
    let start: i64 = -1;
    let b = qcore_buffer_new(seed)?;
    thread scope s {
        match spawn s outer(move b) {
            Result::Ok { value: h } => {
                let back = join move h?;
                let v = qcore_buffer_read(back);
                drop back;
                match spawn s lender(copy start) {
                    Result::Ok { value: k } => { let seen = join move k?; return 1; }
                    Result::Err { error: e } => { return 2; }
                }
            }
            Result::Err { error: refused } => { drop b; return 4; }
        }
    }
}
"#;

/// A record that owns a Buffer moves two levels down and comes back whole
/// through both joins: its header and leaves are one result in the queue.
const RECORD_CHAIN: &str = r#"
type Tag { id: u16, weight: i64 }
type Job { tag: Tag, count: i32, data: own<Buffer<u32>> }
fn inner(job: Job use one) -> Job effects { mut } {
    let seen = qcore_buffer_read(job.data);
    let written = qcore_buffer_write(job.data, 64);
    job.count = 41;
    return move job;
}
fn outer(job: Job use one) -> Job effects { mut, spawn, join, may_block } {
    thread scope t {
        match spawn t inner(move job) {
            Result::Ok { value: h } => { let back = join move h?; return move back; }
            Result::Err { error: refused } => { return move job; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let start: u32 = 21;
    let data = qcore_buffer_new(start)?;
    let id: u16 = 9;
    let weight: i64 = -500;
    let tag = Tag { id: id, weight: weight };
    let job = Job { tag: tag, count: 1, data: data };
    thread scope s {
        match spawn s outer(move job) {
            Result::Ok { value: h } => {
                let done = join move h?;
                let n = done.count;
                drop done;
                return n;
            }
            Result::Err { error: failure } => { drop job; return 1; }
        }
    }
}
"#;

/// A nested worker lends its own stack cells: an `i32` cell to two readers at
/// once, which it reads itself while they run, and an `i64` cell to a third.
/// A Buffer allocated after the cells keeps the worker's first generation.
const CELL_LENT: &str = r#"
fn reader(cell: borrow<stack<i32>>) -> i32 { let seen = qcore_stack_read(cell); return seen; }
fn wide(cell: borrow<stack<i64>>) -> i64 effects { throws<ArithmeticError> } {
    let seen = qcore_stack_read(cell);
    let next = seen + 1;
    return next;
}
fn outer(x: i32, big: i64) -> i64 effects { alloc, throws<AllocError>, throws<ArithmeticError>, spawn, join, may_block } {
    let cell = qcore_stack_local(x);
    let far = qcore_stack_local(big);
    let own = qcore_buffer_new(x)?;
    let kept = qcore_buffer_read(own);
    drop own;
    thread scope t {
        match spawn t reader(read cell share 512) {
            Result::Ok { value: a } => {
                match spawn t reader(read cell share 512) {
                    Result::Ok { value: b } => {
                        let mine = qcore_stack_read(cell);
                        let one = join move a?;
                        let two = join move b?;
                        match spawn t wide(read far share FULL) {
                            Result::Ok { value: c } => {
                                let sum = join move c?;
                                return sum;
                            }
                            Result::Err { error: e } => { return big; }
                        }
                    }
                    Result::Err { error: e } => { let one = join move a?; return big; }
                }
            }
            Result::Err { error: e } => { return big; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<ArithmeticError>, throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    let big: i64 = 9223372036854775806;
    thread scope s {
        let h = spawn s outer(copy x, copy big)?;
        let r = join move h?;
        return x;
    }
}
"#;

/// The entry lends a cell to a nested worker, which reads it before and after
/// it lends a cell of its own two levels further down.
const CELL_DEEP: &str = r#"
fn leaf(cell: borrow<stack<u8>>) -> u8 { let seen = qcore_stack_read(cell); return seen; }
fn middle(cell: borrow<stack<u8>>) -> u8 effects { spawn, join, may_block } {
    let seen = qcore_stack_read(cell);
    let own = qcore_stack_local(seen);
    thread scope t {
        match spawn t leaf(read own share FULL) {
            Result::Ok { value: h } => {
                let v = join move h?;
                let again = qcore_stack_read(cell);
                return again;
            }
            Result::Err { error: refused } => { return seen; }
        }
    }
}
fn outer(cell: borrow<stack<i32>>) -> i32 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let seen = qcore_stack_read(cell);
    let small = seen as u8;
    let own = qcore_stack_local(small);
    thread scope t {
        match spawn t middle(read own share FULL) {
            Result::Ok { value: h } => {
                let v = join move h?;
                let again = qcore_stack_read(cell);
                return again;
            }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn main() -> i32 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let cell = qcore_stack_local(200);
    thread scope s {
        match spawn s outer(read cell share FULL) {
            Result::Ok { value: h } => { let r = join move h?; return r; }
            Result::Err { error: refused } => { return 1; }
        }
    }
}
"#;

/// A cell moves out of a nested worker into its child's own frame, where the
/// child lends it to a grandchild; a refused creation leaves it with the
/// worker, which reads it.
const CELL_MOVED: &str = r#"
fn leaf(cell: borrow<stack<i64>>) -> i64 { let seen = qcore_stack_read(cell); return seen; }
fn taker(cell: stack<i64> use one) -> i64 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t leaf(read cell share FULL) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { let v = qcore_stack_read(cell); return v; }
        }
    }
}
fn outer(x: i64) -> i64 effects { spawn, join, may_block } {
    let cell = qcore_stack_local(x);
    thread scope t {
        match spawn t taker(move cell) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { let v = qcore_stack_read(cell); return v; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, throws<ArithmeticError>, spawn, join, may_block } {
    let x: i64 = -77;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; let n = r as i32; return n; }
}
"#;

/// The same cells in a module whose workers are leaves: a cell lent by the
/// entry, then moved after the join, beside a Buffer.
const LEAF_CELLS: &str = r#"
fn reader(cell: borrow<stack<i32>>) -> i32 { let seen = qcore_stack_read(cell); return seen; }
fn taker(cell: stack<i32> use one) -> i32 { let seen = qcore_stack_read(cell); return seen; }
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let cell = qcore_stack_local(7);
    let own = qcore_buffer_new(3)?;
    drop own;
    thread scope s {
        let a = spawn s reader(read cell share FULL)?;
        let seen = join move a?;
        let b = spawn s taker(move cell)?;
        let got = join move b?;
        return got;
    }
}
"#;

/// The smallest nested lender: `outer`'s cell is read by its child.
const LENDER: &str = r#"
fn reader(cell: borrow<stack<i32>>) -> i32 { let seen = qcore_stack_read(cell); return seen; }
fn taker(cell: stack<i32> use one) -> i32 { let seen = qcore_stack_read(cell); return seen; }
fn outer(x: i32) -> i32 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let cell = qcore_stack_local(x);
    thread scope t {
        match spawn t reader(read cell share FULL) {
            Result::Ok { value: h } => { let v = join move h?; let w = v + x; return w; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}
fn main() -> i32 effects { throws<ArithmeticError>, throws<SpawnError>, spawn, join, may_block } {
    let x = 21;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; return r; }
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
    for body in [
        COPY_CHAIN,
        OWNED_CHAIN,
        FAN_OUT,
        DEPTH_FOUR,
        WIDE_CHAIN,
        WIDE_FAULT,
        FLOAT_CHAIN,
        TYPED_BUFFERS,
        RECORD_CHAIN,
        CELL_LENT,
        CELL_DEEP,
        CELL_MOVED,
    ] {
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
    // The failure enters the worker's own queue in program order: after the
    // allocation the worker made before it, not ahead of the whole queue.
    let lender = reference(&compile(TYPED_BUFFERS), vec![true, true, true, false]);
    let rendered = render_task_observation(&lender);
    let allocated = rendered.find("QCORE_BUFFER_ALLOC 2 ").expect(&rendered);
    let failed = rendered.find("QCORE_TASK_CREATE_FAILED ").expect(&rendered);
    let joined = rendered.find("QCORE_TASK_JOIN 2\n").expect(&rendered);
    assert!(allocated < failed && failed < joined, "{rendered}");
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
fn wide_values_and_records_reach_the_root_in_the_nested_order() {
    let wide = reference(&compile(WIDE_CHAIN), vec![]);
    assert_eq!(wide.root_outcome, TaskOutcome::I32(84));
    let rendered = render_task_observation(&wide);
    for line in [
        "QCORE_TASK_RESULT 257 I64 -9223372036854775808\n",
        "QCORE_TASK_RESULT 258 U64 18446744073709551615\n",
        "QCORE_TASK_RESULT 259 BOOL ",
        "QCORE_TASK_RESULT 260 U8 42\n",
        "QCORE_TASK_RESULT 1 I64 84\n",
    ] {
        assert!(rendered.contains(line), "{line}: {rendered}");
    }
    // The fault passes through the nested worker and reaches the entry.
    let fault = reference(&compile(WIDE_FAULT), vec![]);
    assert_eq!(fault.root_outcome, TaskOutcome::I32(7));
    let rendered = render_task_observation(&fault);
    for task in ["257", "1"] {
        assert!(
            rendered.lines().any(
                |line| line.starts_with(&format!("QCORE_TASK_RESULT {task} "))
                    && line.contains("ArithmeticError")
            ),
            "{rendered}"
        );
    }
    let record = reference(&compile(RECORD_CHAIN), vec![]);
    assert_eq!(record.root_outcome, TaskOutcome::I32(41));
    let rendered = render_task_observation(&record);
    for task in ["257", "1"] {
        assert!(
            rendered.contains(&format!("QCORE_TASK_RESULT {task} RECORD 4\n")),
            "{rendered}"
        );
    }
}

/// The queue bound the emitter declares covers every nested task's queue: the
/// lines a non-root task holds are the lines between its spawn and its result.
#[test]
fn the_declared_queue_capacity_uses_the_bound_the_model_proves() {
    let module = compile(RECORD_CHAIN);
    let tasks = module.checked.as_scoped_tasks().unwrap().module();
    let arguments = tasks
        .functions
        .values()
        .map(|function| function.parameters.len())
        .max()
        .unwrap();
    let positions = |name: &str| {
        tasks
            .functions
            .values()
            .find(|function| function.name == name)
            .unwrap()
            .blocks
            .values()
            .map(|block| block.instructions.len() + 1)
            .sum::<usize>()
    };
    // `outer` creates `inner` once, so its bound is both bodies' positions.
    let expected =
        (positions("inner") + positions("outer")) * nested_diagnostics_per_position(arguments, 4);
    let c = module.c_source.as_ref().unwrap();
    assert!(
        c.contains(&format!("#define QCORE_TASK_DIAG_CAPACITY {expected}\n")),
        "{expected}"
    );
}

#[test]
fn raw_pointers_stay_refused_by_name_in_a_nested_module() {
    // The pointer sits in the entry, in a leaf, or is taken of the nested
    // worker's own cell; each refuses the whole module by name.
    for text in [
        COPY_CHAIN.replace(
            "    let x = 42;\n",
            "    let x = 42;\n    let p = qcore_raw_ptr(x);\n",
        ),
        COPY_CHAIN.replace(
            "fn inner(x: i32) -> i32 { return x; }",
            "fn inner(x: i32) -> i32 { let p = qcore_raw_ptr(x); return x; }",
        ),
        LENDER.replace(
            "    thread scope t {",
            "    let p = qcore_raw_ptr(cell);\n    thread scope t {",
        ),
    ] {
        assert!(text.contains("qcore_raw_ptr"));
        assert_eq!(
            refused(&source(&text), "CONF-NESTED-WORKERS-SURFACE"),
            "Q600"
        );
    }
}

/// A nested worker's frame cannot end while a child holds its cell, by any
/// exit, and the cell cannot leave the frame before the join either.
#[test]
fn a_nested_frame_exit_or_cell_loss_before_the_join_is_refused() {
    assert_eq!(
        reference(&compile(LENDER), vec![]).root_outcome,
        TaskOutcome::I32(42)
    );
    let joined = "let v = join move h?; let w = v + x; return w;";
    for (before_join, code, fragment) in [
        // A return, and the error edge of a value statement.
        ("return 1;", "Q600", "cleanup preempted"),
        (
            "let w = x + 1; let v = join move h?; return v;",
            "Q600",
            "cleanup preempted",
        ),
        (
            "drop cell; let v = join move h?; return v;",
            "Q600",
            "LoanOutstanding",
        ),
        (
            "match spawn t taker(move cell) {
                Result::Ok { value: k } => { let a = join move k?; let v = join move h?; return v; }
                Result::Err { error: e } => { let v = join move h?; return v; }
            }",
            "Q600",
            "LoanOutstanding",
        ),
    ] {
        let text = LENDER.replace(joined, before_join);
        assert_ne!(text, LENDER);
        assert_eq!(refused(&source(&text), fragment), code, "{before_join}");
    }
}

#[test]
fn a_cell_is_lent_or_moved_once_and_a_borrow_is_not_lent_on() {
    // A moved-away cell is gone from the worker that made it.
    let moved = LENDER
        .replace("reader(read cell share FULL)", "taker(move cell)")
        .replace(
            "let w = v + x; return w;",
            "let w = qcore_stack_read(cell); return w;",
        );
    assert_eq!(
        refused(&source(&moved), "is not an initialized stack local"),
        "Q600"
    );
    // A borrower owns nothing it could lend to a child of its own.
    let relent = CELL_DEEP.replace("leaf(read own share FULL)", "leaf(read cell share FULL)");
    assert_ne!(relent, CELL_DEEP);
    assert_eq!(
        refused(
            &source(&relent),
            "capture type does not match worker parameter"
        ),
        "Q020"
    );
}

#[test]
fn stack_cells_reach_the_root_without_an_event_or_a_generation_of_their_own() {
    let lent = render_task_observation(&reference(&compile(CELL_LENT), vec![]));
    // The Buffer allocated after two cells is still the worker's first
    // generation, and a lent cell is not a Buffer loan.
    assert!(
        lent.contains("QCORE_BUFFER_ALLOC 1 4294967297 42\n"),
        "{lent}"
    );
    assert!(!lent.contains("LOAN") && !lent.contains("RETURN"), "{lent}");
    assert!(
        lent.contains("QCORE_TASK_RESULT 259 I64 9223372036854775807\n"),
        "{lent}"
    );
    assert_eq!(
        reference(&compile(CELL_DEEP), vec![]).root_outcome,
        TaskOutcome::I32(200)
    );
    // The cell arrives by value, or stays with the worker its move was
    // refused to: the outcome is the same either way.
    for spawns in [vec![], vec![true, false], vec![true, true, false]] {
        assert_eq!(
            reference(&compile(CELL_MOVED), spawns).root_outcome,
            TaskOutcome::I32(-77)
        );
    }
}

/// A nested worker that fails after the join reclaims its cell on the way out
/// and its error passes through the entry.
fn faulting_lender() -> String {
    LENDER.replace("let x = 21;", "let x = 2147483647;")
}

#[test]
fn a_moved_cell_lives_in_its_receivers_frame_and_an_error_exit_reclaims_a_cell() {
    let module = compile(CELL_MOVED);
    let taker = module
        .checked
        .as_scoped_tasks()
        .unwrap()
        .module()
        .functions
        .values()
        .find(|function| function.name == "taker")
        .unwrap();
    let slot = taker.parameters[0].0;
    assert!(module.c_source.as_ref().unwrap().contains(&format!(
        "    s_{slot}.value = args[0];\n    s_{slot}.value.buffer = (struct qcore_buffer *)(void *)&s_{slot}.value;\n"
    )));
    let fault = reference(&compile(&faulting_lender()), vec![]);
    assert!(
        matches!(&fault.root_outcome, TaskOutcome::Error(tag) if tag.contains("ArithmeticError")),
        "{fault:?}"
    );
}

/// No event names a cell's crossing, so the trace relation refuses the run
/// rather than admit an order that omits it.
#[test]
fn the_f02_trace_relation_refuses_a_run_that_hands_over_a_stack_cell() {
    use qcore_core::task_trace_relation::{
        AdmittedCausalOrder, TraceDeriveError, TraceRelationViolation, reference_trace,
    };
    let observation = reference(&compile(LEAF_CELLS), vec![]);
    // The trace alone would be admitted: the task table is what refuses it.
    AdmittedCausalOrder::declare(reference_trace(&observation).unwrap()).unwrap();
    assert!(matches!(
        AdmittedCausalOrder::derive(&observation),
        Err(TraceDeriveError::Violation(
            TraceRelationViolation::UnallocatedUse { .. }
        ))
    ));
}

/// The nested join discipline does not depend on the value type: a wide child
/// left unjoined refuses the worker's return exactly as an `i32` child does.
#[test]
fn an_unjoined_wide_child_is_refused() {
    let unjoined = source(&FLOAT_CHAIN.replace(
        "{ let v = join move h?; let w = v + x; return w; }",
        "{ return x; }",
    ));
    assert_eq!(refused(&unjoined, "ScopeBusy("), "Q600");
}

/// A join failure is scripted for the entry's joins only: inside a nested
/// worker the reference has no non-returning run to give, so it errs.
#[test]
fn a_join_failure_scripted_inside_a_nested_worker_is_refused() {
    let module = compile(FLOAT_CHAIN);
    let run = execute_task_module(
        module.checked.as_scoped_tasks().unwrap(),
        &TaskExecutionScript {
            spawn_outcomes: vec![],
            allocation_outcomes: vec![],
            join_outcomes: vec![false],
        },
    );
    assert!(run.is_err(), "{run:?}");
}

#[test]
fn the_composed_std_io_route_admits_nested_workers() {
    // Card CONF-NESTED-WORKERS-STD-IO; `obs_reordering/nested.rs` owns the lines
    // nested workers write. Here only the entry writes.
    let admitted = |text: &str| {
        let module = compile_files(
            &[SourceFile::new("nested-tasks.qr", text)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|errors| panic!("{errors:?}"));
        assert_eq!(
            module.execution_profile,
            SourceExecutionProfile::ComposedStdIoTasksV1
        );
        let certificate = module.checked.as_composed_tasks().unwrap().certificate();
        assert!(!certificate.admits_reordering, "no worker writes");
    };
    let printing = format!(
        "#import std.concurrency;\n#import std.io;\n#import std.fmt;\nconcurrency checked;\n{}",
        COPY_CHAIN.replace(
            "fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {\n    let x = 42;",
            "fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {\n    let x = 42;\n    x |> print dec;",
        )
    );
    admitted(&printing);
    let wide = format!(
        "#import std.concurrency;\n#import std.io;\n#import std.fmt;\nconcurrency checked;\n{}",
        FLOAT_CHAIN
            .replace(
                "fn main() -> i32 effects { throws<SpawnError>",
                "fn main() -> i32 effects { io, throws<SpawnError>",
            )
            .replace("return 0; }", "print dec r; return 0; }")
    );
    admitted(&wide);
}

/// `precedes`, the order a line's chain of creators gives it, is the Lean model's
/// (cards CONF-NESTED-WORKERS-STD-IO and OBS-REORDERING-SPAWN-RECORD).
#[test]
fn nested_line_order_vectors_match_lean() {
    use qcore_core::obs_reordering::{Address, CreatorInterval, precedes};
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/nested_obs_reordering.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.NestedObsReordering");
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "precedes",
        |row| {
            // A step that opens at 0 is absent: steps are counted from 1.
            let address = |side: &str| -> Address {
                [1, 2]
                    .map(|level| CreatorInterval {
                        creator: row.nat(&format!("{side}_creator{level}")),
                        opens: row.nat(&format!("{side}_opens{level}")),
                        closes: row.nat(&format!("{side}_closes{level}")),
                    })
                    .into_iter()
                    .filter(|step| step.opens != 0)
                    .collect()
            };
            precedes(&address("x"), &address("y"))
        },
        |row| row.expected_bool(),
    );
    assert_eq!(rows.len(), 28);
    harness.finish();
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
    let surface = harness.assert_table(
        "surface_admitted",
        |row| nested_surface_admitted(row.bool("stack_cells"), row.bool("raw_pointers")),
        |row| row.expected_bool(),
    );
    assert_eq!(surface.len(), 4);
    let per_position = harness.assert_table(
        "diagnostics_per_position",
        |row| {
            nested_diagnostics_per_position(
                row.nat("arguments") as usize,
                row.nat("record_leaves") as usize,
            ) as u64
        },
        |row| row.expected_nat(),
    );
    assert_eq!(per_position.len(), 8);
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

    pub(super) const TRACK_BUFFER: &str = r#"
#include <stdio.h>
#include <stdlib.h>
static void *buffer_alloc(size_t size) { void *p = malloc(size); fprintf(stderr, "BUFFER_ALLOC %p\n", p); return p; }
static void buffer_free(void *p) { fprintf(stderr, "BUFFER_FREE %p\n", p); free(p); }
#define QCORE_BUFFER_MALLOC buffer_alloc
#define QCORE_BUFFER_FREE buffer_free
"#;

    /// Every creation by a non-root task fails: deterministic under any
    /// schedule, because it is decided by the child's own identity.
    pub(super) const NESTED_CREATE_FAILS: &str = r#"
#include <threads.h>
#define QCORE_TASK_CREATE(thread, start, record) \
    (((struct qcore_task_start_record *)(record))->identity > 255 ? thrd_error \
        : thrd_create((thread), (start), (record)))
"#;

    /// The builds every wide program runs under: plain, UBSan at two
    /// optimisation levels, and ASan with UBSan.
    pub(super) const BUILDS: [&[&str]; 4] = [
        &["-O2"],
        &["-O0", "-fsanitize=undefined", "-fno-sanitize-recover=all"],
        &["-O2", "-fsanitize=undefined", "-fno-sanitize-recover=all"],
        &[
            "-O1",
            "-fsanitize=address,undefined",
            "-fno-sanitize-recover=all",
        ],
    ];

    /// The maintained sink with its fixed-width, typed-payload and float arms.
    pub(super) fn wide_sink(module: &qcore_compiler::CompiledModule) -> String {
        use qcore_compiler::diagnostic_log_c_emit::{with_float_payloads, with_float_results};
        with_float_payloads(&with_float_results(&diagnostic_sink::instrument_typed(
            module.c_source.as_ref().unwrap(),
            true,
        )))
    }

    fn run(module: &qcore_compiler::CompiledModule, header: Option<&str>) -> Output {
        run_text(
            &diagnostic_sink::instrument(module.c_source.as_ref().unwrap()),
            header,
            &[],
        )
    }

    pub(super) fn run_text(text: &str, header: Option<&str>, flags: &[&str]) -> Output {
        run_text_with_binding(text, header, flags, true)
    }

    /// Card `ASAN-TASK-WORKERS-UNREGISTERED`: AddressSanitizer on Linux
    /// intercepts `pthread_create` and not C11 `thrd_create`, so a worker
    /// created with `thrd_create` has no fake stack (stack-use-after-return is
    /// silent) and its allocations are missed by LeakSanitizer. When
    /// `bind_asan_threads` is `true` and `flags` enables `-fsanitize=address`,
    /// `thread_sanitizer::PTHREAD_BINDING` is prepended via `-include` before
    /// any caller header so every worker thread is registered without changing
    /// any emitted byte.
    pub(super) fn run_text_with_binding(
        text: &str,
        header: Option<&str>,
        flags: &[&str],
        bind_asan_threads: bool,
    ) -> Output {
        let directory = std::env::temp_dir().join(format!(
            "qcore-nested-native-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let c = directory.join("module.c");
        let executable = directory.join("module");
        fs::write(&c, text).unwrap();
        let mut compiler =
            Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()));
        compiler.args(["-std=c11", "-pthread", "-Wall", "-Wextra", "-Werror"]);
        compiler.args(flags);
        if cfg!(target_os = "macos") {
            compiler.arg("-I").arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/apple-threads"
            ));
        }
        #[cfg(target_os = "linux")]
        if bind_asan_threads && flags.iter().any(|flag| flag.contains("-fsanitize=address")) {
            let binding = directory.join("asan_pthread_binding.h");
            fs::write(&binding, thread_sanitizer::PTHREAD_BINDING).unwrap();
            compiler.arg("-include").arg(binding);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = bind_asan_threads;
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

    pub(super) fn matches(
        module: &qcore_compiler::CompiledModule,
        output: &Output,
        spawns: Vec<bool>,
    ) {
        let observation = reference(module, spawns);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            render_task_observation(&observation)
        );
    }

    pub(super) fn balanced(output: &Output, expected: usize) {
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

    const WIDE: [(&str, usize); 8] = [
        (WIDE_CHAIN, 0),
        (WIDE_FAULT, 0),
        (FLOAT_CHAIN, 0),
        (TYPED_BUFFERS, 2),
        (RECORD_CHAIN, 1),
        (CELL_LENT, 1),
        (CELL_DEEP, 0),
        (CELL_MOVED, 0),
    ];

    #[test]
    fn wide_nested_programs_match_their_reference_in_every_build() {
        for (body, buffers) in WIDE {
            let module = compile(body);
            let text = wide_sink(&module);
            for flags in BUILDS {
                for _ in 0..3 {
                    let output = run_text(&text, Some(TRACK_BUFFER), flags);
                    matches(&module, &output, vec![]);
                    balanced(&output, buffers);
                }
            }
        }
    }

    /// Card `CONF-LIFETIME-NATIVE-HANDLE-IDENTITY`: the emission that names
    /// Buffer uses by their handles prints the same trace. A module's own
    /// emission is the plain one unless it carries a liveness claim.
    #[test]
    fn naming_uses_by_handle_changes_no_trace() {
        use qcore_core::task_c_emit::emit_task_c11_naming_handles;
        let compiled = |source: &str| {
            compile_files(
                &[SourceFile::new("handles.qr", source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|errors| panic!("{errors:?}"))
        };
        let flat = [
            include_str!("fixtures/ct/CT01/case.qr"),
            include_str!("fixtures/ct/CT03/case.qr"),
            include_str!("fixtures/ct/CT17/case.qr"),
            include_str!("fixtures/ct/CT07/case.qr"),
        ];
        let nested = [
            COPY_CHAIN,
            OWNED_CHAIN,
            FAN_OUT,
            TYPED_BUFFERS,
            RECORD_CHAIN,
        ];
        let mut plain = 0;
        for mut module in flat
            .into_iter()
            .map(compiled)
            .chain(nested.into_iter().map(compile))
        {
            let tasks = module.checked.as_scoped_tasks().unwrap();
            let claimed = matches!(
                tasks.generation_liveness(),
                qcore_core::generation_liveness::GenerationLiveness::Checked(_)
            );
            plain += usize::from(!claimed);
            let own = module.c_source.as_ref().unwrap();
            assert_eq!(own.contains("uint64_t given"), claimed);
            let named = emit_task_c11_naming_handles(tasks).source;
            assert!(named.contains("if (buffer->generation != given)"));
            module.c_source = Some(named);
            let text = wide_sink(&module);
            for flags in BUILDS {
                matches(&module, &run_text(&text, None, flags), vec![]);
            }
        }
        // Only CT01, CT03, and CT17 carry the claim.
        assert_eq!(plain, 6);
    }

    #[test]
    fn a_failed_nested_creation_of_a_wide_worker_matches_the_reference() {
        // Every creation by a non-root task fails, so the record and the typed
        // Buffer come back to the nested worker that still owns them.
        for (body, buffers) in WIDE {
            let module = compile(body);
            // The entry's own creations succeed and every nested one fails.
            let spawns = if body == TYPED_BUFFERS {
                vec![true, false, true, false]
            } else {
                vec![true, false]
            };
            for flags in BUILDS {
                let output = run_text(
                    &wide_sink(&module),
                    Some(&format!("{TRACK_BUFFER}\n{NESTED_CREATE_FAILS}")),
                    flags,
                );
                matches(&module, &output, spawns.clone());
                balanced(&output, buffers);
            }
        }
    }

    /// ThreadSanitizer over the unforced schedule, with the harness's pthread
    /// binding: no race is reported and the output is still the reference's.
    #[cfg(target_os = "linux")]
    #[test]
    fn wide_nested_programs_run_clean_under_thread_sanitizer() {
        for (index, (body, _)) in WIDE.into_iter().enumerate() {
            let module = compile(body);
            let run =
                thread_sanitizer::run(&format!("nested-wide-{index}"), &wide_sink(&module), true)
                    .unwrap();
            assert!(run.clean, "{}", run.stderr);
            assert_eq!(
                run.stdout,
                render_task_observation(&reference(&module, vec![]))
            );
        }
    }
    /// A leaf-only module's cells match their reference too.
    #[test]
    fn stack_cells_of_a_leaf_only_module_match_their_reference() {
        let module = compile(LEAF_CELLS);
        for flags in BUILDS {
            let output = run_text(&wide_sink(&module), Some(TRACK_BUFFER), flags);
            matches(&module, &output, vec![]);
            balanced(&output, 1);
        }
    }

    /// Every frame gets a fake stack that outlives it, whatever the runtime's
    /// default is, so a read through a dead frame's address is reported. The
    /// threads must be ones AddressSanitizer registers: `run_text` prepends
    /// [`thread_sanitizer::PTHREAD_BINDING`] on Linux for every
    /// `-fsanitize=address` build so `pthread_create` is intercepted instead of
    /// unregistered `thrd_create`.
    #[cfg(target_os = "linux")]
    pub(super) const USE_AFTER_RETURN: &[&str] = &[
        "-O1",
        "-fsanitize=address,undefined",
        "-fsanitize-address-use-after-return=always",
        "-fno-sanitize-recover=all",
    ];

    #[cfg(target_os = "linux")]
    #[test]
    fn stack_cell_programs_run_clean_under_stack_use_after_return_detection() {
        let faulting = faulting_lender();
        for (body, buffers) in [
            (LENDER, 0),
            (faulting.as_str(), 0),
            (CELL_LENT, 1),
            (CELL_DEEP, 0),
            (CELL_MOVED, 0),
        ] {
            let module = compile(body);
            for _ in 0..5 {
                let output = run_text(&wide_sink(&module), Some(TRACK_BUFFER), USE_AFTER_RETURN);
                matches(&module, &output, vec![]);
                balanced(&output, buffers);
            }
            let refused = run_text(
                &wide_sink(&module),
                Some(&format!("{TRACK_BUFFER}\n{NESTED_CREATE_FAILS}")),
                USE_AFTER_RETURN,
            );
            matches(&module, &refused, vec![true, false]);
            balanced(&refused, buffers);
        }
    }

    /// The control for the run above. The emitted `LENDER` is broken so that
    /// `outer` returns without joining its child, which reads the lent cell
    /// only once that frame is gone (`outer`'s thread stays, and joins it
    /// afterwards). The same build must report the read.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_frame_that_ends_before_the_join_is_reported_by_the_sanitizer() {
        let mut text = wide_sink(&compile(LENDER));
        let mut edit = |old: &str, new: &str| {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text = text.replacen(old, new, 1);
        };
        edit(
            "static int qcore_task_trampoline(void *pointer) {",
            "#include <stdatomic.h>
static atomic_int frame_gone;
static struct qcore_task_start_record *unjoined;
static int qcore_task_trampoline(void *pointer) {",
        );
        edit(
            "    record->result = record->worker(record->arguments, &record->context);\n",
            "    record->result = record->worker(record->arguments, &record->context);
    if (record->identity == 1) {
        int status;
        atomic_store(&frame_gone, 1);
        (void)thrd_join(unjoined->thread, &status);
    }\n",
        );
        // The child's read of the borrowed cell: `reader` is function 0.
        let body = text
            .rfind("static struct qcore_task_result qcore_task_fn_0(")
            .unwrap();
        let read = body + text[body..].find("qcore_block_0: ;\n").unwrap();
        text.insert_str(
            read + "qcore_block_0: ;\n".len(),
            "    while (!atomic_load(&frame_gone)) thrd_yield();\n",
        );
        // `outer` is function 2: its collection hands the child over instead.
        let body = text
            .rfind("static struct qcore_task_result qcore_task_fn_2(")
            .unwrap();
        let call = body + text[body..].find("qcore_task_collect(").unwrap();
        let end = call + text[call..].find(';').unwrap();
        let handle = text[call..end]
            .strip_prefix("qcore_task_collect(")
            .unwrap()
            .strip_suffix(", context)")
            .unwrap()
            .to_owned();
        text.replace_range(
            call..end,
            &format!("(unjoined = {handle}, (struct qcore_task_result){{.kind = 1}})"),
        );
        let output = run_text(&text, None, USE_AFTER_RETURN);
        assert!(!output.status.success(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("stack-use-after-return"), "{stderr}");
    }

    /// Card `ASAN-TASK-WORKERS-UNREGISTERED`: controls for `BUILDS`'s ASan
    /// configuration (`BUILDS[3]`). Unbound (`thrd_create`), a spawned worker
    /// loses both stack-use-after-return detection and LeakSanitizer leak
    /// detection for worker allocations; routed through
    /// `thread_sanitizer::PTHREAD_BINDING`, `run_text` reports all three
    /// planted worker defects (use-after-return, worker leak, and
    /// stack-buffer-overflow).
    #[cfg(target_os = "linux")]
    #[test]
    fn asan_build_catches_worker_use_after_return_stack_overflow_and_leaks() {
        let asan_flags = BUILDS
            .iter()
            .copied()
            .find(|flags| flags.iter().any(|flag| flag.contains("-fsanitize=address")))
            .expect("BUILDS must carry an ASan configuration");

        let worker_uar = r#"
#include <threads.h>
static volatile int *dead_ptr;
__attribute__((noinline)) static void make_dead(void) {
    int local = 42;
    dead_ptr = &local;
}
static int worker(void *arg) {
    (void)arg;
    make_dead();
    return *dead_ptr;
}
int main(void) {
    thrd_t t;
    int r = 0;
    if (thrd_create(&t, worker, 0) != thrd_success) return 2;
    thrd_join(t, &r);
    return r == 12345;
}
"#;
        let unbound_uar = run_text_with_binding(worker_uar, None, asan_flags, false);
        assert!(
            unbound_uar.status.success(),
            "control: unregistered thrd_create worker is expected to miss stack-use-after-return: {unbound_uar:?}"
        );
        let bound_uar = run_text(worker_uar, None, asan_flags);
        assert!(!bound_uar.status.success(), "{bound_uar:?}");
        let uar_stderr = String::from_utf8_lossy(&bound_uar.stderr);
        assert!(
            uar_stderr.contains("stack-use-after-return"),
            "{uar_stderr}"
        );

        let worker_leak = r#"
#include <stdlib.h>
#include <threads.h>
static int worker(void *arg) {
    (void)arg;
    void *volatile p = malloc(64);
    p = 0;
    (void)p;
    return 0;
}
int main(void) {
    thrd_t t;
    int r = 0;
    if (thrd_create(&t, worker, 0) != thrd_success) return 2;
    thrd_join(t, &r);
    return r;
}
"#;
        let unbound_leak = run_text_with_binding(worker_leak, None, asan_flags, false);
        assert!(
            unbound_leak.status.success(),
            "control: unregistered thrd_create worker is expected to miss LeakSanitizer: {unbound_leak:?}"
        );
        let bound_leak = run_text(worker_leak, None, asan_flags);
        assert!(!bound_leak.status.success(), "{bound_leak:?}");
        let leak_stderr = String::from_utf8_lossy(&bound_leak.stderr);
        assert!(leak_stderr.contains("LeakSanitizer"), "{leak_stderr}");

        let worker_bof = r#"
#include <threads.h>
static volatile int idx = 5;
static int worker(void *arg) {
    (void)arg;
    int arr[4] = {1, 2, 3, 4};
    int *volatile p = arr;
    return p[idx];
}
int main(void) {
    thrd_t t;
    int r = 0;
    if (thrd_create(&t, worker, 0) != thrd_success) return 2;
    thrd_join(t, &r);
    return r == 12345;
}
"#;
        let bound_bof = run_text(worker_bof, None, asan_flags);
        assert!(!bound_bof.status.success(), "{bound_bof:?}");
        let bof_stderr = String::from_utf8_lossy(&bound_bof.stderr);
        assert!(bof_stderr.contains("stack-buffer-overflow"), "{bof_stderr}");
    }
}
