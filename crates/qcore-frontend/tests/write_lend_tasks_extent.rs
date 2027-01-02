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

//! Conformance suite for card `WRITE-LEND-TASKS-EXTENT`:
//! range write-lease bounds on the task route live in `[0, 4)`
//! (`BUFFER_PAYLOAD_BYTES == 4` for the default `int32_t` `Buffer` payload).
//!
//! - Positive controls: disjoint in-extent `[0, 2)` and `[2, 4)` range write
//!   leases (and a single full-extent `[0, 4)` lease) check and execute
//!   through the real pipeline (`parse_source_program` -> `elaborate_source`
//!   -> `lower_source_tasks` -> `check_task_module` -> `execute_task_module`).
//! - Negative fail-closed controls: out-of-extent ranges (`hi > 4`), empty or
//!   inverted ranges (`lo >= hi`), overlapping sub-ranges, worker byte
//!   footprints exceeding the leased extent, and a `bytes` field in a task
//!   record are all refused fail-closed.

use qcore_core::scoped_tasks::{LeaseRange, TaskOutcome};
use qcore_core::task_execution::{
    BUFFER_PAYLOAD_BYTES, CheckedTaskModule, TaskExecutionScript, check_task_module,
    execute_task_module,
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
    let errors = checked(source).expect_err("the profile must refuse this program");
    assert!(
        errors.contains(expected),
        "expected a refusal containing {expected:?}, got:\n{errors}"
    );
}

fn single_lease_program(range: &str, write_index: u32) -> String {
    format!(
        "#import std.concurrency; concurrency checked;
fn writer(half: lend<Buffer>) -> i32 {{
  let u = qcore_buffer_write(half, {write_index}, 77);
  return 1;
}}
fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block }} {{
  let buf = qcore_buffer_new(0)?;
  thread scope s {{
    match spawn s writer(lend buf {range}) {{
      Result::Ok {{ value: h }} => {{
        let x = join move h?;
        let seen = qcore_buffer_read(buf, {write_index});
        drop buf;
        return seen;
      }}
      Result::Err {{ error: e }} => {{
        drop buf;
        return 0;
      }}
    }}
  }}
}}"
    )
}

fn two_lease_program(first_range: &str, second_range: &str) -> String {
    format!(
        "#import std.concurrency; concurrency checked;
fn writer_a(half: lend<Buffer>) -> i32 {{
  let u0 = qcore_buffer_write(half, 0, 11);
  let u1 = qcore_buffer_write(half, 1, 22);
  return 1;
}}
fn writer_b(half: lend<Buffer>) -> i32 {{
  let u0 = qcore_buffer_write(half, 0, 33);
  let u1 = qcore_buffer_write(half, 1, 44);
  return 2;
}}
fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block }} {{
  let buf = qcore_buffer_new(0)?;
  thread scope s {{
    match spawn s writer_a(lend buf {first_range}) {{
      Result::Ok {{ value: h1 }} => {{
        match spawn s writer_b(lend buf {second_range}) {{
          Result::Ok {{ value: h2 }} => {{
            let x = join move h1?;
            let y = join move h2?;
            let seen = qcore_buffer_read(buf, 2);
            drop buf;
            return seen;
          }}
          Result::Err {{ error: e2 }} => {{
            let x = join move h1?;
            drop buf;
            return x;
          }}
        }}
      }}
      Result::Err {{ error: e1 }} => {{
        drop buf;
        return 0;
      }}
    }}
  }}
}}"
    )
}

#[test]
fn positive_disjoint_in_extent_halves_succeed() {
    assert_eq!(BUFFER_PAYLOAD_BYTES, 4);
    assert!(!LeaseRange { low: 0, high: 2 }.overlaps(LeaseRange { low: 2, high: 4 }));

    let module = checked(&two_lease_program("0..2", "2..4"))
        .expect("disjoint in-extent [0, 2) and [2, 4) write leases must be admitted");

    let both_spawned = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true, true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("disjoint in-extent [0, 2) and [2, 4) execution must succeed");
    assert_eq!(both_spawned.root_outcome, TaskOutcome::I32(33));

    let second_spawn_failed = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true, false],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("rollback of second spawn must preserve first lease and succeed");
    assert_eq!(second_spawn_failed.root_outcome, TaskOutcome::I32(1));
}

#[test]
fn positive_single_full_extent_lease_succeeds() {
    let module = checked(&single_lease_program("0..4", 3))
        .expect("full-extent [0, 4) write lease on 4-byte i32 Buffer must be admitted");
    let run = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![true],
            join_outcomes: vec![],
        },
    )
    .expect("full-extent [0, 4) write lease execution must succeed");
    assert_eq!(run.root_outcome, TaskOutcome::I32(77));
}

#[test]
fn negative_out_of_extent_hi_past_four_refused() {
    rejects(
        &single_lease_program("0..5", 0),
        "a write lend must stay inside the payload's 4 bytes: [0, 5) ends past it",
    );
    rejects(
        &single_lease_program("2..5", 0),
        "a write lend must stay inside the payload's 4 bytes: [2, 5) ends past it",
    );
    rejects(
        &single_lease_program("4..5", 0),
        "a write lend must stay inside the payload's 4 bytes: [4, 5) ends past it",
    );
}

#[test]
fn negative_empty_and_inverted_ranges_refused() {
    rejects(
        &single_lease_program("0..0", 0),
        "a write lend must cover at least one byte: [0, 0) is empty",
    );
    rejects(
        &single_lease_program("2..2", 0),
        "a write lend must cover at least one byte: [2, 2) is empty",
    );
    rejects(
        &single_lease_program("3..1", 0),
        "a write lend must cover at least one byte: [3, 1) is empty",
    );
    rejects(
        &single_lease_program("4..2", 0),
        "a write lend must cover at least one byte: [4, 2) is empty",
    );
}

#[test]
fn negative_overlapping_sub_ranges_refused() {
    assert!(LeaseRange { low: 0, high: 3 }.overlaps(LeaseRange { low: 2, high: 4 }));
    assert!(LeaseRange { low: 0, high: 2 }.overlaps(LeaseRange { low: 1, high: 3 }));

    rejects(&two_lease_program("0..3", "2..4"), "OverlappingLeases");
    rejects(&two_lease_program("0..2", "1..3"), "OverlappingLeases");
    rejects(&two_lease_program("0..2", "0..2"), "OverlappingLeases");
    rejects(&two_lease_program("0..4", "2..4"), "OverlappingLeases");
}

#[test]
fn negative_worker_footprint_exceeding_lease_extent_refused() {
    rejects(
        &single_lease_program("0..2", 2),
        "does not fit the leased range [0, 2) of extent 2",
    );
}

#[test]
fn negative_task_record_bytes_field_refused() {
    let source = "#import std.concurrency; concurrency checked;
type Packet { data: bytes }
fn worker(x: i32) -> i32 {
  return x;
}
fn main() -> i32 effects { spawn, join, may_block } {
  let v = 1;
  thread scope s {
    match spawn s worker(copy v) {
      Result::Ok { value: h } => {
        let out = join move h?;
        return out;
      }
      Result::Err { error: e } => {
        return 0;
      }
    }
  }
}";
    rejects(source, "WRITE-LEND-TASKS-EXTENT");
}
