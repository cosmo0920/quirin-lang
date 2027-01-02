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

//! Card **W45-CHECKPOINT-CERTIFICATE-BODIES**: verify that `.qo` checkpoints
//! record only the closed certificate binding outcome (`PublishedSafe`,
//! `BindingRefused`, or `NotPublished`) derived from each unit's row steps —
//! never certificate bodies or callee summaries — and fail closed on
//! inconsistent/tampered certificate sections, fingerprint/environment
//! mismatches, or missing `compile_task_identity` for `Safe` units while
//! preserving composed verdicts.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::checkpoint::{
    AnalyzerIdentity, BinaryValue, CertificateOutcome, CertificateRecord, CertificatesSection,
    Checkpoint, CheckpointReader, CompilerIdentity, ContractSetIdentity, ContractsSection,
    CountsRecord, EnvironmentValue, GlobalSection, GroupIdentity, IdentitySection, LockDigest,
    ModuleDigest, PlanSection, PlannedGroup, PreparationFacts, ProvenanceSection, ResultSection,
    RowStepSection, RunIdentity, TextFormat, UnitFingerprint, UnitKey, assemble, decompose,
    derive_certificate_record, json_sha256, parse_text, split_row, validate_certificate_outcomes,
};
use qcore_audit::compose::{ComposeOutputs, Console, compose};
use qcore_audit::report_components::{RESOURCE_CONTRACTS_BUNDLE, provenance};
use qcore_schemas::verdict::Verdict;
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qcore-w45-cert-bodies-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_run_identity() -> RunIdentity {
    RunIdentity {
        route: "current".into(),
        analyzer: AnalyzerIdentity {
            package: "qcore-audit".into(),
            version: "0.1.0".into(),
            build_profile: "dev".into(),
            build_commit: None,
            binary_sha256: "0".repeat(64),
        },
        mode: "configured".into(),
        checkout: "/checkout".into(),
        source_revision: "rev-1".into(),
        source_profile_sha256: "1".repeat(64),
        contracts: ContractSetIdentity {
            manifest_sha256: "2".repeat(64),
            sources_sha256: "3".repeat(64),
            provider_selection_sha256: None,
            evidence_sha256: None,
            locks: vec![LockDigest {
                path: "/checkout/contracts.lock".into(),
                sha256: "a".repeat(64),
            }],
            pin_evaluation_sha256: "b".repeat(64),
            plugin_checks_sha256: None,
            refuted_table_sha256: "c".repeat(64),
        },
        compiler: CompilerIdentity {
            program: "/usr/bin/clang".into(),
            version: "clang 18.1".into(),
            target: "x86_64-pc-linux-gnu".into(),
        },
        environment: vec![EnvironmentValue {
            name: "QCORE_CLANG".into(),
            value: "/usr/bin/clang".into(),
        }],
        member_facts_sha256: None,
        bounds_environment_sha256: None,
        bounds_refuted_table_sha256: None,
    }
}

fn sample_global() -> GlobalSection {
    GlobalSection {
        console_preamble: vec!["rev-1 (current checkout)".into()],
        source_revision: "rev-1".into(),
        revision_key: "fluent_bit_revision".into(),
        report_evidence: None,
        assumptions: BinaryValue::from_json(&json!({"schema_version": 1})).unwrap(),
        pending_declarations: 0,
        pending_markers: Vec::new(),
        revision_template: BinaryValue::from_json(&json!({
            "source": {},
            "locks": [],
            "pinned": [],
            "flexible": [],
            "inventory": [],
        }))
        .unwrap(),
        historical_reference_revision: "hist-0".into(),
        member_fold: None,
        bounds_selection: None,
        component_provenance: BinaryValue::from_json(
            &serde_json::to_value(provenance(BTreeMap::from([(
                RESOURCE_CONTRACTS_BUNDLE.to_owned(),
                "0".repeat(64),
            )])))
            .unwrap(),
        )
        .unwrap(),
        lifetime_fold: None,
    }
}

fn unit_row(
    file: &str,
    status: &str,
    reason: Option<&str>,
    compile_task_identity: Option<Value>,
) -> Value {
    let mut configuration = serde_json::Map::new();
    configuration.insert("command".into(), json!(format!("clang -std=c11 -c {file}")));
    if let Some(cti) = compile_task_identity {
        configuration.insert("compile_task_identity".into(), cti);
    }
    json!({
        "library": "sample",
        "file": file,
        "status": status,
        "reason": reason,
        "reason_code": null,
        "source_functions": ["f"],
        "functions": [
            {"function": "f", "status": status, "diagnostics": []}
        ],
        "not_projected": [],
        "diagnostic_counts": {},
        "compile_configuration": Value::Object(configuration),
        "enumeration": {"completeness": "established"},
    })
}

fn build_checkpoint(
    run: RunIdentity,
    global: GlobalSection,
    plan: PlanSection,
    label: &str,
    header: &str,
    row: Value,
) -> Checkpoint {
    let file = row["file"].as_str().unwrap().to_owned();
    let status = row["status"].as_str().unwrap();
    let reason = row["reason"].as_str();
    let configuration = row.get("compile_configuration").unwrap();
    let cert = derive_certificate_record(file.clone(), status, reason, Some(configuration))
        .expect("row must derive a valid certificate binding outcome");
    let config_sha = json_sha256(configuration).unwrap();
    let [preparation, lowering, verdicts] = split_row(&row).unwrap();
    let mut counts = CountsRecord {
        units: 1,
        source_functions: 1,
        projected_functions: 1,
        prepared_units: 1,
        preparation_clang_invocations: 1,
        ..Default::default()
    };
    let verdict = match status {
        "Safe" => {
            counts.safe_units = 1;
            Verdict::Safe
        }
        "Unknown" => {
            counts.unknown_units = 1;
            Verdict::Unknown
        }
        "Unsafe" => {
            counts.unsafe_units = 1;
            Verdict::Unsafe
        }
        other => panic!("unexpected test status {other}"),
    };
    Checkpoint {
        identity: IdentitySection {
            run: run.clone(),
            group: GroupIdentity {
                label: label.into(),
                unresolved: None,
                units: vec![UnitFingerprint {
                    file: file.clone(),
                    configuration_sha256: config_sha,
                    preparation: PreparationFacts::Prepared {
                        validation_error: None,
                        line_marked_sha256: Some("6".repeat(64)),
                        line_marked_error: None,
                    },
                }],
            },
        },
        plan,
        global,
        preparation: RowStepSection {
            units: vec![preparation],
        },
        lowering: RowStepSection {
            units: vec![lowering],
        },
        verdicts: RowStepSection {
            units: vec![verdicts],
        },
        certificates: CertificatesSection { units: vec![cert] },
        contracts: ContractsSection {
            manifest_sha256: run.contracts.manifest_sha256.clone(),
            sources_sha256: run.contracts.sources_sha256.clone(),
            modules: vec![ModuleDigest {
                module: "sample.qcore".into(),
                sha256: "9".repeat(64),
            }],
            provider_selection: None,
            evidence_mode: run.mode.clone(),
            locks: run.contracts.locks.clone(),
            pending_declarations: 0,
            pending_markers: 0,
            held_calls: Vec::new(),
            analysed_functions: vec!["f".into()],
            pin_held_calls: Vec::new(),
            callback_members: Vec::new(),
            bounds_rows: Vec::new(),
            bounds_evidence: Vec::new(),
            held_retentions: Vec::new(),
        },
        result: ResultSection {
            header: header.into(),
            outputs: vec![format!("  sample/{file}: {status}\n")],
            counts,
            diagnostic_counts: Vec::new(),
            sources: vec![format!("/checkout/{file}")],
            verdict,
        },
        provenance: ProvenanceSection {
            wall_time_ms: 4,
            ..Default::default()
        },
    }
}

fn single_group_plan(label: &str, file: &str, header: &str) -> PlanSection {
    PlanSection {
        group: 0,
        groups: vec![PlannedGroup {
            label: label.into(),
            header: header.into(),
            units: vec![UnitKey {
                expected_source: format!("/checkout/{file}"),
                record_sha256: "8".repeat(64),
            }],
        }],
    }
}

#[test]
fn certificate_binding_outcome_round_trip_and_non_fabrication() {
    let cti_safe = json!({"source_sha256": "11".repeat(32), "compiler": "clang-18"});
    let cti_refused = json!({"source_sha256": "22".repeat(32), "compiler": "clang-18"});
    let cases = [
        (
            "src/safe.c",
            "Safe",
            None,
            Some(cti_safe.clone()),
            CertificateOutcome::PublishedSafe,
            Some(json_sha256(&cti_safe).unwrap()),
            None,
        ),
        (
            "src/refused.c",
            "Unknown",
            Some("certificate context binding refused: compiler version mismatch"),
            Some(cti_refused.clone()),
            CertificateOutcome::BindingRefused,
            Some(json_sha256(&cti_refused).unwrap()),
            Some("certificate context binding refused: compiler version mismatch"),
        ),
        (
            "src/not_published.c",
            "Unknown",
            Some("unsupported statement in function body"),
            None,
            CertificateOutcome::NotPublished,
            None,
            None,
        ),
    ];

    let dir = temp_dir("roundtrip");
    for (index, (file, status, reason, cti, expected_outcome, expected_cti, expected_reason)) in
        cases.into_iter().enumerate()
    {
        let label = format!("sample-{index}");
        let header = format!("sample: unit {index}");
        let row = unit_row(file, status, reason, cti);
        let checkpoint = build_checkpoint(
            sample_run_identity(),
            sample_global(),
            single_group_plan(&label, file, &header),
            &label,
            &header,
            row,
        );
        let record = &checkpoint.certificates.units[0];
        assert_eq!(record.file, file);
        assert_eq!(record.outcome, expected_outcome);
        assert_eq!(record.compile_task_identity_json_sha256, expected_cti);
        assert_eq!(record.reason.as_deref(), expected_reason);

        // Binary round-trip and CheckpointReader::verify succeed.
        let bytes = checkpoint.to_bytes().unwrap();
        let decoded = Checkpoint::from_bytes(&bytes).unwrap();
        assert_eq!(decoded, checkpoint);
        let path = dir.join(format!("{label}.qo"));
        fs::write(&path, &bytes).unwrap();
        let mut reader = CheckpointReader::open(&path).unwrap();
        reader.verify().unwrap();

        // Text decompositions round-trip and never introduce certificate bodies
        // or callee summary fields.
        for format in [TextFormat::Yaml, TextFormat::Toml] {
            let text = decompose(&checkpoint, format).unwrap();
            assert!(!text.contains("certificate_body"));
            assert!(!text.contains("callee_summaries"));
            let back = parse_text(&text, format).unwrap();
            assert_eq!(back, checkpoint);
        }
    }

    // Closed schema: unknown discriminant and fabricated body fields are refused.
    assert!(postcard::from_bytes::<CertificateOutcome>(&[0x7f]).is_err());
    let fabricated_json = json!({
        "file": "src/safe.c",
        "outcome": "PublishedSafe",
        "compile_task_identity_json_sha256": "0".repeat(64),
        "reason": null,
        "certificate_body": {"forged": true},
    });
    assert!(serde_json::from_value::<CertificateRecord>(fabricated_json).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn certificate_outcome_derivation_and_tamper_invalidation_fail_closed() {
    // 1. Safe without compile_task_identity fails closed.
    let err = derive_certificate_record(
        "src/no_cti.c".into(),
        "Safe",
        None,
        Some(&json!({"command": "clang -c src/no_cti.c"})),
    )
    .unwrap_err();
    assert!(err.contains("compile_task_identity"), "{err}");

    // 2. Safe combined with a certificate binding refusal fails closed.
    let err = derive_certificate_record(
        "src/contradiction.c".into(),
        "Safe",
        Some("certificate context binding refused: digest mismatch"),
        Some(&json!({"compile_task_identity": {"a": 1}})),
    )
    .unwrap_err();
    assert!(err.contains("binding refusal"), "{err}");

    let dir = temp_dir("tamper");
    let cti = json!({"source_sha256": "33".repeat(32), "compiler": "clang-18"});
    let header = "sample: 1 selected compilation configuration(s)";
    let safe_cp = build_checkpoint(
        sample_run_identity(),
        sample_global(),
        single_group_plan("sample-0", "src/safe.c", header),
        "sample-0",
        header,
        unit_row("src/safe.c", "Safe", None, Some(cti.clone())),
    );
    let unknown_cp = build_checkpoint(
        sample_run_identity(),
        sample_global(),
        single_group_plan("sample-1", "src/unknown.c", header),
        "sample-1",
        header,
        unit_row(
            "src/unknown.c",
            "Unknown",
            Some("unsupported construct"),
            Some(cti),
        ),
    );

    // 3. Re-assembled checkpoints whose `certificates` section disagrees with
    //    their row steps are refused by to_bytes, from_bytes, verify, and compose.
    let forged_cases: Vec<(&str, Checkpoint)> = vec![
        ("safe-row-with-refused-cert", {
            let mut cp = safe_cp.clone();
            cp.certificates.units[0].outcome = CertificateOutcome::BindingRefused;
            cp
        }),
        ("unknown-row-with-published-safe-cert", {
            let mut cp = unknown_cp.clone();
            cp.certificates.units[0].outcome = CertificateOutcome::PublishedSafe;
            cp
        }),
        ("altered-compile-task-identity-digest", {
            let mut cp = safe_cp.clone();
            cp.certificates.units[0].compile_task_identity_json_sha256 = Some("f".repeat(64));
            cp
        }),
        ("missing-certificate-record", {
            let mut cp = safe_cp.clone();
            cp.certificates.units.clear();
            cp
        }),
    ];

    for (name, forged) in forged_cases {
        assert!(
            validate_certificate_outcomes(
                [&forged.preparation, &forged.lowering, &forged.verdicts],
                &forged.certificates,
            )
            .is_err(),
            "{name}: validate_certificate_outcomes must fail closed"
        );
        assert!(
            forged.to_bytes().is_err(),
            "{name}: to_bytes must fail closed"
        );
        // Even if assembled directly into a valid container with matching SHA-256s,
        // from_bytes, CheckpointReader::verify, and compose must all refuse it.
        let raw = assemble(forged.encode_sections().unwrap()).unwrap();
        assert!(
            Checkpoint::from_bytes(&raw).is_err(),
            "{name}: from_bytes must fail closed"
        );
        let path = dir.join(format!("{name}.qo"));
        fs::write(&path, &raw).unwrap();
        let mut reader = CheckpointReader::open(&path).unwrap();
        assert!(
            reader.verify().is_err(),
            "{name}: CheckpointReader::verify must fail closed"
        );
        let report = dir.join(format!("{name}.report.json"));
        let err = compose(
            std::slice::from_ref(&path),
            &ComposeOutputs {
                report: Some(&report),
                monkey_source_report: None,
                binding_directory: None,
            },
            Console::TotalsOnly,
        )
        .unwrap_err();
        assert!(!err.is_empty(), "{name}: compose must refuse forged checkpoint");
        assert!(
            !report.exists(),
            "{name}: refused compose must not write a report"
        );
    }

    // 4. Raw bit-flip inside the `certificates` section is caught by SHA-256.
    let valid_bytes = safe_cp.to_bytes().unwrap();
    let manifest = safe_cp.manifest().unwrap();
    let mut cert_offset = valid_bytes.len()
        - manifest
            .iter()
            .map(|entry| entry.length as usize)
            .sum::<usize>();
    for entry in &manifest {
        if entry.name == "certificates" {
            break;
        }
        cert_offset += entry.length as usize;
    }
    let mut bit_flipped = valid_bytes.clone();
    bit_flipped[cert_offset] ^= 0x01;
    let err = Checkpoint::from_bytes(&bit_flipped).unwrap_err();
    assert!(err.contains("certificates") && err.contains("SHA-256"), "{err}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn composition_preserves_verdicts_and_refuses_environment_or_contract_mismatch() {
    let dir = temp_dir("compose");
    let run = sample_run_identity();
    let global = sample_global();
    let groups = vec![
        PlannedGroup {
            label: "sample-a".into(),
            header: "sample: 2 selected compilation configuration(s)".into(),
            units: vec![UnitKey {
                expected_source: "/checkout/src/a.c".into(),
                record_sha256: "1".repeat(64),
            }],
        },
        PlannedGroup {
            label: "sample-b".into(),
            header: String::new(),
            units: vec![UnitKey {
                expected_source: "/checkout/src/b.c".into(),
                record_sha256: "2".repeat(64),
            }],
        },
    ];

    let cp_a = build_checkpoint(
        run.clone(),
        global.clone(),
        PlanSection {
            group: 0,
            groups: groups.clone(),
        },
        "sample-a",
        "sample: 2 selected compilation configuration(s)",
        unit_row(
            "src/a.c",
            "Safe",
            None,
            Some(json!({"source_sha256": "aa".repeat(32)})),
        ),
    );
    let cp_b = build_checkpoint(
        run.clone(),
        global.clone(),
        PlanSection {
            group: 1,
            groups: groups.clone(),
        },
        "sample-b",
        "",
        unit_row(
            "src/b.c",
            "Unknown",
            Some("certificate context binding refused: target triple mismatch"),
            Some(json!({"source_sha256": "bb".repeat(32)})),
        ),
    );
    assert_eq!(
        cp_a.certificates.units[0].outcome,
        CertificateOutcome::PublishedSafe
    );
    assert_eq!(
        cp_b.certificates.units[0].outcome,
        CertificateOutcome::BindingRefused
    );

    let path_a = dir.join("sample-a.qo");
    let path_b = dir.join("sample-b.qo");
    fs::write(&path_a, cp_a.to_bytes().unwrap()).unwrap();
    fs::write(&path_b, cp_b.to_bytes().unwrap()).unwrap();

    // Composing valid checkpoints preserves the joined verdict (Safe join Unknown = Unknown)
    // and never fabricates certificate bodies or callee summaries in the report.
    let report_path = dir.join("composed/report.json");
    let summary = compose(
        &[path_a.clone(), path_b.clone()],
        &ComposeOutputs {
            report: Some(&report_path),
            monkey_source_report: None,
            binding_directory: None,
        },
        Console::TotalsOnly,
    )
    .unwrap();
    assert_eq!(summary.groups, 2);
    assert_eq!(summary.units, 2);
    assert_eq!(summary.verdict, Verdict::Unknown);

    let report_text = fs::read_to_string(&report_path).unwrap();
    assert!(!report_text.contains("certificate_body"));
    assert!(!report_text.contains("callee_summaries"));
    let report_json: Value = serde_json::from_str(&report_text).unwrap();
    let units = report_json["units"].as_array().unwrap();
    assert_eq!(units.len(), 2);
    assert_eq!(units[0]["file"], "src/a.c");
    assert_eq!(units[0]["status"], "Safe");
    assert_eq!(units[1]["file"], "src/b.c");
    assert_eq!(units[1]["status"], "Unknown");

    // Environment mismatch fails closed during composition.
    let mut env_mismatch = cp_b.clone();
    env_mismatch.identity.run.environment.push(EnvironmentValue {
        name: "QCORE_EXTRA_FLAG".into(),
        value: "1".into(),
    });
    let path_env = dir.join("sample-b-env.qo");
    fs::write(&path_env, env_mismatch.to_bytes().unwrap()).unwrap();
    let env_report = dir.join("env-mismatch/report.json");
    let err = compose(
        &[path_a.clone(), path_env],
        &ComposeOutputs {
            report: Some(&env_report),
            monkey_source_report: None,
            binding_directory: None,
        },
        Console::TotalsOnly,
    )
    .unwrap_err();
    assert!(err.contains("environment"), "{err}");
    assert!(!env_report.exists());

    // Contract-set mismatch fails closed during composition.
    let mut contract_mismatch = cp_b;
    contract_mismatch.identity.run.contracts.manifest_sha256 = "f".repeat(64);
    let path_contract = dir.join("sample-b-contract.qo");
    fs::write(&path_contract, contract_mismatch.to_bytes().unwrap()).unwrap();
    let contract_report = dir.join("contract-mismatch/report.json");
    let err = compose(
        &[path_a, path_contract],
        &ComposeOutputs {
            report: Some(&contract_report),
            monkey_source_report: None,
            binding_directory: None,
        },
        Console::TotalsOnly,
    )
    .unwrap_err();
    assert!(err.contains("contract set"), "{err}");
    assert!(!contract_report.exists());

    let _ = fs::remove_dir_all(&dir);
}
