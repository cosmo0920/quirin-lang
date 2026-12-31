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

//! Card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (gateway rule 38k extended;
//! `QCore.MemberHandoff`): a call `set(ctx, p)` to a same-unit setter whose
//! derived summary is rule 70's path retention (body consisting solely of the
//! retained store(s), every formal `Borrowed`), handed a tracked identity `p`
//! at a path holder below the caller's unrebound formal `ctx`, is read as
//! rule 38k's hand-off (`Safe` under `mes_caller_slot`) when H1–H3 hold, and
//! fails closed otherwise.
//!
//! Every `Safe` here is `Safe` over the synthetic `k_*` fixture contracts of
//! `fixtures/contracts/descriptor_generic.qv` and the stated premise
//! `mes_caller_slot`, which the row lists; every `Safe` certificate is
//! rechecked.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff;
use qcore_contract::contract_loader::load_resource_contract_sources;

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep `usize`/`isize` contract
// positions readable on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
void use_ptr(void *p); \
void take_ctx(struct s *ctx); \
void ext_set_ctx(struct s *c, void *v); \
struct inner { void *buf; int len; }; \
struct s { int n; void *buf; void *other; struct inner in; struct s *next; }; \
static inline void set_ctx(struct s *c, void *v) { c->buf = v; } \
static inline void set_nested(struct s *c, void *v) { c->in.buf = v; } \
static inline void set_pair(struct s *c, void *a, void *b) { c->buf = a; c->other = b; } \
static inline void set_two_roots(struct s *c1, void *a, struct s *c2, void *b) { c1->buf = a; c2->buf = b; } \
static inline void set_with_side_effect(struct s *c, void *v) { c->buf = v; c->n = 1; } \
static inline void set_conditional(struct s *c, void *v) { if (c) { c->buf = v; } } \
static inline void set_duplicate(struct s *c, void *v) { c->buf = v; c->other = v; } \
static inline void set_with_unused(struct s *c, void *v, int k) { c->buf = v; } \
static inline void set_with_null_clear(struct s *c, void *v) { c->buf = v; c->other = (void *)0; }";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent setter hand-off test: {reason}");
            false
        }
    }
}

fn row(body: &str, function: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        function,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection for `{function}`: {other:?}"),
    };
    let row = summary
        .functions
        .get(function)
        .cloned()
        .unwrap_or_else(|| panic!("`{function}` not analysed: {summary:?}"));
    verdict_lock::record_running_case(
        &format!("// function: {function}\n{source}"),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    );
    row
}

// ---------------------------------------------------------------------------
// Positive: pure rule-70 setter calls admitted as rule 38k hand-offs
// ---------------------------------------------------------------------------

#[test]
fn pure_rule70_setter_handoff_is_safe_under_mes_caller_slot() {
    if !clang_available() {
        return;
    }
    for body in [
        // Basic local acquisition handed to a same-unit rule-70 setter.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); return 0; }",
        // Implicit pointer-to-pointer conversion on the local acquisition (`struct inner *` -> `void *`).
        "int w(struct s *ctx) { struct inner *p = k_alloc(16); if (!p) return -1; set_ctx(ctx, p); return 0; }",
        // Owned call result passed directly to the setter.
        "void w(struct s *ctx) { set_ctx(ctx, k_alloc(8)); }",
        // Nested embedded member path (`c->in.buf = v`).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_nested(ctx, p); return 0; }",
        // Multi-store setter handing off two distinct allocations into disjoint members.
        "int w(struct s *ctx) { void *p = k_alloc(8); void *q = k_alloc(8); set_pair(ctx, p, q); return 0; }",
        // Null test of the place after the setter call is admitted by H1.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); if (!ctx->buf) return -1; return 0; }",
        // Sibling member write after the setter call is disjoint storage.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); ctx->n = 1; return 0; }",
    ] {
        let summary = row(body, "w");
        assert_eq!(summary.status, AnalysisStatus::Safe, "{body}: {summary:?}");
        assert!(
            member_handoff::premise_carried(&summary),
            "{body}: expected mes_caller_slot premise"
        );
    }
}

#[test]
fn setter_handed_null_stays_rule70_safe_without_handoff_premise() {
    if !clang_available() {
        return;
    }
    let summary = row("void w(struct s *ctx) { set_ctx(ctx, (void *)0); }", "w");
    assert_eq!(summary.status, AnalysisStatus::Safe, "{summary:?}");
    assert!(
        !member_handoff::premise_carried(&summary),
        "null retention should not carry mes_caller_slot"
    );
}

// ---------------------------------------------------------------------------
// Soundness controls: leaks and release-after-handoff
// ---------------------------------------------------------------------------

#[test]
fn allocation_not_handed_off_still_leaks() {
    if !clang_available() {
        return;
    }
    for body in [
        // No setter call at all.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; return 0; }",
        // Setter called on one branch only; the other branch leaks.
        "int w(struct s *ctx, int c) { void *p = k_alloc(8); if (!p) return -1; if (c) set_ctx(ctx, p); return 0; }",
    ] {
        let summary = row(body, "w");
        assert_eq!(
            summary.status,
            AnalysisStatus::Unsafe,
            "{body}: {summary:?}"
        );
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
            "{body}: expected Leak diagnostic: {summary:?}"
        );
    }
}

#[test]
fn release_after_handoff_and_stale_value_are_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        // Release after setter hand-off (double-free hazard; H2 violated).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); k_free(p); return 0; }",
        // Aliased before setter and released through alias after hand-off (H2 violated).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; void *q = p; set_ctx(ctx, p); k_free(q); return 0; }",
        // Already released before setter (H2 + H3 violated).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; k_free(p); set_ctx(ctx, p); return 0; }",
    ] {
        let summary = row(body, "w");
        assert_ne!(summary.status, AnalysisStatus::Safe, "{body}: {summary:?}");
    }
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls: H1-H3, formal, loop, side effects, external
// ---------------------------------------------------------------------------

#[test]
fn h1_h2_h3_and_setter_body_violations_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        // H1: place used after setter.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); use_ptr(ctx->buf); return 0; }",
        // H1: place written twice via setter.
        "int w(struct s *ctx) { void *p = k_alloc(8); void *q = k_alloc(8); if (!p || !q) { k_free(p); k_free(q); return -1; } set_ctx(ctx, p); set_ctx(ctx, q); return 0; }",
        // H2: local passed to another call before setter (cb_init shape).
        "int w(struct s *ctx) { int ret; void *p = k_alloc(8); if (!p) return -1; ret = k_read(0, (void *) p, 0); if (ret == -1) { k_free(p); return -1; } set_ctx(ctx, p); return 0; }",
        // H2: local used after setter.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); use_ptr(p); return 0; }",
        // Rebound formal ctx.
        "int w(struct s *ctx, struct s *other) { void *p = k_alloc(8); if (!p) return -1; ctx = other; set_ctx(ctx, p); return 0; }",
        // Local alias of formal ctx.
        "int w(struct s *ctx) { struct s *m = ctx; void *p = k_alloc(8); if (!p) return -1; set_ctx(m, p); return 0; }",
        // Setter called inside a loop.
        "int w(struct s *ctx, int n) { while (n-- > 0) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); } return 0; }",
        // Formal passed whole after setter.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); take_ctx(ctx); return 0; }",
        // Setter with extra scalar side effect.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_with_side_effect(ctx, p); return 0; }",
        // Setter with conditional branch.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_conditional(ctx, p); return 0; }",
        // Setter duplicating the same retained formal into two slots.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_duplicate(ctx, p); return 0; }",
        // Setter with extra unused formal.
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_with_unused(ctx, p, 0); return 0; }",
        // Setter with extra non-retained store (NULL clear).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_with_null_clear(ctx, p); return 0; }",
        // External / uncontracted setter (prototype only).
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; ext_set_ctx(ctx, p); return 0; }",
        // Multi-store setter called with overlapping destination places (`ctx->buf` twice).
        "int w(struct s *ctx) { void *p = k_alloc(8); void *q = k_alloc(8); set_two_roots(ctx, p, ctx, q); return 0; }",
    ] {
        let summary = row(body, "w");
        assert_ne!(
            summary.status,
            AnalysisStatus::Safe,
            "{body}: expected non-Safe, got {summary:?}"
        );
        assert!(
            !member_handoff::premise_carried(&summary),
            "{body}: violated setter hand-off must not carry mes_caller_slot"
        );
    }
}

#[test]
fn caller_of_setter_handoff_function_keeps_summary_withheld() {
    if !clang_available() {
        return;
    }
    let body = "\
        static int init_ctx(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); return 0; } \
        int w(struct s *ctx) { return init_ctx(ctx); }";
    let init_row = row(body, "init_ctx");
    assert_eq!(init_row.status, AnalysisStatus::Safe, "{init_row:?}");
    assert!(member_handoff::premise_carried(&init_row));
    let caller_row = row(body, "w");
    assert_eq!(
        caller_row.status,
        AnalysisStatus::Unknown,
        "summary must stay withheld from caller: {caller_row:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/setter_handoff.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "setter_handoff",
        "subject",
        "setter_handoff",
        &verdict_lock::canonical_contracts_sha256(&[(
            "descriptor_generic.qv",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        )]),
        &[
            (
                "pure_rule70_setter_handoff_is_safe_under_mes_caller_slot",
                pure_rule70_setter_handoff_is_safe_under_mes_caller_slot as fn(),
            ),
            (
                "setter_handed_null_stays_rule70_safe_without_handoff_premise",
                setter_handed_null_stays_rule70_safe_without_handoff_premise as fn(),
            ),
            (
                "allocation_not_handed_off_still_leaks",
                allocation_not_handed_off_still_leaks as fn(),
            ),
            (
                "release_after_handoff_and_stale_value_are_never_safe",
                release_after_handoff_and_stale_value_are_never_safe as fn(),
            ),
            (
                "h1_h2_h3_and_setter_body_violations_fail_closed",
                h1_h2_h3_and_setter_body_violations_fail_closed as fn(),
            ),
            (
                "caller_of_setter_handoff_function_keeps_summary_withheld",
                caller_of_setter_handoff_function_keeps_summary_withheld as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/setter_handoff.verdicts.lock"));
}
