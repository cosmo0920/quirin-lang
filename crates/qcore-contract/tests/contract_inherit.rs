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

//! Card CONTRACT-INHERIT: contract inclusion and inheritance against fixture
//! contract crates. Positive fixtures show an inherited environment loading
//! exactly like its hand-written equivalent, with its provenance; one negative
//! control per refusal code shows each refusal is reachable and fails closed.
//!
//! No real provider crate is read: the fixtures under
//! `tests/fixtures/contract_inherit/` stand in for them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_loader::{
    PublishedModuleRef, check_source_assumptions, declared_abi_signatures_of,
    declared_literal_argument_premises, declared_variadic_data_tails, literal_argument_premises,
    load_published_resource_contracts, load_resource_contract_sources, variadic_data_tails,
};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::sha256_hex;

const LIBC: &str = "quirin-provider-libc";
const CFL: &str = "quirin-provider-cfl";
const FLB: &str = "quirin-provider-fluent-bit";
const APP: &str = "quirin-provider-app";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/contract_inherit")
}

fn read_crate_modules(name: &str) -> BTreeMap<String, String> {
    let root = fixtures().join(name).join("contracts");
    let mut modules = BTreeMap::new();
    let mut pending = vec![root.clone()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let logical = path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/");
                // Normalise a Windows checkout's CRLF so digests are stable.
                let text = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("\r\n", "\n");
                modules.insert(logical, text);
            }
        }
    }
    modules
}

fn krate(
    name: &str,
    dependencies: &[&str],
    modules: BTreeMap<String, String>,
    published: &[&str],
) -> PublishedContractCrate {
    PublishedContractCrate {
        name: name.to_owned(),
        namespace: derive_contract_namespace(name).expect("fixture crate names derive"),
        version: "0.1.0".to_owned(),
        dependencies: dependencies.iter().map(|d| (*d).to_owned()).collect(),
        modules,
        published: published.iter().map(|m| (*m).to_owned()).collect(),
    }
}

/// The fixture load path: libc and cfl have no dependencies, fluent-bit
/// depends on both, app depends on fluent-bit only.
fn fixture_crates() -> Vec<PublishedContractCrate> {
    vec![
        krate(
            LIBC,
            &[],
            read_crate_modules(LIBC),
            &["libc/string.qv", "libc/heap.qv"],
        ),
        krate(CFL, &[], read_crate_modules(CFL), &["cfl/table.qv"]),
        krate(
            FLB,
            &[LIBC, CFL],
            read_crate_modules(FLB),
            &["fluent_bit/wrappers.qv"],
        ),
        krate(APP, &[FLB], read_crate_modules(APP), &[]),
    ]
}

fn fixture_load_path() -> ContractLoadPath {
    ContractLoadPath::new(fixture_crates()).unwrap()
}

fn load(
    load_path: &ContractLoadPath,
    selection: &[(&str, &str)],
) -> Result<ResourceContracts, String> {
    let selection: Vec<_> = selection
        .iter()
        .map(|(c, m)| PublishedModuleRef::new(*c, *m))
        .collect();
    load_published_resource_contracts(load_path, &selection)
}

fn hand_written() -> ResourceContracts {
    let text = read_crate_modules(FLB)["fluent_bit/hand_written.qv"].clone();
    load_resource_contract_sources(&BTreeMap::from([("hand_written.qcore".to_owned(), text)]))
        .unwrap()
}

// ---------------------------------------------------------------------------
// Positive fixtures
// ---------------------------------------------------------------------------

#[test]
fn inherited_wrappers_load_exactly_like_their_hand_written_equivalent() {
    let inherited = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let written = hand_written();
    // Custody modes, owner indices and result modes: identical.
    assert_eq!(inherited.functions(), written.functions());
    assert_eq!(inherited.functions().len(), 6);
    // Every rederived fact a consumer reads is identical too.
    assert_eq!(
        declared_abi_signatures_of(&inherited).unwrap(),
        declared_abi_signatures_of(&written).unwrap()
    );
    assert_eq!(
        declared_literal_argument_premises(&inherited).unwrap(),
        declared_literal_argument_premises(&written).unwrap()
    );
    assert_eq!(
        declared_variadic_data_tails(&inherited).unwrap(),
        BTreeSet::from(["flb_printf".to_owned()])
    );
    // Only the selected module's declarations enter the environment: an
    // included module contributes parents, not functions.
    for parent in [
        "memcpy",
        "free",
        "realloc",
        "printf",
        "malloc",
        "cfl_table_put",
    ] {
        assert!(inherited.contract(parent).is_none(), "{parent} leaked");
    }
    check_source_assumptions(&inherited).unwrap();
}

#[test]
fn the_retained_source_is_the_parent_contract_under_the_positional_renaming() {
    let inherited = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let key = format!("{FLB}:fluent_bit/wrappers.qv");
    let text = &inherited.source_assumptions()[&key];
    assert!(!text.contains("#include"));
    assert!(!text.contains("inherit"));
    // memcpy's `dest, src, n` became flb_memcpy's `to, from, bytes`.
    assert!(text.contains(
        "contract { requires resource_contract_v1; ensures normal resource_borrowed(to); \
         ensures normal resource_borrowed(from); ensures normal resource_borrowed(bytes); \
         ensures normal resource_return_none(); };"
    ));
    // The owner index of `resource_stored` and the premise's parameter follow
    // the position, not the parent's names.
    assert!(text.contains("requires resource_literal_argument(val_size, 0);"));
    assert!(text.contains("resource_stored(val, ht, nonnull)"));
    // The retained text loads on its own, like any hand-written module.
    let alone = load_resource_contract_sources(&BTreeMap::from([(key, text.clone())])).unwrap();
    assert_eq!(alone.functions(), inherited.functions());
    assert_eq!(
        literal_argument_premises(inherited.source_assumptions()).unwrap()["flb_table_put"][0]
            .parameter,
        2
    );
    assert_eq!(
        variadic_data_tails(inherited.source_assumptions()).unwrap(),
        BTreeSet::from(["flb_printf".to_owned()])
    );
}

#[test]
fn evidence_carries_each_chain_with_crate_version_module_and_digest() {
    let inherited = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let key = format!("{FLB}:fluent_bit/wrappers.qv");
    let evidence = &inherited.inclusion_evidence()[&key];
    let libc = read_crate_modules(LIBC);
    assert_eq!(evidence.module.crate_name, FLB);
    assert_eq!(evidence.module.crate_version, "0.1.0");
    assert_eq!(
        evidence.module.sha256,
        sha256_hex(evidence.source.as_bytes())
    );
    assert_eq!(
        evidence.included.keys().cloned().collect::<Vec<_>>(),
        [
            format!("{CFL}:cfl/table.qv"),
            format!("{LIBC}:libc/heap.qv"),
            format!("{LIBC}:libc/string.qv"),
        ]
    );
    let memcpy = &evidence.inherited["flb_memcpy"];
    assert_eq!(memcpy.len(), 1);
    assert_eq!(memcpy[0].declaration, "memcpy");
    assert_eq!(memcpy[0].module.crate_name, LIBC);
    assert_eq!(memcpy[0].module.module, "libc/string.qv");
    assert_eq!(
        memcpy[0].module.sha256,
        sha256_hex(libc["libc/string.qv"].as_bytes())
    );
    // The own-module chain: flb_sds_destroy -> flb_free -> libc::free.
    let chain: Vec<_> = evidence.inherited["flb_sds_destroy"]
        .iter()
        .map(|link| (link.declaration.as_str(), link.module.crate_name.as_str()))
        .collect();
    assert_eq!(chain, [("flb_free", FLB), ("free", LIBC)]);
    assert_eq!(evidence.inherited.len(), 6);
}

#[test]
fn a_chain_crosses_three_crates_through_direct_dependencies_only() {
    let inherited = load(&fixture_load_path(), &[(APP, "app/chain.qv")]).unwrap();
    let key = format!("{APP}:app/chain.qv");
    let evidence = &inherited.inclusion_evidence()[&key];
    let chain: Vec<_> = evidence.inherited["app_copy"]
        .iter()
        .map(|link| (link.declaration.as_str(), link.module.crate_name.as_str()))
        .collect();
    assert_eq!(chain, [("flb_memcpy", FLB), ("memcpy", LIBC)]);
    let release: Vec<_> = evidence.inherited["app_release"]
        .iter()
        .map(|link| link.declaration.as_str())
        .collect();
    assert_eq!(release, ["flb_sds_destroy", "flb_free", "free"]);
    // The transitive include closure is retained so the replay needs no load
    // path, even though app may not include libc itself.
    assert_eq!(evidence.included.len(), 4);
    assert_eq!(
        inherited.contract("app_copy"),
        hand_written().contract("flb_memcpy")
    );
    check_source_assumptions(&inherited).unwrap();
}

#[test]
fn selecting_the_parent_module_beside_the_child_is_still_one_function_each() {
    let both = load(
        &fixture_load_path(),
        &[(FLB, "fluent_bit/wrappers.qv"), (LIBC, "libc/string.qv")],
    )
    .unwrap();
    assert!(both.contract("memcpy").is_some());
    assert_eq!(both.contract("flb_memcpy"), both.contract("memcpy"));
    // A module without inclusion carries no evidence.
    assert_eq!(both.inclusion_evidence().len(), 1);
    check_source_assumptions(&both).unwrap();
}

// ---------------------------------------------------------------------------
// Provenance, identity and replay
// ---------------------------------------------------------------------------

fn environment_digest(contracts: &ResourceContracts) -> String {
    sha256_hex(&serde_json::to_vec(contracts).unwrap())
}

#[test]
fn a_change_to_the_parent_text_changes_the_childs_contract_identity() {
    let before = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let mut crates = fixture_crates();
    // A comment-only edit: the elaborated text and the modes do not move, but
    // the parent's identity does, and so does the environment's.
    crates[0]
        .modules
        .get_mut("libc/string.qv")
        .unwrap()
        .push_str("// edited\n");
    let after = load(
        &ContractLoadPath::new(crates).unwrap(),
        &[(FLB, "fluent_bit/wrappers.qv")],
    )
    .unwrap();
    assert_eq!(before.functions(), after.functions());
    assert_eq!(before.source_assumptions(), after.source_assumptions());
    assert_ne!(before.inclusion_evidence(), after.inclusion_evidence());
    assert_ne!(environment_digest(&before), environment_digest(&after));
}

#[test]
fn an_environment_without_inclusion_serializes_exactly_as_before() {
    let written = hand_written();
    let json = serde_json::to_value(&written).unwrap();
    let keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["functions", "source_assumptions"]);
    let inherited = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let json = serde_json::to_value(&inherited).unwrap();
    assert!(json.get("inclusion_evidence").is_some());
    let round: ResourceContracts = serde_json::from_value(json).unwrap();
    assert_eq!(round, inherited);
    check_source_assumptions(&round).unwrap();
}

fn assert_code(result: Result<impl std::fmt::Debug, String>, code: &str) -> String {
    let error = result.expect_err("expected a refusal");
    assert!(error.starts_with(code), "expected {code}, got: {error}");
    eprintln!("refusal: {error}");
    error
}

#[test]
fn tampered_or_orphaned_evidence_is_refused_on_recheck() {
    let inherited = load(&fixture_load_path(), &[(FLB, "fluent_bit/wrappers.qv")]).unwrap();
    let key = format!("{FLB}:fluent_bit/wrappers.qv");
    let json = serde_json::to_value(&inherited).unwrap();
    let mutate = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut value = json.clone();
        edit(&mut value);
        let contracts: ResourceContracts = serde_json::from_value(value).unwrap();
        check_source_assumptions(&contracts)
    };
    // A retained parent edited without its digest.
    assert_code(
        mutate(&|v| {
            v["inclusion_evidence"][&key]["included"][format!("{LIBC}:libc/heap.qv")]["source"] =
                "module contract;\n".into();
        }),
        "QI016",
    );
    // A retained parent edited *with* a matching digest: the replay no longer
    // reproduces the retained elaborated text.
    let edited = read_crate_modules(LIBC)["libc/heap.qv"].replace(
        "nullable);\n    ensures normal resource_return_none",
        "nonnull);\n    ensures normal resource_return_none",
    );
    assert_code(
        mutate(&|v| {
            let entry =
                &mut v["inclusion_evidence"][&key]["included"][format!("{LIBC}:libc/heap.qv")];
            entry["source"] = edited.clone().into();
            entry["identity"]["sha256"] = sha256_hex(edited.as_bytes()).into();
        }),
        "QI016",
    );
    // A retained module the replay never reaches.
    assert_code(
        mutate(&|v| {
            let extra =
                v["inclusion_evidence"][&key]["included"][format!("{CFL}:cfl/table.qv")].clone();
            v["inclusion_evidence"][&key]["included"]["quirin-provider-cfl:cfl/extra.qcore"] =
                extra;
        }),
        "QI016",
    );
    // A chain edited in the evidence.
    assert_code(
        mutate(&|v| {
            v["inclusion_evidence"][&key]["inherited"]["flb_free"][0]["declaration"] =
                "malloc".into();
        }),
        "QI016",
    );
    // Evidence for a module the environment does not retain.
    assert_code(
        mutate(&|v| {
            let entry = v["inclusion_evidence"][&key].clone();
            v["inclusion_evidence"]["quirin-provider-app:app/other.qcore"] = entry;
        }),
        "QI016",
    );
}

// ---------------------------------------------------------------------------
// Namespaces
// ---------------------------------------------------------------------------

#[test]
fn recorded_namespaces_equal_the_derived_ones() {
    for (name, namespace) in [
        ("quirin-provider-libc", "libc"),
        ("quirin-provider-cfl", "cfl"),
        ("quirin-provider-mpack", "mpack"),
        ("quirin-provider-msgpack", "msgpack"),
        ("quirin-provider-fluent-bit", "fluent_bit"),
        ("quirin-provider-fluent-otel-proto", "fluent_otel_proto"),
        ("quirin-provider-shared", "shared"),
        // Card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING (the user's option B):
        // the second admitted prefix derives the same way.
        ("qcore-provider-chunkio", "chunkio"),
        ("quirin-provider-cmetrics", "cmetrics"),
        ("quirin-provider-ctraces", "ctraces"),
        ("qcore-provider-libevent", "libevent"),
        ("qcore-provider-librdkafka", "librdkafka"),
    ] {
        assert_eq!(derive_contract_namespace(name).as_deref(), Some(namespace));
    }
    // Two prefixes, one remainder: one namespace (the load path refuses the
    // pair, `qi017_…`).
    assert_eq!(
        derive_contract_namespace("quirin-provider-libc"),
        derive_contract_namespace("qcore-provider-libc")
    );
    for crate_ in fixture_crates() {
        assert_eq!(
            derive_contract_namespace(&crate_.name).as_deref(),
            Some(crate_.namespace.as_str())
        );
    }
    for refused in [
        "other-provider-chunkio",
        "qcore-chunkio",
        "quirin-plugin-chunkio",
        "libc",
        "quirin-provider-",
        "quirin-provider-1x",
        "qcore-provider-",
        "qcore-provider-1x",
        "qcore-provider-Libc",
    ] {
        assert_eq!(derive_contract_namespace(refused), None, "{refused}");
    }
}

// ---------------------------------------------------------------------------
// Negative controls, one per refusal code
// ---------------------------------------------------------------------------

const HEADER: &str = "module contract;\n";

/// A load path where fluent-bit's module is `child` and libc's published
/// modules are the fixture ones plus `extra`.
fn with_child(child: &str, extra_libc: &[(&str, &str)]) -> Result<ResourceContracts, String> {
    let mut crates = fixture_crates();
    for (module, text) in extra_libc {
        crates[0]
            .modules
            .insert((*module).to_owned(), (*text).to_owned());
        crates[0].published.insert((*module).to_owned());
    }
    crates[2]
        .modules
        .insert("fluent_bit/child.qcore".into(), child.to_owned());
    load(
        &ContractLoadPath::new(crates).map_err(|e| e.to_string())?,
        &[(FLB, "fluent_bit/child.qcore")],
    )
}

fn child(includes: &[&str], body: &str) -> String {
    let mut text = HEADER.to_owned();
    for include in includes {
        text.push_str(&format!("#include \"{include}\";\n"));
    }
    text.push_str(body);
    text
}

const STRING: &str = "quirin-provider-libc:libc/string.qv";
const HEAP: &str = "quirin-provider-libc:libc/heap.qv";
const COPY: &str = "extern fn c(a: ptr<mut, u8>, b: ptr<const, u8>, n: usize) -> ptr<mut, u8>";

#[test]
fn qi001_malformed_inclusion_forms_are_refused() {
    // `inherit` on `unsafe extern fn`.
    assert_code(
        with_child(
            &child(
                &[HEAP],
                "unsafe extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::free;\n",
            ),
            &[],
        ),
        "QI001",
    );
    // A directive after a declaration.
    assert_code(
        with_child(
            &format!(
                "{HEADER}extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::free;\n#include \"{HEAP}\";\n"
            ),
            &[],
        ),
        "QI001",
    );
    // Two qualifier levels.
    assert_code(
        with_child(
            &child(
                &[HEAP],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit a::libc::free;\n",
            ),
            &[],
        ),
        "QI001",
    );
    // Extra signature syntax on the child.
    assert_code(
        with_child(
            &child(
                &[HEAP],
                "extern fn f(p: ptr<mut, u8>) -> unit effects { io } contract inherit libc::free;\n",
            ),
            &[],
        ),
        "QI001",
    );
}

#[test]
fn qi002_extension_clauses_are_refused() {
    assert_code(
        with_child(
            &child(
                &[STRING],
                &format!(
                    "{COPY} contract inherit libc::memcpy {{ requires resource_literal_argument(n, 0); }};\n"
                ),
            ),
            &[],
        ),
        "QI002",
    );
}

#[test]
fn qi003_malformed_targets_are_refused() {
    for target in [
        "libc/string.qv",
        "quirin-provider-libc:../libc/string.qv",
        "quirin-provider-libc:/libc/string.qv",
    ] {
        assert_code(
            with_child(
                &child(
                    &[target],
                    &format!("{COPY} contract inherit libc::memcpy;\n"),
                ),
                &[],
            ),
            "QI003",
        );
    }
}

#[test]
fn qi004_an_undeclared_or_absent_crate_is_refused() {
    // app declares only fluent-bit, so libc is not reachable from it.
    let mut crates = fixture_crates();
    crates[3].modules.insert(
        "app/direct.qcore".into(),
        child(
            &[STRING],
            &format!("{COPY} contract inherit libc::memcpy;\n"),
        ),
    );
    assert_code(
        load(
            &ContractLoadPath::new(crates).unwrap(),
            &[(APP, "app/direct.qcore")],
        ),
        "QI004",
    );
    // A crate that is not on the load path at all.
    assert_code(
        with_child(
            &child(
                &["quirin-provider-mpack:mpack/writer.qv"],
                "extern fn f() -> unit contract inherit mpack::g;\n",
            ),
            &[],
        ),
        "QI004",
    );
    // libc, with no dependencies, can include nothing from another crate.
    let mut crates = fixture_crates();
    crates[0].modules.insert(
        "libc/up.qcore".into(),
        child(&["quirin-provider-cfl:cfl/table.qv"], "extern fn f(p: ptr<mut, u8>, q: ptr<mut, u8>, n: usize) -> i32 contract inherit cfl::cfl_table_put;\n"),
    );
    assert_code(
        load(
            &ContractLoadPath::new(crates).unwrap(),
            &[(LIBC, "libc/up.qcore")],
        ),
        "QI004",
    );
}

#[test]
fn qi005_an_unpublished_or_absent_module_is_refused() {
    assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/internal.qv"],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::internal_release;\n",
            ),
            &[],
        ),
        "QI005",
    );
    assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/absent.qcore"],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::free;\n",
            ),
            &[],
        ),
        "QI005",
    );
    // Own-crate includes need publication too: hand_written.qcore is not published.
    assert_code(
        with_child(
            &child(
                &["quirin-provider-fluent-bit:fluent_bit/hand_written.qv"],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit fluent_bit::flb_free;\n",
            ),
            &[],
        ),
        "QI005",
    );
}

#[test]
fn qi006_include_cycles_are_refused() {
    let mut crates = fixture_crates();
    crates[0].modules.insert(
        "libc/a.qcore".into(),
        child(
            &["quirin-provider-libc:libc/b.qcore"],
            "extern fn a(p: ptr<mut, u8>) -> unit contract inherit libc::b;\n",
        ),
    );
    crates[0].modules.insert(
        "libc/b.qcore".into(),
        child(
            &["quirin-provider-libc:libc/a.qcore"],
            "extern fn b(p: ptr<mut, u8>) -> unit contract inherit libc::a;\n",
        ),
    );
    crates[0]
        .published
        .extend(["libc/a.qcore".to_owned(), "libc/b.qcore".to_owned()]);
    let error = assert_code(
        load(
            &ContractLoadPath::new(crates).unwrap(),
            &[(LIBC, "libc/a.qcore")],
        ),
        "QI006",
    );
    assert!(
        error.contains(
            "libc/a.qcore -> quirin-provider-libc:libc/b.qcore -> quirin-provider-libc:libc/a.qcore"
        ),
        "{error}"
    );
    // Self-inclusion.
    let mut crates = fixture_crates();
    crates[0].modules.insert(
        "libc/self.qcore".into(),
        child(
            &["quirin-provider-libc:libc/self.qcore"],
            "extern fn s(p: ptr<mut, u8>) -> unit contract inherit libc::s;\n",
        ),
    );
    crates[0].published.insert("libc/self.qcore".to_owned());
    assert_code(
        load(
            &ContractLoadPath::new(crates).unwrap(),
            &[(LIBC, "libc/self.qcore")],
        ),
        "QI006",
    );
}

#[test]
fn qi007_a_duplicate_include_is_refused() {
    assert_code(
        with_child(
            &child(
                &[STRING, STRING],
                &format!("{COPY} contract inherit libc::memcpy;\n"),
            ),
            &[],
        ),
        "QI007",
    );
}

#[test]
fn qi008_an_unknown_parent_is_refused() {
    assert_code(
        with_child(
            &child(
                &[STRING],
                &format!("{COPY} contract inherit libc::memmove;\n"),
            ),
            &[],
        ),
        "QI008",
    );
    assert_code(
        with_child(
            &child(&[], &format!("{COPY} contract inherit nowhere;\n")),
            &[],
        ),
        "QI008",
    );
}

#[test]
fn qi009_two_published_modules_of_one_crate_declaring_the_parent_are_ambiguous() {
    let duplicate = read_crate_modules(LIBC)["libc/string.qv"].clone();
    let error = assert_code(
        with_child(
            &child(
                &[STRING, "quirin-provider-libc:libc/string2.qcore"],
                &format!("{COPY} contract inherit libc::memcpy;\n"),
            ),
            &[("libc/string2.qcore", &duplicate)],
        ),
        "QI009",
    );
    assert!(error.contains("2 declarations"), "{error}");
}

#[test]
fn qi010_signature_disagreements_are_refused() {
    for signature in [
        // Arity.
        "extern fn c(a: ptr<mut, u8>, b: ptr<const, u8>) -> ptr<mut, u8>",
        // A parameter type.
        "extern fn c(a: ptr<mut, u8>, b: ptr<mut, u8>, n: usize) -> ptr<mut, u8>",
        // The result type.
        "extern fn c(a: ptr<mut, u8>, b: ptr<const, u8>, n: usize) -> unit",
    ] {
        assert_code(
            with_child(
                &child(
                    &[STRING],
                    &format!("{signature} contract inherit libc::memcpy;\n"),
                ),
                &[],
            ),
            "QI010",
        );
    }
}

#[test]
fn qi011_inheritance_cycles_are_refused() {
    assert_code(
        with_child(
            &child(
                &[],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit g;\nextern fn g(p: ptr<mut, u8>) -> unit contract inherit f;\n",
            ),
            &[],
        ),
        "QI011",
    );
    assert_code(
        with_child(
            &child(
                &[],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit f;\n",
            ),
            &[],
        ),
        "QI011",
    );
}

#[test]
fn qi012_a_capturing_or_diverging_renaming_is_refused() {
    // Capture: the child's parameter `nullable` would be captured by the
    // parent's keyword `nullable`.
    let error = assert_code(
        with_child(
            &child(
                &[HEAP],
                "extern fn f(nullable: ptr<mut, u8>) -> unit contract inherit libc::free;\n",
            ),
            &[],
        ),
        "QI012",
    );
    assert!(error.contains("captured"), "{error}");
    // Divergence under the v1 reading: a parent parameter *named* `nullable`
    // is a parameter word the renaming replaces, while v1 reads the second
    // argument of `resource_owned` as a keyword. Renamed onto a child parameter
    // named `nonnull`, the text loads with the opposite nullability.
    let parent = "module contract;\n\
        extern fn odd(nullable: ptr<mut, u8>, x: ptr<mut, u8>) -> unit contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_borrowed(nullable);\n\
            ensures normal resource_owned(x, nullable);\n\
            ensures normal resource_return_none();\n};\n";
    let error = assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/odd.qcore"],
                "extern fn f(nonnull: ptr<mut, u8>, y: ptr<mut, u8>) -> unit contract inherit libc::odd;\n",
            ),
            &[("libc/odd.qcore", parent)],
        ),
        "QI012",
    );
    assert!(error.contains("loads differently"), "{error}");
    // A parent that is not a resource-v1 declaration cannot be read by this
    // consumer at all.
    let observation = "module contract;\nextern fn obs(x: i32) -> i32 contract { requires x >= 0; ensures normal result == x; };\n";
    assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/obs.qcore"],
                "extern fn f(y: i32) -> i32 contract inherit libc::obs;\n",
            ),
            &[("libc/obs.qcore", observation)],
        ),
        "QI012",
    );
}

#[test]
fn qi013_entry_points_without_a_load_path_refuse_inclusion() {
    let text = read_crate_modules(FLB)["fluent_bit/wrappers.qv"].clone();
    let sources = BTreeMap::from([("wrappers.qcore".to_owned(), text)]);
    assert_code(load_resource_contract_sources(&sources), "QI013");
    assert_code(variadic_data_tails(&sources), "QI013");
    assert_code(literal_argument_premises(&sources), "QI013");
    // An inherit tail alone, without any directive, is refused the same way.
    let inherit_only = BTreeMap::from([(
        "own.qcore".to_owned(),
        "module contract;\nextern fn f(p: ptr<mut, u8>) -> unit contract inherit g;\n".to_owned(),
    )]);
    assert_code(load_resource_contract_sources(&inherit_only), "QI013");
}

#[test]
fn qi014_invalid_load_paths_are_refused() {
    let refuse = |edit: &dyn Fn(&mut Vec<PublishedContractCrate>)| {
        let mut crates = fixture_crates();
        edit(&mut crates);
        ContractLoadPath::new(crates)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    // Duplicate crate.
    assert_code(
        refuse(&|c| {
            let copy = c[0].clone();
            c.push(copy);
        }),
        "QI014",
    );
    // A published module the crate does not own.
    assert_code(
        refuse(&|c| {
            c[0].published.insert("libc/absent.qcore".into());
        }),
        "QI014",
    );
    // A dependency absent from the load path, and a self-dependency.
    assert_code(
        refuse(&|c| {
            c[3].dependencies.insert("quirin-provider-mpack".into());
        }),
        "QI014",
    );
    assert_code(
        refuse(&|c| {
            c[0].dependencies.insert(LIBC.into());
        }),
        "QI014",
    );
    // A dependency cycle.
    let error = assert_code(
        refuse(&|c| {
            c[0].dependencies.insert(APP.into());
        }),
        "QI014",
    );
    assert!(error.contains("cycle"), "{error}");
    // A malformed module path or version.
    assert_code(
        refuse(&|c| {
            c[0].modules.insert("../escape.qcore".into(), HEADER.into());
        }),
        "QI014",
    );
    assert_code(
        refuse(&|c| {
            c[0].version = String::new();
        }),
        "QI014",
    );
}

#[test]
fn qi015_an_uninheritable_parent_is_refused() {
    let parents = "module contract;\n\
        unsafe extern fn raw(p: ptr<mut, u8>) -> unit;\n\
        extern fn effected(p: ptr<mut, u8>) -> unit effects { io } contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_released(p, nullable);\n\
            ensures normal resource_return_none();\n};\n";
    for parent in ["raw", "effected"] {
        assert_code(
            with_child(
                &child(
                    &["quirin-provider-libc:libc/parents.qcore"],
                    &format!(
                        "extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::{parent};\n"
                    ),
                ),
                &[("libc/parents.qcore", parents)],
            ),
            "QI015",
        );
    }
    // An included module that is not a contract module.
    assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/lib.qcore"],
                "extern fn f(p: ptr<mut, u8>) -> unit contract inherit libc::g;\n",
            ),
            &[(
                "libc/lib.qcore",
                "module library;\nfn g() -> unit { return; }\n",
            )],
        ),
        "QI015",
    );
}

#[test]
fn qi017_crate_names_and_namespaces_are_checked_when_the_load_path_is_built() {
    let refuse = |edit: &dyn Fn(&mut Vec<PublishedContractCrate>)| {
        let mut crates = fixture_crates();
        edit(&mut crates);
        ContractLoadPath::new(crates)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    // A crate with neither admitted prefix. (Before card
    // CONTRACT-INHERIT-QCORE-PROVIDER-NAMING this control used
    // `qcore-provider-chunkio`, which the second prefix now admits.)
    assert_code(
        refuse(&|c| {
            c[3].name = "other-provider-chunkio".into();
            c[3].namespace = "chunkio".into();
        }),
        "QI017",
    );
    // The second prefix is admitted, and its namespace must still be derived.
    let mut crates = fixture_crates();
    crates[3].name = "qcore-provider-chunkio".into();
    crates[3].namespace = "chunkio".into();
    ContractLoadPath::new(crates).expect("a qcore-provider-* crate derives its namespace");
    assert_code(
        refuse(&|c| {
            c[3].name = "qcore-provider-chunkio".into();
            c[3].namespace = "qcore_chunkio".into();
        }),
        "QI017",
    );
    // One remainder under both prefixes: one namespace, two crates.
    let error = assert_code(
        refuse(&|c| {
            let mut twin = c[0].clone();
            twin.name = "qcore-provider-libc".into();
            c.push(twin);
        }),
        "QI017",
    );
    assert!(
        error.contains("namespace `libc` is also the namespace of crate"),
        "{error}"
    );
    // A recorded namespace that is not the derived one.
    assert_code(refuse(&|c| c[0].namespace = "c".into()), "QI017");
    // Two crates that derive the same namespace.
    let error = assert_code(
        refuse(&|c| {
            let mut twin = c[2].clone();
            twin.name = "quirin-provider-fluent_bit".into();
            c.push(twin);
        }),
        "QI017",
    );
    assert!(error.contains("fluent_bit"), "{error}");
}

#[test]
fn qi018_an_unqualified_parent_found_only_in_an_included_module_is_refused() {
    let error = assert_code(
        with_child(
            &child(&[STRING], &format!("{COPY} contract inherit memcpy;\n")),
            &[],
        ),
        "QI018",
    );
    assert!(error.contains("contract inherit libc::memcpy"), "{error}");
}

#[test]
fn qi019_a_namespace_that_names_no_directly_included_crate_is_refused() {
    // Unknown namespace.
    assert_code(
        with_child(
            &child(
                &[STRING],
                &format!("{COPY} contract inherit posix::memcpy;\n"),
            ),
            &[],
        ),
        "QI019",
    );
    // A namespace on the load path whose crate this module does not include.
    assert_code(
        with_child(
            &child(&[HEAP], &format!("{COPY} contract inherit cfl::memcpy;\n")),
            &[],
        ),
        "QI019",
    );
    // Includes are not re-exported: app includes fluent-bit's wrappers, which
    // include libc, but `libc::` is not in app's scope.
    let mut crates = fixture_crates();
    crates[3].modules.insert(
        "app/reexport.qcore".into(),
        child(
            &["quirin-provider-fluent-bit:fluent_bit/wrappers.qv"],
            &format!("{COPY} contract inherit libc::memcpy;\n"),
        ),
    );
    assert_code(
        load(
            &ContractLoadPath::new(crates).unwrap(),
            &[(APP, "app/reexport.qcore")],
        ),
        "QI019",
    );
}

#[test]
fn qi020_a_child_named_like_its_qualified_parent_is_refused() {
    assert_code(
        with_child(
            &child(
                &[STRING],
                "extern fn memcpy(a: ptr<mut, u8>, b: ptr<const, u8>, n: usize) -> ptr<mut, u8> contract inherit libc::memcpy;\n",
            ),
            &[],
        ),
        "QI020",
    );
}

#[test]
fn qi021_permuted_parameter_names_are_refused() {
    let search_parent = "module contract;\n\
        extern fn strstr(haystack: ptr<const, u8>, needle: ptr<const, u8>) -> ptr<mut, u8> contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_borrowed(haystack);\n\
            ensures normal resource_borrowed(needle);\n\
            ensures normal resource_return_interior(haystack, nullable);\n};\n\
        extern fn strndup(s: ptr<const, u8>, n: usize) -> ptr<mut, u8> contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_borrowed(s);\n\
            ensures normal resource_borrowed(n);\n\
            ensures normal resource_return_owned(nullable);\n};\n";
    let search_mod = "quirin-provider-libc:libc/search.qv";

    // Swapped same-typed parameters on a 2-parameter parent (`strstr(haystack, needle)`).
    let error = assert_code(
        with_child(
            &child(
                &[search_mod],
                "extern fn app_search(needle: ptr<const, u8>, haystack: ptr<const, u8>) -> ptr<mut, u8> contract inherit libc::strstr;\n",
            ),
            &[("libc/search.qv", search_parent)],
        ),
        "QI021",
    );
    assert!(error.contains("needle"), "{error}");

    // Partial move: only one child parameter reuses a parent parameter's name at another index.
    let error = assert_code(
        with_child(
            &child(
                &[search_mod],
                "extern fn app_search_partial(needle: ptr<const, u8>, fresh: ptr<const, u8>) -> ptr<mut, u8> contract inherit libc::strstr;\n",
            ),
            &[("libc/search.qv", search_parent)],
        ),
        "QI021",
    );
    assert!(error.contains("needle"), "{error}");

    // Cyclic 3-parameter permutation of same-typed parameters.
    let tri_parent = "module contract;\n\
        extern fn tri(a: ptr<const, u8>, b: ptr<const, u8>, c: ptr<const, u8>) -> ptr<mut, u8> contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_borrowed(a);\n\
            ensures normal resource_borrowed(b);\n\
            ensures normal resource_borrowed(c);\n\
            ensures normal resource_return_interior(a, nullable);\n};\n";
    let error = assert_code(
        with_child(
            &child(
                &["quirin-provider-libc:libc/tri.qv"],
                "extern fn app_tri(b: ptr<const, u8>, c: ptr<const, u8>, a: ptr<const, u8>) -> ptr<mut, u8> contract inherit libc::tri;\n",
            ),
            &[("libc/tri.qv", tri_parent)],
        ),
        "QI021",
    );
    assert!(error.contains("`b`"), "{error}");

    // Fresh renamed parameters (`s` -> `str`, `n` -> `len`) remain admitted.
    let loaded = with_child(
        &child(
            &[search_mod],
            "extern fn app_strndup(str: ptr<const, u8>, len: usize) -> ptr<mut, u8> contract inherit libc::strndup;\n",
        ),
        &[("libc/search.qv", search_parent)],
    )
    .expect("fresh renamed parameter names must remain admitted");
    let app_strndup = loaded.contract("app_strndup").expect("app_strndup loaded");
    assert_eq!(
        app_strndup.result,
        qcore_schemas::contract::ResourceReturnMode::Owned { nullable: true }
    );

    // Same parameter names at the same positions remain admitted.
    let loaded = with_child(
        &child(
            &[search_mod],
            "extern fn app_strstr(haystack: ptr<const, u8>, needle: ptr<const, u8>) -> ptr<mut, u8> contract inherit libc::strstr;\n",
        ),
        &[("libc/search.qv", search_parent)],
    )
    .expect("same parameter names at the same positions must remain admitted");
    let app_strstr = loaded.contract("app_strstr").expect("app_strstr loaded");
    assert_eq!(
        app_strstr.result,
        qcore_schemas::contract::ResourceReturnMode::Derived {
            parameter: 0,
            extent: qcore_schemas::contract::DerivedExtent::Interior,
            nullable: true,
            const_dropped: true,
        }
    );
}

#[test]
fn qi021_all_existing_inheriting_declarations_on_real_load_path_elaborate_cleanly() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let manifest = qcore_contract::load_path_manifest::load_contract_load_path_manifest(
        &repo.join("providers/contract-load-path.json"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut inherited_count = 0usize;
    for krate in manifest.load_path.crates() {
        for module in krate.modules.keys() {
            let elaborated = qcore_contract::contract_inclusion::elaborate_contract_module(
                &manifest.load_path,
                &krate.name,
                module,
            )
            .unwrap_or_else(|e| panic!("{}:{module}: {e}", krate.name));
            if let Some(evidence) = elaborated.evidence {
                inherited_count += evidence.inherited.len();
            }
        }
    }
    assert!(
        inherited_count >= 11,
        "expected existing inheriting declarations on the load path, found {inherited_count}"
    );
}

#[test]
fn a_refused_module_leaves_no_partial_environment() {
    // One good and one refused selection: nothing is returned.
    let mut crates = fixture_crates();
    crates[2].modules.insert(
        "fluent_bit/bad.qcore".into(),
        child(
            &[STRING],
            &format!("{COPY} contract inherit libc::memmove;\n"),
        ),
    );
    let result = load(
        &ContractLoadPath::new(crates).unwrap(),
        &[
            (FLB, "fluent_bit/wrappers.qv"),
            (FLB, "fluent_bit/bad.qcore"),
        ],
    );
    assert_code(result, "QI008");
}

// ---------------------------------------------------------------------------
// Card R130-INSTANCE-TRAIT: custody traits (contract specification §C04.23)
// ---------------------------------------------------------------------------

const TRAITLIB: &str = "quirin-provider-traitlib";
const TRAITAPP: &str = "quirin-provider-traitapp";

/// The trait of the shipped `fluent_bit/instance_registry.qv`, verbatim in
/// shape: four sealed defaults and three marked `quant #overwritable;`.
const REGISTRY_TRAIT: &str = "trait InstanceRegistry: resource_registration {
    owner: formal = config;
    owner_slot: field = config;
    retained: formal = data;
    retained_slot: field = data;
    [[ quant #overwritable ]]
    list: field = inputs;
    [[ quant #overwritable ]]
    owner_keeper: field = none;
    [[ quant #overwritable ]]
    teardown: function = flb_input_exit_all;
};
";

fn output_new(clauses: &str) -> String {
    format!(
        "extern fn out_new(config: ptr<mut, u8>, name: ptr<const, u8>, data: ptr<mut, u8>, \
         public_only: i32) -> ptr<mut, u8>\ncontract {{\n    requires resource_contract_v1;\n\
         {clauses}    ensures normal resource_borrowed(name);\n    \
         ensures normal resource_borrowed(public_only);\n}};\n"
    )
}

fn filter_new(clauses: &str) -> String {
    format!(
        "extern fn fil_new(config: ptr<mut, u8>, name: ptr<const, u8>, data: ptr<mut, u8>) \
         -> ptr<mut, u8>\ncontract {{\n    requires resource_contract_v1;\n{clauses}    \
         ensures normal resource_borrowed(name);\n}};\n"
    )
}

/// The shipped module's shape: one trait, two impls overriding what differs,
/// two bound declarations.
fn registry_module() -> String {
    format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for out_new {{\n    \
         list = outputs;\n    owner_keeper = processor;\n    teardown = out_exit;\n}};\n\
         impl InstanceRegistry for fil_new {{\n    list = filters;\n    teardown = fil_exit;\n}};\n{}{}",
        output_new("    quant #via InstanceRegistry;\n"),
        filter_new("    quant #via InstanceRegistry;\n"),
    )
}

/// A load path with `traitlib` (a published trait-only module with one
/// remote impl) and `traitapp` (depending on it) owning `modules`.
fn trait_load_path(app_modules: &[(&str, String)]) -> ContractLoadPath {
    let traitlib = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for remote_new {{\n    \
         list = remotes;\n    teardown = remote_exit;\n}};\n"
    );
    ContractLoadPath::new(vec![
        krate(
            TRAITLIB,
            &[],
            BTreeMap::from([("traitlib/registry.qv".to_owned(), traitlib)]),
            &["traitlib/registry.qv"],
        ),
        krate(
            TRAITAPP,
            &[TRAITLIB],
            app_modules
                .iter()
                .map(|(module, text)| ((*module).to_owned(), text.clone()))
                .collect(),
            &[],
        ),
    ])
    .unwrap()
}

fn load_trait_module(text: String) -> Result<ResourceContracts, String> {
    load(
        &trait_load_path(&[("traitapp/module.qv", text)]),
        &[(TRAITAPP, "traitapp/module.qv")],
    )
}

#[test]
fn a_bound_declaration_elaborates_into_its_registration_and_plain_clauses() {
    use qcore_schemas::contract::{DerivedExtent, ResourceParameterMode, ResourceReturnMode};
    use qcore_schemas::retained_by::{RegisteredSlot, Retention, RetentionHolder};
    let contracts = load_trait_module(registry_module()).unwrap();
    check_source_assumptions(&contracts).unwrap();
    // Withheld from the function map, like every retaining declaration.
    assert!(!contracts.functions().contains_key("out_new"));
    let output = contracts.retaining_contract("out_new").unwrap();
    assert_eq!(
        output.contract.parameters,
        vec![ResourceParameterMode::Borrowed; 4]
    );
    assert_eq!(
        output.contract.result,
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Interior,
            nullable: true,
            const_dropped: false,
        }
    );
    // `data` is retained by the owner; the owner by nothing.
    assert_eq!(
        output.retentions,
        vec![Retention {
            retained: 2,
            holder: RetentionHolder::Parameter { index: 0 },
            guard: None,
            descriptor: false,
        }]
    );
    let registration = output.registration.as_ref().unwrap();
    assert_eq!(
        (
            registration.trait_name.as_str(),
            registration.owner,
            registration.list.as_str(),
            registration.teardown.as_str()
        ),
        ("InstanceRegistry", 0, "outputs", "out_exit")
    );
    // The marked override `owner_keeper = processor` adds the processor slot.
    assert_eq!(
        registration.slots,
        vec![
            RegisteredSlot {
                parameter: 0,
                field: "config".into()
            },
            RegisteredSlot {
                parameter: 0,
                field: "processor".into()
            },
            RegisteredSlot {
                parameter: 2,
                field: "data".into()
            },
        ]
    );
    // The provenance names what the impl supplied; every other item is the
    // trait's default.
    let evidence = &contracts.inclusion_evidence()[&format!("{TRAITAPP}:traitapp/module.qv")];
    let binding = &evidence.trait_bindings["out_new"];
    assert_eq!(binding.supplied, vec!["list", "owner_keeper", "teardown"]);
    assert_eq!(binding.items["owner_slot"], "config");
    assert_eq!(
        binding.impl_module,
        format!("{TRAITAPP}:traitapp/module.qv")
    );
    // The elaborated text is the hand-written equivalent.
    let text = &contracts.source_assumptions()[&format!("{TRAITAPP}:traitapp/module.qv")];
    assert!(text.contains("ensures normal resource_retained_by(data, config);"));
    assert!(text.contains(
        "ensures normal resource_registered(InstanceRegistry, config, outputs, out_exit);"
    ));
    assert!(!text.contains("quant #via") && !text.contains("trait ") && !text.contains("impl "));
}

#[test]
fn a_marked_default_applies_when_the_impl_does_not_override_it() {
    let contracts = load_trait_module(registry_module()).unwrap();
    let filter = contracts.retaining_contract("fil_new").unwrap();
    let registration = filter.registration.as_ref().unwrap();
    // `owner_keeper` keeps its default `none`: no processor slot.
    assert_eq!(registration.slots.len(), 2);
    assert!(
        registration
            .slots
            .iter()
            .all(|slot| slot.field != "processor")
    );
    assert_eq!(registration.list, "filters");
    let evidence = &contracts.inclusion_evidence()[&format!("{TRAITAPP}:traitapp/module.qv")];
    assert_eq!(
        evidence.trait_bindings["fil_new"].supplied,
        vec!["list", "teardown"]
    );
    assert_eq!(
        evidence.trait_bindings["fil_new"].items["owner_keeper"],
        "none"
    );
}

#[test]
fn an_override_of_a_marked_item_is_admitted() {
    // The marked `list` overridden alone; every other item from its default.
    let module = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ list = filters; }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    let contracts = load_trait_module(module).unwrap();
    let registration = contracts
        .retaining_contract("fil_new")
        .unwrap()
        .registration
        .clone()
        .unwrap();
    assert_eq!(
        (registration.list.as_str(), registration.teardown.as_str()),
        ("filters", "flb_input_exit_all")
    );
}

#[test]
fn an_override_of_a_sealed_item_refuses_the_load() {
    let module = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ retained_slot = payload; }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    let error = assert_code(load_trait_module(module), "QT008");
    assert!(error.contains("retained_slot") && error.contains("quant #overwritable"));
}

#[test]
fn a_missing_required_item_invalidates_the_contract() {
    // `teardown` declared with no default: every impl must supply it.
    let module = format!(
        "module contract;\n{}\nimpl InstanceRegistry for fil_new {{ list = filters; }};\n{}",
        REGISTRY_TRAIT
            .replace(
                "teardown: function = flb_input_exit_all;",
                "teardown: function;"
            )
            .replace("[[ quant #overwritable ]]\n    teardown", "teardown"),
        filter_new("    quant #via InstanceRegistry;\n")
    );
    let error = assert_code(load_trait_module(module.clone()), "QT009");
    assert!(
        error.contains("InstanceRegistry")
            && error.contains("teardown")
            && error.contains("fil_new"),
        "{error}"
    );
    // Supplying the required item is not an override: no attribute needed.
    let supplied = module.replace(
        "{ list = filters; }",
        "{ list = filters; teardown = fil_exit; }",
    );
    load_trait_module(supplied).unwrap();
}

#[test]
fn an_unknown_item_a_repeated_item_and_a_wrong_kind_refuse_the_load() {
    let with_impl = |items: &str| {
        format!(
            "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ {items} }};\n{}",
            filter_new("    quant #via InstanceRegistry;\n")
        )
    };
    assert_code(load_trait_module(with_impl("lists = filters;")), "QT006");
    assert_code(
        load_trait_module(with_impl("list = filters; list = more;")),
        "QT006",
    );
    // A formal of the wrong function, and `none` where the item admits none.
    let module = with_impl("list = none;");
    assert_code(load_trait_module(module), "QT007");
    let wrong_formal = format!(
        "module contract;\n{}\nimpl InstanceRegistry for fil_new {{ }};\n{}",
        REGISTRY_TRAIT.replace("owner: formal = config;", "owner: formal = cfg;"),
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(wrong_formal), "QT007");
    // The trait itself: an item of another kind, an unknown item, a marked
    // item with no default, an unknown capability, a missing item.
    for broken in [
        REGISTRY_TRAIT.replace("list: field", "list: formal"),
        REGISTRY_TRAIT.replace(
            "owner_slot: field = config;",
            "owner_slot: field = config;\n    extra: field = x;",
        ),
        REGISTRY_TRAIT.replace("list: field = inputs;", "list: field;"),
        REGISTRY_TRAIT.replace("resource_registration", "resource_allocation"),
        REGISTRY_TRAIT.replace("    owner_slot: field = config;\n", ""),
    ] {
        let module = format!(
            "module contract;\n{broken}\nimpl InstanceRegistry for fil_new {{ }};\n{}",
            filter_new("    quant #via InstanceRegistry;\n")
        );
        assert_code(load_trait_module(module), "QT002");
    }
}

#[test]
fn obligations_hold_for_overrides_too() {
    // A kept parameter without its slot violates the capability's law.
    let module = format!(
        "module contract;\n{}\nimpl InstanceRegistry for fil_new {{ retained_slot = none; }};\n{}",
        REGISTRY_TRAIT.replace(
            "    retained_slot: field = data;\n",
            "    [[ quant #overwritable ]]\n    retained_slot: field = data;\n"
        ),
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(module), "QT010");
}

#[test]
fn bindings_resolve_to_exactly_one_visible_impl_and_only_by_opt_in() {
    // No impl visible.
    let missing = format!(
        "module contract;\n{REGISTRY_TRAIT}\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(missing), "QT004");
    // An impl without the declaration's opt-in: refused, never applied.
    let orphan = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ }};\n{}",
        filter_new("    ensures normal resource_borrowed(config);\n    ensures normal resource_borrowed(data);\n    ensures normal resource_return_none();\n")
            .replace("-> ptr<mut, u8>", "-> unit")
    );
    assert_code(load_trait_module(orphan), "QT011");
    // An unknown trait, and a `#via` stated twice.
    let unknown = format!(
        "module contract;\n{}",
        filter_new("    quant #via NoSuchTrait;\n")
    );
    assert_code(load_trait_module(unknown), "QT003");
    let twice = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(twice), "QT001");
}

#[test]
fn a_trait_and_an_impl_of_an_included_module_resolve_and_ambiguity_refuses() {
    let include = "#include \"quirin-provider-traitlib:traitlib/registry.qv\";\n";
    let remote = "extern fn remote_new(config: ptr<mut, u8>, data: ptr<mut, u8>) -> ptr<mut, u8>\n\
         contract {\n    requires resource_contract_v1;\n    quant #via traitlib::InstanceRegistry;\n};\n";
    let module = format!("module contract;\n{include}{remote}");
    let contracts = load_trait_module(module).unwrap();
    check_source_assumptions(&contracts).unwrap();
    let registration = contracts
        .retaining_contract("remote_new")
        .unwrap()
        .registration
        .clone()
        .unwrap();
    assert_eq!(registration.list, "remotes");
    let evidence = &contracts.inclusion_evidence()[&format!("{TRAITAPP}:traitapp/module.qv")];
    assert_eq!(
        evidence.trait_bindings["remote_new"].impl_module,
        format!("{TRAITLIB}:traitlib/registry.qv")
    );
    // A second impl in the declaring module makes two visible: ambiguous.
    let two = format!(
        "module contract;\n{include}impl traitlib::InstanceRegistry for remote_new {{ list = other; teardown = x; }};\n{remote}"
    );
    assert_code(load_trait_module(two), "QT005");
}

#[test]
fn trait_forms_need_a_load_path_and_hand_written_registrations_refuse_on_it() {
    // An entry point without a load path refuses the forms by name.
    let error = load_resource_contract_sources(&BTreeMap::from([(
        "registry.qcore".to_owned(),
        registry_module(),
    )]))
    .expect_err("trait forms need a load path");
    assert!(error.contains("QI013"), "{error}");
    // The elaborated clauses written by hand on the published route.
    let hand = format!(
        "module contract;\n{}",
        filter_new(
            "    ensures normal resource_borrowed(config);\n    ensures normal resource_borrowed(data);\n    \
             ensures normal resource_retained_by(data, config);\n    \
             ensures normal resource_return_interior(config, nullable);\n    \
             ensures normal resource_registered(InstanceRegistry, config, filters, fil_exit);\n    \
             ensures normal resource_registered_slot(data, data);\n"
        )
    );
    assert_code(load_trait_module(hand), "QT012");
}

#[test]
fn malformed_registration_clauses_refuse() {
    let base = "    ensures normal resource_borrowed(config);\n    ensures normal resource_borrowed(data);\n";
    for clauses in [
        // A kept slot without the owner's retention.
        format!(
            "{base}    ensures normal resource_return_interior(config, nullable);\n    ensures normal resource_registered(T, config, filters, fil_exit);\n    ensures normal resource_registered_slot(data, data);\n"
        ),
        // A result that is not the owner's interior.
        format!(
            "{base}    ensures normal resource_retained_by(data, config);\n    ensures normal resource_return_interior(data, nullable);\n    ensures normal resource_registered(T, config, filters, fil_exit);\n    ensures normal resource_registered_slot(data, data);\n"
        ),
        // A retention by the owner no slot names.
        format!(
            "{base}    ensures normal resource_retained_by(data, config);\n    ensures normal resource_return_interior(config, nullable);\n    ensures normal resource_registered(T, config, filters, fil_exit);\n"
        ),
        // A slot without a registration.
        format!(
            "{base}    ensures normal resource_return_none();\n    ensures normal resource_registered_slot(config, config);\n"
        ),
    ] {
        let module = format!("module contract;\n{}", filter_new(&clauses));
        let result = load_resource_contract_sources(&BTreeMap::from([(
            "registration.qcore".to_owned(),
            module,
        )]));
        assert!(result.is_err(), "{clauses}");
    }
}

#[test]
fn a_sealed_override_of_a_marked_item_is_admitted_and_sealing_nothing_refuses() {
    // `#sealed` after `#overwritable` opened `list`: admitted, recorded.
    let sealed = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ [[ quant #sealed ]] list = filters; }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    let contracts = load_trait_module(sealed).unwrap();
    assert_eq!(
        contracts
            .retaining_contract("fil_new")
            .unwrap()
            .registration
            .as_ref()
            .unwrap()
            .list,
        "filters"
    );
    // `#sealed` on a trait item: nothing is open before the trait.
    let on_trait = format!(
        "module contract;\n{}\nimpl InstanceRegistry for fil_new {{ }};\n{}",
        REGISTRY_TRAIT.replace(
            "    owner: formal",
            "    [[ quant #sealed ]]\n    owner: formal"
        ),
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(on_trait), "QT014");
    // `#sealed` on an override of an unmarked item is an override of a
    // sealed default first.
    let unmarked = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for fil_new {{ [[ quant #sealed ]] owner_slot = cfg; }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(unmarked), "QT008");
}

#[test]
fn injected_clauses_load_as_declared_and_notes_are_inert() {
    // The trait's note and the impl's clause; `name` is borrowed only by the
    // injection.
    let module = format!(
        "module contract;\n{}\nimpl InstanceRegistry for fil_new {{\n    list = filters;\n    \
         quant #note \"filter instances\";\n    quant #inject ensures normal resource_borrowed(name);\n}};\n{}",
        REGISTRY_TRAIT.replace(
            "    teardown: function = flb_input_exit_all;\n",
            "    teardown: function = flb_input_exit_all;\n    quant #note \"plugin instances\";\n"
        ),
        filter_new("    quant #via InstanceRegistry;\n")
            .replace("    ensures normal resource_borrowed(name);\n", "")
    );
    let contracts = load_trait_module(module.clone()).unwrap();
    check_source_assumptions(&contracts).unwrap();
    let key = format!("{TRAITAPP}:traitapp/module.qv");
    let binding = &contracts.inclusion_evidence()[&key].trait_bindings["fil_new"];
    assert_eq!(binding.notes, vec!["plugin instances", "filter instances"]);
    assert_eq!(
        binding.injected,
        vec!["ensures normal resource_borrowed(name)"]
    );
    let text = &contracts.source_assumptions()[&key];
    assert!(text.contains("ensures normal resource_borrowed(name);"));
    assert!(!text.contains("plugin instances") && !text.contains("filter instances"));
    // A note changes nothing the consumer reads.
    let without_notes = module
        .replace("    quant #note \"plugin instances\";\n", "")
        .replace("    quant #note \"filter instances\";\n", "");
    let plain = load_trait_module(without_notes).unwrap();
    assert_eq!(plain.retaining(), contracts.retaining());
    // An injected clause is checked like a declared one: a second mode for
    // `name` refuses, and a registration clause is never injected.
    let duplicate = module.replace(
        "    quant #via InstanceRegistry;\n",
        "    quant #via InstanceRegistry;\n    ensures normal resource_borrowed(name);\n",
    );
    assert!(load_trait_module(duplicate).is_err());
    let registration = module.replace(
        "resource_borrowed(name);\n}",
        "resource_borrowed(name);\n    quant #inject ensures normal resource_registered_slot(data, payload);\n}",
    );
    assert_code(load_trait_module(registration), "QT016");
}

#[test]
fn a_built_in_type_target_is_read_and_refused() {
    let module = format!(
        "module contract;\n{REGISTRY_TRAIT}\nimpl InstanceRegistry for type ptr<mut, u8> {{ }};\n\
         impl InstanceRegistry for fil_new {{ }};\n{}",
        filter_new("    quant #via InstanceRegistry;\n")
    );
    assert_code(load_trait_module(module), "QT013");
}

// ---------------------------------------------------------------------------
// Card R131-CONST-REFINES-MUT: built-in type targets and the closed
// refinement prelude (contract specification C04.23.6, gateway rule 113)
// ---------------------------------------------------------------------------

const LOCKED: &str = "extern fn locked(ch: ptr<mut, u8>) -> i32\ncontract {\n    requires \
                      resource_contract_v1;\n    ensures normal resource_borrowed(ch);\n    \
                      ensures normal resource_return_none();\n};\n";

fn elaborate_app(text: &str) -> Result<String, String> {
    qcore_contract::contract_inclusion::elaborate_contract_module(
        &trait_load_path(&[("traitapp/module.qv", text.to_owned())]),
        TRAITAPP,
        "traitapp/module.qv",
    )
    .map(|elaborated| elaborated.text)
    .map_err(|error| error.to_string())
}

#[test]
fn module_use_enables_the_relation_in_every_declaration() {
    let second = LOCKED.replace("locked", "locked_too");
    let module = format!("module contract;\nquant #use RefinesView;\n{LOCKED}{second}");
    let text = elaborate_app(&module).unwrap();
    assert_eq!(text.matches("quant #via RefinesView;").count(), 2, "{text}");
    assert!(!text.contains("#use"));
    // The elaborated module loads, and the enabling adds no custody.
    let enabled = load_trait_module(module).unwrap();
    let plain = load_resource_contract_sources(&BTreeMap::from([(
        "traitapp/module.qv".to_owned(),
        format!("module contract;\n{LOCKED}{second}"),
    )]))
    .unwrap();
    assert_eq!(enabled.functions(), plain.functions());
    // A per-declaration `#via` beside the module's `#use` enables once
    // (enabling is monotone and idempotent).
    let both = format!(
        "module contract;\nquant #use RefinesView;\n{}",
        LOCKED.replace("contract {\n", "contract {\n    quant #via RefinesView;\n")
    );
    let text = elaborate_app(&both).unwrap();
    assert_eq!(text.matches("quant #via RefinesView;").count(), 1, "{text}");
}

#[test]
fn a_declaration_via_needs_no_load_path() {
    // The per-declaration enabling is a plain contract clause.
    let module = format!(
        "module contract;\n{}",
        LOCKED.replace("contract {\n", "contract {\n    quant #via RefinesView;\n")
    );
    assert!(!qcore_contract::contract_inclusion::uses_contract_inclusion(&module));
    load_resource_contract_sources(&BTreeMap::from([("traitapp/module.qv".to_owned(), module)]))
        .unwrap();
}

#[test]
fn malformed_enabling_is_refused() {
    // An unknown relation trait.
    let unknown = format!("module contract;\nquant #use RefinesNothing;\n{LOCKED}");
    assert!(elaborate_app(&unknown).unwrap_err().contains("QT003"));
    // Stated twice.
    let twice =
        format!("module contract;\nquant #use RefinesView;\nquant #use RefinesView;\n{LOCKED}");
    assert!(elaborate_app(&twice).unwrap_err().contains("QT001"));
    // Inside a declaration.
    let inside = format!(
        "module contract;\n{}",
        LOCKED.replace("contract {\n", "contract {\n    quant #use RefinesView;\n")
    );
    assert!(elaborate_app(&inside).unwrap_err().contains("QT001"));
}

#[test]
fn relation_traits_and_type_impls_stay_in_the_prelude() {
    // A type impl outside the prelude refuses, even for the prelude trait.
    let type_impl =
        format!("module contract;\nimpl RefinesView for type ptr<mut, u8> {{ }};\n{LOCKED}");
    assert!(elaborate_app(&type_impl).unwrap_err().contains("QT017"));
    let generic = format!(
        "module contract;\nimpl<'a, T, U> RefinesView<ptr<const, U>> for type borrow<'a, mut, \
         T> {{ quant #role parameter; quant #witness const_borrow_refines_mut_ptr; }};\n{LOCKED}"
    );
    assert!(elaborate_app(&generic).unwrap_err().contains("QT017"));
    // A function impl of the relation trait: its items are sealed.
    let function_impl = format!("module contract;\nimpl RefinesView for locked {{ }};\n{LOCKED}");
    assert!(elaborate_app(&function_impl).unwrap_err().contains("QT017"));
    // A module trait reusing the prelude's name or capability.
    let shadow = format!(
        "module contract;\ntrait RefinesView<V>: refinement {{ refines: relation; }};\n{LOCKED}"
    );
    assert!(elaborate_app(&shadow).unwrap_err().contains("QT002"));
}

mod prelude {
    use qcore_contract::contract_trait::TraitCode;
    use qcore_contract::view_refinement::{PRELUDE_SOURCE, Role, WITNESSES, check_prelude};

    fn code(source: &str) -> TraitCode {
        check_prelude(source).unwrap_err().0
    }

    #[test]
    fn an_impl_without_a_witness_is_refused() {
        let source =
            PRELUDE_SOURCE.replace("    quant #witness const_borrow_refines_mut_ptr;\n", "");
        assert_ne!(source, PRELUDE_SOURCE);
        assert_eq!(code(&source), TraitCode::Qt018);
        let unproved = PRELUDE_SOURCE.replace(
            "#witness const_borrow_refines_mut_ptr",
            "#witness some_other_theorem",
        );
        assert_eq!(code(&unproved), TraitCode::Qt018);
    }

    #[test]
    fn overwritable_on_a_relation_item_is_refused() {
        let source = PRELUDE_SOURCE.replace(
            "    refines: relation;",
            "    [[ quant #overwritable ]]\n    refines: relation;",
        );
        assert_ne!(source, PRELUDE_SOURCE);
        assert_eq!(code(&source), TraitCode::Qt017);
        // A relation item is never written by an impl either.
        let written = PRELUDE_SOURCE.replace(
            "    quant #role parameter;\n",
            "    quant #role parameter;\n    refines = yes;\n",
        );
        assert_eq!(code(&written), TraitCode::Qt017);
    }

    #[test]
    fn a_duplicate_impl_is_refused_and_two_derivations_are_admitted() {
        let start = PRELUDE_SOURCE.find("impl<").unwrap();
        let implementation = &PRELUDE_SOURCE[start..];
        // The same impl twice is a malformed prelude.
        let duplicate = format!("{PRELUDE_SOURCE}{implementation}");
        assert_eq!(code(&duplicate), TraitCode::Qt005);
        // A distinct, overlapping impl is a second derivation of the same
        // proposition: admitted, not ambiguous (C04.23.6 point 4).
        let concrete = implementation
            .replace("impl<'a, T, U>", "impl<'a, U>")
            .replace("borrow<'a, const, T>", "borrow<'a, const, Chunk>");
        let prelude = check_prelude(&format!("{PRELUDE_SOURCE}{concrete}")).unwrap();
        let derivations = prelude.derivations(
            "RefinesView",
            Role::Parameter,
            "borrow<'call,const,Chunk>",
            "ptr<mut,u8>",
        );
        assert_eq!(derivations.len(), 2);
    }

    #[test]
    fn a_reverse_impl_is_not_lawful_and_has_no_witness() {
        // The unsound reverse direction cannot enter: its theorem is the
        // refutation, so no witness names it.
        let reverse = PRELUDE_SOURCE
            .replace("RefinesView<ptr<mut, U>>", "RefinesView<ptr<const, U>>")
            .replace("borrow<'a, const, T>", "borrow<'a, mut, T>")
            .replace(
                "#witness const_borrow_refines_mut_ptr",
                "#witness mut_borrow_does_not_refine_const_ptr",
            );
        assert_eq!(code(&reverse), TraitCode::Qt018);
    }

    #[test]
    fn every_witness_is_a_theorem_of_the_lean_model() {
        let lean = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../proof/QCore/ViewRefinement.lean"),
        )
        .unwrap()
        .replace("\r\n", "\n");
        for witness in WITNESSES {
            assert!(
                lean.contains(&format!("\ntheorem {witness} ")),
                "{witness} is not a theorem of QCore.ViewRefinement"
            );
        }
    }
}
