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

//! Card **FST1 (`FRAGMENT-SYMBOL-TABLE`)** — deterministic per-fragment symbol
//! tables, per-unit symbol summaries, and cross-unit undefined symbol listings
//! (`docs/plans/fragment-linking/README.md`).
//!
//! # Model
//!
//! Every extracted [`FunctionFragment`] carries a deterministic
//! [`FragmentSymbolTable`] recording:
//!
//! - Defined symbols (at minimum, the fragment's own function definition with
//!   its [`FragmentSymbolBinding`] and [`FragmentSymbolVisibility`]).
//! - Undefined symbols referenced by the fragment — direct callees
//!   ([`FragmentSymbolKind::Function`]), external/file-scope globals
//!   ([`FragmentSymbolKind::Global`]), record-field pointer/member accesses
//!   ([`FragmentSymbolKind::RecordField`]), and callback slot invocations
//!   ([`FragmentSymbolKind::CallbackSlot`]) — each with its [`SymbolUseSite`]s
//!   and [`WaitingObligationKind`].
//! - A canonical SHA-256 digest (`table_sha256`) over the sorted defined and
//!   undefined symbol tables.
//!
//! # Fail-closed invariants
//!
//! - Extraction and listing move **zero** verdicts: they record symbols and
//!   waiting obligations only and never fabricate safety or drop unknowns.
//! - Same-unit resolution ([`summarize_unit_symbols`]) resolves a symbol only
//!   when the same translation unit provides an `Internal` or `External`
//!   definition; `Weak` and `Common` definitions are refused.
//! - Cross-unit resolution ([`list_undefined_symbols`]) resolves an undefined
//!   symbol only when a **unique** `External` definition exists across the
//!   supplied units; `Internal`, `Weak`, `Common`, and duplicate `External`
//!   definitions never resolve cross-unit references.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::fragment_partial_link::{SymbolBinding, SymbolVisibility};
use crate::function_fragment::{FragmentToken, FunctionFragment, FunctionLinkage};

/// Kind of symbol tracked in a [`FragmentSymbolTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FragmentSymbolKind {
    Function,
    Global,
    RecordField,
    CallbackSlot,
}

impl FragmentSymbolKind {
    /// Canonical stable string label for this symbol kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Global => "global",
            Self::RecordField => "record_field",
            Self::CallbackSlot => "callback_slot",
        }
    }
}

impl fmt::Display for FragmentSymbolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Linker-style binding of a symbol entry.
///
/// Only [`FragmentSymbolBinding::External`] may resolve cross-unit references;
/// `Internal` resolves only within the defining translation unit; `Weak` and
/// `Common` are refused fail-closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FragmentSymbolBinding {
    Internal,
    External,
    Weak,
    Common,
}

impl FragmentSymbolBinding {
    /// Returns `true` if this binding may resolve references within the same
    /// translation unit (`Internal` or `External`).
    #[must_use]
    pub const fn is_unit_internal_resolvable(self) -> bool {
        matches!(self, Self::Internal | Self::External)
    }

    /// Returns `true` if this binding may resolve cross-unit references
    /// (`External` only).
    #[must_use]
    pub const fn is_cross_unit_resolvable(self) -> bool {
        matches!(self, Self::External)
    }
}

impl From<FunctionLinkage> for FragmentSymbolBinding {
    fn from(linkage: FunctionLinkage) -> Self {
        match linkage {
            FunctionLinkage::Internal => Self::Internal,
            FunctionLinkage::External => Self::External,
        }
    }
}

impl From<FragmentSymbolBinding> for SymbolBinding {
    fn from(binding: FragmentSymbolBinding) -> Self {
        match binding {
            FragmentSymbolBinding::Internal => Self::Internal,
            FragmentSymbolBinding::External => Self::External,
            FragmentSymbolBinding::Weak => Self::Weak,
            FragmentSymbolBinding::Common => Self::Common,
        }
    }
}

impl From<SymbolBinding> for FragmentSymbolBinding {
    fn from(binding: SymbolBinding) -> Self {
        match binding {
            SymbolBinding::Internal => Self::Internal,
            SymbolBinding::External => Self::External,
            SymbolBinding::Weak => Self::Weak,
            SymbolBinding::Common => Self::Common,
        }
    }
}

/// Linker-style visibility of a symbol entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FragmentSymbolVisibility {
    Default,
    Hidden,
}

impl From<FragmentSymbolVisibility> for SymbolVisibility {
    fn from(visibility: FragmentSymbolVisibility) -> Self {
        match visibility {
            FragmentSymbolVisibility::Default => Self::Default,
            FragmentSymbolVisibility::Hidden => Self::Hidden,
        }
    }
}

impl From<SymbolVisibility> for FragmentSymbolVisibility {
    fn from(visibility: SymbolVisibility) -> Self {
        match visibility {
            SymbolVisibility::Default => Self::Default,
            SymbolVisibility::Hidden => Self::Hidden,
        }
    }
}

/// Kind of verification obligation waiting on a symbol use site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WaitingObligationKind {
    CalleeContract,
    GlobalOwnership,
    RecordFieldOwnership,
    CallbackContract,
    Other(String),
}

/// A single relocation-style use site of a symbol inside a function fragment.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SymbolUseSite {
    pub cfg_node: Option<usize>,
    pub line: usize,
    pub operand: String,
    pub obligation: WaitingObligationKind,
}

/// A defined or undefined symbol entry recorded in a fragment or unit table.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FragmentSymbolEntry {
    pub name: String,
    pub kind: FragmentSymbolKind,
    pub binding: FragmentSymbolBinding,
    pub visibility: FragmentSymbolVisibility,
    pub defined: bool,
    pub unit_label: String,
    pub definition_line: Option<usize>,
    pub use_sites: Vec<SymbolUseSite>,
}

/// Deterministic symbol table extracted from a single [`FunctionFragment`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FragmentSymbolTable {
    pub unit_label: String,
    pub function: String,
    pub defined: Vec<FragmentSymbolEntry>,
    pub undefined: Vec<FragmentSymbolEntry>,
    pub table_sha256: String,
}

/// Unit-level symbol summary obtained by resolving unit-internal definitions
/// against unit-internal uses across all fragments in one translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitSymbolSummary {
    pub unit_label: String,
    pub defined: Vec<FragmentSymbolEntry>,
    pub undefined: Vec<FragmentSymbolEntry>,
}

/// Aggregated cross-unit listing row for one unresolved symbol.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnresolvedSymbolRow {
    pub name: String,
    pub kind: FragmentSymbolKind,
    pub referencing_units: Vec<String>,
    pub use_site_count: usize,
    pub obligations: Vec<WaitingObligationKind>,
}

/// Corpus-wide listing of symbols that remain undefined after cross-unit
/// `External` resolution.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UndefinedSymbolListing {
    pub total_units: usize,
    pub total_defined: usize,
    pub total_undefined: usize,
    pub undefined_by_kind: BTreeMap<String, usize>,
    pub unresolved: Vec<UnresolvedSymbolRow>,
}

/// Compute the canonical SHA-256 hex digest over sorted `defined` and
/// `undefined` symbol entries.
#[must_use]
pub fn compute_table_sha256(
    defined: &[FragmentSymbolEntry],
    undefined: &[FragmentSymbolEntry],
) -> String {
    let mut def_sorted: Vec<FragmentSymbolEntry> = defined.to_vec();
    for entry in &mut def_sorted {
        entry.use_sites.sort();
        entry.use_sites.dedup();
    }
    def_sorted.sort();

    let mut undef_sorted: Vec<FragmentSymbolEntry> = undefined.to_vec();
    for entry in &mut undef_sorted {
        entry.use_sites.sort();
        entry.use_sites.dedup();
    }
    undef_sorted.sort();

    let payload = serde_json::to_vec(&(&def_sorted, &undef_sorted))
        .expect("FragmentSymbolEntry JSON serialization is infallible");
    qcore_schemas::sha256_hex(&payload)
}

/// Extract a deterministic [`FragmentSymbolTable`] from one
/// [`FunctionFragment`].
///
/// Pure symbol extraction: never modifies or promotes any verdict.
#[must_use]
pub fn extract_fragment_symbol_table(fragment: &FunctionFragment) -> FragmentSymbolTable {
    let unit_label = fragment.unit_identity.unit_label.clone();

    // Map source line -> smallest CFG node index when a CFG is present.
    let mut line_to_cfg_node: BTreeMap<usize, usize> = BTreeMap::new();
    if let Some(cfg) = &fragment.cfg {
        for (idx, node) in cfg.nodes.iter().enumerate() {
            line_to_cfg_node.entry(node.line).or_insert(idx);
        }
    }

    // Split tokens into declaration header and body (at the first `{`).
    let body_start = fragment
        .tokens
        .iter()
        .position(|t| t.text == "{")
        .unwrap_or(0);
    let header_tokens = &fragment.tokens[..body_start];
    let body_tokens = &fragment.tokens[body_start..];

    let visibility = detect_visibility(header_tokens);
    let binding = FragmentSymbolBinding::from(fragment.linkage);

    let mut self_use_sites: BTreeSet<SymbolUseSite> = BTreeSet::new();
    let mut undefined_sites: BTreeMap<(FragmentSymbolKind, String), BTreeSet<SymbolUseSite>> =
        BTreeMap::new();

    // Seed every direct callee (other than self-recursion) so it is always
    // recorded as an undefined Function symbol even if its token slice is empty.
    let direct_callee_set: BTreeSet<&str> =
        fragment.direct_callees.iter().map(String::as_str).collect();
    for callee in &direct_callee_set {
        if *callee != fragment.function.as_str() {
            undefined_sites
                .entry((FragmentSymbolKind::Function, (*callee).to_owned()))
                .or_default();
        }
    }

    // Collect local identifiers (parameters, local variable declarations,
    // typedef/cast type names, labels) so global scanning stays conservative.
    let mut local_names: BTreeSet<String> = collect_header_params(header_tokens);
    let (body_locals, body_types, body_labels) = collect_body_declared_names(body_tokens);
    local_names.extend(body_locals);
    let mut non_global_names: BTreeSet<String> = local_names;
    non_global_names.extend(body_types);
    non_global_names.extend(body_labels);

    // Track token indices consumed by `(*fn)(` callback invocations so the
    // inner identifier is not double-counted as a Global.
    let mut callback_fn_indices: BTreeSet<usize> = BTreeSet::new();

    // Pass 1: direct callees, record-field accesses, and callback invocations.
    let len = body_tokens.len();
    for i in 0..len {
        let tok = &body_tokens[i];
        let text = tok.text.as_str();

        // Pattern A: `(*fn)(` callback invocation.
        if text == "("
            && i + 4 < len
            && body_tokens[i + 1].text == "*"
            && is_identifier(&body_tokens[i + 2].text)
            && !is_c_keyword(&body_tokens[i + 2].text)
            && body_tokens[i + 3].text == ")"
            && body_tokens[i + 4].text == "("
        {
            let cb_tok = &body_tokens[i + 2];
            callback_fn_indices.insert(i + 2);
            undefined_sites
                .entry((FragmentSymbolKind::CallbackSlot, cb_tok.text.clone()))
                .or_default()
                .insert(SymbolUseSite {
                    cfg_node: line_to_cfg_node.get(&cb_tok.line).copied(),
                    line: cb_tok.line,
                    operand: format!("(*{})()", cb_tok.text),
                    obligation: WaitingObligationKind::CallbackContract,
                });
            continue;
        }

        // Pattern B: `->field` / `.field` member access or callback invocation.
        if (text == "->" || text == ".") && i + 1 < len {
            let field_tok = &body_tokens[i + 1];
            let field_name = field_tok.text.as_str();
            if is_identifier(field_name) && !is_c_keyword(field_name) {
                let is_call = body_tokens.get(i + 2).map(|t| t.text.as_str()) == Some("(");
                let base_prefix = if i >= 1
                    && is_identifier(&body_tokens[i - 1].text)
                    && !is_c_keyword(&body_tokens[i - 1].text)
                {
                    body_tokens[i - 1].text.as_str()
                } else {
                    ""
                };
                if is_call {
                    let operand = if base_prefix.is_empty() {
                        format!("{text}{field_name}()")
                    } else {
                        format!("{base_prefix}{text}{field_name}()")
                    };
                    undefined_sites
                        .entry((FragmentSymbolKind::CallbackSlot, field_name.to_owned()))
                        .or_default()
                        .insert(SymbolUseSite {
                            cfg_node: line_to_cfg_node.get(&field_tok.line).copied(),
                            line: field_tok.line,
                            operand,
                            obligation: WaitingObligationKind::CallbackContract,
                        });
                } else {
                    let operand = if base_prefix.is_empty() {
                        format!("{text}{field_name}")
                    } else {
                        format!("{base_prefix}{text}{field_name}")
                    };
                    undefined_sites
                        .entry((FragmentSymbolKind::RecordField, field_name.to_owned()))
                        .or_default()
                        .insert(SymbolUseSite {
                            cfg_node: line_to_cfg_node.get(&field_tok.line).copied(),
                            line: field_tok.line,
                            operand,
                            obligation: WaitingObligationKind::RecordFieldOwnership,
                        });
                }
            }
            continue;
        }

        // Pattern C: direct function call `callee(`.
        if is_identifier(text)
            && !is_c_keyword(text)
            && body_tokens.get(i + 1).map(|t| t.text.as_str()) == Some("(")
            && !matches!(
                i.checked_sub(1)
                    .and_then(|p| body_tokens.get(p))
                    .map(|t| t.text.as_str()),
                Some("->" | ".")
            )
            && direct_callee_set.contains(text)
        {
            let site = SymbolUseSite {
                cfg_node: line_to_cfg_node.get(&tok.line).copied(),
                line: tok.line,
                operand: format!("{text}()"),
                obligation: WaitingObligationKind::CalleeContract,
            };
            if text == fragment.function.as_str() {
                self_use_sites.insert(site);
            } else {
                undefined_sites
                    .entry((FragmentSymbolKind::Function, text.to_owned()))
                    .or_default()
                    .insert(site);
            }
        }
    }

    // Pass 2: conservatively identify external/global identifiers.
    for i in 0..len {
        if callback_fn_indices.contains(&i) {
            continue;
        }
        let tok = &body_tokens[i];
        let text = tok.text.as_str();
        if !is_identifier(text)
            || is_c_keyword(text)
            || is_c_type_or_qualifier_keyword(text)
            || is_standard_c_constant(text)
        {
            continue;
        }
        if text == fragment.function.as_str()
            || direct_callee_set.contains(text)
            || non_global_names.contains(text)
        {
            continue;
        }
        let prev = i
            .checked_sub(1)
            .and_then(|p| body_tokens.get(p))
            .map(|t| t.text.as_str());
        let next = body_tokens.get(i + 1).map(|t| t.text.as_str());

        // Skip member names, record/enum tags, direct calls, and goto labels.
        if matches!(
            prev,
            Some("->" | "." | "struct" | "union" | "enum" | "goto")
        ) {
            continue;
        }
        if matches!(next, Some("(")) {
            continue;
        }

        undefined_sites
            .entry((FragmentSymbolKind::Global, text.to_owned()))
            .or_default()
            .insert(SymbolUseSite {
                cfg_node: line_to_cfg_node.get(&tok.line).copied(),
                line: tok.line,
                operand: text.to_owned(),
                obligation: WaitingObligationKind::GlobalOwnership,
            });
    }

    // Also include static-storage publication destinations from LegacyCfg when
    // present and not shadowed by a local declaration.
    if let Some(cfg) = &fragment.cfg {
        for dest in &cfg.publications.destinations {
            if is_identifier(dest)
                && !is_c_keyword(dest)
                && !non_global_names.contains(dest)
                && dest != &fragment.function
            {
                undefined_sites
                    .entry((FragmentSymbolKind::Global, dest.clone()))
                    .or_default();
            }
        }
    }

    let mut defined = vec![FragmentSymbolEntry {
        name: fragment.function.clone(),
        kind: FragmentSymbolKind::Function,
        binding,
        visibility,
        defined: true,
        unit_label: unit_label.clone(),
        definition_line: Some(fragment.definition_line),
        use_sites: self_use_sites.into_iter().collect(),
    }];
    defined.sort();

    let mut undefined: Vec<FragmentSymbolEntry> = undefined_sites
        .into_iter()
        .map(|((kind, name), sites)| FragmentSymbolEntry {
            name,
            kind,
            binding: FragmentSymbolBinding::External,
            visibility: FragmentSymbolVisibility::Default,
            defined: false,
            unit_label: unit_label.clone(),
            definition_line: None,
            use_sites: sites.into_iter().collect(),
        })
        .collect();
    undefined.sort();

    let table_sha256 = compute_table_sha256(&defined, &undefined);

    FragmentSymbolTable {
        unit_label,
        function: fragment.function.clone(),
        defined,
        undefined,
        table_sha256,
    }
}

/// Summarize all [`FragmentSymbolTable`]s belonging to one translation unit.
///
/// Resolves unit-internal definitions (`Internal` or `External`) against
/// unit-internal uses: any symbol defined in this unit with `Internal` or
/// `External` binding is listed in `defined` (absorbing unit-internal use
/// sites) and removed from unit-external `undefined`. `Weak` and `Common`
/// definitions do not resolve unit-internal undefined references (fail-closed).
#[must_use]
pub fn summarize_unit_symbols(
    unit_label: &str,
    tables: &[FragmentSymbolTable],
) -> UnitSymbolSummary {
    let mut defined_map: BTreeMap<(FragmentSymbolKind, String), FragmentSymbolEntry> =
        BTreeMap::new();
    let mut undefined_map: BTreeMap<(FragmentSymbolKind, String), FragmentSymbolEntry> =
        BTreeMap::new();

    for table in tables {
        for entry in &table.defined {
            let key = (entry.kind, entry.name.clone());
            defined_map
                .entry(key)
                .and_modify(|existing| {
                    merge_use_sites(&mut existing.use_sites, &entry.use_sites);
                    existing.definition_line =
                        min_option(existing.definition_line, entry.definition_line);
                    // Preserve the more restrictive binding deterministically.
                    existing.binding = merge_same_unit_binding(existing.binding, entry.binding);
                    if entry.visibility == FragmentSymbolVisibility::Hidden {
                        existing.visibility = FragmentSymbolVisibility::Hidden;
                    }
                })
                .or_insert_with(|| {
                    let mut cloned = entry.clone();
                    cloned.unit_label = unit_label.to_owned();
                    cloned.defined = true;
                    cloned.use_sites.sort();
                    cloned.use_sites.dedup();
                    cloned
                });
        }

        for entry in &table.undefined {
            let key = (entry.kind, entry.name.clone());
            undefined_map
                .entry(key)
                .and_modify(|existing| {
                    merge_use_sites(&mut existing.use_sites, &entry.use_sites);
                })
                .or_insert_with(|| {
                    let mut cloned = entry.clone();
                    cloned.unit_label = unit_label.to_owned();
                    cloned.defined = false;
                    cloned.definition_line = None;
                    cloned.use_sites.sort();
                    cloned.use_sites.dedup();
                    cloned
                });
        }
    }

    // Resolve unit-internal uses against unit-internal `Internal`/`External`
    // definitions.
    let resolved_keys: Vec<(FragmentSymbolKind, String)> = undefined_map
        .keys()
        .filter(|key| {
            defined_map
                .get(*key)
                .is_some_and(|def| def.defined && def.binding.is_unit_internal_resolvable())
        })
        .cloned()
        .collect();

    for key in resolved_keys {
        if let Some(undef_entry) = undefined_map.remove(&key)
            && let Some(def_entry) = defined_map.get_mut(&key)
        {
            merge_use_sites(&mut def_entry.use_sites, &undef_entry.use_sites);
        }
    }

    let mut defined: Vec<FragmentSymbolEntry> = defined_map.into_values().collect();
    defined.sort();

    let mut undefined: Vec<FragmentSymbolEntry> = undefined_map.into_values().collect();
    undefined.sort();

    UnitSymbolSummary {
        unit_label: unit_label.to_owned(),
        defined,
        undefined,
    }
}

/// Aggregate [`UnitSymbolSummary`] records across a set of translation units
/// and list every symbol that remains unresolved.
///
/// Fail-closed rules:
/// - Only an `External` definition resolves cross-unit undefined symbols.
/// - `Internal`, `Weak`, and `Common` definitions never resolve cross-unit
///   undefined symbols.
/// - Duplicate `External` definitions of the same `(kind, name)` from multiple
///   distinct units are refused fail-closed (the symbol remains in
///   `unresolved`).
#[must_use]
pub fn list_undefined_symbols(units: &[UnitSymbolSummary]) -> UndefinedSymbolListing {
    let total_units = units.len();
    let mut total_defined = 0usize;

    // Track distinct defining units for `External` definitions per (kind, name).
    let mut external_definers: BTreeMap<(FragmentSymbolKind, String), BTreeSet<String>> =
        BTreeMap::new();
    // Track any Weak or Common definitions that conflict with a symbol.
    let mut weak_or_common_symbols: BTreeSet<(FragmentSymbolKind, String)> = BTreeSet::new();

    for unit in units {
        total_defined = total_defined.saturating_add(unit.defined.len());
        for def in &unit.defined {
            if !def.defined {
                continue;
            }
            let key = (def.kind, def.name.clone());
            match def.binding {
                FragmentSymbolBinding::External => {
                    external_definers
                        .entry(key)
                        .or_default()
                        .insert(unit.unit_label.clone());
                }
                FragmentSymbolBinding::Weak | FragmentSymbolBinding::Common => {
                    weak_or_common_symbols.insert(key);
                }
                FragmentSymbolBinding::Internal => {
                    // Internal definitions are TU-local and never resolve
                    // cross-unit references.
                }
            }
        }
    }

    // Aggregate all undefined references across units.
    struct AggRow {
        referencing_units: BTreeSet<String>,
        use_site_count: usize,
        obligations: BTreeSet<WaitingObligationKind>,
    }

    let mut agg: BTreeMap<(FragmentSymbolKind, String), AggRow> = BTreeMap::new();

    for unit in units {
        for undef in &unit.undefined {
            let key = (undef.kind, undef.name.clone());
            // Resolved cross-unit if and only if there is a unique External
            // defining unit and no Weak/Common conflict.
            let is_uniquely_resolved = !weak_or_common_symbols.contains(&key)
                && external_definers
                    .get(&key)
                    .is_some_and(|definers| definers.len() == 1);
            if is_uniquely_resolved {
                continue;
            }

            let row = agg.entry(key).or_insert_with(|| AggRow {
                referencing_units: BTreeSet::new(),
                use_site_count: 0,
                obligations: BTreeSet::new(),
            });
            row.referencing_units.insert(unit.unit_label.clone());
            row.use_site_count = row.use_site_count.saturating_add(undef.use_sites.len());
            for site in &undef.use_sites {
                row.obligations.insert(site.obligation.clone());
            }
        }
    }

    let mut unresolved: Vec<UnresolvedSymbolRow> = agg
        .into_iter()
        .map(|((kind, name), row)| UnresolvedSymbolRow {
            name,
            kind,
            referencing_units: row.referencing_units.into_iter().collect(),
            use_site_count: row.use_site_count,
            obligations: row.obligations.into_iter().collect(),
        })
        .collect();
    unresolved.sort();

    let mut undefined_by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for row in &unresolved {
        *undefined_by_kind
            .entry(row.kind.as_str().to_owned())
            .or_insert(0) += 1;
    }

    let total_undefined = unresolved.len();

    UndefinedSymbolListing {
        total_units,
        total_defined,
        total_undefined,
        undefined_by_kind,
        unresolved,
    }
}

fn merge_use_sites(target: &mut Vec<SymbolUseSite>, incoming: &[SymbolUseSite]) {
    target.extend(incoming.iter().cloned());
    target.sort();
    target.dedup();
}

fn min_option(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn merge_same_unit_binding(
    a: FragmentSymbolBinding,
    b: FragmentSymbolBinding,
) -> FragmentSymbolBinding {
    // Fail-closed: if either is Weak or Common, keep the non-resolvable
    // binding; if either is Internal, keep Internal.
    match (a, b) {
        (FragmentSymbolBinding::Weak, _) | (_, FragmentSymbolBinding::Weak) => {
            FragmentSymbolBinding::Weak
        }
        (FragmentSymbolBinding::Common, _) | (_, FragmentSymbolBinding::Common) => {
            FragmentSymbolBinding::Common
        }
        (FragmentSymbolBinding::Internal, _) | (_, FragmentSymbolBinding::Internal) => {
            FragmentSymbolBinding::Internal
        }
        (FragmentSymbolBinding::External, FragmentSymbolBinding::External) => {
            FragmentSymbolBinding::External
        }
    }
}

fn detect_visibility(header_tokens: &[FragmentToken]) -> FragmentSymbolVisibility {
    let has_visibility = header_tokens
        .iter()
        .any(|t| t.text == "visibility" || t.text == "__visibility__");
    let has_hidden = header_tokens
        .iter()
        .any(|t| t.text == "\"hidden\"" || t.text == "hidden");
    if has_visibility && has_hidden {
        FragmentSymbolVisibility::Hidden
    } else {
        FragmentSymbolVisibility::Default
    }
}

fn collect_header_params(header_tokens: &[FragmentToken]) -> BTreeSet<String> {
    let mut params = BTreeSet::new();
    // Find the parameter list `(...)` closest to the end of the header.
    let Some(close_idx) = header_tokens.iter().rposition(|t| t.text == ")") else {
        return params;
    };
    let mut depth = 0usize;
    let mut open_idx = None;
    for i in (0..=close_idx).rev() {
        match header_tokens[i].text.as_str() {
            ")" => depth += 1,
            "(" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    open_idx = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(open_idx) = open_idx else {
        return params;
    };
    let inner = &header_tokens[open_idx + 1..close_idx];
    if inner.is_empty() {
        return params;
    }

    // Split top-level parameters on `,`.
    let mut start = 0usize;
    let mut paren_depth = 0usize;
    for i in 0..=inner.len() {
        let at_split = if i == inner.len() {
            true
        } else {
            match inner[i].text.as_str() {
                "(" => {
                    paren_depth += 1;
                    false
                }
                ")" => {
                    paren_depth = paren_depth.saturating_sub(1);
                    false
                }
                "," if paren_depth == 0 => true,
                _ => false,
            }
        };
        if at_split {
            extract_single_param_name(&inner[start..i], &mut params);
            start = i + 1;
        }
    }
    params
}

fn extract_single_param_name(slice: &[FragmentToken], out: &mut BTreeSet<String>) {
    if slice.is_empty() || (slice.len() == 1 && matches!(slice[0].text.as_str(), "void" | "...")) {
        return;
    }
    // Function-pointer parameter: `ret (*name)(args...)`.
    for i in 0..slice.len().saturating_sub(3) {
        if slice[i].text == "("
            && slice[i + 1].text == "*"
            && is_identifier(&slice[i + 2].text)
            && !is_c_keyword(&slice[i + 2].text)
            && !is_c_type_or_qualifier_keyword(&slice[i + 2].text)
            && slice[i + 3].text == ")"
        {
            out.insert(slice[i + 2].text.clone());
            return;
        }
    }
    // Regular parameter: strip trailing `[...]` array declarators and take the
    // trailing identifier if preceded by at least one type token.
    let mut end = slice.len();
    while end > 0 && slice[end - 1].text == "]" {
        let mut bdepth = 0usize;
        while end > 0 {
            end -= 1;
            match slice[end].text.as_str() {
                "]" => bdepth += 1,
                "[" => {
                    bdepth = bdepth.saturating_sub(1);
                    if bdepth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if end >= 2 {
        let candidate = slice[end - 1].text.as_str();
        if is_identifier(candidate)
            && !is_c_keyword(candidate)
            && !is_c_type_or_qualifier_keyword(candidate)
        {
            out.insert(candidate.to_owned());
        }
    }
}

/// Conservatively collect local variable names, typedef/cast type names, and
/// statement labels declared inside `body_tokens`.
fn collect_body_declared_names(
    body_tokens: &[FragmentToken],
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut locals = BTreeSet::new();
    let mut types = BTreeSet::new();
    let mut labels = BTreeSet::new();
    let len = body_tokens.len();

    // Scan casts `(type_ident *)` and `sizeof(type_ident)` for type names, and
    // `goto label` for labels.
    for i in 0..len {
        let text = body_tokens[i].text.as_str();
        if text == "goto"
            && i + 1 < len
            && is_identifier(&body_tokens[i + 1].text)
            && !is_c_keyword(&body_tokens[i + 1].text)
        {
            labels.insert(body_tokens[i + 1].text.clone());
        }
        if text == "("
            && i + 3 < len
            && is_identifier(&body_tokens[i + 1].text)
            && !is_c_keyword(&body_tokens[i + 1].text)
            && body_tokens[i + 2].text == "*"
            && body_tokens[i + 3].text == ")"
        {
            types.insert(body_tokens[i + 1].text.clone());
        }
        if text == "sizeof"
            && i + 3 < len
            && body_tokens[i + 1].text == "("
            && is_identifier(&body_tokens[i + 2].text)
            && !is_c_keyword(&body_tokens[i + 2].text)
            && (body_tokens[i + 3].text == ")" || body_tokens[i + 3].text == "*")
        {
            // Only treat as a type if it's followed by `*` (e.g. `sizeof(foo_t *)`);
            // `sizeof(g_var)` could reference a global variable.
            if body_tokens[i + 3].text == "*" {
                types.insert(body_tokens[i + 2].text.clone());
            }
        }
    }

    // Walk statement-start positions (`{`, `;`, `for (`) to find local
    // declarations and statement labels.
    let mut i = 0usize;
    while i < len {
        let at_stmt_start = i == 0
            || matches!(body_tokens[i - 1].text.as_str(), "{" | ";" | "}")
            || (i >= 2 && body_tokens[i - 2].text == "for" && body_tokens[i - 1].text == "(");

        if !at_stmt_start {
            i += 1;
            continue;
        }

        let text = body_tokens[i].text.as_str();

        // Statement label: `ident :`
        if is_identifier(text)
            && !is_c_keyword(text)
            && body_tokens.get(i + 1).map(|t| t.text.as_str()) == Some(":")
        {
            labels.insert(text.to_owned());
            i += 2;
            continue;
        }

        // `extern ...;` inside a body declares an external symbol, NOT a local.
        if text == "extern" {
            i += 1;
            continue;
        }

        // Declaration starting with a C type/storage/qualifier keyword.
        if is_c_type_or_qualifier_keyword(text) {
            let mut j = i;
            while j < len {
                let t = body_tokens[j].text.as_str();
                if matches!(t, "struct" | "union" | "enum") {
                    j += 1;
                    if j < len && is_identifier(&body_tokens[j].text) {
                        j += 1;
                    }
                    continue;
                }
                if is_c_type_or_qualifier_keyword(t) || t == "*" {
                    j += 1;
                    continue;
                }
                break;
            }
            if j < len && is_identifier(&body_tokens[j].text) && !is_c_keyword(&body_tokens[j].text)
            {
                locals.insert(body_tokens[j].text.clone());
                collect_additional_declarators(body_tokens, j + 1, &mut locals);
            }
            i = j.max(i + 1);
            continue;
        }

        // Typedef-based declaration: `type_t *var ...` or `type_t var =/;`.
        if is_identifier(text) && !is_c_keyword(text) {
            let mut j = i + 1;
            while j < len
                && matches!(
                    body_tokens[j].text.as_str(),
                    "*" | "const" | "volatile" | "restrict"
                )
            {
                j += 1;
            }
            if j < len
                && is_identifier(&body_tokens[j].text)
                && !is_c_keyword(&body_tokens[j].text)
                && matches!(
                    body_tokens.get(j + 1).map(|t| t.text.as_str()),
                    Some(";" | "=" | "," | "[")
                )
            {
                types.insert(text.to_owned());
                locals.insert(body_tokens[j].text.clone());
                collect_additional_declarators(body_tokens, j + 1, &mut locals);
                i = j + 1;
                continue;
            }
        }

        i += 1;
    }

    (locals, types, labels)
}

/// Collect additional comma-separated declarators in the same declaration
/// statement (e.g. `int a = 1, *b = NULL, c;`).
fn collect_additional_declarators(
    tokens: &[FragmentToken],
    start: usize,
    locals: &mut BTreeSet<String>,
) {
    let mut i = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    while i < tokens.len() {
        match tokens[i].text.as_str() {
            ";" if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => break,
            "(" => paren_depth += 1,
            ")" => paren_depth = paren_depth.saturating_sub(1),
            "[" => bracket_depth += 1,
            "]" => bracket_depth = bracket_depth.saturating_sub(1),
            "{" => brace_depth += 1,
            "}" => {
                if brace_depth == 0 {
                    break;
                }
                brace_depth -= 1;
            }
            "," if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                let mut k = i + 1;
                while k < tokens.len()
                    && matches!(
                        tokens[k].text.as_str(),
                        "*" | "const" | "volatile" | "restrict"
                    )
                {
                    k += 1;
                }
                if k < tokens.len()
                    && is_identifier(&tokens[k].text)
                    && !is_c_keyword(&tokens[k].text)
                {
                    locals.insert(tokens[k].text.clone());
                }
            }
            _ => {}
        }
        i += 1;
    }
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_c_keyword(text: &str) -> bool {
    matches!(
        text,
        "if" | "else"
            | "while"
            | "for"
            | "do"
            | "switch"
            | "case"
            | "default"
            | "return"
            | "sizeof"
            | "_Alignof"
            | "alignof"
            | "typeof"
            | "__typeof__"
            | "_Generic"
            | "_Static_assert"
            | "static_assert"
            | "goto"
            | "break"
            | "continue"
    )
}

fn is_c_type_or_qualifier_keyword(text: &str) -> bool {
    matches!(
        text,
        "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "bool"
            | "_Bool"
            | "struct"
            | "union"
            | "enum"
            | "const"
            | "volatile"
            | "restrict"
            | "__restrict"
            | "__restrict__"
            | "static"
            | "extern"
            | "auto"
            | "register"
            | "inline"
            | "__inline"
            | "__inline__"
            | "typedef"
            | "_Atomic"
            | "size_t"
            | "ssize_t"
            | "ptrdiff_t"
            | "intptr_t"
            | "uintptr_t"
            | "int8_t"
            | "uint8_t"
            | "int16_t"
            | "uint16_t"
            | "int32_t"
            | "uint32_t"
            | "int64_t"
            | "uint64_t"
            | "__SIZE_TYPE__"
    )
}

fn is_standard_c_constant(text: &str) -> bool {
    matches!(
        text,
        "NULL"
            | "true"
            | "false"
            | "__func__"
            | "__FUNCTION__"
            | "__PRETTY_FUNCTION__"
            | "__LINE__"
            | "__FILE__"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::function_fragment::{TypedFunctionAudit, UnitIdentity};
    use qcore_schemas::verdict::Verdict;

    fn test_identity(unit_label: &str) -> UnitIdentity {
        UnitIdentity {
            unit_label: unit_label.to_owned(),
            source_path: format!("src/{unit_label}"),
            raw_source_sha256: "1111111111111111".to_owned(),
            preprocessed_sha256: Some("2222222222222222".to_owned()),
            compile_task_sha256: "3333333333333333".to_owned(),
            dialect: "C11".to_owned(),
        }
    }

    fn toks(pairs: &[(&str, usize)]) -> Vec<FragmentToken> {
        pairs
            .iter()
            .map(|(text, line)| FragmentToken {
                text: (*text).to_owned(),
                line: *line,
            })
            .collect()
    }

    fn make_fragment(
        unit_label: &str,
        function: &str,
        linkage: FunctionLinkage,
        definition_line: usize,
        direct_callees: &[&str],
        tokens: Vec<FragmentToken>,
    ) -> FunctionFragment {
        FunctionFragment {
            unit_identity: test_identity(unit_label),
            function: function.to_owned(),
            linkage,
            definition_line,
            direct_callees: direct_callees.iter().map(|s| (*s).to_owned()).collect(),
            tokens,
            cfg: None,
            cfg_refusal: None,
            typed_audit: None,
        }
    }

    fn entry(
        name: &str,
        kind: FragmentSymbolKind,
        binding: FragmentSymbolBinding,
        defined: bool,
        unit_label: &str,
        obligation: Option<WaitingObligationKind>,
    ) -> FragmentSymbolEntry {
        let use_sites = match obligation {
            Some(ob) => vec![SymbolUseSite {
                cfg_node: None,
                line: 10,
                operand: name.to_owned(),
                obligation: ob,
            }],
            None => Vec::new(),
        };
        FragmentSymbolEntry {
            name: name.to_owned(),
            kind,
            binding,
            visibility: FragmentSymbolVisibility::Default,
            defined,
            unit_label: unit_label.to_owned(),
            definition_line: defined.then_some(5),
            use_sites,
        }
    }

    #[test]
    fn extracts_all_four_symbol_kinds_and_use_sites() {
        let tokens = toks(&[
            ("static", 1),
            ("int", 1),
            ("dispatch", 1),
            ("(", 1),
            ("struct", 1),
            ("ctx", 1),
            ("*", 1),
            ("c", 1),
            (",", 1),
            ("void", 1),
            ("(", 1),
            ("*", 1),
            ("on_done", 1),
            (")", 1),
            ("(", 1),
            ("void", 1),
            ("*", 1),
            (")", 1),
            (")", 1),
            ("{", 1),
            ("int", 2),
            ("local_rc", 2),
            ("=", 2),
            ("helper_fn", 2),
            ("(", 2),
            ("c", 2),
            ("->", 2),
            ("buf", 2),
            (")", 2),
            (";", 2),
            ("g_active", 3),
            ("=", 3),
            ("local_rc", 3),
            (";", 3),
            ("c", 4),
            ("->", 4),
            ("flush_cb", 4),
            ("(", 4),
            ("c", 4),
            (")", 4),
            (";", 4),
            ("(", 5),
            ("*", 5),
            ("on_done", 5),
            (")", 5),
            ("(", 5),
            ("NULL", 5),
            (")", 5),
            (";", 5),
            ("return", 6),
            ("local_rc", 6),
            (";", 6),
            ("}", 7),
        ]);
        let frag = make_fragment(
            "unit_a.c",
            "dispatch",
            FunctionLinkage::Internal,
            1,
            &["helper_fn"],
            tokens,
        );

        let table = extract_fragment_symbol_table(&frag);
        assert_eq!(table.unit_label, "unit_a.c");
        assert_eq!(table.function, "dispatch");
        assert_eq!(table.defined.len(), 1);
        assert_eq!(table.defined[0].name, "dispatch");
        assert_eq!(table.defined[0].kind, FragmentSymbolKind::Function);
        assert_eq!(table.defined[0].binding, FragmentSymbolBinding::Internal);
        assert!(table.defined[0].defined);
        assert_eq!(table.defined[0].definition_line, Some(1));

        let find_undef = |kind: FragmentSymbolKind, name: &str| {
            table
                .undefined
                .iter()
                .find(|e| e.kind == kind && e.name == name)
        };

        let callee = find_undef(FragmentSymbolKind::Function, "helper_fn")
            .expect("direct callee must be recorded");
        assert_eq!(callee.use_sites.len(), 1);
        assert_eq!(callee.use_sites[0].line, 2);
        assert_eq!(callee.use_sites[0].operand, "helper_fn()");
        assert_eq!(
            callee.use_sites[0].obligation,
            WaitingObligationKind::CalleeContract
        );

        let field = find_undef(FragmentSymbolKind::RecordField, "buf")
            .expect("record field must be recorded");
        assert_eq!(field.use_sites.len(), 1);
        assert_eq!(field.use_sites[0].line, 2);
        assert_eq!(field.use_sites[0].operand, "c->buf");
        assert_eq!(
            field.use_sites[0].obligation,
            WaitingObligationKind::RecordFieldOwnership
        );

        let global = find_undef(FragmentSymbolKind::Global, "g_active")
            .expect("global identifier must be recorded");
        assert_eq!(global.use_sites.len(), 1);
        assert_eq!(global.use_sites[0].line, 3);
        assert_eq!(
            global.use_sites[0].obligation,
            WaitingObligationKind::GlobalOwnership
        );

        let member_cb = find_undef(FragmentSymbolKind::CallbackSlot, "flush_cb")
            .expect("member callback slot must be recorded");
        assert_eq!(member_cb.use_sites[0].operand, "c->flush_cb()");
        assert_eq!(
            member_cb.use_sites[0].obligation,
            WaitingObligationKind::CallbackContract
        );

        let fn_ptr_cb = find_undef(FragmentSymbolKind::CallbackSlot, "on_done")
            .expect("function-pointer callback slot must be recorded");
        assert_eq!(fn_ptr_cb.use_sites[0].operand, "(*on_done)()");
        assert_eq!(
            fn_ptr_cb.use_sites[0].obligation,
            WaitingObligationKind::CallbackContract
        );

        // Local variables and parameters must NOT be misclassified as globals.
        assert!(find_undef(FragmentSymbolKind::Global, "local_rc").is_none());
        assert!(find_undef(FragmentSymbolKind::Global, "c").is_none());
        assert!(find_undef(FragmentSymbolKind::Global, "on_done").is_none());
    }

    #[test]
    fn dot_member_access_and_hidden_visibility_are_extracted() {
        let tokens = toks(&[
            ("__attribute__", 1),
            ("(", 1),
            ("(", 1),
            ("visibility", 1),
            ("(", 1),
            ("\"hidden\"", 1),
            (")", 1),
            (")", 1),
            (")", 1),
            ("void", 1),
            ("inspect", 1),
            ("(", 1),
            ("struct", 1),
            ("box", 1),
            ("b", 1),
            (")", 1),
            ("{", 1),
            ("b", 2),
            (".", 2),
            ("payload", 2),
            ("=", 2),
            ("NULL", 2),
            (";", 2),
            ("}", 3),
        ]);
        let frag = make_fragment(
            "unit_vis.c",
            "inspect",
            FunctionLinkage::External,
            1,
            &[],
            tokens,
        );
        let table = extract_fragment_symbol_table(&frag);
        assert_eq!(table.defined[0].binding, FragmentSymbolBinding::External);
        assert_eq!(
            table.defined[0].visibility,
            FragmentSymbolVisibility::Hidden
        );
        let field = table
            .undefined
            .iter()
            .find(|e| e.kind == FragmentSymbolKind::RecordField && e.name == "payload")
            .expect("dot field access must be extracted");
        assert_eq!(field.use_sites[0].operand, "b.payload");
    }

    #[test]
    fn same_unit_internal_definition_resolves_within_unit() {
        let caller_tokens = toks(&[
            ("int", 10),
            ("caller", 10),
            ("(", 10),
            ("void", 10),
            (")", 10),
            ("{", 10),
            ("return", 11),
            ("static_helper", 11),
            ("(", 11),
            (")", 11),
            (";", 11),
            ("}", 12),
        ]);
        let helper_tokens = toks(&[
            ("static", 1),
            ("int", 1),
            ("static_helper", 1),
            ("(", 1),
            ("void", 1),
            (")", 1),
            ("{", 1),
            ("return", 2),
            ("0", 2),
            (";", 2),
            ("}", 3),
        ]);
        let t_caller = extract_fragment_symbol_table(&make_fragment(
            "unit_a.c",
            "caller",
            FunctionLinkage::External,
            10,
            &["static_helper"],
            caller_tokens,
        ));
        let t_helper = extract_fragment_symbol_table(&make_fragment(
            "unit_a.c",
            "static_helper",
            FunctionLinkage::Internal,
            1,
            &[],
            helper_tokens,
        ));

        let summary = summarize_unit_symbols("unit_a.c", &[t_caller, t_helper]);
        assert!(
            summary.undefined.is_empty(),
            "same-unit Internal definition must resolve unit-internal call"
        );
        let helper_def = summary
            .defined
            .iter()
            .find(|e| e.name == "static_helper")
            .expect("static_helper remains in defined");
        assert_eq!(helper_def.binding, FragmentSymbolBinding::Internal);
        assert_eq!(helper_def.use_sites.len(), 1);
    }

    #[test]
    fn cross_unit_internal_definition_does_not_resolve() {
        let unit_a = UnitSymbolSummary {
            unit_label: "unit_a.c".to_owned(),
            defined: vec![entry(
                "priv_fn",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::Internal,
                true,
                "unit_a.c",
                None,
            )],
            undefined: Vec::new(),
        };
        let unit_b = UnitSymbolSummary {
            unit_label: "unit_b.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![entry(
                "priv_fn",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::External,
                false,
                "unit_b.c",
                Some(WaitingObligationKind::CalleeContract),
            )],
        };

        let listing = list_undefined_symbols(&[unit_a, unit_b]);
        assert_eq!(listing.total_units, 2);
        assert_eq!(listing.total_defined, 1);
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved.len(), 1);
        assert_eq!(listing.unresolved[0].name, "priv_fn");
        assert_eq!(listing.unresolved[0].referencing_units, vec!["unit_b.c"]);
    }

    #[test]
    fn weak_definition_is_refused_fail_closed() {
        let unit_def = UnitSymbolSummary {
            unit_label: "weak_provider.c".to_owned(),
            defined: vec![entry(
                "weak_hook",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::Weak,
                true,
                "weak_provider.c",
                None,
            )],
            undefined: Vec::new(),
        };
        let unit_use = UnitSymbolSummary {
            unit_label: "caller.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![entry(
                "weak_hook",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::External,
                false,
                "caller.c",
                Some(WaitingObligationKind::CalleeContract),
            )],
        };

        let listing = list_undefined_symbols(&[unit_def, unit_use]);
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved[0].name, "weak_hook");
        assert_eq!(listing.undefined_by_kind.get("function"), Some(&1));
    }

    #[test]
    fn common_definition_is_refused_fail_closed() {
        let unit_def = UnitSymbolSummary {
            unit_label: "common_provider.c".to_owned(),
            defined: vec![entry(
                "g_tentative",
                FragmentSymbolKind::Global,
                FragmentSymbolBinding::Common,
                true,
                "common_provider.c",
                None,
            )],
            undefined: Vec::new(),
        };
        let unit_use = UnitSymbolSummary {
            unit_label: "reader.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![entry(
                "g_tentative",
                FragmentSymbolKind::Global,
                FragmentSymbolBinding::External,
                false,
                "reader.c",
                Some(WaitingObligationKind::GlobalOwnership),
            )],
        };

        let listing = list_undefined_symbols(&[unit_def, unit_use]);
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved[0].name, "g_tentative");
        assert_eq!(listing.unresolved[0].kind, FragmentSymbolKind::Global);
        assert_eq!(listing.undefined_by_kind.get("global"), Some(&1));
    }

    #[test]
    fn duplicate_external_definitions_stay_unresolved_fail_closed() {
        let u1 = UnitSymbolSummary {
            unit_label: "u1.c".to_owned(),
            defined: vec![entry(
                "dup_sym",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::External,
                true,
                "u1.c",
                None,
            )],
            undefined: Vec::new(),
        };
        let u2 = UnitSymbolSummary {
            unit_label: "u2.c".to_owned(),
            defined: vec![entry(
                "dup_sym",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::External,
                true,
                "u2.c",
                None,
            )],
            undefined: Vec::new(),
        };
        let u3 = UnitSymbolSummary {
            unit_label: "u3.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![entry(
                "dup_sym",
                FragmentSymbolKind::Function,
                FragmentSymbolBinding::External,
                false,
                "u3.c",
                Some(WaitingObligationKind::CalleeContract),
            )],
        };

        let listing = list_undefined_symbols(&[u1, u2, u3]);
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved[0].name, "dup_sym");
    }

    #[test]
    fn cross_unit_external_definitions_resolve_function_global_and_callback() {
        let provider = UnitSymbolSummary {
            unit_label: "provider.c".to_owned(),
            defined: vec![
                entry(
                    "ext_fn",
                    FragmentSymbolKind::Function,
                    FragmentSymbolBinding::External,
                    true,
                    "provider.c",
                    None,
                ),
                entry(
                    "ext_global",
                    FragmentSymbolKind::Global,
                    FragmentSymbolBinding::External,
                    true,
                    "provider.c",
                    None,
                ),
                entry(
                    "ext_cb",
                    FragmentSymbolKind::CallbackSlot,
                    FragmentSymbolBinding::External,
                    true,
                    "provider.c",
                    None,
                ),
            ],
            undefined: Vec::new(),
        };
        let consumer = UnitSymbolSummary {
            unit_label: "consumer.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![
                entry(
                    "ext_fn",
                    FragmentSymbolKind::Function,
                    FragmentSymbolBinding::External,
                    false,
                    "consumer.c",
                    Some(WaitingObligationKind::CalleeContract),
                ),
                entry(
                    "ext_global",
                    FragmentSymbolKind::Global,
                    FragmentSymbolBinding::External,
                    false,
                    "consumer.c",
                    Some(WaitingObligationKind::GlobalOwnership),
                ),
                entry(
                    "ext_cb",
                    FragmentSymbolKind::CallbackSlot,
                    FragmentSymbolBinding::External,
                    false,
                    "consumer.c",
                    Some(WaitingObligationKind::CallbackContract),
                ),
                entry(
                    "still_missing",
                    FragmentSymbolKind::RecordField,
                    FragmentSymbolBinding::External,
                    false,
                    "consumer.c",
                    Some(WaitingObligationKind::RecordFieldOwnership),
                ),
            ],
        };

        let listing = list_undefined_symbols(&[provider, consumer]);
        assert_eq!(listing.total_units, 2);
        assert_eq!(listing.total_defined, 3);
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved.len(), 1);
        assert_eq!(listing.unresolved[0].name, "still_missing");
        assert_eq!(listing.unresolved[0].kind, FragmentSymbolKind::RecordField);
    }

    #[test]
    fn deterministic_ordering_and_table_sha256_stability() {
        let tokens_a = toks(&[
            ("void", 1),
            ("run", 1),
            ("(", 1),
            ("void", 1),
            (")", 1),
            ("{", 1),
            ("z_fn", 2),
            ("(", 2),
            (")", 2),
            (";", 2),
            ("a_fn", 3),
            ("(", 3),
            (")", 3),
            (";", 3),
            ("}", 4),
        ]);
        let frag_1 = make_fragment(
            "det.c",
            "run",
            FunctionLinkage::External,
            1,
            &["z_fn", "a_fn"],
            tokens_a.clone(),
        );
        let frag_2 = make_fragment(
            "det.c",
            "run",
            FunctionLinkage::External,
            1,
            &["a_fn", "z_fn"],
            tokens_a,
        );

        let table_1 = extract_fragment_symbol_table(&frag_1);
        let table_2 = extract_fragment_symbol_table(&frag_2);

        assert_eq!(table_1, table_2);
        assert_eq!(table_1.table_sha256, table_2.table_sha256);
        assert_eq!(table_1.table_sha256.len(), 64);
        let names: Vec<&str> = table_1.undefined.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_fn", "z_fn"]);
    }

    #[test]
    fn summarize_unit_symbols_is_independent_of_fragment_order() {
        let t1 = extract_fragment_symbol_table(&make_fragment(
            "order.c",
            "f1",
            FunctionLinkage::External,
            1,
            &["f2", "ext_x"],
            toks(&[
                ("void", 1),
                ("f1", 1),
                ("(", 1),
                (")", 1),
                ("{", 1),
                ("f2", 2),
                ("(", 2),
                (")", 2),
                (";", 2),
                ("ext_x", 3),
                ("(", 3),
                (")", 3),
                (";", 3),
                ("}", 4),
            ]),
        ));
        let t2 = extract_fragment_symbol_table(&make_fragment(
            "order.c",
            "f2",
            FunctionLinkage::Internal,
            10,
            &["ext_x"],
            toks(&[
                ("static", 10),
                ("void", 10),
                ("f2", 10),
                ("(", 10),
                (")", 10),
                ("{", 10),
                ("ext_x", 11),
                ("(", 11),
                (")", 11),
                (";", 11),
                ("}", 12),
            ]),
        ));

        let sum_12 = summarize_unit_symbols("order.c", &[t1.clone(), t2.clone()]);
        let sum_21 = summarize_unit_symbols("order.c", &[t2, t1]);
        assert_eq!(sum_12, sum_21);
        assert_eq!(sum_12.undefined.len(), 1);
        assert_eq!(sum_12.undefined[0].name, "ext_x");
        assert_eq!(sum_12.undefined[0].use_sites.len(), 2);
    }

    #[test]
    fn postcard_and_serde_json_round_trip_all_table_types() {
        let table = extract_fragment_symbol_table(&make_fragment(
            "rt.c",
            "entry_fn",
            FunctionLinkage::External,
            1,
            &["callee_fn"],
            toks(&[
                ("void", 1),
                ("entry_fn", 1),
                ("(", 1),
                ("struct", 1),
                ("s", 1),
                ("*", 1),
                ("p", 1),
                (")", 1),
                ("{", 1),
                ("callee_fn", 2),
                ("(", 2),
                ("p", 2),
                ("->", 2),
                ("fld", 2),
                (")", 2),
                (";", 2),
                ("g_ext", 3),
                ("=", 3),
                ("0", 3),
                (";", 3),
                ("p", 4),
                ("->", 4),
                ("cb", 4),
                ("(", 4),
                (")", 4),
                (";", 4),
                ("}", 5),
            ]),
        ));
        let summary = summarize_unit_symbols("rt.c", std::slice::from_ref(&table));
        let listing = list_undefined_symbols(std::slice::from_ref(&summary));

        // FragmentSymbolTable round-trip.
        let pc_table = postcard::to_allocvec(&table).expect("postcard encode table");
        let rt_pc_table: FragmentSymbolTable =
            postcard::from_bytes(&pc_table).expect("postcard decode table");
        assert_eq!(rt_pc_table, table);
        let js_table = serde_json::to_string(&table).expect("json encode table");
        let rt_js_table: FragmentSymbolTable =
            serde_json::from_str(&js_table).expect("json decode table");
        assert_eq!(rt_js_table, table);

        // UnitSymbolSummary round-trip.
        let pc_sum = postcard::to_allocvec(&summary).expect("postcard encode summary");
        let rt_pc_sum: UnitSymbolSummary =
            postcard::from_bytes(&pc_sum).expect("postcard decode summary");
        assert_eq!(rt_pc_sum, summary);
        let js_sum = serde_json::to_string(&summary).expect("json encode summary");
        let rt_js_sum: UnitSymbolSummary =
            serde_json::from_str(&js_sum).expect("json decode summary");
        assert_eq!(rt_js_sum, summary);

        // UndefinedSymbolListing round-trip.
        let pc_list = postcard::to_allocvec(&listing).expect("postcard encode listing");
        let rt_pc_list: UndefinedSymbolListing =
            postcard::from_bytes(&pc_list).expect("postcard decode listing");
        assert_eq!(rt_pc_list, listing);
        let js_list = serde_json::to_string(&listing).expect("json encode listing");
        let rt_js_list: UndefinedSymbolListing =
            serde_json::from_str(&js_list).expect("json decode listing");
        assert_eq!(rt_js_list, listing);
    }

    #[test]
    fn extraction_is_pure_and_moves_zero_verdicts() {
        let mut frag = make_fragment(
            "verdict.c",
            "audit_target",
            FunctionLinkage::External,
            1,
            &["missing_callee"],
            toks(&[
                ("int", 1),
                ("audit_target", 1),
                ("(", 1),
                ("void", 1),
                (")", 1),
                ("{", 1),
                ("return", 2),
                ("missing_callee", 2),
                ("(", 2),
                (")", 2),
                (";", 2),
                ("}", 3),
            ]),
        );
        frag.typed_audit = Some(TypedFunctionAudit {
            verdict: Verdict::Unknown,
            diagnostics: vec![(2, "missing callee contract".to_owned())],
            presentations: Vec::new(),
            inferred_summary: None,
            refutations: Vec::new(),
            contracts_digest: "deadbeef".to_owned(),
        });
        let before = frag.clone();

        let table = extract_fragment_symbol_table(&frag);
        let summary = summarize_unit_symbols("verdict.c", &[table]);
        let listing = list_undefined_symbols(&[summary]);

        // Fragment and its typed verdict are untouched (pure extraction).
        assert_eq!(frag, before);
        assert_eq!(
            frag.typed_audit.as_ref().map(|a| a.verdict),
            Some(Verdict::Unknown)
        );
        assert_eq!(listing.total_undefined, 1);
        assert_eq!(listing.unresolved[0].name, "missing_callee");
    }

    #[test]
    fn multiple_referencing_units_and_obligations_aggregate_cleanly() {
        let u1 = UnitSymbolSummary {
            unit_label: "a.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![FragmentSymbolEntry {
                name: "shared_cb".to_owned(),
                kind: FragmentSymbolKind::CallbackSlot,
                binding: FragmentSymbolBinding::External,
                visibility: FragmentSymbolVisibility::Default,
                defined: false,
                unit_label: "a.c".to_owned(),
                definition_line: None,
                use_sites: vec![
                    SymbolUseSite {
                        cfg_node: Some(1),
                        line: 12,
                        operand: "ctx->shared_cb()".to_owned(),
                        obligation: WaitingObligationKind::CallbackContract,
                    },
                    SymbolUseSite {
                        cfg_node: Some(2),
                        line: 18,
                        operand: "ctx->shared_cb()".to_owned(),
                        obligation: WaitingObligationKind::Other("custom-check".to_owned()),
                    },
                ],
            }],
        };
        let u2 = UnitSymbolSummary {
            unit_label: "b.c".to_owned(),
            defined: Vec::new(),
            undefined: vec![entry(
                "shared_cb",
                FragmentSymbolKind::CallbackSlot,
                FragmentSymbolBinding::External,
                false,
                "b.c",
                Some(WaitingObligationKind::CallbackContract),
            )],
        };

        let listing = list_undefined_symbols(&[u2, u1]);
        assert_eq!(listing.total_undefined, 1);
        let row = &listing.unresolved[0];
        assert_eq!(row.name, "shared_cb");
        assert_eq!(row.referencing_units, vec!["a.c", "b.c"]);
        assert_eq!(row.use_site_count, 3);
        assert_eq!(
            row.obligations,
            vec![
                WaitingObligationKind::CallbackContract,
                WaitingObligationKind::Other("custom-check".to_owned()),
            ]
        );
    }

    #[test]
    fn binding_and_visibility_conversions_match_partial_link_types() {
        assert_eq!(
            SymbolBinding::from(FragmentSymbolBinding::Internal),
            SymbolBinding::Internal
        );
        assert_eq!(
            SymbolBinding::from(FragmentSymbolBinding::External),
            SymbolBinding::External
        );
        assert_eq!(
            SymbolBinding::from(FragmentSymbolBinding::Weak),
            SymbolBinding::Weak
        );
        assert_eq!(
            SymbolBinding::from(FragmentSymbolBinding::Common),
            SymbolBinding::Common
        );
        assert_eq!(
            FragmentSymbolBinding::from(SymbolBinding::Weak),
            FragmentSymbolBinding::Weak
        );
        assert_eq!(
            SymbolVisibility::from(FragmentSymbolVisibility::Hidden),
            SymbolVisibility::Hidden
        );
        assert_eq!(
            FragmentSymbolVisibility::from(SymbolVisibility::Default),
            FragmentSymbolVisibility::Default
        );
    }
}
