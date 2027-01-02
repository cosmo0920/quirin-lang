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

//! Conformance suite for card **W45-FB-OR7-FLUSH-CREATE-OPAQUE**:
//!
//! OR-7's `-1` clause (`resource_user_exit(task, -1, restored)`) on
//! `flb_output_task_flush` is undecided when header-inline
//! `flb_output_flush_create`'s body reaches an uncontracted callee (such as
//! `flb_processor_is_active`). Declaring the reached callees neutral restores
//! decidability of the `-1` clause, while the threaded N2 arm still refutes
//! the `0` clause (`resource_user_exit(task, 0, added)`) in both regimes.
//!
//! LLP64-safe: all `size_t` positions use `__SIZE_TYPE__` (never plain `long`
//! at contract positions) and no `typedef enum` is used.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyFunctionSummary, ResourceContracts,
    analyze_legacy_c_translation_unit,
    counted_users::{ClauseRecord, ClauseVerdict},
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn load(contract_text: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "w45_fb_or7_flush_create_opaque.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("valid resource_contract_v1 contracts")
}

fn verdicts(summary: &LegacyFunctionSummary) -> Vec<(String, ClauseVerdict)> {
    summary
        .counted_users
        .iter()
        .map(|record| (record.clause.clone(), record.verdict))
        .collect()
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

extern fn flb_output_thread_instance_get() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn flb_output_pipe_write(ins: ptr<mut, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_borrowed(len);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};

extern fn flb_output_thread_pool_flush(task: ptr<mut, u8>, ins: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(ins);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

const PROCESSOR_NEUTRAL_CONTRACT: &str = r#"
extern fn flb_processor_is_active(ins: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

const NONTHREADED_FLUSH_CONTRACT: &str = r#"
extern fn flb_output_task_flush(task: ptr<mut, u8>, ins: ptr<mut, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(ins);
    ensures normal resource_borrowed(len);
    ensures normal resource_user_exit(task, -1, restored);
    ensures normal resource_user_exit(task, 0, added);
    ensures normal resource_return_none();
};
"#;

const FULL_FLUSH_CONTRACT: &str = r#"
extern fn flb_output_task_flush(task: ptr<mut, u8>, ins: ptr<mut, u8>, threaded: i32, len: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(ins);
    ensures normal resource_borrowed(threaded);
    ensures normal resource_borrowed(len);
    ensures normal resource_user_exit(task, -1, restored);
    ensures normal resource_user_exit(task, 0, added);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: uses `__SIZE_TYPE__` for `size_t` positions, no plain `long`, no `typedef enum`.
const C_PRELUDE: &str = r#"
struct flb_task { int users; };
struct flb_output_instance { int id; };

void flb_task_users_inc(struct flb_task *task);
void flb_task_users_dec(struct flb_task *task);
void *flb_output_thread_instance_get(void);
int flb_processor_is_active(struct flb_output_instance *ins);
int flb_output_pipe_write(struct flb_output_instance *ins, int len);
int flb_output_thread_pool_flush(struct flb_task *task, struct flb_output_instance *ins);

static inline int flb_output_flush_create(struct flb_output_instance *ins)
{
    int active;

    flb_output_thread_instance_get();
    active = flb_processor_is_active(ins);
    return active;
}
"#;

const C_NONTHREADED_FLUSH: &str = r#"
int flb_output_task_flush(struct flb_task *task,
                          struct flb_output_instance *ins,
                          int len)
{
    int ret;
    int wret;

    flb_task_users_inc(task);
    ret = flb_output_flush_create(ins);
    if (ret == -1) {
        wret = flb_output_pipe_write(ins, len);
        if (wret == -1) {
            flb_task_users_dec(task);
            return -1;
        }
        return 0;
    }
    return 0;
}
"#;

const C_FLUSH_WITH_THREADED_N2_ARM: &str = r#"
int flb_output_task_flush(struct flb_task *task,
                          struct flb_output_instance *ins,
                          int threaded,
                          int len)
{
    int ret;
    int wret;

    if (threaded == 1) {
        flb_task_users_inc(task);
        ret = flb_output_thread_pool_flush(task, ins);
        if (ret == -1) {
            flb_task_users_dec(task);
        }
        return 0;
    }

    flb_task_users_inc(task);
    ret = flb_output_flush_create(ins);
    if (ret == -1) {
        wret = flb_output_pipe_write(ins, len);
        if (wret == -1) {
            flb_task_users_dec(task);
            return -1;
        }
        return 0;
    }
    return 0;
}
"#;

#[test]
fn opaque_callee_in_header_inline_flush_create_leaves_or7_minus1_undecided_and_unknown() {
    let contracts = load(&format!("{BASE_CONTRACTS}{NONTHREADED_FLUSH_CONTRACT}"));
    let source = format!("{C_PRELUDE}{C_NONTHREADED_FLUSH}");
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in header-inline flb_output_flush_create must fail closed to Unknown: {:?}",
        flush.diagnostics
    );
    let minus1 = clause_record(flush, "resource_user_exit(task, -1, restored)");
    assert_eq!(
        minus1.verdict,
        ClauseVerdict::Undecided,
        "OR-7 -1 clause must be undecided: {minus1:?}"
    );
    assert!(
        minus1.reason.contains("flb_processor_is_active"),
        "undecided reason should name the uncontracted callee: {minus1:?}"
    );
    let zero = clause_record(flush, "resource_user_exit(task, 0, added)");
    assert_eq!(
        zero.verdict,
        ClauseVerdict::Undecided,
        "non-threaded 0 clause must also be undecided: {zero:?}"
    );
}

#[test]
fn declared_neutral_on_header_inline_wrapper_does_not_bypass_uncontracted_callee() {
    let contracts = load(&format!(
        r#"{BASE_CONTRACTS}{NONTHREADED_FLUSH_CONTRACT}
extern fn flb_output_flush_create(ins: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
}};
"#
    ));
    let source = format!("{C_PRELUDE}{C_NONTHREADED_FLUSH}");
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unknown,
        "declaring a header-inline wrapper neutral must still verify its body and fail closed: {:?}",
        flush.diagnostics
    );
    let minus1 = clause_record(flush, "resource_user_exit(task, -1, restored)");
    assert_eq!(
        minus1.verdict,
        ClauseVerdict::Undecided,
        "OR-7 -1 clause must remain undecided when inline wrapper reaches uncontracted callee: {minus1:?}"
    );
}

#[test]
fn transitive_header_inline_chain_reaching_uncontracted_callee_stays_undecided() {
    let contracts = load(&format!("{BASE_CONTRACTS}{NONTHREADED_FLUSH_CONTRACT}"));
    let source = format!(
        r#"
struct flb_task {{ int users; }};
struct flb_output_instance {{ int id; }};

void flb_task_users_inc(struct flb_task *task);
void flb_task_users_dec(struct flb_task *task);
void *flb_output_thread_instance_get(void);
int flb_processor_is_active(struct flb_output_instance *ins);
int flb_output_pipe_write(struct flb_output_instance *ins, int len);

static inline int flb_output_flush_prepare(struct flb_output_instance *ins)
{{
    return flb_processor_is_active(ins);
}}

static inline int flb_output_flush_create(struct flb_output_instance *ins)
{{
    flb_output_thread_instance_get();
    return flb_output_flush_prepare(ins);
}}
{C_NONTHREADED_FLUSH}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unknown,
        "{:?}",
        flush.diagnostics
    );
    let minus1 = clause_record(flush, "resource_user_exit(task, -1, restored)");
    assert_eq!(minus1.verdict, ClauseVerdict::Undecided, "{minus1:?}");
    assert!(
        minus1.reason.contains("flb_processor_is_active"),
        "transitive undecided reason should name leaf callee: {minus1:?}"
    );
}

#[test]
fn declaring_neutral_callee_restores_decidability_and_certifies_balanced_flush_safe() {
    let contracts = load(&format!(
        "{BASE_CONTRACTS}{PROCESSOR_NEUTRAL_CONTRACT}{NONTHREADED_FLUSH_CONTRACT}"
    ));
    let source = format!("{C_PRELUDE}{C_NONTHREADED_FLUSH}");
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Safe,
        "declaring flb_processor_is_active neutral must restore Safe on balanced flush: {:?}",
        flush.diagnostics
    );
    assert!(
        verdicts(flush)
            .iter()
            .all(|(_, verdict)| *verdict == ClauseVerdict::Held),
        "all clauses must hold once neutral callee is declared: {:?}",
        verdicts(flush)
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Held
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Held
    );
}

#[test]
fn threaded_arm_still_refutes_zero_clause_while_minus1_is_undecided_under_opaque_callee() {
    let contracts = load(&format!("{BASE_CONTRACTS}{FULL_FLUSH_CONTRACT}"));
    let source = format!("{C_PRELUDE}{C_FLUSH_WITH_THREADED_N2_ARM}");
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unsafe,
        "threaded N2 arm must still refute 0 clause as Unsafe even when -1 clause is undecided: {:?}",
        flush.diagnostics
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Undecided
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Refuted
    );
    assert!(
        flush
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "expected CountedUser diagnostic for threaded-arm refutation: {:?}",
        flush.diagnostics
    );
}

#[test]
fn declaring_neutral_callee_restores_minus1_held_while_threaded_arm_still_refutes_zero() {
    let contracts = load(&format!(
        "{BASE_CONTRACTS}{PROCESSOR_NEUTRAL_CONTRACT}{FULL_FLUSH_CONTRACT}"
    ));
    let source = format!("{C_PRELUDE}{C_FLUSH_WITH_THREADED_N2_ARM}");
    let report = analyze_legacy_c_translation_unit(&source, "flb_output_task_flush", &contracts)
        .expect("analysis succeeds");
    let flush = report
        .functions
        .get("flb_output_task_flush")
        .expect("flb_output_task_flush summary");

    assert_eq!(
        flush.status,
        AnalysisStatus::Unsafe,
        "threaded N2 arm must still refute 0 clause as Unsafe after neutral callee restores -1: {:?}",
        flush.diagnostics
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, -1, restored)").verdict,
        ClauseVerdict::Held
    );
    assert_eq!(
        clause_record(flush, "resource_user_exit(task, 0, added)").verdict,
        ClauseVerdict::Refuted
    );
    assert!(
        flush
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "expected CountedUser diagnostic for threaded-arm refutation: {:?}",
        flush.diagnostics
    );
}
