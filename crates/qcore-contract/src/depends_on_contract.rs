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

//! Cross-function custody and bounds dependency contract loader
//! (`c.cross_function.custody.v1`).
//!
//! Parses `quant #depends_on ...;` and `quant #depends_on { ... };` clauses
//! inside `extern fn ... contract { ... };` declarations, linking a consumer
//! function's custody, initialization, or bounds preconditions to a producer
//! function's verified call and guard condition:
//!
//! ```text
//! extern fn parse_subseconds(p: ptr<const, u8>, len: i32) -> i32
//! contract {
//!     requires resource_contract_v1;
//!     quant #depends_on flb_strptime(_, _, _) -> #p when ret != null ensures nonneg(#len);
//!     ensures normal resource_borrowed(p);
//!     ensures normal resource_return_none();
//! };
//! ```
//!
//! Supported `when` conditions:
//! - `ret != null` / `ret == null`
//! - `ret == K` / `ret != K` / `ret >= K` / `ret > K` / `ret <= K` / `ret < K`
//!
//! Supported `ensures` effects (cross-function custody & bounds):
//! - `initialized(#P)` — consumer formal `#P` is initialized by the producer
//! - `custody(#P)` — consumer formal `#P` carries live custody from the producer
//! - `nonneg(#LEN)` — consumer scalar formal `#LEN >= 0`
//! - `range(#LEN, LO..HI)` — consumer scalar formal `LO <= #LEN <= HI`
//! - `in_bounds(#PTR, #BASE)` — consumer pointer `#PTR` lies within `#BASE`'s extent
//! - `extent(#PTR, #LEN)` — consumer pointer `#PTR` has extent `>= #LEN`
//!
//! Fail-closed: unknown formal-parameter references, self-dependencies,
//! dependency cycles across functions, malformed syntax, or conflicting
//! duplicate declarations return `Err`. Lean parity: `QCore.CrossFunctionDependsOn`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_frontend::frontend::{DeclarationKind, SourceContractClauseKind, parse_source_program};
use qcore_schemas::contract::{PlatformScope, ResourceContracts};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use serde::{Deserialize, Serialize};

use crate::contract_loader::platform_scope_of;

/// One positional argument binding in `callee(arg0, arg1, ...)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependsOnArg {
    /// Bound to a formal parameter `#PARAM` of the consumer function.
    Formal { param: String, param_index: usize },
    /// Unconstrained wildcard `_`.
    Wildcard,
}

/// Optional guard condition under which a producer call satisfies the dependency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependsOnCondition {
    /// Producer returned a non-NULL pointer (`when ret != null`).
    RetNonNull,
    /// Producer returned NULL (`when ret == null`).
    RetNull,
    /// Producer returned an integer satisfying `ret <op> K` (e.g. `when ret == 0`).
    RetRelation(ReturnRelation),
}

/// Cross-function custody or bounds invariant transferred when the dependency is
/// discharged at every call site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependsOnEffect {
    /// `initialized(#P)` — automatic/out-param `#P` is initialized by producer.
    Initialized { param: String, param_index: usize },
    /// `custody(#P)` — `#P` carries valid live custody produced by producer.
    Custody { param: String, param_index: usize },
    /// `nonneg(#LEN)` — scalar formal `#LEN >= 0`.
    NonNegative { param: String, param_index: usize },
    /// `range(#LEN, LO..HI)` — scalar formal `LO <= #LEN <= HI`.
    Range {
        param: String,
        param_index: usize,
        lo: i64,
        hi: i64,
    },
    /// `in_bounds(#PTR, #BASE)` — pointer `#PTR` lies within `#BASE`'s extent
    /// (implies `#PTR - #BASE >= 0`).
    InBounds {
        ptr_param: String,
        ptr_index: usize,
        base_param: String,
        base_index: usize,
    },
    /// `extent(#PTR, #LEN)` — pointer `#PTR` has extent at least `#LEN` bytes.
    Extent {
        ptr_param: String,
        ptr_index: usize,
        len_param: String,
        len_index: usize,
    },
    /// `range(ret, LO..HI)` — function's return value lies in `[LO, HI]`.
    ReturnRange { lo: i64, hi: i64 },
    /// `in_bounds(ret, #BASE)` — function's returned pointer lies within
    /// `#BASE`'s extent (implies `ret - #BASE >= 0` when `ret != null`).
    ReturnInBounds {
        base_param: String,
        base_index: usize,
    },
}

/// One parsed `quant #depends_on` clause bound to a consumer function's formals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependsOnClause {
    /// Producer function name that the consumer depends on.
    pub producer: String,
    /// Positional argument bindings matching the producer's call arguments.
    pub args: Vec<DependsOnArg>,
    /// Optional formal parameter receiving the producer's return value (`-> #RET`).
    pub return_binding: Option<(String, usize)>,
    /// Optional guard condition (`when ...`) that must hold on the producer's return.
    pub condition: Option<DependsOnCondition>,
    /// Custody/bounds effect guaranteed when the dependency is discharged.
    pub effect: DependsOnEffect,
}

/// All `quant #depends_on` clauses declared on one consumer `extern fn`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependsOnFunctionContract {
    pub function: String,
    pub source_file: String,
    pub params: Vec<String>,
    pub clauses: Vec<DependsOnClause>,
}

/// A `[[quant #platform ...]]`-scoped `quant #depends_on` declaration held
/// apart from the default table until
/// [`DependsOnContractTable::specialize_for_target`] selects a target
/// (card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformScopedDependsOnContract {
    pub scope: PlatformScope,
    pub contract: DependsOnFunctionContract,
}

/// Loaded cross-function `quant #depends_on` contract table across all `.qv` sources.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependsOnContractTable {
    pub functions: BTreeMap<String, DependsOnFunctionContract>,
    /// Platform-scoped declarations (`[[quant #platform ...]]`), never in
    /// force until [`Self::specialize_for_target`] selects a matching target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform_functions: BTreeMap<String, Vec<PlatformScopedDependsOnContract>>,
    /// The target triple active on a target-specialized clone, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_target: Option<String>,
}

impl DependsOnContractTable {
    /// Sentinel target triple representing an unknown target, under which no
    /// function with a `[[quant #platform ...]]` declaration has a contract.
    pub const UNKNOWN_TARGET: &'static str = ResourceContracts::UNKNOWN_TARGET;

    /// Every platform-scoped declaration, keyed by function name.
    #[must_use]
    pub fn platform_functions(&self) -> &BTreeMap<String, Vec<PlatformScopedDependsOnContract>> {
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
            let matching: Vec<&PlatformScopedDependsOnContract> = variants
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

    /// Merge another table into `self`, rejecting conflicting declarations or
    /// overlapping platform scopes and verifying acyclicity across the
    /// combined dependency graph.
    pub fn extend(&mut self, other: Self) -> Result<(), String> {
        if self.active_target != other.active_target {
            return Err(format!(
                "depends-on-contract-target-mismatch: cannot merge tables specialized for {:?} and {:?}",
                self.active_target, other.active_target
            ));
        }
        for (name, contract) in other.functions {
            if let Some(existing) = self.functions.get(&name)
                && existing.clauses != contract.clauses
            {
                return Err(format!(
                    "depends-on-contract-conflict: `{name}` declared with different \
                     `quant #depends_on` clauses in `{}` and `{}`",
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
                        "depends-on-contract-conflict: `{name}` has overlapping \
                         `[[quant #platform ...]]` scopes `{}` ({}) and `{}` ({})",
                        existing.scope.label(),
                        existing.contract.source_file,
                        variant.scope.label(),
                        variant.contract.source_file
                    ));
                }
                dst.push(variant);
            }
        }
        self.validate_acyclic()
    }

    /// Look up all `quant #depends_on` clauses declared for `consumer`.
    #[must_use]
    pub fn get(&self, consumer: &str) -> Option<&DependsOnFunctionContract> {
        self.functions.get(consumer)
    }

    /// Verify that the dependency graph (`consumer -> producer`) is a strict DAG
    /// (no self-loops or cycles). Fail-closed: any cycle returns `Err`.
    pub fn validate_acyclic(&self) -> Result<(), String> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Color {
            Visiting,
            Visited,
        }
        fn dfs(
            node: &str,
            table: &BTreeMap<String, DependsOnFunctionContract>,
            colors: &mut BTreeMap<String, Color>,
            stack: &mut Vec<String>,
        ) -> Result<(), String> {
            colors.insert(node.to_owned(), Color::Visiting);
            stack.push(node.to_owned());
            if let Some(contract) = table.get(node) {
                let mut producers: BTreeSet<&str> = BTreeSet::new();
                for clause in &contract.clauses {
                    if !clause.producer.is_empty() {
                        producers.insert(clause.producer.as_str());
                    }
                }
                for prod in producers {
                    match colors.get(prod).copied() {
                        Some(Color::Visiting) => {
                            let start = stack.iter().position(|n| n == prod).unwrap_or(0);
                            let mut cycle: Vec<&str> =
                                stack[start..].iter().map(String::as_str).collect();
                            cycle.push(prod);
                            return Err(format!(
                                "depends-on-contract-cycle: circular cross-function custody \
                                 dependency `{}`",
                                cycle.join(" -> ")
                            ));
                        }
                        Some(Color::Visited) => {}
                        None => dfs(prod, table, colors, stack)?,
                    }
                }
            }
            stack.pop();
            colors.insert(node.to_owned(), Color::Visited);
            Ok(())
        }

        let mut colors = BTreeMap::new();
        let mut stack = Vec::new();
        for consumer in self.functions.keys() {
            if !colors.contains_key(consumer) {
                dfs(consumer, &self.functions, &mut colors, &mut stack)?;
            }
        }
        if !self.platform_functions.is_empty() && self.active_target.is_none() {
            const PROBES: [&str; 4] = [
                "x86_64-pc-linux-gnu",
                "x86_64-apple-darwin",
                "x86_64-unknown-freebsd",
                "x86_64-pc-windows-msvc",
            ];
            for triple in PROBES {
                self.specialize_for_target(triple).validate_acyclic()?;
            }
        }
        Ok(())
    }
}

/// Load and validate all `quant #depends_on` contracts from `(file_path, source_text)` pairs.
pub fn load_depends_on_contracts<'a>(
    sources: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> Result<DependsOnContractTable, String> {
    let mut table = DependsOnContractTable::default();
    for (file_path, source_text) in sources {
        crate::contract_inclusion::reject_unresolved_inclusion(file_path, source_text)?;
        if !source_text.contains("#depends_on") {
            continue;
        }
        let parsed = parse_source_program(source_text)
            .map_err(|err| format!("depends-on-contract-parse: `{file_path}`: {err:?}"))?;
        for decl in &parsed.declarations {
            let func = &decl.value;
            if func.kind != DeclarationKind::ExternFunction {
                continue;
            }
            let Some(contract) = &func.function_contract else {
                continue;
            };
            let depends_clauses: Vec<&str> = contract
                .clauses
                .iter()
                .filter(|clause| clause.value.kind == SourceContractClauseKind::QuantDependsOn)
                .map(|clause| clause.value.expression_source.as_str())
                .collect();
            if depends_clauses.is_empty() {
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
                        "depends-on-contract: `{}` in `{file_path}` references unknown parameter `#{name}`",
                        func.name
                    )
                })
            };
            let mut parsed_clauses = Vec::new();
            for raw in depends_clauses {
                let items = parse_depends_on_clause_or_block(&func.name, raw, &param_index)
                    .map_err(|msg| {
                        format!(
                            "depends-on-contract: `{}` in `{file_path}`: {msg}",
                            func.name
                        )
                    })?;
                parsed_clauses.extend(items);
            }
            let fn_contract = DependsOnFunctionContract {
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
                        "depends-on-contract-conflict: `{}` declared with different clauses in `{}` and `{}`",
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
                        "depends-on-contract-conflict: `{}` has overlapping `[[quant #platform ...]]` scopes `{}` ({}) and `{}` ({})",
                        fn_contract.function,
                        existing.scope.label(),
                        existing.contract.source_file,
                        scope.label(),
                        fn_contract.source_file
                    ));
                }
                dst.push(PlatformScopedDependsOnContract {
                    scope,
                    contract: fn_contract,
                });
            }
        }
    }
    table.validate_acyclic()?;
    Ok(table)
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn strip_hash_ident(s: &str) -> Result<&str, String> {
    let trimmed = s.trim();
    let ident = trimmed
        .strip_prefix('#')
        .ok_or_else(|| format!("expected `#PARAM`, found `{trimmed}`"))?;
    if !is_valid_ident(ident) {
        return Err(format!("invalid parameter name `#{ident}`"));
    }
    Ok(ident)
}

fn parse_depends_on_clause_or_block(
    consumer: &str,
    raw: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<Vec<DependsOnClause>, String> {
    let body = raw
        .trim()
        .strip_prefix("#depends_on")
        .ok_or_else(|| format!("expected `#depends_on` prefix in `{raw}`"))?
        .trim();
    if let Some(inner) = body.strip_prefix('{') {
        let inner = inner
            .strip_suffix('}')
            .ok_or_else(|| "unterminated `quant #depends_on { ... }` block".to_owned())?;
        let mut out = Vec::new();
        for piece in inner.split(';') {
            let trimmed = piece.trim();
            if trimmed.is_empty() {
                continue;
            }
            out.push(parse_single_depends_on(consumer, trimmed, param_index)?);
        }
        if out.is_empty() {
            return Err("empty `quant #depends_on { }` block".to_owned());
        }
        Ok(out)
    } else {
        if body.is_empty() {
            return Err("empty `quant #depends_on` clause".to_owned());
        }
        Ok(vec![parse_single_depends_on(consumer, body, param_index)?])
    }
}

/// Parse either:
/// - Cross-function form: `<producer>(<args>) [-> #RET] [when <cond>] ensures <effect>`
/// - Return-postcondition form: `[when <cond>] ensures <effect>`
fn parse_single_depends_on(
    consumer: &str,
    text: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<DependsOnClause, String> {
    let trimmed = text.trim();
    let is_postcond_only = trimmed.starts_with("when ")
        || trimmed.starts_with("when\t")
        || trimmed.starts_with("ensures ")
        || trimmed.starts_with("ensures\t");
    if is_postcond_only {
        let ensures_pos = find_keyword(trimmed, "ensures").ok_or_else(|| {
            format!("missing required `ensures <effect>` clause in `quant #depends_on {text}`")
        })?;
        let before_ensures = trimmed[..ensures_pos].trim();
        let effect_str = trimmed[ensures_pos + "ensures".len()..].trim();
        let condition = if before_ensures.is_empty() {
            None
        } else if let Some(cond_str) = before_ensures.strip_prefix("when") {
            if !cond_str.starts_with(char::is_whitespace) {
                return Err(format!("expected whitespace after `when` in `{text}`"));
            }
            Some(parse_condition(cond_str.trim())?)
        } else {
            return Err(format!(
                "unexpected tokens `{before_ensures}` before `ensures` in `{text}`"
            ));
        };
        let effect = parse_effect(effect_str, param_index)?;
        return Ok(DependsOnClause {
            producer: String::new(),
            args: Vec::new(),
            return_binding: None,
            condition,
            effect,
        });
    }
    let open_paren = text
        .find('(')
        .ok_or_else(|| format!("expected `producer(...)` call in `{text}`"))?;
    let producer = text[..open_paren].trim();
    if !is_valid_ident(producer) {
        return Err(format!("invalid producer function name `{producer}`"));
    }
    if producer == consumer {
        return Err(format!(
            "self-dependency `{consumer}` -> `{producer}` is forbidden"
        ));
    }
    let after_open = &text[open_paren + 1..];
    let close_paren = after_open
        .find(')')
        .ok_or_else(|| format!("unterminated argument list in `{text}`"))?;
    let args_str = after_open[..close_paren].trim();
    let mut args = Vec::new();
    if !args_str.is_empty() {
        for raw_arg in args_str.split(',') {
            let a = raw_arg.trim();
            if a == "_" {
                args.push(DependsOnArg::Wildcard);
            } else {
                let name = strip_hash_ident(a)?;
                let idx = param_index(name)?;
                args.push(DependsOnArg::Formal {
                    param: name.to_owned(),
                    param_index: idx,
                });
            }
        }
    }
    let mut rest = after_open[close_paren + 1..].trim();

    // Optional `-> #RET`
    let return_binding = if let Some(after_arrow) = rest.strip_prefix("->") {
        let after_arrow = after_arrow.trim();
        let token_end = after_arrow
            .find(char::is_whitespace)
            .unwrap_or(after_arrow.len());
        let ret_tok = &after_arrow[..token_end];
        let ret_name = strip_hash_ident(ret_tok)?;
        let ret_idx = param_index(ret_name)?;
        rest = after_arrow[token_end..].trim();
        Some((ret_name.to_owned(), ret_idx))
    } else {
        None
    };

    // Split `ensures <effect>` (required)
    let ensures_pos = find_keyword(rest, "ensures").ok_or_else(|| {
        format!("missing required `ensures <effect>` clause in `quant #depends_on {text}`")
    })?;
    let before_ensures = rest[..ensures_pos].trim();
    let effect_str = rest[ensures_pos + "ensures".len()..].trim();

    // Optional `when <cond>` before `ensures`
    let condition = if before_ensures.is_empty() {
        None
    } else if let Some(cond_str) = before_ensures.strip_prefix("when") {
        if !cond_str.starts_with(char::is_whitespace) {
            return Err(format!("expected whitespace after `when` in `{text}`"));
        }
        Some(parse_condition(cond_str.trim())?)
    } else {
        return Err(format!(
            "unexpected tokens `{before_ensures}` before `ensures` in `{text}`"
        ));
    };

    let effect = parse_effect(effect_str, param_index)?;
    Ok(DependsOnClause {
        producer: producer.to_owned(),
        args,
        return_binding,
        condition,
        effect,
    })
}

fn find_keyword(text: &str, kw: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    if bytes.len() < kw_bytes.len() {
        return None;
    }
    for i in 0..=bytes.len() - kw_bytes.len() {
        if &bytes[i..i + kw_bytes.len()] == kw_bytes {
            let before_ok = i == 0 || bytes[i - 1].is_ascii_whitespace();
            let after_idx = i + kw_bytes.len();
            let after_ok = after_idx == bytes.len() || bytes[after_idx].is_ascii_whitespace();
            if before_ok && after_ok {
                return Some(i);
            }
        }
    }
    None
}

fn parse_condition(cond: &str) -> Result<DependsOnCondition, String> {
    let rest = cond
        .strip_prefix("ret")
        .ok_or_else(|| format!("`when` condition must compare `ret`, found `{cond}`"))?
        .trim();
    let (op_str, rhs) = if let Some(r) = rest.strip_prefix("!=") {
        ("!=", r.trim())
    } else if let Some(r) = rest.strip_prefix("==") {
        ("==", r.trim())
    } else if let Some(r) = rest.strip_prefix(">=") {
        (">=", r.trim())
    } else if let Some(r) = rest.strip_prefix("<=") {
        ("<=", r.trim())
    } else if let Some(r) = rest.strip_prefix('>') {
        (">", r.trim())
    } else if let Some(r) = rest.strip_prefix('<') {
        ("<", r.trim())
    } else {
        return Err(format!("unsupported comparison operator in `when {cond}`"));
    };
    if rhs == "null" || rhs == "NULL" {
        return match op_str {
            "!=" => Ok(DependsOnCondition::RetNonNull),
            "==" => Ok(DependsOnCondition::RetNull),
            _ => Err(format!(
                "null comparison only supports `==` or `!=`, found `when {cond}`"
            )),
        };
    }
    let constant: i64 = rhs
        .parse()
        .map_err(|_| format!("expected integer literal or `null`, found `{rhs}`"))?;
    let op = RelationOp::from_c(op_str)
        .ok_or_else(|| format!("unsupported relation `{op_str}` in `when {cond}`"))?;
    Ok(DependsOnCondition::RetRelation(ReturnRelation::new(
        op, constant,
    )))
}

fn parse_effect(
    text: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<DependsOnEffect, String> {
    let open = text
        .find('(')
        .ok_or_else(|| format!("expected `effect(...)` in `ensures {text}`"))?;
    let head = text[..open].trim();
    let inner = text[open + 1..]
        .strip_suffix(')')
        .ok_or_else(|| format!("unterminated `(` in `ensures {text}`"))?
        .trim();
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    match head {
        "initialized" => {
            if parts.len() != 1 {
                return Err(format!(
                    "`initialized(#P)` takes 1 argument, found `{text}`"
                ));
            }
            let p = strip_hash_ident(parts[0])?;
            Ok(DependsOnEffect::Initialized {
                param: p.to_owned(),
                param_index: param_index(p)?,
            })
        }
        "custody" => {
            if parts.len() != 1 {
                return Err(format!("`custody(#P)` takes 1 argument, found `{text}`"));
            }
            let p = strip_hash_ident(parts[0])?;
            Ok(DependsOnEffect::Custody {
                param: p.to_owned(),
                param_index: param_index(p)?,
            })
        }
        "nonneg" => {
            if parts.len() != 1 {
                return Err(format!("`nonneg(#LEN)` takes 1 argument, found `{text}`"));
            }
            let p = strip_hash_ident(parts[0])?;
            Ok(DependsOnEffect::NonNegative {
                param: p.to_owned(),
                param_index: param_index(p)?,
            })
        }
        "range" => {
            if parts.len() != 2 {
                return Err(format!(
                    "`range(#LEN|ret, LO..HI)` takes 2 arguments, found `{text}`"
                ));
            }
            let (lo_s, hi_s) = parts[1].split_once("..").ok_or_else(|| {
                format!(
                    "expected `LO..HI` range in `range(...)`, found `{}`",
                    parts[1]
                )
            })?;
            let lo: i64 = lo_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid range lower bound `{lo_s}`"))?;
            let hi: i64 = hi_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid range upper bound `{hi_s}`"))?;
            if lo > hi {
                return Err(format!("inverted range `{lo}..{hi}` in `{text}`"));
            }
            if parts[0] == "ret" {
                return Ok(DependsOnEffect::ReturnRange { lo, hi });
            }
            let p = strip_hash_ident(parts[0])?;
            Ok(DependsOnEffect::Range {
                param: p.to_owned(),
                param_index: param_index(p)?,
                lo,
                hi,
            })
        }
        "in_bounds" => {
            if parts.len() != 2 {
                return Err(format!(
                    "`in_bounds(#PTR|ret, #BASE)` takes 2 arguments, found `{text}`"
                ));
            }
            let base = strip_hash_ident(parts[1])?;
            let base_index = param_index(base)?;
            if parts[0] == "ret" {
                return Ok(DependsOnEffect::ReturnInBounds {
                    base_param: base.to_owned(),
                    base_index,
                });
            }
            let ptr = strip_hash_ident(parts[0])?;
            Ok(DependsOnEffect::InBounds {
                ptr_param: ptr.to_owned(),
                ptr_index: param_index(ptr)?,
                base_param: base.to_owned(),
                base_index,
            })
        }
        "extent" => {
            if parts.len() != 2 {
                return Err(format!(
                    "`extent(#PTR, #LEN)` takes 2 arguments, found `{text}`"
                ));
            }
            let ptr = strip_hash_ident(parts[0])?;
            let len = strip_hash_ident(parts[1])?;
            Ok(DependsOnEffect::Extent {
                ptr_param: ptr.to_owned(),
                ptr_index: param_index(ptr)?,
                len_param: len.to_owned(),
                len_index: param_index(len)?,
            })
        }
        _ => Err(format!(
            "unsupported `quant #depends_on` effect `{head}` (expected `initialized`, `custody`, `nonneg`, `range`, `in_bounds`, or `extent`)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_one(src: &str) -> Result<DependsOnContractTable, String> {
        let name = "test.qv".to_owned();
        let text = src.to_owned();
        load_depends_on_contracts([(&name, &text)])
    }

    #[test]
    fn parses_single_and_block_depends_on_clauses() {
        let src = r#"
module contract;

extern fn parse_subseconds(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on flb_strptime(_, _, _) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn consume_buffer(base: ptr<const, u8>, ptr: ptr<const, u8>, buf: ptr<mut, u8>, sz: usize) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on {
        flb_read_file(_, #buf, #sz) when ret == 0 ensures initialized(#buf);
        flb_read_file(_, #buf, #sz) when ret == 0 ensures custody(#buf);
        flb_read_file(_, #buf, #sz) when ret == 0 ensures extent(#buf, #sz);
        strchr(#base, _) -> #ptr when ret != null ensures in_bounds(#ptr, #base);
        flb_utf8_len(#base) ensures range(#sz, 1..6);
    };
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(ptr);
    ensures normal resource_borrowed(buf);
    ensures normal resource_return_none();
};
"#;
        let table = load_one(src).expect("valid depends_on contracts");
        let ps = table.get("parse_subseconds").expect("parse_subseconds");
        assert_eq!(ps.clauses.len(), 1);
        assert_eq!(ps.clauses[0].producer, "flb_strptime");
        assert_eq!(ps.clauses[0].return_binding, Some(("p".to_owned(), 0)));
        assert_eq!(
            ps.clauses[0].condition,
            Some(DependsOnCondition::RetNonNull)
        );
        assert_eq!(
            ps.clauses[0].effect,
            DependsOnEffect::NonNegative {
                param: "len".to_owned(),
                param_index: 1,
            }
        );

        let cb = table.get("consume_buffer").expect("consume_buffer");
        assert_eq!(cb.clauses.len(), 5);
        assert_eq!(
            cb.clauses[0].effect,
            DependsOnEffect::Initialized {
                param: "buf".to_owned(),
                param_index: 2,
            }
        );
        assert_eq!(
            cb.clauses[3].effect,
            DependsOnEffect::InBounds {
                ptr_param: "ptr".to_owned(),
                ptr_index: 1,
                base_param: "base".to_owned(),
                base_index: 0,
            }
        );
        assert_eq!(
            cb.clauses[4].effect,
            DependsOnEffect::Range {
                param: "sz".to_owned(),
                param_index: 3,
                lo: 1,
                hi: 6,
            }
        );
    }

    #[test]
    fn rejects_unknown_formal_self_dependency_cycle_and_inverted_range() {
        // Unknown formal `#ghost`
        let err = load_one(
            r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on prod(_) when ret == 0 ensures nonneg(#ghost);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap_err();
        assert!(err.contains("unknown parameter `#ghost`"), "{err}");

        // Self-dependency `f -> f`
        let err = load_one(
            r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on f(#x) when ret == 0 ensures nonneg(#x);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap_err();
        assert!(err.contains("self-dependency"), "{err}");

        // 2-node cycle `a -> b -> a`
        let err = load_one(
            r#"
module contract;
extern fn a(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on b(#x) when ret == 0 ensures nonneg(#x);
    ensures normal resource_return_none();
};
extern fn b(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on a(#x) when ret == 0 ensures nonneg(#x);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap_err();
        assert!(err.contains("depends-on-contract-cycle"), "{err}");

        // Inverted range `10..2`
        let err = load_one(
            r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on prod(_) ensures range(#x, 10..2);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap_err();
        assert!(err.contains("inverted range"), "{err}");

        // Missing `ensures`
        let err = load_one(
            r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on prod(#x) when ret == 0;
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap_err();
        assert!(err.contains("missing required `ensures"), "{err}");
    }
}
