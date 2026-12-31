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

//! Card **W45-REVISION-COMPARE-MATCHED-IDENTITY**: `quirin-audit compare`
//! reports every contract in force whose `matched_reviewed_at` identity differs
//! between the two runs (with both identities' revisions in JSON and console
//! output), stays quiet when `matched_reviewed_at` is equal or absent, and
//! preserves mode/status/digest change detection.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

static NEXT: AtomicUsize = AtomicUsize::new(0);

const FLEXIBLE_MARKER: &str = "    requires resource_revision(flexible);\n";
const BOX_DROP_A: &str = "    item_touch(item);\n    item_free(item);\n}";
const BOX_DROP_B: &str = "    item_touch(item);\n    item_touch(item);\n    item_free(item);\n}";

fn fixture(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/revision_mode")
            .join(name),
    )
    .unwrap()
    .replace("\r\n", "\n")
}

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("QCORE_CLANG").is_none(),
        "explicit QCORE_CLANG is invalid"
    );
    eprintln!("skipping Clang-dependent revision-compare-identity test");
    false
}

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-revision-compare-identity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(root.join("src/queue.c"), fixture("queue.c")).unwrap();
        fs::write(
            root.join("contracts/queue.qv"),
            fixture("queue.qv").replace(FLEXIBLE_MARKER, ""),
        )
        .unwrap();
        fs::write(
            root.join("manifest.json"),
            "{\"schema_version\": 1, \"modules\": [\"contracts/queue.qv\"]}\n",
        )
        .unwrap();
        Self(root)
    }

    fn src(&self) -> PathBuf {
        self.0.join("src")
    }

    fn quirin(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn pin(&self, extra: &[&str]) -> Output {
        let mut args = vec!["pin", "--source-root", "src", "--modules", "contracts"];
        args.extend_from_slice(extra);
        self.quirin(&args)
    }

    fn audit(&self, report: &str) -> Value {
        succeeded(&self.quirin(&[
            "contracts",
            "--source-root",
            "src",
            "--contract-manifest",
            "manifest.json",
            "--report",
            report,
        ]));
        self.read(&report.replace(".json", ".contracts.json"))["contract_revision"].clone()
    }

    fn read(&self, path: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(path)).unwrap()).unwrap()
    }

    fn replace(&self, old: &str, new: &str) {
        let path = self.src().join("queue.c");
        let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(text.matches(old).count(), 1, "{old}");
        fs::write(path, text.replacen(old, new, 1)).unwrap();
    }

    fn vcs(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(self.src())
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, message: &str) -> String {
        self.vcs(&["add", "-A"]);
        self.vcs(&["commit", "-q", "-m", message]);
        self.vcs(&["rev-parse", "HEAD"])
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn succeeded(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn compare_reports_pinned_contract_moving_between_reviewed_identities() {
    if !clang_available() {
        return;
    }
    let tree = Tree::new();
    tree.vcs(&["init", "-q"]);
    let rev_a = tree.commit("A");
    succeeded(&tree.pin(&[]));

    // Revision B: `box_drop` gets a second reviewed identity; every other
    // contract shares one identity across A and B.
    tree.replace(BOX_DROP_A, BOX_DROP_B);
    let rev_b = tree.commit("B");
    succeeded(&tree.pin(&[]));

    // Audit at B, then check out A and audit at A.
    let section_b = tree.audit("at-b/r.json");
    assert!(section_b["pin_mismatches"].as_array().unwrap().is_empty());
    tree.vcs(&["checkout", "-q", &rev_a]);
    let section_a = tree.audit("at-a/r.json");
    assert!(section_a["pin_mismatches"].as_array().unwrap().is_empty());

    // 1. Comparing A -> B reports `box_drop` as changed with both reviewed
    // identities, and does NOT report `box_keep` (same identity in both runs).
    let stdout = succeeded(&tree.quirin(&[
        "compare",
        "--before",
        "at-a/r.json",
        "--after",
        "at-b/r.json",
        "--output",
        "compare-ab.json",
    ]));
    assert!(
        stdout.contains("contracts in force +0 -0 ~1"),
        "expected ~1 changed contract in summary: {stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "compare contract identity: box_drop: git {rev_a} -> git {rev_b}"
        )),
        "expected identity transition line in summary: {stdout}"
    );
    assert!(
        !stdout.contains("box_keep"),
        "identical reviewed identity must stay quiet: {stdout}"
    );

    let report = tree.read("compare-ab.json");
    assert_eq!(report["counts"]["contracts_changed"], 1);
    assert_eq!(report["counts"]["contracts_reviewed_identity_changed"], 1);

    let changed = report["contracts_in_force"]["changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0]["function"], "box_drop");
    assert_eq!(changed[0]["before_reviewed_at"][0]["revision"], rev_a);
    assert_eq!(changed[0]["after_reviewed_at"][0]["revision"], rev_b);

    let moved = report["contracts_in_force"]["reviewed_identity_changed"]
        .as_array()
        .unwrap();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0]["function"], "box_drop");
    assert_eq!(moved[0]["before_reviewed_at"][0]["revision"], rev_a);
    assert_eq!(moved[0]["after_reviewed_at"][0]["revision"], rev_b);

    // 2. Comparing A -> A (identical matched_reviewed_at) reports zero changes
    // and emits no identity transition line.
    let same_stdout = succeeded(&tree.quirin(&[
        "compare",
        "--before",
        "at-a/r.json",
        "--after",
        "at-a/r.json",
        "--output",
        "compare-aa.json",
    ]));
    assert!(
        same_stdout.contains("contracts in force +0 -0 ~0"),
        "expected ~0 changed contracts for identical runs: {same_stdout}"
    );
    assert!(
        !same_stdout.contains("compare contract identity:"),
        "expected no identity line for identical runs: {same_stdout}"
    );
    let same_report = tree.read("compare-aa.json");
    assert_eq!(same_report["counts"]["contracts_changed"], 0);
    assert_eq!(
        same_report["counts"]["contracts_reviewed_identity_changed"],
        0
    );
    assert!(
        same_report["contracts_in_force"]["changed"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        same_report["contracts_in_force"]["reviewed_identity_changed"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // 3. Existing mode/status/digest change detection is preserved: making
    // `box_drop` flexible at A changes mode/status/digest and is still
    // reported as changed.
    let qv_path = tree.0.join("contracts/queue.qv");
    let qv_text = fs::read_to_string(&qv_path).unwrap();
    let updated_qv = qv_text.replacen(
        "extern fn box_drop(item: ptr<mut, u8>) -> unit\ncontract {\n",
        &format!("extern fn box_drop(item: ptr<mut, u8>) -> unit\ncontract {{\n{FLEXIBLE_MARKER}"),
        1,
    );
    assert_ne!(qv_text, updated_qv, "box_drop contract block not found");
    fs::write(&qv_path, updated_qv).unwrap();
    let _ = tree.audit("at-a-flex/r.json");

    let flex_stdout = succeeded(&tree.quirin(&[
        "compare",
        "--before",
        "at-a/r.json",
        "--after",
        "at-a-flex/r.json",
        "--output",
        "compare-flex.json",
    ]));
    assert!(
        flex_stdout.contains("contracts in force +0 -0 ~1"),
        "expected ~1 changed contract for mode/status/digest change: {flex_stdout}"
    );
    let flex_report = tree.read("compare-flex.json");
    assert_eq!(flex_report["counts"]["contracts_changed"], 1);
    let flex_changed = flex_report["contracts_in_force"]["changed"]
        .as_array()
        .unwrap();
    assert_eq!(flex_changed.len(), 1);
    assert_eq!(flex_changed[0]["function"], "box_drop");
    assert_eq!(flex_changed[0]["before"]["mode"], "pinned");
    assert_eq!(flex_changed[0]["after"]["mode"], "flexible");
}
