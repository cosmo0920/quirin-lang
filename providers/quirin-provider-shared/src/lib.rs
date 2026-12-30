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

//! Shared support for the first-party executable providers, and the bundle of
//! shared Quirin contracts.
//!
//! `runtime` is the bounded protocol transport every provider binary runs; the
//! other Rust modules are the schemas-only capability evaluators a provider may
//! chain into its v2 proposal. Each provider's `main` names exactly the
//! evaluators it offers, so linking this library adds no capability to a
//! binary that does not call it.
//!
//! The crate owns the provider-owner-less policies under `contracts/`
//! (`language/`, `library/`) and re-exports the six per-library contract
//! crates, so a consumer can take the whole shared set from one crate through
//! [`CONTRACT_SETS`] and [`shared_contracts`]. Every contract crate is data only:
//! nothing here loads, selects or installs a module implicitly.

pub mod call_use_effect;
pub mod cleanup_replay_effect;
pub mod composition_effect;
pub mod counter_effect;
pub mod reactor_callbacks;
/// Compatibility path for existing first-party provider binaries.
pub use quirin_plugin_runtime as runtime;
pub mod source_effect;
pub mod teardown_effect;

pub use quirin_provider_cfl as cfl;
pub use quirin_provider_fluent_bit as fluent_bit;
pub use quirin_provider_fluent_otel_proto as fluent_otel_proto;
pub use quirin_provider_libc as libc;
pub use quirin_provider_mpack as mpack;
pub use quirin_provider_msgpack as msgpack;

/// The crate's contract-inheritance namespace (card CONTRACT-INHERIT-ADOPTION):
/// the package name without `quirin-provider-`, `-` read as `_`. A parent
/// this crate owns is written `shared::NAME`. Recorded here, checked
/// against the derivation rule by this crate's tests, and carried into
/// `providers/contract-load-path.json`, where the load path checks it again.
pub const NAMESPACE: &str = "shared";

/// The owned modules another contract module may `#include`, sorted: a
/// subset of [`CONTRACTS`]' logical paths. None yet; publishing a module is
/// a deliberate, reviewed act (card CONTRACT-INHERIT-ADOPTION).
pub const PUBLISHED: &[&str] = &[];

/// The contract modules this crate owns itself, as `(logical path, source
/// text)`, sorted by logical path relative to `contracts/`.
pub const CONTRACTS: &[(&str, &str)] = &[
    (
        "language/quantified_indices.qv",
        include_str!("../contracts/language/quantified_indices.qv"),
    ),
    (
        "language/value_identity_builtins.qv",
        include_str!("../contracts/language/value_identity_builtins.qv"),
    ),
    (
        "library/custody_evidence.qv",
        include_str!("../contracts/library/custody_evidence.qv"),
    ),
    (
        "library/descriptor_native_observation.qv",
        include_str!("../contracts/library/descriptor_native_observation.qv"),
    ),
    (
        "library/source_projection.qv",
        include_str!("../contracts/library/source_projection.qv"),
    ),
];

/// The complete shared contract set: this crate's own modules followed by the
/// six per-library crates' modules.
pub const CONTRACT_SETS: &[&[(&str, &str)]] = &[
    CONTRACTS,
    cfl::CONTRACTS,
    fluent_bit::CONTRACTS,
    fluent_otel_proto::CONTRACTS,
    libc::CONTRACTS,
    mpack::CONTRACTS,
    msgpack::CONTRACTS,
];

/// Every shared module as `(logical path, source text)`, in [`CONTRACT_SETS`]
/// order.
pub fn shared_contracts() -> impl Iterator<Item = (&'static str, &'static str)> {
    CONTRACT_SETS.iter().flat_map(|set| set.iter().copied())
}

/// The source text of one shared module, by logical path.
pub fn shared_contract(path: &str) -> Option<&'static str> {
    shared_contracts()
        .find(|(name, _)| *name == path)
        .map(|(_, text)| text)
}

pub use quirin_provider_plugin::semigroup::{
    AuditSemigroup, ProviderAuditResult, Verdict, compose_all, compose_or_unknown,
};

/// Construct a semigroup-composable audit result attributed to this provider.
#[must_use]
pub fn audit_result(
    verdict: quirin_provider_plugin::semigroup::Verdict,
) -> quirin_provider_plugin::semigroup::ProviderAuditResult {
    quirin_provider_plugin::semigroup::ProviderAuditResult::new(env!("CARGO_PKG_NAME"), verdict)
}

#[cfg(test)]
#[path = "../../../tests/support/tracked_files.rs"]
mod tracked_files;

#[cfg(test)]
mod tests {
    use super::*;

    /// Card CONTRACT-INHERIT-ADOPTION: the recorded namespace is the one the
    /// load path derives from the package name, and every published module
    /// is an owned one, listed once, in order.
    #[test]
    fn namespace_is_derived_and_published_modules_are_owned() {
        let derived = env!("CARGO_PKG_NAME")
            .strip_prefix("quirin-provider-")
            .expect("a contract crate is named quirin-provider-NAME")
            .replace('-', "_");
        assert_eq!(NAMESPACE, derived);
        assert!(PUBLISHED.windows(2).all(|pair| pair[0] < pair[1]));
        for module in PUBLISHED {
            assert!(CONTRACTS.iter().any(|(name, _)| name == module), "{module}");
        }
    }

    #[test]
    fn shared_providers_compose_audit_results_as_semigroup() {
        let composed = compose_all([
            libc::audit_result(Verdict::Safe),
            cfl::audit_result(Verdict::Safe),
            mpack::audit_result(Verdict::Pending),
            msgpack::audit_result(Verdict::Safe),
            fluent_bit::audit_result(Verdict::Unknown),
            fluent_otel_proto::audit_result(Verdict::Safe),
            audit_result(Verdict::Safe),
        ])
        .expect("non-empty provider set");
        assert_eq!(composed.verdict, Verdict::Unknown);
        assert_eq!(composed.providers.len(), 7);
        assert!(composed.providers.contains("quirin-provider-fluent-bit"));
        assert!(composed.providers.contains("quirin-provider-libc"));
        assert!(composed.providers.contains("quirin-provider-shared"));
    }
    use std::collections::BTreeSet;

    /// This crate's own index is exactly its `contracts/` tree, byte for byte.
    #[test]
    fn own_index_is_exactly_the_contract_tree() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
        let mut on_disk = Vec::new();
        // Card W45-TEST-HYGIENE: the tracked contract tree only; an
        // untracked or ignored file under `contracts/` is not a module.
        for path in super::tracked_files::tracked_files(&root) {
            assert!(!path.is_symlink(), "symbolic link: {}", path.display());
            let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
            on_disk.push((
                name.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
        on_disk.sort();
        let indexed: Vec<_> = CONTRACTS
            .iter()
            .map(|(name, text)| (name.to_string(), text.to_string()))
            .collect();
        assert_eq!(indexed, on_disk);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum CrateKind {
        Bin,
        Lib,
    }

    fn classify_provider_crate(
        providers_dir: &std::path::Path,
        name: &str,
    ) -> Result<CrateKind, String> {
        let crate_dir = providers_dir.join(name);
        let cargo_toml_path = crate_dir.join("Cargo.toml");
        let cargo_toml = std::fs::read_to_string(&cargo_toml_path).map_err(|error| {
            format!(
                "{name}: cannot read manifest {}: {error}",
                cargo_toml_path.display()
            )
        })?;
        let has_lib = cargo_toml.lines().any(|line| line.trim() == "[lib]")
            || crate_dir.join("src/lib.rs").is_file();
        let has_bin = cargo_toml.lines().any(|line| line.trim() == "[[bin]]")
            || crate_dir.join("src/main.rs").is_file();
        if has_lib {
            Ok(CrateKind::Lib)
        } else if has_bin {
            Ok(CrateKind::Bin)
        } else {
            Err(format!(
                "{name}: neither library nor binary target found under {}",
                crate_dir.display()
            ))
        }
    }

    fn partition_load_path_crates<'a>(
        providers_dir: &std::path::Path,
        all: &'a [serde_json::Value],
        linked_names: &[&str],
    ) -> Result<(Vec<&'a serde_json::Value>, Vec<&'a serde_json::Value>), String> {
        let workspace_toml = std::fs::read_to_string(providers_dir.join("Cargo.toml"))
            .map_err(|error| format!("cannot read providers/Cargo.toml: {error}"))?;
        let linked_set: BTreeSet<&str> = linked_names.iter().copied().collect();
        let mut bins = Vec::new();
        let mut libs = Vec::new();
        for record in all {
            let name = record["name"]
                .as_str()
                .ok_or_else(|| "load-path crate record missing `name`".to_owned())?;
            if !workspace_toml.contains(&format!("\"{name}\"")) {
                return Err(format!(
                    "{name}: listed on contract-load-path.json but absent from providers/Cargo.toml members"
                ));
            }
            match classify_provider_crate(providers_dir, name)? {
                CrateKind::Bin => {
                    if linked_set.contains(name) {
                        return Err(format!(
                            "{name}: classified as executable (bin) but appears in linked library list"
                        ));
                    }
                    bins.push(record);
                }
                CrateKind::Lib => {
                    if !linked_set.contains(name) {
                        return Err(format!(
                            "{name}: classified as library (lib) on contract-load-path.json but missing from linked library list"
                        ));
                    }
                    libs.push(record);
                }
            }
        }
        let lib_names: BTreeSet<&str> = libs
            .iter()
            .filter_map(|record| record["name"].as_str())
            .collect();
        for linked in linked_names {
            if !lib_names.contains(linked) {
                return Err(format!(
                    "{linked}: linked library crate is missing from contract-load-path.json"
                ));
            }
        }
        Ok((bins, libs))
    }

    /// Card CONTRACT-INHERIT-ADOPTION: the generated load-path manifest
    /// (`providers/contract-load-path.json`, which core consumers read as data)
    /// says exactly what the linked library crates record: namespace, owned
    /// modules, and each published module with the SHA-256 of its linked text.
    /// Binary-only executable crates cannot be linked by a library and are
    /// partitioned from library crates via their Cargo manifests rather than a
    /// hardcoded name list.
    #[test]
    fn load_path_manifest_matches_the_linked_crates() {
        let providers_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = providers_dir.join("contract-load-path.json");
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let all = manifest["crates"].as_array().unwrap();
        type Linked = (
            &'static str,
            &'static str,
            &'static [&'static str],
            &'static [(&'static str, &'static str)],
        );
        let linked: [Linked; 7] = [
            (
                "quirin-provider-cfl",
                cfl::NAMESPACE,
                cfl::PUBLISHED,
                cfl::CONTRACTS,
            ),
            (
                "quirin-provider-fluent-bit",
                fluent_bit::NAMESPACE,
                fluent_bit::PUBLISHED,
                fluent_bit::CONTRACTS,
            ),
            (
                "quirin-provider-fluent-otel-proto",
                fluent_otel_proto::NAMESPACE,
                fluent_otel_proto::PUBLISHED,
                fluent_otel_proto::CONTRACTS,
            ),
            (
                "quirin-provider-libc",
                libc::NAMESPACE,
                libc::PUBLISHED,
                libc::CONTRACTS,
            ),
            (
                "quirin-provider-mpack",
                mpack::NAMESPACE,
                mpack::PUBLISHED,
                mpack::CONTRACTS,
            ),
            (
                "quirin-provider-msgpack",
                msgpack::NAMESPACE,
                msgpack::PUBLISHED,
                msgpack::CONTRACTS,
            ),
            ("quirin-provider-shared", NAMESPACE, PUBLISHED, CONTRACTS),
        ];
        let linked_names: Vec<&str> = linked.iter().map(|(name, _, _, _)| *name).collect();
        let (bins, crates) = partition_load_path_crates(&providers_dir, all, &linked_names)
            .expect("manifest-derived bin/lib partition must match linked crates");
        assert!(
            !bins.is_empty(),
            "expected at least one executable provider crate"
        );
        assert_eq!(crates.len(), linked.len());
        for (record, (name, namespace, published, contracts)) in crates.iter().zip(linked) {
            assert_eq!(record["name"], name);
            assert_eq!(record["namespace"], namespace, "{name}");
            let modules: Vec<_> = contracts.iter().map(|(module, _)| *module).collect();
            assert_eq!(record["modules"], serde_json::json!(modules), "{name}");
            let pins: serde_json::Map<String, serde_json::Value> = published
                .iter()
                .map(|module| {
                    let text = contracts.iter().find(|(m, _)| m == module).unwrap().1;
                    let text = text.replace("\r\n", "\n");
                    (
                        (*module).to_owned(),
                        qcore_schemas::sha256_hex(text.as_bytes()).into(),
                    )
                })
                .collect();
            assert_eq!(
                record["published"],
                serde_json::Value::Object(pins),
                "{name}"
            );
        }
    }

    #[test]
    fn manifest_partition_refuses_unlinked_library_or_unknown_crate() {
        let providers_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(providers_dir.join("contract-load-path.json")).unwrap(),
        )
        .unwrap();
        let all = manifest["crates"].as_array().unwrap();
        // Drift 1: omit a real library crate from `linked_names`.
        let incomplete_linked = [
            "quirin-provider-cfl",
            "quirin-provider-fluent-bit",
            "quirin-provider-fluent-otel-proto",
            "quirin-provider-libc",
            "quirin-provider-mpack",
            "quirin-provider-msgpack",
        ];
        let err = partition_load_path_crates(&providers_dir, all, &incomplete_linked)
            .expect_err("unlinked library crate must fail closed");
        assert!(
            err.contains("quirin-provider-shared") && err.contains("missing from linked"),
            "unexpected error: {err}"
        );
        // Drift 2: inject a nonexistent crate into the manifest list.
        let mut with_ghost = all.clone();
        with_ghost.push(serde_json::json!({ "name": "quirin-provider-ghost" }));
        let full_linked = [
            "quirin-provider-cfl",
            "quirin-provider-fluent-bit",
            "quirin-provider-fluent-otel-proto",
            "quirin-provider-libc",
            "quirin-provider-mpack",
            "quirin-provider-msgpack",
            "quirin-provider-shared",
        ];
        let err = partition_load_path_crates(&providers_dir, &with_ghost, &full_linked)
            .expect_err("unknown crate must fail closed");
        assert!(
            err.contains("quirin-provider-ghost"),
            "unexpected error: {err}"
        );
    }

    /// The bundle names each shared module exactly once, and each member
    /// crate's modules sit under its own library directory only (so, for
    /// example, no libc module can hide in the Fluent Bit set).
    #[test]
    fn bundle_is_disjoint_and_each_set_stays_in_its_library() {
        let names: Vec<_> = shared_contracts().map(|(name, _)| name).collect();
        let unique: BTreeSet<_> = names.iter().copied().collect();
        assert_eq!(unique.len(), names.len(), "duplicate logical module");
        for (set, prefixes) in [
            (CONTRACTS, &["language/", "library/"][..]),
            (cfl::CONTRACTS, &["cfl/"][..]),
            (fluent_bit::CONTRACTS, &["fluent_bit/"][..]),
            (fluent_otel_proto::CONTRACTS, &["fluent_otel_proto/"][..]),
            (libc::CONTRACTS, &["libc/"][..]),
            (mpack::CONTRACTS, &["mpack/"][..]),
            (msgpack::CONTRACTS, &["msgpack/"][..]),
        ] {
            assert!(!set.is_empty());
            for (name, _) in set {
                assert!(
                    prefixes.iter().any(|prefix| name.starts_with(prefix)),
                    "{name}"
                );
            }
        }
        assert_eq!(
            shared_contract("libc/memory.qv"),
            libc::contract("libc/memory.qv")
        );
        assert_eq!(shared_contract("absent.qcore"), None);
    }
}
