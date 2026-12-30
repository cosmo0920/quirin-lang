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

//! Card TA-1: shared adversarial "must-never-be-Safe" corpus (plan direction B).
//!
//! Runs every C11/C99 case in `tests/fixtures/adversarial_never_safe.json`
//! through the default gateway pipeline (`analyze_unrestricted_c11`), plus
//! unit-level boundary probes in `tests/support/rule_entry_points.rs` and
//! synthetic mutation self-checks proving the harness fails closed.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/rule_entry_points.rs"]
mod rule_entry_points;

use std::collections::BTreeSet;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use serde::Deserialize;

use clang_gap::{DECLARATIONS, clang_available, contract_sources};
use rule_entry_points::{run_unit_boundary_probes, verify_registry_alignment};

const CORPUS_JSON: &str = include_str!("fixtures/adversarial_never_safe.json");
const SAFE_PINS_JSON: &str = include_str!("fixtures/safe_by_design_pins.json");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SafePinCatalog {
    schema_version: u32,
    #[allow(dead_code)]
    description: String,
    pins: Vec<SafePinCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SafePinCase {
    id: String,
    rule_refs: Vec<String>,
    #[allow(dead_code)]
    origin: String,
    contracts: String,
    entry: String,
    c_source: String,
    #[allow(dead_code)]
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdversarialCorpus {
    schema_version: u32,
    #[allow(dead_code)]
    description: String,
    cases: Vec<AdversarialCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdversarialCase {
    id: String,
    rule_refs: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pending_rule_refs: Vec<String>,
    #[allow(dead_code)]
    origin: String,
    contracts: String,
    entry: String,
    c_source: String,
    allowed_verdicts: Vec<String>,
    #[allow(dead_code)]
    reason: String,
    #[serde(default = "default_status")]
    status: String,
    #[serde(default)]
    diagnosis: Option<String>,
}

fn default_status() -> String {
    "enforced".to_owned()
}

fn load_corpus() -> AdversarialCorpus {
    let corpus: AdversarialCorpus =
        serde_json::from_str(CORPUS_JSON).expect("adversarial_never_safe.json parses");
    assert_eq!(corpus.schema_version, 1, "unsupported corpus schema");
    assert!(
        corpus.cases.len() >= 20,
        "adversarial corpus must hold at least 20 cases, found {}",
        corpus.cases.len()
    );
    let mut seen_ids = BTreeSet::new();
    for case in &corpus.cases {
        assert!(
            seen_ids.insert(case.id.clone()),
            "duplicate adversarial case id `{}`",
            case.id
        );
        validate_case_metadata(case)
            .unwrap_or_else(|err| panic!("invalid metadata for case `{}`: {err}", case.id));
    }
    corpus
}

fn validate_case_metadata(case: &AdversarialCase) -> Result<(), String> {
    if case.rule_refs.is_empty() {
        return Err("rule_refs must be non-empty".to_owned());
    }
    if case.allowed_verdicts.is_empty() {
        return Err("allowed_verdicts must be non-empty".to_owned());
    }
    for verdict in &case.allowed_verdicts {
        if verdict != "Pending" && verdict != "Unknown" && verdict != "Unsafe" {
            return Err(format!(
                "allowed_verdicts may only contain \"Pending\", \"Unknown\", or \"Unsafe\", found \"{verdict}\""
            ));
        }
    }
    match case.status.as_str() {
        "enforced" => {}
        "open-finding" => {
            if case
                .diagnosis
                .as_deref()
                .is_none_or(|text| text.trim().is_empty())
            {
                return Err("open-finding case requires a non-empty diagnosis".to_owned());
            }
        }
        other => {
            return Err(format!(
                "status must be \"enforced\" or \"open-finding\", found \"{other}\""
            ));
        }
    }
    Ok(())
}

fn status_name(status: AnalysisStatus) -> &'static str {
    match status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Pending => "Pending",
        AnalysisStatus::Unknown => "Unknown",
    }
}

/// Evaluate one observed verdict against a case's adversarial contract.
///
/// * `"enforced"` cases MUST NOT be `Safe` and MUST be in `allowed_verdicts`.
/// * `"open-finding"` cases are known base soundness findings: they pass while
///   still `Safe` (and are reported), and FAIL if they stop being `Safe` so
///   the marker is removed once fixed.
fn check_verdict(case: &AdversarialCase, observed: AnalysisStatus) -> Result<(), String> {
    validate_case_metadata(case)?;
    let observed_str = status_name(observed);
    match case.status.as_str() {
        "enforced" => {
            if observed == AnalysisStatus::Safe {
                return Err(format!(
                    "SOUNDNESS REGRESSION: adversarial case `{}` returned Safe \
                     (rules {:?}; expected one of {:?})",
                    case.id, case.rule_refs, case.allowed_verdicts
                ));
            }
            if !case.allowed_verdicts.iter().any(|v| v == observed_str) {
                return Err(format!(
                    "adversarial case `{}` returned {observed_str}, outside allowed_verdicts {:?}",
                    case.id, case.allowed_verdicts
                ));
            }
            Ok(())
        }
        "open-finding" => {
            if observed != AnalysisStatus::Safe {
                return Err(format!(
                    "FIXED OPEN FINDING: case `{}` is marked \"open-finding\" but now returns \
                     {observed_str}; remove \"status\": \"open-finding\" so it is enforced",
                    case.id
                ));
            }
            Ok(())
        }
        other => Err(format!("unknown status `{other}`")),
    }
}

fn contracts_for(profile: &str) -> ResourceContracts {
    let mut sources = contract_sources();
    match profile {
        "clang_gap" => {}
        "clang_gap_relational" => {
            sources.insert(
                "relational_post.qcore".to_owned(),
                include_str!("fixtures/contracts/relational_post.qv").to_owned(),
            );
        }
        "clang_gap_written" => {
            sources.insert(
                "written_on_return.qcore".to_owned(),
                include_str!("fixtures/contracts/written_on_return.qv").to_owned(),
            );
        }
        // Card O00-CHUNK-BACKEND-CONSTRUCTORS (rule 126).
        "clang_gap_published" => {
            sources.insert(
                "published_result.qcore".to_owned(),
                include_str!("fixtures/contracts/published_result.qv").to_owned(),
            );
        }
        "clang_gap_slot_move" => {
            sources.insert(
                "slot_move_borrow.qcore".to_owned(),
                include_str!("fixtures/contracts/slot_move_borrow.qv").to_owned(),
            );
        }
        // Card FQ-34 (OPENSSL-DESCRIPTOR-RETENTION, rule 12t).
        "clang_gap_retained_descriptor" => {
            sources.insert(
                "retained_descriptor.qcore".to_owned(),
                include_str!("fixtures/contracts/retained_descriptor.qv").to_owned(),
            );
        }
        // Card FQ-76 (HANDOFF-INVOKER-CONVERTED-RESULT, rule 12m): the
        // synthetic serve loops and callbacks; an enumeration returns `int`
        // on the Windows target, as `tests/return_code_handoff.rs` reads it.
        "clang_gap_return_code_handoff" => {
            let source = include_str!("fixtures/contracts/return_code_handoff.qv");
            let source = if cfg!(windows) {
                source.replace("-> u32", "-> i32")
            } else {
                source.to_owned()
            };
            sources.insert("return_code_handoff.qcore".to_owned(), source);
        }
        // Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE.
        "clang_gap_declared_members" => {
            sources.insert(
                "declared_members.qv".to_owned(),
                include_str!("fixtures/contracts/declared_members.qv").to_owned(),
            );
        }
        other => panic!("unknown contracts profile `{other}` in adversarial_never_safe.json"),
    }
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|err| panic!("failed to load contracts profile `{profile}`: {err:?}"))
}

fn load_safe_pins() -> SafePinCatalog {
    let catalog: SafePinCatalog =
        serde_json::from_str(SAFE_PINS_JSON).expect("safe_by_design_pins.json parses");
    assert_eq!(catalog.schema_version, 1, "unsupported safe pin schema");
    assert!(
        !catalog.pins.is_empty(),
        "safe pin catalog must be non-empty"
    );
    let mut seen_ids = BTreeSet::new();
    for pin in &catalog.pins {
        assert!(
            seen_ids.insert(pin.id.clone()),
            "duplicate safe pin id `{}`",
            pin.id
        );
        assert!(
            !pin.rule_refs.is_empty(),
            "safe pin `{}` must cite its governing rules/Lean modules",
            pin.id
        );
    }
    catalog
}

fn run_c_case(
    id: &str,
    contracts_profile: &str,
    entry: &str,
    c_source: &str,
) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{c_source}\n");
    let contracts = contracts_for(contracts_profile);
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts,
    )
    .unwrap_or_else(|err| panic!("case `{id}` rejected by Clang: {err:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let Some(result) = summary.and_then(|s| s.functions.get(entry)) else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("case `{id}` decided unit without `{entry}`: {other:?}"),
        };
        return (AnalysisStatus::Unknown, vec![reason]);
    };
    let diagnostics = result
        .diagnostics
        .iter()
        .map(|d| format!("{:?}", d.kind))
        .collect();
    (result.status, diagnostics)
}

fn run_case(case: &AdversarialCase) -> (AnalysisStatus, Vec<String>) {
    run_c_case(&case.id, &case.contracts, &case.entry, &case.c_source)
}

#[test]
fn safe_by_design_pins_are_safe() {
    if !clang_available() {
        return;
    }
    let catalog = load_safe_pins();
    let mut failures = Vec::new();
    for pin in &catalog.pins {
        let (status, diagnostics) = run_c_case(&pin.id, &pin.contracts, &pin.entry, &pin.c_source);
        eprintln!(
            "[safe-pin] {}: verdict={} rules={:?} diagnostics={:?}",
            pin.id,
            status_name(status),
            pin.rule_refs,
            diagnostics
        );
        if status != AnalysisStatus::Safe {
            failures.push(format!(
                "SAFE-BY-DESIGN PIN REGRESSION: `{}` returned {} instead of Safe \
                 (rules {:?}; diagnostics {:?})",
                pin.id,
                status_name(status),
                pin.rule_refs,
                diagnostics
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "safe-by-design pin failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn adversarial_corpus_never_safe_default_pipeline() {
    if !clang_available() {
        return;
    }
    let corpus = load_corpus();
    let mut open_findings = Vec::new();
    let mut failures = Vec::new();
    for case in &corpus.cases {
        let (status, diagnostics) = run_case(case);
        eprintln!(
            "[adversarial] {}: status={} verdict={} diagnostics={:?}",
            case.id,
            case.status,
            status_name(status),
            diagnostics
        );
        if case.status == "open-finding" && status == AnalysisStatus::Safe {
            open_findings.push(format!(
                "  - {}: {}",
                case.id,
                case.diagnosis.as_deref().unwrap_or("<no diagnosis>")
            ));
        }
        if let Err(err) = check_verdict(case, status) {
            failures.push(err);
        }
    }
    if !open_findings.is_empty() {
        eprintln!(
            "Open soundness findings in adversarial_never_safe.json ({}):\n{}",
            open_findings.len(),
            open_findings.join("\n")
        );
    }
    assert!(
        failures.is_empty(),
        "adversarial corpus failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn rule_entry_points_registry_and_unit_probes() {
    let corpus = load_corpus();
    let known_ids: BTreeSet<String> = corpus.cases.iter().map(|c| c.id.clone()).collect();
    verify_registry_alignment(&known_ids);
    run_unit_boundary_probes();
}

#[test]
fn self_check_mutation_safe_verdict_fails_harness() {
    let corpus = load_corpus();
    let sample = corpus
        .cases
        .iter()
        .find(|c| c.status == "enforced")
        .expect("at least one enforced case");
    let err = check_verdict(sample, AnalysisStatus::Safe)
        .expect_err("synthetic Safe verdict on enforced adversarial case must fail");
    assert!(
        err.contains("SOUNDNESS REGRESSION") && err.contains(&sample.id),
        "unexpected error message: {err}"
    );
}

#[test]
fn self_check_open_finding_fixed_triggers_marker_removal() {
    let fake_finding = AdversarialCase {
        id: "synthetic-open-finding".to_owned(),
        rule_refs: vec!["11h".to_owned()],
        pending_rule_refs: vec![],
        origin: "self-test".to_owned(),
        contracts: "clang_gap".to_owned(),
        entry: "subject".to_owned(),
        c_source: "void subject(void) {}".to_owned(),
        allowed_verdicts: vec!["Unknown".to_owned(), "Unsafe".to_owned()],
        reason: "synthetic test".to_owned(),
        status: "open-finding".to_owned(),
        diagnosis: Some("synthetic finding".to_owned()),
    };
    assert!(
        check_verdict(&fake_finding, AnalysisStatus::Safe).is_ok(),
        "open-finding stays non-failing while still Safe"
    );
    let err = check_verdict(&fake_finding, AnalysisStatus::Unknown)
        .expect_err("open-finding must fail once it stops returning Safe");
    assert!(
        err.contains("FIXED OPEN FINDING") && err.contains("synthetic-open-finding"),
        "unexpected error message: {err}"
    );
}

#[test]
fn self_check_rejects_safe_in_allowed_verdicts() {
    let bad_case = AdversarialCase {
        id: "synthetic-safe-allowed".to_owned(),
        rule_refs: vec!["11h".to_owned()],
        pending_rule_refs: vec![],
        origin: "self-test".to_owned(),
        contracts: "clang_gap".to_owned(),
        entry: "subject".to_owned(),
        c_source: "void subject(void) {}".to_owned(),
        allowed_verdicts: vec!["Safe".to_owned()],
        reason: "synthetic test".to_owned(),
        status: "enforced".to_owned(),
        diagnosis: None,
    };
    let err = check_verdict(&bad_case, AnalysisStatus::Unknown)
        .expect_err("allowed_verdicts containing Safe must be rejected fail-closed");
    assert!(
        err.contains("allowed_verdicts"),
        "unexpected error message: {err}"
    );
}
