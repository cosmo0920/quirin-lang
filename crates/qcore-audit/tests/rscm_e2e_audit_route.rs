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

//! Card **RSCM-E2E-AUDIT-ROUTE** (follow-up to `RUST-SIDE-CONTRACT-MIGRATION`
//! phase 2): end-to-end audit-level proof that the testing-only contract crate
//! `crates/qcore-e2e-contracts` reaches a real `quirin-audit` binary run under
//! a test profile whose extending load path (`qcore_contract::load_path_manifest`)
//! adds it, while:
//!
//! - the same fixture without the test load path stays fail-closed (`Unknown`);
//! - the shipped production load path never includes or admits it;
//! - no production route or environment variable in `qcore-audit` can select it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_contract::load_path_manifest::load_contract_load_path_manifest;
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const E2E_CRATE_NAME: &str = "quirin-provider-e2e";
const E2E_NAMESPACE: &str = "e2e";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_load_path() -> PathBuf {
    repository().join("providers/contract-load-path.json")
}

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("QCORE_CLANG").is_none(),
        "explicit QCORE_CLANG is invalid"
    );
    eprintln!("skipping Clang-dependent RSCM-E2E-AUDIT-ROUTE test");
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

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Synthetic C fixture calling `qcore_e2e_contracts::PROBE_CALLEE`
/// (`e2e_probe_reads_only`).
///
/// Uses `__SIZE_TYPE__` (never plain `long`) so `size_t` matches `usize`
/// identically on LP64 Linux and LLP64 Windows.
fn fixture_source() -> String {
    format!(
        "/* Card RSCM-E2E-AUDIT-ROUTE fixture: __SIZE_TYPE__ matches usize on LP64 and LLP64. */\n\
         void *malloc(__SIZE_TYPE__ size);\n\
         void free(void *ptr);\n\
         int {probe}(const char *buf, __SIZE_TYPE__ len);\n\
         \n\
         int use_e2e_probe(__SIZE_TYPE__ n) {{\n\
             char *buf = malloc(n);\n\
             if (!buf) {{\n\
                 return -1;\n\
             }}\n\
             int rc = {probe}(buf, n);\n\
             free(buf);\n\
             return rc;\n\
         }}\n\
         \n\
         int plain_fn(int x) {{\n\
             return x + 1;\n\
         }}\n",
        probe = qcore_e2e_contracts::PROBE_CALLEE
    )
}

struct E2eAuditTree(PathBuf);

impl E2eAuditTree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-rscm-e2e-audit-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/probe_user.c"), fixture_source()).unwrap();

        // Copy the real `crates/qcore-e2e-contracts/contracts` tree beside the
        // extending load path so `load_path_manifest` reads the exact modules
        // from the testing-only crate without path traversal or symlinks.
        let e2e_contracts_src = repository().join("crates/qcore-e2e-contracts/contracts");
        let e2e_contracts_dst = root.join("e2e/qcore-e2e-contracts/contracts");
        copy_tree(&e2e_contracts_src, &e2e_contracts_dst);

        let mut modules = vec![
            qcore_e2e_contracts::FRAME_EFFECTS_MODULE.to_owned(),
            qcore_e2e_contracts::RESOURCE_PROBE_MODULE.to_owned(),
        ];
        modules.sort();

        let load_path = json!({
            "schema_version": 1,
            "extends": shipped_load_path(),
            "crates": [{
                "name": E2E_CRATE_NAME,
                "namespace": E2E_NAMESPACE,
                "version": "0.1.0",
                "contracts": "qcore-e2e-contracts/contracts",
                "dependencies": [],
                "modules": modules,
                "published": {},
            }],
            "overrides": [],
            "checkers": [],
        });
        fs::write(
            root.join("e2e/e2e-load-path.json"),
            serde_json::to_vec_pretty(&load_path).unwrap(),
        )
        .unwrap();

        let tree = Self(root);
        succeeded(&tree.quirin(&[
            "plugin",
            "views",
            "--load-path",
            "e2e/e2e-load-path.json",
            "--write",
        ]));

        // Write a test profile config for `quirin-audit contracts --config`.
        let profile = json!({
            "schema_version": 1,
            "mode": "contracts-only",
            "build": "none",
            "source_root": "../src",
            "load_path": "e2e-load-path.json",
            "providers": ["quirin-provider-libc", E2E_CRATE_NAME],
            "report": "../e2e-report.json",
        });
        fs::write(
            tree.0.join("e2e/test-profile.json"),
            serde_json::to_vec_pretty(&profile).unwrap(),
        )
        .unwrap();

        tree
    }

    fn quirin(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn read(&self, rel: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(rel)).unwrap()).unwrap()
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

impl Drop for E2eAuditTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn testing_only_contracts_reach_quirin_audit_under_test_profile() {
    if !clang_available() {
        return;
    }
    let tree = E2eAuditTree::new();

    // `plugin views --write` admitted `e2e/probe.qv` into the resource view and
    // excluded `e2e/frame_effects.qv` (which is a rule-48 literal-fact module).
    let load_path = tree.read("e2e/e2e-load-path.json");
    assert_eq!(
        load_path["crates"][0]["resource_view"],
        json!([qcore_e2e_contracts::RESOURCE_PROBE_MODULE])
    );

    // Run the real `quirin-audit` binary under the test profile.
    succeeded(&tree.quirin(&["contracts", "--config", "e2e/test-profile.json"]));

    let report = tree.read("e2e-report.json");
    let unit = E2eAuditTree::unit(&report, "probe_user.c");
    assert_eq!(unit["status"], "Safe", "{unit}");
    assert_eq!(E2eAuditTree::status(unit, "use_e2e_probe"), "Safe");
    assert_eq!(E2eAuditTree::status(unit, "plain_fn"), "Safe");

    // The sidecar records the extending load path and the testing-only crate.
    let sidecar = tree.read("e2e-report.contracts.json");
    let user = &sidecar["provider_selection"]["user_load_path"];
    assert_eq!(user["user_crates"], json!([E2E_CRATE_NAME]));
    assert_eq!(user["overrides_applied"], json!([]));
    let selected_modules = sidecar["provider_selection"]["modules"].as_array().unwrap();
    assert!(
        selected_modules.iter().any(|entry| {
            entry["crate"] == E2E_CRATE_NAME
                && entry["module"] == qcore_e2e_contracts::RESOURCE_PROBE_MODULE
        }),
        "expected {E2E_CRATE_NAME}:{} in {selected_modules:?}",
        qcore_e2e_contracts::RESOURCE_PROBE_MODULE
    );
}

#[test]
fn same_fixture_without_test_load_path_stays_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let tree = E2eAuditTree::new();
    let shipped = shipped_load_path();
    let shipped_str = shipped.to_str().unwrap();

    // Run the real `quirin-audit` binary with the shipped production load path
    // (explicit `quirin-provider-libc` and all-loaded default).
    for (report_name, extra_args) in [
        ("prod-libc.json", vec!["--provider", "quirin-provider-libc"]),
        ("prod-all.json", vec![]),
    ] {
        let mut args = vec![
            "contracts",
            "--source-root",
            "src",
            "--load-path",
            shipped_str,
            "--report",
            report_name,
        ];
        args.extend(extra_args);
        succeeded(&tree.quirin(&args));

        let report = tree.read(report_name);
        let unit = E2eAuditTree::unit(&report, "probe_user.c");
        assert_eq!(unit["status"], "Unknown", "{report_name}: {unit}");
        assert_eq!(E2eAuditTree::status(unit, "use_e2e_probe"), "Unknown");
        assert_eq!(E2eAuditTree::status(unit, "plain_fn"), "Safe");

        let sidecar = tree.read(&report_name.replace(".json", ".contracts.json"));
        assert!(
            sidecar["provider_selection"]
                .get("user_load_path")
                .is_none(),
            "production run must not have a user_load_path: {sidecar}"
        );
        let serialized = serde_json::to_string(&sidecar["provider_selection"]).unwrap();
        assert!(!serialized.contains(E2E_CRATE_NAME), "{serialized}");
        assert!(!serialized.contains("qcore-e2e-contracts"), "{serialized}");
    }

    // Requesting `quirin-provider-e2e` on the shipped load path is refused.
    let refused = tree.quirin(&[
        "contracts",
        "--source-root",
        "src",
        "--load-path",
        shipped_str,
        "--provider",
        E2E_CRATE_NAME,
        "--report",
        "refused.json",
    ]);
    assert!(
        !refused.status.success(),
        "shipped load path must refuse {E2E_CRATE_NAME}"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains(E2E_CRATE_NAME),
        "stderr: {}",
        String::from_utf8_lossy(&refused.stderr)
    );

    // No environment variable can redirect a production run to the test load
    // path or select `qcore-e2e-contracts`.
    let env_probe = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(&tree.0)
        .env("QCORE_E2E_CONTRACTS", tree.0.join("e2e/e2e-load-path.json"))
        .env(
            "QCORE_CONTRACT_LOAD_PATH",
            tree.0.join("e2e/e2e-load-path.json"),
        )
        .env(
            "QUIRIN_CONTRACT_LOAD_PATH",
            tree.0.join("e2e/e2e-load-path.json"),
        )
        .args([
            "contracts",
            "--source-root",
            "src",
            "--load-path",
            shipped_str,
            "--provider",
            "quirin-provider-libc",
            "--report",
            "env-probe.json",
        ])
        .output()
        .unwrap();
    succeeded(&env_probe);
    let report = tree.read("env-probe.json");
    let unit = E2eAuditTree::unit(&report, "probe_user.c");
    assert_eq!(unit["status"], "Unknown", "{unit}");
    assert_eq!(E2eAuditTree::status(unit, "use_e2e_probe"), "Unknown");
}

#[test]
fn shipped_load_path_and_production_sources_never_reference_e2e_contracts() {
    let manifest = load_contract_load_path_manifest(&shipped_load_path()).unwrap();
    assert!(manifest.extension.is_none());
    for (name, root) in &manifest.contract_roots {
        assert_ne!(name, E2E_CRATE_NAME);
        assert!(
            !root.to_string_lossy().contains("qcore-e2e-contracts"),
            "shipped load path must not reference qcore-e2e-contracts: {name} -> {}",
            root.display()
        );
    }

    // No production source file in `crates/qcore-audit/src/` may reference the
    // testing-only crate, its probe callee, or an e2e-contract env variable.
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![src_dir];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                for forbidden in [
                    "qcore-e2e-contracts",
                    "qcore_e2e_contracts",
                    qcore_e2e_contracts::PROBE_CALLEE,
                    "QCORE_E2E_CONTRACTS",
                ] {
                    assert!(
                        !text.contains(forbidden),
                        "{} must not reference `{forbidden}`",
                        path.display()
                    );
                }
            }
        }
    }
}
