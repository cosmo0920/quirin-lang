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

//! Card `CT10-TASK-FAILURE-LIFETIME` conformance tests.
//!
//! Verifies fail-closed enforcement across both the bit-field concurrency
//! boundary (`c.parallel.race.v1` and `DisjointFootprintsV1`) and the
//! spawn-failure / unjoined-sibling lifetime boundary (`c.parallel.race.v1`
//! and C11 gateway `legacy_c`):
//!
//! - Negative fail-closed controls:
//!   1. Unsynchronized concurrent writes to adjacent bit-fields in the same
//!      storage unit (`unsigned int a : 3; unsigned int b : 5;`) refuse as
//!      `ParallelVerdict::Unsafe` (never `Safe`).
//!   2. Second `pthread_create` failure branch that skips `pthread_join` of
//!      the already-live first worker and frees the shared context refuses as
//!      `ParallelVerdict::Unsafe`.
//!   3. `pthread_create` success branch (`if (r1 == 0)` / `if (!r1)`) that
//!      frees the shared context without joining keeps the worker live and
//!      refuses as `ParallelVerdict::Unsafe`.
//!   4. `DisjointFootprintsV1` refuses two `FieldStorage::BitfieldUnit` fields
//!      in the same storage unit with `FootprintDiagnostic::SharedBitfieldUnit`
//!      (`Q661`).
//!   5. C11 gateway: a failed `pthread_create` branch that skips `join` and
//!      leaks the heap payload stays non-`Safe` (`Unsafe` with `Leak`).
//!   6. C11 gateway: a failed `pthread_create` branch that double-releases the
//!      heap payload stays non-`Safe` (`Unsafe` with `DoubleRelease`).
//!   7. C11 gateway: an uncontracted `pthread_create` stays fail-closed
//!      (`Unknown`, never `Safe`).
//! - Positive controls:
//!   8. Adjacent bit-fields in the same storage unit synchronized under a
//!   common mutex, with clean second-spawn failure recovery joining the
//!   live first sibling before `free`, certify `ParallelVerdict::Safe`.
//!   9. Concurrent writes to bit-fields in distinct storage units (separated by
//!   zero-width `: 0` or a non-bitfield member) certify `ParallelVerdict::Safe`.
//!  10. `DisjointFootprintsV1` admits bit-fields in distinct storage units with
//!      disjoint byte ranges and passes independent certificate recheck.
//!  11. C11 gateway: contracted `pthread_create` + `pthread_join` releasing the
//!      payload on the spawn-failure branch and joining + releasing on the
//!      success branch certifies `Safe` and passes independent recheck.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of `size_t` / plain `long`, `unsigned long long` for thread handles,
//! no `typedef enum`, and no hosted `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::parallel_race::ParallelVerdict;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_contract::parallel_contract::builtin_parallel_contracts;
use qcore_core::disjoint_footprint::{
    ElementShape, FieldLayout, FieldStorage, FootprintDiagnostic, FootprintEvent, FootprintProgram,
    LayoutContract, check_disjoint_footprint_program, recheck_disjoint_footprint_certificate,
};

/// Analyzes the units, and reports the case to the lock replay.
fn analyze_c_units_parallel(
    units: &[(String, String)],
    contracts: &qcore_contract::parallel_contract::ParallelContractTable,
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

// ---------------------------------------------------------------------------
// 1. `c.parallel.race.v1`: bit-field concurrency & spawn-failure controls
// ---------------------------------------------------------------------------

#[test]
fn unsynchronized_same_unit_bitfield_writes_are_unsafe() {
    let contracts = builtin_parallel_contracts().expect("builtin parallel contracts load");
    let src = r#"
struct flags {
    unsigned int a : 3;
    unsigned int b : 5;
};
void *worker_a(void *arg) {
    struct flags *ctx = arg;
    ctx->a = 1;
    return 0;
}
void *worker_b(void *arg) {
    struct flags *ctx = arg;
    ctx->b = 2;
    return 0;
}
int run_same_unit_race(struct flags *ctx) {
    pthread_t t1;
    pthread_t t2;
    if (pthread_create(&t1, 0, worker_a, ctx) != 0) {
        return -1;
    }
    if (pthread_create(&t2, 0, worker_b, ctx) != 0) {
        pthread_join(t1, 0);
        return -1;
    }
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    return 0;
}
"#;
    let report = analyze_c_units_parallel(&[("ct10_bf_race.c".into(), src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Unsafe,
        "unsynchronized concurrent writes to adjacent bit-fields in the same storage unit must be Unsafe, got {:?}",
        report
    );
}

#[test]
fn second_spawn_failure_without_joining_first_sibling_is_unsafe() {
    let contracts = builtin_parallel_contracts().expect("builtin parallel contracts load");
    let src = r#"
struct flags {
    unsigned int a : 3;
    unsigned int : 0;
    unsigned int b : 5;
};
void *worker_a(void *arg) {
    struct flags *ctx = arg;
    ctx->a = 1;
    return 0;
}
void *worker_b(void *arg) {
    struct flags *ctx = arg;
    ctx->b = 2;
    return 0;
}
int run_second_spawn_unjoined(struct flags *ctx) {
    pthread_t t1;
    pthread_t t2;
    int r1 = pthread_create(&t1, 0, worker_a, ctx);
    if (r1 != 0) {
        free(ctx);
        return -1;
    }
    int r2 = pthread_create(&t2, 0, worker_b, ctx);
    if (r2 != 0) {
        /* Forgot to join t1 before releasing ctx! */
        free(ctx);
        return -1;
    }
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    free(ctx);
    return 0;
}
"#;
    let report = analyze_c_units_parallel(&[("ct10_unjoined.c".into(), src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Unsafe,
        "freeing shared context on second-spawn failure without joining live first sibling must be Unsafe, got {:?}",
        report
    );
}

#[test]
fn pthread_create_zero_success_branch_keeps_worker_live() {
    let contracts = builtin_parallel_contracts().expect("builtin parallel contracts load");
    for cond in ["r1 == 0", "!r1"] {
        let src = format!(
            r#"
struct flags {{
    unsigned int a : 3;
    unsigned int : 0;
    unsigned int b : 5;
}};
void *worker_a(void *arg) {{
    struct flags *ctx = arg;
    ctx->a = 1;
    return 0;
}}
int run_success_branch_uaf(struct flags *ctx) {{
    pthread_t t1;
    int r1 = pthread_create(&t1, 0, worker_a, ctx);
    if ({cond}) {{
        /* pthread_create SUCCEEDED: worker_a is live, so free(ctx) is a UAF! */
        free(ctx);
        return 0;
    }}
    free(ctx);
    return -1;
}}
"#
        );
        let report = analyze_c_units_parallel(&[("ct10_zero_ok.c".into(), src)], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "if ({cond}) is the pthread_create success arm and must keep worker_a live (Unsafe), got {:?}",
            report
        );
    }
}

#[test]
fn synchronized_same_unit_bitfield_writes_with_clean_failure_recovery_are_safe() {
    let contracts = builtin_parallel_contracts().expect("builtin parallel contracts load");
    let src = r#"
struct flags {
    pthread_mutex_t mu;
    unsigned int a : 3;
    unsigned int b : 5;
};
void *worker_a(void *arg) {
    struct flags *ctx = arg;
    pthread_mutex_lock(&ctx->mu);
    ctx->a = 1;
    pthread_mutex_unlock(&ctx->mu);
    return 0;
}
void *worker_b(void *arg) {
    struct flags *ctx = arg;
    pthread_mutex_lock(&ctx->mu);
    ctx->b = 2;
    pthread_mutex_unlock(&ctx->mu);
    return 0;
}
int run_synchronized_clean(struct flags *ctx) {
    pthread_t t1;
    pthread_t t2;
    int r1 = pthread_create(&t1, 0, worker_a, ctx);
    if (r1 != 0) {
        free(ctx);
        return -1;
    }
    int r2 = pthread_create(&t2, 0, worker_b, ctx);
    if (r2 != 0) {
        pthread_join(t1, 0);
        free(ctx);
        return -1;
    }
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    free(ctx);
    return 0;
}
"#;
    let report = analyze_c_units_parallel(&[("ct10_sync_ok.c".into(), src.into())], &contracts);
    assert_eq!(
        report.verdict,
        ParallelVerdict::Safe,
        "mutex-synchronized same-unit bit-fields with joined failure recovery must be Safe, got {:?}",
        report
    );
}

#[test]
fn distinct_storage_unit_bitfield_writes_are_safe() {
    let contracts = builtin_parallel_contracts().expect("builtin parallel contracts load");
    for separator in ["unsigned int : 0;", "int sep;"] {
        let src = format!(
            r#"
struct flags {{
    unsigned int a : 3;
    {separator}
    unsigned int b : 5;
}};
void *worker_a(void *arg) {{
    struct flags *ctx = arg;
    ctx->a = 1;
    return 0;
}}
void *worker_b(void *arg) {{
    struct flags *ctx = arg;
    ctx->b = 2;
    return 0;
}}
int run_distinct_units(struct flags *ctx) {{
    pthread_t t1;
    pthread_t t2;
    int r1 = pthread_create(&t1, 0, worker_a, ctx);
    if (r1 != 0) {{
        free(ctx);
        return -1;
    }}
    int r2 = pthread_create(&t2, 0, worker_b, ctx);
    if (r2 != 0) {{
        pthread_join(t1, 0);
        free(ctx);
        return -1;
    }}
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    free(ctx);
    return 0;
}}
"#
        );
        let report = analyze_c_units_parallel(&[("ct10_distinct.c".into(), src)], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "bit-fields separated by `{separator}` occupy distinct storage units and must be Safe, got {:?}",
            report
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Core `DisjointFootprintsV1` bit-field storage-unit controls
// ---------------------------------------------------------------------------

fn bitfield_footprint_program(right_unit: u32, right_byte_offset: u32) -> FootprintProgram {
    FootprintProgram {
        layout_contracts: vec![LayoutContract {
            record: 0,
            size: 8,
            fields: vec![
                FieldLayout {
                    field: 0,
                    byte_offset: 0,
                    byte_size: 4,
                    storage: FieldStorage::BitfieldUnit {
                        unit: 0,
                        bit_offset: 0,
                        bit_width: 3,
                    },
                },
                FieldLayout {
                    field: 1,
                    byte_offset: right_byte_offset,
                    byte_size: 4,
                    storage: FieldStorage::BitfieldUnit {
                        unit: right_unit,
                        bit_offset: if right_unit == 0 { 3 } else { 0 },
                        bit_width: 5,
                    },
                },
            ],
        }],
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Record { record: 0 },
                count: 1,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 1,
                declared_bytes: None,
            },
            FootprintEvent::DeriveField {
                handle: 20,
                base: 10,
                field: 0,
            },
            FootprintEvent::DeriveField {
                handle: 21,
                base: 10,
                field: 1,
            },
            FootprintEvent::AssertDisjoint {
                left: 20,
                right: 21,
            },
        ],
    }
}

#[test]
fn core_disjoint_footprint_refuses_same_unit_and_admits_distinct_units() {
    let same_unit = bitfield_footprint_program(0, 0);
    let errors = check_disjoint_footprint_program(&same_unit)
        .expect_err("adjacent bit-fields in the same storage unit must fail disjointness");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code(), "Q661");
    assert!(matches!(
        errors[0],
        FootprintDiagnostic::SharedBitfieldUnit { unit: 0, .. }
    ));

    let distinct_units = bitfield_footprint_program(1, 4);
    let cert = check_disjoint_footprint_program(&distinct_units)
        .expect("bit-fields in distinct storage units with disjoint bytes must be admitted");
    recheck_disjoint_footprint_certificate(&distinct_units, &cert)
        .expect("distinct storage unit footprint certificate must pass independent recheck");
}

// ---------------------------------------------------------------------------
// 3. C11 gateway (`legacy_c`) spawn-failure payload custody controls
// ---------------------------------------------------------------------------

const ALLOC_AND_FREE_QV: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

const PTHREAD_CONTRACTS_QV: &str = "\
module contract;\n\
extern fn pthread_create(tid: ptr<mut, u8>, attr: ptr<const, u8>, entry: ptr<const, u8>, arg: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(tid);\n\
    ensures normal resource_borrowed(attr);\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_borrowed(arg);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn pthread_join(tid: u64, retval: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(tid);\n\
    ensures normal resource_borrowed(retval);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe C prelude: `__SIZE_TYPE__` for `size_t`, `unsigned long long` for `u64` thread handle.
const C_PRELUDE: &str = "\
typedef __SIZE_TYPE__ qcore_size_t;\n\
typedef unsigned long long qcore_tid_t;\n\
unsigned char *q_alloc(qcore_size_t n);\n\
void q_free(unsigned char *p);\n\
int pthread_create(qcore_tid_t *tid, const unsigned char *attr, const unsigned char *entry, unsigned char *arg);\n\
int pthread_join(qcore_tid_t tid, unsigned char *retval);\n";

fn load_gateway_contracts(include_pthread: bool) -> ResourceContracts {
    let mut sources = BTreeMap::from([(
        "ct10_alloc_free.qv".to_owned(),
        ALLOC_AND_FREE_QV.to_owned(),
    )]);
    if include_pthread {
        sources.insert(
            "ct10_pthread.qv".to_owned(),
            PTHREAD_CONTRACTS_QV.to_owned(),
        );
    }
    load_resource_contract_sources(&sources).expect("CT10 gateway contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CT10-TASK-FAILURE-LIFETIME test: {reason}");
            false
        }
    }
}

fn analyze_c11_fixture(
    contracts: &ResourceContracts,
    entry: &str,
    body: &str,
) -> UnrestrictedLegacyResult {
    let source = format!("{C_PRELUDE}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
        &format!("entry: {entry}; contracts: the case's own set"),
    )
    .expect("gateway analysis returns a verdict")
}

#[test]
fn c_spawn_failure_branch_leaking_payload_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_gateway_contracts(true);
    let result = analyze_c11_fixture(
        &contracts,
        "spawn_fail_leak",
        "
int spawn_fail_leak(const unsigned char *entry) {
    unsigned char *payload = q_alloc(16);
    if (!payload) {
        return -1;
    }
    qcore_tid_t tid = 0;
    int rc = pthread_create(&tid, 0, entry, payload);
    if (rc != 0) {
        /* Failed spawn skips join and leaks payload. */
        return -1;
    }
    pthread_join(tid, 0);
    q_free(payload);
    return 0;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(_) => {
            panic!("failed spawn branch leaking payload must NEVER certify Safe")
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let row = &summary.functions["spawn_fail_leak"];
            assert!(
                row.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
                "expected Leak diagnostic on spawn-failure branch, got {:?}",
                row.diagnostics
            );
        }
        UnrestrictedLegacyResult::Unknown { .. } => {}
    }
}

#[test]
fn c_spawn_failure_branch_double_releasing_payload_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_gateway_contracts(true);
    let result = analyze_c11_fixture(
        &contracts,
        "spawn_fail_double_free",
        "
int spawn_fail_double_free(const unsigned char *entry) {
    unsigned char *payload = q_alloc(16);
    if (!payload) {
        return -1;
    }
    qcore_tid_t tid = 0;
    int rc = pthread_create(&tid, 0, entry, payload);
    if (rc != 0) {
        q_free(payload);
        /* Missing return: falls through to second q_free(payload). */
    } else {
        pthread_join(tid, 0);
    }
    q_free(payload);
    return rc;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(_) => {
            panic!("failed spawn branch double-releasing payload must NEVER certify Safe")
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let row = &summary.functions["spawn_fail_double_free"];
            assert!(
                row.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
                "expected DoubleRelease diagnostic on spawn-failure branch, got {:?}",
                row.diagnostics
            );
        }
        UnrestrictedLegacyResult::Unknown { .. } => {}
    }
}

#[test]
fn c_uncontracted_pthread_create_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_gateway_contracts(false);
    let result = analyze_c11_fixture(
        &contracts,
        "spawn_uncontracted",
        "
int spawn_uncontracted(const unsigned char *entry) {
    unsigned char *payload = q_alloc(16);
    if (!payload) {
        return -1;
    }
    qcore_tid_t tid = 0;
    int rc = pthread_create(&tid, 0, entry, payload);
    if (rc != 0) {
        q_free(payload);
        return -1;
    }
    pthread_join(tid, 0);
    q_free(payload);
    return 0;
}
",
    );

    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "uncontracted pthread_create must fail closed to Unknown, got {result:?}"
    );
}

#[test]
fn c_spawn_failure_clean_release_and_success_join_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_gateway_contracts(true);
    let result = analyze_c11_fixture(
        &contracts,
        "spawn_clean_lifecycle",
        "
int spawn_clean_lifecycle(const unsigned char *entry) {
    unsigned char *payload = q_alloc(16);
    if (!payload) {
        return -1;
    }
    qcore_tid_t tid = 0;
    int rc = pthread_create(&tid, 0, entry, payload);
    if (rc != 0) {
        q_free(payload);
        return -1;
    }
    pthread_join(tid, 0);
    q_free(payload);
    return 0;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate).expect(
                "Safe certificate for clean spawn/join/failure lifecycle must pass recheck",
            );
        }
        other => panic!(
            "clean spawn-failure release + success join/release must certify Safe, got {other:?}"
        ),
    }
}

/// Every case above, replayed and pinned by
/// `locks/ct10_task_failure_lifetime.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ct10_task_failure_lifetime",
        "per-case",
        "ct10_task_failure_lifetime",
        &verdict_lock::canonical_contracts_sha256(&[
            ("ct10_alloc_free.qv", ALLOC_AND_FREE_QV),
            ("ct10_pthread.qv", PTHREAD_CONTRACTS_QV),
        ]),
        &[
            (
                "unsynchronized_same_unit_bitfield_writes_are_unsafe",
                unsynchronized_same_unit_bitfield_writes_are_unsafe as fn(),
            ),
            (
                "second_spawn_failure_without_joining_first_sibling_is_unsafe",
                second_spawn_failure_without_joining_first_sibling_is_unsafe as fn(),
            ),
            (
                "pthread_create_zero_success_branch_keeps_worker_live",
                pthread_create_zero_success_branch_keeps_worker_live as fn(),
            ),
            (
                "synchronized_same_unit_bitfield_writes_with_clean_failure_recovery_are_safe",
                synchronized_same_unit_bitfield_writes_with_clean_failure_recovery_are_safe
                    as fn(),
            ),
            (
                "distinct_storage_unit_bitfield_writes_are_safe",
                distinct_storage_unit_bitfield_writes_are_safe as fn(),
            ),
            (
                "core_disjoint_footprint_refuses_same_unit_and_admits_distinct_units",
                core_disjoint_footprint_refuses_same_unit_and_admits_distinct_units as fn(),
            ),
            (
                "c_spawn_failure_branch_leaking_payload_stays_non_safe",
                c_spawn_failure_branch_leaking_payload_stays_non_safe as fn(),
            ),
            (
                "c_spawn_failure_branch_double_releasing_payload_stays_non_safe",
                c_spawn_failure_branch_double_releasing_payload_stays_non_safe as fn(),
            ),
            (
                "c_uncontracted_pthread_create_fails_closed_unknown",
                c_uncontracted_pthread_create_fails_closed_unknown as fn(),
            ),
            (
                "c_spawn_failure_clean_release_and_success_join_certifies_safe",
                c_spawn_failure_clean_release_and_success_join_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/ct10_task_failure_lifetime.verdicts.lock"
    ));
}
