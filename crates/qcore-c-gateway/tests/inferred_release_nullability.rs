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

//! Card **FQ77-PRUNING-NARROWS-INFERRED-RELEASE**: branch pruning under W4's
//! non-null probe (`Owned { nullable: false }`) must not spuriously narrow a
//! sound null-guarded release contract (`otlp_kvpair_destroy` shape) into a
//! `SummaryConflict` against a declared `Released { nullable: true }`, while
//! keeping genuine release conflicts and unguarded wrappers strictly refused
//! fail-closed.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent FQ77-PRUNING-NARROWS-INFERRED-RELEASE test: {reason}"
            );
            false
        }
    }
}

const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *flb_malloc(size_t size);\n\
void flb_free(void *ptr);\n\
void sink_nonnull(void *ptr);\n\
void opaque(void *ptr);\n";

const BASE_CONTRACTS: &str = "\
module contract;\n\
extern fn flb_malloc(size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn sink_nonnull(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts(extra: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fixture/fq77.qv".to_owned(),
        format!("{BASE_CONTRACTS}{extra}"),
    )]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn analyze(source: &str, declared: &str, entry: &str) -> LegacyProgramSummary {
    let full = format!("{PRELUDE}{source}");
    let unit = C11TranslationUnit {
        source: &full,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    let summary = match analyze_unrestricted_c11(&unit, entry, &contracts(declared))
        .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{full}"))
    {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected an analysable unit: {other:?}"),
    };
    let row = &summary.functions[entry];
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n// declared: {declared}\n{full}"),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    summary
}

fn has_summary_conflict(summary: &LegacyProgramSummary, function: &str) -> bool {
    summary.functions[function]
        .diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::SummaryConflict { .. }))
}

// --- Positive tests: sound null-guarded release shapes ----------------------

#[test]
fn otlp_kvpair_destroy_shape_clears_spurious_summary_conflict() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn otlp_kvpair_destroy(kvpair: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(kvpair, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
struct kv_key { int len; };\n\
struct kv_val { int tag; };\n\
struct kvpair {\n\
    struct kv_key *key;\n\
    struct kv_val *value;\n\
};\n\
void otlp_kvpair_destroy(struct kvpair *kvpair) {\n\
    if (kvpair == 0) {\n\
        return;\n\
    }\n\
    if (kvpair->key != 0) {\n\
        flb_free(kvpair->key);\n\
    }\n\
    if (kvpair->value != 0) {\n\
        flb_free(kvpair->value);\n\
    }\n\
    flb_free(kvpair);\n\
}\n";
    let summary = analyze(source, declared, "otlp_kvpair_destroy");
    let row = &summary.functions["otlp_kvpair_destroy"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(
        !has_summary_conflict(&summary, "otlp_kvpair_destroy"),
        "{row:?}"
    );
}

#[test]
fn guarded_if_nonnull_release_shape_clears_spurious_summary_conflict() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn destroy_if(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void destroy_if(void *p) {\n\
    if (p != 0) {\n\
        flb_free(p);\n\
    }\n\
}\n";
    let summary = analyze(source, declared, "destroy_if");
    let row = &summary.functions["destroy_if"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(!has_summary_conflict(&summary, "destroy_if"), "{row:?}");
}

#[test]
fn guarded_nonnull_sink_behind_null_return_clears_spurious_summary_conflict() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn destroy_guarded_sink(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void destroy_guarded_sink(void *p) {\n\
    if (!p) {\n\
        return;\n\
    }\n\
    sink_nonnull(p);\n\
}\n";
    let summary = analyze(source, declared, "destroy_guarded_sink");
    let row = &summary.functions["destroy_guarded_sink"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(
        !has_summary_conflict(&summary, "destroy_guarded_sink"),
        "{row:?}"
    );
}

#[test]
fn undeclared_null_guarded_release_wrapper_accepts_nullable_caller() {
    if !clang_available() {
        return;
    }
    let source = "\
static void my_destroy(void *p) {\n\
    if (p == 0) {\n\
        return;\n\
    }\n\
    flb_free(p);\n\
}\n\
void caller(void) {\n\
    void *p = flb_malloc(16);\n\
    my_destroy(p);\n\
}\n";
    let summary = analyze(source, "", "caller");
    let row = &summary.functions["caller"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
}

#[test]
fn two_null_guarded_released_formals_both_weaken() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn pair_destroy(a: ptr<mut, u8>, b: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(a, nullable);\n\
    ensures normal resource_released(b, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void pair_destroy(void *a, void *b) {\n\
    if (a != 0) {\n\
        flb_free(a);\n\
    }\n\
    if (b != 0) {\n\
        flb_free(b);\n\
    }\n\
}\n";
    let summary = analyze(source, declared, "pair_destroy");
    let row = &summary.functions["pair_destroy"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(!has_summary_conflict(&summary, "pair_destroy"), "{row:?}");
}

// --- Negative tests: fail-closed boundaries and genuine conflicts -----------

#[test]
fn unguarded_release_wrapper_keeps_nonnull_summary_conflict() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn rd_free_shape(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "void rd_free_shape(void *p) { flb_free(p); }\n";
    let summary = analyze(source, declared, "rd_free_shape");
    let row = &summary.functions["rd_free_shape"];
    assert_eq!(row.status, AnalysisStatus::Unknown, "{row:?}");
    assert!(has_summary_conflict(&summary, "rd_free_shape"), "{row:?}");
}

#[test]
fn unguarded_nonnull_sink_keeps_summary_conflict() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn bad_destroy(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "void bad_destroy(void *p) { sink_nonnull(p); }\n";
    let summary = analyze(source, declared, "bad_destroy");
    let row = &summary.functions["bad_destroy"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(has_summary_conflict(&summary, "bad_destroy"), "{row:?}");
}

#[test]
fn null_arm_calling_nonnull_sink_refuses_weakening() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn bad_null_arm(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void bad_null_arm(void *p) {\n\
    if (!p) {\n\
        sink_nonnull(p);\n\
        return;\n\
    }\n\
    flb_free(p);\n\
}\n";
    let summary = analyze(source, declared, "bad_null_arm");
    let row = &summary.functions["bad_null_arm"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(has_summary_conflict(&summary, "bad_null_arm"), "{row:?}");
}

#[test]
fn null_arm_leaking_allocation_refuses_weakening() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn leak_on_null_arm(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void leak_on_null_arm(void *p) {\n\
    if (!p) {\n\
        void *q = flb_malloc(8);\n\
        (void)q;\n\
        return;\n\
    }\n\
    flb_free(p);\n\
}\n";
    let summary = analyze(source, declared, "leak_on_null_arm");
    let row = &summary.functions["leak_on_null_arm"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(
        has_summary_conflict(&summary, "leak_on_null_arm"),
        "{row:?}"
    );
}

#[test]
fn null_arm_calling_uncontracted_function_refuses_weakening() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn opaque_on_null_arm(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void opaque_on_null_arm(void *p) {\n\
    if (!p) {\n\
        opaque(p);\n\
        return;\n\
    }\n\
    flb_free(p);\n\
}\n";
    let summary = analyze(source, declared, "opaque_on_null_arm");
    let row = &summary.functions["opaque_on_null_arm"];
    assert_eq!(row.status, AnalysisStatus::Unknown, "{row:?}");
    assert!(
        has_summary_conflict(&summary, "opaque_on_null_arm"),
        "{row:?}"
    );
}

#[test]
fn body_not_releasing_formal_keeps_contradiction() {
    if !clang_available() {
        return;
    }
    let declared = "\
extern fn no_release(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";
    let source = "\
void no_release(void *p) {\n\
    if (!p) {\n\
        return;\n\
    }\n\
}\n";
    let summary = analyze(source, declared, "no_release");
    let row = &summary.functions["no_release"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(has_summary_conflict(&summary, "no_release"), "{row:?}");
}

/// Every case above, replayed and pinned by
/// `locks/inferred_release_nullability.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "inferred_release_nullability",
        "subject",
        "base+declared",
        &verdict_lock::canonical_contracts_sha256(&[("fixture/fq77.qv", BASE_CONTRACTS)]),
        &[
            (
                "otlp_kvpair_destroy_shape_clears_spurious_summary_conflict",
                otlp_kvpair_destroy_shape_clears_spurious_summary_conflict as fn(),
            ),
            (
                "guarded_if_nonnull_release_shape_clears_spurious_summary_conflict",
                guarded_if_nonnull_release_shape_clears_spurious_summary_conflict as fn(),
            ),
            (
                "guarded_nonnull_sink_behind_null_return_clears_spurious_summary_conflict",
                guarded_nonnull_sink_behind_null_return_clears_spurious_summary_conflict as fn(),
            ),
            (
                "undeclared_null_guarded_release_wrapper_accepts_nullable_caller",
                undeclared_null_guarded_release_wrapper_accepts_nullable_caller as fn(),
            ),
            (
                "two_null_guarded_released_formals_both_weaken",
                two_null_guarded_released_formals_both_weaken as fn(),
            ),
            (
                "unguarded_release_wrapper_keeps_nonnull_summary_conflict",
                unguarded_release_wrapper_keeps_nonnull_summary_conflict as fn(),
            ),
            (
                "unguarded_nonnull_sink_keeps_summary_conflict",
                unguarded_nonnull_sink_keeps_summary_conflict as fn(),
            ),
            (
                "null_arm_calling_nonnull_sink_refuses_weakening",
                null_arm_calling_nonnull_sink_refuses_weakening as fn(),
            ),
            (
                "null_arm_leaking_allocation_refuses_weakening",
                null_arm_leaking_allocation_refuses_weakening as fn(),
            ),
            (
                "null_arm_calling_uncontracted_function_refuses_weakening",
                null_arm_calling_uncontracted_function_refuses_weakening as fn(),
            ),
            (
                "body_not_releasing_formal_keeps_contradiction",
                body_not_releasing_formal_keeps_contradiction as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/inferred_release_nullability.verdicts.lock"
    ));
}
