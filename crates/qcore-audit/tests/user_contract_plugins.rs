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

//! Card W45-USER-CONTRACT-PLUGINS, end to end: a user contract crate outside
//! the repository on a user load path that extends the shipped one, a checker
//! plugin attached to its contracts running as a real process package, and
//! the four-value verdict through `quirin-audit contracts`.
//!
//! The user crate is the SDK's example (`providers/quirin-provider-plugin/
//! tests/fixtures/example-user-crate/quirin-provider-acme`), copied into a
//! scratch tree with the audited C (`tests/fixtures/user_plugins/`). The
//! checker is a shell package that answers a response frame the test
//! computes; its manifest template follows an `exit`, so it is bound to the
//! executable exactly as a built provider's is. Every scenario reads what the
//! command line wrote; the certified scenario runs the library route with a
//! small test double of a trusted-core witness checker, because the command
//! line has none.

// The checker fixtures execute /bin/sh scripts and require Unix permissions.
#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use ed25519_dalek::{Signer, SigningKey};
use qcore_audit::no_build::{AssumedConfiguration, NoBuildAudit, select_units};
use qcore_audit::providers::{ContractInput, SelectionSource, resolve_providers};
use qcore_audit::user_plugins::{PluginCheckers, checker_request, checker_task};
use qcore_contract::load_path_manifest::load_contract_load_path_manifest;
use qcore_schemas::verdict::Verdict;
use qcore_verifier_host::*;
use serde_json::{Value, json};

// The checker executable is written by a separate process, so a sibling
// test's concurrent spawn cannot make its `execve` fail with `ETXTBSY`
// (`tests/support/process_fixture.rs`). Data files stay `fs::write`.
#[path = "../../../tests/support/process_fixture.rs"]
mod process_fixture;
use process_fixture::write_executable;

// Card W48-PLUGIN-VERDICT-PRESERVATION: the same plugins traced through the
// configured route, its checkpoints and their composition (in this binary so
// it shares its exclusive slot).
#[path = "plugin_verdict_preservation/checker_route.rs"]
mod checker_route;

static NEXT: AtomicUsize = AtomicUsize::new(0);
const PLUGIN: &str = "acme.pool_check";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("QCORE_CLANG").is_none(),
        "explicit QCORE_CLANG is invalid"
    );
    eprintln!("skipping Clang-dependent user-contract plugin test");
    false
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::write(&target, fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

/// Copy the SDK's example user crate (`quirin-provider-acme`) to `to`.
fn copy_example_user_crate(to: &Path) {
    copy_tree(
        &repository().join("providers/quirin-provider-plugin/tests/fixtures/example-user-crate"),
        to,
    );
    let dir = to.join("quirin-provider-acme");
    fs::rename(dir.join("Cargo.toml.tmpl"), dir.join("Cargo.toml")).unwrap();
}

/// What the checker package does.
enum Checker {
    /// Answer with this proposal (computed against the core's own task).
    Answer(ProposedVerdict, bool),
    /// Sleep past its declared deadline.
    Sleep,
    /// Exit unsuccessfully without answering.
    Crash,
}

struct Tree(PathBuf);

impl Tree {
    /// `src/` (the audited C), `user/quirin-provider-acme/` (the SDK's example
    /// crate) and `user/user-load-path.json`, extending the shipped load path.
    fn new(checkers: bool) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-user-plugins-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy_tree(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/user_plugins/src"),
            &root.join("src"),
        );
        copy_example_user_crate(&root.join("user"));
        let tree = Self(root);
        succeeded(&tree.write_load_path(checkers, &[]));
        tree
    }

    /// The user load path `quirin-plugin load-path` writes for the example
    /// crate, with or without its checker binding, and extra overrides.
    /// Returns `quirin-audit plugin views --write`'s output.
    fn write_load_path(&self, checkers: bool, overrides: &[Value]) -> Output {
        self.write_load_path_binding(checkers, overrides, &["acme_pool_get", "acme_pool_put"])
    }

    /// [`Self::write_load_path`] with the checker bound to `functions`.
    fn write_load_path_binding(
        &self,
        checkers: bool,
        overrides: &[Value],
        functions: &[&str],
    ) -> Output {
        let crate_root = self.0.join("user/quirin-provider-acme");
        let mut modules = Vec::new();
        for entry in fs::read_dir(crate_root.join("contracts/acme")).unwrap() {
            modules.push(format!(
                "acme/{}",
                entry.unwrap().file_name().to_string_lossy()
            ));
        }
        modules.sort();
        let load_path = json!({
            "schema_version": 1,
            "extends": repository().join("providers/contract-load-path.json"),
            "crates": [{
                "name": "quirin-provider-acme", "namespace": "acme", "version": "0.1.0",
                "contracts": "quirin-provider-acme/contracts", "dependencies": [],
                "modules": modules, "published": {},
            }],
            "overrides": overrides,
            "checkers": if checkers {
                json!([{"crate": "quirin-provider-acme", "module": "acme/pool.qv",
                        "functions": functions,
                        "package": "quirin-provider-acme/checkers/pool-check"}])
            } else {
                json!([])
            },
        });
        fs::create_dir_all(crate_root.join("checkers/pool-check")).unwrap();
        fs::write(
            self.load_path(),
            serde_json::to_vec_pretty(&load_path).unwrap(),
        )
        .unwrap();
        self.quirin(&[
            "plugin",
            "views",
            "--load-path",
            "user/user-load-path.json",
            "--write",
        ])
    }

    fn load_path(&self) -> PathBuf {
        self.0.join("user/user-load-path.json")
    }

    fn package(&self) -> PathBuf {
        self.0.join("user/quirin-provider-acme/checkers/pool-check")
    }

    /// Install the checker package, answering as `checker` says.
    fn install(&self, checker: &Checker) {
        let package = self.package();
        let _ = fs::remove_dir_all(&package);
        fs::create_dir_all(&package).unwrap();
        let mut template = manifest();
        let body = match checker {
            Checker::Answer(..) => {
                r#"while IFS= read -r line; do :; done
IFS= read -r answer < response.bin
printf "$answer""#
            }
            Checker::Sleep => {
                template.limits.timeout_ms = 300;
                "/bin/cat > /dev/null\nsleep 5"
            }
            Checker::Crash => "/bin/cat > /dev/null\nexit 3",
        };
        let mut bytes = format!("#!/bin/sh\n{body}\nexit $?\n").into_bytes();
        bytes.extend(envelope(&serde_json::to_string(&template).unwrap()).into_bytes());
        bytes.push(b'\n');
        let executable = package.join("check.sh");
        write_executable(&executable, &bytes);
        let mut installed = template;
        installed.package_digest = sha256_hex(&bytes);
        fs::write(
            package.join("verifier-plugin.json"),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
        // The answer is data beside the executable, outside its digest, so
        // evidence can bind the installed package's real identity.
        if let Checker::Answer(verdict, evidence) = checker {
            let manifest = load_contract_load_path_manifest(&self.load_path()).unwrap();
            let task = checker_task(&manifest.extension.unwrap().checkers[0]);
            let request = checker_request(&installed.plugin_id, &task);
            let response = VerificationResponseV2 {
                protocol_version: request.protocol_version,
                request_id: request.request_id.clone(),
                plugin_id: request.plugin_id.clone(),
                verdict: *verdict,
                // Card OPENSSL-PROVIDER-PLUGIN: the plugin's own reason, which
                // the sidecar must keep (W48-PLUGIN-VERDICT-PRESERVATION).
                diagnostics: vec![PluginDiagnostic {
                    code: format!("{PLUGIN}.note"),
                    message: "both pool functions checked against the pool header".into(),
                    fact_id: None,
                }],
                evidence: evidence.then(|| proposal(&request, &installed)),
                taint: Default::default(),
            };
            self.write_response(&response);
        }
    }

    // Use only shell builtins. Admitted processes cannot launch a child,
    // and binary protocol frames can contain NUL bytes.
    fn write_response(&self, response: &VerificationResponseV2) {
        use std::fmt::Write;
        let mut octal = String::new();
        for byte in encode_protocol_frame(response, DEFAULT_MAX_FRAME_BYTES).unwrap() {
            write!(&mut octal, "\\{byte:03o}").unwrap();
        }
        fs::write(self.package().join("response.bin"), format!("{octal}\n")).unwrap();
    }

    fn quirin(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn audit(&self, report: &str) -> Output {
        self.quirin(&[
            "contracts",
            "--source-root",
            "src",
            "--load-path",
            "user/user-load-path.json",
            "--provider",
            "quirin-provider-acme",
            "--report",
            report,
        ])
    }

    fn read(&self, path: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(path)).unwrap()).unwrap()
    }

    fn unit<'a>(report: &'a Value, file: &str) -> &'a Value {
        report["units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|unit| unit["file"] == file)
            .unwrap()
    }

    fn status(unit: &Value, function: &str) -> String {
        unit["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["function"] == function)
            .unwrap()["status"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn settings_preview_preserves_dependencies_and_extension_metadata_without_installing() {
    let tree = Tree::new(false);
    let dir = tree.0.join("user/quirin-provider-acme");
    let cargo = dir.join("Cargo.toml");
    let mut text = fs::read_to_string(&cargo).unwrap();
    text.push_str(
        "\nquirin-provider-plugin.workspace = true\nquirin-provider-shared.workspace = true\n",
    );
    fs::write(cargo, text).unwrap();
    let path = dir.join("quirin-provider-settings.json");
    let args = [
        "plugin",
        "sync",
        "--crate-dir",
        "user/quirin-provider-acme",
        "--provider-class",
        "repository_provider",
        "--stdout",
    ];
    let output = tree.quirin(&args);
    succeeded(&output);
    assert!(!path.exists());
    let mut rendered: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        rendered["crate"]["dependencies"],
        json!(["quirin-provider-shared"])
    );
    assert_eq!(rendered["checkers"][0]["package"], "checkers/pool-check");
    rendered["extension_elements"] = json!([{
        "name": "acme.pool", "description": "pool operations",
        "taint": ["plugin_extension_no_lean_proof"]
    }]);
    let before = serde_json::to_vec(&rendered).unwrap();
    fs::write(&path, &before).unwrap();
    let preview = tree.quirin(&args);
    succeeded(&preview);
    assert_eq!(
        serde_json::from_slice::<Value>(&preview.stdout).unwrap(),
        rendered
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    rendered["provider_class"] = json!("third_party_user");
    fs::write(&path, rendered.to_string()).unwrap();
    let refused = tree.quirin(&args);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("different schema, class or owner"));
}

fn manifest() -> PluginManifest {
    PluginManifest {
        plugin_id: PluginId::new(PLUGIN).unwrap(),
        package_version: "0.1.0".into(),
        protocol_versions: BTreeSet::from([PLUGIN_PROTOCOL_VERSION]),
        evidence_versions: BTreeSet::from([PLUGIN_EVIDENCE_VERSION_V2]),
        entrypoint: PluginEntrypoint::Executable {
            path: "check.sh".into(),
        },
        package_digest: "0".repeat(64),
        targets: vec![SupportedTarget {
            library: "acme".into(),
            revisions: BTreeSet::from(["*".into()]),
            profiles: BTreeSet::from(["user-contract".into()]),
            dialects: BTreeSet::from(["qcore-resource-v1".into()]),
            platforms: BTreeSet::from(["*".into()]),
            backends: BTreeSet::from(["quirin-audit".into()]),
        }],
        capabilities: BTreeSet::from([VerifierCapability::ResourceContracts]),
        required_foreign_summaries: BTreeSet::new(),
        required_observation_hooks: BTreeSet::new(),
        filesystem_inputs: BTreeSet::new(),
        network_access: false,
        limits: PluginLimits::default(),
        trust_class: PluginTrustClass::ThirdParty,
        certificate_checker: "acme.pool_check.replay".into(),
        lean_theorem_family: "QCore.VerdictSemigroup".into(),
    }
}

/// Evidence observing both bound functions, bound to the request's task.
fn proposal(request: &VerificationRequestV2, template: &PluginManifest) -> ProposedEvidenceV2 {
    ProposedEvidenceV2 {
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        unit: request.unit.clone(),
        capability: request.capability,
        coverage: request
            .obligations
            .iter()
            .map(|obligation| obligation.obligation_id.clone())
            .collect(),
        assumptions_used: request.assumptions.clone(),
        reproducibility: Reproducibility {
            provider_version: template.package_version.clone(),
            package_digest: template.package_digest.clone(),
            deterministic: true,
        },
        witness: SemanticWitness::ContractObservation(ContractObservationWitness {
            task_digest: request.task_digest.clone(),
            runs: vec![ObservedRun {
                run_id: "run".into(),
                binding: NativeRunBinding {
                    emitted_source_digest: "a".repeat(64),
                    executable_digest: "b".repeat(64),
                    compiler_invocation: "cc pool.c".into(),
                    exit_status: 0,
                    seed_or_input: "fixture".into(),
                    profile: "default".into(),
                    instrumentation_version: "v1".into(),
                },
                observations: ["acme_pool_get", "acme_pool_put"]
                    .into_iter()
                    .map(|function| ContractObservationRecord {
                        function: function.into(),
                        hook: function.into(),
                        values: BTreeMap::from([("ok".into(), 1)]),
                    })
                    .collect(),
            }],
        }),
    }
}

/// Every analysed unit's status is the fold of its function statuses joined
/// with its own (the callee chain roll-up).
fn assert_rollup(report: &Value) {
    for unit in report["units"].as_array().unwrap() {
        let Ok(status) = unit["status"]
            .as_str()
            .unwrap_or_default()
            .parse::<Verdict>()
        else {
            continue;
        };
        let functions = Verdict::fold(
            unit["functions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["status"].as_str().unwrap().parse::<Verdict>().unwrap()),
        );
        assert!(status >= functions, "{unit}");
        if unit["reason"].is_null() || unit["reason_code"] == "plugin-claim-uncertified" {
            assert_eq!(status, functions, "{unit}");
        }
    }
}

#[test]
fn without_a_checker_the_user_contracts_audit_as_any_contracts_do() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(false);
    succeeded(&tree.audit("r.json"));
    let report = tree.read("r.json");
    let unit = Tree::unit(&report, "pool_user.c");
    assert_eq!(unit["status"], "Safe");
    assert_eq!(Tree::status(unit, "use_pool"), "Safe");
    let sidecar = tree.read("r.contracts.json");
    let user = &sidecar["provider_selection"]["user_load_path"];
    assert_eq!(user["user_crates"], json!(["quirin-provider-acme"]));
    assert_eq!(user["overrides_applied"], json!([]));
    assert!(sidecar.get("plugin_checks").is_none());
    assert_rollup(&report);
}

#[test]
fn an_uncertified_safe_claim_is_pending_and_the_chain_folds() {
    if !clang_available() {
        return;
    }
    for evidence in [false, true] {
        let tree = Tree::new(true);
        tree.install(&Checker::Answer(ProposedVerdict::Safe, evidence));
        let output = tree.audit("r.json");
        succeeded(&output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("checker plugins: 1 binding(s): 0 Safe / 1 Pending / 0 Unknown"),
            "{stdout}"
        );
        let sidecar = tree.read("r.contracts.json");
        let binding = &sidecar["plugin_checks"]["bindings"][0];
        assert_eq!(binding["claim"], "uncertified-safe");
        assert_eq!(binding["code"], if evidence { "QP016" } else { "QP008" });
        assert_eq!(binding["verdict"], "Pending");
        assert_eq!(binding["reasons"][0]["code"], "plugin-claim-uncertified");
        // Card OPENSSL-PROVIDER-PLUGIN, on W48-PLUGIN-VERDICT-PRESERVATION's
        // record: what the plugin itself said is kept beside the
        // classification.
        assert_eq!(binding["answer"]["proposed"], "Safe");
        assert_eq!(
            binding["answer"]["reasons"][0]["detail"],
            "both pool functions checked against the pool header"
        );
        let report = tree.read("r.json");
        let unit = Tree::unit(&report, "pool_user.c");
        assert_eq!(Tree::status(unit, "use_pool"), "Pending");
        assert_eq!(Tree::status(unit, "no_pool"), "Safe");
        assert_eq!(unit["status"], "Pending");
        assert_eq!(unit["reason_code"], "plugin-claim-uncertified");
        let links = &unit["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["function"] == "use_pool")
            .unwrap()["plugin_links"];
        assert_eq!(links.as_array().unwrap().len(), 2, "{links}");
        assert_eq!(links[0]["plugin"], PLUGIN);
        // The composed row keeps the binding's own answer.
        assert_eq!(links[0]["answer"], binding["answer"]);
        // A unit that applies no bound contract is untouched.
        let other = Tree::unit(&report, "plain.c");
        assert_eq!(other["status"], "Safe");
        assert!(other["functions"][0].get("plugin_links").is_none());
        assert_rollup(&report);
    }
}

#[test]
fn an_uncertified_unsafe_claim_is_pending_and_never_unsafe() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(true);
    tree.install(&Checker::Answer(ProposedVerdict::Unsafe, false));
    succeeded(&tree.audit("r.json"));
    let binding = &tree.read("r.contracts.json")["plugin_checks"]["bindings"][0];
    assert_eq!(binding["claim"], "unvalidated-unsafe");
    assert_eq!(binding["verdict"], "Pending");
    assert_eq!(binding["answer"]["proposed"], "Unsafe");
    assert_eq!(binding["answer"]["reasons"].as_array().unwrap().len(), 1);
    let report = tree.read("r.json");
    let unit = Tree::unit(&report, "pool_user.c");
    assert_eq!(Tree::status(unit, "use_pool"), "Pending");
    assert_eq!(unit["status"], "Pending");
    assert_rollup(&report);
}

#[test]
fn a_timeout_or_a_crash_is_unknown() {
    if !clang_available() {
        return;
    }
    for checker in [Checker::Sleep, Checker::Crash] {
        let tree = Tree::new(true);
        tree.install(&checker);
        succeeded(&tree.audit("r.json"));
        let binding = &tree.read("r.contracts.json")["plugin_checks"]["bindings"][0];
        assert_eq!(binding["claim"], "failure");
        assert_eq!(binding["code"], "QP006");
        assert_eq!(binding["verdict"], "Unknown");
        // No answer reached the host, so none is recorded.
        assert!(binding.get("proposed").is_none());
        let report = tree.read("r.json");
        let unit = Tree::unit(&report, "pool_user.c");
        assert_eq!(Tree::status(unit, "use_pool"), "Unknown");
        assert_eq!(unit["status"], "Unknown");
        assert_eq!(unit["reason_code"], "provider-failure");
        assert_rollup(&report);
    }
    // A package that does not verify is a failure too, and never runs.
    let tree = Tree::new(true);
    tree.install(&Checker::Crash);
    write_executable(&tree.package().join("check.sh"), b"#!/bin/sh\nexit 0\n");
    succeeded(&tree.audit("r.json"));
    let binding = &tree.read("r.contracts.json")["plugin_checks"]["bindings"][0];
    assert_eq!(binding["code"], "package");
    assert_eq!(binding["verdict"], "Unknown");
}

/// A test double of a trusted-core witness checker: it discharges exactly the
/// obligations whose function the witness observed, decided against the
/// core's own obligation list.
struct Replay;

impl WitnessChecker for Replay {
    fn capability(&self) -> VerifierCapability {
        VerifierCapability::ResourceContracts
    }

    fn check(
        &self,
        task: &VerificationTask,
        witness: &SemanticWitness,
    ) -> Result<BTreeSet<String>, String> {
        let SemanticWitness::ContractObservation(witness) = witness else {
            return Err("not an observation witness".into());
        };
        let observed: BTreeSet<&str> = witness
            .runs
            .iter()
            .flat_map(|run| run.observations.iter().map(|o| o.function.as_str()))
            .collect();
        Ok(task
            .obligations
            .iter()
            .filter(|obligation| {
                matches!(&obligation.subject, ObligationSubject::Function { symbol, .. }
                    if observed.contains(symbol.as_str()))
            })
            .map(|obligation| obligation.obligation_id.clone())
            .collect())
    }
}

#[test]
fn a_certified_safe_claim_is_accepted() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(true);
    // The same package and answer the command line reads as `Pending` (QP016:
    // it has no trusted checker); here the library route supplies one.
    tree.install(&Checker::Answer(ProposedVerdict::Safe, true));
    let resolved = resolve_providers(
        &tree.load_path(),
        &["quirin-provider-acme".to_owned()],
        false,
        SelectionSource::CommandLine,
    )
    .unwrap();
    let input = ContractInput::providers(&resolved, None);
    let root = tree.0.join("src");
    let (units, selection) = select_units(&root, &[]).unwrap();
    let assumed = AssumedConfiguration::new(None, Vec::new(), Vec::new()).unwrap();
    let mut audit = NoBuildAudit::with_plugin_checkers(
        &root,
        &selection,
        &input,
        assumed,
        PluginCheckers {
            witness: Some(&Replay),
            counterexample: None,
        },
    )
    .unwrap();
    for unit in &units {
        let outcome = audit.evaluate(unit);
        audit.absorb(outcome.result.unwrap()).unwrap();
    }
    let report_path = tree.0.join("certified.json");
    audit.finish(Some(&report_path)).unwrap();
    let sidecar = tree.read("certified.contracts.json");
    let binding = &sidecar["plugin_checks"]["bindings"][0];
    assert_eq!(binding["claim"], "certified-safe", "{binding}");
    assert_eq!(binding["verdict"], "Safe");
    let report = tree.read("certified.json");
    let unit = Tree::unit(&report, "pool_user.c");
    assert_eq!(Tree::status(unit, "use_pool"), "Safe");
    assert_eq!(unit["status"], "Safe");
    assert_rollup(&report);
}

#[test]
fn a_user_contract_colliding_with_a_shipped_one_is_refused_unless_overridden() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(false);
    fs::write(
        tree.0
            .join("user/quirin-provider-acme/contracts/acme/alloc.qcore"),
        "module contract;\n\nextern fn malloc(size: usize) -> ptr<mut, u8>\ncontract {\n    \
         requires resource_contract_v1;\n    requires resource_revision(flexible);\n    \
         ensures normal resource_borrowed(size);\n    \
         ensures normal resource_return_owned(nullable);\n};\n",
    )
    .unwrap();
    let collision = "user contract `malloc` in `quirin-provider-acme:acme/alloc.qcore` collides \
                     with the shipped contract in `quirin-provider-libc:libc/memory.qv`";
    // Even the view refuses to form while the collision stands.
    let refused = tree.write_load_path(false, &[]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains(collision));
    let override_record = json!({"function": "malloc", "crate": "quirin-provider-acme",
                                 "shipped_crate": "quirin-provider-libc",
                                 "reason": "our allocator wrapper replaces malloc in this build"});
    succeeded(&tree.write_load_path(false, std::slice::from_ref(&override_record)));
    succeeded(&tree.audit("r.json"));
    let applied =
        &tree.read("r.contracts.json")["provider_selection"]["user_load_path"]["overrides_applied"];
    assert_eq!(applied.as_array().unwrap().len(), 1, "{applied}");
    assert_eq!(applied[0]["function"], "malloc");
    assert_eq!(applied[0]["shipped_crate"], "quirin-provider-libc");
    assert_eq!(applied[0]["shipped_module"], "libc/memory.qv");
    let manifest = tree.0.join("user/collision.json");
    fs::write(
        &manifest,
        json!({"schema_version":2,"load_path":"user-load-path.json",
        "modules":["quirin-provider-acme:acme/alloc.qcore"]})
        .to_string(),
    )
    .unwrap();
    let input = ContractInput::manifest(&manifest).unwrap();
    assert_eq!(
        &input.provider_record().unwrap()["user_load_path"]["overrides_applied"],
        applied
    );
    // Without the override the audit refuses, whatever the view says.
    let text = fs::read_to_string(tree.load_path()).unwrap();
    let mut without: Value = serde_json::from_str(&text).unwrap();
    without["overrides"] = json!([]);
    fs::write(
        tree.load_path(),
        serde_json::to_vec_pretty(&without).unwrap(),
    )
    .unwrap();
    assert!(
        ContractInput::manifest(&manifest)
            .unwrap_err()
            .contains(collision)
    );
    assert!(input.load().is_err());
    let refused = tree.audit("r1.json");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains(collision));
    // A user crate may not take a shipped crate's name.
    fs::write(
        tree.load_path(),
        text.replace("\"quirin-provider-acme\"", "\"quirin-provider-libc\""),
    )
    .unwrap();
    assert!(!tree.audit("r2.json").status.success());
}

#[test]
fn a_user_lock_mismatch_is_pending() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(false);
    fs::write(
        tree.0
            .join("user/quirin-provider-acme/contracts/acme/queue.qcore"),
        "module contract;\n\n// Pinned (the default): in force only where the audited source \
         matches its lock.\nextern fn acme_queue_take(item: ptr<mut, u8>) -> unit\ncontract {\n    \
         requires resource_contract_v1;\n    ensures normal resource_released(item, nonnull);\n    \
         ensures normal resource_return_none();\n};\n",
    )
    .unwrap();
    succeeded(&tree.write_load_path(false, &[]));
    // `pin` writes the user crate's lock only; the shipped locks are untouched.
    let pin = tree.quirin(&[
        "pin",
        "--load-path",
        "user/user-load-path.json",
        "--source-root",
        "src",
    ]);
    succeeded(&pin);
    assert!(
        tree.0
            .join("user/quirin-provider-acme/contracts.lock")
            .is_file()
    );
    succeeded(&tree.audit("before.json"));
    let before = tree.read("before.json");
    assert_eq!(
        Tree::status(Tree::unit(&before, "queue_user.c"), "use_queue"),
        "Safe"
    );
    // The reviewed body changes: the pin is out of force and its caller is
    // Pending, which a re-pin after review resolves.
    let body = tree.0.join("src/queue.c");
    let text = fs::read_to_string(&body).unwrap();
    fs::write(
        &body,
        text.replace("acme_pool_put(item);", "acme_pool_put(item); ;"),
    )
    .unwrap();
    succeeded(&tree.audit("after.json"));
    let after = tree.read("after.json");
    let unit = Tree::unit(&after, "queue_user.c");
    assert_eq!(Tree::status(unit, "use_queue"), "Pending");
    assert_eq!(unit["status"], "Pending");
    assert_eq!(unit["reason_code"], "contract-pin-mismatch");
    let compare = tree.quirin(&[
        "compare",
        "--before",
        "before.json",
        "--after",
        "after.json",
        "--output",
        "compare.json",
    ]);
    succeeded(&compare);
    let report = tree.read("compare.json");
    assert_eq!(report["counts"]["coverage_lost"], 1);
    assert_eq!(
        report["verdict_moves"]["coverage_lost"][0]["after"],
        "Pending"
    );
    assert_eq!(report["verdicts"]["after"]["functions"]["Pending"], 1);
    assert_eq!(report["verdicts"]["before"]["functions"]["Pending"], 0);
    assert_rollup(&after);
}

/// Card OPENSSL-PROVIDER-REMAINING-CALLEES: a bound contract applied by a
/// call the analysis admits without a `ContractCall` node (a scalar
/// `return f();`) still joins its binding's verdict. Before the card such a
/// row was published `Safe` over an uncertified claim; it is `Pending`, and
/// the same call through a local keeps its link.
#[test]
fn a_bound_contract_applied_in_a_return_expression_joins_its_binding() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(true);
    let module = tree
        .0
        .join("user/quirin-provider-acme/contracts/acme/pool.qv");
    let mut text = fs::read_to_string(&module).unwrap();
    text.push_str(
        "\nextern fn acme_pool_size() -> i32\ncontract {\n    requires resource_contract_v1;\n    \
         requires resource_revision(flexible);\n    ensures normal resource_return_none();\n};\n",
    );
    fs::write(&module, text).unwrap();
    fs::write(
        tree.0.join("src/size_user.c"),
        "int acme_pool_size(void);\n\
         int size_returned(void) {\n    return acme_pool_size();\n}\n\
         int size_stored(void) {\n    int n = acme_pool_size();\n    return n;\n}\n",
    )
    .unwrap();
    succeeded(&tree.write_load_path_binding(
        true,
        &[],
        &["acme_pool_get", "acme_pool_put", "acme_pool_size"],
    ));
    tree.install(&Checker::Answer(ProposedVerdict::Safe, false));
    succeeded(&tree.audit("r.json"));
    let report = tree.read("r.json");
    let unit = Tree::unit(&report, "size_user.c");
    for function in ["size_returned", "size_stored"] {
        let row = unit["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["function"] == function)
            .unwrap();
        assert_eq!(
            row["contract_dependencies"]["declarations"],
            json!(["acme_pool_size"])
        );
        assert_eq!(row["status"], "Pending", "{row}");
        assert_eq!(row["host_status"], "Safe", "{row}");
        let links = row["plugin_links"].as_array().unwrap();
        assert_eq!(links.len(), 1, "{row}");
        assert_eq!(links[0]["callee"], "acme_pool_size");
        assert_eq!(links[0]["verdict"], "Pending");
    }
    assert_eq!(unit["status"], "Pending");
    assert_eq!(unit["reason_code"], "plugin-claim-uncertified");
    assert_eq!(unit["host_verdict"]["status"], "Safe");
    assert_rollup(&report);
}

/// Card W45-PLUGIN-LINK-CFG-PREMISE: a bound contract applied through a
/// non-`ContractCall` lowering route (`ElementRelease` in a counted loop,
/// `acme_elem_free(arr[i])`) is recorded in `LegacyFunctionSummary::applied_contracts`
/// and linked by `user_plugins::fold_unit`, raising the function from `Safe`
/// to `Pending` over an uncertified claim.
#[test]
fn a_bound_contract_applied_via_element_release_joins_its_binding() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new(true);
    let module = tree
        .0
        .join("user/quirin-provider-acme/contracts/acme/pool.qv");
    let mut text = fs::read_to_string(&module).unwrap();
    text.push_str(
        "\nextern fn acme_elem_alloc(n: usize) -> ptr<mut, u8>\ncontract {\n    \
         requires resource_contract_v1;\n    requires resource_revision(flexible);\n    \
         ensures normal resource_borrowed(n);\n    \
         ensures normal resource_return_owned(nonnull);\n};\n\
         extern fn acme_elem_free(item: ptr<mut, u8>) -> unit\ncontract {\n    \
         requires resource_contract_v1;\n    requires resource_revision(flexible);\n    \
         ensures normal resource_released(item, nullable);\n    \
         ensures normal resource_return_none();\n};\n",
    );
    fs::write(&module, text).unwrap();
    // __SIZE_TYPE__ keeps size_t identical across LP64 (Linux) and LLP64 (Windows).
    fs::write(
        tree.0.join("src/elem_user.c"),
        "typedef __SIZE_TYPE__ size_t;\n\
         void *acme_pool_get(void);\n\
         void acme_pool_put(void *item);\n\
         void *acme_elem_alloc(size_t n);\n\
         void acme_elem_free(void *item);\n\
         void drain_elements(size_t n) {\n\
             void **arr = acme_pool_get();\n\
             if (!arr) return;\n\
             size_t i;\n\
             for (i = 0; i < n; i++) {\n\
                 arr[i] = acme_elem_alloc(n);\n\
             }\n\
             for (i = 0; i < n; i++) {\n\
                 acme_elem_free(arr[i]);\n\
             }\n\
             acme_pool_put(arr);\n\
         }\n",
    )
    .unwrap();
    succeeded(&tree.write_load_path_binding(
        true,
        &[],
        &[
            "acme_pool_get",
            "acme_pool_put",
            "acme_elem_alloc",
            "acme_elem_free",
        ],
    ));
    tree.install(&Checker::Answer(ProposedVerdict::Safe, false));
    succeeded(&tree.audit("r.json"));
    let report = tree.read("r.json");
    let unit = Tree::unit(&report, "elem_user.c");
    let row = unit["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["function"] == "drain_elements")
        .unwrap();
    assert_eq!(row["status"], "Pending", "{row}");
    assert_eq!(row["host_status"], "Safe", "{row}");
    let linked: Vec<&str> = row["plugin_links"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["callee"].as_str())
        .collect();
    assert!(
        linked.contains(&"acme_elem_free"),
        "expected ElementRelease callee `acme_elem_free` in plugin_links: {row}"
    );
    assert!(
        linked.contains(&"acme_elem_alloc"),
        "expected ElementStore inner callee `acme_elem_alloc` in plugin_links: {row}"
    );
    assert_eq!(unit["status"], "Pending");
    assert_eq!(unit["reason_code"], "plugin-claim-uncertified");
    assert_eq!(unit["host_verdict"]["status"], "Safe");
    assert_rollup(&report);
}

const SETTINGS: &str = "quirin-provider-acme/quirin-provider-settings.json";

// Fixed, public test seeds only. The catalog gets the independent public
// key and the publisher signs precisely the bytes produced by the CLI.
const ACME: u8 = 11;
const BETA: u8 = 23;

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for byte in bytes {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn public_key(seed: u8) -> String {
    hex(SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .as_bytes())
}

fn publisher_key(name: &str, seed: u8) -> Value {
    json!({"crate":name,"ed25519":public_key(seed)})
}

fn preview_admission(tree: &Tree) -> Output {
    preview_settings(tree, SETTINGS, ACME)
}

fn preview_settings(tree: &Tree, settings: &str, seed: u8) -> Output {
    let payload = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(tree.0.join("user"))
        .args(["plugin", "signing-payload", "--settings", settings])
        .output()
        .unwrap();
    if !payload.status.success() {
        return payload;
    }
    let signature = SigningKey::from_bytes(&[seed; 32]).sign(&payload.stdout);
    review_with_signature(
        tree,
        settings,
        &public_key(seed),
        &hex(&signature.to_bytes()),
    )
}

fn review_with_signature(tree: &Tree, settings: &str, key: &str, signature: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(tree.0.join("user"))
        .args([
            "plugin",
            "admission",
            "--settings",
            settings,
            "--reason",
            "reviewed pool release",
            "--publisher-key",
            key,
            "--signature",
            signature,
        ])
        .output()
        .unwrap()
}

const NATIVE_ISOLATION: bool = cfg!(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
));

fn uncertified_admission() -> &'static str {
    if NATIVE_ISOLATION {
        "Pending"
    } else {
        "Unknown"
    }
}

#[path = "user_contract_plugins/body_replay.rs"]
mod body_replay;

fn reviewed_tree() -> (Tree, Value) {
    reviewed_module(None)
}

fn reviewed_module(declarations: Option<&str>) -> (Tree, Value) {
    let tree = Tree::new(true);
    if let Some(module) = declarations {
        fs::write(
            tree.0
                .join("user/quirin-provider-acme/contracts/acme/pool.qv"),
            module,
        )
        .unwrap();
    }
    tree.install(&Checker::Answer(ProposedVerdict::Safe, true));
    succeeded(&tree.quirin(&[
        "plugin",
        "sync",
        "--crate-dir",
        "user/quirin-provider-acme",
        "--provider-class",
        "third_party_user",
    ]));
    let before = fs::read(tree.load_path()).unwrap();
    let output = preview_admission(&tree);
    succeeded(&output);
    assert_eq!(before, fs::read(tree.load_path()).unwrap());
    let admission: Value = serde_json::from_slice(&output.stdout).unwrap();
    let catalog = json!({
        "schema_version": 1,
        "extends": repository().join("providers/contract-load-path.json"),
        "publisher_keys": [publisher_key("quirin-provider-acme", ACME)],
        "includes": [admission],
    });
    fs::write(tree.load_path(), catalog.to_string()).unwrap();
    (tree, catalog)
}

#[test]
fn reviewed_external_provider_runs_through_selection_and_manifest_only_with_its_checker() {
    use qcore_contract::contract_loader::{
        PublishedModuleRef, load_published_resource_contracts, load_resource_contract_manifest,
    };
    if !clang_available() {
        return;
    }
    let (tree, catalog) = reviewed_tree();
    let manifest = tree.0.join("user/manifest.json");
    let reference = "quirin-provider-acme:acme/pool.qv";
    fs::write(
        &manifest,
        json!({"schema_version":2,"load_path":"user-load-path.json",
        "modules":[reference]})
        .to_string(),
    )
    .unwrap();
    let loaded = load_contract_load_path_manifest(&tree.load_path()).unwrap();
    let extension = loaded.extension.as_ref().unwrap();
    assert_eq!(extension.admissions.len(), 1);
    assert_eq!(
        extension.checkers[0].approved.as_ref().unwrap().plugin_id,
        PLUGIN
    );
    assert_eq!(loaded.taint.codes(), "OU");
    assert!(
        load_resource_contract_manifest(&manifest)
            .unwrap_err()
            .contains("checker-bindings-not-run")
    );
    assert!(
        load_published_resource_contracts(
            &loaded.load_path,
            &[PublishedModuleRef::new(
                "quirin-provider-acme",
                "acme/pool.qv"
            )]
        )
        .is_err()
    );
    assert!(ContractInput::manifest(&manifest).unwrap().load().is_err());
    succeeded(&tree.quirin(&["plugin", "views", "--load-path", "user/user-load-path.json"]));
    succeeded(&tree.audit("provider.json"));
    succeeded(&tree.quirin(&[
        "contracts",
        "--source-root",
        "src",
        "--contract-manifest",
        "user/manifest.json",
        "--report",
        "manifest.json",
    ]));
    for name in ["provider", "manifest"] {
        let sidecar = tree.read(&format!("{name}.contracts.json"));
        assert_eq!(
            sidecar["provider_selection"]["user_load_path"]["admissions"]["quirin-provider-acme"],
            catalog["includes"][0]
        );
        let binding = &sidecar["plugin_checks"]["bindings"][0];
        assert_eq!(binding["execution_profile"], "linux-admitted-v1");
        assert_eq!(binding["publisher"], catalog["includes"][0]["publisher"]);
        if NATIVE_ISOLATION {
            assert_eq!(binding["isolation"]["outcome"], "completed", "{binding}");
            assert_eq!(binding["isolation"]["filesystem"], "landlock");
            assert!(
                binding["isolation"]["network"]
                    .as_str()
                    .unwrap()
                    .contains("seccomp")
            );
        } else {
            assert_eq!(binding["isolation"]["outcome"], "refused-by-profile");
            assert!(binding["isolation"]["filesystem"].is_null());
        }
        assert_eq!(binding["verdict"], uncertified_admission(), "{binding}");
        assert_eq!(
            binding["taint"],
            json!(["out_of_tree_provider", "unpinned_contract"])
        );
        let report = tree.read(&format!("{name}.json"));
        let unit = Tree::unit(&report, "pool_user.c");
        assert_eq!(unit["taint"], binding["taint"]);
        assert_eq!(Tree::status(unit, "use_pool"), uncertified_admission());
        assert_rollup(&report);
    }
    // Even a valid replacement package must not run against old approval.
    tree.install(&Checker::Crash);
    let run = qcore_audit::user_plugins::run(Some(extension), PluginCheckers::default()).unwrap();
    let binding = &run.section["bindings"][0];
    assert_eq!(binding["code"], "package", "{binding}");
    assert_eq!(binding["verdict"], "Unknown");
    assert!(load_contract_load_path_manifest(&tree.load_path()).is_err());
}

#[test]
fn admission_refuses_revoked_stale_aliased_or_incomplete_inputs() {
    let (tree, catalog) = reviewed_tree();
    let path = tree.load_path();
    let dir = tree.0.join("user");
    let settings = dir.join(SETTINGS);
    let pin = &catalog["includes"][0];
    let mut tampered = pin.clone();
    tampered["reason"] = json!(" ");
    let mut traversal = pin.clone();
    traversal["settings"] = json!(format!("../user/{SETTINGS}"));
    let mut wrong = pin.clone();
    wrong["packages"]["checkers/pool-check"]["package_digest"] = json!("0".repeat(64));
    for includes in [
        json!([SETTINGS]),
        json!([pin, pin]),
        json!([tampered]),
        json!([traversal]),
        json!([wrong]),
    ] {
        let mut invalid = catalog.clone();
        invalid["includes"] = includes;
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(
            load_contract_load_path_manifest(&path).is_err(),
            "{invalid}"
        );
    }
    fs::write(&path, catalog.to_string()).unwrap();
    let module = dir.join("quirin-provider-acme/contracts/acme/pool.qv");
    let original = fs::read(&module).unwrap();
    fs::write(&module, [&original[..], b"\n"].concat()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::write(&module, &original).unwrap();
    assert_eq!(fs::read(&module).unwrap(), original);
    let original = fs::read(&settings).unwrap();
    for change in ["class", "coverage", "override", "other-view"] {
        let mut value: Value = serde_json::from_slice(&original).unwrap();
        match change {
            "class" => value["provider_class"] = json!("repository_provider"),
            "coverage" => value["checkers"][0]["functions"] = json!(["acme_pool_get"]),
            "override" => {
                value["overrides"] = json!([{"function":"malloc","shipped_crate":"quirin-provider-libc","reason":"self-authorized"}])
            }
            _ => value["crate"]["resource_view"] = json!([]),
        }
        fs::write(&settings, value.to_string()).unwrap();
        assert!(load_contract_load_path_manifest(&path).is_err());
        assert!(!preview_admission(&tree).status.success(), "{change}");
    }
    fs::write(&settings, &original).unwrap();
    assert_eq!(fs::read(&settings).unwrap(), original);
    std::os::unix::fs::symlink("quirin-provider-acme", dir.join("alias")).unwrap();
    let mut alias = catalog.clone();
    alias["includes"][0]["settings"] = json!("alias/quirin-provider-settings.json");
    fs::write(&path, alias.to_string()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::write(&path, catalog.to_string()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_ok());
}

#[test]
fn two_external_providers_compose_and_one_can_be_removed_independently() {
    if !clang_available() {
        return;
    }
    let (tree, mut catalog) = reviewed_tree();
    let user = tree.0.join("user");
    let beta = user.join("quirin-provider-beta");
    let source = user.join("quirin-provider-acme");
    for path in [
        "src/lib.rs",
        "Cargo.toml",
        "quirin-plugin.json",
        "contracts/acme/pool.qv",
    ] {
        let dst = beta.join(path.replace("acme", "beta"));
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(
            dst,
            fs::read_to_string(source.join(path))
                .unwrap()
                .replace("acme", "beta"),
        )
        .unwrap();
    }
    let package = beta.join("checkers/pool-check");
    fs::create_dir_all(&package).unwrap();
    let mut template = manifest();
    template.plugin_id = PluginId::new("beta.pool_check").unwrap();
    template.targets[0].library = "beta".into();
    let script = format!(
        "#!/bin/sh\nwhile IFS= read -r line; do :; done\nprintf malformed\nexit 0\n{}\n",
        envelope(&serde_json::to_string(&template).unwrap())
    );
    write_executable(&package.join("check.sh"), script.as_bytes());
    template.package_digest = sha256_hex(script.as_bytes());
    fs::write(
        package.join("verifier-plugin.json"),
        serde_json::to_vec(&template).unwrap(),
    )
    .unwrap();
    // External is the default. A fresh sync cannot opt a provider into
    // the repository's bare-path trust convention.
    succeeded(&tree.quirin(&["plugin", "sync", "--crate-dir", "user/quirin-provider-beta"]));
    let preview = preview_settings(&tree, &SETTINGS.replace("acme", "beta"), BETA);
    succeeded(&preview);
    let second: Value = serde_json::from_slice(&preview.stdout).unwrap();
    catalog["publisher_keys"]
        .as_array_mut()
        .unwrap()
        .push(publisher_key("quirin-provider-beta", BETA));
    assert_ne!(
        catalog["includes"][0]["publisher"]["ed25519_sha256"],
        second["publisher"]["ed25519_sha256"]
    );
    catalog["includes"].as_array_mut().unwrap().push(second);
    fs::write(tree.load_path(), catalog.to_string()).unwrap();
    succeeded(&tree.quirin(&[
        "contracts",
        "--source-root",
        "src",
        "--load-path",
        "user/user-load-path.json",
        "--provider",
        "quirin-provider-acme",
        "--provider",
        "quirin-provider-beta",
        "--report",
        "both.json",
    ]));
    let sidecar = tree.read("both.contracts.json");
    let rows = &sidecar["plugin_checks"]["bindings"];
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["verdict"], uncertified_admission());
    for row in rows.as_array().unwrap() {
        assert_eq!(row["execution_profile"], "linux-admitted-v1");
    }
    assert_eq!(rows[1]["verdict"], "Unknown");
    assert_eq!(rows[1]["code"], "QP006");
    assert_eq!(
        Tree::status(
            Tree::unit(&tree.read("both.json"), "pool_user.c"),
            "use_pool"
        ),
        uncertified_admission()
    );
    catalog["includes"].as_array_mut().unwrap().pop();
    fs::write(tree.load_path(), catalog.to_string()).unwrap();
    let after = load_contract_load_path_manifest(&tree.load_path()).unwrap();
    assert!(
        after
            .load_path
            .crate_named("quirin-provider-beta")
            .is_none()
    );
    assert_eq!(after.extension.unwrap().checkers.len(), 1);
}

#[test]
fn only_the_operator_can_override_an_actual_shipped_collision() {
    let (tree, mut catalog) = reviewed_tree();
    let user = tree.0.join("user");
    fs::create_dir_all(user.join("base/contracts/base")).unwrap();
    fs::write(
        user.join("base/contracts/base/api.qv"),
        fs::read_to_string(user.join("quirin-provider-acme/contracts/acme/pool.qv"))
            .unwrap()
            .replace("acme_pool_put", "base_pool_put"),
    )
    .unwrap();
    fs::write(
        user.join("base.json"),
        json!({
            "schema_version":1,"crates":[{"name":"quirin-provider-base","namespace":"base",
                "version":"0.1.0","contracts":"base/contracts","modules":["base/api.qv"],
                "dependencies":[],"published":{}}]
        })
        .to_string(),
    )
    .unwrap();
    catalog["extends"] = json!("base.json");
    let path = tree.load_path();
    fs::write(&path, catalog.to_string()).unwrap();
    assert!(
        load_contract_load_path_manifest(&path)
            .unwrap_err()
            .to_string()
            .contains("without an operator override")
    );
    let record = json!({"function":"acme_pool_get","crate":"quirin-provider-acme",
        "shipped_crate":"quirin-provider-base","reason":"use the reviewed implementation"});
    catalog["overrides"] = json!([record, record]);
    fs::write(&path, catalog.to_string()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    catalog["overrides"] = json!([record]);
    fs::write(&path, catalog.to_string()).unwrap();
    let selection = resolve_providers(
        &path,
        &["quirin-provider-acme".into()],
        false,
        SelectionSource::CommandLine,
    )
    .unwrap();
    let applied = &selection.record(None)["user_load_path"]["overrides_applied"];
    assert_eq!(applied[0]["function"], "acme_pool_get");
    // A new lock, even one that purports to match, must be reviewed.
    let lock = user.join("quirin-provider-acme/contracts.lock");
    fs::write(&lock, b"{}").unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::remove_file(lock).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_ok());
}

#[test]
fn external_releases_need_valid_signatures_and_the_owner_pinned_key() {
    let (tree, catalog) = reviewed_tree();
    let path = tree.load_path();
    let pin = &catalog["includes"][0];
    let signature = pin["publisher"]["signature"].as_str().unwrap();
    let key = public_key(ACME);
    assert_eq!(
        pin["publisher"]["ed25519_sha256"],
        sha256_hex(
            SigningKey::from_bytes(&[ACME; 32])
                .verifying_key()
                .as_bytes()
        )
    );
    for (candidate_key, candidate_signature) in [
        (public_key(BETA), signature.into()),
        (key.clone(), "00".repeat(64)),
        (key.clone(), "ab".repeat(63)),
        (key.clone(), signature.to_uppercase()),
        (key.clone(), "zz".repeat(64)),
        ("00".repeat(32), signature.into()),
    ] {
        let rejected = review_with_signature(&tree, SETTINGS, &candidate_key, &candidate_signature);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
    }
    let mut unsigned = pin.clone();
    unsigned.as_object_mut().unwrap().remove("publisher");
    let mut altered = pin.clone();
    altered["publisher"]["signature"] = json!("00".repeat(64));
    let mut misbound = pin.clone();
    misbound["publisher"]["ed25519_sha256"] = json!("00".repeat(32));
    // Even a valid signature and matching fingerprint from a different
    // key cannot enroll that key by copying the review into the catalog.
    let other = preview_settings(&tree, SETTINGS, BETA);
    succeeded(&other);
    for rejected in [
        unsigned,
        altered,
        misbound,
        serde_json::from_slice(&other.stdout).unwrap(),
    ] {
        let mut invalid = catalog.clone();
        invalid["includes"] = json!([rejected]);
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(
            load_contract_load_path_manifest(&path).is_err(),
            "{invalid}"
        );
    }
    let acme = &catalog["publisher_keys"][0];
    for keys in [
        json!([]),
        json!([acme, acme]),
        json!([publisher_key("quirin-provider-beta", ACME)]),
        json!([publisher_key("quirin-provider-acme", BETA)]),
        json!([{"crate":"quirin-provider-acme","ed25519":"short"}]),
    ] {
        let mut invalid = catalog.clone();
        invalid["publisher_keys"] = keys;
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(
            load_contract_load_path_manifest(&path).is_err(),
            "{invalid}"
        );
    }
    // Test the signature itself after a local actor recomputes all hash
    // pins, rather than stopping at the stale hash check.
    let settings = tree.0.join("user").join(SETTINGS);
    let original = fs::read(&settings).unwrap();
    let changed = [&original[..], b"\n"].concat();
    fs::write(&settings, &changed).unwrap();
    let mut repinned = catalog.clone();
    repinned["includes"][0]["settings_sha256"] = json!(sha256_hex(&changed));
    fs::write(&path, repinned.to_string()).unwrap();
    let err = load_contract_load_path_manifest(&path)
        .unwrap_err()
        .to_string();
    assert!(err.contains("publisher signature"), "{err}");
    fs::write(&settings, &original).unwrap();
    assert_eq!(fs::read(&settings).unwrap(), original);
    fs::write(&path, catalog.to_string()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_ok());
}

#[test]
fn isolation_refusal_and_lost_approval_never_run_a_legacy_checker() {
    let (tree, _) = reviewed_tree();
    let mut ext = load_contract_load_path_manifest(&tree.load_path())
        .unwrap()
        .extension
        .unwrap();
    let run = |extension: &qcore_contract::load_path_manifest::LoadPathExtension| {
        qcore_audit::user_plugins::run(Some(extension), PluginCheckers::default())
            .unwrap()
            .section["bindings"][0]
            .clone()
    };
    let link = tree.package().join("unapproved-link");
    std::os::unix::fs::symlink("check.sh", &link).unwrap();
    let refused = run(&ext);
    assert_eq!(
        refused["isolation"]["outcome"], "refused-by-profile",
        "{refused}"
    );
    assert!(refused["isolation"]["filesystem"].is_null());
    assert_eq!(refused["code"], "QP006");
    assert_eq!(refused["verdict"], "Unknown");
    fs::remove_file(link).unwrap();
    let approved = ext.checkers[0].approved.take();
    let missing = run(&ext);
    assert_eq!(missing["code"], "package");
    assert_eq!(missing["verdict"], "Unknown");
    ext.checkers[0].approved = approved;
    assert_eq!(run(&ext)["verdict"], uncertified_admission());
}

#[test]
fn non_admitted_checker_under_confined_policy_records_isolation_and_refuses_invalid_policy() {
    use qcore_verifier_host::{ExecutionPolicy, ProcessExecutionProfile};

    let (tree, _) = reviewed_tree();
    let mut ext = load_contract_load_path_manifest(&tree.load_path())
        .unwrap()
        .extension
        .unwrap();
    ext.admissions.clear();
    ext.checkers[0].approved = None;
    ext.checkers[0].replay = None;
    let confined = ExecutionPolicy::linux_confined_runtime_defaults();
    let binding = qcore_audit::user_plugins::run_with_policy(
        Some(&ext),
        PluginCheckers::default(),
        &confined,
    )
    .unwrap()
    .section["bindings"][0]
        .clone();
    assert_eq!(
        binding["execution_profile"], "linux-confined-v1",
        "{binding}"
    );
    if cfg!(target_os = "linux") {
        assert_eq!(binding["isolation"]["outcome"], "completed", "{binding}");
        assert_eq!(binding["isolation"]["filesystem"], "landlock");
        assert_eq!(binding["verdict"], "Pending", "{binding}");
    } else {
        assert_eq!(
            binding["isolation"]["outcome"], "refused-by-profile",
            "{binding}"
        );
        assert!(binding["isolation"]["filesystem"].is_null());
        assert_eq!(binding["code"], "QP006");
        assert_eq!(binding["verdict"], "Unknown");
    }

    // A confining profile without an explicit confinement policy fails closed
    // before spawning any process.
    let invalid = ExecutionPolicy {
        profile: ProcessExecutionProfile::LinuxConfinedV1,
        ..ExecutionPolicy::default()
    };
    let refused =
        qcore_audit::user_plugins::run_with_policy(Some(&ext), PluginCheckers::default(), &invalid)
            .unwrap()
            .section["bindings"][0]
            .clone();
    assert_eq!(refused["code"], "QP006", "{refused}");
    assert_eq!(refused["verdict"], "Unknown", "{refused}");
    assert!(refused.get("isolation").is_none(), "{refused}");
}

#[test]
fn binding_execution_profile_selects_rlimit_and_confined_and_refuses_unknown_or_downgrade() {
    use qcore_contract::load_path_manifest::BindingConfinement;

    let (tree, _) = reviewed_tree();
    let mut ext = load_contract_load_path_manifest(&tree.load_path())
        .unwrap()
        .extension
        .unwrap();

    // 1. Admitted external release refuses any downgrade below linux-admitted-v1
    //    and refuses unknown profile names and custom confinement blocks.
    for downgraded in ["unenforced-legacy", "linux-rlimit-v1", "linux-confined-v1"] {
        ext.checkers[0].execution_profile = Some(downgraded.into());
        let refused = qcore_audit::user_plugins::run(Some(&ext), PluginCheckers::default())
            .unwrap()
            .section["bindings"][0]
            .clone();
        assert_eq!(refused["code"], "QP006", "{downgraded}: {refused}");
        assert_eq!(refused["verdict"], "Unknown", "{downgraded}: {refused}");
        assert!(
            refused.get("isolation").is_none(),
            "{downgraded}: {refused}"
        );
    }
    ext.checkers[0].execution_profile = Some("linux-admitted-v1".into());
    ext.checkers[0].confinement = Some(BindingConfinement {
        base: Some("linux-runtime-defaults".into()),
        ..BindingConfinement::default()
    });
    let refused_grant = qcore_audit::user_plugins::run(Some(&ext), PluginCheckers::default())
        .unwrap()
        .section["bindings"][0]
        .clone();
    assert_eq!(refused_grant["code"], "QP006", "{refused_grant}");
    assert_eq!(refused_grant["verdict"], "Unknown", "{refused_grant}");

    // Clear admission to exercise inline/repository binding profile selection.
    ext.admissions.clear();
    ext.checkers[0].approved = None;
    ext.checkers[0].replay = None;
    ext.checkers[0].confinement = None;

    // 2. Unknown execution_profile fails closed before spawning any process.
    ext.checkers[0].execution_profile = Some("bogus-profile-v1".into());
    let unknown = qcore_audit::user_plugins::run(Some(&ext), PluginCheckers::default())
        .unwrap()
        .section["bindings"][0]
        .clone();
    assert_eq!(unknown["code"], "QP006", "{unknown}");
    assert_eq!(unknown["verdict"], "Unknown", "{unknown}");

    // 3. Inline/repository binding selecting linux-rlimit-v1 records the
    //    resolved profile and enforced rlimits on Linux (and refuses fail-closed
    //    on non-Linux hosts).
    ext.checkers[0].execution_profile = Some("linux-rlimit-v1".into());
    let rlimit = qcore_audit::user_plugins::run(Some(&ext), PluginCheckers::default())
        .unwrap()
        .section["bindings"][0]
        .clone();
    assert_eq!(rlimit["execution_profile"], "linux-rlimit-v1", "{rlimit}");
    if cfg!(target_os = "linux") {
        assert_eq!(rlimit["verdict"], "Pending", "{rlimit}");
        assert!(rlimit["rlimits"].is_array(), "{rlimit}");
    } else {
        assert_eq!(rlimit["code"], "QP006", "{rlimit}");
        assert_eq!(rlimit["verdict"], "Unknown", "{rlimit}");
    }

    // 4. Inline/repository binding selecting linux-confined-v1 with an explicit
    //    confinement block records the resolved profile and isolation receipt.
    ext.checkers[0].execution_profile = Some("linux-confined-v1".into());
    ext.checkers[0].confinement = Some(BindingConfinement {
        base: Some("linux-runtime-defaults".into()),
        ..BindingConfinement::default()
    });
    let confined = qcore_audit::user_plugins::run(Some(&ext), PluginCheckers::default())
        .unwrap()
        .section["bindings"][0]
        .clone();
    assert_eq!(
        confined["execution_profile"], "linux-confined-v1",
        "{confined}"
    );
    if cfg!(target_os = "linux") {
        assert_eq!(confined["isolation"]["outcome"], "completed", "{confined}");
        assert_eq!(confined["isolation"]["filesystem"], "landlock");
        assert_eq!(confined["verdict"], "Pending", "{confined}");
    } else {
        assert_eq!(
            confined["isolation"]["outcome"], "refused-by-profile",
            "{confined}"
        );
        assert_eq!(confined["code"], "QP006", "{confined}");
        assert_eq!(confined["verdict"], "Unknown", "{confined}");
    }
}

#[test]
fn manifest_loader_refuses_unknown_binding_profile_and_admitted_downgrade() {
    let (tree, _) = reviewed_tree();
    let user_dir = tree.0.join("user");
    let settings_path = user_dir.join(SETTINGS);
    let original = fs::read_to_string(&settings_path).unwrap();
    let mut doc: Value = serde_json::from_str(&original).unwrap();

    // Unknown profile in provider settings is refused at admission inspection.
    doc["checkers"][0]["execution_profile"] = json!("not-a-profile");
    fs::write(&settings_path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let err =
        qcore_contract::load_path_manifest::admission_candidate(&user_dir, SETTINGS, "review")
            .unwrap_err();
    assert!(err.contains("unknown checker `execution_profile`"), "{err}");

    // Admitted third-party provider attempting to downgrade to unenforced-legacy
    // is refused at admission inspection.
    doc["checkers"][0]["execution_profile"] = json!("unenforced-legacy");
    fs::write(&settings_path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let err =
        qcore_contract::load_path_manifest::admission_candidate(&user_dir, SETTINGS, "review")
            .unwrap_err();
    assert!(
        err.contains("cannot downgrade `execution_profile`"),
        "{err}"
    );

    // Admitted third-party provider attempting to add custom confinement grants
    // is refused at admission inspection.
    doc["checkers"][0]["execution_profile"] = json!("linux-admitted-v1");
    doc["checkers"][0]["confinement"] = json!({"base": "linux-runtime-defaults"});
    fs::write(&settings_path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let err =
        qcore_contract::load_path_manifest::admission_candidate(&user_dir, SETTINGS, "review")
            .unwrap_err();
    assert!(err.contains("cannot supply a `confinement` block"), "{err}");

    // Restore original settings.
    fs::write(&settings_path, original).unwrap();
}
