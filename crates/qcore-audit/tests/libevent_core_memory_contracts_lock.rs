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

//! Card `LIBEVENT-CORE-MEMORY-CONTRACTS-NO-LOCK`: the five `event_mm_*`
//! contracts of `contract/profiles/libevent-core/libevent_memory.qv` are
//! covered by a reviewed profile-local `contracts.lock` against the pinned
//! `third_party/libevent` checkout, load genuinely in force, and fail closed
//! when a lock digest mismatches.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::contract_revision::{
    ContractLock, LOCK_FILE, ModuleOwners, ReportFacts, apply_pins, render, template,
};
use qcore_contract::contract_loader::load_resource_contract_manifest;

const EVENT_MM_FUNCTIONS: [&str; 5] = [
    "event_mm_calloc_",
    "event_mm_free_",
    "event_mm_malloc_",
    "event_mm_realloc_",
    "event_mm_strdup_",
];

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("qcore-audit crate must live under crates/")
        .to_path_buf()
}

fn libevent_profile_dir() -> PathBuf {
    repository_root().join("contract/profiles/libevent-core")
}

fn initialized_libevent_checkout() -> PathBuf {
    let checkout = repository_root().join("third_party/libevent");
    assert!(
        checkout.join(".git").exists(),
        "the `third_party/libevent` submodule at {} is not initialized; \
         run `git submodule update --init --recursive` first",
        checkout.display()
    );
    checkout
}

struct ScratchProfile(PathBuf);

impl ScratchProfile {
    fn copy_libevent_core(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "qcore-libevent-core-lock-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch profile dir");
        let src = libevent_profile_dir();
        for name in ["contracts.json", "libevent_memory.qv", LOCK_FILE] {
            fs::copy(src.join(name), dir.join(name))
                .unwrap_or_else(|e| panic!("copy {name} to scratch dir: {e}"));
        }
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn libevent_core_memory_contracts_are_pinned_and_in_force() {
    let profile_dir = libevent_profile_dir();
    let checkout = initialized_libevent_checkout();
    let manifest_path = profile_dir.join("contracts.json");
    let manifest_text = fs::read_to_string(&manifest_path).expect("read contracts.json");

    let mut contracts =
        load_resource_contract_manifest(&manifest_path).expect("load libevent-core contracts.json");
    let owners =
        ModuleOwners::for_manifest(&manifest_path, &manifest_text).expect("load module owners");
    let evaluation = apply_pins(&mut contracts, &owners, &checkout).expect("apply pins");
    let report = render(&template(&contracts, &evaluation), &ReportFacts::default());

    assert_eq!(report["counts"]["pinned"], 5, "{report}");
    assert_eq!(report["counts"]["pinned_in_force"], 5, "{report}");
    assert_eq!(report["counts"]["pinned_not_in_force"], 0, "{report}");
    assert_eq!(
        report["pin_mismatches"]
            .as_array()
            .expect("pin_mismatches array")
            .len(),
        0,
        "expected zero pin mismatches: {report}"
    );
    for name in EVENT_MM_FUNCTIONS {
        assert_eq!(
            report["contracts"][name]["status"], "pinned-in-force",
            "{name} must be pinned-in-force: {report}"
        );
        assert!(
            contracts.contract(name).is_some(),
            "{name} must remain in force after apply_pins"
        );
    }

    let check = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .args([
            "pin",
            "--check",
            "--modules",
            profile_dir.to_str().expect("utf-8 profile path"),
            "--source-root",
            checkout.to_str().expect("utf-8 checkout path"),
        ])
        .output()
        .expect("run quirin-audit pin --check");
    assert!(
        check.status.success(),
        "quirin-audit pin --check must pass:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn libevent_core_memory_contracts_fail_closed_on_contract_digest_mismatch() {
    let checkout = initialized_libevent_checkout();
    let scratch = ScratchProfile::copy_libevent_core("contract-digest");
    let lock_path = scratch.path().join(LOCK_FILE);

    let mut lock = ContractLock::read(&lock_path).expect("read scratch contracts.lock");
    let entry = lock
        .pinned
        .iter_mut()
        .find(|entry| entry.function == "event_mm_free_")
        .expect("event_mm_free_ entry in lock");
    entry.contract_sha256 = "0".repeat(64);
    fs::write(&lock_path, lock.to_text().expect("serialize lock")).expect("write mutated lock");

    let manifest_path = scratch.path().join("contracts.json");
    let manifest_text = fs::read_to_string(&manifest_path).expect("read scratch contracts.json");
    let mut contracts =
        load_resource_contract_manifest(&manifest_path).expect("load scratch contracts.json");
    let owners =
        ModuleOwners::for_manifest(&manifest_path, &manifest_text).expect("load scratch owners");
    let evaluation = apply_pins(&mut contracts, &owners, &checkout).expect("apply pins");
    let report = render(&template(&contracts, &evaluation), &ReportFacts::default());

    assert_eq!(report["counts"]["pinned"], 5, "{report}");
    assert_eq!(report["counts"]["pinned_in_force"], 4, "{report}");
    assert_eq!(report["counts"]["pinned_not_in_force"], 1, "{report}");
    assert!(
        contracts.contract("event_mm_free_").is_none(),
        "mismatched contract_sha256 must withhold event_mm_free_"
    );
    let mismatches = report["pin_mismatches"]
        .as_array()
        .expect("pin_mismatches array");
    assert_eq!(mismatches.len(), 1, "{report}");
    assert_eq!(mismatches[0]["function"], "event_mm_free_");
    assert_eq!(mismatches[0]["reason"], "contract-changed");

    for name in EVENT_MM_FUNCTIONS {
        if name != "event_mm_free_" {
            assert!(
                contracts.contract(name).is_some(),
                "unaffected {name} must stay in force"
            );
        }
    }

    let check = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .args([
            "pin",
            "--check",
            "--modules",
            scratch.path().to_str().expect("utf-8 scratch path"),
            "--source-root",
            checkout.to_str().expect("utf-8 checkout path"),
        ])
        .output()
        .expect("run quirin-audit pin --check");
    assert_eq!(
        check.status.code(),
        Some(1),
        "quirin-audit pin --check must fail on contract digest mismatch"
    );
}

#[test]
fn libevent_core_memory_contracts_fail_closed_on_source_body_digest_mismatch() {
    let checkout = initialized_libevent_checkout();
    let scratch = ScratchProfile::copy_libevent_core("body-digest");
    let lock_path = scratch.path().join(LOCK_FILE);

    let mut lock = ContractLock::read(&lock_path).expect("read scratch contracts.lock");
    let entry = lock
        .pinned
        .iter_mut()
        .find(|entry| entry.function == "event_mm_malloc_")
        .expect("event_mm_malloc_ entry in lock");
    let event_c_site = entry.identities[0]
        .sites
        .iter_mut()
        .find(|site| site.path == "event.c")
        .expect("event.c site in event_mm_malloc_ identity");
    event_c_site.body_sha256 = Some("f".repeat(64));
    fs::write(&lock_path, lock.to_text().expect("serialize lock")).expect("write mutated lock");

    let manifest_path = scratch.path().join("contracts.json");
    let manifest_text = fs::read_to_string(&manifest_path).expect("read scratch contracts.json");
    let mut contracts =
        load_resource_contract_manifest(&manifest_path).expect("load scratch contracts.json");
    let owners =
        ModuleOwners::for_manifest(&manifest_path, &manifest_text).expect("load scratch owners");
    let evaluation = apply_pins(&mut contracts, &owners, &checkout).expect("apply pins");
    let report = render(&template(&contracts, &evaluation), &ReportFacts::default());

    assert_eq!(report["counts"]["pinned"], 5, "{report}");
    assert_eq!(report["counts"]["pinned_in_force"], 4, "{report}");
    assert_eq!(report["counts"]["pinned_not_in_force"], 1, "{report}");
    assert!(
        contracts.contract("event_mm_malloc_").is_none(),
        "mismatched body_sha256 must withhold event_mm_malloc_"
    );
    let mismatches = report["pin_mismatches"]
        .as_array()
        .expect("pin_mismatches array");
    assert_eq!(mismatches.len(), 1, "{report}");
    assert_eq!(mismatches[0]["function"], "event_mm_malloc_");
    assert_eq!(mismatches[0]["reason"], "source-changed");

    for name in EVENT_MM_FUNCTIONS {
        if name != "event_mm_malloc_" {
            assert!(
                contracts.contract(name).is_some(),
                "unaffected {name} must stay in force"
            );
        }
    }

    let check = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .args([
            "pin",
            "--check",
            "--modules",
            scratch.path().to_str().expect("utf-8 scratch path"),
            "--source-root",
            checkout.to_str().expect("utf-8 checkout path"),
        ])
        .output()
        .expect("run quirin-audit pin --check");
    assert_eq!(
        check.status.code(),
        Some(1),
        "quirin-audit pin --check must fail on source body digest mismatch"
    );
}
