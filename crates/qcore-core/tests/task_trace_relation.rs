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

//! F02 — the Rust side of one source-to-native trace relation.
//!
//! Three declared finite domains are enumerated here and, trace for trace,
//! by the Lean transcription in `proof/QCore/TaskTraceRelation.lean`:
//!
//! * **D1** — the `7` schedules of the owned round trip: every ordering of its
//!   facts that preserves each actor's own program order.
//! * **D2** — the `C(11, 2) = 55` schedules of the concurrent round trip. It
//!   measures schedule freedom: how many *distinct total orders* the relation
//!   admits for one run.
//! * **D3** — every single transposition of every D2 schedule, `55 * 55 = 3025`
//!   traces. It measures how much of the surrounding order is genuinely
//!   constrained rather than incidental.
//!
//! Every domain size, trace digest and verdict digest below is recomputed
//! independently by the Lean kernel. The per-class census and the `5040`-trace
//! extension are Rust-only, and the report says so.

use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, TraceRelationViolation,
    admitted_linearizations, parse_observed_trace, relate,
};

const ROUND_TRIP: &str = include_str!("fixtures/f02/round_trip.trace");
const CONCURRENT: &str = include_str!("fixtures/f02/concurrent_round_trip.trace");

// Domain sizes, pinned on both sides.
const D1_SIZE: usize = 7;
const D2_SIZE: usize = 55;
const D3_SIZE: usize = D2_SIZE * D2_SIZE;
/// Rust-only extension: every ordering of the round trip's seven facts.
const EXTENSION_SIZE: usize = 5040;

fn events(text: &str) -> Vec<ObservedEvent> {
    parse_observed_trace(text).unwrap()
}
fn order(text: &str) -> AdmittedCausalOrder {
    AdmittedCausalOrder::declare(events(text)).unwrap()
}
fn verdict(order: &AdmittedCausalOrder, trace: &[ObservedEvent]) -> u32 {
    match relate(order, trace) {
        Ok(_) => 0,
        Err(violation) => violation.code(),
    }
}

/* ------------------------------------------------------------------ digests */

const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;
const DOMAIN_SEED: u64 = 14695981039346656037;
const DOMAIN_MUL: u64 = 1099511628211;

fn mix(accumulator: u64, value: u64) -> u64 {
    accumulator
        .wrapping_mul(TRACE_MUL)
        .wrapping_add(value)
        .wrapping_add(1)
}

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("the declared domains carry no negative payload")
}

fn encode_outcome(outcome: &ObservedOutcome) -> u64 {
    match outcome {
        ObservedOutcome::Unit => 0,
        ObservedOutcome::I32(value) => 1 + 4 * natural(*value),
        ObservedOutcome::Buffer(buffer) => 2 + 4 * buffer,
        ObservedOutcome::Error(_) => {
            panic!("typed error outcomes are outside the declared F02 domains")
        }
        // Card `W48-QR-SCALAR-TYPES-R6`: the grown alphabet's fixed-width
        // outcome, which no declared domain of this leg carries.
        ObservedOutcome::Fixed { .. } => {
            panic!("fixed-width outcomes are outside the declared F02 domains")
        }
        // Card `CTP-1`: error-payload outcomes are outside the declared F02 domains.
        ObservedOutcome::ErrorWithBuffer { .. } => {
            panic!("error-payload outcomes are outside the declared F02 domains")
        }
        // Card `W48-QR-TASK-RECORD-F02`: record outcomes are outside the declared F02 domains.
        ObservedOutcome::Record(_) => {
            panic!("record outcomes are outside the declared F02 domains")
        }
    }
}

/// Injective for the identifiers the declared domains use (tasks below 8,
/// generations below 64, payloads below 2^32). Mirrored by `encodeEvent`.
fn encode_event(event: &ObservedEvent) -> u64 {
    match event {
        ObservedEvent::Allocated {
            task,
            buffer,
            payload,
        } => 1 + 16 * (task + 8 * (buffer + 64 * natural(*payload))),
        ObservedEvent::AllocationFailed { task } => 2 + 16 * task,
        ObservedEvent::Spawned { child, worker } => 3 + 16 * (child + 8 * worker),
        ObservedEvent::CreationFailed { worker } => 4 + 16 * worker,
        ObservedEvent::Read {
            task,
            buffer,
            value,
        } => 5 + 16 * (task + 8 * (buffer + 64 * natural(*value))),
        ObservedEvent::Written {
            task,
            buffer,
            value,
        } => 11 + 16 * (task + 8 * (buffer + 64 * natural(*value))),
        ObservedEvent::Dropped { task, buffer } => 6 + 16 * (task + 8 * buffer),
        ObservedEvent::Loaned { borrower, buffer } => 7 + 16 * (borrower + 8 * buffer),
        ObservedEvent::Returned { borrower, buffer } => 8 + 16 * (borrower + 8 * buffer),
        ObservedEvent::Completed { task, outcome } => 9 + 16 * (task + 8 * encode_outcome(outcome)),
        ObservedEvent::Joined { child } => 10 + 16 * child,
        ObservedEvent::JoinFailed { child } => 12 + 16 * child,
        // Card `W48-QR-F02-TYPED-PAYLOADS`: typed payload events are outside
        // the declared F02 domains.
        ObservedEvent::TypedAllocated { .. }
        | ObservedEvent::TypedRead { .. }
        | ObservedEvent::TypedWritten { .. } => {
            panic!("typed payload events are outside the declared F02 domains")
        }
    }
}

fn mix_trace(trace: &[ObservedEvent]) -> u64 {
    trace.iter().fold(TRACE_SEED, |accumulator, event| {
        mix(accumulator, encode_event(event))
    })
}

fn trace_digest(traces: &[Vec<ObservedEvent>]) -> u64 {
    traces.iter().fold(DOMAIN_SEED, |accumulator, trace| {
        accumulator
            .wrapping_mul(DOMAIN_MUL)
            .wrapping_add(mix_trace(trace))
            .wrapping_add(1)
    })
}

fn verdict_digest(order: &AdmittedCausalOrder, traces: &[Vec<ObservedEvent>]) -> u64 {
    traces.iter().fold(DOMAIN_SEED, |accumulator, trace| {
        accumulator
            .wrapping_mul(DOMAIN_MUL)
            .wrapping_add(u64::from(verdict(order, trace)))
            .wrapping_add(1)
    })
}

/* ------------------------------------------------------------------ domains */

/// The `rank`-th permutation of `0..n` in Lehmer (factorial-number-system)
/// order. Mirrored by `permutation` in Lean, so both sides enumerate the same
/// domain in the same order.
fn permutation(n: usize, rank: usize) -> Vec<usize> {
    let mut pool: Vec<usize> = (0..n).collect();
    let mut selected = Vec::with_capacity(n);
    let mut rank = rank;
    let mut factorial: usize = (1..=n).product();
    for remaining in (1..=n).rev() {
        factorial /= remaining;
        let index = rank / factorial;
        rank %= factorial;
        selected.push(pool.remove(index));
    }
    selected
}

fn apply(trace: &[ObservedEvent], indices: &[usize]) -> Vec<ObservedEvent> {
    indices.iter().map(|&index| trace[index].clone()).collect()
}

/// Every ordering of one run's facts that preserves each actor's own program
/// order — that is, every *schedule* a different observer of the same execution
/// could legitimately have rendered. Mirrored by `schedules` in Lean.
fn schedules(reference: &[ObservedEvent], slot_sets: &[Vec<usize>]) -> Vec<Vec<ObservedEvent>> {
    let parent: Vec<ObservedEvent> = reference
        .iter()
        .filter(|event| event.actor() == Some(0))
        .cloned()
        .collect();
    let child: Vec<ObservedEvent> = reference
        .iter()
        .filter(|event| event.actor() == Some(1))
        .cloned()
        .collect();
    slot_sets
        .iter()
        .map(|slots| {
            let mut parents = parent.iter();
            let mut children = child.iter();
            (0..reference.len())
                .map(|position| {
                    if slots.contains(&position) {
                        children.next().unwrap().clone()
                    } else {
                        parents.next().unwrap().clone()
                    }
                })
                .collect()
        })
        .collect()
}

fn pairs(bound: usize) -> Vec<Vec<usize>> {
    (0..bound)
        .flat_map(|first| (first + 1..bound).map(move |second| vec![first, second]))
        .collect()
}

fn domain_one() -> Vec<Vec<ObservedEvent>> {
    let slots: Vec<Vec<usize>> = (0..7).map(|position| vec![position]).collect();
    schedules(&events(ROUND_TRIP), &slots)
}

fn domain_two() -> Vec<Vec<ObservedEvent>> {
    schedules(&events(CONCURRENT), &pairs(11))
}

/// The Rust-only extension: every one of the `7! = 5040` orderings of the round
/// trip's facts, schedule-preserving or not. It is outside the Lean-kernel
/// domain for cost, exactly as recorded in the report.
fn extended_domain() -> Vec<Vec<ObservedEvent>> {
    let base = events(ROUND_TRIP);
    (0..EXTENSION_SIZE)
        .map(|rank| apply(&base, &permutation(base.len(), rank)))
        .collect()
}

fn domain_three() -> Vec<Vec<ObservedEvent>> {
    let mut traces = Vec::new();
    for interleaving in domain_two() {
        for first in 0..interleaving.len() {
            for second in first + 1..interleaving.len() {
                let mut mutated = interleaving.clone();
                mutated.swap(first, second);
                traces.push(mutated);
            }
        }
    }
    traces
}

fn census(order: &AdmittedCausalOrder, traces: &[Vec<ObservedEvent>]) -> Vec<(u32, usize)> {
    let mut counts: std::collections::BTreeMap<u32, usize> = Default::default();
    for trace in traces {
        *counts.entry(verdict(order, trace)).or_default() += 1;
    }
    counts.into_iter().collect()
}

/* ------------------------------------------------------------- the relation */

#[test]
fn both_reference_orders_relate_to_themselves() {
    for text in [ROUND_TRIP, CONCURRENT] {
        let order = order(text);
        let linearization = relate(&order, order.events()).unwrap();
        assert!(linearization.is_reference_order());
    }
}

#[test]
fn the_declared_domains_have_their_pinned_shape_and_digest() {
    let one = domain_one();
    let two = domain_two();
    let three = domain_three();
    assert_eq!(one.len(), D1_SIZE);
    assert_eq!(two.len(), D2_SIZE);
    assert_eq!(three.len(), D3_SIZE);
    assert_eq!(trace_digest(&one), 1827949402977241471);
    assert_eq!(trace_digest(&two), 7621727749705747350);
    assert_eq!(trace_digest(&three), 9380586544780836206);
    let extension = extended_domain();
    assert_eq!(extension.len(), EXTENSION_SIZE);
    assert_eq!(trace_digest(&extension), 13005161553597186085);
}

#[test]
fn the_round_trip_admits_exactly_one_total_order() {
    let order = order(ROUND_TRIP);
    let domain = domain_one();
    let admitted: Vec<&Vec<ObservedEvent>> = domain
        .iter()
        .filter(|trace| relate(&order, trace).is_ok())
        .collect();
    // Every causal constraint of the owned round trip happens to determine a
    // unique schedule: the reference order is the only admitted one. That is a
    // measurement about this program, not a property of the relation, and it is
    // exactly why byte-equal stdout was an adequate check for CT01.
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0], order.events());
    assert_eq!(verdict_digest(&order, &domain), 6242011289262393457);
    assert_eq!(
        census(&order, &domain),
        vec![(0, 1), (7, 1), (10, 2), (14, 1), (17, 2)]
    );
}

/// The Rust-only extension. Only `C(7, 1) = 7` of the 5040 orderings preserve
/// the per-actor program order, so class `4` dominates; the schedule domain
/// above is exactly the seven that survive it.
#[test]
fn no_ordering_of_the_round_trip_outside_its_one_schedule_is_admitted() {
    let order = order(ROUND_TRIP);
    let domain = extended_domain();
    assert_eq!(
        domain
            .iter()
            .filter(|trace| relate(&order, trace).is_ok())
            .count(),
        1
    );
    assert_eq!(verdict_digest(&order, &domain), 6228814275926525894);
    assert_eq!(
        census(&order, &domain),
        vec![(0, 1), (4, 5033), (7, 1), (10, 2), (14, 1), (17, 2)]
    );
}

#[test]
fn the_concurrent_round_trip_admits_six_distinct_total_orders() {
    let order = order(CONCURRENT);
    let domain = domain_two();
    let admitted: Vec<&Vec<ObservedEvent>> = domain
        .iter()
        .filter(|trace| relate(&order, trace).is_ok())
        .collect();
    assert_eq!(admitted.len(), 6);
    // The relation is not byte equality: it admits six renderings of this one
    // run, of which the shipped backend produces exactly one.
    assert!(admitted.iter().any(|trace| *trace == order.events()));
    assert_eq!(
        admitted
            .iter()
            .filter(|trace| **trace == order.events())
            .count(),
        1
    );
    assert_eq!(verdict_digest(&order, &domain), 3851450914538809003);
    assert_eq!(
        census(&order, &domain),
        vec![(0, 6), (7, 10), (10, 17), (14, 13), (17, 9)]
    );
}

#[test]
fn the_bounded_enumerator_finds_the_same_six_schedules() {
    let order = order(CONCURRENT);
    let found = admitted_linearizations(&order, 1_000_000).unwrap();
    let mut expected: Vec<Vec<ObservedEvent>> = domain_two()
        .into_iter()
        .filter(|trace| relate(&order, trace).is_ok())
        .collect();
    let mut found_sorted = found.clone();
    found_sorted.sort();
    expected.sort();
    assert_eq!(found_sorted, expected);
    assert_eq!(found.len(), 6);
    // The bound is honoured rather than silently exceeded.
    assert!(admitted_linearizations(&order, 8).is_none());
}

#[test]
fn single_transpositions_of_admitted_schedules_are_censused() {
    let order = order(CONCURRENT);
    let domain = domain_three();
    assert_eq!(verdict_digest(&order, &domain), 15391469991380593011);
    // Eighteen of the 3025 perturbations land on another admitted schedule, so
    // the relation is genuinely a partial order and not the reference total
    // order under another name.
    assert_eq!(
        census(&order, &domain),
        vec![(0, 18), (4, 2845), (7, 27), (10, 55), (14, 48), (17, 32)]
    );
}

#[test]
fn the_admitted_order_reports_its_own_edges() {
    assert_eq!(order(ROUND_TRIP).edges().len(), 16);
    assert_eq!(order(CONCURRENT).edges().len(), 31);
}

/* ------------------------------------------------------------ named refusals */

fn concurrent_with(mutate: impl Fn(&mut Vec<ObservedEvent>)) -> Vec<ObservedEvent> {
    let mut trace = events(CONCURRENT);
    mutate(&mut trace);
    trace
}

#[test]
fn a_child_fact_after_its_join_is_refused() {
    let order = order(CONCURRENT);
    let trace = concurrent_with(|trace| {
        let completion = trace.remove(6);
        trace.insert(7, completion);
    });
    assert_eq!(
        relate(&order, &trace),
        Err(TraceRelationViolation::CompletionOrder { child: 1 })
    );
    // A child fact strictly after its own join breaks that child's program
    // order too, so it is decided where the join conjunct owns it.
    let trace = concurrent_with(|trace| {
        let read = trace.remove(5);
        trace.insert(7, read);
    });
    assert_eq!(
        AdmittedCausalOrder::declare(trace),
        Err(TraceRelationViolation::ActivityAfterJoin { child: 1 })
    );
    let _ = &order;
}

#[test]
fn a_child_fact_before_its_creation_is_refused() {
    let order = order(CONCURRENT);
    let trace = concurrent_with(|trace| {
        let read = trace.remove(5);
        trace.insert(1, read);
    });
    assert_eq!(
        relate(&order, &trace),
        Err(TraceRelationViolation::CreationOrder { child: 1 })
    );
}

// Reordering two facts of one actor is caught by the per-actor conjunct (R3)
// before any resource conjunct can fire, so the resource conjuncts are
// exercised where they are decided: on a candidate reference order.
#[test]
fn a_use_after_release_is_refused() {
    let trace = concurrent_with(|trace| trace.swap(3, 4));
    assert_eq!(
        AdmittedCausalOrder::declare(trace),
        Err(TraceRelationViolation::ReleaseOrder { buffer: 2 })
    );
}

#[test]
fn a_use_before_allocation_is_refused() {
    let trace = concurrent_with(|trace| {
        let allocation = trace.remove(0);
        trace.insert(6, allocation);
    });
    assert_eq!(
        AdmittedCausalOrder::declare(trace),
        Err(TraceRelationViolation::AllocationOrder { buffer: 1 })
    );
}

#[test]
fn an_actor_reordering_its_own_facts_is_refused() {
    let order = order(CONCURRENT);
    let trace = concurrent_with(|trace| trace.swap(8, 9));
    assert_eq!(
        relate(&order, &trace),
        Err(TraceRelationViolation::ActorOrder { actor: 0 })
    );
}

#[test]
fn a_missing_or_extra_fact_is_refused_rather_than_normalised() {
    let order = order(CONCURRENT);
    let short = concurrent_with(|trace| {
        trace.remove(9);
    });
    assert_eq!(
        relate(&order, &short),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );
    let renamed = concurrent_with(|trace| {
        trace[9] = ObservedEvent::Dropped { task: 0, buffer: 3 };
    });
    assert_eq!(
        relate(&order, &renamed),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );
}

#[test]
fn leaked_and_unjoined_runs_cannot_become_admitted_orders() {
    let leaked = concurrent_with(|trace| {
        trace.remove(9);
    });
    assert_eq!(
        AdmittedCausalOrder::declare(leaked),
        Err(TraceRelationViolation::UnreleasedBuffer { buffer: 1 })
    );
    let unjoined = concurrent_with(|trace| {
        trace.remove(7);
    });
    assert_eq!(
        AdmittedCausalOrder::declare(unjoined),
        Err(TraceRelationViolation::UnjoinedChild { child: 1 })
    );
    let trailing = concurrent_with(|trace| trace.swap(9, 10));
    assert_eq!(
        AdmittedCausalOrder::declare(trailing),
        Err(TraceRelationViolation::RootResultNotFinal)
    );
}

#[test]
fn a_creation_failure_against_a_failure_free_order_and_an_ambiguous_observation_are_refused() {
    // Card `CTP-1`: `CreationFailed` is now attributed to `ROOT_TASK` (0)
    // under P3 (flat scopes). Conservativity's observable face: a rendering
    // introducing `CreationFailed` against a failure-free order refuses with
    // `EventMultisetMismatch`, never admitting it.
    let order = order(CONCURRENT);
    let with_failure = concurrent_with(|trace| {
        trace[3] = ObservedEvent::CreationFailed { worker: 0 };
    });
    assert_eq!(
        relate(&order, &with_failure),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );
    let ambiguous = concurrent_with(|trace| trace[8] = trace[5].clone());
    assert_eq!(
        relate(&order, &ambiguous),
        Err(TraceRelationViolation::AmbiguousOccurrence { index: 8 })
    );
}

#[test]
fn a_read_that_reports_the_wrong_payload_is_refused() {
    let mut trace = events(CONCURRENT);
    trace[8] = ObservedEvent::Read {
        task: 0,
        buffer: 1,
        value: 43,
    };
    assert_eq!(
        AdmittedCausalOrder::declare(trace),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );
}

/* ---------------------------------------------------------------- the parser */

#[test]
fn the_observer_reads_the_whole_line_or_refuses_it() {
    assert!(parse_observed_trace("QCORE_TASK_JOIN 1\n").is_ok());
    for line in [
        "QCORE_TASK_JOIN",
        "QCORE_TASK_JOIN 1 2",
        "QCORE_TASK_JOIN -1",
        "QCORE_TASK_RESULT 0 FLOAT 1",
        "QCORE_BUFFER_ALLOC 0 1",
        "warning: something else entirely",
    ] {
        let error = parse_observed_trace(line).unwrap_err();
        assert_eq!(error.line, 1);
        assert_eq!(error.text, line);
    }
}

#[test]
fn every_alphabet_line_round_trips_through_the_observer() {
    let text = "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_BUFFER_ALLOC_FAILED 3\nQCORE_BUFFER_READ 1 1 42\n\
                QCORE_BUFFER_WRITE 0 1 7\n\
                QCORE_BUFFER_DROP 0 1\nQCORE_BUFFER_LOAN 2 1\nQCORE_BUFFER_RETURN 2 1\n\
                QCORE_TASK_SPAWN 1 0\nQCORE_TASK_CREATE_FAILED 4\nQCORE_TASK_JOIN 1\n\
                QCORE_TASK_RESULT 0 UNIT\nQCORE_TASK_RESULT 0 I32 -7\nQCORE_TASK_RESULT 0 BUFFER 9\n\
                QCORE_TASK_RESULT 0 ERROR AllocError\n\
                QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1\n";
    let parsed = parse_observed_trace(text).unwrap();
    assert_eq!(parsed.len(), 15);
    assert_eq!(
        parsed[3],
        ObservedEvent::Written {
            task: 0,
            buffer: 1,
            value: 7
        }
    );
    assert_eq!(
        parsed[13],
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::Error("AllocError".into())
        }
    );
    assert_eq!(
        parsed[14],
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::ErrorWithBuffer {
                tag: "Recovery::Failed".into(),
                buffer: 1,
            }
        }
    );
    assert_eq!(parsed[8].actor(), Some(0));
    assert_eq!(parsed[14].buffer(), Some(1));
}

/* --------------------------- the write-aware payload rule (CT03-PROOF-ALPHABET)

A generation that is never written keeps exactly the pinned rule (the tests
above measure that: every domain digest and census is unchanged); a written
generation's reads must each report the value established by the nearest
preceding allocation or write. ------------------------------------------- */

fn written(task: u64, buffer: u64, value: i32) -> ObservedEvent {
    ObservedEvent::Written {
        task,
        buffer,
        value,
    }
}

#[test]
fn a_written_generation_admits_reads_of_the_established_value() {
    let trace = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 1\nQCORE_BUFFER_WRITE 0 1 42\nQCORE_BUFFER_READ 0 1 42\n\
         QCORE_BUFFER_WRITE 0 1 7\nQCORE_BUFFER_READ 0 1 7\nQCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 7\n",
    )
    .unwrap();
    let order = AdmittedCausalOrder::declare(trace.clone()).unwrap();
    assert!(relate(&order, &trace).unwrap().is_reference_order());
}

#[test]
fn a_stale_read_after_a_write_is_refused() {
    // The read reports the allocation's initial payload, not the value the
    // preceding write established.
    let trace = vec![
        ObservedEvent::Allocated {
            task: 0,
            buffer: 1,
            payload: 1,
        },
        written(0, 1, 42),
        ObservedEvent::Read {
            task: 0,
            buffer: 1,
            value: 1,
        },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(1),
        },
    ];
    assert_eq!(
        AdmittedCausalOrder::declare(trace),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );
}

#[test]
fn a_write_outside_the_generations_lifetime_is_refused() {
    // A write is a mention: after the release it is a use-after-release,
    // before the allocation it is a use-before-allocation.
    let after_release = vec![
        ObservedEvent::Allocated {
            task: 0,
            buffer: 1,
            payload: 1,
        },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
        written(0, 1, 42),
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(0),
        },
    ];
    assert_eq!(
        AdmittedCausalOrder::declare(after_release),
        Err(TraceRelationViolation::ReleaseOrder { buffer: 1 })
    );
    let before_allocation = vec![
        written(0, 1, 42),
        ObservedEvent::Allocated {
            task: 0,
            buffer: 1,
            payload: 1,
        },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(0),
        },
    ];
    assert_eq!(
        AdmittedCausalOrder::declare(before_allocation),
        Err(TraceRelationViolation::AllocationOrder { buffer: 1 })
    );
}

#[test]
fn a_rendering_with_a_write_against_a_write_free_order_is_refused() {
    // Conservativity's observable face: no pre-existing admitted order gains
    // a rendering — a write is a fact the write-free reference never
    // reported, so it refuses as a multiset mismatch.
    let order = order(ROUND_TRIP);
    let mut trace = events(ROUND_TRIP);
    trace[4] = written(0, 1, 42);
    assert_eq!(
        relate(&order, &trace),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );
}

/* --------------------- the failure-alphabet rules (card CTP-1) */

#[test]
fn creation_failure_is_attributed_to_root_and_constrained_by_actor_order() {
    let trace = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_TASK_CREATE_FAILED 0\n\
         QCORE_BUFFER_READ 0 1 42\nQCORE_BUFFER_DROP 0 1\nQCORE_TASK_RESULT 0 I32 42\n",
    )
    .unwrap();
    let order = AdmittedCausalOrder::declare(trace.clone()).unwrap();
    assert!(relate(&order, &trace).unwrap().is_reference_order());
    // Reordering `CreationFailed` across another root event violates actor 0's
    // program order — proving attribution is non-vacuous.
    let mut reordered = trace;
    reordered.swap(1, 2);
    assert_eq!(
        relate(&order, &reordered),
        Err(TraceRelationViolation::ActorOrder { actor: 0 })
    );
}

#[test]
fn error_with_buffer_outcome_tracks_buffer_lifetime_in_both_directions() {
    let admitted = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_TASK_SPAWN 1 1\n\
         QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1\n\
         QCORE_TASK_JOIN 1\nQCORE_BUFFER_READ 0 1 42\nQCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 42\n",
    )
    .unwrap();
    let order = AdmittedCausalOrder::declare(admitted.clone()).unwrap();
    assert!(relate(&order, &admitted).unwrap().is_reference_order());

    // Omitting the release of the buffer carried in `ErrorWithBuffer` refuses
    // with `UnreleasedBuffer`.
    let mut leaked = admitted.clone();
    leaked.remove(5);
    assert_eq!(
        AdmittedCausalOrder::declare(leaked),
        Err(TraceRelationViolation::UnreleasedBuffer { buffer: 1 })
    );

    // Returning `ErrorWithBuffer` after the buffer was already released refuses
    // with `ReleaseOrder`.
    let after_release = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_BUFFER_DROP 0 1\nQCORE_TASK_SPAWN 1 1\n\
         QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1\n\
         QCORE_TASK_JOIN 1\nQCORE_TASK_RESULT 0 I32 42\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(after_release),
        Err(TraceRelationViolation::ReleaseOrder { buffer: 1 })
    );
}

/* --------------------- the join-failure rule (card CTP-7) */

#[test]
fn join_failure_abort_is_terminal_and_refuses_reclamation_or_publication() {
    let admitted = parse_observed_trace("QCORE_TASK_SPAWN 1 0\nQCORE_TASK_JOIN_FAILED 1\n")
        .expect("join failure line must parse");
    let order = AdmittedCausalOrder::declare(admitted.clone()).unwrap();
    assert!(relate(&order, &admitted).unwrap().is_reference_order());

    // Reordering `JoinFailed` before `Spawned` violates actor 0's program order.
    let mut reordered = admitted;
    reordered.swap(0, 1);
    assert_eq!(
        relate(&order, &reordered),
        Err(TraceRelationViolation::ActorOrder { actor: 0 })
    );

    // An abort with a live, unreclaimed buffer is admitted (no reclamation on
    // join failure).
    let with_live_buffer = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_TASK_SPAWN 1 0\nQCORE_TASK_JOIN_FAILED 1\n",
    )
    .unwrap();
    assert!(AdmittedCausalOrder::declare(with_live_buffer).is_ok());

    // Any post-abort reclamation (buffer drop) is refused.
    let post_abort_drop = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 42\nQCORE_TASK_SPAWN 1 0\n\
         QCORE_TASK_JOIN_FAILED 1\nQCORE_BUFFER_DROP 0 1\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(post_abort_drop),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );

    // Publishing a root result after or before join failure is refused.
    let post_abort_result = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\nQCORE_TASK_JOIN_FAILED 1\nQCORE_TASK_RESULT 0 I32 42\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(post_abort_result),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );
    let pre_abort_result = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\nQCORE_TASK_RESULT 0 I32 42\nQCORE_TASK_JOIN_FAILED 1\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(pre_abort_result),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );

    // Publishing the failed child's completion before join failure is refused.
    let child_published = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\nQCORE_TASK_RESULT 1 I32 42\nQCORE_TASK_JOIN_FAILED 1\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(child_published),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );

    // Join failure on an unspawned child is refused as `UnknownChild`.
    let unknown_child = parse_observed_trace("QCORE_TASK_JOIN_FAILED 1\n").unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(unknown_child),
        Err(TraceRelationViolation::UnknownChild { child: 1 })
    );

    // Join failure after a successful join on the same child is refused.
    let after_join = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\nQCORE_TASK_RESULT 1 I32 42\n\
         QCORE_TASK_JOIN 1\nQCORE_TASK_JOIN_FAILED 1\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(after_join),
        Err(TraceRelationViolation::ActivityAfterJoin { child: 1 })
    );
}

/* --------------------- record outcomes (card W48-QR-TASK-RECORD-F02) */

#[test]
fn record_outcome_parses_as_one_completion_and_tracks_every_buffer_leaf() {
    use qcore_core::scalar_types::ScalarType;

    let text = "\
QCORE_BUFFER_ALLOC 0 1 10\n\
QCORE_BUFFER_ALLOC 0 2 20\n\
QCORE_TASK_SPAWN 1 0\n\
QCORE_TASK_RESULT 1 RECORD 4\n\
QCORE_TASK_RESULT 1 I32 7\n\
QCORE_TASK_RESULT 1 U8 255\n\
QCORE_TASK_RESULT 1 BUFFER 1\n\
QCORE_TASK_RESULT 1 BUFFER 2\n\
QCORE_TASK_JOIN 1\n\
QCORE_BUFFER_DROP 0 1\n\
QCORE_BUFFER_DROP 0 2\n\
QCORE_TASK_RESULT 0 I32 0\n";

    let parsed = parse_observed_trace(text).expect("valid record trace must parse");
    // 12 lines collapse to 8 events: the RECORD 4 header + 4 leaf lines become
    // one Completed event, never four completions of task 1.
    assert_eq!(parsed.len(), 8);
    assert_eq!(
        parsed[3],
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::Record(vec![
                ObservedOutcome::I32(7),
                ObservedOutcome::Fixed {
                    ty: ScalarType::U8,
                    value: 255,
                },
                ObservedOutcome::Buffer(1),
                ObservedOutcome::Buffer(2),
            ]),
        }
    );
    assert_eq!(parsed[3].buffers(), vec![1, 2]);
    assert!(parsed[3].mentions_buffer(1));
    assert!(parsed[3].mentions_buffer(2));
    assert!(!parsed[3].mentions_buffer(3));

    let order = AdmittedCausalOrder::declare(parsed.clone()).unwrap();
    assert!(relate(&order, &parsed).unwrap().is_reference_order());

    // Edges must constrain BOTH carried Buffer leaves between their allocs and drops.
    let edges = order.edges();
    assert!(edges.contains(&(0, 3)), "alloc 1 -> record completion");
    assert!(edges.contains(&(1, 3)), "alloc 2 -> record completion");
    assert!(edges.contains(&(3, 5)), "record completion -> drop 1");
    assert!(edges.contains(&(3, 6)), "record completion -> drop 2");

    // Non-vacuity: changing a leaf value or swapping two leaves is refused.
    let mut wrong_value = parsed.clone();
    wrong_value[3] = ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Record(vec![
            ObservedOutcome::I32(8),
            ObservedOutcome::Fixed {
                ty: ScalarType::U8,
                value: 255,
            },
            ObservedOutcome::Buffer(1),
            ObservedOutcome::Buffer(2),
        ]),
    };
    assert_eq!(
        relate(&order, &wrong_value),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );

    // R4/R5 on a second Buffer leaf: dropping buffer 2 before the record
    // completion violates ReleaseOrder on buffer 2.
    let release_before_record = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 10\n\
         QCORE_BUFFER_ALLOC 0 2 20\n\
         QCORE_BUFFER_DROP 0 2\n\
         QCORE_TASK_SPAWN 1 0\n\
         QCORE_TASK_RESULT 1 RECORD 2\n\
         QCORE_TASK_RESULT 1 BUFFER 1\n\
         QCORE_TASK_RESULT 1 BUFFER 2\n\
         QCORE_TASK_JOIN 1\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(release_before_record),
        Err(TraceRelationViolation::ReleaseOrder { buffer: 2 })
    );

    // R4 on an unallocated Buffer leaf in a record -> UnallocatedUse.
    let unallocated_leaf = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\n\
         QCORE_TASK_RESULT 1 RECORD 1\n\
         QCORE_TASK_RESULT 1 BUFFER 99\n\
         QCORE_TASK_JOIN 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(unallocated_leaf),
        Err(TraceRelationViolation::UnallocatedUse { buffer: 99 })
    );
}

#[test]
fn malformed_record_traces_fail_closed() {
    let cases = [
        // Fewer than N leaf lines (0 of 2, 1 of 2, huge N).
        ("truncated_0", "QCORE_TASK_RESULT 1 RECORD 2\n"),
        (
            "truncated_1",
            "QCORE_TASK_RESULT 1 RECORD 2\nQCORE_TASK_RESULT 1 I32 1\n",
        ),
        ("huge_count", "QCORE_TASK_RESULT 1 RECORD 999999999999\n"),
        // Mismatched task id on a leaf line.
        (
            "wrong_task_id",
            "QCORE_TASK_RESULT 1 RECORD 2\n\
             QCORE_TASK_RESULT 1 I32 1\n\
             QCORE_TASK_RESULT 2 I32 2\n",
        ),
        // Nested RECORD inside a record leaf.
        (
            "nested_record",
            "QCORE_TASK_RESULT 1 RECORD 1\n\
             QCORE_TASK_RESULT 1 RECORD 1\n\
             QCORE_TASK_RESULT 1 I32 1\n",
        ),
        // Disallowed leaf outcome kinds.
        (
            "unit_leaf",
            "QCORE_TASK_RESULT 1 RECORD 1\nQCORE_TASK_RESULT 1 UNIT\n",
        ),
        (
            "error_leaf",
            "QCORE_TASK_RESULT 1 RECORD 1\nQCORE_TASK_RESULT 1 ERROR Boom\n",
        ),
        (
            "error_buffer_leaf",
            "QCORE_TASK_RESULT 1 RECORD 1\nQCORE_TASK_RESULT 1 ERROR_BUFFER Boom 1\n",
        ),
        // Non-result event where a leaf line is expected.
        (
            "wrong_tag_leaf",
            "QCORE_TASK_RESULT 1 RECORD 1\nQCORE_TASK_JOIN 1\n",
        ),
        // Blank line inside the record block.
        (
            "blank_line_inside",
            "QCORE_TASK_RESULT 1 RECORD 1\n\nQCORE_TASK_RESULT 1 I32 1\n",
        ),
        // Trailing unexpected word on header or leaf.
        (
            "header_trailing_word",
            "QCORE_TASK_RESULT 1 RECORD 1 extra\nQCORE_TASK_RESULT 1 I32 1\n",
        ),
        (
            "leaf_trailing_word",
            "QCORE_TASK_RESULT 1 RECORD 1\nQCORE_TASK_RESULT 1 I32 1 extra\n",
        ),
        // Missing or non-numeric count.
        ("missing_count", "QCORE_TASK_RESULT 1 RECORD\n"),
        ("negative_count", "QCORE_TASK_RESULT 1 RECORD -1\n"),
        // Trailing garbage line after a valid record.
        (
            "trailing_garbage",
            "QCORE_TASK_RESULT 1 RECORD 1\n\
             QCORE_TASK_RESULT 1 I32 1\n\
             NOT_A_TRACE_LINE\n",
        ),
    ];

    for (name, trace) in cases {
        assert!(
            parse_observed_trace(trace).is_err(),
            "case `{name}` must fail closed on parse"
        );
    }

    // Trailing extra leaf line after `RECORD 1` produces a second completion
    // for task 1 and is refused by R7 (`CompletionOrder`).
    let extra_leaf = parse_observed_trace(
        "QCORE_TASK_SPAWN 1 0\n\
         QCORE_TASK_RESULT 1 RECORD 1\n\
         QCORE_TASK_RESULT 1 I32 1\n\
         QCORE_TASK_RESULT 1 I32 2\n\
         QCORE_TASK_JOIN 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(extra_leaf),
        Err(TraceRelationViolation::CompletionOrder { child: 1 })
    );
}

#[test]
fn reference_trace_refuses_malformed_record_leaves() {
    use qcore_core::scoped_tasks::TaskOutcome;
    use qcore_core::task_execution::{TaskEvent, TaskExecutionObservation};
    use qcore_core::task_trace_relation::{ReferenceTraceError, reference_trace};

    let bad_leaves = [
        TaskOutcome::Unit,
        TaskOutcome::Error("E".into()),
        TaskOutcome::ErrorWithBuffer {
            tag: "E".into(),
            buffer: 1,
        },
        TaskOutcome::Record(vec![TaskOutcome::I32(1)]),
        TaskOutcome::JoinAborted { child: 1 },
    ];
    for leaf in bad_leaves {
        let observation = TaskExecutionObservation {
            tasks: Vec::new(),
            events: vec![TaskEvent::Result {
                task: 1,
                outcome: TaskOutcome::Record(vec![leaf]),
            }],
            root_outcome: TaskOutcome::Unit,
        };
        assert_eq!(
            reference_trace(&observation),
            Err(ReferenceTraceError::UnsupportedOutcome { index: 0 })
        );
    }
}

/* --------------------- typed payloads (card W48-QR-F02-TYPED-PAYLOADS) */

#[test]
fn typed_payload_lines_parse_and_admit_valid_writes_and_reads() {
    use qcore_core::scalar_floats::canonical_nan;
    use qcore_core::scalar_types::ScalarType;

    // Integer, bool, and float (including NaN) typed payloads round-trip
    // through parse_observed_trace, declare, relate, and edges.
    let text = "\
QCORE_BUFFER_ALLOC 0 1 U8 7\n\
QCORE_BUFFER_READ 0 1 U8 7\n\
QCORE_BUFFER_WRITE 0 1 U8 255\n\
QCORE_BUFFER_READ 0 1 U8 255\n\
QCORE_BUFFER_DROP 0 1\n\
QCORE_BUFFER_ALLOC 0 2 BOOL false\n\
QCORE_BUFFER_WRITE 0 2 BOOL true\n\
QCORE_BUFFER_READ 0 2 BOOL true\n\
QCORE_BUFFER_DROP 0 2\n\
QCORE_BUFFER_ALLOC 0 3 F32 nan\n\
QCORE_BUFFER_READ 0 3 F32 nan\n\
QCORE_BUFFER_WRITE 0 3 F32 1065353216\n\
QCORE_BUFFER_READ 0 3 F32 1065353216\n\
QCORE_BUFFER_DROP 0 3\n\
QCORE_BUFFER_ALLOC 0 4 F64 nan\n\
QCORE_BUFFER_READ 0 4 F64 nan\n\
QCORE_BUFFER_DROP 0 4\n\
QCORE_TASK_RESULT 0 I32 0\n";

    let parsed = parse_observed_trace(text).expect("valid typed payload trace must parse");
    assert_eq!(parsed.len(), 18);
    assert_eq!(
        parsed[0],
        ObservedEvent::TypedAllocated {
            task: 0,
            buffer: 1,
            ty: ScalarType::U8,
            payload: 7,
        }
    );
    assert_eq!(
        parsed[6],
        ObservedEvent::TypedWritten {
            task: 0,
            buffer: 2,
            ty: ScalarType::Bool,
            value: 1,
        }
    );
    assert_eq!(
        parsed[9],
        ObservedEvent::TypedAllocated {
            task: 0,
            buffer: 3,
            ty: ScalarType::F32,
            payload: canonical_nan(ScalarType::F32),
        }
    );
    assert_eq!(
        parsed[14],
        ObservedEvent::TypedAllocated {
            task: 0,
            buffer: 4,
            ty: ScalarType::F64,
            payload: canonical_nan(ScalarType::F64),
        }
    );

    let order = AdmittedCausalOrder::declare(parsed.clone()).unwrap();
    assert!(relate(&order, &parsed).unwrap().is_reference_order());
    let edges = order.edges();
    assert!(edges.contains(&(0, 1)), "typed alloc -> typed read");
    assert!(edges.contains(&(0, 4)), "typed alloc -> drop");
    assert!(edges.contains(&(9, 10)), "f32 nan alloc -> f32 nan read");
}

#[test]
fn typed_payload_class8_refuses_mutated_value_and_type_mismatch() {
    use qcore_core::scalar_types::ScalarType;

    // 1. Stale read after typed write -> PayloadMismatch.
    let stale_after_write = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 U8 1\n\
         QCORE_BUFFER_WRITE 0 1 U8 42\n\
         QCORE_BUFFER_READ 0 1 U8 1\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(stale_after_write),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 2. Wrong value on never-written typed buffer -> PayloadMismatch.
    let wrong_initial_read = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 I64 -9\n\
         QCORE_BUFFER_READ 0 1 I64 -8\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(wrong_initial_read),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 3. Same numeric value at a different type on read -> PayloadMismatch.
    let wrong_read_type = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 U8 7\n\
         QCORE_BUFFER_READ 0 1 U16 7\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(wrong_read_type),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 4. Write of a different type into a typed buffer -> PayloadMismatch.
    let wrong_write_type = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 U8 7\n\
         QCORE_BUFFER_WRITE 0 1 U16 8\n\
         QCORE_BUFFER_READ 0 1 U16 8\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(wrong_write_type),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 5. Cross-boundary mismatch: typed read on an i32 buffer, or i32 read on a typed buffer.
    let typed_read_on_i32 = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 7\n\
         QCORE_BUFFER_READ 0 1 U8 7\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(typed_read_on_i32),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    let i32_read_on_typed = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 U8 7\n\
         QCORE_BUFFER_READ 0 1 7\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(i32_read_on_typed),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 6. Float NaN canonical equivalence: two distinct raw NaN bit patterns of
    // the same float type match each other, while f32 NaN vs f64 NaN is refused.
    let nan_equiv = vec![
        ObservedEvent::TypedAllocated {
            task: 0,
            buffer: 1,
            ty: ScalarType::F32,
            payload: 0x7FC0_0001,
        },
        ObservedEvent::TypedRead {
            task: 0,
            buffer: 1,
            ty: ScalarType::F32,
            value: 0xFFC0_0005,
        },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(0),
        },
    ];
    assert!(AdmittedCausalOrder::declare(nan_equiv).is_ok());

    let cross_float_nan = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 F32 nan\n\
         QCORE_BUFFER_READ 0 1 F64 nan\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(cross_float_nan),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );

    // 7. Loan order (R8) applies to TypedRead as well as Read.
    let typed_loan_before_open = parse_observed_trace(
        "QCORE_BUFFER_ALLOC 0 1 U8 9\n\
         QCORE_TASK_SPAWN 1 0\n\
         QCORE_BUFFER_READ 1 1 U8 9\n\
         QCORE_BUFFER_LOAN 1 1\n\
         QCORE_TASK_RESULT 1 I32 0\n\
         QCORE_TASK_JOIN 1\n\
         QCORE_BUFFER_RETURN 1 1\n\
         QCORE_BUFFER_DROP 0 1\n\
         QCORE_TASK_RESULT 0 I32 0\n",
    )
    .unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(typed_loan_before_open),
        Err(TraceRelationViolation::LoanOrder {
            borrower: 1,
            buffer: 1
        })
    );
}

#[test]
fn malformed_typed_payload_lines_fail_closed() {
    for line in [
        "QCORE_BUFFER_ALLOC 0 1 I32 42",
        "QCORE_BUFFER_READ 0 1 I32 42",
        "QCORE_BUFFER_WRITE 0 1 I32 42",
        "QCORE_BUFFER_ALLOC 0 1 U8 256",
        "QCORE_BUFFER_READ 0 1 I8 -129",
        "QCORE_BUFFER_WRITE 0 1 BOOL 1",
        "QCORE_BUFFER_ALLOC 0 1 U8 nan",
        "QCORE_BUFFER_READ 0 1 F32 -1",
        "QCORE_BUFFER_WRITE 0 1 F32 4294967296",
        "QCORE_BUFFER_ALLOC 0 1 F64",
        "QCORE_BUFFER_READ 0 1 U16 7 extra",
        "QCORE_BUFFER_WRITE 0 1 FLOAT 1",
    ] {
        assert!(
            parse_observed_trace(line).is_err(),
            "malformed typed payload line must fail closed: {line}"
        );
    }
}

#[test]
fn reference_trace_refuses_typed_buffer_events_with_i32_type() {
    use qcore_core::scalar_types::ScalarType;
    use qcore_core::scoped_tasks::TaskOutcome;
    use qcore_core::task_execution::{TaskEvent, TaskExecutionObservation};
    use qcore_core::task_trace_relation::{ReferenceTraceError, reference_trace};

    for event in [
        TaskEvent::TypedBufferAllocated {
            task: 0,
            buffer: 1,
            ty: ScalarType::I32,
            value: 1,
        },
        TaskEvent::TypedBufferRead {
            task: 0,
            buffer: 1,
            ty: ScalarType::I32,
            value: 1,
        },
        TaskEvent::TypedBufferWritten {
            task: 0,
            buffer: 1,
            ty: ScalarType::I32,
            value: 1,
        },
    ] {
        let observation = TaskExecutionObservation {
            tasks: Vec::new(),
            events: vec![event],
            root_outcome: TaskOutcome::Unit,
        };
        assert_eq!(
            reference_trace(&observation),
            Err(ReferenceTraceError::UnsupportedObservedEvent { index: 0 })
        );
    }
}
