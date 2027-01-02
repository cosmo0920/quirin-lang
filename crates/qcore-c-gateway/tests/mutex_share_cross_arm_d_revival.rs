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

//! Card `MUTEX-SHARE-CROSS-ARM-D-REVIVAL` conformance tests.
//!
//! Verifies Arm D's fail-closed transfer-class agreement and payload-lookup
//! boundary for declared mutex share crossings:
//!
//! - Negative fail-closed controls:
//!   1. Payload transfer-class uniqueness holds across `TransferKind::ALL`:
//!      only `ProtectedResource` carries the canonical checked-mutex payload
//!      transfer class (`OwnedBuffer` carries a distinct class even though it
//!      also admits `ShareUnderMutex` on the task route).
//!   2. Every non-protected fed kind (`MutexGeneration`, `Unmodeled`), every
//!      non-mutex-sharing kind in `TransferKind::ALL`, and every mismatched
//!      received kind (`parameter != MutexShare`) is refused fail-closed by
//!      `admits_capture`.
//!   3. Ambiguous or mixed-class aggregate payloads under `ShareUnderMutex`
//!      are refused fail-closed (`AggregateRefusal::NoWholeRecordProtocol`).
//!   4. Accessing an unregistered payload (not protected by the declared mutex
//!      generation) inside a crossing is refused fail-closed by both the core
//!      mutex-invariant checker (`UnprotectedFootprint`) and the gateway
//!      parallel-race analyzer (`ParallelVerdict::Unsafe`).
//! - Positive controls:
//!   5. A canonical single `ProtectedResource` payload with matching transfer
//!   class and registered mutex protection is admitted by `admits`,
//!   `admits_capture`, core mutex-invariant checking, certificate recheck,
//!   and gateway C parallel-race analysis (`ParallelVerdict::Safe`).
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of `size_t`/plain `long`, no `typedef enum`, and no hosted
//! `#include`. Synthetic test contracts use the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::parallel_race::ParallelVerdict;
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};
use qcore_core::mutex_invariant::{
    AccessFootprint, AccessKind, FULL_ACCESS, InvariantWitness, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, ShareGrant, check_mutex_invariant_program,
    recheck_mutex_invariant_certificate,
};
use qcore_core::transfer::{
    AdmittedTransfer, AggregateRefusal, NotTransferable, ShareProtocol, TransferClass,
    TransferKind, TransferMode, TransferRefusal, admits, admits_aggregate,
    admits_aggregate_capture, admits_capture, received_kind, transferable,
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

fn expected_payload_class() -> TransferClass {
    TransferClass::MovedOnly {
        shareable_under: Some(ShareProtocol::CheckedMutex),
        mutably_shareable_under: Some(ShareProtocol::CheckedMutex),
        mediated_under: Some(ShareProtocol::CheckedMutex),
    }
}

fn parallel_contracts_with_worker(worker_qv: &str) -> ParallelContractTable {
    let mut table = builtin_parallel_contracts().expect("builtin parallel contracts");
    let extra = load_parallel_contracts(&BTreeMap::from([(
        "mutex_share_cross_arm_d_revival_worker.qv".to_owned(),
        worker_qv.to_owned(),
    )]))
    .expect("worker parallel contract loads");
    table.extend(extra).expect("merge parallel contracts");
    table
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: transfer-class uniqueness, mismatch,
//    ambiguity, and unregistered payload backstop (Arm D)
// ---------------------------------------------------------------------------

#[test]
fn arm_d_payload_transfer_class_is_unique_across_closed_vocabulary() {
    let expected = expected_payload_class();
    assert_eq!(transferable(TransferKind::ProtectedResource), expected);

    let matching_kinds: Vec<TransferKind> = TransferKind::ALL
        .into_iter()
        .filter(|kind| transferable(*kind) == expected)
        .collect();
    assert_eq!(
        matching_kinds,
        vec![TransferKind::ProtectedResource],
        "only ProtectedResource may carry the checked-mutex payload class; a second kind revives Arm D"
    );

    // OwnedBuffer also admits ShareUnderMutex on the task route, but its full
    // transfer class differs from ProtectedResource's canonical payload class.
    assert_ne!(
        transferable(TransferKind::OwnedBuffer),
        expected,
        "OwnedBuffer must not share ProtectedResource's exact transfer class"
    );
}

#[test]
fn mismatched_and_non_protected_kinds_refuse_fail_closed_under_share_under_mutex() {
    // The three kinds `lower_declared_share` feeds: only ProtectedResource admits.
    assert_eq!(
        admits_capture(
            TransferKind::MutexGeneration,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        ),
        Err(TransferRefusal::KindNotTransferable(
            NotTransferable::NotAValue
        ))
    );
    assert_eq!(
        admits_capture(
            TransferKind::Unmodeled,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        ),
        Err(TransferRefusal::KindNotTransferable(
            NotTransferable::UnmodeledType
        ))
    );

    // Every kind in `TransferKind::ALL` other than ProtectedResource and
    // OwnedBuffer is refused fail-closed under ShareUnderMutex.
    for kind in TransferKind::ALL {
        let outcome = admits_capture(
            kind,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        );
        if matches!(
            kind,
            TransferKind::ProtectedResource | TransferKind::OwnedBuffer
        ) {
            assert_eq!(
                outcome,
                Ok(AdmittedTransfer::ShareUnderMutex(
                    ShareProtocol::CheckedMutex
                )),
                "{kind:?} must admit only under CheckedMutex"
            );
        } else {
            assert!(
                outcome.is_err(),
                "{kind:?} must be refused fail-closed under ShareUnderMutex, got {outcome:?}"
            );
        }
    }

    // Mismatched received kind: even for ProtectedResource, any delivered kind
    // other than MutexShare is refused fail-closed with ReceivedKindMismatch.
    for parameter in TransferKind::ALL {
        if parameter == TransferKind::MutexShare {
            continue;
        }
        assert_eq!(
            admits_capture(
                TransferKind::ProtectedResource,
                TransferMode::ShareUnderMutex,
                parameter,
            ),
            Err(TransferRefusal::ReceivedKindMismatch),
            "ProtectedResource shared under mutex must refuse received kind {parameter:?}"
        );
    }
}

#[test]
fn ambiguous_or_mixed_class_aggregates_refuse_fail_closed_under_share_under_mutex() {
    let mixed_cases: &[(&str, &[TransferKind])] = &[
        (
            "ProtectedAndBuffer",
            &[TransferKind::ProtectedResource, TransferKind::OwnedBuffer],
        ),
        (
            "DuplicateProtected",
            &[
                TransferKind::ProtectedResource,
                TransferKind::ProtectedResource,
            ],
        ),
        (
            "ProtectedAndScalar",
            &[TransferKind::ProtectedResource, TransferKind::I32],
        ),
    ];

    for (name, leaves) in mixed_cases {
        assert_eq!(
            admits_aggregate(leaves, TransferMode::ShareUnderMutex),
            Err(AggregateRefusal::NoWholeRecordProtocol),
            "ambiguous/mixed aggregate `{name}` must refuse under ShareUnderMutex"
        );
        assert_eq!(
            admits_aggregate_capture(name, leaves, TransferMode::ShareUnderMutex, name),
            Err(AggregateRefusal::NoWholeRecordProtocol),
            "aggregate capture `{name}` must refuse fail-closed under ShareUnderMutex"
        );
    }
}

#[test]
fn unregistered_payload_access_under_declared_mutex_refuses_fail_closed() {
    // Resource 1 is registered under mutex 1; resource 2 is not protected by
    // mutex 1 (modeling an Arm D unregistered-payload crossing).
    let mut initial_custody = BTreeMap::new();
    initial_custody.insert(1, 0);
    initial_custody.insert(2, 0);

    let program = MutexInvariantProgram {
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
        events: vec![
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
        ],
        lock_ranks: BTreeMap::new(),
    };

    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("accessing an unregistered payload under mutex 1 must refuse fail-closed");
    assert!(
        diagnostics.iter().any(|diag| matches!(
            diag,
            MutexInvariantDiagnostic::UnprotectedFootprint { guard: 1, .. }
        )),
        "expected UnprotectedFootprint for unregistered payload, got {diagnostics:?}"
    );
}

#[test]
fn gateway_parallel_unregistered_payload_crossing_is_refused_fail_closed() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_mismatched_payload(ctx: ptr<mut, u8>) -> ptr<mut, u8>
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

struct arm_d_mismatch_box {
    int lock;
    int payload;
    int unregistered_payload;
};

void *worker_mismatched_payload(void *arg) {
    struct arm_d_mismatch_box *ctx = arg;
    ctx->unregistered_payload = ctx->unregistered_payload + 1;
    return 0;
}

int run_parent(struct arm_d_mismatch_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_mismatched_payload, ctx);
    ctx->unregistered_payload = ctx->unregistered_payload + 2;
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(&[("arm_d_mismatch.c".into(), c_src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Unsafe,
        "unregistered payload crossing must fail closed (never Safe): {:?}",
        report.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 2. Positive controls: matching single transfer class admitted
// ---------------------------------------------------------------------------

#[test]
fn matching_single_protected_payload_transfer_class_is_admitted() {
    let admitted = admits(
        TransferKind::ProtectedResource,
        TransferMode::ShareUnderMutex,
    )
    .expect("ProtectedResource must admit under ShareUnderMutex");
    assert_eq!(
        admitted,
        AdmittedTransfer::ShareUnderMutex(ShareProtocol::CheckedMutex)
    );
    assert_eq!(
        received_kind(TransferKind::ProtectedResource, admitted),
        TransferKind::MutexShare
    );
    assert_eq!(
        admits_capture(
            TransferKind::ProtectedResource,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        ),
        Ok(AdmittedTransfer::ShareUnderMutex(
            ShareProtocol::CheckedMutex
        ))
    );

    let mut initial_custody = BTreeMap::new();
    initial_custody.insert(1, 0);
    let program = MutexInvariantProgram {
        initial_shares: vec![ShareGrant {
            task: 0,
            footprint: AccessFootprint::new(1, 0, 4),
            share: FULL_ACCESS,
        }],
        initial_custody,
        events: vec![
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
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
        lock_ranks: BTreeMap::new(),
    };

    let cert = check_mutex_invariant_program(&program)
        .expect("matching single protected payload crossing must succeed");
    recheck_mutex_invariant_certificate(&program, &cert)
        .expect("matching single protected payload certificate must recheck");
}

#[test]
fn gateway_parallel_matching_single_payload_crossing_is_safe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_matching_payload(ctx: ptr<mut, u8>) -> ptr<mut, u8>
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

struct arm_d_match_box {
    int lock;
    int payload;
};

void *worker_matching_payload(void *arg) {
    struct arm_d_match_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_parent(struct arm_d_match_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_matching_payload, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(&[("arm_d_match.c".into(), c_src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Safe,
        "matching single protected payload crossing must certify Safe: {:?}",
        report.diagnostics
    );
    assert!(report.worker_entries.contains("worker_matching_payload"));
}

/// Every case above, replayed and pinned by
/// `locks/mutex_share_cross_arm_d_revival.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "mutex_share_cross_arm_d_revival",
        "per-case",
        "mutex_share_cross_arm_d_revival",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "arm_d_payload_transfer_class_is_unique_across_closed_vocabulary",
                arm_d_payload_transfer_class_is_unique_across_closed_vocabulary as fn(),
            ),
            (
                "mismatched_and_non_protected_kinds_refuse_fail_closed_under_share_under_mutex",
                mismatched_and_non_protected_kinds_refuse_fail_closed_under_share_under_mutex
                    as fn(),
            ),
            (
                "ambiguous_or_mixed_class_aggregates_refuse_fail_closed_under_share_under_mutex",
                ambiguous_or_mixed_class_aggregates_refuse_fail_closed_under_share_under_mutex
                    as fn(),
            ),
            (
                "unregistered_payload_access_under_declared_mutex_refuses_fail_closed",
                unregistered_payload_access_under_declared_mutex_refuses_fail_closed as fn(),
            ),
            (
                "gateway_parallel_unregistered_payload_crossing_is_refused_fail_closed",
                gateway_parallel_unregistered_payload_crossing_is_refused_fail_closed as fn(),
            ),
            (
                "matching_single_protected_payload_transfer_class_is_admitted",
                matching_single_protected_payload_transfer_class_is_admitted as fn(),
            ),
            (
                "gateway_parallel_matching_single_payload_crossing_is_safe",
                gateway_parallel_matching_single_payload_crossing_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/mutex_share_cross_arm_d_revival.verdicts.lock"
    ));
}
