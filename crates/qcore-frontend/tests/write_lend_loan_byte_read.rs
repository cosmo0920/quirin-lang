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

//! Conformance suite for card `WRITE-LEND-EXERCISE-LOAN-BYTE-READ`:
//! a counted read share (`borrow<Buffer>`, IR `ScalarType::ReadLoan`) admits
//! **only** the whole-payload read (`qcore_buffer_read(payload)` /
//! `TaskInstructionKind::ReadBuffer`) and refuses every byte-view operation
//! (`qcore_buffer_read(payload, i)` / `ReadBufferByte`,
//! `qcore_buffer_write(payload, i, v)` / `WriteBufferByte`) and every write
//! operation (`qcore_buffer_write(payload, v)` / `WriteBuffer`) fail-closed,
//! both in the source frontend and directly in the task-execution IR checker.

use std::collections::{BTreeMap, BTreeSet};

use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    CheckedTaskModule, ScalarOperand, ScalarType, SlotId, TaskBlock, TaskEffects,
    TaskExecutionScript, TaskFunction, TaskInstruction, TaskInstructionKind, TaskModule, TaskSpan,
    TaskTerminator, TaskTerminatorKind, check_task_module, execute_task_module,
    render_task_observation,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_tasks::lower_source_tasks;

const FULL_SHARE_TEMPLATE: &str = "#import std.concurrency; concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
  WORKER_BODY
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader(read buffer share FULL) {
      Result::Ok { value: handle } => {
        let seen = join move handle?;
        drop buffer;
        return seen;
      }
      Result::Err { error: failure } => {
        drop buffer;
        return 0;
      }
    }
  }
}";

const PARTIAL_SHARES_TEMPLATE: &str = "#import std.concurrency; concurrency checked;
fn reader_a(payload: borrow<Buffer>) -> i32 {
  WORKER_A_BODY
}
fn reader_b(payload: borrow<Buffer>) -> i32 {
  WORKER_B_BODY
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader_a(read buffer share 512) {
      Result::Ok { value: h1 } => {
        match spawn s reader_b(read buffer share 512) {
          Result::Ok { value: h2 } => {
            let during = qcore_buffer_read(buffer);
            let a = join move h1?;
            let b = join move h2?;
            let w = qcore_buffer_write(buffer, 7);
            let after = qcore_buffer_read(buffer);
            drop buffer;
            return a;
          }
          Result::Err { error: e2 } => {
            let a = join move h1?;
            drop buffer;
            return a;
          }
        }
      }
      Result::Err { error: e1 } => {
        drop buffer;
        return 0;
      }
    }
  }
}";

fn check_source(source: &str) -> Result<CheckedTaskModule, String> {
    let parsed = parse_source_program(source).map_err(|e| e.to_string())?;
    let typed = elaborate_source(&parsed).map_err(|e| format!("{e:?}"))?;
    let module = lower_source_tasks(&parsed, &typed, "main").map_err(|e| format!("{e:?}"))?;
    check_task_module(&module).map_err(|e| format!("{e:?}"))
}

#[track_caller]
fn assert_source_refused(source: &str, expected: &str) {
    let err = check_source(source).expect_err("the profile must refuse this program fail-closed");
    assert!(
        err.contains(expected),
        "expected refusal containing {expected:?}, got:\n{err}"
    );
}

fn ir_span() -> TaskSpan {
    TaskSpan { start: 0, end: 1 }
}

fn ir_worker_function(
    name: &str,
    parameters: Vec<(SlotId, ScalarType)>,
    instructions: Vec<TaskInstructionKind>,
) -> TaskFunction {
    let span = ir_span();
    TaskFunction {
        name: name.into(),
        parameters,
        result: ScalarType::I32,
        errors: BTreeSet::new(),
        error_payloads: BTreeMap::new(),
        declared_effects: TaskEffects {
            alloc: false,
            spawn: false,
            join: false,
            may_block: false,
            comparisons: Default::default(),
        },
        entry: 0,
        span,
        blocks: [(
            0,
            TaskBlock {
                instructions: instructions
                    .into_iter()
                    .map(|kind| TaskInstruction { span, kind })
                    .collect(),
                terminator: TaskTerminator {
                    span,
                    kind: TaskTerminatorKind::Return {
                        value: ScalarOperand::I32(0),
                    },
                },
            },
        )]
        .into_iter()
        .collect(),
    }
}

fn ir_module_with_worker(worker: TaskFunction) -> TaskModule {
    TaskModule {
        entry: 1,
        functions: [(0, worker), (1, ir_worker_function("main", vec![], vec![]))]
            .into_iter()
            .collect(),
        source_len: 2,
        target: None,
        records: Default::default(),
    }
}

#[track_caller]
fn assert_ir_refused(module: &TaskModule, expected: &str) {
    let messages = check_task_module(module)
        .expect_err("IR checker must refuse this module fail-closed")
        .into_iter()
        .map(|problem| problem.message)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        messages.contains(expected),
        "expected IR refusal containing {expected:?}, got:\n{messages}"
    );
}

// =================================================== Negative fail-closed controls (source)

#[test]
fn read_share_worker_byte_read_at_index_zero_is_refused_fail_closed() {
    let source = FULL_SHARE_TEMPLATE.replace(
        "WORKER_BODY",
        "let b = qcore_buffer_read(payload, 0);\n  return b;",
    );
    assert_source_refused(
        &source,
        "a byte read requires own<Buffer> or lend<Buffer>; a read share admits the whole-payload read only",
    );
}

#[test]
fn read_share_worker_byte_read_at_nonzero_index_is_refused_fail_closed() {
    let source = FULL_SHARE_TEMPLATE.replace(
        "WORKER_BODY",
        "let b = qcore_buffer_read(payload, 2);\n  return b;",
    );
    assert_source_refused(
        &source,
        "a byte read requires own<Buffer> or lend<Buffer>; a read share admits the whole-payload read only",
    );
}

#[test]
fn read_share_worker_byte_write_is_refused_fail_closed() {
    let source = FULL_SHARE_TEMPLATE.replace(
        "WORKER_BODY",
        "let u = qcore_buffer_write(payload, 0, 9);\n  return 0;",
    );
    assert_source_refused(
        &source,
        "a byte write requires lend<Buffer>: the owner's write footprint is the whole payload, and a read share grants no write authority",
    );
}

#[test]
fn read_share_worker_whole_payload_write_is_refused_fail_closed() {
    let source = FULL_SHARE_TEMPLATE.replace(
        "WORKER_BODY",
        "let u = qcore_buffer_write(payload, 99);\n  return 0;",
    );
    assert_source_refused(
        &source,
        "buffer write requires own<Buffer>; a read loan grants no write authority",
    );
}

#[test]
fn partial_read_share_worker_byte_read_is_refused_fail_closed() {
    let source = PARTIAL_SHARES_TEMPLATE
        .replace(
            "WORKER_A_BODY",
            "let seen = qcore_buffer_read(payload);\n  return seen;",
        )
        .replace(
            "WORKER_B_BODY",
            "let b = qcore_buffer_read(payload, 1);\n  return b;",
        );
    assert_source_refused(
        &source,
        "a byte read requires own<Buffer> or lend<Buffer>; a read share admits the whole-payload read only",
    );
}

// =================================================== Negative fail-closed controls (IR)

#[test]
fn ir_refuses_byte_read_through_read_share_fail_closed() {
    let module = ir_module_with_worker(ir_worker_function(
        "worker",
        vec![(0, ScalarType::READ_LOAN)],
        vec![TaskInstructionKind::ReadBufferByte {
            authority: 0,
            index: ScalarOperand::I32(0),
            value_slot: 1,
        }],
    ));
    assert_ir_refused(
        &module,
        "a read share admits the whole-payload read only (WRITE-LEND-EXERCISE-LOAN-BYTE-READ)",
    );
}

#[test]
fn ir_refuses_byte_write_through_read_share_fail_closed() {
    let module = ir_module_with_worker(ir_worker_function(
        "worker",
        vec![(0, ScalarType::READ_LOAN)],
        vec![TaskInstructionKind::WriteBufferByte {
            authority: 0,
            index: ScalarOperand::I32(0),
            value: ScalarOperand::I32(9),
        }],
    ));
    assert_ir_refused(&module, "a read share grants no write authority");
}

#[test]
fn ir_refuses_whole_payload_write_through_read_share_fail_closed() {
    let module = ir_module_with_worker(ir_worker_function(
        "worker",
        vec![(0, ScalarType::READ_LOAN)],
        vec![TaskInstructionKind::WriteBuffer {
            buffer: 0,
            value: ScalarOperand::I32(99),
        }],
    ));
    assert_ir_refused(&module, "is not an initialized owned buffer");
}

// =================================================== Positive controls

#[test]
fn read_share_worker_whole_payload_read_succeeds() {
    let source = FULL_SHARE_TEMPLATE.replace(
        "WORKER_BODY",
        "let seen = qcore_buffer_read(payload);\n  return seen;",
    );
    let checked = check_source(&source).expect("whole-payload read through read share must check");
    let result = execute_task_module(
        &checked,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(42));
    let trace = render_task_observation(&result);
    assert!(trace.contains("QCORE_BUFFER_LOAN 1 1\n"), "{trace}");
    assert!(trace.contains("QCORE_BUFFER_READ 1 1 42\n"), "{trace}");
    assert!(trace.contains("QCORE_BUFFER_RETURN 1 1\n"), "{trace}");
    assert!(trace.contains("QCORE_BUFFER_DROP 0 1\n"), "{trace}");
}

#[test]
fn concurrent_partial_read_share_workers_whole_payload_read_succeeds() {
    let source = PARTIAL_SHARES_TEMPLATE
        .replace(
            "WORKER_A_BODY",
            "let seen = qcore_buffer_read(payload);\n  return seen;",
        )
        .replace(
            "WORKER_B_BODY",
            "let seen = qcore_buffer_read(payload);\n  return seen;",
        );
    let checked =
        check_source(&source).expect("concurrent whole-payload reads through shares must check");
    let result = execute_task_module(
        &checked,
        &TaskExecutionScript {
            spawn_outcomes: vec![true, true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(42));
    let trace = render_task_observation(&result);
    assert_eq!(trace.matches("QCORE_BUFFER_LOAN ").count(), 2);
    assert_eq!(trace.matches("QCORE_BUFFER_RETURN ").count(), 2);
    assert!(trace.contains("QCORE_BUFFER_READ 1 1 42\n"), "{trace}");
    assert!(trace.contains("QCORE_BUFFER_READ 2 1 42\n"), "{trace}");
    assert!(trace.contains("QCORE_BUFFER_WRITE 0 1 7\n"), "{trace}");
}

#[test]
fn owner_and_write_lease_byte_reads_succeed_as_non_vacuity_controls() {
    const BYTE_READ_CONTROLS: &str = "#import std.concurrency; concurrency checked;
fn lease_reader(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  let b = qcore_buffer_read(half, 0);
  return b;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s lease_reader(lend buffer 0..2) {
      Result::Ok { value: handle } => {
        let from_lease = join move handle?;
        let from_owner = qcore_buffer_read(buffer, 0);
        drop buffer;
        return from_owner;
      }
      Result::Err { error: failure } => {
        let from_owner = qcore_buffer_read(buffer, 0);
        drop buffer;
        return from_owner;
      }
    }
  }
}";
    let checked = check_source(BYTE_READ_CONTROLS)
        .expect("byte reads through lend<Buffer> and own<Buffer> must check");
    let result = execute_task_module(
        &checked,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(9));
    let trace = render_task_observation(&result);
    assert!(
        trace.contains("QCORE_BUFFER_BYTE_WRITE 1 1 0 9\n"),
        "{trace}"
    );
    assert!(
        trace.contains("QCORE_BUFFER_BYTE_READ 1 1 0 9\n"),
        "{trace}"
    );
    assert!(
        trace.contains("QCORE_BUFFER_BYTE_READ 0 1 0 9\n"),
        "{trace}"
    );
}
