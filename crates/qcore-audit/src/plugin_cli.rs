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

//! `quirin-audit plugin views` (card **W45-USER-CONTRACT-PLUGINS**): the
//! resource view of every user crate on a user load path, computed by the
//! same probe `providers/contracts.py` runs for the shipped crates
//! ([`crate::providers::probe_resource_views`]).
//!
//! ```text
//! quirin-audit plugin views --load-path USER.json [--write]
//! ```
//!
//! Without `--write` it compares each user crate's declared `resource_view`
//! with the probe and exits 1 on any difference; with `--write` it writes the
//! probed views into the user load path. The extended (shipped) load path is
//! never probed or written. The rest of the user workflow — a new crate from
//! the template, the load path itself, packaging a checker — is the SDK's
//! (`providers/quirin-provider-plugin`), which links no core crate.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_contract::load_path_manifest::{
    CheckerIdentity, PROVIDER_SETTINGS_SCHEMA, ProviderAdmission, ProviderClass,
    ProviderFunctionSignature, admission_candidate,
};
use qcore_schemas::sha256_hex;
use qcore_verifier_host::{ProcessProvider, VerifierProvider};
use serde_json::{Value, json};

/// Usage text of `quirin-audit plugin`.
pub const USAGE: &str = "usage: quirin-audit plugin views --load-path USER.json [--write] | \
                         quirin-audit plugin sync --crate-dir DIR [--stdout] [--provider-class repository_provider|third_party_user] | \
                         quirin-audit plugin signing-payload --settings RELATIVE_PATH | \
                         quirin-audit plugin admission --settings RELATIVE_PATH --reason TEXT --publisher-key KEYHEX --signature SIGHEX";

/// The probed views of the user crates, and whether the file declares them.
///
/// # Errors
///
/// A load path that is not a user load path, or a probe failure.
pub fn views(load_path: &std::path::Path, write: bool) -> Result<bool, String> {
    // Card QUIRIN-AUDIT-CONNECT (C15.2): each user crate's declared contract
    // dependencies, read from its module texts with the loader's own clause
    // reader, written before the strict read below (which refuses a stale
    // entry) when `--write` is given.
    let dependencies_current = user_contract_dependencies(load_path, write)?;
    let manifest = qcore_contract::load_path_manifest::load_contract_load_path_manifest(load_path)
        .map_err(|error| error.to_string())?;
    if manifest.extension.is_none() {
        return Err(format!(
            "{} is not a user load path (it extends no other); the shipped load path's views \
             are maintained by providers/contracts.py",
            load_path.display()
        ));
    }
    let probe = crate::providers::probe_resource_views(load_path)?;
    let text = fs::read_to_string(load_path)
        .map_err(|error| format!("{}: {error}", load_path.display()))?;
    let mut file: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let mut current = true;
    for record in file["crates"].as_array_mut().into_iter().flatten() {
        let Some(name) = record["name"].as_str().map(str::to_owned) else {
            continue;
        };
        let probed = &probe["crates"][&name]["resource_view"];
        if &record["resource_view"] != probed {
            current = false;
            println!(
                "{name}: declared {} probed {}",
                record["resource_view"], probed
            );
            if write {
                record["resource_view"] = probed.clone();
            }
        }
        for (module, reason) in probe["crates"][&name]["refused"]
            .as_object()
            .into_iter()
            .flatten()
        {
            println!("{name}: {module} is outside the resource view: {reason}");
        }
    }
    // Reviewed includes are immutable. A changed view needs a new review,
    // never an in-place edit or automatic update of an approval.
    if let Some(ext) = &manifest.extension {
        for name in ext.admissions.keys() {
            if json!(manifest.resource_views.get(name)) != probe["crates"][name]["resource_view"] {
                return Err(format!(
                    "{name}: probed resource view differs from the admission"
                ));
            }
        }
    }
    // Check/update repository settings only.
    let manifest_base = load_path.parent().unwrap_or_else(|| Path::new("."));
    for include in file["includes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let inc_path = if Path::new(include).is_absolute() {
            PathBuf::from(include)
        } else {
            manifest_base.join(include)
        };
        let inc_text = fs::read_to_string(&inc_path)
            .map_err(|error| format!("{}: {error}", inc_path.display()))?;
        let mut inc_file: Value =
            serde_json::from_str(&inc_text).map_err(|error| error.to_string())?;
        let Some(name) = inc_file["crate"]["name"].as_str().map(str::to_owned) else {
            continue;
        };
        let probed = &probe["crates"][&name]["resource_view"];
        if &inc_file["crate"]["resource_view"] != probed {
            current = false;
            println!(
                "{name}: declared {} probed {}",
                inc_file["crate"]["resource_view"], probed
            );
            if write {
                inc_file["crate"]["resource_view"] = probed.clone();
                let mut bytes =
                    serde_json::to_vec_pretty(&inc_file).map_err(|error| error.to_string())?;
                bytes.push(b'\n');
                fs::write(&inc_path, bytes)
                    .map_err(|error| format!("{}: {error}", inc_path.display()))?;
            }
        }
        for (module, reason) in probe["crates"][&name]["refused"]
            .as_object()
            .into_iter()
            .flatten()
        {
            println!("{name}: {module} is outside the resource view: {reason}");
        }
    }
    if write && !current && file["crates"].as_array().is_some_and(|c| !c.is_empty()) {
        let mut bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
        bytes.push(b'\n');
        fs::write(load_path, bytes).map_err(|error| format!("{}: {error}", load_path.display()))?;
    }
    Ok(current && dependencies_current)
}

/// Card QUIRIN-AUDIT-CONNECT: compare (and with `write`, set) every user
/// crate record's `contract_dependencies` with the links and cross-crate
/// inherit directives its modules state
/// (`qcore_contract::contract_dependency::scan_module`). Card
/// CONNECT-ADOPT-DECLARED-DEPENDENCIES: each entry carries the identity a
/// link never writes, the target crate's version (`since`) and the target
/// declaration's lock digest (`sha256`), read from the load path this one
/// extends or from this one. Returns whether every record was current.
fn user_contract_dependencies(load_path: &std::path::Path, write: bool) -> Result<bool, String> {
    let text = fs::read_to_string(load_path)
        .map_err(|error| format!("{}: {error}", load_path.display()))?;
    let mut file: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if file.get("extends").is_none() {
        return Ok(true);
    }
    let base = load_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf();
    // Namespace to (crate, crate root, version), over this load path and the
    // one it extends.
    let mut owners: std::collections::BTreeMap<String, (String, std::path::PathBuf, String)> =
        std::collections::BTreeMap::new();
    let mut collect = |manifest: &Value, base: &std::path::Path| {
        for record in manifest["crates"].as_array().into_iter().flatten() {
            let contracts = base.join(record["contracts"].as_str().unwrap_or_default());
            owners
                .entry(record["namespace"].as_str().unwrap_or_default().to_owned())
                .or_insert((
                    record["name"].as_str().unwrap_or_default().to_owned(),
                    contracts
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or_default(),
                    record["version"].as_str().unwrap_or_default().to_owned(),
                ));
        }
    };
    collect(&file, &base);
    if let Some(extends) = file["extends"].as_str() {
        let shipped_path = base.join(extends);
        let shipped: Value = serde_json::from_str(
            &fs::read_to_string(&shipped_path)
                .map_err(|error| format!("{}: {error}", shipped_path.display()))?,
        )
        .map_err(|error| error.to_string())?;
        let shipped_base = shipped_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .to_path_buf();
        collect(&shipped, &shipped_base);
    }
    let mut current = true;
    for record in file["crates"].as_array_mut().into_iter().flatten() {
        let name = record["name"].as_str().unwrap_or_default().to_owned();
        let own_namespace = record["namespace"].as_str().unwrap_or_default().to_owned();
        let contracts = base.join(record["contracts"].as_str().unwrap_or_default());
        let mut scanned = Vec::new();
        for module in record["modules"].as_array().into_iter().flatten() {
            let module = module.as_str().unwrap_or_default();
            let path = contracts.join(module);
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            for (function, written) in qcore_contract::contract_dependency::scan_module(&text)
                .map_err(|error| format!("{name}:{module}: {error}"))?
            {
                if written.target_namespace == own_namespace
                    && written.form == qcore_schemas::connect::DependencyForm::Inherit
                {
                    continue;
                }
                let refuse = |message: String| {
                    format!(
                        "{name}:{module}: {}",
                        qcore_contract::contract_dependency::refusal(
                            qcore_contract::contract_dependency::LinkageCode::Ql007,
                            message
                        )
                    )
                };
                let Some((target, root, version)) = owners.get(&written.target_namespace) else {
                    return Err(refuse(format!(
                        "`{}::{}`: no load-path crate derives the namespace",
                        written.target_namespace, written.target_function
                    )));
                };
                let mut dependency = written.of_target(&name, &function, module, target);
                dependency.since = Some(
                    qcore_schemas::library_version::LibraryVersion::parse(version)
                        .map_err(|error| refuse(format!("{target}: {error}")))?,
                );
                // A link names a reviewed declaration (QL007 otherwise); an
                // inherit directive whose parent no lock records carries its
                // version alone and resolves `Pending` (an unrecorded digest
                // matches nothing).
                dependency.sha256 = lock_digest(root, &written.target_function);
                if dependency.sha256.is_none()
                    && written.form == qcore_schemas::connect::DependencyForm::Link
                {
                    return Err(refuse(format!(
                        "`{}::{}`: {target}'s lock records no such declaration",
                        written.target_namespace, written.target_function
                    )));
                }
                scanned.push(serde_json::to_value(dependency).map_err(|error| error.to_string())?);
            }
        }
        let declared = record.get("contract_dependencies").cloned();
        let expected = (!scanned.is_empty()).then_some(Value::Array(scanned));
        if declared != expected {
            current = false;
            println!("{name}: contract_dependencies declared {declared:?} probed {expected:?}");
            if write && let Some(object) = record.as_object_mut() {
                match expected {
                    Some(value) => {
                        object.insert("contract_dependencies".into(), value);
                    }
                    None => {
                        object.remove("contract_dependencies");
                    }
                }
            }
        }
    }
    if write && !current {
        let mut bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
        bytes.push(b'\n');
        fs::write(load_path, bytes).map_err(|error| format!("{}: {error}", load_path.display()))?;
    }
    Ok(current)
}

/// The reviewed identity a crate's `contracts.lock` records for `function`:
/// its declaration's digest, or that of every platform-scoped sibling
/// together ([`qcore_contract::contract_revision::target_identity`]).
fn lock_digest(root: &std::path::Path, function: &str) -> Option<String> {
    use qcore_schemas::contract::{DeclarationKey, PlatformScope};
    let lock: Value =
        serde_json::from_str(&fs::read_to_string(root.join("contracts.lock")).ok()?).ok()?;
    let entries = ["pinned", "flexible", "tip"]
        .iter()
        .flat_map(|kind| lock[*kind].as_array().into_iter().flatten())
        .filter(|entry| entry["function"] == function)
        .map(|entry| {
            let scope = match entry.get("platform_scope") {
                Some(scope) => serde_json::from_value::<PlatformScope>(scope.clone()).ok()?,
                None => PlatformScope::default(),
            };
            Some((
                DeclarationKey::new(function, &scope),
                entry["contract_sha256"].as_str()?.to_owned(),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    qcore_contract::contract_revision::target_identity(
        entries.iter().map(|(key, digest)| (key, digest.as_str())),
    )
}

/// Synchronize a single provider crate's standalone `quirin-provider-settings.json`
/// locally from its `Cargo.toml`, `src/lib.rs`, `contracts/`, and `quirin-plugin.json`.
///
/// No central repository manifest is read or modified; every path inside the
/// generated settings file is relative to `crate_dir`.
pub fn sync_provider(
    crate_dir: &Path,
    provider_class: ProviderClass,
) -> Result<(PathBuf, String, usize), String> {
    let (name, count, doc) = provider_settings(crate_dir, provider_class)?;
    let out_path = crate_dir.join("quirin-provider-settings.json");
    let mut bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    fs::write(&out_path, bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
    Ok((out_path, name, count))
}

/// Render without installing. The repository generator compares every
/// candidate before replacing any settings or the index that names them.
fn provider_settings(
    crate_dir: &Path,
    provider_class: ProviderClass,
) -> Result<(String, usize, Value), String> {
    let cargo_text = fs::read_to_string(crate_dir.join("Cargo.toml"))
        .map_err(|e| format!("{}/Cargo.toml: {e}", crate_dir.display()))?;
    let (name, version, dependencies) = parse_cargo_toml(&cargo_text, crate_dir)?;
    let lib_text = fs::read_to_string(crate_dir.join("src/lib.rs"))
        .map_err(|e| format!("{}/src/lib.rs: {e}", crate_dir.display()))?;
    let namespace = parse_const_str(&lib_text, "NAMESPACE").ok_or_else(|| {
        format!(
            "{}/src/lib.rs: missing `pub const NAMESPACE`",
            crate_dir.display()
        )
    })?;
    let published_list = parse_const_str_slice(&lib_text, "PUBLISHED");
    let contracts_dir = crate_dir.join("contracts");
    let modules = read_contract_tree(&contracts_dir)?;
    if modules.is_empty() {
        return Err(format!(
            "{}: no contract modules found under contracts/",
            crate_dir.display()
        ));
    }
    let mut published = serde_json::Map::new();
    for pub_mod in published_list {
        let text = modules.get(&pub_mod).ok_or_else(|| {
            format!(
                "{}: PUBLISHED module `{pub_mod}` not found under contracts/",
                crate_dir.display()
            )
        })?;
        published.insert(pub_mod, json!(sha256_hex(text.as_bytes())));
    }
    let mut resource_view = Vec::new();
    let mut functions = Vec::new();
    for (module, text) in &modules {
        let single = BTreeMap::from([(module.clone(), text.clone())]);
        if let Ok(sigs) = qcore_contract::contract_loader::declared_abi_signatures(&single) {
            resource_view.push(module.clone());
            for (function, sig) in sigs {
                functions.push(ProviderFunctionSignature {
                    function,
                    module: module.clone(),
                    arity: sig.parameters.len(),
                    variadic: sig.variadic_data_tail,
                    parameters: sig.parameters,
                    result: sig.result,
                });
            }
        }
    }
    functions.sort_by(|a, b| a.function.cmp(&b.function));
    let plugin_path = crate_dir.join("quirin-plugin.json");
    let plugin_val: Value = if plugin_path.is_file() {
        serde_json::from_str(
            &fs::read_to_string(&plugin_path)
                .map_err(|e| format!("{}: {e}", plugin_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", plugin_path.display()))?
    } else {
        json!({ "schema_version": 1, "checkers": [], "overrides": [] })
    };
    if plugin_val["schema_version"] != 1 {
        return Err(format!(
            "{}: expected schema_version 1",
            plugin_path.display()
        ));
    }
    let checkers = plugin_val
        .get("checkers")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let overrides = plugin_val
        .get("overrides")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let mut doc = json!({
        "schema_version": PROVIDER_SETTINGS_SCHEMA,
        "provider_class": provider_class,
        "crate": {
            "name": name,
            "namespace": namespace,
            "version": version,
            "contracts": "contracts",
            "dependencies": dependencies,
            "modules": modules.keys().collect::<Vec<_>>(),
            "published": published,
            "resource_view": resource_view,
        },
        "functions": functions,
        "checkers": checkers,
        "overrides": overrides,
    });
    // These fields are not derivable from a single crate. Never silently
    // erase review metadata, taint or links on a local refresh. The strict
    // manifest reader still checks them against the composed inputs.
    let previous = crate_dir.join("quirin-provider-settings.json");
    if previous.is_symlink() {
        return Err(format!(
            "{}: symbolic-link provider settings",
            previous.display()
        ));
    }
    if previous.try_exists().map_err(|e| e.to_string())? {
        let old: Value = serde_json::from_slice(
            &fs::read(&previous).map_err(|e| format!("{}: {e}", previous.display()))?,
        )
        .map_err(|e| format!("{}: {e}", previous.display()))?;
        if old["schema_version"] != PROVIDER_SETTINGS_SCHEMA
            || old["provider_class"] != doc["provider_class"]
            || old["crate"]["name"] != name
        {
            return Err(format!(
                "{}: existing settings have a different schema, class or owner",
                previous.display()
            ));
        }
        if old["overrides"]
            .as_array()
            .is_some_and(|entries| !entries.is_empty())
            && old["overrides"] != doc["overrides"]
        {
            return Err(format!(
                "{}: existing overrides disagree with quirin-plugin.json",
                previous.display()
            ));
        }
        if let Some(elements) = old.get("extension_elements") {
            doc["extension_elements"] = elements.clone();
        }
        for key in ["contract_dependencies", "bounds_view", "outer_view"] {
            if let Some(value) = old["crate"].get(key) {
                doc["crate"][key] = value.clone();
            }
        }
    }
    Ok((name, functions.len(), doc))
}

fn parse_cargo_toml(text: &str, dir: &Path) -> Result<(String, String, Vec<String>), String> {
    let mut section = String::new();
    let mut name = None;
    let mut version = None;
    let mut deps = BTreeSet::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = sec.trim().to_owned();
            if let Some(dep) = section.strip_prefix("dependencies.")
                && is_contract_dep(dep)
            {
                deps.insert(dep.to_owned());
            }
            continue;
        }
        if section == "package" {
            if let Some(val) = quoted_value(line, "name") {
                name = Some(val);
            } else if let Some(val) = quoted_value(line, "version") {
                version = Some(val);
            }
        } else if section == "dependencies"
            && let Some((k, _)) = line.split_once('=')
        {
            let dep = k
                .trim()
                .split('.')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"');
            if is_contract_dep(dep) {
                deps.insert(dep.to_owned());
            }
        }
    }
    let name = name.ok_or_else(|| format!("{}/Cargo.toml: missing package.name", dir.display()))?;
    let version =
        version.ok_or_else(|| format!("{}/Cargo.toml: missing package.version", dir.display()))?;
    Ok((name, version, deps.into_iter().collect()))
}

fn is_contract_dep(name: &str) -> bool {
    (name.starts_with("quirin-provider-") || name.starts_with("qcore-provider-"))
        && !matches!(
            name,
            "quirin-provider-plugin" | "qcore-provider-conformance"
        )
}

fn quoted_value(line: &str, key: &str) -> Option<String> {
    let rest = line
        .strip_prefix(key)?
        .trim_start()
        .strip_prefix('=')?
        .trim();
    let inner = rest.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then(|| inner.to_owned())
}

fn parse_const_str(text: &str, name: &str) -> Option<String> {
    let prefix = format!("pub const {name}: &str = \"");
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix(&prefix)
            && let Some(val) = rest.strip_suffix("\";")
        {
            return Some(val.to_owned());
        }
    }
    None
}

fn parse_const_str_slice(text: &str, name: &str) -> Vec<String> {
    let marker = format!("pub const {name}: &[&str] = &[");
    let Some(start) = text.find(&marker) else {
        return Vec::new();
    };
    let rest = &text[start + marker.len()..];
    let Some(end) = rest.find("];") else {
        return Vec::new();
    };
    rest[..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn read_contract_tree(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map_err(|e| e.to_string())?
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel.ends_with(".qv") || rel.ends_with(".qcore") {
                    let text = fs::read_to_string(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    out.insert(rel, text);
                }
            }
        }
    }
    Ok(out)
}

// Verify the packaged checker independently at signing and admission.
// Reading the package and its embedded template does not run the checker.
fn verified_release(settings: &str, reason: &str) -> Result<ProviderAdmission, String> {
    let pin = admission_candidate(Path::new("."), settings, reason)?;
    let root = Path::new(settings)
        .parent()
        .ok_or("missing settings directory")?;
    for (package, identity) in &pin.packages {
        let provider =
            ProcessProvider::from_package(root.join(package)).map_err(|e| e.to_string())?;
        if &CheckerIdentity::of(provider.manifest()) != identity {
            return Err(format!("{package}: checker changed during review"));
        }
    }
    Ok(pin)
}

fn signing_payload(settings: &str) -> Result<(), String> {
    let release = verified_release(settings, "unsigned publisher payload")?;
    // Exact bytes, no newline. Private keys never reach the audit host.
    std::io::stdout()
        .write_all(&release.signing_payload()?)
        .map_err(|e| e.to_string())
}

// Only print a candidate. The operator's extending catalog controls both
// the trusted key for this owner and the decision to accept the release.
fn admission(args: &[String]) -> Result<(), String> {
    let mut flags = BTreeMap::new();
    let (pairs, remainder) = args.as_chunks::<2>();
    for [name, value] in pairs {
        if flags.insert(name.as_str(), value.as_str()).is_some() {
            return Err(USAGE.into());
        }
    }
    if !remainder.is_empty() || flags.len() != 4 {
        return Err(USAGE.into());
    }
    let flag = |name: &str| flags.get(name).copied().ok_or_else(|| USAGE.to_string());
    let (settings, reason, key, signature) = (
        flag("--settings")?,
        flag("--reason")?,
        flag("--publisher-key")?,
        flag("--signature")?,
    );
    let pin = verified_release(settings, reason)?.authenticate(key, signature)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&pin).map_err(|e| e.to_string())?
    );
    Ok(())
}

/// Entry point of `quirin-audit plugin`.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut iter = arguments.into_iter();
    match iter.next().as_deref() {
        Some(command @ ("admission" | "signing-payload")) => {
            let args = iter.collect::<Vec<_>>();
            let result = match (command, args.as_slice()) {
                ("admission", _) => admission(&args),
                ("signing-payload", [s, path]) if s == "--settings" => signing_payload(path),
                _ => Err(USAGE.into()),
            };
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("plugin {command} refused: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("views") => {
            let mut load_path = None;
            let mut write = false;
            while let Some(argument) = iter.next() {
                match argument.as_str() {
                    "--load-path" => load_path = iter.next().map(PathBuf::from),
                    "--write" => write = true,
                    _ => {
                        eprintln!("unknown argument `{argument}`\n{USAGE}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            let Some(load_path) = load_path else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            match views(&load_path, write) {
                Ok(true) => {
                    println!("plugin views: every user crate's resource view is current");
                    ExitCode::SUCCESS
                }
                Ok(false) if write => {
                    println!("plugin views: written to {}", load_path.display());
                    ExitCode::SUCCESS
                }
                Ok(false) => ExitCode::FAILURE,
                Err(error) => {
                    eprintln!("plugin views refused: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("sync") => {
            let mut crate_dir = None;
            let mut stdout = false;
            let mut provider_class = ProviderClass::ThirdPartyUser;
            while let Some(argument) = iter.next() {
                match argument.as_str() {
                    "--stdout" => stdout = true,
                    "--crate-dir" => crate_dir = iter.next().map(PathBuf::from),
                    "--provider-class" => match iter.next().as_deref() {
                        Some("repository_provider") => {
                            provider_class = ProviderClass::RepositoryProvider;
                        }
                        Some("third_party_user") => {
                            provider_class = ProviderClass::ThirdPartyUser;
                        }
                        other => {
                            eprintln!("invalid --provider-class `{other:?}`\n{USAGE}");
                            return ExitCode::FAILURE;
                        }
                    },
                    _ => {
                        eprintln!("unknown argument `{argument}`\n{USAGE}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            let Some(crate_dir) = crate_dir else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            if stdout {
                return match provider_settings(&crate_dir, provider_class) {
                    Ok((_, _, doc)) => {
                        println!("{doc:#}");
                        ExitCode::SUCCESS
                    }
                    Err(error) => {
                        eprintln!("plugin sync refused: {error}");
                        ExitCode::FAILURE
                    }
                };
            }
            match sync_provider(&crate_dir, provider_class) {
                Ok((out_path, name, fn_count)) => {
                    println!(
                        "plugin sync: {name}: {fn_count} function(s) synced -> {}",
                        out_path.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("plugin sync refused: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
