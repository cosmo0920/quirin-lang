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

//! Card CONF-13 (`CONF-MUTEX-SYNC-KINDS`): the `source.mutex.guard.v1`
//! forms that lower to a represented refusal. `wait MUTEX with GUARD;` — a
//! condition-variable wait — is new: it lowers to `UnsupportedConstruct {
//! ConditionVariable }` and the unedited core rejects it at `Q622`. Each
//! refusal has an accepted control differing by that one statement, a
//! near-miss keeps its grammar refusal, and a C primitive spelling refuses at
//! name resolution before lowering (the measured reason it is not a form).
use qcore_core::mutex_invariant::{
    MutexInvariantEvent, UnsupportedSynchronization as K, check_mutex_invariant_program,
    recheck_mutex_invariant_certificate,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_mutex::{LoweredMutexModule, has_source_mutex, lower_source_mutex};

fn lower(source: &str) -> Result<LoweredMutexModule, Vec<String>> {
    let parsed = parse_source_program(source).map_err(|e| vec![e.to_string()])?;
    assert!(
        has_source_mutex(&parsed),
        "route detection must select this module"
    );
    let typed = elaborate_source(&parsed)
        .map_err(|d| d.into_iter().map(|d| d.code.to_owned()).collect::<Vec<_>>())?;
    lower_source_mutex(&parsed, &typed, "main")
        .map_err(|d| d.into_iter().map(|d| d.code.to_owned()).collect())
}

fn codes(source: &str) -> Result<LoweredMutexModule, Vec<String>> {
    let module = lower(source)?;
    match check_mutex_invariant_program(&module.program) {
        Ok(certificate) => {
            recheck_mutex_invariant_certificate(&module.program, &certificate).unwrap();
            Ok(module)
        }
        Err(diagnostics) => Err(diagnostics
            .iter()
            .map(|d| module.locate(d).code.to_owned())
            .collect()),
    }
}

fn entry(body: &str) -> String {
    format!("#import std.concurrency; fn main() -> unit {{ thread scope s {{ {body} }} }}")
}

const DECLARATIONS: &str = "let buf = protected 4; let m = mutex guards buf;";

fn constructs(module: &LoweredMutexModule) -> Vec<K> {
    module
        .program
        .events
        .iter()
        .filter_map(|event| match event {
            MutexInvariantEvent::UnsupportedConstruct { construct, .. } => Some(*construct),
            _ => None,
        })
        .collect()
}

#[test]
fn the_control_without_the_wait_is_accepted() {
    let module = codes(&entry(&format!(
        "{DECLARATIONS} with lock m as g {{ read buf with g; }}"
    )))
    .unwrap();
    assert!(constructs(&module).is_empty());
}

#[test]
fn a_wait_with_a_guard_is_the_condition_variable_refusal() {
    let source = entry(&format!(
        "{DECLARATIONS} with lock m as g {{ read buf with g; wait m with g; read buf with g; }}"
    ));
    let module = lower(&source).unwrap();
    assert_eq!(constructs(&module), vec![K::ConditionVariable]);
    assert_eq!(codes(&source).unwrap_err(), vec!["Q622"]);
}

#[test]
fn a_wait_with_a_guard_in_a_child_task_is_refused_the_same_way() {
    let source = entry(&format!(
        "{DECLARATIONS} thread scope c {{ with lock m as gc {{ wait m with gc; }} }}"
    ));
    let module = lower(&source).unwrap();
    assert_eq!(constructs(&module), vec![K::ConditionVariable]);
    assert_eq!(codes(&source).unwrap_err(), vec!["Q622"]);
}

#[test]
fn the_unranked_nested_section_still_lowers_through_the_same_table() {
    let source = entry(&format!(
        "{DECLARATIONS} with lock m as g {{ with lock m as h {{ read buf with h; }} }}"
    ));
    let module = lower(&source).unwrap();
    assert_eq!(constructs(&module), vec![K::NestedProtectingMutex]);
    assert_eq!(codes(&source).unwrap_err(), vec!["Q622"]);
}

#[test]
fn the_announced_acquisition_keeps_its_own_meaning() {
    // `wait MUTEX;` is this profile's waiter registration, not a condition
    // variable: it still lowers to `RegisterWaiter` and checks.
    let module = codes(&entry(&format!(
        "{DECLARATIONS} thread scope c {{ wait m; with lock m as gc {{ read buf with gc; }} }}"
    )))
    .unwrap();
    assert!(constructs(&module).is_empty());
    assert!(
        module
            .program
            .events
            .iter()
            .any(|event| matches!(event, MutexInvariantEvent::RegisterWaiter { .. }))
    );
}

#[test]
fn a_near_miss_keeps_its_grammar_refusal() {
    for statement in ["wait m with;", "wait m g;", "wait m with g g;"] {
        let source = entry(&format!(
            "{DECLARATIONS} with lock m as g {{ {statement} }}"
        ));
        assert_eq!(lower(&source).unwrap_err(), vec!["Q600"], "{statement}");
    }
}

#[test]
fn a_c_primitive_spelling_refuses_at_name_resolution_before_lowering() {
    // Measured, not assumed: these spellings are not source forms, because
    // reserving them would collide with the libc contract corpus (constraint
    // 14). They refuse — fail-closed — at `Q013`, before any lowering.
    for statement in [
        "mtx_trylock(m);",
        "pthread_mutex_timedlock(m);",
        "pthread_rwlock_rdlock(m);",
        "cnd_signal(m);",
    ] {
        let source = entry(&format!(
            "{DECLARATIONS} with lock m as g {{ {statement} }}"
        ));
        assert_eq!(lower(&source).unwrap_err(), vec!["Q013"], "{statement}");
    }
}
