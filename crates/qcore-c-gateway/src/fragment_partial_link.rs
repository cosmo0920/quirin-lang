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

//! Order-independent, mergeable partial linking (`ld -r` style) for function
//! fragments (card **FPL1** / `FRAGMENT-PARTIAL-LINK`;
//! `docs/plans/fragment-linking/README.md`).
//!
//! # Model
//!
//! Each [`PartialLinkObject`] represents one fragment or the result of
//! partially linking several fragments:
//!
//! - [`PartialLinkObject::defined`]: unique, valid `External` function symbol
//!   definitions known so far.
//! - [`PartialLinkObject::undefined`]: function symbols still unresolved.
//! - [`PartialLinkObject::refused_symbols`]: symbols refused for cross-unit
//!   resolution (duplicate external definitions, or `Weak`/`Common`/`Internal`
//!   bindings) with deterministic refusal reasons.
//! - [`PartialLinkObject::rows`]: per-function [`FragmentRow`]s carrying their
//!   `base_verdict` and named [`WaitingObligation`]s.
//! - [`PartialLinkObject::open_runtime_plugins`]: when `true` (shared objects
//!   or `dlopen`), every waiting symbol stays open and cannot discharge.
//!
//! # Main theorem
//!
//! [`PartialLinkObject::merge`] is strictly commutative and associative:
//! merging partial link objects in any order or parenthesization yields the
//! exact same [`PartialLinkObject`] and final verdicts.
//!
//! [`PartialLinkObject::partial_verdict`] never publishes [`Verdict::Safe`]
//! for a row that still has any non-[`ObligationState::Discharged`]
//! obligation. [`PartialLinkObject::finalize_no_undefined`] publishes
//! [`Verdict::Safe`] for a row if and only if `base_verdict == Verdict::Safe`
//! and every waiting obligation is [`ObligationState::Discharged`] (with
//! `!open_runtime_plugins` whenever obligations exist); otherwise it joins
//! `base_verdict` with [`Verdict::Unknown`] when any obligation is
//! `Undefined`, `Resolved`, or `Refused`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};

use crate::fragment_symbols::{
    Binding, Symbol, SymbolKind, SymbolTable, WaitingObligationFamily, Waits,
};
use crate::function_fragment::{
    FunctionFragment, FunctionLinkage, TypedFunctionAudit, UnitFragmentManifest,
};

const REASON_DUPLICATE_EXTERNAL: &str = "duplicate-external-definition";
const REASON_WEAK_BINDING: &str = "weak-definition-refused";
const REASON_COMMON_BINDING: &str = "common-definition-refused";
const REASON_INTERNAL_BINDING: &str = "internal-definition-refused";
const REASON_SYMBOL_KEY_MISMATCH: &str = "symbol-key-mismatch";

/// Linker-style binding of a defined function symbol.
///
/// Only [`SymbolBinding::External`] may resolve cross-unit obligations;
/// `Internal`, `Weak`, and `Common` definitions are refused fail-closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SymbolBinding {
    Internal,
    External,
    Weak,
    Common,
}

/// Linker-style visibility of a defined function symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SymbolVisibility {
    Default,
    Hidden,
}

/// Resolution state of a single waiting obligation.
///
/// Transitions follow `Undefined -> Resolved -> Discharged` only when a unique,
/// non-refused `External` definition passes target, signature, and layout
/// checks under a closed world (`!open_runtime_plugins`). Any refusal keeps the
/// obligation non-`Safe`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObligationState {
    Undefined {
        symbol: String,
    },
    Resolved {
        symbol: String,
        home_unit: String,
        summary_digest: String,
    },
    Discharged {
        symbol: String,
        home_unit: String,
        summary_digest: String,
    },
    Refused {
        symbol: String,
        reason: String,
    },
}

impl ObligationState {
    /// Returns `true` only when this obligation is [`ObligationState::Discharged`].
    #[must_use]
    pub const fn is_discharged(&self) -> bool {
        matches!(self, Self::Discharged { .. })
    }

    /// Returns the symbol name associated with this obligation state.
    #[must_use]
    pub fn symbol(&self) -> &str {
        match self {
            Self::Undefined { symbol }
            | Self::Resolved { symbol, .. }
            | Self::Discharged { symbol, .. }
            | Self::Refused { symbol, .. } => symbol,
        }
    }
}

/// A defined function symbol exported by a fragment or partial link object.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DefinedFunctionSymbol {
    pub symbol: String,
    pub home_unit: String,
    pub target: String,
    pub binding: SymbolBinding,
    pub visibility: SymbolVisibility,
    pub signature: String,
    pub layout_sha256: String,
    pub summary_digest: String,
    pub discharges_obligation: bool,
}

/// A named obligation in a fragment row waiting on a function symbol.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WaitingObligation {
    pub obligation_id: String,
    pub symbol: String,
    pub expected_target: String,
    pub expected_signature: String,
    pub expected_layout_sha256: String,
    pub state: ObligationState,
}

/// A function row inside a [`PartialLinkObject`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FragmentRow {
    pub qualified_name: String,
    pub base_verdict: Verdict,
    pub obligations: Vec<WaitingObligation>,
}

/// An `ld -r`-style partial link object for function symbols and waiting
/// obligations.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PartialLinkObject {
    pub defined: BTreeMap<String, DefinedFunctionSymbol>,
    pub undefined: BTreeSet<String>,
    pub refused_symbols: BTreeMap<String, String>,
    pub rows: BTreeMap<String, FragmentRow>,
    pub open_runtime_plugins: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ObligationKey {
    obligation_id: String,
    symbol: String,
    expected_target: String,
    expected_signature: String,
    expected_layout_sha256: String,
}

impl ObligationKey {
    fn from_obligation(ob: &WaitingObligation) -> Self {
        Self {
            obligation_id: ob.obligation_id.clone(),
            symbol: ob.symbol.clone(),
            expected_target: ob.expected_target.clone(),
            expected_signature: ob.expected_signature.clone(),
            expected_layout_sha256: ob.expected_layout_sha256.clone(),
        }
    }
}

/// Combines refusal reason strings in a strictly commutative, associative, and
/// idempotent manner.
///
/// Any stronger refusal (e.g. non-`External` binding or key mismatch) absorbs
/// `duplicate-external-definition`, which guarantees full 3-way associativity
/// even when a `Weak`/`Common`/`Internal` definition is merged with multiple
/// `External` definitions in any order.
fn merge_refusal_reasons(a: &str, b: &str) -> String {
    let mut parts: BTreeSet<&str> = BTreeSet::new();
    for src in [a, b] {
        for part in src.split("; ") {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                parts.insert(trimmed);
            }
        }
    }
    if parts.iter().any(|part| *part != REASON_DUPLICATE_EXTERNAL) {
        parts.remove(REASON_DUPLICATE_EXTERNAL);
    }
    parts.into_iter().collect::<Vec<_>>().join("; ")
}

fn binding_refusal_reason(binding: SymbolBinding) -> Option<&'static str> {
    match binding {
        SymbolBinding::External => None,
        SymbolBinding::Weak => Some(REASON_WEAK_BINDING),
        SymbolBinding::Common => Some(REASON_COMMON_BINDING),
        SymbolBinding::Internal => Some(REASON_INTERNAL_BINDING),
    }
}

fn validate_definition(key: &str, def: &DefinedFunctionSymbol) -> Result<(), &'static str> {
    if def.symbol != key {
        return Err(REASON_SYMBOL_KEY_MISMATCH);
    }
    if let Some(reason) = binding_refusal_reason(def.binding) {
        return Err(reason);
    }
    Ok(())
}

fn record_refusal(refused: &mut BTreeMap<String, String>, symbol: String, reason: &str) {
    refused
        .entry(symbol)
        .and_modify(|existing| {
            *existing = merge_refusal_reasons(existing, reason);
        })
        .or_insert_with(|| merge_refusal_reasons(reason, ""));
}

fn mismatch_reason(ob: &WaitingObligation, def: &DefinedFunctionSymbol) -> Option<String> {
    let mut reasons = Vec::new();
    if def.target != ob.expected_target {
        reasons.push("target-mismatch");
    }
    if def.signature != ob.expected_signature {
        reasons.push("signature-mismatch");
    }
    if def.layout_sha256 != ob.expected_layout_sha256 {
        reasons.push("layout-sha256-mismatch");
    }
    if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    }
}

fn evaluate_obligation_state(
    ob: &WaitingObligation,
    defined: &BTreeMap<String, DefinedFunctionSymbol>,
    refused_symbols: &BTreeMap<String, String>,
    open_runtime_plugins: bool,
) -> ObligationState {
    if let Some(reason) = refused_symbols.get(&ob.symbol) {
        return ObligationState::Refused {
            symbol: ob.symbol.clone(),
            reason: reason.clone(),
        };
    }

    if open_runtime_plugins {
        return ObligationState::Undefined {
            symbol: ob.symbol.clone(),
        };
    }

    if let Some(def) = defined.get(&ob.symbol) {
        if let Some(reason) = mismatch_reason(ob, def) {
            return ObligationState::Refused {
                symbol: ob.symbol.clone(),
                reason,
            };
        }
        if def.discharges_obligation {
            return ObligationState::Discharged {
                symbol: ob.symbol.clone(),
                home_unit: def.home_unit.clone(),
                summary_digest: def.summary_digest.clone(),
            };
        }
        return ObligationState::Resolved {
            symbol: ob.symbol.clone(),
            home_unit: def.home_unit.clone(),
            summary_digest: def.summary_digest.clone(),
        };
    }

    if let ObligationState::Refused { reason, .. } = &ob.state {
        return ObligationState::Refused {
            symbol: ob.symbol.clone(),
            reason: reason.clone(),
        };
    }

    ObligationState::Undefined {
        symbol: ob.symbol.clone(),
    }
}

fn merge_obligation_states_before_eval(
    a: &ObligationState,
    b: &ObligationState,
) -> ObligationState {
    match (a, b) {
        (
            ObligationState::Refused { symbol, reason: ra },
            ObligationState::Refused { reason: rb, .. },
        ) => ObligationState::Refused {
            symbol: symbol.clone(),
            reason: merge_refusal_reasons(ra, rb),
        },
        (ObligationState::Refused { symbol, reason }, _)
        | (_, ObligationState::Refused { symbol, reason }) => ObligationState::Refused {
            symbol: symbol.clone(),
            reason: reason.clone(),
        },
        _ => ObligationState::Undefined {
            symbol: a.symbol().to_owned(),
        },
    }
}

impl PartialLinkObject {
    /// Creates an empty [`PartialLinkObject`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Performs an order-independent (commutative and associative) `ld -r`
    /// merge of two [`PartialLinkObject`]s.
    #[must_use]
    pub fn merge(a: &Self, b: &Self) -> Self {
        let open_runtime_plugins = a.open_runtime_plugins || b.open_runtime_plugins;

        // 1. Merge existing refused symbols.
        let mut refused_symbols: BTreeMap<String, String> = BTreeMap::new();
        for (sym, reason) in a.refused_symbols.iter().chain(b.refused_symbols.iter()) {
            record_refusal(&mut refused_symbols, sym.clone(), reason);
        }

        // 2. Collect all candidate definitions across `a` and `b`, refusing any
        //    non-External or malformed definitions up front so the outcome is
        //    strictly independent of argument order.
        let mut all_def_keys: BTreeSet<&String> = BTreeSet::new();
        all_def_keys.extend(a.defined.keys());
        all_def_keys.extend(b.defined.keys());

        let mut defined: BTreeMap<String, DefinedFunctionSymbol> = BTreeMap::new();
        for key in all_def_keys {
            let mut valid_defs: Vec<&DefinedFunctionSymbol> = Vec::new();
            for candidate in [a.defined.get(key), b.defined.get(key)]
                .into_iter()
                .flatten()
            {
                match validate_definition(key, candidate) {
                    Ok(()) => valid_defs.push(candidate),
                    Err(reason) => record_refusal(&mut refused_symbols, key.clone(), reason),
                }
            }

            if refused_symbols.contains_key(key) {
                continue;
            }

            match valid_defs.as_slice() {
                [] => {}
                [only] => {
                    defined.insert(key.clone(), (*only).clone());
                }
                [first, second] => {
                    if first == second {
                        defined.insert(key.clone(), (*first).clone());
                    } else {
                        record_refusal(
                            &mut refused_symbols,
                            key.clone(),
                            REASON_DUPLICATE_EXTERNAL,
                        );
                    }
                }
                _ => unreachable!("at most two inputs are merged"),
            }
        }

        // 3. Merge rows canonically and re-evaluate every waiting obligation
        //    against the merged symbol table and `open_runtime_plugins` flag.
        let mut all_row_names: BTreeSet<&String> = BTreeSet::new();
        all_row_names.extend(a.rows.keys());
        all_row_names.extend(b.rows.keys());

        let mut rows: BTreeMap<String, FragmentRow> = BTreeMap::new();
        let mut undefined: BTreeSet<String> = BTreeSet::new();

        for name in all_row_names {
            let row_a = a.rows.get(name);
            let row_b = b.rows.get(name);
            let base_verdict = match (row_a, row_b) {
                (Some(ra), Some(rb)) => ra.base_verdict.join(rb.base_verdict),
                (Some(ra), None) => ra.base_verdict,
                (None, Some(rb)) => rb.base_verdict,
                (None, None) => unreachable!("key came from a.rows or b.rows"),
            };

            let mut merged_obs: BTreeMap<ObligationKey, WaitingObligation> = BTreeMap::new();
            for row in [row_a, row_b].into_iter().flatten() {
                for ob in &row.obligations {
                    let key = ObligationKey::from_obligation(ob);
                    merged_obs
                        .entry(key)
                        .and_modify(|existing| {
                            existing.state =
                                merge_obligation_states_before_eval(&existing.state, &ob.state);
                        })
                        .or_insert_with(|| ob.clone());
                }
            }

            let obligations: Vec<WaitingObligation> = merged_obs
                .into_values()
                .map(|mut ob| {
                    ob.state = evaluate_obligation_state(
                        &ob,
                        &defined,
                        &refused_symbols,
                        open_runtime_plugins,
                    );
                    if matches!(ob.state, ObligationState::Undefined { .. }) {
                        undefined.insert(ob.symbol.clone());
                    }
                    ob
                })
                .collect();

            rows.insert(
                name.clone(),
                FragmentRow {
                    qualified_name: name.clone(),
                    base_verdict,
                    obligations,
                },
            );
        }

        // 4. Retain any bare unresolved symbols from `a.undefined ∪ b.undefined`
        //    that are neither defined nor refused.
        for sym in a.undefined.iter().chain(b.undefined.iter()) {
            if !defined.contains_key(sym) && !refused_symbols.contains_key(sym) {
                undefined.insert(sym.clone());
            }
        }

        Self {
            defined,
            undefined,
            refused_symbols,
            rows,
            open_runtime_plugins,
        }
    }

    /// Computes the partial-link verdict for `qualified_name`.
    ///
    /// Fail-closed: returns [`Verdict::Unknown`] if `qualified_name` is absent,
    /// and never publishes [`Verdict::Safe`] for a row that still has any
    /// non-[`ObligationState::Discharged`] obligation (or any obligation while
    /// `open_runtime_plugins` is `true`).
    #[must_use]
    pub fn partial_verdict(&self, qualified_name: &str) -> Verdict {
        let Some(row) = self.rows.get(qualified_name) else {
            return Verdict::Unknown;
        };

        if row.obligations.is_empty() {
            return row.base_verdict;
        }

        if self.open_runtime_plugins {
            return row.base_verdict.join(Verdict::Unknown);
        }

        if row.obligations.iter().all(|ob| ob.state.is_discharged()) {
            row.base_verdict
        } else {
            row.base_verdict.join(Verdict::Unknown)
        }
    }

    /// Implements the `--no-undefined` final-link main theorem:
    ///
    /// A row is [`Verdict::Safe`] if and only if `base_verdict == Verdict::Safe`
    /// and every waiting obligation is [`ObligationState::Discharged`] (with
    /// `!open_runtime_plugins` whenever obligations exist). When any waiting
    /// obligation is `Undefined`, `Resolved`, or `Refused`, the row verdict is
    /// `base_verdict.join(Verdict::Unknown)`.
    #[must_use]
    pub fn finalize_no_undefined(&self) -> BTreeMap<String, Verdict> {
        self.rows
            .keys()
            .map(|name| (name.clone(), self.partial_verdict(name)))
            .collect()
    }
}

/// Alias for an order-independent, mergeable partial link result
/// (`QCore.FragmentPartialLink.PartialLinkResult`).
pub type PartialLinkResult = PartialLinkObject;

/// Order-independent (commutative, associative, idempotent) merge of two
/// partial link results (`QCore.FragmentPartialLink.merge_partial_links`).
#[must_use]
pub fn merge_partial_links(a: &PartialLinkResult, b: &PartialLinkResult) -> PartialLinkResult {
    PartialLinkObject::merge(a, b)
}

/// Map a fragment symbol-table [`Binding`] onto [`SymbolBinding`].
///
/// Only [`Binding::External`] maps to [`SymbolBinding::External`];
/// `Weak`, `Common`/`ExternalOrCommon`, and `Internal`/`InlineOnly` map to
/// their respective refused bindings, and `Compiler`/`NotLinked`/`NotShown`
/// return `None` (refused fail-closed).
#[must_use]
pub const fn symbol_binding_from_fragment(binding: Binding) -> Option<SymbolBinding> {
    match binding {
        Binding::External => Some(SymbolBinding::External),
        Binding::Weak => Some(SymbolBinding::Weak),
        Binding::Common | Binding::ExternalOrCommon => Some(SymbolBinding::Common),
        Binding::Internal | Binding::InlineOnly => Some(SymbolBinding::Internal),
        Binding::Compiler | Binding::NotLinked | Binding::NotShown => None,
    }
}

/// Compute `(non_obligation_verdict, waiting_function_symbols)` for a Stage 1
/// [`TypedFunctionAudit`] and its [`SymbolTable`].
///
/// Fail-closed rules:
/// - `Verdict::Safe` yields `(Verdict::Safe, [])`.
/// - `Verdict::Unsafe` always yields `(Verdict::Unsafe, [])` (never promoted).
/// - If `symbols` is not complete for [`SymbolKind::Function`], or if any
///   diagnostic in `typed.diagnostics` is NOT covered by a structured
///   function-symbol call waiting obligation (`CallRefusal` / `HeldCall`,
///   `!is_place`) attributed to an undefined [`Symbol::Function`] use site in
///   `symbols`, returns `(typed.verdict, [])` so the row keeps its full Stage 1
///   floor.
/// - Only when every diagnostic of a non-`Unsafe` Stage 1 audit is attributed
///   to a named waiting function-symbol obligation does `non_obligation_verdict`
///   equal [`Verdict::Safe`], returning the sorted unique waiting callee names.
#[must_use]
pub fn non_obligation_verdict(
    typed: &TypedFunctionAudit,
    symbols: &SymbolTable,
) -> (Verdict, Vec<String>) {
    if typed.verdict == Verdict::Safe {
        return (Verdict::Safe, Vec::new());
    }
    if typed.verdict == Verdict::Unsafe {
        return (Verdict::Unsafe, Vec::new());
    }
    if !symbols.complete_for(SymbolKind::Function)
        || typed.diagnostics.is_empty()
        || typed.waiting_obligations.is_empty()
    {
        return (typed.verdict, Vec::new());
    }

    let attributed_undefined_fns: BTreeSet<&str> = symbols
        .undefined
        .iter()
        .filter_map(|u| {
            match &u.symbol {
            Symbol::Function(name)
                if u.uses.iter().any(|site| {
                    matches!(&site.waits, Waits::Obligations(indices) if !indices.is_empty())
                }) =>
            {
                Some(name.as_str())
            }
            _ => None,
        }
        })
        .collect();

    let mut covered_diagnostics: BTreeSet<usize> = BTreeSet::new();
    let mut waiting_symbols: BTreeSet<String> = BTreeSet::new();

    for record in &typed.waiting_obligations {
        let diag_idx = record.diagnostic_index as usize;
        if diag_idx >= typed.diagnostics.len() || record.is_place || record.symbol.is_empty() {
            continue;
        }
        if !matches!(
            record.family,
            WaitingObligationFamily::CallRefusal | WaitingObligationFamily::HeldCall
        ) {
            continue;
        }
        if attributed_undefined_fns.contains(record.symbol.as_str()) {
            covered_diagnostics.insert(diag_idx);
            waiting_symbols.insert(record.symbol.clone());
        }
    }

    if covered_diagnostics.len() == typed.diagnostics.len() && !waiting_symbols.is_empty() {
        (Verdict::Safe, waiting_symbols.into_iter().collect())
    } else {
        (typed.verdict, Vec::new())
    }
}

/// Main row-verdict rule matching `QCore.FragmentPartialLink.linkedRowVerdict`.
///
/// Over `Safe < Pending < Unknown < Unsafe`:
/// - A linked [`Verdict::Safe`] requires `non_obligation_verdict == Verdict::Safe`,
///   `relinked_verdict == Verdict::Safe`, and (whenever `waiting_states` is
///   non-empty) `!open_runtime_plugins` and every waiting obligation
///   [`ObligationState::Discharged`].
/// - All other rows retain the conservative join `Safe < Pending < Unknown < Unsafe`.
#[must_use]
pub fn linked_row_verdict(
    non_obligation_verdict: Verdict,
    relinked_verdict: Verdict,
    waiting_states: &[ObligationState],
    open_runtime_plugins: bool,
) -> Verdict {
    let base = relinked_verdict.join(non_obligation_verdict);
    if waiting_states.is_empty() {
        return base;
    }
    if !open_runtime_plugins && waiting_states.iter().all(ObligationState::is_discharged) {
        base
    } else {
        base.join(Verdict::Unknown)
    }
}

/// Construct a single-fragment [`PartialLinkResult`] from an extracted
/// [`FunctionFragment`] and its [`UnitFragmentManifest`], integrating
/// [`SymbolTable`] bindings and waiting obligations.
#[must_use]
pub fn partial_link_from_fragment(
    fragment: &FunctionFragment,
    manifest: &UnitFragmentManifest,
    discharges: &BTreeMap<String, bool>,
) -> PartialLinkResult {
    let unit_label = fragment.unit_identity.unit_label.as_str();
    let target = manifest
        .link_unit
        .target
        .as_deref()
        .unwrap_or(fragment.unit_identity.dialect.as_str());
    let qualified_name = format!("{unit_label}::{}", fragment.function);

    let mut obj = PartialLinkObject::new();

    // Record the fragment's defined function symbol using the stricter of
    // symbol-table binding and fragment linkage.
    let table_binding = fragment
        .symbols
        .defined
        .iter()
        .find(|d| matches!(&d.symbol, Symbol::Function(name) if name == &fragment.function))
        .and_then(|d| symbol_binding_from_fragment(d.binding));
    let linkage_binding = match fragment.linkage {
        FunctionLinkage::External => SymbolBinding::External,
        FunctionLinkage::Internal => SymbolBinding::Internal,
    };
    let effective_binding = match (table_binding, linkage_binding) {
        (Some(SymbolBinding::External), SymbolBinding::External) => SymbolBinding::External,
        (Some(other), _) => other,
        (None, b) => b,
    };

    let export = manifest.link_exports.get(&fragment.function);
    let signature = export
        .and_then(|e| e.defined_signature.as_ref())
        .map(ToString::to_string)
        .unwrap_or_default();
    let layout_sha256 = export
        .map(|e| e.config_id.clone())
        .unwrap_or_else(|| target.to_owned());
    let summary_digest = manifest
        .functions
        .iter()
        .find(|entry| entry.function == fragment.function)
        .map(|entry| entry.fragment_id.as_str().to_owned())
        .unwrap_or_default();
    let discharges_obligation = discharges.get(&fragment.function).copied().unwrap_or(false);

    if effective_binding == SymbolBinding::External {
        obj.defined.insert(
            fragment.function.clone(),
            DefinedFunctionSymbol {
                symbol: fragment.function.clone(),
                home_unit: unit_label.to_owned(),
                target: target.to_owned(),
                binding: effective_binding,
                visibility: SymbolVisibility::Default,
                signature,
                layout_sha256,
                summary_digest,
                discharges_obligation,
            },
        );
    } else if let Some(reason) = binding_refusal_reason(effective_binding) {
        record_refusal(&mut obj.refused_symbols, fragment.function.clone(), reason);
    }

    let (base_verdict, waiting_syms) = fragment
        .typed_audit
        .as_ref()
        .map_or((Verdict::Unknown, Vec::new()), |typed| {
            non_obligation_verdict(typed, &fragment.symbols)
        });

    let caller_expectations = manifest.caller_expectations.get(&fragment.function);
    let mut obligations = Vec::with_capacity(waiting_syms.len());
    for sym in waiting_syms {
        let expectation =
            caller_expectations.and_then(|list| list.iter().find(|exp| exp.callee == sym));
        let expected_signature = expectation
            .and_then(|e| e.declared_signature.as_ref())
            .map(ToString::to_string)
            .unwrap_or_default();
        let expected_layout_sha256 = expectation
            .map(|e| e.config_id.clone())
            .unwrap_or_else(|| target.to_owned());
        obj.undefined.insert(sym.clone());
        obligations.push(WaitingObligation {
            obligation_id: format!("CalleeContract:{qualified_name}->{sym}"),
            symbol: sym.clone(),
            expected_target: target.to_owned(),
            expected_signature,
            expected_layout_sha256,
            state: ObligationState::Undefined { symbol: sym },
        });
    }

    obj.rows.insert(
        qualified_name.clone(),
        FragmentRow {
            qualified_name,
            base_verdict,
            obligations,
        },
    );

    obj
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ext_def(
        symbol: &str,
        home_unit: &str,
        discharges_obligation: bool,
    ) -> DefinedFunctionSymbol {
        DefinedFunctionSymbol {
            symbol: symbol.to_owned(),
            home_unit: home_unit.to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binding: SymbolBinding::External,
            visibility: SymbolVisibility::Default,
            signature: "int(void *)".to_owned(),
            layout_sha256: "aaaa1111".to_owned(),
            summary_digest: format!("digest-{home_unit}-{symbol}"),
            discharges_obligation,
        }
    }

    fn waiting_ob(obligation_id: &str, symbol: &str) -> WaitingObligation {
        WaitingObligation {
            obligation_id: obligation_id.to_owned(),
            symbol: symbol.to_owned(),
            expected_target: "x86_64-unknown-linux-gnu".to_owned(),
            expected_signature: "int(void *)".to_owned(),
            expected_layout_sha256: "aaaa1111".to_owned(),
            state: ObligationState::Undefined {
                symbol: symbol.to_owned(),
            },
        }
    }

    fn single_row_obj(
        qualified_name: &str,
        base_verdict: Verdict,
        obligations: Vec<WaitingObligation>,
        defs: Vec<DefinedFunctionSymbol>,
    ) -> PartialLinkObject {
        let mut obj = PartialLinkObject::new();
        for ob in &obligations {
            if matches!(ob.state, ObligationState::Undefined { .. }) {
                obj.undefined.insert(ob.symbol.clone());
            }
        }
        for def in defs {
            obj.defined.insert(def.symbol.clone(), def);
        }
        obj.rows.insert(
            qualified_name.to_owned(),
            FragmentRow {
                qualified_name: qualified_name.to_owned(),
                base_verdict,
                obligations,
            },
        );
        obj
    }

    #[test]
    fn merge_is_order_independent_across_all_six_permutations_of_three_objects() {
        let a = single_row_obj(
            "u_a::caller",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "helper_b"), waiting_ob("ob-2", "leaf_c")],
            vec![ext_def("caller", "u_a", true)],
        );
        let b = single_row_obj(
            "u_b::helper_b",
            Verdict::Safe,
            vec![waiting_ob("ob-3", "leaf_c")],
            vec![ext_def("helper_b", "u_b", true)],
        );
        let c = single_row_obj(
            "u_c::leaf_c",
            Verdict::Safe,
            vec![],
            vec![ext_def("leaf_c", "u_c", true)],
        );

        let objs = [&a, &b, &c];
        let perms = [
            (0, 1, 2),
            (0, 2, 1),
            (1, 0, 2),
            (1, 2, 0),
            (2, 0, 1),
            (2, 1, 0),
        ];

        let expected = PartialLinkObject::merge(&PartialLinkObject::merge(&a, &b), &c);
        assert!(expected.undefined.is_empty());
        assert!(expected.refused_symbols.is_empty());
        let expected_final = expected.finalize_no_undefined();
        assert_eq!(expected_final.get("u_a::caller"), Some(&Verdict::Safe));
        assert_eq!(expected_final.get("u_b::helper_b"), Some(&Verdict::Safe));
        assert_eq!(expected_final.get("u_c::leaf_c"), Some(&Verdict::Safe));

        for (i, j, k) in perms {
            let left =
                PartialLinkObject::merge(&PartialLinkObject::merge(objs[i], objs[j]), objs[k]);
            let right =
                PartialLinkObject::merge(objs[i], &PartialLinkObject::merge(objs[j], objs[k]));
            assert_eq!(left, expected, "left assoc failed for perm ({i},{j},{k})");
            assert_eq!(right, expected, "right assoc failed for perm ({i},{j},{k})");
            assert_eq!(left.finalize_no_undefined(), expected_final);
            assert_eq!(right.finalize_no_undefined(), expected_final);
        }
    }

    #[test]
    fn merge_is_order_independent_with_duplicate_and_weak_conflicts_and_open_plugins() {
        let a = single_row_obj(
            "u_a::caller",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "sym_dup"), waiting_ob("ob-2", "sym_ok")],
            vec![ext_def("sym_dup", "u_a", true)],
        );
        let mut b = single_row_obj(
            "u_b::provider",
            Verdict::Safe,
            vec![],
            vec![
                ext_def("sym_dup", "u_b", true),
                ext_def("sym_ok", "u_b", true),
            ],
        );
        let mut weak_def = ext_def("sym_dup", "u_c", true);
        weak_def.binding = SymbolBinding::Weak;
        let mut c = single_row_obj("u_c::plugin", Verdict::Safe, vec![], vec![weak_def]);
        c.open_runtime_plugins = true;
        b.undefined.insert("still_missing".to_owned());

        let objs = [&a, &b, &c];
        let perms = [
            (0, 1, 2),
            (0, 2, 1),
            (1, 0, 2),
            (1, 2, 0),
            (2, 0, 1),
            (2, 1, 0),
        ];

        let expected = PartialLinkObject::merge(&PartialLinkObject::merge(&a, &b), &c);
        assert_eq!(expected.partial_verdict("u_a::caller"), Verdict::Unknown);
        assert!(expected.refused_symbols.contains_key("sym_dup"));
        assert!(expected.undefined.contains("sym_ok"));
        assert!(expected.undefined.contains("still_missing"));

        for (i, j, k) in perms {
            let left =
                PartialLinkObject::merge(&PartialLinkObject::merge(objs[i], objs[j]), objs[k]);
            let right =
                PartialLinkObject::merge(objs[i], &PartialLinkObject::merge(objs[j], objs[k]));
            assert_eq!(left, expected, "left assoc failed for perm ({i},{j},{k})");
            assert_eq!(right, expected, "right assoc failed for perm ({i},{j},{k})");
        }
    }

    #[test]
    fn duplicate_external_definition_from_different_units_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let def1 = single_row_obj(
            "u_1::callee",
            Verdict::Safe,
            vec![],
            vec![ext_def("callee", "u_1", true)],
        );
        let def2 = single_row_obj(
            "u_2::callee",
            Verdict::Safe,
            vec![],
            vec![ext_def("callee", "u_2", true)],
        );

        let ab = PartialLinkObject::merge(&caller, &def1);
        assert_eq!(ab.partial_verdict("u_call::f"), Verdict::Safe);

        let abc = PartialLinkObject::merge(&ab, &def2);
        assert!(!abc.defined.contains_key("callee"));
        assert_eq!(
            abc.refused_symbols.get("callee").map(String::as_str),
            Some(REASON_DUPLICATE_EXTERNAL)
        );
        assert_eq!(abc.partial_verdict("u_call::f"), Verdict::Unknown);
        assert_eq!(
            abc.finalize_no_undefined().get("u_call::f"),
            Some(&Verdict::Unknown)
        );
        assert!(matches!(
            abc.rows["u_call::f"].obligations[0].state,
            ObligationState::Refused { .. }
        ));
    }

    #[test]
    fn duplicate_external_definition_with_different_digest_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let d1 = ext_def("callee", "u_same", true);
        let mut d2 = ext_def("callee", "u_same", true);
        d2.summary_digest = "digest-different".to_owned();

        let o1 = single_row_obj("u_same::callee", Verdict::Safe, vec![], vec![d1]);
        let o2 = single_row_obj("u_same::callee", Verdict::Safe, vec![], vec![d2]);

        let merged = PartialLinkObject::merge(&caller, &PartialLinkObject::merge(&o1, &o2));
        assert!(!merged.defined.contains_key("callee"));
        assert_eq!(
            merged.refused_symbols.get("callee").map(String::as_str),
            Some(REASON_DUPLICATE_EXTERNAL)
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn identical_external_definition_merge_is_idempotent() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let def_obj = single_row_obj(
            "u_1::callee",
            Verdict::Safe,
            vec![],
            vec![ext_def("callee", "u_1", true)],
        );

        let once = PartialLinkObject::merge(&caller, &def_obj);
        let twice = PartialLinkObject::merge(&once, &def_obj);
        assert_eq!(once, twice);
        assert_eq!(twice.partial_verdict("u_call::f"), Verdict::Safe);
    }

    #[test]
    fn weak_binding_definition_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "weak_fn")],
            vec![],
        );
        let mut def = ext_def("weak_fn", "u_weak", true);
        def.binding = SymbolBinding::Weak;
        let provider = single_row_obj("u_weak::weak_fn", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert!(!merged.defined.contains_key("weak_fn"));
        assert_eq!(
            merged.refused_symbols.get("weak_fn").map(String::as_str),
            Some(REASON_WEAK_BINDING)
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
        assert_eq!(
            merged.finalize_no_undefined().get("u_call::f"),
            Some(&Verdict::Unknown)
        );
    }

    #[test]
    fn common_binding_definition_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "common_fn")],
            vec![],
        );
        let mut def = ext_def("common_fn", "u_common", true);
        def.binding = SymbolBinding::Common;
        let provider = single_row_obj("u_common::common_fn", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert!(!merged.defined.contains_key("common_fn"));
        assert_eq!(
            merged.refused_symbols.get("common_fn").map(String::as_str),
            Some(REASON_COMMON_BINDING)
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn internal_binding_definition_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "static_fn")],
            vec![],
        );
        let mut def = ext_def("static_fn", "u_static", true);
        def.binding = SymbolBinding::Internal;
        let provider = single_row_obj("u_static::static_fn", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert!(!merged.defined.contains_key("static_fn"));
        assert_eq!(
            merged.refused_symbols.get("static_fn").map(String::as_str),
            Some(REASON_INTERNAL_BINDING)
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn target_mismatch_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let mut def = ext_def("callee", "u_1", true);
        def.target = "aarch64-unknown-linux-gnu".to_owned();
        let provider = single_row_obj("u_1::callee", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert_eq!(
            merged.rows["u_call::f"].obligations[0].state,
            ObligationState::Refused {
                symbol: "callee".to_owned(),
                reason: "target-mismatch".to_owned(),
            }
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn signature_mismatch_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let mut def = ext_def("callee", "u_1", true);
        def.signature = "void(void *)".to_owned();
        let provider = single_row_obj("u_1::callee", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert_eq!(
            merged.rows["u_call::f"].obligations[0].state,
            ObligationState::Refused {
                symbol: "callee".to_owned(),
                reason: "signature-mismatch".to_owned(),
            }
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn layout_sha256_mismatch_is_refused() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let mut def = ext_def("callee", "u_1", true);
        def.layout_sha256 = "bbbb2222".to_owned();
        let provider = single_row_obj("u_1::callee", Verdict::Safe, vec![], vec![def]);

        let merged = PartialLinkObject::merge(&caller, &provider);
        assert_eq!(
            merged.rows["u_call::f"].obligations[0].state,
            ObligationState::Refused {
                symbol: "callee".to_owned(),
                reason: "layout-sha256-mismatch".to_owned(),
            }
        );
        assert_eq!(merged.partial_verdict("u_call::f"), Verdict::Unknown);
    }

    #[test]
    fn mutually_dependent_fragments_stay_non_safe() {
        let a = single_row_obj(
            "u_a::fn_a",
            Verdict::Safe,
            vec![waiting_ob("ob-a-to-b", "fn_b")],
            vec![ext_def("fn_a", "u_a", false)],
        );
        let b = single_row_obj(
            "u_b::fn_b",
            Verdict::Safe,
            vec![waiting_ob("ob-b-to-a", "fn_a")],
            vec![ext_def("fn_b", "u_b", false)],
        );

        let merged = PartialLinkObject::merge(&a, &b);
        assert!(matches!(
            merged.rows["u_a::fn_a"].obligations[0].state,
            ObligationState::Resolved { .. }
        ));
        assert!(matches!(
            merged.rows["u_b::fn_b"].obligations[0].state,
            ObligationState::Resolved { .. }
        ));
        assert_eq!(merged.partial_verdict("u_a::fn_a"), Verdict::Unknown);
        assert_eq!(merged.partial_verdict("u_b::fn_b"), Verdict::Unknown);

        let final_verdicts = merged.finalize_no_undefined();
        assert_eq!(final_verdicts.get("u_a::fn_a"), Some(&Verdict::Unknown));
        assert_eq!(final_verdicts.get("u_b::fn_b"), Some(&Verdict::Unknown));
    }

    #[test]
    fn open_runtime_plugins_keeps_obligations_non_safe() {
        let caller = single_row_obj(
            "u_call::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee")],
            vec![],
        );
        let provider = single_row_obj(
            "u_1::callee",
            Verdict::Safe,
            vec![],
            vec![ext_def("callee", "u_1", true)],
        );
        let mut plugin = PartialLinkObject::new();
        plugin.open_runtime_plugins = true;

        // Discharged before plugin is merged:
        let closed = PartialLinkObject::merge(&caller, &provider);
        assert_eq!(closed.partial_verdict("u_call::f"), Verdict::Safe);

        // Merging a plugin unit re-opens the waiting obligation:
        let opened_after = PartialLinkObject::merge(&closed, &plugin);
        let opened_before =
            PartialLinkObject::merge(&caller, &PartialLinkObject::merge(&provider, &plugin));
        assert_eq!(opened_after, opened_before);
        assert!(matches!(
            opened_after.rows["u_call::f"].obligations[0].state,
            ObligationState::Undefined { .. }
        ));
        assert!(opened_after.undefined.contains("callee"));
        assert_eq!(opened_after.partial_verdict("u_call::f"), Verdict::Unknown);
        assert_eq!(
            opened_after.finalize_no_undefined().get("u_call::f"),
            Some(&Verdict::Unknown)
        );
    }

    #[test]
    fn partial_verdict_never_publishes_safe_while_waiting_and_missing_row_is_unknown() {
        let obj = single_row_obj(
            "u_a::f",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "missing_fn")],
            vec![],
        );
        assert_eq!(obj.partial_verdict("u_a::f"), Verdict::Unknown);
        assert_eq!(obj.partial_verdict("nonexistent::row"), Verdict::Unknown);

        // Unsafe base verdict is preserved even with an unresolved obligation.
        let unsafe_obj = single_row_obj(
            "u_a::bad",
            Verdict::Unsafe,
            vec![waiting_ob("ob-1", "missing_fn")],
            vec![],
        );
        assert_eq!(unsafe_obj.partial_verdict("u_a::bad"), Verdict::Unsafe);
    }

    #[test]
    fn finalize_no_undefined_implements_main_theorem() {
        let provider = single_row_obj(
            "u_p::ok",
            Verdict::Safe,
            vec![],
            vec![
                ext_def("ok", "u_p", true),
                ext_def("partial_only", "u_p", false),
            ],
        );

        let mut callers = PartialLinkObject::new();
        for (name, base, sym) in [
            ("r::safe_discharged", Verdict::Safe, "ok"),
            ("r::pending_discharged", Verdict::Pending, "ok"),
            ("r::unknown_discharged", Verdict::Unknown, "ok"),
            ("r::unsafe_discharged", Verdict::Unsafe, "ok"),
            ("r::safe_resolved_only", Verdict::Safe, "partial_only"),
            ("r::safe_undefined", Verdict::Safe, "never_defined"),
            ("r::unsafe_undefined", Verdict::Unsafe, "never_defined"),
        ] {
            callers.undefined.insert(sym.to_owned());
            callers.rows.insert(
                name.to_owned(),
                FragmentRow {
                    qualified_name: name.to_owned(),
                    base_verdict: base,
                    obligations: vec![waiting_ob(&format!("ob-{name}"), sym)],
                },
            );
        }

        let merged = PartialLinkObject::merge(&callers, &provider);
        let verdicts = merged.finalize_no_undefined();

        assert_eq!(verdicts.get("r::safe_discharged"), Some(&Verdict::Safe));
        assert_eq!(
            verdicts.get("r::pending_discharged"),
            Some(&Verdict::Pending)
        );
        assert_eq!(
            verdicts.get("r::unknown_discharged"),
            Some(&Verdict::Unknown)
        );
        assert_eq!(verdicts.get("r::unsafe_discharged"), Some(&Verdict::Unsafe));
        assert_eq!(
            verdicts.get("r::safe_resolved_only"),
            Some(&Verdict::Unknown)
        );
        assert_eq!(verdicts.get("r::safe_undefined"), Some(&Verdict::Unknown));
        assert_eq!(verdicts.get("r::unsafe_undefined"), Some(&Verdict::Unsafe));
        assert_eq!(verdicts.get("u_p::ok"), Some(&Verdict::Safe));
    }

    #[test]
    fn postcard_and_serde_json_round_trip() {
        let mut obj = PartialLinkObject::new();
        obj.open_runtime_plugins = false;
        let mut hidden_def = ext_def("hidden_helper", "u_h", true);
        hidden_def.visibility = SymbolVisibility::Hidden;
        obj.defined.insert("hidden_helper".to_owned(), hidden_def);
        obj.undefined.insert("unresolved_ext".to_owned());
        obj.refused_symbols
            .insert("weak_sym".to_owned(), REASON_WEAK_BINDING.to_owned());

        let mut ob_discharged = waiting_ob("ob-1", "hidden_helper");
        ob_discharged.state = ObligationState::Discharged {
            symbol: "hidden_helper".to_owned(),
            home_unit: "u_h".to_owned(),
            summary_digest: "digest-u_h-hidden_helper".to_owned(),
        };
        let mut ob_resolved = waiting_ob("ob-2", "res_sym");
        ob_resolved.state = ObligationState::Resolved {
            symbol: "res_sym".to_owned(),
            home_unit: "u_r".to_owned(),
            summary_digest: "digest-u_r-res_sym".to_owned(),
        };
        let mut ob_refused = waiting_ob("ob-3", "weak_sym");
        ob_refused.state = ObligationState::Refused {
            symbol: "weak_sym".to_owned(),
            reason: REASON_WEAK_BINDING.to_owned(),
        };
        let ob_undefined = waiting_ob("ob-4", "unresolved_ext");

        obj.rows.insert(
            "u_main::entry".to_owned(),
            FragmentRow {
                qualified_name: "u_main::entry".to_owned(),
                base_verdict: Verdict::Pending,
                obligations: vec![ob_discharged, ob_resolved, ob_refused, ob_undefined],
            },
        );

        let json = serde_json::to_string(&obj).expect("serde_json serialize");
        let from_json: PartialLinkObject =
            serde_json::from_str(&json).expect("serde_json deserialize");
        assert_eq!(from_json, obj);

        let bytes = postcard::to_stdvec(&obj).expect("postcard serialize");
        let from_postcard: PartialLinkObject =
            postcard::from_bytes(&bytes).expect("postcard deserialize");
        assert_eq!(from_postcard, obj);
    }

    #[test]
    fn merge_partial_links_is_commutative_associative_and_idempotent() {
        let a = single_row_obj(
            "u_a::caller",
            Verdict::Safe,
            vec![waiting_ob("ob-1", "callee_b")],
            vec![ext_def("caller", "u_a", true)],
        );
        let b = single_row_obj(
            "u_b::callee_b",
            Verdict::Safe,
            vec![waiting_ob("ob-2", "callee_c")],
            vec![ext_def("callee_b", "u_b", true)],
        );
        let c = single_row_obj(
            "u_c::callee_c",
            Verdict::Safe,
            vec![],
            vec![ext_def("callee_c", "u_c", true)],
        );

        let ab = merge_partial_links(&a, &b);
        let ba = merge_partial_links(&b, &a);
        assert_eq!(ab, ba);
        assert_eq!(merge_partial_links(&ab, &ab), ab);

        let ab_c = merge_partial_links(&ab, &c);
        let a_bc = merge_partial_links(&a, &merge_partial_links(&b, &c));
        assert_eq!(ab_c, a_bc);
        assert_eq!(ab_c.partial_verdict("u_a::caller"), Verdict::Safe);
    }

    #[test]
    fn linked_row_verdict_matches_soundness_theorem() {
        let discharged = ObligationState::Discharged {
            symbol: "callee".to_owned(),
            home_unit: "u_b".to_owned(),
            summary_digest: "d1".to_owned(),
        };
        let resolved = ObligationState::Resolved {
            symbol: "callee".to_owned(),
            home_unit: "u_b".to_owned(),
            summary_digest: "d1".to_owned(),
        };
        let undefined = ObligationState::Undefined {
            symbol: "callee".to_owned(),
        };
        let refused = ObligationState::Refused {
            symbol: "callee".to_owned(),
            reason: REASON_WEAK_BINDING.to_owned(),
        };

        // Safe requires non_obligation == Safe, relinked == Safe, all discharged, closed world.
        assert_eq!(
            linked_row_verdict(
                Verdict::Safe,
                Verdict::Safe,
                std::slice::from_ref(&discharged),
                false
            ),
            Verdict::Safe
        );
        // Open runtime plugins prevents Safe even if discharged.
        assert_eq!(
            linked_row_verdict(
                Verdict::Safe,
                Verdict::Safe,
                std::slice::from_ref(&discharged),
                true
            ),
            Verdict::Unknown
        );
        // Resolved / Undefined / Refused keep Unknown floor.
        for non_discharged in [&resolved, &undefined, &refused] {
            assert_eq!(
                linked_row_verdict(
                    Verdict::Safe,
                    Verdict::Safe,
                    &[discharged.clone(), non_discharged.clone()],
                    false
                ),
                Verdict::Unknown
            );
        }
        // Non-Safe non_obligation_verdict is never promoted.
        assert_eq!(
            linked_row_verdict(
                Verdict::Pending,
                Verdict::Safe,
                std::slice::from_ref(&discharged),
                false
            ),
            Verdict::Pending
        );
        assert_eq!(
            linked_row_verdict(
                Verdict::Unknown,
                Verdict::Safe,
                std::slice::from_ref(&discharged),
                false
            ),
            Verdict::Unknown
        );
        assert_eq!(
            linked_row_verdict(Verdict::Unsafe, Verdict::Safe, &[discharged], false),
            Verdict::Unsafe
        );
        assert_eq!(
            linked_row_verdict(Verdict::Unsafe, Verdict::Safe, &[undefined], false),
            Verdict::Unsafe
        );
    }

    #[test]
    fn non_obligation_verdict_requires_complete_attribution_and_never_promotes_unsafe() {
        use crate::fragment_symbols::{
            Access, OpenCause, OpenMark, Operand, UndefinedSymbol, UseSite, WaitingObligationRecord,
        };

        let make_table = |open: Vec<OpenMark>, waits: Waits| SymbolTable {
            defined: Vec::new(),
            undefined: vec![UndefinedSymbol {
                symbol: Symbol::Function("callee".to_owned()),
                binding: Binding::External,
                defined_in_unit: false,
                link_name: None,
                uses: vec![UseSite {
                    line: 10,
                    column: 4,
                    source_line: 10,
                    access: Access::Call,
                    operand: Operand::Callee,
                    waits,
                }],
            }],
            obligations: vec!["call to `callee`".to_owned()],
            open,
        };

        let record = WaitingObligationRecord {
            diagnostic_index: 0,
            family: WaitingObligationFamily::CallRefusal,
            symbol: "callee".to_owned(),
            is_place: false,
            line: 10,
            source_line: 10,
        };

        let typed_attributed = TypedFunctionAudit {
            verdict: Verdict::Unknown,
            diagnostics: vec![(10, "call to `callee`".to_owned())],
            presentations: Vec::new(),
            waiting_obligations: vec![record.clone()],
            inferred_summary: None,
            refutations: Vec::new(),
            contracts_digest: "d".to_owned(),
        };

        // Fully attributed function call refusal -> non_obligation_verdict is Safe.
        let (non_ob, syms) = non_obligation_verdict(
            &typed_attributed,
            &make_table(Vec::new(), Waits::Obligations(vec![0])),
        );
        assert_eq!(non_ob, Verdict::Safe);
        assert_eq!(syms, vec!["callee".to_owned()]);

        // An extra unattributed diagnostic keeps Unknown.
        let mut typed_extra = typed_attributed.clone();
        typed_extra
            .diagnostics
            .push((12, "unattributed refusal".to_owned()));
        let (non_ob, syms) = non_obligation_verdict(
            &typed_extra,
            &make_table(Vec::new(), Waits::Obligations(vec![0])),
        );
        assert_eq!(non_ob, Verdict::Unknown);
        assert!(syms.is_empty());

        // An Unsafe Stage 1 verdict is NEVER promoted even with waiting obligations.
        let mut typed_unsafe = typed_attributed.clone();
        typed_unsafe.verdict = Verdict::Unsafe;
        let (non_ob, syms) = non_obligation_verdict(
            &typed_unsafe,
            &make_table(Vec::new(), Waits::Obligations(vec![0])),
        );
        assert_eq!(non_ob, Verdict::Unsafe);
        assert!(syms.is_empty());

        // An open symbol table affecting functions keeps Unknown.
        let open_table = make_table(
            vec![OpenMark {
                cause: OpenCause::ComputedCall,
                detail: "fn ptr".to_owned(),
                line: 11,
                count: 1,
            }],
            Waits::Obligations(vec![0]),
        );
        let (non_ob, syms) = non_obligation_verdict(&typed_attributed, &open_table);
        assert_eq!(non_ob, Verdict::Unknown);
        assert!(syms.is_empty());
    }

    #[test]
    fn symbol_binding_from_fragment_refuses_non_external_bindings() {
        assert_eq!(
            symbol_binding_from_fragment(Binding::External),
            Some(SymbolBinding::External)
        );
        assert_eq!(
            symbol_binding_from_fragment(Binding::Weak),
            Some(SymbolBinding::Weak)
        );
        assert_eq!(
            symbol_binding_from_fragment(Binding::Common),
            Some(SymbolBinding::Common)
        );
        assert_eq!(
            symbol_binding_from_fragment(Binding::ExternalOrCommon),
            Some(SymbolBinding::Common)
        );
        assert_eq!(
            symbol_binding_from_fragment(Binding::Internal),
            Some(SymbolBinding::Internal)
        );
        assert_eq!(
            symbol_binding_from_fragment(Binding::InlineOnly),
            Some(SymbolBinding::Internal)
        );
        assert_eq!(symbol_binding_from_fragment(Binding::NotShown), None);
        assert_eq!(symbol_binding_from_fragment(Binding::Compiler), None);
    }
}
