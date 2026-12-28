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

//! Custody traits (card **R130-INSTANCE-TRAIT**, contract specification
//! §C04.23; USER DECISIONS 2026-12-06: "A: impl per function", impls in the
//! declaring module, trait default items with overrides, items sealed unless
//! marked `quant #overwritable`, a missing required item invalidates the
//! contract).
//!
//! ```text
//! trait InstanceRegistry: resource_registration {
//!     owner: formal = config;
//!     quant #overwritable;
//!     list: field = inputs;
//!     ...
//! };
//! impl InstanceRegistry for flb_output_new { list = outputs; };
//! extern fn flb_output_new(...) -> ptr<mut, u8>
//! contract { requires resource_contract_v1; quant #via InstanceRegistry; ... };
//! ```
//!
//! # What a trait is
//!
//! A trait refines one built-in **capability**, whose item schema (each
//! item's name and kind) and lowering into contract clauses are fixed
//! here: a trait chooses defaults and which defaults an impl may override,
//! never what an item means. The admitted data-carrying capabilities are
//! `resource_registration` (§C04.23.4: the call creates one instance, links
//! it into a list of an owner object and keeps arguments in it),
//! `quant_variant` (§C04.13.2a / §C04.23.5: the call returns a signed status
//! code whose complementary arms carry per-arm custody/out/written
//! fragments), and `array_bounds` (§C04.23.5a: the call's buffer/length
//! extent and optional out-length / block-ratio bounds, lowered to
//! `quant #bounds` clauses).
//!
//! # Resolution (fail-closed)
//!
//! * **Opt-in only.** A declaration receives a trait's items only through
//!   its own `quant #via TRAIT;` clause, and only together with exactly one
//!   `impl TRAIT for FUNCTION { ... };` (which may be empty). A declaration
//!   without the clause receives nothing; an undeclared function stays
//!   uncontracted.
//! * **Scope.** An unqualified trait is looked up among the module's own
//!   traits; `NS::TRAIT` among the traits of the modules it includes directly
//!   from the crate whose namespace that is (the `contract inherit` rule).
//!   The impls visible to a declaration are those of its own module and of
//!   the modules it includes directly. None, or more than one, for the
//!   (trait, function) pair refuses (`QT004`, `QT005`).
//! * **Items.** An impl may supply an item with no default (a required
//!   item) and may override a default only where the trait marks the item
//!   `quant #overwritable;`. Overriding a sealed item (`QT008`), leaving out a
//!   required one (`QT009`), naming an item the trait does not declare or
//!   naming one twice (`QT006`), and a value of the wrong kind (`QT007`) each
//!   refuse the whole load: a contract with an invalid impl is never
//!   published, never read as uncontracted.
//!
//! The elaborated text (the module with every trait and impl item blanked
//! and each `quant #via TRAIT;` replaced by the lowered clauses) is what every
//! consumer parses; the bindings travel as [`ContractTraitBinding`] in the
//! module's inclusion evidence and replay with it.
//!
//! Lean model: `proof/QCore/CustodyTrait.lean`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use qcore_frontend::contract_trait::{
    ContractImplDecl, ContractInjection, ContractTraitDecl, ContractTraitItem,
};
use qcore_schemas::contract::ContractTraitBinding;
use qcore_schemas::relational_post::RelationOp;

use crate::quant_variant_loader::{
    QuantVariantTraitDef, QuantVariantTraitImpl, QuantVariantTraitItem, TraitFragmentKind,
    VariantFragmentInput, elaborate_quant_variant_trait,
};

/// The trait refusals, in their own loader-owned `QT` namespace (the `QI` /
/// `QL` precedent; no `Q` route code is allocated). Meanings:
/// `docs/agents/diagnostics.md` and contract specification §C04.23.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TraitCode {
    /// A malformed `trait`, `impl` or `quant #via` form, or a `#via` clause
    /// outside a declaration's contract or stated twice by one declaration.
    Qt001,
    /// An ill-formed trait: an unknown capability; an item the capability
    /// does not have, of another kind, declared twice or left out; a default
    /// of the wrong kind; `quant #overwritable;` on an item with no default;
    /// a trait name declared twice in one module.
    Qt002,
    /// A trait no scope resolves (unqualified and not declared in this
    /// module, or `NS::TRAIT` and not in exactly one directly included module
    /// of that namespace).
    Qt003,
    /// A declaration binds a trait and no impl for it is visible.
    Qt004,
    /// More than one impl of one trait for one function is visible, or one
    /// module states two.
    Qt005,
    /// An impl names an item its trait does not declare, or names one twice.
    Qt006,
    /// An impl (or default) value of the wrong kind: a formal that is no
    /// parameter of the bound function, a non-identifier, or `none` where the
    /// item admits no `none`.
    Qt007,
    /// An impl overrides a default item its trait does not mark
    /// `quant #overwritable;` (sealed).
    Qt008,
    /// An impl leaves out an item its trait declares with no default: the
    /// contract is invalid.
    Qt009,
    /// A resolved impl violates its capability's obligations (for
    /// `resource_registration`: the owner and a kept parameter are distinct,
    /// a kept parameter has a slot and only then).
    Qt010,
    /// An impl for a declaration of the same module that does not bind its
    /// trait with `quant #via`.
    Qt011,
    /// A registration clause on a declaration no trait binding states: the
    /// registration clauses are the elaborated form of `quant #via`, never
    /// written by hand on a published route.
    Qt012,
    /// An impl for a built-in type (`impl TRAIT for type TYPE`) outside the
    /// closed refinement prelude: built-in type impls are admitted only
    /// there, each with its Lean witness (USER DECISION 2026-12-06,
    /// "Closed prelude"; contract specification C04.23.6; card
    /// R131-CONST-REFINES-MUT).
    Qt013,
    /// `quant #sealed;` with nothing to close: on a trait item (nothing is
    /// open before the trait), or on an impl's supply of a required item
    /// (USER DECISION 2026-12-06: `#sealed` is valid only after
    /// `#overwritable` opened the item).
    Qt014,
    /// An override of an item an earlier override closed with
    /// `quant #sealed;`.
    Qt015,
    /// An injected clause (`quant #inject`) that is a registration clause or
    /// a trait form: what a capability lowers is never injected by hand.
    Qt016,
    /// Card R131-CONST-REFINES-MUT (C04.23.6 point 5): a relation item
    /// opened or written. `quant #overwritable` on a relation item, an impl
    /// that writes one, and a function impl (or any impl outside the
    /// prelude) of a relation trait: relation items are always sealed.
    Qt017,
    /// Card R131-CONST-REFINES-MUT (C04.23.6): a prelude impl that names no
    /// Lean witness (`quant #witness THEOREM;`), or names one that is not a
    /// theorem of `QCore.ViewRefinement`.
    Qt018,
}

impl TraitCode {
    /// The stable spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Qt001 => "QT001",
            Self::Qt002 => "QT002",
            Self::Qt003 => "QT003",
            Self::Qt004 => "QT004",
            Self::Qt005 => "QT005",
            Self::Qt006 => "QT006",
            Self::Qt007 => "QT007",
            Self::Qt008 => "QT008",
            Self::Qt009 => "QT009",
            Self::Qt010 => "QT010",
            Self::Qt011 => "QT011",
            Self::Qt012 => "QT012",
            Self::Qt013 => "QT013",
            Self::Qt014 => "QT014",
            Self::Qt015 => "QT015",
            Self::Qt016 => "QT016",
            Self::Qt017 => "QT017",
            Self::Qt018 => "QT018",
        }
    }
}

impl fmt::Display for TraitCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A trait refusal before it is placed in a module.
pub(crate) type Refusal = (TraitCode, String);

/// An item's kind: what a value of it denotes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemKind {
    /// A parameter of the bound function, by name.
    Formal,
    /// A C member name.
    Field,
    /// A C function name.
    Function,
    /// A canonical return-code comparison operator (`eq`, `ne`, `lt`, `le`,
    /// `gt`, `ge`).
    Op,
    /// A canonical signed 32-bit decimal integer literal (`0`, `-1`, …).
    Int,
    /// A `quant variant` arm fragment (`none`, `custody`, `out_nonnull`,
    /// `out_nullable`, `written`).
    Fragment,
}

impl ItemKind {
    const fn spelling(self) -> &'static str {
        match self {
            Self::Formal => "formal",
            Self::Field => "field",
            Self::Function => "function",
            Self::Op => "op",
            Self::Int => "int",
            Self::Fragment => "fragment",
        }
    }

    fn from_spelling(spelling: &str) -> Option<Self> {
        Some(match spelling {
            "formal" => Self::Formal,
            "field" => Self::Field,
            "function" => Self::Function,
            "op" => Self::Op,
            "int" => Self::Int,
            "fragment" => Self::Fragment,
            _ => return None,
        })
    }
}

/// One item of a capability's fixed schema.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CapabilityItem {
    pub(crate) name: &'static str,
    pub(crate) kind: ItemKind,
    /// Whether the value `none` (the item states nothing) is admitted.
    pub(crate) none: bool,
}

/// The word an item's value takes to state nothing.
pub(crate) const NONE: &str = "none";

/// The registration capability (§C04.23.4).
pub(crate) const RESOURCE_REGISTRATION: &str = "resource_registration";

const REGISTRATION_ITEMS: [CapabilityItem; 7] = [
    CapabilityItem {
        name: "owner",
        kind: ItemKind::Formal,
        none: false,
    },
    CapabilityItem {
        name: "list",
        kind: ItemKind::Field,
        none: false,
    },
    CapabilityItem {
        name: "owner_slot",
        kind: ItemKind::Field,
        none: true,
    },
    CapabilityItem {
        name: "owner_keeper",
        kind: ItemKind::Field,
        none: true,
    },
    CapabilityItem {
        name: "retained",
        kind: ItemKind::Formal,
        none: true,
    },
    CapabilityItem {
        name: "retained_slot",
        kind: ItemKind::Field,
        none: true,
    },
    CapabilityItem {
        name: "teardown",
        kind: ItemKind::Function,
        none: false,
    },
];

/// The `quant_variant` capability (§C04.13.2a / §C04.23.5).
pub(crate) const QUANT_VARIANT: &str = "quant_variant";

const QUANT_VARIANT_ITEMS: [CapabilityItem; 5] = [
    CapabilityItem {
        name: "subject",
        kind: ItemKind::Formal,
        none: false,
    },
    CapabilityItem {
        name: "success_op",
        kind: ItemKind::Op,
        none: false,
    },
    CapabilityItem {
        name: "success_code",
        kind: ItemKind::Int,
        none: false,
    },
    CapabilityItem {
        name: "success_fragment",
        kind: ItemKind::Fragment,
        none: false,
    },
    CapabilityItem {
        name: "failure_fragment",
        kind: ItemKind::Fragment,
        none: false,
    },
];

/// The `array_bounds` capability (§C04.23.5a).
pub(crate) const ARRAY_BOUNDS: &str = "array_bounds";

const ARRAY_BOUNDS_ITEMS: [CapabilityItem; 5] = [
    CapabilityItem {
        name: "buf",
        kind: ItemKind::Formal,
        none: false,
    },
    CapabilityItem {
        name: "len",
        kind: ItemKind::Formal,
        none: false,
    },
    CapabilityItem {
        name: "out_len",
        kind: ItemKind::Formal,
        none: true,
    },
    CapabilityItem {
        name: "in_block",
        kind: ItemKind::Int,
        none: true,
    },
    CapabilityItem {
        name: "out_block",
        kind: ItemKind::Int,
        none: true,
    },
];

/// The capabilities a trait may refine, with their item schemas.
pub(crate) fn capability(name: &str) -> Option<&'static [CapabilityItem]> {
    match name {
        RESOURCE_REGISTRATION => Some(&REGISTRATION_ITEMS[..]),
        QUANT_VARIANT => Some(&QUANT_VARIANT_ITEMS[..]),
        ARRAY_BOUNDS => Some(&ARRAY_BOUNDS_ITEMS[..]),
        _ => None,
    }
}

fn canonical_capability_name(name: &str) -> Option<&'static str> {
    match name {
        RESOURCE_REGISTRATION => Some(RESOURCE_REGISTRATION),
        QUANT_VARIANT => Some(QUANT_VARIANT),
        ARRAY_BOUNDS => Some(ARRAY_BOUNDS),
        _ => None,
    }
}

fn parse_canonical_i32(value: &str) -> Option<i64> {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    if negative && digits == "0" {
        return None;
    }
    let parsed: i32 = value.parse().ok()?;
    Some(i64::from(parsed))
}

fn parse_trait_fragment(value: &str) -> Option<TraitFragmentKind> {
    Some(match value {
        "none" => TraitFragmentKind::None,
        "custody" => TraitFragmentKind::Custody,
        "out_nonnull" => TraitFragmentKind::OutNonnull,
        "out_nullable" => TraitFragmentKind::OutNullable,
        "written" => TraitFragmentKind::Written,
        _ => return None,
    })
}

fn identifier(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// A trait that passed [`check_trait`]: its items in capability order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedTrait {
    pub(crate) name: String,
    pub(crate) capability: &'static str,
    pub(crate) items: Vec<(CapabilityItem, ContractTraitItem)>,
    /// What every binding of the trait receives besides the lowering.
    pub(crate) injections: Vec<ContractInjection>,
}

impl PartialEq for CapabilityItem {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.kind == other.kind && self.none == other.none
    }
}
impl Eq for CapabilityItem {}

/// Whether `value` is a well-kinded value of `item` *before* the bound
/// function is known (a formal is checked against the parameters when an
/// impl resolves).
fn value_shape(item: &CapabilityItem, value: &str) -> bool {
    match item.kind {
        ItemKind::Formal | ItemKind::Field | ItemKind::Function => {
            if value == NONE {
                item.none
            } else {
                identifier(value)
            }
        }
        ItemKind::Op => RelationOp::from_spelling(value).is_some(),
        ItemKind::Int => {
            if value == NONE {
                item.none
            } else {
                parse_canonical_i32(value).is_some()
            }
        }
        ItemKind::Fragment => parse_trait_fragment(value).is_some(),
    }
}

/// Check one trait against its capability (`QT002`).
pub(crate) fn check_trait(declaration: &ContractTraitDecl) -> Result<CheckedTrait, Refusal> {
    let refuse = |message: String| (TraitCode::Qt002, message);
    let name = &declaration.name;
    // Card R131-CONST-REFINES-MUT (C04.23.6): relation traits live only in
    // the closed refinement prelude, whose names no module may reuse.
    if qcore_frontend::contract_trait::is_prelude_relation(name)
        || declaration.capability == crate::view_refinement::REFINEMENT
    {
        return Err(refuse(format!(
            "trait `{name}: {}` is a relation trait; relation traits are declared only in the \
             closed refinement prelude (C04.23.6)",
            declaration.capability
        )));
    }
    if !declaration.params.is_empty() {
        return Err(refuse(format!(
            "trait `{name}` takes type parameters; only the prelude's relation traits do"
        )));
    }
    let (cap_name, schema) = canonical_capability_name(&declaration.capability)
        .and_then(|cap| capability(cap).map(|schema| (cap, schema)))
        .ok_or_else(|| {
            refuse(format!(
                "trait `{name}` refines `{}`, which is no capability (admitted: \
                 `{RESOURCE_REGISTRATION}`, `{QUANT_VARIANT}`, `{ARRAY_BOUNDS}`)",
                declaration.capability
            ))
        })?;
    let mut seen = BTreeSet::new();
    for item in &declaration.items {
        if item.sealed {
            return Err((
                TraitCode::Qt014,
                format!(
                    "trait `{name}` marks `{}` `quant #sealed;`: nothing is open before the \
                     trait, so it closes nothing (an impl seals its own override)",
                    item.name
                ),
            ));
        }
        let Some(slot) = schema.iter().find(|slot| slot.name == item.name) else {
            return Err(refuse(format!(
                "trait `{name}` declares `{}`, which `{}` does not have",
                item.name, declaration.capability
            )));
        };
        if !seen.insert(item.name.as_str()) {
            return Err(refuse(format!(
                "trait `{name}` declares `{}` twice",
                item.name
            )));
        }
        if ItemKind::from_spelling(&item.kind) != Some(slot.kind) {
            return Err(refuse(format!(
                "trait `{name}` declares `{}: {}`; the capability's `{}` is a `{}`",
                item.name,
                item.kind,
                item.name,
                slot.kind.spelling()
            )));
        }
        match &item.default {
            None if item.overwritable => {
                return Err(refuse(format!(
                    "trait `{name}` marks `{}` `quant #overwritable;` but gives it no default: \
                     an item with no default is supplied by every impl, never overridden",
                    item.name
                )));
            }
            Some(value) if !value_shape(slot, value) => {
                return Err(refuse(format!(
                    "trait `{name}`'s default `{} = {value}` is not a `{}`{}",
                    item.name,
                    slot.kind.spelling(),
                    if slot.none { " or `none`" } else { "" }
                )));
            }
            _ => {}
        }
    }
    let mut items = Vec::with_capacity(schema.len());
    for slot in schema {
        let Some(item) = declaration.items.iter().find(|item| item.name == slot.name) else {
            return Err(refuse(format!(
                "trait `{name}` leaves out the capability's item `{}`",
                slot.name
            )));
        };
        items.push((*slot, item.clone()));
    }
    for injected in &declaration.injections {
        check_injection(injected)?;
    }
    Ok(CheckedTrait {
        name: name.clone(),
        capability: cap_name,
        items,
        injections: declaration.injections.clone(),
    })
}

/// The values one impl resolves to: every item's value by name, and the
/// items the impl supplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedItems {
    pub(crate) values: BTreeMap<String, String>,
    pub(crate) supplied: Vec<String>,
}

/// Resolve an impl's items against its trait for a function whose
/// parameters are `parameters` (`QT006`-`QT010`).
pub(crate) fn resolve_items(
    checked: &CheckedTrait,
    implementation: &ContractImplDecl,
    parameters: &[String],
) -> Result<ResolvedItems, Refusal> {
    resolve_layers(checked, &[implementation], parameters)
}

/// What one item is while the layers apply: its value (none for a required
/// item not yet supplied), whether it is open to an override, and whether a
/// `#sealed` override closed it.
struct ItemState {
    value: Option<String>,
    open: bool,
    sealed: bool,
}

/// Resolve the impl layers of one binding over the trait, most general first
/// (USER DECISIONS 2026-12-06): an item is closed unless the trait marks it
/// `quant #overwritable;`; a later layer may override an open item, and the
/// later layer wins; an override marked `quant #sealed;` closes the item to
/// every later layer (`QT015`); `#sealed` on anything no `#overwritable`
/// opened closes nothing and refuses (`QT014`), and so does `#sealed` on the
/// supply of a required item. This card's bindings have one layer, the
/// function impl; a type-impl layer before it is the designed extension
/// point (C04.23.6).
pub(crate) fn resolve_layers(
    checked: &CheckedTrait,
    layers: &[&ContractImplDecl],
    parameters: &[String],
) -> Result<ResolvedItems, Refusal> {
    let trait_name = &checked.name;
    let function = layers.last().map_or_else(
        || "?".to_owned(),
        |implementation| implementation.target.written(),
    );
    let function = &function;
    let mut states: BTreeMap<&str, ItemState> = checked
        .items
        .iter()
        .map(|(slot, item)| {
            (
                slot.name,
                ItemState {
                    value: item.default.clone(),
                    open: item.overwritable && item.default.is_some(),
                    sealed: false,
                },
            )
        })
        .collect();
    let mut supplied: Vec<String> = Vec::new();
    for implementation in layers {
        let target = implementation.target.written();
        for injected in &implementation.injections {
            check_injection(injected)?;
        }
        let mut seen = BTreeSet::new();
        for written in &implementation.items {
            let name = written.name.as_str();
            let Some(state) = states.get_mut(name) else {
                return Err((
                    TraitCode::Qt006,
                    format!(
                        "impl {trait_name} for {target} names `{name}`, which the trait does not \
                         declare"
                    ),
                ));
            };
            if !seen.insert(name) {
                return Err((
                    TraitCode::Qt006,
                    format!("impl {trait_name} for {target} names `{name}` twice"),
                ));
            }
            let required = checked
                .items
                .iter()
                .any(|(slot, item)| slot.name == name && item.default.is_none());
            if required && state.value.is_none() {
                // Supplying a required item is not an override: nothing was
                // open, so nothing can be sealed.
                if written.sealed {
                    return Err((
                        TraitCode::Qt014,
                        format!(
                            "impl {trait_name} for {target} marks its supply of the required \
                             item `{name}` `quant #sealed;`, which closes nothing no \
                             `#overwritable` opened"
                        ),
                    ));
                }
            } else if state.sealed {
                return Err((
                    TraitCode::Qt015,
                    format!(
                        "impl {trait_name} for {target} overrides `{name}`, which an earlier \
                         override closed with `quant #sealed;`"
                    ),
                ));
            } else if !state.open {
                return Err((
                    TraitCode::Qt008,
                    format!(
                        "impl {trait_name} for {target} overrides `{name}`, which the trait \
                         seals: only an item marked `quant #overwritable;` may be overridden"
                    ),
                ));
            } else if written.sealed {
                state.open = false;
                state.sealed = true;
            }
            state.value = Some(written.value.clone());
            if !supplied.iter().any(|known| known == name) {
                supplied.push(name.to_owned());
            }
        }
    }
    let mut values = BTreeMap::new();
    for (slot, _) in &checked.items {
        let Some(value) = states[slot.name].value.clone() else {
            return Err((
                TraitCode::Qt009,
                format!(
                    "impl {trait_name} for {function} leaves out `{}`, which the trait declares \
                     with no default: the contract of `{function}` is invalid",
                    slot.name
                ),
            ));
        };
        let well_kinded = value_shape(slot, &value)
            && (slot.kind != ItemKind::Formal || value == NONE || parameters.contains(&value));
        if !well_kinded {
            return Err((
                TraitCode::Qt007,
                format!(
                    "impl {trait_name} for {function}: `{} = {value}` is not a `{}`{}{}",
                    slot.name,
                    slot.kind.spelling(),
                    if slot.kind == ItemKind::Formal {
                        format!(" of `{function}`")
                    } else {
                        String::new()
                    },
                    if slot.none { " or `none`" } else { "" }
                ),
            ));
        }
        values.insert(slot.name.to_owned(), value);
    }
    // Keep the trait's item order in the supplied list.
    supplied.sort_by_key(|name| {
        checked
            .items
            .iter()
            .position(|(slot, _)| slot.name == name.as_str())
    });
    match checked.capability {
        RESOURCE_REGISTRATION => registration_obligations(trait_name, function, &values)?,
        QUANT_VARIANT => {
            lower_quant_variant(&values)?;
        }
        ARRAY_BOUNDS => {
            array_bounds_obligations(trait_name, function, &values)?;
            lower_array_bounds(&values)?;
        }
        other => {
            return Err((
                TraitCode::Qt002,
                format!("trait `{trait_name}` refines unknown capability `{other}`"),
            ));
        }
    }
    Ok(ResolvedItems { values, supplied })
}

/// The `resource_registration` obligations every resolved impl meets,
/// defaults and overrides alike (`QT010`; Lean `CustodyTrait.Lawful`).
fn registration_obligations(
    trait_name: &str,
    function: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), Refusal> {
    let refuse = |message: &str| {
        (
            TraitCode::Qt010,
            format!("impl {trait_name} for {function}: {message}"),
        )
    };
    let get = |name: &str| values.get(name).map_or(NONE, String::as_str);
    if get("owner") == get("retained") {
        return Err(refuse(
            "the owner is not also the kept parameter (an owner keeping itself is an owner slot)",
        ));
    }
    if (get("retained") == NONE) != (get("retained_slot") == NONE) {
        return Err(refuse(
            "a kept parameter has exactly one slot, and a slot exactly one kept parameter",
        ));
    }
    Ok(())
}

/// The resource v1 clauses a resolved registration lowers to, as
/// `(introducer, expression)` pairs, in the order the specification gives
/// (§C04.23.4).
pub(crate) fn lower_registration(
    trait_name: &str,
    values: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let get = |name: &str| values.get(name).map_or(NONE, String::as_str).to_owned();
    let owner = get("owner");
    let retained = get("retained");
    let ensures = |expression: String| ("ensures normal".to_owned(), expression);
    let mut clauses = vec![ensures(format!("resource_borrowed({owner})"))];
    if retained != NONE {
        clauses.push(ensures(format!("resource_borrowed({retained})")));
        clauses.push(ensures(format!(
            "resource_retained_by({retained}, {owner})"
        )));
    }
    clauses.push(ensures(format!(
        "resource_return_interior({owner}, nullable)"
    )));
    clauses.push(ensures(format!(
        "resource_registered({trait_name}, {owner}, {}, {})",
        get("list"),
        get("teardown")
    )));
    for slot in ["owner_slot", "owner_keeper"] {
        let field = get(slot);
        if field != NONE {
            clauses.push(ensures(format!(
                "resource_registered_slot({owner}, {field})"
            )));
        }
    }
    if retained != NONE {
        clauses.push(ensures(format!(
            "resource_registered_slot({retained}, {})",
            get("retained_slot")
        )));
    }
    clauses
}

fn format_variant_fragment(fragment: &VariantFragmentInput) -> String {
    match fragment {
        VariantFragmentInput::None => "none".to_owned(),
        VariantFragmentInput::Custody(param) => format!("custody({param})"),
        VariantFragmentInput::Out { param, nullable } => {
            let nullability = if *nullable { "nullable" } else { "nonnull" };
            format!("out({param}, {nullability})")
        }
        VariantFragmentInput::Written(param) => format!("written({param})"),
    }
}

/// Elaborate a resolved `quant_variant` trait binding into its inline
/// `quant variant { on_return(OP, K) carries FRAG1; on_return(COMP_OP, K) carries FRAG2; };`
/// contract clause, returned as a `(introducer, expression)` pair matching
/// [`lower_registration`] (§C04.13.2a / §C04.23.5).
pub(crate) fn lower_quant_variant(
    values: &BTreeMap<String, String>,
) -> Result<Vec<(String, String)>, Refusal> {
    let required = |name: &str| {
        values.get(name).ok_or_else(|| {
            (
                TraitCode::Qt009,
                format!("quant_variant lowering missing `{name}`"),
            )
        })
    };
    let subject = required("subject")?;
    let success_op_str = required("success_op")?;
    let success_op = RelationOp::from_spelling(success_op_str).ok_or_else(|| {
        (
            TraitCode::Qt007,
            format!("quant_variant lowering invalid `success_op`: `{success_op_str}`"),
        )
    })?;
    let success_code_str = required("success_code")?;
    let success_code = parse_canonical_i32(success_code_str).ok_or_else(|| {
        (
            TraitCode::Qt007,
            format!("quant_variant lowering invalid `success_code`: `{success_code_str}`"),
        )
    })?;
    let success_fragment_str = required("success_fragment")?;
    let success_fragment = parse_trait_fragment(success_fragment_str).ok_or_else(|| {
        (
            TraitCode::Qt007,
            format!("quant_variant lowering invalid `success_fragment`: `{success_fragment_str}`"),
        )
    })?;
    let failure_fragment_str = required("failure_fragment")?;
    let failure_fragment = parse_trait_fragment(failure_fragment_str).ok_or_else(|| {
        (
            TraitCode::Qt007,
            format!("quant_variant lowering invalid `failure_fragment`: `{failure_fragment_str}`"),
        )
    })?;

    let def = QuantVariantTraitDef {
        subject: QuantVariantTraitItem::default_fixed(subject.clone()),
        success_op: QuantVariantTraitItem::default_fixed(success_op),
        success_code: QuantVariantTraitItem::default_fixed(success_code),
        success_fragment: QuantVariantTraitItem::default_fixed(success_fragment),
        failure_fragment: QuantVariantTraitItem::default_fixed(failure_fragment),
    };
    let arms = elaborate_quant_variant_trait(&def, &QuantVariantTraitImpl::default())
        .map_err(|message| (TraitCode::Qt010, message))?;
    let rendered_arms = arms
        .iter()
        .map(|arm| {
            format!(
                "on_return({}, {}) carries {};",
                arm.relation.op.spelling(),
                arm.relation.constant,
                format_variant_fragment(&arm.fragment),
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    Ok(vec![(
        "quant".to_owned(),
        format!("variant {{ {rendered_arms} }}"),
    )])
}

/// The `array_bounds` obligations every resolved impl meets, defaults and
/// overrides alike (`QT010`; §C04.23.5a).
fn array_bounds_obligations(
    trait_name: &str,
    function: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), Refusal> {
    let refuse = |message: &str| {
        (
            TraitCode::Qt010,
            format!("impl {trait_name} for {function}: {message}"),
        )
    };
    let get = |name: &str| values.get(name).map_or(NONE, String::as_str);
    let buf = get("buf");
    let len = get("len");
    let out_len = get("out_len");
    let in_block = get("in_block");
    let out_block = get("out_block");

    if buf == len {
        return Err(refuse(
            "`buf` and `len` must name distinct formal parameters",
        ));
    }
    if out_len != NONE && (out_len == buf || out_len == len) {
        return Err(refuse(
            "`out_len` must name a formal parameter distinct from `buf` and `len`",
        ));
    }
    let in_none = in_block == NONE;
    let out_none = out_block == NONE;
    if in_none != out_none {
        return Err(refuse(
            "`in_block` and `out_block` must either both be `none` or both be positive integers",
        ));
    }
    if !in_none {
        let in_val = parse_canonical_i32(in_block).ok_or_else(|| {
            (
                TraitCode::Qt007,
                format!("impl {trait_name} for {function}: invalid `in_block`: `{in_block}`"),
            )
        })?;
        let out_val = parse_canonical_i32(out_block).ok_or_else(|| {
            (
                TraitCode::Qt007,
                format!("impl {trait_name} for {function}: invalid `out_block`: `{out_block}`"),
            )
        })?;
        if in_val <= 0 || out_val <= 0 {
            return Err(refuse(
                "`in_block` and `out_block` must both be strictly positive (`> 0`)",
            ));
        }
    }
    Ok(())
}

/// Elaborate a resolved `array_bounds` trait binding into `quant #bounds`
/// contract clauses ready for `render_clauses` (§C04.23.5a).
pub(crate) fn lower_array_bounds(
    values: &BTreeMap<String, String>,
) -> Result<Vec<(String, String)>, Refusal> {
    let required = |name: &str| {
        values.get(name).ok_or_else(|| {
            (
                TraitCode::Qt009,
                format!("array_bounds lowering missing `{name}`"),
            )
        })
    };
    let buf = required("buf")?;
    let len = required("len")?;
    let out_len = required("out_len")?;
    let _in_block = required("in_block")?;
    let _out_block = required("out_block")?;

    let expr = if out_len == NONE {
        format!("#bounds extent #{buf} >= #{len}")
    } else {
        format!("#bounds {{ extent #{buf} >= #{len}; out_le #{out_len}, #{len}; }}")
    };
    Ok(vec![("quant".to_owned(), expr)])
}

/// Lower any checked capability's resolved items into `(introducer, expression)`
/// contract clauses ready for `render_clauses`.
#[allow(dead_code)]
pub(crate) fn lower_trait(
    checked: &CheckedTrait,
    values: &BTreeMap<String, String>,
) -> Result<Vec<(String, String)>, Refusal> {
    match checked.capability {
        RESOURCE_REGISTRATION => Ok(lower_registration(&checked.name, values)),
        QUANT_VARIANT => lower_quant_variant(values),
        ARRAY_BOUNDS => lower_array_bounds(values),
        other => Err((
            TraitCode::Qt002,
            format!(
                "trait `{}` refines unknown capability `{other}`",
                checked.name
            ),
        )),
    }
}

/// The words of an injected clause that would restate a capability's
/// lowering or a trait form.
const UNINJECTABLE: [&str; 2] = ["resource_registered", "resource_registered_slot"];

/// An injected clause may be any clause the declaration could state by
/// hand, except a registration clause (`QT016`): what a capability lowers
/// comes only from its items. A note is inert and always admitted.
fn check_injection(injected: &ContractInjection) -> Result<(), Refusal> {
    let ContractInjection::Clause(text) = injected else {
        return Ok(());
    };
    let words = text
        .split(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
        .collect::<Vec<_>>();
    if words.iter().any(|word| UNINJECTABLE.contains(word))
        || text.contains("#via")
        || text.contains("#sealed")
    {
        return Err((
            TraitCode::Qt016,
            format!(
                "`quant #inject {text};` restates a registration clause or a trait form; those \
                 come only from the capability's items"
            ),
        ));
    }
    Ok(())
}

/// The clauses a binding injects, in order: the trait's, then the impl's.
pub(crate) fn injected_clauses(
    checked: &CheckedTrait,
    implementation: &ContractImplDecl,
) -> Vec<String> {
    checked
        .injections
        .iter()
        .chain(&implementation.injections)
        .filter_map(|injected| match injected {
            ContractInjection::Clause(text) => Some(text.clone()),
            ContractInjection::Note(_) => None,
        })
        .collect()
}

/// The notes a binding carries, in the same order. Inert.
fn notes(checked: &CheckedTrait, implementation: &ContractImplDecl) -> Vec<String> {
    checked
        .injections
        .iter()
        .chain(&implementation.injections)
        .filter_map(|injected| match injected {
            ContractInjection::Note(text) => Some(text.clone()),
            ContractInjection::Clause(_) => None,
        })
        .collect()
}

/// The binding record of one resolved declaration.
pub(crate) fn binding(
    checked: &CheckedTrait,
    trait_module: &str,
    implementation: &ContractImplDecl,
    impl_module: &str,
    resolved: &ResolvedItems,
) -> ContractTraitBinding {
    ContractTraitBinding {
        trait_name: checked.name.clone(),
        trait_module: trait_module.to_owned(),
        capability: checked.capability.to_owned(),
        impl_module: impl_module.to_owned(),
        items: resolved.values.clone(),
        supplied: resolved.supplied.clone(),
        notes: notes(checked, implementation),
        injected: injected_clauses(checked, implementation),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_frontend::contract_trait::{
        ContractImplItem, ContractImplTarget, scan_contract_traits,
    };

    fn trait_and_impls(text: &str) -> (CheckedTrait, Vec<ContractImplDecl>) {
        let syntax = scan_contract_traits(text).expect("scans");
        (
            check_trait(&syntax.traits[0]).expect("checks"),
            syntax.impls,
        )
    }

    const TRAIT: &str = "module contract;
trait T: resource_registration {
    owner: formal = config;
    owner_slot: field = config;
    retained: formal = data;
    retained_slot: field = data;
    [[ quant #overwritable ]]
    list: field = inputs;
    owner_keeper: field = none;
    teardown: function;
};
";

    fn layer(items: &[(&str, &str, bool)]) -> ContractImplDecl {
        ContractImplDecl {
            span: qcore_frontend::lexer::Span { start: 0, end: 0 },
            namespace: None,
            trait_name: "T".into(),
            generics: Vec::new(),
            trait_args: Vec::new(),
            target: ContractImplTarget::Function("f".into()),
            witness: None,
            role: None,
            items: items
                .iter()
                .map(|(name, value, sealed)| ContractImplItem {
                    name: (*name).into(),
                    value: (*value).into(),
                    sealed: *sealed,
                })
                .collect(),
            injections: Vec::new(),
        }
    }

    fn params() -> Vec<String> {
        vec!["config".into(), "data".into()]
    }

    #[test]
    fn a_sealed_override_closes_the_item_to_every_later_layer() {
        let (checked, _) = trait_and_impls(TRAIT);
        // The more general layer overrides the open `list` and seals it.
        let general = layer(&[("list", "outputs", true), ("teardown", "out_exit", false)]);
        let specific = layer(&[("list", "filters", false)]);
        let refused = resolve_layers(&checked, &[&general, &specific], &params()).unwrap_err();
        assert_eq!(refused.0, TraitCode::Qt015, "{}", refused.1);
        // Unsealed, the later layer wins.
        let open = layer(&[("list", "outputs", false), ("teardown", "out_exit", false)]);
        let resolved = resolve_layers(&checked, &[&open, &specific], &params()).unwrap();
        assert_eq!(resolved.values["list"], "filters");
        // A sealed override with nothing after it resolves.
        let resolved = resolve_layers(&checked, &[&general], &params()).unwrap();
        assert_eq!(resolved.values["list"], "outputs");
    }

    #[test]
    fn sealed_with_nothing_to_close_refuses() {
        // On the supply of a required item.
        let (checked, _) = trait_and_impls(TRAIT);
        let required = layer(&[("teardown", "out_exit", true)]);
        let refused = resolve_layers(&checked, &[&required], &params()).unwrap_err();
        assert_eq!(refused.0, TraitCode::Qt014);
        // On a sealed (unmarked) default: an override, refused as such.
        let unmarked = layer(&[
            ("owner_keeper", "processor", true),
            ("teardown", "x", false),
        ]);
        assert_eq!(
            resolve_layers(&checked, &[&unmarked], &params())
                .unwrap_err()
                .0,
            TraitCode::Qt008
        );
        // On a trait item.
        let syntax = scan_contract_traits(&TRAIT.replace(
            "    [[ quant #overwritable ]]\n    list",
            "    [[ quant #sealed ]]\n    list",
        ))
        .unwrap();
        assert_eq!(
            check_trait(&syntax.traits[0]).unwrap_err().0,
            TraitCode::Qt014
        );
        let both = scan_contract_traits(&TRAIT.replace(
            "    [[ quant #overwritable ]]\n    list",
            "    [[ quant #overwritable ]]\n    [[ quant #sealed ]]\n    list",
        ))
        .unwrap();
        assert_eq!(
            check_trait(&both.traits[0]).unwrap_err().0,
            TraitCode::Qt014
        );
    }

    fn qv_trait_item(
        name: &str,
        kind: &str,
        default: Option<&str>,
        overwritable: bool,
        sealed: bool,
    ) -> ContractTraitItem {
        ContractTraitItem {
            name: name.into(),
            kind: kind.into(),
            default: default.map(str::to_owned),
            overwritable,
            sealed,
        }
    }

    fn delayed_consume_on_zero_decl() -> ContractTraitDecl {
        ContractTraitDecl {
            span: qcore_frontend::lexer::Span { start: 0, end: 0 },
            name: "DelayedConsumeOnZero".into(),
            params: Vec::new(),
            capability: QUANT_VARIANT.into(),
            items: vec![
                qv_trait_item("subject", "formal", None, false, false),
                qv_trait_item("success_op", "op", Some("eq"), true, false),
                qv_trait_item("success_code", "int", Some("0"), true, false),
                qv_trait_item("success_fragment", "fragment", Some("none"), false, false),
                qv_trait_item("failure_fragment", "fragment", Some("custody"), true, false),
            ],
            injections: Vec::new(),
        }
    }

    fn qv_impl(target_fn: &str, items: &[(&str, &str, bool)]) -> ContractImplDecl {
        ContractImplDecl {
            span: qcore_frontend::lexer::Span { start: 0, end: 0 },
            namespace: None,
            trait_name: "DelayedConsumeOnZero".into(),
            generics: Vec::new(),
            trait_args: Vec::new(),
            target: ContractImplTarget::Function(target_fn.into()),
            witness: None,
            role: None,
            items: items
                .iter()
                .map(|(name, value, sealed)| ContractImplItem {
                    name: (*name).into(),
                    value: (*value).into(),
                    sealed: *sealed,
                })
                .collect(),
            injections: Vec::new(),
        }
    }

    fn render_clauses_for_test(clauses: &[(String, String)]) -> String {
        clauses
            .iter()
            .map(|(introducer, expr)| format!("{introducer} {expr};"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn quant_variant_trait_elaborates_delayed_consume_on_zero() {
        let checked = check_trait(&delayed_consume_on_zero_decl()).expect("checks");
        assert_eq!(checked.capability, QUANT_VARIANT);
        assert_eq!(capability(QUANT_VARIANT).map(<[_]>::len), Some(5));

        let imp = qv_impl("queue_push", &[("subject", "item", false)]);
        let fn_params = vec!["q".into(), "item".into()];
        let resolved = resolve_items(&checked, &imp, &fn_params).expect("resolves");
        assert_eq!(resolved.supplied, vec!["subject"]);
        assert_eq!(resolved.values["subject"], "item");
        assert_eq!(resolved.values["success_op"], "eq");
        assert_eq!(resolved.values["success_code"], "0");
        assert_eq!(resolved.values["success_fragment"], "none");
        assert_eq!(resolved.values["failure_fragment"], "custody");

        let clauses = lower_trait(&checked, &resolved.values).expect("lowers");
        let rendered = render_clauses_for_test(&clauses);
        assert_eq!(
            rendered,
            "quant variant { on_return(eq, 0) carries none; on_return(ne, 0) carries custody(item); };"
        );

        let parsed =
            qcore_frontend::quant_variant_block::parse_quant_variant_block_source(&rendered)
                .expect("elaborated quant variant block parses cleanly");
        assert_eq!(parsed.arms.len(), 2);
        assert_eq!(parsed.arms[0].relation.op, RelationOp::Eq);
        assert_eq!(parsed.arms[0].relation.constant, 0);
        assert_eq!(
            parsed.arms[0].fragment,
            qcore_frontend::quant_variant_block::ParsedQuantVariantFragment::None
        );
        assert_eq!(parsed.arms[1].relation.op, RelationOp::Ne);
        assert_eq!(parsed.arms[1].relation.constant, 0);
        assert_eq!(
            parsed.arms[1].fragment,
            qcore_frontend::quant_variant_block::ParsedQuantVariantFragment::Custody("item".into())
        );

        let record = binding(&checked, "m::a", &imp, "m::b", &resolved);
        assert_eq!(record.capability, QUANT_VARIANT);
        assert_eq!(record.trait_name, "DelayedConsumeOnZero");
        assert_eq!(record.supplied, vec!["subject"]);
    }

    #[test]
    fn quant_variant_overwritable_override_and_all_fragment_kinds() {
        let mut decl = delayed_consume_on_zero_decl();
        decl.items[3].overwritable = true; // open `success_fragment` too
        let checked = check_trait(&decl).expect("checks");

        let imp_out = qv_impl(
            "open_handle",
            &[
                ("subject", "out_slot", false),
                ("success_op", "ge", false),
                ("success_code", "-1", false),
                ("success_fragment", "out_nonnull", false),
                ("failure_fragment", "none", false),
            ],
        );
        let resolved = resolve_items(&checked, &imp_out, &["ctx".into(), "out_slot".into()])
            .expect("resolves");
        let rendered = render_clauses_for_test(&lower_quant_variant(&resolved.values).unwrap());
        assert_eq!(
            rendered,
            "quant variant { on_return(ge, -1) carries out(out_slot, nonnull); on_return(lt, -1) carries none; };"
        );
        qcore_frontend::quant_variant_block::parse_quant_variant_block_source(&rendered)
            .expect("out_nonnull with negative code parses");

        let imp_written = qv_impl(
            "read_tag",
            &[
                ("subject", "buf", false),
                ("success_op", "ne", false),
                ("success_code", "0", false),
                ("success_fragment", "written", false),
                ("failure_fragment", "out_nullable", false),
            ],
        );
        let resolved_w = resolve_items(&checked, &imp_written, &["buf".into()]).expect("resolves");
        let rendered_w = render_clauses_for_test(&lower_quant_variant(&resolved_w.values).unwrap());
        assert_eq!(
            rendered_w,
            "quant variant { on_return(ne, 0) carries written(buf); on_return(eq, 0) carries out(buf, nullable); };"
        );
        qcore_frontend::quant_variant_block::parse_quant_variant_block_source(&rendered_w)
            .expect("written and out_nullable parse");
    }

    #[test]
    fn quant_variant_refuses_non_overwritable_default_qt008_and_missing_required_qt009() {
        let checked = check_trait(&delayed_consume_on_zero_decl()).expect("checks");
        let fn_params = vec!["p".into()];

        // `success_fragment` is a sealed (non-overwritable) default -> QT008.
        let bad_override = qv_impl(
            "f",
            &[
                ("subject", "p", false),
                ("success_fragment", "written", false),
            ],
        );
        let err = resolve_items(&checked, &bad_override, &fn_params).unwrap_err();
        assert_eq!(err.0, TraitCode::Qt008, "{}", err.1);

        // Missing required `subject` -> QT009.
        let missing_required = qv_impl("f", &[("success_code", "-1", false)]);
        let err = resolve_items(&checked, &missing_required, &fn_params).unwrap_err();
        assert_eq!(err.0, TraitCode::Qt009, "{}", err.1);
    }

    #[test]
    fn quant_variant_sealed_override_recloses_qt015_and_bad_sealed_qt014() {
        let checked = check_trait(&delayed_consume_on_zero_decl()).expect("checks");
        let fn_params = vec!["p".into()];

        // First layer overrides `#overwritable` `success_code` and re-seals it -> QT015 on second layer.
        let general = qv_impl(
            "f",
            &[("subject", "p", false), ("success_code", "-1", true)],
        );
        let specific = qv_impl("f", &[("success_code", "0", false)]);
        let err = resolve_layers(&checked, &[&general, &specific], &fn_params).unwrap_err();
        assert_eq!(err.0, TraitCode::Qt015, "{}", err.1);

        // Without `#sealed`, the later layer wins.
        let open = qv_impl(
            "f",
            &[("subject", "p", false), ("success_code", "-1", false)],
        );
        let resolved = resolve_layers(&checked, &[&open, &specific], &fn_params).expect("resolves");
        assert_eq!(resolved.values["success_code"], "0");

        // `#sealed` on a required item supply -> QT014.
        let sealed_required = qv_impl("f", &[("subject", "p", true)]);
        let err = resolve_items(&checked, &sealed_required, &fn_params).unwrap_err();
        assert_eq!(err.0, TraitCode::Qt014, "{}", err.1);

        // `#sealed` on a trait item -> QT014.
        let mut sealed_trait = delayed_consume_on_zero_decl();
        sealed_trait.items[1].sealed = true;
        assert_eq!(check_trait(&sealed_trait).unwrap_err().0, TraitCode::Qt014);
    }

    #[test]
    fn quant_variant_refuses_unknown_duplicate_and_malformed_items_qt006_qt007() {
        let checked = check_trait(&delayed_consume_on_zero_decl()).expect("checks");
        let fn_params = vec!["p".into()];

        // Unknown item -> QT006.
        let unknown = qv_impl("f", &[("subject", "p", false), ("extra", "0", false)]);
        assert_eq!(
            resolve_items(&checked, &unknown, &fn_params).unwrap_err().0,
            TraitCode::Qt006
        );

        // Duplicate item -> QT006.
        let duplicate = qv_impl("f", &[("subject", "p", false), ("subject", "p", false)]);
        assert_eq!(
            resolve_items(&checked, &duplicate, &fn_params)
                .unwrap_err()
                .0,
            TraitCode::Qt006
        );

        // Unknown formal parameter -> QT007.
        let bad_formal = qv_impl("f", &[("subject", "missing", false)]);
        assert_eq!(
            resolve_items(&checked, &bad_formal, &fn_params)
                .unwrap_err()
                .0,
            TraitCode::Qt007
        );

        // Invalid op, non-canonical int (-0, 01, overflow), invalid fragment -> QT007.
        for (item, bad_val) in [
            ("success_op", "approx"),
            ("success_code", "-0"),
            ("success_code", "01"),
            ("success_code", "2147483648"),
            ("success_code", "zero"),
            ("failure_fragment", "borrowed"),
        ] {
            let bad = qv_impl("f", &[("subject", "p", false), (item, bad_val, false)]);
            let err = resolve_items(&checked, &bad, &fn_params).unwrap_err();
            assert_eq!(
                err.0,
                TraitCode::Qt007,
                "expected QT007 for `{item} = {bad_val}`, got {}: {}",
                err.0,
                err.1
            );
        }

        // Invalid default in trait declaration -> QT002.
        let mut bad_default = delayed_consume_on_zero_decl();
        bad_default.items[2].default = Some("-0".into());
        assert_eq!(check_trait(&bad_default).unwrap_err().0, TraitCode::Qt002);
    }

    #[test]
    fn array_bounds_sealed_override_recloses_qt015_across_layers() {
        let src = "module contract;
trait CodecBounds: array_bounds {
    buf: formal = dst;
    len: formal = dlen;
    [[ quant #overwritable ]]
    out_len: formal = none;
    [[ quant #overwritable ]]
    in_block: int = 4;
    [[ quant #overwritable ]]
    out_block: int = 3;
};
";
        let (checked, _) = trait_and_impls(src);
        let params = vec!["dst".into(), "dlen".into(), "olen".into()];
        let mk_layer = |items: &[(&str, &str, bool)]| ContractImplDecl {
            span: qcore_frontend::lexer::Span { start: 0, end: 0 },
            namespace: None,
            trait_name: "CodecBounds".into(),
            generics: Vec::new(),
            trait_args: Vec::new(),
            target: ContractImplTarget::Function("decode".into()),
            witness: None,
            role: None,
            items: items
                .iter()
                .map(|(name, value, sealed)| ContractImplItem {
                    name: (*name).into(),
                    value: (*value).into(),
                    sealed: *sealed,
                })
                .collect(),
            injections: Vec::new(),
        };

        // First layer overrides `#overwritable` `in_block` and re-seals it -> QT015 on second layer.
        let general = mk_layer(&[("in_block", "2", true), ("out_block", "1", false)]);
        let specific = mk_layer(&[("in_block", "4", false)]);
        let err = resolve_layers(&checked, &[&general, &specific], &params).unwrap_err();
        assert_eq!(err.0, TraitCode::Qt015, "{}", err.1);

        // Unsealed first layer allows the later layer to win.
        let open = mk_layer(&[("in_block", "2", false), ("out_block", "1", false)]);
        let resolved = resolve_layers(&checked, &[&open, &specific], &params).expect("resolves");
        assert_eq!(resolved.values["in_block"], "4");
        assert_eq!(resolved.values["out_block"], "1");
    }
}
