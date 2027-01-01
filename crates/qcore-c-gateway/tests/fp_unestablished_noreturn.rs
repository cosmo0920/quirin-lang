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

//! Card **FP-PLUG-UNESTABLISHED-NORETURN-DOWNGRADE** (C-19):
//! verifies that `DoubleRelease`, `UseAfterRelease`, and `ReleaseAfterEscape`
//! diagnostics occurring strictly after an unestablished `no-return` call
//! (`no-return contract of \`...\` not established at this call`) downgrade
//! `Unsafe -> Unknown` (`fp-downgrade(unestablished-noreturn): ...`), while
//! `Leak`, preceding/same-line violations, and functions without an
//! unestablished `no-return` call remain `Unsafe`, and no row is ever promoted
//! to `Safe`.
//!
//! All synthetic C fixtures here avoid `long`/`unsigned long` and hosted
//! headers so they read identically under LP64 (Linux) and LLP64 (Windows).

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::custody_fp_classifier::{
    CustodyFpMechanism, ZeroLine, downgrade_unestablished_noreturn, downgrade_unvalidated_unsafe,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, verdict,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available};

const CG21_FIXTURE: &str = include_str!("fixtures/contracts/cg21_call_exits.qv");

// `cg_die_plain` is declared `resource_no_return()` in `cg21_call_exits.qv`,
// but its C declaration here omits `__attribute__((noreturn))`, so Clang
// refuses it as an unestablished no-return call.
const PRELUDE: &str = "\
void cg_die_plain(void);
";

const CONTRACT_FILES: [(&str, &str); 5] = [
    ("cg21_call_exits.qcore", CG21_FIXTURE),
    (
        "clang_gap.qcore",
        include_str!("fixtures/contracts/clang_gap.qv"),
    ),
    ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
    (
        "q_nullable.qcore",
        include_str!("fixtures/contracts/q_nullable.qv"),
    ),
    (
        "q_rich_modes.qcore",
        include_str!("fixtures/contracts/q_rich_modes.qv"),
    ),
];

fn contracts() -> ResourceContracts {
    let sources = CONTRACT_FILES
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect::<BTreeMap<_, _>>();
    load_resource_contract_sources(&sources).expect("contracts load")
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    unsupported: Vec<String>,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run_c11(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|s| s.functions.get("subject"))
        .unwrap_or_else(|| panic!("no summary for `subject`: {outcome:?}"));
    verdict_lock::record_running_case(
        &text,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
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
        diagnostics: result.diagnostics.iter().map(|d| d.kind.clone()).collect(),
    }
}

fn unestablished_noreturn_diag(function: &str, line: usize, callee: &str) -> LegacyDiagnostic {
    LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!(
                "no-return contract of `{callee}` not established at this call: its declaration here is not `noreturn`"
            ),
        },
    }
}

#[test]
fn unit_downgrades_double_release_uaf_and_rae_after_unestablished_noreturn() {
    for (name, kind) in [
        (
            "double_release",
            LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 10,
            },
        ),
        (
            "use_after_release",
            LegacyDiagnosticKind::UseAfterRelease {
                acquisition_line: 10,
            },
        ),
        (
            "release_after_escape",
            LegacyDiagnosticKind::ReleaseAfterEscape {
                acquisition_line: 10,
            },
        ),
    ] {
        let mut diags = BTreeSet::from([
            unestablished_noreturn_diag(name, 20, "exit"),
            LegacyDiagnostic {
                function: name.to_owned(),
                line: 35,
                kind,
            },
        ]);
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        let report = downgrade_unestablished_noreturn(&mut diags);
        assert_eq!(report.downgraded.len(), 1, "{name}: expected 1 downgrade");
        assert_eq!(
            report.downgraded[0].mechanism,
            CustodyFpMechanism::UnestablishedNoreturn
        );
        let post = verdict::classify(&diags.iter().cloned().collect::<Vec<_>>());
        assert_eq!(post, AnalysisStatus::Unknown, "{name}: must be Unknown");
        assert_ne!(
            post,
            AnalysisStatus::Safe,
            "{name}: must never promote to Safe"
        );
        assert!(
            diags.iter().any(|d| matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.starts_with("no-return contract of `exit` not established at this call")
            )),
            "{name}: must preserve the unestablished no-return Unsupported leaf"
        );
        assert!(
            diags.iter().any(|d| matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.starts_with("fp-downgrade(unestablished-noreturn): ")
            )),
            "{name}: must emit fp-downgrade(unestablished-noreturn) leaf"
        );
    }
}

#[test]
fn unit_double_release_before_same_line_or_without_noreturn_stays_unsafe() {
    // Before unestablished no-return (`diag.line < noreturn_line`).
    let mut before = BTreeSet::from([
        LegacyDiagnostic {
            function: "before".to_owned(),
            line: 15,
            kind: LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 5,
            },
        },
        unestablished_noreturn_diag("before", 20, "exit"),
    ]);
    assert!(downgrade_unestablished_noreturn(&mut before).is_empty());
    assert_eq!(
        verdict::classify(&before.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );

    // Same line (`diag.line == noreturn_line`).
    let mut same_line = BTreeSet::from([
        LegacyDiagnostic {
            function: "same_line".to_owned(),
            line: 20,
            kind: LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 5,
            },
        },
        unestablished_noreturn_diag("same_line", 20, "exit"),
    ]);
    assert!(downgrade_unestablished_noreturn(&mut same_line).is_empty());
    assert_eq!(
        verdict::classify(&same_line.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );

    // Unmapped no-return line (`noreturn_line == 0`).
    let mut zero_nr = BTreeSet::from([
        unestablished_noreturn_diag("zero_nr", 0, "exit"),
        LegacyDiagnostic {
            function: "zero_nr".to_owned(),
            line: 25,
            kind: LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 5,
            },
        },
    ]);
    assert!(downgrade_unestablished_noreturn(&mut zero_nr).is_empty());
    assert_eq!(
        verdict::classify(&zero_nr.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );

    // Without any unestablished no-return call.
    let mut absent = BTreeSet::from([LegacyDiagnostic {
        function: "absent".to_owned(),
        line: 25,
        kind: LegacyDiagnosticKind::DoubleRelease {
            acquisition_line: 5,
        },
    }]);
    assert!(downgrade_unestablished_noreturn(&mut absent).is_empty());
    assert_eq!(
        verdict::classify(&absent.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );
}

#[test]
fn unit_leak_after_unestablished_noreturn_stays_unsafe_and_unknown_never_promotes_to_safe() {
    let mut leak = BTreeSet::from([
        unestablished_noreturn_diag("leak_fn", 20, "exit"),
        LegacyDiagnostic {
            function: "leak_fn".to_owned(),
            line: 40,
            kind: LegacyDiagnosticKind::Leak {
                acquisition_line: 10,
            },
        },
    ]);
    let report = downgrade_unvalidated_unsafe(&mut leak, ZeroLine::Unmapped, &BTreeSet::new());
    assert!(report.is_empty());
    assert_eq!(
        verdict::classify(&leak.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );

    // Pure Unknown row stays Unknown and is never promoted to Safe.
    let mut unknown_only = BTreeSet::from([unestablished_noreturn_diag("u_fn", 20, "exit")]);
    let report_u =
        downgrade_unvalidated_unsafe(&mut unknown_only, ZeroLine::Unmapped, &BTreeSet::new());
    assert!(report_u.is_empty());
    let status = verdict::classify(&unknown_only.iter().cloned().collect::<Vec<_>>());
    assert_eq!(status, AnalysisStatus::Unknown);
    assert_ne!(status, AnalysisStatus::Safe);
}

#[test]
fn c11_double_release_after_unestablished_noreturn_downgrades_to_unknown() {
    if !clang_available() {
        return;
    }
    // C-19 (`mk_vhost_read`) shape: frees on error path, calls an unestablished
    // no-return function (`cg_die_plain`), and later frees on the normal path.
    let run = run_c11(
        "void subject(int bad) {\n\
           void *p = q_alloc();\n\
           if (bad) {\n\
             q_free(p);\n\
             cg_die_plain();\n\
           }\n\
           q_free(p);\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert!(
        run.unsupported
            .iter()
            .any(|d| d
                .starts_with("no-return contract of `cg_die_plain` not established at this call")),
        "unestablished no-return leaf must be preserved: {run:?}"
    );
    assert!(
        run.unsupported
            .iter()
            .any(|d| d.starts_with("fp-downgrade(unestablished-noreturn): double-release")),
        "expected fp-downgrade(unestablished-noreturn) for double-release: {run:?}"
    );
}

#[test]
fn c11_use_after_release_after_unestablished_noreturn_downgrades_to_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_c11(
        "void subject(int bad) {\n\
           void *p = q_alloc();\n\
           if (bad) {\n\
             q_free(p);\n\
             cg_die_plain();\n\
           }\n\
           q_observe(p);\n\
           q_free(p);\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert!(
        run.unsupported
            .iter()
            .any(|d| d.starts_with("fp-downgrade(unestablished-noreturn): ")),
        "expected fp-downgrade(unestablished-noreturn): {run:?}"
    );
}

#[test]
fn c11_double_release_before_or_without_unestablished_noreturn_stays_unsafe() {
    if !clang_available() {
        return;
    }
    // DoubleRelease BEFORE unestablished no-return stays Unsafe.
    let before = run_c11(
        "void subject(int bad) {\n\
           void *p = q_alloc();\n\
           q_free(p);\n\
           q_free(p);\n\
           if (bad) {\n\
             cg_die_plain();\n\
           }\n\
         }",
    );
    assert_eq!(before.status, AnalysisStatus::Unsafe, "{before:?}");
    assert!(
        before
            .diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::DoubleRelease { .. })),
        "DoubleRelease before unestablished no-return must remain: {before:?}"
    );

    // DoubleRelease WITHOUT unestablished no-return stays Unsafe.
    let without = run_c11(
        "void subject(void) {\n\
           void *p = q_alloc();\n\
           q_free(p);\n\
           q_free(p);\n\
         }",
    );
    assert_eq!(without.status, AnalysisStatus::Unsafe, "{without:?}");
    assert!(
        without
            .diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::DoubleRelease { .. })),
        "DoubleRelease without unestablished no-return must remain: {without:?}"
    );
}

#[test]
fn c11_leak_after_unestablished_noreturn_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let run = run_c11(
        "void subject(int bad) {\n\
           if (bad) {\n\
             cg_die_plain();\n\
           }\n\
           void *p = q_alloc();\n\
           (void)p;\n\
           return;\n\
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(
        run.diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "Leak after unestablished no-return must stay Unsafe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/fp_unestablished_noreturn.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("fp_unestablished_noreturn","subject","fp_unestablished_noreturn",&verdict_lock::canonical_contracts_sha256(&CONTRACT_FILES),&[("unit_downgrades_double_release_uaf_and_rae_after_unestablished_noreturn", unit_downgrades_double_release_uaf_and_rae_after_unestablished_noreturn as fn()),("unit_double_release_before_same_line_or_without_noreturn_stays_unsafe", unit_double_release_before_same_line_or_without_noreturn_stays_unsafe as fn()),("unit_leak_after_unestablished_noreturn_stays_unsafe_and_unknown_never_promotes_to_safe", unit_leak_after_unestablished_noreturn_stays_unsafe_and_unknown_never_promotes_to_safe as fn()),("c11_double_release_after_unestablished_noreturn_downgrades_to_unknown", c11_double_release_after_unestablished_noreturn_downgrades_to_unknown as fn()),("c11_use_after_release_after_unestablished_noreturn_downgrades_to_unknown", c11_use_after_release_after_unestablished_noreturn_downgrades_to_unknown as fn()),("c11_double_release_before_or_without_unestablished_noreturn_stays_unsafe", c11_double_release_before_or_without_unestablished_noreturn_stays_unsafe as fn()),("c11_leak_after_unestablished_noreturn_stays_unsafe", c11_leak_after_unestablished_noreturn_stays_unsafe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fp_unestablished_noreturn.verdicts.lock"
    ));
}
