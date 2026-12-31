// SPDX-License-Identifier: Apache-2.0

//! An admission is an operator-owned include, never read from the provider.
//! Construction inspects data only. The host verifies the executable and
//! compares the same identity again before dispatch.

use super::{
    ContractOverride, LoadPathManifest, ProviderClass, ProviderFunctionSignature,
    ProviderSettingsDocument, PublishedContractCrate, declared_functions,
};
use qcore_frontend::contract_inclusion::valid_contract_module_path;
use qcore_schemas::plugin::{
    PLUGIN_PROTOCOL_VERSION, PluginEntrypoint, PluginManifest, PluginTrustClass, TargetProfile,
    VerifierCapability,
};
use qcore_schemas::sha256_hex;
use qcore_schemas::witness::PLUGIN_EVIDENCE_VERSION_V2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ProviderInclude {
    Repository(String),
    Reviewed(Box<ProviderAdmission>),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderAdmission {
    /// Absent only while preparing a candidate. Every reviewed include
    /// must authenticate its release against the operator's pinned key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<super::PublisherSignature>,
    pub settings: String,
    #[serde(rename = "crate")]
    pub owner: String,
    pub version: String,
    pub reason: String,
    pub settings_sha256: String,
    pub modules_sha256: BTreeMap<String, String>,
    pub lock_sha256: Option<String>,
    pub packages: BTreeMap<String, CheckerIdentity>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckerIdentity {
    pub plugin_id: String,
    pub package_version: String,
    pub package_digest: String,
}

impl CheckerIdentity {
    #[must_use]
    pub fn of(manifest: &PluginManifest) -> Self {
        Self {
            plugin_id: manifest.plugin_id.to_string(),
            package_version: manifest.package_version.clone(),
            package_digest: manifest.package_digest.clone(),
        }
    }
}

// Reject intermediate links too. Canonical prefix comparisons alone allow a
// link to redirect an approved relative spelling to a sibling provider.
pub(super) fn file_below(base: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.contains(['\\', ':']) || relative.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return Err(format!("invalid admission path `{relative}`"));
    }
    let mut path = base.to_path_buf();
    let mut parts = Path::new(relative).components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(format!("invalid admission path `{relative}`"));
        };
        path.push(name);
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let regular = if parts.peek().is_some() {
            meta.is_dir()
        } else {
            meta.is_file()
        };
        if !regular {
            return Err(format!(
                "{}: admission requires regular files and directories without symlinks",
                path.display()
            ));
        }
    }
    Ok(path)
}

fn read(base: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let path = file_below(base, relative)?;
    fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Produce a review candidate relative to an operator's catalog directory.
/// Does not install, execute, update pins or grant permission.
///
/// # Errors
/// Refuses unsupported scope, missing files and incomplete checker coverage.
pub fn admission_candidate(
    base: &Path,
    settings: &str,
    reason: &str,
) -> Result<ProviderAdmission, String> {
    let bytes = read(base, settings)?;
    let doc: ProviderSettingsDocument =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    inspect(base, settings, reason, &bytes, &doc)
}

pub(super) fn inspect(
    base: &Path,
    settings: &str,
    reason: &str,
    bytes: &[u8],
    doc: &ProviderSettingsDocument,
) -> Result<ProviderAdmission, String> {
    let record = &doc.krate;
    if doc.schema_version != super::PROVIDER_SETTINGS_SCHEMA
        || doc.provider_class != ProviderClass::ThirdPartyUser
        || !record.name.starts_with("quirin-provider-")
        || record.version.trim().is_empty()
        || reason.trim().is_empty()
        || record.contracts != "contracts"
        || record.resource_view.as_ref() != Some(&record.modules)
        || record.bounds_view.is_some()
        || record.outer_view.is_some()
        || !doc.overrides.is_empty()
    {
        return Err("admission requires a third_party_user quirin-provider-* with a review reason, only resource modules under contracts/, and no provider-supplied overrides".into());
    }
    let path = base.join(settings);
    let dir = path.parent().ok_or("missing provider directory")?;
    let mut modules_sha256 = BTreeMap::new();
    for module in &record.modules {
        if !valid_contract_module_path(module) {
            return Err(format!("invalid admission module `{module}`"));
        }
        modules_sha256.insert(
            module.clone(),
            sha256_hex(&read(dir, &format!("contracts/{module}"))?),
        );
    }
    let lock_sha256 = match fs::symlink_metadata(dir.join("contracts.lock")) {
        Ok(_) => Some(sha256_hex(&read(dir, "contracts.lock")?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let mut packages = BTreeMap::new();
    let mut bound = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let target = TargetProfile {
        library: record.namespace.clone(),
        revision: record.version.clone(),
        profile: "user-contract".into(),
        dialect: "qcore-resource-v1".into(),
        platform: "any".into(),
        backend: "quirin-audit".into(),
    };
    for binding in &doc.checkers {
        super::validate_binding_execution_profile(
            binding.execution_profile.as_deref(),
            binding.confinement.as_ref(),
            true,
        )?;
        for function in &binding.functions {
            if !seen.insert((&binding.module, function, &binding.package)) {
                return Err(format!("duplicate checker for `{function}`"));
            }
            bound.insert((&binding.module, function));
        }
        if packages.contains_key(&binding.package) {
            continue;
        }
        let manifest: PluginManifest = serde_json::from_slice(&read(
            dir,
            &format!("{}/verifier-plugin.json", binding.package),
        )?)
        .map_err(|e| e.to_string())?;
        manifest.validate().map_err(|e| e.to_string())?;
        let PluginEntrypoint::Executable { path } = &manifest.entrypoint else {
            return Err("an admitted checker must be executable".into());
        };
        file_below(dir, &format!("{}/{path}", binding.package))?;
        if manifest.trust_class != PluginTrustClass::ThirdParty
            || !manifest
                .protocol_versions
                .contains(&PLUGIN_PROTOCOL_VERSION)
            || !manifest
                .evidence_versions
                .contains(&PLUGIN_EVIDENCE_VERSION_V2)
            || !manifest.supports(VerifierCapability::ResourceContracts, &target)
        {
            return Err(format!(
                "checker `{}` does not support this third-party resource task",
                manifest.plugin_id
            ));
        }
        packages.insert(binding.package.clone(), CheckerIdentity::of(&manifest));
    }
    let declared = doc
        .functions
        .iter()
        .map(|s| (&s.module, &s.function))
        .collect::<BTreeSet<_>>();
    if declared.is_empty() || bound != declared {
        return Err(
            "third-party checker bindings must cover exactly the declared module/function pairs"
                .into(),
        );
    }
    Ok(ProviderAdmission {
        publisher: None,
        settings: settings.into(),
        owner: record.name.clone(),
        version: record.version.clone(),
        reason: reason.into(),
        settings_sha256: sha256_hex(bytes),
        modules_sha256,
        lock_sha256,
        packages,
    })
}

pub(super) fn check_collisions(
    admissions: &BTreeMap<String, ProviderAdmission>,
    signatures: &BTreeMap<String, Vec<ProviderFunctionSignature>>,
    users: &[PublishedContractCrate],
    shipped: &LoadPathManifest,
    overrides: &[ContractOverride],
) -> Result<(), String> {
    let mut functions = BTreeMap::new();
    for owner in admissions.keys() {
        for sig in &signatures[owner] {
            if functions.insert(sig.function.clone(), owner).is_some() {
                return Err(format!("multiple admitted owners of `{}`", sig.function));
            }
        }
    }
    for user in users.iter().filter(|u| !admissions.contains_key(&u.name)) {
        for function in user
            .modules
            .values()
            .flat_map(|text| declared_functions(text))
        {
            if functions.contains_key(&function) {
                return Err(format!(
                    "ambiguous user owners of admitted function `{function}`"
                ));
            }
        }
    }
    let mut collisions = BTreeSet::new();
    for provider in shipped.load_path.crates() {
        for function in provider
            .modules
            .values()
            .flat_map(|text| declared_functions(text))
        {
            if let Some(owner) = functions.get(&function) {
                collisions.insert(((*owner).clone(), provider.name.clone(), function));
            }
        }
    }
    for record in overrides
        .iter()
        .filter(|o| admissions.contains_key(&o.user_crate))
    {
        if !collisions.remove(&(
            record.user_crate.clone(),
            record.shipped_crate.clone(),
            record.function.clone(),
        )) {
            return Err(format!(
                "duplicate or unresolved admission override for `{}`",
                record.function
            ));
        }
    }
    if let Some((owner, shipped, function)) = collisions.first() {
        return Err(format!(
            "admitted contract `{owner}:{function}` collides with `{shipped}` without an operator override"
        ));
    }
    Ok(())
}
