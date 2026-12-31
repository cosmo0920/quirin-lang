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

//! Card `W48-QR-TASK-RECORD-F02`: a worker's record result is now inside the
//! F02 observable alphabet (`ObservedOutcome::Record`), parsed from
//! `QCORE_TASK_RESULT TASK RECORD N` followed by `N` leaf outcome lines and
//! produced by `reference_trace` as one completion event rather than `N`
//! separate completions.
//!
//! Covers real compiled `.qr` programs returning:
//! * scalar records (`i32`, `i64`, `u8`, `bool`),
//! * records with an owned `Buffer` field,
//! * records with multiple owned `Buffer` fields,
//! * nested records (flattened to leaves in leaf order),
//!
//! plus fail-closed refusals on mutated/malformed record traces.

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_compiler::{CompileOptions, CompiledModule, SourceFile, compile_files_for_target};
use qcore_core::prelude::concurrency::task_execution::{
    TaskExecutionScript, execute_task_module, render_task_observation,
};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, TraceRelationViolation,
    parse_observed_trace, reference_trace, relate,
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

fn admitted(source: &str) -> CompiledModule {
    compile_files_for_target(
        &[SourceFile::new("task_record_f02.qr", source)],
        &CompileOptions::default(),
        Some(&host_target()),
    )
    .unwrap_or_else(|e| panic!("refused: {e:?}\n{source}"))
}

fn check_record_roundtrip(source: &str, expected_record: ObservedOutcome) -> String {
    let module = admitted(source);
    let tasks = module.checked.as_scoped_tasks().unwrap();
    let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();
    let encoded = reference_trace(&observation).expect("record outcome must be encoded");
    let expected_event = ObservedEvent::Completed {
        task: 1,
        outcome: expected_record,
    };
    assert!(
        encoded.contains(&expected_event),
        "expected {expected_event:?} in {encoded:?}"
    );
    // Exactly one completion event for task 1 (never flattened into N completions).
    let child_completions = encoded
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }))
        .count();
    assert_eq!(child_completions, 1, "encoded trace: {encoded:?}");

    let rendered = render_task_observation(&observation);
    let parsed = parse_observed_trace(&rendered).expect("rendered record trace must parse");
    assert_eq!(parsed, encoded, "rendered:\n{rendered}");

    let order = AdmittedCausalOrder::derive(&observation).expect("admitted causal order");
    assert!(relate(&order, &parsed).unwrap().is_reference_order());
    rendered
}

#[test]
fn scalar_record_worker_outcome_agrees_between_reference_and_parser() {
    let source = "#import std.concurrency;
concurrency checked;
type Acc { total: i64, count: u8, ok: bool }
fn tally(x: i64) -> Acc effects { mut, throws<ArithmeticError> } {
    let one: u8 = 1;
    let a = Acc { total: x, count: one, ok: true };
    let t = a.total;
    let doubled = t + t;
    a.total = doubled;
    return a;
}
fn main() -> i32 effects { throws<SpawnError>, throws<ArithmeticError>, spawn, join, may_block } {
    let x: i64 = 20;
    thread scope s {
        let h = spawn s tally(copy x)?;
        let a = join move h?;
        let c = a.count;
        let n = c as i32;
        return n;
    }
}
";
    let rendered = check_record_roundtrip(
        source,
        ObservedOutcome::Record(vec![
            ObservedOutcome::Fixed {
                ty: ScalarType::I64,
                value: 40,
            },
            ObservedOutcome::Fixed {
                ty: ScalarType::U8,
                value: 1,
            },
            ObservedOutcome::Fixed {
                ty: ScalarType::Bool,
                value: 1,
            },
        ]),
    );
    assert!(
        rendered.contains(
            "QCORE_TASK_RESULT 1 RECORD 3\n\
             QCORE_TASK_RESULT 1 I64 40\n\
             QCORE_TASK_RESULT 1 U8 1\n\
             QCORE_TASK_RESULT 1 BOOL true\n"
        ),
        "{rendered}"
    );
}

#[test]
fn owned_buffer_record_worker_outcome_agrees_and_tracks_generation() {
    let source = "#import std.concurrency;
#import std.buffer;
concurrency checked;
type Tagged { tag: i32, buf: own<Buffer<i32>> }
fn pack(b: own<Buffer> use one) -> Tagged {
    let v = qcore_buffer_read(b);
    let r = Tagged { tag: v, buf: b };
    return move r;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let b = qcore_buffer_new(42)?;
    thread scope s {
        match spawn s pack(move b) {
            Result::Ok { value: h } => {
                let r = join move h?;
                let ans = r.tag;
                drop r.buf;
                return ans;
            }
            Result::Err { error: e } => {
                drop b;
                return 0;
            }
        }
    }
}
";
    let rendered = check_record_roundtrip(
        source,
        ObservedOutcome::Record(vec![ObservedOutcome::I32(42), ObservedOutcome::Buffer(1)]),
    );
    assert!(
        rendered.contains(
            "QCORE_TASK_RESULT 1 RECORD 2\n\
             QCORE_TASK_RESULT 1 I32 42\n\
             QCORE_TASK_RESULT 1 BUFFER 1\n"
        ),
        "{rendered}"
    );
}

#[test]
fn multi_buffer_record_worker_outcome_tracks_both_generations() {
    let source = "#import std.concurrency;
#import std.buffer;
concurrency checked;
type Pair { first: own<Buffer<i32>>, second: own<Buffer<i32>> }
fn swap_pair(a: own<Buffer> use one, b: own<Buffer> use one) -> Pair {
    let p = Pair { first: b, second: a };
    return move p;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let a = qcore_buffer_new(10)?;
    match qcore_buffer_new(20) {
        Result::Ok { value: b } => {
            thread scope s {
                match spawn s swap_pair(move a, move b) {
                    Result::Ok { value: h } => {
                        let p = join move h?;
                        let x = qcore_buffer_read(p.first);
                        drop p.first;
                        drop p.second;
                        return x;
                    }
                    Result::Err { error: e } => {
                        drop a;
                        drop b;
                        return 0;
                    }
                }
            }
        }
        Result::Err { error: e } => {
            drop a;
            return 0;
        }
    }
}
";
    let rendered = check_record_roundtrip(
        source,
        ObservedOutcome::Record(vec![ObservedOutcome::Buffer(2), ObservedOutcome::Buffer(1)]),
    );
    assert!(
        rendered.contains(
            "QCORE_TASK_RESULT 1 RECORD 2\n\
             QCORE_TASK_RESULT 1 BUFFER 2\n\
             QCORE_TASK_RESULT 1 BUFFER 1\n"
        ),
        "{rendered}"
    );
}

#[test]
fn nested_record_worker_outcome_flattens_leaves_and_agrees() {
    let source = "#import std.concurrency;
concurrency checked;
type Inner { a: i32, b: u8 }
type Outer { inner: Inner, flag: bool }
fn build(x: i32) -> Outer {
    let two: u8 = 2;
    let inner = Inner { a: x, b: two };
    let outer = Outer { inner: inner, flag: false };
    return outer;
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let nine = 9;
    thread scope s {
        let h = spawn s build(copy nine)?;
        let o = join move h?;
        let ans = o.inner.a;
        return ans;
    }
}
";
    let rendered = check_record_roundtrip(
        source,
        ObservedOutcome::Record(vec![
            ObservedOutcome::I32(9),
            ObservedOutcome::Fixed {
                ty: ScalarType::U8,
                value: 2,
            },
            ObservedOutcome::Fixed {
                ty: ScalarType::Bool,
                value: 0,
            },
        ]),
    );
    assert!(
        rendered.contains(
            "QCORE_TASK_RESULT 1 RECORD 3\n\
             QCORE_TASK_RESULT 1 I32 9\n\
             QCORE_TASK_RESULT 1 U8 2\n\
             QCORE_TASK_RESULT 1 BOOL false\n"
        ),
        "{rendered}"
    );

    // Non-vacuity: mutating a leaf in the rendered trace is refused by `relate`.
    let module = admitted(source);
    let tasks = module.checked.as_scoped_tasks().unwrap();
    let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    let mutated = rendered.replace("QCORE_TASK_RESULT 1 U8 2", "QCORE_TASK_RESULT 1 U8 3");
    let parsed_mutated = parse_observed_trace(&mutated).unwrap();
    assert_eq!(
        relate(&order, &parsed_mutated),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );

    // Fail-closed: truncating one leaf line refuses to parse.
    let truncated = rendered.replace("QCORE_TASK_RESULT 1 BOOL false\n", "");
    assert!(parse_observed_trace(&truncated).is_err());

    // Fail-closed: wrong task id on a leaf line refuses to parse.
    let wrong_task = rendered.replace("QCORE_TASK_RESULT 1 U8 2", "QCORE_TASK_RESULT 2 U8 2");
    assert!(parse_observed_trace(&wrong_task).is_err());
}
