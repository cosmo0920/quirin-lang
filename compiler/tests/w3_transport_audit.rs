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

//! CONF-09 (E02-F3, matrix rows 7.1 – 7.15): the out-of-process transport variant of the E02 oversized
//! and degenerate rows (2.10 – 2.14), driven through a real process provider.
//!
//! The standalone schemas-only provider of `tests/fixtures/w3/provider` is
//! built once and spawned once per row; its `response-mode` file selects a
//! malformed answer. Each row exercises the process boundary
//! (`PluginLimits.output_bytes`, the frame decoder, the exit status, the
//! wall-clock limit, the bounded stderr) together with the evidence-v2
//! firewall, and every malformed answer must leave the obligation `Unknown`
//! with no certificate. The honest mode is the positive control.

#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../../tests/support/process_fixture.rs"]
mod process_fixture;

use qcore_compiler::obligation_derivation::{DerivationInputs, derive_task};
use qcore_compiler::parse_source_program;
use qcore_compiler::verifier_plugin::*;
use qcore_compiler::witness_replay::ContractObservationReplay;

const SOURCE: &str = "extern fn resize() -> unit contract { requires size > 0; ensures normal live == 1; };\nfn main() -> i32 { return 7; }";
const PLUGIN: &str = "example.conformance";

fn manifest() -> PluginManifest {
    let mut manifest = first_party_manifests().remove(0);
    manifest.plugin_id = PluginId::new(PLUGIN).unwrap();
    manifest.targets = vec![SupportedTarget {
        library: "conformance".into(),
        revisions: BTreeSet::from(["source".into()]),
        profiles: BTreeSet::from(["default".into()]),
        dialects: BTreeSet::from(["qcore".into()]),
        platforms: BTreeSet::from([std::env::consts::OS.into()]),
        backends: BTreeSet::from(["native".into()]),
    }];
    manifest.capabilities = BTreeSet::from([VerifierCapability::ObservationHooks]);
    manifest.evidence_versions = BTreeSet::from([1, 2]);
    manifest.required_observation_hooks = BTreeSet::from(["resize".into()]);
    manifest.certificate_checker = "qcore.contract_observation.v2".into();
    manifest.entrypoint = PluginEntrypoint::Executable {
        path: "provider".into(),
    };
    manifest.package_digest = "c".repeat(64);
    // Bounded so that one row can exceed the payload limit and another the
    // wall-clock limit; the honest response is far below both.
    manifest.limits.output_bytes = 1024 * 1024;
    manifest.limits.timeout_ms = 3_000;
    manifest
}

/// The fixture is a standalone, schemas-only executable with no embedded
/// manifest template, so it cannot verify (card `P01-F3`); the wrapper is the
/// explicit act `UnverifiedProvider` demands, as in `w3_evidence_v2.rs`.
struct DeliberatelyUnverified(UnverifiedProvider);
impl VerifierProvider for DeliberatelyUnverified {
    fn manifest(&self) -> &PluginManifest {
        self.0.manifest()
    }
    fn verify(
        &self,
        request: &VerificationRequest,
    ) -> Result<VerificationResponse, ProviderFailure> {
        self.0.verify(request)
    }
    fn verify_v2(
        &self,
        request: &VerificationRequestV2,
    ) -> Result<VerificationResponseV2, ProviderFailure> {
        self.0.verify_v2(request)
    }
}

#[test]
fn e02_f3_malformed_process_answers_never_certify() {
    let package = std::env::temp_dir().join(format!(
        "qcore-conf09-transport-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&package).unwrap();
    let fixture_manifest = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/w3/provider/Cargo.toml"
    );
    let build = Command::new(env!("CARGO"))
        .args([
            "build",
            "--offline",
            "--locked",
            "--manifest-path",
            fixture_manifest,
            "--target-dir",
        ])
        .arg(package.join("target"))
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "standalone provider must build against schemas alone: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    process_fixture::copy_executable(
        &package.join("target/debug/qcore-v2-conformance"),
        &package.join("provider"),
        0o755,
    );

    let parsed = parse_source_program(SOURCE).unwrap();
    let derived = derive_task(
        &DerivationInputs {
            translation_unit: "unit.qc",
            program: &parsed,
            target: TargetProfile {
                library: "conformance".into(),
                revision: "source".into(),
                profile: "default".into(),
                dialect: "qcore".into(),
                platform: std::env::consts::OS.into(),
                backend: "native".into(),
            },
            contract_sources: BTreeMap::from([("unit.qc".into(), SOURCE.into())]),
            required_observation_hooks: BTreeSet::from(["resize".into()]),
            assumptions: BTreeMap::new(),
            verifier: Some(PLUGIN.to_owned()),
        },
        VerifierCapability::ObservationHooks,
    );
    let task = &derived.task;
    let request = VerificationRequestV2 {
        source_effect: None,
        counter_effect: None,
        reactor_program: None,
        teardown_source: None,
        call_use_source: None,
        cleanup_replay_source: None,
        composition_source: None,
        protocol_version: 1,
        evidence_version: 2,
        request_id: format!("{PLUGIN}:observation_hooks:{}", &task.task_digest()[..16]),
        plugin_id: PluginId::new(PLUGIN).unwrap(),
        capability: VerifierCapability::ObservationHooks,
        target: task.target.clone(),
        unit: task.unit.clone(),
        assumptions: task.assumptions.clone(),
        task_digest: task.task_digest(),
        obligations: task.obligations.clone(),
        facts: Vec::new(),
    };
    fs::write(
        package.join("request.bin"),
        encode_protocol_frame(&request, DEFAULT_MAX_FRAME_BYTES).unwrap(),
    )
    .unwrap();
    fs::write(
        package.join("verifier-plugin.json"),
        serde_json::to_vec_pretty(&manifest()).unwrap(),
    )
    .unwrap();
    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(DeliberatelyUnverified(
            UnverifiedProvider::load(&package).unwrap(),
        )))
        .unwrap();
    let checker = ContractObservationReplay::new(derived.replay.observation.as_ref().unwrap());
    let required = task.coverage_for(VerifierCapability::ObservationHooks);

    let run = |mode: &str| {
        fs::write(package.join("response-mode"), mode).unwrap();
        let _ = fs::remove_file(package.join("invoked"));
        let outcome = registry.verify_v2(&request, task, Some(&checker));
        assert!(
            package.join("invoked").exists(),
            "{mode}: the row must reach the process, not stop at a manifest gate"
        );
        outcome
    };

    // Positive control: the honest process answer certifies.
    let honest = run("honest");
    assert_eq!(
        honest.verdict,
        ProposedVerdict::Safe,
        "{:?}",
        honest.diagnostics
    );

    let mut table = Vec::new();
    for (mode, code, message) in [
        ("bad_postcondition", "QP009", "observed contract violation"),
        (
            "flooded_coverage",
            "QP009",
            "coverage is not the core's obligation inventory",
        ),
        (
            "empty_task_digest",
            "QP009",
            "bound to a different verification task",
        ),
        ("runs_512", "QP009", "observed contract violation"),
        ("oversized_payload", "QP006", "exceeded its output limit"),
        ("oversized_header", "QP006", "exceeded its output limit"),
        ("truncated", "QP006", "invalid frame length"),
        ("trailing_bytes", "QP006", "invalid frame length"),
        ("unknown_field", "QP006", "unknown field `shadow`"),
        ("not_json", "QP006", "expected ident"),
        ("no_output", "QP006", "truncated frame header"),
        ("nonzero_exit", "QP006", "exited unsuccessfully"),
        ("timeout", "QP006", "timed out"),
        // Stderr has its own 64 KiB bound; exceeding it refuses the whole
        // answer rather than truncating diagnostics beside a valid frame.
        ("stderr_flood", "QP006", "exceeded its output limit"),
    ] {
        let outcome = run(mode);
        assert_eq!(outcome.verdict, ProposedVerdict::Unknown, "{mode}");
        assert!(outcome.certificate.is_none(), "{mode}");
        assert_eq!(
            compose_verification_with_inventory(vec![outcome.clone()], &required).verdict,
            ProposedVerdict::Unknown,
            "{mode}"
        );
        let first = outcome
            .diagnostics
            .first()
            .unwrap_or_else(|| panic!("{mode}: a refusal names its reason"));
        assert_eq!(first.code, code, "{mode}: {:?}", outcome.diagnostics);
        assert!(first.message.contains(message), "{mode}: {}", first.message);
        table.push((mode, first.message.clone()));
    }
    eprintln!("E02-F3 transport table: {table:#?}");
    fs::remove_dir_all(package).unwrap();
}
