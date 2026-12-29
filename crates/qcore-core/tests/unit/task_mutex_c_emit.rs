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

//! The shape gate, the certificate recheck and the emitted text of
//! `task_mutex_c_emit`. Each control changes one event or one field of an
//! admitted program. The native and sanitized runs are
//! `compiler/tests/task_mutex_route.rs`.

use super::*;
use crate::mutex_invariant::InvariantWitness;
use crate::task_mutex_share::{MutexShare, check_task_mutex_share};

const SHARE: MutexShare = MutexShare {
    buffer: 1,
    mutex: 1,
};

fn prefix() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::Acquire { buffer: 1 },
        ComposedEvent::Protect {
            task: 0,
            mutex: 1,
            buffer: 1,
            invariant: 1,
        },
        ComposedEvent::EnterScope { task: 0, scope: 1 },
    ]
}

fn child() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::Spawn {
            parent: 0,
            scope: 1,
            child: 1,
            shares: vec![SHARE],
        },
        ComposedEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 1,
        },
        ComposedEvent::OpenInvariant { task: 1, guard: 1 },
        ComposedEvent::Access {
            task: 1,
            buffer: 1,
            access: BufferAccess::Write,
            guard: Some(1),
        },
        ComposedEvent::CloseInvariant {
            task: 1,
            guard: 1,
            witness: InvariantWitness::Declared { invariant: 1 },
        },
        ComposedEvent::Unlock { task: 1, guard: 1 },
        ComposedEvent::Complete { child: 1 },
    ]
}

fn creator_read() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::Lock {
            task: 0,
            mutex: 1,
            guard: 2,
        },
        ComposedEvent::Access {
            task: 0,
            buffer: 1,
            access: BufferAccess::Read,
            guard: Some(2),
        },
        ComposedEvent::Unlock { task: 0, guard: 2 },
    ]
}

fn exit() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::ExitScope { task: 0, scope: 1 },
        ComposedEvent::Unprotect { task: 0, mutex: 1 },
        ComposedEvent::Drop { task: 0, buffer: 1 },
    ]
}

const JOIN: ComposedEvent = ComposedEvent::Join {
    parent: 0,
    child: 1,
};

fn certified(events: Vec<ComposedEvent>) -> CertifiedTrace {
    let certificate = check_task_mutex_share(&events).expect("the trace is admitted");
    CertifiedTrace {
        events,
        certificate,
    }
}

fn normal() -> Vec<ComposedEvent> {
    [prefix(), child(), creator_read(), vec![JOIN], exit()].concat()
}

fn program() -> TaskMutexProgram {
    TaskMutexProgram {
        normal: certified(normal()),
        failures: vec![certified(vec![]), certified([prefix(), exit()].concat())],
        initial: BTreeMap::from([(1, 7)]),
        writes: BTreeMap::new(),
        result: Some(0),
    }
}

#[test]
fn the_plan_names_each_fallible_site_and_the_childs_segment() {
    let plan = plan(&program()).expect("admitted");
    assert_eq!(plan.sites, [0, 3]);
    assert_eq!(
        plan.children,
        [ChildSegment {
            child: 1,
            spawn: 3,
            complete: 9
        }]
    );
}

#[test]
fn the_reference_execution_of_every_path() {
    let program = program();
    assert_eq!(
        interpret_task_mutex(&program, TaskMutexOutcome::Normal).unwrap(),
        [
            "acquire 0 1 7",
            "create 1",
            "spawn 0 1",
            "lock 1 1",
            "open 1",
            "write 1 1 1006",
            "close 1",
            "unlock 1",
            "result 1 unit",
            "lock 1 2",
            "read 0 1 1006",
            "unlock 2",
            "join 0 1",
            "destroy-mutex 1",
            "drop 0 1",
            "result 0 i32 0",
        ]
    );
    assert_eq!(
        interpret_task_mutex(&program, TaskMutexOutcome::SiteFails(0)).unwrap(),
        ["acquire-failed 0", "result 0 error AllocError"]
    );
    assert_eq!(
        interpret_task_mutex(&program, TaskMutexOutcome::SiteFails(1)).unwrap(),
        [
            "acquire 0 1 7",
            "create 1",
            "create-failed 1",
            "destroy-mutex 1",
            "drop 0 1",
            "result 0 error SpawnError",
        ]
    );
    assert_eq!(
        interpret_task_mutex(&program, TaskMutexOutcome::SiteFails(2)),
        Err(TaskMutexEmissionRefusal::NoSuchSite { site: 2 })
    );
}

/// The child's section is in the child's own function, the creator waits for
/// it, and one entry point is emitted.
#[test]
fn the_child_runs_its_own_section_on_its_own_thread() {
    let c = emit_task_mutex_c11(&program()).expect("emitted");
    let (definitions, main) = c.split_once("int main(void)").expect("one entry");
    assert_eq!(c_program::entry_definitions(&c).len(), 1);
    assert!(definitions.contains("static int qcore_task_mutex_child_1(void *qcore_task_arg)"));
    assert!(definitions.contains("*b1 = INT32_C(1006);"));
    assert!(!main.contains("QCORE_DIAG_RESOURCE_WRITE"));
    let create = main.find("QCORE_TASK_CREATE(").expect("a real thread");
    let wait = main
        .find("qcore_turn_await(&qcore_turn_1, 2)")
        .expect("a wait");
    let lock = main.find("mtx_lock(&m1)").expect("the creator's section");
    let join = main.find("QCORE_TASK_JOIN(").expect("a real join");
    assert!(create < wait && wait < lock && lock < join);
}

/// A trace admitted by both checkers whose child is interleaved with its
/// creator is outside the rendered shape: the program would not realise it.
#[test]
fn an_interleaved_child_is_refused() {
    let interleaved = [
        prefix(),
        child()[..1].to_vec(),
        creator_read(),
        child()[1..].to_vec(),
        vec![JOIN],
        exit(),
    ]
    .concat();
    let mut control = program();
    control.normal = certified(interleaved);
    assert_eq!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::OutsideShape { event: 4 })
    );
    assert!(emit_task_mutex_c11(&control).is_err());
}

#[test]
fn a_missing_failure_path_is_refused() {
    let mut control = program();
    control.failures.pop();
    assert_eq!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::FailurePathCount {
            sites: 2,
            failures: 1
        })
    );
}

/// The failure path of a spawn that lets the child run is an admitted trace,
/// and not a failure edge.
#[test]
fn a_failure_path_that_does_more_than_release_is_refused() {
    let mut control = program();
    control.failures[1] = certified(normal());
    assert_eq!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::FailurePathShape { site: 1 })
    );
    // And one that leaves the normal path's prefix.
    let mut control = program();
    control.failures[1] = certified(vec![]);
    assert_eq!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::FailurePathShape { site: 1 })
    );
}

#[test]
fn a_buffer_without_an_initial_value_is_refused() {
    let mut control = program();
    control.initial.clear();
    assert_eq!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::InitialValue { buffer: 1 })
    );
}

/// Each published field is rechecked: a certificate with any one of them
/// changed renders nothing.
#[test]
fn an_edited_certificate_is_refused_field_by_field() {
    type Edit = fn(&mut TaskMutexShareCertificate);
    let edits: [(&str, Edit); 4] = [
        ("composed_events", |c| c.composed_events += 1),
        ("ledger_acts", |c| c.ledger_acts -= 1),
        ("shares", |c| c.shares.clear()),
        ("mediated_reaches", |c| c.mediated_reaches[0].guard = None),
    ];
    for (field, edit) in edits {
        let mut control = program();
        edit(&mut control.normal.certificate);
        assert_eq!(
            plan(&control),
            Err(TaskMutexEmissionRefusal::Unchecked {
                site: None,
                error: TaskMutexShareRecheckError::FieldMismatch { field }
            })
        );
    }
    let mut control = program();
    control.failures[1].certificate.mutex.checked_events += 1;
    assert!(matches!(
        plan(&control),
        Err(TaskMutexEmissionRefusal::Unchecked {
            site: Some(1),
            error: TaskMutexShareRecheckError::Mutex(_)
        })
    ));
}

/// The recheck's own kernel refuses what the composition rules refuse, before
/// it compares a field, and refuses what only the ledger sees.
#[test]
fn the_recheck_kernel_refuses_on_its_own() {
    let certificate = program().normal.certificate;
    let recheck =
        |events: &[ComposedEvent]| recheck_task_mutex_share_certificate(events, &certificate);
    // Rule 3: the generation destroyed while the share is outstanding.
    let mut early = normal();
    let join = early.iter().position(|e| *e == JOIN).unwrap();
    early.remove(join);
    assert_eq!(
        recheck(&early),
        Err(TaskMutexShareRecheckError::KernelRefuses { event: join + 1 })
    );
    // Rule 1: a share of a Buffer under a generation that is not live.
    let mut absent = normal();
    absent.remove(1);
    assert_eq!(
        recheck(&absent),
        Err(TaskMutexShareRecheckError::KernelRefuses { event: 2 })
    );
    // Rule 2: a reach by a child that declared no share.
    let mut undeclared = normal();
    if let ComposedEvent::Spawn { shares, .. } = &mut undeclared[3] {
        shares.clear();
    }
    assert_eq!(
        recheck(&undeclared),
        Err(TaskMutexShareRecheckError::KernelRefuses { event: 6 })
    );
    // Rule 4: a Buffer left in custody.
    let mut kept = normal();
    kept.pop();
    assert_eq!(
        recheck(&kept),
        Err(TaskMutexShareRecheckError::KernelUnfinished)
    );
    // The scope exit before the join: the kernel has no scopes, and the same
    // acts are counted, so the ledger's rerun is what refuses.
    let mut scope = normal();
    let join = scope.iter().position(|e| *e == JOIN).unwrap();
    scope.swap(join, join + 1);
    assert!(matches!(
        recheck(&scope),
        Err(TaskMutexShareRecheckError::Refused(
            crate::task_mutex_share::TaskMutexShareRefusal::Ledger { .. }
        ))
    ));
}

/// The emitter keeps one file-scope object per identity. Whether an identity
/// may return after its release is the checkers' decision; the plan refuses it
/// either way.
#[test]
fn a_reused_identity_is_never_rendered() {
    let again = |events: Vec<ComposedEvent>, failures: Vec<CertifiedTrace>| {
        check_task_mutex_share(&events).map(|certificate| {
            plan(&TaskMutexProgram {
                normal: CertifiedTrace {
                    events,
                    certificate,
                },
                failures,
                initial: BTreeMap::from([(1, 7)]),
                writes: BTreeMap::new(),
                result: None,
            })
        })
    };
    let protect = prefix()[1].clone();
    let [unprotect, drop] = [exit()[1].clone(), exit()[2].clone()];
    let acquire = prefix()[0].clone();
    let buffer = again(
        vec![acquire.clone(), drop.clone(), acquire.clone(), drop.clone()],
        vec![
            certified(vec![]),
            certified(vec![acquire.clone(), drop.clone()]),
        ],
    );
    let mutex = again(
        vec![
            acquire,
            protect.clone(),
            unprotect.clone(),
            protect,
            unprotect,
            drop,
        ],
        vec![certified(vec![])],
    );
    for (what, outcome) in [("buffer", buffer), ("mutex", mutex)] {
        println!("{what}: {outcome:?}");
        assert!(!matches!(outcome, Ok(Ok(_))), "{what}");
    }
}

/// Explicit source-spelled write values flow to both the reference execution
/// and the emitted C11 text (including `i32::MIN` via `INT32_MIN`), and a
/// write-value entry naming a non-write event or an out-of-bounds index is
/// refused fail-closed by `plan`.
#[test]
fn explicit_write_values_flow_to_reference_and_c11_and_bad_indices_refuse() {
    let mut explicit = program();
    // Index 6 in `normal()` is the child's `Access { Write }` event.
    assert!(matches!(
        explicit.normal.events[6],
        ComposedEvent::Access {
            access: BufferAccess::Write,
            ..
        }
    ));
    explicit.writes.insert(6, i32::MIN);
    let observed = interpret_task_mutex(&explicit, TaskMutexOutcome::Normal).expect("admitted");
    assert!(
        observed.contains(&format!("write 1 1 {}", i32::MIN)),
        "{observed:?}"
    );
    assert!(
        observed.contains(&format!("read 0 1 {}", i32::MIN)),
        "{observed:?}"
    );
    let c = emit_task_mutex_c11(&explicit).expect("emits");
    assert!(c.contains("*b1 = INT32_MIN;"), "{c}");

    // Fail-closed: index 0 is `Acquire`, not `Access { Write }`.
    let mut bad_kind = program();
    bad_kind.writes.insert(0, 42);
    assert_eq!(
        plan(&bad_kind),
        Err(TaskMutexEmissionRefusal::WriteValue { event: 0 })
    );

    // Fail-closed: out-of-bounds index.
    let mut oob = program();
    let past_end = oob.normal.events.len();
    oob.writes.insert(past_end, 42);
    assert_eq!(
        plan(&oob),
        Err(TaskMutexEmissionRefusal::WriteValue { event: past_end })
    );
}
