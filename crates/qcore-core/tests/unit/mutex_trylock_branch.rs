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

use super::*;
use crate::concurrency::{AccessFootprint, AccessKind, FULL_ACCESS};
use crate::mutex_invariant::{
    InvariantWitness, SyncWitness, UnsupportedSynchronization, check_mutex_invariant_program,
};

fn fp(resource: SharedResourceId, start: u32, end: u32) -> AccessFootprint {
    AccessFootprint {
        resource,
        start,
        end,
    }
}

fn base_branch_program(
    kind: TryLockKind,
    acquired_branch: Vec<MutexInvariantEvent>,
    busy_branch: Vec<MutexInvariantEvent>,
) -> TryLockBranchProgram {
    TryLockBranchProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: fp(1, 0, 8),
            share: FULL_ACCESS,
        }],
        initial_custody: BTreeMap::from([(1, 0)]),
        lock_ranks: BTreeMap::new(),
        prefix: vec![MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![fp(1, 0, 8)],
            invariant: 1,
        }],
        branch: TryLockBranchPoint {
            task: 0,
            mutex: 1,
            guard: 10,
            kind,
        },
        acquired_branch,
        busy_branch,
    }
}

#[test]
fn trylock_and_timedlock_both_outcomes_certify_and_recheck() {
    for kind in [TryLockKind::TryLock, TryLockKind::TimedLock] {
        let program = base_branch_program(
            kind,
            vec![
                MutexInvariantEvent::OpenInvariant { task: 0, guard: 10 },
                MutexInvariantEvent::Access {
                    task: 0,
                    footprint: fp(1, 0, 8),
                    kind: AccessKind::Write,
                    guard: Some(10),
                },
                MutexInvariantEvent::CloseInvariant {
                    task: 0,
                    guard: 10,
                    witness: InvariantWitness::Declared { invariant: 1 },
                },
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
            vec![
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
        );

        let cert = check_trylock_branch_program(&program)
            .unwrap_or_else(|e| panic!("{kind:?} should certify: {e:?}"));
        assert_eq!(cert.kind, kind);
        assert_eq!(cert.acquired.admitted_invariant_transitions.len(), 4);
        assert!(
            cert.busy.admitted_invariant_transitions.is_empty(),
            "busy outcome must admit no invariant transitions"
        );
        assert!(
            cert.busy.derived_sync_edges.is_empty(),
            "busy outcome must derive no happens-before edges"
        );
        recheck_trylock_branch_certificate(&program, &cert).expect("certificate recheck");
    }
}

#[test]
fn busy_branch_unguarded_read_and_write_are_refused_fail_closed() {
    for access_kind in [AccessKind::Read, AccessKind::Write] {
        let program = base_branch_program(
            TryLockKind::TryLock,
            vec![
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
            vec![
                MutexInvariantEvent::Access {
                    task: 0,
                    footprint: fp(1, 0, 8),
                    kind: access_kind,
                    guard: None,
                },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
        );

        let refusal = check_trylock_branch_program(&program).unwrap_err();
        assert!(
            refusal.acquired_diagnostics.is_empty(),
            "acquired branch is clean"
        );
        assert!(
            refusal.busy_diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::UnguardedProtectedAccess { .. }
            ) && d.code() == "Q611"),
            "busy branch {access_kind:?} must refuse with Q611: {:?}",
            refusal.busy_diagnostics
        );
    }
}

#[test]
fn busy_branch_guarded_access_with_unminted_guard_is_refused() {
    for access_kind in [AccessKind::Read, AccessKind::Write] {
        let program = base_branch_program(
            TryLockKind::TimedLock,
            vec![
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
            vec![
                MutexInvariantEvent::Access {
                    task: 0,
                    footprint: fp(1, 0, 8),
                    kind: access_kind,
                    guard: Some(10),
                },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
        );

        let refusal = check_trylock_branch_program(&program).unwrap_err();
        assert!(refusal.acquired_diagnostics.is_empty());
        assert!(
            refusal.busy_diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::DeadGuard { guard: 10, .. }
            ) && d.code() == "Q612"),
            "busy branch guarded {access_kind:?} must refuse dead/unminted guard with Q612: {:?}",
            refusal.busy_diagnostics
        );
    }
}

#[test]
fn busy_branch_unlock_and_error_exit_are_refused_fail_closed() {
    let release_events = [
        MutexInvariantEvent::Unlock { task: 0, guard: 10 },
        MutexInvariantEvent::ErrorExit {
            task: 0,
            guard: 10,
            exit: 1,
        },
    ];
    for release in release_events {
        let program = base_branch_program(
            TryLockKind::TryLock,
            vec![
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
            vec![
                release.clone(),
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
        );

        let refusal = check_trylock_branch_program(&program).unwrap_err();
        assert!(refusal.acquired_diagnostics.is_empty());
        assert!(
            refusal.busy_diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::DeadGuard { guard: 10, .. }
            ) && d.code() == "Q612"),
            "busy branch {release:?} must refuse dead/unminted guard with Q612: {:?}",
            refusal.busy_diagnostics
        );
    }
}

#[test]
fn busy_outcome_creates_no_happens_before_edge_while_acquired_does() {
    // Task 0 locks and unlocks mutex 1 (publishing a release clock), then spawns
    // task 1. Task 1 attempts a TryLock on mutex 1:
    // - On the Acquired branch, Lock observes task 0's release, so TransferCustody
    //   via MutexHandoff succeeds.
    // - On the Busy branch, TryLockBusy does NOT observe task 0's release, so
    //   TransferCustody via MutexHandoff is refused as ForgedSynchronizationWitness (Q620).
    let program = TryLockBranchProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: fp(1, 0, 8),
            share: FULL_ACCESS,
        }],
        initial_custody: BTreeMap::from([(1, 0)]),
        lock_ranks: BTreeMap::new(),
        prefix: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![fp(1, 0, 8)],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 0,
                mutex: 1,
                guard: 10,
            },
            MutexInvariantEvent::Unlock { task: 0, guard: 10 },
        ],
        branch: TryLockBranchPoint {
            task: 1,
            mutex: 1,
            guard: 11,
            kind: TryLockKind::TryLock,
        },
        acquired_branch: vec![
            MutexInvariantEvent::TransferCustody {
                from: 0,
                to: 1,
                resource: 1,
                via: SyncWitness::MutexHandoff { mutex: 1 },
            },
            MutexInvariantEvent::Unlock { task: 1, guard: 11 },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::TransferCustody {
                from: 1,
                to: 0,
                resource: 1,
                via: SyncWitness::JoinEdge { child: 1 },
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
        busy_branch: vec![
            MutexInvariantEvent::TransferCustody {
                from: 0,
                to: 1,
                resource: 1,
                via: SyncWitness::MutexHandoff { mutex: 1 },
            },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
    };

    let refusal = check_trylock_branch_program(&program).unwrap_err();
    assert!(
        refusal.acquired_diagnostics.is_empty(),
        "acquired branch must establish the mutex handoff happens-before edge: {:?}",
        refusal.acquired_diagnostics
    );
    assert!(
        refusal.busy_diagnostics.iter().any(|d| matches!(
            d,
            MutexInvariantDiagnostic::ForgedSynchronizationWitness { .. }
        ) && d.code() == "Q620"),
        "busy branch must refuse MutexHandoff with Q620: {:?}",
        refusal.busy_diagnostics
    );
}

#[test]
fn reentrant_trylock_is_refused_on_both_outcomes() {
    for kind in [TryLockKind::TryLock, TryLockKind::TimedLock] {
        let program = TryLockBranchProgram {
            initial_shares: vec![ShareGrant {
                task: 0,
                footprint: fp(1, 0, 8),
                share: FULL_ACCESS,
            }],
            initial_custody: BTreeMap::from([(1, 0)]),
            lock_ranks: BTreeMap::new(),
            prefix: vec![
                MutexInvariantEvent::CreateMutex {
                    task: 0,
                    mutex: 1,
                    protects: vec![fp(1, 0, 8)],
                    invariant: 1,
                },
                MutexInvariantEvent::Lock {
                    task: 0,
                    mutex: 1,
                    guard: 10,
                },
            ],
            branch: TryLockBranchPoint {
                task: 0,
                mutex: 1,
                guard: 11,
                kind,
            },
            acquired_branch: vec![
                MutexInvariantEvent::Unlock { task: 0, guard: 11 },
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
            busy_branch: vec![
                MutexInvariantEvent::Unlock { task: 0, guard: 10 },
                MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
                MutexInvariantEvent::Destroy {
                    task: 0,
                    resource: 1,
                },
            ],
        };

        let refusal = check_trylock_branch_program(&program).unwrap_err();
        assert!(
            refusal.acquired_diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::DuplicateLockCapability { mutex: 1, .. }
            )),
            "re-entrant acquired {kind:?} must refuse DuplicateLockCapability: {:?}",
            refusal.acquired_diagnostics
        );
        assert!(
            refusal.busy_diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::DuplicateLockCapability { mutex: 1, .. }
            )),
            "re-entrant busy {kind:?} must refuse DuplicateLockCapability: {:?}",
            refusal.busy_diagnostics
        );
    }
}

#[test]
fn trylock_busy_is_admitted_when_another_task_holds_the_mutex() {
    // Task 0 holds mutex 1 while task 1 observes TryLockBusy, then task 0
    // releases and joins task 1. This is NOT re-entrant (different task) and
    // must certify cleanly.
    let program = MutexInvariantProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: fp(1, 0, 8),
            share: FULL_ACCESS,
        }],
        initial_custody: BTreeMap::from([(1, 0)]),
        lock_ranks: BTreeMap::new(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![fp(1, 0, 8)],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 0,
                mutex: 1,
                guard: 10,
            },
            MutexInvariantEvent::TryLockBusy {
                task: 1,
                mutex: 1,
                kind: TryLockKind::TryLock,
            },
            MutexInvariantEvent::Unlock { task: 0, guard: 10 },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
    };

    check_mutex_invariant_program(&program)
        .expect("busy outcome when another task holds mutex must certify");
}

#[test]
fn trylock_busy_refuses_inactive_task_dead_generation_and_unknown_mutex() {
    // 1. Inactive (joined) task
    let inactive = MutexInvariantProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: fp(1, 0, 8),
            share: FULL_ACCESS,
        }],
        initial_custody: BTreeMap::from([(1, 0)]),
        lock_ranks: BTreeMap::new(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![fp(1, 0, 8)],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::TryLockBusy {
                task: 1,
                mutex: 1,
                kind: TryLockKind::TryLock,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
    };
    let diags = check_mutex_invariant_program(&inactive).unwrap_err();
    assert!(
        diags
            .iter()
            .any(|d| matches!(d, MutexInvariantDiagnostic::TerminalTask { task: 1, .. })),
        "inactive task must be refused: {diags:?}"
    );

    // 2. Dead (destroyed) mutex generation
    let dead_gen = MutexInvariantProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: fp(1, 0, 8),
            share: FULL_ACCESS,
        }],
        initial_custody: BTreeMap::from([(1, 0)]),
        lock_ranks: BTreeMap::new(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![fp(1, 0, 8)],
                invariant: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::TryLockBusy {
                task: 0,
                mutex: 1,
                kind: TryLockKind::TimedLock,
            },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
    };
    let diags = check_mutex_invariant_program(&dead_gen).unwrap_err();
    assert!(
        diags.iter().any(|d| matches!(
            d,
            MutexInvariantDiagnostic::DeadMutexGeneration { mutex: 1, .. }
        ) && d.code() == "Q623"),
        "dead mutex generation must refuse with Q623: {diags:?}"
    );

    // 3. Unknown mutex
    let unknown = MutexInvariantProgram {
        initial_shares: Vec::new(),
        initial_custody: BTreeMap::new(),
        lock_ranks: BTreeMap::new(),
        events: vec![MutexInvariantEvent::TryLockBusy {
            task: 0,
            mutex: 99,
            kind: TryLockKind::TryLock,
        }],
    };
    let diags = check_mutex_invariant_program(&unknown).unwrap_err();
    assert!(
        diags
            .iter()
            .any(|d| matches!(d, MutexInvariantDiagnostic::UnknownMutex { mutex: 99, .. })),
        "unknown mutex must be refused: {diags:?}"
    );
}

#[test]
fn acquired_branch_failure_refuses_whole_branch_program() {
    // Clean busy branch, but acquired branch forgets to close invariant before unlock.
    let program = base_branch_program(
        TryLockKind::TryLock,
        vec![
            MutexInvariantEvent::OpenInvariant { task: 0, guard: 10 },
            MutexInvariantEvent::Unlock { task: 0, guard: 10 },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
        vec![
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
    );

    let refusal = check_trylock_branch_program(&program).unwrap_err();
    assert!(refusal.busy_diagnostics.is_empty());
    assert!(
        refusal.acquired_diagnostics.iter().any(|d| matches!(
            d,
            MutexInvariantDiagnostic::InvariantOpenAtUnlock { guard: 10, .. }
        ) && d.code() == "Q613"),
        "acquired branch open invariant must refuse with Q613: {:?}",
        refusal.acquired_diagnostics
    );
}

#[test]
fn unbranched_trylock_and_timedlock_keep_q622_refusal() {
    for construct in [
        UnsupportedSynchronization::TryLock,
        UnsupportedSynchronization::TimedLock,
    ] {
        let program = MutexInvariantProgram {
            initial_shares: Vec::new(),
            initial_custody: BTreeMap::new(),
            lock_ranks: BTreeMap::new(),
            events: vec![MutexInvariantEvent::UnsupportedConstruct { task: 0, construct }],
        };
        let diags = check_mutex_invariant_program(&program).unwrap_err();
        assert!(
            diags.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::UnsupportedSynchronizationConstruct { construct: c, .. }
                    if *c == construct
            ) && d.code() == "Q622"),
            "unbranched {construct:?} must stay refused at Q622: {diags:?}"
        );
    }
}
