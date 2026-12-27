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

//! Card `TASK-MUTEX-CONCURRENT-EMISSION-REACH`: `check_discipline` and
//! `check_task_mutex_share` bound to `QCore.TaskMutexAdmission.decisions`.
//!
//! Each row of `task_mutex_discipline.vectors.json` is one path. Lean decides
//! it in `QCore.Vectors.TaskMutexAdmissionVectors`, and here the Rust gate and
//! the Rust checkers decide the same path. The rows are a sample: that the
//! Rust functions are the Lean ones on every path is not proved.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use std::collections::BTreeMap;

use decision_vectors::{CtorValue, VectorFile};
use qcore_core::mutex_invariant::InvariantWitness;
use qcore_core::task_mutex_discipline::check_discipline;
use qcore_core::task_mutex_interleaving::interleavings;
use qcore_core::task_mutex_share::{
    BufferAccess, ComposedEvent, MutexShare, check_task_mutex_share,
};

/// The elements of a `cons`/`nil` constructor list.
fn elements<'a>(mut list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        out.push(list.arg_ctor(0, id));
        list = list.arg_ctor(1, id);
    }
    assert_eq!(list.ctor, "nil", "{id}");
    out
}

fn event(value: CtorValue<'_>, id: &str) -> ComposedEvent {
    let nat = |value: CtorValue<'_>, at| u32::try_from(value.arg_int(at, id)).expect("a natural");
    let n = |at| nat(value, at);
    match value.ctor {
        "acquire" => ComposedEvent::Acquire { buffer: n(0) },
        "enterScope" => ComposedEvent::EnterScope {
            task: n(0),
            scope: n(1),
        },
        "exitScope" => ComposedEvent::ExitScope {
            task: n(0),
            scope: n(1),
        },
        "protect" => ComposedEvent::Protect {
            task: n(0),
            mutex: n(1),
            buffer: n(2),
            invariant: n(3),
        },
        "spawn" => ComposedEvent::Spawn {
            parent: n(0),
            scope: n(1),
            child: n(2),
            shares: elements(value.arg_ctor(3, id), id)
                .into_iter()
                .map(|share| MutexShare {
                    buffer: nat(share, 0),
                    mutex: nat(share, 1),
                })
                .collect(),
        },
        "lock" => ComposedEvent::Lock {
            task: n(0),
            mutex: n(1),
            guard: n(2),
        },
        "openInvariant" => ComposedEvent::OpenInvariant {
            task: n(0),
            guard: n(1),
        },
        "closeInvariant" => ComposedEvent::CloseInvariant {
            task: n(0),
            guard: n(1),
            witness: InvariantWitness::Declared { invariant: n(2) },
        },
        "closeUnwritten" => ComposedEvent::CloseInvariant {
            task: n(0),
            guard: n(1),
            witness: InvariantWitness::NoWriteOccurred,
        },
        "unlock" => ComposedEvent::Unlock {
            task: n(0),
            guard: n(1),
        },
        "access" => ComposedEvent::Access {
            task: n(0),
            buffer: n(1),
            access: match value.arg_str(2, id) {
                "read" => BufferAccess::Read,
                "write" => BufferAccess::Write,
                other => panic!("{id}: unknown access {other}"),
            },
            guard: {
                let guard = value.arg_ctor(3, id);
                (guard.ctor == "some").then(|| nat(guard, 0))
            },
        },
        "complete" => ComposedEvent::Complete { child: n(0) },
        "join" => ComposedEvent::Join {
            parent: n(0),
            child: n(1),
        },
        "unprotect" => ComposedEvent::Unprotect {
            task: n(0),
            mutex: n(1),
        },
        "drop" => ComposedEvent::Drop {
            task: n(0),
            buffer: n(1),
        },
        other => panic!("{id}: unknown event {other}"),
    }
}

#[test]
fn the_gate_and_the_checkers_match_the_lean_decisions() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/task_mutex_discipline.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.TaskMutexAdmission");
    let mut counts: BTreeMap<(bool, bool), usize> = BTreeMap::new();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let id = row.id.as_str();
        let path: Vec<ComposedEvent> = elements(row.ctor("path"), id)
            .into_iter()
            .map(|value| event(value, id))
            .collect();
        let expected = row.expected_ctor();
        let expected = (expected.arg_bool(0, id), expected.arg_bool(1, id));
        let found = (
            check_discipline(&path).is_ok(),
            check_task_mutex_share(&path).is_ok(),
        );
        assert_eq!(found, expected, "{id}: {path:?}");
        *counts.entry(found).or_default() += 1;
        // The theorem's conclusion, on the rows small enough for it.
        if found.0
            && let Some(orders) = interleavings(&path, 200)
        {
            for order in orders {
                assert!(check_task_mutex_share(&order).is_ok(), "{id}: {order:?}");
            }
        }
    }
    println!("{counts:?}");
    assert_eq!(
        counts,
        BTreeMap::from([
            ((false, false), 182),
            ((false, true), 3),
            ((true, false), 5),
            ((true, true), 79),
        ])
    );
}

/// Every theorem the gate rests on is audited, under the name the Rust text
/// cites.
#[test]
fn the_cited_theorems_are_audited() {
    const DISCIPLINE: &str = include_str!("../../proof/AuditTaskMutexDiscipline.lean");
    const ADMISSION: &str = include_str!("../../proof/AuditTaskMutexAdmission.lean");
    for (audit, namespace, theorems) in [
        (
            DISCIPLINE,
            "TaskMutexDiscipline",
            &["aDisciplinedPathIsNeverStuck", "inv_act"][..],
        ),
        (
            ADMISSION,
            "TaskMutexAdmission",
            &[
                "everyOrderOfADisciplinedPathIsAdmitted",
                "oneAdmittedOrderIsNotEnough",
                "eachPremiseIsNeeded",
                "aWideFanIsAdmittedInEveryOrder",
            ][..],
        ),
    ] {
        for theorem in theorems {
            let line = format!("#print axioms QCore.{namespace}.{theorem}");
            assert!(audit.contains(&line), "{theorem} must be audited");
        }
    }
}
