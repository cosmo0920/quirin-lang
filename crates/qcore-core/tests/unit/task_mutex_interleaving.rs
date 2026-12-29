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

//! The enumeration, the coverage gate and the run replay of
//! `task_mutex_interleaving`. The native and ThreadSanitizer runs are
//! `compiler/tests/task_mutex_contention.rs`.

use super::*;
use crate::mutex_invariant::InvariantWitness;
use crate::task_mutex_c_emit::{CertifiedTrace, emit_task_mutex_c11, interpret_task_mutex};
use crate::task_mutex_discipline::DisciplineRule;
use crate::task_mutex_share::{BufferAccess, MutexShare};

const SHARE: MutexShare = MutexShare {
    buffer: 1,
    mutex: 1,
};

fn spawn(child: u32) -> ComposedEvent {
    ComposedEvent::Spawn {
        parent: 0,
        scope: 1,
        child,
        shares: vec![SHARE],
    }
}

/// A child's one section, writing under guard `child`.
fn body(child: u32) -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::Lock {
            task: child,
            mutex: 1,
            guard: child,
        },
        ComposedEvent::OpenInvariant {
            task: child,
            guard: child,
        },
        ComposedEvent::Access {
            task: child,
            buffer: 1,
            access: BufferAccess::Write,
            guard: Some(child),
        },
        ComposedEvent::CloseInvariant {
            task: child,
            guard: child,
            witness: InvariantWitness::Declared { invariant: 1 },
        },
        ComposedEvent::Unlock {
            task: child,
            guard: child,
        },
        ComposedEvent::Complete { child },
    ]
}

fn join(child: u32) -> ComposedEvent {
    ComposedEvent::Join { parent: 0, child }
}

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

fn exit() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::ExitScope { task: 0, scope: 1 },
        ComposedEvent::Unprotect { task: 0, mutex: 1 },
        ComposedEvent::Drop { task: 0, buffer: 1 },
    ]
}

fn creator_read() -> Vec<ComposedEvent> {
    vec![
        ComposedEvent::Lock {
            task: 0,
            mutex: 1,
            guard: 9,
        },
        ComposedEvent::Access {
            task: 0,
            buffer: 1,
            access: BufferAccess::Read,
            guard: Some(9),
        },
        ComposedEvent::Unlock { task: 0, guard: 9 },
    ]
}

fn certified(events: Vec<ComposedEvent>) -> CertifiedTrace {
    let certificate = check_task_mutex_share(&events).expect("the trace is admitted");
    CertifiedTrace {
        events,
        certificate,
    }
}

/// `children` workers, each writing the Buffer once, beside a creator that
/// reads it once when `reads`.
fn program(children: u32, reads: bool) -> TaskMutexProgram {
    let started = |count: u32| -> Vec<ComposedEvent> {
        (1..=count)
            .flat_map(|child| [vec![spawn(child)], body(child)].concat())
            .collect()
    };
    let joined = |count: u32| -> Vec<ComposedEvent> { (1..=count).map(join).collect() };
    let middle = if reads { creator_read() } else { Vec::new() };
    let mut failures = vec![certified(vec![])];
    for site in 0..children {
        failures.push(certified(
            [prefix(), started(site), joined(site), exit()].concat(),
        ));
    }
    TaskMutexProgram {
        normal: certified(
            [
                prefix(),
                started(children),
                middle,
                joined(children),
                exit(),
            ]
            .concat(),
        ),
        failures,
        initial: BTreeMap::from([(1, 7)]),
        writes: BTreeMap::new(),
        result: Some(0),
    }
}

fn all(trace: &[ComposedEvent]) -> Vec<Vec<ComposedEvent>> {
    interleavings(trace, MAX_INTERLEAVINGS).expect("within the bound and never stuck")
}

/// The enumeration against a second definition: every order of the events
/// that a filter over all merges of two sequences keeps.
#[test]
fn the_enumeration_is_every_legal_merge() {
    let program = program(1, true);
    let trace = &program.normal.events;
    let child: Vec<ComposedEvent> = body(1);
    let root: Vec<ComposedEvent> = trace.iter().filter(|e| e.actor() == 0).cloned().collect();
    let length = trace.len();
    let mut expected = BTreeSet::new();
    for mask in 0u32..1 << length {
        if mask.count_ones() as usize != child.len() {
            continue;
        }
        let (mut c, mut r) = (child.iter(), root.iter());
        let merged: Vec<&ComposedEvent> = (0..length)
            .map(|at| {
                if mask >> at & 1 == 1 {
                    c.next()
                } else {
                    r.next()
                }
                .unwrap()
            })
            .collect();
        let at = |wanted: &ComposedEvent| merged.iter().position(|e| *e == wanted).unwrap();
        // One section entirely before the other, the child after its creation,
        // and its completion before the join.
        let (own, other) = (&body(1), &creator_read());
        let exclusive = at(&own[4]) < at(&other[0]) || at(&other[2]) < at(&own[0]);
        if at(&spawn(1)) < at(&own[0]) && at(&own[5]) < at(&join(1)) && exclusive {
            expected.insert(format!("{merged:?}"));
        }
    }
    let enumerated: Vec<String> = all(trace).iter().map(|t| format!("{t:?}")).collect();
    assert_eq!(enumerated.len(), expected.len());
    assert_eq!(enumerated.into_iter().collect::<BTreeSet<_>>(), expected);
}

/// The counts, and that contention is among what is covered. The first row's
/// shape is CT46's, whose counts Lean decides too.
#[test]
fn every_interleaving_of_every_path_is_admitted() {
    for (children, reads) in [(1, true), (2, false), (2, true)] {
        let coverage = covered_interleavings(&program(children, reads)).expect("covered");
        println!("{children} {reads}: {coverage:?}");
        assert_eq!(coverage.len(), children as usize + 2);
        let enumerated: Vec<Enumerated> = coverage
            .iter()
            .map(|path| match path.ground {
                Ground::Discipline { cross_check } => cross_check.expect("within the bound"),
                Ground::Enumeration { undisciplined, .. } => panic!("{undisciplined:?}"),
            })
            .collect();
        assert!(enumerated[0].contended > 0);
        assert_eq!(enumerated[1].interleavings, 1);
        // Each interleaving was certified, with every child's reach in it.
        for (site, path) in enumerated.iter().enumerate() {
            let reaching = match site {
                0 => children as usize,
                site => site.saturating_sub(2),
            };
            assert_eq!(path.mediated_reaches, path.interleavings * reaching);
        }
    }
}

/// The enumeration hands each order to the composed check: with the child's
/// guard gone, every one of them is refused.
#[test]
fn an_interleaving_the_checkers_refuse_is_found() {
    let mut trace = program(1, false).normal.events;
    trace.retain(|event| {
        !matches!(
            event,
            ComposedEvent::Lock { .. } | ComposedEvent::Unlock { .. }
        )
    });
    let (mut visited, mut refused) = (0, 0);
    for_each_interleaving(&trace, |interleaving, _| {
        visited += 1;
        refused += usize::from(check_task_mutex_share(interleaving).is_err());
        Ok::<(), ()>(())
    })
    .unwrap();
    assert!(visited > 0);
    assert_eq!(refused, visited);
}

/// The published certificates cover two child placements only, so a refusal
/// that some other order alone draws would be missed by them. Two generations
/// taken in opposite orders are the case: each serial order is admitted and
/// an interleaving is stuck. Taken in one order, the sections are still nested:
/// the discipline refuses them and the enumeration alone covers them.
fn nested_program(creator_first: u32) -> TaskMutexProgram {
    let mut two = prefix();
    two.insert(2, ComposedEvent::Acquire { buffer: 2 });
    two.insert(
        3,
        ComposedEvent::Protect {
            task: 0,
            mutex: 2,
            buffer: 2,
            invariant: 2,
        },
    );
    let nested = |task: u32, first: u32, second: u32, guard: u32| {
        vec![
            ComposedEvent::Lock {
                task,
                mutex: first,
                guard,
            },
            ComposedEvent::Lock {
                task,
                mutex: second,
                guard: guard + 1,
            },
            ComposedEvent::Unlock {
                task,
                guard: guard + 1,
            },
            ComposedEvent::Unlock { task, guard },
        ]
    };
    let release = vec![
        ComposedEvent::ExitScope { task: 0, scope: 1 },
        ComposedEvent::Unprotect { task: 0, mutex: 2 },
        ComposedEvent::Drop { task: 0, buffer: 2 },
        ComposedEvent::Unprotect { task: 0, mutex: 1 },
        ComposedEvent::Drop { task: 0, buffer: 1 },
    ];
    let create = ComposedEvent::Spawn {
        parent: 0,
        scope: 1,
        child: 1,
        shares: vec![
            SHARE,
            MutexShare {
                buffer: 2,
                mutex: 2,
            },
        ],
    };
    let normal = [
        two.clone(),
        vec![create],
        nested(1, 1, 2, 1),
        vec![ComposedEvent::Complete { child: 1 }],
        nested(0, creator_first, 3 - creator_first, 3),
        vec![join(1)],
        release.clone(),
    ]
    .concat();
    TaskMutexProgram {
        normal: certified(normal),
        failures: vec![
            certified(vec![]),
            certified(
                [
                    two[..2].to_vec(),
                    vec![
                        ComposedEvent::Unprotect { task: 0, mutex: 1 },
                        ComposedEvent::Drop { task: 0, buffer: 1 },
                    ],
                ]
                .concat(),
            ),
            certified([two, release].concat()),
        ],
        initial: BTreeMap::from([(1, 7), (2, 7)]),
        writes: BTreeMap::new(),
        result: None,
    }
}

#[test]
fn an_order_no_certificate_covers_is_refused() {
    let program = nested_program(2);
    // The serial emission admits it: its one order is checked.
    assert!(emit_task_mutex_c11(&program).is_ok());
    assert!(matches!(
        emit_task_mutex_concurrent_c11(&program),
        Err(InterleavingRefusal::Stuck {
            outcome: TaskMutexOutcome::Normal,
            ..
        })
    ));
    assert!(matches!(
        emit_task_mutex_disciplined_c11(&program),
        Err(InterleavingRefusal::Undisciplined {
            outcome: TaskMutexOutcome::Normal,
            refusal: DisciplineRefusal {
                task: 1,
                rule: DisciplineRule::NestedInSection { guard: 1 },
                ..
            },
        })
    ));
}

/// A path the discipline refuses is covered by the enumeration or not at all.
#[test]
fn an_undisciplined_program_needs_the_whole_enumeration() {
    let program = nested_program(1);
    let emission = emit_task_mutex_concurrent_c11(&program).expect("every order is admitted");
    let Ground::Enumeration {
        enumerated,
        undisciplined,
    } = emission.coverage[0].ground
    else {
        panic!("{:?}", emission.coverage[0]);
    };
    assert_eq!(
        undisciplined.rule,
        DisciplineRule::NestedInSection { guard: 1 }
    );
    assert!(emission.c_source.contains("was enumerated"));
    assert!(matches!(
        emit_task_mutex_disciplined_c11(&program),
        Err(InterleavingRefusal::Undisciplined { .. })
    ));
    let bound = enumerated.interleavings - 1;
    assert_eq!(
        covered_within(&program, bound, check_task_mutex_share),
        Err(InterleavingRefusal::OverBound {
            outcome: TaskMutexOutcome::Normal,
            bound,
            undisciplined,
        })
    );
}

/// One refused order refuses the program, on whichever path it is.
#[test]
fn one_refused_interleaving_refuses_the_program() {
    let program = program(2, true);
    let last = |interleaving: &[ComposedEvent]| *interleaving == program.failures[2].events;
    let refusal = TaskMutexShareRefusal::Mutex(Vec::new());
    let refused = covered_within(&program, MAX_INTERLEAVINGS, |interleaving| {
        if last(interleaving) {
            return Err(refusal.clone());
        }
        check_task_mutex_share(interleaving)
    });
    assert_eq!(
        refused,
        Err(InterleavingRefusal::Refused {
            outcome: TaskMutexOutcome::SiteFails(2),
            interleaving: program.failures[2].events.clone(),
            refusal,
        })
    );
}

/// A disciplined path with more interleavings than are left to enumerate is
/// covered without them, and says so. The smaller paths are still enumerated.
#[test]
fn a_disciplined_path_over_the_bound_is_covered_without_enumeration() {
    let program = program(1, true);
    let all = covered_interleavings(&program).unwrap();
    let counts: Vec<usize> = all
        .iter()
        .map(|path| path.enumerated().unwrap().interleavings)
        .collect();
    let total: usize = counts.iter().sum();
    assert_eq!(
        covered_within(&program, total, check_task_mutex_share),
        Ok(all.clone())
    );
    let fewer = covered_within(&program, counts[0] - 1, check_task_mutex_share).unwrap();
    assert_eq!(
        fewer[0],
        PathCoverage {
            outcome: TaskMutexOutcome::Normal,
            events: program.normal.events.len(),
            ground: Ground::Discipline { cross_check: None },
        }
    );
    assert_eq!(fewer[1..], all[1..]);
    // The last path is the one that no longer fits.
    let last = covered_within(&program, total - 1, check_task_mutex_share).unwrap();
    assert_eq!(last[..all.len() - 1], all[..all.len() - 1]);
    assert_eq!(last[all.len() - 1].enumerated(), None);
}

/// Five workers and the creator have far more orders than are enumerated, and
/// the emitted text says that they were not.
#[test]
fn a_wide_program_is_emitted_on_the_discipline() {
    let program = program(5, true);
    let emission = emit_task_mutex_disciplined_c11(&program).expect("disciplined");
    assert_eq!(emission.coverage[0].enumerated(), None);
    assert!(emission.coverage[1].enumerated().is_some());
    assert!(
        emission
            .c_source
            .contains("interleavings were not enumerated")
    );
    assert!(!emission.c_source.contains("was enumerated"));
    let small = emit_task_mutex_disciplined_c11(&self::program(1, true)).unwrap();
    assert!(small.c_source.contains("was enumerated"));
    assert!(!small.c_source.contains("were not enumerated"));
}

/// The discipline is required of a failure path too.
#[test]
fn an_undisciplined_failure_path_is_refused() {
    let mut control = program(1, true);
    assert_eq!(require_discipline(&control), Ok(()));
    let last = control.failures.len() - 1;
    let events = &mut control.failures[last].events;
    // The Buffer is dropped while its generation is live.
    let release = events
        .iter()
        .position(|event| matches!(event, ComposedEvent::Unprotect { .. }))
        .unwrap();
    events.swap(release, release + 1);
    assert!(matches!(
        require_discipline(&control),
        Err(InterleavingRefusal::Undisciplined {
            outcome: TaskMutexOutcome::SiteFails(site),
            refusal: DisciplineRefusal {
                rule: DisciplineRule::BufferProtected { buffer: 1 },
                ..
            },
        }) if site == last
    ));
}

/// The serial backend's own gate still comes first.
#[test]
fn an_edited_certificate_is_refused() {
    let mut control = program(1, true);
    control.normal.certificate.ledger_acts += 1;
    assert!(matches!(
        covered_interleavings(&control),
        Err(InterleavingRefusal::Program(_))
    ));
    assert!(matches!(
        emit_task_mutex_disciplined_c11(&control),
        Err(InterleavingRefusal::Program(_))
    ));
    assert!(matches!(
        emit_task_mutex_concurrent_c11(&control),
        Err(InterleavingRefusal::Program(
            TaskMutexEmissionRefusal::Unchecked { site: None, .. }
        ))
    ));
}

/// The concurrent text has no turn protocol, and logs an unlock while the
/// generation is still held.
#[test]
fn the_concurrent_text_has_no_turn_protocol() {
    let program = program(2, true);
    let c = emit_task_mutex_concurrent_c11(&program).unwrap().c_source;
    assert!(
        emit_task_mutex_c11(&program)
            .unwrap()
            .contains("qcore_turn")
    );
    assert!(!c.contains("qcore_turn"));
    let lines: Vec<&str> = c.lines().collect();
    let unlocks: Vec<usize> = (0..lines.len())
        .filter(|at| lines[*at].contains("mtx_unlock(&m"))
        .collect();
    assert_eq!(unlocks.len(), 3);
    // Every handle has a value before any branch: MSVC refuses one that does
    // not (C4701).
    let handles: Vec<&str> = lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| line.starts_with("thrd_t qcore_thread_"))
        .collect();
    assert_eq!(
        handles,
        [
            "thrd_t qcore_thread_1 = {0};",
            "thrd_t qcore_thread_2 = {0};"
        ]
    );
    for at in unlocks {
        assert!(lines[at - 1].contains("QCORE_DIAG_MUTEX_UNLOCK,"));
    }
}

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(|line| (*line).to_owned()).collect()
}

/// The serial reference execution is one of the interleavings, on every path.
#[test]
fn the_serial_reference_replays_as_an_interleaving() {
    let program = program(2, true);
    for (outcome, trace) in paths(&program) {
        let reference = interpret_task_mutex(&program, outcome).unwrap();
        let realised = realised_interleaving(&program, outcome, &reference).unwrap();
        assert_eq!(realised, trace);
        assert!(all(trace).contains(&realised));
    }
}

/// A run in which the creator's section comes first reads the initial value,
/// and a run whose lines no interleaving explains is refused.
#[test]
fn a_run_replays_to_the_interleaving_it_logged() {
    let program = program(1, true);
    let run = [
        "acquire 0 1 7",
        "create 1",
        "spawn 0 1",
        "lock 1 9",
        "read 0 1 7",
        "unlock 9",
        "lock 1 1",
        "open 1",
        "write 1 1 1006",
        "close 1",
        "unlock 1",
        "result 1 unit",
        "join 0 1",
        "destroy-mutex 1",
        "drop 0 1",
        "result 0 i32 0",
    ];
    let replay =
        |run: &[&str]| realised_interleaving(&program, TaskMutexOutcome::Normal, &lines(run));
    let realised = replay(&run).expect("an interleaving");
    assert_ne!(realised, program.normal.events);
    assert!(all(&program.normal.events).contains(&realised));
    assert!(check_task_mutex_share(&realised).is_ok());

    let edit = |change: fn(&mut Vec<&str>)| {
        let mut edited = run.to_vec();
        change(&mut edited);
        replay(&edited)
    };
    for (what, line, change) in [
        // The value the other order would have given.
        (
            "a stale value",
            4,
            (|run| run[4] = "read 0 1 1006") as fn(&mut Vec<&str>),
        ),
        // The child acquires inside the creator's section.
        ("an overlap", 4, |run| {
            let lock = run.remove(6);
            run.insert(4, lock);
        }),
        // The join before the completion.
        ("an early join", 11, |run| run.swap(11, 12)),
        // The child before its creation, with the creator not at the creation.
        ("no creation", 1, |run| {
            let lock = run.remove(6);
            run.insert(1, lock);
        }),
        ("an unknown line", 0, |run| run.insert(0, "create 2")),
    ] {
        assert_eq!(edit(change), Err(UnrealisedRun::Line { line }), "{what}");
    }
    assert_eq!(edit(|run| run.truncate(15)), Err(UnrealisedRun::Unfinished));
}

/// A child's section wholly before the creation's own line.
#[test]
fn a_creation_logged_late_is_placed_before_the_childs_first_line() {
    let program = program(1, true);
    let mut run = interpret_task_mutex(&program, TaskMutexOutcome::Normal).unwrap();
    let creation = run.remove(2);
    run.insert(7, creation);
    assert_eq!(
        realised_interleaving(&program, TaskMutexOutcome::Normal, &run).unwrap(),
        program.normal.events
    );
}
