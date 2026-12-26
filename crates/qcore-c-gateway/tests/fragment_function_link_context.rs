// SPDX-License-Identifier: Apache-2.0
//
// Integration tests for fragment function linking cards:
// - LINKER-RUN-MEMBER-FACTS (`RunMemberFacts` serde + monotone merge + scoped install)
// - LINKER-SYNC-CENSUS (`RunSyncFacts` serde + fail-closed merge + scoped install)
// - LINKER-LINK-STANDING (Rule 40 per-caller cross-unit link standing in `link_audit_with_context`)

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::fragment_link_standing::{
    CalleeExportStanding, CallerLinkExpectation, FragmentCallSignature, LinkStandingVerdict,
};
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, UnitFragmentManifest, extract_source_unit,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, LinkContext, link_audit_with_context,
};
use qcore_c_gateway::legacy_c::CCompilerDialect;
use qcore_c_gateway::member_run_facts::RunMemberFacts;
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

const HELPER_SRC: &str = "int helper_ok(int x) { return x + 1; }\n";
const CALLER_SRC: &str = "int helper_ok(int x);\nint caller_fn(int y) { return helper_ok(y); }\n";

fn temp_store(label: &str) -> BinaryFragmentStore {
    let dir = std::env::temp_dir().join(format!(
        "qcore_ffl_test_{label}_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).expect("open fragment store")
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
        premise: "test-link-premise".into(),
        homes: BTreeMap::new(),
    };
    premise.homes.insert("helper_ok".into(), "helper.c".into());

    (store, vec![m1, m2], premise)
}

/// Link the two units under `ctx` and report the case to the verdict lock.
fn audit(
    store: &BinaryFragmentStore,
    manifests: &[UnitFragmentManifest],
    premise: &ExternalLinkPremise,
    ctx: &LinkContext,
) -> LinkAuditReport {
    let report = link_audit_with_context(
        store,
        manifests,
        &ResourceContracts::default(),
        premise,
        ctx,
        false,
    )
    .expect("link audit succeeds");
    let mut rows = Vec::new();
    for (name, function) in &report.functions {
        rows.push(format!("{name}: {:?}", function.verdict));
        for diagnostic in &function.diagnostics {
            rows.push(format!("{name}: {}", diagnostic.message));
        }
    }
    for (name, refusals) in &report.cross_unit_link_refusals {
        for refusal in refusals {
            rows.push(format!("{name}: link refused: {refusal:?}"));
        }
    }
    verdict_lock::record_running_case(
        &format!("{HELPER_SRC}{CALLER_SRC}"),
        &format!("{:?}", report.functions["caller.c::caller_fn"].verdict),
        rows,
    );
    report
}

#[test]
fn link_standing_admits_matching_external_signature() {
    let (store, manifests, premise) = two_unit_setup("admit");
    let sig = FragmentCallSignature::canonical("int", ["int"], false);

    let mut ctx = LinkContext {
        enforce_link_standing: true,
        ..LinkContext::default()
    };
    ctx.link_exports.insert(
        ("helper.c".into(), "helper_ok".into()),
        CalleeExportStanding {
            symbol: "helper_ok".into(),
            unit_label: "helper.c".into(),
            config_id: "cfg-a".into(),
            external_linkage: true,
            binding: None,
            defined_signature: Some(sig.clone()),
        },
    );
    ctx.caller_expectations.insert(
        ("caller.c".into(), "helper_ok".into()),
        CallerLinkExpectation {
            callee: "helper_ok".into(),
            declared_signature: Some(sig),
            config_id: "cfg-a".into(),
        },
    );

    let report = audit(&store, &manifests, &premise, &ctx);

    assert!(
        report.cross_unit_link_refusals.is_empty(),
        "expected zero link-standing refusals: {:?}",
        report.cross_unit_link_refusals
    );
    assert_eq!(
        report.functions["caller.c::caller_fn"].verdict,
        Verdict::Safe
    );
}

#[test]
fn link_standing_refuses_signature_mismatch_fail_closed() {
    let (store, manifests, premise) = two_unit_setup("sig_mismatch");
    let declared = FragmentCallSignature::canonical("int", ["void *"], false);
    let defined = FragmentCallSignature::canonical("int", ["int"], false);

    let mut ctx = LinkContext {
        enforce_link_standing: true,
        ..LinkContext::default()
    };
    ctx.link_exports.insert(
        ("helper.c".into(), "helper_ok".into()),
        CalleeExportStanding {
            symbol: "helper_ok".into(),
            unit_label: "helper.c".into(),
            config_id: "cfg-a".into(),
            external_linkage: true,
            binding: None,
            defined_signature: Some(defined),
        },
    );
    ctx.caller_expectations.insert(
        ("caller.c".into(), "helper_ok".into()),
        CallerLinkExpectation {
            callee: "helper_ok".into(),
            declared_signature: Some(declared),
            config_id: "cfg-a".into(),
        },
    );

    let report = audit(&store, &manifests, &premise, &ctx);

    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller_fn")
        .expect("caller must record signature mismatch refusal");
    assert!(matches!(
        refusals.as_slice(),
        [LinkStandingVerdict::RefusedSignatureMismatch { callee, .. }] if callee == "helper_ok"
    ));
    assert_eq!(
        report.functions["caller.c::caller_fn"].verdict,
        Verdict::Unknown,
        "signature mismatch must fail closed to Unknown"
    );
}

#[test]
fn link_standing_refuses_config_mismatch_fail_closed() {
    let (store, manifests, premise) = two_unit_setup("cfg_mismatch");
    let sig = FragmentCallSignature::canonical("int", ["int"], false);

    let mut ctx = LinkContext {
        enforce_link_standing: true,
        ..LinkContext::default()
    };
    ctx.link_exports.insert(
        ("helper.c".into(), "helper_ok".into()),
        CalleeExportStanding {
            symbol: "helper_ok".into(),
            unit_label: "helper.c".into(),
            config_id: "cfg-home".into(),
            external_linkage: true,
            binding: None,
            defined_signature: Some(sig.clone()),
        },
    );
    ctx.caller_expectations.insert(
        ("caller.c".into(), "helper_ok".into()),
        CallerLinkExpectation {
            callee: "helper_ok".into(),
            declared_signature: Some(sig),
            config_id: "cfg-caller".into(),
        },
    );

    let report = audit(&store, &manifests, &premise, &ctx);

    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller_fn")
        .expect("caller must record config mismatch refusal");
    assert!(matches!(
        refusals.as_slice(),
        [LinkStandingVerdict::RefusedConfigMismatch { callee, .. }] if callee == "helper_ok"
    ));
    assert_eq!(
        report.functions["caller.c::caller_fn"].verdict,
        Verdict::Unknown
    );
}

#[test]
fn merged_member_and_sync_facts_roundtrip_and_install_in_link_context() {
    let (store, manifests, premise) = two_unit_setup("run_facts");

    let m_merged =
        RunMemberFacts::merge_all([RunMemberFacts::default(), RunMemberFacts::default()]);
    let m_bytes = postcard::to_allocvec(&m_merged).expect("postcard encode RunMemberFacts");
    let m_decoded: RunMemberFacts =
        postcard::from_bytes(&m_bytes).expect("postcard decode RunMemberFacts");

    let s1 = RunSyncFacts::from_verdicts(
        [("caller_fn", "loop_op", SiteDecision::Discharged)],
        [],
        ["sync-premise-1".to_owned()],
    );
    let s2 = RunSyncFacts::from_verdicts(
        [("other_fn", "loop_op", SiteDecision::Refused)],
        [],
        ["sync-premise-2".to_owned()],
    );
    let s_merged = RunSyncFacts::merge_all([s1, s2]);
    let s_bytes = postcard::to_allocvec(&s_merged).expect("postcard encode RunSyncFacts");
    let s_decoded: RunSyncFacts =
        postcard::from_bytes(&s_bytes).expect("postcard decode RunSyncFacts");
    assert!(s_decoded.loop_owner_discharged("caller_fn", "loop_op"));
    assert!(!s_decoded.loop_owner_discharged("other_fn", "loop_op"));

    let ctx = LinkContext {
        member_facts: Some(Arc::new(m_decoded)),
        sync_facts: Some(Arc::new(s_decoded)),
        ..LinkContext::default()
    };

    let report = audit(&store, &manifests, &premise, &ctx);
    assert_eq!(
        report.functions["caller.c::caller_fn"].verdict,
        Verdict::Safe
    );
}

/// Every linked case's verdict and refusals, pinned by
/// `locks/fragment_function_link_context.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "fragment_function_link_context",
        "test",
        "none",
        &contracts_sha,
        &[
            (
                "link_standing_admits_matching_external_signature",
                link_standing_admits_matching_external_signature as fn(),
            ),
            (
                "link_standing_refuses_signature_mismatch_fail_closed",
                link_standing_refuses_signature_mismatch_fail_closed as fn(),
            ),
            (
                "link_standing_refuses_config_mismatch_fail_closed",
                link_standing_refuses_config_mismatch_fail_closed as fn(),
            ),
            (
                "merged_member_and_sync_facts_roundtrip_and_install_in_link_context",
                merged_member_and_sync_facts_roundtrip_and_install_in_link_context as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!(
        "locks/fragment_function_link_context.verdicts.lock"
    ));
}
