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

//! Card W45-REVISION-LOCK-NOT-PACKAGED: verify that a packaged `contracts.lock`
//! agrees with the packaged contract texts in `<package_dir>`.
//!
//! Usage: `verify_revision_lock <lock_path> <package_dir>`
//!
//! Loads every module referenced by `<lock_path>` from `<package_dir>/contracts/`,
//! elaborates `#include` directives against `<package_dir>/includes/` when
//! `<package_dir>/contracts.json` declares `includes`, computes
//! `qcore_contract::contract_revision::declared_texts`, and checks exact 1-to-1
//! agreement of `(DeclarationKey, module, contract_sha256)`. Fails closed on
//! missing modules, malformed entries, duplicate keys, missing declarations,
//! extra unpinned declarations in locked modules, or contract-text digest drift.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace, elaborate_contract_module,
};
use qcore_contract::contract_revision::declared_texts;
use qcore_schemas::contract::{DeclarationKey, PlatformScope};
use serde::Deserialize;

#[derive(Deserialize)]
struct LockDocument {
    lock_version: u32,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    pinned: Vec<LockEntry>,
    #[serde(default)]
    flexible: Vec<LockEntry>,
    #[serde(default)]
    tip: Vec<LockEntry>,
}

#[derive(Deserialize)]
struct LockEntry {
    function: String,
    #[serde(default)]
    platform_scope: Option<PlatformScope>,
    module: String,
    contract_sha256: String,
}

#[derive(Deserialize)]
struct PackageInventory {
    #[serde(default)]
    includes: Option<BTreeMap<String, IncludePin>>,
}

#[derive(Deserialize)]
struct IncludePin {
    #[serde(rename = "crate")]
    crate_name: String,
    version: String,
    module: String,
}

fn valid_module_path(module: &str) -> bool {
    !module.is_empty()
        && !module.starts_with('/')
        && !module.contains(['\\', ':'])
        && (module.ends_with(".qcore") || module.ends_with(".qv"))
        && module
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn read_regular_text(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{}: not a regular file", path.display()));
    }
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn elaborate_with_includes(
    package_dir: &Path,
    owner: &str,
    sources: &BTreeMap<String, String>,
    includes: &BTreeMap<String, IncludePin>,
) -> Result<BTreeMap<String, String>, String> {
    let mut by_crate: BTreeMap<String, (String, BTreeMap<String, String>)> = BTreeMap::new();
    for pin in includes.values() {
        let path = package_dir
            .join("includes")
            .join(&pin.crate_name)
            .join(&pin.module);
        let text = read_regular_text(&path)?;
        let entry = by_crate
            .entry(pin.crate_name.clone())
            .or_insert_with(|| (pin.version.clone(), BTreeMap::new()));
        entry.1.insert(pin.module.clone(), text);
    }

    let mut crates = Vec::new();
    let mut deps = BTreeSet::new();
    for (crate_name, (version, modules)) in by_crate {
        let namespace = derive_contract_namespace(&crate_name).ok_or_else(|| {
            format!("cannot derive contract namespace for included crate `{crate_name}`")
        })?;
        let published: BTreeSet<String> = modules.keys().cloned().collect();
        deps.insert(crate_name.clone());
        crates.push(PublishedContractCrate {
            name: crate_name,
            namespace,
            version,
            dependencies: BTreeSet::new(),
            modules,
            published,
        });
    }

    let owner_namespace = derive_contract_namespace(owner)
        .ok_or_else(|| format!("cannot derive contract namespace for owner crate `{owner}`"))?;
    crates.push(PublishedContractCrate {
        name: owner.to_owned(),
        namespace: owner_namespace,
        version: "0.1.0".to_owned(),
        dependencies: deps,
        modules: sources.clone(),
        published: BTreeSet::new(),
    });

    let load_path = ContractLoadPath::new(crates).map_err(|e| e.to_string())?;
    let mut elaborated = BTreeMap::new();
    for module in sources.keys() {
        let out = elaborate_contract_module(&load_path, owner, module)
            .map_err(|e| format!("{module}: {e}"))?;
        elaborated.insert(module.clone(), out.text);
    }
    Ok(elaborated)
}

fn run(lock_path: &Path, package_dir: &Path) -> Result<(), String> {
    let lock_bytes = fs::read(lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    let lock: LockDocument =
        serde_json::from_slice(&lock_bytes).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    if lock.lock_version == 0 {
        return Err(format!("{}: invalid lock_version 0", lock_path.display()));
    }

    let contracts_dir = package_dir.join("contracts");
    let mut locked: BTreeMap<DeclarationKey, (String, String)> = BTreeMap::new();
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    for entry in lock
        .pinned
        .iter()
        .chain(lock.flexible.iter())
        .chain(lock.tip.iter())
    {
        if entry.function.is_empty() {
            return Err(format!(
                "{}: lock entry has empty function name",
                lock_path.display()
            ));
        }
        if !valid_module_path(&entry.module) {
            return Err(format!(
                "{}: invalid module path `{}` for `{}`",
                lock_path.display(),
                entry.module,
                entry.function
            ));
        }
        let scope = entry.platform_scope.clone().unwrap_or_default();
        let key = DeclarationKey::new(entry.function.clone(), &scope);
        if locked
            .insert(
                key.clone(),
                (entry.module.clone(), entry.contract_sha256.clone()),
            )
            .is_some()
        {
            return Err(format!(
                "{}: duplicate lock entry for `{key}`",
                lock_path.display()
            ));
        }
        if !sources.contains_key(&entry.module) {
            let text = read_regular_text(&contracts_dir.join(&entry.module))?;
            sources.insert(entry.module.clone(), text);
        }
    }

    let inventory_path = package_dir.join("contracts.json");
    let includes = if inventory_path.is_file() {
        let inv_bytes =
            fs::read(&inventory_path).map_err(|e| format!("{}: {e}", inventory_path.display()))?;
        let inv: PackageInventory = serde_json::from_slice(&inv_bytes)
            .map_err(|e| format!("{}: {e}", inventory_path.display()))?;
        inv.includes
    } else {
        None
    };

    let effective_sources = match includes {
        Some(pins) if !pins.is_empty() => {
            let owner = lock
                .owner
                .as_deref()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    format!(
                        "{}: contracts.lock with included parents must declare `owner`",
                        lock_path.display()
                    )
                })?;
            elaborate_with_includes(package_dir, owner, &sources, &pins)?
        }
        _ => sources,
    };

    let declared = declared_texts(&effective_sources)?;
    let mut actual: BTreeMap<DeclarationKey, (String, String)> = BTreeMap::new();
    for item in declared {
        actual.insert(item.key, (item.module, item.contract_sha256));
    }

    for (key, (locked_module, locked_sha)) in &locked {
        match actual.get(key) {
            None => {
                return Err(format!(
                    "lock entry `{key}` (module `{locked_module}`) is not declared in packaged contracts"
                ));
            }
            Some((actual_module, actual_sha)) => {
                if actual_module != locked_module {
                    return Err(format!(
                        "lock entry `{key}` names module `{locked_module}`, packaged contracts declare it in `{actual_module}`"
                    ));
                }
                if actual_sha != locked_sha {
                    return Err(format!(
                        "contract text drift for `{key}` in `{locked_module}`: lock has {locked_sha}, packaged contract has {actual_sha}"
                    ));
                }
            }
        }
    }

    for (key, (actual_module, _)) in &actual {
        if !locked.contains_key(key) {
            return Err(format!(
                "packaged contract `{key}` in `{actual_module}` is not pinned in contracts.lock"
            ));
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: verify_revision_lock <lock_path> <package_dir>");
        return ExitCode::from(2);
    }
    match run(Path::new(&args[0]), Path::new(&args[1])) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("verify_revision_lock: {error}");
            ExitCode::FAILURE
        }
    }
}
