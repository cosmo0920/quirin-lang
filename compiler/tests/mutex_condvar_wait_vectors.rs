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

//! Card `MUTEX-CONDVAR-WAIT-ADMISSION`: binds `condvar_wait_admitted` in
//! `qcore_core::mutex_condvar_wait` to
//! `QCore.MutexCondvarWait.condvarWaitAdmitted` via
//! `crates/qcore-core/tests/vectors/mutex_condvar_wait.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_core::mutex_condvar_wait::condvar_wait_admitted;

#[test]
fn mutex_condvar_wait_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/mutex_condvar_wait.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.MutexCondvarWait");
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "condvar_wait_admitted",
        |row| {
            condvar_wait_admitted(
                row.bool("task_live"),
                row.bool("mutex_live"),
                row.bool("mutex_destroyed"),
                row.bool("old_guard_live"),
                row.bool("old_guard_held_by_task"),
                row.bool("old_guard_on_target_mutex"),
                row.bool("old_guard_closed"),
                row.bool("old_guard_borrow_free"),
                row.bool("new_guard_fresh"),
            )
        },
        |row| row.expected_bool(),
    );
    assert_eq!(rows.len(), 10);
    harness.finish();
}
