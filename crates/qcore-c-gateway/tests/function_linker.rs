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

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{
    BINARY_FORMAT_VERSION, BINARY_GUARD, BINARY_MAGIC, BinaryFragmentStore, extract_source_unit,
};
use qcore_c_gateway::function_linker::{ExternalLinkPremise, link_audit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, CCompilerDialect, analyze_legacy_c_translation_unit,
};
use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::verdict::Verdict;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-fn-linker-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> BinaryFragmentStore {
        BinaryFragmentStore::new(&self.0, MAX_OBJECT_BYTES).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn malloc_free_contracts() -> ResourceContracts {
    let mut contracts = ResourceContracts::default();
    contracts.insert_contract(
        "malloc",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::Owned { nullable: true },
            ..ResourceFunctionContract::default()
        },
    );
    contracts.insert_contract(
        "free",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Released { nullable: true }],
            result: ResourceReturnMode::None,
            ..ResourceFunctionContract::default()
        },
    );
    contracts
}

#[test]
fn binary_qc_format_is_compact_postcard_and_fail_closed_on_corruption() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = malloc_free_contracts();
    let source = r#"
void *alloc_one(void) {
    return malloc(16);
}
void drop_one(void *p) {
    free(p);
}
"#;
    let receipt = extract_source_unit(
        &store,
        "unit.c",
        "unit.c",
        source,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    assert_eq!(receipt.function_count, 2);

    // Inspect raw bytes of the manifest `.qc`: must be binary QC frame, not JSON.
    let manifest_bytes = fs::read(store.manifest_path(&receipt.manifest_id)).unwrap();
    assert_eq!(&manifest_bytes[0..2], &BINARY_MAGIC);
    assert_eq!(
        u16::from_be_bytes([manifest_bytes[2], manifest_bytes[3]]),
        BINARY_FORMAT_VERSION
    );
    assert_eq!(&manifest_bytes[4..8], &BINARY_GUARD);
    assert_eq!(manifest_bytes[8], 2); // UnitManifest kind
    assert_ne!(manifest_bytes[0], b'{');

    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    assert_eq!(manifest.functions.len(), 2);
    let frag_id = &manifest.functions[0].fragment_id;
    let frag_path = store.object_path(frag_id);
    let frag_bytes = fs::read(&frag_path).unwrap();
    assert_eq!(&frag_bytes[0..2], &BINARY_MAGIC);
    assert_eq!(frag_bytes[8], 1); // FunctionFragment kind

    // Truncation must be refused.
    fs::write(&frag_path, &frag_bytes[..frag_bytes.len() / 2]).unwrap();
    assert!(store.read_function(frag_id).is_err());

    // Trailing byte must be refused.
    let mut with_trailing = frag_bytes.clone();
    with_trailing.push(0x00);
    fs::write(&frag_path, &with_trailing).unwrap();
    assert!(store.read_function(frag_id).is_err());

    // Restore original bytes -> succeeds again.
    fs::write(&frag_path, &frag_bytes).unwrap();
    let decoded = store.read_function(frag_id).unwrap();
    assert_eq!(decoded.function, manifest.functions[0].function);
}

#[test]
fn scc_linker_audits_one_function_at_a_time_with_parity() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = malloc_free_contracts();
    let source = r#"
static void *make_buf(void) {
    return malloc(64);
}
static void free_buf(void *p) {
    free(p);
}
int ok_entry(void) {
    void *p = make_buf();
    if (!p) {
        return -1;
    }
    free_buf(p);
    return 0;
}
int leak_entry(void) {
    void *p = make_buf();
    if (!p) {
        return -1;
    }
    return 0;
}
"#;
    // Reference whole-TU analysis.
    let reference = analyze_legacy_c_translation_unit(source, "ok_entry", &contracts).unwrap();

    // Linker-like extraction + function-by-function SCC audit.
    let receipt = extract_source_unit(
        &store,
        "pipeline.c",
        "pipeline.c",
        source,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        &[manifest],
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();

    // Acyclic call graph => strictly 1 binary `.qc` fragment resident at a time!
    assert_eq!(report.stats.peak_loaded_fragments, 1);
    assert_eq!(report.stats.function_count, 4);
    assert_eq!(report.stats.relinked_functions, 0);

    // Exact verdict parity on every function.
    for (name, ref_summary) in &reference.functions {
        let linked = &report.functions[&format!("pipeline.c::{name}")];
        let expected = match ref_summary.status {
            AnalysisStatus::Safe => Verdict::Safe,
            AnalysisStatus::Pending => Verdict::Pending,
            AnalysisStatus::Unknown => Verdict::Unknown,
            AnalysisStatus::Unsafe => Verdict::Unsafe,
        };
        assert_eq!(
            linked.verdict, expected,
            "parity mismatch on `{name}`: diagnostics={:?}, summary={:?}",
            linked.diagnostics, linked.inferred_summary
        );
    }
    assert_eq!(
        report.functions["pipeline.c::ok_entry"].verdict,
        Verdict::Safe
    );
    assert_eq!(
        report.functions["pipeline.c::leak_entry"].verdict,
        Verdict::Unsafe
    );
}

#[test]
fn cross_unit_linking_stays_fail_closed_without_explicit_premise() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = malloc_free_contracts();

    let helper_src = r#"
void *ext_make(void) {
    return malloc(32);
}
"#;
    let caller_src = r#"
int use_ext(void) {
    void *p = ext_make();
    if (!p) {
        return -1;
    }
    free(p);
    return 0;
}
"#;
    let r1 = extract_source_unit(
        &store,
        "helper.c",
        "helper.c",
        helper_src,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let r2 = extract_source_unit(
        &store,
        "caller.c",
        "caller.c",
        caller_src,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let manifests = vec![
        store.read_manifest(&r1.manifest_id).unwrap(),
        store.read_manifest(&r2.manifest_id).unwrap(),
    ];

    // Without an explicit link premise, `ext_make` is NOT guessed across TUs -> Unknown.
    let unlinked = link_audit(
        &store,
        &manifests,
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(
        unlinked.functions["caller.c::use_ext"].verdict,
        Verdict::Unknown
    );

    // With an explicit link premise, `ext_make`'s validated summary links into `use_ext` -> Safe!
    let mut homes = BTreeMap::new();
    homes.insert("ext_make".to_owned(), "helper.c".to_owned());
    let premise = ExternalLinkPremise {
        premise: "explicit test link resolution".into(),
        homes,
    };
    let linked = link_audit(&store, &manifests, &contracts, &premise).unwrap();
    assert_eq!(linked.stats.peak_loaded_fragments, 1);
    assert_eq!(
        linked.functions["helper.c::ext_make"].verdict,
        Verdict::Safe
    );
    assert_eq!(linked.functions["caller.c::use_ext"].verdict, Verdict::Safe);
}

#[test]
fn surgical_relink_re_audits_only_callers_of_refuted_contract() {
    let scratch = Scratch::new();
    let store = scratch.store();
    // Declare `wrong_borrow` as Borrowing its argument, but its body actually frees it!
    let mut contracts = malloc_free_contracts();
    contracts.insert_contract(
        "wrong_borrow",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            ..ResourceFunctionContract::default()
        },
    );

    let bad_unit = r#"
void wrong_borrow(void *p) {
    free(p);
}
"#;
    let caller_unit = r#"
void calls_bad(void) {
    void *p = malloc(16);
    if (!p) {
        return;
    }
    wrong_borrow(p);
    free(p);
}
"#;
    let unrelated_unit = r#"
void totally_unrelated(void) {
    void *p = malloc(16);
    if (!p) {
        return;
    }
    free(p);
}
"#;

    let r1 = extract_source_unit(
        &store,
        "bad.c",
        "bad.c",
        bad_unit,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let r2 = extract_source_unit(
        &store,
        "caller.c",
        "caller.c",
        caller_unit,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let r3 = extract_source_unit(
        &store,
        "unrelated.c",
        "unrelated.c",
        unrelated_unit,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let manifests = vec![
        store.read_manifest(&r1.manifest_id).unwrap(),
        store.read_manifest(&r2.manifest_id).unwrap(),
        store.read_manifest(&r3.manifest_id).unwrap(),
    ];

    let report = link_audit(
        &store,
        &manifests,
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();

    // `wrong_borrow` refuted its own declared contract.
    assert!(
        report
            .refuted_contracts
            .iter()
            .any(|name| name == "wrong_borrow"),
        "expected `wrong_borrow` to be refuted: {:?}",
        report.refuted_contracts
    );
    // Surgical relink re-audited ONLY `calls_bad` (1 function), NOT `totally_unrelated`!
    assert_eq!(report.stats.relinked_functions, 1);
    assert_eq!(
        report.functions["unrelated.c::totally_unrelated"].verdict,
        Verdict::Safe
    );
    // After withdrawal of `wrong_borrow`, `calls_bad` must not be Safe.
    assert_ne!(
        report.functions["caller.c::calls_bad"].verdict,
        Verdict::Safe
    );
}

#[test]
fn undeclared_counted_user_function_does_not_trigger_relink_or_refutation_table() {
    use qcore_c_gateway::function_fragment::extract_prepared_unit;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};

    let scratch = Scratch::new();
    let store = scratch.store();
    let mut contracts = malloc_free_contracts();
    let mut inc_contract = ResourceFunctionContract {
        parameters: vec![ResourceParameterMode::Borrowed],
        result: ResourceReturnMode::None,
        ..ResourceFunctionContract::default()
    };
    inc_contract.counted_users.effects.insert(
        0,
        qcore_schemas::contract::UserOperation {
            effect: qcore_schemas::contract::UserEffect::Added,
            counter: "users".to_owned(),
        },
    );
    contracts.insert_contract("task_users_inc", inc_contract);

    let def_unit = r#"
struct hs_buf { int users; };
int hs_buf_acquire(struct hs_buf *b, int fail) {
    if (!b || fail) {
        return -1;
    }
    b->users++;
    return 0;
}
"#;
    let caller_unit = r#"
struct hs_buf { int users; };
int hs_buf_acquire(struct hs_buf *b, int fail);
int caller_metrics(struct hs_buf *b) {
    if (hs_buf_acquire(b, 0) != 0) {
        return -1;
    }
    return 0;
}
"#;
    let r1 = extract_prepared_unit(
        &store,
        prepare_translation_unit(&C11TranslationUnit {
            source: def_unit,
            ..Default::default()
        }),
        "hs.c",
        "hs-opts",
        &contracts,
    )
    .unwrap();
    let r2 = extract_prepared_unit(
        &store,
        prepare_translation_unit(&C11TranslationUnit {
            source: caller_unit,
            ..Default::default()
        }),
        "metrics.c",
        "metrics-opts",
        &contracts,
    )
    .unwrap();
    let manifests = vec![
        store.read_manifest(&r1.manifest_id).unwrap(),
        store.read_manifest(&r2.manifest_id).unwrap(),
    ];
    let report = link_audit(
        &store,
        &manifests,
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();

    assert!(
        report.refuted_contracts.is_empty(),
        "undeclared function must not appear in refuted_contracts: {:?}",
        report.refuted_contracts
    );
    assert!(
        report.refutation_table.is_empty(),
        "undeclared function must not populate refutation_table: {:?}",
        report.refutation_table
    );
    assert_eq!(report.stats.relinked_components, 0);
    assert_eq!(report.stats.relinked_functions, 0);
    assert_eq!(
        report.functions["hs.c::hs_buf_acquire"].verdict,
        Verdict::Unsafe,
        "diagnostics: {:?}",
        report.functions["hs.c::hs_buf_acquire"].diagnostics
    );
    assert_eq!(
        report.functions["metrics.c::caller_metrics"].verdict,
        Verdict::Unknown
    );
}

#[test]
fn incremental_manifest_reuse_and_symbol_level_scc_verdict_caching() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = malloc_free_contracts();

    let alloc_unit = r#"
void alloc_user(void) {
    void *p = malloc(16);
    if (!p) {
        return;
    }
    free(p);
}
"#;
    let pure_unit = r#"
int pure_add(int a, int b) {
    return a + b;
}
"#;

    let r1 = extract_source_unit(
        &store,
        "alloc.c",
        "alloc.c",
        alloc_unit,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let r2 = extract_source_unit(
        &store,
        "pure.c",
        "pure.c",
        pure_unit,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let m1 = store.read_manifest(&r1.manifest_id).unwrap();
    let m2 = store.read_manifest(&r2.manifest_id).unwrap();

    // 1. Incremental manifest reuse succeeds when intact.
    let reused = store.find_reusable_manifest(
        "alloc.c",
        &m1.unit_identity.raw_source_sha256,
        &m1.unit_identity.compile_task_sha256,
        &contracts,
    );
    assert!(reused.is_some());

    // 2. First link-audit populates the binary `.qc` component verdict cache.
    let first = link_audit(
        &store,
        &[m1.clone(), m2.clone()],
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(first.verdict, Verdict::Safe);
    assert_eq!(first.stats.cached_components, 0);
    assert_eq!(first.stats.total_fragment_loads, 2);

    // 3. Adding an UNRELATED contract reuses BOTH Stage 1 unit manifests and
    // 100% of Stage 3 SCCs without loading any `.qc` bodies!
    let mut unrelated_contracts = contracts.clone();
    unrelated_contracts.insert_contract(
        "never_called_anywhere",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            ..ResourceFunctionContract::default()
        },
    );
    assert!(
        store
            .find_reusable_manifest(
                "alloc.c",
                &m1.unit_identity.raw_source_sha256,
                &m1.unit_identity.compile_task_sha256,
                &unrelated_contracts,
            )
            .is_some()
    );
    assert!(
        store
            .find_reusable_manifest(
                "pure.c",
                &m2.unit_identity.raw_source_sha256,
                &m2.unit_identity.compile_task_sha256,
                &unrelated_contracts,
            )
            .is_some()
    );
    let second = link_audit(
        &store,
        &[m1.clone(), m2.clone()],
        &unrelated_contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(second.verdict, Verdict::Safe);
    assert_eq!(second.stats.cached_components, 2);
    assert_eq!(second.stats.cached_functions, 2);
    assert_eq!(second.stats.total_fragment_loads, 0);

    // 4. Changing `malloc` invalidates ONLY `alloc.c` / `alloc_user`, while
    // `pure.c` / `pure_add` stays reusable in both Stage 1 and Stage 3!
    let mut changed_malloc = contracts.clone();
    changed_malloc.insert_contract(
        "malloc",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            ..ResourceFunctionContract::default()
        },
    );
    assert!(
        store
            .find_reusable_manifest(
                "alloc.c",
                &m1.unit_identity.raw_source_sha256,
                &m1.unit_identity.compile_task_sha256,
                &changed_malloc,
            )
            .is_none()
    );
    assert!(
        store
            .find_reusable_manifest(
                "pure.c",
                &m2.unit_identity.raw_source_sha256,
                &m2.unit_identity.compile_task_sha256,
                &changed_malloc,
            )
            .is_some()
    );
    let third = link_audit(
        &store,
        &[m1.clone(), m2.clone()],
        &changed_malloc,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(third.stats.cached_components, 1);
    assert_eq!(third.stats.total_fragment_loads, 1);

    // 5. Corrupting a referenced function `.qc` causes `find_reusable_manifest` to fail closed.
    let frag_path = store.object_path(&m1.functions[0].fragment_id);
    fs::write(&frag_path, b"corrupted").unwrap();
    assert!(
        store
            .find_reusable_manifest(
                "alloc.c",
                &m1.unit_identity.raw_source_sha256,
                &m1.unit_identity.compile_task_sha256,
                &contracts,
            )
            .is_none()
    );
}

/// Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): a manifest's unit gate
/// floors the linked unit verdict, and a token-only re-analysis never
/// improves a fragment's typed (floored) verdict.
#[test]
fn rule_110_gates_floor_linked_verdicts() {
    use qcore_c_gateway::function_fragment::{TypedFunctionAudit, UnitGateRecord};
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = malloc_free_contracts();
    let source = "int ok_entry(void) {\n    void *p = malloc(8);\n    free(p);\n    return 0;\n}\n";
    let receipt = extract_source_unit(
        &store,
        "gated.c",
        "gated.c",
        source,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let ungated = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(ungated.units[0].verdict, Verdict::Safe);

    // (1) The unit gate floors the unit, never a function's own verdict.
    let mut gated = manifest.clone();
    gated.unit_gate = Some(UnitGateRecord {
        verdict: Verdict::Unknown,
        reason: Some("enumeration completeness refused".into()),
    });
    let report = link_audit(
        &store,
        &[gated],
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(report.units[0].verdict, Verdict::Unknown);
    assert_eq!(
        report.units[0].gate_reason.as_deref(),
        Some("enumeration completeness refused")
    );
    assert_eq!(report.functions["gated.c::ok_entry"].verdict, Verdict::Safe);

    // (2) A typed floor the fast path cannot admit (its digest does not
    // match) still floors the token-only re-analysis.
    let entry = &manifest.functions[0];
    let mut fragment = store.read_function(&entry.fragment_id).unwrap();
    fragment.typed_audit = Some(TypedFunctionAudit {
        verdict: Verdict::Unknown,
        diagnostics: vec![(0, "standard per-unit row: Unknown".into())],
        presentations: Vec::new(),
        inferred_summary: None,
        refutations: Vec::new(),
        contracts_digest: "does-not-match".into(),
    });
    let (id, _) = store.write_function(&fragment).unwrap();
    let mut floored = manifest.clone();
    floored.functions[0].fragment_id = id;
    let report = link_audit(
        &store,
        &[floored],
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    let linked = &report.functions["gated.c::ok_entry"];
    assert_eq!(linked.verdict, Verdict::Unknown);
    assert!(linked.inferred_summary.is_none());
    assert_eq!(report.units[0].verdict, Verdict::Unknown);
}
#[test]
fn prepared_source_observations_travel_without_changing_custody() {
    use qcore_c_gateway::function_fragment::extract_prepared_unit;
    use qcore_c_gateway::index_extent::source_observations::ObservationKind;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
    use qcore_contract::contract_loader::load_resource_contract_sources;

    let scratch = Scratch::new();
    let store = scratch.store();
    let source = r#"
void display(int value);
int rp_open_list(const char *name, void **out);
void show(void *value);
void relative_write(unsigned n) { char cells[8]; cells[n] = 0; }
void guarded_write(unsigned n) { char cells[8]; if (n < 8) cells[n] = 0; }
void read_only(unsigned n) { char cells[8] = {0}; display(cells[n]); }
void missing(int flag) { int shade; if (flag) shade = 4; display(shade); }
void assigned(void) { int shade = 2; display(shade); }
void joined(int flag) { int shade; if (flag) shade = 1; else shade = 2; display(shade); }
void skipped(void) { int shade; if (0) display(shade); }
void untested(void) { void *item; rp_open_list("x", &item); show(item); }
void checked(void) { void *item; int r = rp_open_list("x", &item); if (r != 0) return; show(item); }
void failure(void) { void *item; if (rp_open_list("x", &item) == 0) return; show(item); }
void continue_branch(int n) {
    int i;
    for (i = 0; i < n; i++) {
        int val;
        if (i == 0) val = 1; else continue;
        display(val);
    }
}
void goto_branch(int flag) {
    int val;
    if (flag) val = 1; else goto done;
    display(val);
done:
    return;
}
void goto_missing_at_label(int flag) {
    int val;
    if (flag) goto use_it;
    val = 1;
use_it:
    display(val);
}
void compound_and_checked(int flag) {
    void *item;
    int r = rp_open_list("x", &item);
    if (r == 0 && flag) show(item);
}
void compound_or_unproved(int flag) {
    void *item;
    int r = rp_open_list("x", &item);
    if (r == 0 || flag) show(item);
}
void while_checked(void) {
    void *item;
    int r;
    while ((r = rp_open_list("x", &item)) == 0) {
        show(item);
    }
}
void while_after_loop_unproved(void) {
    void *item;
    int r;
    while ((r = rp_open_list("x", &item)) == 0) {
    }
    show(item);
}
void sizeof_guarded_write(__SIZE_TYPE__ len) {
    char tmp[32];
    if (len > sizeof(tmp) - 1) return;
    tmp[len] = 0;
}
void sizeof_off_by_one_write(__SIZE_TYPE__ len) {
    char tmp[32];
    if (len > sizeof(tmp)) return;
    tmp[len] = 0;
}
"#;
    let contracts = load_resource_contract_sources(&std::collections::BTreeMap::from([
        (
            "q_base.qcore".into(),
            include_str!("fixtures/contracts/q_base.qv").into(),
        ),
        (
            "relational.qcore".into(),
            include_str!("fixtures/contracts/relational_post.qv").into(),
        ),
    ]))
    .unwrap();
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "review.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    let leaves = &report.units[0].functions;
    for (function, kind) in [
        ("relative_write", ObservationKind::FixedArrayWrite),
        ("missing", ObservationKind::UninitializedCallArgument),
        ("untested", ObservationKind::UninitializedCallArgument),
        ("failure", ObservationKind::UninitializedCallArgument),
        (
            "goto_missing_at_label",
            ObservationKind::UninitializedCallArgument,
        ),
        (
            "compound_or_unproved",
            ObservationKind::UninitializedCallArgument,
        ),
        (
            "while_after_loop_unproved",
            ObservationKind::UninitializedCallArgument,
        ),
        ("sizeof_off_by_one_write", ObservationKind::FixedArrayWrite),
    ] {
        let rows = &leaves[function].source_observations;
        assert_eq!(rows.len(), 1, "{function}: {rows:?}");
        assert_eq!(rows[0].kind, kind, "{function}: {rows:?}");
    }
    for function in [
        "guarded_write",
        "read_only",
        "assigned",
        "joined",
        "skipped",
        "checked",
        "continue_branch",
        "goto_branch",
        "compound_and_checked",
        "while_checked",
        "sizeof_guarded_write",
    ] {
        assert!(
            leaves[function].source_observations.is_empty(),
            "{function}: {:?}",
            leaves[function].source_observations
        );
    }
    // Warm component replay imports the same review rows from the manifest.
    let warm = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(warm.units, report.units);
    // Remove only review evidence. Every custody bucket and leaf status must agree.
    let mut without = manifest.clone();
    for leaf in &mut without.functions {
        leaf.source_observations.clear();
    }
    let baseline = link_audit(
        &store,
        &[without],
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    assert_eq!(baseline.verdict_buckets, report.verdict_buckets);
    assert_eq!(baseline.functions, report.functions);
    assert!(
        store
            .find_reusable_manifest(
                "review.c",
                &manifest.unit_identity.raw_source_sha256,
                "options",
                &ResourceContracts::default()
            )
            .is_none()
    );
}

#[test]
fn source_review_bounds_refinements_discharge_safe_writes_and_fail_closed() {
    use qcore_c_gateway::function_fragment::extract_prepared_unit;
    use qcore_c_gateway::index_extent::source_observations::ObservationKind;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};

    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = ResourceContracts::default();
    let source = r#"
struct str_view {
    unsigned int size;
    const char *ptr;
};
struct obj_box {
    struct str_view str;
};

int sizeof_minus_one_guard(int len) {
    char tmp[64];
    if (len > sizeof(tmp) - 1) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int unsigned_member_guard(struct obj_box obj) {
    char str_num[20];
    if (obj.str.size > 19) {
        return -1;
    }
    str_num[obj.str.size] = '\0';
    return 0;
}

int post_inc_while_and_do(const char *s, int size) {
    char digs[9];
    int dno = 0;
    int i = 0;
    while (i < size && dno < 4) {
        digs[dno++] = s[i++];
    }
    dno = 0;
    do {
        digs[dno++] = s[0];
    } while (i < size && dno < 3);
    return dno;
}

void clamp_in_place(int len) {
    char buf[32];
    if (len < 0) {
        return;
    }
    if (len >= sizeof(buf)) {
        len = sizeof(buf) - 1;
    }
    buf[len] = '\0';
}

void unguarded_write(int idx) {
    char buf[32];
    buf[idx] = '\0';
}

void half_ternary_clamp(int i) {
    char buf[32];
    int sz = i >= 32 ? 31 : i;
    buf[sz] = '\0';
}
"#;
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "bounds_review.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    let leaves = &report.units[0].functions;
    for safe_fn in [
        "sizeof_minus_one_guard",
        "unsigned_member_guard",
        "post_inc_while_and_do",
        "clamp_in_place",
    ] {
        let fixed_writes: Vec<_> = leaves[safe_fn]
            .source_observations
            .iter()
            .filter(|o| o.kind == ObservationKind::FixedArrayWrite)
            .collect();
        assert!(
            fixed_writes.is_empty(),
            "{safe_fn} should have no FixedArrayWrite observations, got: {fixed_writes:?}"
        );
    }
    for unk_fn in ["unguarded_write", "half_ternary_clamp"] {
        let fixed_writes: Vec<_> = leaves[unk_fn]
            .source_observations
            .iter()
            .filter(|o| o.kind == ObservationKind::FixedArrayWrite)
            .collect();
        assert_eq!(
            fixed_writes.len(),
            1,
            "{unk_fn} must stay fail-closed FixedArrayWrite Unknown: {fixed_writes:?}"
        );
    }
}

#[test]
fn fragment_relink_dialect_uses_unit_dialect_not_hardcoded_c11() {
    // Card FRAGMENT-RELINK-DIALECT: `true` is a plain identifier in C11, but a
    // registered unadopted keyword difference (`c23-true`) in C23. Without
    // Stage 1 typed audits (`extract_source_unit`), `audit_single_component`
    // must re-analyse the fragment tokens in the unit's own dialect rather than
    // hardcoding `CCompilerDialect::C11`.
    let contracts = malloc_free_contracts();
    let callee_src = r#"
void *alloc_flag(void) {
    int true = 16;
    return malloc(true);
}
"#;
    let caller_src = r#"
void use_flag(void) {
    void *p = alloc_flag();
    free(p);
}
"#;
    let mut homes = BTreeMap::new();
    homes.insert("alloc_flag".to_owned(), "callee.c".to_owned());
    let premise = ExternalLinkPremise {
        premise: "test-c11-vs-c23".to_owned(),
        homes,
    };

    // Under C11: `true` is a valid identifier; `alloc_flag` is Safe, exports an
    // inferred Owned summary, and `use_flag` imports it and discharges `Safe`.
    let scratch_c11 = Scratch::new();
    let store_c11 = scratch_c11.store();
    let callee_c11 = extract_source_unit(
        &store_c11,
        "callee.c",
        "callee.c",
        callee_src,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let caller_c11 = extract_source_unit(
        &store_c11,
        "caller.c",
        "caller.c",
        caller_src,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let manifests_c11 = vec![
        store_c11.read_manifest(&callee_c11.manifest_id).unwrap(),
        store_c11.read_manifest(&caller_c11.manifest_id).unwrap(),
    ];
    let report_c11 = link_audit(&store_c11, &manifests_c11, &contracts, &premise).unwrap();
    assert_eq!(
        report_c11.functions["callee.c::alloc_flag"].verdict,
        Verdict::Safe
    );
    assert!(
        report_c11.functions["callee.c::alloc_flag"]
            .inferred_summary
            .is_some(),
        "C11 callee should export an inferred summary"
    );
    assert_eq!(
        report_c11.functions["caller.c::use_flag"].verdict,
        Verdict::Safe
    );

    // Under C23: `true` is a refused C23 difference (`c23-true`); `alloc_flag`
    // must fail closed to Unknown, export no inferred summary, and `use_flag`
    // must stay Unknown rather than inheriting a C11-inferred summary.
    let scratch_c23 = Scratch::new();
    let store_c23 = scratch_c23.store();
    let callee_c23 = extract_source_unit(
        &store_c23,
        "callee.c",
        "callee.c",
        callee_src,
        CCompilerDialect::C23,
        &contracts,
    )
    .unwrap();
    let caller_c23 = extract_source_unit(
        &store_c23,
        "caller.c",
        "caller.c",
        caller_src,
        CCompilerDialect::C23,
        &contracts,
    )
    .unwrap();
    let manifests_c23 = vec![
        store_c23.read_manifest(&callee_c23.manifest_id).unwrap(),
        store_c23.read_manifest(&caller_c23.manifest_id).unwrap(),
    ];
    let report_c23 = link_audit(&store_c23, &manifests_c23, &contracts, &premise).unwrap();
    let callee_verdict = &report_c23.functions["callee.c::alloc_flag"];
    assert_eq!(
        callee_verdict.verdict,
        Verdict::Unknown,
        "C23 component must not be re-analysed as C11: {callee_verdict:?}"
    );
    assert!(
        callee_verdict.inferred_summary.is_none(),
        "refused C23 component must export no inferred summary"
    );
    assert!(
        callee_verdict
            .diagnostics
            .iter()
            .any(|d| d.message.contains("c23-true")),
        "expected c23-true refusal diagnostic, got: {:?}",
        callee_verdict.diagnostics
    );
    assert_eq!(
        report_c23.functions["caller.c::use_flag"].verdict,
        Verdict::Unknown,
        "caller of refused C23 callee must stay Unknown"
    );
}

#[test]
fn fragment_relink_dialect_mismatched_component_dialects_fail_closed() {
    // Card FRAGMENT-RELINK-DIALECT: two units forming one mutual-recursion SCC
    // component succeed when they share a dialect (e.g., Gnu11), and fail
    // closed to Unknown when their dialects differ (e.g., C11 vs Gnu11 or C99).
    let contracts = ResourceContracts::default();
    let unit_a_src = r#"
int ping(int n) {
    if (n <= 0) {
        return 0;
    }
    return pong(n - 1);
}
"#;
    let unit_b_src = r#"
int pong(int n) {
    if (n <= 0) {
        return 0;
    }
    return ping(n - 1);
}
"#;
    let mut homes = BTreeMap::new();
    homes.insert("ping".to_owned(), "unit_a.c".to_owned());
    homes.insert("pong".to_owned(), "unit_b.c".to_owned());
    let premise = ExternalLinkPremise {
        premise: "mutual-recursion-dialect-check".to_owned(),
        homes,
    };

    // Control 1: both units share Gnu11 -> Safe.
    {
        let scratch = Scratch::new();
        let store = scratch.store();
        let a = extract_source_unit(
            &store,
            "unit_a.c",
            "unit_a.c",
            unit_a_src,
            CCompilerDialect::Gnu11,
            &contracts,
        )
        .unwrap();
        let b = extract_source_unit(
            &store,
            "unit_b.c",
            "unit_b.c",
            unit_b_src,
            CCompilerDialect::Gnu11,
            &contracts,
        )
        .unwrap();
        let manifests = vec![
            store.read_manifest(&a.manifest_id).unwrap(),
            store.read_manifest(&b.manifest_id).unwrap(),
        ];
        let report = link_audit(&store, &manifests, &contracts, &premise).unwrap();
        assert_eq!(report.stats.component_count, 1);
        assert_eq!(report.functions["unit_a.c::ping"].verdict, Verdict::Safe);
        assert_eq!(report.functions["unit_b.c::pong"].verdict, Verdict::Safe);
    }

    // Control 2: differing dialects across the same SCC (C11 vs Gnu11, C11 vs C99)
    // must fail closed to Unknown with no inferred summary.
    for (dialect_a, dialect_b) in [
        (CCompilerDialect::C11, CCompilerDialect::Gnu11),
        (CCompilerDialect::C11, CCompilerDialect::C99),
    ] {
        let scratch = Scratch::new();
        let store = scratch.store();
        let a = extract_source_unit(
            &store,
            "unit_a.c",
            "unit_a.c",
            unit_a_src,
            dialect_a,
            &contracts,
        )
        .unwrap();
        let b = extract_source_unit(
            &store,
            "unit_b.c",
            "unit_b.c",
            unit_b_src,
            dialect_b,
            &contracts,
        )
        .unwrap();
        let manifests = vec![
            store.read_manifest(&a.manifest_id).unwrap(),
            store.read_manifest(&b.manifest_id).unwrap(),
        ];
        let report = link_audit(&store, &manifests, &contracts, &premise).unwrap();
        assert_eq!(report.stats.component_count, 1);
        for qname in ["unit_a.c::ping", "unit_b.c::pong"] {
            let entry = &report.functions[qname];
            assert_eq!(
                entry.verdict,
                Verdict::Unknown,
                "{qname} under ({dialect_a:?}, {dialect_b:?}) must fail closed to Unknown: {entry:?}"
            );
            assert!(
                entry.inferred_summary.is_none(),
                "{qname} must not export a summary on dialect mismatch"
            );
            assert!(
                entry
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("differing dialects")),
                "expected differing-dialects diagnostic for {qname}, got: {:?}",
                entry.diagnostics
            );
        }
    }
}

#[test]
fn fragment_relink_dialect_unrecognized_dialect_fails_closed() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let contracts = ResourceContracts::default();
    let source = r#"
int ok_fn(int x) {
    return x + 1;
}
"#;
    let receipt = extract_source_unit(
        &store,
        "unit.c",
        "unit.c",
        source,
        CCompilerDialect::C11,
        &contracts,
    )
    .unwrap();
    let mut manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let mut fragment = store
        .read_function(&manifest.functions[0].fragment_id)
        .unwrap();
    manifest.unit_identity.dialect = "UnknownDialect".to_owned();
    fragment.unit_identity.dialect = "UnknownDialect".to_owned();
    let new_frag_id = store.write_function(&fragment).unwrap();
    manifest.functions[0].fragment_id = new_frag_id;

    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    let entry = &report.functions["unit.c::ok_fn"];
    assert_eq!(entry.verdict, Verdict::Unknown);
    assert!(entry.inferred_summary.is_none());
    assert!(
        entry
            .diagnostics
            .iter()
            .any(|d| d.message.contains("unrecognized unit dialect")),
        "expected unrecognized-dialect diagnostic, got: {:?}",
        entry.diagnostics
    );
}
