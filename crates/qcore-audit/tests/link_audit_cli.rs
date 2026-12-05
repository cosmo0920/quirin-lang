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

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::function_fragment::BINARY_MAGIC;
use qcore_c_gateway::function_linker::LinkAuditReport;
use qcore_schemas::verdict::Verdict;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-link-audit-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn extract_and_link_audit_cli_round_trip_with_binary_qc() {
    let scratch = Scratch::new();
    let unit_a = scratch.0.join("unit_a.c");
    let unit_b = scratch.0.join("unit_b.c");
    let fragments_dir = scratch.0.join("fragments");
    let report_path = scratch.0.join("report.json");

    fs::write(
        &unit_a,
        "static int leaf(int x) { return x + 1; }\nint caller_a(int x) { return leaf(x); }\n",
    )
    .unwrap();
    fs::write(&unit_b, "void empty_b(void) { return; }\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_quirin-audit");
    let extract = Command::new(bin)
        .args([
            "extract",
            "--jobs",
            "2",
            "--verbose",
            "--out-dir",
            fragments_dir.to_str().unwrap(),
            unit_a.to_str().unwrap(),
            unit_b.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        extract.status.success(),
        "extract failed: {}",
        String::from_utf8_lossy(&extract.stderr)
    );
    let extract_stderr = String::from_utf8_lossy(&extract.stderr);
    assert!(
        extract_stderr.contains("[extract]"),
        "expected verbose extract log on stderr, got: {extract_stderr}"
    );

    // Every emitted `.qc` manifest and function object must use the binary QC header.
    let manifests: Vec<_> = fs::read_dir(fragments_dir.join("manifests"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(manifests.len(), 2);
    for path in &manifests {
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[0..2], &BINARY_MAGIC);
    }
    let objects: Vec<_> = fs::read_dir(fragments_dir.join("objects"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(objects.len(), 3);
    for path in &objects {
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[0..2], &BINARY_MAGIC);
    }

    let link = Command::new(bin)
        .args([
            "link-audit",
            "--verbose",
            "--fragments-dir",
            fragments_dir.to_str().unwrap(),
            "--report",
            report_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        link.status.success(),
        "link-audit failed: stdout={} stderr={}",
        String::from_utf8_lossy(&link.stdout),
        String::from_utf8_lossy(&link.stderr)
    );
    let link_stderr = String::from_utf8_lossy(&link.stderr);
    assert!(
        link_stderr.contains("[link-audit] plan built"),
        "expected verbose planning log on stderr, got: {link_stderr}"
    );
    assert!(
        link_stderr.contains("[link-audit] scc [1/3]"),
        "expected verbose per-SCC audit log on stderr, got: {link_stderr}"
    );
    assert!(
        link_stderr.contains("[link-audit] audited 3 function(s)"),
        "expected verbose link-audit summary log on stderr, got: {link_stderr}"
    );
    assert!(
        link_stderr.contains("[function-audit] starting final step: 3 audited function(s)"),
        "expected verbose function-audit step log on stderr, got: {link_stderr}"
    );
    assert!(
        link_stderr.contains("[function-audit]   Safe "),
        "expected per-function audited leaf log under [function-audit], got: {link_stderr}"
    );
    let link_stdout = String::from_utf8_lossy(&link.stdout);
    assert!(
        link_stdout.contains("function-audit: verdict=Safe"),
        "expected function-audit summary on stdout, got: {link_stdout}"
    );

    let report: LinkAuditReport = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(report.verdict, Verdict::Safe);
    assert_eq!(report.stats.unit_count, 2);
    assert_eq!(report.stats.function_count, 3);
    assert_eq!(report.stats.peak_loaded_fragments, 1);
    assert_eq!(report.stats.relinked_functions, 0);
}

#[test]
fn isolated_unit_request_worker_emits_binary_qc_and_json_receipt() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let scratch = Scratch::new();
    let unit = scratch.0.join("iso.c");
    let fragments_dir = scratch.0.join("fragments");
    let req_path = scratch.0.join("req.json");
    fs::write(&unit, "int isolated_fn(int x) { return x; }\n").unwrap();
    let req = qcore_audit::link_audit::UnitExtractRequest {
        unit_label: "iso.c".into(),
        file: unit.clone(),
        directory: scratch.0.clone(),
        command: format!("clang -std=c11 -c {}", unit.display()),
        task_digest: "a".repeat(64),
        contracts_file: None,
        parity: None,
    };
    fs::write(&req_path, serde_json::to_vec(&req).unwrap()).unwrap();

    let bin = env!("CARGO_BIN_EXE_quirin-audit");
    let out = Command::new(bin)
        .args([
            "extract",
            "--out-dir",
            fragments_dir.to_str().unwrap(),
            "--unit-request",
            req_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "isolated worker failed: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let receipt: qcore_audit::link_audit::UnitExtractReceipt =
        serde_json::from_slice(out.stdout.trim_ascii()).unwrap();
    assert_eq!(receipt.function_count, 1);
    assert!(receipt.total_fragment_bytes > 0);
    let manifest_bytes = fs::read(
        fragments_dir
            .join("manifests")
            .join(format!("{}.qc", receipt.manifest_id)),
    )
    .unwrap();
    assert_eq!(&manifest_bytes[0..2], &BINARY_MAGIC);
}
