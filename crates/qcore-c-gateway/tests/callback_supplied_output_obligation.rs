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

//! Card `CALLBACK-SUPPLIED-OUTPUT-OBLIGATION` (contract spec §C04.19, gateway
//! rules 13u–13v; Lean companion `QCore.CallbackSuppliedOutputObligation`):
//!
//! When a callback slot supplies a pointer actual (`_`,
//! `CallbackActual::Supplied`) — such as a `void **out` parameter through which
//! a callback candidate hands back an owned object — or when a candidate
//! returns an owned pointer, `C04.19`'s identity composition does not compose
//! that output obligation into the caller's custody state. Such candidates MUST
//! be classified as `CandidateClass::Effectful` (or `Missing` if uncontracted)
//! and MUST stay fail-closed (`AnalysisStatus::Unknown`, never `Safe`).
//!
//! - Negative fail-closed controls:
//!   1. Unit classification/decision over `.qv` contracts refuses `resource_out`
//!      (nonnull and nullable), `resource_return_owned`, mixed closed sets, and
//!      uncontracted candidates, while admitting pure borrowed identity sets.
//!   2. Invoking a callback slot whose candidate declares
//!      `resource_out(out, nonnull)` at a supplied `void **out` actual stays
//!      `Unknown` (`callback-effectful`, never `Safe`).
//!   3. Invoking a callback slot whose candidate declares
//!      `resource_out(out, nullable)` at a supplied `void **out` actual stays
//!      `Unknown` (`callback-effectful`, never `Safe`).
//!   4. Invoking a callback slot whose static C candidate body allocates an
//!      owned pointer into `*out = q_alloc()` without discharging it stays
//!      non-`Safe` (`Unknown`).
//!   5. Invoking a callback slot whose candidate returns an owned pointer
//!      (`resource_return_owned(nonnull)`) stays `Unknown` (`callback-effectful`,
//!      never `Safe`).
//!   6. Invoking a callback slot with a mixed candidate selection
//!      (`cb_pure_borrowed` vs. `cb_out_nonnull`) stays `Unknown` (never `Safe`).
//!   7. Invoking a callback slot with an uncontracted candidate writing an
//!      output stays `Unknown` (`callback-uncontracted`, never `Safe`).
//! - Positive controls:
//!   8. Direct contracted `out_alloc(&out)` followed by `q_free(out)` certifies
//!   `Safe` with certificate recheck.
//!   9. Direct contracted `out_alloc(&out)` without `q_free(out)` is caught as
//!   `Unsafe` (`Leak`).
//!   10. Pure borrowed callback slot invocation (`cb_pure_borrowed`) alongside
//!   tracked allocation (`q_alloc`/`q_free`) certifies `Safe` with
//!   certificate recheck.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::callback_contracts::{
    CandidateClass, Decision, EFFECTFUL, UNCONTRACTED, classify, decide,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackActual;

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` instead of `size_t` /
// `unsigned long`, no plain `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
typedef int (*out_cb_t)(void *ctx, void **out);
typedef void *(*ret_cb_t)(void *ctx);
void *q_alloc(void);
void q_free(void *p);
void out_alloc(void **out);
int invoke_out_slot(out_cb_t cb, void *ctx);
int invoke_ret_slot(ret_cb_t cb, void *ctx);
int cb_pure_borrowed(void *ctx, void **out);
int cb_out_nonnull(void *ctx, void **out);
int cb_out_nullable(void *ctx, void **out);
int cb_uncontracted_out(void *ctx, void **out);
void *cb_return_owned(void *ctx);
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

extern fn out_alloc(out: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nonnull);
    ensures normal resource_return_none();
};

extern fn invoke_out_slot(cb: fnptr, ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_callback_invoked(cb, ctx, _);
    ensures normal resource_return_none();
};

extern fn invoke_ret_slot(cb: fnptr, ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_callback_invoked(cb, ctx);
    ensures normal resource_return_none();
};

extern fn cb_pure_borrowed(ctx: ptr<mut, u8>, out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(out);
    ensures normal resource_return_none();
};

extern fn cb_out_nonnull(ctx: ptr<mut, u8>, out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_out(out, nonnull);
    ensures normal resource_return_none();
};

extern fn cb_out_nullable(ctx: ptr<mut, u8>, out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_out(out, nullable);
    ensures normal resource_return_none();
};

extern fn cb_return_owned(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_return_owned(nonnull);
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callback_supplied_output_obligation.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic .qv contracts for callback supplied output obligation load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent callback-supplied-output test: {reason}");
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
// 1. Unit classification & decision checks mirroring Lean boundary proofs
// ---------------------------------------------------------------------------

#[test]
fn classify_and_decide_refuse_supplied_output_obligations() {
    let c = contracts();
    let out_actuals = [
        CallbackActual::Parameter { index: 1 },
        CallbackActual::Supplied,
    ];
    let ret_actuals = [CallbackActual::Parameter { index: 1 }];

    let cls_out_nonnull = classify(c.contract("cb_out_nonnull"), &out_actuals);
    assert_eq!(cls_out_nonnull, CandidateClass::Effectful);
    assert_eq!(
        decide(Ok(&[("cb_out_nonnull".to_owned(), cls_out_nonnull)]), false),
        Decision::Refused(EFFECTFUL, Some("cb_out_nonnull".to_owned()))
    );

    let cls_out_nullable = classify(c.contract("cb_out_nullable"), &out_actuals);
    assert_eq!(cls_out_nullable, CandidateClass::Effectful);
    assert_eq!(
        decide(
            Ok(&[("cb_out_nullable".to_owned(), cls_out_nullable)]),
            false
        ),
        Decision::Refused(EFFECTFUL, Some("cb_out_nullable".to_owned()))
    );

    let cls_return_owned = classify(c.contract("cb_return_owned"), &ret_actuals);
    assert_eq!(cls_return_owned, CandidateClass::Effectful);
    assert_eq!(
        decide(
            Ok(&[("cb_return_owned".to_owned(), cls_return_owned)]),
            false
        ),
        Decision::Refused(EFFECTFUL, Some("cb_return_owned".to_owned()))
    );

    let cls_missing = classify(c.contract("cb_uncontracted_out"), &out_actuals);
    assert_eq!(cls_missing, CandidateClass::Missing);
    assert_eq!(
        decide(
            Ok(&[("cb_uncontracted_out".to_owned(), cls_missing)]),
            false
        ),
        Decision::Refused(UNCONTRACTED, Some("cb_uncontracted_out".to_owned()))
    );

    let cls_borrowed = classify(c.contract("cb_pure_borrowed"), &out_actuals);
    assert_eq!(cls_borrowed, CandidateClass::Identity);
    assert_eq!(
        decide(
            Ok(&[
                ("cb_pure_borrowed".to_owned(), cls_borrowed),
                ("cb_out_nonnull".to_owned(), cls_out_nonnull),
            ]),
            false
        ),
        Decision::Refused(EFFECTFUL, Some("cb_out_nonnull".to_owned()))
    );
    assert_eq!(
        decide(Ok(&[("cb_pure_borrowed".to_owned(), cls_borrowed)]), false),
        Decision::Identity
    );
}

// ---------------------------------------------------------------------------
// 2–7. Negative fail-closed C11 controls
// ---------------------------------------------------------------------------

#[test]
fn callback_slot_candidate_with_nonnull_out_obligation_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject("void subject(void *ctx) { invoke_out_slot(cb_out_nonnull, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "callback candidate with resource_out(nonnull) must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(EFFECTFUL),
        "refusal must report `{EFFECTFUL}`: {res:?}"
    );
}

#[test]
fn callback_slot_candidate_with_nullable_out_obligation_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject("void subject(void *ctx) { invoke_out_slot(cb_out_nullable, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "callback candidate with resource_out(nullable) must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(EFFECTFUL),
        "refusal must report `{EFFECTFUL}`: {res:?}"
    );
}

#[test]
fn callback_slot_candidate_body_writing_owned_out_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "static int cb_body_writes_out(void *ctx, void **out) { \
             (void)ctx; *out = q_alloc(); return 0; \
         } \
         void subject(void *ctx) { invoke_out_slot(cb_body_writes_out, ctx); }",
    );
    assert_ne!(
        res.status,
        AnalysisStatus::Safe,
        "callback candidate writing owned pointer into supplied `void **out` must never certify Safe: {res:?}"
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "uncomposed callback output body must stay fail-closed Unknown: {res:?}"
    );
}

#[test]
fn callback_slot_candidate_returning_owned_pointer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject("void subject(void *ctx) { invoke_ret_slot(cb_return_owned, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "callback candidate returning owned pointer must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(EFFECTFUL),
        "refusal must report `{EFFECTFUL}`: {res:?}"
    );
}

#[test]
fn callback_slot_mixed_borrowed_and_out_candidates_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(int c, void *ctx) { \
             out_cb_t cb = c ? cb_pure_borrowed : cb_out_nonnull; \
             invoke_out_slot(cb, ctx); \
         }",
    );
    assert_ne!(
        res.status,
        AnalysisStatus::Safe,
        "mixed borrowed + output-obligation candidate set must never certify Safe: {res:?}"
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "mixed candidate set must stay fail-closed Unknown: {res:?}"
    );
}

#[test]
fn callback_slot_uncontracted_out_candidate_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject("void subject(void *ctx) { invoke_out_slot(cb_uncontracted_out, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "uncontracted callback candidate must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(UNCONTRACTED),
        "refusal must report `{UNCONTRACTED}`: {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 8–10. Positive controls: direct discharged `out_alloc` & pure borrowed slot
// ---------------------------------------------------------------------------

#[test]
fn direct_contracted_out_alloc_followed_by_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void) { \
             void *out = NULL; \
             out_alloc(&out); \
             q_free(out); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "direct contracted out_alloc(&out) followed by q_free(out) must certify Safe: {res:?}"
    );
}

#[test]
fn direct_contracted_out_alloc_without_free_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void) { \
             void *out = NULL; \
             out_alloc(&out); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unsafe,
        "direct contracted out_alloc(&out) without q_free(out) must be Unsafe: {res:?}"
    );
    assert!(
        res.has_leak(),
        "undischarged direct out_alloc(&out) must report a Leak diagnostic: {res:?}"
    );
}

#[test]
fn pure_borrowed_callback_slot_invocation_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void *ctx) { \
             void *p = q_alloc(); \
             invoke_out_slot(cb_pure_borrowed, ctx); \
             q_free(p); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "pure borrowed callback candidate must certify Safe: {res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callback_supplied_output_obligation.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_supplied_output_obligation",
        "subject",
        "callback_supplied_output_obligation",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callback_supplied_output_obligation.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "classify_and_decide_refuse_supplied_output_obligations",
                classify_and_decide_refuse_supplied_output_obligations as fn(),
            ),
            (
                "callback_slot_candidate_with_nonnull_out_obligation_stays_non_safe",
                callback_slot_candidate_with_nonnull_out_obligation_stays_non_safe as fn(),
            ),
            (
                "callback_slot_candidate_with_nullable_out_obligation_stays_non_safe",
                callback_slot_candidate_with_nullable_out_obligation_stays_non_safe as fn(),
            ),
            (
                "callback_slot_candidate_body_writing_owned_out_stays_non_safe",
                callback_slot_candidate_body_writing_owned_out_stays_non_safe as fn(),
            ),
            (
                "callback_slot_candidate_returning_owned_pointer_stays_non_safe",
                callback_slot_candidate_returning_owned_pointer_stays_non_safe as fn(),
            ),
            (
                "callback_slot_mixed_borrowed_and_out_candidates_stays_non_safe",
                callback_slot_mixed_borrowed_and_out_candidates_stays_non_safe as fn(),
            ),
            (
                "callback_slot_uncontracted_out_candidate_stays_non_safe",
                callback_slot_uncontracted_out_candidate_stays_non_safe as fn(),
            ),
            (
                "direct_contracted_out_alloc_followed_by_free_certifies_safe",
                direct_contracted_out_alloc_followed_by_free_certifies_safe as fn(),
            ),
            (
                "direct_contracted_out_alloc_without_free_is_unsafe_leak",
                direct_contracted_out_alloc_without_free_is_unsafe_leak as fn(),
            ),
            (
                "pure_borrowed_callback_slot_invocation_certifies_safe",
                pure_borrowed_callback_slot_invocation_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_supplied_output_obligation.verdicts.lock"
    ));
}
