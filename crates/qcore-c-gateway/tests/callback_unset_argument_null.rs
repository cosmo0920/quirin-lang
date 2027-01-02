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

//! Card `CALLBACK-UNSET-ARGUMENT-NULL` (contract spec §C04.19, gateway rule
//! 13u amended; Lean companion `QCore.CallbackUnsetArgumentNull` beside
//! `QCore.CallbackSuppliedNull`):
//!
//! Callback user-argument pointers retained by a setter (and optional peer
//! data) may be `NULL` when unset or when any registration passes `NULL`.
//! At a `supplied_nullable` position, or when a caller passes `NULL` / an
//! unguarded nullable pointer to a candidate requiring
//! `resource_owned(nonnull)`, or when a callback pointer is invoked without a
//! null guard, the analysis MUST stay fail-closed (`AnalysisStatus::Unknown`,
//! never `Safe`).
//!
//! - Negative fail-closed controls:
//!   1. Unit classification/decision/requirement-folding checks over `.qv`
//!      contracts: `supplied_nullable` refuses `resource_owned(nonnull)` with
//!      `SUPPLIED_NULL` (`callback-supplied-null`), refuses uncontracted
//!      candidates with `UNCONTRACTED`, refuses mixed sets containing a
//!      non-null-requiring candidate, and admits `resource_borrowed` and
//!      `resource_owned(nullable)`.
//!   2. Invoking a callback slot with a `supplied_nullable` user argument
//!      using a candidate requiring `resource_owned(nonnull)` stays `Unknown`
//!      (`callback-supplied-null`, never `Safe`).
//!   3. Invoking a callback slot with a mixed candidate set
//!      (`cb_borrowed` vs. `cb_owned_nonnull`) at a `supplied_nullable` user
//!      argument stays `Unknown` (`callback-supplied-null`, never `Safe`).
//!   4. Invoking a callback slot with an uncontracted candidate stays `Unknown`
//!      (`callback-uncontracted`, never `Safe`).
//!   5. Passing `NULL` as the callback pointer to a contracted slot invoker
//!      without a null default stays `Unknown` (`callback-undecided`).
//!   6. Invoking a callback function-pointer formal directly without checking
//!      whether the callback is `NULL` stays `Unknown` (never `Safe`).
//!   7. Passing `NULL` as the optional argument to a callback slot whose
//!      candidate requires `resource_owned(nonnull)` stays `Unknown`
//!      (never `Safe`).
//!   8. Passing an unguarded nullable pointer (`q_alloc_nullable()` without
//!      `if (arg != NULL)`) to a callback slot whose candidate requires
//!      `resource_owned(nonnull)` stays `Unknown` (never `Safe`).
//! - Positive controls:
//!   9. Null-guarded callback formal invocation (`if (cb != NULL) { cb(x); }`)
//!   alongside tracked allocation (`q_alloc`/`q_free`) certifies `Safe`
//!   with certificate recheck.
//!   10. Null-guarded optional argument (`if (arg != NULL)`) passed to a
//!   contracted `resource_owned(nonnull)` callback candidate followed by
//!   `q_free(arg)` certifies `Safe` with certificate recheck.
//!   11. Invoking a callback slot with a `supplied_nullable` user argument
//!   using a contracted `resource_owned(nullable)` or `resource_borrowed`
//!   candidate alongside `q_alloc`/`q_free` certifies `Safe` with
//!   certificate recheck.
//!   12. Forgetting `q_free` alongside a valid `supplied_nullable` borrowed
//!   callback invocation is still caught as `Unsafe` (`Leak`).
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::callback_contracts::{
    CandidateClass, Decision, SUPPLIED_NULL, UNCONTRACTED, UNDECIDED, classify, decide,
    fold_requirement, requirements,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackActual;
use qcore_schemas::contract::ResourceParameterMode;

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` instead of `size_t` /
// `unsigned long`, no plain `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
typedef int (*arg_cb_t)(void *ctx, void *arg);
void *q_alloc(void);
void *q_alloc_nullable(void);
void q_free(void *p);
int invoke_unset_arg_slot(arg_cb_t cb, void *ctx);
int invoke_param_arg_slot(arg_cb_t cb, void *ctx, void *arg);
int cb_borrowed(void *ctx, void *arg);
int cb_owned_nullable(void *ctx, void *arg);
int cb_owned_nonnull(void *ctx, void *arg);
int cb_uncontracted(void *ctx, void *arg);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn invoke_unset_arg_slot(cb: fnptr, ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_callback_invoked(cb, ctx, supplied_nullable);
    ensures normal resource_return_none();
};

extern fn invoke_param_arg_slot(cb: fnptr, ctx: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(arg);
    ensures normal resource_callback_invoked(cb, ctx, arg);
    ensures normal resource_return_none();
};

extern fn cb_borrowed(ctx: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(arg);
    ensures normal resource_return_none();
};

extern fn cb_owned_nullable(ctx: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_owned(arg, nullable);
    ensures normal resource_return_none();
};

extern fn cb_owned_nonnull(ctx: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_owned(arg, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callback_unset_argument_null.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic .qv contracts for callback unset argument null load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent callback-unset-argument-null test: {reason}");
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
// 1. Unit classification, decision & requirement-folding checks
// ---------------------------------------------------------------------------

#[test]
fn classify_and_decide_refuse_nonnull_requirement_at_unset_nullable_argument() {
    let c = contracts();
    let unset_actuals = [
        CallbackActual::Parameter { index: 1 },
        CallbackActual::SuppliedNullable,
    ];
    let param_actuals = [
        CallbackActual::Parameter { index: 1 },
        CallbackActual::Parameter { index: 2 },
    ];

    let cls_nonnull = classify(c.contract("cb_owned_nonnull"), &unset_actuals);
    assert_eq!(cls_nonnull, CandidateClass::RequiresNonNullSupplied);
    assert_eq!(
        decide(Ok(&[("cb_owned_nonnull".to_owned(), cls_nonnull)]), false),
        Decision::Refused(SUPPLIED_NULL, Some("cb_owned_nonnull".to_owned()))
    );

    let cls_nullable = classify(c.contract("cb_owned_nullable"), &unset_actuals);
    assert_eq!(cls_nullable, CandidateClass::Identity);
    assert_eq!(
        decide(Ok(&[("cb_owned_nullable".to_owned(), cls_nullable)]), false),
        Decision::Identity
    );

    let cls_borrowed = classify(c.contract("cb_borrowed"), &unset_actuals);
    assert_eq!(cls_borrowed, CandidateClass::Identity);
    assert_eq!(
        decide(Ok(&[("cb_borrowed".to_owned(), cls_borrowed)]), false),
        Decision::Identity
    );

    // Mixed set: one borrowed + one requiring nonnull at supplied_nullable refuses.
    assert_eq!(
        decide(
            Ok(&[
                ("cb_borrowed".to_owned(), cls_borrowed),
                ("cb_owned_nonnull".to_owned(), cls_nonnull),
            ]),
            false
        ),
        Decision::Refused(SUPPLIED_NULL, Some("cb_owned_nonnull".to_owned()))
    );

    // Uncontracted candidate refuses with UNCONTRACTED.
    let cls_missing = classify(c.contract("cb_uncontracted"), &unset_actuals);
    assert_eq!(cls_missing, CandidateClass::Missing);
    assert_eq!(
        decide(Ok(&[("cb_uncontracted".to_owned(), cls_missing)]), false),
        Decision::Refused(UNCONTRACTED, Some("cb_uncontracted".to_owned()))
    );

    // Parameter actual propagates nonnull requirement onto caller parameter index 2.
    assert_eq!(
        requirements(c.contract("cb_owned_nonnull"), &param_actuals),
        vec![(2, false)]
    );
    assert_eq!(
        fold_requirement(ResourceParameterMode::Borrowed, false),
        Some(ResourceParameterMode::Owned { nullable: false })
    );
}

// ---------------------------------------------------------------------------
// 2–8. Negative fail-closed C11 controls
// ---------------------------------------------------------------------------

#[test]
fn unset_supplied_nullable_argument_refuses_nonnull_candidate() {
    if !clang_available() {
        return;
    }
    let res =
        run_subject("void subject(void *ctx) { invoke_unset_arg_slot(cb_owned_nonnull, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "candidate requiring resource_owned(nonnull) at supplied_nullable arg must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(SUPPLIED_NULL),
        "refusal must report `{SUPPLIED_NULL}`: {res:?}"
    );
}

#[test]
fn unset_supplied_nullable_argument_mixed_candidates_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(int c, void *ctx) { \
             arg_cb_t cb = c ? cb_borrowed : cb_owned_nonnull; \
             invoke_unset_arg_slot(cb, ctx); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "mixed candidate set with nonnull requirement at supplied_nullable must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(SUPPLIED_NULL),
        "refusal must report `{SUPPLIED_NULL}`: {res:?}"
    );
}

#[test]
fn unset_supplied_nullable_argument_uncontracted_candidate_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res =
        run_subject("void subject(void *ctx) { invoke_unset_arg_slot(cb_uncontracted, ctx); }");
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

#[test]
fn null_callback_pointer_passed_to_slot_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject("void subject(void *ctx) { invoke_unset_arg_slot(NULL, ctx); }");
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "NULL callback pointer at a slot without null_default must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(UNDECIDED),
        "refusal must report `{UNDECIDED}`: {res:?}"
    );
}

#[test]
fn unguarded_direct_callback_formal_call_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void (*cb)(int), int x) { \
             cb(x); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "unguarded call through nullable callback formal must stay Unknown: {res:?}"
    );
}

#[test]
fn null_argument_passed_to_nonnull_callback_candidate_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void *ctx) { \
             invoke_param_arg_slot(cb_owned_nonnull, ctx, NULL); \
         }",
    );
    assert_ne!(
        res.status,
        AnalysisStatus::Safe,
        "passing NULL to a callback candidate requiring resource_owned(nonnull) must never certify Safe: {res:?}"
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "NULL argument to nonnull callback candidate must stay fail-closed Unknown: {res:?}"
    );
}

#[test]
fn unguarded_nullable_argument_passed_to_nonnull_callback_candidate_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void *ctx) { \
             void *arg = q_alloc_nullable(); \
             invoke_param_arg_slot(cb_owned_nonnull, ctx, arg); \
             if (arg != NULL) { q_free(arg); } \
         }",
    );
    assert_ne!(
        res.status,
        AnalysisStatus::Safe,
        "unguarded nullable argument passed to nonnull callback candidate must never certify Safe: {res:?}"
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "unguarded nullable argument to nonnull callback candidate must stay fail-closed Unknown: {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 9–12. Positive controls: null-guarded callback/argument & nullable-accepting
// ---------------------------------------------------------------------------

#[test]
fn null_guarded_callback_formal_invocation_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void (*cb)(int), int x) { \
             void *p = q_alloc(); \
             if (cb != NULL) { cb(x); } \
             q_free(p); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "null-guarded callback formal invocation alongside discharged allocation must certify Safe: {res:?}"
    );
}

#[test]
fn null_guarded_optional_argument_to_nonnull_callback_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void *ctx) { \
             void *arg = q_alloc_nullable(); \
             if (arg != NULL) { \
                 invoke_param_arg_slot(cb_owned_nonnull, ctx, arg); \
                 q_free(arg); \
             } \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "null-guarded optional argument passed to nonnull callback candidate must certify Safe: {res:?}"
    );
}

#[test]
fn unset_supplied_nullable_argument_with_nullable_or_borrowed_candidate_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res_nullable = run_subject(
        "void subject(void *ctx) { \
             void *p = q_alloc(); \
             invoke_unset_arg_slot(cb_owned_nullable, ctx); \
             q_free(p); \
         }",
    );
    assert_eq!(
        res_nullable.status,
        AnalysisStatus::Safe,
        "resource_owned(nullable) candidate at supplied_nullable arg must certify Safe: {res_nullable:?}"
    );

    let res_borrowed = run_subject(
        "void subject(void *ctx) { \
             void *p = q_alloc(); \
             invoke_unset_arg_slot(cb_borrowed, ctx); \
             q_free(p); \
         }",
    );
    assert_eq!(
        res_borrowed.status,
        AnalysisStatus::Safe,
        "resource_borrowed candidate at supplied_nullable arg must certify Safe: {res_borrowed:?}"
    );
}

#[test]
fn unset_supplied_nullable_borrowed_callback_still_catches_leaked_allocation() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void *ctx) { \
             void *p = q_alloc(); \
             (void)p; \
             invoke_unset_arg_slot(cb_borrowed, ctx); \
         }",
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unsafe,
        "forgetting q_free alongside a borrowed callback must still report Unsafe: {res:?}"
    );
    assert!(
        res.has_leak(),
        "forgetting q_free must report a Leak diagnostic: {res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callback_unset_argument_null.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_unset_argument_null",
        "subject",
        "callback_unset_argument_null",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callback_unset_argument_null.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "classify_and_decide_refuse_nonnull_requirement_at_unset_nullable_argument",
                classify_and_decide_refuse_nonnull_requirement_at_unset_nullable_argument as fn(),
            ),
            (
                "unset_supplied_nullable_argument_refuses_nonnull_candidate",
                unset_supplied_nullable_argument_refuses_nonnull_candidate as fn(),
            ),
            (
                "unset_supplied_nullable_argument_mixed_candidates_stay_non_safe",
                unset_supplied_nullable_argument_mixed_candidates_stay_non_safe as fn(),
            ),
            (
                "unset_supplied_nullable_argument_uncontracted_candidate_stays_non_safe",
                unset_supplied_nullable_argument_uncontracted_candidate_stays_non_safe as fn(),
            ),
            (
                "null_callback_pointer_passed_to_slot_stays_non_safe",
                null_callback_pointer_passed_to_slot_stays_non_safe as fn(),
            ),
            (
                "unguarded_direct_callback_formal_call_stays_non_safe",
                unguarded_direct_callback_formal_call_stays_non_safe as fn(),
            ),
            (
                "null_argument_passed_to_nonnull_callback_candidate_stays_non_safe",
                null_argument_passed_to_nonnull_callback_candidate_stays_non_safe as fn(),
            ),
            (
                "unguarded_nullable_argument_passed_to_nonnull_callback_candidate_stays_non_safe",
                unguarded_nullable_argument_passed_to_nonnull_callback_candidate_stays_non_safe
                    as fn(),
            ),
            (
                "null_guarded_callback_formal_invocation_certifies_safe",
                null_guarded_callback_formal_invocation_certifies_safe as fn(),
            ),
            (
                "null_guarded_optional_argument_to_nonnull_callback_certifies_safe",
                null_guarded_optional_argument_to_nonnull_callback_certifies_safe as fn(),
            ),
            (
                "unset_supplied_nullable_argument_with_nullable_or_borrowed_candidate_certifies_safe",
                unset_supplied_nullable_argument_with_nullable_or_borrowed_candidate_certifies_safe
                    as fn(),
            ),
            (
                "unset_supplied_nullable_borrowed_callback_still_catches_leaked_allocation",
                unset_supplied_nullable_borrowed_callback_still_catches_leaked_allocation as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_unset_argument_null.verdicts.lock"
    ));
}
