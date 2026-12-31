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

//! Card `W48-QR-TASK-RECORD-EPOCH`: record declarations, record captures, and
//! record results on the composed epoch route (`source.epoch.tasks.v1`).
//!
//! * A scalar-only record crosses spawn by `copy` (one `copy;` per flattened
//!   scalar leaf) and returns with `0` retained buffers (`ReleasedInWorker`).
//! * An owning record crosses spawn by `move` (one `copy;` per scalar leaf,
//!   one `move;` per owned `Buffer` leaf, nested records flattened depth-first)
//!   and returns with `retained_buffers == k` (`k >= 1`), requiring `retained
//!   BYTES;` and uniform leaf disposal across all `k` owned leaves.
//! * Fail-closed negative controls: insufficient task peak (`Q633`),
//!   insufficient task credit (`Q636`), insufficient epoch allocation
//!   (`Q637`/`Q638`), omitted `retained` on a multi-buffer record (`Q600`),
//!   `retained` on a scalar-only record (`Q600`), capture mismatch (`Q600`),
//!   leaked owned record leaf (`Q600`), reused joined record leaf (`Q600`,
//!   `T08-COMPOSE-RESULT-REUSE`), and range write lease (`Q600`,
//!   `WRITE-LEND-TASKS-EPOCH`).

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::prelude::concurrency::epoch_accounting::{ResultDisposal, TaskResult};
use qcore_core::prelude::concurrency::task_execution::{
    TaskExecutionScript, execute_task_module, render_task_observation,
};

fn host_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple: "x86_64-unknown-linux-gnu".into(),
        compiler: "the host C compiler".into(),
    }
}

fn compile(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(
        &[SourceFile::new("task_record_epoch.qr", source)],
        &CompileOptions::default(),
        Some(&host_target()),
    )
}

fn admitted(source: &str) -> CompiledModule {
    compile(source).unwrap_or_else(|e| panic!("expected admission, got: {e:#?}\n{source}"))
}

fn refused_with(source: &str, code: &str, needles: &[&str]) {
    let errors = compile(source).expect_err("expected refusal");
    assert!(
        errors
            .iter()
            .any(|d| d.code == code && needles.iter().all(|needle| d.message.contains(needle))),
        "expected {code} mentioning {needles:?}, got {errors:#?}"
    );
}

fn run_reference(module: &CompiledModule) -> String {
    let composed = module
        .checked
        .as_composed_epoch_tasks()
        .expect("a composed epoch module");
    render_task_observation(
        &execute_task_module(&composed.tasks, &TaskExecutionScript::default())
            .expect("reference execution succeeds"),
    )
}

/// Scalar-only record passed to and returned from a worker in an epoch module:
/// flattened to `[copy, copy]`, `0` retained buffers, `ReleasedInWorker`.
const SCALAR_RECORD_EPOCH: &str = r#"#import std.concurrency;
concurrency checked;
type Coords { x: i32, y: u16 }
fn shift(c: Coords) -> Coords effects { throws<ArithmeticError> } {
    let x0 = c.x;
    let nx = x0 + 1;
    let y0 = c.y;
    let ny = y0 + 2;
    let out = Coords { x: nx, y: ny };
    return out;
}
fn main() -> i32 effects { throws<SpawnError>, throws<ArithmeticError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 8192 effort 200;
        overhead scope 256 thread 64;
        thread scope shift {
            copy;
            copy;
            peak 128;
            effort 4;
            credit 256 effort 20;
        }
    }
    let y0: u16 = 5;
    let c = Coords { x: 10, y: y0 };
    thread scope s {
        match spawn s shift(copy c) {
            Result::Ok { value: h } => {
                let out = join move h?;
                let ox = out.x;
                let oy = out.y;
                let iy = oy as i32;
                let total = ox + iy;
                return total;
            }
            Result::Err { error: failure } => {
                raise failure;
            }
        }
    }
}
"#;

/// Owning record with 1 owned `Buffer` leaf moved into and returned from a
/// worker in an epoch module.
const ONE_BUFFER_RECORD_EPOCH: &str = r#"#import std.concurrency;
concurrency checked;
type Packet { tag: i32, buf: own<Buffer<u16>> }
fn keep_one(p: Packet use one) -> Packet {
    let seen = qcore_buffer_read(p.buf);
    return move p;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope keep_one {
            copy;
            move;
            peak 1024;
            effort 10;
            credit 2048 effort 50;
            retained 64;
            join(drop);
        }
    }
    let seed: u16 = 41;
    let b = qcore_buffer_new(seed)?;
    let p = Packet { tag: 7, buf: b };
    thread scope s {
        match spawn s keep_one(move p) {
            Result::Ok { value: h } => {
                let returned = join move h?;
                let v = qcore_buffer_read(returned.buf);
                drop returned;
                let n = v as i32;
                return n;
            }
            Result::Err { error: failure } => {
                drop p;
                raise failure;
            }
        }
    }
}
"#;

/// Owning record with 2 owned `Buffer` leaves moved into and returned from a
/// worker in an epoch module.
const TWO_BUFFER_RECORD_EPOCH: &str = r#"#import std.concurrency;
concurrency checked;
type PairBuf { tag: i32, left: own<Buffer>, right: own<Buffer<u16>> }
fn keep_two(p: PairBuf use one) -> PairBuf {
    let a = qcore_buffer_read(p.left);
    let b = qcore_buffer_read(p.right);
    return move p;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope keep_two {
            copy;
            move;
            move;
            peak 1024;
            effort 12;
            credit 2048 effort 50;
            retained 128;
            join(drop);
        }
    }
    let b1 = qcore_buffer_new(11)?;
    let seed: u16 = 22;
    match qcore_buffer_new(seed) {
        Result::Ok { value: b2 } => {
            let p = PairBuf { tag: 3, left: b1, right: b2 };
            thread scope s {
                match spawn s keep_two(move p) {
                    Result::Ok { value: h } => {
                        let returned = join move h?;
                        let v1 = qcore_buffer_read(returned.left);
                        let v2 = qcore_buffer_read(returned.right);
                        drop returned;
                        return v1;
                    }
                    Result::Err { error: failure } => {
                        drop p;
                        raise failure;
                    }
                }
            }
        }
        Result::Err { error: failure } => {
            drop b1;
            raise failure;
        }
    }
}
"#;

/// Nested owning record (`Outer` containing `Inner` + an extra owned Buffer)
/// flattened recursively across spawn and join.
const NESTED_OWNING_RECORD_EPOCH: &str = r#"#import std.concurrency;
concurrency checked;
type Inner { tag: i32, buf: own<Buffer> }
type Outer { inner: Inner, extra: own<Buffer<u8>> }
fn keep_nested(o: Outer use one) -> Outer {
    let a = qcore_buffer_read(o.inner.buf);
    let b = qcore_buffer_read(o.extra);
    return move o;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope keep_nested {
            copy;
            move;
            move;
            peak 1024;
            effort 16;
            credit 2048 effort 50;
            retained 128;
            join(drop);
        }
    }
    let b1 = qcore_buffer_new(99)?;
    let inner = Inner { tag: 1, buf: b1 };
    let seed: u8 = 5;
    match qcore_buffer_new(seed) {
        Result::Ok { value: b2 } => {
            let outer = Outer { inner: inner, extra: b2 };
            thread scope s {
                match spawn s keep_nested(move outer) {
                    Result::Ok { value: h } => {
                        let returned = join move h?;
                        let v1 = qcore_buffer_read(returned.inner.buf);
                        let v2 = qcore_buffer_read(returned.extra);
                        drop returned;
                        return v1;
                    }
                    Result::Err { error: failure } => {
                        drop outer;
                        raise failure;
                    }
                }
            }
        }
        Result::Err { error: failure } => {
            drop inner;
            raise failure;
        }
    }
}
"#;

#[test]
fn scalar_only_record_in_epoch_module_has_zero_retained_buffers() {
    let module = admitted(SCALAR_RECORD_EPOCH);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module.checked.as_composed_epoch_tasks().unwrap();
    assert_eq!(composed.composed.rows.len(), 1);
    let row = &composed.composed.rows[0];
    assert_eq!(
        row.captures.iter().map(|c| c.clause()).collect::<Vec<_>>(),
        ["copy", "copy"]
    );
    assert_eq!(row.retained_buffers, 0);
    assert_eq!(row.result, TaskResult::ReleasedInWorker);
    assert!(!composed.composed.ledger[0].retains_result);
    assert!(composed.composed.ledger[0].error_edges.join_failure);
    // Epoch peak = per_epoch (256) + per_task (64) + private_peak (128) = 448.
    assert_eq!(composed.certificate.epoch_peak.get("memory"), 448);
    assert_eq!(composed.certificate.completed_residency.get("memory"), 320);
    assert!(module.c_source.as_deref().is_some_and(|c| !c.is_empty()));
    let trace = run_reference(&module);
    assert!(
        trace.contains("18"),
        "expected return 18 in trace:\n{trace}"
    );
}

#[test]
fn owning_record_with_one_buffer_leaf_is_accounted_and_emitted() {
    let module = admitted(ONE_BUFFER_RECORD_EPOCH);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module.checked.as_composed_epoch_tasks().unwrap();
    let row = &composed.composed.rows[0];
    assert_eq!(
        row.captures.iter().map(|c| c.clause()).collect::<Vec<_>>(),
        ["copy", "move"]
    );
    assert_eq!(row.retained_buffers, 1);
    assert!(matches!(
        &row.result,
        TaskResult::Retained {
            footprint,
            disposal: ResultDisposal::ReleasedByCreator
        } if footprint.get("memory") == 64
    ));
    // Epoch peak = 512 + 128 + 1024 = 1664; completed = 512 + 128 + 64 = 704.
    assert_eq!(composed.certificate.epoch_peak.get("memory"), 1664);
    assert_eq!(composed.certificate.completed_residency.get("memory"), 704);
    assert!(module.c_source.as_deref().is_some_and(|c| !c.is_empty()));
    let trace = run_reference(&module);
    assert!(
        trace.contains("41"),
        "expected return 41 in trace:\n{trace}"
    );
}

#[test]
fn owning_record_with_two_buffer_leaves_counts_both_leaves() {
    let module = admitted(TWO_BUFFER_RECORD_EPOCH);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module.checked.as_composed_epoch_tasks().unwrap();
    let row = &composed.composed.rows[0];
    assert_eq!(
        row.captures.iter().map(|c| c.clause()).collect::<Vec<_>>(),
        ["copy", "move", "move"]
    );
    assert_eq!(row.retained_buffers, 2);
    assert_eq!(composed.composed.ledger[0].retained_buffers, 2);
    assert!(matches!(
        &row.result,
        TaskResult::Retained {
            footprint,
            disposal: ResultDisposal::ReleasedByCreator
        } if footprint.get("memory") == 128
    ));
    // Epoch peak = 512 + 128 + 1024 = 1664; completed = 512 + 128 + 128 = 768.
    assert_eq!(composed.certificate.epoch_peak.get("memory"), 1664);
    assert_eq!(composed.certificate.completed_residency.get("memory"), 768);
    assert!(module.c_source.as_deref().is_some_and(|c| !c.is_empty()));
    let trace = run_reference(&module);
    assert!(
        trace.contains("11"),
        "expected return 11 in trace:\n{trace}"
    );
}

#[test]
fn nested_owning_record_flattens_leaves_recursively() {
    let module = admitted(NESTED_OWNING_RECORD_EPOCH);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module.checked.as_composed_epoch_tasks().unwrap();
    let row = &composed.composed.rows[0];
    assert_eq!(
        row.captures.iter().map(|c| c.clause()).collect::<Vec<_>>(),
        ["copy", "move", "move"]
    );
    assert_eq!(row.retained_buffers, 2);
    assert_eq!(composed.composed.ledger[0].retained_buffers, 2);
    assert!(matches!(
        &row.result,
        TaskResult::Retained {
            footprint,
            disposal: ResultDisposal::ReleasedByCreator
        } if footprint.get("memory") == 128
    ));
    assert!(module.c_source.as_deref().is_some_and(|c| !c.is_empty()));
    let trace = run_reference(&module);
    assert!(
        trace.contains("99"),
        "expected return 99 in trace:\n{trace}"
    );
}

#[test]
fn read_loan_of_record_field_is_admitted_in_epoch_module() {
    let source = r#"#import std.concurrency;
concurrency checked;
type Holder { tag: i32, buf: own<Buffer> }
fn reader(r: borrow<Buffer>) -> i32 {
    let v = qcore_buffer_read(r);
    return v;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 8192 effort 200;
        overhead scope 256 thread 64;
        thread scope reader {
            read;
            peak 128;
            effort 4;
            credit 256 effort 20;
        }
    }
    let b = qcore_buffer_new(77)?;
    let h = Holder { tag: 1, buf: b };
    thread scope s {
        match spawn s reader(read h.buf share 512) {
            Result::Ok { value: handle } => {
                let v = join move handle?;
                drop h;
                return v;
            }
            Result::Err { error: failure } => {
                drop h;
                raise failure;
            }
        }
    }
}
"#;
    let module = admitted(source);
    let composed = module.checked.as_composed_epoch_tasks().unwrap();
    assert_eq!(
        composed.composed.rows[0]
            .captures
            .iter()
            .map(|c| c.clause())
            .collect::<Vec<_>>(),
        ["read"]
    );
    assert_eq!(composed.composed.rows[0].retained_buffers, 0);
    let trace = run_reference(&module);
    assert!(
        trace.contains("77"),
        "expected return 77 in trace:\n{trace}"
    );
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls
// ---------------------------------------------------------------------------

#[test]
fn insufficient_task_peak_for_multi_buffer_record_result_refuses() {
    let source = TWO_BUFFER_RECORD_EPOCH.replace("peak 1024;", "peak 64;");
    refused_with(&source, "Q633", &[]);
}

#[test]
fn insufficient_task_credit_for_multi_buffer_record_worker_refuses() {
    // peak (1024) + per_task (128) = 1152 > credit 1000.
    let source =
        TWO_BUFFER_RECORD_EPOCH.replace("credit 2048 effort 50;", "credit 1000 effort 50;");
    refused_with(&source, "Q636", &[]);
}

#[test]
fn insufficient_epoch_bound_for_multi_buffer_record_refuses() {
    // credit (2048) > bound (1024).
    let source =
        TWO_BUFFER_RECORD_EPOCH.replace("bound 65536 effort 1000;", "bound 1024 effort 1000;");
    refused_with(&source, "Q637", &[]);
}

#[test]
fn omitting_retained_clause_for_multi_buffer_record_result_refuses() {
    let source = TWO_BUFFER_RECORD_EPOCH
        .replace("            retained 128;\n", "")
        .replace("            join(drop);\n", "");
    refused_with(&source, "Q600", &["2 Buffer leaves", "`retained BYTES;`"]);
}

#[test]
fn declaring_retained_clause_for_scalar_record_result_refuses() {
    let source = SCALAR_RECORD_EPOCH.replace(
        "            credit 256 effort 20;\n",
        "            credit 256 effort 20;\n            retained 64;\n",
    );
    refused_with(
        &source,
        "Q600",
        &["whose checked result type is not an owned Buffer"],
    );
}

#[test]
fn mismatched_record_leaf_captures_in_plan_refuses() {
    // PairBuf has 3 leaves (copy, move, move); declaring only (copy, move) refuses.
    let source = TWO_BUFFER_RECORD_EPOCH.replacen(
        "            copy;\n            move;\n            move;\n",
        "            copy;\n            move;\n",
        1,
    );
    refused_with(&source, "Q600", &["copy, move", "copy, move, move"]);
}

#[test]
fn leaking_an_owned_record_leaf_in_epoch_worker_refuses() {
    // Worker drops only `left` and returns `tag`, leaking `right`.
    let source = r#"#import std.concurrency;
concurrency checked;
type PairBuf { tag: i32, left: own<Buffer>, right: own<Buffer<u16>> }
fn leaky(p: PairBuf use one) -> i32 {
    drop p.left;
    let t = p.tag;
    return t;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope leaky {
            copy;
            move;
            move;
            peak 1024;
            effort 10;
            credit 2048 effort 50;
        }
    }
    let b1 = qcore_buffer_new(11)?;
    let seed: u16 = 22;
    match qcore_buffer_new(seed) {
        Result::Ok { value: b2 } => {
            let p = PairBuf { tag: 3, left: b1, right: b2 };
            thread scope s {
                match spawn s leaky(move p) {
                    Result::Ok { value: h } => {
                        let v = join move h?;
                        return v;
                    }
                    Result::Err { error: failure } => {
                        drop p;
                        raise failure;
                    }
                }
            }
        }
        Result::Err { error: failure } => {
            drop b1;
            raise failure;
        }
    }
}
"#;
    refused_with(source, "Q600", &[]);
}

#[test]
fn handing_on_an_owned_leaf_of_a_joined_record_result_refuses() {
    // Creator joins `keep_one` returning `Packet`, then moves `returned.buf`
    // into a second worker instead of dropping it (`T08-COMPOSE-RESULT-REUSE`).
    let source = r#"#import std.concurrency;
concurrency checked;
type Packet { tag: i32, buf: own<Buffer<u16>> }
fn keep_one(p: Packet use one) -> Packet {
    return move p;
}
fn sink(b: own<Buffer<u16>> use one) -> i32 {
    drop b;
    return 0;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope keep_one {
            copy;
            move;
            peak 1024;
            effort 10;
            credit 2048 effort 50;
            retained 64;
            join(drop);
        }
        thread scope sink {
            move;
            peak 256;
            effort 4;
            credit 512 effort 20;
        }
    }
    let seed: u16 = 41;
    let b = qcore_buffer_new(seed)?;
    let p = Packet { tag: 7, buf: b };
    thread scope s {
        match spawn s keep_one(move p) {
            Result::Ok { value: h1 } => {
                let returned = join move h1?;
                match spawn s sink(move returned.buf) {
                    Result::Ok { value: h2 } => {
                        let r = join move h2?;
                        return r;
                    }
                    Result::Err { error: failure } => {
                        drop returned.buf;
                        raise failure;
                    }
                }
            }
            Result::Err { error: failure } => {
                drop p;
                raise failure;
            }
        }
    }
}
"#;
    refused_with(source, "Q600", &["T08-COMPOSE-RESULT-REUSE"]);
}

#[test]
fn range_write_lease_of_record_field_stays_refused_in_epoch_module() {
    let source = r#"#import std.concurrency;
concurrency checked;
type Holder { tag: i32, buf: own<Buffer> }
fn writer(l: lend<Buffer>) -> unit {
    let u = qcore_buffer_write(l, 0, 9);
    return;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 8192 effort 200;
        overhead scope 256 thread 64;
        thread scope writer {
            read;
            peak 128;
            effort 4;
            credit 256 effort 20;
        }
    }
    let b = qcore_buffer_new(1)?;
    let h = Holder { tag: 1, buf: b };
    thread scope s {
        match spawn s writer(lend h.buf 0..2) {
            Result::Ok { value: handle } => {
                join move handle;
                drop h;
                return 0;
            }
            Result::Err { error: failure } => {
                drop h;
                raise failure;
            }
        }
    }
}
"#;
    refused_with(source, "Q600", &["WRITE-LEND-TASKS-EPOCH"]);
}
