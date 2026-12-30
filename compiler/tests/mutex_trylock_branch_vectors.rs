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

//! Card `MUTEX-TRYLOCK-OUTCOME-BRANCH`: binds `trylock_outcome_admitted` in
//! `qcore_core::mutex_trylock_branch` to `QCore.MutexTryLockBranch.trylockOutcomeAdmitted`
//! via `crates/qcore-core/tests/vectors/mutex_trylock_branch.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_core::mutex_trylock_branch::{TryLockOutcome, trylock_outcome_admitted};

fn outcome_from(name: &str) -> TryLockOutcome {
    match name {
        "acquired" => TryLockOutcome::Acquired,
        "busy" => TryLockOutcome::Busy,
        other => panic!("unknown TryLockOutcome `{other}`"),
    }
}

#[test]
fn mutex_trylock_branch_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/mutex_trylock_branch.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.MutexTryLockBranch");
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "trylock_outcome_admitted",
        |row| {
            trylock_outcome_admitted(
                outcome_from(row.str("outcome")),
                row.bool("task_live"),
                row.bool("mutex_live"),
                row.bool("mutex_destroyed"),
                row.bool("held_by_self"),
                row.bool("held_by_other"),
                row.bool("guard_fresh"),
            )
        },
        |row| row.expected_bool(),
    );
    assert_eq!(rows.len(), 12);
    harness.finish();
}
