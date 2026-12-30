// SPDX-License-Identifier: Apache-2.0
//
// Card CF6: End-to-end regression tests for fragment component cache and
// contract digest hygiene:
// 1. Glitch #1 (`run_facts_do_not_poison_unscoped_component_cache`):
//    `link_audit_with_context` with `RunMemberFacts` / `RunSyncFacts` must not
//    write a poisoned entry that a subsequent un-scoped `link_audit` reads back.
// 2. Glitch #2 (`quant_variant_contract_edit_invalidates_component_cache`):
//    changing a callee's `quant variant { ... };` contract between `link_audit`
//    runs on the same `BinaryFragmentStore` must invalidate the component cache
//    and produce the updated verdict.
// 3. Glitch #3 (`side_table_contract_edits_change_function_and_unit_digests`):
//    mutating `quant_variants` or `written_on_return` on `ResourceContracts`
//    must strictly change `function_contracts_digest` and `unit_contracts_digest`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, UnitFragmentManifest, extract_source_unit, function_contracts_digest,
    unit_contracts_digest,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, LinkContext, link_audit, link_audit_with_context,
};
use qcore_c_gateway::legacy_c::CCompilerDialect;
use qcore_c_gateway::member_run_facts::RunMemberFacts;
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::quant_variant_contract::{
    QuantVariantArm, QuantVariantContract, QuantVariantFragment,
};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation, WrittenOnReturn};
use qcore_schemas::verdict::Verdict;

fn temp_store(label: &str) -> BinaryFragmentStore {
    let dir = std::env::temp_dir().join(format!(
        "qcore_fragment_cache_hygiene_{label}_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).expect("open fragment store")
}

// Windows-types compliant (LLP64/LP64): no hosted headers, no plain long.
const HELPER_SRC: &str = "int helper_ok(int x) { return x + 1; }\n";
const CALLER_SRC: &str = "int helper_ok(int x);\nint caller_fn(int y) { return helper_ok(y); }\n";

/// Report one link's verdicts, and whether they came from the cache, to the
/// verdict lock.
fn record(source: &str, function: &str, report: &LinkAuditReport) {
    let mut rows = vec![format!("cached: {}", report.stats.cached_components)];
    for (name, linked) in &report.functions {
        rows.push(format!("{name}: {:?}", linked.verdict));
        for diagnostic in &linked.diagnostics {
            rows.push(format!("{name}: {}", diagnostic.message));
        }
    }
    let verdict = format!("{:?}", report.functions[function].verdict);
    verdict_lock::record_running_case(source, &verdict, rows);
}

fn two_unit_setup(
    label: &str,
) -> (
    BinaryFragmentStore,
    Vec<UnitFragmentManifest>,
    ExternalLinkPremise,
) {
    let store = temp_store(label);
    let contracts = ResourceContracts::default();

    let r1 = extract_source_unit(
        &store,
        "helper.c",
        "helper.c",
        HELPER_SRC,
        CCompilerDialect::C11,
        &contracts,
    )
    .expect("extract helper.c");
    let r2 = extract_source_unit(
        &store,
        "caller.c",
        "caller.c",
        CALLER_SRC,
        CCompilerDialect::C11,
        &contracts,
    )
    .expect("extract caller.c");

    let m1 = store.read_manifest(&r1.manifest_id).expect("read m1");
    let m2 = store.read_manifest(&r2.manifest_id).expect("read m2");

    let mut premise = ExternalLinkPremise {
        premise: "test-cache-hygiene-premise".into(),
        homes: BTreeMap::new(),
    };
    premise.homes.insert("helper_ok".into(), "helper.c".into());

    (store, vec![m1, m2], premise)
}

fn assert_scoped_run_does_not_poison_unscoped_cache(label: &str, ctx: LinkContext) {
    let (store, manifests, premise) = two_unit_setup(label);
    let contracts = ResourceContracts::default();

    let scoped = link_audit_with_context(&store, &manifests, &contracts, &premise, &ctx, false)
        .expect("scoped link_audit_with_context succeeds");
    record(
        &format!("{HELPER_SRC}{CALLER_SRC}"),
        "caller.c::caller_fn",
        &scoped,
    );
    assert_eq!(
        scoped.stats.cached_components, 0,
        "fresh store must not report cached components during scoped run ({label})"
    );
    assert_eq!(
        scoped.functions["caller.c::caller_fn"].verdict,
        Verdict::Safe
    );

    // An immediately following un-scoped `link_audit` on the same store must
    // NOT read back any entry written during the scoped run.
    let unscoped_first = link_audit(&store, &manifests, &contracts, &premise)
        .expect("first un-scoped link_audit succeeds");
    record(
        &format!("{HELPER_SRC}{CALLER_SRC}"),
        "caller.c::caller_fn",
        &unscoped_first,
    );
    assert_eq!(
        unscoped_first.stats.cached_components, 0,
        "un-scoped link_audit must not read back a poisoned component cache entry from a scoped run ({label})"
    );
    assert_eq!(
        unscoped_first.stats.cached_functions, 0,
        "un-scoped link_audit must not read back poisoned function verdicts from a scoped run ({label})"
    );
    assert_eq!(
        unscoped_first.functions["caller.c::caller_fn"].verdict,
        Verdict::Safe
    );

    // A second un-scoped `link_audit` should reuse the clean un-scoped cache.
    let unscoped_second = link_audit(&store, &manifests, &contracts, &premise)
        .expect("second un-scoped link_audit succeeds");
    record(
        &format!("{HELPER_SRC}{CALLER_SRC}"),
        "caller.c::caller_fn",
        &unscoped_second,
    );
    assert_eq!(
        unscoped_second.stats.cached_components, unscoped_second.stats.component_count,
        "subsequent un-scoped link_audit should reuse clean un-scoped component cache ({label})"
    );
}

#[test]
fn run_facts_do_not_poison_unscoped_component_cache() {
    let member_facts = Arc::new(RunMemberFacts::default());
    let sync_facts = Arc::new(RunSyncFacts::from_verdicts(
        [("caller_fn", "loop_op", SiteDecision::Discharged)],
        [],
        ["sync-premise-cache-hygiene".to_owned()],
    ));

    assert_scoped_run_does_not_poison_unscoped_cache(
        "member_facts_only",
        LinkContext {
            member_facts: Some(Arc::clone(&member_facts)),
            ..LinkContext::default()
        },
    );

    assert_scoped_run_does_not_poison_unscoped_cache(
        "sync_facts_only",
        LinkContext {
            sync_facts: Some(Arc::clone(&sync_facts)),
            ..LinkContext::default()
        },
    );

    assert_scoped_run_does_not_poison_unscoped_cache(
        "member_and_sync_facts",
        LinkContext {
            member_facts: Some(member_facts),
            sync_facts: Some(sync_facts),
            ..LinkContext::default()
        },
    );
}

fn load_qv_contracts(take_arms: &str) -> ResourceContracts {
    let src = format!(
        r#"
module contract;

extern fn qv_alloc() -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
}};

extern fn qv_free(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
}};

extern fn qv_take(ctx: ptr<mut, u8>, p: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_return_none();
    quant variant {{
{take_arms}
    }};
}};
"#
    );
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "fragment_cache_hygiene/qv.qv".to_owned(),
        src,
    )]))
    .expect("load inline quant variant contracts");
    assert!(
        contracts.quant_variant_contract("qv_take").is_some(),
        "qv_take must be stored in quant_variants side table"
    );
    assert!(
        contracts.contract("qv_take").is_none(),
        "qv_take must not live in plain functions map"
    );
    contracts
}

#[test]
fn quant_variant_contract_edit_invalidates_component_cache() {
    let store = temp_store("quant_variant_invalidation");
    // Windows-types compliant (LLP64/LP64): no hosted headers, no plain long.
    let caller_src = r#"
void *qv_alloc(void);
void qv_free(void *p);
int qv_take(void *ctx, void *p);

int caller_qv(void *ctx) {
    void *p = qv_alloc();
    if (qv_take(ctx, p) != 0) {
        qv_free(p);
    }
    return 0;
}
"#;

    let contracts_safe = load_qv_contracts(
        "        on_return(eq, 0) carries none;\n        on_return(ne, 0) carries custody(p);",
    );
    let contracts_inverted = load_qv_contracts(
        "        on_return(eq, 0) carries custody(p);\n        on_return(ne, 0) carries none;",
    );

    let extracted = extract_source_unit(
        &store,
        "caller.c",
        "caller.c",
        caller_src,
        CCompilerDialect::C11,
        &contracts_safe,
    )
    .expect("extract caller.c");
    let manifest = store
        .read_manifest(&extracted.manifest_id)
        .expect("read caller manifest");
    let premise = ExternalLinkPremise {
        premise: "test-qv-cache-invalidation".into(),
        homes: BTreeMap::new(),
    };

    let first = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts_safe,
        &premise,
    )
    .expect("first link_audit under matching quant variant contract");
    record(caller_src, "caller.c::caller_qv", &first);
    let first_verdict = first.functions["caller.c::caller_qv"].verdict;
    assert_eq!(
        first_verdict,
        Verdict::Safe,
        "matching quant variant contract should verify Safe: {:?}",
        first.functions["caller.c::caller_qv"].diagnostics
    );

    // Re-run `link_audit` on the SAME store and manifest after editing `qv_take`'s
    // `quant variant { ... };` arms so the caller leaks on `rc == 0` and
    // double-frees on `rc != 0`. Must NOT serve the stale cached `Safe` verdict.
    let second = link_audit(&store, &[manifest], &contracts_inverted, &premise)
        .expect("second link_audit under edited quant variant contract");
    record(caller_src, "caller.c::caller_qv", &second);
    let second_verdict = second.functions["caller.c::caller_qv"].verdict;
    assert_eq!(
        second.stats.cached_components, 0,
        "editing a callee's quant variant contract must invalidate the component cache"
    );
    assert_ne!(
        second_verdict, first_verdict,
        "edited quant variant contract must produce a distinct verdict (never serving stale cached {first_verdict:?})"
    );
    assert_ne!(
        second_verdict,
        Verdict::Safe,
        "inverted quant variant contract must not verify Safe"
    );
}

#[test]
fn side_table_contract_edits_change_function_and_unit_digests() {
    let store = temp_store("side_table_digests");
    // Windows-types compliant (LLP64/LP64): no hosted headers, no plain long.
    let caller_src =
        "int side_callee(void *p);\nint caller_side(void *p) { return side_callee(p); }\n";
    let base_contracts = ResourceContracts::default();

    let extracted = extract_source_unit(
        &store,
        "caller_side.c",
        "caller_side.c",
        caller_src,
        CCompilerDialect::C11,
        &base_contracts,
    )
    .expect("extract caller_side.c");
    let manifest = store
        .read_manifest(&extracted.manifest_id)
        .expect("read caller_side manifest");

    let callees = vec!["side_callee".to_owned()];
    let base_fn_digest = function_contracts_digest("caller_side", &callees, &base_contracts);
    let base_unit_digest = unit_contracts_digest(&manifest.functions, &base_contracts);

    // 1. Mutating `quant_variants` must strictly change both digests.
    let base_fn_contract =
        ResourceFunctionContract::new([ResourceParameterMode::Borrowed], ResourceReturnMode::None);
    let qv_a = QuantVariantContract {
        subject_param: Some(0),
        arms: vec![
            QuantVariantArm {
                relation: ReturnRelation::new(RelationOp::Eq, 0),
                fragment: QuantVariantFragment::None,
            },
            QuantVariantArm {
                relation: ReturnRelation::new(RelationOp::Ne, 0),
                fragment: QuantVariantFragment::Custody { param: 0 },
            },
        ],
        base_contract: base_fn_contract.clone(),
    };
    let qv_b = QuantVariantContract {
        subject_param: Some(0),
        arms: vec![
            QuantVariantArm {
                relation: ReturnRelation::new(RelationOp::Eq, 0),
                fragment: QuantVariantFragment::Custody { param: 0 },
            },
            QuantVariantArm {
                relation: ReturnRelation::new(RelationOp::Ne, 0),
                fragment: QuantVariantFragment::None,
            },
        ],
        base_contract: base_fn_contract,
    };

    let mut contracts_qv_a = base_contracts.clone();
    contracts_qv_a.insert_quant_variant("side_callee", qv_a);
    let qv_a_fn_digest = function_contracts_digest("caller_side", &callees, &contracts_qv_a);
    let qv_a_unit_digest = unit_contracts_digest(&manifest.functions, &contracts_qv_a);
    assert_ne!(
        qv_a_fn_digest, base_fn_digest,
        "inserting a quant_variants entry must change function_contracts_digest"
    );
    assert_ne!(
        qv_a_unit_digest, base_unit_digest,
        "inserting a quant_variants entry must change unit_contracts_digest"
    );

    let mut contracts_qv_b = base_contracts.clone();
    contracts_qv_b.insert_quant_variant("side_callee", qv_b);
    let qv_b_fn_digest = function_contracts_digest("caller_side", &callees, &contracts_qv_b);
    let qv_b_unit_digest = unit_contracts_digest(&manifest.functions, &contracts_qv_b);
    assert_ne!(
        qv_b_fn_digest, qv_a_fn_digest,
        "editing a quant_variants entry must change function_contracts_digest"
    );
    assert_ne!(
        qv_b_unit_digest, qv_a_unit_digest,
        "editing a quant_variants entry must change unit_contracts_digest"
    );

    // 2. Mutating `written_on_return` must strictly change both digests.
    let mut contracts_wor_a = base_contracts.clone();
    contracts_wor_a.insert_written_on_return(
        "side_callee",
        vec![WrittenOnReturn {
            parameter: 0,
            relation: ReturnRelation::new(RelationOp::Eq, 0),
            byte_count_parameter: None,
        }],
    );
    let wor_a_fn_digest = function_contracts_digest("caller_side", &callees, &contracts_wor_a);
    let wor_a_unit_digest = unit_contracts_digest(&manifest.functions, &contracts_wor_a);
    assert_ne!(
        wor_a_fn_digest, base_fn_digest,
        "inserting a written_on_return entry must change function_contracts_digest"
    );
    assert_ne!(
        wor_a_unit_digest, base_unit_digest,
        "inserting a written_on_return entry must change unit_contracts_digest"
    );

    let mut contracts_wor_b = base_contracts.clone();
    contracts_wor_b.insert_written_on_return(
        "side_callee",
        vec![WrittenOnReturn {
            parameter: 0,
            relation: ReturnRelation::new(RelationOp::Ge, 0),
            byte_count_parameter: None,
        }],
    );
    let wor_b_fn_digest = function_contracts_digest("caller_side", &callees, &contracts_wor_b);
    let wor_b_unit_digest = unit_contracts_digest(&manifest.functions, &contracts_wor_b);
    assert_ne!(
        wor_b_fn_digest, wor_a_fn_digest,
        "editing a written_on_return entry must change function_contracts_digest"
    );
    assert_ne!(
        wor_b_unit_digest, wor_a_unit_digest,
        "editing a written_on_return entry must change unit_contracts_digest"
    );
}

/// Every linked case's verdict, diagnostics and cache use, pinned by
/// `locks/fragment_cache_hygiene.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "fragment_cache_hygiene",
        "test",
        "inline",
        &contracts_sha,
        &[
            (
                "run_facts_do_not_poison_unscoped_component_cache",
                run_facts_do_not_poison_unscoped_component_cache as fn(),
            ),
            (
                "quant_variant_contract_edit_invalidates_component_cache",
                quant_variant_contract_edit_invalidates_component_cache as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!("locks/fragment_cache_hygiene.verdicts.lock"));
}
