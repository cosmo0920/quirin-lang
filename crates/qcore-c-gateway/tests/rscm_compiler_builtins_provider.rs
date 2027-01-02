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

//! Card `RSCM-COMPILER-BUILTINS-PROVIDER` (Lean companion
//! `QCore.RscmCompilerBuiltinsProvider`):
//!
//! Fail-closed conformance for compiler builtins where no provider crate owns
//! general resource contracts versus explicitly modeled pure builtins:
//!
//! - Negative fail-closed controls (all stay non-`Safe`, never `Safe`):
//!   1. `__builtin_alloca` result passed to `q_free` stays `Unknown`.
//!   2. `__builtin_unreachable()` after live `q_alloc` without `q_free` stays
//!      `Unknown` (never drops the live allocation or certifies `Safe`).
//!   3. `__builtin_trap()` after live `q_alloc` without `q_free` stays
//!      `Unknown`.
//!   4. Unmodeled `__builtin_return_address(0)` stays `Unknown`.
//!   5. Uncontracted `__builtin_bswap32(x)` stays `Unknown`.
//! - Positive controls (certify `Safe` and pass certificate recheck):
//!   6. `__builtin_expect(p != 0, 1)` guarding `q_free(p)` certifies `Safe`.
//!   7. `__builtin_expect(p == 0, 0)` early-return guard before `q_free(p)`
//!   certifies `Safe`.
//!   8. Explicitly contracted pure `__builtin_bswap32(x)` alongside balanced
//!   `q_alloc` / `q_free` certifies `Safe`.
//! - Soundness control:
//!   9. `__builtin_expect(p != 0, 1)` without `q_free(p)` still catches the
//!   leak as `Unsafe` (never `Safe`).
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` instead of `size_t`
//! or `unsigned long`, never plain `long` at contract positions, never
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe declarations: `__SIZE_TYPE__` matches `usize` on both LP64 and
// LLP64; no plain `long` at contract positions, no `typedef enum`.
const BASE_DECLARATIONS: &str = "\
void *q_alloc(__SIZE_TYPE__ n);
void q_free(void *p);
";

const BSWAP_DECLARATION: &str = "\
unsigned int __builtin_bswap32(unsigned int x);
";

const BASE_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

const BSWAP_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn __builtin_bswap32(x: u32) -> u32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
";

fn load_contracts(qv_source: &str) -> ResourceContracts {
    let files = BTreeMap::from([(
        "rscm_compiler_builtins_provider.qv".to_owned(),
        qv_source.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic .qv contracts for rscm_compiler_builtins_provider load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent RSCM-COMPILER-BUILTINS-PROVIDER test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_refusal(&self, needle: &str) -> bool {
        self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains(needle)
            )
        })
    }

    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, LegacyDiagnosticKind::Leak { .. }))
    }
}

fn run_subject_with(declarations: &str, contracts_qv: &str, body: &str) -> SubjectRun {
    let text = format!("{declarations}\n{body}\n");
    let contracts = load_contracts(contracts_qv);
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts,
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result must recheck");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn run_subject(body: &str) -> SubjectRun {
    run_subject_with(BASE_DECLARATIONS, BASE_CONTRACTS_QV, body)
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls (must stay non-Safe)
// ---------------------------------------------------------------------------

/// Negative control 1: `__builtin_alloca` returns stack-frame storage, not a
/// heap allocation; passing it to `q_free` must stay fail-closed (`Unknown`,
/// never `Safe`).
#[test]
fn builtin_alloca_passed_to_q_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void subject(void) {\n\
             void *p = __builtin_alloca(16);\n\
             q_free(p);\n\
         }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_alloca"),
        "expected refusal mentioning `__builtin_alloca`, got {run:?}"
    );
}

/// Negative control 2: uncontracted `__builtin_unreachable()` after a live
/// `q_alloc` without `q_free` must stay fail-closed (`Unknown`, never `Safe`).
#[test]
fn builtin_unreachable_after_live_alloc_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void subject(int flag) {\n\
             void *p = q_alloc(16);\n\
             if (!p) return;\n\
             if (flag) {\n\
                 __builtin_unreachable();\n\
             }\n\
             q_free(p);\n\
         }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_unreachable"),
        "expected refusal mentioning `__builtin_unreachable`, got {run:?}"
    );
}

/// Negative control 3: uncontracted `__builtin_trap()` after a live `q_alloc`
/// without `q_free` must stay fail-closed (`Unknown`, never `Safe`).
#[test]
fn builtin_trap_after_live_alloc_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void subject(int flag) {\n\
             void *p = q_alloc(16);\n\
             if (!p) return;\n\
             if (flag) {\n\
                 __builtin_trap();\n\
             }\n\
             q_free(p);\n\
         }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_trap"),
        "expected refusal mentioning `__builtin_trap`, got {run:?}"
    );
}

/// Negative control 4: unmodeled `__builtin_return_address(0)` must stay
/// fail-closed (`Unknown`, never `Safe`).
#[test]
fn unmodeled_builtin_return_address_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void *subject(void) {\n\
             void *p = q_alloc(16);\n\
             void *ra = __builtin_return_address(0);\n\
             if (p) {\n\
                 q_free(p);\n\
             }\n\
             return ra;\n\
         }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_return_address"),
        "expected refusal mentioning `__builtin_return_address`, got {run:?}"
    );
}

/// Negative control 5: without an explicit `.qv` contract, `__builtin_bswap32`
/// has no provider ownership and must stay fail-closed (`Unknown`, never
/// `Safe`).
#[test]
fn uncontracted_builtin_bswap32_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "unsigned int subject(unsigned int x) {\n\
             void *p = q_alloc(16);\n\
             unsigned int y = __builtin_bswap32(x);\n\
             if (p) {\n\
                 q_free(p);\n\
             }\n\
             return y;\n\
         }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_bswap32"),
        "expected refusal mentioning `__builtin_bswap32`, got {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls (certify Safe and pass certificate recheck)
// ---------------------------------------------------------------------------

/// Positive control 6: explicitly modeled `__builtin_expect(p != 0, 1)`
/// guarding `q_free(p)` certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_builtin_expect_guarding_q_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void subject(void) {\n\
             void *p = q_alloc(16);\n\
             if (__builtin_expect(p != 0, 1)) {\n\
                 q_free(p);\n\
             }\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(run.diagnostics.is_empty(), "{run:?}");
}

/// Positive control 7: `__builtin_expect(p == 0, 0)` early-return guard before
/// `q_free(p)` certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_builtin_expect_early_return_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "void subject(void) {\n\
             void *p = q_alloc(16);\n\
             if (__builtin_expect(p == 0, 0)) {\n\
                 return;\n\
             }\n\
             q_free(p);\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(run.diagnostics.is_empty(), "{run:?}");
}

/// Positive control 8: explicitly contracted pure `__builtin_bswap32`
/// alongside balanced `q_alloc` / `q_free` certifies `Safe` and passes
/// certificate recheck.
#[test]
fn positive_control_contracted_builtin_bswap32_certifies_safe() {
    if !clang_available() {
        return;
    }
    let declarations = format!("{BASE_DECLARATIONS}{BSWAP_DECLARATION}");
    let run = run_subject_with(
        &declarations,
        BSWAP_CONTRACTS_QV,
        "unsigned int subject(unsigned int x) {\n\
             void *p = q_alloc(16);\n\
             unsigned int y = __builtin_bswap32(x);\n\
             if (__builtin_expect(p != 0, 1)) {\n\
                 q_free(p);\n\
             }\n\
             return y;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(run.diagnostics.is_empty(), "{run:?}");
}

// ---------------------------------------------------------------------------
// Soundness control
// ---------------------------------------------------------------------------

/// Soundness control 9: `__builtin_expect(p != 0, 1)` without `q_free(p)`
/// must still catch the leak as `Unsafe` (never `Safe`).
#[test]
fn builtin_expect_without_q_free_catches_leak_as_unsafe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "int subject(void) {\n\
             void *p = q_alloc(16);\n\
             if (__builtin_expect(p != 0, 1)) {\n\
                 return 1;\n\
             }\n\
             return 0;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(
        run.has_leak(),
        "expected Leak diagnostic when q_free is omitted, got {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/rscm_compiler_builtins_provider.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "rscm_compiler_builtins_provider",
        "subject",
        "rscm_compiler_builtins_provider",
        &verdict_lock::canonical_contracts_sha256(&[
            ("rscm_compiler_builtins_provider.qv", BASE_CONTRACTS_QV),
            (
                "rscm_compiler_builtins_provider.bswap_contracts_qv.qv",
                BSWAP_CONTRACTS_QV,
            ),
        ]),
        &[
            (
                "builtin_alloca_passed_to_q_free_stays_non_safe",
                builtin_alloca_passed_to_q_free_stays_non_safe as fn(),
            ),
            (
                "builtin_unreachable_after_live_alloc_without_free_stays_non_safe",
                builtin_unreachable_after_live_alloc_without_free_stays_non_safe as fn(),
            ),
            (
                "builtin_trap_after_live_alloc_without_free_stays_non_safe",
                builtin_trap_after_live_alloc_without_free_stays_non_safe as fn(),
            ),
            (
                "unmodeled_builtin_return_address_stays_non_safe",
                unmodeled_builtin_return_address_stays_non_safe as fn(),
            ),
            (
                "uncontracted_builtin_bswap32_stays_non_safe",
                uncontracted_builtin_bswap32_stays_non_safe as fn(),
            ),
            (
                "positive_control_builtin_expect_guarding_q_free_certifies_safe",
                positive_control_builtin_expect_guarding_q_free_certifies_safe as fn(),
            ),
            (
                "positive_control_builtin_expect_early_return_certifies_safe",
                positive_control_builtin_expect_early_return_certifies_safe as fn(),
            ),
            (
                "positive_control_contracted_builtin_bswap32_certifies_safe",
                positive_control_contracted_builtin_bswap32_certifies_safe as fn(),
            ),
            (
                "builtin_expect_without_q_free_catches_leak_as_unsafe",
                builtin_expect_without_q_free_catches_leak_as_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/rscm_compiler_builtins_provider.verdicts.lock"
    ));
}
