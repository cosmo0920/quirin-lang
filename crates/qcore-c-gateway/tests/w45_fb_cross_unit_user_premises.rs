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

//! Conformance suite for card **W45-FB-CROSS-UNIT-USER-PREMISES**:
//!
//! Tracks cross-unit counted-user premise soundness:
//! 1. **Cross-unit neutral premise**: `flb_task_retry_destroy` declared
//!    `resource_user_neutral()` with no body in the output unit is applied
//!    explicitly as a cross-unit premise.
//! 2. **Defining-unit undecided body**: where `flb_task_retry_destroy`'s body
//!    is analysed and reaches uncontracted `flb_sched_request_invalidate`, its
//!    own `resource_user_neutral()` clause is `Undecided` (never `Refuted`, so
//!    it does not enter the refutation table), and a same-unit caller sees it
//!    as opaque (`Unknown`). Declaring `flb_sched_request_invalidate` neutral
//!    restores decidability (`Held` / `Safe`).
//! 3. **ABI-withdrawn signature drift**: when `flb_output_thread_pool_flush`'s
//!    C prototype drifts from its declared contract (3 formals declared vs 1
//!    `struct flb_output_dispatch *` formal in C, or parameter type mismatch),
//!    the ABI gate withdraws the declaration fail-closed so callers become
//!    `Unknown` with `Undecided` counted-user clauses (never `Safe`).
//! 4. **Refuted caller fail-closed holding**: when an analysed body refutes its
//!    own counted-user clause (the N2 shape), callers in the same unit and
//!    across units (via `RefutationTable` / `set_refuted_by_body`) are held
//!    `Unknown` with `CONTRACT_REFUTED_BY_BODY`, never `Safe` and never
//!    `Pending`.
//!
//! LLP64-safe: uses `int` for non-Clang scalar positions, `-> unit`,
//! `ptr<mut, u8>`, no plain `long`, and no `typedef enum`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyFunctionSummary, ResourceContracts,
    analyze_legacy_c_translation_unit,
    counted_users::{ClauseRecord, ClauseVerdict},
    refuted_contract,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_refutation::{
    ContractRefutation, RefutationKind, RefutationTable, insert_refutation,
};

fn load(contract_text: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "w45_fb_cross_unit_user_premises.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("valid resource_contract_v1 contracts")
}

fn clause_record<'a>(summary: &'a LegacyFunctionSummary, clause: &str) -> &'a ClauseRecord {
    summary
        .counted_users
        .iter()
        .find(|record| record.clause == clause)
        .unwrap_or_else(|| {
            panic!(
                "missing counted-user clause `{clause}` in {:?}",
                summary.counted_users
            )
        })
}

fn diagnostic_descriptions(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description }
            | LegacyDiagnosticKind::CountedUser { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

const BASE_CONTRACTS: &str = r#"
module contract;

extern fn flb_task_users_inc(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_added(task, users);
    ensures normal resource_return_none();
};

extern fn flb_task_users_dec(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_dropped(task, users);
    ensures normal resource_return_none();
};

extern fn flb_task_retry_destroy(retry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(retry);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};

extern fn flb_output_thread_pool_flush(
    task: ptr<mut, u8>,
    ins: ptr<mut, u8>,
    flags: i32
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(ins);
    ensures normal resource_borrowed(flags);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

const SCHED_INVALIDATE_NEUTRAL_CONTRACT: &str = r#"
extern fn flb_sched_request_invalidate(retry: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(retry);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

const OUTPUT_CALLER_CONTRACT: &str = r#"
extern fn flb_output_retry_enqueue(task: ptr<mut, u8>, retry: ptr<mut, u8>, fail: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(retry);
    ensures normal resource_borrowed(fail);
    ensures normal resource_user_exit(task, -1, restored);
    ensures normal resource_user_exit(task, 0, added);
    ensures normal resource_return_none();
};
"#;

const THREAD_POOL_CALLER_CONTRACT: &str = r#"
extern fn flb_output_task_flush(task: ptr<mut, u8>, ins: ptr<mut, u8>, flags: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(ins);
    ensures normal resource_borrowed(flags);
    ensures normal resource_user_exit(task, -1, restored);
    ensures normal resource_user_exit(task, 0, added);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: uses `int` for scalar positions, no plain `long`, no `typedef enum`.
const C_RETRY_PRELUDE: &str = r#"
struct flb_task { int users; };
struct flb_task_retry { int att; };

void flb_task_users_inc(struct flb_task *task);
void flb_task_users_dec(struct flb_task *task);
int flb_sched_request_invalidate(struct flb_task_retry *retry);
void flb_task_retry_destroy(struct flb_task_retry *retry);
"#;

const C_RETRY_DESTROY_BODY: &str = r#"
void flb_task_retry_destroy(struct flb_task_retry *retry)
{
    flb_sched_request_invalidate(retry);
}
"#;

const C_BALANCED_RETRY_CALLER: &str = r#"
int flb_output_retry_enqueue(struct flb_task *task,
                             struct flb_task_retry *retry,
                             int fail)
{
    flb_task_users_inc(task);
    if (fail == 1) {
        flb_task_retry_destroy(retry);
        flb_task_users_dec(task);
        return -1;
    }
    return 0;
}
"#;

const C_REFUTED_RETRY_CALLER: &str = r#"
int flb_output_retry_enqueue(struct flb_task *task,
                             struct flb_task_retry *retry,
                             int fail)
{
    flb_task_users_inc(task);
    if (fail == 1) {
        flb_task_retry_destroy(retry);
        flb_task_users_dec(task);
        return 0;
    }
    return 0;
}
"#;

#[test]
fn cross_unit_neutral_premise_applies_explicitly_when_callee_body_is_external() {
    let contracts = load(&format!("{BASE_CONTRACTS}{OUTPUT_CALLER_CONTRACT}"));
    // Output unit: `flb_task_retry_destroy` has only a prototype here, no body.
    let balanced_source = format!("{C_RETRY_PRELUDE}{C_BALANCED_RETRY_CALLER}");
    let report = analyze_legacy_c_translation_unit(
        &balanced_source,
        "flb_output_retry_enqueue",
        &contracts,
    )
    .expect("analysis succeeds");
    let enqueue = report
        .functions
        .get("flb_output_retry_enqueue")
        .expect("flb_output_retry_enqueue summary");

    assert_eq!(
        enqueue.status,
        AnalysisStatus::Safe,
        "cross-unit neutral premise applies in output unit for balanced caller: {:?}",
        enqueue.diagnostics
    );
    assert_eq!(
        clause_record(enqueue, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Held
    );
    assert_eq!(
        clause_record(enqueue, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Held
    );

    // On the N2-buggy caller, the cross-unit neutral premise still exposes the refutation.
    let buggy_source = format!("{C_RETRY_PRELUDE}{C_REFUTED_RETRY_CALLER}");
    let buggy_report =
        analyze_legacy_c_translation_unit(&buggy_source, "flb_output_retry_enqueue", &contracts)
            .expect("analysis succeeds");
    let buggy = buggy_report
        .functions
        .get("flb_output_retry_enqueue")
        .expect("buggy flb_output_retry_enqueue summary");

    assert_eq!(buggy.status, AnalysisStatus::Unsafe, "{:?}", buggy.diagnostics);
    assert_eq!(
        clause_record(buggy, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Refuted
    );
}

#[test]
fn defining_unit_undecided_neutral_body_is_not_refuted_and_fails_closed_for_same_unit_caller() {
    let contracts = load(&format!("{BASE_CONTRACTS}{OUTPUT_CALLER_CONTRACT}"));
    // Defining unit (`flb_task.c` shape): `flb_task_retry_destroy` body reaches
    // uncontracted `flb_sched_request_invalidate`.
    let source = format!("{C_RETRY_PRELUDE}{C_RETRY_DESTROY_BODY}{C_BALANCED_RETRY_CALLER}");

    let destroy_report =
        analyze_legacy_c_translation_unit(&source, "flb_task_retry_destroy", &contracts)
            .expect("analysis succeeds");
    let destroy = destroy_report
        .functions
        .get("flb_task_retry_destroy")
        .expect("flb_task_retry_destroy summary");

    let neutral = clause_record(destroy, "resource_user_neutral()");
    assert_eq!(
        neutral.verdict,
        ClauseVerdict::Undecided,
        "neutral clause must be undecided when body reaches uncontracted flb_sched_request_invalidate: {neutral:?}"
    );
    assert!(
        neutral.reason.contains("flb_sched_request_invalidate"),
        "undecided reason should name uncontracted callee: {neutral:?}"
    );
    assert!(
        destroy.refutations.is_empty(),
        "an undecided neutral clause is unchecked, never refuted: {:?}",
        destroy.refutations
    );

    // A same-unit caller sees the locally-defined callee as opaque (fail-closed Unknown).
    let caller_report =
        analyze_legacy_c_translation_unit(&source, "flb_output_retry_enqueue", &contracts)
            .expect("analysis succeeds");
    let caller = caller_report
        .functions
        .get("flb_output_retry_enqueue")
        .expect("flb_output_retry_enqueue summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "same-unit caller of undecided neutral callee must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
    assert_eq!(
        clause_record(caller, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Undecided
    );
}

#[test]
fn declaring_sched_request_invalidate_neutral_restores_decidability_in_defining_unit() {
    let contracts = load(&format!(
        "{BASE_CONTRACTS}{SCHED_INVALIDATE_NEUTRAL_CONTRACT}{OUTPUT_CALLER_CONTRACT}"
    ));
    let source = format!("{C_RETRY_PRELUDE}{C_RETRY_DESTROY_BODY}{C_BALANCED_RETRY_CALLER}");

    let destroy_report =
        analyze_legacy_c_translation_unit(&source, "flb_task_retry_destroy", &contracts)
            .expect("analysis succeeds");
    let destroy = destroy_report
        .functions
        .get("flb_task_retry_destroy")
        .expect("flb_task_retry_destroy summary");
    assert_eq!(
        clause_record(destroy, "resource_user_neutral()").verdict,
        ClauseVerdict::Held
    );

    let caller_report =
        analyze_legacy_c_translation_unit(&source, "flb_output_retry_enqueue", &contracts)
            .expect("analysis succeeds");
    let caller = caller_report
        .functions
        .get("flb_output_retry_enqueue")
        .expect("flb_output_retry_enqueue summary");
    assert_eq!(
        caller.status,
        AnalysisStatus::Safe,
        "once defining-unit neutral clause holds, same-unit balanced caller certifies Safe: {:?}",
        caller.diagnostics
    );
    assert_eq!(
        clause_record(caller, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Held
    );
    assert_eq!(
        clause_record(caller, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Held
    );
}

#[test]
fn abi_signature_drift_withdraws_thread_pool_flush_fail_closed() {
    let contracts = load(&format!("{BASE_CONTRACTS}{THREAD_POOL_CALLER_CONTRACT}"));
    // FQ-49 signature drift shape: contract declares 3 formals
    // `(task, ins, flags)`, while the C prototype takes 1 formal
    // `struct flb_output_dispatch *`.
    let drifted_arity_source = r#"
struct flb_task { int users; };
struct flb_output_instance { int id; };
struct flb_output_dispatch { int id; };

void flb_task_users_inc(struct flb_task *task);
void flb_task_users_dec(struct flb_task *task);
int flb_output_thread_pool_flush(struct flb_output_dispatch *dispatch);

int flb_output_task_flush(struct flb_task *task,
                          struct flb_output_instance *ins,
                          int flags)
{
    int ret;

    flb_task_users_inc(task);
    ret = flb_output_thread_pool_flush(0);
    if (ret == -1) {
        flb_task_users_dec(task);
        return -1;
    }
    return 0;
}
"#;

    let report =
        analyze_legacy_c_translation_unit(drifted_arity_source, "flb_output_task_flush", &contracts)
            .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unknown,
        "ABI-drifted declaration must be withdrawn fail-closed to Unknown: {:?}",
        flush.diagnostics
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Undecided
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Undecided
    );
    assert!(
        diagnostic_descriptions(flush)
            .iter()
            .any(|d| d.contains("abi-arity-disagreement")),
        "expected ABI arity withdrawal diagnostic: {:?}",
        diagnostic_descriptions(flush)
    );
}

#[test]
fn refuted_counted_user_declaration_holds_same_unit_and_cross_unit_callers_unknown() {
    let contracts = load(&format!("{BASE_CONTRACTS}{OUTPUT_CALLER_CONTRACT}"));

    // Phase 1: defining unit has the N2-buggy `flb_output_retry_enqueue` AND
    // the undecided `flb_task_retry_destroy`. Only the refuted function enters
    // the refutation table.
    let defining_source = format!(
        "{C_RETRY_PRELUDE}{C_RETRY_DESTROY_BODY}{C_REFUTED_RETRY_CALLER}
int same_unit_caller(struct flb_task *task, struct flb_task_retry *retry)
{{
    int r;

    r = flb_output_retry_enqueue(task, retry, 0);
    if (r == 0) {{
        flb_task_users_dec(task);
    }}
    return r;
}}
"
    );
    // Use an external-body defining unit for `flb_output_retry_enqueue` so its
    // own body refutes `resource_user_exit(task, 0, added)` cleanly.
    let refuted_unit_source = format!(
        "{C_RETRY_PRELUDE}{C_REFUTED_RETRY_CALLER}
int same_unit_caller(struct flb_task *task, struct flb_task_retry *retry)
{{
    int r;

    r = flb_output_retry_enqueue(task, retry, 0);
    if (r == 0) {{
        flb_task_users_dec(task);
    }}
    return r;
}}
"
    );
    let defining_report = analyze_legacy_c_translation_unit(
        &refuted_unit_source,
        "flb_output_retry_enqueue",
        &contracts,
    )
    .expect("defining unit analyses");
    let enqueue = defining_report
        .functions
        .get("flb_output_retry_enqueue")
        .expect("flb_output_retry_enqueue summary");
    assert_eq!(enqueue.status, AnalysisStatus::Unsafe, "{:?}", enqueue.diagnostics);
    assert!(
        enqueue.refutations.iter().any(|r| {
            r.kind == RefutationKind::CountedUserClause
                && r.clause == "resource_user_exit(task, 0, added)"
        }),
        "refuted body must record CountedUserClause refutation: {:?}",
        enqueue.refutations
    );

    // Same-unit caller is held Unknown (`contract-refuted-by-body`) automatically.
    let same_unit_caller_report =
        analyze_legacy_c_translation_unit(&refuted_unit_source, "same_unit_caller", &contracts)
            .expect("same-unit caller analyses");
    let same_caller = same_unit_caller_report
        .functions
        .get("same_unit_caller")
        .expect("same_unit_caller summary");
    assert_eq!(
        same_caller.status,
        AnalysisStatus::Unknown,
        "same-unit caller of refuted declaration must be held Unknown: {:?}",
        same_caller.diagnostics
    );
    assert!(
        diagnostic_descriptions(same_caller)
            .iter()
            .any(|d| refuted_contract::held_call(d) == Some("flb_output_retry_enqueue")),
        "expected contract-refuted-by-body hold for same-unit caller: {:?}",
        diagnostic_descriptions(same_caller)
    );

    // Build cross-unit refutation table from phase 1 (including the undecided
    // `flb_task_retry_destroy` unit, which must NOT enter the table).
    let undecided_report =
        analyze_legacy_c_translation_unit(&defining_source, "flb_task_retry_destroy", &contracts)
            .expect("undecided unit analyses");
    let mut table = RefutationTable::new();
    for summary in defining_report
        .functions
        .values()
        .chain(undecided_report.functions.values())
    {
        for refutation in &summary.refutations {
            insert_refutation(
                &mut table,
                &summary.function,
                ContractRefutation {
                    unit: "defining.c".into(),
                    kind: refutation.kind,
                    clause: refutation.clause.clone(),
                    origin: None,
                    reason: refutation.reason.clone(),
                },
            );
        }
    }
    assert!(
        table.contains_key("flb_output_retry_enqueue"),
        "refuted function must enter table: {table:?}"
    );
    assert!(
        !table.contains_key("flb_task_retry_destroy"),
        "undecided neutral function must not enter refutation table: {table:?}"
    );

    // Phase 2: separate cross-unit caller with the refutation table installed.
    let mut cross_unit_contracts = contracts;
    cross_unit_contracts.set_refuted_by_body(&table);

    let cross_unit_caller_source = format!(
        "{C_RETRY_PRELUDE}
int flb_output_retry_enqueue(struct flb_task *task,
                             struct flb_task_retry *retry,
                             int fail);

int cross_unit_caller(struct flb_task *task, struct flb_task_retry *retry)
{{
    int r;

    r = flb_output_retry_enqueue(task, retry, 0);
    if (r == 0) {{
        flb_task_users_dec(task);
    }}
    return r;
}}
"
    );
    let cross_report = analyze_legacy_c_translation_unit(
        &cross_unit_caller_source,
        "cross_unit_caller",
        &cross_unit_contracts,
    )
    .expect("cross-unit caller analyses");
    let cross_caller = cross_report
        .functions
        .get("cross_unit_caller")
        .expect("cross_unit_caller summary");

    assert_eq!(
        cross_caller.status,
        AnalysisStatus::Unknown,
        "cross-unit caller of refuted declaration must be held Unknown: {:?}",
        cross_caller.diagnostics
    );
    assert!(
        diagnostic_descriptions(cross_caller)
            .iter()
            .any(|d| refuted_contract::held_call(d) == Some("flb_output_retry_enqueue")),
        "expected contract-refuted-by-body hold for cross-unit caller: {:?}",
        diagnostic_descriptions(cross_caller)
    );
}
