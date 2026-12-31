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

//! The published contract load path, read as **data** (card
//! **CONTRACT-INHERIT-ADOPTION**).
//!
//! Core crates may not link provider crates (`compiler/tests/workspace_layering.rs`),
//! so the real [`ContractLoadPath`] is not built from the provider crates'
//! Rust constants. It is read from a generated manifest,
//! `providers/contract-load-path.json`, that `python3 providers/contracts.py
//! sync` writes from Cargo metadata (crate name, version, declared
//! dependencies) and from each crate's recorded `NAMESPACE` and `PUBLISHED`
//! constants, and that `providers/contracts.py check` and the provider crates'
//! own tests compare against their sources:
//!
//! ```json
//! {
//!   "schema_version": 1,
//!   "crates": [
//!     {
//!       "name": "quirin-provider-libc",
//!       "namespace": "libc",
//!       "version": "0.1.0",
//!       "contracts": "quirin-provider-libc/contracts",
//!       "dependencies": [],
//!       "modules": ["libc/errno.qv", "libc/memory.qv"],
//!       "published": { "libc/memory.qv": "<sha256>" },
//!       "resource_view": ["libc/errno.qv", "libc/memory.qv"]
//!     }
//!   ]
//! }
//! ```
//!
//! Reading it is total-or-refuse (`QI014`): the manifest's shape, every
//! crate's `contracts` directory (relative, no traversal, a real directory),
//! the owned module list (sorted, unique, admitted spellings, **exactly** the
//! `.qcore` files under that directory), and every published module's
//! SHA-256 **pin**, which must equal the text on disk. A stale manifest is
//! therefore refused rather than silently read: a parent that changed without
//! the manifest being regenerated cannot be inherited from. The validated
//! records then go through [`ContractLoadPath::new`], which applies the
//! namespace derivation (`QI017`) and the dependency rules (`QI014`).
//!
//! **Resource view (card W44-PROVIDER-RESOURCE-VIEW).** A crate record may
//! carry `resource_view`: the owned modules the resource-contract loader
//! accepts, which is what `quirin-audit --provider NAME` selects for a whole
//! crate. `providers/contracts.py sync` generates it by loading each owned
//! module through `quirin-audit`'s own selection and loader, and `check`
//! refuses a view that declares a module the loader refuses or omits one it
//! accepts. This reader checks its shape only (sorted, unique, owned); an
//! absent view is not a default, and a whole-crate selection refuses it.
//!
//! **Bounds view (card CHUNKIO-META-LEN-BOUNDS-CONTRACTS).** A crate record
//! may also carry `bounds_view`: the owned modules the bounds contract v1
//! loader accepts (`qcore_contract::bounds_contract`), generated and checked
//! the same way. The audit routes load every bounds view when the bounds
//! property is selected. This reader checks its shape (sorted, unique, owned)
//! and that no module is in both views: the two loaders reject each other's
//! vocabulary, so a module in both is a stale or hand-edited manifest.
//!
//! **Outer view (card OUTER-CONTRACT).** A crate record may also carry
//! `outer_view`: the owned modules the outer contract v1 loader accepts
//! (`qcore_contract::outer_contract`), generated and checked the same way and
//! disjoint from both other views. The audit routes load every outer view
//! when the runtime projection is selected (`QCORE_OUTER_PROJECTION`).
//!
//! **User load paths (card W45-USER-CONTRACT-PLUGINS).** A user keeps their
//! own contract crates outside this repository, laid out like the
//! `quirin-provider-*` crates, and lists them in their own load-path manifest
//! that **extends** a shipped one:
//!
//! ```json
//! {
//!   "schema_version": 1,
//!   "extends": "/opt/quirin/providers/contract-load-path.json",
//!   "crates": [ { "name": "quirin-provider-acme", "…": "…" } ],
//!   "overrides": [],
//!   "checkers": [ { "crate": "quirin-provider-acme", "module": "acme/pool.qv",
//!                   "functions": ["pool_get"], "package": "checkers/pool-check" } ]
//! }
//! ```
//!
//! The extended manifest is read by this same function, in full, and must not
//! itself extend (one level). Its crates keep their own roots; the user's
//! crates obey every rule above, and the two sets are validated together by
//! [`ContractLoadPath::new`], so a user crate can depend on a shipped one and
//! can never share a name or a namespace with one. `extends` may be absolute
//! or relative to this file and may leave its directory: it names another
//! manifest, validated in full, not a contract tree. `overrides` and
//! `checkers` are admitted only in an extending manifest, and each names one of
//! its own crates ([`LoadPathExtension`]).

mod admission;
mod publisher;
mod replay;
use admission::ProviderInclude;
pub use admission::{CheckerIdentity, ProviderAdmission, admission_candidate};
pub use publisher::PublisherSignature;
use qcore_schemas::taint::{TaintFlag, TaintMask};
pub use replay::{ReplaySnapshot, ReplaySource};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use qcore_frontend::contract_inclusion::valid_contract_module_path;
use qcore_schemas::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::contract_inclusion::{
    ContractInclusionError, ContractLoadPath, InclusionCode, PublishedContractCrate,
};

/// The only load-path manifest schema this reader accepts.
pub const LOAD_PATH_MANIFEST_SCHEMA: u32 = 1;

/// The only per-provider composable settings schema this reader accepts.
pub const PROVIDER_SETTINGS_SCHEMA: u32 = 1;

/// Trust classification of a standalone per-provider settings manifest.
/// Bare include paths select trusted repository settings. A third-party
/// provider requires a reviewed object on an extending path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderClass {
    RepositoryProvider,
    ThirdPartyUser,
}

/// One declared function's ABI signature and arity recorded in a per-provider
/// settings manifest (`quirin-provider-settings.json`), cross-checked against
/// the `.qv` sources on disk when loaded.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderFunctionSignature {
    pub function: String,
    pub module: String,
    pub arity: usize,
    pub variadic: bool,
    pub parameters: Vec<String>,
    pub result: String,
}

/// Execution profiles supported by the verifier host for checker bindings
/// (card W45-PLUGIN-EXECUTION-PROFILE).
pub const SUPPORTED_EXECUTION_PROFILES: [&str; 4] = [
    "unenforced-legacy",
    "linux-rlimit-v1",
    "linux-confined-v1",
    "linux-admitted-v1",
];

/// Optional filesystem confinement policy declared on an inline or repository
/// checker binding when `execution_profile` is `linux-confined-v1`
/// (card W45-PLUGIN-EXECUTION-PROFILE).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BindingConfinement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_execute: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_only: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_write: Vec<String>,
}

/// Fail-closed validation of a checker binding's optional `execution_profile`
/// and `confinement` fields (card W45-PLUGIN-EXECUTION-PROFILE).
pub(super) fn validate_binding_execution_profile(
    profile: Option<&str>,
    confinement: Option<&BindingConfinement>,
    is_admitted: bool,
) -> Result<(), String> {
    if is_admitted {
        if let Some(name) = profile {
            if !SUPPORTED_EXECUTION_PROFILES.contains(&name) {
                return Err(format!(
                    "unknown checker `execution_profile` `{name}`; supported profiles are {}",
                    SUPPORTED_EXECUTION_PROFILES.join(", ")
                ));
            }
            if name != "linux-admitted-v1" {
                return Err(format!(
                    "admitted external checker cannot downgrade `execution_profile` to `{name}`; \
                     mandatory profile is `linux-admitted-v1`"
                ));
            }
        }
        if confinement.is_some() {
            return Err(
                "admitted external checker cannot supply a `confinement` block; \
                 `linux-admitted-v1` has a fixed policy"
                    .into(),
            );
        }
        return Ok(());
    }

    match profile {
        None => {
            if confinement.is_some() {
                return Err(
                    "checker binding `confinement` requires `execution_profile` set to \
                     `linux-confined-v1`"
                        .into(),
                );
            }
            Ok(())
        }
        Some(name) => {
            if !SUPPORTED_EXECUTION_PROFILES.contains(&name) {
                return Err(format!(
                    "unknown checker `execution_profile` `{name}`; supported profiles are {}",
                    SUPPORTED_EXECUTION_PROFILES.join(", ")
                ));
            }
            match name {
                "linux-admitted-v1" => {
                    if confinement.is_some() {
                        return Err(
                            "checker `execution_profile` `linux-admitted-v1` has a fixed policy \
                             and forbids a `confinement` block"
                                .into(),
                        );
                    }
                    Ok(())
                }
                "linux-confined-v1" => {
                    let Some(conf) = confinement else {
                        return Err(
                            "checker `execution_profile` `linux-confined-v1` requires an explicit \
                             `confinement` block"
                                .into(),
                        );
                    };
                    if let Some(base) = conf.base.as_deref()
                        && !matches!(base, "none" | "linux-runtime-defaults")
                    {
                        return Err(format!(
                            "unknown confinement base `{base}`; supported bases are `none`, \
                             `linux-runtime-defaults`"
                        ));
                    }
                    let no_base = matches!(conf.base.as_deref(), None | Some("none"));
                    let no_paths = conf.read_execute.is_empty()
                        && conf.read_only.is_empty()
                        && conf.read_write.is_empty();
                    if no_base && no_paths {
                        return Err(
                            "checker `execution_profile` `linux-confined-v1` requires a named \
                             `base` or at least one admitted path"
                                .into(),
                        );
                    }
                    for path in conf
                        .read_execute
                        .iter()
                        .chain(&conf.read_only)
                        .chain(&conf.read_write)
                    {
                        if !path.starts_with('/') {
                            return Err(format!(
                                "checker confinement path `{path}` is relative; admitted paths \
                                 must be absolute"
                            ));
                        }
                    }
                    Ok(())
                }
                _ => {
                    if confinement.is_some() {
                        return Err(format!(
                            "checker `execution_profile` `{name}` enforces no confinement and \
                             forbids a `confinement` block"
                        ));
                    }
                    Ok(())
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderCheckerRecord {
    module: String,
    functions: Vec<String>,
    package: String,
    #[serde(default)]
    execution_profile: Option<String>,
    #[serde(default)]
    confinement: Option<BindingConfinement>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderOverrideRecord {
    function: String,
    shipped_crate: String,
    reason: String,
}

/// One plugin-defined contract extension element declared in
/// `quirin-provider-settings.json`. Elements without a `lean_theorem_family`
/// must carry `TaintFlag::PluginExtensionNoLeanProof` (fail-closed).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionElementRecord {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub lean_theorem_family: Option<String>,
    #[serde(default)]
    pub taint: qcore_schemas::taint::TaintMask,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderSettingsDocument {
    schema_version: u32,
    provider_class: ProviderClass,
    #[serde(rename = "crate")]
    krate: CrateRecord,
    functions: Vec<ProviderFunctionSignature>,
    #[serde(default)]
    extension_elements: Vec<ExtensionElementRecord>,
    #[serde(default)]
    checkers: Vec<ProviderCheckerRecord>,
    #[serde(default)]
    overrides: Vec<ProviderOverrideRecord>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    #[serde(default)]
    composable_root: bool,
    #[serde(default)]
    crates: Vec<CrateRecord>,
    #[serde(default)]
    extends: Option<String>,
    #[serde(default)]
    includes: Option<Vec<ProviderInclude>>,
    #[serde(default)]
    publisher_keys: Vec<publisher::PublisherKey>,
    #[serde(default)]
    overrides: Option<Vec<OverrideRecord>>,
    #[serde(default)]
    checkers: Option<Vec<CheckerRecord>>,
    #[serde(default)]
    replay_sources: Option<Vec<ReplaySource>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverrideRecord {
    function: String,
    #[serde(rename = "crate")]
    user_crate: String,
    shipped_crate: String,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckerRecord {
    #[serde(rename = "crate")]
    user_crate: String,
    module: String,
    functions: Vec<String>,
    package: String,
    #[serde(default)]
    execution_profile: Option<String>,
    #[serde(default)]
    confinement: Option<BindingConfinement>,
}

/// Card W45-USER-CONTRACT-PLUGINS: an explicit, reported override — a user
/// crate's contract for a function a shipped crate also declares. Without one
/// such a collision is refused by the audit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractOverride {
    pub function: String,
    pub user_crate: String,
    pub shipped_crate: String,
    pub reason: String,
}

/// Card W45-USER-CONTRACT-PLUGINS: an out-of-process checker attached to the
/// contracts of `functions` in `module` of `user_crate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckerBinding {
    pub user_crate: String,
    /// The user crate's namespace and version, as the load path records them.
    pub crate_namespace: String,
    pub crate_version: String,
    pub module: String,
    /// SHA-256 of the module's text on the load path.
    pub module_sha256: String,
    pub functions: Vec<String>,
    /// The package directory as written, relative to the manifest.
    pub package_spelling: String,
    /// The package directory, resolved against the manifest's directory.
    pub package: PathBuf,
    /// Optional execution profile requested by the binding (card
    /// W45-PLUGIN-EXECUTION-PROFILE). `None` preserves the host policy
    /// default (`unenforced-legacy` for inline/repository bindings, or the
    /// mandatory `linux-admitted-v1` for admitted external releases).
    pub execution_profile: Option<String>,
    /// Optional confinement policy requested by the binding when
    /// `execution_profile` is `linux-confined-v1`.
    pub confinement: Option<BindingConfinement>,
    /// Operator-approved identity for an external checker.
    pub approved: Option<CheckerIdentity>,
    /// Held by the operator, never read from provider settings.
    pub replay: Option<std::sync::Arc<ReplaySnapshot>>,
    /// From the catalog, independent of what the checker reports.
    pub taint: TaintMask,
}

/// Card W45-USER-CONTRACT-PLUGINS: what an extending (user) manifest adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadPathExtension {
    pub catalog_sha256: String,
    pub admissions: BTreeMap<String, ProviderAdmission>,
    /// The extended (shipped) manifest, as resolved.
    pub base: PathBuf,
    /// SHA-256 of the extended manifest's bytes.
    pub base_sha256: String,
    /// The extended manifest's crates.
    pub shipped_crates: BTreeSet<String>,
    /// This manifest's own crates.
    pub user_crates: BTreeSet<String>,
    pub overrides: Vec<ContractOverride>,
    pub checkers: Vec<CheckerBinding>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CrateRecord {
    name: String,
    namespace: String,
    version: String,
    contracts: String,
    dependencies: Vec<String>,
    modules: Vec<String>,
    published: BTreeMap<String, String>,
    #[serde(default)]
    resource_view: Option<Vec<String>>,
    /// Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS.
    #[serde(default)]
    bounds_view: Option<Vec<String>>,
    /// Card OUTER-CONTRACT.
    #[serde(default)]
    outer_view: Option<Vec<String>>,
    /// Card QUIRIN-AUDIT-CONNECT (C15.2): every declared contract dependency
    /// of the crate's modules, in module then text order. Absent when none.
    #[serde(default)]
    contract_dependencies: Option<Vec<qcore_schemas::connect::DeclaredDependency>>,
}

/// A load path read from its manifest, with the directory each crate's
/// contracts live in (so a caller can map a contract root to its crate).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadPathManifest {
    /// The validated load path.
    pub load_path: ContractLoadPath,
    /// Crate name to the directory its logical module paths are relative to.
    pub contract_roots: BTreeMap<String, PathBuf>,
    /// Crate name to its declared resource view (card
    /// W44-PROVIDER-RESOURCE-VIEW), sorted owned modules. A crate that
    /// declares none is absent.
    pub resource_views: BTreeMap<String, Vec<String>>,
    /// Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: crate name to its declared
    /// bounds view, sorted owned modules disjoint from its resource view. A
    /// crate that declares none is absent.
    pub bounds_views: BTreeMap<String, Vec<String>>,
    /// Card OUTER-CONTRACT: crate name to its declared outer view, sorted
    /// owned modules disjoint from its resource and bounds views. A crate
    /// that declares none is absent.
    pub outer_views: BTreeMap<String, Vec<String>>,
    /// Card W45-USER-CONTRACT-PLUGINS: present exactly for a manifest that
    /// extends a shipped one.
    pub extension: Option<LoadPathExtension>,
    /// Card QUIRIN-AUDIT-CONNECT (C15.2): crate name to the contract
    /// dependencies its modules declare, each checked against the module
    /// texts. A crate that declares none is absent.
    pub contract_dependencies: BTreeMap<String, Vec<qcore_schemas::connect::DeclaredDependency>>,
    /// Per-provider declared function arity/ABI tables concatenated from any
    /// composed `includes` (`quirin-provider-settings.json`), keyed by crate name.
    pub provider_functions: BTreeMap<String, Vec<ProviderFunctionSignature>>,
    /// Per-provider plugin-defined extension elements concatenated from composed
    /// `includes`, keyed by crate name.
    pub extension_elements: BTreeMap<String, Vec<ExtensionElementRecord>>,
    /// Monotonic union of taint flags across all composed providers' extension
    /// elements (`QCore.Taint.join`).
    pub taint: qcore_schemas::taint::TaintMask,
}

impl LoadPathManifest {
    /// The crate whose contract root is `directory`, if any. Directories are
    /// compared after canonicalisation, so two spellings of one directory name
    /// one crate.
    #[must_use]
    pub fn crate_for_root(&self, directory: &Path) -> Option<&str> {
        let wanted = directory.canonicalize().ok()?;
        self.contract_roots
            .iter()
            .find(|(_, root)| root.canonicalize().ok().as_deref() == Some(wanted.as_path()))
            .map(|(name, _)| name.as_str())
    }
}

/// The declared function names of a contract module, read lexically: every
/// `extern fn NAME` outside a comment. Over-reports rather than misses.
#[must_use]
pub fn declared_functions(text: &str) -> BTreeSet<String> {
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("//") {
            rest = after.find('\n').map_or("", |end| &after[end..]);
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.find("*/").map_or("", |end| &after[end + 2..]);
            stripped.push(' ');
        } else {
            let character = rest.chars().next().expect("non-empty");
            stripped.push(character);
            rest = &rest[character.len_utf8()..];
        }
    }
    let words: Vec<&str> = stripped
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    words
        .windows(3)
        .filter(|window| window[0] == "extern" && window[1] == "fn")
        .map(|window| window[2].to_owned())
        .collect()
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn relative_directory(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && !value.contains('\\')
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Every `.qcore` or `.qv` file under `root`, as logical paths. Refuses a symbolic
/// link and any other non-regular entry, so nothing outside the tree is read.
fn contract_files(root: &Path) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let entries =
            fs::read_dir(&directory).map_err(|e| format!("{}: {e}", directory.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                if path
                    .extension()
                    .is_some_and(|ext| ext == "qcore" || ext == "qv")
                {
                    let logical = path
                        .strip_prefix(root)
                        .map_err(|e| e.to_string())?
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.insert(logical);
                }
            } else {
                return Err(format!(
                    "{}: not a regular file or directory",
                    path.display()
                ));
            }
        }
    }
    crate::extension_compatibility::reject_alias_collisions(found.iter().map(String::as_str))?;
    Ok(found)
}

/// Read and validate a load-path manifest (see the module documentation).
/// Relative `contracts` directories resolve against the manifest's own
/// directory.
pub fn load_contract_load_path_manifest(
    path: &Path,
) -> Result<LoadPathManifest, ContractInclusionError> {
    read_manifest(path, true)
}

fn read_manifest(
    path: &Path,
    may_extend: bool,
) -> Result<LoadPathManifest, ContractInclusionError> {
    let origin = path.display().to_string();
    let refuse = |subject: &str, message: String| {
        ContractInclusionError::new(InclusionCode::Qi014, subject, message)
    };
    let metadata = fs::symlink_metadata(path).map_err(|e| refuse(&origin, e.to_string()))?;
    if !metadata.is_file() {
        return Err(refuse(
            &origin,
            "the load-path manifest is not a regular file".into(),
        ));
    }
    let text = fs::read_to_string(path).map_err(|e| refuse(&origin, e.to_string()))?;
    let manifest: Manifest = serde_json::from_str(&text)
        .map_err(|e| refuse(&origin, format!("malformed load-path manifest: {e}")))?;
    if manifest.schema_version != LOAD_PATH_MANIFEST_SCHEMA
        || (manifest.crates.is_empty() && manifest.includes.as_ref().is_none_or(Vec::is_empty))
    {
        return Err(refuse(
            &origin,
            "unsupported load-path manifest schema or no crates".into(),
        ));
    }
    if manifest.replay_sources.is_some() && manifest.extends.is_none() {
        return Err(refuse(
            &origin,
            "replay_sources requires an extending catalog".into(),
        ));
    }
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    // Card W45-USER-CONTRACT-PLUGINS: an extending manifest reads its base in
    // full first; `overrides` and `checkers` exist only beside `extends`.
    let extended = match &manifest.extends {
        Some(_) if !may_extend => {
            return Err(refuse(
                &origin,
                "an extended load-path manifest must not itself extend another".into(),
            ));
        }
        Some(_) if manifest.composable_root => {
            return Err(refuse(
                &origin,
                "`composable_root: true` is standalone and cannot be combined with `extends`"
                    .into(),
            ));
        }
        Some(spelling) => {
            let base_path = lexical_normalize(&base.join(spelling));
            let bytes = fs::read(&base_path)
                .map_err(|e| refuse(&origin, format!("{}: {e}", base_path.display())))?;
            Some((
                read_manifest(&base_path, false)?,
                base_path,
                sha256_hex(&bytes),
            ))
        }
        None if !manifest.composable_root
            && (manifest.overrides.is_some()
                || manifest.checkers.is_some()
                || manifest.includes.is_some()) =>
        {
            return Err(refuse(
                &origin,
                "`includes`, `overrides`, and `checkers` belong to a load-path manifest that \
                 extends another (or sets `composable_root: true`)"
                    .into(),
            ));
        }
        None => None,
    };
    if extended.is_none() && !manifest.publisher_keys.is_empty() {
        return Err(refuse(
            &origin,
            "publisher keys require an extending catalog".into(),
        ));
    }
    let publisher_keys =
        publisher::keyring(manifest.publisher_keys).map_err(|e| refuse(&origin, e))?;
    // Compose any per-provider settings files listed in `includes`. Each
    // provider settings file resolves its own `contracts` and `checkers`
    // paths relative to its own directory. A reviewed object cannot fall
    // back to repository mode if an included file changes its class.
    let mut record_entries: Vec<(PathBuf, CrateRecord)> = manifest
        .crates
        .into_iter()
        .map(|record| (base.to_path_buf(), record))
        .collect();
    let mut raw_overrides: Vec<OverrideRecord> = manifest.overrides.unwrap_or_default();
    let mut raw_checkers: Vec<(PathBuf, CheckerRecord)> = manifest
        .checkers
        .unwrap_or_default()
        .into_iter()
        .map(|record| (base.to_path_buf(), record))
        .collect();
    let inline_checkers = raw_checkers.len();
    let mut admissions = BTreeMap::new();
    let mut plugin_ids = BTreeSet::new();
    let mut provider_taint = BTreeMap::new();
    let mut declared_provider_functions: BTreeMap<String, Vec<ProviderFunctionSignature>> =
        BTreeMap::new();
    let mut extension_elements: BTreeMap<String, Vec<ExtensionElementRecord>> = BTreeMap::new();
    let mut composed_taint = qcore_schemas::taint::TaintMask::empty();
    let mut seen_includes = BTreeSet::new();
    for include in manifest.includes.unwrap_or_default() {
        let (include_spelling, approval) = match include {
            ProviderInclude::Repository(path) => (path, None),
            ProviderInclude::Reviewed(pin) => {
                if extended.is_none() {
                    return Err(refuse(
                        &origin,
                        "third-party admission requires `extends`".into(),
                    ));
                }
                admission::file_below(base, &pin.settings).map_err(|e| refuse(&origin, e))?;
                (pin.settings.clone(), Some(*pin))
            }
        };
        let include_path = base.join(&include_spelling);
        let canonical = include_path
            .canonicalize()
            .map_err(|e| refuse(&origin, format!("{}: {e}", include_path.display())))?;
        if !seen_includes.insert(canonical.clone()) {
            return Err(refuse(
                &origin,
                format!("duplicate included provider settings `{include_spelling}`"),
            ));
        }
        let provider_dir = include_path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let settings_text = fs::read_to_string(&include_path)
            .map_err(|e| refuse(&origin, format!("{}: {e}", include_path.display())))?;
        let settings: ProviderSettingsDocument = serde_json::from_str(&settings_text)
            .map_err(|e| refuse(&origin, format!("{}: {e}", include_path.display())))?;
        if settings.schema_version != PROVIDER_SETTINGS_SCHEMA {
            return Err(refuse(
                &origin,
                format!(
                    "{}: unsupported provider settings schema_version {}",
                    include_path.display(),
                    settings.schema_version
                ),
            ));
        }
        let mut taint = TaintMask::empty();
        if let Some(pin) = approval {
            let name = &settings.krate.name;
            if pin.settings_sha256 != sha256_hex(settings_text.as_bytes()) {
                return Err(refuse(
                    name,
                    "settings differ from the reviewed SHA-256".into(),
                ));
            }
            let key = publisher_keys
                .get(name)
                .ok_or_else(|| refuse(name, "missing operator-pinned publisher key".into()))?;
            let proof = pin
                .publisher
                .as_ref()
                .ok_or_else(|| refuse(name, "missing publisher signature".into()))?;
            let observed = admission::inspect(
                base,
                &include_spelling,
                &pin.reason,
                settings_text.as_bytes(),
                &settings,
            )
            .and_then(|release| release.verify_publisher(key, &proof.signature))
            .map_err(|e| refuse(name, e))?;
            if observed != pin {
                return Err(refuse(
                    name,
                    "third-party provider differs from its admission".into(),
                ));
            }
            for identity in pin.packages.values() {
                if !plugin_ids.insert(identity.plugin_id.clone()) {
                    return Err(refuse(
                        name,
                        format!("duplicate admitted plugin ID `{}`", identity.plugin_id),
                    ));
                }
            }
            if raw_checkers[..inline_checkers]
                .iter()
                .any(|(_, record)| &record.user_crate == name)
            {
                return Err(refuse(name,"an admitted provider must supply all its checker bindings in the reviewed settings".into()));
            }
            taint = TaintMask::singleton(TaintFlag::OutOfTreeProvider);
            if pin.lock_sha256.is_none() {
                taint = taint.join(&TaintMask::singleton(TaintFlag::UnpinnedContract));
            }
            // A theorem name supplied by an external author is not proof.
            if !settings.extension_elements.is_empty() {
                taint = taint.join(&TaintMask::singleton(TaintFlag::PluginExtensionNoLeanProof));
            }
            admissions.insert(name.clone(), pin);
        } else if settings.provider_class != ProviderClass::RepositoryProvider {
            return Err(refuse(
                &settings.krate.name,
                format!(
                    "third-party user-defined contract provider `{}` is refused by composable \
                     provider settings",
                    settings.krate.name
                ),
            ));
        }
        let crate_name = settings.krate.name.clone();
        if !settings.extension_elements.is_empty() {
            let expected_prefix = format!("{}.", settings.krate.namespace);
            if settings
                .extension_elements
                .windows(2)
                .any(|pair| pair[0].name >= pair[1].name)
            {
                return Err(refuse(
                    &crate_name,
                    "provider settings `extension_elements` are not sorted and unique".into(),
                ));
            }
            for elem in &settings.extension_elements {
                if !elem.name.starts_with(&expected_prefix)
                    || elem.name.len() == expected_prefix.len()
                {
                    return Err(refuse(
                        &crate_name,
                        format!(
                            "extension element `{}` must be prefixed with `{expected_prefix}`",
                            elem.name
                        ),
                    ));
                }
                let required_taint = qcore_schemas::taint::TaintMask::for_plugin_extension(
                    elem.lean_theorem_family.as_deref(),
                );
                for flag in required_taint.iter() {
                    if !elem.taint.contains(flag) {
                        return Err(refuse(
                            &crate_name,
                            format!(
                                "extension element `{}` lacks a Lean 4 theorem family and must \
                                 carry taint flag `{}`",
                                elem.name,
                                flag.name()
                            ),
                        ));
                    }
                }
                taint = taint.join(&elem.taint);
            }
            extension_elements.insert(crate_name.clone(), settings.extension_elements);
        }
        composed_taint = composed_taint.join(&taint);
        provider_taint.insert(crate_name.clone(), taint);
        if declared_provider_functions
            .insert(crate_name.clone(), settings.functions)
            .is_some()
        {
            return Err(refuse(
                &crate_name,
                format!("crate `{crate_name}` is included twice in composable provider settings"),
            ));
        }
        for chk in settings.checkers {
            raw_checkers.push((
                provider_dir.clone(),
                CheckerRecord {
                    user_crate: crate_name.clone(),
                    module: chk.module,
                    functions: chk.functions,
                    package: chk.package,
                    execution_profile: chk.execution_profile,
                    confinement: chk.confinement,
                },
            ));
        }
        for ov in settings.overrides {
            raw_overrides.push(OverrideRecord {
                function: ov.function,
                user_crate: crate_name.clone(),
                shipped_crate: ov.shipped_crate,
                reason: ov.reason,
            });
        }
        record_entries.push((provider_dir, settings.krate));
    }
    // A standalone root has no extension to carry obligations to the
    // checker runner. Reject both inline and included bindings here.
    if extended.is_none() && (!raw_checkers.is_empty() || !raw_overrides.is_empty()) {
        return Err(refuse(
            &origin,
            "checker bindings and overrides require an extending load path (`extends`)".into(),
        ));
    }
    let mut crates = Vec::with_capacity(record_entries.len());
    let mut contract_roots = BTreeMap::new();
    let mut resource_views = BTreeMap::new();
    let mut bounds_views = BTreeMap::new();
    let mut outer_views = BTreeMap::new();
    let mut contract_dependencies = BTreeMap::new();
    // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (D1 (a)): a link names its
    // target by namespace; the target crate is the load-path crate deriving
    // it, on this manifest or the one it extends. The derived namespace, not
    // the recorded one: a recorded namespace that is not the derived one is
    // `QI017`'s refusal, checked when the load path is built.
    let mut namespace_owners: BTreeMap<String, String> = record_entries
        .iter()
        .filter_map(|(_, record)| {
            crate::contract_inclusion::derive_contract_namespace(&record.name)
                .map(|namespace| (namespace, record.name.clone()))
        })
        .collect();
    if let Some((shipped, _, _)) = &extended {
        for krate in shipped.load_path.crates() {
            namespace_owners
                .entry(krate.namespace.clone())
                .or_insert_with(|| krate.name.clone());
        }
    }
    for (record_base, record) in record_entries {
        let name = record.name.clone();
        if !relative_directory(&record.contracts) {
            return Err(refuse(
                &name,
                format!(
                    "contract directory `{}` is not relative without traversal",
                    record.contracts
                ),
            ));
        }
        let root = record_base.join(&record.contracts);
        let root_metadata = fs::symlink_metadata(&root)
            .map_err(|e| refuse(&name, format!("{}: {e}", root.display())))?;
        if !root_metadata.is_dir() {
            return Err(refuse(
                &name,
                format!("{} is not a directory", root.display()),
            ));
        }
        if record.modules.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(refuse(
                &name,
                "owned modules are not sorted and unique".into(),
            ));
        }
        if record
            .dependencies
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
        {
            return Err(refuse(
                &name,
                "dependencies are not sorted and unique".into(),
            ));
        }
        if let Some(module) = record
            .modules
            .iter()
            .find(|m| !valid_contract_module_path(m))
        {
            return Err(refuse(&name, format!("malformed module path `{module}`")));
        }
        let on_disk = contract_files(&root).map_err(|e| refuse(&name, e))?;
        let listed: BTreeSet<String> = record.modules.iter().cloned().collect();
        if on_disk != listed {
            let unlisted: Vec<_> = on_disk.difference(&listed).collect();
            let absent: Vec<_> = listed.difference(&on_disk).collect();
            return Err(refuse(
                &name,
                format!(
                    "owned modules differ from the contract directory: unlisted {unlisted:?}, absent {absent:?}"
                ),
            ));
        }
        if let Some(view) = &record.resource_view {
            if view.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(refuse(
                    &name,
                    "resource view modules are not sorted and unique".into(),
                ));
            }
            if let Some(module) = view.iter().find(|module| !listed.contains(*module)) {
                return Err(refuse(
                    &name,
                    format!("resource view names `{module}`, which the crate does not own"),
                ));
            }
            resource_views.insert(name.clone(), view.clone());
        }
        // Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: the bounds view's shape.
        if let Some(view) = &record.bounds_view {
            if view.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(refuse(
                    &name,
                    "bounds view modules are not sorted and unique".into(),
                ));
            }
            if let Some(module) = view.iter().find(|module| !listed.contains(*module)) {
                return Err(refuse(
                    &name,
                    format!("bounds view names `{module}`, which the crate does not own"),
                ));
            }
            if let Some(module) = view.iter().find(|module| {
                record
                    .resource_view
                    .as_ref()
                    .is_some_and(|resource| resource.contains(module))
            }) {
                return Err(refuse(
                    &name,
                    format!("`{module}` is in both its resource view and its bounds view"),
                ));
            }
            bounds_views.insert(name.clone(), view.clone());
        }
        // Card OUTER-CONTRACT: the outer view's shape, disjoint from both.
        if let Some(view) = &record.outer_view {
            if view.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(refuse(
                    &name,
                    "outer view modules are not sorted and unique".into(),
                ));
            }
            if let Some(module) = view.iter().find(|module| !listed.contains(*module)) {
                return Err(refuse(
                    &name,
                    format!("outer view names `{module}`, which the crate does not own"),
                ));
            }
            let in_other = |module: &String| {
                record
                    .resource_view
                    .as_ref()
                    .is_some_and(|other| other.contains(module))
                    || record
                        .bounds_view
                        .as_ref()
                        .is_some_and(|other| other.contains(module))
            };
            if let Some(module) = view.iter().find(|module| in_other(module)) {
                return Err(refuse(
                    &name,
                    format!("`{module}` is in its outer view and in another view"),
                ));
            }
            outer_views.insert(name.clone(), view.clone());
        }
        let mut modules = BTreeMap::new();
        for module in &record.modules {
            let file = root.join(module);
            let bytes =
                fs::read(&file).map_err(|e| refuse(&name, format!("{}: {e}", file.display())))?;
            if let Some(approval) = admissions.get(&name)
                && approval.modules_sha256.get(module) != Some(&sha256_hex(&bytes))
            {
                return Err(refuse(
                    &name,
                    format!("module `{module}` changed during admission"),
                ));
            }
            if let Some(pin) = record.published.get(module) {
                if !is_sha256_hex(pin) {
                    return Err(refuse(&name, format!("invalid SHA-256 pin for `{module}`")));
                }
                if !qcore_schemas::matches_checkout_digest(&bytes, pin) {
                    return Err(refuse(
                        &name,
                        format!(
                            "published module `{module}` differs from its pinned SHA-256; \
                             regenerate the load-path manifest (`python3 providers/contracts.py sync`)"
                        ),
                    ));
                }
            }
            let text =
                String::from_utf8(bytes).map_err(|e| refuse(&name, format!("{module}: {e}")))?;
            modules.insert(module.clone(), text);
        }
        // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (`linkage_contract_v1`,
        // C15.2): the recorded dependencies are exactly the links and the
        // cross-crate inherit directives the module texts state, read by the
        // loader's reader; the identity is the manifest's alone, and each
        // entry must state one (QL009) whose shape `validate` checks.
        let mut scanned = Vec::new();
        for (module, text) in &modules {
            let clauses = crate::contract_dependency::scan_module(text)
                .map_err(|e| refuse(&name, format!("{module}: {e}")))?;
            for (function, written) in clauses {
                if crate::contract_inclusion::derive_contract_namespace(&name).as_deref()
                    == Some(written.target_namespace.as_str())
                    && written.form == qcore_schemas::connect::DependencyForm::Inherit
                {
                    continue;
                }
                let target = namespace_owners
                    .get(&written.target_namespace)
                    .cloned()
                    .unwrap_or_default();
                scanned.push(written.of_target(&name, &function, module, &target));
            }
        }
        let recorded = record.contract_dependencies.clone().unwrap_or_default();
        let without_identity = |dependency: &qcore_schemas::connect::DeclaredDependency| {
            let mut bare = dependency.clone();
            bare.since = None;
            bare.removed = None;
            bare.sha256 = None;
            bare
        };
        // A crate name with neither admitted prefix is `QI017`'s refusal when
        // the load path is built; its dependencies are not compared first.
        let named = crate::contract_inclusion::derive_contract_namespace(&name).is_some();
        if named
            && (recorded.iter().map(without_identity).collect::<Vec<_>>() != scanned
                || record
                    .contract_dependencies
                    .as_ref()
                    .is_some_and(Vec::is_empty))
        {
            return Err(refuse(
                &name,
                "`contract_dependencies` differs from the links and inherit directives its \
                 modules state (C15.2); regenerate the load-path manifest (`python3 \
                 providers/contracts.py sync`, or `quirin-audit plugin views --write` for a user \
                 load path)"
                    .into(),
            ));
        }
        for dependency in &recorded {
            if dependency.target_crate.is_empty() {
                return Err(refuse(
                    &name,
                    crate::contract_dependency::refusal(
                        crate::contract_dependency::LinkageCode::Ql007,
                        format!(
                            "{}: no load-path crate derives the namespace `{}`",
                            dependency.id(),
                            dependency.target_namespace
                        ),
                    ),
                ));
            }
            dependency.validate(None).map_err(|e| {
                refuse(
                    &name,
                    crate::contract_dependency::refusal(
                        crate::contract_dependency::LinkageCode::Ql009,
                        e,
                    ),
                )
            })?;
        }
        if !recorded.is_empty() {
            contract_dependencies.insert(name.clone(), recorded);
        }
        if let Some(expected_fns) = declared_provider_functions.get(&name) {
            if expected_fns
                .windows(2)
                .any(|pair| pair[0].function >= pair[1].function)
            {
                return Err(refuse(
                    &name,
                    "provider settings `functions` are not sorted and unique".into(),
                ));
            }
            let view_modules: BTreeSet<&str> = record
                .resource_view
                .as_deref()
                .unwrap_or(&record.modules)
                .iter()
                .map(String::as_str)
                .collect();
            let mut actual_fns = Vec::new();
            for (module, text) in &modules {
                if !view_modules.contains(module.as_str()) {
                    continue;
                }
                let single = BTreeMap::from([(module.clone(), text.clone())]);
                let sigs = crate::contract_loader::declared_abi_signatures(&single)
                    .map_err(|e| refuse(&name, format!("{module}: {e}")))?;
                for (function, sig) in sigs {
                    actual_fns.push(ProviderFunctionSignature {
                        function,
                        module: module.clone(),
                        arity: sig.parameters.len(),
                        variadic: sig.variadic_data_tail,
                        parameters: sig.parameters,
                        result: sig.result,
                    });
                }
            }
            actual_fns.sort_by(|a, b| a.function.cmp(&b.function));
            if *expected_fns != actual_fns {
                return Err(refuse(
                    &name,
                    "provider settings `functions` (arity/ABI table) differs from the contracts \
                     on disk; run `quirin-audit provider sync --crate-dir <DIR>`"
                        .into(),
                ));
            }
        }
        contract_roots.insert(name.clone(), root);
        crates.push(PublishedContractCrate {
            name,
            namespace: record.namespace,
            version: record.version,
            dependencies: record.dependencies.into_iter().collect(),
            published: record.published.into_keys().collect(),
            modules,
        });
    }
    let Some((shipped, base_path, base_sha256)) = extended else {
        refuse_dependency_cycles(&origin, &contract_dependencies)?;
        return Ok(LoadPathManifest {
            load_path: ContractLoadPath::new(crates)?,
            contract_roots,
            resource_views,
            bounds_views,
            outer_views,
            extension: None,
            contract_dependencies,
            provider_functions: declared_provider_functions,
            extension_elements,
            taint: composed_taint,
        });
    };
    let user_crates: BTreeSet<String> = contract_roots.keys().cloned().collect();
    let shipped_crates: BTreeSet<String> = shipped.contract_roots.keys().cloned().collect();
    if let Some(name) = user_crates.intersection(&shipped_crates).next() {
        return Err(refuse(
            name,
            "a user crate has the name of a crate on the extended load path".into(),
        ));
    }
    if !admissions.is_empty() {
        let mut roots = BTreeSet::new();
        for (name, root) in contract_roots.iter().chain(&shipped.contract_roots) {
            if !roots.insert(
                root.canonicalize()
                    .map_err(|e| refuse(name, e.to_string()))?,
            ) {
                return Err(refuse(
                    name,
                    "shared contract root in an admission catalog".into(),
                ));
            }
        }
        for krate in &crates {
            if shipped
                .load_path
                .crates()
                .any(|s| s.namespace == krate.namespace)
            {
                return Err(refuse(
                    &krate.name,
                    "an admission catalog cannot supersede a shipped namespace".into(),
                ));
            }
            // An inherited alias without a checker could hide the parent's obligation.
            if !admissions.contains_key(&krate.name)
                && krate
                    .dependencies
                    .iter()
                    .any(|n| admissions.contains_key(n))
            {
                return Err(refuse(
                    &krate.name,
                    "a consumer of an admitted provider must itself be admitted".into(),
                ));
            }
        }
    }
    let mut overrides = Vec::new();
    for record in raw_overrides {
        if !user_crates.contains(&record.user_crate)
            || !shipped_crates.contains(&record.shipped_crate)
            || record.function.trim().is_empty()
            || record.reason.trim().is_empty()
        {
            return Err(refuse(
                &origin,
                format!(
                    "override of `{}` must name one of this manifest's crates, a crate on the \
                     extended load path, a function and a reason",
                    record.function
                ),
            ));
        }
        overrides.push(ContractOverride {
            function: record.function,
            user_crate: record.user_crate,
            shipped_crate: record.shipped_crate,
            reason: record.reason,
        });
    }
    // A reviewed catalog may be consumed by more than one selection.
    // Reject ambiguous owners and unresolved replacements up front, even
    // for a module that today's selection does not happen to reference.
    if !admissions.is_empty() {
        admission::check_collisions(
            &admissions,
            &declared_provider_functions,
            &crates,
            &shipped,
            &overrides,
        )
        .map_err(|e| refuse(&origin, e))?;
    }
    let catalog_sha256 = sha256_hex(text.as_bytes());
    let replay = replay::capture(
        base,
        &catalog_sha256,
        manifest.replay_sources.unwrap_or_default(),
        &admissions,
        &crates,
    )
    .map_err(|e| refuse(&origin, e))?;
    let mut checkers = Vec::new();
    for (checker_base, record) in raw_checkers {
        let owner = crates
            .iter()
            .find(|krate| krate.name == record.user_crate)
            .filter(|krate| krate.modules.contains_key(&record.module));
        let Some(owner) = owner.filter(|_| {
            !record.functions.is_empty()
                && record.functions.windows(2).all(|pair| pair[0] < pair[1])
        }) else {
            return Err(refuse(
                &origin,
                format!(
                    "checker `{}` must name a module one of this manifest's crates owns and \
                     sorted, unique functions",
                    record.package
                ),
            ));
        };
        if !relative_directory(&record.package) || !checker_base.join(&record.package).is_dir() {
            return Err(refuse(
                &origin,
                format!(
                    "checker package `{}` is not a directory relative to the manifest without \
                     traversal",
                    record.package
                ),
            ));
        }
        let (crate_namespace, crate_version, module_sha256) = (
            owner.namespace.clone(),
            owner.version.clone(),
            sha256_hex(owner.modules[&record.module].as_bytes()),
        );
        let is_admitted = admissions.contains_key(&record.user_crate);
        validate_binding_execution_profile(
            record.execution_profile.as_deref(),
            record.confinement.as_ref(),
            is_admitted,
        )
        .map_err(|e| refuse(&record.user_crate, e))?;
        let approved = admissions
            .get(&record.user_crate)
            .map(|pin| {
                pin.packages
                    .get(&record.package)
                    .cloned()
                    .ok_or_else(|| refuse(&record.user_crate, "unapproved checker package".into()))
            })
            .transpose()?;
        checkers.push(CheckerBinding {
            approved,
            replay: replay
                .get(&(record.user_crate.clone(), record.module.clone()))
                .cloned(),
            taint: provider_taint
                .get(&record.user_crate)
                .cloned()
                .unwrap_or_default(),
            user_crate: record.user_crate,
            crate_namespace,
            crate_version,
            module: record.module,
            module_sha256,
            functions: record.functions,
            package: checker_base.join(&record.package),
            package_spelling: record.package,
            execution_profile: record.execution_profile,
            confinement: record.confinement,
        });
    }
    for (owner, module) in replay.keys() {
        if !checkers
            .iter()
            .any(|binding| &binding.user_crate == owner && &binding.module == module)
        {
            return Err(refuse(
                &origin,
                format!("replay source for `{owner}:{module}` has no checker binding"),
            ));
        }
    }
    // When a user crate on an extended load path declares explicit overrides
    // targeting a shipped crate that derives the same namespace (migrating a
    // shipped `qcore-provider-*` crate onto `quirin-provider-*` via
    // `quirin-provider-plugin`), the user crate supersedes that shipped crate
    // on the extended load path while `contract-load-path.json` keeps the
    // shipped crate intact.
    let superseded_shipped: BTreeSet<String> = crates
        .iter()
        .filter_map(|user| {
            let same_ns_shipped = shipped
                .load_path
                .crates()
                .find(|s| s.namespace == user.namespace)?;
            let explicitly_overrides = overrides
                .iter()
                .any(|ov| ov.user_crate == user.name && ov.shipped_crate == same_ns_shipped.name);
            explicitly_overrides.then(|| same_ns_shipped.name.clone())
        })
        .collect();
    let mut all = shipped
        .load_path
        .crates()
        .filter(|s| !superseded_shipped.contains(&s.name))
        .cloned()
        .collect::<Vec<_>>();
    all.extend(crates);
    let mut roots = shipped.contract_roots;
    roots.extend(contract_roots);
    let mut views = shipped.resource_views;
    views.extend(resource_views);
    let mut all_bounds_views = shipped.bounds_views;
    all_bounds_views.extend(bounds_views);
    let mut all_outer_views = shipped.outer_views;
    all_outer_views.extend(outer_views);
    let mut all_dependencies = shipped.contract_dependencies;
    all_dependencies.extend(contract_dependencies);
    let mut all_extensions = shipped.extension_elements;
    all_extensions.extend(extension_elements);
    let total_taint = shipped.taint.join(&composed_taint);
    refuse_dependency_cycles(&origin, &all_dependencies)?;
    let mut load_path = ContractLoadPath::new(all)?;
    load_path.requires_audit = true;
    Ok(LoadPathManifest {
        load_path,
        contract_roots: roots,
        resource_views: views,
        bounds_views: all_bounds_views,
        outer_views: all_outer_views,
        contract_dependencies: all_dependencies,
        provider_functions: declared_provider_functions,
        extension_elements: all_extensions,
        taint: total_taint,
        extension: Some(LoadPathExtension {
            catalog_sha256,
            admissions,
            base: base_path,
            base_sha256,
            shipped_crates,
            user_crates,
            overrides,
            checkers,
        }),
    })
}

/// Card QUIRIN-AUDIT-CONNECT (C15.2): a load path whose declared contract
/// dependencies form a cycle is refused (`cx_cycle_holds`), naming every
/// declaration on one.
fn refuse_dependency_cycles(
    origin: &str,
    dependencies: &BTreeMap<String, Vec<qcore_schemas::connect::DeclaredDependency>>,
) -> Result<(), ContractInclusionError> {
    let cycles = qcore_schemas::connect::cycles(dependencies.values().flatten());
    if cycles.is_empty() {
        return Ok(());
    }
    Err(ContractInclusionError::new(
        InclusionCode::Qi014,
        origin,
        format!(
            "declared contract dependencies form a cycle (cx_cycle_holds): {}",
            cycles
                .iter()
                .map(|(krate, function)| format!("{krate}:{function}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    ))
}

/// Lexically normalize a path (removing `.` and collapsing `normal/..`, and
/// canonicalizing platform separators via `Path::components`) so Windows paths
/// assembled from JSON `/` spellings and `Path::join` `\` spellings compare
/// identically when the same manifest is reloaded.
fn lexical_normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(std::path::Component::Normal(_))
                ) {
                    normalized.pop();
                } else {
                    normalized.push(component.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}
