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

//! Card CG07-GENERIC-TOKEN-AST-MATCH (gateway rule 11g): a statement whose
//! `_Generic(...)` selection was rewritten by route 1 (selection-invariant
//! token replacement) or route 2 (Clang `GenericSelectionExpr` lowering) no
//! longer matches its Clang AST node's original tokens for downstream typed
//! readers (`StatementIndex::statement_node`, `Parser::elaboration_node`,
//! `legacy_value_connective`). Any downstream typed access/store/call or
//! unmodeled arm on a `_Generic`-rewritten statement stays fail-closed
//! (`Unknown`, never `Safe`), an unevaluated controlling expression never
//! discharges custody (`Unsafe` leak, never `Safe`), and a `_Generic`
//! selecting a releasing callee on a freed pointer certifies `Unsafe` (never
//! `Safe`).
//!
//! Positive controls confirm that clean `_Generic` selections lowered to a
//! contracted scalar/custody call or scalar literal handled by the ordinary
//! token classifier certify `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, one `subject` function per `source` string).
//! Contracts are synthetic trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Box { int val; void *slot; };
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
int r_borrow_code(void *p);
int r_release_code(void *p);
int opaque_uncontracted(int x);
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

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_release_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "generic_token_ast_match.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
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
// Positive controls: clean `_Generic` lowered to a contracted call or scalar
// ---------------------------------------------------------------------------

#[test]
fn clean_generic_selecting_contracted_call_or_scalar_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Route 1 (selection-invariant): contracted borrow call.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         int v = _Generic((x), int: r_borrow_code(p), default: r_borrow_code(p));\n\
         q_free(p);\n\
         }",
        // Route 2 (Clang-selected): scalar literal.
        "int subject(int x) {\n\
         int v = _Generic((x), int: 1, default: 2);\n\
         return v;\n\
         }",
        // Route 2 (Clang-selected): contracted release call discharges custody.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         int v = _Generic((x), int: r_release_code(p), default: 0);\n\
         }",
        // Route 1 (selection-invariant): identical scalar literal.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         int v = _Generic((x), int: 1, default: 1);\n\
         q_free(p);\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "clean `_Generic` positive control must certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 1: AST-token mismatch on downstream typed
// readers and unmodeled arms
// ---------------------------------------------------------------------------

#[test]
fn generic_rewritten_statement_with_typed_store_or_connective_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Route 1 lowers `_Generic` on a `void *` view store -> Clang AST still
        // spells `_Generic`, so `StatementIndex::statement_node` declines fail-closed.
        "void subject(void *p, int x) {\n\
         *(int *)p = _Generic((x), int: 1, default: 1);\n\
         }",
        // Route 2 lowers `_Generic` on a `void *` view store -> same mismatch.
        "void subject(void *p, int x) {\n\
         *(int *)p = _Generic((x), int: 1, default: 2);\n\
         }",
        // Route 1 lowers `_Generic` inside a value-connective return
        // (mirrors `rd_kafka_conf_validate_single`'s `return !strchr(..) && !strchr(..)`).
        "int subject(void *p, int x) {\n\
         return !_Generic((x), int: r_borrow_code(p), default: r_borrow_code(p))\n\
             && !_Generic((x), int: r_borrow_code(p), default: r_borrow_code(p));\n\
         }",
        // Unmodeled / uncontracted selected arm stays Unknown.
        "void subject(int x) {\n\
         int v = _Generic((x), int: opaque_uncontracted(x), default: 0);\n\
         }",
        // Route 1 selection-invariant uncontracted arm stays Unknown.
        "void subject(int x) {\n\
         int v = _Generic((x), int: opaque_uncontracted(x), default: opaque_uncontracted(x));\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "AST-token mismatch or unmodeled `_Generic` arm must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 2: controlling expression has a resource
// leak / side effect (C11 §6.5.1.1p3: never evaluated)
// ---------------------------------------------------------------------------

#[test]
fn generic_controlling_expression_release_does_not_prevent_leak() {
    if !clang_available() {
        return;
    }
    for source in [
        // Route 2: `r_release_code(p)` in the controlling expression is never
        // evaluated, so `p` leaks (Unsafe, never Safe).
        "void subject(void) {\n\
         void *p = q_alloc();\n\
         int v = _Generic(r_release_code(p), int: 1, default: 2);\n\
         }",
        // Route 1: same with selection-invariant associations.
        "void subject(void) {\n\
         void *p = q_alloc();\n\
         int v = _Generic(r_release_code(p), int: 1, default: 1);\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unsafe,
            "release in unevaluated `_Generic` controlling expression must still leak (Unsafe): {source}\n{res:?}"
        );
        assert!(
            res.diagnostics
                .iter()
                .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
            "expected Leak diagnostic: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 3: `_Generic` selecting a releasing callee on
// an already-freed pointer must be `Unsafe`, never `Safe`
// ---------------------------------------------------------------------------

#[test]
fn generic_selecting_release_on_freed_pointer_is_unsafe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Route 2 selects `r_release_code(p)` after `q_free(p)`.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         q_free(p);\n\
         int v = _Generic((x), int: r_release_code(p), default: 0);\n\
         }",
        // Route 1 lowers selection-invariant `r_release_code(p)` after `q_free(p)`.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         q_free(p);\n\
         int v = _Generic((x), int: r_release_code(p), default: r_release_code(p));\n\
         }",
        // Route 2 selects statement-level `q_free(p)` after `q_free(p)`.
        "void subject(int x) {\n\
         void *p = q_alloc();\n\
         q_free(p);\n\
         _Generic((x), int: q_free(p), default: q_observe(p));\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unsafe,
            "`_Generic` selecting release on freed pointer must be Unsafe: {source}\n{res:?}"
        );
        assert!(
            res.diagnostics
                .iter()
                .any(|d| matches!(d, LegacyDiagnosticKind::DoubleRelease { .. })),
            "expected DoubleRelease diagnostic: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/generic_token_ast_match.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "generic_token_ast_match",
        "subject",
        "generic_token_ast_match",
        &verdict_lock::canonical_contracts_sha256(&[(
            "generic_token_ast_match.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "clean_generic_selecting_contracted_call_or_scalar_certifies_safe",
                clean_generic_selecting_contracted_call_or_scalar_certifies_safe as fn(),
            ),
            (
                "generic_rewritten_statement_with_typed_store_or_connective_stays_unknown",
                generic_rewritten_statement_with_typed_store_or_connective_stays_unknown as fn(),
            ),
            (
                "generic_controlling_expression_release_does_not_prevent_leak",
                generic_controlling_expression_release_does_not_prevent_leak as fn(),
            ),
            (
                "generic_selecting_release_on_freed_pointer_is_unsafe",
                generic_selecting_release_on_freed_pointer_is_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/generic_token_ast_match.verdicts.lock"));
}
