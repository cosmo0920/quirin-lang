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

//! Array-bounds refinement contract loader (`c.array.refinement.v1`).
//!
//! Parses `quant #bounds ...;` and `quant #bounds { ... };` clauses inside
//! `extern fn ... contract { ... };` declarations, composing custody with
//! array-size refinement types:
//!
//! - `quant #bounds extent #PTR == #LEN;` / `extent #PTR >= #LEN;`
//! - `quant #bounds capacity #PTR == #CAP;`
//! - `quant #bounds initialized #PTR, #LEN;`
//! - `quant #bounds ret_range LO..HI;`
//! - `quant #bounds ret_le #LEN;` / `ret_lt #LEN;`
//! - `quant #bounds out_le #OUT, #LEN;`
//! - `quant #bounds realloc_extent #PTR, #NEW_LEN;`
//! - `quant #bounds slice_of #BASE, #OFF, #LEN;`
//!
//! Activated automatically when any loaded contract file carries
//! `#import std.contract.bounds;` or when `--array-bounds` is passed on
//! `quirin-audit`.
//!
//! Fail-closed: malformed `quant #bounds` syntax, unknown formal-parameter
//! references, or conflicting duplicate declarations return `Err`.

use std::collections::BTreeMap;

use qcore_frontend::frontend::{DeclarationKind, SourceContractClauseKind, parse_source_program};
use qcore_schemas::contract::{PlatformScope, ResourceContracts};
use serde::{Deserialize, Serialize};

use crate::audited_project::AuditedProject;
use crate::contract_loader::platform_scope_of;
use crate::provider_location::{LocatedProvider, ProviderOrigin, ProviderSearch};

/// Module import path that activates the array-bounds refinement checker in
/// `quirin-audit` (`#import std.contract.bounds;`).
pub const STD_CONTRACT_BOUNDS_IMPORT: &str = "std.contract.bounds";

/// One parsed `quant #bounds` clause bound to formal parameter indices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrayBoundsClause {
    /// `quant #bounds extent #PTR == #LEN;`
    ExtentEq {
        ptr_param: String,
        ptr_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `quant #bounds extent #PTR >= #LEN;`
    ExtentGe {
        ptr_param: String,
        ptr_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `quant #bounds capacity #PTR == #CAP;`
    CapacityEq {
        ptr_param: String,
        ptr_index: usize,
        cap_param: String,
        cap_index: usize,
    },
    /// `quant #bounds initialized #PTR, #LEN;`
    InitializedPrefix {
        ptr_param: String,
        ptr_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `quant #bounds ret_range LO..HI;` (inclusive `[LO, HI]`)
    RetRange { lo: i128, hi: i128 },
    /// `quant #bounds ret_le #LEN;` (`0 <= ret <= #LEN`)
    RetLeParam { len_param: String, len_index: usize },
    /// `quant #bounds ret_lt #LEN;` (`0 <= ret < #LEN`)
    RetLtParam { len_param: String, len_index: usize },
    /// `quant #bounds ret_signed_le #LEN;` (`-1 <= ret <= #LEN`, e.g. POSIX `read`/`recv`)
    RetSignedLeParam { len_param: String, len_index: usize },
    /// `quant #bounds out_le #OUT, #LEN;` (`0 <= *#OUT <= #LEN`)
    OutLeParam {
        out_param: String,
        out_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `quant #bounds out_range #OUT, LO..HI;` (`LO <= *#OUT <= HI`, e.g. `X509_digest`)
    OutRange {
        out_param: String,
        out_index: usize,
        lo: i128,
        hi: i128,
    },
    /// `quant #bounds realloc_extent #PTR, #NEW_LEN;`
    ReallocExtent {
        ptr_param: String,
        ptr_index: usize,
        new_len_param: String,
        new_len_index: usize,
    },
    /// `quant #bounds slice_of #BASE, #OFF, #LEN;`
    SliceOf {
        base_param: String,
        base_index: usize,
        off_param: String,
        off_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `quant #bounds ret_ptr_within #BASE;` (non-NULL return pointer lies within
    /// `[#BASE, #BASE + strlen(#BASE)]`, e.g. `strptime` / `flb_strptime`)
    RetPtrWithin {
        base_param: String,
        base_index: usize,
    },
    /// `quant #bounds ret_strlen #STR;` (returns the NUL-terminated length of
    /// `#STR`, i.e. `0 <= ret < extent(#STR)` whenever `#STR` is NUL-terminated)
    RetStrlen { str_param: String, str_index: usize },
}

/// Validated array-bounds refinement contract for one `extern fn`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrayBoundsFunctionContract {
    pub function: String,
    pub source_file: String,
    pub params: Vec<String>,
    pub clauses: Vec<ArrayBoundsClause>,
}

/// A `[[quant #platform ...]]`-scoped `quant #bounds` declaration held apart
/// from the default table until [`ArrayBoundsContractTable::specialize_for_target`]
/// selects a target (card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformScopedArrayBoundsContract {
    pub scope: PlatformScope,
    pub contract: ArrayBoundsFunctionContract,
}

/// Collection of validated `quant #bounds` contracts keyed by C function name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrayBoundsContractTable {
    pub functions: BTreeMap<String, ArrayBoundsFunctionContract>,
    /// Platform-scoped declarations (`[[quant #platform ...]]`), never in
    /// force until [`Self::specialize_for_target`] selects a matching target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform_functions: BTreeMap<String, Vec<PlatformScopedArrayBoundsContract>>,
    /// The target triple active on a target-specialized clone, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_target: Option<String>,
    /// True when any loaded contract file carried `#import std.contract.bounds;`.
    #[serde(default)]
    pub enabled_by_import: bool,
}

impl ArrayBoundsContractTable {
    /// Sentinel target triple representing an unknown target, under which no
    /// function with a `[[quant #platform ...]]` declaration has a contract.
    pub const UNKNOWN_TARGET: &'static str = ResourceContracts::UNKNOWN_TARGET;

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Every platform-scoped declaration, keyed by function name.
    #[must_use]
    pub fn platform_functions(&self) -> &BTreeMap<String, Vec<PlatformScopedArrayBoundsContract>> {
        &self.platform_functions
    }

    /// The target triple active on a target-specialized clone, if any.
    #[must_use]
    pub fn active_target(&self) -> Option<&str> {
        self.active_target.as_deref()
    }

    /// Produce a target-specialized table for `triple` with the same
    /// fail-closed rule as [`ResourceContracts::specialize_for_target`]
    /// (card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**).
    #[must_use]
    pub fn specialize_for_target(&self, triple: &str) -> Self {
        let mut copy = self.clone();
        if self.active_target.as_deref() == Some(triple) {
            return copy;
        }
        copy.active_target = Some(triple.to_owned());
        let decidable = self.active_target.is_none() && triple != Self::UNKNOWN_TARGET;
        for (name, variants) in &self.platform_functions {
            let matching: Vec<&PlatformScopedArrayBoundsContract> = variants
                .iter()
                .filter(|variant| variant.scope.matches_target_triple(triple))
                .collect();
            match matching.as_slice() {
                [only] if decidable => {
                    copy.functions.insert(name.clone(), only.contract.clone());
                }
                [] if decidable => {}
                // Fail-closed: no single declaration is known to apply.
                _ => {
                    copy.functions.remove(name);
                }
            }
        }
        copy
    }

    /// Merge another validated table into `self`, refusing conflicting
    /// duplicate declarations or overlapping platform scopes fail-closed.
    pub fn extend(&mut self, other: Self) -> Result<(), String> {
        if self.active_target != other.active_target {
            return Err(format!(
                "array-bounds-contract-target-mismatch: cannot merge tables specialized for {:?} and {:?}",
                self.active_target, other.active_target
            ));
        }
        self.enabled_by_import |= other.enabled_by_import;
        for (name, contract) in other.functions {
            if let Some(existing) = self.functions.get(&name)
                && existing.clauses != contract.clauses
            {
                return Err(format!(
                    "array-bounds-contract-conflict: `{name}` declared with different clauses in `{}` and `{}`",
                    existing.source_file, contract.source_file
                ));
            }
            self.functions.insert(name, contract);
        }
        for (name, variants) in other.platform_functions {
            let dst = self.platform_functions.entry(name.clone()).or_default();
            for variant in variants {
                if let Some(existing) = dst.iter().find(|e| e.scope.overlaps(&variant.scope)) {
                    if existing.scope.canonical() == variant.scope.canonical()
                        && existing.contract.clauses == variant.contract.clauses
                    {
                        continue;
                    }
                    return Err(format!(
                        "array-bounds-contract-conflict: `{name}` has overlapping `[[quant #platform ...]]` scopes `{}` ({}) and `{}` ({})",
                        existing.scope.label(),
                        existing.contract.source_file,
                        variant.scope.label(),
                        variant.contract.source_file
                    ));
                }
                dst.push(variant);
            }
        }
        Ok(())
    }

    /// Return `(lo, hi)` when `function` declares `ret_range LO..HI`.
    #[must_use]
    pub fn ret_range_of(&self, function: &str) -> Option<(i128, i128)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ArrayBoundsClause::RetRange { lo, hi } = c {
                Some((*lo, *hi))
            } else {
                None
            }
        })
    }

    /// Return a `(lo, hi)` mathematical value interval for `function`'s return
    /// value derived from any `quant #bounds` clause (`ret_range`, `ret_le`,
    /// `ret_lt`, `ret_signed_le`), allowing `ValueRefinementType` and
    /// `ArrayRefinement` to compose over the same bounds providers.
    #[must_use]
    pub fn ret_value_interval_of(&self, function: &str) -> Option<(Option<i128>, Option<i128>)> {
        if let Some((lo, hi)) = self.ret_range_of(function) {
            return Some((Some(lo), Some(hi)));
        }
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::RetLtParam { .. } | ArrayBoundsClause::RetLeParam { .. } => {
                    Some((Some(0), None))
                }
                ArrayBoundsClause::RetSignedLeParam { .. } => Some((Some(-1), None)),
                _ => None,
            })
    }

    /// Return `(len_param_index, strict_lt, may_be_neg_one)` when `function`
    /// declares `ret_lt #LEN`, `ret_le #LEN`, or `ret_signed_le #LEN`.
    #[must_use]
    pub fn ret_bound_param_of(&self, function: &str) -> Option<(usize, bool, bool)> {
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::RetLtParam { len_index, .. } => Some((*len_index, true, false)),
                ArrayBoundsClause::RetLeParam { len_index, .. } => Some((*len_index, false, false)),
                ArrayBoundsClause::RetSignedLeParam { len_index, .. } => {
                    Some((*len_index, false, true))
                }
                _ => None,
            })
    }

    /// Return `(out_param_index, len_param_index)` when `function` declares
    /// `out_le #OUT, #LEN`.
    #[must_use]
    pub fn out_le_param_of(&self, function: &str) -> Option<(usize, usize)> {
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::OutLeParam {
                    out_index,
                    len_index,
                    ..
                } => Some((*out_index, *len_index)),
                _ => None,
            })
    }

    /// Return `(out_param_index, lo, hi)` when `function` declares
    /// `out_range #OUT, LO..HI`.
    #[must_use]
    pub fn out_range_of(&self, function: &str) -> Option<(usize, i128, i128)> {
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::OutRange {
                    out_index, lo, hi, ..
                } => Some((*out_index, *lo, *hi)),
                _ => None,
            })
    }

    /// Return `base_param_index` when `function` declares `ret_ptr_within #BASE`.
    #[must_use]
    pub fn ret_ptr_within_param_of(&self, function: &str) -> Option<usize> {
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::RetPtrWithin { base_index, .. } => Some(*base_index),
                _ => None,
            })
    }

    /// Return `str_param_index` when `function` declares `ret_strlen #STR`.
    #[must_use]
    pub fn ret_strlen_param_of(&self, function: &str) -> Option<usize> {
        self.functions
            .get(function)?
            .clauses
            .iter()
            .find_map(|c| match c {
                ArrayBoundsClause::RetStrlen { str_index, .. } => Some(*str_index),
                _ => None,
            })
    }
}

fn collect_qv_files_recursive(
    dir: &std::path::Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| format!("bounds-provider: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("bounds-provider: dir entry error: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_qv_files_recursive(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("qv") {
            let src = std::fs::read_to_string(&path).map_err(|err| {
                format!(
                    "bounds-provider: failed to read `{}`: {err}",
                    path.display()
                )
            })?;
            out.insert(path.display().to_string(), src);
        }
    }
    Ok(())
}

/// Load `quant #bounds` contracts from a provider directory (scanning
/// `<dir>/contracts/**/*.qv` when present, or `<dir>/**/*.qv` directly).
/// Fails closed if the directory is unreadable or contains no `.qv` files.
pub fn load_array_bounds_provider_dir(
    dir: &std::path::Path,
) -> Result<ArrayBoundsContractTable, String> {
    if !dir.is_dir() {
        return Err(format!(
            "bounds-provider: `{}` is not a directory",
            dir.display()
        ));
    }
    let contracts_dir = dir.join("contracts");
    let scan_root = if contracts_dir.is_dir() {
        contracts_dir.as_path()
    } else {
        dir
    };
    let mut sources = BTreeMap::new();
    collect_qv_files_recursive(scan_root, &mut sources)?;
    if sources.is_empty() {
        return Err(format!(
            "bounds-provider: no `.qv` contract files found in `{}`",
            scan_root.display()
        ));
    }
    load_array_bounds_contracts(&sources)
}

/// Environment variable holding a platform path-list (`:` on Unix, `;` on Windows)
/// of `quirin-bounds-provider-*` directories or crate names.
pub const QUIRIN_BOUNDS_PROVIDERS_ENV: &str = "QUIRIN_BOUNDS_PROVIDERS";

/// Crate-name prefix of the array-bounds contract providers.
pub const BOUNDS_PROVIDER_PREFIX: &str = "quirin-bounds-provider-";

/// The places the running process looks for bounds providers in an audit of
/// `audited`.
#[must_use]
pub fn bounds_provider_search(audited: AuditedProject) -> ProviderSearch {
    ProviderSearch {
        audited,
        ..ProviderSearch::from_process(QUIRIN_BOUNDS_PROVIDERS_ENV).with_default_local_roots()
    }
}

/// Load the bounds providers `named` selects (each a directory or a crate
/// name). With none named, load those of the environment variable; with none
/// there either, the default local `providers/quirin-bounds-provider-*` that
/// the audited project does not supply ([`ProviderSearch::ignored_defaults`]).
/// A named or environment provider that is missing or does not load is an
/// error. Finding none by default is not: the table is then empty, and what
/// needed a contract stays `Unknown`.
pub fn load_bounds_providers(
    named: &[std::path::PathBuf],
    search: &ProviderSearch,
) -> Result<(ArrayBoundsContractTable, Vec<LocatedProvider>), String> {
    let from_environment = named.is_empty();
    let selectors = if from_environment {
        &search.environment
    } else {
        named
    };
    let mut used = Vec::new();
    for selector in selectors {
        let mut provider = search
            .locate(BOUNDS_PROVIDER_PREFIX, selector)
            .map_err(|error| format!("bounds-provider: {error}"))?
            .ok_or_else(|| {
                format!(
                    "bounds-provider: `{}` is not a directory, nor a `{BOUNDS_PROVIDER_PREFIX}*` crate in {QUIRIN_BOUNDS_PROVIDERS_ENV}, a local provider directory or Cargo's registry cache",
                    selector.display()
                )
            })?;
        if from_environment && provider.origin == ProviderOrigin::Named {
            provider.origin = ProviderOrigin::Environment;
        }
        used.push(provider);
    }
    if selectors.is_empty() {
        used = search.local_defaults(BOUNDS_PROVIDER_PREFIX);
    }
    let mut table = ArrayBoundsContractTable::default();
    for provider in &used {
        table.extend(load_array_bounds_provider_dir(&provider.path)?)?;
    }
    Ok((table, used))
}

/// Parse all `quant #bounds` contracts from a map of `source_file -> source_text`.
pub fn load_array_bounds_contracts(
    sources: &BTreeMap<String, String>,
) -> Result<ArrayBoundsContractTable, String> {
    let mut table = ArrayBoundsContractTable::default();
    for (file_path, source_text) in sources {
        crate::contract_inclusion::reject_unresolved_inclusion(file_path, source_text)?;
        let has_bounds_import = source_text.lines().any(|line| {
            let trimmed = line.trim();
            trimmed == format!("#import {STD_CONTRACT_BOUNDS_IMPORT};")
                || trimmed == format!("import {STD_CONTRACT_BOUNDS_IMPORT};")
        });
        if has_bounds_import {
            table.enabled_by_import = true;
        }
        if !source_text.contains("#bounds") {
            continue;
        }
        let parsed = parse_source_program(source_text)
            .map_err(|err| format!("array-bounds-contract-parse: `{file_path}`: {err:?}"))?;
        if parsed
            .imports()
            .iter()
            .any(|imp| imp.value == STD_CONTRACT_BOUNDS_IMPORT)
        {
            table.enabled_by_import = true;
        }
        for decl in &parsed.declarations {
            let func = &decl.value;
            if func.kind != DeclarationKind::ExternFunction {
                continue;
            }
            let Some(contract) = &func.function_contract else {
                continue;
            };
            let bounds_clauses: Vec<&str> = contract
                .clauses
                .iter()
                .filter(|clause| clause.value.kind == SourceContractClauseKind::QuantBounds)
                .map(|clause| clause.value.expression_source.as_str())
                .collect();
            if bounds_clauses.is_empty() {
                continue;
            }
            let params: Vec<String> = func
                .parameters
                .iter()
                .map(|p| p.name.value.clone())
                .collect();
            let param_index = |name: &str| -> Result<usize, String> {
                params.iter().position(|p| p == name).ok_or_else(|| {
                    format!(
                        "array-bounds-contract: `{}` in `{file_path}` references unknown parameter `#{name}`",
                        func.name
                    )
                })
            };
            let mut parsed_clauses = Vec::new();
            for raw in bounds_clauses {
                parsed_clauses.extend(parse_bounds_clause_or_block(raw, &param_index).map_err(
                    |msg| {
                        format!(
                            "array-bounds-contract: `{}` in `{file_path}`: {msg}",
                            func.name
                        )
                    },
                )?);
            }
            let fn_contract = ArrayBoundsFunctionContract {
                function: func.name.clone(),
                source_file: file_path.clone(),
                params,
                clauses: parsed_clauses,
            };
            let scope = platform_scope_of(func);
            if scope.is_unrestricted() {
                if let Some(existing) = table.functions.get(&fn_contract.function)
                    && existing.clauses != fn_contract.clauses
                {
                    return Err(format!(
                        "array-bounds-contract-conflict: `{}` declared with different clauses in `{}` and `{}`",
                        fn_contract.function, existing.source_file, fn_contract.source_file
                    ));
                }
                table
                    .functions
                    .insert(fn_contract.function.clone(), fn_contract);
            } else {
                let dst = table
                    .platform_functions
                    .entry(fn_contract.function.clone())
                    .or_default();
                if let Some(existing) = dst.iter().find(|e| e.scope.overlaps(&scope)) {
                    if existing.scope.canonical() == scope.canonical()
                        && existing.contract.clauses == fn_contract.clauses
                    {
                        continue;
                    }
                    return Err(format!(
                        "array-bounds-contract-conflict: `{}` has overlapping `[[quant #platform ...]]` scopes `{}` ({}) and `{}` ({})",
                        fn_contract.function,
                        existing.scope.label(),
                        existing.contract.source_file,
                        scope.label(),
                        fn_contract.source_file
                    ));
                }
                dst.push(PlatformScopedArrayBoundsContract {
                    scope,
                    contract: fn_contract,
                });
            }
        }
    }
    Ok(table)
}

fn strip_hash_ident(s: &str) -> Result<&str, String> {
    let trimmed = s.trim();
    let ident = trimmed
        .strip_prefix('#')
        .ok_or_else(|| format!("expected `#PARAM`, found `{trimmed}`"))?;
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("invalid parameter identifier `{trimmed}`"));
    }
    Ok(ident)
}

fn parse_bounds_clause_or_block(
    raw: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<Vec<ArrayBoundsClause>, String> {
    let rest = raw
        .trim()
        .strip_prefix("#bounds")
        .ok_or_else(|| format!("expected `#bounds ...`, found `{raw}`"))?
        .trim();
    if let Some(inner) = rest.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let mut out = Vec::new();
        for stmt in inner.split(';') {
            let trimmed = stmt.trim();
            if trimmed.is_empty() {
                continue;
            }
            let normalized = if trimmed.starts_with("#bounds") {
                trimmed.to_owned()
            } else {
                format!("#bounds {trimmed}")
            };
            out.push(parse_bounds_clause(&normalized, param_index)?);
        }
        if out.is_empty() {
            return Err("empty `quant #bounds { ... }` block".to_owned());
        }
        return Ok(out);
    }
    Ok(vec![parse_bounds_clause(raw, param_index)?])
}

fn parse_bounds_clause(
    raw: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<ArrayBoundsClause, String> {
    let rest = raw
        .trim()
        .strip_prefix("#bounds")
        .ok_or_else(|| format!("expected `#bounds ...`, found `{raw}`"))?
        .trim();

    if let Some(arg) = rest
        .strip_prefix("extent")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        if let Some((lhs, rhs)) = arg.split_once("==") {
            let ptr_param = strip_hash_ident(lhs)?;
            let len_param = strip_hash_ident(rhs)?;
            return Ok(ArrayBoundsClause::ExtentEq {
                ptr_param: ptr_param.to_owned(),
                ptr_index: param_index(ptr_param)?,
                len_param: len_param.to_owned(),
                len_index: param_index(len_param)?,
            });
        }
        if let Some((lhs, rhs)) = arg.split_once(">=") {
            let ptr_param = strip_hash_ident(lhs)?;
            let len_param = strip_hash_ident(rhs)?;
            return Ok(ArrayBoundsClause::ExtentGe {
                ptr_param: ptr_param.to_owned(),
                ptr_index: param_index(ptr_param)?,
                len_param: len_param.to_owned(),
                len_index: param_index(len_param)?,
            });
        }
        return Err(format!(
            "expected `quant #bounds extent #PTR == #LEN;` or `>= #LEN;`, found `{raw}`"
        ));
    }

    if let Some(arg) = rest
        .strip_prefix("capacity")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((lhs, rhs)) = arg.split_once("==") else {
            return Err(format!(
                "expected `quant #bounds capacity #PTR == #CAP;`, found `{raw}`"
            ));
        };
        let ptr_param = strip_hash_ident(lhs)?;
        let cap_param = strip_hash_ident(rhs)?;
        return Ok(ArrayBoundsClause::CapacityEq {
            ptr_param: ptr_param.to_owned(),
            ptr_index: param_index(ptr_param)?,
            cap_param: cap_param.to_owned(),
            cap_index: param_index(cap_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("initialized")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((lhs, rhs)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #bounds initialized #PTR, #LEN;`, found `{raw}`"
            ));
        };
        let ptr_param = strip_hash_ident(lhs)?;
        let len_param = strip_hash_ident(rhs)?;
        return Ok(ArrayBoundsClause::InitializedPrefix {
            ptr_param: ptr_param.to_owned(),
            ptr_index: param_index(ptr_param)?,
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_range")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((lo_str, hi_str)) = arg.trim().split_once("..") else {
            return Err(format!(
                "expected `quant #bounds ret_range LO..HI;`, found `{raw}`"
            ));
        };
        let lo = lo_str
            .trim()
            .parse::<i128>()
            .map_err(|_| format!("invalid lower bound `{lo_str}` in `{raw}`"))?;
        let hi = hi_str
            .trim()
            .parse::<i128>()
            .map_err(|_| format!("invalid upper bound `{hi_str}` in `{raw}`"))?;
        if lo > hi {
            return Err(format!("empty `ret_range {lo}..{hi}` in `{raw}`"));
        }
        return Ok(ArrayBoundsClause::RetRange { lo, hi });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_le")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let len_param = strip_hash_ident(arg)?;
        return Ok(ArrayBoundsClause::RetLeParam {
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_lt")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let len_param = strip_hash_ident(arg)?;
        return Ok(ArrayBoundsClause::RetLtParam {
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_signed_le")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let len_param = strip_hash_ident(arg)?;
        return Ok(ArrayBoundsClause::RetSignedLeParam {
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("out_le")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((lhs, rhs)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #bounds out_le #OUT, #LEN;`, found `{raw}`"
            ));
        };
        let out_param = strip_hash_ident(lhs)?;
        let len_param = strip_hash_ident(rhs)?;
        return Ok(ArrayBoundsClause::OutLeParam {
            out_param: out_param.to_owned(),
            out_index: param_index(out_param)?,
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("realloc_extent")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((lhs, rhs)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #bounds realloc_extent #PTR, #NEW_LEN;`, found `{raw}`"
            ));
        };
        let ptr_param = strip_hash_ident(lhs)?;
        let new_len_param = strip_hash_ident(rhs)?;
        return Ok(ArrayBoundsClause::ReallocExtent {
            ptr_param: ptr_param.to_owned(),
            ptr_index: param_index(ptr_param)?,
            new_len_param: new_len_param.to_owned(),
            new_len_index: param_index(new_len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("slice_of")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let parts: Vec<&str> = arg.split(',').collect();
        if parts.len() != 3 {
            return Err(format!(
                "expected `quant #bounds slice_of #BASE, #OFF, #LEN;`, found `{raw}`"
            ));
        }
        let base_param = strip_hash_ident(parts[0])?;
        let off_param = strip_hash_ident(parts[1])?;
        let len_param = strip_hash_ident(parts[2])?;
        return Ok(ArrayBoundsClause::SliceOf {
            base_param: base_param.to_owned(),
            base_index: param_index(base_param)?,
            off_param: off_param.to_owned(),
            off_index: param_index(off_param)?,
            len_param: len_param.to_owned(),
            len_index: param_index(len_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("out_range")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let (out_raw, range_raw) = arg.split_once(',').ok_or_else(|| {
            format!("expected `quant #bounds out_range #OUT, LO..HI;`, found `{raw}`")
        })?;
        let out_param = strip_hash_ident(out_raw)?;
        let (lo_str, hi_str) = range_raw.trim().split_once("..").ok_or_else(|| {
            format!("expected `quant #bounds out_range #OUT, LO..HI;`, found `{raw}`")
        })?;
        let lo = lo_str
            .trim()
            .parse::<i128>()
            .map_err(|_| format!("invalid `out_range` lower bound in `{raw}`"))?;
        let hi = hi_str
            .trim()
            .parse::<i128>()
            .map_err(|_| format!("invalid `out_range` upper bound in `{raw}`"))?;
        if lo > hi {
            return Err(format!("empty `out_range {lo}..{hi}` in `{raw}`"));
        }
        return Ok(ArrayBoundsClause::OutRange {
            out_param: out_param.to_owned(),
            out_index: param_index(out_param)?,
            lo,
            hi,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_ptr_within")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let base_param = strip_hash_ident(arg)?;
        return Ok(ArrayBoundsClause::RetPtrWithin {
            base_param: base_param.to_owned(),
            base_index: param_index(base_param)?,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("ret_strlen")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let str_param = strip_hash_ident(arg)?;
        return Ok(ArrayBoundsClause::RetStrlen {
            str_param: str_param.to_owned(),
            str_index: param_index(str_param)?,
        });
    }

    Err(format!(
        "unknown `quant #bounds` form `{raw}` (expected `extent`, `capacity`, `initialized`, `ret_range`, `ret_le`, `ret_lt`, `ret_signed_le`, `out_le`, `out_range`, `realloc_extent`, `slice_of`, `ret_ptr_within`, or `ret_strlen`)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_std_contract_bounds_import_and_all_clause_forms() {
        let src = r#"
module contract;
#import std.contract.bounds;

extern fn copy_slice(dst: ptr<mut, u8>, cap: usize, src: ptr<const, u8>, off: usize, len: usize, written: ptr<mut, usize>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds {
        capacity #dst == #cap;
        initialized #dst, #len;
        extent #src >= #len;
        slice_of #src, #off, #len;
        out_le #written, #cap;
        ret_lt #cap;
    };
};

extern fn clamp_byte(x: i32) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_range 0..255;
};

extern fn grow_buf(buf: ptr<mut, u8>, new_len: usize) -> ptr<mut, u8>
contract {
    requires array_bounds_contract_v1;
    quant #bounds realloc_extent #buf, #new_len;
};
"#;
        let table = load_array_bounds_contracts(&BTreeMap::from([(
            "demo_bounds.qv".to_owned(),
            src.to_owned(),
        )]))
        .unwrap();
        assert!(table.enabled_by_import);
        assert_eq!(
            table.ret_bound_param_of("copy_slice"),
            Some((1, true, false))
        );
        assert_eq!(table.ret_range_of("clamp_byte"), Some((0, 255)));
        assert_eq!(table.functions["grow_buf"].clauses.len(), 1);
    }

    #[test]
    fn rejects_unknown_parameter_and_empty_range_fail_closed() {
        let bad_param = r#"
module contract;
extern fn f(n: usize) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_le #missing;
};
"#;
        assert!(
            load_array_bounds_contracts(&BTreeMap::from([("a.qv".into(), bad_param.into())]))
                .is_err()
        );

        let bad_range = r#"
module contract;
extern fn g(x: i32) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_range 10..5;
};
"#;
        assert!(
            load_array_bounds_contracts(&BTreeMap::from([("b.qv".into(), bad_range.into())]))
                .is_err()
        );
    }

    /// A provider directory whose one contract bounds `function`'s result.
    fn write_provider(dir: &std::path::Path, function: &str) {
        std::fs::create_dir_all(dir.join("contracts")).unwrap();
        std::fs::write(
            dir.join("contracts").join("bounds.qv"),
            format!(
                "module contract;\nextern fn {function}(n: usize) -> usize\ncontract {{\n    requires array_bounds_contract_v1;\n    quant #bounds ret_le #n;\n}};\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn the_registry_cache_is_read_only_for_a_named_provider() {
        use std::path::PathBuf;

        let tmp = std::env::temp_dir().join(format!("qcore-bounds-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let cache = tmp.join("cargo").join("registry").join("src");
        let index = cache.join("index.crates.io-test");
        for (directory, function) in [
            ("quirin-bounds-provider-demo-0.9.0", "demo_old"),
            ("quirin-bounds-provider-demo-0.10.0", "demo_new"),
            ("quirin-bounds-provider-demo-extra-7.0.0", "demo_extra"),
        ] {
            write_provider(&index.join(directory), function);
        }
        let search = ProviderSearch {
            local_roots: vec![tmp.join("local")],
            registry_src: Some(cache.clone()),
            audited: AuditedProject::checkout(&tmp.with_extension("project")),
            ..ProviderSearch::default()
        };
        let load = |named: &[&str], search: &ProviderSearch| {
            let named: Vec<PathBuf> = named.iter().map(PathBuf::from).collect();
            load_bounds_providers(&named, search).map(|(table, used)| {
                (
                    table.functions.into_keys().collect::<Vec<_>>(),
                    used.iter().map(|p| p.origin).collect::<Vec<_>>(),
                )
            })
        };
        let found = |function: &str, origin| Ok((vec![function.to_owned()], vec![origin]));

        // Nothing named, nothing local: the cached crates are not loaded.
        assert_eq!(load(&[], &search), Ok((Vec::new(), Vec::new())));
        // Named, by either spelling: exactly that crate, newest release.
        for name in ["demo", "quirin-bounds-provider-demo"] {
            assert_eq!(
                load(&[name], &search),
                found("demo_new", ProviderOrigin::Registry)
            );
        }
        // The same name from a second registry is another crate: refused.
        let private = cache.join("private.example-test");
        write_provider(&private.join("quirin-bounds-provider-demo-0.1.0"), "demo");
        let error = load(&["demo"], &search).unwrap_err();
        for registry in ["index.crates.io-test", "private.example-test"] {
            assert!(error.contains(registry), "{error}");
        }
        let directory = private.join("quirin-bounds-provider-demo-0.1.0");
        assert_eq!(
            load(&[directory.to_str().unwrap()], &search),
            found("demo", ProviderOrigin::Named)
        );
        std::fs::remove_dir_all(&private).unwrap();
        // The environment variable names one too.
        let mut environment = search.clone();
        environment.environment = vec!["demo".into()];
        assert_eq!(
            load(&[], &environment),
            found("demo_new", ProviderOrigin::Registry)
        );
        // Missing: an error from either place, never a fall-through.
        assert!(load(&["absent"], &search).is_err());
        environment.environment = vec![index.join("quirin-bounds-provider-demo-0.9.0")];
        assert_eq!(
            load(&[], &environment),
            found("demo_old", ProviderOrigin::Environment)
        );
        environment.environment.push(tmp.join("absent"));
        assert!(load(&[], &environment).is_err());
        // Present without a contract: an error.
        std::fs::create_dir_all(tmp.join("empty")).unwrap();
        assert!(load(&[tmp.join("empty").to_str().unwrap()], &search).is_err());

        // A local provider still loads by default, and by name before the cache.
        write_provider(
            &tmp.join("local").join("quirin-bounds-provider-demo"),
            "demo_local",
        );
        for named in [&[][..], &["demo"][..]] {
            assert_eq!(
                load(named, &search),
                found("demo_local", ProviderOrigin::Local)
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
