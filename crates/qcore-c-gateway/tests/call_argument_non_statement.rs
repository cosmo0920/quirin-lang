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

//! Card W44-CALL-ARGUMENT-NON-STATEMENT — contracted borrowed-argument calls
//! with typed indirect actuals in non-statement positions: `return`
//! expressions (`return f(p->x)`), branch conditions (`if (f(p->x) == 0)`),
//! and `for` loop clauses (`for (init; cond; incr)`).
//!
//! Negative controls verify that custody-taking callees (releasing),
//! uncontracted callees, freed bases, and unchecked nullable bases stay
//! strictly fail-closed (never `Safe`).
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` instead of `size_t`, no plain
//! `long`/`unsigned long` at contract positions, no `typedef enum`, and no
//! hosted headers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyCfg, LegacyDiagnosticKind, LegacyInstruction,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(__SIZE_TYPE__ n);
void *q_alloc_nullable(__SIZE_TYPE__ n);
void q_free(void *p);
int f_int(int x);
int f_release(void *p);
int uncontracted(int x);
struct item { int x; void *child; };
";

const CONTRACTS_SOURCE: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc_nullable(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn f_int(x: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};

extern fn f_release(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_argument_non_statement.qcore".to_owned(),
        CONTRACTS_SOURCE.to_owned(),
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
            eprintln!("skipping Clang-dependent W44-CALL-ARGUMENT-NON-STATEMENT test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
    cfg: LegacyCfg,
}

impl Run {
    fn calls(&self, callee: &str) -> usize {
        self.cfg
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    &node.instruction,
                    LegacyInstruction::ContractCall { function, .. } if function == callee
                )
            })
            .count()
    }

    fn has_indirect_read_for(&self, base: &str) -> bool {
        self.cfg.nodes.iter().any(|node| {
            matches!(
                &node.instruction,
                LegacyInstruction::IndirectScalarAccess { bases, chains, .. }
                    if bases.iter().any(|b| b == base)
                        || chains.iter().any(|c| c.root == base)
            ) || matches!(
                &node.instruction,
                LegacyInstruction::ContractCall { borrowed_actual_bases, .. }
                    if borrowed_actual_bases.iter().any(|b| b == base)
            )
        })
    }

    fn has_use_after_release(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::UseAfterRelease { .. }))
    }

    fn has_unsupported(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. }))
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

fn analyze(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let result = &summary.functions["subject"];
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        cfg: result.cfg.clone(),
    }
}

// ============================================================================
// Positive cases: return, branch condition, and for clauses (init, cond, incr)
// ============================================================================

#[test]
fn return_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(struct item *p) {
            return f_int(p->x);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn return_scalar_expr_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(struct item *p) {
            return f_int(p->x) == 0;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn if_condition_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int hit = 0;
            if (f_int(p->x) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn for_condition_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = 0; f_int(p->x); i++) {
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn for_init_clause_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = f_int(p->x); i < 4; i++) {
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn for_increment_clause_call_with_borrowed_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = 0; i < 4; f_int(p->x)) {
                i = i + 1;
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn for_all_three_clauses_with_borrowed_member_reads_certify() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = f_int(p->x); f_int(p->x); f_int(p->x)) {
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 3);
    assert!(run.has_indirect_read_for("p"));
}

// ============================================================================
// Negative fail-closed controls: releasing callee
// ============================================================================

#[test]
fn releasing_callee_in_return_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(struct item *p) {
            return f_release(p->child);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn releasing_callee_in_if_condition_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int hit = 0;
            if (f_release(p->child) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn releasing_callee_in_for_clause_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = 0; i < 2; f_release(p->child)) {
                i = i + 1;
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

// ============================================================================
// Negative fail-closed controls: uncontracted callee
// ============================================================================

#[test]
fn uncontracted_callee_in_return_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(struct item *p) {
            return uncontracted(p->x);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn uncontracted_callee_in_if_condition_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int hit = 0;
            if (uncontracted(p->x) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn uncontracted_callee_in_for_clause_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            int count = 0;
            for (int i = uncontracted(p->x); i < 2; i++) {
                count = count + 1;
            }
            q_free(p);
            return count;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{:?}", run.diagnostics);
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

// ============================================================================
// Negative fail-closed controls: freed base (use-after-release)
// ============================================================================

#[test]
fn freed_base_in_return_is_accused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            q_free(p);
            return f_int(p->x);
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert!(run.has_use_after_release(), "{:?}", run.diagnostics);
}

#[test]
fn freed_base_in_if_condition_is_accused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            q_free(p);
            if (f_int(p->x) == 0) {
                return 1;
            }
            return 0;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert!(run.has_use_after_release(), "{:?}", run.diagnostics);
}

#[test]
fn freed_base_in_for_condition_is_accused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            q_free(p);
            for (int i = 0; f_int(p->x); i++) {
                return 1;
            }
            return 0;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert!(run.has_use_after_release(), "{:?}", run.diagnostics);
}

#[test]
fn freed_base_in_for_init_clause_is_accused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            q_free(p);
            for (int i = f_int(p->x); i < 1; i++) {
                return 1;
            }
            return 0;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert!(run.has_use_after_release(), "{:?}", run.diagnostics);
}

#[test]
fn freed_base_in_for_increment_clause_is_accused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc(sizeof(struct item));
            q_free(p);
            for (int i = 0; i < 1; f_int(p->x)) {
                i = i + 1;
            }
            return 0;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert!(run.has_use_after_release(), "{:?}", run.diagnostics);
}

// ============================================================================
// Negative fail-closed controls: unchecked nullable base
// ============================================================================

#[test]
fn unchecked_nullable_base_in_return_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc_nullable(sizeof(struct item));
            int rc = 0;
            if (p != 0) {
                rc = 1;
            }
            int out = rc;
            if (out == 0) {
                return f_int(p->x);
            }
            q_free(p);
            return out;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
}

#[test]
fn unchecked_nullable_base_in_if_condition_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc_nullable(sizeof(struct item));
            int hit = 0;
            if (f_int(p->x) == 0) {
                hit = 1;
            }
            if (p != 0) {
                q_free(p);
            }
            return hit;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
}

#[test]
fn unchecked_nullable_base_in_for_condition_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc_nullable(sizeof(struct item));
            int count = 0;
            for (int i = 0; f_int(p->x); i++) {
                count = count + 1;
            }
            if (p != 0) {
                q_free(p);
            }
            return count;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
}

#[test]
fn unchecked_nullable_base_in_for_init_clause_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc_nullable(sizeof(struct item));
            int count = 0;
            for (int i = f_int(p->x); i < 1; i++) {
                count = count + 1;
            }
            if (p != 0) {
                q_free(p);
            }
            return count;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
}

#[test]
fn unchecked_nullable_base_in_for_increment_clause_refuses() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "int subject(void) {
            struct item *p = q_alloc_nullable(sizeof(struct item));
            int count = 0;
            for (int i = 0; i < 1; f_int(p->x)) {
                i = i + 1;
                count = count + 1;
            }
            if (p != 0) {
                q_free(p);
            }
            return count;
        }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_non_statement.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_non_statement",
        "subject",
        "call_argument_non_statement",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_non_statement.qcore",
            CONTRACTS_SOURCE,
        )]),
        &[
            (
                "return_call_with_borrowed_member_read_certifies",
                return_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "return_scalar_expr_call_with_borrowed_member_read_certifies",
                return_scalar_expr_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "if_condition_call_with_borrowed_member_read_certifies",
                if_condition_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "for_condition_call_with_borrowed_member_read_certifies",
                for_condition_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "for_init_clause_call_with_borrowed_member_read_certifies",
                for_init_clause_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "for_increment_clause_call_with_borrowed_member_read_certifies",
                for_increment_clause_call_with_borrowed_member_read_certifies as fn(),
            ),
            (
                "for_all_three_clauses_with_borrowed_member_reads_certify",
                for_all_three_clauses_with_borrowed_member_reads_certify as fn(),
            ),
            (
                "releasing_callee_in_return_refuses",
                releasing_callee_in_return_refuses as fn(),
            ),
            (
                "releasing_callee_in_if_condition_refuses",
                releasing_callee_in_if_condition_refuses as fn(),
            ),
            (
                "releasing_callee_in_for_clause_refuses",
                releasing_callee_in_for_clause_refuses as fn(),
            ),
            (
                "uncontracted_callee_in_return_refuses",
                uncontracted_callee_in_return_refuses as fn(),
            ),
            (
                "uncontracted_callee_in_if_condition_refuses",
                uncontracted_callee_in_if_condition_refuses as fn(),
            ),
            (
                "uncontracted_callee_in_for_clause_refuses",
                uncontracted_callee_in_for_clause_refuses as fn(),
            ),
            (
                "freed_base_in_return_is_accused",
                freed_base_in_return_is_accused as fn(),
            ),
            (
                "freed_base_in_if_condition_is_accused",
                freed_base_in_if_condition_is_accused as fn(),
            ),
            (
                "freed_base_in_for_condition_is_accused",
                freed_base_in_for_condition_is_accused as fn(),
            ),
            (
                "freed_base_in_for_init_clause_is_accused",
                freed_base_in_for_init_clause_is_accused as fn(),
            ),
            (
                "freed_base_in_for_increment_clause_is_accused",
                freed_base_in_for_increment_clause_is_accused as fn(),
            ),
            (
                "unchecked_nullable_base_in_return_refuses",
                unchecked_nullable_base_in_return_refuses as fn(),
            ),
            (
                "unchecked_nullable_base_in_if_condition_refuses",
                unchecked_nullable_base_in_if_condition_refuses as fn(),
            ),
            (
                "unchecked_nullable_base_in_for_condition_refuses",
                unchecked_nullable_base_in_for_condition_refuses as fn(),
            ),
            (
                "unchecked_nullable_base_in_for_init_clause_refuses",
                unchecked_nullable_base_in_for_init_clause_refuses as fn(),
            ),
            (
                "unchecked_nullable_base_in_for_increment_clause_refuses",
                unchecked_nullable_base_in_for_increment_clause_refuses as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_non_statement.verdicts.lock"
    ));
}
