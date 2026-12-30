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

//! Card `CONNECT-RESOLVER-ITERATION-PARITY`: binds Rust
//! `qcore_schemas::connect::resolve` to the Lean bounded fixed-point iteration
//! `QCore.MeasureConnect.execResolveIter` via the shared canonical vector table
//! `crates/qcore-schemas/tests/vectors/measure_connect.vectors.json`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::connect::{
    CrateFacts, DeclarationFacts, DeclaredDependency, DependencyForm, HoldClass,
    LINKAGE_VOCABULARY, resolve,
};
use qcore_schemas::library_version::LibraryVersion;
use serde_json::Value;

const VECTORS_JSON: &str = include_str!("vectors/measure_connect.vectors.json");
const CRATE: &str = "quirin-provider-vec";

fn parse_graph(value: &Value) -> Vec<(u64, u64, bool)> {
    if value.as_str() == Some("empty") {
        return Vec::new();
    }
    let obj = value.as_object().expect("DepGraph ctor object");
    assert_eq!(obj.get("ctor").and_then(Value::as_str), Some("edge"));
    let args = obj
        .get("args")
        .and_then(Value::as_array)
        .expect("edge args");
    assert_eq!(args.len(), 4);
    let dep = args[0].as_u64().expect("dependent nat");
    let tgt = args[1].as_u64().expect("target nat");
    let ok = args[2].as_bool().expect("localOk bool");
    let mut out = vec![(dep, tgt, ok)];
    out.extend(parse_graph(&args[3]));
    out
}

fn parse_env(value: &Value) -> BTreeSet<u64> {
    if value.as_str() == Some("empty") {
        return BTreeSet::new();
    }
    let obj = value.as_object().expect("EnvHolds ctor object");
    assert_eq!(obj.get("ctor").and_then(Value::as_str), Some("hold"));
    let args = obj
        .get("args")
        .and_then(Value::as_array)
        .expect("hold args");
    assert_eq!(args.len(), 2);
    let node = args[0].as_u64().expect("node nat");
    let mut out = BTreeSet::from([node]);
    out.extend(parse_env(&args[1]));
    out
}

#[test]
fn connect_resolve_matches_lean_resolve_iter_vectors() {
    let spec: Value = serde_json::from_str(VECTORS_JSON).expect("valid vectors JSON");
    let tables = spec["tables"].as_array().expect("tables array");
    let table = tables
        .iter()
        .find(|t| t["name"].as_str() == Some("resolve_iter"))
        .expect("resolve_iter table");
    let vectors = table["vectors"].as_array().expect("vectors array");
    let expected_count = table["expected_count"].as_u64().expect("expected_count") as usize;
    assert_eq!(vectors.len(), expected_count);

    let v010 = LibraryVersion::parse("0.1.0").unwrap();
    let v020 = LibraryVersion::parse("0.2.0").unwrap();
    let ok_sha = "a".repeat(64);
    let bad_sha = "b".repeat(64);

    for vec in vectors {
        let id = vec["id"].as_str().expect("vector id");
        let edges = parse_graph(&vec["input"]["graph"]);
        let env_holds = parse_env(&vec["input"]["env"]);
        let query = vec["input"]["query"].as_u64().expect("query nat");
        let expected = vec["expected"].as_bool().expect("expected bool");

        let mut nodes: BTreeSet<u64> = env_holds.clone();
        nodes.insert(query);
        for &(dep, tgt, _) in &edges {
            nodes.insert(dep);
            nodes.insert(tgt);
        }

        let declarations = nodes
            .into_iter()
            .map(|n| {
                (
                    format!("f{n}"),
                    DeclarationFacts {
                        sha256: ok_sha.clone(),
                        held: env_holds.contains(&n).then_some(HoldClass::Unknown),
                    },
                )
            })
            .collect();

        let environment = BTreeMap::from([(
            CRATE.to_owned(),
            CrateFacts {
                version: Some(v010),
                dependencies: BTreeSet::new(),
                declarations,
            },
        )]);

        let deps: Vec<DeclaredDependency> = edges
            .iter()
            .map(|&(dep, tgt, local_ok)| DeclaredDependency {
                dependent_crate: CRATE.to_owned(),
                dependent: format!("f{dep}"),
                module: "m.qv".to_owned(),
                target_crate: CRATE.to_owned(),
                target_namespace: "vec".to_owned(),
                target_function: format!("f{tgt}"),
                since: Some(v010),
                removed: Some(v020),
                sha256: Some(if local_ok {
                    ok_sha.clone()
                } else {
                    bad_sha.clone()
                }),
                form: DependencyForm::Link,
                vocabulary: LINKAGE_VOCABULARY.to_owned(),
            })
            .collect();

        let resolution = resolve(&deps, &environment, None);
        let key = (CRATE.to_owned(), format!("f{query}"));
        let is_held = resolution
            .standings
            .get(&key)
            .is_some_and(|standing| standing.held.is_some())
            || env_holds.contains(&query);
        assert_eq!(
            is_held, expected,
            "vector `{id}`: Rust resolve disagreed with Lean execResolveIter"
        );

        let mut reversed = deps.clone();
        reversed.reverse();
        let rev_resolution = resolve(&reversed, &environment, None);
        assert_eq!(
            resolution, rev_resolution,
            "vector `{id}`: Rust resolve must be order-independent"
        );
    }
}
