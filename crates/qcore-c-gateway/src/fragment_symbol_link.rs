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

//! Card **FRAGMENT-SYMBOL-TABLE**: what stays undefined after a link.
//!
//! [`undefined_after_link`] reads unit manifests only. It decides no verdict,
//! and `link-audit` attaches its result after the verdicts are final.
//!
//! A use leaves the list when its own unit defines the symbol, or when the
//! link premise names a home unit that defines the function with external,
//! strong binding **and** the linker's own check ([`check_linked_call`]: one
//! target, one external definition, rule 40's standing) admits the import. That
//! check is made in full here even where the link did not enforce it. A name
//! that matches in another unit is only reported ([`Undefined::same_name_in`]).
//! No rule links a global, a field or a callback slot across units yet, so
//! those stay undefined.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceContracts;
use serde::{Deserialize, Serialize};

use crate::fragment_link_standing::{CallerLinkExpectation, LinkedCall, check_linked_call};
use crate::fragment_symbols::{
    Binding, DefinitionForm, OpenCause, OpenMark, Symbol, SymbolKind, SymbolTable, UseSite, Waits,
};
use crate::function_fragment::UnitFragmentManifest;
use crate::function_linker::{ExternalLinkPremise, LinkContext, external_definitions};

/// Why a symbol is still undefined.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaysUndefined {
    /// No link premise names a home for this function.
    NoLinkPremise,
    /// The premised home unit is absent, unread, or defines no such function.
    HomeDoesNotDefine,
    /// The home's definition is weak, common, inline-only or an alias.
    NotAStrongDefinition,
    /// Rule 40 refuses the import, with its reason.
    LinkStandingRefused(String),
    /// Its unit's definition is weak or common: another may replace it.
    ReplaceableDefinition,
    /// Declared `static` and never defined, or defined only inline.
    NoDefinitionInItsUnit,
    /// The compiler supplies it.
    CompilerProvided,
    /// No rule links this kind of symbol across units.
    NoRuleForThisKind,
}

/// One undefined symbol, for one reason, over the linked units.
///
/// Rows of one name are grouped by that name alone: two units' `struct T` are
/// not shown to be one type here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undefined {
    pub kind: SymbolKind,
    pub symbol: String,
    pub reason: StaysUndefined,
    pub binding: Binding,
    /// A declared contract speaks for this function; its body stays unread.
    pub declared_contract: bool,
    /// The units that use it, with their use-site counts.
    pub units: BTreeMap<String, usize>,
    /// The obligations that wait for it, with their site counts.
    pub obligations: BTreeMap<String, usize>,
    pub unattributed_sites: usize,
    /// Sites in fragments where no obligation waits.
    pub sites_without_obligation: usize,
    /// Units that define, or for a place store, something of this name.
    /// A name match alone: nothing was linked.
    pub same_name_in: Vec<String>,
}

/// A cross-unit use the link resolved.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Linked {
    pub symbol: String,
    pub used_in: String,
    pub home: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteCounts {
    pub total: usize,
    pub with_obligation: usize,
    pub unattributed: usize,
    pub without_obligation: usize,
}

/// The undefined symbols of a set of linked units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndefinedAfterLink {
    /// Per kind, whether every read table lists all of that kind's symbols.
    /// `false` means the list below may be incomplete.
    pub complete: BTreeMap<SymbolKind, bool>,
    /// What was not read: per cause, the number of tables it leaves open.
    pub open_tables: BTreeMap<OpenCause, usize>,
    pub tables: usize,
    pub sites: SiteCounts,
    pub linked: Vec<Linked>,
    pub undefined: Vec<Undefined>,
}

/// List what the units of `manifests` leave undefined once linked under
/// `premise` and the standing facts of `context`.
#[must_use]
pub fn undefined_after_link(
    manifests: &[UnitFragmentManifest],
    contracts: &ResourceContracts,
    premise: &ExternalLinkPremise,
    context: &LinkContext,
) -> UndefinedAfterLink {
    let mut definers: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut bindings: BTreeMap<(&str, &str), Binding> = BTreeMap::new();
    for manifest in manifests {
        let unit = manifest.unit_identity.unit_label.as_str();
        for definition in &manifest.unit_symbols.defined {
            if let Some(name) = definition.symbol.linker_name() {
                // An alias is defined by another symbol, which was not followed.
                let binding = match definition.form {
                    DefinitionForm::Alias => Binding::NotShown,
                    _ => definition.binding,
                };
                bindings.insert((unit, name), binding);
                if definition.binding != Binding::Internal {
                    definers
                        .entry(key(&definition.symbol))
                        .or_default()
                        .insert(unit);
                }
            }
        }
        for (_, table) in tables(manifest) {
            for definition in &table.defined {
                if definition.binding == Binding::NotLinked {
                    definers
                        .entry(key(&definition.symbol))
                        .or_default()
                        .insert(unit);
                }
            }
        }
    }

    let mut report = UndefinedAfterLink {
        complete: SymbolKind::ALL
            .into_iter()
            .map(|kind| (kind, true))
            .collect(),
        open_tables: BTreeMap::new(),
        tables: 0,
        sites: SiteCounts::default(),
        linked: Vec::new(),
        undefined: Vec::new(),
    };
    let definitions = external_definitions(manifests);
    let targets = manifests
        .iter()
        .map(|manifest| {
            (
                manifest.unit_identity.unit_label.as_str(),
                manifest.link_unit.target.as_deref(),
            )
        })
        .collect();
    let linker = Linker {
        bindings: &bindings,
        definitions: &definitions,
        targets: &targets,
        premise,
        context,
    };
    let mut linked = BTreeSet::new();
    let mut rows: BTreeMap<(SymbolKind, String, StaysUndefined, Option<String>), Undefined> =
        BTreeMap::new();
    for manifest in manifests {
        let unit = manifest.unit_identity.unit_label.as_str();
        report.note_open(&manifest.unit_symbols.open);
        for (_, table) in tables(manifest) {
            report.tables += 1;
            report.note_open(&table.open);
            for (_, site) in table.sites() {
                report.sites.count(&site.waits);
            }
            for used in &table.undefined {
                let name = used.symbol.linker_name();
                let binding = name
                    .and_then(|name| bindings.get(&(unit, name)).copied())
                    .unwrap_or(used.binding);
                let reason = match &used.symbol {
                    Symbol::Field(_) | Symbol::FieldSlot(_) | Symbol::LocalStatic { .. } => {
                        StaysUndefined::NoRuleForThisKind
                    }
                    _ if used.defined_in_unit => match binding {
                        Binding::Weak | Binding::Common | Binding::ExternalOrCommon => {
                            StaysUndefined::ReplaceableDefinition
                        }
                        Binding::InlineOnly | Binding::NotShown => {
                            StaysUndefined::NoDefinitionInItsUnit
                        }
                        _ => continue,
                    },
                    _ if used.binding == Binding::Compiler => StaysUndefined::CompilerProvided,
                    _ if used.binding == Binding::Internal => StaysUndefined::NoDefinitionInItsUnit,
                    Symbol::Global(_) | Symbol::GlobalSlot(_) => StaysUndefined::NoRuleForThisKind,
                    Symbol::Function(name) => match linker.link(name, unit) {
                        Ok(home) => {
                            linked.insert(Linked {
                                symbol: name.clone(),
                                used_in: unit.to_owned(),
                                home: home.to_owned(),
                            });
                            continue;
                        }
                        Err(reason) => reason,
                    },
                };
                // An internal name means nothing outside its own unit.
                let private = (binding == Binding::Internal).then(|| unit.to_owned());
                let symbol = used.symbol.to_string();
                let same_name = definers.get(&key(&used.symbol));
                let row = rows
                    .entry((used.symbol.kind(), symbol.clone(), reason.clone(), private))
                    .or_insert_with(|| Undefined {
                        kind: used.symbol.kind(),
                        symbol,
                        reason,
                        binding,
                        declared_contract: name
                            .is_some_and(|name| contracts.functions().contains_key(name)),
                        units: BTreeMap::new(),
                        obligations: BTreeMap::new(),
                        unattributed_sites: 0,
                        sites_without_obligation: 0,
                        same_name_in: same_name
                            .into_iter()
                            .flatten()
                            .map(|unit| (*unit).to_owned())
                            .collect(),
                    });
                row.add(unit, table, &used.uses);
            }
        }
    }
    report.linked = linked.into_iter().collect();
    report.undefined = rows.into_values().collect();
    report
}

impl UndefinedAfterLink {
    fn note_open(&mut self, open: &[OpenMark]) {
        for cause in open.iter().map(|mark| mark.cause).collect::<BTreeSet<_>>() {
            *self.open_tables.entry(cause).or_default() += 1;
            for (kind, complete) in &mut self.complete {
                *complete &= !cause.affects(*kind);
            }
        }
    }
}

impl SiteCounts {
    fn count(&mut self, waits: &Waits) {
        self.total += 1;
        match waits {
            Waits::Unattributed => self.unattributed += 1,
            Waits::Nothing => self.without_obligation += 1,
            Waits::Obligations(_) => self.with_obligation += 1,
        }
    }
}

impl Undefined {
    fn add(&mut self, unit: &str, table: &SymbolTable, uses: &[UseSite]) {
        *self.units.entry(unit.to_owned()).or_default() += uses.len();
        for site in uses {
            match &site.waits {
                Waits::Unattributed => self.unattributed_sites += 1,
                Waits::Nothing => self.sites_without_obligation += 1,
                Waits::Obligations(waiting) => {
                    for index in waiting {
                        // An index out of range names nothing.
                        match table.obligations.get(*index as usize) {
                            Some(text) => *self.obligations.entry(text.clone()).or_default() += 1,
                            None => self.unattributed_sites += 1,
                        }
                    }
                }
            }
        }
    }
}

/// Every table of a unit: its fragments, its file scope, its unextracted
/// bodies.
fn tables(manifest: &UnitFragmentManifest) -> impl Iterator<Item = (Option<&str>, &SymbolTable)> {
    manifest
        .functions
        .iter()
        .map(|entry| (Some(entry.function.as_str()), &entry.symbols))
        .chain(std::iter::once((None, &manifest.unit_symbols.file_scope)))
        .chain(
            manifest
                .unit_symbols
                .unextracted
                .iter()
                .map(|(name, table)| (Some(name.as_str()), table)),
        )
}

/// Same-name lookup ignores whether a unit knows the object as a slot.
fn key(symbol: &Symbol) -> String {
    let space = match symbol {
        Symbol::Function(_) => "function",
        Symbol::Global(_) | Symbol::GlobalSlot(_) | Symbol::LocalStatic { .. } => "object",
        Symbol::Field(_) | Symbol::FieldSlot(_) => "place",
    };
    format!("{space} {symbol}")
}

/// What decides whether a premised home resolves a use.
struct Linker<'a> {
    bindings: &'a BTreeMap<(&'a str, &'a str), Binding>,
    definitions: &'a BTreeMap<String, Vec<String>>,
    targets: &'a BTreeMap<&'a str, Option<&'a str>>,
    premise: &'a ExternalLinkPremise,
    context: &'a LinkContext,
}

impl<'a> Linker<'a> {
    fn link(&self, name: &str, unit: &str) -> Result<&'a str, StaysUndefined> {
        let home = self
            .premise
            .home_for(name)
            .ok_or(StaysUndefined::NoLinkPremise)?;
        match self.bindings.get(&(home, name)) {
            None => return Err(StaysUndefined::HomeDoesNotDefine),
            Some(Binding::External | Binding::Internal) => {} // rule 40 refuses `static`
            Some(_) => return Err(StaysUndefined::NotAStrongDefinition),
        }
        let absent = CallerLinkExpectation {
            callee: name.to_owned(),
            declared_signature: None,
            config_id: String::new(),
        };
        let standing = check_linked_call(
            &LinkedCall {
                caller_unit: unit,
                caller_target: self.targets.get(unit).copied().flatten(),
                expectation: self
                    .context
                    .caller_expectations
                    .get(&(unit.to_owned(), name.to_owned()))
                    .unwrap_or(&absent),
                home_unit: Some(home),
                home_target: self.targets.get(home).copied().flatten(),
                export: self
                    .context
                    .link_exports
                    .get(&(home.to_owned(), name.to_owned())),
                definitions: self.definitions.get(name).map_or(&[], Vec::as_slice),
                derived_standing: self.context.derived_standing.as_deref(),
            },
            true,
        );
        match standing.refusal_reason() {
            None => Ok(home),
            Some(reason) => Err(StaysUndefined::LinkStandingRefused(reason)),
        }
    }
}
