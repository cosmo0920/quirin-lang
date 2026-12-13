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

//! Proposed logical flow dependencies follow actual contract consultations.
#[path = "../../qcore-contract/examples/support/premise_flow_fixture.rs"]
#[allow(dead_code)]
mod fixture;
use qcore_c_gateway::contract_dependencies::{Recording, hypothesis_closure, row_dependencies};
use qcore_c_gateway::legacy_c::analyze_legacy_c_translation_unit;
use qcore_contract::{contract_loader::load_resource_contract_sources, premise_flow};
use qcore_schemas::hypothesis::Disposition;

#[test]
fn actual_direct_and_summary_consultations_retain_all_or_and_forbidden_dependencies() {
    let mut f = fixture::Fixture::new(
        include_bytes!("../../../proof/QCore/PremiseFlow.lean"),
        include_bytes!("../../../proof/AuditPremiseFlow.lean"),
    );
    let contracts = load_resource_contract_sources(&f.sources).unwrap();
    let source = "int direct(void *p) { return observed(p); } int caller(void *p) { return direct(p); } int unrelated(void) { return 7; }";
    // Independently held actual fixture/function identity; the logical
    // refutation remains an assigned model premise, never a C violation.
    f.context.artifact = "fixture.c#direct".into();
    f.context.source_identity = qcore_schemas::sha256_hex(source.as_bytes());
    f.context.scope = "direct,caller,unrelated; assigned logical witness".into();
    f.packet.hypotheses.context = f.context.clone();
    for evidence in &mut f.packet.hypotheses.evidence {
        evidence.context = f.context.clone();
    }
    let recording = Recording::start();
    let summary = analyze_legacy_c_translation_unit(source, "caller", &contracts).unwrap();
    let record = recording.finish();
    let rows = row_dependencies(&record, &summary, &contracts);
    for function in ["direct", "caller"] {
        let closure = hypothesis_closure(&rows[function], &f.graphs);
        assert!(closure["observed"].contains("a"));
        assert!(closure["observed"].contains("c"));
    }
    assert!(rows["caller"].summaries.contains("direct"));
    assert!(hypothesis_closure(&rows["unrelated"], &f.graphs).is_empty());
    let before = summary.clone();
    let mut refuted = f.packet.clone();
    refuted.hypotheses.evidence[0].disposition = Disposition::Refuted;
    let evaluated = premise_flow::evaluate_proposed(&refuted, f.held(), "not_flow").unwrap();
    assert_eq!(evaluated.disposition, Disposition::Refuted);
    assert_eq!(evaluated.atom_dependencies, ["a", "c"]);
    let impacted = rows
        .iter()
        .filter_map(|(name, row)| {
            let closure = hypothesis_closure(row, &f.graphs);
            closure
                .get("observed")
                .is_some_and(|atoms| atoms.contains("a"))
                .then_some(name.as_str())
        })
        .collect::<Vec<_>>();
    assert_eq!(impacted, ["caller", "direct"]);
    // These are potential dependency users. A refutation held for one exact
    // Context is never silently relabeled as evidence in another caller.
    let mut foreign = f.context.clone();
    foreign.artifact = "fixture.c#caller".into();
    let held = premise_flow::Expected {
        context: &foreign,
        ..f.held()
    };
    assert!(premise_flow::evaluate_proposed(&refuted, held, "not_flow").is_err());
    assert_eq!(summary, before); // proposed refutation never mutates a verdict
    println!("FLOW_IMPACT_JSON={}",serde_json::to_string(&serde_json::json!({
        "version":1,"source_sha256":qcore_schemas::sha256_hex(source.as_bytes()),
        "document_sha256":f.packet.document_sha256,"graph_sha256":f.packet.hypotheses.graph_sha256,
        "refutation":"assigned finite model premise; no validated reachable C violation",
        "context":f.context,"atom":"a","flow":"not_flow","disposition":evaluated.disposition,
        "all_flow_dependencies":evaluated.atom_dependencies,"potential_dependent_rows":impacted,
        "exact_context_affected":["direct"],"dependent_other_context_unchanged":["caller"],
        "unrelated_unchanged":["unrelated"],"rewritten_verdicts":0
    })).unwrap());
}

#[test]
fn production_cjson_detach_consumer_binds_gateway_dependencies_without_mutating_verdicts() {
    use qcore_contract::{
        guarded_decomposition as guarded, hypothesis,
        premise_flow_consumer::{
            self as consumer, CJSON_DETACH_DECLARATION, CJSON_DETACH_ELIGIBLE_ATOMS,
            CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS, CJSON_DETACH_MODULE, CheckedAtomEvidence,
            CheckedGuardedEvidence, CheckedOutcome, ConsumerInput, ScopedTarget,
        },
    };
    use qcore_schemas::{
        hypothesis::{Context, Warrant},
        premise_flow::View,
        verdict::Verdict,
    };
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        path::Path,
    };

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cjson_source = fs::read_to_string(root.join(CJSON_DETACH_MODULE)).unwrap();
    let source_sha256 = qcore_schemas::sha256_hex(cjson_source.as_bytes());
    let helper_contracts = r#"module contract;
extern fn gw_alloc() -> ptr<mut, u8> contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
extern fn gw_store(parent: ptr<mut, u8>, item: ptr<mut, u8>) -> unit contract {
    requires resource_contract_v1;
    ensures normal resource_owned(parent, nonnull);
    ensures normal resource_stored(item, parent, nonnull);
    ensures normal resource_return_none();
};
extern fn gw_free(p: ptr<mut, u8>) -> unit contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
"#;
    let combined_sources = BTreeMap::from([
        (CJSON_DETACH_MODULE.to_string(), cjson_source.clone()),
        ("gw_helpers.qv".to_string(), helper_contracts.to_string()),
    ]);
    let contracts = load_resource_contract_sources(&combined_sources).unwrap();
    let c_source = "void direct(void) { void *p = gw_alloc(); void *i = gw_alloc(); gw_store(p, i); void *r = cJSON_DetachItemViaPointer(p, i); gw_free(r); gw_free(p); } void caller(void) { direct(); } int unrelated(void) { return 7; }";

    let recording = Recording::start();
    let summary = analyze_legacy_c_translation_unit(c_source, "caller", &contracts).unwrap();
    let record = recording.finish();
    let before = summary.clone();
    let rows = row_dependencies(&record, &summary, &contracts);

    let cjson_only = BTreeMap::from([(CJSON_DETACH_MODULE.to_string(), cjson_source.clone())]);
    let graphs = hypothesis::replay(&cjson_only).unwrap();
    for function in ["direct", "caller"] {
        let closure = hypothesis_closure(&rows[function], &graphs);
        for atom in CJSON_DETACH_ELIGIBLE_ATOMS {
            assert!(
                closure[CJSON_DETACH_DECLARATION].contains(atom),
                "{function} missing atom {atom}"
            );
        }
    }
    assert!(hypothesis_closure(&rows["unrelated"], &graphs).is_empty());

    let graph = &graphs[CJSON_DETACH_DECLARATION];
    let graph_sha256 = hypothesis::digest(graph).unwrap();
    let inline =
        consumer::inline_from_source(&cjson_source, CJSON_DETACH_DECLARATION, graph).unwrap();
    let lowered = guarded::replay_inline(
        View::Resource,
        &cjson_only,
        CJSON_DETACH_MODULE,
        CJSON_DETACH_DECLARATION,
        graph,
        &inline,
    )
    .unwrap();
    let ctx = Context {
        artifact: "fixture.c#direct".into(),
        property: "resource".into(),
        semantic_profile: "c11-cjson-detach-v1".into(),
        scope: "direct,caller,unrelated".into(),
        bounds: "single-thread;bounded-list-representation".into(),
        assumptions: "observed-caller-and-representation-witness".into(),
        source_identity: qcore_schemas::sha256_hex(c_source.as_bytes()),
        build_identity: "linux-x86_64-clang18-c11".into(),
        evidence_version: "premise-flow-consumer.v1".into(),
    };
    let atoms: Vec<_> = CJSON_DETACH_ELIGIBLE_ATOMS
        .iter()
        .map(|&atom| CheckedAtomEvidence {
            atom: atom.into(),
            atom_sha256: qcore_schemas::sha256_hex(
                &serde_json::to_vec(&graph.atoms[atom]).unwrap(),
            ),
            context: ctx.clone(),
            disposition: Disposition::Supported,
            warrant: Warrant::Observed,
            reference: format!("observed://gateway/{atom}"),
        })
        .collect();
    let guarded_ev: Vec<_> = CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS
        .iter()
        .map(|&symbol| CheckedGuardedEvidence {
            symbol: symbol.into(),
            symbol_sha256: lowered.symbol_sha256(symbol).unwrap(),
            context: ctx.clone(),
            disposition: match symbol {
                "invalid_membership" | "failure_case" => Disposition::Refuted,
                _ => Disposition::Supported,
            },
            warrant: Warrant::Observed,
            reference: format!("observed://gateway/guarded/{symbol}"),
        })
        .collect();

    let target = ScopedTarget::cjson_detach_resource();
    let discharge = consumer::consume(&ConsumerInput {
        target: &target,
        sources: &cjson_only,
        expected_graph: graph,
        expected_guarded: &inline,
        expected_source_sha256: &source_sha256,
        expected_graph_sha256: &graph_sha256,
        held_context: &ctx,
        presented_context: &ctx,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &guarded_ev,
    })
    .unwrap();
    assert_eq!(discharge.outcome(), CheckedOutcome::Discharged);
    assert_eq!(
        discharge.compose_verdict(Verdict::Safe, None, &ctx, 1, &BTreeSet::new()),
        Verdict::Unknown
    );

    let receipt = consumer::invalidate(&discharge, &ctx, 2, &["detach_no_writer".into()]).unwrap();
    assert_eq!(receipt.post_invalidation_outcome(), CheckedOutcome::Open);
    assert_eq!(
        discharge.compose_verdict(Verdict::Safe, None, &ctx, 2, &BTreeSet::new()),
        Verdict::Unknown
    );
    assert_eq!(summary, before);
}
