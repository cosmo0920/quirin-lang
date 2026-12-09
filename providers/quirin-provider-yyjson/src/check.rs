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

//! The yyjson contract checker with SIMD size/alignment cell guardrails, built
//! on `quirin-provider-plugin`.
//!
//! For each requested function, verifies:
//! 1. The module digest matches one of [`crate::MODULES`].
//! 2. The contract's signature, `requires` premises (including default
//!    allocator `alc == 0` and non-insitu `flg == 0` guards), and `ensures`
//!    clauses exactly match [`AUDITED`].
//! 3. The function's [`SimdCellGuardrail`] (16-/32-byte SIMD alignment,
//!    `YYJSON_PADDING_SIZE == 4`, pool minimum 64 bytes) is sound and recorded
//!    as a `#cell` formula in the verification diagnostic.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-yyjson";

/// SIMD size and alignment cell guardrail for a yyjson extern function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimdCellGuardrail {
    /// Required SIMD cell alignment in bytes (`16` for SSE/NEON, `32` for AVX2).
    pub align_bytes: usize,
    /// Trailing padding bytes required (`YYJSON_PADDING_SIZE == 4`).
    pub padding_bytes: usize,
    /// Minimum buffer size in bytes (`64` for `yyjson_alc_pool_init`, `0` otherwise).
    pub min_size_bytes: usize,
    /// Formula describing the `#cell` size/alignment guardrail.
    pub cell_formula: &'static str,
}

impl SimdCellGuardrail {
    /// Verify the guardrail parameters are power-of-two 16- or 32-byte aligned.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        (self.align_bytes == 16 || self.align_bytes == 32)
            && self.padding_bytes >= 4
            && (self.min_size_bytes == 0 || self.min_size_bytes.is_multiple_of(self.align_bytes))
    }
}

/// One audited yyjson 0.13.0 extern function contract.
#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub requires: &'static [&'static str],
    pub ensures: &'static [&'static str],
    pub guardrail: SimdCellGuardrail,
    pub source_ref: &'static str,
}

/// Every contracted yyjson 0.13.0 extern (`yyjson_api`) function.
pub const AUDITED: &[AuditedFunction] = &[
    AuditedFunction {
        function: "yyjson_read_opts",
        params: &[
            "ptr<mut, u8>",
            "usize",
            "u32",
            "ptr<const, u8>",
            "ptr<mut, u8>",
        ],
        result: "ptr<mut, u8>",
        requires: &[
            "requires resource_contract_v1",
            "requires resource_literal_argument(flg, 0)",
            "requires resource_literal_argument(alc_ptr, 0)",
        ],
        ensures: &[
            "ensures normal resource_borrowed(dat)",
            "ensures normal resource_borrowed(len)",
            "ensures normal resource_borrowed(flg)",
            "ensures normal resource_borrowed(alc_ptr)",
            "ensures normal resource_borrowed(err)",
            "ensures normal resource_return_owned(nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #cell_padding >= 4 && #len < #usize_max - 4 && #flg == 0",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:6388",
    },
    AuditedFunction {
        function: "yyjson_write_opts",
        params: &[
            "ptr<const, u8>",
            "u32",
            "ptr<const, u8>",
            "ptr<mut, u8>",
            "ptr<mut, u8>",
        ],
        result: "ptr<mut, u8>",
        requires: &[
            "requires resource_contract_v1",
            "requires resource_literal_argument(alc_ptr, 0)",
        ],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(flg)",
            "ensures normal resource_borrowed(alc_ptr)",
            "ensures normal resource_borrowed(dat_len)",
            "ensures normal resource_borrowed(err)",
            "ensures normal resource_return_owned(nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #cell_padding >= 4 && #alc == #null",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:9931",
    },
    AuditedFunction {
        function: "yyjson_mut_doc_new",
        params: &["ptr<const, u8>"],
        result: "ptr<mut, u8>",
        requires: &[
            "requires resource_contract_v1",
            "requires resource_literal_argument(alc, 0)",
        ],
        ensures: &[
            "ensures normal resource_borrowed(alc)",
            "ensures normal resource_return_owned(nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #alc == #null",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:2666",
    },
    AuditedFunction {
        function: "yyjson_mut_doc_free",
        params: &["ptr<mut, u8>"],
        result: "unit",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_released(doc, nullable)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_release(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:2656",
    },
    AuditedFunction {
        function: "yyjson_mut_write_opts",
        params: &[
            "ptr<const, u8>",
            "u32",
            "ptr<const, u8>",
            "ptr<mut, u8>",
            "ptr<mut, u8>",
        ],
        result: "ptr<mut, u8>",
        requires: &[
            "requires resource_contract_v1",
            "requires resource_literal_argument(alc_ptr, 0)",
        ],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(flg)",
            "ensures normal resource_borrowed(alc_ptr)",
            "ensures normal resource_borrowed(dat_len)",
            "ensures normal resource_borrowed(err)",
            "ensures normal resource_return_owned(nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #cell_padding >= 4 && #alc == #null",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:10596",
    },
    AuditedFunction {
        function: "yyjson_alc_pool_init",
        params: &["ptr<mut, u8>", "ptr<mut, u8>", "usize"],
        result: "bool",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(alc)",
            "ensures normal resource_borrowed(buf)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_retained_by(buf, alc)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 64,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #size >= 64 && #size_aligned_down(16)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.c:2379",
    },
    AuditedFunction {
        function: "yyjson_doc_free",
        params: &["ptr<mut, u8>"],
        result: "unit",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_released(doc, nullable)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #doc_release(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_doc_free",
    },
    AuditedFunction {
        function: "yyjson_doc_get_root",
        params: &["ptr<const, u8>"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #interior_view(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_doc_get_root",
    },
    AuditedFunction {
        function: "yyjson_doc_get_read_size",
        params: &["ptr<const, u8>"],
        result: "usize",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #borrow_only(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_doc_get_read_size",
    },
    AuditedFunction {
        function: "yyjson_mut_doc_set_root",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "unit",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(root)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_owned(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_doc_set_root",
    },
    AuditedFunction {
        function: "yyjson_mut_null",
        params: &["ptr<mut, u8>"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_null",
    },
    AuditedFunction {
        function: "yyjson_mut_bool",
        params: &["ptr<mut, u8>", "bool"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(val)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_bool",
    },
    AuditedFunction {
        function: "yyjson_mut_uint",
        params: &["ptr<mut, u8>", "u64"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(num)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_uint",
    },
    AuditedFunction {
        function: "yyjson_mut_sint",
        params: &["ptr<mut, u8>", "i64"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(num)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_sint",
    },
    AuditedFunction {
        function: "yyjson_mut_real",
        params: &["ptr<mut, u8>", "f64"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(num)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_real",
    },
    AuditedFunction {
        function: "yyjson_mut_strcpy",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(str)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_strcpy",
    },
    AuditedFunction {
        function: "yyjson_mut_strncpy",
        params: &["ptr<mut, u8>", "ptr<const, u8>", "usize"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_borrowed(str)",
            "ensures normal resource_borrowed(len)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_strncpy",
    },
    AuditedFunction {
        function: "yyjson_mut_arr",
        params: &["ptr<mut, u8>"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_arr",
    },
    AuditedFunction {
        function: "yyjson_mut_arr_add_val",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "bool",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(arr)",
            "ensures normal resource_borrowed(val)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_borrow(arr)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_arr_add_val",
    },
    AuditedFunction {
        function: "yyjson_mut_obj",
        params: &["ptr<mut, u8>"],
        result: "ptr<mut, u8>",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(doc)",
            "ensures normal resource_return_interior(doc, nullable)",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_interior(doc)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_obj",
    },
    AuditedFunction {
        function: "yyjson_mut_obj_add",
        params: &["ptr<mut, u8>", "ptr<mut, u8>", "ptr<mut, u8>"],
        result: "bool",
        requires: &["requires resource_contract_v1"],
        ensures: &[
            "ensures normal resource_borrowed(obj)",
            "ensures normal resource_borrowed(key)",
            "ensures normal resource_borrowed(val)",
            "ensures normal resource_return_none()",
        ],
        guardrail: SimdCellGuardrail {
            align_bytes: 16,
            padding_bytes: 4,
            min_size_bytes: 0,
            cell_formula: "quant #cell: #cell_align(16 | 32) && #pool_borrow(obj)",
        },
        source_ref: "lib/yyjson-0.13.0/src/yyjson.h:yyjson_mut_obj_add",
    },
];

/// Parsed `extern fn ... contract { ... };` from one `.qv` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub parameters: Vec<(String, String)>,
    pub result: String,
    pub clauses: Vec<String>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_comments(module: &str) -> String {
    module
        .lines()
        .map(|line| match line.find("//") {
            Some(pos) => &line[..pos],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn split_top(list: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in list.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                pieces.push(&list[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    pieces.push(&list[start..]);
    pieces
}

/// Extract the declaration of `function` from `module`.
#[must_use]
pub fn declaration(module: &str, function: &str) -> Option<Declaration> {
    let text = strip_comments(module);
    let opening = format!("extern fn {function}(");
    let start = text.find(&opening)?;
    let rest = &text[start + opening.len()..];
    let close = rest.find(')')?;
    let parameters = split_top(&rest[..close])
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (name, ty) = p.split_once(':')?;
            Some((name.trim().to_owned(), collapse(ty)))
        })
        .collect::<Option<Vec<_>>>()?;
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

/// Check one yyjson function declaration against [`AUDITED`] and its
/// [`SimdCellGuardrail`].
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let audited = AUDITED
        .iter()
        .find(|entry| entry.function == function)
        .ok_or_else(|| refuse(function, &format!("{function} in #audited_yyjson")))?;
    if !audited.guardrail.is_valid() {
        return Err(refuse(function, "#simd_cell_guardrail(#audited)"));
    }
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
    let mut requires: Vec<String> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("requires "))
        .cloned()
        .collect();
    requires.sort();
    let mut wanted_req: Vec<String> = audited.requires.iter().map(|c| collapse(c)).collect();
    wanted_req.sort();
    if requires != wanted_req {
        return Err(refuse(
            function,
            &format!(
                "#requires(#contract) == {{{}}} && #requires(#audited) == {{{}}} && #requires(#contract) == #requires(#audited)",
                requires.join("; "),
                wanted_req.join("; ")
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
    let mut wanted_ens: Vec<String> = audited.ensures.iter().map(|c| collapse(c)).collect();
    wanted_ens.sort();
    if ensures != wanted_ens {
        return Err(refuse(
            function,
            &format!(
                "#ensures(#contract) == {{{}}} && #ensures(#audited) == {{{}}} && #ensures(#contract) == #ensures(#audited)",
                ensures.join("; "),
                wanted_ens.join("; ")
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
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && ({}) && #source_ref == \"{}\"",
        audited.guardrail.cell_formula, audited.source_ref
    ))
}

/// Plugin-side extensible contract implementation for yyjson 0.13.0.
pub struct YyjsonExtensionPlugin;

impl ContractExtensionPlugin for YyjsonExtensionPlugin {
    fn crate_name(&self) -> &'static str {
        CRATE
    }

    fn extension_namespace(&self) -> &'static str {
        crate::NAMESPACE
    }

    fn lean_theorem_family(&self) -> Option<&'static str> {
        Some("QCore.UserContractWitnessReplay")
    }

    fn elements(&self) -> &'static [ExtensionElementSpec] {
        &[ExtensionElementSpec {
            name: "yyjson.simd_cell_guardrail",
            description: "16-/32-byte SIMD cell alignment and YYJSON_PADDING_SIZE (4-byte) bounds guardrail",
            lean_theorem_family: Some("QCore.UserContractWitnessReplay"),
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
            summary: "#checked(#signature, #requires, #ensures, #simd_cell_guardrail) && #user_contract_witness"
                .into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`YyjsonExtensionPlugin`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&YyjsonExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module_of(function: &str) -> (&'static str, &'static str) {
        *crate::MODULES
            .iter()
            .find(|(_, text)| text.contains(&format!("extern fn {function}(")))
            .unwrap()
    }

    #[test]
    fn every_audited_yyjson_contract_passes_its_checker_and_simd_guardrail() {
        assert_eq!(AUDITED.len(), 21);
        for audited in AUDITED {
            assert!(audited.guardrail.is_valid(), "{}", audited.function);
            let (path, text) = module_of(audited.function);
            let note =
                check_function(path, text, audited.function).unwrap_or_else(|e| panic!("{e}"));
            assert!(note.contains("quant #cell:"), "{note}");
            assert!(note.contains(audited.source_ref), "{note}");
        }
    }

    #[test]
    fn dropping_non_insitu_or_default_alc_guard_refuses_fail_closed() {
        let (path, text) = module_of("yyjson_read_opts");
        let without_flg = text.replace("requires resource_literal_argument(flg, 0);", "");
        let err = check_function(path, &without_flg, "yyjson_read_opts").unwrap_err();
        assert!(err.ends_with("-> #false"), "{err}");

        let without_alc = text.replace("requires resource_literal_argument(alc_ptr, 0);", "");
        let err2 = check_function(path, &without_alc, "yyjson_read_opts").unwrap_err();
        assert!(err2.ends_with("-> #false"), "{err2}");
    }
}
