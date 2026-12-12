// SPDX-License-Identifier: Apache-2.0

//! The operator, independently of the publisher, chooses which complete C
//! implementation is assumed to supply a module's symbols. Capture it during
//! load so a checker response can never select or replace its replay inputs.

use super::{ProviderAdmission, PublishedContractCrate, admission::file_below};
use qcore_schemas::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplaySource {
    #[serde(rename = "crate")]
    pub owner: String,
    pub module: String,
    pub source: String,
    pub sha256: String,
    /// Operator's explicit premise about call resolution in this build.
    pub linkage: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaySnapshot {
    pin: ReplaySource,
    catalog_sha256: String,
    implementation: String,
    declarations: String,
}

impl ReplaySnapshot {
    #[must_use]
    pub fn pin(&self) -> &ReplaySource {
        &self.pin
    }

    #[must_use]
    pub fn catalog_sha256(&self) -> &str {
        &self.catalog_sha256
    }

    #[must_use]
    pub fn implementation(&self) -> &str {
        &self.implementation
    }

    #[must_use]
    pub fn declarations(&self) -> &str {
        &self.declarations
    }
}

pub(super) type Snapshots = BTreeMap<(String, String), Arc<ReplaySnapshot>>;

pub(super) fn capture(
    base: &Path,
    catalog_sha256: &str,
    sources: Vec<ReplaySource>,
    admissions: &BTreeMap<String, ProviderAdmission>,
    crates: &[PublishedContractCrate],
) -> Result<Snapshots, String> {
    let mut snapshots = Snapshots::new();
    for pin in sources {
        let key = (pin.owner.clone(), pin.module.clone());
        let declarations = crates
            .iter()
            .find(|c| c.name == pin.owner)
            .and_then(|c| c.modules.get(&pin.module));
        let Some(module) = declarations.filter(|_| admissions.contains_key(&pin.owner)) else {
            return Err("replay source must name an admitted module".into());
        };
        if snapshots.contains_key(&key) || pin.linkage.trim().is_empty() {
            return Err("each replay module requires one explicit linkage premise".into());
        }
        let path = file_below(base, &pin.source)?;
        if admissions.values().any(|a| {
            Path::new(&a.settings)
                .parent()
                .is_some_and(|root| Path::new(&pin.source).starts_with(root))
        }) {
            return Err("replay source must be outside every admitted release".into());
        }
        const LIMIT: u64 = 4 * 1024 * 1024;
        let mut implementation = String::new();
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            // A second hard link could place the same inode in a release.
            use std::os::unix::fs::MetadataExt;
            if file.metadata().map_err(|e| e.to_string())?.nlink() != 1 {
                return Err("replay source must be an independent file".into());
            }
        }
        file.take(LIMIT + 1)
            .read_to_string(&mut implementation)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if implementation.is_empty()
            || implementation.len() as u64 > LIMIT
            || sha256_hex(implementation.as_bytes()) != pin.sha256
        {
            return Err(format!(
                "empty, oversized or stale replay source `{}`",
                pin.source
            ));
        }
        snapshots.insert(
            key,
            Arc::new(ReplaySnapshot {
                pin,
                catalog_sha256: catalog_sha256.to_owned(),
                implementation,
                declarations: module.clone(),
            }),
        );
    }
    Ok(snapshots)
}
