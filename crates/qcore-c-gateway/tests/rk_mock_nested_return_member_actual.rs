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
//! the lexical gate's refusal, emitting W44's base read/deref and second
//! obligations before the inner call, while keeping every negative control
//! fail-closed.
//!
//! LLP64-safe: all synthetic C declarations use `int` and pointer types only
//! (no plain `long`/`unsigned long` or untyped `enum` at contract positions).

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
    };
    let diagnostics = summary
        .map(|s| {
            s.diagnostics
                .iter()
                .map(|d| match &d.kind {
                    LegacyDiagnosticKind::Unknown { description } => description.clone(),
                    other => format!("{other:?}"),
                })
                .collect()
        })
        .unwrap_or_default();
    Run {
        status,
        diagnostics,
    }
}

const BASE_CONTRACTS: &str = r#"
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

extern fn mock_cluster_destroy(mcluster: ptr<mut, u8>) -> void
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
};
union mock_union {
    struct mock_queue *ops;
    int tag;
};

struct mock_op *mock_op_new(void);
struct mock_cluster *mock_cluster_new(void);
void mock_cluster_destroy(struct mock_cluster *mcluster);
struct mock_op *mock_op_req(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_borrow_rko(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_release_destq(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_owned_destq(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_out_destq(struct mock_queue **destq, struct mock_op *rko, int timeout_ms);
struct mock_op *mock_op_req_uncontracted(struct mock_queue *destq, struct mock_op *rko, int timeout_ms);
int mock_op_err_destroy(struct mock_op *rko);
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

    // Formal mcluster (null-checked).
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

    // Outer returning Owned fresh custody also escapes cleanly.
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

/// Negative control: dereferencing a released `mcluster` inside the nested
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
    assert_eq!(run.status, "Unsafe", "{run:?}");
    assert!(
        run.diagnostics
            .iter()
            .any(|d| d.contains("UseAfterRelease") || d.contains("use_after_release")),
        "expected use-after-release diagnostic, got: {run:?}"
    );
}

/// Negative controls: `mcluster->ops` at a custody-taking formal (`Released`,
/// `Owned`, `Out`) stays fail-closed `Unknown`.
#[test]
fn custody_taking_formal_for_member_actual_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);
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
            "expected Unknown for {inner}, got {run:?}"
        );
    }
}

/// Negative controls: uncontracted inner or outer callee stays fail-closed
/// `Unknown`.
#[test]
fn uncontracted_inner_or_outer_callee_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    let src_inner = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req_uncontracted(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_inner = run_subject(&src_inner, &loaded);
    assert_eq!(run_inner.status, "Unknown", "{run_inner:?}");

    let src_outer = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_uncontracted(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_outer = run_subject(&src_outer, &loaded);
    assert_eq!(run_outer.status, "Unknown", "{run_outer:?}");
}

/// Negative control: union member access (`u->ops`) inside the nested return
/// stays fail-closed `Unknown`.
#[test]
fn union_member_actual_in_nested_return_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);
    let src = format!(
        "{C_DECLS}\n\
         int subject(union mock_union *u) {{\n\
             struct mock_op *rko;\n\
             if (!u) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req(u->ops, rko, -1));\n\
         }}\n"
    );
    let run = run_subject(&src, &loaded);
    assert_eq!(run.status, "Unknown", "{run:?}");
}

/// Negative controls: leaked `rko` when inner borrows instead of consumes, and
/// leaked inner result when outer borrows instead of releases, are `Unsafe`.
#[test]
fn leaked_rko_or_inner_result_in_nested_return_is_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);

    // Inner borrows rko instead of consuming -> rko leaks.
    let src_rko = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_destroy(mock_op_req_borrow_rko(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_rko = run_subject(&src_rko, &loaded);
    assert_eq!(run_rko.status, "Unsafe", "{run_rko:?}");
    assert!(
        run_rko
            .diagnostics
            .iter()
            .any(|d| d.contains("Leak") || d.contains("leak")),
        "expected leak diagnostic for rko, got: {run_rko:?}"
    );

    // Outer borrows inner's owned result instead of releasing -> inner result leaks.
    let src_outer = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             struct mock_op *rko;\n\
             if (!mcluster) {{ return -1; }}\n\
             rko = mock_op_new();\n\
             return mock_op_err_borrow(mock_op_req(mcluster->ops, rko, -1));\n\
         }}\n"
    );
    let run_outer = run_subject(&src_outer, &loaded);
    assert_eq!(run_outer.status, "Unsafe", "{run_outer:?}");
    assert!(
        run_outer
            .diagnostics
            .iter()
            .any(|d| d.contains("Leak") || d.contains("leak")),
        "expected leak diagnostic for inner result, got: {run_outer:?}"
    );
}

/// Regression guard: a non-nested return refused by the lexical gate stays
/// refused (`Unknown`).
#[test]
fn non_nested_return_refused_by_gate_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts(BASE_CONTRACTS);
    let src = format!(
        "{C_DECLS}\n\
         int subject(struct mock_cluster *mcluster) {{\n\
             if (!mcluster) {{ return -1; }}\n\
             return mock_release_queue(mcluster->ops);\n\
         }}\n"
    );
    let run = run_subject(&src, &loaded);
    assert_eq!(run.status, "Unknown", "{run:?}");
}
