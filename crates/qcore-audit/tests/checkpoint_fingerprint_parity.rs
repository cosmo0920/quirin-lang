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

//! Card W45-CHECKPOINT-RESUME-PREPARATION-DUPLICATE: verify that
//! `checkpoint_run::fingerprint_task` (via `fingerprint_entry` /
//! `fingerprint_absent`) and `CurrentAudit::evaluate_entry` /
//! `evaluate_absent` share one preparation path and produce identical
//! [`UnitFingerprint`] and `compile_task_identity` values on prepared,
//! refused, and absent units.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::checkpoint::PreparationFacts;
use qcore_audit::checkpoint_run::{fingerprint_absent, fingerprint_entry};
use qcore_audit::compile_db::CompileEntry;
use qcore_audit::current::CurrentAudit;
use qcore_contract::profile_loader::{load_profile_directory, sha256_hex};
use serde_json::json;

static NEXT: AtomicUsize = AtomicUsize::new(0);
static CLANG: OnceLock<Result<PathBuf, String>> = OnceLock::new();

fn clang_driver() -> Option<PathBuf> {
    match CLANG.get_or_init(|| {
        qcore_c_gateway::clang_command().map(|command| PathBuf::from(command.get_program()))
    }) {
        Ok(path) => Some(path.clone()),
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent fingerprint parity test: {reason}");
            None
        }
    }
}

fn git(directory: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

struct Fixture {
    root: PathBuf,
    checkout: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-checkpoint-fingerprint-parity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let checkout = root.join("checkout");
        let mut audited_files = Vec::new();
        for (relative, source) in files {
            let path = checkout.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, source).unwrap();
            audited_files.push(json!({
                "path": relative,
                "sha256": sha256_hex(source.as_bytes()),
            }));
        }
        git(&checkout, &["init", "--quiet"]);
        git(&checkout, &["add", "."]);
        git(
            &checkout,
            &[
                "-c",
                "user.name=Fingerprint Parity Fixture",
                "-c",
                "user.email=fingerprint@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Fingerprint parity fixture",
            ],
        );
        let commit = String::from_utf8(
            Command::new("git")
                .current_dir(&checkout)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_owned();

        fs::write(
            root.join("alloc.qcore"),
            include_str!("fixtures/alloc_acquire.qv"),
        )
        .unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({ "schema_version": 1, "modules": ["alloc.qcore"] }).to_string(),
        )
        .unwrap();
        let profile = root.join("profiles/sample");
        fs::create_dir_all(&profile).unwrap();
        let library = json!({
            "pin": "sample",
            "source_roots": [{ "root": "src", "selection": "top_level" }],
            "audited_files": audited_files,
            "source_witnesses": [],
            "permitted_mechanisms": [],
            "operation_summaries": {},
            "api_dispositions": {},
            "accepted_builds": [],
            "required_evidence": [],
            "typed_import": null,
            "callback_summaries": {},
            "boolean_field_models": [],
            "provider": null,
        });
        fs::write(
            profile.join("profile.json"),
            json!({
                "schema_version": 1,
                "source_set": "sample",
                "pins": {
                    "sample": {
                        "git_commit": commit,
                        "clean_paths": [],
                        "description": "fingerprint parity fixture"
                    }
                },
                "libraries": { "sample": library },
                "resource_contract_manifest": "../../contracts.json",
                "provider_manifests": [],
            })
            .to_string(),
        )
        .unwrap();
        Self { root, checkout }
    }

    fn audit(&self) -> CurrentAudit {
        let profile = load_profile_directory(&self.root.join("profiles/sample")).unwrap();
        CurrentAudit::new(&self.checkout, &profile, &self.root.join("contracts.json")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn fingerprint_task_matches_evaluate_entry_on_prepared_refused_and_absent_units() {
    let Some(driver) = clang_driver() else {
        return;
    };
    let fixture = Fixture::new(&[
        ("src/valid.c", "int valid_unit(int x) { return x + 1; }\n"),
        (
            "src/compile_error.c",
            "int broken_unit(void) { return ; }\n",
        ),
        (
            "src/unrecorded.c",
            "int unrecorded_unit(void) { return 0; }\n",
        ),
    ]);
    let audit = fixture.audit();
    // Quoted: a Windows path has backslashes and may have spaces.
    let driver_str = format!("'{}'", driver.display());

    // 1. Prepared (valid) unit.
    let valid_path = fixture.checkout.join("src/valid.c");
    let valid_entry = CompileEntry {
        directory: fixture.checkout.clone(),
        file: valid_path.clone(),
        command: format!("{driver_str} -std=c11 -c src/valid.c -o valid.o"),
    };
    let valid_fp = fingerprint_entry(&audit, &valid_path, &valid_entry, None).unwrap();
    let valid_prepared = audit
        .prepare_entry(&valid_path, &valid_entry, None)
        .unwrap();
    let valid_products = audit
        .evaluate_entry("sample", &valid_path, &valid_entry, None)
        .result
        .unwrap();
    assert_eq!(valid_fp, valid_prepared.fingerprint().unwrap());
    assert_eq!(valid_fp, valid_products.fingerprint().unwrap());
    assert!(matches!(
        valid_fp.preparation,
        PreparationFacts::Prepared {
            validation_error: None,
            ..
        }
    ));
    let valid_identity = serde_json::to_value(
        valid_prepared
            .compile_task_identity()
            .expect("prepared valid unit has compile_task_identity"),
    )
    .unwrap();
    assert_eq!(
        valid_identity,
        valid_products.unit_rows()[0]["compile_configuration"]["compile_task_identity"]
    );

    // 2a. Refused (Clang compile-error) unit: preparation runs and records a
    // rejected compile_task_identity and validation_error.
    let broken_path = fixture.checkout.join("src/compile_error.c");
    let broken_entry = CompileEntry {
        directory: fixture.checkout.clone(),
        file: broken_path.clone(),
        command: format!("{driver_str} -std=c11 -c src/compile_error.c -o compile_error.o"),
    };
    let broken_fp = fingerprint_entry(&audit, &broken_path, &broken_entry, None).unwrap();
    let broken_prepared = audit
        .prepare_entry(&broken_path, &broken_entry, None)
        .unwrap();
    let broken_products = audit
        .evaluate_entry("sample", &broken_path, &broken_entry, None)
        .result
        .unwrap();
    assert_eq!(broken_fp, broken_prepared.fingerprint().unwrap());
    assert_eq!(broken_fp, broken_products.fingerprint().unwrap());
    assert!(matches!(
        broken_fp.preparation,
        PreparationFacts::Prepared {
            validation_error: Some(_),
            ..
        }
    ));
    let broken_identity = serde_json::to_value(
        broken_prepared
            .compile_task_identity()
            .expect("compile-error unit still has rejected compile_task_identity"),
    )
    .unwrap();
    assert_eq!(
        broken_identity,
        broken_products.unit_rows()[0]["compile_configuration"]["compile_task_identity"]
    );

    // 2b. Refused before Clang (unsupported compile flag and explicit unresolved reason).
    let unsupported_entry = CompileEntry {
        directory: fixture.checkout.clone(),
        file: valid_path.clone(),
        command: format!("{driver_str} -std=c11 -unsupported-flag -c src/valid.c -o valid.o"),
    };
    let unsupported_fp = fingerprint_entry(&audit, &valid_path, &unsupported_entry, None).unwrap();
    let unsupported_prepared = audit
        .prepare_entry(&valid_path, &unsupported_entry, None)
        .unwrap();
    let unsupported_products = audit
        .evaluate_entry("sample", &valid_path, &unsupported_entry, None)
        .result
        .unwrap();
    assert_eq!(unsupported_fp, unsupported_prepared.fingerprint().unwrap());
    assert_eq!(unsupported_fp, unsupported_products.fingerprint().unwrap());
    assert_eq!(unsupported_fp.preparation, PreparationFacts::NotPrepared);
    assert!(unsupported_prepared.compile_task_identity().is_none());
    assert!(
        unsupported_products.unit_rows()[0]["compile_configuration"]
            .get("compile_task_identity")
            .is_none()
    );

    let unresolved_reason = Some("selected library requires unavailable evidence");
    let unresolved_fp =
        fingerprint_entry(&audit, &valid_path, &valid_entry, unresolved_reason).unwrap();
    let unresolved_products = audit
        .evaluate_entry("sample", &valid_path, &valid_entry, unresolved_reason)
        .result
        .unwrap();
    assert_eq!(unresolved_fp, unresolved_products.fingerprint().unwrap());
    assert_eq!(unresolved_fp.preparation, PreparationFacts::NotPrepared);

    // 3a. Absent (missing source file) unit.
    let missing_fp = fingerprint_absent(&audit, "src/missing.c").unwrap();
    let missing_prepared = audit.prepare_absent("src/missing.c").unwrap();
    let missing_products = audit
        .evaluate_absent("sample", "src/missing.c")
        .result
        .unwrap();
    assert_eq!(missing_fp, missing_prepared.fingerprint().unwrap());
    assert_eq!(missing_fp, missing_products.fingerprint().unwrap());
    assert_eq!(missing_fp.preparation, PreparationFacts::NotPrepared);
    assert!(missing_prepared.compile_task_identity().is_none());

    // 3b. Absent from compile database (present in checkout, no compile record).
    let unrecorded_fp = fingerprint_absent(&audit, "src/unrecorded.c").unwrap();
    let unrecorded_products = audit
        .evaluate_absent("sample", "src/unrecorded.c")
        .result
        .unwrap();
    assert_eq!(unrecorded_fp, unrecorded_products.fingerprint().unwrap());
    assert_eq!(unrecorded_fp.preparation, PreparationFacts::NotPrepared);
}
