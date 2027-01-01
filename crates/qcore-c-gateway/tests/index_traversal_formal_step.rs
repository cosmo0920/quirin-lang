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

//! Card **W43-INDEX-TRAVERSAL-FORMAL-STEP** (Batch 49) — narrowed
//! formal-mutation gate for recognised pointer steps on scalar-pointer
//! formals (`s++`, `++s`, `s += k`, `s = s + k`).
//!
//! Positive admissions require:
//! - single-level scalar pointer formal (`const char *s`, `char *s`, `int *s`),
//! - no out-parameter or custody contract (`uncontracted` or `Borrowed`),
//! - body uses the formal exclusively in read-only observations (`*s`, `s[i]`,
//!   `if (s)`, `s != 0`, `s < end`) and discarded self-steps (`s++`, `++s`,
//!   `s--`, `--s`, `s += k`, `s -= k`, `s = s + k`, `s = s - k`).
//!
//! Fail-closed negative controls keep `Unknown` for:
//! - out-parameter formals (`resource_out`),
//! - custody-taking formals (`resource_owned`, `resource_released`),
//! - written-through formals (`*s = ...`, `s[i] = ...`),
//! - released or call-actual formals (`x_free(s)`, `x_note(s)`),
//! - copied, returned, stored, or address-taken formals (`q = s`, `return s`,
//!   `global = s`, `&s`, `&*s`),
//! - arbitrary reassignments to other pointers (`s = other + 1`, `s = other`),
//! - consumed step results (`char *q = (s += 1)`), and
//! - protected non-scalar pointer formals.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions) and no hosted headers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` at contract positions; no plain `long`/`unsigned long`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); void x_note(void *p); \
struct x_rec { int count; struct x_rec *next; }; \
char *x_global;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_formal_step.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent formal-step test: {reason}");
            false
        }
    }
}

/// Analyse `body` and report it to the verdict lock. `extra` names the contract
/// a test adds to `CONTRACTS` for this case, so the locked source covers it.
fn analyze_with(body: &str, env: &ResourceContracts, extra: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        env,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let (status, diagnostics) = status_and_diagnostics(&result);
    verdict_lock::record_running_case(
        &format!("// added contract: {extra}\n{source}"),
        &format!("{status:?}"),
        diagnostics,
    );
    result
}

fn status_and_diagnostics(result: &UnrestrictedLegacyResult) -> (AnalysisStatus, Vec<String>) {
    let summary: &LegacyProgramSummary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown {
            reason,
            partial: None,
            ..
        } => return (AnalysisStatus::Unknown, vec![format!("unknown:{reason}")]),
    };
    let row = &summary.functions["w"];
    let diagnostics = row
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            other => format!("{other:?}"),
        })
        .collect();
    (row.status, diagnostics)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze_with(body, &contracts(), "none");
    let (status, diagnostics) = status_and_diagnostics(&result);
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "{label}: expected Safe, got {status:?} with {diagnostics:?}\n{body}"
    );
    assert!(
        diagnostics.is_empty(),
        "{label}: expected no diagnostics, got {diagnostics:?}\n{body}"
    );
}

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze_with(body, &contracts(), "none");
    let (status, diagnostics) = status_and_diagnostics(&result);
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "{label}: expected Unknown, got {status:?} with {diagnostics:?}\n{body}"
    );
}

// -- Positive admissions ---------------------------------------------------------

#[test]
fn unary_post_and_pre_increment_formal_steps_certify() {
    expect_safe(
        "post-increment `while (*s) s++;`",
        "void w(const char *s) { while (*s) s++; }",
    );
    expect_safe(
        "pre-increment `while (*s) ++s;`",
        "void w(const char *s) { while (*s) ++s; }",
    );
    expect_safe(
        "for-loop increment `for (; *s; ++s) {}`",
        "int w(const char *s) { int n = 0; for (; *s; ++s) { n++; } return n; }",
    );
}

#[test]
fn compound_assignment_formal_steps_certify() {
    expect_safe(
        "compound step with constant `while (*s) s += 1;`",
        "void w(const char *s) { while (*s) s += 1; }",
    );
    expect_safe(
        "compound step with scalar formal `while (*s) s += k;`",
        "void w(const char *s, int k) { while (*s) s += k; }",
    );
    expect_safe(
        "compound step in for-header `for (; *s; s += 2) {}`",
        "int w(const char *s) { int n = 0; for (; *s; s += 2) { n++; } return n; }",
    );
    expect_safe(
        "compound backward step `if (*s) s -= 1;`",
        "void w(const char *s) { if (*s) s -= 1; }",
    );
}

#[test]
fn self_assignment_addition_formal_steps_certify() {
    expect_safe(
        "plain self-step `while (*s) s = s + 1;`",
        "void w(const char *s) { while (*s) s = s + 1; }",
    );
    expect_safe(
        "plain self-step with scalar variable `while (*s) s = s + k;`",
        "void w(const char *s, int k) { while (*s) s = s + k; }",
    );
    expect_safe(
        "plain self-step with subtraction `if (*s) s = s - 1;`",
        "void w(const char *s) { if (*s) s = s - 1; }",
    );
}

#[test]
fn subscript_read_and_pointer_comparison_with_formal_step_certify() {
    expect_safe(
        "null guard + bound comparison + subscript read + compound step",
        "int w(const char *s, const char *end, int k) { \
         int sum = 0; \
         if (!s) { return 0; } \
         while (s < end && s[0] != 0) { sum += s[0]; s += k; } \
         return sum; }",
    );
    expect_safe(
        "borrowed contract formal still admits read-only self-step",
        "void w(const char *s) { while (*s) s = s + 1; }",
    );
}

#[test]
fn explicit_borrowed_contract_formal_admits_self_step() {
    if !clang_available() {
        return;
    }
    let spec = format!(
        "{CONTRACTS}\n\
         extern fn w(s: ptr<const, u8>) -> unit\n\
         contract {{ requires resource_contract_v1;\n\
                     ensures normal resource_borrowed(s);\n\
                     ensures normal resource_return_none(); }};"
    );
    let env = load_resource_contract_sources(&BTreeMap::from([("borrowed.qv".to_owned(), spec)]))
        .expect("borrowed contract loads");
    for body in [
        "void w(const char *s) { while (*s) s++; }",
        "void w(const char *s) { while (*s) ++s; }",
        "void w(const char *s) { while (*s) s += 1; }",
        "void w(const char *s) { while (*s) s = s + 1; }",
    ] {
        let result = analyze_with(body, &env, "w: resource_borrowed(s)");
        let (status, diagnostics) = status_and_diagnostics(&result);
        assert_eq!(
            status,
            AnalysisStatus::Safe,
            "borrowed formal should certify: {body} => {status:?} {diagnostics:?}"
        );
    }
}

// -- Fail-closed negative controls -----------------------------------------------

#[test]
fn written_through_formals_refuse_every_step_form() {
    for (label, body) in [
        (
            "deref write with s++",
            "void w(char *s) { while (*s) { *s = 0; s++; } }",
        ),
        (
            "deref write with ++s",
            "void w(char *s) { while (*s) { *s = 0; ++s; } }",
        ),
        (
            "deref write with s += 1",
            "void w(char *s) { while (*s) { *s = 0; s += 1; } }",
        ),
        (
            "deref write with s = s + 1",
            "void w(char *s) { while (*s) { *s = 0; s = s + 1; } }",
        ),
        (
            "subscript write with s += 1",
            "void w(char *s) { while (*s) { s[0] = 0; s += 1; } }",
        ),
        (
            "subscript write with s = s + 1",
            "void w(char *s) { while (*s) { s[0] = 0; s = s + 1; } }",
        ),
    ] {
        expect_unknown(label, body);
    }
}

#[test]
fn released_escaped_copied_and_address_taken_formals_refuse() {
    for (label, body) in [
        (
            "released formal with s += 1",
            "void w(char *s) { while (*s) { x_free(s); s += 1; } }",
        ),
        (
            "borrowed call actual with s = s + 1",
            "void w(char *s) { while (*s) { x_note(s); s = s + 1; } }",
        ),
        (
            "returned stepped formal",
            "char *w(char *s) { while (*s) s += 1; return s; }",
        ),
        (
            "escaped to global with s += 1",
            "void w(char *s) { while (*s) s += 1; x_global = s; }",
        ),
        (
            "copied to local with s = s + 1",
            "void w(char *s) { char *q = s; while (*s) s = s + 1; x_note(q); }",
        ),
        (
            "address of formal with s += 1",
            "void w(char *s) { char **p = &s; while (*s) s += 1; (void)p; }",
        ),
        (
            "consumed compound step result",
            "void w(char *s) { char *q = (s += 1); (void)q; }",
        ),
        (
            "consumed plain self-step result",
            "void w(char *s) { char *q = (s = s + 1); (void)q; }",
        ),
    ] {
        expect_unknown(label, body);
    }
}

#[test]
fn arbitrary_reassignment_to_another_pointer_refuses() {
    for (label, body) in [
        (
            "reassignment `s = other + 1`",
            "void w(char *s, char *other) { while (*s) { s = other + 1; } }",
        ),
        (
            "reassignment `s = other` alongside `s++`",
            "void w(char *s, char *other) { while (*s) s++; s = other; }",
        ),
        (
            "reassignment `s = other` alongside `s += 1`",
            "void w(char *s, char *other) { while (*s) s += 1; s = other; }",
        ),
    ] {
        expect_unknown(label, body);
    }
}

/// The self-step of a record pointer formal nothing protects was `Safe` before
/// this card and stays so (user decision 2027-01-02).
#[test]
fn an_unprotected_record_pointer_formal_keeps_its_self_step() {
    for body in [
        "void w(struct x_rec *r) { while (r->count) r += 1; }",
        "void w(struct x_rec *r) { (r)++; }",
    ] {
        expect_safe("record pointer self-step", body);
    }
}

#[test]
fn out_parameter_and_custody_taking_formals_refuse_every_step_form() {
    if !clang_available() {
        return;
    }
    for (mode, param_ty, c_ty) in [
        ("resource_owned(s, nonnull)", "ptr<mut, u8>", "char *"),
        ("resource_released(s, nonnull)", "ptr<mut, u8>", "char *"),
        (
            "resource_out(s, nonnull)",
            "ptr<mut, ptr<mut, u8>>",
            "char **",
        ),
    ] {
        let spec = format!(
            "{CONTRACTS}\n\
             extern fn w(s: {param_ty}) -> unit\n\
             contract {{ requires resource_contract_v1;\n\
                         ensures normal {mode};\n\
                         ensures normal resource_return_none(); }};"
        );
        let env =
            load_resource_contract_sources(&BTreeMap::from([("custody.qv".to_owned(), spec)]))
                .expect("custody contract loads");
        for step in ["s++", "++s", "s += 1", "s = s + 1"] {
            let body = format!("void w({c_ty}s) {{ while (*s) {step}; }}");
            let result = analyze_with(&body, &env, &format!("w(s: {param_ty}): {mode}"));
            let (status, diagnostics) = status_and_diagnostics(&result);
            assert_eq!(
                status,
                AnalysisStatus::Unknown,
                "{mode} with `{step}` must stay Unknown, got {status:?} {diagnostics:?}"
            );
        }
    }
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_formal_step.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_formal_step",
        "w",
        "index_traversal_formal_step",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_formal_step.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "unary_post_and_pre_increment_formal_steps_certify",
                unary_post_and_pre_increment_formal_steps_certify as fn(),
            ),
            (
                "compound_assignment_formal_steps_certify",
                compound_assignment_formal_steps_certify as fn(),
            ),
            (
                "self_assignment_addition_formal_steps_certify",
                self_assignment_addition_formal_steps_certify as fn(),
            ),
            (
                "subscript_read_and_pointer_comparison_with_formal_step_certify",
                subscript_read_and_pointer_comparison_with_formal_step_certify as fn(),
            ),
            (
                "explicit_borrowed_contract_formal_admits_self_step",
                explicit_borrowed_contract_formal_admits_self_step as fn(),
            ),
            (
                "written_through_formals_refuse_every_step_form",
                written_through_formals_refuse_every_step_form as fn(),
            ),
            (
                "released_escaped_copied_and_address_taken_formals_refuse",
                released_escaped_copied_and_address_taken_formals_refuse as fn(),
            ),
            (
                "arbitrary_reassignment_to_another_pointer_refuses",
                arbitrary_reassignment_to_another_pointer_refuses as fn(),
            ),
            (
                "out_parameter_and_custody_taking_formals_refuse_every_step_form",
                out_parameter_and_custody_taking_formals_refuse_every_step_form as fn(),
            ),
            (
                "an_unprotected_record_pointer_formal_keeps_its_self_step",
                an_unprotected_record_pointer_formal_keeps_its_self_step as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_formal_step.verdicts.lock"
    ));
}
