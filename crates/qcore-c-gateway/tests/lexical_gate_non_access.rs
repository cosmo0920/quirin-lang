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

//! Card W46-LEXICAL-GATE-NON-ACCESS conformance tests.
//!
//! Statements that the boundary or lexical access gate refuses even though
//! they carry no typed memory access must stay refused fail-closed
//! (`AnalysisStatus::Unknown`, never `Safe`) and must never be misclassified
//! as neutral `NoOp` by `typed_path_statement` or `typed_field_access`:
//!
//! - Negative fail-closed controls:
//!   1. Inline assembly (`__asm__ volatile("")`) stays `Unknown`.
//!   2. GNU label-value (`void *t = &&done;`) stays `Unknown`.
//!   3. Opaque pointer-to-integer arithmetic
//!      (`(void *)((__SIZE_TYPE__)p ^ 1)`) stays `Unknown`.
//!   4. Braced statement expression (`({ int x = 1; x; })`) inside a
//!      statement stays `Unknown`.
//! - Positive controls:
//!   5. Clean typed scalar member write (`s->a = 1;`) certifies `Safe` with
//!   certificate recheck.
//!   6. Clean local scalar arithmetic (`int x = a + b;`) certifies `Safe`
//!   with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S {
    int a;
    int b;
};
void *q_alloc(void);
void q_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "lexical_gate_non_access.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent lexical-gate non-access test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: non-access opaque statements stay Unknown
// ---------------------------------------------------------------------------

#[test]
fn negative_inline_asm_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        r#"void subject(void) { __asm__ volatile(""); }"#,
        r#"void subject(void) { void *h = q_alloc(); __asm__ volatile(""); q_free(h); }"#,
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Unknown,
            "inline assembly must stay Unknown (never Safe): {source} -> {outcome:?}"
        );
    }
}

#[test]
fn negative_gnu_label_value_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *t = &&done; (void)t; done: ; }",
        "void subject(void) { void *h = q_alloc(); void *t = &&done; (void)t; done: q_free(h); }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Unknown,
            "GNU label-value `&&done` must stay Unknown (never Safe): {source} -> {outcome:?}"
        );
    }
}

#[test]
fn negative_opaque_pointer_to_integer_arithmetic_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Use `__SIZE_TYPE__` (never plain `unsigned long`) so the cast is LLP64-safe.
    for source in [
        "void subject(void *p) { void *q = (void *)((__SIZE_TYPE__)p ^ 1); (void)q; }",
        "void subject(void) { void *p = q_alloc(); void *q = (void *)((__SIZE_TYPE__)p ^ 1); (void)q; q_free(p); }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Unknown,
            "opaque pointer-to-integer arithmetic must stay Unknown (never Safe): {source} -> {outcome:?}"
        );
    }
}

#[test]
fn negative_braced_statement_expression_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "int opaque_i(void); int subject(void) { int y = ({ int x = opaque_i(); x; }); return y; }",
        "int opaque_i(void); void subject(void) { void *h = q_alloc(); int y = ({ int x = opaque_i(); x; }); (void)y; q_free(h); }",
        "int opaque_i(void); void subject(void) { ({ int x = opaque_i(); x; }); }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Unknown,
            "braced statement expression must stay Unknown (never Safe): {source} -> {outcome:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: clean typed scalar member write and local scalar math
// ---------------------------------------------------------------------------

#[test]
fn positive_clean_typed_scalar_member_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { s->a = 1; }",
        "void subject(struct S *s) { void *h = q_alloc(); s->a = 1; q_free(h); }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Safe,
            "clean typed scalar member write must certify Safe: {source} -> {outcome:?}"
        );
    }
}

#[test]
fn positive_clean_local_scalar_arithmetic_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int a, int b) { int x = a + b; return x; }",
        "int subject(int a, int b) { void *h = q_alloc(); int x = a + b; q_free(h); return x; }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Safe,
            "clean local scalar arithmetic must certify Safe: {source} -> {outcome:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/lexical_gate_non_access.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "lexical_gate_non_access",
        "subject",
        "lexical_gate_non_access",
        &verdict_lock::canonical_contracts_sha256(&[(
            "lexical_gate_non_access.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "negative_inline_asm_stays_unknown",
                negative_inline_asm_stays_unknown as fn(),
            ),
            (
                "negative_gnu_label_value_stays_unknown",
                negative_gnu_label_value_stays_unknown as fn(),
            ),
            (
                "negative_opaque_pointer_to_integer_arithmetic_stays_unknown",
                negative_opaque_pointer_to_integer_arithmetic_stays_unknown as fn(),
            ),
            (
                "negative_braced_statement_expression_stays_unknown",
                negative_braced_statement_expression_stays_unknown as fn(),
            ),
            (
                "positive_clean_typed_scalar_member_write_certifies_safe",
                positive_clean_typed_scalar_member_write_certifies_safe as fn(),
            ),
            (
                "positive_clean_local_scalar_arithmetic_certifies_safe",
                positive_clean_local_scalar_arithmetic_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/lexical_gate_non_access.verdicts.lock"));
}
