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

use std::collections::BTreeMap;

use crate::concurrency::{
    AccessFootprint, AccessKind, FULL_ACCESS, MutexId, SharedResourceId, TaskId,
};
use crate::mutex_condvar_wait::{
    CondvarWaitPoint, CondvarWaitProgram, check_condvar_wait_program, condvar_wait_admitted,
    recheck_condvar_wait_certificate,
};
use crate::mutex_invariant::{
    BorrowId, FactId, GuardId, IdentityKind, InvariantId, InvariantPhase, InvariantWitness,
    MutexInvariantDiagnostic, MutexInvariantEvent, MutexInvariantProgram, ShareGrant,
    UnsupportedSynchronization, check_mutex_invariant_program,
};

fn fp(resource: SharedResourceId, start: u32, end: u32) -> AccessFootprint {
    AccessFootprint {
        resource,
        start,
        end,
    }
}

fn single_resource_shares() -> Vec<ShareGrant> {
    vec![ShareGrant {
        task: 0,
        footprint: fp(1, 0, 16),
        share: FULL_ACCESS,
    }]
}

fn single_resource_custody() -> BTreeMap<SharedResourceId, TaskId> {
    BTreeMap::from([(1, 0)])
}

fn two_resource_shares() -> Vec<ShareGrant> {
    vec![
        ShareGrant {
            task: 0,
            footprint: fp(1, 0, 16),
            share: FULL_ACCESS,
        },
        ShareGrant {
            task: 0,
            footprint: fp(2, 0, 16),
            share: FULL_ACCESS,
        },
    ]
}

fn two_resource_custody() -> BTreeMap<SharedResourceId, TaskId> {
    BTreeMap::from([(1, 0), (2, 0)])
}

fn create_mutex(
    task: TaskId,
    mutex: MutexId,
    resource: SharedResourceId,
    inv: InvariantId,
) -> MutexInvariantEvent {
    MutexInvariantEvent::CreateMutex {
        task,
        mutex,
        protects: vec![fp(resource, 0, 16)],
        invariant: inv,
    }
}

fn lock(task: TaskId, mutex: MutexId, guard: GuardId) -> MutexInvariantEvent {
    MutexInvariantEvent::Lock { task, mutex, guard }
}

fn unlock(task: TaskId, guard: GuardId) -> MutexInvariantEvent {
    MutexInvariantEvent::Unlock { task, guard }
}

fn open(task: TaskId, guard: GuardId) -> MutexInvariantEvent {
    MutexInvariantEvent::OpenInvariant { task, guard }
}

fn close(task: TaskId, guard: GuardId, inv: InvariantId) -> MutexInvariantEvent {
    MutexInvariantEvent::CloseInvariant {
        task,
        guard,
        witness: InvariantWitness::Declared { invariant: inv },
    }
}

fn read_guarded(task: TaskId, resource: SharedResourceId, guard: GuardId) -> MutexInvariantEvent {
    MutexInvariantEvent::Access {
        task,
        footprint: fp(resource, 0, 8),
        kind: AccessKind::Read,
        guard: Some(guard),
    }
}

fn write_guarded(task: TaskId, resource: SharedResourceId, guard: GuardId) -> MutexInvariantEvent {
    MutexInvariantEvent::Access {
        task,
        footprint: fp(resource, 0, 8),
        kind: AccessKind::Write,
        guard: Some(guard),
    }
}

fn borrow(
    task: TaskId,
    guard: GuardId,
    resource: SharedResourceId,
    id: BorrowId,
) -> MutexInvariantEvent {
    MutexInvariantEvent::BorrowUnderGuard {
        task,
        guard,
        footprint: fp(resource, 0, 8),
        borrow: id,
    }
}

fn end_borrow(task: TaskId, id: BorrowId) -> MutexInvariantEvent {
    MutexInvariantEvent::EndBorrow { task, borrow: id }
}

fn assert_fact(
    task: TaskId,
    guard: GuardId,
    resource: SharedResourceId,
    fact: FactId,
) -> MutexInvariantEvent {
    MutexInvariantEvent::AssertFact {
        task,
        guard,
        footprint: fp(resource, 0, 8),
        fact,
    }
}

fn use_fact(task: TaskId, fact: FactId) -> MutexInvariantEvent {
    MutexInvariantEvent::UseFact { task, fact }
}

fn base_wait_program(
    extra_prefix: Vec<MutexInvariantEvent>,
    wait: CondvarWaitPoint,
    post: Vec<MutexInvariantEvent>,
) -> CondvarWaitProgram {
    let mut prefix = vec![create_mutex(0, 1, 1, 100), lock(0, 1, 10)];
    prefix.extend(extra_prefix);
    CondvarWaitProgram {
        initial_shares: single_resource_shares(),
        initial_custody: single_resource_custody(),
        lock_ranks: BTreeMap::new(),
        prefix,
        wait,
        post,
    }
}

#[test]
fn valid_condvar_wait_certifies_and_rechecks() {
    let program = base_wait_program(
        vec![
            open(0, 10),
            write_guarded(0, 1, 10),
            close(0, 10, 100),
            assert_fact(0, 10, 1, 50),
            use_fact(0, 50),
        ],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            read_guarded(0, 1, 11),
            open(0, 11),
            write_guarded(0, 1, 11),
            close(0, 11, 100),
            assert_fact(0, 11, 1, 51),
            use_fact(0, 51),
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );

    let cert = check_condvar_wait_program(&program).expect("valid condvar wait must certify");
    assert_eq!(cert.wait.old_guard, 10);
    assert_eq!(cert.wait.new_guard, 11);
    // Wait records both Closed->Absent for old_guard and Absent->Closed for new_guard.
    assert!(
        cert.certificate
            .admitted_invariant_transitions
            .iter()
            .any(|t| {
                t.guard == 10 && t.from == InvariantPhase::Closed && t.to == InvariantPhase::Absent
            })
    );
    assert!(
        cert.certificate
            .admitted_invariant_transitions
            .iter()
            .any(|t| {
                t.guard == 11 && t.from == InvariantPhase::Absent && t.to == InvariantPhase::Closed
            })
    );
    recheck_condvar_wait_certificate(&program, &cert).expect("certificate must recheck cleanly");
}

#[test]
fn wait_with_active_borrow_is_refused_at_q615() {
    let program = base_wait_program(
        vec![borrow(0, 10, 1, 7)],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );

    let refusal = check_condvar_wait_program(&program).expect_err("open borrow must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::GuardBorrowEscape {
                guard: 10,
                borrow: 7,
                ..
            }
        ) && d.code() == "Q615"
    }));
}

#[test]
fn wait_after_ending_borrow_certifies() {
    let program = base_wait_program(
        vec![borrow(0, 10, 1, 7), end_borrow(0, 7)],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            read_guarded(0, 1, 11),
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );

    let cert = check_condvar_wait_program(&program).expect("ended borrow should allow wait");
    recheck_condvar_wait_certificate(&program, &cert).expect("recheck must succeed");
}

#[test]
fn wait_with_open_invariant_is_refused_at_q613() {
    let program = base_wait_program(
        vec![open(0, 10)],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );

    let refusal =
        check_condvar_wait_program(&program).expect_err("open invariant must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::InvariantOpenAtUnlock { guard: 10, .. }
        ) && d.code() == "Q613"
    }));
}

#[test]
fn wait_with_wrong_mutex_is_refused_at_q612() {
    let program = CondvarWaitProgram {
        initial_shares: two_resource_shares(),
        initial_custody: two_resource_custody(),
        lock_ranks: BTreeMap::new(),
        prefix: vec![
            create_mutex(0, 1, 1, 100),
            create_mutex(0, 2, 2, 200),
            lock(0, 1, 10),
        ],
        wait: CondvarWaitPoint {
            task: 0,
            mutex: 2, // wrong mutex: guard 10 belongs to mutex 1
            old_guard: 10,
            new_guard: 11,
        },
        post: vec![unlock(0, 11)],
    };

    let refusal = check_condvar_wait_program(&program).expect_err("wrong mutex must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::WrongGuardAffinity {
                guard: 10,
                task: 0,
                ..
            }
        ) && d.code() == "Q612"
    }));
}

#[test]
fn wait_with_wrong_task_affinity_is_refused_at_q612() {
    let program = base_wait_program(
        vec![MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        }],
        CondvarWaitPoint {
            task: 1, // task 0 holds guard 10
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![unlock(0, 10)],
    );

    let refusal =
        check_condvar_wait_program(&program).expect_err("wrong task affinity must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::WrongGuardAffinity {
                guard: 10,
                task: 1,
                ..
            }
        ) && d.code() == "Q612"
    }));
}

#[test]
fn wait_with_dead_old_guard_is_refused_at_q612() {
    let program = base_wait_program(
        vec![unlock(0, 10)],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );

    let refusal = check_condvar_wait_program(&program).expect_err("dead guard must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(d, MutexInvariantDiagnostic::DeadGuard { guard: 10, .. }) && d.code() == "Q612"
    }));
}

#[test]
fn wait_with_inactive_task_is_refused() {
    let program = base_wait_program(
        vec![],
        CondvarWaitPoint {
            task: 99,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![unlock(0, 10)],
    );

    let refusal = check_condvar_wait_program(&program).expect_err("unknown task must refuse wait");
    assert!(
        refusal
            .diagnostics
            .iter()
            .any(|d| { matches!(d, MutexInvariantDiagnostic::UnknownTask { task: 99, .. }) })
    );
}

#[test]
fn wait_with_dead_mutex_generation_is_refused_at_q623() {
    let program = CondvarWaitProgram {
        initial_shares: single_resource_shares(),
        initial_custody: single_resource_custody(),
        lock_ranks: BTreeMap::new(),
        prefix: vec![
            create_mutex(0, 1, 1, 100),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
        wait: CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        post: vec![],
    };

    let refusal =
        check_condvar_wait_program(&program).expect_err("dead mutex generation must refuse wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::DeadMutexGeneration { mutex: 1, .. }
        ) && d.code() == "Q623"
    }));
}

#[test]
fn wait_with_unknown_mutex_is_refused() {
    let program = base_wait_program(
        vec![],
        CondvarWaitPoint {
            task: 0,
            mutex: 42,
            old_guard: 10,
            new_guard: 11,
        },
        vec![unlock(0, 10)],
    );

    let refusal = check_condvar_wait_program(&program).expect_err("unknown mutex must refuse wait");
    assert!(
        refusal
            .diagnostics
            .iter()
            .any(|d| { matches!(d, MutexInvariantDiagnostic::UnknownMutex { mutex: 42, .. }) })
    );
}

#[test]
fn wait_reusing_old_guard_identity_is_refused() {
    let program = base_wait_program(
        vec![],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 10, // not fresh
        },
        vec![unlock(0, 10)],
    );

    let refusal =
        check_condvar_wait_program(&program).expect_err("reusing old_guard as new_guard must fail");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::IdentityNotFresh {
                kind: IdentityKind::Guard,
                id: 10,
                ..
            }
        )
    }));
}

#[test]
fn wait_with_previously_minted_new_guard_is_refused() {
    let program = CondvarWaitProgram {
        initial_shares: single_resource_shares(),
        initial_custody: single_resource_custody(),
        lock_ranks: BTreeMap::new(),
        prefix: vec![
            create_mutex(0, 1, 1, 100),
            lock(0, 1, 9),
            unlock(0, 9),
            lock(0, 1, 10),
        ],
        wait: CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 9, // already minted earlier
        },
        post: vec![unlock(0, 9)],
    };

    let refusal =
        check_condvar_wait_program(&program).expect_err("previously minted new_guard must fail");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::IdentityNotFresh {
                kind: IdentityKind::Guard,
                id: 9,
                ..
            }
        )
    }));
}

#[test]
fn stale_old_guard_reuse_after_wait_is_refused_for_every_operation() {
    let stale_ops = vec![
        read_guarded(0, 1, 10),
        open(0, 10),
        borrow(0, 10, 1, 1),
        assert_fact(0, 10, 1, 50),
        unlock(0, 10),
    ];

    for op in stale_ops {
        let program = base_wait_program(
            vec![],
            CondvarWaitPoint {
                task: 0,
                mutex: 1,
                old_guard: 10,
                new_guard: 11,
            },
            vec![
                op.clone(),
                unlock(0, 11),
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            ],
        );
        let refusal = check_condvar_wait_program(&program)
            .expect_err(&format!("stale old_guard op {op:?} must be refused"));
        let expected_diag = refusal.diagnostics.iter().any(|d| match &op {
            MutexInvariantEvent::AssertFact { .. } => {
                matches!(
                    d,
                    MutexInvariantDiagnostic::StaleProtectedFact { fact: 50, .. }
                ) && d.code() == "Q616"
            }
            _ => {
                matches!(d, MutexInvariantDiagnostic::DeadGuard { guard: 10, .. })
                    && d.code() == "Q612"
            }
        });
        assert!(
            expected_diag,
            "expected stale-guard refusal for {op:?}, got {:?}",
            refusal.diagnostics
        );
    }
}

#[test]
fn pre_wait_facts_are_retired_across_wait_at_q616() {
    let program = base_wait_program(
        vec![assert_fact(0, 10, 1, 50)],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![use_fact(0, 50), unlock(0, 11)],
    );

    let refusal =
        check_condvar_wait_program(&program).expect_err("pre-wait fact must be retired after wait");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::StaleProtectedFact { fact: 50, .. }
        ) && d.code() == "Q616"
    }));
}

#[test]
fn chained_condvar_waits_mint_distinct_guards_and_retire_each_predecessor() {
    let program = MutexInvariantProgram {
        initial_shares: single_resource_shares(),
        initial_custody: single_resource_custody(),
        lock_ranks: BTreeMap::new(),
        events: vec![
            create_mutex(0, 1, 1, 100),
            lock(0, 1, 10),
            MutexInvariantEvent::CondvarWait {
                task: 0,
                mutex: 1,
                old_guard: 10,
                new_guard: 11,
            },
            read_guarded(0, 1, 11),
            MutexInvariantEvent::CondvarWait {
                task: 0,
                mutex: 1,
                old_guard: 11,
                new_guard: 12,
            },
            read_guarded(0, 1, 12),
            unlock(0, 12),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    };

    check_mutex_invariant_program(&program).expect("chained waits must certify");
}

#[test]
fn lock_rank_order_is_enforced_on_condvar_wait_reacquire() {
    // Holding mutex 1 (rank 1) and mutex 2 (rank 2): waiting on mutex 1
    // releases mutex 1 and tries to re-acquire rank 1 while still holding
    // rank 2 -> Q624 LockRankViolation.
    let bad = CondvarWaitProgram {
        initial_shares: two_resource_shares(),
        initial_custody: two_resource_custody(),
        lock_ranks: BTreeMap::from([(1, 1), (2, 2)]),
        prefix: vec![
            create_mutex(0, 1, 1, 100),
            create_mutex(0, 2, 2, 200),
            lock(0, 1, 10),
            lock(0, 2, 20),
        ],
        wait: CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        post: vec![unlock(0, 20), unlock(0, 11)],
    };
    let refusal = check_condvar_wait_program(&bad).expect_err("rank inversion on wait must fail");
    assert!(refusal.diagnostics.iter().any(|d| {
        matches!(d, MutexInvariantDiagnostic::LockRankViolation { .. }) && d.code() == "Q624"
    }));

    // Waiting on mutex 2 (rank 2) while holding mutex 1 (rank 1) respects
    // strictly increasing rank order (1 < 2) -> certifies.
    let good = CondvarWaitProgram {
        initial_shares: two_resource_shares(),
        initial_custody: two_resource_custody(),
        lock_ranks: BTreeMap::from([(1, 1), (2, 2)]),
        prefix: vec![
            create_mutex(0, 1, 1, 100),
            create_mutex(0, 2, 2, 200),
            lock(0, 1, 10),
            lock(0, 2, 20),
        ],
        wait: CondvarWaitPoint {
            task: 0,
            mutex: 2,
            old_guard: 20,
            new_guard: 21,
        },
        post: vec![
            unlock(0, 21),
            unlock(0, 10),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 2 },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    };
    let cert = check_condvar_wait_program(&good).expect("rank-respecting wait must certify");
    recheck_condvar_wait_certificate(&good, &cert).expect("recheck must succeed");
}

#[test]
fn unlowered_condition_variable_keeps_q622_refusal() {
    let program = MutexInvariantProgram {
        initial_shares: single_resource_shares(),
        initial_custody: single_resource_custody(),
        lock_ranks: BTreeMap::new(),
        events: vec![
            create_mutex(0, 1, 1, 100),
            lock(0, 1, 10),
            MutexInvariantEvent::UnsupportedConstruct {
                task: 0,
                construct: UnsupportedSynchronization::ConditionVariable,
            },
            unlock(0, 10),
        ],
    };

    let diagnostics =
        check_mutex_invariant_program(&program).expect_err("unlowered ConditionVariable must fail");
    assert!(diagnostics.iter().any(|d| {
        matches!(
            d,
            MutexInvariantDiagnostic::UnsupportedSynchronizationConstruct {
                construct: UnsupportedSynchronization::ConditionVariable,
                ..
            }
        ) && d.code() == "Q622"
    }));
}

#[test]
fn recheck_rejects_tampered_wait_point() {
    let program = base_wait_program(
        vec![],
        CondvarWaitPoint {
            task: 0,
            mutex: 1,
            old_guard: 10,
            new_guard: 11,
        },
        vec![
            unlock(0, 11),
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        ],
    );
    let mut cert = check_condvar_wait_program(&program).expect("valid wait must certify");
    cert.wait.new_guard = 99;
    let err = recheck_condvar_wait_certificate(&program, &cert)
        .expect_err("tampered wait point must fail recheck");
    assert!(err.wait_mismatch);
}

#[test]
fn condvar_wait_admitted_table_checks_all_preconditions() {
    assert!(condvar_wait_admitted(
        true, true, false, true, true, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        false, true, false, true, true, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, false, false, true, true, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, true, true, true, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, false, true, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, true, false, true, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, true, true, false, true, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, true, true, true, false, true, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, true, true, true, true, false, true
    ));
    assert!(!condvar_wait_admitted(
        true, true, false, true, true, true, true, true, false
    ));
}
