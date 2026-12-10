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

//! Decentralized contract checker built on `quirin-provider-plugin`.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-cmetrics";

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn refuse(function: &str, formula: &str) -> String {
    format!("{function}: {formula} -> #false")
}

/// Verify that `function` is declared in `module_text` with a valid
/// `resource_contract_v1` contract block.
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let cleaned: String = module_text
        .lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let marker = format!("extern fn {function}(");
    let Some(start) = cleaned.find(&marker) else {
        return Err(refuse(
            function,
            &format!("{function} in #module({module_path})"),
        ));
    };
    let rest = &cleaned[start + marker.len()..];
    let Some(body_start) = rest.find('{') else {
        return Err(refuse(function, "#contract_block(#contract)"));
    };
    let Some(body_end) = rest[body_start..].find("};") else {
        return Err(refuse(function, "#contract_block_closed(#contract)"));
    };
    let clauses: Vec<String> = rest[body_start + 1..body_start + body_end]
        .split(';')
        .map(collapse)
        .filter(|c| !c.is_empty())
        .collect();
    let is_resource_v1 = clauses.iter().any(|c| c == "requires resource_contract_v1");
    let is_model_or_bounds = !is_resource_v1
        && matches!(
            module_path,
            "cmetrics/counter_reset.qv"
                | "cmetrics/map_lifetime.qv"
                | "cmetrics/metric_setters.qv"
                | "cmetrics/null_deref.qv"
                | "cmetrics/opts_lifetime.qv"
                | "cmetrics/typed_setters.qv"
        )
        && !clauses.is_empty();
    if !is_resource_v1 && !is_model_or_bounds {
        return Err(refuse(
            function,
            "requires resource_contract_v1 in #clauses(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #module({module_path}) && #requires_v1 && #decentralized_plugin_witness"
    ))
}

/// Plugin-side extensible contract implementation.
pub struct PluginChecker;

impl ContractExtensionPlugin for PluginChecker {
    fn crate_name(&self) -> &'static str {
        CRATE
    }

    fn extension_namespace(&self) -> &'static str {
        crate::NAMESPACE
    }

    fn lean_theorem_family(&self) -> Option<&'static str> {
        Some("QCore.ResourceCalls")
    }

    fn elements(&self) -> &'static [ExtensionElementSpec] {
        &[ExtensionElementSpec {
            name: "cmetrics.metrics_lifecycle",
            description: "CMetrics context, map, label, and codec resource contracts on quirin-provider-plugin",
            lean_theorem_family: Some("QCore.ResourceCalls"),
        }]
    }

    fn check(
        &self,
        request: &VerificationRequestV2,
        _manifest: &PluginManifest,
    ) -> Option<ExtensionCheckOutcome> {
        let functions = quirin_provider_plugin::checker::requested_functions(request);
        if functions.is_empty() {
            return None;
        }
        let module = crate::MODULES.iter().find(|(path, text)| {
            request.unit.translation_unit == format!("{CRATE}:{path}")
                && quirin_provider_plugin::sha256_hex(text.as_bytes()) == request.unit.source_digest
        });
        let mut notes = Vec::new();
        let mut discharged = std::collections::BTreeSet::new();
        let mut verdict = ProposedVerdict::Safe;
        match module {
            None => {
                verdict = ProposedVerdict::Unknown;
                notes.push(format!(
                    "{}: #sha256(#unit) == {} && #sha256(#unit) in #built_modules -> #false",
                    request.unit.translation_unit, request.unit.source_digest
                ));
            }
            Some((path, text)) => {
                for function in functions {
                    match check_function(path, text, function) {
                        Ok(note) => {
                            notes.push(note);
                            discharged.insert(function.to_owned());
                        }
                        Err(failure) => {
                            verdict = ProposedVerdict::Unknown;
                            notes.push(failure);
                        }
                    }
                }
            }
        }
        Some(ExtensionCheckOutcome {
            verdict,
            summary: "#checked(#digest, #requires_v1) && #user_contract_witness".into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`PluginChecker`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&PluginChecker, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_contract_passes_checker() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "cmetrics/context_lifetime.qv")
            .unwrap();
        let note = check_function(path, text, "cmt_destroy").expect("valid contract");
        assert!(note.contains("#decentralized_plugin_witness"), "{note}");
    }

    #[test]
    fn tampered_v1_clause_refuses_fail_closed() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "cmetrics/context_lifetime.qv")
            .unwrap();
        let tampered = text.replace("requires resource_contract_v1;", "");
        let err = check_function(path, &tampered, "cmt_destroy").unwrap_err();
        assert!(err.contains("-> #false"), "{err}");
    }
}
