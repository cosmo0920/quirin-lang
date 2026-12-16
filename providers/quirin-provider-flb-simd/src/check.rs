// SPDX-License-Identifier: Apache-2.0

//! Contract checker for `quirin-provider-flb-simd` (`flb_simd.h`).

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

pub const CRATE: &str = "quirin-provider-flb-simd";

#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub ensures: &'static [&'static str],
    pub source_ref: &'static str,
}

pub const AUDITED: &[AuditedFunction] = &[
    AuditedFunction {
        function: "flb_vector8_load",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(v)",
            "ensures normal resource_written(v)",
            "ensures normal resource_borrowed(s)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_load",
    },
    AuditedFunction {
        function: "flb_vector8_has_zero",
        params: &["simd_vec"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(v)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_has_zero",
    },
    AuditedFunction {
        function: "flb_vector8_ssub",
        params: &["simd_vec", "simd_vec"],
        result: "simd_vec",
        ensures: &[
            "ensures normal resource_borrowed(v1)",
            "ensures normal resource_borrowed(v2)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_ssub",
    },
    AuditedFunction {
        function: "flb_vector8_eq",
        params: &["simd_vec", "simd_vec"],
        result: "simd_vec",
        ensures: &[
            "ensures normal resource_borrowed(v1)",
            "ensures normal resource_borrowed(v2)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_eq",
    },
    AuditedFunction {
        function: "flb_vector32_eq",
        params: &["simd_vec", "simd_vec"],
        result: "simd_vec",
        ensures: &[
            "ensures normal resource_borrowed(v1)",
            "ensures normal resource_borrowed(v2)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector32_eq",
    },
    AuditedFunction {
        function: "flb_vector8_broadcast",
        params: &["u8"],
        result: "simd_vec",
        ensures: &[
            "ensures normal resource_borrowed(c)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_broadcast",
    },
    AuditedFunction {
        function: "flb_vector8_is_highbit_set",
        params: &["simd_vec"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(v)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_is_highbit_set",
    },
    AuditedFunction {
        function: "flb_vector8_has",
        params: &["simd_vec", "u8"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(v)",
            "ensures normal resource_borrowed(c)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_has",
    },
    AuditedFunction {
        function: "flb_vector8_has_le",
        params: &["simd_vec", "u8"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(v)",
            "ensures normal resource_borrowed(c)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "include/fluent-bit/flb_simd.h:flb_vector8_has_le",
    },
    AuditedFunction {
        function: "flb_simd_info",
        params: &[],
        result: "ptr<mut, u8>",
        ensures: &["ensures normal resource_return_none()"],
        source_ref: "include/fluent-bit/flb_simd.h:flb_simd_info",
    },
];

struct Declaration {
    parameters: Vec<(String, String)>,
    result: String,
    clauses: Vec<String>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_top_level(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            c if c == sep && depth == 0 => {
                parts.push(&text[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn declaration(source: &str, function: &str) -> Option<Declaration> {
    let cleaned: String = source
        .lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let marker = format!("extern fn {function}(");
    let start = cleaned.find(&marker)?;
    let rest = &cleaned[start + marker.len()..];
    let close = rest.find(')')?;
    let param_str = rest[..close].trim();
    let parameters = if param_str.is_empty() {
        Vec::new()
    } else {
        split_top_level(param_str, ',')
            .into_iter()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (name, ty) = p.split_once(':')?;
                Some((name.trim().to_owned(), collapse(ty)))
            })
            .collect::<Option<Vec<_>>>()?
    };
    let after = &rest[close + 1..];
    let result = collapse(after.split_once("->")?.1.split("contract").next()?);
    let body_start = after.find('{')?;
    let body_end = after.find("};")?;
    let clauses = after[body_start + 1..body_end]
        .split(';')
        .map(collapse)
        .filter(|c| !c.is_empty())
        .collect();
    Some(Declaration {
        parameters,
        result,
        clauses,
    })
}

fn refuse(function: &str, formula: &str) -> String {
    format!("{function}: {formula} -> #false")
}

pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let audited = AUDITED
        .iter()
        .find(|entry| entry.function == function)
        .ok_or_else(|| refuse(function, &format!("{function} in #audited_flb_simd")))?;
    let decl = declaration(module_text, function)
        .ok_or_else(|| refuse(function, &format!("{function} in #module({module_path})")))?;
    let param_tys: Vec<&str> = decl.parameters.iter().map(|(_, ty)| ty.as_str()).collect();
    if param_tys != audited.params || decl.result != audited.result {
        return Err(refuse(
            function,
            &format!(
                "#signature(#contract) == ({}) -> {} && #signature(#audited) == ({}) -> {} && #signature(#contract) == #signature(#audited)",
                param_tys.join(", "),
                decl.result,
                audited.params.join(", "),
                audited.result
            ),
        ));
    }
    let requires: Vec<&str> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("requires "))
        .map(String::as_str)
        .collect();
    if requires != ["requires resource_contract_v1"] {
        return Err(refuse(
            function,
            &format!(
                "#requires(#contract) == {{{}}} && #requires(#contract) == {{requires resource_contract_v1}}",
                requires.join("; ")
            ),
        ));
    }
    let mut ensures: Vec<String> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("ensures "))
        .cloned()
        .collect();
    ensures.sort();
    let mut wanted: Vec<String> = audited.ensures.iter().map(|c| collapse(c)).collect();
    wanted.sort();
    if ensures != wanted {
        return Err(refuse(
            function,
            &format!(
                "#ensures(#contract) == {{{}}} && #ensures(#audited) == {{{}}} && #ensures(#contract) == #ensures(#audited)",
                ensures.join("; "),
                wanted.join("; ")
            ),
        ));
    }
    let quants: Vec<&str> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("quant "))
        .map(String::as_str)
        .collect();
    let expected_quants: &[&str] = if audited.function == "flb_simd_info" {
        &[]
    } else {
        &["quant #align 16 multiple"]
    };
    if quants != expected_quants {
        return Err(refuse(
            function,
            &format!(
                "#quant(#contract) == {{{}}} && #quant(#audited) == {{{}}} && #quant(#contract) == #quant(#audited)",
                quants.join("; "),
                expected_quants.join("; ")
            ),
        ));
    }
    if decl.clauses.len() != ensures.len() + requires.len() + quants.len() {
        return Err(refuse(
            function,
            "quant all #c in #clauses(#contract): #c in #requires(#contract) | #ensures(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && #simd_scalar_lane && #source_ref == \"{}\"",
        audited.source_ref
    ))
}

pub struct FlbSimdExtensionPlugin;

impl ContractExtensionPlugin for FlbSimdExtensionPlugin {
    fn crate_name(&self) -> &'static str {
        CRATE
    }

    fn extension_namespace(&self) -> &'static str {
        crate::NAMESPACE
    }

    fn lean_theorem_family(&self) -> Option<&'static str> {
        Some("QCore.SimdVectorValue")
    }

    fn elements(&self) -> &'static [ExtensionElementSpec] {
        &[ExtensionElementSpec {
            name: "flb_simd.scalar_lane_vector",
            description: "Scalar-lane SIMD vector helpers (flb_simd.h) carrying zero resource handles",
            lean_theorem_family: Some("QCore.SimdVectorValue"),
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
            summary: "#checked(#signature, #ensures, #simd_scalar_lane) && #user_contract_witness"
                .into(),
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
    quirin_provider_plugin::extension::answer(&FlbSimdExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_audited_flb_simd_contract_passes_its_checker() {
        let (path, text) = crate::MODULES[0];
        for entry in AUDITED {
            let note = check_function(path, text, entry.function)
                .unwrap_or_else(|e| panic!("{}: {e}", entry.function));
            assert!(note.contains(entry.function));
        }
    }

    #[test]
    fn mutated_clause_refuses_fail_closed() {
        let (path, text) = crate::MODULES[0];
        let mutated = text.replace(
            "ensures normal resource_return_none();",
            "ensures normal resource_return_owned(nullable);",
        );
        assert!(check_function(path, &mutated, "flb_vector8_broadcast").is_err());
    }
}
