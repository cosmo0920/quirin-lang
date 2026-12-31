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

//! Card W45-REVISION-PIN-ROUTES: `qcore_audit::contract_revision::apply_pins`
//! evaluates explicit pinned contracts against the audited source and lock:
//! matched pins are marked evaluated and apply normally, mismatched pins are
//! withheld as `contract-pin-mismatch` (`Pending`), and unevaluated pins on
//! direct gateway calls are held fail-closed (`Unknown`).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::contract_revision::{ModuleOwners, apply_pins};
use qcore_c_gateway::legacy_c::{AnalysisStatus, analyze_legacy_c_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_manifest;

static NEXT: AtomicUsize = AtomicUsize::new(0);

const SOURCE_ORIG: &str = "\
void *k_open(void);
void k_close(void *h, int n) { (void)h; (void)n; }
void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); }
";

const SOURCE_CHANGED: &str = "\
void *k_open(void);
void k_close(void *h, int n) { (void)h; (void)n; int extra = 1; (void)extra; }
void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); }
";

const CONTRACT_PINNED: &str = "\
module contract;

extern fn k_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(pinned);
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

struct TempTree(PathBuf);

impl TempTree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-revision-pin-routes-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(root.join("src/unit.c"), SOURCE_ORIG).unwrap();
        fs::write(root.join("contracts/k.qv"), CONTRACT_PINNED).unwrap();
        fs::write(
            root.join("manifest.json"),
            "{\"schema_version\": 1, \"modules\": [\"contracts/k.qv\"]}\n",
        )
        .unwrap();
        Self(root)
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn apply_pins_marks_matched_pinned_contract_evaluated_and_withholds_mismatch() {
    let tree = TempTree::new();
    let manifest_path = tree.0.join("manifest.json");
    let manifest_text = fs::read_to_string(&manifest_path).unwrap();

    // Generate contracts.lock for the original source using `quirin-audit pin`.
    let pin = std::process::Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(&tree.0)
        .args(["pin", "--source-root", "src", "--modules", "contracts"])
        .output()
        .expect("quirin-audit pin runs");
    assert!(
        pin.status.success(),
        "quirin-audit pin failed: {}",
        String::from_utf8_lossy(&pin.stderr)
    );

    // 1. Before apply_pins: loaded contract is unevaluated -> Unknown on gateway.
    let mut contracts = load_resource_contract_manifest(&manifest_path).unwrap();
    assert!(contracts.is_unevaluated_pin("k_close"));
    let before = analyze_legacy_c_translation_unit(SOURCE_ORIG, "w", &contracts).unwrap();
    assert_eq!(before.functions["w"].status, AnalysisStatus::Unknown);

    // 2. After apply_pins against matching source -> marked evaluated -> Safe.
    let owners = ModuleOwners::for_manifest(&manifest_path, &manifest_text).unwrap();
    let eval = apply_pins(&mut contracts, &owners, &tree.0.join("src")).unwrap();
    assert!(
        eval.outcomes.iter().all(|o| o.reason.is_none()),
        "expected all pins to match, got {:?}",
        eval.outcomes
    );
    assert!(!contracts.is_unevaluated_pin("k_close"));
    assert!(contracts.evaluated_pins().contains("k_close"));
    let matched = analyze_legacy_c_translation_unit(SOURCE_ORIG, "w", &contracts).unwrap();
    assert_eq!(matched.functions["w"].status, AnalysisStatus::Safe);

    // 3. After source changes: apply_pins withholds mismatch -> Pending (never Safe).
    fs::write(tree.0.join("src/unit.c"), SOURCE_CHANGED).unwrap();
    let mut mismatched = load_resource_contract_manifest(&manifest_path).unwrap();
    let eval = apply_pins(&mut mismatched, &owners, &tree.0.join("src")).unwrap();
    assert!(
        eval.outcomes.iter().any(|o| o.reason.is_some()),
        "expected pin mismatch after source change"
    );
    assert!(mismatched.pin_mismatch().contains_key("k_close"));
    assert!(!mismatched.evaluated_pins().contains("k_close"));
    let held = analyze_legacy_c_translation_unit(SOURCE_CHANGED, "w", &mismatched).unwrap();
    assert_eq!(held.functions["w"].status, AnalysisStatus::Pending);
}
