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

//! Card CG14-DECLARATION-FORMS (gateway rules 11f / 38h): conformance boundary
//! for aggregate and multi-declarator declaration forms.
//!
//! Positive controls:
//! - Single automatic aggregate zero-initialization (`struct S s = {0};`)
//!   certifies `Safe` with certificate recheck.
//! - Uninitialized multi-declarator scalar declarations (`int a, b; a = 1; b = 2;`)
//!   certify `Safe` with certificate recheck.
//!
//! Negative fail-closed controls (must stay `!safe()`, never silently drop an
//! acquisition or flip `Unknown`/`Unsafe` to `Safe`):
//! - Initialized multi-declarator aggregate (`struct S a = {0}, b = {0};`).
//! - Multi-declarator pointer declaration with custody acquisition
//!   (`void *p = q_alloc(), *q = q_alloc();` and typedef-spelled forms
//!   `vp_t p = 0, q = q_alloc();` / `vp_t p = q_alloc(), q = p;`).
//! - Non-automatic aggregate declaration (`register struct S s = {0};`), and
//!   `static` / `_Thread_local` aggregate declarations with custody use
//!   (`static struct S s = {0}; s.p = q_alloc();`,
//!   `static struct S s = {0}; if (s.p) q_free(s.p);`).
//! - Aggregate initialized with an uncontracted call or custody acquisition
//!   (`struct S s = { .p = uncontracted_ptr() };`,
//!   `struct S s = { .a = uncontracted_int() };`,
//!   `struct S s = uncontracted_struct();`).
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

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef int my_int;
typedef void *vp_t;
struct Plain { int a; int b; };
struct S { int a; void *p; };
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
void *uncontracted_ptr(void);
int uncontracted_int(void);
struct Plain uncontracted_plain(void);
struct S uncontracted_struct(void);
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
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "aggregate_declaration_forms.qcore".to_owned(),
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
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn positive_single_automatic_aggregate_zero_init_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(void) { struct S s = {0}; return s.a; }",
        "int subject(void) { struct S s = { .a = 1 }; return s.a; }",
        "int subject(void) { struct Plain p = {0}; return p.a + p.b; }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "single automatic aggregate zero-init must certify Safe: {source}\n{res:?}"
        );
    }
}

#[test]
fn positive_uninitialized_multi_declarator_scalar_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(void) { int a, b; a = 1; b = 2; return a + b; }",
        "int subject(void) { my_int a, b; a = 1; b = 2; return a + b; }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "uninitialized multi-declarator scalar declaration must certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn negative_initialized_multi_declarator_aggregate_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(void) { struct S a = {0}, b = {0}; return a.a + b.a; }",
        "int subject(void) { struct Plain a = {0}, b = {0}; return a.a + b.a; }",
        "int subject(void) { struct { int x; void *p; } a = {0}, b = {0}; return a.x + b.x; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "initialized multi-declarator aggregate must stay refused: {source}\n{res:?}"
        );
    }
}

#[test]
fn negative_multi_declarator_pointer_with_acquisition_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // Two pointer acquisitions in one multi-declarator statement where the
        // second is not freed: must never silently drop the second acquisition.
        "void subject(void) { void *p = q_alloc(), *q = q_alloc(); q_free(p); }",
        // Second declarator acquires while first is null (must never drop or misbind).
        "void subject(void) { void *p = 0, *q = q_alloc(); q_free(p); }",
        // Typedef-spelled pointer multi-declarator: no `*` after `,`, must never
        // bind `q_alloc()` to `p` or drop sibling alias `q = p`.
        "void subject(void) { vp_t p = 0, q = q_alloc(); q_free(p); }",
        "void subject(void) { vp_t p = q_alloc(), q = p; q_free(p); q_observe(q); }",
        "void subject(void) { vp_t p = q_alloc(), q = q_alloc(); q_free(p); q_free(q); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "multi-declarator pointer declaration with acquisition must stay refused: {source}\n{res:?}"
        );
    }
}

#[test]
fn negative_non_automatic_and_static_aggregate_declarations_stay_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // `register` has non-null storageClass: directly refused by CG14 `aggregate_declaration`.
        "int subject(void) { register struct S s = {0}; return s.a; }",
        // `static` and `_Thread_local` aggregate declarations are never lowered by CG14 as
        // automatic per-call zero-init: custody store or release on their fields stays refused.
        "void subject(void) { static struct S s = {0}; s.p = q_alloc(); }",
        "void subject(void) { static struct S s = {0}; if (s.p) q_free(s.p); }",
        "void subject(void) { static _Thread_local struct S s = {0}; s.p = q_alloc(); }",
        "void subject(void) { static _Thread_local struct S s = {0}; if (s.p) q_free(s.p); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "non-automatic or static/TLS aggregate custody declaration must stay refused: {source}\n{res:?}"
        );
    }
}

#[test]
fn negative_aggregate_initialized_with_uncontracted_or_acquiring_call_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(void) { struct S s = { .p = uncontracted_ptr() }; return s.a; }",
        "int subject(void) { struct S s = { .a = uncontracted_int() }; return s.a; }",
        "int subject(void) { struct Plain p = uncontracted_plain(); return p.a; }",
        "int subject(void) { struct S s = uncontracted_struct(); return s.a; }",
        "void subject(void) { struct S s = { .p = q_alloc() }; q_free(s.p); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "aggregate initialized with uncontracted/acquiring call must stay refused: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/aggregate_declaration_forms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "aggregate_declaration_forms",
        "subject",
        "aggregate_declaration_forms",
        &verdict_lock::canonical_contracts_sha256(&[(
            "aggregate_declaration_forms.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "positive_single_automatic_aggregate_zero_init_certifies_safe",
                positive_single_automatic_aggregate_zero_init_certifies_safe as fn(),
            ),
            (
                "positive_uninitialized_multi_declarator_scalar_certifies_safe",
                positive_uninitialized_multi_declarator_scalar_certifies_safe as fn(),
            ),
            (
                "negative_initialized_multi_declarator_aggregate_stays_refused",
                negative_initialized_multi_declarator_aggregate_stays_refused as fn(),
            ),
            (
                "negative_multi_declarator_pointer_with_acquisition_stays_refused",
                negative_multi_declarator_pointer_with_acquisition_stays_refused as fn(),
            ),
            (
                "negative_non_automatic_and_static_aggregate_declarations_stay_refused",
                negative_non_automatic_and_static_aggregate_declarations_stay_refused as fn(),
            ),
            (
                "negative_aggregate_initialized_with_uncontracted_or_acquiring_call_stays_refused",
                negative_aggregate_initialized_with_uncontracted_or_acquiring_call_stays_refused
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/aggregate_declaration_forms.verdicts.lock"
    ));
}
