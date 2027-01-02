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

//! Card `MUTEX-SHARE-CROSS-UNMODELED-PLACE-UNMEASURED` conformance tests.
//!
//! Verifies the fail-closed conformance boundary when an unmodeled place
//! (`TransferKind::Unmodeled`, or an unmodeled C place expression at a declared
//! mutex crossing) reaches a declared mutex share crossing:
//!
//! - Negative fail-closed controls:
//!   1. `TransferKind::Unmodeled` has class `Never(UnmodeledType)` and is
//!      refused under every `TransferMode`.
//!   2. `TransferKind::Unmodeled` at `TransferMode::ShareUnderMutex` refuses
//!      every received `TransferKind` with
//!      `KindNotTransferable(UnmodeledType)`.
//!   3. Every `DeclaredTypeTag` that maps to `TransferKind::Unmodeled` refuses
//!      a mutex-share crossing fail-closed.
//!   4. Aggregate captures containing `TransferKind::Unmodeled` at
//!      `ShareUnderMutex` refuse fail-closed.
//!   5. Gateway C parallel-race analysis returns `ParallelVerdict::Unknown`
//!      (never `Safe`) when a worker reaches an unmodeled place (indexed,
//!      casted, or pointer-arithmetic access) across a declared mutex crossing.
//! - Positive controls:
//!   6. Modeled `TransferKind::ProtectedResource` admits `ShareUnderMutex`
//!   under `ShareProtocol::CheckedMutex`, contrasting with the other two
//!   kinds fed by `lower_declared_share` (`MutexGeneration` and `Unmodeled`).
//!   7. Gateway C parallel-race analysis returns `ParallelVerdict::Safe` for
//!   the matching modeled place (`ctx->payload` guarded by `&ctx->lock`).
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
use qcore_core::transfer::{
    AdmittedTransfer, AggregateRefusal, DeclaredTypeTag, NotTransferable, ShareProtocol,
    TransferClass, TransferKind, TransferMode, TransferRefusal, admits, admits_aggregate,
    admits_aggregate_capture, admits_capture, of_declared_type, transferable,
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

fn parallel_contracts_with_worker(worker_qv: &str) -> ParallelContractTable {
    let mut table = builtin_parallel_contracts().expect("builtin parallel contracts");
    let extra = load_parallel_contracts(&BTreeMap::from([(
        "mutex_share_cross_unmodeled_worker.qv".to_owned(),
        worker_qv.to_owned(),
    )]))
    .expect("worker parallel contract loads");
    table.extend(extra).expect("merge parallel contracts");
    table
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: TransferKind::Unmodeled at crossings
// ---------------------------------------------------------------------------

#[test]
fn unmodeled_place_is_never_transferable_and_refused_under_all_modes() {
    assert_eq!(
        transferable(TransferKind::Unmodeled),
        TransferClass::Never(NotTransferable::UnmodeledType),
        "TransferKind::Unmodeled must classify as Never(UnmodeledType)"
    );

    for mode in TransferMode::ALL {
        let expected = match mode {
            TransferMode::Write => TransferRefusal::WriteCaptureUnimplemented,
            _ => TransferRefusal::KindNotTransferable(NotTransferable::UnmodeledType),
        };
        assert_eq!(
            admits(TransferKind::Unmodeled, mode),
            Err(expected),
            "TransferKind::Unmodeled must fail closed under {mode:?}"
        );
    }
}

#[test]
fn unmodeled_place_at_declared_mutex_share_crossing_refuses_every_received_kind() {
    for received in TransferKind::ALL {
        assert_eq!(
            admits_capture(
                TransferKind::Unmodeled,
                TransferMode::ShareUnderMutex,
                received,
            ),
            Err(TransferRefusal::KindNotTransferable(
                NotTransferable::UnmodeledType
            )),
            "TransferKind::Unmodeled at ShareUnderMutex must refuse received kind {received:?}"
        );
    }
}

#[test]
fn every_unmodeled_declared_type_tag_refuses_mutex_share_crossing() {
    let mut unmodeled_count = 0usize;
    for tag in DeclaredTypeTag::ALL {
        let kind = of_declared_type(tag);
        if kind == TransferKind::Unmodeled {
            unmodeled_count += 1;
            assert_eq!(
                admits_capture(
                    kind,
                    TransferMode::ShareUnderMutex,
                    TransferKind::MutexShare
                ),
                Err(TransferRefusal::KindNotTransferable(
                    NotTransferable::UnmodeledType
                )),
                "unmodeled declared tag {tag:?} must fail closed at ShareUnderMutex"
            );
        }
    }
    assert_eq!(
        unmodeled_count, 12,
        "non-vacuity: 12 declared type tags lower to TransferKind::Unmodeled"
    );
}

#[test]
fn aggregate_with_unmodeled_place_at_mutex_share_crossing_is_refused() {
    assert_eq!(
        admits_aggregate(&[TransferKind::Unmodeled], TransferMode::ShareUnderMutex),
        Err(AggregateRefusal::NoWholeRecordProtocol),
        "single-leaf unmodeled aggregate must fail closed at ShareUnderMutex"
    );
    assert_eq!(
        admits_aggregate_capture(
            &"UnmodeledRecord",
            &[TransferKind::ProtectedResource, TransferKind::Unmodeled],
            TransferMode::ShareUnderMutex,
            &"UnmodeledRecord",
        ),
        Err(AggregateRefusal::NoWholeRecordProtocol),
        "mixed modeled+unmodeled aggregate capture must fail closed at ShareUnderMutex"
    );
}

#[test]
fn gateway_parallel_unmodeled_places_at_mutex_crossing_stay_non_safe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_unmodeled_place(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.payload, #ctx.lock;
};
"#,
    );

    let unmodeled_bodies = [
        ("indexed_place.c", "ctx[0].payload = ctx[0].payload + 1;"),
        ("ptr_arith_place.c", "(ctx + 1)->payload = 1;"),
    ];

    for (unit_name, worker_access) in unmodeled_bodies {
        // LLP64-safe standalone C fixture: uses `__SIZE_TYPE__`, no plain `long`, no `typedef enum`.
        let c_src = format!(
            r#"
typedef __SIZE_TYPE__ size_t;

struct unmodeled_box {{
    int lock;
    int payload;
}};

void *worker_unmodeled_place(void *arg) {{
    struct unmodeled_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    {worker_access}
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}}

int run_parent(struct unmodeled_box *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_unmodeled_place, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}}
"#
        );

        let report = analyze_c_units_parallel(&[(unit_name.to_owned(), c_src)], &contracts);
        assert_ne!(
            report.verdict,
            ParallelVerdict::Safe,
            "unmodeled place `{worker_access}` must never be reported Safe"
        );
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unknown,
            "unmodeled place `{worker_access}` must fail closed as Unknown: {:?}",
            report.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Positive controls: modeled place at declared mutex share crossing
// ---------------------------------------------------------------------------

#[test]
fn modeled_protected_resource_at_declared_mutex_share_crossing_succeeds() {
    assert_eq!(
        admits(
            TransferKind::ProtectedResource,
            TransferMode::ShareUnderMutex,
        ),
        Ok(AdmittedTransfer::ShareUnderMutex(
            ShareProtocol::CheckedMutex
        )),
        "modeled ProtectedResource must admit ShareUnderMutex under CheckedMutex"
    );

    // The three kinds fed by `lower_declared_share`: only ProtectedResource
    // admits, while MutexGeneration and Unmodeled both refuse fail-closed.
    let fed_results = [
        (
            TransferKind::ProtectedResource,
            Ok(AdmittedTransfer::ShareUnderMutex(
                ShareProtocol::CheckedMutex,
            )),
        ),
        (
            TransferKind::MutexGeneration,
            Err(TransferRefusal::KindNotTransferable(
                NotTransferable::NotAValue,
            )),
        ),
        (
            TransferKind::Unmodeled,
            Err(TransferRefusal::KindNotTransferable(
                NotTransferable::UnmodeledType,
            )),
        ),
    ];

    for (kind, expected) in fed_results {
        assert_eq!(
            admits_capture(
                kind,
                TransferMode::ShareUnderMutex,
                TransferKind::MutexShare
            ),
            expected,
            "unexpected declared-crossing judgment for {kind:?}"
        );
    }
}

#[test]
fn gateway_parallel_modeled_place_at_declared_mutex_crossing_is_safe() {
    let contracts = parallel_contracts_with_worker(
        r#"
module contract;
#import std.contract.parallel;

extern fn worker_modeled_place(ctx: ptr<mut, u8>) -> ptr<mut, u8>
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

struct modeled_box {
    int lock;
    int payload;
};

void *worker_modeled_place(void *arg) {
    struct modeled_box *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_parent(struct modeled_box *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_modeled_place, ctx);
    pthread_mutex_lock(&ctx->lock);
    ctx->payload = ctx->payload + 2;
    pthread_mutex_unlock(&ctx->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;

    let report = analyze_c_units_parallel(&[("modeled_place.c".into(), c_src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Safe,
        "modeled place at declared mutex crossing must be Safe: {:?}",
        report.diagnostics
    );
    assert!(report.worker_entries.contains("worker_modeled_place"));
}

/// Every case above, replayed and pinned by
/// `locks/mutex_share_cross_unmodeled_place.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "mutex_share_cross_unmodeled_place",
        "per-case",
        "mutex_share_cross_unmodeled_place",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "unmodeled_place_is_never_transferable_and_refused_under_all_modes",
                unmodeled_place_is_never_transferable_and_refused_under_all_modes as fn(),
            ),
            (
                "unmodeled_place_at_declared_mutex_share_crossing_refuses_every_received_kind",
                unmodeled_place_at_declared_mutex_share_crossing_refuses_every_received_kind
                    as fn(),
            ),
            (
                "every_unmodeled_declared_type_tag_refuses_mutex_share_crossing",
                every_unmodeled_declared_type_tag_refuses_mutex_share_crossing as fn(),
            ),
            (
                "aggregate_with_unmodeled_place_at_mutex_share_crossing_is_refused",
                aggregate_with_unmodeled_place_at_mutex_share_crossing_is_refused as fn(),
            ),
            (
                "gateway_parallel_unmodeled_places_at_mutex_crossing_stay_non_safe",
                gateway_parallel_unmodeled_places_at_mutex_crossing_stay_non_safe as fn(),
            ),
            (
                "modeled_protected_resource_at_declared_mutex_share_crossing_succeeds",
                modeled_protected_resource_at_declared_mutex_share_crossing_succeeds as fn(),
            ),
            (
                "gateway_parallel_modeled_place_at_declared_mutex_crossing_is_safe",
                gateway_parallel_modeled_place_at_declared_mutex_crossing_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/mutex_share_cross_unmodeled_place.verdicts.lock"
    ));
}
