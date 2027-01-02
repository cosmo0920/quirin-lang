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

//! Card W47-ALIAS-CALLEE-BORROWED-CLOSURE (gateway rules 5b, 10l, 10o):
//! the `never_bound` closure (`borrowed_actual.rs` / `UntrackedBases` joined
//! with `typed_root_declarations.rs` / `RootDeclarations`) must treat any
//! formal pointer whose address is taken (`&s`), that is passed to an
//! uncontracted call (`opaque(s)`), that is passed to a releasing/non-borrowed
//! callee (`q_free(s)`), or that is reassigned (`s = q_alloc()`) as NOT
//! `never_bound`, keeping subsequent accesses fail-closed (`!safe()`) unless
//! proved live/untracked by the flow, while a formal passed only to contracted
//! `Borrowed` callees (`r_borrow_code(s); s->a = 1;`) stays `never_bound` and
//! certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Formal `struct S *s` passed to an uncontracted call before `s->a = 1;`
//!      stays non-`Safe`.
//!   2. Formal `struct S *s` whose address `&s` is passed to a call (both
//!      uncontracted and contracted `Borrowed`) before `s->a = 1;` stays
//!      non-`Safe`.
//!   3. Formal `struct S *s` passed to `q_free(s)` before `s->a = 1;` stays
//!      non-`Safe`.
//!   4. Formal `struct S *s` reassigned via `s = q_alloc()` (unreleased or
//!      freed before `s->a = 1;`) stays non-`Safe`.
//! - Positive control:
//!   5. Formal `struct S *s` passed only to a contracted `Borrowed` callee
//!   (`r_borrow_code(s); s->a = 1;`) certifies `Safe` with certificate
//!   recheck.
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
    void *p;
};
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
void opaque(void *p);
void opaque_pp(struct S **pp);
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
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "alias_callee_borrowed_closure.qcore".to_owned(),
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

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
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
// 1. Formal passed to an uncontracted call before `s->a = 1;` stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn formal_passed_to_uncontracted_call_before_member_store_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { opaque(s); s->a = 1; }",
        "int subject(struct S *s) { opaque(s); s->a = 1; return s->a; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "formal passed to uncontracted call must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Formal whose address `&s` is passed to a call before `s->a = 1;` stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn formal_address_passed_to_call_before_member_store_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { opaque_pp(&s); s->a = 1; }",
        "void subject(struct S *s) { opaque(&s); s->a = 1; }",
        "void subject(struct S *s) { r_borrow_code(&s); s->a = 1; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "formal whose address &s is passed to a call must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Formal passed to `q_free(s)` before `s->a = 1;` stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn formal_passed_to_release_before_member_store_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { q_free(s); s->a = 1; }",
        "void subject(struct S *s) { r_borrow_code(s); q_free(s); s->a = 1; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "formal passed to q_free(s) before member store must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Formal reassigned via `s = q_alloc()` stays non-Safe when not proved live/released
// ---------------------------------------------------------------------------

#[test]
fn formal_reassigned_from_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { s = q_alloc(); s->a = 1; }",
        "void subject(struct S *s) { s = q_alloc(); q_free(s); s->a = 1; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "formal reassigned from q_alloc() without balanced live flow must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive control: formal passed only to contracted Borrowed callee certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn formal_passed_only_to_contracted_borrowed_callee_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct S *s) { r_borrow_code(s); s->a = 1; }",
        "int subject(struct S *s) { int rc = r_borrow_code(s); s->a = 1; return rc; }",
        "void subject(struct S *s) { s->a = 1; }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "formal passed only to contracted Borrowed callee must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/alias_callee_borrowed_closure.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "alias_callee_borrowed_closure",
        "subject",
        "alias_callee_borrowed_closure",
        &verdict_lock::canonical_contracts_sha256(&[(
            "alias_callee_borrowed_closure.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "formal_passed_to_uncontracted_call_before_member_store_stays_non_safe",
                formal_passed_to_uncontracted_call_before_member_store_stays_non_safe as fn(),
            ),
            (
                "formal_address_passed_to_call_before_member_store_stays_non_safe",
                formal_address_passed_to_call_before_member_store_stays_non_safe as fn(),
            ),
            (
                "formal_passed_to_release_before_member_store_stays_non_safe",
                formal_passed_to_release_before_member_store_stays_non_safe as fn(),
            ),
            (
                "formal_reassigned_from_alloc_stays_non_safe",
                formal_reassigned_from_alloc_stays_non_safe as fn(),
            ),
            (
                "formal_passed_only_to_contracted_borrowed_callee_certifies_safe",
                formal_passed_only_to_contracted_borrowed_callee_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/alias_callee_borrowed_closure.verdicts.lock"
    ));
}
