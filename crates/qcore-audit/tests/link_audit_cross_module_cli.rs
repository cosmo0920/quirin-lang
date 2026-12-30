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

//! Integration tests for card **CLIW1**: opt-in cross-module fragment linking
//! CLI wiring on `quirin-audit link-audit`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_audit::cross_module_link_cli::{
    CROSS_MODULE_POINTERS_SCHEMA, CrossModulePointersReport, UNDEFINED_SYMBOLS_SCHEMA,
    UndefinedSymbolsReport, partial_link_manifests,
};
use qcore_audit::link_audit::{run_clear_cache, run_extract, run_link_audit};
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::fragment_partial_link::{ObligationState, PartialLinkObject};
use qcore_c_gateway::function_fragment::BinaryFragmentStore;
use qcore_schemas::verdict::Verdict;
use serde_json::json;

fn unique_temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qcore-audit-cliw1-{label}-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Extract two small C units (`caller.c` and `callee.c`) into `fragments_dir`:
/// - `caller.c`: defines external `call_all` which calls `local_ok` (same-unit
///   static), `ext_helper` (defined external in `callee.c`), `static_secret`
///   (defined static in `callee.c`), and `truly_missing` (nowhere defined).
/// - `callee.c`: defines external `ext_helper` and static `static_secret`.
fn extract_two_unit_fixture(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let caller_c = root.join("caller.c");
    let callee_c = root.join("callee.c");
    let fragments_dir = root.join("fragments");

    fs::write(
        &caller_c,
        r#"
extern int ext_helper(int x);
extern int static_secret(int x);
extern int truly_missing(int x);

static int local_ok(int x) {
    return x + 1;
}

int call_all(int x) {
    int a = local_ok(x);
    int b = ext_helper(a);
    int c = static_secret(b);
    return truly_missing(c);
}
"#,
    )
    .expect("write caller.c");

    fs::write(
        &callee_c,
        r#"
static int static_secret(int x) {
    return x * 2;
}

int ext_helper(int x) {
    return static_secret(x) + 1;
}
"#,
    )
    .expect("write callee.c");

    run_extract(&[
        "--out-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        caller_c.to_string_lossy().into_owned(),
        callee_c.to_string_lossy().into_owned(),
    ])
    .expect("extract two units");

    (fragments_dir, caller_c, callee_c)
}

#[test]
fn default_link_audit_without_new_flags_is_unchanged_and_writes_no_extra_artifacts() {
    let root = unique_temp_dir("default-unchanged");
    let (fragments_dir, _, _) = extract_two_unit_fixture(&root);

    let report_a = root.join("report-a.json");
    let report_b = root.join("report-b.json");

    let res_a = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_a.to_string_lossy().into_owned(),
    ])
    .expect("first default link-audit");

    // Clear only the verdict cache so both runs execute cold and produce
    // byte-for-byte identical stats and serialized JSON reports.
    run_clear_cache(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--verdicts-only".to_owned(),
    ])
    .expect("clear verdict cache");

    let res_b = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_b.to_string_lossy().into_owned(),
    ])
    .expect("second default link-audit");

    assert_eq!(res_a, res_b);
    assert_eq!(
        fs::read(&report_a).expect("read report_a"),
        fs::read(&report_b).expect("read report_b"),
        "default link-audit report must be byte-for-byte identical"
    );
    assert!(
        !fragments_dir.join("cross-module-pointers.json").exists(),
        "disabled cross-module pointer linker must not write default artifact"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn list_undefined_and_undefined_out_report_unresolved_and_resolved_external_callees() {
    let root = unique_temp_dir("list-undefined");
    let (fragments_dir, _, callee_c) = extract_two_unit_fixture(&root);
    let undefined_out = root.join("undefined.json");
    let report_path = root.join("report.json");

    run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--list-undefined".to_owned(),
        "--undefined-out".to_owned(),
        undefined_out.to_string_lossy().into_owned(),
    ])
    .expect("link-audit with --list-undefined and --undefined-out");

    let bytes = fs::read(&undefined_out).expect("read undefined.json");
    let listing: UndefinedSymbolsReport =
        serde_json::from_slice(&bytes).expect("parse UndefinedSymbolsReport");

    assert_eq!(listing.schema, UNDEFINED_SYMBOLS_SCHEMA);
    assert_eq!(listing.unit_count, 2);
    assert_eq!(listing.resolved_symbols, vec!["ext_helper"]);
    assert_eq!(
        listing.undefined_symbols,
        vec!["static_secret", "truly_missing"]
    );
    assert_eq!(listing.resolved_count, 1);
    assert_eq!(listing.unresolved_count, 2);

    let ext_entry = listing
        .entries
        .iter()
        .find(|e| e.symbol == "ext_helper")
        .expect("ext_helper entry");
    assert_eq!(ext_entry.status, "resolved");
    assert_eq!(
        ext_entry.resolved_home_unit.as_deref(),
        Some(callee_c.to_string_lossy().as_ref())
    );

    let static_entry = listing
        .entries
        .iter()
        .find(|e| e.symbol == "static_secret")
        .expect("static_secret entry");
    assert_eq!(static_entry.status, "internal_only");
    assert!(static_entry.resolved_home_unit.is_none());

    let missing_entry = listing
        .entries
        .iter()
        .find(|e| e.symbol == "truly_missing")
        .expect("truly_missing entry");
    assert_eq!(missing_entry.status, "undefined");
    assert!(missing_entry.resolved_home_unit.is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn partial_link_writes_valid_order_independent_object_and_never_promotes_waiting_rows() {
    let root = unique_temp_dir("partial-link");
    let (fragments_dir, caller_c, _) = extract_two_unit_fixture(&root);
    let partial_out = root.join("partial-link.json");
    let report_path = root.join("report.json");

    let audit_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--partial-link".to_owned(),
        partial_out.to_string_lossy().into_owned(),
    ])
    .expect("link-audit with --partial-link");

    let bytes = fs::read(&partial_out).expect("read partial-link.json");
    let partial: PartialLinkObject =
        serde_json::from_slice(&bytes).expect("parse PartialLinkObject");

    // `ext_helper` is uniquely defined with External linkage; `truly_missing`
    // stays undefined; `static_secret` is refused as Internal.
    assert!(partial.defined.contains_key("ext_helper"));
    assert!(partial.undefined.contains("truly_missing"));
    assert!(partial.refused_symbols.contains_key("static_secret"));

    let caller_row = format!("{}::call_all", caller_c.to_string_lossy());
    assert!(partial.rows.contains_key(&caller_row));
    // Waiting obligations must never be promoted to Discharged or Safe.
    for ob in &partial.rows[&caller_row].obligations {
        assert!(!matches!(ob.state, ObligationState::Discharged { .. }));
    }
    assert_ne!(partial.partial_verdict(&caller_row), Verdict::Safe);
    assert_ne!(
        partial.finalize_no_undefined().get(&caller_row),
        Some(&Verdict::Safe)
    );

    // Verify order independence directly against reversed manifest order.
    let store = BinaryFragmentStore::new(&fragments_dir, MAX_OBJECT_BYTES).expect("open store");
    let mut manifests = store
        .list_manifests()
        .expect("list manifests")
        .iter()
        .map(|id| store.read_manifest(id).expect("read manifest"))
        .collect::<Vec<_>>();
    let base_verdicts: BTreeMap<String, Verdict> = audit_report
        .functions
        .iter()
        .map(|(k, v)| (k.clone(), v.verdict))
        .collect();
    manifests.reverse();
    let reversed = partial_link_manifests(&manifests, &base_verdicts);
    assert_eq!(partial, reversed, "partial link must be order-independent");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cross_module_pointers_enabled_writes_valid_report_and_disabled_writes_nothing() {
    let root = unique_temp_dir("cross-module-pointers");
    let (fragments_dir, _, _) = extract_two_unit_fixture(&root);
    let report_path = root.join("report.json");
    let disabled_out = root.join("should-not-exist.json");
    let enabled_out = root.join("pointers.json");

    // Disabled mode: even with --cross-module-pointers-out provided, without
    // --cross-module-pointers nothing runs and nothing is written.
    run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--cross-module-pointers-out".to_owned(),
        disabled_out.to_string_lossy().into_owned(),
    ])
    .expect("disabled cross-module-pointers run");
    assert!(!disabled_out.exists());
    assert!(!fragments_dir.join("cross-module-pointers.json").exists());

    // Enabled mode: writes valid JSON report to --cross-module-pointers-out.
    run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--cross-module-pointers".to_owned(),
        "--cross-module-pointers-out".to_owned(),
        enabled_out.to_string_lossy().into_owned(),
    ])
    .expect("enabled cross-module-pointers run");

    let bytes = fs::read(&enabled_out).expect("read pointers.json");
    let ptr_report: CrossModulePointersReport =
        serde_json::from_slice(&bytes).expect("parse CrossModulePointersReport");
    assert_eq!(ptr_report.schema, CROSS_MODULE_POINTERS_SCHEMA);
    assert!(ptr_report.enabled);
    assert_eq!(ptr_report.closed_units.len(), 2);
    assert_eq!(
        ptr_report.place_count,
        ptr_report.discharged_count + ptr_report.unknown_count
    );

    let _ = fs::remove_dir_all(&root);
}

fn write_bound_file(path: &Path, bytes: &[u8]) -> String {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, bytes).expect("write bound file");
    qcore_schemas::sha256_hex(bytes)
}

struct LinkResolutionFixture {
    artifact_path: PathBuf,
    exe_path: PathBuf,
}

#[allow(clippy::too_many_arguments)]
fn write_real_link_resolution_artifact(
    root: &Path,
    name: &str,
    caller_c: &Path,
    callee_c: &Path,
    caller_linked: bool,
    callee_linked: bool,
    dynamic_relocations: u64,
    extra_unextracted_def: bool,
) -> LinkResolutionFixture {
    let link_dir = root.join(format!("link-{name}"));
    fs::create_dir_all(&link_dir).expect("create link dir");

    let exe_path = link_dir.join("app.elf");
    let link_txt_path = link_dir.join("link.txt");
    let map_path = link_dir.join("app.map");
    let driver_path = link_dir.join("clang");
    let linker_path = link_dir.join("ld");
    let caller_o_path = link_dir.join("caller.o");
    let callee_o_path = link_dir.join("callee.o");

    let exe_sha = write_bound_file(&exe_path, b"elf-executable-bytes");
    let link_txt_sha = write_bound_file(&link_txt_path, b"clang caller.o callee.o -o app.elf");
    let map_sha = write_bound_file(&map_path, b"0x1000 ext_helper\n");
    let driver_sha = write_bound_file(&driver_path, b"driver-binary");
    let linker_sha = write_bound_file(&linker_path, b"linker-binary");
    let caller_o_sha = write_bound_file(&caller_o_path, b"caller-object-bytes");
    let callee_o_sha = write_bound_file(&callee_o_path, b"callee-object-bytes");

    let mut definitions = vec![json!({
        "input": "callee.o",
        "type": "function",
        "binding": "global",
        "visibility": "default",
    })];
    if extra_unextracted_def {
        definitions.push(json!({
            "input": "unextracted_shadow.o",
            "type": "function",
            "binding": "global",
            "visibility": "default",
        }));
    }

    let artifact_path = root.join(format!("link-resolution-{name}.json"));
    let artifact = json!({
        "schema": "quirin-link-resolution/1",
        "compile_database": {
            "sha256": "d".repeat(64)
        },
        "executable": {
            "path": exe_path,
            "sha256": exe_sha,
            "image": {
                "is_executable": true
            }
        },
        "link": {
            "directory": link_dir,
            "link_txt": link_txt_path,
            "link_txt_sha256": link_txt_sha,
            "map": map_path,
            "map_sha256": map_sha
        },
        "toolchain": {
            "driver": {
                "resolved": driver_path,
                "sha256": driver_sha
            },
            "linker": {
                "resolved": linker_path,
                "sha256": linker_sha
            }
        },
        "inputs": [
            {
                "label": "caller.o",
                "sha256": caller_o_sha,
                "configurations": [0]
            },
            {
                "label": "callee.o",
                "sha256": callee_o_sha,
                "configurations": [1]
            }
        ],
        "configurations": [
            {
                "id": 0,
                "file": caller_c,
                "directory": root,
                "command_sha256": "1".repeat(64),
                "linked": caller_linked,
                "reproduction": if caller_linked { "equal" } else { "differs" }
            },
            {
                "id": 1,
                "file": callee_c,
                "directory": root,
                "command_sha256": "2".repeat(64),
                "linked": callee_linked,
                "reproduction": if callee_linked { "equal" } else { "differs" }
            }
        ],
        "symbols": [
            {
                "name": "ext_helper",
                "kind": "function",
                "decision": "derived",
                "home_unit": callee_c,
                "reason": null,
                "definition": {
                    "in": "executable",
                    "configuration": 1,
                    "type": "function",
                    "binding": "global",
                    "visibility": "default"
                },
                "definitions": definitions,
                "executable": {
                    "in_definer_text": true,
                    "dynamic_relocations": dynamic_relocations
                }
            },
            {
                "name": "truly_missing",
                "kind": "function",
                "decision": "refused",
                "home_unit": null,
                "reason": "no-definition",
                "definition": {},
                "definitions": [],
                "executable": {
                    "in_definer_text": false,
                    "dynamic_relocations": 0
                }
            }
        ]
    });
    fs::write(
        &artifact_path,
        serde_json::to_string_pretty(&artifact).unwrap(),
    )
    .expect("write link-resolution artifact");
    LinkResolutionFixture {
        artifact_path,
        exe_path,
    }
}

#[test]
fn link_resolution_accepts_valid_v1_and_refuses_bad_schema_or_conflicting_link_map() {
    let root = unique_temp_dir("link-resolution");
    let (fragments_dir, caller_c, callee_c) = extract_two_unit_fixture(&root);
    let report_path = root.join("report.json");

    // 1. Valid `quirin-link-resolution/1` artifact with verified bound digests succeeds.
    let valid_res = write_real_link_resolution_artifact(
        &root, "valid", &caller_c, &callee_c, true, true, 0, false,
    );

    run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        valid_res.artifact_path.to_string_lossy().into_owned(),
    ])
    .expect("link-audit with valid quirin-link-resolution/1");

    // 2. Wrong schema version is refused fail-closed.
    let bad_schema = root.join("bad-schema.json");
    fs::write(
        &bad_schema,
        serde_json::to_string_pretty(&json!({
            "schema": "quirin-link-resolution/2",
            "symbols": []
        }))
        .unwrap(),
    )
    .expect("write bad-schema.json");

    let err_schema = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        bad_schema.to_string_lossy().into_owned(),
    ])
    .expect_err("wrong schema must fail-closed");
    assert!(
        err_schema.contains("not a `quirin-link-resolution/1` artifact"),
        "unexpected error: {err_schema}"
    );

    // 3. Malformed JSON is refused fail-closed.
    let malformed = root.join("malformed.json");
    fs::write(&malformed, b"{not valid json").expect("write malformed.json");
    assert!(
        run_link_audit(&[
            "--fragments-dir".to_owned(),
            fragments_dir.to_string_lossy().into_owned(),
            "--link-resolution".to_owned(),
            malformed.to_string_lossy().into_owned(),
        ])
        .is_err()
    );

    // 4. Conflicting --link-map + --link-resolution is refused fail-closed.
    let dummy_map = root.join("link-map.json");
    fs::write(&dummy_map, b"{}").expect("write dummy link-map.json");
    let err_conflict = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-map".to_owned(),
        dummy_map.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        valid_res.artifact_path.to_string_lossy().into_owned(),
    ])
    .expect_err("conflicting --link-map and --link-resolution must fail-closed");
    assert!(
        err_conflict.contains("not both"),
        "unexpected conflict error: {err_conflict}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// Extract a clean two-unit compile-database fixture where `callee.c` is
/// compiled with `-DFLB_CORE=1` (a harmless macro difference that does not
/// change the C signature or record layouts) and `caller.c` is not.
fn extract_harmless_macro_diff_fixture(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let caller_c = root.join("caller.c");
    let callee_c = root.join("callee.c");
    let fragments_dir = root.join("fragments");
    let compile_db = root.join("compile_commands.json");

    fs::write(
        &caller_c,
        "extern int ext_helper(int x);\nint call_helper(int y) { return ext_helper(y); }\n",
    )
    .expect("write caller.c");
    fs::write(&callee_c, "int ext_helper(int x) { return x + 1; }\n").expect("write callee.c");

    let db = json!([
        {
            "directory": root,
            "file": caller_c,
            "command": format!("clang -std=c11 -c {}", caller_c.display())
        },
        {
            "directory": root,
            "file": callee_c,
            "command": format!("clang -std=c11 -DFLB_CORE=1 -c {}", callee_c.display())
        }
    ]);
    fs::write(&compile_db, serde_json::to_string_pretty(&db).unwrap())
        .expect("write compile_commands.json");

    run_extract(&[
        "--out-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--compile-db".to_owned(),
        compile_db.to_string_lossy().into_owned(),
    ])
    .expect("extract compile-db fixture");

    (fragments_dir, caller_c, callee_c)
}

#[test]
fn link_resolution_standing_admits_harmless_macro_diff_and_promotes_while_refusing_invalid_artifacts()
 {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let root = unique_temp_dir("linker-link-standing");
    let (fragments_dir, caller_c, callee_c) = extract_harmless_macro_diff_fixture(&root);
    let caller_qname = format!("{}::call_helper", caller_c.to_string_lossy());
    let callee_qname = format!("{}::ext_helper", callee_c.to_string_lossy());

    // 1. Missing standing (no --link-resolution, no --link-map): caller stays Unknown.
    let no_standing_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("no-standing.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit without standing");
    assert_eq!(
        no_standing_report.functions[&callee_qname].verdict,
        Verdict::Safe
    );
    assert_eq!(
        no_standing_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );

    // 2. Stated --link-map (no derived artifact): harmless macro diff is
    //    refused with RefusedConfigMismatch and caller stays Unknown.
    let link_map = root.join("stated-map.json");
    fs::write(
        &link_map,
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "premise": "stated test premise",
            "symbols": [
                {
                    "function": "ext_helper",
                    "home_unit": callee_c.to_string_lossy()
                }
            ]
        }))
        .unwrap(),
    )
    .expect("write stated-map.json");
    let stated_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-map".to_owned(),
        link_map.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("stated.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit with stated link-map");
    assert_eq!(
        stated_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );
    assert!(
        stated_report
            .cross_unit_link_refusals
            .get(&caller_qname)
            .is_some_and(|r| r.iter().any(|v| matches!(
                v,
                qcore_c_gateway::fragment_link_standing::LinkStandingVerdict::RefusedConfigMismatch { .. }
            ))),
        "stated map must refuse macro diff: {:?}",
        stated_report.cross_unit_link_refusals
    );

    // 3. Valid `quirin-link-resolution/1` artifact: harmless macro diff within
    //    one linked executable is admitted AND caller promotes from Unknown to Safe!
    let valid_res = write_real_link_resolution_artifact(
        &root, "valid", &caller_c, &callee_c, true, true, 0, false,
    );
    let valid_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        valid_res.artifact_path.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("valid.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit with valid link-resolution");
    assert_eq!(valid_report.functions[&callee_qname].verdict, Verdict::Safe);
    assert_eq!(
        valid_report.functions[&caller_qname].verdict,
        Verdict::Safe,
        "valid derived standing must admit harmless macro diff and promote caller; refusals={:?}",
        valid_report.cross_unit_link_refusals
    );
    assert_eq!(valid_report.verdict, Verdict::Safe);
    assert!(valid_report.cross_unit_link_refusals.is_empty());

    // 4. Tampered executable digest: refused fail-closed, caller stays Unknown.
    let tampered_res = write_real_link_resolution_artifact(
        &root, "tampered", &caller_c, &callee_c, true, true, 0, false,
    );
    fs::write(&tampered_res.exe_path, b"TAMPERED-EXECUTABLE-BYTES").expect("tamper exe");
    let tampered_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        tampered_res.artifact_path.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("tampered.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit with tampered digest");
    assert_eq!(
        tampered_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );
    assert!(
        tampered_report
            .cross_unit_link_refusals
            .get(&caller_qname)
            .is_some_and(|r| r
                .iter()
                .any(|v| v.refusal_reason().is_some_and(|msg| msg.contains("digest")))),
        "tampered digest must be recorded in refusals: {:?}",
        tampered_report.cross_unit_link_refusals
    );

    // 5. Dynamic relocation on callee: refused fail-closed, caller stays Unknown.
    let dynreloc_res = write_real_link_resolution_artifact(
        &root, "dynreloc", &caller_c, &callee_c, true, true, 1, false,
    );
    let dynreloc_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        dynreloc_res.artifact_path.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("dynreloc.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit with dynamic relocation");
    assert_eq!(
        dynreloc_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );
    assert!(
        dynreloc_report
            .cross_unit_link_refusals
            .get(&caller_qname)
            .is_some_and(|r| r.iter().any(|v| v
                .refusal_reason()
                .is_some_and(|msg| msg.contains("dynamic relocation")))),
        "dynamic relocation must be recorded in refusals: {:?}",
        dynreloc_report.cross_unit_link_refusals
    );

    // 6. Duplicate definition in an unextracted unit: refused fail-closed, caller stays Unknown.
    let dup_res = write_real_link_resolution_artifact(
        &root,
        "unextracted-dup",
        &caller_c,
        &callee_c,
        true,
        true,
        0,
        true,
    );
    let dup_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        dup_res.artifact_path.to_string_lossy().into_owned(),
        "--report".to_owned(),
        root.join("dup.json").to_string_lossy().into_owned(),
    ])
    .expect("link-audit with unextracted duplicate definition");
    assert_eq!(
        dup_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );
    assert!(
        dup_report
            .cross_unit_link_refusals
            .get(&caller_qname)
            .is_some_and(|r| r.iter().any(|v| v
                .refusal_reason()
                .is_some_and(|msg| msg.contains("more than one definition")))),
        "unextracted duplicate definition must be recorded in refusals: {:?}",
        dup_report.cross_unit_link_refusals
    );

    // 7. Unlinked caller configuration: refused fail-closed, caller stays Unknown.
    let unlinked_caller_res = write_real_link_resolution_artifact(
        &root,
        "unlinked-caller",
        &caller_c,
        &callee_c,
        false,
        true,
        0,
        false,
    );
    let unlinked_caller_report = run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        unlinked_caller_res
            .artifact_path
            .to_string_lossy()
            .into_owned(),
        "--report".to_owned(),
        root.join("unlinked-caller.json")
            .to_string_lossy()
            .into_owned(),
    ])
    .expect("link-audit with unlinked caller");
    assert_eq!(
        unlinked_caller_report.functions[&caller_qname].verdict,
        Verdict::Unknown
    );
    assert!(
        unlinked_caller_report
            .cross_unit_link_refusals
            .get(&caller_qname)
            .is_some_and(|r| r.iter().any(|v| v
                .refusal_reason()
                .is_some_and(|msg| msg.contains("not a linked, reproduced configuration")))),
        "unlinked caller must be recorded in refusals: {:?}",
        unlinked_caller_report.cross_unit_link_refusals
    );

    let _ = fs::remove_dir_all(&root);
}
