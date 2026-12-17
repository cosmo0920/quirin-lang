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

//! Card FIX-SCALAR-FLAG-LOOP-REPLAY — rule 84's leak-witness replay mirrors
//! the work list's scalar-flag correlation (`update_nonzero_scalar_flags`,
//! `refine_nonzero_flag_edge`, added by `fa88eb594`) and the interior hand-on
//! (`refused_operands::apply_interior`, added by `bf3bc6e91`).
//!
//! Before the card the replay's uncut fixed point differed from the settled
//! states wherever a loop carried a non-zero scalar write beside a rule 84
//! candidate: the `debug_assertions` check in
//! `legacy_joined_leak_witness::settle` panicked, and a release build
//! settled leaks from states the work list never reached. These rows are
//! that shape (an acquired `h` stored into a member in a `for` header beside
//! a flag set non-zero and broken out on) and controls.
//!
//! Every fixture runs the real Clang-backed gateway over the synthetic `k_*`
//! surface (`fixtures/contracts/resource_kinds_generic.qv`). `size_t` is
//! spelled `__SIZE_TYPE__` so the text reads the same under LLP64. `Safe`
//! here is `Safe` over synthetic trusted test assumptions and promotes
//! nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = include_str!("fixtures/contracts/resource_kinds_generic.qv");

// `size_t` through `__SIZE_TYPE__`: the same text under LP64 and LLP64.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *k_alloc(size_t size); void k_free(void *p); \
struct loc { void *slot; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_kinds_generic.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .unwrap()
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent scalar-flag replay test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    lines: Vec<(usize, LegacyDiagnosticKind)>,
}

impl Run {
    /// `<kind>@<line>`, the row's diagnostics in a stable spelling.
    fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .lines
            .iter()
            .map(|(line, kind)| format!("{kind:?}@{line}"))
            .collect();
        keys.sort();
        keys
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

fn source_of(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn analyze(body: &str) -> Run {
    let source = source_of(body);
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = &summary_of(&outcome).functions["subject"];
    Run {
        status: result.status,
        lines: result
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.line, diagnostic.kind.clone()))
            .collect(),
    }
}

/// `(name, body)`: every fixture of the suite.
const CASES: [(&str, &str); 6] = [
    // The reproducers: `h` stored into a member in the `for` header, a flag
    // set non-zero and broken out on. Both panicked in the replay check
    // before the card; both are `Unknown` (the member store is refused).
    (
        "for_member_store_flag_break",
        "void subject(unsigned int n) { struct loc loc; int found = 0; void *h = k_alloc(8); for (loc.slot = h; n > 0; n--) { if (n == 2) { found = 1; break; } } if (!found) return; }",
    ),
    (
        "for_member_store_flag_break_release",
        "void subject(unsigned int n) { struct loc loc; int found = 0; void *h = k_alloc(8); for (loc.slot = h; n > 0; n--) { if (n == 2) { found = 1; break; } } if (!found) return; k_free(h); }",
    ),
    // The reported minimal form, local and through a pointer: no flag, no
    // panic before or after the card, `Unknown`.
    (
        "for_member_store",
        "void subject(unsigned int n) { struct loc loc; void *h = k_alloc(8); for (loc.slot = h; n > 0; n--) { } }",
    ),
    (
        "for_pointer_member_store",
        "void subject(struct loc *loc, unsigned int n) { void *h = k_alloc(8); for (loc->slot = h; n > 0; n--) { } }",
    ),
    // Controls without the member store: the flag-and-break leak is still
    // accused (`h` is never released), and a released counted loop is `Safe`.
    (
        "flag_break_leak",
        "void subject(unsigned int n) { int found = 0; void *h = k_alloc(8); for (; n > 0; n--) { if (n == 2) { found = 1; break; } } if (!found) return; }",
    ),
    (
        "nonzero_counter_release",
        "void subject(unsigned int n) { void *h = k_alloc(8); n = 3; for (; n > 0; n--) { } k_free(h); }",
    ),
];

fn rows() -> BTreeMap<&'static str, Run> {
    CASES
        .iter()
        .map(|(name, body)| (*name, analyze(body)))
        .collect()
}

fn status_name(status: AnalysisStatus) -> &'static str {
    match status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    }
}

/// Every row analyses (the replay reproduces the work list, so the
/// `debug_assertions` check in `settle` holds). The member-store rows stay
/// `Unknown`; the leak control stays accused; the release control is `Safe`.
#[test]
fn the_replay_reproduces_the_work_list_on_scalar_flag_loops() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "for_member_store_flag_break",
        "for_member_store_flag_break_release",
        "for_member_store",
        "for_pointer_member_store",
    ] {
        let run = &rows[name];
        assert_eq!(run.status, AnalysisStatus::Unknown, "{name}: {run:?}");
    }
    let run = &rows["flag_break_leak"];
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(
        run.lines
            .iter()
            .all(|(_, kind)| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "{run:?}"
    );
    let run = &rows["nonzero_counter_release"];
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(run.lines.is_empty(), "{run:?}");
}

/// The fixture rows' verdicts, pinned by
/// `locks/scalar_flag_loop_replay.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("resource_kinds_generic.qcore", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("scalar_flag_loop_replay");
    let rows = rows();
    for (name, body) in CASES {
        let run = &rows[name];
        session.record(
            name,
            "subject",
            "resource_kinds_generic",
            &contracts_sha,
            &source_of(body),
            status_name(run.status),
            run.keys(),
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/scalar_flag_loop_replay.verdicts.lock"));
}
