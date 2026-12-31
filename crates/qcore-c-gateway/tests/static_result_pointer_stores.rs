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

//! Card **K3-STATIC-RESULT-POINTER-STORES** (gateway rule 10v amended):
//! pointer-valued sub-object stores whose RHS is a direct call returning a
//! static / custody-free pointer (`ResourceReturnMode::None`, all parameters
//! `Borrowed`, no custody-transferring side clauses), end to end through the
//! custody gateway (route G).
//!
//! LLP64-safe: all fixture C declarations use `__SIZE_TYPE__` / `int` /
//! opaque pointers (no plain `long`/`unsigned long` at contract positions, no
//! hosted headers). Every `Safe` here is `Safe` over the synthetic fixture
//! contracts and promotes nothing; every `Safe` certificate is rechecked.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, G, IND, clang_available, contract_sources};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const EXTRA_CONTRACTS: &str = r#"
module contract;

extern fn EVP_sha1() -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn EVP_sha256() -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn EVP_sha512() -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn static_md_for(ctx: ptr<const, u8>, alg: i32) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(alg);
    ensures normal resource_return_none();
};

extern fn static_md_owned() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn static_md_derived(base: ptr<const, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(base);
    ensures normal resource_return_borrowed_from(base, nullable);
};

extern fn static_md_realloc(p: ptr<mut, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_reallocated(p, nullable);
};

extern fn static_md_releases_arg(p: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn static_md_consumes_arg(p: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};

extern fn static_md_out_arg(out: ptr<mut, ptr<mut, u8>>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nullable);
    ensures normal resource_return_none();
};

extern fn static_md_held() -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    requires resource_review_pending("awaiting review of static lifetime");
    ensures normal resource_return_none();
};

extern fn static_md_abi_mismatch(n: i32) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`.
const TYPES_AND_DECLS: &str = r#"
typedef struct evp_md_st EVP_MD;
struct sasl_conf {
    const EVP_MD *scram_evp;
    void *raw_evp;
};
struct rk_conf {
    struct sasl_conf sasl;
    struct sasl_conf *sasl_ptr;
};
struct rk {
    const EVP_MD *evp;
    struct rk_conf conf;
};

const EVP_MD *EVP_sha1(void);
const EVP_MD *EVP_sha256(void);
const EVP_MD *EVP_sha512(void);
const EVP_MD *static_md_for(const void *ctx, int alg);
void *static_md_owned(void);
const EVP_MD *static_md_derived(const void *base);
void *static_md_realloc(void *p, __SIZE_TYPE__ n);
const EVP_MD *static_md_releases_arg(void *p);
const EVP_MD *static_md_consumes_arg(void *p);
const EVP_MD *static_md_out_arg(void **out);
const EVP_MD *static_md_held(void);
/* Deliberately wrong parameter type vs contract (ptr instead of i32) so ABI
   validation withdraws `static_md_abi_mismatch`. */
const EVP_MD *static_md_abi_mismatch(void *wrong_type);
const EVP_MD *uncontracted_md(void);
"#;

fn contract_texts() -> std::collections::BTreeMap<String, String> {
    let mut sources = contract_sources();
    sources.insert(
        "k3_static_result_pointer_stores.qcore".to_owned(),
        EXTRA_CONTRACTS.to_owned(),
    );
    sources
}

fn extra_contracts() -> ResourceContracts {
    load_resource_contract_sources(&contract_texts()).expect("fixture contracts load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn measure(source: &str, function: &str) -> G {
    let text = format!("{DECLARATIONS}\n{TYPES_AND_DECLS}\n{source}\n");
    let contracts = extra_contracts();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        function,
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let Some(result) = summary_of(&outcome).and_then(|summary| summary.functions.get(function))
    else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("a decided unit without `{function}`: {other:?}"),
        };
        return G {
            status: AnalysisStatus::Unknown,
            diagnostics: vec!["<function not projected>".to_owned(), reason],
            unsupported: vec![],
            calls: vec![],
            null_premises: vec![],
        };
    };
    let mut unsupported = Vec::new();
    let mut diagnostics = Vec::new();
    for diagnostic in &result.diagnostics {
        diagnostics.push(format!("{diagnostic:?}"));
        if let LegacyDiagnosticKind::Unsupported { description } = &diagnostic.kind {
            unsupported.push(description.clone());
        }
    }
    G {
        status: result.status,
        diagnostics,
        unsupported,
        calls: vec![],
        null_premises: vec![],
    }
}

/// [`measure`], its verdict recorded for the lock.
fn run_g(source: &str, function: &str) -> G {
    let run = measure(source, function);
    verdict_lock::record_running_case(
        &format!("// function: {function}\n{DECLARATIONS}\n{TYPES_AND_DECLS}\n{source}\n"),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

fn run(source: &str) -> G {
    run_g(source, "subject")
}

// ---------------------------------------------------------------------------
// Admitted: static-result `ResourceReturnMode::None` calls into untracked roots
// ---------------------------------------------------------------------------

#[test]
fn static_result_calls_into_direct_and_nested_members_are_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        // Direct member store (`rk->evp = EVP_sha256();`).
        "void subject(struct rk *rk) { rk->evp = EVP_sha256(); }",
        // Nested aggregate member (`rd_kafka_sasl_scram_conf_validate` pattern).
        "void subject(struct rk *rk) { rk->conf.sasl.scram_evp = EVP_sha256(); }",
        "void subject(struct rk *rk) { rk->conf.sasl.scram_evp = EVP_sha512(); }",
        "void subject(struct rk *rk) { rk->conf.sasl.scram_evp = EVP_sha1(); }",
        // Branched selection between static digest getters.
        "void subject(struct rk *rk, int alg) { \
             if (alg == 1) { rk->conf.sasl.scram_evp = EVP_sha256(); } \
             else if (alg == 2) { rk->conf.sasl.scram_evp = EVP_sha512(); } \
             else { rk->conf.sasl.scram_evp = EVP_sha1(); } \
         }",
        // Pointer-chain destination (`rk->conf.sasl_ptr->scram_evp`).
        "void subject(struct rk *rk) { rk->conf.sasl_ptr->scram_evp = EVP_sha256(); }",
        // Pointer-preserving cast around the static-result call.
        "void subject(struct rk *rk) { rk->conf.sasl.raw_evp = (void *) EVP_sha256(); }",
        // Parenthesised store form.
        "void subject(struct rk *rk) { (rk->conf.sasl.scram_evp = EVP_sha256()); }",
        // Contracted `ResourceReturnMode::None` call with borrowed actuals.
        "void subject(struct rk *rk, const void *ctx, int alg) { \
             rk->conf.sasl.scram_evp = static_md_for(ctx, alg); \
         }",
    ] {
        let outcome = run(body);
        assert!(outcome.safe(), "{body}: {outcome:?}");
    }
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls: non-static / uncontracted / held / withdrawn
// ---------------------------------------------------------------------------

#[test]
fn owned_derived_reallocated_and_uncontracted_calls_stay_refused() {
    if !clang_available() {
        return;
    }
    for body in [
        // Owned return mode (past a pointer hop so rule 38k formal-member handoff does not apply).
        "void subject(struct rk *rk) { rk->conf.sasl_ptr->raw_evp = static_md_owned(); }",
        "void subject(struct rk *rk) { rk->conf.sasl_ptr->scram_evp = (const EVP_MD *) static_md_owned(); }",
        // Derived (borrowed-from) return mode.
        "void subject(struct rk *rk, const void *b) { rk->conf.sasl.scram_evp = static_md_derived(b); }",
        // Reallocated return mode.
        "void subject(struct rk *rk, void *p) { rk->conf.sasl.raw_evp = static_md_realloc(p, 16); }",
        // Uncontracted callee.
        "void subject(struct rk *rk) { rk->conf.sasl.scram_evp = uncontracted_md(); }",
        "void subject(struct rk *rk) { rk->evp = uncontracted_md(); }",
        // Held (`resource_review_pending`) callee -> never Safe.
        "void subject(struct rk *rk) { rk->conf.sasl.scram_evp = static_md_held(); }",
        // Withdrawn (ABI mismatch) callee -> never Safe.
        "void subject(struct rk *rk, void *p) { rk->conf.sasl.scram_evp = static_md_abi_mismatch(p); }",
    ] {
        let outcome = run(body);
        assert!(!outcome.safe(), "must refuse: {body}: {outcome:?}");
    }
}

#[test]
fn none_returning_callee_with_custody_transfer_on_argument_stays_refused() {
    if !clang_available() {
        return;
    }
    for body in [
        // `ResourceReturnMode::None` callee that releases an argument.
        "void subject(struct rk *rk) { \
             void *p = q_alloc(); \
             rk->conf.sasl.scram_evp = static_md_releases_arg(p); \
         }",
        // `ResourceReturnMode::None` callee that consumes an argument.
        "void subject(struct rk *rk) { \
             void *p = q_alloc(); \
             rk->conf.sasl.scram_evp = static_md_consumes_arg(p); \
         }",
        // `ResourceReturnMode::None` callee with an out-slot parameter.
        "void subject(struct rk *rk) { \
             void *out = 0; \
             rk->conf.sasl.scram_evp = static_md_out_arg(&out); \
             q_free(out); \
         }",
    ] {
        let outcome = run(body);
        assert!(!outcome.safe(), "must refuse: {body}: {outcome:?}");
    }
}

#[test]
fn tracked_or_released_owner_and_released_borrowed_actual_stay_refused() {
    if !clang_available() {
        return;
    }
    // Tracked owner: rule 10v refuses because the owner may hold an owning field.
    for body in [
        "void subject(void) { \
             struct rk *o = q_alloc(); \
             o->conf.sasl.scram_evp = EVP_sha256(); \
             q_free(o); \
         }",
        "struct rk *subject(void) { \
             struct rk *o = q_alloc(); \
             o->conf.sasl.scram_evp = EVP_sha256(); \
             return o; \
         }",
    ] {
        let outcome = run(body);
        assert!(!outcome.safe(), "{body}: {outcome:?}");
        assert!(outcome.refused(IND), "{body}: {outcome:?}");
    }
    // Released owner: never Safe.
    let released_owner =
        run("void subject(struct rk *rk) { q_free(rk); rk->conf.sasl.scram_evp = EVP_sha256(); }");
    assert!(!released_owner.safe(), "{released_owner:?}");
    // Released borrowed actual passed to a `None`-returning callee: UAF (`Unsafe`, never `Safe`).
    let released_actual = run("void subject(struct rk *rk) { \
         void *ctx = q_alloc(); \
         if (!ctx) return; \
         q_free(ctx); \
         rk->conf.sasl.scram_evp = static_md_for(ctx, 1); \
     }");
    assert!(!released_actual.safe(), "{released_actual:?}");
}

#[test]
fn indirect_function_pointer_call_and_body_summary_stay_refused() {
    if !clang_available() {
        return;
    }
    // Indirect function pointer call is not a direct contracted `FunctionDecl`.
    let indirect = run(
        "void subject(struct rk *rk, const EVP_MD *(*getter)(void)) { \
             rk->conf.sasl.scram_evp = getter(); \
         }",
    );
    assert!(indirect.unknown(), "{indirect:?}");
    // A body with a static-result pointer store publishes no derived summary (rule 10v).
    let source = "void set_evp(struct rk *rk) { rk->conf.sasl.scram_evp = EVP_sha256(); }\n\
                  void subject(struct rk *rk) { set_evp(rk); }";
    let callee = run_g(source, "set_evp");
    assert!(callee.safe(), "{callee:?}");
    let caller = run_g(source, "subject");
    assert!(!caller.safe(), "{caller:?}");
}

/// Every case above, replayed and pinned by
/// `locks/static_result_pointer_stores.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "static_result_pointer_stores",
        "per-case",
        "static_result_pointer_stores",
        &{
            let sources = contract_texts();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "static_result_calls_into_direct_and_nested_members_are_admitted",
                static_result_calls_into_direct_and_nested_members_are_admitted as fn(),
            ),
            (
                "owned_derived_reallocated_and_uncontracted_calls_stay_refused",
                owned_derived_reallocated_and_uncontracted_calls_stay_refused as fn(),
            ),
            (
                "none_returning_callee_with_custody_transfer_on_argument_stays_refused",
                none_returning_callee_with_custody_transfer_on_argument_stays_refused as fn(),
            ),
            (
                "tracked_or_released_owner_and_released_borrowed_actual_stay_refused",
                tracked_or_released_owner_and_released_borrowed_actual_stay_refused as fn(),
            ),
            (
                "indirect_function_pointer_call_and_body_summary_stay_refused",
                indirect_function_pointer_call_and_body_summary_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/static_result_pointer_stores.verdicts.lock"
    ));
}
