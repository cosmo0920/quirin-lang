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

//! Card **CB-4-VTABLE-EXIT-RELEASE** (gateway rule 12t, amended in place;
//! `QCore.RetentionPathExitLeak`): a tracked identity an inline setter stores
//! into a member of the caller's formal (`set_ctx(ctx, p)` with
//! `set_ctx(c, v) { c->buf = v; }`, rule 70's retention) is refused at the
//! exit (`retention-undecided`), not accused of a leak.
//!
//! The shape is Fluent Bit 26af7778's `processor_sampling`
//! `sampling_probabilistic.c::cb_init`: `settings` is allocated, borrowed by a
//! configuration call, freed on its failure, and handed to
//! `sampling_set_context(ctx, settings)` (`sampling.h`), which the backend's
//! `cb_exit` releases through the vtable at teardown. At the base the row was
//! `Unsafe` with a `Leak` beside the exit refusal; it is now `Unknown` with the
//! refusal alone. The controls keep every other leak, refusal and `Safe`.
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
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep `usize`/`isize` contract
// positions readable on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
struct s { int n; void *buf; struct s *next; struct s *q; }; \
static inline void set_ctx(struct s *c, void *v) { c->buf = v; }";

const UNDECIDED: &str = "unsupported:a holder retaining `a pointer this body tracks` may outlive \
this function's frame (retention-undecided)";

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
            eprintln!("skipping Clang-dependent path-retention exit test: {reason}");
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w` and its sorted, de-duplicated diagnostic keys.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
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
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

/// `(id, body, verdict, whether the exit refusal is present, whether a leak is)`.
const CASES: &[(&str, &str, &str, bool, bool)] = &[
    // The inline setter: since CUSTODY-BREAKAGE-SETTER-HANDOFF, a pure rule-70
    // setter call satisfying H1-H3 is read as rule 38k's hand-off (`Safe` under
    // `mes_caller_slot`).
    (
        "setter_01_simple",
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); return 0; }",
        "Safe",
        false,
        false,
    ),
    // `sampling_probabilistic.c::cb_init` at 26af7778, generic surface: H2
    // rejects `p` as a call actual before the setter, so CB-4's path-retention
    // exit refusal still applies (`Unknown`, no leak).
    (
        "setter_02_cb_init_shape",
        "int w(struct s *ctx) { int ret; void *p; p = k_alloc(8); if (!p) { return -1; } \
         ret = k_read(0, (void *) p, 0); if (ret == -1) { k_free(p); return -1; } \
         set_ctx(ctx, p); return 0; }",
        "Unknown",
        true,
        false,
    ),
    // Control: the same body without the setter is the leak it was.
    (
        "control_01_no_setter_leaks",
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; return 0; }",
        "Unsafe",
        false,
        true,
    ),
    // Control: `p` is handed off via the setter (rule 38k), and the second
    // allocation `q` still leaks (`Unsafe`, no exit refusal).
    (
        "control_02_unheld_second_allocation_leaks",
        "int w(struct s *ctx) { void *p = k_alloc(8); void *q; if (!p) return -1; \
         q = k_alloc(8); set_ctx(ctx, p); if (!q) return -1; return 0; }",
        "Unsafe",
        false,
        true,
    ),
    // Control: a release of the held identity fails H2, so it falls back to
    // rule 70 and is refused as before (`Unknown`).
    (
        "control_03_released_while_held",
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; set_ctx(ctx, p); \
         k_free(p); return 0; }",
        "Unknown",
        true,
        false,
    ),
    // Control: the direct store is rule 38k's hand-off, `Safe` as before.
    (
        "control_04_direct_store_handoff",
        "int w(struct s *ctx) { void *p = k_alloc(8); if (!p) return -1; ctx->buf = p; return 0; }",
        "Safe",
        false,
        false,
    ),
    // Boundary: held on one arm only. Since CUSTODY-BREAKAGE-SETTER-HANDOFF,
    // the true arm hands `p` off (rule 38k) while the false arm leaks `p`
    // (`Unsafe`).
    (
        "boundary_01_setter_on_one_arm",
        "int w(struct s *ctx, int c) { void *p = k_alloc(8); if (!p) return -1; \
         if (c) set_ctx(ctx, p); return 0; }",
        "Unsafe",
        false,
        true,
    ),
];

#[test]
fn a_path_held_identity_is_refused_not_accused() {
    if !clang_available() {
        return;
    }
    for &(id, body, verdict, refused, leak) in CASES {
        let (status, keys) = outcome(body);
        assert_eq!(status, verdict, "{id}: {keys:?}");
        assert_eq!(
            keys.iter().any(|k| k == UNDECIDED),
            refused,
            "{id}: {keys:?}"
        );
        assert_eq!(keys.iter().any(|k| k == "leak"), leak, "{id}: {keys:?}");
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "descriptor_generic.qv",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("retention_path_exit_leak");
    for &(id, body, _, _, _) in CASES {
        let full_source = format!("{DECLARATIONS} {body}");
        let (verdict, diagnostics) = outcome(body);
        session.record(
            id,
            "w",
            "descriptor_generic",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/retention_path_exit_leak.verdicts.lock"));
}
