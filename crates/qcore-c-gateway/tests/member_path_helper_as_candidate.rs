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

//! Card `MEMBER-PATH-HELPER-AS-CANDIDATE` (contract spec §C04.19.6 /
//! §C04.19.7, gateway rule 51; Lean companion
//! `QCore.MemberPathHelperAsCandidate` beside
//! `QCore.DestroyerHelperComposition`):
//!
//! A helper destroyer (uncontracted, or contracted with member invocations
//! beside member-path states on its released formal) registered as a callback
//! candidate into a callback member (`ctx->on_done`) MUST stay refused
//! fail-closed (`AnalysisStatus::Unknown`, never `Safe`) at member invocation
//! sites.
//!
//! - Negative fail-closed controls:
//!   1. Unit classification & decision checks over `.qv` contracts: both an
//!      uncontracted helper destroyer (`destroy_item`) and a contracted helper
//!      destroyer (`thr_destroy`, withheld from the function map because it
//!      carries both `callbacks` and `member_paths`) classify as
//!      `CandidateClass::Missing` and refuse with `UNCONTRACTED`
//!      (`callback-uncontracted`), while `cb_borrowed` classifies as
//!      `CandidateClass::Identity`.
//!   2. Registering an uncontracted helper destroyer (`destroy_item`) into
//!      `ctx->on_done` keeps the member invocation site `AnalysisStatus::Unknown`
//!      (`callback-uncontracted`, never `Safe`).
//!   3. Registering a mixed candidate set (`cb_borrowed` and uncontracted
//!      `destroy_item`) into `ctx->on_done` keeps the member invocation site
//!      `AnalysisStatus::Unknown` (`callback-uncontracted`, never `Safe`).
//!   4. Registering a contracted helper destroyer (`thr_destroy`, carrying
//!      both `resource_callback_member_invoked` and member-path states) into
//!      `ctx->on_done` ALSO keeps the member invocation site
//!      `AnalysisStatus::Unknown` (`callback-uncontracted`, never `Safe`) even
//!      over closed empty run facts (C04.19.7 composes no declaration with
//!      member-path states of its own).
//!   5. Registering a mixed candidate set (`cb_borrowed` and contracted helper
//!      destroyer `thr_destroy`) into `ctx->on_done` stays
//!      `AnalysisStatus::Unknown` (`callback-uncontracted`, never `Safe`).
//!   6. Calling the uncontracted helper destroyer `destroy_item` directly stays
//!      `AnalysisStatus::Unknown` (never `Safe`).
//! - Positive controls:
//!   7. Registering a contracted borrowed candidate (`cb_borrowed`) into
//!   `ctx->on_done` and invoking `dispatch_done(ctx, item)` alongside
//!   `thr_new`/`thr_free` certifies `AnalysisStatus::Safe` and passes
//!   `check_legacy_safety_certificate`.
//!   8. Calling the contracted helper destroyer (`thr_destroy`) directly over
//!   closed empty `RunMemberFacts` certifies `AnalysisStatus::Safe` and
//!   passes `check_legacy_safety_certificate`.
//!   9. Calling the contracted borrowed helper (`cb_borrowed`) directly
//!   alongside `thr_new`/`thr_free` certifies `AnalysisStatus::Safe` and
//!   passes `check_legacy_safety_certificate`.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`, no `#include`). Contracts are
//! synthetic trusted test assumptions loaded with `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::callback_contracts::{
    CandidateClass, Decision, UNCONTRACTED, classify, decide,
};
use qcore_c_gateway::callback_member_closure::read_unit;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackActual;

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` instead of `size_t` /
// `unsigned long`, no plain `long` at contract positions, no `typedef enum`,
// and no `#include`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct coro { int x; };
struct thr {
    struct coro *caller;
    struct coro *callee;
    void *data;
    void (*cb_destroy)(void *);
};
typedef void (*done_cb_t)(struct thr *);
struct cb_ctx {
    done_cb_t on_done;
};
struct thr *thr_new(void);
void thr_free(struct thr *th);
void thr_destroy(struct thr *th);
void cb_borrowed(struct thr *th);
void destroy_item(struct thr *th);
void dispatch_done(struct cb_ctx *ctx, struct thr *item);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn thr_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn thr_free(th: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(th, nonnull);
    ensures normal resource_return_none();
};

extern fn thr_destroy(th: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_callback_member_invoked(th, thr.cb_destroy, _);
    ensures normal resource_released(th, nonnull);
    ensures normal resource_return_none();
    quant live #th: thr.callee |-> #stale;
    quant live #th: thr.caller |-> #kept;
    quant live #th: thr.data |-> #kept;
};

extern fn cb_borrowed(th: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(th);
    ensures normal resource_return_none();
};

extern fn dispatch_done(ctx: ptr<mut, u8>, item: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(item);
    ensures normal resource_callback_member_invoked(ctx, cb_ctx.on_done, item);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "member_path_helper_as_candidate.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic .qv contracts for member-path-helper-as-candidate load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent MEMBER-PATH-HELPER-AS-CANDIDATE test: {reason}");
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
}

fn run_subject(source: &str, with_run: bool) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let run = with_run.then(|| {
        let facts = read_unit(
            &text,
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
        )
        .unwrap_or_else(|error| panic!("member-fact read failed: {error}\n{text}"));
        Arc::new(RunMemberFacts::new(vec![facts], BTreeMap::new()))
    });
    let outcome = scoped(run, || {
        let outcome = verdict_lock::analyze_recorded_c11(
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
            "subject",
            &contracts(),
            "",
        )?;
        if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
            check_legacy_safety_certificate(certificate).expect("a Safe result must recheck");
        }
        Ok::<_, qcore_c_gateway::legacy_c::LegacyCError>(outcome)
    })
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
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
// 1. Unit classification & decision checks
// ---------------------------------------------------------------------------

#[test]
fn classify_and_decide_refuse_uncontracted_and_helper_destroyer_candidates() {
    let c = contracts();
    let actuals = [CallbackActual::Parameter { index: 1 }];

    // Uncontracted helper destroyer has no contract in force -> Missing / UNCONTRACTED.
    assert!(c.contract("destroy_item").is_none());
    assert!(c.retaining_contract("destroy_item").is_none());
    let cls_uncontracted = classify(c.contract("destroy_item"), &actuals);
    assert_eq!(cls_uncontracted, CandidateClass::Missing);
    assert_eq!(
        decide(Ok(&[("destroy_item".to_owned(), cls_uncontracted)]), false),
        Decision::Refused(UNCONTRACTED, Some("destroy_item".to_owned()))
    );

    // Contracted helper destroyer is withheld from the plain function map and
    // carries both own callbacks and member-path states.
    assert!(c.contract("thr_destroy").is_none());
    let helper_decl = c
        .retaining_contract("thr_destroy")
        .expect("thr_destroy is loaded as a retaining helper destroyer");
    assert!(!helper_decl.callbacks.is_empty());
    assert!(!helper_decl.member_paths.is_empty());
    let cls_helper = classify(c.contract("thr_destroy"), &actuals);
    assert_eq!(cls_helper, CandidateClass::Missing);
    assert_eq!(
        decide(Ok(&[("thr_destroy".to_owned(), cls_helper)]), false),
        Decision::Refused(UNCONTRACTED, Some("thr_destroy".to_owned()))
    );

    // Plain contracted borrowed candidate classifies as Identity.
    let cls_borrowed = classify(c.contract("cb_borrowed"), &actuals);
    assert_eq!(cls_borrowed, CandidateClass::Identity);
    assert_eq!(
        decide(Ok(&[("cb_borrowed".to_owned(), cls_borrowed)]), false),
        Decision::Identity
    );

    // Mixed set [cb_borrowed, destroy_item] refuses fail-closed.
    assert_eq!(
        decide(
            Ok(&[
                ("cb_borrowed".to_owned(), cls_borrowed),
                ("destroy_item".to_owned(), cls_uncontracted),
            ]),
            false
        ),
        Decision::Refused(UNCONTRACTED, Some("destroy_item".to_owned()))
    );
}

// ---------------------------------------------------------------------------
// 2–6. Negative fail-closed C11 controls
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_helper_destroyer_registered_into_callback_member_stays_unknown() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void register_cb(struct cb_ctx *ctx) { ctx->on_done = destroy_item; }\n\
         void subject(struct cb_ctx *ctx) {\n\
             struct thr *item = thr_new();\n\
             dispatch_done(ctx, item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "uncontracted helper destroyer registered into ctx->on_done must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(UNCONTRACTED),
        "refusal must report `{UNCONTRACTED}`: {res:?}"
    );
}

#[test]
fn mixed_borrowed_and_uncontracted_helper_destroyer_member_candidates_stay_unknown() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void register_a(struct cb_ctx *ctx) { ctx->on_done = cb_borrowed; }\n\
         void register_b(struct cb_ctx *ctx) { ctx->on_done = destroy_item; }\n\
         void subject(struct cb_ctx *ctx) {\n\
             struct thr *item = thr_new();\n\
             dispatch_done(ctx, item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "mixed candidate set containing uncontracted helper destroyer must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(UNCONTRACTED),
        "refusal must report `{UNCONTRACTED}`: {res:?}"
    );
}

#[test]
fn contracted_helper_destroyer_registered_into_callback_member_stays_unknown() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void register_cb(struct cb_ctx *ctx) { ctx->on_done = thr_destroy; }\n\
         void subject(struct cb_ctx *ctx) {\n\
             struct thr *item = thr_new();\n\
             dispatch_done(ctx, item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "contracted helper destroyer registered into ctx->on_done must stay Unknown (C04.19.7): {res:?}"
    );
    assert!(
        res.has_refusal(UNCONTRACTED),
        "refusal must report `{UNCONTRACTED}`: {res:?}"
    );
}

#[test]
fn mixed_borrowed_and_contracted_helper_destroyer_member_candidates_stay_unknown() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void register_a(struct cb_ctx *ctx) { ctx->on_done = cb_borrowed; }\n\
         void register_b(struct cb_ctx *ctx) { ctx->on_done = thr_destroy; }\n\
         void subject(struct cb_ctx *ctx) {\n\
             struct thr *item = thr_new();\n\
             dispatch_done(ctx, item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "mixed candidate set containing contracted helper destroyer must stay Unknown: {res:?}"
    );
    assert!(
        res.has_refusal(UNCONTRACTED),
        "refusal must report `{UNCONTRACTED}`: {res:?}"
    );
}

#[test]
fn direct_call_of_uncontracted_helper_destroyer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void) {\n\
             struct thr *item = thr_new();\n\
             destroy_item(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "direct call of uncontracted helper destroyer must stay Unknown: {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 7–9. Positive controls
// ---------------------------------------------------------------------------

#[test]
fn contracted_borrowed_candidate_registered_into_callback_member_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void register_cb(struct cb_ctx *ctx) { ctx->on_done = cb_borrowed; }\n\
         void subject(struct cb_ctx *ctx) {\n\
             struct thr *item = thr_new();\n\
             dispatch_done(ctx, item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "contracted borrowed candidate registered into ctx->on_done must certify Safe: {res:?}"
    );
}

#[test]
fn direct_call_of_contracted_helper_destroyer_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
        void subject(void) {\n\
            struct thr *item = thr_new();\n\
            thr_destroy(item);\n\
        }";
    let res = run_subject(body, true);
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "direct call of contracted helper destroyer over closed empty run facts must certify Safe: {res:?}"
    );
    // Without run facts, the helper destroyer's own member invocation stays open (Unknown).
    let no_run = run_subject(body, false);
    assert_eq!(
        no_run.status,
        AnalysisStatus::Unknown,
        "direct call of contracted helper destroyer without run facts must stay Unknown: {no_run:?}"
    );
}

#[test]
fn direct_call_of_contracted_borrowed_helper_certifies_safe() {
    if !clang_available() {
        return;
    }
    let res = run_subject(
        "void subject(void) {\n\
             struct thr *item = thr_new();\n\
             cb_borrowed(item);\n\
             thr_free(item);\n\
         }",
        true,
    );
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "direct call of contracted borrowed helper must certify Safe: {res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_path_helper_as_candidate.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_path_helper_as_candidate",
        "subject",
        "member_path_helper_as_candidate",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_path_helper_as_candidate.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "classify_and_decide_refuse_uncontracted_and_helper_destroyer_candidates",
                classify_and_decide_refuse_uncontracted_and_helper_destroyer_candidates as fn(),
            ),
            (
                "uncontracted_helper_destroyer_registered_into_callback_member_stays_unknown",
                uncontracted_helper_destroyer_registered_into_callback_member_stays_unknown
                    as fn(),
            ),
            (
                "mixed_borrowed_and_uncontracted_helper_destroyer_member_candidates_stay_unknown",
                mixed_borrowed_and_uncontracted_helper_destroyer_member_candidates_stay_unknown
                    as fn(),
            ),
            (
                "contracted_helper_destroyer_registered_into_callback_member_stays_unknown",
                contracted_helper_destroyer_registered_into_callback_member_stays_unknown as fn(),
            ),
            (
                "mixed_borrowed_and_contracted_helper_destroyer_member_candidates_stay_unknown",
                mixed_borrowed_and_contracted_helper_destroyer_member_candidates_stay_unknown
                    as fn(),
            ),
            (
                "direct_call_of_uncontracted_helper_destroyer_stays_unknown",
                direct_call_of_uncontracted_helper_destroyer_stays_unknown as fn(),
            ),
            (
                "contracted_borrowed_candidate_registered_into_callback_member_certifies_safe",
                contracted_borrowed_candidate_registered_into_callback_member_certifies_safe
                    as fn(),
            ),
            (
                "direct_call_of_contracted_helper_destroyer_certifies_safe",
                direct_call_of_contracted_helper_destroyer_certifies_safe as fn(),
            ),
            (
                "direct_call_of_contracted_borrowed_helper_certifies_safe",
                direct_call_of_contracted_borrowed_helper_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_path_helper_as_candidate.verdicts.lock"
    ));
}
