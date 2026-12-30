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

//! Card CONNECT-DEPENDENCY-OTHER-VIEWS: declared cross-crate contract
//! dependencies (`linkage_contract_v1`, contract spec C15.2) are read by the
//! bounds contract v1 and outer contract v1 loaders with the same reader
//! (`contract_dependency`) and resolution (`qcore_schemas::connect::resolve`)
//! as the resource-v1 loader, refusing retired (`QL005`) and malformed
//! (`QL001`–`QL004`) clauses fail-closed.

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::bounds_contract::{
    BoundsContracts, load_bounds_contract_sources, load_published_bounds_contracts,
};
use qcore_contract::contract_dependency::{WrittenDependency, scan_module};
use qcore_contract::contract_inclusion::{ContractLoadPath, PublishedContractCrate};
use qcore_contract::contract_loader::{PublishedModuleRef, load_resource_contract_sources};
use qcore_contract::outer_contract::load_outer_contract_sources;
use qcore_schemas::connect::{
    CrateFacts, DeclarationFacts, DeclaredDependency, DependencyForm, HoldClass,
    LINKAGE_VOCABULARY, resolve,
};
use qcore_schemas::library_version::LibraryVersion;

fn bounds_one(text: &str) -> Result<BoundsContracts, String> {
    load_bounds_contract_sources(&BTreeMap::from([(
        "app:bounds.qv".to_owned(),
        text.to_owned(),
    )]))
}

fn outer_one(text: &str) -> Result<qcore_contract::outer_contract::OuterContracts, String> {
    load_outer_contract_sources(&BTreeMap::from([(
        "app:outer.qv".to_owned(),
        text.to_owned(),
    )]))
}

fn resource_one(text: &str) -> Result<qcore_schemas::contract::ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "app:res.qv".to_owned(),
        text.to_owned(),
    )]))
}

const BOUNDS_BASE: &str = r#"module contract;
extern fn fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, n, elements);
    requires bounds_index(i, n);
    ensures normal bounds_return_extent(n, elements);
};
"#;

const OUTER_BASE: &str = r#"module contract;
extern fn load_plugin(path: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires outer_contract_v1;
    quant #outer [[contract]] app_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    quant #outer where #config in #loaded [[runtime]] when #result == 0;
    quant #outer #loaded: app_instance.p |-> #kept;
};
"#;

const RESOURCE_BASE: &str = r#"module contract;
extern fn alloc_buf(n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
"#;

#[test]
fn bounds_v1_reads_and_exposes_linkage_dependencies() {
    let linked = BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;\n    quant #link cfl::cfl_list_size;",
    );
    let base = bounds_one(BOUNDS_BASE).expect("base loads");
    let contracts = bounds_one(&linked).expect("linked bounds loads");
    let fill = contracts.contract("fill").expect("fill");

    let expected_written = vec![
        WrittenDependency {
            target_namespace: "libc".into(),
            target_function: "malloc".into(),
            form: DependencyForm::Link,
        },
        WrittenDependency {
            target_namespace: "cfl".into(),
            target_function: "cfl_list_size".into(),
            form: DependencyForm::Link,
        },
    ];
    assert_eq!(fill.contract_dependencies, expected_written);

    let deps = &contracts.contract_dependencies()["fill"];
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].dependent, "fill");
    assert_eq!(deps[0].module, "app:bounds.qv");
    assert_eq!(deps[0].target_namespace, "libc");
    assert_eq!(deps[0].target_function, "malloc");
    assert_eq!(deps[0].form, DependencyForm::Link);
    assert_eq!(deps[0].vocabulary, LINKAGE_VOCABULARY);
    assert_eq!(deps[1].target_namespace, "cfl");
    assert_eq!(deps[1].target_function, "cfl_list_size");

    // Adding a link changes both the declaration digest and environment digest.
    assert_ne!(fill.text_sha256, base.contract("fill").unwrap().text_sha256);
    assert_ne!(contracts.digest(), base.digest());

    // `scan_module` agrees with the bounds loader.
    let scanned: Vec<WrittenDependency> = scan_module(&linked)
        .expect("scan_module")
        .into_iter()
        .map(|(f, w)| {
            assert_eq!(f, "fill");
            w
        })
        .collect();
    assert_eq!(scanned, expected_written);

    // Grouped `premises { link { ... }; };` form loads identically.
    let grouped = BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires linkage_contract_v1;\n    premises {\n        link {\n            quant #link libc::malloc;\n            quant #link cfl::cfl_list_size;\n        };\n    };",
    );
    let grouped_contracts = bounds_one(&grouped).expect("grouped bounds loads");
    assert_eq!(
        grouped_contracts.contract_dependencies(),
        contracts.contract_dependencies()
    );
}

#[test]
fn outer_v1_reads_and_exposes_linkage_dependencies() {
    let linked = OUTER_BASE.replace(
        "requires outer_contract_v1;",
        "requires outer_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::dlopen;\n    quant #link cfl::cfl_list_size;",
    );
    let base = outer_one(OUTER_BASE).expect("base loads");
    let contracts = outer_one(&linked).expect("linked outer loads");
    let loader = &contracts.loaders["load_plugin"];

    let expected_written = vec![
        WrittenDependency {
            target_namespace: "libc".into(),
            target_function: "dlopen".into(),
            form: DependencyForm::Link,
        },
        WrittenDependency {
            target_namespace: "cfl".into(),
            target_function: "cfl_list_size".into(),
            form: DependencyForm::Link,
        },
    ];
    assert_eq!(loader.contract_dependencies, expected_written);

    let deps = &contracts.contract_dependencies()["load_plugin"];
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].dependent, "load_plugin");
    assert_eq!(deps[0].module, "app:outer.qv");
    assert_eq!(deps[0].target_namespace, "libc");
    assert_eq!(deps[0].target_function, "dlopen");
    assert_eq!(deps[0].form, DependencyForm::Link);
    assert_eq!(deps[0].vocabulary, LINKAGE_VOCABULARY);
    assert_eq!(deps[1].target_namespace, "cfl");
    assert_eq!(deps[1].target_function, "cfl_list_size");

    // Adding a link changes loader digest, contract digest, and environment digest.
    assert_ne!(loader.text_sha256, base.loaders["load_plugin"].text_sha256);
    assert_ne!(contracts.digest("app_plugin"), base.digest("app_plugin"));
    assert_ne!(contracts.environment_digest(), base.environment_digest());

    // `scan_module` agrees with the outer loader.
    let scanned: Vec<WrittenDependency> = scan_module(&linked)
        .expect("scan_module")
        .into_iter()
        .map(|(f, w)| {
            assert_eq!(f, "load_plugin");
            w
        })
        .collect();
    assert_eq!(scanned, expected_written);

    // Grouped `premises { link { ... }; };` form loads identically.
    let grouped = OUTER_BASE.replace(
        "requires outer_contract_v1;",
        "requires outer_contract_v1;\n    requires linkage_contract_v1;\n    premises {\n        link {\n            quant #link libc::dlopen;\n            quant #link cfl::cfl_list_size;\n        };\n    };",
    );
    let grouped_contracts = outer_one(&grouped).expect("grouped outer loads");
    assert_eq!(
        grouped_contracts.contract_dependencies(),
        contracts.contract_dependencies()
    );
}

#[test]
fn bounds_and_outer_dependencies_resolve_through_connect_resolve() {
    let bounds_text = BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
    );
    let outer_text = OUTER_BASE.replace(
        "requires outer_contract_v1;",
        "requires outer_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
    );
    let bounds = bounds_one(&bounds_text).expect("bounds loads");
    let outer = outer_one(&outer_text).expect("outer loads");

    let malloc_sha = "a".repeat(64);
    let mut all_deps: Vec<DeclaredDependency> = Vec::new();
    for dep in bounds.contract_dependencies()["fill"]
        .iter()
        .chain(&outer.contract_dependencies()["load_plugin"])
    {
        let mut resolved = dep.clone();
        resolved.dependent_crate = "quirin-provider-app".into();
        resolved.target_crate = "quirin-provider-libc".into();
        resolved.since = Some(LibraryVersion::parse("0.1.0").unwrap());
        resolved.sha256 = Some(malloc_sha.clone());
        all_deps.push(resolved);
    }

    let make_env = |libc_decls: BTreeMap<String, DeclarationFacts>| {
        BTreeMap::from([
            (
                "quirin-provider-app".to_owned(),
                CrateFacts {
                    version: Some(LibraryVersion::parse("0.1.0").unwrap()),
                    dependencies: BTreeSet::from(["quirin-provider-libc".to_owned()]),
                    declarations: BTreeMap::new(),
                },
            ),
            (
                "quirin-provider-libc".to_owned(),
                CrateFacts {
                    version: Some(LibraryVersion::parse("0.1.0").unwrap()),
                    dependencies: BTreeSet::new(),
                    declarations: libc_decls,
                },
            ),
        ])
    };
    let libc_names = BTreeSet::from(["malloc".to_owned()]);

    // Satisfied when target matches digest and version.
    let satisfied_env = make_env(BTreeMap::from([(
        "malloc".to_owned(),
        DeclarationFacts {
            sha256: malloc_sha,
            held: None,
        },
    )]));
    let ok = resolve(&all_deps, &satisfied_env, Some(&libc_names));
    assert!(
        ok.standings.values().all(|s| s.held.is_none()),
        "expected no holds: {:?}",
        ok.standings
    );

    // Held Pending when target digest drifts.
    let drifted_env = make_env(BTreeMap::from([(
        "malloc".to_owned(),
        DeclarationFacts {
            sha256: "b".repeat(64),
            held: None,
        },
    )]));
    let drifted = resolve(&all_deps, &drifted_env, Some(&libc_names));
    assert_eq!(
        drifted.standings[&("quirin-provider-app".to_owned(), "fill".to_owned())].held,
        Some(HoldClass::Pending)
    );
    assert_eq!(
        drifted.standings[&("quirin-provider-app".to_owned(), "load_plugin".to_owned())].held,
        Some(HoldClass::Pending)
    );

    // Held Unknown when target declaration is unloaded.
    let missing_env = make_env(BTreeMap::new());
    let missing = resolve(&all_deps, &missing_env, Some(&libc_names));
    assert_eq!(
        missing.standings[&("quirin-provider-app".to_owned(), "fill".to_owned())].held,
        Some(HoldClass::Unknown)
    );
    assert_eq!(
        missing.standings[&("quirin-provider-app".to_owned(), "load_plugin".to_owned())].held,
        Some(HoldClass::Unknown)
    );
}

#[test]
fn bounds_v1_rejects_malformed_and_retired_dependencies_fail_closed() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "retired requires resource_contract_dependency",
            "requires resource_contract_dependency(\"quirin-provider-libc\", libc::malloc, since \"0.1.0\");",
            "QL005",
        ),
        (
            "retired ensures resource_contract_dependency",
            "ensures normal resource_contract_dependency(\"quirin-provider-libc\", libc::malloc, since \"0.1.0\");",
            "QL005",
        ),
        (
            "link without linkage_contract_v1 marker",
            "quant #link libc::malloc;",
            "QL001",
        ),
        (
            "marker without any link",
            "requires linkage_contract_v1;",
            "QL002",
        ),
        (
            "duplicate marker",
            "requires linkage_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
            "QL002",
        ),
        (
            "bare link target",
            "requires linkage_contract_v1;\n    quant #link malloc;",
            "QL003",
        ),
        (
            "nested qualifier link target",
            "requires linkage_contract_v1;\n    quant #link libc::a::b;",
            "linkage-link-target",
        ),
        (
            "uppercase namespace link target",
            "requires linkage_contract_v1;\n    quant #link Libc::malloc;",
            "QL003",
        ),
        (
            "duplicate link target",
            "requires linkage_contract_v1;\n    quant #link libc::malloc;\n    quant #link libc::malloc;",
            "QL004",
        ),
    ];

    for (label, extra, expected_code) in cases {
        let text = BOUNDS_BASE.replace(
            "requires bounds_contract_v1;",
            &format!("requires bounds_contract_v1;\n    {extra}"),
        );
        let error = bounds_one(&text).expect_err(label);
        assert!(
            error.contains(expected_code),
            "{label}: expected {expected_code}, got: {error}"
        );
    }

    // Marker under `ensures normal` or inside `bounds_review_pending` is rejected.
    let ensures_marker = BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    ensures normal linkage_contract_v1;",
    );
    assert!(bounds_one(&ensures_marker).is_err());

    let reviewed_marker = BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires bounds_review_pending(linkage_contract_v1, \"why\");",
    );
    assert!(bounds_one(&reviewed_marker).is_err());
}

#[test]
fn outer_v1_rejects_malformed_and_retired_dependencies_fail_closed() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "retired requires resource_contract_dependency",
            "requires resource_contract_dependency(\"quirin-provider-libc\", libc::malloc, since \"0.1.0\");",
            "QL005",
        ),
        (
            "retired ensures resource_contract_dependency",
            "ensures normal resource_contract_dependency(\"quirin-provider-libc\", libc::malloc, since \"0.1.0\");",
            "QL005",
        ),
        (
            "link without linkage_contract_v1 marker",
            "quant #link libc::malloc;",
            "QL001",
        ),
        (
            "marker without any link",
            "requires linkage_contract_v1;",
            "QL002",
        ),
        (
            "duplicate marker",
            "requires linkage_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
            "QL002",
        ),
        (
            "bare link target",
            "requires linkage_contract_v1;\n    quant #link malloc;",
            "QL003",
        ),
        (
            "nested qualifier link target",
            "requires linkage_contract_v1;\n    quant #link libc::a::b;",
            "linkage-link-target",
        ),
        (
            "uppercase namespace link target",
            "requires linkage_contract_v1;\n    quant #link Libc::malloc;",
            "QL003",
        ),
        (
            "duplicate link target",
            "requires linkage_contract_v1;\n    quant #link libc::malloc;\n    quant #link libc::malloc;",
            "QL004",
        ),
    ];

    for (label, extra, expected_code) in cases {
        let text = OUTER_BASE.replace(
            "requires outer_contract_v1;",
            &format!("requires outer_contract_v1;\n    {extra}"),
        );
        let error = outer_one(&text).expect_err(label);
        assert!(
            error.contains(expected_code),
            "{label}: expected {expected_code}, got: {error}"
        );
    }

    // Marker under `ensures normal` is rejected fail-closed.
    let ensures_marker = OUTER_BASE.replace(
        "requires outer_contract_v1;",
        "requires outer_contract_v1;\n    ensures normal linkage_contract_v1;",
    );
    let error = outer_one(&ensures_marker).expect_err("ensures marker refused");
    assert!(error.contains("outer-clause-foreign"), "{error}");
}

#[test]
fn bounds_for_bounds_and_platform_specialization_keep_dependencies_consistent() {
    let text = r#"module contract;
extern fn f_bounds(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::malloc;
    requires bounds_extent(p, n, bytes);
};
extern fn f_null_only(p: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::free;
    quant null-deref #p;
};
"#;
    let all = bounds_one(text).expect("loads");
    assert!(all.contract_dependencies().contains_key("f_bounds"));
    assert!(all.contract_dependencies().contains_key("f_null_only"));

    let bounds_view = all.for_bounds();
    assert!(bounds_view.contract_dependencies().contains_key("f_bounds"));
    assert!(
        !bounds_view
            .contract_dependencies()
            .contains_key("f_null_only")
    );

    // Platform-scoped specialization updates/removes dependencies consistently.
    let scoped = r#"module contract;
[[quant #platform Linux]]
extern fn f_plat(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    quant #link libc::malloc;
    requires bounds_extent(p, n, bytes);
};
[[quant #platform Windows]]
extern fn f_plat(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, n, bytes);
};
"#;
    let loaded = bounds_one(scoped).expect("scoped loads");
    assert!(loaded.contract_dependencies().is_empty());

    let linux = loaded.specialize_for_target("x86_64-unknown-linux-gnu");
    assert_eq!(linux.contract_dependencies()["f_plat"].len(), 1);
    assert_eq!(
        linux.contract_dependencies()["f_plat"][0].target_function,
        "malloc"
    );

    let windows = loaded.specialize_for_target("x86_64-pc-windows-msvc");
    assert!(!windows.contract_dependencies().contains_key("f_plat"));

    let unknown = loaded.specialize_for_target(BoundsContracts::UNKNOWN_TARGET);
    assert!(!unknown.contract_dependencies().contains_key("f_plat"));
}

#[test]
fn published_bounds_loader_elaborates_module_level_link_import() {
    let load_path = ContractLoadPath::new([PublishedContractCrate {
        name: "quirin-provider-app".into(),
        namespace: "app".into(),
        version: "0.1.0".into(),
        dependencies: BTreeSet::new(),
        modules: BTreeMap::from([(
            "app/bounds.qv".to_owned(),
            r#"module contract;
#include libc::malloc as quant #link;
extern fn fill(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires bounds_contract_v1;
    requires linkage_contract_v1;
    quant #link malloc;
    requires bounds_extent(p, n, bytes);
};
"#
            .to_owned(),
        )]),
        published: BTreeSet::new(),
    }])
    .expect("load path");

    let contracts = load_published_bounds_contracts(
        &load_path,
        &[PublishedModuleRef {
            crate_name: "quirin-provider-app".into(),
            module: "app/bounds.qv".into(),
        }],
    )
    .expect("published bounds loads with link import");

    let deps = &contracts.contract_dependencies()["fill"];
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].target_namespace, "libc");
    assert_eq!(deps[0].target_function, "malloc");
    assert_eq!(deps[0].form, DependencyForm::Link);
}

#[test]
fn resource_v1_bounds_v1_and_outer_v1_share_the_same_dependency_representation() {
    let res = resource_one(&RESOURCE_BASE.replace(
        "requires resource_contract_v1;",
        "requires resource_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
    ))
    .expect("resource loads");
    let bnd = bounds_one(&BOUNDS_BASE.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
    ))
    .expect("bounds loads");
    let out = outer_one(&OUTER_BASE.replace(
        "requires outer_contract_v1;",
        "requires outer_contract_v1;\n    requires linkage_contract_v1;\n    quant #link libc::malloc;",
    ))
    .expect("outer loads");

    let r_dep = &res.contract_dependencies()["alloc_buf"][0];
    let b_dep = &bnd.contract_dependencies()["fill"][0];
    let o_dep = &out.contract_dependencies()["load_plugin"][0];

    for (left, right) in [(r_dep, b_dep), (r_dep, o_dep)] {
        assert_eq!(left.target_namespace, right.target_namespace);
        assert_eq!(left.target_function, right.target_function);
        assert_eq!(left.form, right.form);
        assert_eq!(left.vocabulary, right.vocabulary);
        assert_eq!(left.clause(), right.clause());
    }

    // Existing resource-v1 refusals remain unchanged.
    for (extra, code) in [
        (
            "requires resource_contract_dependency(\"quirin-provider-libc\", libc::malloc, since \"0.1.0\");",
            "QL005",
        ),
        ("quant #link libc::malloc;", "QL001"),
        ("requires linkage_contract_v1;", "QL002"),
        (
            "requires linkage_contract_v1;\n    quant #link malloc;",
            "QL003",
        ),
        (
            "requires linkage_contract_v1;\n    quant #link libc::malloc;\n    quant #link libc::malloc;",
            "QL004",
        ),
    ] {
        let err = resource_one(&RESOURCE_BASE.replace(
            "requires resource_contract_v1;",
            &format!("requires resource_contract_v1;\n    {extra}"),
        ))
        .expect_err(code);
        assert!(err.contains(code), "resource-v1 expected {code}: {err}");
    }
}
