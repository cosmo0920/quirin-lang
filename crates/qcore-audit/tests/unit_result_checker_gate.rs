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

//! CONF-09 (E02-F1 row 2.47): the certificate-checker gate that the
//! unit-result capability adds in `SourceContractRegistry::verify`.
//!
//! A package whose manifest names the v1 Boolean witness checker loads (the
//! load gate admits v1 and v2), but a unit-result (`…v3`) summary must be
//! refused before any provider is dispatched. The v2 package is the control:
//! the same summary passes the gate and reaches dispatch, where this fixture's
//! never-executable provider fails, so the refusal is attributable to the
//! checker identity alone. No row here can certify anything.

use qcore_audit::source_contract::{SourceContractError, SourceContractRegistry};
use qcore_c_gateway::boolean_source::{ChunkSourceResult, import_chunk_source_with_profile};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::profile_loader::load_profile_directory;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "qcore-conf09-checker-gate-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("policy.qcore"),
            fs::read(
                root()
                    .join("providers/quirin-provider-cmetrics/contracts/cmetrics/counter_reset.qv"),
            )
            .unwrap(),
        )
        .unwrap();
        Self(path)
    }

    fn config(&self) -> PathBuf {
        let path = self.0.join("config.json");
        fs::write(
            &path,
            json!({"schema_version":1,"packages":["package"],"bindings":[{"library":"cmetrics","provider":"test.cmetrics","contract":"policy.qcore"}]})
                .to_string(),
        )
        .unwrap();
        path
    }

    /// The same package construction as `source_contract_config.rs`: identity
    /// is verified and the manifest is bound to the embedded template, but the
    /// bytes are never executable.
    fn package(&self, checker: &str) {
        let path = self.0.join("package");
        fs::create_dir_all(&path).unwrap();
        let mut manifest = json!({
            "plugin_id":"test.cmetrics", "package_version":"1.0.0",
            "protocol_versions":[1], "evidence_versions":[2],
            "entrypoint":{"kind":"executable","path":"provider"},
            "package_digest":Value::Null,
            "targets":[{"library":"cmetrics","revisions":["*"],"profiles":["*"],"dialects":["c11"],"platforms":["*"],"backends":["native"]}],
            "capabilities":["resource_contracts"],
            "required_foreign_summaries":[],"required_observation_hooks":[],"filesystem_inputs":[],
            "network_access":false,
            "limits":{"timeout_ms":1000,"memory_bytes":268435456,"output_bytes":4194304},
            "trust_class":"first_party", "certificate_checker":checker,
            "lean_theorem_family":"QCore.ChunkSource"
        });
        let mut template = manifest.clone();
        template["package_digest"] = json!("0".repeat(64));
        let mut executable = b"conf-09 checker gate: never execute".to_vec();
        executable.extend(qcore_verifier_host::envelope(&template.to_string()).into_bytes());
        fs::write(path.join("provider"), &executable).unwrap();
        manifest["package_digest"] = json!(qcore_schemas::sha256_hex(&executable));
        fs::write(path.join("verifier-plugin.json"), manifest.to_string()).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_unit_result_summary_requires_the_v2_boolean_witness_checker() {
    if let Err(reason) = qcore_c_gateway::clang_command() {
        assert!(
            std::env::var_os("QCORE_CLANG").is_none(),
            "explicit QCORE_CLANG is invalid: {reason}"
        );
        eprintln!("skipping Clang-dependent checker-gate test: {reason}");
        return;
    }
    let profile = load_profile_directory(&root().join("contract/profiles/cmetrics-counter"))
        .expect("the CMetrics analysis profile loads");
    let mut imports = import_chunk_source_with_profile(
        &C11TranslationUnit {
            source: "struct cmt_counter {int allow_reset; int untouched;}; void cmt_counter_allow_reset(struct cmt_counter *counter) { if (counter->allow_reset) {return;} counter->allow_reset=1; }",
            ..Default::default()
        },
        &profile.pin_for("cmetrics").expect("pinned").git_commit,
        &profile,
        &["cmetrics"],
        &[],
        include_str!(
            "../../../providers/quirin-provider-shared/contracts/library/source_projection.qv"
        ),
    )
    .expect("the CMetrics unit source imports");
    let ChunkSourceResult::Summary(summary) = imports.remove(0) else {
        panic!("missing unit-result import")
    };

    let v1 = Fixture::new("v1");
    v1.package("qcore.boolean_field_contract.v1");
    let registry = SourceContractRegistry::load(v1.config()).expect("v1 packages load");
    match registry.verify(&summary, "cmt_counter.c") {
        Err(SourceContractError::Configuration(reason)) => assert_eq!(
            reason,
            "unit-result source requires Boolean witness checker v2"
        ),
        other => panic!("the v1 checker must be refused at the gate: {other:?}"),
    }

    let v2 = Fixture::new("v2");
    v2.package("qcore.boolean_field_contract.v2");
    let registry = SourceContractRegistry::load(v2.config()).expect("v2 packages load");
    match registry.verify(&summary, "cmt_counter.c") {
        Err(SourceContractError::Admission { .. }) => {}
        other => panic!("the v2 checker passes the gate and reaches dispatch: {other:?}"),
    }
}
