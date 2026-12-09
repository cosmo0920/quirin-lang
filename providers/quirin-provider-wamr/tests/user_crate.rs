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

use std::path::PathBuf;

use qcore_schemas::PLUGIN_EVIDENCE_VERSION_V2;
use qcore_schemas::obligation::{
    Obligation, ObligationProperty, ObligationScope, ObligationSubject, TaskBounds,
};
use qcore_schemas::plugin::{
    PLUGIN_PROTOCOL_VERSION, PluginId, ProposedVerdict, TargetProfile, UnitIdentity,
    VerificationRequestV2, VerifierCapability,
};
use quirin_provider_plugin::{load_path, user_crate::UserCrate};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn wamr_user_crate_reads_and_lists_in_user_load_path() {
    let krate = UserCrate::read(&crate_dir()).unwrap();
    assert_eq!(krate.name, "quirin-provider-wamr");
    assert_eq!(krate.namespace, "wamr");
    assert!(krate.dependencies.is_empty());
    assert_eq!(krate.modules.len(), quirin_provider_wamr::MODULES.len());
    assert_eq!(krate.manifest.checkers.len(), 27);
    let providers = crate_dir().parent().unwrap().to_path_buf();
    let manifest =
        load_path::user_load_path("contract-load-path.json", &providers, &[krate]).unwrap();
    assert_eq!(
        manifest["crates"][0]["contracts"],
        "quirin-provider-wamr/contracts"
    );
    assert_eq!(manifest["checkers"].as_array().unwrap().len(), 27);
}

#[test]
fn wamr_checker_answers_safe_for_valid_and_unknown_on_tamper() {
    let manifest: qcore_schemas::plugin::PluginManifest =
        serde_json::from_str(include_str!("../src/bin/wamr-check-template.json")).unwrap();
    let (module, text) = quirin_provider_wamr::MODULES
        .iter()
        .find(|(p, _)| *p == "wamr/memory.qv")
        .unwrap();
    let tu = format!("quirin-provider-wamr:{module}");
    let req = VerificationRequestV2 {
        protocol_version: PLUGIN_PROTOCOL_VERSION,
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        request_id: "wamr.contract_check:wasm_runtime_module_malloc".into(),
        plugin_id: PluginId::new("wamr.contract_check").unwrap(),
        capability: VerifierCapability::ResourceContracts,
        target: TargetProfile {
            library: "wamr".into(),
            revision: "0.1.0".into(),
            profile: "user-contract".into(),
            dialect: "qcore-resource-v1".into(),
            platform: "any".into(),
            backend: "quirin-audit".into(),
        },
        unit: UnitIdentity {
            source_digest: quirin_provider_plugin::sha256_hex(text.as_bytes()),
            build_digest: "b".repeat(64),
            translation_unit: tu.clone(),
        },
        facts: Vec::new(),
        assumptions: Default::default(),
        task_digest: "c".repeat(64),
        obligations: vec![Obligation {
            obligation_id: "resource_contracts:wasm_runtime_module_malloc".into(),
            capability: VerifierCapability::ResourceContracts,
            property: ObligationProperty::ParameterModeRespected,
            subject: ObligationSubject::Function {
                symbol: "wasm_runtime_module_malloc".into(),
                translation_unit: tu,
            },
            scope: ObligationScope::WholeUnit,
            bounds: TaskBounds::single_path(),
            assumptions: Default::default(),
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        }],
        source_effect: None,
        counter_effect: None,
        reactor_program: None,
        teardown_source: None,
        call_use_source: None,
        cleanup_replay_source: None,
        composition_source: None,
    };
    let ok = quirin_provider_wamr::check::answer(&req, &manifest).unwrap();
    assert_eq!(ok.verdict, ProposedVerdict::Safe);
    assert!(
        ok.diagnostics
            .iter()
            .any(|d| d.message.contains("#linear_mem_alloc"))
    );
    assert!(
        ok.diagnostics
            .iter()
            .any(|d| d.code.ends_with(".taint") && d.message.contains("TAINT[P]"))
    );
    assert_eq!(
        ok.evidence
            .as_ref()
            .unwrap()
            .assumptions_used
            .get("taint:plugin_extension_no_lean_proof")
            .copied(),
        Some(true)
    );

    let mut tampered = req;
    tampered.unit.source_digest = "0".repeat(64);
    let bad = quirin_provider_wamr::check::answer(&tampered, &manifest).unwrap();
    assert_eq!(bad.verdict, ProposedVerdict::Unknown);
}
