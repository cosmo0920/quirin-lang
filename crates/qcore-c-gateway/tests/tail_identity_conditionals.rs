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

//! Card **CG26-TAIL-IDENTITY-CONDITIONALS** (gateway rule 12g): LLP64-safe
//! conformance suite for the soundness boundary of `?:` conditionals at
//! declared variadic tails:
//!
//! 1. **Negative fail-closed cases**: any variadic-tail conditional whose
//!    condition or arm may carry a tracked identity — `log_fmt("%s", p ? p : "")`
//!    (owned, freed, or address-taken `p`), `log_fmt("%s", c ? p : "fallback")`
//!    (owned `p` in arm), `log_fmt("%s", p ? "a" : "b")` (address-taken `p` in
//!    condition, plus rule 12g's direct `identity-operand` / `identity-arm`
//!    refusal in an unreadable function) -> never `Safe`.
//! 2. **Positive controls**: pure data conditionals (`log_fmt("%s", flag ? "yes" : "no")`,
//!    `log_fmt("%d", n > 0 ? n : 0)`) in both readable and unreadable functions
//!    -> `Safe` with certificate recheck.
//!
//! LLP64 hygiene: uses `__SIZE_TYPE__` (via `clang_gap::DECLARATIONS`), no
//! plain `long` / `unsigned long`, and no `typedef enum`. Every `source`
//! string defines exactly one function (`subject`).

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available};

const LOG_FMT_CONTRACT: &str = "\
module contract;

extern fn log_fmt(format: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(format);
    ensures normal resource_return_none();
    ensures normal resource_variadic_data_tail();
};

extern fn log_fmt_borrowed(format: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(format);
    ensures normal resource_return_none();
    ensures normal resource_variadic_borrowed_tail();
};
";

const PROTOTYPES: &str = "\
void log_fmt(const char *format, ...);
void log_fmt_borrowed(const char *format, ...);
";

fn contracts() -> ResourceContracts {
    let mut sources = clang_gap::contract_sources();
    sources.insert("log_fmt.qcore".to_owned(), LOG_FMT_CONTRACT.to_owned());
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    unsupported: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused(&self, description: &str) -> bool {
        self.unsupported.iter().any(|d| d == description)
    }
}

fn summary_of(result: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn run_subject(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{PROTOTYPES}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let Some(result) = summary_of(&outcome).and_then(|summary| summary.functions.get("subject"))
    else {
        return Run {
            status: AnalysisStatus::Unknown,
            unsupported: vec![],
        };
    };
    Run {
        status: result.status,
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

fn tail_refusal(callee: &str) -> String {
    format!(
        "arguments beyond the declared parameters of `{callee}` are outside the resource projection"
    )
}

// ---------------------------------------------------------------------------
// Negative fail-closed: identity-carrying condition or arm in variadic tail
// ---------------------------------------------------------------------------

#[test]
fn self_fallback_identity_conditional_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Tracked owned `p` in `log_fmt("%s", p ? p : "")`.
        "void subject(void) { char *p = q_alloc(); log_fmt(\"%s\", p ? p : \"\"); q_free(p); }",
        // Freed `p` in `log_fmt("%s", p ? p : "")`.
        "void subject(void) { char *p = q_alloc(); q_free(p); log_fmt(\"%s\", p ? p : \"\"); }",
        // Address-taken `p` in `log_fmt("%s", p ? p : "")`.
        "void subject(void) { char *p = q_alloc(); q_observe(&p); log_fmt(\"%s\", p ? p : \"\"); q_free(p); }",
        // Same under rule 12g directly (unreadable formal list, borrowed tail).
        "void subject(int (*cb[1])(int)) { char *p = q_alloc(); log_fmt_borrowed(\"%s\", p ? p : \"\"); q_free(p); }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "identity self-fallback conditional must refuse fail-closed: {source}: {run:?}"
        );
    }
}

#[test]
fn owned_arm_identity_conditional_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Owned `p` in then-arm under data tail.
        "void subject(int c) { char *p = q_alloc(); log_fmt(\"%s\", c ? p : \"fallback\"); q_free(p); }",
        // Owned `p` in else-arm under data tail.
        "void subject(int c) { char *p = q_alloc(); log_fmt(\"%s\", c ? \"fallback\" : p); q_free(p); }",
        // Two owned pointers in both arms.
        "void subject(int c) { char *a = q_alloc(); char *b = q_alloc(); log_fmt(\"%s\", c ? a : b); q_free(a); q_free(b); }",
        // Owned `p` in then-arm under rule 12g directly (unreadable formal list, borrowed tail).
        "void subject(int (*cb[1])(int), int c) { char *p = q_alloc(); log_fmt_borrowed(\"%s\", c ? p : \"fallback\"); q_free(p); }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "identity-arm conditional must refuse fail-closed: {source}: {run:?}"
        );
    }
}

#[test]
fn address_taken_or_tracked_condition_conditional_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Address-taken `p` in condition: `log_fmt("%s", p ? "a" : "b")`.
        "void subject(void) { char *p = q_alloc(); q_observe(&p); log_fmt(\"%s\", p ? \"a\" : \"b\"); q_free(p); }",
        // Address-taken `p` via local pointer-to-pointer in condition.
        "void subject(void) { char *p = q_alloc(); char **pp = &p; log_fmt(\"%s\", p ? \"a\" : \"b\"); q_free(p); }",
        // Tracked `p` in condition hitting rule 12g directly (unreadable formal list + sibling array `b`).
        "void subject(int (*cb[1])(int)) { char b[16]; char *p = q_alloc(); log_fmt(\"%s %s\", b, p ? \"a\" : \"b\"); q_free(p); }",
        // Tracked `p` in condition hitting rule 12g directly under borrowed tail.
        "void subject(int (*cb[1])(int)) { char b[16]; char *p = q_alloc(); log_fmt_borrowed(\"%s %s\", b, p ? \"a\" : \"b\"); q_free(p); }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "identity-condition conditional must refuse fail-closed: {source}: {run:?}"
        );
    }

    // Rule 12g keeps the exact tail refusal when an identity-carrying condition
    // or arm reaches the Clang tail reader directly.
    let direct_cond = run_subject(
        "void subject(int (*cb[1])(int)) { char b[16]; char *p = q_alloc(); log_fmt(\"%s %s\", b, p ? \"a\" : \"b\"); q_free(p); }",
    );
    assert!(
        direct_cond.refused(&tail_refusal("log_fmt")),
        "expected tail refusal for identity-operand condition: {direct_cond:?}"
    );
    let direct_arm = run_subject(
        "void subject(int (*cb[1])(int), int c) { char *p = q_alloc(); log_fmt_borrowed(\"%s\", c ? p : \"fallback\"); q_free(p); }",
    );
    assert!(
        direct_arm.refused(&tail_refusal("log_fmt_borrowed")),
        "expected tail refusal for identity-arm conditional: {direct_arm:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: pure data conditionals certify Safe
// ---------------------------------------------------------------------------

#[test]
fn pure_data_conditionals_certify_safe() {
    if !clang_available() {
        return;
    }
    // `run_subject` calls `check_legacy_safety_certificate` on every Safe result.
    for source in [
        // Pure data string-literal conditional (readable function).
        "void subject(int flag) { log_fmt(\"%s\", flag ? \"yes\" : \"no\"); }",
        // Pure data string-literal conditional (rule 12g directly via unreadable formal list).
        "void subject(int (*cb[1])(int), int flag) { char b[16]; log_fmt(\"%s %s\", b, flag ? \"yes\" : \"no\"); }",
        // Pure data scalar comparison conditional (readable function).
        "void subject(int n) { log_fmt(\"%d\", n > 0 ? n : 0); }",
        // Pure data scalar comparison conditional (rule 12g directly via unreadable formal list).
        "void subject(int (*cb[1])(int), int n) { log_fmt(\"%d\", n > 0 ? n : 0); }",
        // Pure data conditional under borrowed tail as well.
        "void subject(int (*cb[1])(int), int n) { log_fmt_borrowed(\"%d\", n > 0 ? n : 0); }",
    ] {
        let run = run_subject(source);
        assert!(
            run.safe(),
            "pure data conditional should certify Safe: {source}: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/tail_identity_conditionals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "tail_identity_conditionals",
        "subject",
        "tail_identity_conditionals",
        &verdict_lock::canonical_contracts_sha256(&[("log_fmt.qcore", LOG_FMT_CONTRACT)]),
        &[
            (
                "self_fallback_identity_conditional_refuses_fail_closed",
                self_fallback_identity_conditional_refuses_fail_closed as fn(),
            ),
            (
                "owned_arm_identity_conditional_refuses_fail_closed",
                owned_arm_identity_conditional_refuses_fail_closed as fn(),
            ),
            (
                "address_taken_or_tracked_condition_conditional_refuses_fail_closed",
                address_taken_or_tracked_condition_conditional_refuses_fail_closed as fn(),
            ),
            (
                "pure_data_conditionals_certify_safe",
                pure_data_conditionals_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/tail_identity_conditionals.verdicts.lock"
    ));
}
