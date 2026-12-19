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

//! Card CONF-10: the task route's `own<Buffer>` shared under a checked mutex,
//! both ledgers checking one trace.
//!
//! The flagship is admitted; every control differs from it by one event or
//! one field and is refused by the party the composition assigns that
//! decision to — the ledger, a composition rule, or the mutex checker — so
//! each refusal is attributed rather than merely observed.

use super::*;

const ROOT: ComposedTask = 0;
const CHILD: ComposedTask = 1;
const B: BufferId = 7;
const M: MutexId = 3;
const SCOPE: ComposedScope = 10;

fn share() -> Vec<MutexShare> {
    vec![MutexShare {
        buffer: B,
        mutex: M,
    }]
}

/// The creator allocates a Buffer, protects it, creates a child that declares
/// a share of it under the generation, reads it under its own section while
/// the child runs, and the child writes it under the child's own section. The
/// creator joins, destroys the generation, drops the Buffer and exits.
fn flagship() -> Vec<ComposedEvent> {
    use ComposedEvent::*;
    vec![
        Acquire { buffer: B },
        EnterScope {
            task: ROOT,
            scope: SCOPE,
        },
        Protect {
            task: ROOT,
            mutex: M,
            buffer: B,
            invariant: 1,
        },
        Spawn {
            parent: ROOT,
            scope: SCOPE,
            child: CHILD,
            shares: share(),
        },
        Lock {
            task: ROOT,
            mutex: M,
            guard: 100,
        },
        Access {
            task: ROOT,
            buffer: B,
            access: BufferAccess::Read,
            guard: Some(100),
        },
        Unlock {
            task: ROOT,
            guard: 100,
        },
        Lock {
            task: CHILD,
            mutex: M,
            guard: 101,
        },
        OpenInvariant {
            task: CHILD,
            guard: 101,
        },
        Access {
            task: CHILD,
            buffer: B,
            access: BufferAccess::Write,
            guard: Some(101),
        },
        CloseInvariant {
            task: CHILD,
            guard: 101,
            witness: InvariantWitness::Declared { invariant: 1 },
        },
        Unlock {
            task: CHILD,
            guard: 101,
        },
        Complete { child: CHILD },
        Join {
            parent: ROOT,
            child: CHILD,
        },
        Unprotect {
            task: ROOT,
            mutex: M,
        },
        Drop {
            task: ROOT,
            buffer: B,
        },
        ExitScope {
            task: ROOT,
            scope: SCOPE,
        },
    ]
}

fn position(trace: &[ComposedEvent], wanted: impl Fn(&ComposedEvent) -> bool) -> usize {
    trace.iter().position(wanted).expect("the event is present")
}

fn child_write(trace: &[ComposedEvent]) -> usize {
    position(
        trace,
        |e| matches!(e, ComposedEvent::Access { task, .. } if *task == CHILD),
    )
}

#[track_caller]
fn composition_refusal(trace: &[ComposedEvent]) -> (Option<usize>, CompositionRule) {
    match check_task_mutex_share(trace) {
        Err(TaskMutexShareRefusal::Composition { event, rule }) => (event, rule),
        other => panic!("expected a composition refusal, got {other:?}"),
    }
}

#[track_caller]
fn mutex_codes(trace: &[ComposedEvent]) -> Vec<&'static str> {
    match check_task_mutex_share(trace) {
        Err(TaskMutexShareRefusal::Mutex(diagnostics)) => diagnostics
            .iter()
            .map(MutexInvariantDiagnostic::code)
            .collect(),
        other => panic!("expected a mutex refusal, got {other:?}"),
    }
}

#[test]
fn an_owned_buffer_crosses_under_a_checked_mutex_with_both_ledgers_checking_one_trace() {
    let trace = flagship();
    let certificate = check_task_mutex_share(&trace).expect("the flagship is admitted");
    assert_eq!(certificate.composed_events, trace.len());
    // Both checkers saw the trace: every ledger act was admitted by the
    // ledger, and the mutex checker certified every projected event.
    // Ledger acts: acquire, enter, protect, reserve+commit, root read,
    // complete, join, drop, exit.
    assert_eq!(certificate.ledger_acts, 10);
    assert_eq!(
        certificate.mutex.checked_events,
        project_mutex_program(&trace).events.len()
    );
    assert_eq!(certificate.mutex.checked_events, 13);
    assert_eq!(
        certificate.shares,
        vec![AdmittedShare {
            event: 3,
            parent: ROOT,
            child: CHILD,
            share: MutexShare {
                buffer: B,
                mutex: M
            },
        }]
    );
    // The child's write is the one reach the ledger never saw: it was
    // mediated by the declared share and guarded, as the mutex certificate
    // says.
    assert_eq!(
        certificate.mediated_reaches,
        vec![MediatedReach {
            event: child_write(&trace),
            task: CHILD,
            buffer: B,
            access: BufferAccess::Write,
            guard: Some(101),
        }]
    );
}

#[test]
fn the_projection_is_positionwise_and_carries_the_payload_footprint() {
    let trace = flagship();
    let program = project_mutex_program(&trace);
    let expected: Vec<_> = trace.iter().filter_map(project_mutex_event).collect();
    assert_eq!(program.events, expected);
    assert_eq!(program.initial_custody.get(&B), Some(&ROOT));
    assert_eq!(
        program.initial_shares,
        vec![ShareGrant {
            task: ROOT,
            footprint: payload(B),
            share: FULL_ACCESS,
        }]
    );
    // The generation protects exactly the whole payload of the shared Buffer.
    assert!(program.events.contains(&MutexInvariantEvent::CreateMutex {
        task: ROOT,
        mutex: M,
        protects: vec![payload(B)],
        invariant: 1,
    }));
}

// ---- rule 1: the share gate ----

#[test]
fn a_share_naming_no_generation_is_refused_as_absent() {
    let mut trace = flagship();
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    if let ComposedEvent::Spawn { shares, .. } = &mut trace[spawn] {
        shares[0].mutex = 99;
    }
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(spawn),
            CompositionRule::ShareProtocolAbsent {
                buffer: B,
                mutex: 99
            }
        )
    );
}

#[test]
fn a_share_under_a_generation_over_another_buffer_is_refused_as_mismatched() {
    let mut trace = flagship();
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    trace.insert(0, ComposedEvent::Acquire { buffer: 8 });
    trace.insert(
        3,
        ComposedEvent::Protect {
            task: ROOT,
            mutex: 4,
            buffer: 8,
            invariant: 2,
        },
    );
    let spawn = spawn + 2;
    if let ComposedEvent::Spawn { shares, .. } = &mut trace[spawn] {
        shares[0].mutex = 4;
    }
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(spawn),
            CompositionRule::ShareProtocolMismatched {
                buffer: B,
                mutex: 4
            }
        )
    );
}

#[test]
fn a_share_declared_by_a_task_without_custody_is_refused() {
    // The child, which holds a share but no custody, tries to share onward.
    let mut trace = flagship();
    let complete = position(&trace, |e| matches!(e, ComposedEvent::Complete { .. }));
    let onward = vec![
        ComposedEvent::EnterScope {
            task: CHILD,
            scope: 11,
        },
        ComposedEvent::Spawn {
            parent: CHILD,
            scope: 11,
            child: 2,
            shares: share(),
        },
    ];
    let at = complete;
    trace.splice(at..at, onward);
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(at + 1),
            CompositionRule::ShareWithoutCustody { buffer: B }
        )
    );
}

#[test]
fn a_creation_declaring_one_buffer_twice_is_refused() {
    let mut trace = flagship();
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    if let ComposedEvent::Spawn { shares, .. } = &mut trace[spawn] {
        shares.push(shares[0]);
    }
    assert_eq!(
        composition_refusal(&trace),
        (Some(spawn), CompositionRule::DuplicateShare { buffer: B })
    );
}

// ---- rule 2: the reach gate ----

#[test]
fn a_child_without_a_declared_share_may_not_reach_the_buffer() {
    let mut trace = flagship();
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    if let ComposedEvent::Spawn { shares, .. } = &mut trace[spawn] {
        shares.clear();
    }
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(child_write(&trace)),
            CompositionRule::UndeclaredReach {
                task: CHILD,
                buffer: B
            }
        )
    );
}

// ---- rule 3: the release gate ----

#[test]
fn the_buffer_may_not_be_dropped_while_a_share_is_outstanding() {
    let mut trace = flagship();
    let drop = position(&trace, |e| matches!(e, ComposedEvent::Drop { .. }));
    let event = trace.remove(drop);
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    trace.insert(spawn + 1, event);
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(spawn + 1),
            CompositionRule::DropWhileShared { buffer: B }
        )
    );
}

#[test]
fn the_generation_may_not_be_destroyed_while_a_share_is_outstanding() {
    let mut trace = flagship();
    let unprotect = position(&trace, |e| matches!(e, ComposedEvent::Unprotect { .. }));
    let event = trace.remove(unprotect);
    let complete = position(&trace, |e| matches!(e, ComposedEvent::Complete { .. }));
    // After the child finished but before the creator joined it: the share is
    // still outstanding until the join, whatever the child is doing.
    trace.insert(complete + 1, event);
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(complete + 1),
            CompositionRule::UnprotectWhileShared { mutex: M }
        )
    );
}

// ---- rule 4: activity and completion ----

#[test]
fn a_finished_child_may_not_act_on_the_mutex() {
    let mut trace = flagship();
    let complete = position(&trace, |e| matches!(e, ComposedEvent::Complete { .. }));
    trace.insert(
        complete + 1,
        ComposedEvent::Lock {
            task: CHILD,
            mutex: M,
            guard: 102,
        },
    );
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(complete + 1),
            CompositionRule::TaskNotActive { task: CHILD }
        )
    );
}

#[test]
fn a_trace_that_never_joins_its_child_is_refused_at_its_end() {
    let mut trace = flagship();
    trace.retain(|e| {
        !matches!(
            e,
            ComposedEvent::Join { .. }
                | ComposedEvent::Unprotect { .. }
                | ComposedEvent::Drop { .. }
                | ComposedEvent::ExitScope { .. }
        )
    });
    assert_eq!(
        composition_refusal(&trace),
        (
            None,
            CompositionRule::Unfinished(UnfinishedWork::ChildNotJoined { child: CHILD })
        )
    );
}

#[test]
fn a_trace_that_leaves_the_generation_live_is_refused_at_its_end() {
    let mut trace = flagship();
    trace.retain(|e| !matches!(e, ComposedEvent::Unprotect { .. }));
    assert_eq!(
        composition_refusal(&trace),
        (
            None,
            CompositionRule::Unfinished(UnfinishedWork::GenerationNotDestroyed { mutex: M })
        )
    );
}

#[test]
fn a_trace_that_leaves_the_buffer_live_is_refused_at_its_end() {
    let mut trace = flagship();
    trace.retain(|e| !matches!(e, ComposedEvent::Drop { .. }));
    assert_eq!(
        composition_refusal(&trace),
        (
            None,
            CompositionRule::Unfinished(UnfinishedWork::BufferNotDropped { buffer: B })
        )
    );
}

// ---- the ledger's half is load-bearing ----

#[test]
fn the_ledger_refuses_a_join_before_the_child_completed() {
    let mut trace = flagship();
    let complete = position(&trace, |e| matches!(e, ComposedEvent::Complete { .. }));
    trace.remove(complete);
    let join = position(&trace, |e| matches!(e, ComposedEvent::Join { .. }));
    assert_eq!(
        check_task_mutex_share(&trace),
        Err(TaskMutexShareRefusal::Ledger {
            event: join,
            error: TaskLedgerError::ChildNotCompleted(u64::from(CHILD)),
        })
    );
}

#[test]
fn the_ledger_refuses_a_scope_exit_before_the_join() {
    let mut trace = flagship();
    let exit = trace.pop().expect("the flagship ends with its scope exit");
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    trace.insert(spawn + 1, exit);
    assert!(matches!(
        check_task_mutex_share(&trace),
        Err(TaskMutexShareRefusal::Ledger {
            error: TaskLedgerError::ScopeBusy(_),
            ..
        })
    ));
}

// ---- the mutex checker's half is load-bearing ----

#[test]
fn a_child_that_reaches_the_shared_buffer_outside_the_protocol_is_refused_by_the_mutex_checker() {
    let mut trace = flagship();
    let write = child_write(&trace);
    if let ComposedEvent::Access { guard, .. } = &mut trace[write] {
        *guard = None;
    }
    // The share is declared, so the composition admits the reach as mediated;
    // the unguarded reach of a protected payload is the core's own `Q611`.
    assert!(mutex_codes(&trace).contains(&"Q611"));
}

#[test]
fn the_creator_is_held_to_the_same_protocol() {
    let mut trace = flagship();
    let read = position(
        &trace,
        |e| matches!(e, ComposedEvent::Access { task, .. } if *task == ROOT),
    );
    if let ComposedEvent::Access { guard, .. } = &mut trace[read] {
        *guard = None;
    }
    // The creator is the custodian, so the ledger admits its read; the mutex
    // checker refuses it, because the payload is protected.
    assert!(mutex_codes(&trace).contains(&"Q611"));
}

#[test]
fn a_child_reaching_under_a_guard_it_does_not_hold_is_refused_by_the_mutex_checker() {
    let mut trace = flagship();
    let write = child_write(&trace);
    if let ComposedEvent::Access { guard, .. } = &mut trace[write] {
        *guard = Some(100);
    }
    assert!(matches!(
        check_task_mutex_share(&trace),
        Err(TaskMutexShareRefusal::Mutex(_))
    ));
}

#[test]
fn an_unshared_protected_buffer_still_checks_without_any_child() {
    // A control for the composition rules: with no child at all, the trace is
    // the custodian's own, and both checkers admit it.
    let trace: Vec<_> = flagship()
        .into_iter()
        .filter(|e| e.actor() == ROOT)
        .filter(|e| !matches!(e, ComposedEvent::Spawn { .. } | ComposedEvent::Join { .. }))
        .collect();
    let certificate = check_task_mutex_share(&trace).expect("the custodian's own trace checks");
    assert!(certificate.shares.is_empty());
    assert!(certificate.mediated_reaches.is_empty());
}

// ---- the gates, whole ----

#[test]
fn the_share_gate_admits_exactly_the_verified_protocol_with_custody() {
    for live in [false, true] {
        for protects in [false, true] {
            for custody in [false, true] {
                assert_eq!(
                    share_gate(live, protects, custody) == ShareGate::Admit,
                    live && protects && custody
                );
            }
        }
    }
    assert_eq!(share_gate(false, true, true), ShareGate::Absent);
    assert_eq!(share_gate(true, false, true), ShareGate::Mismatched);
    assert_eq!(share_gate(true, true, false), ShareGate::NoCustody);
}

#[test]
fn the_reach_gate_never_admits_an_undeclared_non_custodian() {
    assert_eq!(reach_gate(false, false), ReachGate::Undeclared);
    assert_eq!(reach_gate(false, true), ReachGate::Mediated);
    assert_eq!(reach_gate(true, false), ReachGate::Custodian);
    assert_eq!(reach_gate(true, true), ReachGate::Custodian);
    assert!(release_gate(false));
    assert!(!release_gate(true));
}

// ---- the composition rules are load-bearing: each refuses a trace the
// ---- unedited mutex checker alone admits

#[test]
fn rule_two_refuses_an_undeclared_reach_the_mutex_checker_alone_admits() {
    let mut trace = flagship();
    let spawn = position(&trace, |e| matches!(e, ComposedEvent::Spawn { .. }));
    if let ComposedEvent::Spawn { shares, .. } = &mut trace[spawn] {
        shares.clear();
    }
    // The mutex model does not read declarations: a guarded reach by any task
    // is its whole rule. So the declaration is the composition's to enforce.
    assert!(check_mutex_invariant_program(&project_mutex_program(&trace)).is_ok());
    assert!(matches!(
        composition_refusal(&trace).1,
        CompositionRule::UndeclaredReach { .. }
    ));
}

#[test]
fn rule_three_refuses_a_release_the_mutex_checker_alone_admits() {
    // After the child's section, the creator re-acquires the generation (a
    // derived release/acquire edge), so destroying the generation and the
    // Buffer is *ordered* after every reach in this one interleaving, and the
    // mutex checker admits it. The child is still unjoined, so another
    // interleaving lets it reach a destroyed Buffer: the release gate refuses
    // independently of the recorded order.
    use ComposedEvent::*;
    let mut trace = flagship();
    let complete = position(&trace, |e| matches!(e, Complete { .. }));
    trace.retain(|e| !matches!(e, Unprotect { .. } | Drop { .. }));
    let early = vec![
        Lock {
            task: ROOT,
            mutex: M,
            guard: 102,
        },
        Unlock {
            task: ROOT,
            guard: 102,
        },
        Unprotect {
            task: ROOT,
            mutex: M,
        },
        Drop {
            task: ROOT,
            buffer: B,
        },
    ];
    trace.splice(complete..complete, early);
    assert!(check_mutex_invariant_program(&project_mutex_program(&trace)).is_ok());
    assert_eq!(
        composition_refusal(&trace),
        (
            Some(complete + 2),
            CompositionRule::UnprotectWhileShared { mutex: M }
        )
    );
}
