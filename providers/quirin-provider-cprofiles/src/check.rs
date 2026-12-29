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

//! The CProfiles contract checker built on `quirin-provider-plugin`.
//!
//! Verifies that every bound CProfiles contract matches the audited
//! specification in [`AUDITED`] against Fluent Bit's vendored
//! `lib/cprofiles/src/`.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-cprofiles";

/// One audited CProfiles C API function contract.
#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub ensures: &'static [&'static str],
    pub custody_class: &'static str,
    pub source_ref: &'static str,
}

/// Every CProfiles C API function bound by this crate (8 functions).
pub const AUDITED: &[AuditedFunction] = &[
    AuditedFunction {
        function: "cprof_create",
        params: &[],
        result: "ptr<mut, u8>",
        ensures: &["ensures normal resource_return_owned(nullable)"],
        custody_class: "#cprof_acquire",
        source_ref: "lib/cprofiles/src/cprofiles.c:cprof_create",
    },
    AuditedFunction {
        function: "cprof_destroy",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(cprof, nullable)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_release",
        source_ref: "lib/cprofiles/src/cprofiles.c:cprof_destroy",
    },
    AuditedFunction {
        function: "cprof_encode_msgpack_create",
        params: &["ptr<mut, ptr<mut, u8>>", "ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_on_return(eq, 0, resource_out(result_buffer, nonnull))",
            "ensures normal resource_on_return(ne, 0, resource_borrowed(result_buffer))",
            "ensures normal resource_borrowed(profile)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_encode_out",
        source_ref: "lib/cprofiles/src/cprof_encode_msgpack.c:cprof_encode_msgpack_create",
    },
    AuditedFunction {
        function: "cprof_encode_msgpack_destroy",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(instance, nullable)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_release",
        source_ref: "lib/cprofiles/src/cprof_encode_msgpack.c:cprof_encode_msgpack_destroy",
    },
    AuditedFunction {
        function: "cprof_decode_msgpack_create",
        params: &[
            "ptr<mut, ptr<mut, u8>>",
            "ptr<mut, u8>",
            "usize",
            "ptr<mut, u8>",
        ],
        result: "i32",
        ensures: &[
            "ensures normal resource_on_return(eq, 0, resource_out(result_context, nonnull))",
            "ensures normal resource_on_return(ne, 0, resource_borrowed(result_context))",
            "ensures normal resource_borrowed(in_buf)",
            "ensures normal resource_borrowed(in_size)",
            "ensures normal resource_borrowed(offset)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_decode_out",
        source_ref: "lib/cprofiles/src/cprof_decode_msgpack.c:cprof_decode_msgpack_create",
    },
    AuditedFunction {
        function: "cprof_decode_msgpack_destroy",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(context, nullable)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_release",
        source_ref: "lib/cprofiles/src/cprof_decode_msgpack.c:cprof_decode_msgpack_destroy",
    },
    AuditedFunction {
        function: "cprof_encode_text_create",
        params: &["ptr<mut, ptr<mut, u8>>", "ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_on_return(eq, 0, resource_out(result_buffer, nonnull))",
            "ensures normal resource_on_return(ne, 0, resource_borrowed(result_buffer))",
            "ensures normal resource_borrowed(profile)",
            "ensures normal resource_borrowed(render_mode)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_encode_out",
        source_ref: "lib/cprofiles/src/cprof_encode_text.c:cprof_encode_text_create",
    },
    AuditedFunction {
        function: "cprof_encode_text_destroy",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(instance, nullable)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#cprof_release",
        source_ref: "lib/cprofiles/src/cprof_encode_text.c:cprof_encode_text_destroy",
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

/// Check one CProfiles function declaration against [`AUDITED`] when listed,
/// or verify that it is declared in `module_text` with a valid
/// `resource_contract_v1` contract block.
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let decl = declaration(module_text, function)
        .ok_or_else(|| refuse(function, &format!("{function} in #module({module_path})")))?;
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
    let Some(audited) = AUDITED.iter().find(|entry| entry.function == function) else {
        return Ok(format!(
            "{function}: #module({module_path}) && #requires_v1 && #decentralized_plugin_witness"
        ));
    };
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
    if decl.clauses.len() != ensures.len() + requires.len() {
        return Err(refuse(
            function,
            "quant all #c in #clauses(#contract): #c in #requires(#contract) | #ensures(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && {} && #source_ref == \"{}\"",
        audited.custody_class, audited.source_ref
    ))
}

/// Plugin-side extensible contract implementation for CProfiles.
pub struct CprofilesExtensionPlugin;

impl ContractExtensionPlugin for CprofilesExtensionPlugin {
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
            name: "cprofiles.codec_lifecycle",
            description: "CProfiles context and msgpack/text codec out-slot lifecycle classification",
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
            summary: "#checked(#signature, #ensures, #cprofiles_custody) && #user_contract_witness"
                .into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`CprofilesExtensionPlugin`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&CprofilesExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_audited_cprofiles_contract_passes_its_checker() {
        for entry in AUDITED {
            let (path, text) = crate::MODULES
                .iter()
                .find(|(_, src)| src.contains(&format!("extern fn {}(", entry.function)))
                .unwrap_or_else(|| panic!("missing contract for {}", entry.function));
            let note = check_function(path, text, entry.function)
                .unwrap_or_else(|err| panic!("{} failed: {err}", entry.function));
            assert!(note.contains(entry.custody_class), "{note}");
        }
    }

    #[test]
    fn mutated_clause_refuses_fail_closed() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "cprofiles/cprofiles.qv")
            .unwrap();
        let tampered = text.replace(
            "ensures normal resource_released(cprof, nullable);",
            "ensures normal resource_borrowed(cprof);",
        );
        let err = check_function(path, &tampered, "cprof_destroy").unwrap_err();
        assert!(err.contains("-> #false"), "{err}");
    }
}
