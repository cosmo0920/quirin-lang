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

//! SDK for parallel-race contract provider plugins (`c.parallel.race.v1`).
//!
//! Parallel provider crates (`quirin-parallel-provider-libc`,
//! `quirin-parallel-provider-fluent-bit`, `quirin-parallel-provider-windows`,
//! and user-authored plugins) build on this crate to publish `quant #parallel`
//! contract modules and compose their audit outcomes using the **exact same**
//! §L21.2 four-value verdict semigroup as `quirin-provider-plugin`:
//!
//! - Verdict lattice: `Safe < Pending < Unknown < Unsafe` (`Verdict::join`).
//! - Composition: [`AuditSemigroup::combine`] (associative; empty set fails
//!   closed to `Verdict::Unknown` via [`compose_or_unknown`]).

use std::collections::BTreeMap;

pub use quirin_provider_plugin::semigroup::{
    AuditSemigroup, ProviderAuditResult, Verdict, compose_all, compose_or_unknown,
};
use serde::{Deserialize, Serialize};

/// Package-name prefix for parallel-race contract provider crates.
pub const PARALLEL_PROVIDER_PREFIX: &str = "quirin-parallel-provider-";

/// Target platform family for a parallel provider plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParallelTargetPlatform {
    Posix,
    Windows,
    CrossPlatform,
}

/// Static metadata describing one parallel provider plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParallelProviderDescriptor {
    pub crate_name: &'static str,
    pub namespace: &'static str,
    pub platform: ParallelTargetPlatform,
    pub description: &'static str,
}

/// One `.qv` parallel contract module shipped by a parallel provider plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParallelContractModule {
    pub logical_path: &'static str,
    pub source: &'static str,
}

/// Trait implemented by every `quirin-parallel-provider-*` crate.
pub trait ParallelProviderPlugin {
    fn descriptor(&self) -> ParallelProviderDescriptor;
    fn modules(&self) -> &'static [ParallelContractModule];

    /// Collect this plugin's `.qv` modules as `logical_path -> source`.
    fn contract_sources(&self) -> BTreeMap<String, String> {
        self.modules()
            .iter()
            .map(|m| (m.logical_path.to_owned(), m.source.to_owned()))
            .collect()
    }
}

/// Registry of `ParallelProviderPlugin` instances for programmatic composition
/// of `quirin-parallel-provider-*` crates.
#[derive(Default)]
pub struct ParallelProviderRegistry {
    providers: Vec<Box<dyn ParallelProviderPlugin>>,
}

impl ParallelProviderRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a `quirin-parallel-provider-*` plugin.
    pub fn register<P: ParallelProviderPlugin + 'static>(&mut self, provider: P) {
        self.providers.push(Box::new(provider));
    }

    /// Descriptors of all registered parallel providers.
    #[must_use]
    pub fn descriptors(&self) -> Vec<ParallelProviderDescriptor> {
        self.providers.iter().map(|p| p.descriptor()).collect()
    }

    /// Collect merged `.qv` contract sources across all registered providers.
    #[must_use]
    pub fn merged_contract_sources(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for provider in &self.providers {
            out.extend(provider.contract_sources());
        }
        out
    }
}

/// Compose multiple parallel provider audit results under the §L21.2
/// `Safe < Pending < Unknown < Unsafe` semigroup, failing closed to `Unknown`
/// when no provider results are supplied.
#[must_use]
pub fn compose_parallel_results(
    results: impl IntoIterator<Item = ProviderAuditResult>,
) -> ProviderAuditResult {
    compose_or_unknown(results, "quirin-parallel-provider-plugin")
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_schemas::plugin::PluginDiagnostic;

    fn diag(code: &str, msg: &str) -> PluginDiagnostic {
        PluginDiagnostic {
            code: code.to_owned(),
            message: msg.to_owned(),
            fact_id: None,
        }
    }

    #[test]
    fn verdict_composition_matches_quirin_provider_plugin_semigroup() {
        let a = ProviderAuditResult::safe("quirin-parallel-provider-libc");
        let b = ProviderAuditResult::unknown(
            "quirin-parallel-provider-fluent-bit",
            diag("P001", "unmodeled external"),
        );
        let c = ProviderAuditResult::unsafe_finding(
            "quirin-parallel-provider-windows",
            diag("P002", "data race"),
        );

        let left = a.clone().combine(b.clone()).combine(c.clone());
        let right = a.combine(b.combine(c));
        assert_eq!(left, right);
        assert_eq!(left.verdict, Verdict::Unsafe);

        let empty = compose_parallel_results(Vec::new());
        assert_eq!(empty.verdict, Verdict::Unknown);
    }
}
