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

//! Card **W44-CONDITION-DISCARDED-DERIVED-RESULT**: a discarded derived call
//! result in a controlling expression (`if` / `while` / `for`) is lowered as a
//! discarded `None` (`destination: None`, `produced_sites: []`), not bound to
//! a fresh synthetic temporary.
//!
//! Verifies end to end:
//! 1. Positive cases (`if (d_chr(s, ':'))`, `if (d_chr(live, ':') != 0)`,
//!    `while (d_chr(s, ':'))`, `for (; d_chr(s, ':'); )`, and compound `&&`
//!    conditions routed through `legacy_condition_desugar.rs`) certify `Safe`
//!    without creating any phantom temporary or produced site.
//! 2. Source-base liveness obligations are preserved: a discarded derived call
//!    over a freed derived source accuses `UseAfterRelease` (`Unsafe`), and
//!    over a freed identity source refuses with `UnknownAlias` (non-`Safe`).
//! 3. Unchecked nullable bases are never silently narrowed by testing a
//!    discarded derived result (non-null consumer stays non-`Safe`, early
//!    return on `!d_chr(b, ':')` still accuses `Leak`).
//! 4. Custody-use controls: passing a derived result directly to `d_free` in a
//!    condition is refused, assigning and freeing it accrues `InvalidRelease`,
//!    and an owned-result call in a condition is refused when discarded or
//!    accused as `Leak` when assigned without release.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` (never plain `long`/`unsigned long`),
//! declares all synthetic callees inline without system headers, and pins no
//! line numbers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyCfg, LegacyDiagnosticKind, LegacyInstruction,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe declarations using `__SIZE_TYPE__` so LP64 and Windows LLP64
// agree on every contract position.
const DECLARATIONS: &str = "\
char *d_alloc(__SIZE_TYPE__ n); \
void d_free(void *p); \
void d_consume(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
char *d_chr(const char *s, int c); \
void *d_copy(void *restrict dst, const void *restrict src, __SIZE_TYPE__ n); \
void *q_maybe_alloc(void); \
void q_nullable_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "derived_result_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
        (
            "q_nullable.qcore".to_owned(),
            include_str!("fixtures/contracts/q_nullable.qv").to_owned(),
        ),
    ]))
    .expect("the derived-result and nullable fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent W44-CONDITION-DISCARDED-DERIVED-RESULT test: {reason}"
            );
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
    cfg: LegacyCfg,
}

impl Run {
    fn has_uaf(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::UseAfterRelease { .. }))
    }

    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_invalid_release(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::InvalidRelease { .. }))
    }

    fn has_unknown_alias(&self, variable: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::UnknownAlias { variable: v } if v == variable)
        })
    }

    fn discarded_derived_calls(&self, callee: &str) -> usize {
        self.cfg
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    &node.instruction,
                    LegacyInstruction::ContractCall {
                        function,
                        destination: None,
                        produced_sites,
                        ..
                    } if function == callee && produced_sites.is_empty()
                )
            })
            .count()
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("these fixtures project partially")
        }
    }
}

fn analyze(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let summary = summary_of(&outcome);
    let result = &summary.functions["w"];
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        cfg: result.cfg.clone(),
    }
}

// -- Positive cases: no phantom temporary, certifies Safe ---------------------

#[test]
fn discarded_derived_calls_in_if_while_for_certify_without_phantom_temporaries() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "if (d_chr(s, ':')) over caller string",
            "void w(const char *s) { if (d_chr(s, ':')) { return; } }",
        ),
        (
            "if (d_chr(live, ':') != 0) over live allocation",
            "void w(void) { char *live = d_alloc(8); if (d_chr(live, ':') != 0) { } d_free(live); }",
        ),
        (
            "compound if (flag && d_chr(live, ':') != 0) via condition desugaring",
            "void w(int flag) { char *live = d_alloc(8); if (flag && d_chr(live, ':') != 0) { } d_free(live); }",
        ),
        (
            "while (d_chr(s, ':')) over caller string",
            "void w(const char *s) { while (d_chr(s, ':')) { break; } }",
        ),
        (
            "compound while (flag && d_chr(live, ':') != 0) over live allocation",
            "void w(int flag) { char *live = d_alloc(8); while (flag && d_chr(live, ':') != 0) { break; } d_free(live); }",
        ),
        (
            "for (; d_chr(s, ':'); ) over caller string",
            "void w(const char *s) { for (; d_chr(s, ':'); ) { break; } }",
        ),
        (
            "compound for (; flag && d_chr(live, ':') != 0; ) over live allocation",
            "void w(int flag) { char *live = d_alloc(8); for (; flag && d_chr(live, ':') != 0; ) { break; } d_free(live); }",
        ),
    ] {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{label}: {run:?}");
        assert_eq!(
            run.discarded_derived_calls("d_chr"),
            1,
            "{label}: expected one discarded `d_chr` call with destination=None and no produced sites: {run:?}"
        );
    }
}

// -- Source-base liveness obligations preserved -------------------------------

#[test]
fn freed_derived_base_in_condition_accuses_use_after_release() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "if (d_chr(p, '.') != 0) after base freed",
            "void w(void) { char *b = d_alloc(8); char *p = d_chr(b, ':'); d_free(b); if (d_chr(p, '.') != 0) { } }",
        ),
        (
            "compound if (flag && d_chr(p, '.') != 0) after base freed",
            "void w(int flag) { char *b = d_alloc(8); char *p = d_chr(b, ':'); d_free(b); if (flag && d_chr(p, '.') != 0) { } }",
        ),
        (
            "compound while (flag && d_chr(p, '.') != 0) after base freed",
            "void w(int flag) { char *b = d_alloc(8); char *p = d_chr(b, ':'); d_free(b); while (flag && d_chr(p, '.') != 0) { break; } }",
        ),
        (
            "compound for (; flag && d_chr(p, '.') != 0; ) after base freed",
            "void w(int flag) { char *b = d_alloc(8); char *p = d_chr(b, ':'); d_free(b); for (; flag && d_chr(p, '.') != 0; ) { break; } }",
        ),
    ] {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{label}: {run:?}");
        assert!(run.has_uaf(), "{label}: expected UseAfterRelease: {run:?}");
    }
}

#[test]
fn freed_identity_base_in_condition_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "if (d_chr(b, ':') != 0) after d_free(b)",
            "void w(void) { char *b = d_alloc(8); d_free(b); if (d_chr(b, ':') != 0) { } }",
        ),
        (
            "compound if (flag && d_chr(b, ':') != 0) after d_free(b)",
            "void w(int flag) { char *b = d_alloc(8); d_free(b); if (flag && d_chr(b, ':') != 0) { } }",
        ),
        (
            "while (flag && d_chr(b, ':') != 0) after d_free(b)",
            "void w(int flag) { char *b = d_alloc(8); d_free(b); while (flag && d_chr(b, ':') != 0) { break; } }",
        ),
    ] {
        let run = analyze(body);
        assert_ne!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
        assert!(
            run.has_unknown_alias("b"),
            "{label}: expected borrowed-liveness UnknownAlias on `b`: {run:?}"
        );
    }
}

// -- Unchecked nullable base is not narrowed by discarded derived check -------

#[test]
fn unchecked_nullable_base_stays_non_safe_across_discarded_derived_condition() {
    if !clang_available() {
        return;
    }
    // Testing `d_chr(b, ':') != 0` does not narrow `b` to non-null, so a
    // non-null consumer (`d_consume(b)`) still rejects the nullable base.
    let consumed = analyze(
        "void w(void) { \
             char *b = q_maybe_alloc(); \
             if (d_chr(b, ':') != 0) { d_consume(b); } else { q_nullable_free(b); } \
         }",
    );
    assert_ne!(consumed.status, AnalysisStatus::Safe, "{consumed:?}");

    // Testing `!d_chr(b, ':')` does not narrow `b` to null, so returning
    // without releasing `b` still accuses a leak.
    let leaked = analyze(
        "void w(void) { \
             char *b = q_maybe_alloc(); \
             if (!d_chr(b, ':')) { return; } \
             q_nullable_free(b); \
         }",
    );
    assert_eq!(leaked.status, AnalysisStatus::Unsafe, "{leaked:?}");
    assert!(leaked.has_leak(), "{leaked:?}");
}

// -- Custody-use controls: refused or accused ---------------------------------

#[test]
fn custody_uses_in_conditions_are_refused_or_accused() {
    if !clang_available() {
        return;
    }
    // Passing a derived result directly to `d_free` inside a condition is
    // refused fail-closed (nested call at a custody formal).
    let free_nested = analyze(
        "void w(void) { \
             char *b = d_alloc(8); \
             if ((d_free(d_chr(b, ':')), 1)) { } \
             d_free(b); \
         }",
    );
    assert_ne!(free_nested.status, AnalysisStatus::Safe, "{free_nested:?}");

    // Assigning a derived result in a condition and freeing it accuses
    // `InvalidRelease`.
    let free_assigned = analyze(
        "void w(void) { \
             char *b = d_alloc(8); \
             char *p; \
             if ((p = d_chr(b, ':')) != 0) { d_free(p); } \
             d_free(b); \
         }",
    );
    assert_eq!(
        free_assigned.status,
        AnalysisStatus::Unsafe,
        "{free_assigned:?}"
    );
    assert!(free_assigned.has_invalid_release(), "{free_assigned:?}");

    // Owned-result call discarded in a condition (single or compound) is
    // refused fail-closed.
    for (label, body) in [
        (
            "if (d_alloc(8) != 0)",
            "void w(void) { if (d_alloc(8) != 0) { } }",
        ),
        (
            "if (flag && d_alloc(8) != 0)",
            "void w(int flag) { if (flag && d_alloc(8) != 0) { } }",
        ),
    ] {
        let owned_discarded = analyze(body);
        assert_eq!(
            owned_discarded.status,
            AnalysisStatus::Unknown,
            "{label}: {owned_discarded:?}"
        );
    }

    // Owned-result call assigned in a condition without release leaks.
    let owned_leaked = analyze("void w(void) { char *p; if ((p = d_alloc(8)) != 0) { } }");
    assert_eq!(
        owned_leaked.status,
        AnalysisStatus::Unsafe,
        "{owned_leaked:?}"
    );
    assert!(owned_leaked.has_leak(), "{owned_leaked:?}");
}

/// Every case above, replayed and pinned by
/// `locks/condition_discarded_derived_result.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_discarded_derived_result",
        "w",
        "condition_discarded_derived_result",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "derived_result_generic.qcore",
                include_str!("fixtures/contracts/derived_result_generic.qv"),
            ),
            (
                "q_nullable.qcore",
                include_str!("fixtures/contracts/q_nullable.qv"),
            ),
        ]),
        &[
            (
                "discarded_derived_calls_in_if_while_for_certify_without_phantom_temporaries",
                discarded_derived_calls_in_if_while_for_certify_without_phantom_temporaries
                    as fn(),
            ),
            (
                "freed_derived_base_in_condition_accuses_use_after_release",
                freed_derived_base_in_condition_accuses_use_after_release as fn(),
            ),
            (
                "freed_identity_base_in_condition_is_refused_fail_closed",
                freed_identity_base_in_condition_is_refused_fail_closed as fn(),
            ),
            (
                "unchecked_nullable_base_stays_non_safe_across_discarded_derived_condition",
                unchecked_nullable_base_stays_non_safe_across_discarded_derived_condition as fn(),
            ),
            (
                "custody_uses_in_conditions_are_refused_or_accused",
                custody_uses_in_conditions_are_refused_or_accused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_discarded_derived_result.verdicts.lock"
    ));
}
