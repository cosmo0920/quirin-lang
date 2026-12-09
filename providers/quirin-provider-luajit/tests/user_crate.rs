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
fn luajit_user_crate_reads_and_lists_in_user_load_path() {
    let krate = UserCrate::read(&crate_dir()).unwrap();
    assert_eq!(krate.name, "quirin-provider-luajit");
    assert_eq!(krate.namespace, "luajit");
    assert!(krate.dependencies.is_empty());
    assert_eq!(krate.modules.len(), quirin_provider_luajit::MODULES.len());
    assert_eq!(krate.manifest.checkers.len(), 66);
    let providers = crate_dir().parent().unwrap().to_path_buf();
    let manifest =
        load_path::user_load_path("contract-load-path.json", &providers, &[krate]).unwrap();
    assert_eq!(
        manifest["crates"][0]["contracts"],
        "quirin-provider-luajit/contracts"
    );
    assert_eq!(manifest["checkers"].as_array().unwrap().len(), 66);
}

#[test]
fn luajit_checker_answers_safe_for_valid_and_unknown_on_tamper() {
    let manifest: qcore_schemas::plugin::PluginManifest =
        serde_json::from_str(include_str!("../src/bin/luajit-check-template.json")).unwrap();
    let (module, text) = quirin_provider_luajit::MODULES
        .iter()
        .find(|(p, _)| *p == "luajit/inspect.qv")
        .unwrap();
    let tu = format!("quirin-provider-luajit:{module}");
    let req = VerificationRequestV2 {
        protocol_version: PLUGIN_PROTOCOL_VERSION,
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        request_id: "luajit.contract_check:lua_touserdata".into(),
        plugin_id: PluginId::new("luajit.contract_check").unwrap(),
        capability: VerifierCapability::ResourceContracts,
        target: TargetProfile {
            library: "luajit".into(),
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
            obligation_id: "resource_contracts:lua_touserdata".into(),
            capability: VerifierCapability::ResourceContracts,
            property: ObligationProperty::ParameterModeRespected,
            subject: ObligationSubject::Function {
                symbol: "lua_touserdata".into(),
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
    let resp = quirin_provider_luajit::check::answer(&req, &manifest).unwrap();
    assert_eq!(resp.verdict, ProposedVerdict::Safe);
    assert!(
        resp.diagnostics
            .iter()
            .any(|d| d.message.contains("#no_longjmp"))
    );
    assert!(
        resp.diagnostics
            .iter()
            .any(|d| d.code.ends_with(".taint") && d.message.contains("TAINT[P]"))
    );
    assert_eq!(
        resp.evidence
            .as_ref()
            .unwrap()
            .assumptions_used
            .get("taint:plugin_extension_no_lean_proof")
            .copied(),
        Some(true)
    );

    let mut bad = req;
    bad.unit.source_digest = "0".repeat(64);
    let bad_resp = quirin_provider_luajit::check::answer(&bad, &manifest).unwrap();
    assert_eq!(bad_resp.verdict, ProposedVerdict::Unknown);
}
