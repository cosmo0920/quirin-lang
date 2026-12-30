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

//! Card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (rules 70, 38k;
//! `QCore.SetterHandoff`): reading a same-unit rule-70 setter call
//! `set(ctx, p)` handed the caller's own allocation as rule 38k's hand-off
//! under H1–H3 and `mes_caller_slot`.
//!
//! Positive cases discharge to `Safe` with the stated premise `mes_caller_slot`
//! under rule `38k` (and withhold any summary for the caller). Negative
//! controls (non-Borrowed formal, extra side effects, H1/H2/H3 violations,
//! non-formal holder, rebound formal, loop, leaked allocation) stay
//! fail-closed (`Unknown` or `Unsafe`), never `Safe`.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qv`; `Safe` here is `Safe` over those
//! synthetic trusted test assumptions and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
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
struct inner { void *buf; }; \
struct s { int n; void *buf; struct s *next; struct s *q; struct inner in; }; \
static inline void set_ctx(struct s *c, void *v) { c->buf = v; } \
static inline void set_nested(struct s *c, void *v) { c->in.buf = v; } \
static inline void set_pair(struct s *c, void *a, void *b) { c->buf = a; c->q = b; } \
static inline void set_non_borrowed(struct s *c, void *v) { k_free(v); c->buf = v; } \
static inline void set_extra_scalar(struct s *c, void *v) { c->n = 1; c->buf = v; } \
static inline void set_extra_call(struct s *c, void *v) { k_read(0, v, 0); c->buf = v; } \
static inline void set_extra_null(struct s *c, void *v) { c->q = (void *) 0; c->buf = v; } \
static inline void set_branch(struct s *c, void *v, int f) { if (f) c->buf = v; }";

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
            eprintln!("skipping Clang-dependent setter-handoff test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn analyse(body: &str) -> (&'static str, bool, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let has_premise = member_handoff::premise_carried(function);
    let mut keys = function
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, has_premise, keys)
}

#[test]
fn positive_setter_handoffs_discharge_under_mes_caller_slot() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "local_allocation",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); return 0; }",
        ),
        (
            "owned_call_result",
            "int w(struct s *ctx) { set_ctx(ctx, k_alloc(8)); return 0; }",
        ),
        (
            "nested_member_setter",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_nested(ctx, p); return 0; }",
        ),
        (
            "two_store_setter",
            "int w(struct s *ctx) { void *a = k_alloc(8); if (!a) return -1; \
             void *b = k_alloc(8); if (!b) { k_free(a); return -1; } \
             set_pair(ctx, a, b); return 0; }",
        ),
        (
            "pointer_cast_value",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, (void *) p); return 0; }",
        ),
    ];
    for (id, body) in cases {
        let (status, has_premise, keys) = analyse(body);
        assert_eq!(status, "Safe", "{id}: expected Safe, got {status}: {keys:?}");
        assert!(
            has_premise,
            "{id}: admitted setter hand-off must carry mes_caller_slot"
        );
    }
}

#[test]
fn negative_controls_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    let cases = [
        // Non-Borrowed formal (setter frees v).
        (
            "non_borrowed_formal",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_non_borrowed(ctx, p); return 0; }",
            "Unknown",
        ),
        // Extra side effects in setter body: scalar write.
        (
            "extra_scalar_side_effect",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_extra_scalar(ctx, p); return 0; }",
            "Unknown",
        ),
        // Extra side effects in setter body: function call.
        (
            "extra_call_side_effect",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_extra_call(ctx, p); return 0; }",
            "Unknown",
        ),
        // Extra side effects in setter body: additional NULL pointer store.
        (
            "extra_null_store",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_extra_null(ctx, p); return 0; }",
            "Unknown",
        ),
        // Conditional store in setter body (branch).
        (
            "conditional_setter_body",
            "int w(struct s *ctx, int f) { void *p = k_alloc(8); if (!p) return -1; set_branch(ctx, p, f); return 0; }",
            "Unknown",
        ),
        // H1 violation: holder place used before setter call.
        (
            "h1_holder_used_before_store",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; \
             k_read(0, ctx->buf, 0); set_ctx(ctx, p); return 0; }",
            "Unknown",
        ),
        // H1 violation: holder place used after setter call.
        (
            "h1_holder_used_after_store",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; \
             set_ctx(ctx, p); k_read(0, ctx->buf, 0); return 0; }",
            "Unknown",
        ),
        // H2 violation: local p passed to a call before setter call (cb_init shape).
        (
            "h2_local_used_before_store",
            "int w(struct s *ctx) { int ret; void *p = k_alloc(8); if (!p) return -1; \
             ret = k_read(0, p, 0); if (ret == -1) { k_free(p); return -1; } \
             set_ctx(ctx, p); return 0; }",
            "Unknown",
        ),
        // H2 violation: local p released after setter call.
        (
            "h2_local_released_after_store",
            "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; \
             set_ctx(ctx, p); k_free(p); return 0; }",
            "Unknown",
        ),
        // Non-formal holder: local alias of formal.
        (
            "non_formal_local_alias_holder",
            "int w(struct s *ctx) { struct s *m = ctx; void *p = k_alloc(8); if (!p) return -1; \
             set_ctx(m, p); return 0; }",
            "Unknown",
        ),
        // Non-formal holder: stack local struct.
        (
            "non_formal_stack_holder",
            "int w(void) { struct s local; void *p = k_alloc(8); if (!p) return -1; \
             set_ctx(&local, p); return 0; }",
            "Unknown",
        ),
        // Rebound formal holder.
        (
            "rebound_formal_holder",
            "int w(struct s *ctx, struct s *other) { ctx = other; void *p = k_alloc(8); \
             if (!p) return -1; set_ctx(ctx, p); return 0; }",
            "Unknown",
        ),
        // Setter call inside a loop.
        (
            "setter_in_loop",
            "int w(struct s *ctx, int c) { void *p = k_alloc(8); if (!p) return -1; \
             while (c) { set_ctx(ctx, p); c = 0; } return 0; }",
            "Unknown",
        ),
        // Leaked allocation: second allocation never handed off or freed.
        (
            "leaked_second_allocation",
            "int w(struct s *ctx) { void *p = k_alloc(8); void *q; if (!p) return -1; \
             q = k_alloc(8); set_ctx(ctx, p); if (!q) return -1; return 0; }",
            "Unsafe",
        ),
        // Leaked allocation: setter on one branch only.
        (
            "leaked_on_other_branch",
            "int w(struct s *ctx, int c) { void *p = k_alloc(8); if (!p) return -1; \
             if (c) set_ctx(ctx, p); return 0; }",
            "Unsafe",
        ),
    ];
    for (id, body, expected) in cases {
        let (status, _, keys) = analyse(body);
        assert_eq!(
            status, expected,
            "{id}: expected {expected}, got {status}: {keys:?}"
        );
        assert_ne!(status, "Safe", "{id}: negative control must never be Safe");
    }
}
