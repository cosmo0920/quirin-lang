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

//! Card CONF-10: the three gates of `qcore_core::task_mutex_share` — the
//! share gate, the reach gate and the release gate — bound to their Lean
//! twins in `QCore.TaskMutexShare` by the single-source decision vectors
//! `crates/qcore-core/tests/vectors/task_mutex_share.vectors.json`. Each table
//! is the gate's whole truth table, so the binding is exhaustive rather than
//! sampled.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_core::task_mutex_share::{ReachGate, ShareGate, reach_gate, release_gate, share_gate};

fn share_gate_name(gate: ShareGate) -> &'static str {
    match gate {
        ShareGate::Admit => "admit",
        ShareGate::Absent => "absent",
        ShareGate::Mismatched => "mismatched",
        ShareGate::NoCustody => "noCustody",
    }
}

fn reach_gate_name(gate: ReachGate) -> &'static str {
    match gate {
        ReachGate::Custodian => "custodian",
        ReachGate::Mediated => "mediated",
        ReachGate::Undeclared => "undeclared",
    }
}

#[test]
fn task_mutex_share_gate_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/task_mutex_share.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.TaskMutexShare");
    let mut harness = file.harness();
    let share = harness.assert_table(
        "share_gate",
        |row| {
            share_gate_name(share_gate(
                row.bool("live"),
                row.bool("protects_buffer"),
                row.bool("creator_custody"),
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(share.len(), 8);
    let reach = harness.assert_table(
        "reach_gate",
        |row| {
            reach_gate_name(reach_gate(
                row.bool("custodian"),
                row.bool("declared_share"),
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(reach.len(), 4);
    let release = harness.assert_table(
        "release_gate",
        |row| release_gate(row.bool("share_outstanding")),
        |row| row.expected_bool(),
    );
    assert_eq!(release.len(), 2);
    harness.finish();
}
