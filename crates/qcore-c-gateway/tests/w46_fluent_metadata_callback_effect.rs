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

//! Card `W46-FLUENT-METADATA-CALLBACK-EFFECT`:
//! Input-chunk metadata scalar queries reaching logging/metadata callbacks
//! (`cio_options.log_cb`) must fail closed (`Unknown`) whenever the callback
//! member set is open, uncontracted, or custody-effectful, or when the scalar
//! query callee itself is undeclared or invokes an unconstrained function
//! pointer directly; only a contracted effect-free/borrowed callback (or a
//! run-closed empty set) preserves caller custody and certifies `Safe`.
//!
//! - Positive controls:
//!   1. A scalar metadata query carrying `resource_callback_member_invoked`
//!      over a closed set containing only a contracted borrowed/no-custody
//!      logging callback (`quiet_log_cb`) certifies `Safe`, passes
//!      `check_legacy_safety_certificate`, and preserves caller custody
//!      obligations (omitting `q_free` is caught as `Unsafe`).
//!   2. Under installed run-level member facts (`RunMemberFacts`) proving the
//!      callback member set is closed and empty, the same scalar query invokes
//!      no callback and certifies `Safe`.
//! - Negative fail-closed controls:
//!   3. Open callback member set (opaque formal store into `cio_options.log_cb`,
//!      or no store in the unit without run-level facts) stays `Unknown` with
//!      `callback-member-open`.
//!   4. Uncontracted logging callback candidate (`uncontracted_log_cb`, alone
//!      or mixed with `quiet_log_cb`) stays `Unknown` with
//!      `callback-uncontracted`.
//!   5. Custody-effectful logging callback candidate (`releasing_log_cb`) stays
//!      `Unknown` with `callback-effectful`.
//!   6. Undeclared scalar metadata query (`cio_meta_query_undeclared`) and
//!      direct unconstrained callback invocation (`ch->ctx->options.log_cb(...)`)
//!      both fail closed (`Unknown`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, `.qv` contract extension). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::callback_contracts::{
    CandidateClass, Decision, EFFECTFUL, MEMBER_OPEN, UNCONTRACTED, UNDECIDED, classify, decide,
    decide_run,
};
use qcore_c_gateway::callback_member_closure::read_unit;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackActual;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef int (*cio_log_cb_t)(void *ctx, int level, const char *file, int line, char *str);
struct cio_options { cio_log_cb_t log_cb; int flags; };
struct cio_ctx { struct cio_options options; };
struct cio_chunk { struct cio_ctx *ctx; int up; };
void *q_alloc(size_t n);
void q_free(void *p);
int cio_meta_query_checked(struct cio_chunk *ch);
int cio_meta_query_undeclared(struct cio_chunk *ch);
int quiet_log_cb(void *ctx, int level, const char *file, int line, char *str);
int uncontracted_log_cb(void *ctx, int level, const char *file, int line, char *str);
int releasing_log_cb(void *ctx, int level, const char *file, int line, char *str);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn cio_meta_query_checked(ch: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_callback_member_invoked(ch, cio_options.log_cb, _, _, _, _, _);
    ensures normal resource_return_none();
};

extern fn quiet_log_cb(
    ctx: ptr<mut, u8>,
    level: i32,
    file: ptr<const, u8>,
    line: i32,
    str: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(str);
    ensures normal resource_return_none();
};

extern fn releasing_log_cb(
    ctx: ptr<mut, u8>,
    level: i32,
    file: ptr<const, u8>,
    line: i32,
    str: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ctx, nonnull);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(str);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_fluent_metadata_callback.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic W46 metadata callback contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W46 metadata callback test: {reason}");
            false
        }
    }
}

fn analyze_entry(
    body: &str,
    entry: &str,
    run: Option<Arc<RunMemberFacts>>,
) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            entry,
            &env,
        )
    })
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

fn unsupported_leaves(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn callback_contracts_decision_unit_invariants() {
    let env = contracts();
    let actuals = [CallbackActual::Supplied; 5];

    let quiet = classify(env.contract("quiet_log_cb"), &actuals);
    assert_eq!(quiet, CandidateClass::Identity);

    let missing = classify(env.contract("uncontracted_log_cb"), &actuals);
    assert_eq!(missing, CandidateClass::Missing);

    let effectful = classify(env.contract("releasing_log_cb"), &actuals);
    assert_eq!(effectful, CandidateClass::Effectful);

    // Closed set of contracted borrowed/no-custody callbacks decides as Identity.
    assert_eq!(
        decide(Ok(&[("quiet_log_cb".to_owned(), quiet)]), false),
        Decision::Identity
    );
    // Run-level closed empty set decides as Identity; unit-level empty refuses.
    assert_eq!(decide_run(Ok(&[])), Decision::Identity);
    assert_eq!(decide(Ok(&[]), false), Decision::Refused(UNDECIDED, None));
    // Open set, uncontracted candidate, and effectful candidate all fail closed.
    assert_eq!(decide(Err(()), false), Decision::Refused(UNDECIDED, None));
    assert_eq!(
        decide(
            Ok(&[
                ("quiet_log_cb".to_owned(), quiet),
                ("uncontracted_log_cb".to_owned(), missing),
            ]),
            false
        ),
        Decision::Refused(UNCONTRACTED, Some("uncontracted_log_cb".to_owned()))
    );
    assert_eq!(
        decide(Ok(&[("releasing_log_cb".to_owned(), effectful)]), false),
        Decision::Refused(EFFECTFUL, Some("releasing_log_cb".to_owned()))
    );
}

#[test]
fn contracted_borrowed_log_callback_certifies_safe_and_preserves_custody() {
    if !clang_available() {
        return;
    }
    let safe_body = "\
void configure_quiet(struct cio_options *opt) {
    opt->log_cb = quiet_log_cb;
}
int query_with_custody(struct cio_chunk *ch) {
    void *buf = q_alloc(16);
    int rc = cio_meta_query_checked(ch);
    q_free(buf);
    return rc;
}
";
    let safe_result = analyze_entry(safe_body, "query_with_custody", None);
    match &safe_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["query_with_custody"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!("expected Safe for contracted borrowed log callback, got {other:?}"),
    }

    // The borrowed logging callback must not silently discharge caller custody:
    // omitting `q_free(buf)` must still be caught as Unsafe (resource leak).
    let leak_body = "\
void configure_quiet(struct cio_options *opt) {
    opt->log_cb = quiet_log_cb;
}
int query_leaking_custody(struct cio_chunk *ch) {
    void *buf = q_alloc(16);
    int rc = cio_meta_query_checked(ch);
    return rc;
}
";
    let leak_result = analyze_entry(leak_body, "query_leaking_custody", None);
    let leak_summary = function_summary(&leak_result, "query_leaking_custody");
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "contracted borrowed callback must preserve caller leak obligations: {:?}",
        leak_summary.diagnostics
    );
}

#[test]
fn run_closed_empty_log_callback_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int query_with_no_registered_logger(struct cio_chunk *ch) {
    void *buf = q_alloc(16);
    int rc = cio_meta_query_checked(ch);
    q_free(buf);
    return rc;
}
";
    let source = format!("{BASE_C_DECLS}\n{body}");
    let unit_facts = read_unit(
        &source,
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
    )
    .expect("read member facts");
    let run_facts = Arc::new(RunMemberFacts::new(vec![unit_facts], BTreeMap::new()));

    let result = analyze_entry(
        body,
        "query_with_no_registered_logger",
        Some(Arc::clone(&run_facts)),
    );
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["query_with_no_registered_logger"].status,
                AnalysisStatus::Safe
            );
            scoped(Some(run_facts), || check_legacy_safety_certificate(cert))
                .expect("certificate rechecks");
        }
        other => panic!("expected Safe for run-closed empty log_cb set, got {other:?}"),
    }
}

#[test]
fn open_log_callback_member_fails_closed() {
    if !clang_available() {
        return;
    }
    // 1. Opaque formal setter opens `cio_options.log_cb`.
    let opaque_setter_body = "\
void configure_opaque(struct cio_options *opt, cio_log_cb_t cb) {
    opt->log_cb = cb;
}
int query_open_member(struct cio_chunk *ch) {
    return cio_meta_query_checked(ch);
}
";
    let open_res = analyze_entry(opaque_setter_body, "query_open_member", None);
    let open_summary = function_summary(&open_res, "query_open_member");
    assert_eq!(open_summary.status, AnalysisStatus::Unknown);
    let open_leaves = unsupported_leaves(&open_summary);
    assert!(
        open_leaves.iter().any(|d| d.contains(MEMBER_OPEN)),
        "expected `{MEMBER_OPEN}` leaf, got {open_leaves:?}"
    );

    // 2. Unit-level empty closure (no store to `cio_options.log_cb` and no
    //    run-level pre-pass facts) also fails closed with `callback-member-open`.
    let no_store_body = "\
int query_unit_empty(struct cio_chunk *ch) {
    return cio_meta_query_checked(ch);
}
";
    let empty_res = analyze_entry(no_store_body, "query_unit_empty", None);
    let empty_summary = function_summary(&empty_res, "query_unit_empty");
    assert_eq!(empty_summary.status, AnalysisStatus::Unknown);
    let empty_leaves = unsupported_leaves(&empty_summary);
    assert!(
        empty_leaves.iter().any(|d| d.contains(MEMBER_OPEN)),
        "expected `{MEMBER_OPEN}` leaf for unit-empty closure, got {empty_leaves:?}"
    );
}

#[test]
fn uncontracted_log_callback_candidate_fails_closed() {
    if !clang_available() {
        return;
    }
    // 1. Single uncontracted callback candidate.
    let single_body = "\
void configure_uncontracted(struct cio_options *opt) {
    opt->log_cb = uncontracted_log_cb;
}
int query_uncontracted(struct cio_chunk *ch) {
    return cio_meta_query_checked(ch);
}
";
    let single_res = analyze_entry(single_body, "query_uncontracted", None);
    let single_summary = function_summary(&single_res, "query_uncontracted");
    assert_eq!(single_summary.status, AnalysisStatus::Unknown);
    let single_leaves = unsupported_leaves(&single_summary);
    assert!(
        single_leaves.iter().any(|d| d.contains(UNCONTRACTED)),
        "expected `{UNCONTRACTED}` leaf, got {single_leaves:?}"
    );

    // 2. Mixed closure (one contracted borrowed + one uncontracted) still fails closed.
    let mixed_body = "\
void configure_mixed(struct cio_options *opt, int flag) {
    if (flag) {
        opt->log_cb = quiet_log_cb;
    } else {
        opt->log_cb = uncontracted_log_cb;
    }
}
int query_mixed_uncontracted(struct cio_chunk *ch) {
    return cio_meta_query_checked(ch);
}
";
    let mixed_res = analyze_entry(mixed_body, "query_mixed_uncontracted", None);
    let mixed_summary = function_summary(&mixed_res, "query_mixed_uncontracted");
    assert_eq!(mixed_summary.status, AnalysisStatus::Unknown);
    let mixed_leaves = unsupported_leaves(&mixed_summary);
    assert!(
        mixed_leaves.iter().any(|d| d.contains(UNCONTRACTED)),
        "expected `{UNCONTRACTED}` leaf for mixed closure, got {mixed_leaves:?}"
    );
}

#[test]
fn effectful_log_callback_candidate_fails_closed() {
    if !clang_available() {
        return;
    }
    let body = "\
void configure_releasing(struct cio_options *opt) {
    opt->log_cb = releasing_log_cb;
}
int query_effectful(struct cio_chunk *ch) {
    return cio_meta_query_checked(ch);
}
";
    let res = analyze_entry(body, "query_effectful", None);
    let summary = function_summary(&res, "query_effectful");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    let leaves = unsupported_leaves(&summary);
    assert!(
        leaves.iter().any(|d| d.contains(EFFECTFUL)),
        "expected `{EFFECTFUL}` leaf, got {leaves:?}"
    );
}

#[test]
fn undeclared_metadata_query_and_direct_unconstrained_callback_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "\
int query_undeclared_callee(struct cio_chunk *ch) {
    return cio_meta_query_undeclared(ch);
}
int query_direct_indirect_log(struct cio_chunk *ch) {
    if (ch && ch->ctx && ch->ctx->options.log_cb) {
        return ch->ctx->options.log_cb(ch->ctx, 1, \"meta.c\", 10, 0);
    }
    return 0;
}
";
    let undeclared_res = analyze_entry(body, "query_undeclared_callee", None);
    let undeclared_summary = function_summary(&undeclared_res, "query_undeclared_callee");
    assert_eq!(undeclared_summary.status, AnalysisStatus::Unknown);
    let undeclared_leaves = unsupported_leaves(&undeclared_summary);
    assert!(
        undeclared_leaves
            .iter()
            .any(|d| d.contains("uncontracted function")),
        "expected uncontracted function leaf, got {undeclared_leaves:?}"
    );

    let direct_res = analyze_entry(body, "query_direct_indirect_log", None);
    let direct_summary = function_summary(&direct_res, "query_direct_indirect_log");
    assert_eq!(
        direct_summary.status,
        AnalysisStatus::Unknown,
        "direct unconstrained log_cb call must fail closed: {:?}",
        direct_summary.diagnostics
    );
}
