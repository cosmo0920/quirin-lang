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

//! Card **W44-CONDITION-CALL-ASSIGNMENT**: condition-call assignments
//! `(DEST = CALL(...))` for resource-free call results into non-custody
//! formal parameters, opaque (`void *` / typedef) locals, and typed scalar
//! deref/member destinations (`*out = f()`, `p->f = f()`, `s.f = f()`,
//! `(&s)->f = f()`), while keeping custody/owned results, descriptor names,
//! custody formals, union/untyped/pointer-member destinations, and re-read
//! destinations strictly fail-closed (`Unknown`).
//!
//! LLP64-safe: uses `__SIZE_TYPE__` (no plain `long`/`unsigned long` at
//! contract positions).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void *opaque_handle_t;
typedef int status_code_t;
struct Status { int code; void *ptr; };
union Dual { int code; void *ptr; };
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
int r_release_code(void *p);
void *r_wrap(void *p);
void *r_view(void *p);
int k_open(const char *path);
int k_close(int fd);
";

const BRANCH_REFUSAL: &str = "unmodeled call, aggregate or indirect access in branch condition";

const CONTRACT_FILES: [(&str, &str); 4] = [
    (
        "descriptor_generic.qv",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    ),
    ("q_base.qv", include_str!("fixtures/contracts/q_base.qv")),
    (
        "r_return_call.qv",
        include_str!("fixtures/contracts/r_return_call.qv"),
    ),
    (
        "r_view_derived.qv",
        "module contract;\n\
             extern fn r_view(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 ensures normal resource_borrowed(p);\n\
                 ensures normal resource_return_borrowed_from(p, nullable);\n\
             };\n",
    ),
];

fn contracts() -> ResourceContracts {
    let sources = CONTRACT_FILES
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect::<BTreeMap<_, _>>();
    load_resource_contract_sources(&sources)
        .expect("W44-CONDITION-CALL-ASSIGNMENT fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W44-CONDITION-CALL-ASSIGNMENT test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn refused_branch(&self) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == BRANCH_REFUSAL)
        })
    }

    fn has_use_after_release(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::UseAfterRelease { .. }))
    }

    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("fixture projects partially")
        }
    }
}

fn analyze(function_src: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{function_src}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let result = &summary.functions["subject"];
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

#[test]
fn non_custody_scalar_and_pointer_formals_admit_resource_free_calls() {
    if !clang_available() {
        return;
    }
    // Non-custody scalar formal assigned a resource-free return code.
    let run = analyze(
        "void subject(int err) {
            void *p = q_alloc();
            if ((err = r_borrow_code(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());

    // Non-custody pointer formal assigned a derived (resource-free) pointer.
    let run = analyze(
        "void subject(void *cur) {
            void *p = q_alloc();
            if ((cur = r_view(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());

    // Typedef'd scalar formal in a loop condition.
    let run = analyze(
        "void subject(status_code_t rc) {
            void *p = q_alloc();
            while ((rc = r_borrow_code(p)) != 0) { break; }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

#[test]
fn opaque_void_and_typedef_locals_admit_resource_free_calls() {
    if !clang_available() {
        return;
    }
    // `void *` local assigned a derived (resource-free) result.
    let run = analyze(
        "void subject(void) {
            void *p = q_alloc();
            void *view;
            if ((view = r_view(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());

    // Typedef'd opaque pointer and typedef'd scalar locals.
    let run = analyze(
        "void subject(void) {
            void *p = q_alloc();
            opaque_handle_t h;
            status_code_t rc;
            if ((h = r_view(p)) != 0 && (rc = r_borrow_code(p)) == 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());
}

#[test]
fn typed_scalar_deref_and_member_destinations_admit_resource_free_calls() {
    if !clang_available() {
        return;
    }
    // Typed scalar dereference `*out = f(p)` with a formal `int *out`.
    let run = analyze(
        "void subject(int *out) {
            void *p = q_alloc();
            if ((*out = r_borrow_code(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());

    // Typed scalar struct member `s->code = f(p)` through a pointer formal.
    let run = analyze(
        "void subject(struct Status *s) {
            void *p = q_alloc();
            if ((s->code = r_borrow_code(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());

    // Local struct member `s.code = f(p)` and `(&s)->code = f(p)`.
    let run = analyze(
        "void subject(void) {
            struct Status s;
            void *p = q_alloc();
            if ((s.code = r_borrow_code(p)) != 0 || ((&s)->code = r_borrow_code(p)) < 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.refused_branch());
}

#[test]
fn scalar_store_preserves_dereference_and_custody_checks() {
    if !clang_available() {
        return;
    }
    // Use-after-release on the dereferenced scalar pointer `*out` is caught.
    let run = analyze(
        "void subject(void) {
            int *out = (int *)q_alloc();
            void *p = q_alloc();
            q_free(out);
            if ((*out = r_borrow_code(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_use_after_release(), "{run:?}");

    // Use-after-release on `s->code` when the call itself releases `s` is caught.
    let run = analyze(
        "void subject(void) {
            struct Status *s = (struct Status *)q_alloc();
            if ((s->code = r_release_code(s)) != 0) { }
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_use_after_release(), "{run:?}");

    // Short-circuited release into `*out` still reports the leak on the skipped path.
    let run = analyze(
        "void subject(int flag, int *out) {
            void *p = q_alloc();
            if (flag && (*out = r_release_code(p)) != 0) { }
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_leak(), "{run:?}");
}

#[test]
fn owned_and_custody_results_into_extended_destinations_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    // Owned result into a pointer formal parameter stays Unknown.
    let run = analyze(
        "void subject(void *cur) {
            if ((cur = q_alloc()) != 0) { }
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Custody formal (passed to `q_free`) stays Unknown even for a resource-free call.
    let run = analyze(
        "void subject(void *cur) {
            void *p = q_alloc();
            if ((cur = r_wrap(p)) != 0) { }
            q_free(cur);
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Owned descriptor result into `*out` or `s->code` stays Unknown.
    let run = analyze(
        "void subject(int *out) {
            if ((*out = k_open(\"x\")) >= 0) { }
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    let run = analyze(
        "void subject(struct Status *s) {
            if ((s->code = k_open(\"x\")) >= 0) { }
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");
}

#[test]
fn descriptor_union_pointer_member_and_reread_destinations_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    // Descriptor name assigned a resource-free call stays Unknown.
    let run = analyze(
        "void subject(void) {
            void *p = q_alloc();
            int fd = k_open(\"x\");
            if ((fd = r_borrow_code(p)) != 0) { }
            k_close(fd);
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Union member destination stays Unknown.
    let run = analyze(
        "void subject(union Dual *u) {
            void *p = q_alloc();
            if ((u->code = r_borrow_code(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Pointer member destination (`s->ptr = r_wrap(p)`) stays Unknown.
    let run = analyze(
        "void subject(struct Status *s) {
            void *p = q_alloc();
            if ((s->ptr = r_wrap(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Untyped / double-pointer deref (`void **out`) stays Unknown.
    let run = analyze(
        "void subject(void **out) {
            void *p = q_alloc();
            if ((*out = r_wrap(p)) != 0) { }
            q_free(p);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.refused_branch(), "{run:?}");

    // Re-read of destination in the same operand (formal, `*out`, `s->code`) stays Unknown.
    for body in [
        "void subject(int err) { void *p = q_alloc(); if ((err = r_borrow_code(p)) == err) { } q_free(p); }",
        "void subject(int *out) { void *p = q_alloc(); if ((*out = r_borrow_code(p)) == *out) { } q_free(p); }",
        "void subject(struct Status *s) { void *p = q_alloc(); if ((s->code = r_borrow_code(p)) == s->code) { } q_free(p); }",
    ] {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{body}: {run:?}");
        assert!(run.refused_branch(), "{body}: {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_assignment.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_assignment",
        "subject",
        "condition_call_assignment",
        &verdict_lock::canonical_contracts_sha256(&CONTRACT_FILES),
        &[
            (
                "non_custody_scalar_and_pointer_formals_admit_resource_free_calls",
                non_custody_scalar_and_pointer_formals_admit_resource_free_calls as fn(),
            ),
            (
                "opaque_void_and_typedef_locals_admit_resource_free_calls",
                opaque_void_and_typedef_locals_admit_resource_free_calls as fn(),
            ),
            (
                "typed_scalar_deref_and_member_destinations_admit_resource_free_calls",
                typed_scalar_deref_and_member_destinations_admit_resource_free_calls as fn(),
            ),
            (
                "scalar_store_preserves_dereference_and_custody_checks",
                scalar_store_preserves_dereference_and_custody_checks as fn(),
            ),
            (
                "owned_and_custody_results_into_extended_destinations_stay_fail_closed",
                owned_and_custody_results_into_extended_destinations_stay_fail_closed as fn(),
            ),
            (
                "descriptor_union_pointer_member_and_reread_destinations_stay_fail_closed",
                descriptor_union_pointer_member_and_reread_destinations_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_assignment.verdicts.lock"
    ));
}
