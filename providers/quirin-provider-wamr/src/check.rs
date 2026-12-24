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

//! The WAMR 2.4.1 contract checker built on `quirin-provider-plugin`.
//!
//! Verifies that every bound WAMR contract matches the audited specification
//! in [`AUDITED`] against Fluent Bit's vendored
//! `lib/wasm-micro-runtime-WAMR-2.4.1/core/iwasm/`.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-wamr";

/// One audited WAMR 2.4.1 C API function contract.
#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub ensures: &'static [&'static str],
    pub custody_class: &'static str,
    pub source_ref: &'static str,
}

/// The audited `quant` clauses, by function. `bh_read_file_to_buffer` stores
/// `*ret_size` before its only non-null return (`core/shared/utils/uncommon/bh_read_file.c`).
const AUDITED_QUANT: &[(&str, &str)] = &[(
    "bh_read_file_to_buffer",
    "quant #depends_on when ret != null ensures initialized(#ret_size)",
)];

/// Every WAMR 2.4.1 C API function bound by this crate (27 functions).
pub const AUDITED: &[AuditedFunction] = &[
    // --- wamr/runtime.qv (11 functions) ---
    AuditedFunction {
        function: "bh_read_file_to_buffer",
        params: &["ptr<const, u8>", "ptr<mut, u8>"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(filename)",
            "ensures normal resource_borrowed(ret_size)",
            "ensures normal resource_return_owned(nullable)",
        ],
        custody_class: "#host_heap_acquire",
        source_ref: "core/shared/utils/uncommon/bh_read_file.c:bh_read_file_to_buffer",
    },
    AuditedFunction {
        function: "get_package_type",
        params: &["ptr<const, u8>", "u32"],
        result: "u32",
        ensures: &[
            "ensures normal resource_borrowed(buf)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:get_package_type",
    },
    AuditedFunction {
        function: "wasm_runtime_full_init",
        params: &["ptr<mut, u8>"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(init_args)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#runtime_lifecycle",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_full_init",
    },
    AuditedFunction {
        function: "wasm_runtime_malloc",
        params: &["u32"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_return_owned(nullable)",
        ],
        custody_class: "#host_heap_acquire",
        source_ref: "core/iwasm/common/wasm_memory.c:wasm_runtime_malloc",
    },
    AuditedFunction {
        function: "wasm_runtime_free",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(ptr, nullable)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#host_heap_release",
        source_ref: "core/iwasm/common/wasm_memory.c:wasm_runtime_free",
    },
    AuditedFunction {
        function: "wasm_runtime_destroy",
        params: &[],
        result: "unit",
        ensures: &["ensures normal resource_return_none()"],
        custody_class: "#runtime_lifecycle",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_destroy",
    },
    AuditedFunction {
        function: "wasm_runtime_load",
        params: &["ptr<mut, u8>", "u32", "ptr<mut, u8>", "u32"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(buf)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_borrowed(error_buf)",
            "ensures normal resource_borrowed(error_buf_size)",
            "ensures normal resource_return_owned(nullable)",
        ],
        custody_class: "#module_acquire",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_load",
    },
    AuditedFunction {
        function: "wasm_runtime_unload",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(module, nonnull)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#module_release",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_unload",
    },
    AuditedFunction {
        function: "wasm_runtime_set_wasi_args_ex",
        params: &[
            "ptr<mut, u8>",
            "ptr<mut, ptr<const, u8>>",
            "u32",
            "ptr<mut, ptr<const, u8>>",
            "u32",
            "ptr<mut, ptr<const, u8>>",
            "u32",
            "ptr<mut, ptr<mut, u8>>",
            "i32",
            "i64",
            "i64",
            "i64",
        ],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(module)",
            "ensures normal resource_borrowed(dir_list)",
            "ensures normal resource_borrowed(dir_count)",
            "ensures normal resource_borrowed(map_dir_list)",
            "ensures normal resource_borrowed(map_dir_count)",
            "ensures normal resource_borrowed(env)",
            "ensures normal resource_borrowed(env_count)",
            "ensures normal resource_borrowed(argv)",
            "ensures normal resource_borrowed(argc)",
            "ensures normal resource_borrowed(stdinfd)",
            "ensures normal resource_borrowed(stdoutfd)",
            "ensures normal resource_borrowed(stderrfd)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_set_wasi_args_ex",
    },
    AuditedFunction {
        function: "wasm_runtime_instantiate",
        params: &["ptr<mut, u8>", "u32", "u32", "ptr<mut, u8>", "u32"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(module)",
            "ensures normal resource_borrowed(default_stack_size)",
            "ensures normal resource_borrowed(host_managed_heap_size)",
            "ensures normal resource_borrowed(error_buf)",
            "ensures normal resource_borrowed(error_buf_size)",
            "ensures normal resource_return_owned(nullable)",
        ],
        custody_class: "#instance_acquire",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_instantiate",
    },
    AuditedFunction {
        function: "wasm_runtime_deinstantiate",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(module_inst, nonnull)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#instance_release",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_deinstantiate",
    },
    AuditedFunction {
        function: "wasm_runtime_create_exec_env",
        params: &["ptr<mut, u8>", "u32"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_borrowed(stack_size)",
            "ensures normal resource_return_owned(nullable)",
        ],
        custody_class: "#exec_env_acquire",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_create_exec_env",
    },
    AuditedFunction {
        function: "wasm_runtime_destroy_exec_env",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(exec_env, nonnull)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#exec_env_release",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_destroy_exec_env",
    },
    // --- wamr/exec.qv (10 functions) ---
    AuditedFunction {
        function: "wasm_runtime_lookup_function",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(name)",
            "ensures normal resource_return_interior(module_inst, nullable)",
        ],
        custody_class: "#interior_view",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_lookup_function",
    },
    AuditedFunction {
        function: "wasm_func_get_param_count",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "u32",
        ensures: &[
            "ensures normal resource_borrowed(func_inst)",
            "ensures normal resource_confined_writes(func_inst)",
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_func_get_param_count",
    },
    AuditedFunction {
        function: "wasm_func_get_param_types",
        params: &["ptr<mut, u8>", "ptr<mut, u8>", "ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(func_inst)",
            "ensures normal resource_confined_writes(func_inst)",
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(param_types)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_func_get_param_types",
    },
    AuditedFunction {
        function: "wasm_func_get_result_count",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "u32",
        ensures: &[
            "ensures normal resource_borrowed(func_inst)",
            "ensures normal resource_confined_writes(func_inst)",
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_func_get_result_count",
    },
    AuditedFunction {
        function: "wasm_func_get_result_types",
        params: &["ptr<mut, u8>", "ptr<mut, u8>", "ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(func_inst)",
            "ensures normal resource_confined_writes(func_inst)",
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(result_types)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_func_get_result_types",
    },
    AuditedFunction {
        function: "wasm_runtime_call_wasm",
        params: &["ptr<mut, u8>", "ptr<mut, u8>", "u32", "ptr<mut, u8>"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(exec_env)",
            "ensures normal resource_borrowed(function)",
            "ensures normal resource_borrowed(argc)",
            "ensures normal resource_borrowed(argv)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#guest_exec",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_call_wasm",
    },
    AuditedFunction {
        function: "wasm_runtime_call_wasm_a",
        params: &[
            "ptr<mut, u8>",
            "ptr<mut, u8>",
            "u32",
            "ptr<mut, u8>",
            "u32",
            "ptr<mut, u8>",
        ],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(exec_env)",
            "ensures normal resource_confined_writes(exec_env)",
            "ensures normal resource_borrowed(function)",
            "ensures normal resource_confined_writes(function)",
            "ensures normal resource_borrowed(num_results)",
            "ensures normal resource_borrowed(results)",
            "ensures normal resource_confined_writes(results)",
            "ensures normal resource_borrowed(num_args)",
            "ensures normal resource_borrowed(args)",
            "ensures normal resource_confined_writes(args)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#guest_exec",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_call_wasm_a",
    },
    AuditedFunction {
        function: "wasm_application_execute_main",
        params: &["ptr<mut, u8>", "i32", "ptr<mut, ptr<mut, u8>>"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_borrowed(argc)",
            "ensures normal resource_borrowed(argv)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#guest_exec",
        source_ref: "core/iwasm/common/wasm_application.c:wasm_application_execute_main",
    },
    AuditedFunction {
        function: "wasm_runtime_get_exception",
        params: &["ptr<mut, u8>"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_return_interior(module_inst, nullable)",
        ],
        custody_class: "#interior_view",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_get_exception",
    },
    AuditedFunction {
        function: "wasm_runtime_clear_exception",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#borrow_only",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_clear_exception",
    },
    // --- wamr/memory.qv (6 functions) ---
    AuditedFunction {
        function: "wasm_runtime_module_malloc",
        params: &["ptr<mut, u8>", "u64", "ptr<mut, ptr<mut, u8>>"],
        result: "u64",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_borrowed(p_native_addr)",
            "ensures normal resource_confined_writes(p_native_addr)",
            "ensures normal resource_out_derived_nonnull_on_return(p_native_addr, module_inst, nullable, ne, 0)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#linear_mem_alloc",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_module_malloc",
    },
    AuditedFunction {
        function: "wasm_runtime_module_dup_data",
        params: &["ptr<mut, u8>", "ptr<const, u8>", "u64"],
        result: "u64",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_borrowed(src)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#linear_mem_alloc",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_module_dup_data",
    },
    AuditedFunction {
        function: "wasm_runtime_module_free",
        params: &["ptr<mut, u8>", "u64"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(ptr)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#linear_mem_free",
        source_ref: "core/iwasm/common/wasm_runtime_common.c:wasm_runtime_module_free",
    },
    AuditedFunction {
        function: "wasm_runtime_validate_app_addr",
        params: &["ptr<mut, u8>", "u64", "u64"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(app_offset)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#linear_mem_validate",
        source_ref: "core/iwasm/common/wasm_memory.c:wasm_runtime_validate_app_addr",
    },
    AuditedFunction {
        function: "wasm_runtime_validate_app_str_addr",
        params: &["ptr<mut, u8>", "u64"],
        result: "bool",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_borrowed(app_str_offset)",
            "ensures normal resource_return_none()",
        ],
        custody_class: "#linear_mem_validate",
        source_ref: "core/iwasm/common/wasm_memory.c:wasm_runtime_validate_app_str_addr",
    },
    AuditedFunction {
        function: "wasm_runtime_addr_app_to_native",
        params: &["ptr<mut, u8>", "u64"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(module_inst)",
            "ensures normal resource_confined_writes(module_inst)",
            "ensures normal resource_borrowed(app_offset)",
            "ensures normal resource_return_interior(module_inst, nullable)",
        ],
        custody_class: "#interior_view",
        source_ref: "core/iwasm/common/wasm_memory.c:wasm_runtime_addr_app_to_native",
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

/// Check one WAMR function declaration against [`AUDITED`].
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let audited = AUDITED
        .iter()
        .find(|entry| entry.function == function)
        .ok_or_else(|| refuse(function, &format!("{function} in #audited_wamr")))?;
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
    let quant: Vec<&str> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("quant "))
        .map(String::as_str)
        .collect();
    let audited_quant: Vec<&str> = AUDITED_QUANT
        .iter()
        .filter(|(name, _)| *name == function)
        .map(|(_, clause)| *clause)
        .collect();
    if quant != audited_quant || decl.clauses.len() != ensures.len() + requires.len() + quant.len()
    {
        return Err(refuse(
            function,
            "quant all #c in #clauses(#contract): #c in #requires(#contract) | #ensures(#contract) | #quant(#audited)",
        ));
    }
    Ok(format!(
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && {} && #source_ref == \"{}\"",
        audited.custody_class, audited.source_ref
    ))
}

/// Plugin-side extensible contract implementation for WAMR 2.4.1.
pub struct WamrExtensionPlugin;

impl ContractExtensionPlugin for WamrExtensionPlugin {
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
            name: "wamr.linear_memory_custody",
            description: "WAMR guest linear-memory interior view and host lifecycle classification",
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
            summary: "#checked(#signature, #ensures, #wamr_custody) && #user_contract_witness"
                .into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`WamrExtensionPlugin`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&WamrExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_audited_wamr_contract_passes_its_checker() {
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
    fn only_the_audited_quant_clause_is_accepted() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "wamr/runtime.qv")
            .unwrap();
        let clause = format!("    {};\n", AUDITED_QUANT[0].1);
        assert!(text.contains(&clause));
        let missing = text.replace(&clause, "");
        let unconditional = text.replace(" when ret != null", "");
        let twice = text.replace(&clause, &format!("{clause}{clause}"));
        for changed in [missing, unconditional, twice] {
            assert!(check_function(path, &changed, "bh_read_file_to_buffer").is_err());
        }
    }

    #[test]
    fn mutated_clause_refuses_fail_closed() {
        let (path, text) = crate::MODULES
            .iter()
            .find(|(p, _)| *p == "wamr/runtime.qv")
            .unwrap();
        let tampered = text.replace(
            "ensures normal resource_released(module, nonnull);",
            "ensures normal resource_borrowed(module);",
        );
        let err = check_function(path, &tampered, "wasm_runtime_unload").unwrap_err();
        assert!(err.contains("-> #false"), "{err}");
    }
}
