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

//! Card **FQ-28** (`PASS-CORRELATED-LOOP-ALLOCATION`, gateway rule 11aa): a
//! re-acquisition that only a counted loop's first pass runs is named as an
//! uncorrelated re-acquisition instead of reported as a leak.
//!
//! `for (pass = 0; pass < 2; pass++) { … if (pass == 0) safe = alloc(); }`
//! (librdkafka `rd_kafka_sasl_safe_string`, `rdkafka_sasl_scram.c:214-249`)
//! allocates once in C, but the flow keeps the abstract second pass's
//! re-acquisition over a live `safe` and reported its earlier generation
//! leaking. Every case's verdict and complete diagnostic vector is pinned by
//! `locks/pass_correlated_loop.verdicts.lock`; the assertions below state
//! what each case shows. The rule only refuses: no case becomes `Safe`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeSet;

use clang_gap::*;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};

/// Rule 11aa's refusal (`pass_correlated_loop.rs`).
const PASS: &str = "loop re-acquisition: only the counted loop's first pass runs the \
                    acquisition, and the passes are not correlated";

/// The scram shape, as `chained_assignment.rs` pins it, with the unit's own
/// multi-declarator declaration (rule 74k reads it one per statement).
const SCRAM: &str = "char *subject(const char *str) {
    char *safe = 0, *d = 0;
    int pass;
    __SIZE_TYPE__ len = 0;
    for (pass = 0; pass < 2; pass++) {
        const char *s;
        for (s = str; *s; s++) {
            if (pass == 0) {
                len += 1;
                continue;
            }
            *(d++) = *s;
        }
        if (pass == 0)
            d = safe = q_maybe_alloc();
    }
    *d = 0;
    return safe;
}";

/// A body around one first-pass test, `TEST` and `ARM` substituted.
fn guarded(test: &str, arm: &str) -> String {
    format!(
        "void subject(void) {{ char *safe = 0; int pass; \
         for (pass = 0; pass < 2; pass++) {{ if ({test}) {arm} }} q_free(safe); }}"
    )
}

/// The cases the rule admits: each takes rule 11aa's refusal, reports no
/// leak and is `Unknown`.
fn admitted() -> Vec<(&'static str, String)> {
    vec![
        ("scram_shape", SCRAM.to_owned()),
        (
            "scram_shape_one_per_statement",
            SCRAM.replace("char *safe = 0, *d = 0;", "char *safe = 0; char *d = 0;"),
        ),
        (
            "pass_equals_zero",
            guarded("pass == 0", "safe = q_alloc();"),
        ),
        (
            "zero_equals_pass",
            guarded("0 == pass", "safe = q_alloc();"),
        ),
        ("not_pass", guarded("!pass", "safe = q_alloc();")),
        (
            "parenthesised_test",
            guarded("(pass == 0)", "safe = q_alloc();"),
        ),
        (
            "arm_block",
            guarded("pass == 0", "{ int k = 1; safe = q_alloc(); k++; }"),
        ),
        (
            "declared_index",
            "void subject(void) { char *safe = 0; \
             for (int pass = 0; pass < 2; ++pass) { if (pass == 0) safe = q_alloc(); } \
             q_free(safe); }"
                .to_owned(),
        ),
    ]
}

/// Controls: each premise withdrawn in turn keeps the base reading (no rule
/// 11aa refusal, no first-pass site), and so does every unguarded loop.
fn controls() -> Vec<(&'static str, String)> {
    let body = |header: &str, inner: &str| {
        format!(
            "void subject(int n) {{ char *safe = 0; int pass; int k; \
             for ({header}) {{ {inner} }} q_free(safe); }}"
        )
    };
    vec![
        // A real leak: every pass allocates.
        (
            "unguarded_allocation",
            body("pass = 0; pass < 2; pass++", "safe = q_alloc();"),
        ),
        // A loop-invariant guard runs on every pass when it holds.
        (
            "invariant_guard",
            body(
                "pass = 0; pass < 2; pass++",
                "if (n == 0) safe = q_alloc();",
            ),
        ),
        // A test of another pass is not the first-pass test.
        (
            "second_pass_test",
            body(
                "pass = 0; pass < 2; pass++",
                "if (pass == 1) safe = q_alloc();",
            ),
        ),
        // The body writes the index.
        (
            "index_written",
            body(
                "pass = 0; pass < 2; pass++",
                "if (pass == 0) safe = q_alloc(); if (n) pass = 0;",
            ),
        ),
        // A bound past 127, and a bound that is a name.
        (
            "bound_past_127",
            body(
                "pass = 0; pass < 200; pass++",
                "if (pass == 0) safe = q_alloc();",
            ),
        ),
        (
            "name_bound",
            body(
                "pass = 0; pass < n; pass++",
                "if (pass == 0) safe = q_alloc();",
            ),
        ),
        // Another start and another step.
        (
            "start_one",
            body(
                "pass = 1; pass < 2; pass++",
                "if (pass == 0) safe = q_alloc();",
            ),
        ),
        // A loop around the counted loop runs its first pass again.
        (
            "outer_loop",
            "void subject(int n) { char *safe = 0; int pass; while (n--) { \
             for (pass = 0; pass < 2; pass++) { if (pass == 0) safe = q_alloc(); } } \
             q_free(safe); }"
                .to_owned(),
        ),
        // A loop between the counted loop and the test.
        (
            "loop_between_loop_and_test",
            body(
                "pass = 0; pass < 2; pass++",
                "for (k = 0; k < 2; k++) { if (pass == 0) safe = q_alloc(); }",
            ),
        ),
        // A loop inside the first-pass arm re-acquires within one pass.
        (
            "loop_inside_the_arm",
            body(
                "pass = 0; pass < 2; pass++",
                "if (pass == 0) { for (k = 0; k < 2; k++) safe = q_alloc(); }",
            ),
        ),
        // A jump could re-enter the loop.
        (
            "goto_in_body",
            "void subject(int n) { char *safe = 0; int pass; again: \
             for (pass = 0; pass < 2; pass++) { if (pass == 0) safe = q_alloc(); } \
             if (n--) goto again; q_free(safe); }"
                .to_owned(),
        ),
        // An index whose address is taken is not frame-protected.
        (
            "address_taken_index",
            "void q_touch(int *p); void subject(void) { char *safe = 0; int pass; \
             q_touch(&pass); for (pass = 0; pass < 2; pass++) { if (pass == 0) safe = q_alloc(); } \
             q_free(safe); }"
                .to_owned(),
        ),
        // A volatile index.
        (
            "volatile_index",
            "void subject(void) { char *safe = 0; volatile int pass; \
             for (pass = 0; pass < 2; pass++) { if (pass == 0) safe = q_alloc(); } \
             q_free(safe); }"
                .to_owned(),
        ),
        // Released on the first pass: no live earlier generation, so no
        // refusal even though the site is a first-pass site.
        (
            "released_on_the_first_pass",
            "void subject(void) { int pass; for (pass = 0; pass < 2; pass++) { \
             if (pass == 0) { char *p = q_alloc(); q_free(p); } } }"
                .to_owned(),
        ),
    ]
}

/// The first-pass sites the parser admitted for `subject`.
fn first_pass_sites(source: &str) -> BTreeSet<usize> {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .expect("the fixture is accepted by Clang");
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    summary
        .and_then(|summary| summary.functions.get("subject"))
        .map(|function| function.cfg.pass_guarded_sites.clone())
        .unwrap_or_default()
}

fn leaks(run: &G) -> bool {
    run.diagnostics.iter().any(|d| d.starts_with("Leak"))
}

#[test]
fn a_first_pass_acquisition_is_refused_not_accused() {
    if !clang_available() {
        return;
    }
    for (id, source) in admitted() {
        let run = g(&source);
        assert!(!first_pass_sites(&source).is_empty(), "{id}");
        assert!(run.refused(PASS), "{id}: {run:?}");
        assert!(!leaks(&run), "{id}: {run:?}");
        assert!(run.unknown(), "{id}: {run:?}");
    }
    // The two spellings of the scram declaration read alike.
    assert_eq!(
        format!("{:?}", g(&admitted()[0].1)),
        format!("{:?}", g(&admitted()[1].1))
    );
}

#[test]
fn a_control_keeps_the_base_reading() {
    if !clang_available() {
        return;
    }
    for (id, source) in controls() {
        let run = g(&source);
        assert!(!run.refused(PASS), "{id}: {run:?}");
        if id == "released_on_the_first_pass" {
            assert!(!first_pass_sites(&source).is_empty(), "{id}");
            assert!(run.safe(), "{id}: {run:?}");
        } else {
            assert!(first_pass_sites(&source).is_empty(), "{id}");
            assert!(!run.safe(), "{id}: {run:?}");
        }
    }
    // The unguarded loop's leak is real and stays.
    let real = g(&controls()[0].1);
    assert!(real.unsafe_() && leaks(&real), "{real:?}");
}

/// Every case's verdict, complete diagnostic vector, source digest and
/// contract digest, pinned by `locks/pass_correlated_loop.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources = contract_sources();
    let pairs = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&pairs);
    let mut session = verdict_lock::VerdictLockSession::new("pass_correlated_loop");
    let cases = admitted()
        .into_iter()
        .map(|(id, source)| (format!("admitted_{id}"), source))
        .chain(
            controls()
                .into_iter()
                .map(|(id, source)| (format!("control_{id}"), source)),
        )
        .collect::<Vec<_>>();
    for (id, source) in &cases {
        let run = g(source);
        let verdict = match run.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id,
            "subject",
            "clang_gap",
            &contracts_sha,
            &format!("{DECLARATIONS}\n{source}\n"),
            verdict,
            run.diagnostics,
        );
    }
    assert_eq!(session.len(), 22);
    session.verify_or_emit(include_str!("locks/pass_correlated_loop.verdicts.lock"));
}
