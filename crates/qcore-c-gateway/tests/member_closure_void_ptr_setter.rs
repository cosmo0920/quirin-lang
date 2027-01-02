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

//! Card `MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL`:
//! callback member closure when a setter stores a callback member from a
//! `void *` formal (`cio_set_log_cb`-shaped, gateway rule 12n).
//!
//! Negative fail-closed controls:
//! 1. A setter storing `ctx->log_cb = (log_cb_t)cb` from a `void *cb` formal
//!    via an explicit cast keeps `cio_ctx.log_cb` open (`callback-member-open`)
//!    even when every caller passes a known contracted logger, so invoking
//!    either the contracted member wrapper (`cio_log_emit`) or `ctx->log_cb(...)`
//!    directly stays `AnalysisStatus::Unknown` (never `Safe`).
//! 2. An implicit `void *` formal setter (`ctx->log_cb = cb`,
//!    `cio_set_log_callback`-shaped) keeps `cio_ctx.log_cb` open and `Unknown`
//!    (never `Safe`) whenever any caller passes an unresolved actual (caller
//!    formal, variable, non-function-pointer data member, call result, or
//!    integer cast `(void *)n`) or takes the setter's address.
//! 3. An implicit `void *` formal setter whose body writes to its formal
//!    (`cb = fallback_cb; ctx->log_cb = cb;`) keeps `cio_ctx.log_cb` open and
//!    `Unknown` (never `Safe`).
//! 4. Absent `RunMemberFacts` (`None`), invoking the callback member stays
//!    `AnalysisStatus::Unknown` (`callback-member-open`, never `Safe`).
//! 5. Closing an implicit `void *` formal setter over an uncontracted logger
//!    (`noisy_log`) refuses fail-closed (`callback-uncontracted`, `Unknown`,
//!    never `Safe`).
//!
//! Positive controls:
//! 6. A direct contracted call to the same logger (`quiet_log`) certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`,
//!    even when an open `void *` setter exists in the same run.
//! 7. Direct known-function-constant member writes (`ctx->log_cb = quiet_log`)
//!    without any open `void *` setter close `cio_ctx.log_cb` over
//!    `{"quiet_log"}` and certify `AnalysisStatus::Safe`.
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL test: {reason}"
            );
            false
        }
    }
}

const CONTRACTS_QV: &str = "\
module contract;

extern fn cio_log_emit(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(msg);
    ensures normal resource_callback_member_invoked(ctx, cio_ctx.log_cb, ctx, level, file, line, msg);
    ensures normal resource_return_none();
};

extern fn quiet_log(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: only `int`, pointers, and `__SIZE_TYPE__` (never
// plain `long` or `unsigned long` at contract positions, never `typedef enum`).
const HEADERS: &str = "\
struct cio_ctx;
typedef int (*log_cb_t)(struct cio_ctx *, int, const char *, int, const char *);
struct cio_ctx {
    int log_level;
    log_cb_t log_cb;
};
void cio_log_emit(struct cio_ctx *ctx, int level, const char *file, int line, const char *msg);
int quiet_log(struct cio_ctx *ctx, int level, const char *file, int line, const char *msg);
int noisy_log(struct cio_ctx *ctx, int level, const char *file, int line, const char *msg);
";

const CALLERS: &str = "\
int emit_via_member(struct cio_ctx *ctx) {
    cio_log_emit(ctx, 1, \"f.c\", 10, \"msg\");
    return 0;
}

int invoke_member_directly(struct cio_ctx *ctx) {
    return ctx->log_cb(ctx, 1, \"f.c\", 12, \"msg\");
}

int call_logger_directly(struct cio_ctx *ctx) {
    return quiet_log(ctx, 1, \"f.c\", 14, \"ok\");
}
";

const IMPLICIT_SETTER: &str = "\
void cio_set_log_cb(struct cio_ctx *ctx, void (*cb)) {
    ctx->log_cb = cb;
}
";

const CAST_SETTER: &str = "\
void cio_set_log_cb(struct cio_ctx *ctx, void *cb) {
    ctx->log_cb = (log_cb_t)cb;
}
";

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "member_closure_void_ptr_setter.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic member_closure_void_ptr_setter.qv contracts load")
}

fn facts(body: &str) -> MemberFacts {
    let text = format!("{HEADERS}{body}");
    read_unit(
        &text,
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read_unit failed: {error}\n{text}"))
}

fn run(units: Vec<MemberFacts>) -> Arc<RunMemberFacts> {
    Arc::new(RunMemberFacts::new(units, BTreeMap::new()))
}

fn analyze_row(
    entry: &str,
    run_facts: Option<Arc<RunMemberFacts>>,
) -> (UnrestrictedLegacyResult, AnalysisStatus, Vec<String>) {
    let contracts = contracts();
    let text = format!("{HEADERS}{CALLERS}");
    let outcome = scoped(run_facts, || {
        verdict_lock::analyze_recorded_c11(
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
            entry,
            &contracts,
            &format!("entry: {entry}"),
        )
    })
    .expect("analysis should complete");
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial
            .as_ref()
            .expect("Unknown result carries partial summary"),
    };
    let row = &summary.functions[entry];
    let leaves = row
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    let status = row.status;
    (outcome, status, leaves)
}

/// Negative control 1: a setter storing `ctx->log_cb = (log_cb_t)cb` from a
/// `void *cb` formal keeps `cio_ctx.log_cb` open and `Unknown` (never `Safe`)
/// at both the contracted member-invocation site and a direct `ctx->log_cb(...)`
/// call site, even when every caller passes the contracted `quiet_log`.
#[test]
fn void_ptr_setter_explicit_cast_keeps_member_open_and_unknown() {
    if !clang_available() {
        return;
    }
    let reg = "\
void cio_set_log_cb(struct cio_ctx *ctx, void *cb);
void reg(struct cio_ctx *ctx) {
    cio_set_log_cb(ctx, (void *)quiet_log);
}
";
    let member_run = run(vec![facts(CAST_SETTER), facts(CALLERS), facts(reg)]);
    let closure = member_run.closure("cio_ctx.log_cb");
    assert!(
        closure.is_err(),
        "explicit cast from void * formal must keep cio_ctx.log_cb open: {closure:?}"
    );

    let (_, status, leaves) = analyze_row("emit_via_member", Some(Arc::clone(&member_run)));
    assert_eq!(status, AnalysisStatus::Unknown, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "expected callback-member-open diagnostic, got {leaves:?}"
    );

    let (_, direct_status, direct_leaves) = analyze_row("invoke_member_directly", Some(member_run));
    assert_eq!(direct_status, AnalysisStatus::Unknown, "{direct_leaves:?}");
}

/// Negative control 2: an implicit `void *` formal setter (`cio_set_log_cb`)
/// stays open and `Unknown` (never `Safe`) when any caller hands a caller
/// formal, variable, non-function-pointer data member, call result, or integer
/// cast, or when the setter's address is taken.
#[test]
fn void_ptr_setter_implicit_unresolved_actuals_keep_member_open_and_unknown() {
    if !clang_available() {
        return;
    }
    let named_caller = "\
void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));
void reg_known(struct cio_ctx *ctx) {
    cio_set_log_cb(ctx, quiet_log);
}
";
    for (label, extra_unit) in [
        (
            "caller formal",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             void fwd(struct cio_ctx *ctx, void *cb) { cio_set_log_cb(ctx, cb); }\n",
        ),
        (
            "variable",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             void *any_cb;\n\
             void reg_var(struct cio_ctx *ctx) { cio_set_log_cb(ctx, any_cb); }\n",
        ),
        (
            "non-fp data member",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             struct box { void *p; };\n\
             void reg_mem(struct cio_ctx *ctx, struct box *b) { cio_set_log_cb(ctx, b->p); }\n",
        ),
        (
            "call result",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             void *get_cb(void);\n\
             void reg_call(struct cio_ctx *ctx) { cio_set_log_cb(ctx, get_cb()); }\n",
        ),
        (
            "integer cast",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             void reg_int(struct cio_ctx *ctx, __SIZE_TYPE__ n) { cio_set_log_cb(ctx, (void *)n); }\n",
        ),
        (
            "address-taken setter",
            "void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));\n\
             void (*setter_ptr)(struct cio_ctx *, void *) = cio_set_log_cb;\n",
        ),
    ] {
        let member_run = run(vec![
            facts(IMPLICIT_SETTER),
            facts(CALLERS),
            facts(named_caller),
            facts(extra_unit),
        ]);
        let closure = member_run.closure("cio_ctx.log_cb");
        assert!(
            closure.is_err(),
            "{label}: expected open closure, got {closure:?}"
        );
        let (_, status, leaves) = analyze_row("emit_via_member", Some(member_run));
        assert_eq!(status, AnalysisStatus::Unknown, "{label}: {leaves:?}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-member-open")),
            "{label}: expected callback-member-open, got {leaves:?}"
        );
    }
}

/// Negative control 3: a `void *` setter whose body overwrites its formal
/// parameter before storing it into `ctx->log_cb` opens `cio_ctx.log_cb` and
/// keeps `emit_via_member` `Unknown` (never `Safe`).
#[test]
fn void_ptr_setter_written_formal_keeps_member_open_and_unknown() {
    if !clang_available() {
        return;
    }
    let written_setter = "\
void *fallback_cb;
void cio_set_log_cb(struct cio_ctx *ctx, void (*cb)) {
    cb = fallback_cb;
    ctx->log_cb = cb;
}
";
    let reg = "\
void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));
void reg(struct cio_ctx *ctx) {
    cio_set_log_cb(ctx, quiet_log);
}
";
    let member_run = run(vec![facts(written_setter), facts(CALLERS), facts(reg)]);
    assert!(
        member_run.closure("cio_ctx.log_cb").is_err(),
        "written void * formal must open cio_ctx.log_cb"
    );
    let (_, status, leaves) = analyze_row("emit_via_member", Some(member_run));
    assert_eq!(status, AnalysisStatus::Unknown, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "{leaves:?}"
    );
}

/// Negative control 4: without `RunMemberFacts`, `emit_via_member` cannot
/// close `cio_ctx.log_cb` and stays `Unknown` (`callback-member-open`).
#[test]
fn absent_run_facts_keeps_member_invocation_unknown() {
    if !clang_available() {
        return;
    }
    let (_, status, leaves) = analyze_row("emit_via_member", None);
    assert_eq!(status, AnalysisStatus::Unknown, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "{leaves:?}"
    );
}

/// Negative control 5: when an implicit `void *` setter closes over an
/// uncontracted candidate (`noisy_log`), `emit_via_member` refuses fail-closed
/// (`callback-uncontracted`, `Unknown`, never `Safe`).
#[test]
fn void_ptr_setter_uncontracted_candidate_stays_unknown() {
    if !clang_available() {
        return;
    }
    let reg_noisy = "\
void cio_set_log_cb(struct cio_ctx *ctx, void (*cb));
void reg_noisy(struct cio_ctx *ctx) {
    cio_set_log_cb(ctx, noisy_log);
}
";
    let member_run = run(vec![
        facts(IMPLICIT_SETTER),
        facts(CALLERS),
        facts(reg_noisy),
    ]);
    assert_eq!(
        member_run.closure("cio_ctx.log_cb"),
        Ok(BTreeSet::from(["noisy_log".to_owned()]))
    );
    let (_, status, leaves) = analyze_row("emit_via_member", Some(member_run));
    assert_eq!(status, AnalysisStatus::Unknown, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-uncontracted")),
        "{leaves:?}"
    );
}

/// Positive control 6: a direct contracted call to `quiet_log` certifies
/// `Safe` and passes `check_legacy_safety_certificate`, even when an open
/// `void *` setter is present in the same run.
#[test]
fn positive_control_direct_contracted_logger_call_certifies_safe() {
    if !clang_available() {
        return;
    }
    let open_run = run(vec![facts(CAST_SETTER), facts(CALLERS)]);
    assert!(open_run.closure("cio_ctx.log_cb").is_err());

    let (_outcome, status, leaves) = analyze_row("call_logger_directly", Some(open_run));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(leaves.is_empty(), "expected no refusal leaves: {leaves:?}");
}

/// Positive control 7: direct known-function-constant member writes
/// (`ctx->log_cb = quiet_log`) without any open `void *` setter close
/// `cio_ctx.log_cb` over `{"quiet_log"}` and certify `Safe`.
#[test]
fn positive_control_closed_known_fn_const_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let known_writer = "\
void install_known(struct cio_ctx *ctx) {
    ctx->log_cb = quiet_log;
}
";
    let closed_run = run(vec![facts(known_writer), facts(CALLERS)]);
    assert_eq!(
        closed_run.closure("cio_ctx.log_cb"),
        Ok(BTreeSet::from(["quiet_log".to_owned()]))
    );

    let (_outcome, status, leaves) = analyze_row("emit_via_member", Some(closed_run));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(leaves.is_empty(), "expected no refusal leaves: {leaves:?}");
}

/// Every case above, replayed and pinned by
/// `locks/member_closure_void_ptr_setter.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_closure_void_ptr_setter",
        "per-case",
        "member_closure_void_ptr_setter",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_closure_void_ptr_setter.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "void_ptr_setter_explicit_cast_keeps_member_open_and_unknown",
                void_ptr_setter_explicit_cast_keeps_member_open_and_unknown as fn(),
            ),
            (
                "void_ptr_setter_implicit_unresolved_actuals_keep_member_open_and_unknown",
                void_ptr_setter_implicit_unresolved_actuals_keep_member_open_and_unknown as fn(),
            ),
            (
                "void_ptr_setter_written_formal_keeps_member_open_and_unknown",
                void_ptr_setter_written_formal_keeps_member_open_and_unknown as fn(),
            ),
            (
                "absent_run_facts_keeps_member_invocation_unknown",
                absent_run_facts_keeps_member_invocation_unknown as fn(),
            ),
            (
                "void_ptr_setter_uncontracted_candidate_stays_unknown",
                void_ptr_setter_uncontracted_candidate_stays_unknown as fn(),
            ),
            (
                "positive_control_direct_contracted_logger_call_certifies_safe",
                positive_control_direct_contracted_logger_call_certifies_safe as fn(),
            ),
            (
                "positive_control_closed_known_fn_const_write_certifies_safe",
                positive_control_closed_known_fn_const_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_closure_void_ptr_setter.verdicts.lock"
    ));
}
