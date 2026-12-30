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

use super::*;
use LivenessFact as F;

fn lent_and_joined() -> Vec<F> {
    vec![
        F::Create {
            task: 0,
            generation: 1,
        },
        F::Spawn { child: 1 },
        F::Lend {
            borrower: 1,
            generation: 1,
        },
        F::Access {
            task: 1,
            generation: 1,
        },
        F::Join { child: 1 },
        F::Return {
            borrower: 1,
            generation: 1,
        },
        F::Destroy {
            task: 0,
            generation: 1,
        },
    ]
}

#[test]
fn the_lowering_splits_one_authority_and_keeps_every_use() {
    let program = lower_facts(&lent_and_joined()).unwrap();
    assert_eq!(program.initial_custody, BTreeMap::from([(1, 0)]));
    assert_eq!(
        program
            .permissions
            .iter()
            .map(|permission| (permission.task, permission.share))
            .collect::<Vec<_>>(),
        [(0, FULL_ACCESS / 2), (1, FULL_ACCESS / 2)]
    );
    // Everything but the creation is an event: the lend and the return are the
    // root's own reads.
    assert_eq!(program.events.len(), lent_and_joined().len() - 1);
    let certificate = check_facts(&lent_and_joined()).unwrap();
    assert_eq!(certificate.destroyed_resources, [1]);
    assert_eq!(certificate.completed_tasks, [1]);
}

#[test]
fn an_identity_the_checker_cannot_name_is_refused_not_truncated() {
    // Truncated to 32 bits this generation would be generation 1.
    let wide = (1u64 << 32) + 1;
    assert_eq!(
        check_facts(&[
            F::Create {
                task: 0,
                generation: wide
            },
            F::Destroy {
                task: 0,
                generation: wide
            }
        ]),
        Err(LivenessRefusal::IdentityOutOfRange)
    );
    // More holders than read shares: no share is left to be positive.
    let mut crowded = vec![F::Create {
        task: 0,
        generation: 1,
    }];
    for child in 1..=u64::from(FULL_ACCESS) {
        crowded.push(F::Spawn { child });
        crowded.push(F::Lend {
            borrower: child,
            generation: 1,
        });
    }
    assert_eq!(
        lower_facts(&crowded),
        Err(LivenessRefusal::IdentityOutOfRange)
    );
}

#[test]
fn a_trace_event_outside_the_alphabet_refuses_the_trace_at_its_position() {
    let allocated = ObservedEvent::Allocated {
        task: 0,
        buffer: 1,
        payload: 7,
    };
    for outside in [
        ObservedEvent::JoinFailed { child: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::Buffer(1),
        },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::ErrorWithBuffer {
                tag: "E".into(),
                buffer: 1,
            },
        },
    ] {
        assert_eq!(
            facts_of_trace(&[allocated.clone(), outside.clone()]),
            Err(ShapeBoundary::ObservedEvent(1)),
            "{outside:?}"
        );
    }
    assert_eq!(
        facts_of_trace(&[
            allocated,
            ObservedEvent::Written {
                task: 0,
                buffer: 1,
                value: 2
            },
            ObservedEvent::AllocationFailed { task: 0 },
            ObservedEvent::CreationFailed { worker: 0 },
            ObservedEvent::Completed {
                task: 0,
                outcome: ObservedOutcome::I32(1)
            },
        ]),
        Ok(vec![
            F::Create {
                task: 0,
                generation: 1
            },
            F::Write {
                task: 0,
                generation: 1
            }
        ])
    );
}

/// Two writes around one lend. The checker sees three resources: the root's
/// alone with the whole authority, one shared by equal parts, and the root's
/// alone again.
#[test]
fn a_write_is_authorized_by_a_phase_the_root_holds_alone() {
    let mut facts = lent_and_joined();
    facts.insert(
        1,
        F::Write {
            task: 0,
            generation: 1,
        },
    );
    facts.insert(
        7,
        F::Write {
            task: 0,
            generation: 1,
        },
    );
    let program = lower_facts(&facts).unwrap();
    assert_eq!(
        program
            .permissions
            .iter()
            .map(|permission| (
                permission.footprint.resource,
                permission.task,
                permission.share
            ))
            .collect::<Vec<_>>(),
        [
            (1, 0, FULL_ACCESS),
            (2, 0, FULL_ACCESS / 2),
            (2, 1, FULL_ACCESS / 2),
            (3, 0, FULL_ACCESS),
        ]
    );
    let writes = program
        .events
        .iter()
        .filter_map(|event| match event {
            ConcurrentEvent::Access {
                task,
                footprint,
                kind: AccessKind::Write,
                ..
            } => Some((footprint.resource, *task)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(writes, [(1, 0), (3, 0)]);
    assert_eq!(
        authority_phases(&facts).unwrap(),
        BTreeMap::from([(1, 1), (2, 1), (3, 1)])
    );
    assert_eq!(
        check_facts(&facts).unwrap().destroyed_resources,
        [1, 2, 3],
        "phases, all of generation 1"
    );
    // The last phase is the generation: left alive, the generation is named.
    facts.pop();
    assert_eq!(
        check_facts(&facts),
        Err(LivenessRefusal::UndestroyedGeneration(1))
    );
}

/// A phase never takes the number of another generation, created before or
/// after it, and running out of numbers is a refusal.
#[test]
fn a_phase_has_an_identity_of_its_own() {
    let mut facts = lent_and_joined();
    facts.insert(
        6,
        F::Write {
            task: 0,
            generation: 1,
        },
    );
    facts.extend([
        F::Create {
            task: 0,
            generation: 2,
        },
        F::Destroy {
            task: 0,
            generation: 2,
        },
    ]);
    assert_eq!(
        authority_phases(&facts).unwrap(),
        BTreeMap::from([(1, 1), (2, 2), (3, 1)])
    );
    assert!(check_facts(&facts).is_ok());

    let last = u64::from(u32::MAX);
    facts.extend([
        F::Create {
            task: 0,
            generation: last,
        },
        F::Destroy {
            task: 0,
            generation: last,
        },
    ]);
    assert_eq!(
        check_facts(&facts),
        Err(LivenessRefusal::IdentityOutOfRange)
    );
}

/// The ordering the phases would hide. The task was created before the write,
/// so its read of the written payload is a race the checker cannot see: the
/// two are accesses to different phases.
#[test]
fn a_borrower_created_before_the_write_is_refused() {
    let mut facts = lent_and_joined();
    facts.insert(
        2,
        F::Write {
            task: 0,
            generation: 1,
        },
    );
    let refusal = LivenessRefusal::LendOutsideWindow {
        borrower: 1,
        generation: 1,
    };
    assert_eq!(check_facts(&facts), Err(refusal.clone()));
    // Creation sets the payload too.
    let mut late = lent_and_joined();
    late.swap(0, 1);
    assert_eq!(check_facts(&late), Err(refusal));
}

fn moved_and_returned() -> Vec<F> {
    vec![
        F::Create {
            task: 0,
            generation: 1,
        },
        F::Spawn { child: 1 },
        F::Move {
            child: 1,
            generation: 1,
        },
        F::Write {
            task: 1,
            generation: 1,
        },
        F::MoveBack {
            child: 1,
            generation: 1,
        },
        F::Join { child: 1 },
        F::Destroy {
            task: 0,
            generation: 1,
        },
    ]
}

/// Each custodian has a phase it holds alone, handed over by the checker's own
/// transfer, and both transfers carry a derived edge.
#[test]
fn a_moved_generation_has_a_phase_per_custodian() {
    let program = lower_facts(&moved_and_returned()).unwrap();
    assert_eq!(program.initial_custody, BTreeMap::from([(1, 0), (2, 0)]));
    assert_eq!(
        program
            .permissions
            .iter()
            .map(|held| (held.footprint.resource, held.task, held.share))
            .collect::<Vec<_>>(),
        [(1, 0, FULL_ACCESS), (2, 1, FULL_ACCESS)]
    );
    let transfers = program
        .events
        .iter()
        .filter(|event| matches!(event, ConcurrentEvent::TransferCustody { .. }))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        transfers,
        [
            ConcurrentEvent::TransferCustody {
                from: 0,
                to: 1,
                resource: 2,
                synchronized: true
            },
            ConcurrentEvent::TransferCustody {
                from: 1,
                to: 0,
                resource: 2,
                synchronized: true
            },
        ]
    );
    let certificate = check_facts(&moved_and_returned()).unwrap();
    assert_eq!(certificate.destroyed_resources, [1, 2]);
}

/// The edge is not a constant: a move apart from its worker's creation, or a
/// return apart from the join, is an unsynchronized transfer.
#[test]
fn a_transfer_without_its_edge_is_refused() {
    let read = F::Access {
        task: 0,
        generation: 2,
    };
    for (at, resource, event) in [(2, 3, 3), (5, 3, 4)] {
        let mut facts = moved_and_returned();
        facts.insert(at, read);
        facts.insert(
            0,
            F::Create {
                task: 0,
                generation: 2,
            },
        );
        facts.push(F::Destroy {
            task: 0,
            generation: 2,
        });
        let Err(LivenessRefusal::Concurrency(found)) = check_facts(&facts) else {
            panic!("{at}");
        };
        assert_eq!(
            found[0],
            ConcurrencyDiagnostic::UnsynchronizedTransfer { event, resource },
            "{found:?}"
        );
    }
}

/// The log has no line for a move. A release or a returned Buffer shows one; a
/// loan of the same generation to the same child denies it.
#[test]
fn an_observed_move_is_derived_from_what_only_an_owner_does() {
    let spawned = ObservedEvent::Spawned {
        child: 1,
        worker: 0,
    };
    let moved = F::Move {
        child: 1,
        generation: 1,
    };
    let dropped = ObservedEvent::Dropped { task: 1, buffer: 1 };
    let returned = ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Buffer(1),
    };
    let written = ObservedEvent::Written {
        task: 1,
        buffer: 1,
        value: 2,
    };
    let loaned = ObservedEvent::Loaned {
        borrower: 1,
        buffer: 1,
    };
    for (events, expected) in [
        (vec![spawned.clone(), dropped.clone()], true),
        (vec![spawned.clone(), returned.clone()], true),
        (vec![spawned.clone(), dropped.clone(), returned], true),
        (vec![spawned.clone(), written], false),
        (vec![spawned.clone(), loaned, dropped.clone()], false),
        // What the child created itself was not moved into it.
        (
            vec![
                spawned.clone(),
                ObservedEvent::Allocated {
                    task: 1,
                    buffer: 1,
                    payload: 7,
                },
                dropped,
            ],
            false,
        ),
        (vec![spawned], false),
    ] {
        let facts = facts_of_trace(&events).unwrap();
        assert_eq!(facts[0], F::Spawn { child: 1 });
        assert_eq!(facts.get(1) == Some(&moved), expected, "{events:?}");
        assert_eq!(
            facts.iter().filter(|fact| **fact == moved).count(),
            usize::from(expected)
        );
    }
}

/// The identity a run gives the first Buffer of task 1.
const FIRST_OF_1: u64 = (1 << 32) + 1;

fn created_by_a_worker() -> Vec<F> {
    let generation = FIRST_OF_1;
    vec![
        F::Create {
            task: 0,
            generation: 1,
        },
        F::Spawn { child: 1 },
        F::Create {
            task: 1,
            generation,
        },
        F::MoveBack {
            child: 1,
            generation,
        },
        F::Join { child: 1 },
        F::Destroy {
            task: 0,
            generation,
        },
        F::Destroy {
            task: 0,
            generation: 1,
        },
    ]
}

/// A worker's generation starts in the worker's custody, in a phase only the
/// worker holds. Its identity is too wide for the checker, so the phase has a
/// number no other generation has, and the creation is the worker's write.
#[test]
fn a_workers_own_generation_starts_in_a_phase_of_the_worker() {
    let facts = created_by_a_worker();
    let program = lower_facts(&facts).unwrap();
    assert_eq!(program.initial_custody, BTreeMap::from([(1, 0), (2, 1)]));
    assert_eq!(
        program
            .permissions
            .iter()
            .map(|held| (held.footprint.resource, held.task, held.share))
            .collect::<Vec<_>>(),
        [(1, 0, FULL_ACCESS), (2, 1, FULL_ACCESS)]
    );
    assert!(matches!(
        program.events[1],
        ConcurrentEvent::Access {
            task: 1,
            footprint: AccessFootprint { resource: 2, .. },
            kind: AccessKind::Write,
            ..
        }
    ));
    assert_eq!(
        authority_phases(&facts).unwrap(),
        BTreeMap::from([(1, 1), (2, FIRST_OF_1)])
    );
    assert_eq!(check_facts(&facts).unwrap().destroyed_resources, [1, 2]);
    // Left alive, it is named by its own identity.
    let mut kept = facts;
    kept.remove(5);
    assert_eq!(
        check_facts(&kept),
        Err(LivenessRefusal::UndestroyedGeneration(FIRST_OF_1))
    );
}

/// The root knows the worker's identity and uses it anyway: before the return
/// it has no share, and after a join without a return it has none either.
#[test]
fn the_root_has_no_authority_over_a_workers_generation_before_its_return() {
    let read = F::Access {
        task: 0,
        generation: FIRST_OF_1,
    };
    for (at, returned, event) in [(3, true, 2), (5, false, 3)] {
        let mut facts = created_by_a_worker();
        facts.insert(at, read);
        if !returned {
            facts.remove(3);
        }
        let Err(LivenessRefusal::Concurrency(found)) = check_facts(&facts) else {
            panic!("{at}");
        };
        assert!(
            found.contains(&ConcurrencyDiagnostic::UnauthorizedAccess { event, task: 0 }),
            "{found:?}"
        );
    }
    let mut early = created_by_a_worker();
    early.insert(2, read);
    assert_eq!(
        check_facts(&early),
        Err(LivenessRefusal::UncreatedGeneration(FIRST_OF_1))
    );
}

#[test]
fn a_task_counts_its_own_buffers() {
    assert_eq!(buffer_identity(1, 1), Some(FIRST_OF_1));
    assert_eq!(buffer_identity(2, 1), Some((2 << 32) + 1));
    assert_eq!(buffer_identity(1 << 32, 1), None);
}

#[test]
fn rendered_trace_admits_typed_scalar_payloads_and_checks_out() {
    let trace = "\
QCORE_BUFFER_ALLOC 0 1 U64 18446744073709551615
QCORE_BUFFER_WRITE 0 1 U64 42
QCORE_TASK_SPAWN 1 1
QCORE_BUFFER_LOAN 1 1
QCORE_BUFFER_READ 1 1 U64 42
QCORE_TASK_RESULT 1 U64 42
QCORE_TASK_JOIN 1
QCORE_BUFFER_RETURN 1 1
QCORE_BUFFER_DROP 0 1
QCORE_BUFFER_ALLOC 0 2 BOOL true
QCORE_TASK_SPAWN 2 2
QCORE_BUFFER_WRITE 2 2 BOOL false
QCORE_BUFFER_READ 2 2 BOOL false
QCORE_TASK_RESULT 2 BUFFER 2
QCORE_TASK_JOIN 2
QCORE_BUFFER_DROP 0 2
QCORE_TASK_SPAWN 3 3
QCORE_BUFFER_ALLOC 3 12884901889 F64 nan
QCORE_BUFFER_READ 3 12884901889 F64 nan
QCORE_BUFFER_DROP 3 12884901889
QCORE_TASK_RESULT 3 UNIT
QCORE_TASK_JOIN 3
QCORE_TASK_RESULT 0 I32 0
";
    let facts = facts_of_rendered_trace(trace).unwrap();
    let certificate = check_facts(&facts).unwrap();
    assert_eq!(certificate.completed_tasks, [1, 2, 3]);
    assert!(facts.contains(&F::Create {
        task: 0,
        generation: 1
    }));
    assert!(facts.contains(&F::Move {
        child: 2,
        generation: 2
    }));
    assert!(facts.contains(&F::MoveBack {
        child: 2,
        generation: 2
    }));
    assert!(facts.contains(&F::Create {
        task: 3,
        generation: (3 << 32) + 1
    }));
}

#[test]
fn rendered_trace_fails_closed_on_unsupported_or_malformed_lines() {
    let prefix = "QCORE_BUFFER_ALLOC 0 1 U8 7\n";
    for bad in [
        "QCORE_BUFFER_LEASE 1 1 0 1",
        "QCORE_BUFFER_BYTE_WRITE 1 1 0 9",
        "QCORE_TASK_JOIN_FAILED 1",
        "QCORE_TASK_RESULT 0 BUFFER 1",
        "QCORE_TASK_RESULT 0 ERROR_BUFFER E 1",
        "QCORE_TASK_RESULT 1 ERROR_BUFFER E",
        "QCORE_TASK_RESULT 1 ERROR_BUFFER E not_a_gen",
        "QCORE_TASK_RESULT 1 RECORD 2",
        "QCORE_BUFFER_ALLOC 0 2 U64 not_a_number",
        "QCORE_BUFFER_READ 0 1 BOOL maybe",
        "QCORE_BUFFER_WRITE 0 1 UNKNOWN 1",
    ] {
        assert_eq!(
            facts_of_rendered_trace(&format!("{prefix}{bad}\n")),
            Err(ShapeBoundary::ObservedEvent(1)),
            "{bad}"
        );
    }
}

#[test]
fn error_with_buffer_trace_derives_move_and_move_back() {
    let events = vec![
        ObservedEvent::Allocated {
            task: 0,
            buffer: 1,
            payload: 42,
        },
        ObservedEvent::Spawned {
            child: 1,
            worker: 1,
        },
        ObservedEvent::Allocated {
            task: 1,
            buffer: (1 << 32) + 1,
            payload: 7,
        },
        ObservedEvent::AllocationFailed { task: 1 },
        ObservedEvent::Dropped {
            task: 1,
            buffer: (1 << 32) + 1,
        },
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::ErrorWithBuffer {
                tag: "Recovery::Failed".into(),
                buffer: 1,
            },
        },
        ObservedEvent::Joined { child: 1 },
        ObservedEvent::Read {
            task: 0,
            buffer: 1,
            value: 42,
        },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(42),
        },
    ];
    let facts = facts_of_trace(&events).unwrap();
    let certificate = check_facts(&facts).unwrap();
    assert_eq!(certificate.completed_tasks, [1]);
    assert!(facts.contains(&F::Move {
        child: 1,
        generation: 1,
    }));
    assert!(facts.contains(&F::MoveBack {
        child: 1,
        generation: 1,
    }));
    // Worker-allocated generation 1<<32 + 1 is NOT treated as moved into child 1.
    assert!(!facts.contains(&F::Move {
        child: 1,
        generation: (1 << 32) + 1,
    }));

    // Rendered trace parity for ERROR_BUFFER (both moved-in and worker-created).
    let rendered = "\
QCORE_BUFFER_ALLOC 0 1 42
QCORE_TASK_SPAWN 1 1
QCORE_BUFFER_ALLOC 1 4294967297 7
QCORE_BUFFER_ALLOC_FAILED 1
QCORE_BUFFER_DROP 1 4294967297
QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1
QCORE_TASK_JOIN 1
QCORE_BUFFER_READ 0 1 42
QCORE_BUFFER_DROP 0 1
QCORE_TASK_RESULT 0 I32 42
";
    assert_eq!(facts_of_rendered_trace(rendered).unwrap(), facts);

    // Worker-created Buffer returned via ERROR_BUFFER: not treated as moved in.
    let worker_created_rendered = "\
QCORE_TASK_SPAWN 1 1
QCORE_BUFFER_ALLOC 1 4294967297 99
QCORE_TASK_RESULT 1 ERROR_BUFFER WorkerErr::Made 4294967297
QCORE_TASK_JOIN 1
QCORE_BUFFER_READ 0 4294967297 99
QCORE_BUFFER_DROP 0 4294967297
QCORE_TASK_RESULT 0 I32 99
";
    let wc_facts = facts_of_rendered_trace(worker_created_rendered).unwrap();
    assert!(check_facts(&wc_facts).is_ok());
    assert!(!wc_facts.contains(&F::Move {
        child: 1,
        generation: (1 << 32) + 1,
    }));
    assert!(wc_facts.contains(&F::MoveBack {
        child: 1,
        generation: (1 << 32) + 1,
    }));
}
