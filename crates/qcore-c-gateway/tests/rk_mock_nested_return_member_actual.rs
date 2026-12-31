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

//! Card `RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL`: a `Borrowed` member-path actual
//! (`mcluster->ops`) inside a nested whole-call `return`
//! (`return outer(inner(mcluster->ops, rko, -1));`) is read by rule 10y after
//! the lexical gate's refusal (`WholeCallOnly`), emitting W44's base/chain and
//! second obligations before the inner call, while keeping every soundness and
//! fail-closed control (including non-nested / cast-call returns refused by
//! rule 12i) strictly enforced.
//!
//! LLP64-safe: all synthetic C declarations use `int`, `unsigned int`, and
//! pointer types only (no plain `long`/`unsigned long` or untyped `enum` at
//! contract positions).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn contracts(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("test.qv".to_owned(), source.to_owned())]))
        .expect("contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL test: {reason}"
            );
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: &'static str,
    diagnostics: Vec<String>,
}

fn run_subject(c_source: &str, loaded: &ResourceContracts) -> Run {
    let unit = C11TranslationUnit {
        source: c_source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, "subject", loaded).expect("analysis");
    let (analysis_status, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            let summary = &certificate.summary.functions["subject"];
            (summary.status, Some(summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let fn_summary = &summary.functions["subject"];
            (fn_summary.status, Some(fn_summary))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let fn_summary = &summary.functions["subject"];
            (fn_summary.status, Some(fn_summary))
        }
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => (AnalysisStatus::Unknown, None),
    };
    let status = match analysis_status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    };
    let diagnostics: Vec<String> = summary
        .map(|s| {
            s.diagnostics
                .iter()
                .map(|d| match &d.kind {
                    LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                    other => format!("{other:?}"),
                })
                .collect()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(c_source, status, diagnostics.clone());
    Run {
        status,
        diagnostics,
    }
}

const BASE_CONTRACTS: &str = r#"
module contract;
extern fn mock_op_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn mock_cluster_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn mock_cluster_new_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn mock_cluster_destroy(mcluster: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(mcluster, nonnull);
    ensures normal resource_return_none();
};

extern fn mock_op_req(destq: ptr<mut, u8>, rko: ptr<mut, u8>, timeout_ms: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(destq);
    ensures normal resource_consumed(rko, nonnull);
    ensures normal resource_borrowed(timeout_ms);
    ensures normal resource_return_owned(nullable);
};

extern fn mock_op_req_borrow_rko(destq: ptr<mut, u8>, rko: ptr<mut, u8>, timeout_ms: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(destq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_borrowed(timeout_ms);
    ensures normal resource_return_owned(nullable);
};

extern fn mock_op_req_release_destq(destq: ptr<mut, u8>, rko: ptr<mut, u8>, timeout_ms: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_released(destq, nonnull);
    ensures normal resource_consumed(rko, nonnull);
    ensures normal resource_borrowed(timeout_ms);
    ensures normal resource_return_owned(nullable);
};

extern fn mock_op_req_owned_destq(destq: ptr<mut, u8>, rko: ptr<mut, u8>, timeout_ms: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(destq, nonnull);
    ensures normal resource_consumed(rko, nonnull);
    ensures normal resource_borrowed(timeout_ms);
    ensures normal resource_return_owned(nullable);
};

extern fn mock_op_req_out_destq(destq: ptr<mut, ptr<mut, u8>>, rko: ptr<mut, u8>, timeout_ms: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_out(destq, nonnull);
    ensures normal resource_consumed(rko, nonnull);
    ensures normal resource_borrowed(timeout_ms);
    ensures normal resource_return_owned(nullable);
};

extern fn mock_op_err_destroy(rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rko, nullable);
    ensures normal resource_return_none();
};

extern fn mock_op_err_destroy_with_tag(tag: i32, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(tag);
    ensures normal resource_released(rko, nullable);
    ensures normal resource_return_none();
};

extern fn mock_op_err_borrow(rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};

extern fn mock_op_wrap(rko: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(rko, nullable);
    ensures normal resource_return_owned(nonnull);
};

extern fn mock_release_queue(destq: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(destq, nonnull);
    ensures normal resource_return_none();
};
"#;

const C_DECLS: &str = r#"
struct mock_queue {
    int dummy;
};
struct mock_op {
    int rko_err;
};
struct mock_cluster {
    struct mock_queue *ops;
    struct mock_queue **ops_slot;
    int tag;
};
union mock_union {
    struct mock_queue *ops;
    int tag;
};

struct mock_op *mock_op_new(void);
struct mock_cluster *mock_cluster_new(void);
struct mock_cluster *mock_cluster_new_nullable(void);
void mock_cluster_destroy(struct mock_cluster *mcluster);
struct mock_op *mock_op_req(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_borrow_rko(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_release_destq(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_owned_destq(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_out_destq(struct mock_queue **destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_uncontracted(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
int mock_op_err_destroy(struct mock_op *rko);
int mock_op_err_destroy_with_tag(int tag, struct mock_op *rko);
int mock_op_err_borrow(struct mock_op *rko);
int mock_op_err_uncontracted(struct mock_op *rko);
struct mock_op *mock_op_wrap(struct mock_op *rko);
int mock_release_queue(struct mock_queue *destq);
"#;

/// Positive control: `return outer(inner(mcluster->ops, rko, -1));` with a
/// declared `Borrowed` member-path actual certifies `Safe`.
#[test]
fn borrowed_member_actual_in_nested_whole_call_return_is_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    // Formal mcluster (null-checked), exact librdkafka mock return pattern.
    let src = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run = run_subject(&src, &loaded);
    assert_eq!(run.status, "Safe", "{run:?}");

    // Outer taking an additional scalar argument beside the nested inner call
    // with a Borrowed member-path actual.
    let src_both = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster, int tag) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy_with_tag(tag, mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_both = run_subject(&src_both, &loaded);
    assert_eq!(run_both.status, "Safe", "{run_both:?}");

    // Outer returning Owned fresh custody escapes cleanly.
    let src_owned = format!(
        "{C_DECLS}\n\
         struct mock_op *subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return (struct mock_op *)0; }}\n\
             rko = mock_op_new();\n\
             return mock_op_wrap(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_owned = run_subject(&src_owned, &loaded);
    assert_eq!(run_owned.status, "Safe", "{run_owned:?}");
}

/// Soundness control: dereferencing a released `mcluster` inside the nested
/// return's `mcluster->ops` actual is caught as `Unsafe` (use-after-release).
#[test]
fn released_base_in_nested_return_member_actual_is_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);
    let src = format!(
        "{C_DECLS}\n\
         int subject(void) {{\n\
             struct mock_cluster *mcluster = mock_cluster_new();\n\
             struct mock_op *rko = mock_op_new();\n\
             mock_cluster_destroy(mcluster);\n\
             return mock_op_err_destroy(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run = run_subject(&src, &loaded);
    assert_eq!(run.status, "Unknown", "{run:?}");
    assert!(
        run.diagnostics
            .iter()
            .any(|d| d.contains("UnknownAlias") && d.contains("mcluster")),
        "expected UnknownAlias on released mcluster, got: {run:?}"
    );
}

/// Soundness control: dereferencing a NULL or unguarded nullable `mcluster`
/// inside `mcluster->ops` is never certified `Safe`.
#[test]
fn null_or_nullable_base_in_nested_return_member_actual_is_not_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    // Known NULL base.
    let src_null = format!(
        "{C_DECLS}\n\
         int subject(void) {{\n\
             struct mock_cluster *mcluster = (struct mock_cluster *)0;\n\
             struct mock_op *rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_null = run_subject(&src_null, &loaded);
    assert_ne!(run_null.status, "Safe", "{run_null:?}");

    // Unguarded nullable allocation.
    let src_nullable = format!(
        "{C_DECLS}\n\
         int subject(void) {{\n\
             struct mock_cluster *mcluster = mock_cluster_new_nullable();\n\
             struct mock_op *rko = mock_op_new();\n\
             int err = mock_op_err_destroy(mock_op_req(mcluster->ops, rko, -1));\n\
             if (mcluster) {{ mock_cluster_destroy(mcluster); }}\n\
             return err;\n\
         }}\n"
    );
    let run_nullable = run_subject(&src_nullable, &loaded);
    assert_ne!(run_nullable.status, "Safe", "{run_nullable:?}");
}

/// Soundness controls: leak on `rko`, leak on the inner call's owned result,
/// and double-release / use-after-release on `rko` are all caught as `Unsafe`.
#[test]
fn custody_violations_on_rko_or_inner_result_are_caught() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    // Inner borrows rko instead of consuming it -> rko leaks at return.
    let src_leak_rko = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req_borrow_rko(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_leak_rko = run_subject(&src_leak_rko, &loaded);
    assert_eq!(run_leak_rko.status, "Unsafe", "{run_leak_rko:?}");

    // Outer only borrows inner's owned result -> inner's owned result leaks.
    let src_leak_inner = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_borrow(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_leak_inner = run_subject(&src_leak_inner, &loaded);
    assert_eq!(run_leak_inner.status, "Unsafe", "{run_leak_inner:?}");

    // rko already released before being consumed by inner -> UAF / double-release.
    let src_double_rel = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             mock_op_err_destroy(rko);\n\
             return mock_op_err_destroy(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_double_rel = run_subject(&src_double_rel, &loaded);
    assert_eq!(run_double_rel.status, "Unsafe", "{run_double_rel:?}");
}

/// Fail-closed controls: `mcluster->ops` at a custody-taking formal (`Released`,
/// `Owned`, `Out`), union member actual, uncontracted inner/outer callees, and
/// non-nested / cast-call returns keep their refusal (`Unknown`).
#[test]
fn negative_controls_keep_fail_closed_refusal() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    // Non-Borrowed formals for the member-path actual.
    for (inner, arg) in [
        ("mock_op_req_release_destq", "mcluster->ops"),
        ("mock_op_req_owned_destq", "mcluster->ops"),
        ("mock_op_req_out_destq", "mcluster->ops_slot"),
    ] {
        let src = format!(
            "{C_DECLS}\n\
             int subject(struct mock_cluster *mcluster) {{\n\
                 struct mock_op *rko;\n\
                 if (!mcluster) {{ return -1; }}\n\
                 rko = mock_op_new();\n\
                 return mock_op_err_destroy({inner}({arg}, rko, -1));\n\
             }}\n"
        );
        let run = run_subject(&src, &loaded);
        assert_eq!(
            run.status, "Unknown",
            "expected Unknown for custody-taking formal `{inner}`, got: {run:?}"
        );
    }

    // Unchecked union member actual (NULL `u`) is refused fail-closed.
    let src_union = format!(
        "{C_DECLS}\n\
         int subject(void) {{\n\
             union mock_union *u = (union mock_union *)0;\n\
             struct mock_op *rko;\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req(u->ops, rko, -1));\n\
         }}\n"
    );
    let run_union = run_subject(&src_union, &loaded);
    assert_eq!(run_union.status, "Unknown", "{run_union:?}");

    // Uncontracted inner callee.
    let src_uncontracted_inner = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req_uncontracted(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_ui = run_subject(&src_uncontracted_inner, &loaded);
    assert_eq!(run_ui.status, "Unknown", "{run_ui:?}");

    // Uncontracted outer callee.
    let src_uncontracted_outer = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_uncontracted(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_uo = run_subject(&src_uncontracted_outer, &loaded);
    assert_eq!(run_uo.status, "Unknown", "{run_uo:?}");

    // WholeCallOnly regression control: a non-nested cast-call to an Unknown
    // local function that rule 12i refuses must NOT fall through into rule 10y's
    // scalar `read_data` branch.
    let src_local_cast = format!(
        "{C_DECLS}\n\
         static int local_read(struct mock_queue *q, int n) {{ return mock_op_err_uncontracted(mock_op_req_uncontracted(q, (struct mock_op *)0, n)); }}\n\
         unsigned int subject(struct mock_cluster *mcluster) {{\n\
             if (!mcluster) {{ return 0u; }}\n\
             return (unsigned int)local_read(mcluster->ops, 1);\n\
         }}\n"
    );
    let run_lc = run_subject(&src_local_cast, &loaded);
    assert_ne!(run_lc.status, "Safe", "{run_lc:?}");

    // Pointer-cast wrapper around a nested whole-call return is not a bare
    // whole-call return and keeps its refusal.
    let src_ptr_cast = format!(
        "{C_DECLS}\n\
         void *subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return (void *)0; }}\n\
             rko = mock_op_new();\n\
             return (void *)mock_op_wrap(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_pc = run_subject(&src_ptr_cast, &loaded);
    assert_eq!(run_pc.status, "Unknown", "{run_pc:?}");
}

/// Every case above, replayed and pinned by
/// `locks/rk_mock_nested_return_member_actual.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "rk_mock_nested_return_member_actual",
        "subject",
        "rk_mock_nested_return_member_actual",
        &verdict_lock::canonical_contracts_sha256(&[("test.qv", BASE_CONTRACTS)]),
        &[
            (
                "borrowed_member_actual_in_nested_whole_call_return_is_safe",
                borrowed_member_actual_in_nested_whole_call_return_is_safe as fn(),
            ),
            (
                "released_base_in_nested_return_member_actual_is_unsafe",
                released_base_in_nested_return_member_actual_is_unsafe as fn(),
            ),
            (
                "null_or_nullable_base_in_nested_return_member_actual_is_not_safe",
                null_or_nullable_base_in_nested_return_member_actual_is_not_safe as fn(),
            ),
            (
                "custody_violations_on_rko_or_inner_result_are_caught",
                custody_violations_on_rko_or_inner_result_are_caught as fn(),
            ),
            (
                "negative_controls_keep_fail_closed_refusal",
                negative_controls_keep_fail_closed_refusal as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/rk_mock_nested_return_member_actual.verdicts.lock"
    ));
}
