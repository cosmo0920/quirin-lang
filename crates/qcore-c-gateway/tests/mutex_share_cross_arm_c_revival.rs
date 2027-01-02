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

//! Card `MUTEX-SHARE-CROSS-ARM-C-REVIVAL`:
//! fail-closed conformance suite for `lower_declared_share` Arm C (the
//! protocol-agreement gate at a declared mutex share crossing) and its C
//! gateway boundary.
//!
//! Negative fail-closed controls:
//! 1. Arm C's protocol-agreement gate refuses every non-`CheckedMutex`
//!    protocol (`CountedReadShares`, `DisjointWriteLeases`) and every
//!    non-`ShareUnderMutex` transfer form (`Duplicate`, `MoveCustody`,
//!    `LendShare`, `LendWriteRange`), even though `received_kind` maps every
//!    `ShareUnderMutex(_)` to `TransferKind::MutexShare`.
//! 2. Cross-protocol mismatches in `qcore_core::transfer` (`ProtectedResource`
//!    under `Lend` or `LendWrite`, `StackLocal` under `ShareUnderMutex`,
//!    non-`MutexShare` receiver kinds) fail closed with `Err(...)`, and over
//!    all `TransferKind::ALL` the protocol residue for `ShareUnderMutex` is
//!    empty.
//! 3. On the C gateway legacy route, uncontracted non-mutex sync crossings
//!    (`pthread_rwlock_rdlock`/`pthread_rwlock_unlock`) and uncontracted mutex
//!    crossings (`pthread_mutex_lock`/`pthread_mutex_unlock`) stay
//!    `AnalysisStatus::Unknown` (never `Safe`).
//! 4. On the C gateway parallel-race route, a worker accessing a
//!    `guarded_by`-protected payload under a mismatched/unrecognized lock
//!    primitive (`pthread_rwlock_rdlock`) instead of `pthread_mutex_lock` is
//!    refused fail-closed (never `ParallelVerdict::Safe`).
//!
//! Positive controls:
//! 5. Matching `ShareProtocol::CheckedMutex` protocol for `ProtectedResource`
//!    and `OwnedBuffer` under `ShareUnderMutex` delivering `MutexShare` admits
//!    through both `admits_capture` and Arm C's protocol-agreement gate.
//! 6. On the C gateway legacy route, contracted borrowed
//!    `pthread_mutex_lock`/`pthread_mutex_unlock` around a balanced
//!    `q_alloc`/`q_free` certifies `AnalysisStatus::Safe` and passes
//!    certificate recheck.
//! 7. On the C gateway parallel-race route, a matching mutex crossing with
//!    `guarded_by` contract certifies `ParallelVerdict::Safe`.
//!
//! All C fixtures are standalone and strictly LLP64-safe: `__SIZE_TYPE__`
//! for pointer-sized widths, opaque struct typedefs for sync objects, and no
//! hosted headers. Synthetic contracts use `.qv`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::parallel_race::ParallelVerdict;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};
use qcore_core::transfer::{
    AdmittedTransfer, ShareProtocol, TransferKind, TransferMode, TransferRefusal, admits,
    admits_capture, received_kind,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArmCGateOutcome {
    Admitted,
    RefusedProtocolMismatch,
    RefusedByJudgment,
}

/// Exact model of the three-arm protocol-agreement `match` in
/// `lower_declared_share` (`crates/qcore-frontend/src/source_mutex.rs`).
fn arm_c_protocol_gate(res: Result<AdmittedTransfer, TransferRefusal>) -> ArmCGateOutcome {
    match res {
        Ok(AdmittedTransfer::ShareUnderMutex(ShareProtocol::CheckedMutex)) => {
            ArmCGateOutcome::Admitted
        }
        Ok(_) => ArmCGateOutcome::RefusedProtocolMismatch,
        Err(_) => ArmCGateOutcome::RefusedByJudgment,
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent MUTEX-SHARE-CROSS-ARM-C-REVIVAL test: {reason}");
            false
        }
    }
}

const ALLOC_ONLY_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

const MUTEX_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_lock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_unlock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, opaque structs for
// mutex/rwlock objects.
const LEGACY_DECLARATIONS: &str = "\
typedef struct { int state; } q_pthread_mutex_t;
typedef struct { int state; } q_pthread_rwlock_t;

void *q_alloc(__SIZE_TYPE__ n);
void q_free(void *p);
int pthread_mutex_lock(q_pthread_mutex_t *mutex);
int pthread_mutex_unlock(q_pthread_mutex_t *mutex);
int pthread_rwlock_rdlock(q_pthread_rwlock_t *rwlock);
int pthread_rwlock_unlock(q_pthread_rwlock_t *rwlock);
";

fn load_contracts(source: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "mutex_share_cross_arm_c_revival.qv".to_owned(),
        source.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic mutex_share_cross_arm_c_revival.qv contracts load")
}

fn analyze_legacy_entry(
    entry: &str,
    body: &str,
    contracts: &ResourceContracts,
) -> LegacyFunctionSummary {
    let source = format!("{LEGACY_DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
        &format!("entry: {entry}; contracts: the case's own set"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial
            .as_ref()
            .expect("Unknown result carries a partial summary"),
    };
    summary
        .functions
        .get(entry)
        .cloned()
        .unwrap_or_else(|| panic!("no summary row for `{entry}`: {outcome:?}"))
}

fn parallel_contracts_with_worker(worker_qv: &str) -> ParallelContractTable {
    let mut table = builtin_parallel_contracts().expect("builtin parallel contracts");
    let extra = load_parallel_contracts(&BTreeMap::from([(
        "mutex_share_cross_arm_c_revival_worker.qv".to_owned(),
        worker_qv.to_owned(),
    )]))
    .expect("worker parallel contract loads");
    table.extend(extra).expect("merge parallel contracts");
    table
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: Arm C protocol-agreement gate
// ---------------------------------------------------------------------------

#[test]
fn arm_c_gate_refuses_every_non_checked_mutex_protocol_and_transfer_form() {
    for protocol in ShareProtocol::ALL {
        let transfer = AdmittedTransfer::ShareUnderMutex(protocol);
        // `received_kind` inspects only the constructor, never the protocol:
        // a mismatched protocol passes the received-kind check as `MutexShare`
        // and relies on Arm C to refuse it fail-closed.
        assert_eq!(
            received_kind(TransferKind::ProtectedResource, transfer),
            TransferKind::MutexShare,
            "received_kind does not inspect protocol for {protocol:?}"
        );
        if protocol == ShareProtocol::CheckedMutex {
            assert_eq!(
                arm_c_protocol_gate(Ok(transfer)),
                ArmCGateOutcome::Admitted,
                "CheckedMutex must be admitted"
            );
        } else {
            assert_eq!(
                arm_c_protocol_gate(Ok(transfer)),
                ArmCGateOutcome::RefusedProtocolMismatch,
                "non-CheckedMutex protocol {protocol:?} must be refused by Arm C"
            );
        }
    }

    for non_mutex_transfer in [
        AdmittedTransfer::Duplicate,
        AdmittedTransfer::MoveCustody,
        AdmittedTransfer::LendShare(ShareProtocol::CountedReadShares),
        AdmittedTransfer::LendShare(ShareProtocol::CheckedMutex),
        AdmittedTransfer::LendWriteRange(ShareProtocol::DisjointWriteLeases),
        AdmittedTransfer::LendWriteRange(ShareProtocol::CheckedMutex),
    ] {
        assert_eq!(
            arm_c_protocol_gate(Ok(non_mutex_transfer)),
            ArmCGateOutcome::RefusedProtocolMismatch,
            "non-ShareUnderMutex transfer {non_mutex_transfer:?} must be refused by Arm C"
        );
    }

    assert_eq!(
        arm_c_protocol_gate(Err(TransferRefusal::ProtocolUnavailable(
            ShareProtocol::CountedReadShares
        ))),
        ArmCGateOutcome::RefusedByJudgment
    );
}

#[test]
fn mismatched_sharing_protocols_refuse_fail_closed_in_transfer_judgment() {
    // A mutex-protected payload cannot be downgraded to read-share or write-lease.
    assert_eq!(
        admits(TransferKind::ProtectedResource, TransferMode::Lend),
        Err(TransferRefusal::ProtocolUnavailable(
            ShareProtocol::CheckedMutex
        ))
    );
    assert_eq!(
        admits(TransferKind::ProtectedResource, TransferMode::LendWrite),
        Err(TransferRefusal::ProtocolUnavailable(
            ShareProtocol::CheckedMutex
        ))
    );

    // A read-share-only kind (`StackLocal`) cannot cross under `ShareUnderMutex`.
    assert_eq!(
        admits(TransferKind::StackLocal, TransferMode::ShareUnderMutex),
        Err(TransferRefusal::ProtocolUnavailable(
            ShareProtocol::CountedReadShares
        ))
    );

    // Wrong receiver kind for a mutex share crossing is refused fail-closed.
    for wrong_receiver in [
        TransferKind::ReadLoan,
        TransferKind::WriteLease,
        TransferKind::OwnedBuffer,
        TransferKind::ProtectedResource,
        TransferKind::Unmodeled,
    ] {
        assert_eq!(
            admits_capture(
                TransferKind::ProtectedResource,
                TransferMode::ShareUnderMutex,
                wrong_receiver,
            ),
            Err(TransferRefusal::ReceivedKindMismatch),
            "receiver kind {wrong_receiver:?} must be refused for mutex share crossing"
        );
    }

    // Current-vocabulary Arm C invariant: across every TransferKind, the
    // protocol residue for `ShareUnderMutex` is empty and only
    // `[OwnedBuffer, ProtectedResource]` admit.
    let mut admitted_kinds = Vec::new();
    for kind in TransferKind::ALL {
        let res = admits_capture(
            kind,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        );
        let outcome = arm_c_protocol_gate(res);
        assert_ne!(
            outcome,
            ArmCGateOutcome::RefusedProtocolMismatch,
            "current judgment must not produce a non-CheckedMutex Ok for {kind:?}: {res:?}"
        );
        if outcome == ArmCGateOutcome::Admitted {
            admitted_kinds.push(kind);
        }
    }
    assert_eq!(
        admitted_kinds,
        vec![TransferKind::OwnedBuffer, TransferKind::ProtectedResource]
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: C gateway sync crossing boundary
// ---------------------------------------------------------------------------

#[test]
fn gateway_c_uncontracted_non_mutex_and_mutex_sync_crossings_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(ALLOC_ONLY_CONTRACTS_QV);
    for (callee, body) in [
        (
            "pthread_rwlock_rdlock",
            "void subject(q_pthread_rwlock_t *rw) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 (void) pthread_rwlock_rdlock(rw);\n\
                 (void) pthread_rwlock_unlock(rw);\n\
                 q_free(p);\n\
             }",
        ),
        (
            "pthread_mutex_lock",
            "void subject(q_pthread_mutex_t *m) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 (void) pthread_mutex_lock(m);\n\
                 (void) pthread_mutex_unlock(m);\n\
                 q_free(p);\n\
             }",
        ),
    ] {
        let row = analyze_legacy_entry("subject", body, &contracts);
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{callee}: uncontracted sync crossing must stay Unknown: {:?}",
            row.diagnostics
        );
        assert!(
            row.diagnostics.iter().any(|diagnostic| matches!(
                &diagnostic.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains(callee)
            )),
            "{callee}: expected Unsupported diagnostic naming `{callee}`, got {:?}",
            row.diagnostics
        );
    }
}

#[test]
fn gateway_parallel_mismatched_non_mutex_lock_protocol_is_refused_fail_closed() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_rwlock_mismatch(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.payload, #ctx.lock;
};
"#,
    );
    // LLP64-safe standalone C fixture: worker attempts to guard a
    // mutex-protected payload with `pthread_rwlock_rdlock` (non-mutex
    // protocol) instead of `pthread_mutex_lock`.
    let c_src = r#"
typedef __SIZE_TYPE__ q_size_t;

struct mutex_box {
    int lock;
    int payload;
};

int pthread_rwlock_rdlock(int *rw);
int pthread_rwlock_unlock(int *rw);

void *worker_rwlock_mismatch(void *arg) {
    struct mutex_box *ctx = arg;
    pthread_rwlock_rdlock(&ctx->lock);
    ctx->payload = ctx->payload + 1;
    pthread_rwlock_unlock(&ctx->lock);
    return 0;
}

int run_parent(struct mutex_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_rwlock_mismatch, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(
        &[("rwlock_protocol_mismatch.c".into(), c_src.into())],
        &contracts,
    );
    assert_ne!(
        report.verdict,
        ParallelVerdict::Safe,
        "mismatched non-mutex lock protocol (rwlock) must never certify Safe: {:?}",
        report.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 3. Positive controls: matching CheckedMutex protocol & contracted crossing
// ---------------------------------------------------------------------------

#[test]
fn matching_checked_mutex_protocol_admits_via_arm_c_gate_and_transfer_judgment() {
    assert_eq!(
        ShareProtocol::CheckedMutex.requested_by(),
        TransferMode::ShareUnderMutex
    );

    for kind in [TransferKind::ProtectedResource, TransferKind::OwnedBuffer] {
        let res = admits_capture(
            kind,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        );
        assert_eq!(
            res,
            Ok(AdmittedTransfer::ShareUnderMutex(
                ShareProtocol::CheckedMutex
            )),
            "{kind:?} must admit under ShareProtocol::CheckedMutex"
        );
        assert_eq!(
            arm_c_protocol_gate(res),
            ArmCGateOutcome::Admitted,
            "{kind:?} must pass Arm C's protocol-agreement gate"
        );
    }
}

#[test]
fn gateway_c_balanced_contracted_mutex_crossing_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(MUTEX_CONTRACTS_QV);
    let body = "\
void subject(q_pthread_mutex_t *m) {
    char *p = q_alloc(32);
    if (!p) return;
    (void) pthread_mutex_lock(m);
    (void) pthread_mutex_unlock(m);
    q_free(p);
}";
    let row = analyze_legacy_entry("subject", body, &contracts);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "balanced contracted mutex crossing must certify Safe: {:?}",
        row.diagnostics
    );
}

#[test]
fn gateway_parallel_matching_mutex_crossing_is_safe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_matching_mutex(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.payload, #ctx.lock;
};
"#,
    );
    // LLP64-safe standalone C fixture: both parent and worker use matching
    // `pthread_mutex_lock` / `pthread_mutex_unlock` on `&ctx->lock`.
    let c_src = r#"
typedef __SIZE_TYPE__ q_size_t;

struct mutex_box {
    int lock;
    int payload;
};

void *worker_matching_mutex(void *arg) {
    struct mutex_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_parent(struct mutex_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_matching_mutex, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(
        &[("matching_mutex_crossing.c".into(), c_src.into())],
        &contracts,
    );
    assert_eq!(
        report.verdict,
        ParallelVerdict::Safe,
        "matching mutex crossing must certify Safe: {:?}",
        report.diagnostics
    );
    assert!(report.worker_entries.contains("worker_matching_mutex"));
}

/// Every case above, replayed and pinned by
/// `locks/mutex_share_cross_arm_c_revival.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "mutex_share_cross_arm_c_revival",
        "per-case",
        "mutex_share_cross_arm_c_revival",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "mutex_share_cross_arm_c_revival.qv",
                ALLOC_ONLY_CONTRACTS_QV,
            ),
            (
                "mutex_share_cross_arm_c_revival.mutex_contracts_qv.qv",
                MUTEX_CONTRACTS_QV,
            ),
        ]),
        &[
            (
                "arm_c_gate_refuses_every_non_checked_mutex_protocol_and_transfer_form",
                arm_c_gate_refuses_every_non_checked_mutex_protocol_and_transfer_form as fn(),
            ),
            (
                "mismatched_sharing_protocols_refuse_fail_closed_in_transfer_judgment",
                mismatched_sharing_protocols_refuse_fail_closed_in_transfer_judgment as fn(),
            ),
            (
                "gateway_c_uncontracted_non_mutex_and_mutex_sync_crossings_stay_unknown",
                gateway_c_uncontracted_non_mutex_and_mutex_sync_crossings_stay_unknown as fn(),
            ),
            (
                "gateway_parallel_mismatched_non_mutex_lock_protocol_is_refused_fail_closed",
                gateway_parallel_mismatched_non_mutex_lock_protocol_is_refused_fail_closed
                    as fn(),
            ),
            (
                "matching_checked_mutex_protocol_admits_via_arm_c_gate_and_transfer_judgment",
                matching_checked_mutex_protocol_admits_via_arm_c_gate_and_transfer_judgment
                    as fn(),
            ),
            (
                "gateway_c_balanced_contracted_mutex_crossing_certifies_safe",
                gateway_c_balanced_contracted_mutex_crossing_certifies_safe as fn(),
            ),
            (
                "gateway_parallel_matching_mutex_crossing_is_safe",
                gateway_parallel_matching_mutex_crossing_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/mutex_share_cross_arm_c_revival.verdicts.lock"
    ));
}
