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

//! Card FQ-83 (follow-up CONNECT-SDK-LOAD-PATH-DEPENDENCIES): the plugin
//! SDK's `quirin-plugin load-path` writes no `contract_dependencies`; the
//! core reader refuses (`QI014`) a user load path whose modules state one,
//! and `quirin-audit plugin views --write` writes it. The SDK's
//! `quirin-plugin check` and `load-path` name the modules that need the
//! second step (`quirin_provider_plugin::dependencies`). This harness links
//! both sides, so it cross-checks the SDK's lexical reading against the
//! core's clause reader and runs the two-step workflow end to end.

use std::fs;
use std::path::{Path, PathBuf};

use qcore_contract::contract_dependency::scan_module;
use qcore_contract::contract_inclusion::derive_contract_namespace;
use qcore_contract::load_path_manifest::load_contract_load_path_manifest;
use qcore_schemas::connect::DependencyForm;
use quirin_provider_plugin::dependencies::{
    dependency_modules, may_declare_contract_dependencies, reminder,
};
use quirin_provider_plugin::{load_path, user_crate::UserCrate};

fn providers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .unwrap()
}

/// Whether the core records a dependency for `text` in crate `name`: what
/// `load_path_manifest` compares the `contract_dependencies` entry with.
fn core_records(name: &str, text: &str) -> bool {
    let own = derive_contract_namespace(name);
    scan_module(text)
        .unwrap_or_else(|error| panic!("{name}: {error}"))
        .iter()
        .any(|(_, written)| {
            !(written.form == DependencyForm::Inherit
                && own.as_deref() == Some(written.target_namespace.as_str()))
        })
}

/// Every module of every shipped crate, and of every in-repository user crate
/// (read as the SDK reads it): a module the core records a dependency for is
/// one the SDK flags. The converse need not hold; the SDK's reading
/// over-approximates. (The user catalog itself is not loaded: it binds
/// checker packages this test does not build.)
#[test]
fn sdk_dependency_reminder_covers_the_core_scanner() {
    let manifest =
        load_contract_load_path_manifest(&providers().join("contract-load-path.json")).unwrap();
    let mut crates: Vec<(String, std::collections::BTreeMap<String, String>)> = Vec::new();
    for krate in manifest.load_path.crates() {
        // The same answer the load path itself recorded, crate by crate.
        let any = krate
            .modules
            .values()
            .any(|text| core_records(&krate.name, text));
        assert_eq!(
            any,
            manifest.contract_dependencies.contains_key(&krate.name),
            "{}",
            krate.name
        );
        crates.push((krate.name.clone(), krate.modules.clone()));
    }
    let catalog: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(providers().join("user-crates-load-path.json")).unwrap(),
    )
    .unwrap();
    let mut users = 0;
    for include in catalog["includes"].as_array().unwrap() {
        let directory = Path::new(include.as_str().unwrap()).parent().unwrap();
        let krate = UserCrate::read(&providers().join(directory)).unwrap();
        users += 1;
        crates.push((krate.name, krate.modules));
    }
    assert!(users > 0, "the user catalog names no crate");
    let (mut modules, mut recorded, mut flagged) = (0, 0, 0);
    for (name, texts) in &crates {
        let namespace = derive_contract_namespace(name).unwrap();
        for (module, text) in texts {
            modules += 1;
            let sdk = may_declare_contract_dependencies(text, &namespace);
            flagged += usize::from(sdk);
            if core_records(name, text) {
                recorded += 1;
                assert!(
                    sdk,
                    "{name}:{module}: the core records a contract dependency the SDK misses"
                );
            }
        }
    }
    eprintln!(
        "{} crates ({users} user), {modules} modules; core records {recorded}; SDK flags {flagged}",
        crates.len()
    );
    assert!(recorded > 0, "the corpus exercises no dependency");
}

/// The example crate's files, named rather than walked (rule 29); its
/// `quirin-plugin.json` is replaced below.
const EXAMPLE_FILES: &[(&str, &str)] = &[
    ("Cargo.toml.tmpl", "Cargo.toml"),
    ("contracts/acme/pool.qv", "contracts/acme/pool.qv"),
    ("src/lib.rs", "src/lib.rs"),
];

/// The SDK's example crate in a scratch tree, with `extra` appended to its
/// one module, and the user load path `quirin-plugin load-path` writes for
/// it (without the checker binding, whose package is not built here).
fn sdk_load_path(tag: &str, extra: &str) -> (PathBuf, UserCrate) {
    let root = std::env::temp_dir().join(format!("qcore-fq83-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let fixture = providers()
        .join("quirin-provider-plugin/tests/fixtures/example-user-crate/quirin-provider-acme");
    let dir = root.join("quirin-provider-acme");
    for (from, to) in EXAMPLE_FILES {
        let target = dir.join(to);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, fs::read(fixture.join(from)).unwrap()).unwrap();
    }
    fs::write(
        dir.join("quirin-plugin.json"),
        "{ \"schema_version\": 1 }\n",
    )
    .unwrap();
    let module = dir.join("contracts/acme/pool.qv");
    let mut text = fs::read_to_string(&module).unwrap();
    text.push_str(extra);
    fs::write(&module, text).unwrap();
    let krate = UserCrate::read(&dir).unwrap();
    let extends = providers().join("contract-load-path.json");
    let manifest = load_path::user_load_path(
        extends.to_str().unwrap(),
        &root,
        std::slice::from_ref(&krate),
    )
    .unwrap();
    let path = root.join("user-load-path.json");
    fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    (path, krate)
}

const LINKED: &str = "
extern fn acme_calloc(count: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    requires linkage_contract_v1;
    quant #link libc::calloc;
    ensures normal resource_borrowed(count);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};
";

/// The two-step workflow: the SDK's load path for a crate that links a
/// shipped declaration is refused (`QI014`) until `plugin views --write`
/// records the dependency, with the target's reviewed identity; the SDK
/// names the module that needs it.
#[test]
fn a_linking_user_crate_needs_views_write_and_the_sdk_says_so() {
    let (path, krate) = sdk_load_path("linked", LINKED);
    assert_eq!(dependency_modules(&krate), ["acme/pool.qv"]);
    let told = reminder(&krate, "USER.json").unwrap();
    assert!(
        told.contains("plugin views --load-path USER.json --write"),
        "{told}"
    );
    assert!(told.contains("QI014"), "{told}");

    let refused = load_contract_load_path_manifest(&path)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("QI014") && refused.contains("contract_dependencies"),
        "{refused}"
    );

    qcore_audit::plugin_cli::views(&path, true).unwrap();
    let loaded = load_contract_load_path_manifest(&path).unwrap();
    let recorded = &loaded.contract_dependencies["quirin-provider-acme"];
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].dependent, "acme_calloc");
    assert_eq!(recorded[0].target_crate, "quirin-provider-libc");
    assert_eq!(recorded[0].target_function, "calloc");
    assert!(
        recorded[0].sha256.is_some(),
        "a link records the reviewed digest"
    );
    assert!(recorded[0].since.is_some());

    // Regenerating with the SDK drops the entry again: the refusal returns.
    let (path, _) = sdk_load_path("linked", LINKED);
    let refused = load_contract_load_path_manifest(&path)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("QI014"), "{refused}");
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

/// Control: a crate whose modules state no dependency (an own-namespace
/// inherit included) loads straight from the SDK's load path, and the SDK
/// prints no reminder.
#[test]
fn a_crate_without_dependencies_loads_from_the_sdk_load_path_alone() {
    let (path, krate) = sdk_load_path(
        "plain",
        "\nextern fn acme_pool_take() -> ptr<mut, u8> contract inherit acme::acme_pool_get;\n",
    );
    assert!(dependency_modules(&krate).is_empty());
    assert!(reminder(&krate, "USER.json").is_none());
    let loaded = load_contract_load_path_manifest(&path).unwrap();
    assert!(
        !loaded
            .contract_dependencies
            .contains_key("quirin-provider-acme")
    );
    let _ = fs::remove_dir_all(path.parent().unwrap());
}
