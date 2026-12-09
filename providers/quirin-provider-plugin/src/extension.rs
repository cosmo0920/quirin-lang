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

//! Plugin-side extensible contract trait (`ContractExtensionPlugin`) with
//! Linux-kernel-style taint marking (`qcore_schemas::taint::TaintMask`).
//!
//! Provider plugins implement [`ContractExtensionPlugin`] to declare
//! domain-specific contract elements (e.g. SIMD alignment cell guardrails,
//! non-local-exit classifications, linear-memory custody rules) without
//! requiring Lean 4 proofs for each extension. Any plugin or element whose
//! `lean_theorem_family` is `None` automatically stamps
//! [`TaintFlag::PluginExtensionNoLeanProof`] (`TAINT[P]`) onto the response
//! diagnostics and evidence assumptions.

use std::collections::BTreeSet;

use qcore_schemas::plugin::{
    PluginDiagnostic, PluginManifest, ProposedVerdict, VerificationRequestV2,
    VerificationResponseV2,
};
use qcore_schemas::taint::TaintMask;

/// One plugin-defined contract extension element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionElementSpec {
    /// Namespaced identifier `<namespace>.<element>` (e.g. `"yyjson.simd_cell_guardrail"`).
    pub name: &'static str,
    /// Human-readable description of what this plugin element checks.
    pub description: &'static str,
    /// Optional Lean 4 theorem family proving soundness of this element.
    /// `None` automatically taints verdicts with `TAINT[P]`
    /// (`plugin_extension_no_lean_proof`).
    pub lean_theorem_family: Option<&'static str>,
}

impl ExtensionElementSpec {
    /// Compute the taint mask required for this element.
    #[must_use]
    pub fn taint(&self) -> TaintMask {
        TaintMask::for_plugin_extension(self.lean_theorem_family)
    }
}

/// Result produced by a [`ContractExtensionPlugin::check`] invocation before
/// taint stamping and response framing.
#[derive(Clone, Debug)]
pub struct ExtensionCheckOutcome {
    pub verdict: ProposedVerdict,
    pub summary: String,
    pub notes: Vec<String>,
    pub discharged: BTreeSet<String>,
}

/// Trait implemented by provider checker plugins that define extensible
/// domain-specific contract elements.
pub trait ContractExtensionPlugin {
    /// Provider crate name (e.g. `"quirin-provider-yyjson"`).
    fn crate_name(&self) -> &'static str;

    /// Provider namespace (e.g. `"yyjson"`).
    fn extension_namespace(&self) -> &'static str;

    /// Plugin-defined contract elements owned by this provider.
    fn elements(&self) -> &'static [ExtensionElementSpec];

    /// Optional Lean 4 theorem family backing this plugin's extension rules.
    /// Defaults to `None` (tainted with `TAINT[P]` — no Lean 4 proof required).
    fn lean_theorem_family(&self) -> Option<&'static str> {
        None
    }

    /// Monotonic taint mask of this plugin (union of plugin-level and all
    /// declared element-level taint masks).
    fn taint_mask(&self) -> TaintMask {
        let mut mask = TaintMask::for_plugin_extension(self.lean_theorem_family());
        for elem in self.elements() {
            mask = mask.join(&elem.taint());
        }
        mask
    }

    /// Verify one evidence-v2 request against this plugin's contracts and
    /// extension elements.
    fn check(
        &self,
        request: &VerificationRequestV2,
        manifest: &PluginManifest,
    ) -> Option<ExtensionCheckOutcome>;
}

/// Execute a [`ContractExtensionPlugin`], frame its evidence-v2 response, and
/// stamp its monotonic [`TaintMask`] onto diagnostics and evidence assumptions.
#[must_use]
pub fn answer<P: ContractExtensionPlugin>(
    plugin: &P,
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    let outcome = plugin.check(request, manifest)?;
    let taint = plugin.taint_mask();
    let mut response = crate::checker::respond_with_user_contract_witness(
        request,
        manifest,
        outcome.verdict,
        &outcome.summary,
        &outcome.discharged,
    );
    response
        .diagnostics
        .extend(outcome.notes.into_iter().map(|message| PluginDiagnostic {
            code: format!("{}.binding", manifest.plugin_id),
            message,
            fact_id: None,
        }));
    if taint.is_tainted() {
        let elem_names: Vec<&str> = plugin.elements().iter().map(|e| e.name).collect();
        response.diagnostics.push(PluginDiagnostic {
            code: format!("{}.taint", manifest.plugin_id),
            message: format!(
                "{}: {taint} (plugin_extensions=[{}])",
                plugin.crate_name(),
                elem_names.join(", ")
            ),
            fact_id: None,
        });
        if let Some(evidence) = response.evidence.as_mut() {
            evidence.assumptions_used.insert("tainted".into(), true);
            for flag in taint.iter() {
                evidence
                    .assumptions_used
                    .insert(format!("taint:{}", flag.name()), true);
            }
        }
    }
    Some(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_schemas::taint::TaintFlag;

    struct DemoPlugin;

    impl ContractExtensionPlugin for DemoPlugin {
        fn crate_name(&self) -> &'static str {
            "quirin-provider-demo"
        }
        fn extension_namespace(&self) -> &'static str {
            "demo"
        }
        fn elements(&self) -> &'static [ExtensionElementSpec] {
            &[ExtensionElementSpec {
                name: "demo.custom_guard",
                description: "Custom plugin contract element without Lean 4 proof",
                lean_theorem_family: None,
            }]
        }
        fn check(
            &self,
            _request: &VerificationRequestV2,
            _manifest: &PluginManifest,
        ) -> Option<ExtensionCheckOutcome> {
            None
        }
    }

    #[test]
    fn unproved_extension_plugin_is_automatically_tainted() {
        let mask = DemoPlugin.taint_mask();
        assert!(mask.is_tainted());
        assert!(mask.contains(TaintFlag::PluginExtensionNoLeanProof));
        assert_eq!(mask.to_string(), "TAINT[P]");
    }
}
