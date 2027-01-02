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

//! Card CG22-CALLBACK-CANDIDATE-CONTRACTS (gateway rules 4a amended, 11p, 13u):
//! a synchronous indirect call whose closed candidate set contains ANY
//! candidate without a contract in force (or whose body is `Unknown` /
//! uncontracted) must stay refused (`Unknown`, never `Safe`) under the join
//! over candidates (`Safe ⊔ Unknown = Unknown`), while a closed candidate set
//! where EVERY candidate has a valid contract (e.g., all `Borrowed`) certifies
//! `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Closed local `int (*fn)(void *)` selected between a contracted
//!      `Borrowed` candidate and an uncontracted candidate
//!      (`fn = c ? r_borrow_code : uncontracted_cb; fn(p);`) stays `Unknown`
//!      (never `Safe`).
//!   2. Closed `static const` table with one contracted `Borrowed` entry and
//!      one uncontracted entry (`TABLE[i & 1](p)`) stays `Unknown` (never
//!      `Safe`).
//!   3. Closed candidate set where one candidate releases `p` while the caller
//!      also frees `p` catches double-free (`Unsafe` / `DoubleRelease`, never
//!      `Safe`).
//! - Positive control:
//!   4. Closed local `fn = c ? r_borrow_code : r_borrow_code_b; fn(p);` where
//!   both candidates are contracted `Borrowed` certifies `Safe` with
//!   certificate recheck.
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
typedef int (*cb_code_t)(void *);
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
int r_borrow_code_b(void *p);
int r_release_code(void *p);
int uncontracted_cb(void *p);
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

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_borrow_code_b(p: ptr<mut, u8>) -> i32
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
        "callback_candidate_contracts.qcore".to_owned(),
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

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn unsafe_(&self) -> bool {
        self.status == AnalysisStatus::Unsafe
    }

    fn has_double_release(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, LegacyDiagnosticKind::DoubleRelease { .. }))
    }

    fn has_refusal(&self, needle: &str) -> bool {
        self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains(needle)
            )
        })
    }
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
// 1. Negative control: closed local selecting contracted vs uncontracted
// ---------------------------------------------------------------------------

#[test]
fn closed_local_with_uncontracted_candidate_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Typedef local `cb_code_t fn = c ? r_borrow_code : uncontracted_cb; fn(p);`
    // rewrites to a branch over both candidates; the uncontracted arm keeps
    // the join at `Unknown` (never `Safe`).
    let res = run("void subject(int c) { void *p = q_alloc(); \
         cb_code_t fn = c ? r_borrow_code : uncontracted_cb; \
         fn(p); q_free(p); }");
    assert!(
        res.unknown() && !res.safe(),
        "closed local with uncontracted candidate must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal("call to uncontracted function `uncontracted_cb`"),
        "refusal must name the uncontracted candidate: {res:?}"
    );

    // Inline function-pointer local `int (*fn)(void *)` with conditional
    // selection between a contracted and uncontracted candidate also stays
    // fail-closed `Unknown` (never `Safe`).
    let inline = run("void subject(int c) { void *p = q_alloc(); \
         int (*fn)(void *) = c ? r_borrow_code : uncontracted_cb; \
         fn(p); q_free(p); }");
    assert!(
        inline.unknown() && !inline.safe(),
        "inline fnptr local with uncontracted candidate must stay Unknown: {inline:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative control: static const table with one uncontracted entry
// ---------------------------------------------------------------------------

#[test]
fn static_const_table_with_uncontracted_entry_stays_unknown() {
    if !clang_available() {
        return;
    }
    let res = run(
        "static int (*const TABLE[2])(void *) = { r_borrow_code, uncontracted_cb }; \
         void subject(int i) { void *p = q_alloc(); TABLE[i & 1](p); q_free(p); }",
    );
    assert!(
        res.unknown() && !res.safe(),
        "static const table with uncontracted entry must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal("call to uncontracted function `uncontracted_cb`"),
        "table refusal must name the uncontracted candidate: {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative control: closed candidate set where one candidate releases `p`
//    while the caller also frees `p` catches double-free (`Unsafe`)
// ---------------------------------------------------------------------------

#[test]
fn closed_candidate_set_with_releasing_candidate_and_caller_free_is_unsafe() {
    if !clang_available() {
        return;
    }
    // Local conditional candidate set: `{r_borrow_code, r_release_code}` + `q_free(p)`.
    let local_res = run("void subject(int c) { void *p = q_alloc(); \
         cb_code_t fn = c ? r_borrow_code : r_release_code; \
         fn(p); q_free(p); }");
    assert!(
        local_res.unsafe_() && !local_res.safe(),
        "releasing candidate + caller free must be Unsafe: {local_res:?}"
    );
    assert!(
        local_res.has_double_release(),
        "releasing candidate + caller free must report DoubleRelease: {local_res:?}"
    );

    // Static const table candidate set: `{r_borrow_code, r_release_code}` + `q_free(p)`.
    let table_res = run(
        "static int (*const TABLE[2])(void *) = { r_borrow_code, r_release_code }; \
         void subject(int i) { void *p = q_alloc(); TABLE[i & 1](p); q_free(p); }",
    );
    assert!(
        table_res.unsafe_() && !table_res.safe(),
        "table with releasing candidate + caller free must be Unsafe: {table_res:?}"
    );
    assert!(
        table_res.has_double_release(),
        "table with releasing candidate + caller free must report DoubleRelease: {table_res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive control: closed candidate set where every candidate is Borrowed
// ---------------------------------------------------------------------------

#[test]
fn closed_candidate_set_all_borrowed_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(int c) { void *p = q_alloc(); \
         cb_code_t fn = c ? r_borrow_code : r_borrow_code_b; \
         fn(p); q_free(p); }",
        "void subject(int c) { void *p = q_alloc(); \
         cb_code_t fn = r_borrow_code; if (c) fn = r_borrow_code_b; \
         fn(p); q_free(p); }",
        "static int (*const TABLE[2])(void *) = { r_borrow_code, r_borrow_code_b }; \
         void subject(int i) { void *p = q_alloc(); TABLE[i & 1](p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "closed candidate set where all candidates are Borrowed must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callback_candidate_contracts.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_candidate_contracts",
        "subject",
        "callback_candidate_contracts",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callback_candidate_contracts.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "closed_local_with_uncontracted_candidate_stays_unknown",
                closed_local_with_uncontracted_candidate_stays_unknown as fn(),
            ),
            (
                "static_const_table_with_uncontracted_entry_stays_unknown",
                static_const_table_with_uncontracted_entry_stays_unknown as fn(),
            ),
            (
                "closed_candidate_set_with_releasing_candidate_and_caller_free_is_unsafe",
                closed_candidate_set_with_releasing_candidate_and_caller_free_is_unsafe as fn(),
            ),
            (
                "closed_candidate_set_all_borrowed_certifies_safe",
                closed_candidate_set_all_borrowed_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_candidate_contracts.verdicts.lock"
    ));
}
