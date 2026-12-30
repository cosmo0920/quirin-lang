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

//! Card LINKAGE-PREMISES-BLOCK-RERENDER: verify that `premises { ... };`
//! blocks holding a vocabulary's own clauses (and, where supported,
//! `link { quant #link NS::NAME; };`) are handled consistently and fail-closed
//! across every contract vocabulary:
//!
//! - `resource_contract_v1` (direct loading, `[[local]]` re-rendering,
//!   `contract inherit` elaboration, and `[| quant #c_ffi |]` refusal),
//! - `bounds_contract_v1` (direct loading, `text_sha256` / `canonical_sha256`
//!   parity, and `contract inherit` elaboration),
//! - `outer_contract_v1` (direct loading and `text_sha256` parity),
//! - model vocabularies (bounded lifecycle frame & boolean-field models in
//!   `chunk_contract`, plus integer observation & typed policy models in
//!   `contract_observation`).

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::bounds_contract::{
    BoundsContracts, load_bounds_contract_sources, load_published_bounds_contracts,
    verify_bounds_inclusion_evidence,
};
use qcore_contract::chunk_contract::{
    evaluate_chunk_frame_contract, evaluate_chunk_source_contract,
};
use qcore_contract::contract_dependency::{WrittenDependency, scan_module, without_linkage_blocks};
use qcore_contract::contract_inclusion::{ContractLoadPath, PublishedContractCrate};
use qcore_contract::contract_loader::{
    PublishedModuleRef, load_published_resource_contracts, load_resource_contract_sources,
};
use qcore_contract::contract_observation::{
    ContractFact, ObservationVerdict, check_contract_facts, check_contract_observation,
    check_typed_contract_facts, contract_fact_literal,
};
use qcore_contract::outer_contract::{OuterContracts, load_outer_contract_sources};
use qcore_frontend::frontend::parse_source_program;
use qcore_schemas::chunk_summary::{
    BooleanFieldResult, ChunkFrameSummaryRecord, ChunkSourceField, ChunkSourcePath,
    ChunkSourceSummaryRecord,
};
use qcore_schemas::connect::DependencyForm;

fn assert_block_free_tokens_match(flat_source: &str, grouped_source: &str) {
    let flat_prog = parse_source_program(flat_source).expect("flat source parses");
    let grouped_prog = parse_source_program(grouped_source).expect("grouped source parses");
    assert_eq!(
        flat_prog.declarations.len(),
        grouped_prog.declarations.len(),
        "declaration count must match"
    );
    for (flat_decl, grouped_decl) in flat_prog
        .declarations
        .iter()
        .zip(grouped_prog.declarations.iter())
    {
        assert_eq!(
            without_linkage_blocks(&grouped_decl.value.tokens),
            flat_decl.value.tokens,
            "without_linkage_blocks must reproduce flat tokens for `{}`",
            flat_decl.value.name
        );
    }
}

fn resource_one(text: &str) -> Result<qcore_schemas::contract::ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "app:res.qv".to_owned(),
        text.to_owned(),
    )]))
}

fn bounds_one(text: &str) -> Result<BoundsContracts, String> {
    load_bounds_contract_sources(&BTreeMap::from([(
        "app:bounds.qv".to_owned(),
        text.to_owned(),
    )]))
}

fn outer_one(text: &str) -> Result<OuterContracts, String> {
    load_outer_contract_sources(&BTreeMap::from([(
        "app:outer.qv".to_owned(),
        text.to_owned(),
    )]))
}

// =========================================================================
// 1. resource_contract_v1
// =========================================================================

#[test]
fn resource_v1_premises_block_own_clauses_and_linkage_parity() {
    let flat_own = r#"module contract;
extern fn touch_buf(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
"#;
    let grouped_own = r#"module contract;
extern fn touch_buf(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    premises {
        ensures normal resource_borrowed(p);
        ensures normal resource_borrowed(n);
    };
    ensures normal resource_return_none();
};
"#;
    assert_block_free_tokens_match(flat_own, grouped_own);
    let flat_loaded = resource_one(flat_own).expect("flat resource-v1 loads");
    let grouped_loaded = resource_one(grouped_own).expect("grouped resource-v1 loads");
    assert_eq!(
        flat_loaded.functions()["touch_buf"],
        grouped_loaded.functions()["touch_buf"]
    );

    let flat_linked = r#"module contract;
extern fn wrap_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::free;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;
    let grouped_linked = r#"module contract;
extern fn wrap_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            quant #link libc::free;
        };
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    assert_block_free_tokens_match(flat_linked, grouped_linked);
    assert_eq!(
        scan_module(flat_linked).expect("scan flat"),
        scan_module(grouped_linked).expect("scan grouped")
    );
    let flat_loaded = resource_one(flat_linked).expect("flat linked resource-v1 loads");
    let grouped_loaded = resource_one(grouped_linked).expect("grouped linked resource-v1 loads");
    assert_eq!(
        flat_loaded.functions()["wrap_free"],
        grouped_loaded.functions()["wrap_free"]
    );
    assert_eq!(
        flat_loaded.contract_dependencies(),
        grouped_loaded.contract_dependencies()
    );
}

#[test]
fn resource_v1_premises_block_with_local_condition_and_inheritance_rerender() {
    // `[[local]]` / `quant cell` re-rendering (`local_condition::without_local`)
    // compares block-free tokens, so a `premises { ... };` block beside a local
    // cell protocol loads identically to the flat form.
    let flat_local = r#"module contract;
extern fn register_item(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_none();
    quant cell #s: flb_sched.ch_events[0] |-> #fresh(descriptor) when #s.ch_events[0] != -1;
};
"#;
    let grouped_local = r#"module contract;
extern fn register_item(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {
        ensures normal resource_borrowed(c);
        ensures normal resource_return_none();
    };
    quant cell #s: flb_sched.ch_events[0] |-> #fresh(descriptor) when #s.ch_events[0] != -1;
};
"#;
    assert_block_free_tokens_match(flat_local, grouped_local);
    let flat_loaded = resource_one(flat_local).expect("flat local resource-v1 loads");
    let grouped_loaded = resource_one(grouped_local).expect("grouped local resource-v1 loads");
    assert_eq!(flat_loaded.functions(), grouped_loaded.functions());
    assert_eq!(
        flat_loaded.cell_protocols(),
        grouped_loaded.cell_protocols()
    );

    // `premises { ... };` inside a `[[local]]` condition block is refused by
    // the frontend (`linkage-premises-placement`).
    let premises_in_local = r#"module contract;
extern fn register_item(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_none();
    quant #c = (#c.x != 0);
    quant #c in {
        premises {
            ensures normal resource_borrowed(c);
        };
    } : [[local]];
};
"#;
    let err = resource_one(premises_in_local).unwrap_err();
    assert!(err.contains("linkage-premises-placement"), "{err}");

    // `contract inherit` elaboration (`contract_inclusion::canonical_shape`):
    // a parent resource-v1 declaration with `premises { link { ... }; ... };`
    // elaborates into the child with links stripped (D2/G7), matching a flat parent.
    let parent_grouped = r#"module contract;
extern fn base_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            quant #link libc::free;
        };
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    let parent_flat = r#"module contract;
extern fn base_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;
    let child = r#"module contract;
#include "qcore-provider-parent:parent/base.qv";
extern fn app_free(p: ptr<mut, u8>) -> unit
contract inherit parent::base_free;
"#;
    let run_inherit = |parent_text: &'static str| {
        let path = ContractLoadPath::new([
            PublishedContractCrate {
                name: "qcore-provider-parent".into(),
                namespace: "parent".into(),
                version: "0.1.0".into(),
                dependencies: BTreeSet::new(),
                modules: BTreeMap::from([("parent/base.qv".into(), parent_text.into())]),
                published: BTreeSet::from(["parent/base.qv".into()]),
            },
            PublishedContractCrate {
                name: "qcore-provider-app".into(),
                namespace: "app".into(),
                version: "0.1.0".into(),
                dependencies: BTreeSet::from(["qcore-provider-parent".into()]),
                modules: BTreeMap::from([("app/child.qv".into(), child.into())]),
                published: BTreeSet::from(["app/child.qv".into()]),
            },
        ])
        .expect("load path");
        let selected = vec![PublishedModuleRef {
            crate_name: "qcore-provider-app".into(),
            module: "app/child.qv".into(),
        }];
        load_published_resource_contracts(&path, &selected).expect("published resource loads")
    };
    let from_grouped = run_inherit(parent_grouped);
    let from_flat = run_inherit(parent_flat);
    assert_eq!(
        from_grouped.functions()["app_free"],
        from_flat.functions()["app_free"]
    );
    // The child's inherit directive is its own link (links are not inherited).
    assert!(
        from_grouped
            .contract_dependencies()
            .get("app_free")
            .is_none_or(|deps| deps.iter().all(|d| d.target_namespace != "libc"))
    );

    // `[| quant #c_ffi |]` does not strip linkage blocks and fails closed on
    // `premises { ... };`.
    let ffi_grouped = r#"module contract;
[| quant #c_ffi |]
extern fn read_pair(p: ptr<const, c"struct pair">) -> i32
contract {
    requires resource_contract_v1;
    premises {
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    let err = resource_one(ffi_grouped).unwrap_err();
    assert!(err.contains("#c_ffi"), "{err}");
}

#[test]
fn resource_v1_premises_block_rejects_malformed_and_disallowed_clauses() {
    // Link without `requires linkage_contract_v1;` -> QL001.
    let missing_marker = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {
        link {
            quant #link libc::free;
        };
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    let err = resource_one(missing_marker).unwrap_err();
    assert!(err.contains("QL001"), "{err}");

    // Retired `resource_contract_dependency(...)` inside `premises { ... };` -> QL005.
    let retired = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {
        requires resource_contract_dependency("libc", "free");
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    let err = resource_one(retired).unwrap_err();
    assert!(err.contains("QL005"), "{err}");

    // Foreign clause (`quant #outer`) inside `premises { ... };` -> rejected.
    let foreign = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        ensures normal resource_borrowed(p);
    };
    ensures normal resource_return_none();
};
"#;
    assert!(resource_one(foreign).is_err());

    // Empty `premises {};`, nested `premises { premises { ... }; };`, and
    // non-link clause inside `link { ... };` -> rejected by frontend.
    let empty_block = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {};
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;
    assert!(
        resource_one(empty_block)
            .unwrap_err()
            .contains("linkage-block")
    );

    let nested_block = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    premises {
        premises {
            ensures normal resource_borrowed(p);
        };
    };
    ensures normal resource_return_none();
};
"#;
    assert!(
        resource_one(nested_block)
            .unwrap_err()
            .contains("linkage-premises-placement")
    );

    let non_link_in_link = r#"module contract;
extern fn f(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            ensures normal resource_borrowed(p);
        };
    };
    ensures normal resource_return_none();
};
"#;
    assert!(
        resource_one(non_link_in_link)
            .unwrap_err()
            .contains("linkage-link-entry")
    );
}

// =========================================================================
// 2. bounds_contract_v1
// =========================================================================

#[test]
fn bounds_v1_premises_block_own_clauses_and_digest_parity() {
    // Own clauses only (no links), including `requires bounds_*`,
    // `quant null-deref`, `quant wellformed`, and `ensures normal`.
    let flat_own = r#"module contract;
extern fn fill(p: ptr<mut, u8>, q: ptr<const, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, n, elements);
    requires bounds_index(i, n);
    quant null-deref #p;
    quant wellformed #q[#n];
    ensures normal bounds_return_extent(n, elements);
};
"#;
    let grouped_own = r#"module contract;
extern fn fill(p: ptr<mut, u8>, q: ptr<const, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    premises {
        requires bounds_extent(p, n, elements);
        requires bounds_index(i, n);
        quant null-deref #p;
        quant wellformed #q[#n];
    };
    ensures normal bounds_return_extent(n, elements);
};
"#;
    assert_block_free_tokens_match(flat_own, grouped_own);
    let flat_loaded = bounds_one(flat_own).expect("flat bounds-v1 loads");
    let grouped_loaded = bounds_one(grouped_own).expect("grouped bounds-v1 loads");
    let flat_fn = flat_loaded.contract("fill").expect("flat fill");
    let grouped_fn = grouped_loaded.contract("fill").expect("grouped fill");
    assert_eq!(flat_fn.clauses, grouped_fn.clauses);
    assert_eq!(flat_fn.text_sha256, grouped_fn.text_sha256);
    assert_eq!(flat_fn.canonical_sha256, grouped_fn.canonical_sha256);
    assert!(grouped_fn.contract_dependencies.is_empty());

    // Own clauses + `link { quant #link ...; };` with `requires linkage_contract_v1;`.
    let flat_linked = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::malloc;
    requires bounds_extent(p, n, elements);
    requires bounds_index(i, n);
    ensures normal bounds_return_extent(n, elements);
};
"#;
    let grouped_linked = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            quant #link libc::malloc;
        };
        requires bounds_extent(p, n, elements);
        requires bounds_index(i, n);
    };
    ensures normal bounds_return_extent(n, elements);
};
"#;
    assert_block_free_tokens_match(flat_linked, grouped_linked);
    assert_eq!(
        scan_module(flat_linked).expect("scan flat bounds"),
        scan_module(grouped_linked).expect("scan grouped bounds")
    );
    let flat_loaded = bounds_one(flat_linked).expect("flat linked bounds-v1 loads");
    let grouped_loaded = bounds_one(grouped_linked).expect("grouped linked bounds-v1 loads");
    let flat_fn = flat_loaded.contract("fill").expect("flat fill");
    let grouped_fn = grouped_loaded.contract("fill").expect("grouped fill");
    assert_eq!(flat_fn.clauses, grouped_fn.clauses);
    assert_eq!(flat_fn.text_sha256, grouped_fn.text_sha256);
    assert_eq!(flat_fn.canonical_sha256, grouped_fn.canonical_sha256);
    assert_eq!(
        grouped_fn.contract_dependencies,
        vec![WrittenDependency {
            target_namespace: "libc".into(),
            target_function: "malloc".into(),
            form: DependencyForm::Link,
        }]
    );
    assert_eq!(
        flat_loaded.contract_dependencies(),
        grouped_loaded.contract_dependencies()
    );
}

#[test]
fn bounds_v1_premises_block_inheritance_rerender() {
    let parent_grouped = r#"module contract;
extern fn base_fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            quant #link libc::malloc;
        };
        requires bounds_extent(p, n, elements);
        requires bounds_index(i, n);
    };
    ensures normal bounds_return_extent(n, elements);
};
"#;
    let parent_flat = r#"module contract;
extern fn base_fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, n, elements);
    requires bounds_index(i, n);
    ensures normal bounds_return_extent(n, elements);
};
"#;
    let child = r#"module contract;
#include "qcore-provider-parent:parent/bounds.qv";
extern fn app_fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract inherit parent::base_fill;
"#;
    let run_inherit = |parent_text: &'static str| {
        let path = ContractLoadPath::new([
            PublishedContractCrate {
                name: "qcore-provider-parent".into(),
                namespace: "parent".into(),
                version: "0.1.0".into(),
                dependencies: BTreeSet::new(),
                modules: BTreeMap::from([("parent/bounds.qv".into(), parent_text.into())]),
                published: BTreeSet::from(["parent/bounds.qv".into()]),
            },
            PublishedContractCrate {
                name: "qcore-provider-app".into(),
                namespace: "app".into(),
                version: "0.1.0".into(),
                dependencies: BTreeSet::from(["qcore-provider-parent".into()]),
                modules: BTreeMap::from([("app/child.qv".into(), child.into())]),
                published: BTreeSet::from(["app/child.qv".into()]),
            },
        ])
        .expect("load path");
        let selected = vec![PublishedModuleRef {
            crate_name: "qcore-provider-app".into(),
            module: "app/child.qv".into(),
        }];
        let loaded =
            load_published_bounds_contracts(&path, &selected).expect("published bounds loads");
        verify_bounds_inclusion_evidence(&loaded).expect("inclusion evidence verifies");
        loaded
    };
    let from_grouped = run_inherit(parent_grouped);
    let from_flat = run_inherit(parent_flat);
    let grouped_child = from_grouped.contract("app_fill").expect("app_fill");
    let flat_child = from_flat.contract("app_fill").expect("app_fill");
    assert_eq!(grouped_child.clauses, flat_child.clauses);
    assert_eq!(grouped_child.text_sha256, flat_child.text_sha256);
    assert_eq!(grouped_child.canonical_sha256, flat_child.canonical_sha256);
    assert!(grouped_child.contract_dependencies.is_empty());
}

#[test]
fn bounds_v1_premises_block_rejects_malformed_and_disallowed_clauses() {
    // Foreign resource-v1 clause inside `premises { ... };`.
    let foreign_resource = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        requires bounds_extent(p, n, elements);
        ensures normal resource_borrowed(p);
    };
};
"#;
    assert!(bounds_one(foreign_resource).is_err());

    // Foreign outer-v1 clause inside `premises { ... };`.
    let foreign_outer = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        requires bounds_extent(p, n, elements);
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    };
};
"#;
    assert!(bounds_one(foreign_outer).is_err());

    // Link inside `premises { ... };` without `requires linkage_contract_v1;` -> QL001.
    let missing_marker = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        link {
            quant #link libc::malloc;
        };
        requires bounds_extent(p, n, elements);
    };
};
"#;
    assert!(bounds_one(missing_marker).unwrap_err().contains("QL001"));

    // Marker inside `premises { ... };` with no link -> QL002.
    let marker_without_link = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        requires linkage_contract_v1;
        requires bounds_extent(p, n, elements);
    };
};
"#;
    assert!(
        bounds_one(marker_without_link)
            .unwrap_err()
            .contains("QL002")
    );

    // Retired `resource_contract_dependency(...)` inside `premises { ... };` -> QL005.
    let retired = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        requires resource_contract_dependency("libc", "malloc");
        requires bounds_extent(p, n, elements);
    };
};
"#;
    assert!(bounds_one(retired).unwrap_err().contains("QL005"));

    // Empty `premises {};` and nested `premises` -> rejected by frontend.
    let empty_block = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {};
    requires bounds_extent(p, n, elements);
};
"#;
    assert!(
        bounds_one(empty_block)
            .unwrap_err()
            .contains("linkage-block")
    );

    let nested_block = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    premises {
        premises {
            requires bounds_extent(p, n, elements);
        };
    };
};
"#;
    assert!(
        bounds_one(nested_block)
            .unwrap_err()
            .contains("linkage-premises-placement")
    );
}

// =========================================================================
// 3. outer_contract_v1
// =========================================================================

#[test]
fn outer_v1_premises_block_own_clauses_and_digest_parity() {
    let flat_own = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    quant #outer where #config in #loaded [[runtime]] when #result == 0;
    quant #outer #loaded: app_instance.p |-> #kept;
};
"#;
    let grouped_own = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    premises {
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
        quant #outer #loaded: app_instance.p |-> #kept;
    };
};
"#;
    assert_block_free_tokens_match(flat_own, grouped_own);
    let flat_loaded = outer_one(flat_own).expect("flat outer-v1 loads");
    let grouped_loaded = outer_one(grouped_own).expect("grouped outer-v1 loads");
    let flat_loader = &flat_loaded.loaders["load_plugin"];
    let grouped_loader = &grouped_loaded.loaders["load_plugin"];
    assert_eq!(flat_loader.text_sha256, grouped_loader.text_sha256);
    assert_eq!(flat_loader.contract, grouped_loader.contract);
    assert_eq!(flat_loader.statement, grouped_loader.statement);
    assert_eq!(flat_loader.runtime, grouped_loader.runtime);
    assert_eq!(flat_loader.envelope, grouped_loader.envelope);
    assert!(grouped_loader.contract_dependencies.is_empty());

    // Own clauses + `link { quant #link ...; };` with `requires linkage_contract_v1;`.
    let flat_linked = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::dlopen;
    quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    quant #outer where #config in #loaded [[runtime]] when #result == 0;
    quant #outer #loaded: app_instance.p |-> #kept;
};
"#;
    let grouped_linked = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    requires linkage_contract_v1;
    premises {
        link {
            quant #link libc::dlopen;
        };
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
    quant #outer #loaded: app_instance.p |-> #kept;
};
"#;
    assert_block_free_tokens_match(flat_linked, grouped_linked);
    assert_eq!(
        scan_module(flat_linked).expect("scan flat outer"),
        scan_module(grouped_linked).expect("scan grouped outer")
    );
    let flat_loaded = outer_one(flat_linked).expect("flat linked outer-v1 loads");
    let grouped_loaded = outer_one(grouped_linked).expect("grouped linked outer-v1 loads");
    let flat_loader = &flat_loaded.loaders["load_plugin"];
    let grouped_loader = &grouped_loaded.loaders["load_plugin"];
    assert_eq!(flat_loader.text_sha256, grouped_loader.text_sha256);
    assert_eq!(
        grouped_loader.contract_dependencies,
        vec![WrittenDependency {
            target_namespace: "libc".into(),
            target_function: "dlopen".into(),
            form: DependencyForm::Link,
        }]
    );
    assert_eq!(
        flat_loaded.contract_dependencies(),
        grouped_loaded.contract_dependencies()
    );
}

#[test]
fn outer_v1_premises_block_rejects_malformed_and_disallowed_clauses() {
    // Foreign bounds-v1 clause inside `premises { ... };` -> `outer-clause-foreign`.
    let foreign_bounds = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {
        requires bounds_contract_v1;
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
};
"#;
    assert!(
        outer_one(foreign_bounds)
            .unwrap_err()
            .contains("outer-clause-foreign")
    );

    // Foreign resource-v1 clause inside `premises { ... };` -> `outer-clause-foreign`.
    let foreign_resource = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {
        ensures normal resource_borrowed(path);
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
};
"#;
    assert!(
        outer_one(foreign_resource)
            .unwrap_err()
            .contains("outer-clause-foreign")
    );

    // Link inside `premises { ... };` without `requires linkage_contract_v1;` -> QL001.
    let missing_marker = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {
        link {
            quant #link libc::dlopen;
        };
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
};
"#;
    assert!(outer_one(missing_marker).unwrap_err().contains("QL001"));

    // Marker inside `premises { ... };` with no link -> QL002.
    let marker_without_link = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {
        requires linkage_contract_v1;
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
};
"#;
    assert!(
        outer_one(marker_without_link)
            .unwrap_err()
            .contains("QL002")
    );

    // Retired `resource_contract_dependency(...)` inside `premises { ... };` -> QL005.
    let retired = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {
        requires resource_contract_dependency("libc", "dlopen");
        quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
        quant #outer where #config in #loaded [[runtime]] when #result == 0;
    };
};
"#;
    assert!(outer_one(retired).unwrap_err().contains("QL005"));

    // Empty `premises {};` -> rejected by frontend.
    let empty_block = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    premises {};
    quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    quant #outer where #config in #loaded [[runtime]] when #result == 0;
};
"#;
    assert!(
        outer_one(empty_block)
            .unwrap_err()
            .contains("linkage-block")
    );
}

// =========================================================================
// 4. Model vocabularies (bounded lifecycle & observation/policy models)
// =========================================================================

#[test]
fn model_chunk_frame_premises_block_parity_and_refusals() {
    let summary = ChunkFrameSummaryRecord {
        function: "mark_dirty".into(),
        source: "test-fixture".into(),
        layout: vec![
            ("lock".into(), "i32".into()),
            ("dirty".into(), "i32".into()),
        ],
        writes: vec![("dirty".into(), 1)],
    };
    let flat = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    requires chunk_is_live;
    requires exclusive_chunk_access;
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    let grouped = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    premises {
        requires chunk_is_live;
        requires exclusive_chunk_access;
    };
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    assert_block_free_tokens_match(flat, grouped);
    let flat_checked = evaluate_chunk_frame_contract(&summary, flat).expect("flat frame model");
    let grouped_checked =
        evaluate_chunk_frame_contract(&summary, grouped).expect("grouped frame model");
    assert_eq!(flat_checked, grouped_checked);

    // Model vocabulary rejects `quant #link` inside `premises { link { ... }; };`.
    let with_link = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    premises {
        link {
            quant #link libc::free;
        };
        requires chunk_is_live;
        requires exclusive_chunk_access;
    };
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    let err = evaluate_chunk_frame_contract(&summary, with_link).unwrap_err();
    assert!(
        err.contains("frame contract supports requires and normal postconditions only"),
        "{err}"
    );

    // Model vocabulary rejects `requires linkage_contract_v1;` inside `premises { ... };`.
    let with_marker = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    premises {
        requires linkage_contract_v1;
        requires chunk_is_live;
        requires exclusive_chunk_access;
    };
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    let err = evaluate_chunk_frame_contract(&summary, with_marker).unwrap_err();
    assert!(
        err.contains("frame contract must require live storage and exclusive access"),
        "{err}"
    );

    // Model vocabulary rejects retired `resource_contract_dependency(...)` inside `premises { ... };`.
    let with_retired = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    premises {
        requires resource_contract_dependency("libc", "free");
        requires chunk_is_live;
        requires exclusive_chunk_access;
    };
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    let err = evaluate_chunk_frame_contract(&summary, with_retired).unwrap_err();
    assert!(err.contains("unsupported frame precondition"), "{err}");

    // Empty `premises {};` refused by frontend.
    let empty_block = r#"module contract;
extern fn mark_dirty(chunk: borrow<'call, mut, Chunk> use one) -> unit
contract {
    premises {};
    requires chunk_is_live;
    requires exclusive_chunk_access;
    ensures normal writes_only_declared_fields == 1;
    ensures normal lock_is_preserved == 1;
    ensures normal field_dirty == 1;
};
"#;
    assert!(
        evaluate_chunk_frame_contract(&summary, empty_block)
            .unwrap_err()
            .contains("linkage-block")
    );
}

#[test]
fn model_chunk_boolean_field_premises_block_parity_and_refusals() {
    let summary = ChunkSourceSummaryRecord {
        result_kind: BooleanFieldResult::I32,
        function: "clear_busy".into(),
        source_revision: "declared-test-premise".into(),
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
        profile_assumptions: BTreeMap::from([("source_binding".into(), "not_verified".into())]),
    };

    let flat = r#"module contract;
extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract {
    requires chunk_is_live;
    requires exclusive_chunk_access;
    requires busy_is_boolean;
    requires lock_is_boolean;
    ensures normal busy == 0;
    ensures normal result == old_busy - 1;
    ensures normal lock == old_lock;
};
"#;
    let grouped = r#"module contract;
extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract {
    premises {
        requires chunk_is_live;
        requires exclusive_chunk_access;
        requires busy_is_boolean;
        requires lock_is_boolean;
    };
    ensures normal busy == 0;
    ensures normal result == old_busy - 1;
    ensures normal lock == old_lock;
};
"#;
    assert_block_free_tokens_match(flat, grouped);
    let flat_eval = evaluate_chunk_source_contract(&summary, flat).expect("flat boolean model");
    let grouped_eval =
        evaluate_chunk_source_contract(&summary, grouped).expect("grouped boolean model");
    assert_eq!(flat_eval.checked_states(), grouped_eval.checked_states());
    assert_eq!(flat_eval.function(), grouped_eval.function());

    // Model vocabulary rejects `quant #link` inside `premises { link { ... }; };`.
    let with_link = r#"module contract;
extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract {
    premises {
        link {
            quant #link libc::free;
        };
        requires chunk_is_live;
        requires exclusive_chunk_access;
        requires busy_is_boolean;
        requires lock_is_boolean;
    };
    ensures normal busy == 0;
    ensures normal result == old_busy - 1;
    ensures normal lock == old_lock;
};
"#;
    let err = evaluate_chunk_source_contract(&summary, with_link).unwrap_err();
    assert!(
        err.contains("bounded source profile supports requires and ensures normal only"),
        "{err}"
    );

    // Model vocabulary rejects retired `resource_contract_dependency(...)` inside `premises { ... };`.
    let with_retired = r#"module contract;
extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract {
    premises {
        requires resource_contract_dependency("libc", "free");
        requires chunk_is_live;
        requires exclusive_chunk_access;
        requires busy_is_boolean;
        requires lock_is_boolean;
    };
    ensures normal busy == 0;
    ensures normal result == old_busy - 1;
    ensures normal lock == old_lock;
};
"#;
    let err = evaluate_chunk_source_contract(&summary, with_retired).unwrap_err();
    assert!(
        err.contains("unsupported bounded source precondition"),
        "{err}"
    );

    // A false postcondition inside `premises { ... };` cannot be silently skipped.
    let violated = r#"module contract;
extern fn clear_busy(chunk: borrow<'call, mut, InputChunk> use one) -> i32
contract {
    requires chunk_is_live;
    requires exclusive_chunk_access;
    requires busy_is_boolean;
    requires lock_is_boolean;
    premises {
        ensures normal busy == 1;
    };
    ensures normal result == old_busy - 1;
    ensures normal lock == old_lock;
};
"#;
    assert!(evaluate_chunk_source_contract(&summary, violated).is_err());
}

#[test]
fn model_observation_and_typed_policy_premises_block_parity_and_refusals() {
    // Integer/boolean observation model.
    let obs_flat = r#"module contract;
extern fn step_counter() -> unit
contract {
    requires a >= 0;
    requires b >= 0;
    ensures normal sum == a + b;
};
"#;
    let obs_grouped = r#"module contract;
extern fn step_counter() -> unit
contract {
    premises {
        requires a >= 0;
        requires b >= 0;
    };
    ensures normal sum == a + b;
};
"#;
    assert_block_free_tokens_match(obs_flat, obs_grouped);
    let values = BTreeMap::from([("a".into(), 2), ("b".into(), 3), ("sum".into(), 5)]);
    assert_eq!(
        check_contract_observation(obs_flat, "step_counter", &values).expect("flat obs"),
        check_contract_observation(obs_grouped, "step_counter", &values).expect("grouped obs")
    );
    check_contract_facts(
        obs_grouped,
        "step_counter",
        &[("a", 2), ("b", 3), ("sum", 5)],
    )
    .expect("grouped obs facts");

    // Precondition failure inside `premises { ... };` is still enforced.
    let outside = BTreeMap::from([("a".into(), -1), ("b".into(), 3), ("sum".into(), 2)]);
    assert_eq!(
        check_contract_observation(obs_grouped, "step_counter", &outside).expect("outside"),
        ObservationVerdict::OutsidePreconditions {
            predicate: "a >= 0".into(),
        }
    );

    // Postcondition violation inside `premises { ... };` is still enforced.
    let bad_post = r#"module contract;
extern fn step_counter() -> unit
contract {
    requires a >= 0;
    premises {
        ensures normal sum == 999;
    };
};
"#;
    assert!(
        check_contract_observation(bad_post, "step_counter", &values)
            .unwrap_err()
            .contains("observed contract violation")
    );

    // `quant #link` inside `premises { link { ... }; };` is rejected fail-closed.
    let obs_link = r#"module contract;
extern fn step_counter() -> unit
contract {
    premises {
        link {
            quant #link libc::free;
        };
        requires a >= 0;
    };
    ensures normal sum == a + b;
};
"#;
    assert!(
        check_contract_observation(obs_link, "step_counter", &values)
            .unwrap_err()
            .contains("observation supports requires and ensures normal only")
    );

    // Typed policy model (`check_typed_contract_facts` & `contract_fact_literal`).
    let policy_flat = r#"module contract;
extern fn backend_policy() -> unit
contract {
    requires mode == "active";
    ensures normal protocol == "v1";
};
"#;
    let policy_grouped = r#"module contract;
extern fn backend_policy() -> unit
contract {
    premises {
        requires mode == "active";
    };
    ensures normal protocol == "v1";
};
"#;
    assert_block_free_tokens_match(policy_flat, policy_grouped);
    let facts = [
        ("mode", ContractFact::Text("active".into())),
        ("protocol", ContractFact::Text("v1".into())),
    ];
    check_typed_contract_facts(policy_flat, "backend_policy", &facts).expect("flat policy");
    check_typed_contract_facts(policy_grouped, "backend_policy", &facts).expect("grouped policy");
    assert_eq!(
        contract_fact_literal(policy_flat, "backend_policy", "protocol").expect("flat literal"),
        contract_fact_literal(policy_grouped, "backend_policy", "protocol")
            .expect("grouped literal")
    );

    let policy_link = r#"module contract;
extern fn backend_policy() -> unit
contract {
    premises {
        link {
            quant #link libc::free;
        };
        requires mode == "active";
    };
    ensures normal protocol == "v1";
};
"#;
    assert!(
        check_typed_contract_facts(policy_link, "backend_policy", &facts)
            .unwrap_err()
            .contains("contract policy supports requires and ensures normal only")
    );
    assert!(
        contract_fact_literal(policy_link, "backend_policy", "protocol")
            .unwrap_err()
            .contains("contract policy supports requires and ensures normal only")
    );
}
