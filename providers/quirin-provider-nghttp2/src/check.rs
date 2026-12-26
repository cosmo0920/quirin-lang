// SPDX-License-Identifier: Apache-2.0

//! Decentralized contract checker for `quirin-provider-nghttp2` built on `quirin-provider-plugin`.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

pub const CRATE: &str = "quirin-provider-nghttp2";

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn refuse(function: &str, formula: &str) -> String {
    format!("{function}: {formula} -> #false")
}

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
    let valid_selector = clauses
        .iter()
        .any(|c| c == "requires resource_contract_v1" || c == "requires array_bounds_contract_v1");
    if !valid_selector {
        return Err(refuse(
            function,
            "requires resource_contract_v1 || array_bounds_contract_v1 in #clauses(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #module({module_path}) && #requires_v1 && #decentralized_plugin_witness"
    ))
}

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
            name: "nghttp2.contracts",
            description: "Quirin resource-custody contract plugin for nghttp2 (HTTP/2 session and callbacks)",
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
            .find(|(p, _)| *p == "nghttp2/session.qv")
            .unwrap();
        let note = check_function(path, text, "nghttp2_session_del").expect("valid contract");
        assert!(note.contains("#decentralized_plugin_witness"), "{note}");
    }

    #[test]
    fn tampered_v1_clause_refuses_fail_closed() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "nghttp2/session.qv")
            .unwrap();
        let tampered = text.replace("requires resource_contract_v1;", "");
        let err = check_function(path, &tampered, "nghttp2_session_del").unwrap_err();
        assert!(err.contains("-> #false"), "{err}");
    }
}
