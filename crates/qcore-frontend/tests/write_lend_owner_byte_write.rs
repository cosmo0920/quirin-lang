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

//! Conformance suite for card `WRITE-LEND-EXERCISE-OWNER-BYTE-WRITE`:
//!
//! The owner's only write footprint is the whole payload (`qcore_buffer_write(buf, val)`).
//! There is no unmodeled owner byte-write bypass (`qcore_buffer_write(buf, idx, val)`):
//! - Any owner byte-write attempt — while a range write lease is live (even at a byte
//!   outside the lease), while a read share is live, on a record's owned-buffer field,
//!   or even after every worker has joined — is refused fail-closed.
//! - An owner whole-payload write while any range write lease or read share is live
//!   (including after a partial join that leaves a sibling worker live) is refused
//!   fail-closed by the task ledger.
//! - Positive controls: once all worker leases or read shares have been joined, the
//!   owner's whole-payload write is admitted and executes cleanly.

use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    CheckedTaskModule, TaskExecutionScript, check_task_module, execute_task_module,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_tasks::lower_source_tasks;

fn checked(source: &str) -> Result<CheckedTaskModule, String> {
    let parsed = parse_source_program(source).map_err(|e| e.to_string())?;
    let typed = elaborate_source(&parsed).map_err(|e| format!("{e:?}"))?;
    let module = lower_source_tasks(&parsed, &typed, "main").map_err(|e| format!("{e:?}"))?;
    check_task_module(&module).map_err(|e| format!("{e:?}"))
}

#[track_caller]
fn rejects(source: &str, expected: &str) {
    let errors = checked(source).expect_err("the profile must refuse this program fail-closed");
    assert!(
        errors.contains(expected),
        "expected a refusal containing {expected:?}, got:\n{errors}"
    );
}

#[track_caller]
fn admits(source: &str) -> CheckedTaskModule {
    checked(source).unwrap_or_else(|error| panic!("this program must be admitted:\n{error}"))
}

// =================================================== Negative fail-closed controls

#[test]
fn owner_byte_write_while_range_lease_is_live_refuses_fail_closed() {
    // Even targeting byte 2 (outside the worker's [0, 2) lease), an owner byte
    // write is refused fail-closed: the owner has no byte-write footprint.
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: h } => {
        let bypass = qcore_buffer_write(buffer, 2, 7);
        let done = join move h?;
        drop buffer;
        return done;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(
        source,
        "a byte write requires lend<Buffer>: the owner's write footprint is the whole payload",
    );
}

#[test]
fn owner_byte_write_while_read_share_is_live_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
  let seen = qcore_buffer_read(payload);
  return seen;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader(read buffer share 512) {
      Result::Ok { value: h } => {
        let bypass = qcore_buffer_write(buffer, 0, 7);
        let seen = join move h?;
        drop buffer;
        return seen;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(
        source,
        "a byte write requires lend<Buffer>: the owner's write footprint is the whole payload",
    );
}

#[test]
fn owner_byte_write_after_worker_join_still_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: h } => {
        let done = join move h?;
        let post = qcore_buffer_write(buffer, 0, 7);
        drop buffer;
        return done;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(
        source,
        "a byte write requires lend<Buffer>: the owner's write footprint is the whole payload",
    );
}

#[test]
fn owner_whole_payload_write_while_range_lease_is_live_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: h } => {
        let race = qcore_buffer_write(buffer, 99);
        let done = join move h?;
        drop buffer;
        return done;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(source, "LeaseOutstanding");
}

#[test]
fn owner_whole_payload_write_after_partial_lease_join_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: first } => {
        match spawn s writer(lend buffer 2..4) {
          Result::Ok { value: second } => {
            let a = join move first?;
            let mid = qcore_buffer_write(buffer, 99);
            let b = join move second?;
            drop buffer;
            return a;
          }
          Result::Err { error: e2 } => {
            let a = join move first?;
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
    rejects(source, "LeaseOutstanding");
}

#[test]
fn owner_whole_payload_write_while_read_share_is_live_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
  let seen = qcore_buffer_read(payload);
  return seen;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader(read buffer share 512) {
      Result::Ok { value: h } => {
        let race = qcore_buffer_write(buffer, 99);
        let seen = join move h?;
        drop buffer;
        return seen;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(source, "LoanOutstanding");
}

#[test]
fn read_share_holder_byte_write_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
  let u = qcore_buffer_write(payload, 0, 7);
  return 0;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader(read buffer share 512) {
      Result::Ok { value: h } => {
        let seen = join move h?;
        drop buffer;
        return seen;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    rejects(source, "a byte write requires lend<Buffer>");
}

#[test]
fn record_field_owner_byte_write_while_lease_is_live_refuses_fail_closed() {
    let source = "#import std.concurrency; concurrency checked;
type Boxed { buf: own<Buffer> }
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let raw = qcore_buffer_new(0)?;
  let boxed = Boxed { buf: raw };
  thread scope s {
    match spawn s writer(lend boxed.buf 0..2) {
      Result::Ok { value: h } => {
        let bypass = qcore_buffer_write(boxed.buf, 2, 7);
        let done = join move h?;
        drop boxed.buf;
        return done;
      }
      Result::Err { error: e } => {
        drop boxed.buf;
        return 0;
      }
    }
  }
}";
    assert!(
        checked(source).is_err(),
        "record-field owner byte write while lease is live must refuse fail-closed"
    );
}

// =================================================== Positive controls

#[test]
fn owner_whole_payload_write_after_single_lease_join_succeeds() {
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: h } => {
        let done = join move h?;
        let written = qcore_buffer_write(buffer, 77);
        let after = qcore_buffer_read(buffer);
        drop buffer;
        return after;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    let module = admits(source);
    let result = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution after lease join must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(77));
}

#[test]
fn owner_whole_payload_write_after_two_disjoint_lease_joins_succeeds() {
    let source = "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {
  let u = qcore_buffer_write(half, 0, 9);
  return 1;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(0)?;
  thread scope s {
    match spawn s writer(lend buffer 0..2) {
      Result::Ok { value: first } => {
        match spawn s writer(lend buffer 2..4) {
          Result::Ok { value: second } => {
            let a = join move first?;
            let b = join move second?;
            let written = qcore_buffer_write(buffer, 123);
            let after = qcore_buffer_read(buffer);
            drop buffer;
            return after;
          }
          Result::Err { error: e2 } => {
            let a = join move first?;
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
    let module = admits(source);
    let result = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true, true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution after both lease joins must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(123));
}

#[test]
fn owner_whole_payload_write_after_read_share_join_succeeds() {
    let source = "#import std.concurrency; concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
  let seen = qcore_buffer_read(payload);
  return seen;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
  let buffer = qcore_buffer_new(42)?;
  thread scope s {
    match spawn s reader(read buffer share 512) {
      Result::Ok { value: h } => {
        let seen = join move h?;
        let written = qcore_buffer_write(buffer, 55);
        let after = qcore_buffer_read(buffer);
        drop buffer;
        return after;
      }
      Result::Err { error: e } => {
        drop buffer;
        return 0;
      }
    }
  }
}";
    let module = admits(source);
    let result = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("reference execution after read-share join must succeed");
    assert_eq!(result.root_outcome, TaskOutcome::I32(55));
}
