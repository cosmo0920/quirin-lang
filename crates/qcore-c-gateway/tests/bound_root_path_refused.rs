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

//! Card CG10-BOUND-ROOT-PATH-REFUSED (gateway rules 11d / 118):
//! a typed-place root that the body may bind (`bound_untracked_roots`) must
//! stay refused (`Unknown`, never `Safe`) on any path after an earlier refusal
//! (an uncontracted call, a refused indirect write, an unknown-alias step, a
//! branch-joined path where one incoming arm had a refusal, or rebinding the
//! root through a refused expression).
//!
//! Positive controls confirm that a bound root initialized from a non-null
//! borrowed contract call with no intervening refusal certifies `Safe` with
//! certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string). Contracts are
//! synthetic trusted test assumptions, not library facts.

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
struct Inner { void *p; int x; };
struct Node { int a; struct Inner in; struct Node *next; };
void *x_get(void *p);
void *x_find(void *p);
void x_observe(void *p);
void x_free(void *p);
void x_opaque(void *p);
void *x_opaque_ptr(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn x_get(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn x_find(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_interior(p, nullable);
};

extern fn x_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "bound_root_path_refused.qcore".to_owned(),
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
// Negative control 1: Bound root accessed after an uncontracted call
// ---------------------------------------------------------------------------

#[test]
fn bound_root_after_uncontracted_call_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_opaque(o);\n\
         r->a = 1;\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_opaque(o);\n\
         r->in.x = 1;\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_opaque(o);\n\
         x_observe(&r->in);\n\
         }",
        // Rebinding to a clean borrowed call after the uncontracted call does
        // not clear `state.unmodeled`: the path stays refused.
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_opaque(o);\n\
         r = x_get(o);\n\
         r->a = 1;\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "bound root after uncontracted call must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative control 2: Bound root accessed after a refused indirect write
// ---------------------------------------------------------------------------

#[test]
fn bound_root_after_refused_indirect_write_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // Pointer-valued member store through a bound-untracked root is refused
        // and poisons the path for subsequent scalar/chain accesses.
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         r->next = o;\n\
         r->a = 1;\n\
         }",
        // Refused indirect scalar write through an unguarded nullable root
        // poisons the path for a subsequent bound-untracked root access.
        "void subject(struct Node *o) {\n\
         struct Node *u = x_find(o);\n\
         struct Node *r = x_get(o);\n\
         u->a = 1;\n\
         r->in.x = 2;\n\
         }",
        // Refused indirect pointer write through a double-pointer formal
        // poisons the path for a subsequent bound-untracked root access.
        "void subject(struct Node *o, struct Node **pp) {\n\
         struct Node *r = x_get(o);\n\
         *pp = o;\n\
         r->a = 1;\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "bound root after refused indirect write must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative control 3: Bound root accessed after branch join with one refused arm
// ---------------------------------------------------------------------------

#[test]
fn bound_root_after_branch_join_with_one_refused_arm_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // Uncontracted call on the `then` arm poisons the joined path.
        "void subject(struct Node *o, int cond) {\n\
         struct Node *r = x_get(o);\n\
         if (cond) { x_opaque(o); }\n\
         r->a = 1;\n\
         }",
        // Uncontracted call on the `else` arm poisons the joined path.
        "void subject(struct Node *o, int cond) {\n\
         struct Node *r = x_get(o);\n\
         if (cond) { x_observe(r); } else { x_opaque(o); }\n\
         x_observe(&r->in);\n\
         }",
        // Refused release (unknown alias) on one arm poisons the joined path.
        "void subject(struct Node *o, int cond) {\n\
         struct Node *r = x_get(o);\n\
         if (cond) { x_free(r); }\n\
         r->in.x = 1;\n\
         }",
        // Refused indirect write on one arm poisons the joined path.
        "void subject(struct Node *o, int cond) {\n\
         struct Node *r = x_get(o);\n\
         if (cond) { r->next = o; }\n\
         r->a = 1;\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "bound root after branch join with a refused arm must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative control 4: Bound root rebound through a refused expression
// ---------------------------------------------------------------------------

#[test]
fn bound_root_rebound_through_refused_expression_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // Direct rebind from an uncontracted pointer-returning call.
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         r = (struct Node *)x_opaque_ptr(o);\n\
         r->a = 1;\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         r = (struct Node *)x_opaque_ptr(o);\n\
         r->in.x = 1;\n\
         }",
        // Rebinding back to a clean borrowed call after a refused rebind still
        // keeps the path refused.
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         r = (struct Node *)x_opaque_ptr(o);\n\
         r = x_get(o);\n\
         r->a = 1;\n\
         }",
        // Rebinding through a refused pointer-arithmetic indirect load.
        "void subject(struct Node *o, struct Node **pp) {\n\
         struct Node *r = x_get(o);\n\
         r = (struct Node *)((char *)*pp + 1);\n\
         r->a = 1;\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "bound root rebound through refused expression must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive control: Bound root from non-null borrowed contract call, no refusal
// ---------------------------------------------------------------------------

#[test]
fn bound_root_from_non_null_borrowed_call_without_refusal_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         r->a = 1;\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_observe(r);\n\
         r->in.x = 1;\n\
         x_observe(&r->in);\n\
         }",
        "void subject(struct Node *o, int cond) {\n\
         struct Node *r = x_get(o);\n\
         if (cond) { x_observe(r); } else { r->a = 1; }\n\
         r->in.x = 2;\n\
         }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "bound root from non-null borrowed call without refusal must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/bound_root_path_refused.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bound_root_path_refused",
        "subject",
        "bound_root_path_refused",
        &verdict_lock::canonical_contracts_sha256(&[(
            "bound_root_path_refused.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "bound_root_after_uncontracted_call_stays_refused",
                bound_root_after_uncontracted_call_stays_refused as fn(),
            ),
            (
                "bound_root_after_refused_indirect_write_stays_refused",
                bound_root_after_refused_indirect_write_stays_refused as fn(),
            ),
            (
                "bound_root_after_branch_join_with_one_refused_arm_stays_refused",
                bound_root_after_branch_join_with_one_refused_arm_stays_refused as fn(),
            ),
            (
                "bound_root_rebound_through_refused_expression_stays_refused",
                bound_root_rebound_through_refused_expression_stays_refused as fn(),
            ),
            (
                "bound_root_from_non_null_borrowed_call_without_refusal_certifies_safe",
                bound_root_from_non_null_borrowed_call_without_refusal_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/bound_root_path_refused.verdicts.lock"));
}
