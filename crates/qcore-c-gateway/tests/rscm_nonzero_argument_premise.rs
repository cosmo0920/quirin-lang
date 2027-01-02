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

//! Card `RSCM-NONZERO-ARGUMENT-PREMISE` (gateway rule 94; Lean companion
//! `QCore.RscmNonzeroArgumentPremise` beside `QCore.BitCountBuiltins` and
//! `QCore.BitCountEntryPremise`):
//!
//! Bit-count builtins `__builtin_clz`, `__builtin_ctz`, `__builtin_clzll`,
//! and `__builtin_ctzll` have undefined behavior when their operand is zero.
//! Under rule 94, a call to one of these builtins MUST stay fail-closed
//! (`AnalysisStatus::Unknown`, never `Safe`) unless the path proves the
//! operand nonzero (or carries a closed-unit entry premise discharged at
//! every caller). By contrast, `__builtin_popcount` is defined at zero and
//! requires no nonzero premise.
//!
//! - Negative fail-closed controls:
//!   1. Unguarded `__builtin_clz(x)` stays `Unknown` (never `Safe`).
//!   2. Unguarded `__builtin_ctz(x)` stays `Unknown` (never `Safe`).
//!   3. Unguarded `__builtin_clzll(x)` and `__builtin_ctzll(x)` stay `Unknown`.
//!   4. Zero-literal `__builtin_clz(0u)` and `__builtin_ctz(0u)` stay `Unknown`.
//!   5. Wrong-edge guard (`if (x == 0u) { r = __builtin_clz(x); }`) stays `Unknown`.
//!   6. Mutated operand after guard (`if (x != 0u) { x = 0u; r = __builtin_clz(x); }`)
//!      stays `Unknown`.
//!   7. Narrowed operand (`if (v != 0ull) { r = __builtin_ctz((unsigned int)v); }`)
//!      stays `Unknown`.
//!   8. Closed-unit entry premise called from an unguarded caller stays `Unknown`
//!      naming the unmet entry premise.
//!   9. Bare nonzero literal `__builtin_clz(1u)` without a named guarded object is
//!      conservatively refused as `Unknown` under rule 94's named-object discipline.
//! - Positive controls:
//!   10. Guarded `if (x != 0u) { r = __builtin_clz(x); }` and `__builtin_ctz(x)`,
//!   plus 64-bit `__builtin_clzll(x)` and `__builtin_ctzll(x)`, certify `Safe`
//!   with certificate recheck.
//!   11. Constant nonzero bound to a stable `const unsigned int one = 1u;` under
//!   a nonzero guard (`if (one != 0u)` and `one != 0u ? __builtin_clz(one) : 0`)
//!   certifies `Safe` with certificate recheck.
//!   12. Closed-unit entry premise called from a guarded caller (`if (n != 0u)`)
//!   certifies `Safe` with certificate recheck.
//!   13. `__builtin_popcount(x)` (both on an unguarded parameter `x` and on `0u`)
//!   requires no nonzero guard and certifies `Safe` with certificate recheck.
//!   14. Forgetting `q_free` alongside a guarded `__builtin_clz(x)` is still
//!   caught as `Unsafe` (`Leak`).
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` instead of `size_t` /
// `unsigned long`, no plain `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
int __builtin_popcount(unsigned int x);
";

const CONTRACTS_QV: &str = "\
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

extern fn __builtin_popcount(x: u32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "rscm_nonzero_argument_premise.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic .qv contracts for rscm nonzero argument premise load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent rscm-nonzero-argument-premise test: {reason}");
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

fn run_subject(source: &str) -> SubjectRun {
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

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn unguarded_builtin_clz_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = __builtin_clz(x);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_clz"),
        "expected refusal mentioning `__builtin_clz`, got {run:?}"
    );
}

#[test]
fn unguarded_builtin_ctz_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = __builtin_ctz(x);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_ctz"),
        "expected refusal mentioning `__builtin_ctz`, got {run:?}"
    );
}

#[test]
fn unguarded_builtin_clzll_and_ctzll_stay_unknown() {
    if !clang_available() {
        return;
    }
    for builtin in ["__builtin_clzll", "__builtin_ctzll"] {
        let body = format!(
            "int subject(unsigned long long x) {{\n\
                 void *p = q_alloc();\n\
                 int r = 0;\n\
                 r = {builtin}(x);\n\
                 q_free(p);\n\
                 return r;\n\
             }}"
        );
        let run = run_subject(&body);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{builtin}: {run:?}");
        assert!(
            run.has_refusal(builtin),
            "expected refusal mentioning `{builtin}`, got {run:?}"
        );
    }
}

#[test]
fn zero_literal_builtin_clz_and_ctz_stay_unknown() {
    if !clang_available() {
        return;
    }
    for builtin in ["__builtin_clz", "__builtin_ctz"] {
        let body = format!(
            "int subject(void) {{\n\
                 void *p = q_alloc();\n\
                 int r = 0;\n\
                 r = {builtin}(0u);\n\
                 q_free(p);\n\
                 return r;\n\
             }}"
        );
        let run = run_subject(&body);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{builtin}(0u): {run:?}"
        );
        assert!(
            run.has_refusal(builtin),
            "expected refusal mentioning `{builtin}`, got {run:?}"
        );
    }
}

#[test]
fn wrong_edge_and_mutated_and_narrowed_operands_stay_unknown() {
    if !clang_available() {
        return;
    }
    let wrong_edge = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             if (x == 0u) {\n\
                 r = __builtin_clz(x);\n\
             }\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(wrong_edge.status, AnalysisStatus::Unknown, "{wrong_edge:?}");

    let mutated = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             if (x != 0u) {\n\
                 x = 0u;\n\
                 r = __builtin_clz(x);\n\
             }\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(mutated.status, AnalysisStatus::Unknown, "{mutated:?}");

    let narrowed = run_subject(
        "int subject(unsigned long long v) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             if (v != 0ull) {\n\
                 r = __builtin_ctz((unsigned int)v);\n\
             }\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(narrowed.status, AnalysisStatus::Unknown, "{narrowed:?}");
}

#[test]
fn entry_premise_unguarded_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "static int helper(unsigned int x) {\n\
             return __builtin_clz(x);\n\
         }\n\
         int subject(unsigned int n) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = helper(n);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("bit-count-entry-nonzero:helper:0"),
        "expected unmet entry-premise refusal, got {run:?}"
    );
}

#[test]
fn bare_nonzero_literal_clz_is_conservatively_unknown_under_rule_94() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "int subject(void) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = __builtin_clz(1u);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(
        run.has_refusal("__builtin_clz"),
        "expected conservative refusal for bare literal operand, got {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn guarded_builtin_clz_and_ctz_certify_safe() {
    if !clang_available() {
        return;
    }
    for builtin in ["__builtin_clz", "__builtin_ctz"] {
        let body = format!(
            "int subject(unsigned int x) {{\n\
                 void *p = q_alloc();\n\
                 int r = 0;\n\
                 if (x != 0u) {{\n\
                     r = {builtin}(x);\n\
                 }}\n\
                 q_free(p);\n\
                 return r;\n\
             }}"
        );
        let run = run_subject(&body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{builtin}: {run:?}");
    }
    for builtin in ["__builtin_clzll", "__builtin_ctzll"] {
        let body = format!(
            "int subject(unsigned long long x) {{\n\
                 void *p = q_alloc();\n\
                 int r = 0;\n\
                 if (x != 0ull) {{\n\
                     r = {builtin}(x);\n\
                 }}\n\
                 q_free(p);\n\
                 return r;\n\
             }}"
        );
        let run = run_subject(&body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{builtin}: {run:?}");
    }
}

#[test]
fn guarded_const_nonzero_clz_certifies_safe() {
    if !clang_available() {
        return;
    }
    let branch = run_subject(
        "int subject(void) {\n\
             void *p = q_alloc();\n\
             const unsigned int one = 1u;\n\
             int r = 0;\n\
             if (one != 0u) {\n\
                 r = __builtin_clz(one);\n\
             }\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(branch.status, AnalysisStatus::Safe, "{branch:?}");

    let ternary = run_subject(
        "int subject(void) {\n\
             const unsigned int one = 1u;\n\
             return one != 0u ? __builtin_clz(one) : 0;\n\
         }",
    );
    assert_eq!(ternary.status, AnalysisStatus::Safe, "{ternary:?}");
}

#[test]
fn entry_premise_guarded_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "static int helper(unsigned int x) {\n\
             return __builtin_clz(x);\n\
         }\n\
         int subject(unsigned int n) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             if (n != 0u) {\n\
                 r = helper(n);\n\
             }\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

#[test]
fn builtin_popcount_requires_no_nonzero_guard_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let unguarded_param = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = __builtin_popcount(x);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(
        unguarded_param.status,
        AnalysisStatus::Safe,
        "{unguarded_param:?}"
    );

    let zero_literal = run_subject(
        "int subject(void) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             r = __builtin_popcount(0u);\n\
             q_free(p);\n\
             return r;\n\
         }",
    );
    assert_eq!(
        zero_literal.status,
        AnalysisStatus::Safe,
        "{zero_literal:?}"
    );
}

#[test]
fn guarded_builtin_clz_still_catches_leak_as_unsafe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "int subject(unsigned int x) {\n\
             void *p = q_alloc();\n\
             int r = 0;\n\
             if (x != 0u) {\n\
                 r = __builtin_clz(x);\n\
             }\n\
             return r;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(
        run.has_leak(),
        "expected Leak diagnostic when q_free is omitted, got {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/rscm_nonzero_argument_premise.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "rscm_nonzero_argument_premise",
        "subject",
        "rscm_nonzero_argument_premise",
        &verdict_lock::canonical_contracts_sha256(&[(
            "rscm_nonzero_argument_premise.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "unguarded_builtin_clz_stays_unknown",
                unguarded_builtin_clz_stays_unknown as fn(),
            ),
            (
                "unguarded_builtin_ctz_stays_unknown",
                unguarded_builtin_ctz_stays_unknown as fn(),
            ),
            (
                "unguarded_builtin_clzll_and_ctzll_stay_unknown",
                unguarded_builtin_clzll_and_ctzll_stay_unknown as fn(),
            ),
            (
                "zero_literal_builtin_clz_and_ctz_stay_unknown",
                zero_literal_builtin_clz_and_ctz_stay_unknown as fn(),
            ),
            (
                "wrong_edge_and_mutated_and_narrowed_operands_stay_unknown",
                wrong_edge_and_mutated_and_narrowed_operands_stay_unknown as fn(),
            ),
            (
                "entry_premise_unguarded_caller_stays_unknown",
                entry_premise_unguarded_caller_stays_unknown as fn(),
            ),
            (
                "bare_nonzero_literal_clz_is_conservatively_unknown_under_rule_94",
                bare_nonzero_literal_clz_is_conservatively_unknown_under_rule_94 as fn(),
            ),
            (
                "guarded_builtin_clz_and_ctz_certify_safe",
                guarded_builtin_clz_and_ctz_certify_safe as fn(),
            ),
            (
                "guarded_const_nonzero_clz_certifies_safe",
                guarded_const_nonzero_clz_certifies_safe as fn(),
            ),
            (
                "entry_premise_guarded_caller_certifies_safe",
                entry_premise_guarded_caller_certifies_safe as fn(),
            ),
            (
                "builtin_popcount_requires_no_nonzero_guard_and_certifies_safe",
                builtin_popcount_requires_no_nonzero_guard_and_certifies_safe as fn(),
            ),
            (
                "guarded_builtin_clz_still_catches_leak_as_unsafe",
                guarded_builtin_clz_still_catches_leak_as_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/rscm_nonzero_argument_premise.verdicts.lock"
    ));
}
