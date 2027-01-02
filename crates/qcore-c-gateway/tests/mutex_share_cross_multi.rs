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

//! Card `MUTEX-SHARE-CROSS-MULTI` conformance tests.
//!
//! Verifies the fail-closed conformance boundary for the declared mutex-share
//! crossing: only one wrapper, one payload, and one mutex with no nested locks
//! or multiple payloads are admitted.
//!
//! - Negative fail-closed controls:
//!   1. Nested mutex acquisition (unranked nested section / recursive lock) and
//!      nested fork/join crossings are refused fail-closed.
//!   2. Crossing with two distinct mutexes (two mutexes claiming the same
//!      payload, accessing a payload under a second mutex's guard, or C worker
//!      and parent locking two distinct mutexes over one shared payload) is
//!      refused fail-closed.
//!   3. Crossing with two payloads (multi-payload aggregate under
//!      `ShareUnderMutex`, unguarded reach of a second payload, or reaching a
//!      second payload under the first mutex's guard) is refused fail-closed.
//! - Positive controls:
//!   4. Canonical single-wrapper, single-payload, single-mutex crossing passes
//!   transferability, core mutex-invariant checking, certificate recheck,
//!   `ForkJoin` trace classification, C11 emission, reference interpretation,
//!   and gateway C parallel-race analysis.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`, no `typedef enum`, and no hosted `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::parallel_race::ParallelVerdict;
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};
use qcore_core::mutex_c_emit::{
    ChildSegment, MutexEmissionRefusal, TraceShape, classify_trace, emit_mutex_c11,
    interpret_mutex_program,
};
use qcore_core::mutex_invariant::{
    AccessFootprint, AccessKind, FULL_ACCESS, InvariantWitness, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, ShareGrant, UnsupportedSynchronization,
    check_mutex_invariant_program, recheck_mutex_invariant_certificate,
};
use qcore_core::transfer::{
    AdmittedTransfer, AggregateRefusal, ShareProtocol, TransferKind, TransferMode,
    admits_aggregate, admits_aggregate_capture, admits_capture,
};

/// Analyzes the units, and reports the case to the lock replay.
fn analyze_c_units_parallel(
    units: &[(String, String)],
    contracts: &ParallelContractTable,
) -> qcore_c_gateway::parallel_race::ParallelAuditReport {
    let report = qcore_c_gateway::parallel_race::analyze_c_units_parallel(units, contracts);
    let source = units
        .iter()
        .map(|(name, text)| format!("// unit: {name}\n{text}"))
        .collect::<String>();
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", report.verdict),
        report
            .diagnostics
            .iter()
            .map(|one| format!("{one:?}"))
            .collect(),
    );
    report
}

fn single_payload_program(events: Vec<MutexInvariantEvent>) -> MutexInvariantProgram {
    let mut initial_custody = BTreeMap::new();
    initial_custody.insert(1, 0);
    MutexInvariantProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: AccessFootprint::new(1, 0, 4),
            share: FULL_ACCESS,
        }],
        initial_custody,
        events,
        lock_ranks: BTreeMap::new(),
    }
}

fn two_payload_program(events: Vec<MutexInvariantEvent>) -> MutexInvariantProgram {
    let mut initial_custody = BTreeMap::new();
    initial_custody.insert(1, 0);
    initial_custody.insert(2, 0);
    MutexInvariantProgram {
        initial_shares: vec![
            ShareGrant {
                task: 0,
                footprint: AccessFootprint::new(1, 0, 4),
                share: FULL_ACCESS,
            },
            ShareGrant {
                task: 0,
                footprint: AccessFootprint::new(2, 0, 4),
                share: FULL_ACCESS,
            },
        ],
        initial_custody,
        events,
        lock_ranks: BTreeMap::new(),
    }
}

fn parallel_contracts_with_worker(worker_qv: &str) -> ParallelContractTable {
    let mut table = builtin_parallel_contracts().expect("builtin parallel contracts");
    let extra = load_parallel_contracts(&BTreeMap::from([(
        "mutex_share_cross_multi_worker.qv".to_owned(),
        worker_qv.to_owned(),
    )]))
    .expect("worker parallel contract loads");
    table.extend(extra).expect("merge parallel contracts");
    table
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: nested mutex acquisition & nested crossing
// ---------------------------------------------------------------------------

#[test]
fn nested_unranked_lock_and_recursive_acquisition_are_refused_fail_closed() {
    for construct in [
        UnsupportedSynchronization::NestedProtectingMutex,
        UnsupportedSynchronization::RecursiveAcquisition,
    ] {
        let program = single_payload_program(vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![AccessFootprint::new(1, 0, 4)],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 1,
                mutex: 1,
                guard: 1,
            },
            MutexInvariantEvent::UnsupportedConstruct { task: 1, construct },
            MutexInvariantEvent::Unlock { task: 1, guard: 1 },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ]);

        let diagnostics = check_mutex_invariant_program(&program)
            .expect_err("nested or recursive lock must be refused fail-closed");
        assert!(
            diagnostics.iter().any(|diag| matches!(
                diag,
                MutexInvariantDiagnostic::UnsupportedSynchronizationConstruct {
                    construct: found,
                    ..
                } if *found == construct
            )),
            "expected UnsupportedSynchronizationConstruct({construct:?}), got {diagnostics:?}"
        );
    }
}

#[test]
fn reentrant_nested_lock_of_same_mutex_is_refused_fail_closed() {
    let program = single_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 2,
        },
        MutexInvariantEvent::Unlock { task: 1, guard: 2 },
        MutexInvariantEvent::Unlock { task: 1, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("re-entrant nested lock on a held mutex must be refused fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::DuplicateLockCapability { .. }
        )),
        "expected DuplicateLockCapability, got {diagnostics:?}"
    );
}

#[test]
fn nested_spawn_crossing_is_refused_by_emission_and_interpreter() {
    let program = single_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Spawn {
            parent: 1,
            child: 2,
        },
        MutexInvariantEvent::Lock {
            task: 2,
            mutex: 1,
            guard: 1,
        },
        MutexInvariantEvent::Access {
            task: 2,
            footprint: AccessFootprint::new(1, 0, 4),
            kind: AccessKind::Read,
            guard: Some(1),
        },
        MutexInvariantEvent::Unlock { task: 2, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 1,
            child: 2,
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
    ]);

    let cert = check_mutex_invariant_program(&program)
        .expect("core model checks the trace before emission classifies task nesting");
    assert_eq!(
        classify_trace(&program),
        TraceShape::Outside { event: 1 },
        "nested spawn inside a child segment must classify as Outside"
    );
    assert_eq!(
        emit_mutex_c11(&program, &cert),
        Err(MutexEmissionRefusal::UnsupportedEvent { event: 1 }),
        "C11 emission must refuse nested crossings fail-closed"
    );
    assert_eq!(
        interpret_mutex_program(&program, &cert),
        Err(MutexEmissionRefusal::UnsupportedEvent { event: 1 }),
        "reference interpreter must refuse nested crossings fail-closed"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: crossing with two distinct mutexes
// ---------------------------------------------------------------------------

#[test]
fn two_distinct_mutexes_protecting_same_payload_is_refused_fail_closed() {
    let program = single_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 2,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 2,
        },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 2 },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("two distinct mutexes protecting one payload must be refused fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::FootprintAlreadyProtected { mutex: 2, .. }
        )),
        "expected FootprintAlreadyProtected for second mutex, got {diagnostics:?}"
    );
}

#[test]
fn child_access_under_second_distinct_mutex_guard_is_refused_fail_closed() {
    let program = two_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 2,
            protects: vec![AccessFootprint::new(2, 0, 4)],
            invariant: 2,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 2,
            guard: 1,
        },
        MutexInvariantEvent::Access {
            task: 1,
            footprint: AccessFootprint::new(1, 0, 4),
            kind: AccessKind::Read,
            guard: Some(1),
        },
        MutexInvariantEvent::Unlock { task: 1, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 2 },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 2,
        },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("accessing payload 1 under mutex 2's guard must be refused fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::UnprotectedFootprint { guard: 1, .. }
        )),
        "expected UnprotectedFootprint for mismatched second mutex, got {diagnostics:?}"
    );
}

#[test]
fn gateway_parallel_two_distinct_mutexes_over_shared_payload_is_unsafe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_two_locks(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.payload, #ctx.lock_a;
};
"#,
    );
    // LLP64-safe standalone C fixture: uses `__SIZE_TYPE__`, no plain `long`, no `typedef enum`.
    let c_src = r#"
typedef __SIZE_TYPE__ size_t;

struct two_mutex_box {
    int lock_a;
    int lock_b;
    int payload;
};

void *worker_two_locks(void *arg) {
    struct two_mutex_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock_b);
    ctx->payload = ctx->payload + 1;
    pthread_mutex_unlock(&ctx->lock_b);
    return 0;
}

int run_parent(struct two_mutex_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_two_locks, ctx);
    pthread_mutex_lock(&ctx->lock_a);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock_a);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(&[("two_mutex.c".into(), c_src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Unsafe,
        "two distinct mutexes over one shared payload must not certify Safe: {:?}",
        report.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: crossing with two payloads
// ---------------------------------------------------------------------------

#[test]
fn multi_payload_aggregate_share_under_mutex_is_refused_fail_closed() {
    let two_payloads = [
        TransferKind::ProtectedResource,
        TransferKind::ProtectedResource,
    ];
    assert_eq!(
        admits_aggregate(&two_payloads, TransferMode::ShareUnderMutex),
        Err(AggregateRefusal::NoWholeRecordProtocol),
        "a multi-payload record must be refused under ShareUnderMutex"
    );
    assert_eq!(
        admits_aggregate_capture(
            &"TwoPayloads",
            &two_payloads,
            TransferMode::ShareUnderMutex,
            &"TwoPayloads",
        ),
        Err(AggregateRefusal::NoWholeRecordProtocol),
        "aggregate capture of two protected payloads must refuse fail-closed"
    );
}

#[test]
fn unguarded_reach_of_second_payload_inside_crossing_is_refused_fail_closed() {
    let program = two_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 2,
            protects: vec![AccessFootprint::new(2, 0, 4)],
            invariant: 2,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 1,
        },
        MutexInvariantEvent::Access {
            task: 1,
            footprint: AccessFootprint::new(1, 0, 4),
            kind: AccessKind::Read,
            guard: Some(1),
        },
        MutexInvariantEvent::Access {
            task: 1,
            footprint: AccessFootprint::new(2, 0, 4),
            kind: AccessKind::Read,
            guard: None,
        },
        MutexInvariantEvent::Unlock { task: 1, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 2 },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 2,
        },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("unguarded access to a second protected payload must be refused fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::UnguardedProtectedAccess { mutex: 2, .. }
        )),
        "expected UnguardedProtectedAccess on second payload, got {diagnostics:?}"
    );
}

#[test]
fn second_payload_accessed_under_first_mutex_guard_is_refused_fail_closed() {
    let program = two_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 1,
        },
        MutexInvariantEvent::Access {
            task: 1,
            footprint: AccessFootprint::new(2, 0, 4),
            kind: AccessKind::Read,
            guard: Some(1),
        },
        MutexInvariantEvent::Unlock { task: 1, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 2,
        },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("second payload under first mutex guard must be refused fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::UnprotectedFootprint { guard: 1, .. }
        )),
        "expected UnprotectedFootprint for second payload, got {diagnostics:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: canonical single-wrapper / single-payload / single-mutex
// ---------------------------------------------------------------------------

#[test]
fn canonical_single_wrapper_single_payload_single_mutex_crossing_succeeds() {
    assert_eq!(
        admits_capture(
            TransferKind::ProtectedResource,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        ),
        Ok(AdmittedTransfer::ShareUnderMutex(
            ShareProtocol::CheckedMutex
        )),
        "canonical single protected payload must admit under CheckedMutex"
    );

    let program = single_payload_program(vec![
        MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex: 1,
            protects: vec![AccessFootprint::new(1, 0, 4)],
            invariant: 1,
        },
        MutexInvariantEvent::Spawn {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 1,
            mutex: 1,
            guard: 1,
        },
        MutexInvariantEvent::OpenInvariant { task: 1, guard: 1 },
        MutexInvariantEvent::Access {
            task: 1,
            footprint: AccessFootprint::new(1, 0, 4),
            kind: AccessKind::Write,
            guard: Some(1),
        },
        MutexInvariantEvent::CloseInvariant {
            task: 1,
            guard: 1,
            witness: InvariantWitness::Declared { invariant: 1 },
        },
        MutexInvariantEvent::Unlock { task: 1, guard: 1 },
        MutexInvariantEvent::Join {
            parent: 0,
            child: 1,
        },
        MutexInvariantEvent::Lock {
            task: 0,
            mutex: 1,
            guard: 2,
        },
        MutexInvariantEvent::Access {
            task: 0,
            footprint: AccessFootprint::new(1, 0, 4),
            kind: AccessKind::Read,
            guard: Some(2),
        },
        MutexInvariantEvent::Unlock { task: 0, guard: 2 },
        MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
        MutexInvariantEvent::Destroy {
            task: 0,
            resource: 1,
        },
    ]);

    let cert = check_mutex_invariant_program(&program)
        .expect("canonical single-wrapper/single-payload/single-mutex trace must succeed");
    recheck_mutex_invariant_certificate(&program, &cert)
        .expect("canonical certificate must recheck cleanly");

    assert_eq!(
        classify_trace(&program),
        TraceShape::ForkJoin {
            children: vec![ChildSegment {
                parent: 0,
                child: 1,
                spawn: 1,
                join: 7,
            }],
        },
        "canonical single crossing must classify as a single non-nested ForkJoin segment"
    );

    let emitted = emit_mutex_c11(&program, &cert).expect("canonical crossing emits C11");
    assert!(
        !emitted.source.is_empty(),
        "emitted C11 source must be non-empty"
    );
    let observed =
        interpret_mutex_program(&program, &cert).expect("canonical crossing interprets cleanly");
    assert!(
        !observed.is_empty(),
        "reference observation must be non-empty"
    );
}

#[test]
fn gateway_parallel_canonical_single_wrapper_single_payload_single_mutex_is_safe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_single_lock(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.payload, #ctx.lock;
};
"#,
    );
    // LLP64-safe standalone C fixture: uses `__SIZE_TYPE__`, no plain `long`, no `typedef enum`.
    let c_src = r#"
typedef __SIZE_TYPE__ size_t;

struct single_mutex_box {
    int lock;
    int payload;
};

void *worker_single_lock(void *arg) {
    struct single_mutex_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_parent(struct single_mutex_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_single_lock, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(&[("single_mutex.c".into(), c_src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Safe,
        "canonical single-wrapper/single-payload/single-mutex C crossing must be Safe: {:?}",
        report.diagnostics
    );
    assert!(report.worker_entries.contains("worker_single_lock"));
}

/// Every case above, replayed and pinned by
/// `locks/mutex_share_cross_multi.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "mutex_share_cross_multi",
        "per-case",
        "mutex_share_cross_multi",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "nested_unranked_lock_and_recursive_acquisition_are_refused_fail_closed",
                nested_unranked_lock_and_recursive_acquisition_are_refused_fail_closed as fn(),
            ),
            (
                "reentrant_nested_lock_of_same_mutex_is_refused_fail_closed",
                reentrant_nested_lock_of_same_mutex_is_refused_fail_closed as fn(),
            ),
            (
                "nested_spawn_crossing_is_refused_by_emission_and_interpreter",
                nested_spawn_crossing_is_refused_by_emission_and_interpreter as fn(),
            ),
            (
                "two_distinct_mutexes_protecting_same_payload_is_refused_fail_closed",
                two_distinct_mutexes_protecting_same_payload_is_refused_fail_closed as fn(),
            ),
            (
                "child_access_under_second_distinct_mutex_guard_is_refused_fail_closed",
                child_access_under_second_distinct_mutex_guard_is_refused_fail_closed as fn(),
            ),
            (
                "gateway_parallel_two_distinct_mutexes_over_shared_payload_is_unsafe",
                gateway_parallel_two_distinct_mutexes_over_shared_payload_is_unsafe as fn(),
            ),
            (
                "multi_payload_aggregate_share_under_mutex_is_refused_fail_closed",
                multi_payload_aggregate_share_under_mutex_is_refused_fail_closed as fn(),
            ),
            (
                "unguarded_reach_of_second_payload_inside_crossing_is_refused_fail_closed",
                unguarded_reach_of_second_payload_inside_crossing_is_refused_fail_closed as fn(),
            ),
            (
                "second_payload_accessed_under_first_mutex_guard_is_refused_fail_closed",
                second_payload_accessed_under_first_mutex_guard_is_refused_fail_closed as fn(),
            ),
            (
                "canonical_single_wrapper_single_payload_single_mutex_crossing_succeeds",
                canonical_single_wrapper_single_payload_single_mutex_crossing_succeeds as fn(),
            ),
            (
                "gateway_parallel_canonical_single_wrapper_single_payload_single_mutex_is_safe",
                gateway_parallel_canonical_single_wrapper_single_payload_single_mutex_is_safe
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/mutex_share_cross_multi.verdicts.lock"));
}
