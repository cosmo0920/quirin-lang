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

//! Card `CONTRACT-INHERIT-NON-V1-CONSUMERS`: verifies that resource-v1
//! inheritance resolves and checks reading equality over `.qv` modules, while
//! non-v1 consumers (observation, lifecycle, chunk/frame source-bound,
//! array-bounds, depends-on, parallel, and outer contract interpreters) fail
//! closed on unresolved `#include` / `contract inherit` instead of silently
//! ignoring inherited clauses.
//!
//! All contract sources use `.qv` module paths and LLP64-safe types (`usize`,
//! `i32`, `u8`, `ptr<mut, u8>` — no plain `long` or `typedef enum`).

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::array_bounds_contract::load_array_bounds_contracts;
use qcore_contract::bounds_contract::load_bounds_contract_sources;
use qcore_contract::chunk_contract::{
    evaluate_boolean_frame_contract, evaluate_chunk_frame_contract, evaluate_chunk_source_contract,
};
use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_lifecycle;
use qcore_contract::contract_loader::{
    PublishedModuleRef, check_source_assumptions, load_published_resource_contracts,
    load_resource_contract_sources,
};
use qcore_contract::contract_observation::{
    ContractFact, check_contract_facts, check_contract_observation, check_typed_contract_facts,
    contract_fact_literal,
};
use qcore_contract::depends_on_contract::load_depends_on_contracts;
use qcore_contract::outer_contract::load_outer_contract_sources;
use qcore_contract::parallel_contract::load_parallel_contracts;
use qcore_schemas::chunk_summary::{
    BooleanFieldResult, ChunkFrameSummaryRecord, ChunkSourceField, ChunkSourcePath,
    ChunkSourceSummaryRecord,
};
use qcore_schemas::premise_flow::View;

const LIBC: &str = "quirin-provider-libc";
const APP: &str = "quirin-provider-app";

fn published_crate(
    name: &str,
    dependencies: &[&str],
    modules: &[(&str, &str)],
    published: &[&str],
) -> PublishedContractCrate {
    PublishedContractCrate {
        name: name.to_owned(),
        namespace: derive_contract_namespace(name).expect("valid provider crate name"),
        version: "0.1.0".to_owned(),
        dependencies: dependencies.iter().map(|d| (*d).to_owned()).collect(),
        modules: modules
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        published: published.iter().map(|m| (*m).to_owned()).collect(),
    }
}

const LIBC_MEM_QV: &str = r#"module contract;

extern fn base_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
"#;

const APP_WRAP_QV: &str = r#"module contract;
#include "quirin-provider-libc:libc/mem.qv";

extern fn app_alloc(bytes: usize) -> ptr<mut, u8>
contract inherit libc::base_alloc;
"#;

const APP_HANDWRITTEN_QV: &str = r#"module contract;

extern fn app_alloc(bytes: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_owned(nullable);
};
"#;

#[test]
fn resource_v1_elaborates_inherited_qv_contract_and_refuses_raw_unresolved() {
    let load_path = ContractLoadPath::new(vec![
        published_crate(LIBC, &[], &[("libc/mem.qv", LIBC_MEM_QV)], &["libc/mem.qv"]),
        published_crate(APP, &[LIBC], &[("app/wrap.qv", APP_WRAP_QV)], &[]),
    ])
    .expect("valid load path");

    let inherited = load_published_resource_contracts(
        &load_path,
        &[PublishedModuleRef::new(APP, "app/wrap.qv")],
    )
    .expect("resource-v1 loader elaborates and gates inherited contract");
    check_source_assumptions(&inherited).expect("retained inclusion evidence replays cleanly");

    let handwritten = load_resource_contract_sources(&BTreeMap::from([(
        "app/wrap.qv".to_owned(),
        APP_HANDWRITTEN_QV.to_owned(),
    )]))
    .expect("hand-written equivalent loads");

    assert_eq!(inherited.functions(), handwritten.functions());

    // Raw resource-v1 loader without a load path fails closed with QI013.
    let raw_err = load_resource_contract_sources(&BTreeMap::from([(
        "app/wrap.qv".to_owned(),
        APP_WRAP_QV.to_owned(),
    )]))
    .expect_err("raw resource-v1 loader must refuse unresolved inclusion");
    assert!(
        raw_err.contains("QI013"),
        "expected QI013 refusal, got: {raw_err}"
    );

    // A non-v1 observation parent cannot be smuggled through the resource-v1
    // loader's inheritance gate (QI012).
    let obs_parent = r#"module contract;
extern fn obs_base(x: i32) -> i32 contract {
    requires x >= 0;
    ensures normal result == x;
};
"#;
    let obs_child = r#"module contract;
#include "quirin-provider-libc:libc/obs.qv";
extern fn obs_wrap(y: i32) -> i32 contract inherit libc::obs_base;
"#;
    let obs_lp = ContractLoadPath::new(vec![
        published_crate(LIBC, &[], &[("libc/obs.qv", obs_parent)], &["libc/obs.qv"]),
        published_crate(APP, &[LIBC], &[("app/obs.qv", obs_child)], &[]),
    ])
    .expect("valid observation load path");
    let gate_err = load_published_resource_contracts(
        &obs_lp,
        &[PublishedModuleRef::new(APP, "app/obs.qv")],
    )
    .expect_err("resource-v1 gate must refuse non-v1 observation parent");
    assert!(
        gate_err.contains("QI012"),
        "expected QI012 consumer-gate refusal, got: {gate_err}"
    );
}

#[test]
fn observation_consumers_fail_closed_on_inherited_contracts() {
    let same_module_inherit = r#"module contract;

extern fn base_policy() -> unit
contract {
    requires x >= 0;
    ensures normal y == 1;
};

extern fn child_policy() -> unit
contract inherit base_policy;
"#;

    let cross_crate_inherit = r#"module contract;
#include "quirin-provider-libc:libc/policy.qv";

extern fn child_policy() -> unit
contract inherit libc::base_policy;
"#;

    let int_values = BTreeMap::from([("x".to_owned(), 1_i128), ("y".to_owned(), 1_i128)]);
    let int_facts = [("x", 1_i128), ("y", 1_i128)];
    let typed_facts = [
        ("x", ContractFact::Integer(1)),
        ("y", ContractFact::Integer(1)),
    ];

    for source in [same_module_inherit, cross_crate_inherit] {
        let obs_err = check_contract_observation(source, "child_policy", &int_values)
            .expect_err("check_contract_observation must refuse unresolved inheritance");
        assert!(
            obs_err.contains("contract loader") || obs_err.contains("Q000"),
            "unexpected observation refusal: {obs_err}"
        );

        let facts_err = check_contract_facts(source, "child_policy", &int_facts)
            .expect_err("check_contract_facts must refuse unresolved inheritance");
        assert!(
            facts_err.contains("contract loader") || facts_err.contains("Q000"),
            "unexpected contract_facts refusal: {facts_err}"
        );

        let typed_err = check_typed_contract_facts(source, "child_policy", &typed_facts)
            .expect_err("check_typed_contract_facts must refuse unresolved inheritance");
        assert!(
            typed_err.contains("contract loader") || typed_err.contains("Q000"),
            "unexpected typed_contract_facts refusal: {typed_err}"
        );

        let lit_err = contract_fact_literal(source, "child_policy", "y")
            .expect_err("contract_fact_literal must refuse unresolved inheritance");
        assert!(
            lit_err.contains("contract loader") || lit_err.contains("Q000"),
            "unexpected contract_fact_literal refusal: {lit_err}"
        );
    }
}

#[test]
fn lifecycle_consumer_fails_closed_on_unresolved_and_preserves_elaborated_entries() {
    let parent_lifecycle_qv = r#"module contract;

extern fn base_open(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_lifecycle_v1(make_node, |^+ resource(node));
    requires resource_lifecycle_v1(drop_node, |^- resource(node));
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};
"#;

    let child_lifecycle_qv = r#"module contract;
#include "quirin-provider-libc:libc/lifecycle.qv";

extern fn wrap_open(bytes: usize) -> ptr<mut, u8>
contract inherit libc::base_open;
"#;

    // Unresolved inclusion/inheritance fails closed across all lifecycle views.
    let raw_sources = BTreeMap::from([("app/lifecycle.qv".to_owned(), child_lifecycle_qv.to_owned())]);
    for view in [View::Resource, View::Bounds, View::Model] {
        let err = contract_lifecycle::replay(view, &raw_sources)
            .expect_err("lifecycle replay must refuse unresolved inheritance");
        assert!(
            err.contains("QI013") || err.contains("contract loader") || err.contains("Q000"),
            "unexpected lifecycle refusal for {view:?}: {err}"
        );
    }

    // Once elaborated and gated by resource-v1, lifecycle replay preserves all
    // inherited lifecycle entries without dropping any clause.
    let load_path = ContractLoadPath::new(vec![
        published_crate(
            LIBC,
            &[],
            &[("libc/lifecycle.qv", parent_lifecycle_qv)],
            &["libc/lifecycle.qv"],
        ),
        published_crate(
            APP,
            &[LIBC],
            &[("app/lifecycle.qv", child_lifecycle_qv)],
            &[],
        ),
    ])
    .expect("valid lifecycle load path");

    let loaded = load_published_resource_contracts(
        &load_path,
        &[PublishedModuleRef::new(APP, "app/lifecycle.qv")],
    )
    .expect("resource-v1 elaborates inherited lifecycle contract");

    let docs = contract_lifecycle::replay(View::Resource, loaded.source_assumptions())
        .expect("elaborated resource assumptions replay cleanly in lifecycle consumer");
    let wrap_doc = &docs["wrap_open"];
    assert_eq!(wrap_doc.entries.len(), 2);
    assert!(wrap_doc.entries.contains_key("make_node"));
    assert!(wrap_doc.entries.contains_key("drop_node"));
}

#[test]
fn chunk_and_frame_source_bound_consumers_fail_closed_on_inherited_contracts() {
    let inherited_frame_qv = r#"module contract;
#include "quirin-provider-libc:libc/chunk.qv";

extern fn touch_meta(c: borrow<'call, mut, Chunk> use one) -> unit
contract inherit libc::base_touch_meta;
"#;

    let frame_record = ChunkFrameSummaryRecord {
        function: "touch_meta".to_owned(),
        source: "chunk.c".to_owned(),
        layout: vec![("lock".to_owned(), "i32".to_owned())],
        writes: vec![("meta".to_owned(), 1)],
    };

    let err_chunk = evaluate_chunk_frame_contract(&frame_record, inherited_frame_qv)
        .expect_err("evaluate_chunk_frame_contract must refuse unresolved inheritance");
    assert!(
        err_chunk.contains("contract loader") || err_chunk.contains("Q000"),
        "unexpected chunk frame refusal: {err_chunk}"
    );

    let protected = BTreeSet::from(["lock".to_owned()]);
    let err_bool =
        evaluate_boolean_frame_contract(&frame_record, inherited_frame_qv, "Chunk", &protected)
            .expect_err("evaluate_boolean_frame_contract must refuse unresolved inheritance");
    assert!(
        err_bool.contains("contract loader") || err_bool.contains("Q000"),
        "unexpected boolean frame refusal: {err_bool}"
    );

    let inherited_source_qv = r#"module contract;
#include "quirin-provider-libc:libc/chunk.qv";

extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract inherit libc::base_clear_busy;
"#;

    let source_record = ChunkSourceSummaryRecord {
        result_kind: BooleanFieldResult::I32,
        function: "clear_busy".to_owned(),
        source_revision: "declared-test-premise".to_owned(),
        field: ChunkSourceField::Busy,
        paths: [false, true].map(|initial| ChunkSourcePath {
            initial_value: initial,
            final_value: false,
            return_value: i32::from(initial) - 1,
            branches: vec![initial],
            writes: if initial { vec![false] } else { vec![] },
            frame_writes: vec![],
        }),
        dependencies: BTreeMap::new(),
        profile_assumptions: BTreeMap::from([("source_binding".to_owned(), "not_verified".to_owned())]),
    };

    let err_src = evaluate_chunk_source_contract(&source_record, inherited_source_qv)
        .expect_err("evaluate_chunk_source_contract must refuse unresolved inheritance");
    assert!(
        err_src.contains("contract loader") || err_src.contains("Q000"),
        "unexpected chunk source refusal: {err_src}"
    );
}

#[test]
fn non_v1_specialized_loaders_refuse_inherited_contracts_without_silent_skip() {
    // Deliberately contains NO `#bounds`, `#depends_on`, or `#parallel`
    // substrings in the child file: those clauses would live in the inherited
    // parent, so a fast-skip without an unresolved-inclusion check would fail
    // open by returning an empty table.
    let child_only_inherit_qv = r#"module contract;
#include "quirin-provider-libc:libc/specialized.qv";

extern fn my_buf_op(dst: ptr<mut, u8>, len: usize) -> i32
contract inherit libc::base_buf_op;
"#;

    let sources = BTreeMap::from([(
        "app/specialized.qv".to_owned(),
        child_only_inherit_qv.to_owned(),
    )]);

    let ab_err = load_array_bounds_contracts(&sources)
        .expect_err("load_array_bounds_contracts must fail closed on unresolved inheritance");
    assert!(
        ab_err.contains("QI013"),
        "expected QI013 from array_bounds_contract, got: {ab_err}"
    );

    let dep_err = load_depends_on_contracts(&sources)
        .expect_err("load_depends_on_contracts must fail closed on unresolved inheritance");
    assert!(
        dep_err.contains("QI013"),
        "expected QI013 from depends_on_contract, got: {dep_err}"
    );

    let par_err = load_parallel_contracts(&sources)
        .expect_err("load_parallel_contracts must fail closed on unresolved inheritance");
    assert!(
        par_err.contains("QI013"),
        "expected QI013 from parallel_contract, got: {par_err}"
    );

    let bounds_err = load_bounds_contract_sources(&sources)
        .expect_err("load_bounds_contract_sources must fail closed on unresolved inheritance");
    assert!(
        bounds_err.contains("QI013"),
        "expected QI013 from bounds_contract, got: {bounds_err}"
    );

    let outer_err = load_outer_contract_sources(&sources)
        .expect_err("load_outer_contract_sources must fail closed on unresolved inheritance");
    assert!(
        outer_err.contains("contract loader") || outer_err.contains("Q000"),
        "expected parse refusal from outer_contract, got: {outer_err}"
    );
}
