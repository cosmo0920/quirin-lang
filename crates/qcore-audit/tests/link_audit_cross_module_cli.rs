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

#[test]
fn link_resolution_accepts_valid_v1_and_refuses_bad_schema_or_conflicting_link_map() {
    let root = unique_temp_dir("link-resolution");
    let (fragments_dir, _, callee_c) = extract_two_unit_fixture(&root);
    let report_path = root.join("report.json");

    // 1. Valid `quirin-link-resolution/1` artifact succeeds.
    let valid_res = root.join("link-resolution.json");
    fs::write(
        &valid_res,
        serde_json::to_string_pretty(&json!({
            "schema": "quirin-link-resolution/1",
            "executable": {
                "path": "/tmp/app",
                "sha256": "0123456789abcdef"
            },
            "symbols": [
                {
                    "name": "ext_helper",
                    "decision": "derived",
                    "home_unit": callee_c.to_string_lossy(),
                    "reason": null
                },
                {
                    "name": "truly_missing",
                    "decision": "refused",
                    "home_unit": null,
                    "reason": "no-definition"
                }
            ]
        }))
        .unwrap(),
    )
    .expect("write valid link-resolution.json");

    run_link_audit(&[
        "--fragments-dir".to_owned(),
        fragments_dir.to_string_lossy().into_owned(),
        "--report".to_owned(),
        report_path.to_string_lossy().into_owned(),
        "--link-resolution".to_owned(),
        valid_res.to_string_lossy().into_owned(),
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
        err_schema.contains("unsupported link-resolution schema"),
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
        valid_res.to_string_lossy().into_owned(),
    ])
    .expect_err("conflicting --link-map and --link-resolution must fail-closed");
    assert!(
        err_conflict.contains("not both"),
        "unexpected conflict error: {err_conflict}"
    );

    let _ = fs::remove_dir_all(&root);
}
