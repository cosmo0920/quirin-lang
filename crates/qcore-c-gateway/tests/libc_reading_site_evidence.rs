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

//! Actual reader replay, not a C execution or universal discharge.
use qcore_c_gateway::{
    contract_dependencies::Recording,
    legacy_c::{CCompilerDialect, analyze_legacy_c_translation_unit},
    reading_site_evidence::*,
};
use qcore_contract::{contract_loader::load_resource_contract_sources, hypothesis};
use qcore_schemas::{
    contract::{
        ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
    },
    hypothesis::Context,
};
use std::collections::BTreeMap;

const SCALAR: &str = "int *__errno_location(void);\nint read_errno(void) { if (*__errno_location() == 1) return 1; return 0; }\n";
fn contracts() -> ResourceContracts {
    let mut c = load_resource_contract_sources(&BTreeMap::from([(
        "errno.qv".into(),
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/errno.qv").into(),
    )]))
    .unwrap();
    c.insert_contract(
        "consume",
        ResourceFunctionContract::new(
            [
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::None,
        ),
    );
    c
}
fn artifacts() -> BTreeMap<String, Vec<u8>> {
    let manifest: serde_json::Value = serde_json::from_str(BINDINGS).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    manifest["artifacts"]
        .as_object()
        .unwrap()
        .values()
        .map(|r| {
            let path = r["path"].as_str().unwrap();
            (path.to_owned(), std::fs::read(root.join(path)).unwrap())
        })
        .collect()
}
fn context(source: &str, owner: &str) -> Context {
    Context {
        artifact: format!("independent/unit.c#{owner}"),
        property: "resource-custody.v1".into(),
        semantic_profile: "profile".into(),
        scope: "selected".into(),
        bounds: "bounds".into(),
        assumptions: "assumptions".into(),
        source_identity: qcore_schemas::sha256_hex(source.as_bytes()),
        build_identity: "build".into(),
        evidence_version: "independent-version".into(),
    }
}
fn observe(source: &str, entry: &str, c: &ResourceContracts) -> Vec<Observation> {
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(source, entry, c);
    recording.finish().reading_sites
}
#[test]
fn actual_scalar_site_replays_and_all_context_coordinates_are_required() {
    let c = contracts();
    let observations = observe(SCALAR, "read_errno", &c);
    assert!(
        !observations.is_empty(),
        "actual accepted scalar reader captured"
    );
    let graph = hypothesis::replay(c.source_assumptions()).unwrap();
    let ctx = context(SCALAR, "read_errno");
    let receipts = observations
        .iter()
        .map(|o| bind(o, &ctx, &graph[&o.declaration]).unwrap())
        .collect::<Vec<_>>();
    replay(
        SCALAR,
        "read_errno",
        &c,
        None,
        CCompilerDialect::C11,
        &graph,
        &ctx,
        &receipts,
        BINDINGS.as_bytes(),
        &artifacts(),
    )
    .unwrap();
    for key in [
        "artifact",
        "property",
        "semantic_profile",
        "scope",
        "bounds",
        "assumptions",
        "source_identity",
        "build_identity",
        "evidence_version",
    ] {
        let mut value = serde_json::to_value(&ctx).unwrap();
        value[key] = format!("changed-{key}").into();
        let wrong = serde_json::from_value(value).unwrap();
        assert!(
            replay(
                SCALAR,
                "read_errno",
                &c,
                None,
                CCompilerDialect::C11,
                &graph,
                &wrong,
                &receipts,
                BINDINGS.as_bytes(),
                &artifacts()
            )
            .is_err(),
            "{key}"
        );
    }
    let mut wrong_graph = graph.clone();
    wrong_graph
        .get_mut("__errno_location")
        .unwrap()
        .atoms
        .remove("scalar_declaration");
    assert!(
        replay(
            SCALAR,
            "read_errno",
            &c,
            None,
            CCompilerDialect::C11,
            &wrong_graph,
            &ctx,
            &receipts,
            BINDINGS.as_bytes(),
            &artifacts()
        )
        .is_err()
    );
    assert!(
        replay(
            &SCALAR.replace("== 1", "== 2"),
            "read_errno",
            &c,
            None,
            CCompilerDialect::C11,
            &graph,
            &ctx,
            &receipts,
            BINDINGS.as_bytes(),
            &artifacts()
        )
        .is_err()
    );
    for receipt in &receipts {
        assert_eq!(receipt.universal_disposition, "open");
        assert_eq!(receipt.coverage, "selected-observations-only");
    }
}
#[test]
fn siblings_and_spans_replay_against_actual_source_not_a_self_consistent_receipt() {
    let c = contracts();
    let source = "char *strerror(int n);\nvoid consume(char *a, char *b);\nvoid use_errors(void) { consume(strerror(1), strerror(2)); }\n";
    let observations = observe(source, "use_errors", &c);
    let spans = observations
        .iter()
        .map(|o| (o.call.start, o.call.end))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(spans.len(), 2, "both physical sibling sites captured");
    // Distinct effective environments retain distinct observations; repeated
    // replay in the same environment is deduplicated by the recorder.
    assert!(
        observations
            .iter()
            .enumerate()
            .all(|(i, o)| !observations[..i].contains(o))
    );
    assert!(observations.iter().all(|o| o.siblings.len() == 2));
    let graph = hypothesis::replay(c.source_assumptions()).unwrap();
    let ctx = context(source, "use_errors");
    let mut receipts = observations
        .iter()
        .map(|o| bind(o, &ctx, &graph["strerror"]).unwrap())
        .collect::<Vec<_>>();
    replay(
        source,
        "use_errors",
        &c,
        None,
        CCompilerDialect::C11,
        &graph,
        &ctx,
        &receipts,
        BINDINGS.as_bytes(),
        &artifacts(),
    )
    .unwrap();
    // Recompute the entire receipt after removing its sibling: digest consistency
    // is insufficient because independent capture still has the real sibling.
    receipts[0].observation.siblings.pop();
    receipts[0] = bind(&receipts[0].observation, &ctx, &graph["strerror"]).unwrap();
    assert!(
        replay(
            source,
            "use_errors",
            &c,
            None,
            CCompilerDialect::C11,
            &graph,
            &ctx,
            &receipts,
            BINDINGS.as_bytes(),
            &artifacts()
        )
        .is_err()
    );
}
#[test]
fn rejected_shapes_and_incompatible_declarations_publish_no_success() {
    let c = contracts();
    for source in [
        SCALAR.replace("== 1", "== *p"),
        SCALAR.replace("int *__errno_location", "struct x *__errno_location"),
        SCALAR.replace("__errno_location() ==", "__errno_location(1) =="),
    ] {
        assert!(observe(&source, "read_errno", &c).is_empty(), "{source}");
    }
    for expression in ["strerror(strerror(1))", "strerror(1) + 1", "strerror(1, 2)"] {
        let source = format!(
            "char *strerror(int n);\nvoid consume(char *a, char *b);\nvoid use_errors(void) {{ consume({expression}, 0); }}\n"
        );
        assert!(
            observe(&source, "use_errors", &c).is_empty(),
            "{expression}"
        );
    }
    let without_recording = analyze_legacy_c_translation_unit(SCALAR, "read_errno", &c).unwrap();
    let recording = Recording::start();
    let with_recording = analyze_legacy_c_translation_unit(SCALAR, "read_errno", &c).unwrap();
    let _ = recording.finish();
    assert_eq!(without_recording, with_recording);
}

#[test]
fn reference_resolution_rejects_missing_or_changed_independent_artifacts() {
    let mut held = artifacts();
    resolve_bindings(BINDINGS.as_bytes(), &held).unwrap();
    let path = held.keys().next().unwrap().clone();
    held.get_mut(&path).unwrap().push(b' ');
    assert!(resolve_bindings(BINDINGS.as_bytes(), &held).is_err());
    held.remove(&path);
    assert!(resolve_bindings(BINDINGS.as_bytes(), &held).is_err());
    assert!(resolve_bindings(b"{}", &artifacts()).is_err());
}

#[test]
fn detached_effective_environment_preserves_existing_receipt_shape_and_exact_bytes() {
    let contracts = contracts();
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(SCALAR, "read_errno", &contracts);
    let recorded = recording.finish();
    assert!(!recorded.reading_sites.is_empty());
    let graphs = hypothesis::replay(contracts.source_assumptions()).unwrap();
    let ctx = context(SCALAR, "read_errno");
    let receipts = recorded
        .reading_sites
        .iter()
        .map(|observation| {
            validate_observation_environment(observation, &recorded.reading_environments).unwrap();
            let canonical = &recorded.reading_environments[&observation.environment_sha256];
            let environment =
                validate_environment(canonical, &observation.environment_sha256).unwrap();
            assert_eq!(serde_json::to_string(&environment).unwrap(), *canonical);
            assert_eq!(
                environment.contract(&observation.declaration),
                Some(&observation.contract)
            );
            let receipt = bind(observation, &ctx, &graphs[&observation.declaration]).unwrap();
            // Original production tuple, before this detached census extension.
            let old_id = qcore_schemas::sha256_hex(
                &serde_json::to_vec(&(
                    observation,
                    &ctx,
                    &receipt.graph_sha256,
                    &receipt.atom_sha256,
                ))
                .unwrap(),
            );
            assert_eq!(receipt.id, old_id);
            let value = serde_json::to_value(&receipt).unwrap();
            let fields = value
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(
                fields,
                std::collections::BTreeSet::from([
                    "schema",
                    "id",
                    "claim",
                    "coverage",
                    "observation",
                    "context",
                    "binding_manifest_sha256",
                    "graph_sha256",
                    "atom_sha256",
                    "proposition_ids",
                    "universal_disposition"
                ])
            );
            assert!(value.get("environments").is_none());
            receipt
        })
        .collect::<Vec<_>>();
    let published = publication_environments(&receipts, &recorded.reading_environments).unwrap();
    assert_eq!(
        published.len(),
        receipts
            .iter()
            .map(|r| &r.observation.environment_sha256)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert!(
        publication_environments(&[], &recorded.reading_environments)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn detached_effective_environment_missing_changed_noncanonical_or_foreign_contract_refuses() {
    let contracts = contracts();
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(SCALAR, "read_errno", &contracts);
    let recorded = recording.finish();
    let observation = &recorded.reading_sites[0];
    let canonical = &recorded.reading_environments[&observation.environment_sha256];
    assert!(validate_observation_environment(observation, &BTreeMap::new()).is_err());
    let changed = format!("{canonical} ");
    assert!(validate_environment(&changed, &observation.environment_sha256).is_err());
    assert!(
        validate_environment(&changed, &qcore_schemas::sha256_hex(changed.as_bytes())).is_err(),
        "recomputed digest does not admit noncanonical bytes"
    );
    let mut unknown: serde_json::Value = serde_json::from_str(canonical).unwrap();
    unknown["unrecognized_authority"] = serde_json::json!(true);
    let unknown = serde_json::to_string(&unknown).unwrap();
    assert!(
        validate_environment(&unknown, &qcore_schemas::sha256_hex(unknown.as_bytes())).is_err()
    );
    let mut foreign = observation.clone();
    foreign.contract =
        ResourceFunctionContract::new([ResourceParameterMode::Borrowed], ResourceReturnMode::None);
    assert!(validate_observation_environment(&foreign, &recorded.reading_environments).is_err());
}

const SCALAR_RETURN: &str =
    "int *__errno_location(void);\nint read_errno_ret(void) { return (*__errno_location ()); }\n";

#[test]
fn scalar_return_site_publishes_binds_and_replays_with_manifest_predicates() {
    let c = contracts();
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(SCALAR_RETURN, "read_errno_ret", &c);
    let recorded = recording.finish();
    assert!(
        !recorded.reading_sites.is_empty(),
        "bound scalar-return route must publish its observation"
    );
    assert!(
        !recorded
            .reading_site_omissions
            .contains_key("route-unbound-in-binding-manifest"),
        "{:?}",
        recorded.reading_site_omissions
    );
    let manifest: serde_json::Value = serde_json::from_str(BINDINGS).unwrap();
    let formal_leaves: serde_json::Value = serde_json::from_str(include_str!(
        "../../../docs/reports/libc-reading-site-evidence/formal-leaves.json"
    ))
    .unwrap();
    let manifest_sha = qcore_schemas::sha256_hex(BINDINGS.as_bytes());
    assert_eq!(
        formal_leaves["parent_binding_manifest_sha256"].as_str(),
        Some(manifest_sha.as_str()),
        "formal-leaves.json must pin the current binding manifest digest"
    );
    let graph = hypothesis::replay(c.source_assumptions()).unwrap();
    let ctx = context(SCALAR_RETURN, "read_errno_ret");
    let receipts = recorded
        .reading_sites
        .iter()
        .map(|observation| {
            assert_eq!(observation.route, Route::ScalarReturn);
            assert_eq!(observation.declaration, "__errno_location");
            assert!(
                observation
                    .model_ids
                    .contains(&"QCore.ScalarAccessorReturn.admission_needs_every_fact".to_owned(),)
            );
            for id in &observation.model_ids {
                assert!(
                    manifest["models"].get(id).is_some(),
                    "unresolved model {id}"
                );
            }
            for id in &observation.prerequisite_ids {
                assert!(
                    manifest["prerequisites"].get(id).is_some(),
                    "unresolved prerequisite {id}"
                );
            }
            validate_observation_environment(observation, &recorded.reading_environments).unwrap();
            let receipt = bind(observation, &ctx, &graph[&observation.declaration]).unwrap();
            assert_eq!(receipt.binding_manifest_sha256, manifest_sha);
            assert_eq!(receipt.universal_disposition, "open");
            assert_eq!(receipt.coverage, "selected-observations-only");
            for id in receipt.proposition_ids.values() {
                let predicates =
                    manifest["propositions"][id]["local_predicate_ids"]["scalar-return"]
                        .as_array()
                        .expect("scalar-return local predicates bound in manifest");
                assert!(!predicates.is_empty());
                for predicate in predicates {
                    assert_eq!(
                        observation
                            .checked_predicates
                            .get(predicate.as_str().unwrap()),
                        Some(&true),
                        "missing checked predicate {predicate} for {id}"
                    );
                }
            }
            receipt
        })
        .collect::<Vec<_>>();
    replay(
        SCALAR_RETURN,
        "read_errno_ret",
        &c,
        None,
        CCompilerDialect::C11,
        &graph,
        &ctx,
        &receipts,
        BINDINGS.as_bytes(),
        &artifacts(),
    )
    .unwrap();
    let published = publication_environments(&receipts, &recorded.reading_environments).unwrap();
    assert!(!published.is_empty());
}

#[test]
fn scalar_return_negative_shapes_and_unbound_route_refuse_publication() {
    let c = contracts();
    for source in [
        "int *__errno_location(void);\nint read_errno_ret(void) { return (*__errno_location ()) + 1; }\n",
        "struct x *__errno_location(void);\nint read_errno_ret(void) { return (*__errno_location ()); }\n",
        "int *__errno_location(int n);\nint read_errno_ret(void) { return (*__errno_location (1)); }\n",
        "int *__errno_location(void);\nint *read_errno_ret(void) { return (*__errno_location ()); }\n",
    ] {
        assert!(observe(source, "read_errno_ret", &c).is_empty(), "{source}");
    }
    let observations = observe(SCALAR_RETURN, "read_errno_ret", &c);
    assert!(!observations.is_empty());
    let graph = hypothesis::replay(c.source_assumptions()).unwrap();
    let ctx = context(SCALAR_RETURN, "read_errno_ret");
    // Unbound `(Route::ScalarReturn, "strerror")` must fail closed in bind().
    let mut unbound = observations[0].clone();
    unbound.declaration = "strerror".into();
    assert!(bind(&unbound, &ctx, &graph["strerror"]).is_err());
    // Mutating the source or context must fail closed in replay().
    let receipts = observations
        .iter()
        .map(|o| bind(o, &ctx, &graph[&o.declaration]).unwrap())
        .collect::<Vec<_>>();
    assert!(
        replay(
            &SCALAR_RETURN.replace("return (*__errno_location ());", "return 0;"),
            "read_errno_ret",
            &c,
            None,
            CCompilerDialect::C11,
            &graph,
            &ctx,
            &receipts,
            BINDINGS.as_bytes(),
            &artifacts(),
        )
        .is_err()
    );
    let mut wrong_ctx = ctx.clone();
    wrong_ctx.semantic_profile = "changed-profile".into();
    assert!(
        replay(
            SCALAR_RETURN,
            "read_errno_ret",
            &c,
            None,
            CCompilerDialect::C11,
            &graph,
            &wrong_ctx,
            &receipts,
            BINDINGS.as_bytes(),
            &artifacts(),
        )
        .is_err()
    );
}
