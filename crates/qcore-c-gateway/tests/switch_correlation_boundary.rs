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

//! Card **CG20-SWITCH-AND-CORRELATION-PRECISION** (C04/C05 & gateway rule 11qc):
//! conformance suite for the fail-closed boundary on switch-value case pruning
//! and multi-branch arithmetic/flag correlation (`legacy_cfg_builder.rs`,
//! `correlated_guard.rs`, `legacy_correlated_guard.rs`):
//!
//! Negative fail-closed controls (`!safe()`):
//! - two separate `switch (tag)` statements where `case 1` acquires and `case 1`
//!   releases (both with strict `q_free` and nullable `q_nullable_free`): without
//!   switch-value correlation, cross-case paths expose leak / null-release and
//!   must stay non-`Safe`;
//! - constant-value `switch (k)` (C04): every case edge stays reachable, so a
//!   non-matching arm that does not release keeps the leak non-`Safe`;
//! - arithmetic-flag correlation (`int k = 0; void *p = 0; if (c) { p = q_alloc();
//!   k = 2; } if (k == 2) { q_free(p); }` and boolean-flag `flag = 1` variants,
//!   both strict and nullable): rule 11qc declines (no entailment, operand
//!   written in the first arm), so it must stay non-`Safe`;
//! - complementary-flag release (`if (flag) q_free(p); if (!flag) q_free(p);`,
//!   C05) and disjunction (`if (flag == 1 || n > 0) ... if (flag == 1) ...`):
//!   rule 11qc declines and must stay non-`Safe`.
//!
//! Positive controls (`safe()` + certificate recheck):
//! - single `switch (tag)` where every case balances its own acquire/release
//!   (with and without `default`) certifies `Safe`;
//! - proved rule 11qc correlated guard (`if (flag == 1 && n > 0) { ... }
//!   if (flag == 1) { q_nullable_free(p); }`) certifies `Safe`.
//!
//! Every fixture is LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
void *q_maybe_alloc(void);
void q_nullable_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_maybe_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_nullable_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "switch_correlation_boundary.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("CG20 switch-correlation-boundary contracts load")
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
                "skipping Clang-dependent CG20-SWITCH-AND-CORRELATION-PRECISION test: {reason}"
            );
            false
        }
    }
}

#[allow(dead_code)]
#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run_subject(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let Some(result) = summary.and_then(|s| s.functions.get("subject")) else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("unexpected outcome without `subject`: {other:?}"),
        };
        return Run {
            status: AnalysisStatus::Unknown,
            diagnostics: vec![reason],
        };
    };
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

/// Two separate `switch (tag)` statements where `case 1` acquires and `case 1`
/// releases must stay non-`Safe`: without switch-value correlation, cross-case
/// paths expose leak and (for strict release) null-release.
#[test]
fn two_separate_switches_correlated_by_tag_stay_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int tag) { \
             void *p = 0; \
             switch (tag) { case 1: p = q_alloc(); break; case 2: break; } \
             switch (tag) { case 1: q_free(p); break; case 2: break; } \
         }",
        "void subject(int tag) { \
             void *p = 0; \
             switch (tag) { case 1: p = q_alloc(); break; default: break; } \
             switch (tag) { case 1: q_nullable_free(p); break; default: break; } \
         }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "two separate switches correlated only by tag must stay non-Safe: {source}\n{res:?}"
        );
    }
}

/// C04 negative control: a constant switch value (`int k = 1; switch (k)`) does
/// not prune non-matching cases, so a non-releasing case arm stays non-`Safe`.
#[test]
fn constant_switch_value_does_not_prune_cases() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { \
                      void *p = q_alloc(); \
                      int k = 1; \
                      switch (k) { case 1: q_free(p); break; case 2: break; } \
                  }";
    let res = run_subject(source);
    assert!(
        !res.safe(),
        "constant switch value must not prune non-matching cases: {source}\n{res:?}"
    );
}

/// C05 negative control: arithmetic-flag and boolean-flag correlation across
/// separate branches (`k = 2` / `flag = 1` set inside the first `if`, tested in
/// the second `if`) fails rule 11qc's entailment and unchanged-operand premises
/// and must stay non-`Safe`.
#[test]
fn arithmetic_and_flag_correlation_across_branches_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int c) { \
             int k = 0; void *p = 0; \
             if (c) { p = q_alloc(); k = 2; } \
             if (k == 2) { q_free(p); } \
         }",
        "void subject(int c) { \
             int k = 0; void *p = 0; \
             if (c) { p = q_alloc(); k = 2; } \
             if (k == 2) { q_nullable_free(p); } \
         }",
        "void subject(int c) { \
             int flag = 0; void *p = 0; \
             if (c) { p = q_alloc(); flag = 1; } \
             if (flag == 1) { q_free(p); } \
         }",
        "void subject(int c) { \
             int flag = 0; void *p = 0; \
             if (c) { p = q_alloc(); flag = 1; } \
             if (flag == 1) { q_nullable_free(p); } \
         }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "uncorrelated arithmetic/flag guard must stay non-Safe: {source}\n{res:?}"
        );
    }
}

/// C05 complementary-flag release and declined rule 11qc disjunction must stay
/// non-`Safe`.
#[test]
fn complementary_flag_release_and_disjunction_stay_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int flag) { \
             void *p = q_alloc(); \
             if (flag) { q_free(p); } \
             if (!flag) { q_free(p); } \
         }",
        "int subject(int flag, unsigned n) { \
             void *p = 0; \
             if (flag == 1 || n > 0) { p = q_maybe_alloc(); if (p == 0) return -1; } \
             if (flag == 1) { q_nullable_free(p); } \
             return 0; \
         }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "complementary flag release or unentailed disjunction must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

/// A single `switch (tag)` where every case balances its own acquisition and
/// release certifies `Safe` with certificate recheck.
#[test]
fn single_switch_with_balanced_cases_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int tag) { \
             void *p; \
             switch (tag) { \
                 case 1: p = q_alloc(); q_free(p); break; \
                 case 2: p = q_alloc(); q_free(p); break; \
                 default: break; \
             } \
         }",
        "void subject(int tag) { \
             void *p; \
             switch (tag) { \
                 case 1: p = q_alloc(); q_free(p); break; \
                 case 2: break; \
             } \
         }",
    ] {
        let res = run_subject(source);
        assert!(
            res.safe(),
            "single switch with balanced cases must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Proved rule 11qc correlated guard (pure conjunction entailing the later
/// test, unchanged operand, acquisition solely under the first test's true
/// edge) certifies `Safe` with certificate recheck.
#[test]
fn proved_rule_11qc_correlated_guard_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(int flag, unsigned n) { \
                      void *p = 0; \
                      if (flag == 1 && n > 0) { \
                          p = q_maybe_alloc(); \
                          if (p == 0) return -1; \
                      } \
                      if (flag == 1) { q_nullable_free(p); } \
                      return 0; \
                  }";
    let res = run_subject(source);
    assert!(
        res.safe(),
        "proved rule 11qc correlated guard must certify Safe: {source}\n{res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/switch_correlation_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "switch_correlation_boundary",
        "subject",
        "switch_correlation_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "switch_correlation_boundary.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "two_separate_switches_correlated_by_tag_stay_non_safe",
                two_separate_switches_correlated_by_tag_stay_non_safe as fn(),
            ),
            (
                "constant_switch_value_does_not_prune_cases",
                constant_switch_value_does_not_prune_cases as fn(),
            ),
            (
                "arithmetic_and_flag_correlation_across_branches_stays_non_safe",
                arithmetic_and_flag_correlation_across_branches_stays_non_safe as fn(),
            ),
            (
                "complementary_flag_release_and_disjunction_stay_non_safe",
                complementary_flag_release_and_disjunction_stay_non_safe as fn(),
            ),
            (
                "single_switch_with_balanced_cases_certifies_safe",
                single_switch_with_balanced_cases_certifies_safe as fn(),
            ),
            (
                "proved_rule_11qc_correlated_guard_certifies_safe",
                proved_rule_11qc_correlated_guard_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/switch_correlation_boundary.verdicts.lock"
    ));
}
