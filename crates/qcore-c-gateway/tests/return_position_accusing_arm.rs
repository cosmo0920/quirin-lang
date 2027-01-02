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

//! Card RETURN-POSITION-ACCUSING-UNEXERCISED-IN-CORPUS — held-out accusing-arm
//! corpus conformance suite for the C-GATEWAY-RETURN-POSITION widening.
//!
//! Card C-GATEWAY-RETURN-POSITION (wave 33) widened `return` to admit a
//! pointer-valued bounded typed access chain on an unbound base (`Decides`
//! without `Returned`), forcing `returned_place := None` so the exit lowers to
//! `NoOp` and escapes nothing. Because no function of the pinned 185-unit
//! corpus reached the accusing arm, this suite supplies realistic held-out
//! wrapper patterns (backlog/chunk-pointer-like acquiring bodies) driving:
//! - direct accusing returns of 1-hop, 2-hop, 3-hop, and void-pointer chains
//!   while dropping a locally acquired owned allocation -> `Unsafe` (`Leak`,
//!   `ExitCustody::Residual`, no `Unsupported`);
//! - partial-cleanup accusing returns (two allocations, one freed, one dropped);
//! - conditional and early-exit accusing return paths (including nullable
//!   allocation guard + early exit, and `if`/`else` asymmetric leak) -> `Unsafe`
//!   (`Leak`, `ExitCustody::Residual`, no `Unsupported`);
//! - safe controls: returning the owned allocation itself (transfer), freeing
//!   or consuming before returning a field/chain pointer, conditional cleanup on
//!   all exits, and pure field/chain getters -> `Safe` (certificate rechecked);
//! - fail-closed negative controls: bound/acquired base, reassigned base,
//!   call-argument-bound base, freed formal/local base, uncontracted call return,
//!   and interior address-of-field return -> non-`Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `unsigned long
//! long` for 64-bit fields, no plain `long`, no `typedef enum`, no hosted
//! headers). Each test function is analyzed in its own translation unit because
//! `analyze_unrestricted_c11` analyzes the whole TU.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ExitCustody, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn rp_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn rp_alloc_nullable(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn rp_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn rp_transfer(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_consumed(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn rp_observe(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, `unsigned long long`
// for 64-bit scalar fields, no plain `long`, no `typedef enum`, no headers.
const DECLARATIONS: &str = "\
void *rp_alloc(__SIZE_TYPE__ n);\n\
void *rp_alloc_nullable(__SIZE_TYPE__ n);\n\
void rp_free(void *p);\n\
void rp_transfer(void *p);\n\
void rp_observe(void *p);\n\
struct rp_meta { int kind; unsigned long long bytes; void *opaque; };\n\
struct rp_chunk { int flags; struct rp_meta *meta; struct rp_chunk *next; };\n\
struct rp_backlog { int count; struct rp_chunk *head; struct rp_chunk *tail; };\n\
struct rp_ctx { int id; struct rp_chunk *chunk; struct rp_chunk *fallback; struct rp_backlog *backlog; };\n\
struct rp_chunk *rp_uncontracted_get(struct rp_ctx *ctx);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "return_position_accusing_arm.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic return-position accusing-arm contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent return-position accusing-arm test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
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

fn subject_summary(result: &UnrestrictedLegacyResult) -> &LegacyFunctionSummary {
    program(result)
        .functions
        .get("subject")
        .expect("missing projected function `subject`")
}

fn assert_accuses_leak(label: &str, body: &str) {
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "{label}: expected Unsafe (Leak), got {result:?}\n{body}"
    );
    let summary = subject_summary(&result);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "{label}: function status must be Unsafe"
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "{label}: expected at least one Leak diagnostic, got {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Unsupported { .. })),
        "{label}: accusing return-position arm must not emit Unsupported, got {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .any(|exit| exit.custody == ExitCustody::Residual),
        "{label}: accusing return-position arm must record ExitCustody::Residual, got {:?}",
        summary.exits
    );
}

fn assert_safe_control(label: &str, body: &str) {
    let result = analyze(body);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("{label}: expected Safe, got {result:?}\n{body}");
    };
    check_legacy_safety_certificate(certificate)
        .unwrap_or_else(|err| panic!("{label}: Safe certificate failed recheck: {err:?}"));
    let summary = subject_summary(&result);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "{label}: function status must be Safe"
    );
    assert!(
        summary.diagnostics.is_empty(),
        "{label}: Safe control must have no diagnostics, got {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .all(|exit| exit.custody == ExitCustody::Discharged),
        "{label}: Safe control exits must all be Discharged, got {:?}",
        summary.exits
    );
}

fn assert_non_safe_control(label: &str, body: &str) {
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: fail-closed control must never be Safe\n{body}"
    );
    let summary = subject_summary(&result);
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "{label}: function status must never be Safe"
    );
}

#[test]
fn accusing_direct_field_and_chain_returns_report_leak() {
    if !clang_available() {
        return;
    }

    assert_accuses_leak(
        "one_hop_field_return_drops_owned_alloc",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(64);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_accuses_leak(
        "two_hop_backlog_head_return_drops_owned_alloc",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(128);\n\
             return ctx->backlog->head;\n\
         }",
    );

    assert_accuses_leak(
        "three_hop_backlog_next_return_drops_owned_alloc",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(128);\n\
             return ctx->backlog->head->next;\n\
         }",
    );

    assert_accuses_leak(
        "void_pointer_meta_opaque_chain_drops_owned_alloc",
        "void *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(64);\n\
             return ctx->chunk->meta->opaque;\n\
         }",
    );

    assert_accuses_leak(
        "partial_cleanup_second_alloc_leaks_at_chain_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *a = rp_alloc(32);\n\
             void *b = rp_alloc(64);\n\
             rp_free(a);\n\
             return ctx->backlog->head;\n\
         }",
    );
}

#[test]
fn accusing_conditional_and_early_exit_returns_report_leak() {
    if !clang_available() {
        return;
    }

    assert_accuses_leak(
        "early_exit_field_return_leaks_while_fallthrough_frees",
        "struct rp_chunk *subject(struct rp_ctx *ctx, int flag) {\n\
             void *tmp = rp_alloc(64);\n\
             if (flag) {\n\
                 return ctx->chunk;\n\
             }\n\
             rp_free(tmp);\n\
             return ctx->fallback;\n\
         }",
    );

    assert_accuses_leak(
        "nullable_guard_then_early_exit_chain_return_leaks",
        "struct rp_chunk *subject(struct rp_ctx *ctx, int flag) {\n\
             void *tmp = rp_alloc_nullable(64);\n\
             if (!tmp) {\n\
                 return ctx->fallback;\n\
             }\n\
             if (flag) {\n\
                 return ctx->backlog->head;\n\
             }\n\
             rp_free(tmp);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_accuses_leak(
        "else_branch_chain_return_leaks_while_then_branch_frees",
        "struct rp_chunk *subject(struct rp_ctx *ctx, int flag) {\n\
             void *tmp = rp_alloc(64);\n\
             if (flag) {\n\
                 rp_free(tmp);\n\
                 return ctx->chunk;\n\
             } else {\n\
                 return ctx->backlog->tail;\n\
             }\n\
         }",
    );

    assert_accuses_leak(
        "nested_conditional_early_exit_three_hop_chain_leaks",
        "struct rp_chunk *subject(struct rp_ctx *ctx, int a, int b) {\n\
             void *tmp = rp_alloc(96);\n\
             if (a) {\n\
                 if (b) {\n\
                     return ctx->backlog->head->next;\n\
                 }\n\
                 rp_free(tmp);\n\
                 return ctx->backlog->head;\n\
             }\n\
             rp_free(tmp);\n\
             return ctx->chunk;\n\
         }",
    );
}

#[test]
fn safe_controls_transfer_and_cleanup_before_chain_return() {
    if !clang_available() {
        return;
    }

    assert_safe_control(
        "returning_owned_allocation_transfers_custody",
        "void *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(64);\n\
             return tmp;\n\
         }",
    );

    assert_safe_control(
        "free_before_field_pointer_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(64);\n\
             rp_free(tmp);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_safe_control(
        "free_before_backlog_chain_pointer_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(128);\n\
             rp_free(tmp);\n\
             return ctx->backlog->head;\n\
         }",
    );

    assert_safe_control(
        "transfer_before_backlog_chain_pointer_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(128);\n\
             rp_transfer(tmp);\n\
             return ctx->backlog->head;\n\
         }",
    );

    assert_safe_control(
        "conditional_cleanup_on_all_exits_before_chain_returns",
        "struct rp_chunk *subject(struct rp_ctx *ctx, int flag) {\n\
             void *tmp = rp_alloc_nullable(64);\n\
             if (!tmp) {\n\
                 return ctx->fallback;\n\
             }\n\
             if (flag) {\n\
                 rp_free(tmp);\n\
                 return ctx->backlog->head;\n\
             }\n\
             rp_free(tmp);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_safe_control(
        "pure_backlog_chain_getter_without_acquisition",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             return ctx->backlog->head->next;\n\
         }",
    );
}

#[test]
fn fail_closed_negative_controls_are_never_safe() {
    if !clang_available() {
        return;
    }

    assert_non_safe_control(
        "acquired_bound_base_in_return",
        "struct rp_chunk *subject(void) {\n\
             struct rp_ctx *ctx = rp_alloc(sizeof(struct rp_ctx));\n\
             return ctx->chunk;\n\
         }",
    );

    assert_non_safe_control(
        "reassigned_bound_base_in_chain_return",
        "struct rp_chunk *subject(int flag, struct rp_ctx *ctx, struct rp_ctx *other) {\n\
             if (flag) {\n\
                 ctx = other;\n\
             }\n\
             return ctx->backlog->head;\n\
         }",
    );

    assert_non_safe_control(
        "call_arg_bound_base_in_chain_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             rp_observe(ctx->chunk);\n\
             return ctx->backlog->head->next;\n\
         }",
    );

    assert_non_safe_control(
        "freed_formal_base_in_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             rp_free(ctx);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_non_safe_control(
        "freed_local_base_in_return",
        "struct rp_chunk *subject(void) {\n\
             struct rp_ctx *ctx = rp_alloc(sizeof(struct rp_ctx));\n\
             rp_free(ctx);\n\
             return ctx->chunk;\n\
         }",
    );

    assert_non_safe_control(
        "uncontracted_call_in_return",
        "struct rp_chunk *subject(struct rp_ctx *ctx) {\n\
             void *tmp = rp_alloc(64);\n\
             rp_free(tmp);\n\
             return rp_uncontracted_get(ctx);\n\
         }",
    );

    assert_non_safe_control(
        "address_of_field_in_return",
        "struct rp_chunk **subject(struct rp_ctx *ctx) {\n\
             return &ctx->chunk;\n\
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_position_accusing_arm.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_position_accusing_arm",
        "subject",
        "return_position_accusing_arm",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_position_accusing_arm.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "accusing_direct_field_and_chain_returns_report_leak",
                accusing_direct_field_and_chain_returns_report_leak as fn(),
            ),
            (
                "accusing_conditional_and_early_exit_returns_report_leak",
                accusing_conditional_and_early_exit_returns_report_leak as fn(),
            ),
            (
                "safe_controls_transfer_and_cleanup_before_chain_return",
                safe_controls_transfer_and_cleanup_before_chain_return as fn(),
            ),
            (
                "fail_closed_negative_controls_are_never_safe",
                fail_closed_negative_controls_are_never_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_position_accusing_arm.verdicts.lock"
    ));
}
