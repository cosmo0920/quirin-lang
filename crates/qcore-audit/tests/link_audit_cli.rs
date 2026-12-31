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
    // Card FRAGMENT-SYMBOL-TABLE: the two units use nothing they do not define.
    let symbols = report.undefined_symbols.expect("link-audit lists symbols");
    assert!(symbols.undefined.is_empty(), "{symbols:?}");
    assert!(symbols.complete.values().all(|complete| *complete));
    assert!(link_stderr.contains("[link-audit] 0 symbol(s) stay undefined"));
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
        plugin_links_file: None,
        worker_plugin_links_sha256: None,
        sync_facts_file: None,
        parity: None,
        member_facts_file: None,
        worker_member_facts_qm_file: None,
        worker_member_facts_qm_sha256: None,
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

#[test]
fn source_diagnostic_survives_extraction_and_cached_publication() {
    let scratch = Scratch::new();
    let file = scratch.0.join("sample.c");
    let header = scratch.0.join("declarations.h");
    let db = scratch.0.join("compile_commands.json");
    let contracts = scratch.0.join("contracts.json");
    let fragments = scratch.0.join("fragments");
    let report = scratch.0.join("report.json");

    fs::write(
        &header,
        (0..30)
            .map(|i| format!("extern int value_{i};\n"))
            .collect::<String>(),
    )
    .unwrap();
    fs::write(&file, "#include \"declarations.h\"\nvoid *acquire(void);\nvoid sample(void) {\n    void *p = acquire();\n    return;\n}\n").unwrap();
    fs::write(scratch.0.join("acquire.qv"), "module contract;\nextern fn acquire() -> ptr<mut, u8> contract { requires resource_contract_v1; requires resource_revision(flexible); ensures normal resource_return_owned(nonnull); };\n").unwrap();
    fs::write(
        &contracts,
        r#"{"schema_version":1,"modules":["acquire.qv"]}"#,
    )
    .unwrap();
    fs::write(
        &db,
        serde_json::to_vec(&serde_json::json!([{
            "file":file, "directory":scratch.0, "command":"clang -std=c11 -c sample.c"
        }]))
        .unwrap(),
    )
    .unwrap();
    let bin = env!("CARGO_BIN_EXE_quirin-audit");
    let extract = Command::new(bin)
        .current_dir(&scratch.0)
        .arg("extract")
        .arg("--compile-db")
        .arg(&db)
        .arg("--contracts")
        .arg("contracts.json")
        .arg("--out-dir")
        .arg(&fragments)
        .output()
        .unwrap();
    assert!(
        extract.status.success(),
        "{}",
        String::from_utf8_lossy(&extract.stderr)
    );

    // Both a fresh link and a component-cache hit must use the snapshot captured at extraction.
    fs::write(&file, "changed since extraction\n").unwrap();
    for cached in [false, true] {
        let link = Command::new(bin)
            .current_dir(&scratch.0)
            .args(["link-audit", "--verbose", "--fragments-dir"])
            .arg(&fragments)
            .arg("--report")
            .arg(&report)
            .arg("--contracts")
            .arg("contracts.json")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&link.stdout);
        let stderr = String::from_utf8_lossy(&link.stderr);
        assert!(report.exists(), "{stdout}\n{stderr}");
        let result: LinkAuditReport = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        let leaf = result
            .functions
            .values()
            .find(|leaf| leaf.function == "sample")
            .unwrap();
        assert_eq!(result.stats.cached_components > 0, cached);
        let undefined = &result.undefined_symbols.as_ref().unwrap().undefined;
        assert_eq!(undefined.len(), 1, "{undefined:?}");
        assert_eq!(undefined[0].symbol, "acquire");
        assert!(undefined[0].declared_contract);
        assert_eq!(leaf.verdict, Verdict::Unsafe, "{stdout}\n{stderr}");
        let d = leaf
            .diagnostics
            .iter()
            .find(|d| d.message.starts_with("Leak"))
            .unwrap();
        assert!(d.line > 30);
        let presentation = d.presentation.as_ref().unwrap();
        assert!(
            presentation.description.ends_with("sample.c:4"),
            "{presentation:?}"
        );
        assert!(
            presentation.site.ends_with("sample.c:5"),
            "{presentation:?}"
        );
        assert_eq!(
            presentation.line_space,
            qcore_c_gateway::diagnostic_presentation::LineSpace::Preprocessed
        );
        assert_eq!(presentation.snippet.as_deref(), Some("return;"));
        for output in [&stdout, &stderr] {
            assert!(output.contains(&d.display()), "{output}");
        }
    }
}

/// Extract and link the brief's two files; returns the caller's row and the
/// refusal kinds the report states for it.
fn link_two_files(caller: &str, options: Option<[&[&str]; 2]>) -> (Verdict, Vec<String>, String) {
    let scratch = Scratch::new();
    let root = scratch.0.canonicalize().unwrap();
    let (home_path, caller_path) = (root.join("h.c"), root.join("c.c"));
    let (fragments, report) = (root.join("fragments"), root.join("report.json"));
    fs::write(&home_path, "int helper(int x) { return x + 1; }\n").unwrap();
    fs::write(&caller_path, caller).unwrap();
    let bin = env!("CARGO_BIN_EXE_quirin-audit");
    let mut extract = Command::new(bin);
    extract.arg("extract").arg("--out-dir").arg(&fragments);
    if let Some(options) = options {
        // Build flags require the configured Clang itself, and a bare `clang`
        // may name another one on PATH.
        let clang = qcore_c_gateway::clang_command().unwrap();
        let driver = clang.get_program().to_str().unwrap();
        let rows = [&home_path, &caller_path]
            .into_iter()
            .zip(options)
            .map(|(file, options)| {
                let mut arguments = vec![driver.to_owned()];
                if !options.iter().any(|option| option.starts_with("-std=")) {
                    arguments.push("-std=c17".to_owned());
                }
                arguments.extend(options.iter().map(|option| (*option).to_owned()));
                arguments.extend(["-c".to_owned(), file.display().to_string()]);
                serde_json::json!({
                    "directory": root, "file": file, "arguments": arguments
                })
            })
            .collect::<Vec<_>>();
        let database = root.join("compile_commands.json");
        fs::write(&database, serde_json::to_vec(&rows).unwrap()).unwrap();
        extract.arg("--compile-db").arg(&database);
    } else {
        extract.arg(&home_path).arg(&caller_path);
    }
    let extracted = extract.output().unwrap();
    assert!(
        extracted.status.success(),
        "{}",
        String::from_utf8_lossy(&extracted.stderr)
    );
    let labels = format!("{}", home_path.display());
    let map = root.join("map.json");
    fs::write(
        &map,
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "premise": "fixture",
            "symbols": [{"function": "helper", "home_unit": labels}],
        }))
        .unwrap(),
    )
    .unwrap();
    let linked = Command::new(bin)
        .arg("link-audit")
        .arg("--fragments-dir")
        .arg(&fragments)
        .arg("--link-map")
        .arg(&map)
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&linked.stderr).into_owned();
    let report: LinkAuditReport = serde_json::from_slice(
        &fs::read(&report).unwrap_or_else(|error| panic!("{error}: {stderr}")),
    )
    .unwrap();
    let (name, row) = report
        .functions
        .iter()
        .find(|(_, row)| row.function == "caller")
        .unwrap();
    let refusals = report
        .cross_unit_link_refusals
        .get(name)
        .into_iter()
        .flatten()
        .map(|refusal| {
            let text = format!("{refusal:?}");
            text[..text.find(' ').unwrap_or(text.len())].to_owned()
        })
        .collect();
    let diagnostics = format!("{:?}", row.diagnostics);
    (row.verdict, refusals, diagnostics)
}

/// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: two correct files link, from
/// source files and through a compile database.
#[test]
fn two_correct_files_link_from_sources_and_through_a_compile_database() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let caller = "int helper(int x);\nint caller(int y) { return helper(y); }\n";
    let wrong = "int helper(int *x);\nint caller(int *y) { return helper(y); }\n";
    let none = Vec::<String>::new();

    let (verdict, refusals, _) = link_two_files(caller, None);
    assert_eq!((verdict, refusals), (Verdict::Safe, none.clone()));
    // Through a database the import is admitted too, but Stage 1 saw a call to
    // a function without a contract, and a relink never improves that row
    // (rule 110, `relink_never_promotes`).
    for options in [
        [&["-DA=1", "-Wall"][..], &["-g", "-DA"][..]],
        [&["-std=c17"][..], &["-std=c17"][..]],
    ] {
        let (verdict, refusals, diagnostics) = link_two_files(caller, Some(options));
        assert_eq!((verdict, refusals), (Verdict::Unknown, none.clone()));
        assert!(
            diagnostics.contains("uncontracted function"),
            "{diagnostics}"
        );
    }

    let refused = |caller, options, kind: &str| {
        let (verdict, refusals, _) = link_two_files(caller, options);
        assert_eq!(
            (verdict, refusals),
            (Verdict::Unknown, vec![kind.to_owned()])
        );
    };
    refused(wrong, None, "RefusedSignatureMismatch");
    refused(wrong, Some([&[], &[]]), "RefusedSignatureMismatch");
    refused(
        caller,
        Some([&["-DA=1"], &["-DA=2"]]),
        "RefusedConfigMismatch",
    );
    refused(
        caller,
        Some([&["-std=c11"], &["-std=gnu11"]]),
        "RefusedConfigMismatch",
    );
    // Two units of one stated target.
    let windows: &[&str] = &["--target=x86_64-pc-windows-msvc"];
    let (_, refusals, _) = link_two_files(caller, Some([windows, windows]));
    assert_eq!(refusals, none);
    // Only one of the two targets can be the frontend's default.
    refused(
        caller,
        Some([
            &["--target=x86_64-pc-linux-gnu"],
            &["--target=x86_64-pc-windows-msvc"],
        ]),
        "RefusedTargetMismatch",
    );
}
