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

//! Card **SLOT-MOVE-AND-INTERIOR-BORROW** (gateway rules 12x, 12y, 12z, 13a):
//! the route-G adapter of [`crate::slot_move_borrow`]. Thin hooks, each the
//! identity on every function that calls no slot-moving, derived-out or
//! borrowed-result callee:
//!
//! 1. [`Parser::slot_operands`] (inside rule 12t's `retaining_call`): reads
//!    each slot and base actual as spelled; what no state can decide refuses.
//! 2. [`apply`] (after rule 12t's `apply`): the slot move and the derived out
//!    slot against the state.
//! 3. [`before`] and [`after`] (around every transfer): a read of an
//!    invalidated name refuses; a mutation ends the borrows it may reach; a
//!    borrowed result is recorded, copied by an alias and dropped at a
//!    rebinding.
//! 4. [`settle`] (beside rule 12w's): in a unit that defines a declared
//!    member, a declaration its body does not validate is withdrawn.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    DerivedExtent, ResourceContracts, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use qcore_schemas::retained_by::RetainingContract;

use super::{
    AbstractPointer, AbstractState, Derivation, LegacyCfgNode, LegacyDiagnostic,
    LegacyDiagnosticKind, LegacyInstruction, Parser, Token,
};
use crate::slot_move_borrow::{
    OutSlotBefore, OutSlotOutcome, SlotBinding, SlotOutcome, decide_out, decide_slot,
};

/// A slot actual, as spelled.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SlotActual {
    /// `&L`.
    Local(String),
    /// A formal slot this body names only as whole slot actuals.
    CallerSlot(String),
    /// A null pointer constant.
    Null,
}

/// A derived out slot's base actual.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BaseActual {
    Place(String),
    Untracked,
}

/// One slot clause's operands at a call.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SlotOperand {
    Move {
        text: String,
        actual: SlotActual,
        nullable: bool,
        /// Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC (rule 12x amended): the
        /// names the call's other actuals mention
        /// ([`crate::slot_move_co_actual::mentioned_names`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        co_actuals: Vec<String>,
        /// Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS (rule 12x amended): the plain
        /// name the call's slot pointee result is bound to, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
    },
    Out {
        text: String,
        actual: SlotActual,
        base: BaseActual,
        nullable: bool,
        const_dropped: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nonnull_on_return: Option<qcore_schemas::relational_post::ReturnRelation>,
    },
}

/// Why a name's value is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Invalid {
    /// Rule 12x: an alias of an object a slot move moved.
    SlotMoved,
    /// Rule 12y: a borrow its parent's release or mutation ended.
    BorrowEnded,
    /// Card **REFCOUNT-RESOURCE-KIND** (rule 13b): a name bound to a
    /// reference family whose possibly-final drop discharged it.
    ReferenceDropped,
    /// Card **REFCOUNT-RESOURCE-KIND** (rule 13b): a name bound to an
    /// acquired family (the object a declared reference-returning call
    /// created at `site`) whose last drop discharged it; a further drop
    /// through it is an over-drop.
    ReferenceFreed { site: usize },
    /// Card **W43-COLLECTION-NAME-STORE**: a name whose owned heap object
    /// moved into an indexed collection (`v[i] = p`); every later read refuses
    /// until the name is rebound.
    CollectionStored,
}

/// One borrowed result a name holds (rule 12y): the take that produced it
/// (an alias keeps it) and the parent's root name (empty when the parent is
/// no name of this body).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Borrow {
    pub key: (usize, String),
    pub parent: String,
    /// Card SLOT-POINTEE-RESULT-STORED-BACK (rule 12x amended): the borrow
    /// is a slot pointee result of `parent`, the slot's own value after the
    /// call (an alias copies the mark).
    pub pointee: bool,
}

pub(super) const UNDECIDED: &str = "slot-move-undecided";
pub(super) const ALIAS: &str = "slot-move-alias";
pub(super) const ENDED: &str = "interior-borrow-ended";
pub(super) const OUT_UNDECIDED: &str = "out-derived-undecided";
pub(super) const COLLECTION_STORED: &str = "collection-stored-alias";

/// The refusal of a slot clause the call site does not decide.
#[must_use]
pub fn undecided_description(function: &str, actual: &str, reason: &str) -> String {
    format!("call to `{function}` with slot `{actual}`: {reason}")
}

fn is_identifier(text: &str) -> bool {
    super::token_shapes::is_identifier(text)
}

fn strip<'a>(mut argument: &'a [&'a str]) -> &'a [&'a str] {
    while argument.len() >= 2
        && argument[0] == "("
        && argument[argument.len() - 1] == ")"
        && close_of(argument, 0) == Some(argument.len() - 1)
    {
        argument = &argument[1..argument.len() - 1];
    }
    argument
}

/// The index of the `)` closing the `(` at `open`.
fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn is_null_constant(words: &[&str]) -> bool {
    let words = strip(words);
    matches!(words, ["NULL"] | ["0"] | ["nullptr"])
        || matches!(words, ["(", "void", "*", ")", rest @ ..] if is_null_constant(rest))
}

/// The callee and argument index of the whole actual at `at` in `body`, when
/// `body[at]` alone is that actual.
pub(super) fn whole_actual<'a>(body: &[&'a str], at: usize) -> Option<(&'a str, usize)> {
    let previous = at.checked_sub(1).map(|p| body[p])?;
    let next = body.get(at + 1).copied()?;
    if !matches!(previous, "(" | ",") || !matches!(next, "," | ")") {
        return None;
    }
    let mut depth = 0usize;
    let mut commas = 0usize;
    for index in (0..at).rev() {
        match body[index] {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            "(" => {
                let callee = index.checked_sub(1).map(|c| body[c])?;
                return is_identifier(callee).then_some((callee, commas));
            }
            "[" | "{" => return None,
            "," if depth == 0 => commas += 1,
            _ => {}
        }
    }
    None
}

/// `words` with every `-` `>` pair (the lexer emits each punctuator byte as
/// its own token) read as the one token `->`.
pub(super) fn arrows<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut merged = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        if words[at] == "-" && words.get(at + 1) == Some(&">") {
            merged.push("->");
            at += 2;
        } else {
            merged.push(words[at]);
            at += 1;
        }
    }
    merged
}

/// Whether `name` is mentioned in `body` only as a whole actual of a call
/// whose callee states a slot clause of the wanted kind at that position.
fn only_slot_mentions(
    body: &[&str],
    name: &str,
    contracts: &ResourceContracts,
    wanted: impl Fn(&RetainingContract, usize) -> bool,
) -> bool {
    let body = &arrows(body)[..];
    body.iter().enumerate().all(|(at, token)| {
        *token != name
            || matches!(at.checked_sub(1).map(|p| body[p]), Some("." | "->"))
            || whole_actual(body, at).is_some_and(|(callee, index)| {
                contracts
                    .retaining_contract(callee)
                    .is_some_and(|declaration| wanted(declaration, index))
            })
    })
}

fn moves_at(declaration: &RetainingContract, index: usize) -> bool {
    declaration
        .slot_moves
        .iter()
        .any(|moved| moved.slot == index)
}

/// Card SLOT-MOVE-SUMMARY-INFERENCE: the nullability of the slot move
/// `declaration` states at `index`, if any.
pub(super) fn moved_at(declaration: &RetainingContract, index: usize) -> Option<bool> {
    declaration
        .slot_moves
        .iter()
        .find(|moved| moved.slot == index)
        .map(|moved| moved.nullable)
}

fn outs_at(declaration: &RetainingContract, index: usize) -> bool {
    declaration.derived_outs.iter().any(|out| out.slot == index)
}

/// Extract `NAME` from a local slot address `&NAME` or `(void **) &NAME` /
/// `(const void **) &NAME` (after stripping outer parentheses).
fn local_slot_name<'a>(argument: &'a [&'a str]) -> Option<&'a str> {
    let words = strip(argument);
    match words {
        ["&", name] if is_identifier(name) => Some(*name),
        ["(", "void", "*", "*", ")", "&", name]
        | ["(", "const", "void", "*", "*", ")", "&", name]
            if is_identifier(name) =>
        {
            Some(*name)
        }
        _ => None,
    }
}

impl Parser<'_> {
    /// Rules 12x, 12z: whether `argument` is `&NAME` (or `(void **) &NAME`) at a
    /// slot position of the route-G callee `function` (its minted name). Such an
    /// actual is the slot's place, decided by [`apply`] against the state, not
    /// an unmodeled address.
    pub(super) fn slot_address(&self, function: &str, index: usize, argument: &[&str]) -> bool {
        let original = crate::retained_by::retained_callee(function).unwrap_or(function);
        self.contracts
            .retaining_contract(original)
            .is_some_and(|declaration| {
                (moves_at(declaration, index) || outs_at(declaration, index))
                    && local_slot_name(argument).is_some()
            })
    }

    /// Hook 1 (rules 12x, 12z): the slot operands of a call to `function`,
    /// or the refusal's description.
    pub(super) fn slot_operands(
        &self,
        function: &str,
        declaration: &RetainingContract,
        actual: &dyn Fn(usize) -> Option<Vec<String>>,
        body: Option<&[&str]>,
    ) -> Result<Vec<SlotOperand>, String> {
        let mut operands = Vec::new();
        let slot = |index: usize,
                    wanted: &dyn Fn(&RetainingContract, usize) -> bool|
         -> Result<(SlotActual, String), String> {
            let spelled = actual(index)
                .ok_or_else(|| undecided_description(function, "?", "the actual is not read"))?;
            let words = spelled.iter().map(String::as_str).collect::<Vec<_>>();
            let text = words.join(" ");
            let words = strip(&words);
            if let Some(name) = local_slot_name(words) {
                return Ok((SlotActual::Local(name.to_owned()), text));
            }
            match words {
                [name]
                    if is_identifier(name)
                        && self.caller_formals.contains(name)
                        && body.is_some_and(|body| {
                            only_slot_mentions(body, name, self.contracts, |d, i| wanted(d, i))
                        }) =>
                {
                    Ok((SlotActual::CallerSlot((*name).to_owned()), text))
                }
                words if is_null_constant(words) => Ok((SlotActual::Null, text)),
                _ => Err(undecided_description(
                    function,
                    &text,
                    "the slot is neither `&NAME`, a caller's slot passed through, nor NULL",
                )),
            }
        };
        for moved in &declaration.slot_moves {
            // Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: the other actuals' names.
            // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: every actual's, a variadic
            // tail's included (without a tail the arity gate refuses more).
            let co_actuals = (0..)
                .map_while(|index| actual(index).map(|words| (index, words)))
                .filter(|(index, _)| *index != moved.slot)
                .map(|(_, words)| words)
                .flat_map(|words| {
                    let words = words.iter().map(String::as_str).collect::<Vec<_>>();
                    crate::slot_move_co_actual::mentioned_names(&words)
                })
                .collect();
            let (slot_actual, text) = slot(moved.slot, &moves_at)?;
            operands.push(SlotOperand::Move {
                text,
                actual: slot_actual,
                nullable: moved.nullable,
                co_actuals,
                result: None,
            });
        }
        for out in &declaration.derived_outs {
            let (actual_slot, text) = slot(out.slot, &outs_at)?;
            let base = match &actual_slot {
                // A caller's slot passed through, or a NULL slot, binds
                // nothing here: the base is not read.
                SlotActual::CallerSlot(_) | SlotActual::Null => BaseActual::Untracked,
                SlotActual::Local(_) => {
                    let spelled = actual(out.base).ok_or_else(|| {
                        undecided_description(function, &text, "the base is not read")
                    })?;
                    let words = spelled.iter().map(String::as_str).collect::<Vec<_>>();
                    match super::derived_base(&words) {
                        super::DerivedBase::Place { place, .. } => BaseActual::Place(place),
                        super::DerivedBase::Untracked => BaseActual::Untracked,
                        super::DerivedBase::Unmodeled => {
                            match super::token_shapes::cast_place(&words) {
                                Some(place) => BaseActual::Place(place),
                                None => {
                                    return Err(undecided_description(
                                        function,
                                        &text,
                                        "the base is not a place",
                                    ));
                                }
                            }
                        }
                    }
                }
            };
            operands.push(SlotOperand::Out {
                text,
                actual: actual_slot,
                base,
                nullable: out.nullable,
                const_dropped: out.const_dropped,
                nonnull_on_return: out.nonnull_on_return,
            });
        }
        Ok(operands)
    }
}

/// Whether a structure other than a name holds `site`.
pub(super) fn held_elsewhere(state: &AbstractState, site: usize) -> bool {
    state
        .contained
        .iter()
        .any(|(owner, children)| *owner == site || children.contains(&site))
        || state.field_links.iter().any(|(owner, fields)| {
            *owner == site || fields.values().any(|children| children.contains(&site))
        })
        || state.published.contains(&site)
        || state
            .retained
            .iter()
            .any(|(object, _)| object.site() == Some(site))
        || state
            .collections
            .contains_key(&crate::indexed_collection::CollectionOwner::HeapSite(site))
        || state
            .conditional_replacements
            .iter()
            .any(|(new, old)| *new == site || old.contains(&site))
        || state
            .status_witnesses
            .values()
            .any(|(held, _)| *held == site)
        || state.nullable_sites.contains(&site)
        // Card REFCOUNT-RESOURCE-KIND (rule 13b): a reference family is held
        // by its count, not by a name: a slot move of it is refused.
        || state.references.contains_key(&site)
}

fn refuse(
    function: &str,
    line: usize,
    description: String,
    pointer: Option<&AbstractPointer>,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported { description },
    });
    state.unmodeled = true;
    if let Some(pointer) = pointer {
        super::mark_unresolved_effect(state, pointer);
    }
}

/// Hook 2 (rules 12x, 12z): each slot operand decided against `state`.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    function: &str,
    line: usize,
    called: &str,
    destination: Option<&str>,
    operands: &[SlotOperand],
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for operand in operands {
        match operand {
            SlotOperand::Move {
                text,
                actual,
                nullable,
                co_actuals,
                result,
            } => {
                let (binding, slot, site) = match actual {
                    SlotActual::CallerSlot(_) => (SlotBinding::CallerSlot, None, None),
                    SlotActual::Null => (SlotBinding::Other, None, None),
                    SlotActual::Local(name) => match state.pointers.get(name) {
                        None => (SlotBinding::Other, Some(name), None),
                        Some(pointer)
                            if pointer.targets.is_empty()
                                && !pointer.unknown
                                && pointer.may_be_null =>
                        {
                            (SlotBinding::DefinitelyNull, Some(name), None)
                        }
                        Some(pointer)
                            if pointer.targets.len() == 1
                                && !pointer.unknown
                                && pointer.derivation.is_identity()
                                && (*nullable || !pointer.may_be_null) =>
                        {
                            let site = pointer.targets.first().copied();
                            let live = site.is_some_and(|site| {
                                state.resources.get(&site) == Some(&super::LIVE)
                                    && !state.unresolved_effect_sites.contains(&site)
                            });
                            if live {
                                (
                                    SlotBinding::OneTracked {
                                        held_elsewhere: site
                                            .is_some_and(|site| held_elsewhere(state, site)),
                                    },
                                    Some(name),
                                    site,
                                )
                            } else {
                                (SlotBinding::Other, Some(name), None)
                            }
                        }
                        Some(_) => (SlotBinding::Other, Some(name), None),
                    },
                };
                // Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: another actual
                // naming the slot's identity refuses the move.
                let co_alias = site.and_then(|site| {
                    crate::slot_move_co_actual::first_alias(co_actuals, |name| {
                        state
                            .pointers
                            .get(name)
                            .is_some_and(|pointer| pointer.targets.contains(&site))
                    })
                });
                let table = decide_slot(binding, *nullable);
                let outcome =
                    crate::slot_move_co_actual::decide_co_actuals(table, co_alias.is_some());
                if let (SlotOutcome::Move, SlotOutcome::Refuse, Some(name)) =
                    (table, outcome, co_alias)
                {
                    let pointer = slot.and_then(|slot| state.pointers.get(slot)).cloned();
                    refuse(
                        function,
                        line,
                        undecided_description(
                            called,
                            text,
                            &format!(
                                "{}: the actual `{name}` of the same call names the object \
                                 the call may move",
                                crate::slot_move_co_actual::CO_ACTUAL
                            ),
                        ),
                        pointer.as_ref(),
                        state,
                        diagnostics,
                    );
                    continue;
                }
                match outcome {
                    SlotOutcome::Nothing => {}
                    SlotOutcome::Move => {
                        let (Some(slot), Some(site)) = (slot, site) else {
                            continue;
                        };
                        let slot = slot.clone();
                        let aliases = state
                            .pointers
                            .iter()
                            .filter(|(name, pointer)| {
                                **name != slot && pointer.targets.contains(&site)
                            })
                            .map(|(name, _)| name.clone())
                            .collect::<Vec<_>>();
                        for alias in aliases {
                            state.pointers.remove(&alias);
                            state.borrows.remove(&alias);
                            state.invalidated.insert(alias, Invalid::SlotMoved);
                        }
                    }
                    SlotOutcome::Refuse => {
                        let pointer = slot.and_then(|slot| state.pointers.get(slot)).cloned();
                        refuse(
                            function,
                            line,
                            undecided_description(
                                called,
                                text,
                                &format!(
                                    "{UNDECIDED}: the slot does not hold exactly one live \
                                     identity this body alone holds"
                                ),
                            ),
                            pointer.as_ref(),
                            state,
                            diagnostics,
                        );
                    }
                }
                // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: the slot pointee result.
                if let Some(description) = super::slot_move_forms_route::bind_result(
                    called,
                    text,
                    outcome,
                    slot,
                    result.as_ref(),
                    state,
                ) {
                    let pointer = slot.and_then(|slot| state.pointers.get(slot)).cloned();
                    refuse(
                        function,
                        line,
                        description,
                        pointer.as_ref(),
                        state,
                        diagnostics,
                    );
                }
            }
            SlotOperand::Out {
                text,
                actual,
                base,
                nullable,
                const_dropped,
                nonnull_on_return,
            } => {
                let before = match actual {
                    SlotActual::CallerSlot(_) => OutSlotBefore::CallerSlot,
                    SlotActual::Null => OutSlotBefore::NullSlot,
                    SlotActual::Local(name) => match state.pointers.get(name) {
                        None => OutSlotBefore::Untracked,
                        Some(pointer) if pointer.targets.is_empty() => OutSlotBefore::Untracked,
                        Some(_) => OutSlotBefore::Tracked,
                    },
                };
                match decide_out(before, *nullable) {
                    OutSlotOutcome::Nothing => {}
                    OutSlotOutcome::Bind => {
                        let SlotActual::Local(name) = actual else {
                            continue;
                        };
                        let base_binding = match base {
                            BaseActual::Place(place) => state.pointers.get(place).cloned(),
                            BaseActual::Untracked => None,
                        };
                        // The slot may keep its old value (an untracked one),
                        // so nothing on it is ever accused: the binding is
                        // read at the `Borrowed` extent, whose release and
                        // use after the base's release are refused, and is
                        // recorded as no borrow, so only the base's release
                        // ends it (§C04.3.1's rules, refused).
                        let mut derived = super::derive_pointer(
                            base_binding.as_ref(),
                            DerivedExtent::Borrowed,
                            true,
                            *const_dropped,
                        );
                        derived.may_be_null = true;
                        state.invalidated.remove(name);
                        state.borrows.remove(name);
                        state.pointers.insert(name.clone(), derived);
                        if let (Some(guard), Some(dest)) = (nonnull_on_return, destination) {
                            state
                                .derived_out_witnesses
                                .insert(dest.to_owned(), (name.clone(), *guard));
                        }
                    }
                    OutSlotOutcome::Refuse => {
                        let pointer = match actual {
                            SlotActual::Local(name) => state.pointers.get(name).cloned(),
                            _ => None,
                        };
                        refuse(
                            function,
                            line,
                            undecided_description(
                                called,
                                text,
                                &format!(
                                    "{OUT_UNDECIDED}: the slot may overwrite a tracked identity, \
                                     or is NULL where the declaration says `nonnull`"
                                ),
                            ),
                            pointer.as_ref(),
                            state,
                            diagnostics,
                        );
                    }
                }
            }
        }
    }
}

fn push_place_root(out: &mut BTreeSet<String>, place: &str) {
    let value = place.trim_start_matches('*').trim_start_matches('&');
    if let Some(root) = crate::may_alias::place_root(value)
        && is_identifier(root)
    {
        out.insert(root.to_owned());
    }
}

/// A destination place reads its root when it writes through a pointer or
/// member (`*p`, `p->f`, `p[i]`), but not when it overwrites a plain local `p`.
fn push_written_place_root(out: &mut BTreeSet<String>, destination: &str) {
    if !is_plain(destination) {
        push_place_root(out, destination);
    }
}

fn push_retained_spelling(
    out: &mut BTreeSet<String>,
    spelling: &super::retained_by_route::RetainedSpelling,
) {
    use super::retained_by_route::RetainedSpelling;
    match spelling {
        RetainedSpelling::Literal => {}
        RetainedSpelling::Formal(name)
        | RetainedSpelling::Name(name)
        | RetainedSpelling::Interior(name, _, _)
        | RetainedSpelling::Frame(name)
        | RetainedSpelling::StaticObject(name) => push_place_root(out, name),
    }
}

fn push_holder_spelling(
    out: &mut BTreeSet<String>,
    spelling: &super::retained_by_route::HolderSpelling,
) {
    use super::retained_by_route::HolderSpelling;
    match spelling {
        HolderSpelling::Global | HolderSpelling::Result { .. } => {}
        HolderSpelling::Frame(name)
        | HolderSpelling::Name(name)
        | HolderSpelling::Path(name, _) => push_place_root(out, name),
    }
}

fn push_cell_spelling(
    out: &mut BTreeSet<String>,
    spelling: &super::descriptor_cells_route::CellSpelling,
) {
    use super::descriptor_cells_route::CellSpelling;
    match spelling {
        CellSpelling::Object(retained, _, _) => push_retained_spelling(out, retained),
        CellSpelling::Local(name) => push_place_root(out, name),
        CellSpelling::Unresolved(_) => {}
    }
}

fn push_registry_holder(
    out: &mut BTreeSet<String>,
    holder: &super::callback_route::RegistryHolder,
) {
    use super::callback_route::RegistryHolder;
    match holder {
        RegistryHolder::Frame(name) | RegistryHolder::Name(name) => push_place_root(out, name),
        RegistryHolder::Result => {}
    }
}

fn push_token_names(out: &mut BTreeSet<String>, tokens: &[String]) {
    let words = tokens.iter().map(String::as_str).collect::<Vec<_>>();
    for name in crate::slot_move_co_actual::mentioned_names(&words) {
        push_place_root(out, &name);
    }
}

/// Card **INTERIOR-BORROW-READS-ALIAS-PEERS**: collect the operand roots that
/// `instruction` actually reads, without scanning `Debug` text (which includes
/// `AliasPeers::peers`, `RefusedWrites::Sparing` spared locals, field names,
/// and contract metadata).
fn collect_reads(instruction: &LegacyInstruction, out: &mut BTreeSet<String>) {
    match instruction {
        LegacyInstruction::Acquire {
            destination,
            site: _,
        }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination } => {
            push_written_place_root(out, destination);
        }
        LegacyInstruction::Alias {
            destination,
            source,
        }
        | LegacyInstruction::PointerStep {
            destination,
            source,
            offset: _,
        } => {
            push_written_place_root(out, destination);
            push_place_root(out, source);
        }
        LegacyInstruction::Release { source }
        | LegacyInstruction::Escape { source }
        | LegacyInstruction::EscapeIfOwned { source }
        | LegacyInstruction::BranchOnNull {
            source,
            true_is_null: _,
        }
        | LegacyInstruction::BranchOnValidity {
            source,
            when_true: _,
            when_false: _,
        }
        | LegacyInstruction::BranchOnResult {
            source,
            comparison: _,
            literal: _,
        }
        | LegacyInstruction::ExactFormalReturn {
            source,
            parameter: _,
        } => {
            push_place_root(out, source);
        }
        LegacyInstruction::BranchOnDistinct {
            left,
            right,
            true_is_distinct: _,
        } => {
            push_place_root(out, left);
            push_place_root(out, right);
        }
        LegacyInstruction::ContractCall {
            function: _,
            destination,
            arguments,
            contract,
            produced_sites: _,
            aggregate_reads,
            aggregate_consumed,
            aggregate_addresses,
            alias_reads,
            nested,
            container,
            retention,
            scalar_actuals: _,
            reallocation_reads,
            member_release_actuals: _,
            characterised_touched: _,
            borrowed_actual_bases,
        } => {
            if let Some(dest) = destination {
                push_written_place_root(out, dest);
            }
            for (index, argument) in arguments.iter().enumerate() {
                if let Some(arg) = argument {
                    if matches!(
                        contract.parameters.get(index),
                        Some(ResourceParameterMode::Out { .. })
                    ) {
                        push_written_place_root(out, arg);
                    } else {
                        push_place_root(out, arg);
                    }
                }
            }
            for place in aggregate_reads
                .iter()
                .chain(aggregate_consumed)
                .chain(aggregate_addresses)
                .chain(reallocation_reads)
                .chain(borrowed_actual_bases)
            {
                push_place_root(out, place);
            }
            for alias in alias_reads {
                push_place_root(out, &alias.place);
            }
            for call in nested {
                for arg in call.arguments.iter().flatten() {
                    push_place_root(out, arg);
                }
            }
            if let Some(operands) = container {
                use super::container_publication::{Container, Entry, Operand};
                for operand in &operands.0 {
                    match operand {
                        Operand::Published {
                            entry,
                            container,
                            formal: _,
                            member: _,
                        } => {
                            if let Entry::Name(name) = entry {
                                push_place_root(out, name);
                            }
                            if let Container::CallerFormal(name) | Container::Static(name) =
                                container
                            {
                                push_place_root(out, name);
                            }
                        }
                        Operand::Unpublished {
                            entry,
                            foreign: _,
                            link: _,
                        } => {
                            if let Entry::Name(name) = entry {
                                push_place_root(out, name);
                            }
                        }
                        Operand::ElementsReleased { container, root } => {
                            if let Container::CallerFormal(name) | Container::Static(name) =
                                container
                            {
                                push_place_root(out, name);
                            }
                            if let Some(root) = root {
                                push_place_root(out, root);
                            }
                        }
                    }
                }
            }
            if let Some(operands) = retention {
                for (retained, _, holder, _) in &operands.retentions {
                    push_retained_spelling(out, retained);
                    push_holder_spelling(out, holder);
                }
                for holder in &operands.resets {
                    push_holder_spelling(out, holder);
                }
                for slot in &operands.slots {
                    match slot {
                        SlotOperand::Move {
                            text: _,
                            actual,
                            nullable: _,
                            co_actuals,
                            result: _,
                        } => {
                            match actual {
                                SlotActual::Local(name) | SlotActual::CallerSlot(name) => {
                                    push_place_root(out, name);
                                }
                                SlotActual::Null => {}
                            }
                            for name in co_actuals {
                                push_place_root(out, name);
                            }
                        }
                        SlotOperand::Out {
                            text: _,
                            actual,
                            base,
                            nullable: _,
                            const_dropped: _,
                            nonnull_on_return: _,
                        } => {
                            if let SlotActual::CallerSlot(name) = actual {
                                push_place_root(out, name);
                            }
                            if let BaseActual::Place(place) = base {
                                push_place_root(out, place);
                            }
                        }
                    }
                }
                for reference in &operands.references {
                    if let Some(name) = &reference.name {
                        push_place_root(out, name);
                    }
                }
                for (retained, holder) in &operands.removals {
                    if let Some(retained) = retained {
                        push_retained_spelling(out, retained);
                    }
                    if let Some(holder) = holder {
                        push_holder_spelling(out, holder);
                    }
                }
                for (holder, _) in &operands.overwritten {
                    push_holder_spelling(out, holder);
                }
                if let Some(callbacks) = &operands.callbacks {
                    use super::callback_route::RegistryUse;
                    for entry in &callbacks.uses {
                        match entry {
                            RegistryUse::Register { holder, .. }
                            | RegistryUse::Invoke { holder, .. }
                            | RegistryUse::Drop { holder }
                            | RegistryUse::Unregister { holder }
                            | RegistryUse::ReleaseIfConstructed { holder } => {
                                push_registry_holder(out, holder);
                            }
                            RegistryUse::Add { holder, element } => {
                                push_registry_holder(out, holder);
                                push_token_names(out, element);
                            }
                        }
                    }
                    if let Some(arms) = &callbacks.arms {
                        push_token_names(out, &arms.object);
                    }
                }
                if let Some(cells) = &operands.cells {
                    for (cell, _) in &cells.creations {
                        push_cell_spelling(out, cell);
                    }
                    for (cell, slot) in &cells.aliases {
                        push_cell_spelling(out, cell);
                        push_cell_spelling(out, slot);
                    }
                    for cell in cells.releases.iter().chain(&cells.maybe_released) {
                        push_cell_spelling(out, cell);
                    }
                    if let Some(guard) = &cells.guard {
                        push_cell_spelling(out, &guard.member);
                        push_cell_spelling(out, &guard.against);
                        for cell in &guard.releases {
                            push_cell_spelling(out, cell);
                        }
                        for (retained, holder) in &guard.removals {
                            if let Some(retained) = retained {
                                push_retained_spelling(out, retained);
                            }
                            if let Some(holder) = holder {
                                push_holder_spelling(out, holder);
                            }
                        }
                    }
                }
            }
        }
        LegacyInstruction::MoveOut {
            destination,
            base,
            member: _,
            site: _,
            stated: _,
            fallback,
        } => {
            push_written_place_root(out, destination);
            push_place_root(out, base);
            collect_reads(fallback, out);
        }
        LegacyInstruction::InteriorMoveOut {
            container,
            member: _,
            destination,
            site: _,
        } => {
            push_written_place_root(out, destination);
            push_place_root(out, container);
        }
        LegacyInstruction::CellProtocolStep { step } => {
            use super::descriptor_cells_route::ProtocolStep;
            match step.as_ref() {
                ProtocolStep::Test { root, .. }
                | ProtocolStep::Store { root, .. }
                | ProtocolStep::Close { root, .. } => push_place_root(out, root),
            }
        }
        LegacyInstruction::OpaqueValue {
            destination,
            alias_read,
        } => {
            push_written_place_root(out, destination);
            if let Some(alias) = alias_read {
                push_place_root(out, &alias.place);
            }
        }
        LegacyInstruction::ScalarMemberStore {
            typed_alternative,
            base,
            alias_read,
        } => {
            push_place_root(out, base);
            if let Some(alias) = alias_read {
                push_place_root(out, &alias.place);
            }
            if let Some(alt) = typed_alternative {
                collect_reads(alt, out);
            }
        }
        LegacyInstruction::IndirectScalarAccess {
            typed_alternative,
            bases,
            alias_reads,
            destination,
            frame: _,
            chains,
            borrowed_destination: _,
            readback,
        } => {
            for base in bases {
                push_place_root(out, base);
            }
            for alias in alias_reads {
                push_place_root(out, &alias.place);
            }
            if let Some(dest) = destination {
                push_written_place_root(out, dest);
            }
            for chain in chains {
                push_place_root(out, &chain.root);
            }
            if let Some(place) = readback {
                push_place_root(out, place);
            }
            if let Some(alt) = typed_alternative {
                collect_reads(alt, out);
            }
        }
        LegacyInstruction::ElementStore {
            base,
            index,
            call,
            source,
            fallback,
        } => {
            push_place_root(out, base);
            if let Some(name) = index.name() {
                push_place_root(out, name);
            }
            if let Some(call) = call {
                collect_reads(call, out);
            }
            if let Some(source) = source {
                push_place_root(out, source);
            }
            collect_reads(fallback, out);
        }
        LegacyInstruction::ElementRelease {
            base,
            index,
            callee: _,
            nullable: _,
            kind: _,
            fallback,
        }
        | LegacyInstruction::BranchOnElementNull {
            base,
            index,
            true_is_null: _,
            fallback,
        } => {
            push_place_root(out, base);
            if let Some(name) = index.name() {
                push_place_root(out, name);
            }
            collect_reads(fallback, out);
        }
        LegacyInstruction::CountedLoopHeader { index, bound, .. } => {
            push_place_root(out, index);
            if let crate::indexed_collection::Term::Var { name, .. } = bound {
                push_place_root(out, name);
            }
        }
        LegacyInstruction::CountedLoopStep { index }
        | LegacyInstruction::CountedLoopEntry { index, .. }
        | LegacyInstruction::DecrementLoopHeader { index, .. } => {
            push_place_root(out, index);
        }
        LegacyInstruction::ArgumentReads {
            names,
            pointer_bases,
            pointer_places,
        } => {
            for place in names.iter().chain(pointer_bases).chain(pointer_places) {
                push_place_root(out, place);
            }
        }
        LegacyInstruction::AggregateStore { place } => {
            push_place_root(out, place);
        }
        LegacyInstruction::SubObjectStore {
            destination,
            value,
            value_bases,
            alias_read,
            fallback,
            chains,
        } => {
            if let Some(base) = &destination.base {
                push_place_root(out, base);
            }
            push_place_root(out, &destination.place);
            for chain in chains {
                push_place_root(out, &chain.root);
            }
            match value {
                super::sub_object_store::StoredValue::Scalar { bases } => {
                    for base in bases {
                        push_place_root(out, base);
                    }
                }
                super::sub_object_store::StoredValue::Untracked => {}
                super::sub_object_store::StoredValue::Name(name) => push_place_root(out, name),
                super::sub_object_store::StoredValue::Call(call) => collect_reads(call, out),
                super::sub_object_store::StoredValue::PointerExpr { untracked_places } => {
                    for place in untracked_places {
                        push_place_root(out, place);
                    }
                }
            }
            for base in value_bases {
                push_place_root(out, base);
            }
            if let Some(alias) = alias_read {
                push_place_root(out, &alias.place);
            }
            collect_reads(fallback, out);
        }
        LegacyInstruction::PointerStore {
            store,
            access,
            fallback,
        } => {
            push_place_root(out, &store.root);
            push_place_root(out, &store.place);
            if let Some(owner) = &store.owner {
                push_place_root(out, &owner.root);
            }
            if let Some(name) = &store.name {
                push_place_root(out, name);
            }
            collect_reads(access, out);
            collect_reads(fallback, out);
        }
        LegacyInstruction::SelfInitCall {
            function: _,
            base,
            fallback,
        } => {
            push_place_root(out, base);
            collect_reads(fallback, out);
        }
        LegacyInstruction::TrackedSelfInit {
            function: _,
            base,
            path: _,
            writes: _,
            protected_fields: _,
            compatible_roots: _,
            access,
            fallback,
        } => {
            push_place_root(out, base);
            collect_reads(access, out);
            collect_reads(fallback, out);
        }
        LegacyInstruction::DerivedMemberReturn { base, kind: _ } => {
            push_place_root(out, base);
        }
        LegacyInstruction::OffsetReturn { bases, writes: _ } => {
            for base in bases {
                push_place_root(out, base);
            }
        }
        LegacyInstruction::CallbackFormalCall {
            formal,
            argument_names,
            ..
        } => {
            push_place_root(out, formal);
            for arg in argument_names {
                push_place_root(out, arg);
            }
        }
        LegacyInstruction::NoOp
        | LegacyInstruction::Unknown {
            description: _,
            writes: _,
        } => {}
    }
}

/// The names `instruction` reads: its actual operand roots, never its
/// may-alias peers, spared locals, field names, or callee names.
fn reads(instruction: &LegacyInstruction) -> BTreeSet<String> {
    let mut roots = BTreeSet::new();
    collect_reads(instruction, &mut roots);
    roots
}

/// What an instruction may mutate, for the borrows (rule 12y).
enum Mutation {
    /// Nothing a borrow's parent could be.
    None,
    /// Exactly these roots.
    Names(BTreeSet<String>),
    /// Something this reader does not see: every borrow ends.
    Unseen,
}

fn root_of(place: &str) -> Option<String> {
    crate::may_alias::place_root(place.trim_start_matches('*')).map(str::to_owned)
}

fn is_plain(place: &str) -> bool {
    crate::may_alias::place_root(place) == Some(place)
}

fn mutation(instruction: &LegacyInstruction) -> Mutation {
    match instruction {
        LegacyInstruction::ContractCall {
            arguments,
            nested,
            scalar_actuals,
            ..
        } => {
            let mut names = BTreeSet::new();
            for (index, argument) in arguments.iter().enumerate() {
                if scalar_actuals.contains(&index) {
                    continue;
                }
                match argument.as_deref().and_then(root_of) {
                    Some(root) => {
                        names.insert(root);
                    }
                    None => return Mutation::Unseen,
                }
            }
            for argument in nested.iter().flat_map(|call| call.arguments.iter()) {
                match argument.as_deref().and_then(root_of) {
                    Some(root) => {
                        names.insert(root);
                    }
                    None => return Mutation::Unseen,
                }
            }
            Mutation::Names(names)
        }
        LegacyInstruction::ScalarMemberStore { base, .. } => {
            Mutation::Names(root_of(base).into_iter().collect())
        }
        LegacyInstruction::IndirectScalarAccess { bases, .. } => {
            Mutation::Names(bases.iter().filter_map(|base| root_of(base)).collect())
        }
        LegacyInstruction::Release { source } => {
            Mutation::Names(root_of(source).into_iter().collect())
        }
        LegacyInstruction::SelfInitCall { base, .. }
        | LegacyInstruction::TrackedSelfInit { base, .. } => {
            Mutation::Names(root_of(base).into_iter().collect())
        }
        LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::OpaqueValue { destination, .. } => {
            if is_plain(destination) {
                Mutation::None
            } else {
                root_of(destination).map_or(Mutation::Unseen, |root| {
                    Mutation::Names(BTreeSet::from([root]))
                })
            }
        }
        LegacyInstruction::Escape { .. }
        | LegacyInstruction::EscapeIfOwned { .. }
        | LegacyInstruction::ExactFormalReturn { .. }
        | LegacyInstruction::DerivedMemberReturn { .. }
        | LegacyInstruction::BranchOnNull { .. }
        | LegacyInstruction::BranchOnValidity { .. }
        | LegacyInstruction::BranchOnResult { .. }
        | LegacyInstruction::BranchOnDistinct { .. }
        | LegacyInstruction::ForgetScalar { .. }
        | LegacyInstruction::VaArgPointer { .. }
        | LegacyInstruction::PointerStep { .. }
        | LegacyInstruction::CountedLoopHeader { .. }
        | LegacyInstruction::CountedLoopStep { .. }
        | LegacyInstruction::CountedLoopEntry { .. }
        | LegacyInstruction::DecrementLoopHeader { .. }
        | LegacyInstruction::NoOp => Mutation::None,
        _ => Mutation::Unseen,
    }
}

/// Whether `name` is in the family of the borrow `record`: a borrow of the
/// same take, or one taken (transitively) from such a borrow.
fn in_family(borrows: &BTreeMap<String, BTreeSet<Borrow>>, record: &Borrow, name: &str) -> bool {
    let mut frontier = vec![name.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(current) = frontier.pop() {
        if !seen.insert(current.clone()) {
            continue;
        }
        let Some(records) = borrows.get(&current) else {
            return false;
        };
        if records.is_empty() {
            return false;
        }
        for other in records {
            if other.key != record.key {
                if other.parent.is_empty() {
                    return false;
                }
                frontier.push(other.parent.clone());
            }
        }
    }
    true
}

fn end(state: &mut AbstractState, name: &str) {
    state.borrows.remove(name);
    state.pointers.remove(name);
    state
        .invalidated
        .insert(name.to_owned(), Invalid::BorrowEnded);
}

fn end_mutated_borrows(
    node: &LegacyCfgNode,
    state: &mut AbstractState,
    scalars: &BTreeSet<String>,
) {
    if state.borrows.is_empty() {
        return;
    }
    let mutated = if node.lookup.is_some() {
        Mutation::None
    } else {
        mutation(&node.instruction)
    };
    let ended = state
        .borrows
        .iter()
        .filter(|(_, records)| match &mutated {
            Mutation::None => false,
            Mutation::Unseen => true,
            Mutation::Names(names) => names.iter().any(|name| {
                !scalars.contains(name)
                    && !records
                        .iter()
                        .all(|record| in_family(&state.borrows, record, name))
            }),
        })
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    for name in ended {
        end(state, &name);
    }
}

/// Resolve the parent of a newly taken borrow: if `parent` is still a live
/// borrow (or was never a borrow, i.e. an owning root), keep it; if `parent`
/// was a live borrow that this call just ended, walk its pre-call borrow chain
/// to the nearest surviving borrow or owning root.
fn resolve_surviving_parent(
    parent: &str,
    live_borrows: &BTreeMap<String, BTreeSet<Borrow>>,
    pre_borrows: &BTreeMap<String, BTreeSet<Borrow>>,
) -> String {
    if parent.is_empty() || live_borrows.contains_key(parent) || !pre_borrows.contains_key(parent) {
        return parent.to_owned();
    }
    let mut current = parent;
    let mut seen = BTreeSet::new();
    while seen.insert(current) {
        if live_borrows.contains_key(current) {
            return current.to_owned();
        }
        let Some(records) = pre_borrows.get(current) else {
            return current.to_owned();
        };
        let mut parents = records.iter().map(|record| record.parent.as_str());
        let Some(first) = parents.next() else {
            return String::new();
        };
        if first.is_empty() || !parents.all(|other| other == first) {
            return String::new();
        }
        current = first;
    }
    String::new()
}

fn is_nested_borrowed_call(
    instruction: &LegacyInstruction,
    borrows: &BTreeMap<String, BTreeSet<Borrow>>,
) -> bool {
    let LegacyInstruction::ContractCall {
        arguments,
        contract,
        ..
    } = instruction
    else {
        return false;
    };
    let ResourceReturnMode::Derived {
        parameter,
        extent: DerivedExtent::Borrowed,
        ..
    } = contract.result
    else {
        return false;
    };
    arguments
        .get(parameter)
        .and_then(Option::as_deref)
        .and_then(root_of)
        .is_some_and(|parent| borrows.contains_key(&parent))
}

/// Hook 3a: before `node`'s transfer, a read of an invalidated name refuses,
/// and every borrow the instruction may mutate ends (for a borrowed-result
/// call whose parent actual is itself a live borrow, mutation invalidation
/// runs in [`after`] so the transfer reads the live parent's binding first).
pub(super) fn before(
    function: &str,
    node: &LegacyCfgNode,
    mut state: AbstractState,
    scalars: &BTreeSet<String>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> AbstractState {
    if state.invalidated.is_empty() && state.borrows.is_empty() {
        return state;
    }
    if !state.invalidated.is_empty() {
        for name in reads(&node.instruction) {
            // Card REFCOUNT-RESOURCE-KIND (rule 13b): a drop's own actual
            // past an acquired family's last drop is the rule's to decide.
            if matches!(
                state.invalidated.get(&name),
                Some(Invalid::ReferenceFreed { .. })
            ) && super::reference_route::decides_read(&node.instruction, &name)
            {
                continue;
            }
            if let Some(reason) = state.invalidated.get(&name) {
                let description = match reason {
                    Invalid::SlotMoved => format!(
                        "use of `{name}` after its object moved or its parent changed ({ALIAS})"
                    ),
                    Invalid::BorrowEnded => format!(
                        "use of `{name}` after its object moved or its parent changed ({ENDED})"
                    ),
                    Invalid::ReferenceDropped | Invalid::ReferenceFreed { .. } => format!(
                        "use of `{name}` after a possibly-final drop of its reference ({})",
                        crate::reference_count::DROPPED
                    ),
                    Invalid::CollectionStored => format!(
                        "use of `{name}` after its ownership moved into a collection ({COLLECTION_STORED})"
                    ),
                };
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::Unsupported { description },
                });
                state.unmodeled = true;
                // The refused use may have released the element under its old
                // name (`a[0] = b; x_free(b);`), so no range still shows it
                // live: an exit must not report it leaked.
                // Lean: `QCore.IndexedCollection.exitAfterStaleUse`.
                if matches!(reason, Invalid::CollectionStored) {
                    for collection in state.collections.values_mut() {
                        *collection = crate::indexed_collection::Collection::Unknown;
                    }
                }
            }
        }
    }
    if state.borrows.is_empty() {
        return state;
    }
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: a borrow of a slot read by the call
    // moving it, before the call ends it.
    super::slot_move_forms_route::co_actual_borrow(function, node, &mut state, diagnostics);
    if !is_nested_borrowed_call(&node.instruction, &state.borrows) {
        end_mutated_borrows(node, &mut state, scalars);
    }
    state
}

/// Hook 3b: after `node`'s transfer, the bookkeeping of call mutations,
/// rebound names, alias copies and new borrowed results.
pub(super) fn after(node: &LegacyCfgNode, state: &mut AbstractState, scalars: &BTreeSet<String>) {
    let rebound = super::rebound_names(&node.instruction);
    if !state.derived_out_witnesses.is_empty() && !rebound.is_empty() {
        let freshly_witnessed = match &node.instruction {
            LegacyInstruction::ContractCall {
                destination: Some(dest),
                retention: Some(retained),
                ..
            } if retained.slots.iter().any(|slot| {
                matches!(
                    slot,
                    SlotOperand::Out {
                        nonnull_on_return: Some(_),
                        ..
                    }
                )
            }) =>
            {
                Some(dest.as_str())
            }
            _ => None,
        };
        state.derived_out_witnesses.retain(|witness, (slot, _)| {
            freshly_witnessed == Some(witness.as_str())
                || (!rebound.contains(&witness.as_str()) && !rebound.contains(&slot.as_str()))
        });
    }
    let borrowed_call = match &node.instruction {
        LegacyInstruction::ContractCall {
            destination: Some(destination),
            arguments,
            contract,
            ..
        } if is_plain(destination) => match contract.result {
            ResourceReturnMode::Derived {
                parameter,
                extent: DerivedExtent::Borrowed,
                ..
            } => Some((
                destination.clone(),
                arguments
                    .get(parameter)
                    .and_then(Option::as_deref)
                    .and_then(root_of)
                    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: a slot pointee
                    // result's parent is the slot's name.
                    .or_else(|| {
                        super::slot_move_forms_route::slot_parent(&node.instruction, parameter)
                    })
                    .unwrap_or_default(),
            )),
            _ => None,
        },
        _ => None,
    };
    let nested_borrowed = is_nested_borrowed_call(&node.instruction, &state.borrows);
    if !nested_borrowed && rebound.is_empty() && borrowed_call.is_none() {
        return;
    }
    let pre_borrows = if nested_borrowed {
        state.borrows.clone()
    } else {
        BTreeMap::new()
    };
    if nested_borrowed {
        end_mutated_borrows(node, state, scalars);
    }
    let copied = match &node.instruction {
        LegacyInstruction::Alias {
            destination,
            source,
        }
        | LegacyInstruction::PointerStep {
            destination,
            source,
            ..
        } if is_plain(destination) && is_plain(source) => state.borrows.get(source).cloned(),
        _ => None,
    };
    for name in &rebound {
        state.invalidated.remove(*name);
        state.borrows.remove(*name);
    }
    // A rebound parent no longer names the object its borrows (and their
    // nested sub-borrows) were taken from: they end transitively.
    if !state.borrows.is_empty() && !rebound.is_empty() {
        let mut orphaned: BTreeSet<String> =
            rebound.iter().map(|name| (*name).to_owned()).collect();
        loop {
            let next = state
                .borrows
                .iter()
                .filter(|(name, records)| {
                    !orphaned.contains(*name)
                        && records
                            .iter()
                            .any(|record| orphaned.contains(&record.parent))
                })
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>();
            if next.is_empty() {
                break;
            }
            for name in next {
                end(state, &name);
                orphaned.insert(name);
            }
        }
    }
    if let Some(records) = copied
        && let Some(destination) = rebound.first()
    {
        state.borrows.insert((*destination).to_owned(), records);
    }
    if let Some((destination, parent)) = borrowed_call {
        if scalars.contains(&destination) {
            // A declared scalar receiving a comparison over a borrowed call
            // (e.g. `ok = otlp != NULL && fetch(otlp, "k") != NULL;`) holds a
            // scalar value, not a borrowed pointer.
            state.pointers.remove(&destination);
        } else if state.pointers.get(&destination).is_some_and(|pointer| {
            // A borrow whose binding the call did not keep (a refused call)
            // records nothing.
            matches!(
                pointer.derivation,
                Derivation::Derived {
                    extent: DerivedExtent::Borrowed,
                    ..
                }
            )
        }) {
            let resolved_parent = resolve_surviving_parent(&parent, &state.borrows, &pre_borrows);
            state.borrows.insert(
                destination.clone(),
                BTreeSet::from([Borrow {
                    pointee: super::slot_pointee_stored_back_route::is_pointee(
                        &node.instruction,
                        &destination,
                    ),
                    key: (node.line, destination),
                    parent: resolved_parent,
                }]),
            );
        }
    }
}

/// Join two paths' records: by union (an invalidation on one path stands).
pub(super) fn join(state: &mut AbstractState, incoming: &AbstractState) {
    for (name, reason) in &incoming.invalidated {
        state
            .invalidated
            .entry(name.clone())
            .and_modify(|current| *current = (*current).min(*reason))
            .or_insert(*reason);
    }
    for (name, records) in &incoming.borrows {
        state
            .borrows
            .entry(name.clone())
            .or_default()
            .extend(records.iter().cloned());
    }
}

/// The parameter names and body words of `function`'s definition in `tokens`.
pub(super) fn defined_body<'a>(
    tokens: &'a [Token],
    function: &str,
) -> Option<(Vec<String>, Vec<&'a str>)> {
    let (parameters, open) = super::retention_guard::definition(tokens, function)?;
    let close = super::matching(tokens, open, "{", "}")?;
    let words = tokens[open..=close]
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    Some((parameters, arrows(&words)))
}

/// The end (exclusive) of the expression starting at `start` in `words`: the
/// first `;`, or `,` or closing bracket at its own depth.
fn expression_end(words: &[&str], start: usize) -> usize {
    let mut depth = 0usize;
    for (index, word) in words.iter().enumerate().skip(start) {
        match *word {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                if depth == 0 {
                    return index;
                }
                depth -= 1;
            }
            ";" => return index,
            "," if depth == 0 => return index,
            _ => {}
        }
    }
    words.len()
}

/// Whether `words` is a type group: identifiers, `*` and keywords, the first
/// an identifier.
fn is_type_group(words: &[&str]) -> bool {
    words.first().is_some_and(|word| is_identifier(word))
        && words.iter().all(|word| *word == "*" || is_identifier(word))
}

/// Whether the expression `words` is NULL or a pointer reached from a name in
/// `valid` by member reads, an address of such a member, or an offset of one.
fn reached(words: &[&str], valid: &BTreeSet<String>) -> bool {
    let mut words = strip(words);
    // Casts.
    while words.first() == Some(&"(")
        && let Some(close) = close_of(words, 0)
        && close + 1 < words.len()
        && is_type_group(&words[1..close])
        // `( name ) -> f` is a parenthesised operand, never a cast.
        && !matches!(words[close + 1], "->" | "." | "[")
    {
        words = strip(&words[close + 1..]);
    }
    if is_null_constant(words) {
        return true;
    }
    if let ["&", rest @ ..] = words {
        return rest.len() > 1 && chain(rest, valid);
    }
    if chain(words, valid) {
        return true;
    }
    // An offset of a reached pointer stays inside its object.
    if let Some(at) = words.iter().rposition(|word| matches!(*word, "+" | "-"))
        && at > 0
        && words[at + 1..]
            .iter()
            .all(|word| is_identifier(word) || word.bytes().all(|b| b.is_ascii_digit()))
        && words.len() > at + 1
    {
        return reached(&words[..at], valid);
    }
    false
}

/// `NAME (-> F | . F)*` with `NAME` in `valid`.
fn chain(words: &[&str], valid: &BTreeSet<String>) -> bool {
    // A parenthesised head, `( name ) -> f` (the expansion of `TAILQ_NEXT`).
    let (first, rest) = match words {
        ["(", name, ")", rest @ ..] => (name, rest),
        [first, rest @ ..] => (first, rest),
        [] => return false,
    };
    if !valid.contains(*first) || rest.len() % 2 != 0 {
        return false;
    }
    rest.chunks(2)
        .all(|pair| matches!(pair[0], "->" | ".") && is_identifier(pair[1]))
}

/// Every `NAME = EXPR` of `body` (a declaration's initialiser included), by
/// name; a store through `*`, `.` or `->` is not one.
fn assignments<'a>(body: &[&'a str]) -> BTreeMap<&'a str, Vec<(usize, usize)>> {
    let mut found: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    for at in 1..body.len().saturating_sub(1) {
        if body[at] != "=" || matches!(body[at + 1], "=") {
            continue;
        }
        let name = body[at - 1];
        // A store through `.`, `->` or a leading `*` is not an assignment of
        // the name; `T *name = …` (a declarator's `*` after a type) is.
        let before = at.checked_sub(2).map(|p| body[p]);
        let store_star = before == Some("*")
            && at
                .checked_sub(3)
                .is_none_or(|p| matches!(body[p], ";" | "{" | "}" | ")" | "(" | ","));
        if !is_identifier(name) || matches!(before, Some("." | "->")) || store_star {
            continue;
        }
        let end = expression_end(body, at + 1);
        found.entry(name).or_default().push((at + 1, end));
    }
    found
}

/// Whether `body` stores `name` into a member of a name in `valid`
/// (`P->F = name;`).
fn stored_into(body: &[&str], name: &str, valid: &BTreeSet<String>) -> bool {
    (2..body.len().saturating_sub(1)).any(|at| {
        body[at] == "="
            && body[at + 1] == name
            && matches!(body.get(at + 2).copied(), Some(";"))
            && {
                // The left-hand side, back to the statement's start.
                let start = (0..at)
                    .rev()
                    .find(|index| matches!(body[*index], ";" | "{" | "}" | ")"))
                    .map_or(0, |index| index + 1);
                let left = &body[start..at];
                left.len() >= 3 && chain(left, valid)
            }
    })
}

/// The top-level actuals of the whole call `words` (`callee ( ARGS )`), or
/// `None` when `words` is not exactly one call of a named callee.
fn call_actuals<'a>(words: &'a [&'a str]) -> Option<(&'a str, Vec<&'a [&'a str]>)> {
    let words = strip(words);
    let [callee, "(", ..] = words else {
        return None;
    };
    if !is_identifier(callee) || close_of(words, 1) != Some(words.len() - 1) {
        return None;
    }
    let inner = &words[2..words.len() - 1];
    let mut actuals = Vec::new();
    if inner.is_empty() {
        return Some((callee, actuals));
    }
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, word) in inner.iter().enumerate() {
        match *word {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.checked_sub(1)?,
            "," if depth == 0 => {
                actuals.push(&inner[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    actuals.push(&inner[start..]);
    Some((callee, actuals))
}

/// Card BORROW-CREATED-INSERTED-CHILD (rule 13a amended): whether `words` is
/// one call of a callee whose declaration in force returns a child borrowed
/// from its parameter `i` (`resource_return_borrowed_from`, C04.3.4), with
/// the `i`-th actual a non-null pointer reached from a name in `valid`.
fn borrowed_call(words: &[&str], valid: &BTreeSet<String>, contracts: &ResourceContracts) -> bool {
    let Some((callee, actuals)) = call_actuals(words) else {
        return false;
    };
    let Some(contract) = contracts.contract(callee) else {
        return false;
    };
    let ResourceReturnMode::Derived {
        parameter,
        extent: DerivedExtent::Borrowed,
        ..
    } = contract.result
    else {
        return false;
    };
    actuals.len() == contract.parameters.len()
        && actuals
            .get(parameter)
            .is_some_and(|base| !is_null_constant(base) && reached(base, valid))
}

/// The C comparison spelled at the start of `words` (the lexer emits each
/// punctuator byte as its own token) and the number of tokens it takes.
fn comparison(words: &[&str]) -> Option<(RelationOp, usize)> {
    match words {
        ["=", "=", ..] => Some((RelationOp::Eq, 2)),
        ["!", "=", ..] => Some((RelationOp::Ne, 2)),
        ["<", "=", ..] => Some((RelationOp::Le, 2)),
        [">", "=", ..] => Some((RelationOp::Ge, 2)),
        ["<", next, ..] if *next != "<" => Some((RelationOp::Lt, 1)),
        [">", next, ..] if *next != ">" => Some((RelationOp::Gt, 1)),
        _ => None,
    }
}

/// A decimal integer constant, optionally negated.
fn integer_constant(words: &[&str]) -> Option<i64> {
    match strip(words) {
        ["-", digits] => digits.parse::<i64>().ok().map(|value| -value),
        [digits] if digits.bytes().all(|b| b.is_ascii_digit()) => digits.parse::<i64>().ok(),
        _ => None,
    }
}

/// `if ( COND ) STATEMENT` at `at`: the condition's range and the range of
/// the governed statement (a braced block, or one statement through its
/// `;`). `None` when `body[at]` is not such an `if` or an `else` follows.
fn if_statement(body: &[&str], at: usize) -> Option<((usize, usize), (usize, usize))> {
    if body.get(at) != Some(&"if") || body.get(at + 1) != Some(&"(") {
        return None;
    }
    let close = close_of(body, at + 1)?;
    let then_start = close + 1;
    let then_end = if body.get(then_start) == Some(&"{") {
        close_of(body, then_start)? + 1
    } else {
        then_start + body[then_start..].iter().position(|word| *word == ";")? + 1
    };
    if body.get(then_end) == Some(&"else") {
        return None;
    }
    Some(((at + 2, close), (then_start, then_end)))
}

/// Whether the statement `body[start..end]` exits the function on every path
/// through it with a null pointer: no `goto`, `break`, `continue` or label
/// leaves it another way, every `return` in it returns NULL, and its last
/// top-level statement is such a `return`.
fn exits_null(body: &[&str], start: usize, end: usize) -> bool {
    let statement = &body[start..end];
    if statement.iter().any(|word| {
        matches!(
            *word,
            "goto" | "break" | "continue" | "case" | "default" | ":"
        )
    }) {
        return false;
    }
    let mut returns = 0usize;
    for (at, word) in statement.iter().enumerate() {
        if *word == "return" {
            let value_end = expression_end(statement, at + 1);
            if !is_null_constant(&statement[at + 1..value_end]) {
                return false;
            }
            returns += 1;
        }
    }
    // The last statement: `return NULL ;`, before the block's `}` if braced.
    let inner_end = if statement.first() == Some(&"{") {
        statement.len() - 1
    } else {
        statement.len()
    };
    if inner_end == 0 || statement[inner_end - 1] != ";" {
        return false;
    }
    let Some(last) = statement[..inner_end - 1]
        .iter()
        .rposition(|word| *word == "return")
    else {
        return false;
    };
    let starts_statement = if statement.first() == Some(&"{") {
        last >= 1 && matches!(statement[last - 1], ";" | "{" | "}")
    } else {
        last == 0
    };
    returns > 0 && starts_statement && expression_end(statement, last + 1) == inner_end - 1
}

/// Whether the condition `words` is a null test of `name` (`! name`,
/// `name == NULL`, `NULL == name`).
fn null_test_of(words: &[&str], name: &str) -> bool {
    match strip(words) {
        ["!", only] => *only == name,
        [first, "=", "=", rest @ ..] if *first == name => is_null_constant(rest),
        words => {
            words.len() > 3
                && words[words.len() - 1] == name
                && words[words.len() - 3..words.len() - 1] == ["=", "="]
                && is_null_constant(&words[..words.len() - 3])
        }
    }
}

/// Card BORROW-CREATED-INSERTED-CHILD (rule 13a amended): the assignment
/// `name = CALL ( ... ) ;` whose value starts at `start` and ends at `end`
/// creates a child the body hands to the parent through a custody-taking
/// insert that succeeded (contract specification C04.14 shape (a), C04.13):
///
/// 1. the assignment is a whole statement, followed only by null guards
///    `if ( NULL-TEST-OF-name ) S` each `S` exiting NULL ([`exits_null`]);
/// 2. then `R = INSERT ( ARGS ) ;` immediately tested by `if ( R OP K ) S`,
///    or `if ( INSERT ( ARGS ) OP K ) S`, with `S` exiting NULL;
/// 3. `INSERT`'s return-code disposition in force selects, on the edge
///    `!(R OP K)` that falls through, one contract that consumes the
///    position where `name` is the whole actual and borrows the position of
///    the one actual reached from `valid` (the container); no other actual
///    is reached and `name` is no other actual;
/// 4. every other mention of `name` in the body is its declarator, an
///    assignment's left-hand side, a null guard's test, a mention inside a
///    failure statement of step 1 or 2, or a whole `return name ;`.
///
/// The insert's failure classes keep the child the caller's; the body
/// releases or keeps it only on a path that returns NULL. A child that may
/// be released, copied or handed elsewhere on the success path is never
/// admitted.
fn inserted_child(
    body: &[&str],
    name: &str,
    (start, end): (usize, usize),
    valid: &BTreeSet<String>,
    contracts: &ResourceContracts,
) -> bool {
    inserted_child_regions(body, name, (start, end), valid, contracts)
        .is_some_and(|regions| mentions_confined(body, name, &regions))
}

/// The token ranges in which step 4 of [`inserted_child`] admits any mention
/// of `name` (the guards' tests and failure statements, and the insert's
/// actual), when steps 1-3 hold.
fn inserted_child_regions(
    body: &[&str],
    name: &str,
    (start, end): (usize, usize),
    valid: &BTreeSet<String>,
    contracts: &ResourceContracts,
) -> Option<Vec<(usize, usize)>> {
    // 1. `name = CALL ( ... ) ;` as a whole statement.
    call_actuals(&body[start..end])?;
    if body.get(end) != Some(&";") || start < 2 {
        return None;
    }
    let lhs_end = start - 1;
    let lhs_start = (0..lhs_end)
        .rev()
        .find(|index| matches!(body[*index], ";" | "{" | "}"))
        .map(|index| index + 1)?;
    let left = &body[lhs_start..lhs_end];
    // `name` alone, or a declarator `TYPE ... * name`.
    if left.last() != Some(&name)
        || !left[..left.len() - 1]
            .iter()
            .all(|word| *word == "*" || is_identifier(word))
    {
        return None;
    }
    let mut regions = Vec::new();
    let mut at = end + 1;
    while let Some(((cond_start, cond_end), (then_start, then_end))) = if_statement(body, at) {
        if !null_test_of(&body[cond_start..cond_end], name) {
            break;
        }
        if !exits_null(body, then_start, then_end) {
            return None;
        }
        regions.push((cond_start, cond_end));
        regions.push((then_start, then_end));
        at = then_end;
    }
    // 2. The insert and its immediate test.
    let (call, test, op, constant) = if let Some(((cond_start, cond_end), (then_start, then_end))) =
        if_statement(body, at)
    {
        // `if ( INSERT ( ARGS ) OP K ) S`.
        let cond = &body[cond_start..cond_end];
        let call_close = close_of(cond, 1)?;
        let (op, width) = comparison(&cond[call_close + 1..])?;
        let constant = integer_constant(&cond[call_close + 1 + width..])?;
        (
            (cond_start, cond_start + call_close + 1),
            (then_start, then_end),
            op,
            constant,
        )
    } else {
        // `R = INSERT ( ARGS ) ;` then `if ( R OP K ) S`.
        let result = *body.get(at)?;
        if !is_identifier(result) || result == name || body.get(at + 1) != Some(&"=") {
            return None;
        }
        let call_end = expression_end(body, at + 2);
        if body.get(call_end) != Some(&";") {
            return None;
        }
        let ((cond_start, cond_end), (then_start, then_end)) = if_statement(body, call_end + 1)?;
        let cond = strip(&body[cond_start..cond_end]);
        if cond.first() != Some(&result) {
            return None;
        }
        let (op, width) = comparison(&cond[1..])?;
        let constant = integer_constant(&cond[1 + width..])?;
        ((at + 2, call_end), (then_start, then_end), op, constant)
    };
    if !exits_null(body, test.0, test.1) {
        return None;
    }
    let (insert, actuals) = call_actuals(&body[call.0..call.1])?;
    let child = actuals.iter().position(|actual| actual == &[name])?;
    if actuals
        .iter()
        .enumerate()
        .any(|(index, actual)| index != child && actual.contains(&name))
    {
        return None;
    }
    let mut containers = actuals
        .iter()
        .enumerate()
        .filter(|(index, actual)| {
            *index != child && !is_null_constant(actual) && reached(actual, valid)
        })
        .map(|(index, _)| index);
    let container = containers.next()?;
    if containers.next().is_some() {
        return None;
    }
    // 3. The disposition on the fall-through edge `!(R OP K)`.
    let disposition = contracts.relational_contract(insert)?;
    let success = disposition.select(ReturnRelation::new(op.negated(), constant))?;
    if success.parameters.len() != actuals.len()
        || !matches!(
            success.parameters[child],
            ResourceParameterMode::Consumed { .. }
        )
        || success.parameters[container] != ResourceParameterMode::Borrowed
    {
        return None;
    }
    regions.push(call);
    regions.push(test);
    Some(regions)
}

/// Step 4 of [`inserted_child`]: every mention of `name` outside `regions`
/// is its declarator, an assignment's left-hand side or `return name ;`.
fn mentions_confined(body: &[&str], name: &str, regions: &[(usize, usize)]) -> bool {
    body.iter().enumerate().all(|(at, word)| {
        if *word != name
            || at
                .checked_sub(1)
                .is_some_and(|p| matches!(body[p], "." | "->"))
            || regions
                .iter()
                .any(|&(start, end)| (start..end).contains(&at))
        {
            return true;
        }
        let previous = at.checked_sub(1).map(|p| body[p]);
        let next = body.get(at + 1).copied();
        let returned = previous == Some("return") && next == Some(";");
        // `name = …` (not `name == …`).
        let assigned = next == Some("=")
            && body.get(at + 2) != Some(&"=")
            && previous.is_none_or(|p| matches!(p, ";" | "{" | "}" | "*") || is_identifier(p))
            && previous != Some("return");
        returned || assigned || declarator(body, at)
    })
}

/// Whether `body[at]` is the declarator of a declaration without
/// initialiser, `TYPE ... * name ;` (one declarator, from the statement's
/// start).
fn declarator(body: &[&str], at: usize) -> bool {
    if body.get(at + 1) != Some(&";") {
        return false;
    }
    let start = (0..at)
        .rev()
        .find(|index| matches!(body[*index], ";" | "{" | "}"))
        .map_or(0, |index| index + 1);
    let specifiers = &body[start..at];
    specifiers
        .first()
        .is_some_and(|word| is_identifier(word) && *word != "return")
        && specifiers
            .iter()
            .all(|word| *word == "*" || (is_identifier(word) && *word != "return"))
}

/// The names of `body` whose every assignment is reached from `parent` (the
/// greatest fixpoint), `parent` included, or `None` when `parent` is itself
/// assigned. `created` admits an assignment from a call whose result the
/// body stores into a member of a reached name (a lazily created child).
/// `contracts`, when given (card BORROW-CREATED-INSERTED-CHILD), also admits
/// an assignment from a call returning a child borrowed from a reached
/// actual ([`borrowed_call`]) and a created child handed to a reached
/// container by a custody-taking insert that succeeded ([`inserted_child`]).
fn valid_locals(
    body: &[&str],
    parent: &str,
    created: bool,
    contracts: Option<&ResourceContracts>,
) -> Option<BTreeSet<String>> {
    let assigned = assignments(body);
    // Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised writes
    // (`(x) = v`, `(x)++`, `--(x)`, `(x) += 1`, `&(x)`) also disqualify a
    // parent or local from being reached-only.
    let unfused = crate::lexical_nested_assignment::unfused(body);
    let parenthesised = crate::lexical_nested_assignment::written_in_parentheses(&unfused);
    // `&name` alone (not `&name->f`, the address of a member).
    let whole_address = |at: usize| {
        // Rule 74e: an odd run of `&` (`p && name` takes no address).
        at > 0
            && crate::ampersand_runs::ends_in_address(body, at)
            && !matches!(body.get(at + 1).copied(), Some("->" | "." | "["))
    };
    let address_taken = |name: &str| {
        body.iter()
            .enumerate()
            .any(|(at, word)| *word == name && whole_address(at))
    };
    if assigned.contains_key(parent) || address_taken(parent) || parenthesised.contains(parent) {
        return None;
    }
    let mut valid = assigned
        .keys()
        .map(|name| (*name).to_owned())
        .chain(std::iter::once(parent.to_owned()))
        .collect::<BTreeSet<_>>();
    // A local whose address is taken or written in parentheses may be
    // rebound arbitrarily: not reached.
    for (at, word) in body.iter().enumerate() {
        if whole_address(at) && *word != parent {
            valid.remove(*word);
        }
    }
    for name in &parenthesised {
        valid.remove(name);
    }
    loop {
        let before = valid.len();
        for (name, sites) in &assigned {
            let ok = sites.iter().all(|&(start, end)| {
                let expression = &body[start..end];
                reached(expression, &valid)
                    || (created
                        && matches!(expression, [callee, "(", .., ")"] if is_identifier(callee)
                            && close_of(expression, 1) == Some(expression.len() - 1))
                        && stored_into(body, name, &valid))
                    || contracts.is_some_and(|contracts| {
                        borrowed_call(expression, &valid, contracts)
                            || inserted_child(body, name, (start, end), &valid, contracts)
                    })
            });
            if !ok {
                valid.remove(*name);
            }
        }
        if valid.len() == before {
            return Some(valid);
        }
    }
}

/// Rule 13a for a borrowed result: every `return` is NULL or reached from the
/// parent (through locals so assigned, or a child created and stored into a
/// member of the parent), or, card BORROW-CREATED-INSERTED-CHILD, a child a
/// declared borrowed-result call takes from a reached actual, or a created
/// child a custody-taking insert into a reached container accepted.
fn borrowed_validated(body: &[&str], parent: &str, contracts: &ResourceContracts) -> bool {
    let Some(valid) = valid_locals(body, parent, true, Some(contracts)) else {
        return false;
    };
    let mut returns = 0usize;
    for at in 0..body.len() {
        if body[at] != "return" {
            continue;
        }
        returns += 1;
        let end = expression_end(body, at + 1);
        let value = &body[at + 1..end];
        if !reached(value, &valid) && !borrowed_call(value, &valid, contracts) {
            return false;
        }
    }
    returns > 0
}

/// Rule 13a for a slot move: every mention of the slot is a whole actual at a
/// slot-moving position.
fn slot_validated(body: &[&str], slot: &str, contracts: &ResourceContracts) -> bool {
    only_slot_mentions(body, slot, contracts, moves_at)
}

/// Rule 13a for a derived out slot: every mention is `*slot = EXPR;` with
/// `EXPR` reached from the base, or a whole actual at a derived-out position.
fn out_validated(body: &[&str], slot: &str, base: &str, contracts: &ResourceContracts) -> bool {
    let Some(valid) = valid_locals(body, base, false, None) else {
        return false;
    };
    body.iter().enumerate().all(|(at, token)| {
        if *token != slot || matches!(at.checked_sub(1).map(|p| body[p]), Some("." | "->")) {
            return true;
        }
        let store = at >= 1
            && body[at - 1] == "*"
            && at
                .checked_sub(2)
                .is_none_or(|p| matches!(body[p], ";" | "{" | "}" | ")"))
            && body.get(at + 1) == Some(&"=")
            && body.get(at + 2) != Some(&"=");
        if store {
            let end = expression_end(body, at + 2);
            return reached(&body[at + 2..end], &valid);
        }
        whole_actual(body, at).is_some_and(|(callee, index)| {
            contracts
                .retaining_contract(callee)
                .is_some_and(|declaration| outs_at(declaration, index))
        })
    })
}

/// Hook 4 (rule 13a): the unit's environment with every slot-moving,
/// derived-out or borrowed-result declaration whose body this unit defines
/// and does not validate withdrawn. `None` when nothing changes.
pub(crate) fn settle(tokens: &[Token], contracts: &ResourceContracts) -> Option<ResourceContracts> {
    let mut withdrawn = Vec::new();
    for (name, declaration) in contracts.retaining() {
        if declaration.slot_moves.is_empty() && declaration.derived_outs.is_empty() {
            continue;
        }
        let Some((parameters, body)) = defined_body(tokens, name) else {
            continue;
        };
        let named = |index: usize| parameters.get(index).map(String::as_str).unwrap_or("");
        let valid = declaration
            .slot_moves
            .iter()
            .all(|moved| slot_validated(&body, named(moved.slot), contracts))
            && declaration
                .derived_outs
                .iter()
                .all(|out| out_validated(&body, named(out.slot), named(out.base), contracts));
        if !valid {
            withdrawn.push(name.clone());
        } else {
            // Card VERDICT-CONTRACT-DEPENDENCIES (rule 13g).
            crate::contract_dependencies::validated(name, "13a");
        }
    }
    // Card BORROW-CREATED-INSERTED-CHILD: a body may rest on another
    // borrowed-result declaration this unit also defines, so the check runs
    // against the environment with every withdrawal so far applied, until no
    // further declaration is withdrawn (each round only removes).
    let borrowed = contracts
        .functions()
        .iter()
        .filter_map(|(name, contract)| match contract.result {
            ResourceReturnMode::Derived {
                parameter,
                extent: DerivedExtent::Borrowed,
                ..
            } => Some((name.clone(), parameter)),
            _ => None,
        })
        .collect::<Vec<_>>();
    // Cloned only once something is withdrawn.
    let mut current: Option<ResourceContracts> = None;
    if !withdrawn.is_empty() {
        let mut environment = contracts.clone();
        for name in &withdrawn {
            environment.withdraw_declaration(name);
        }
        current = Some(environment);
    }
    let defined = borrowed
        .iter()
        .filter_map(|(name, parameter)| {
            defined_body(tokens, name)
                .map(|(parameters, body)| (name, *parameter, parameters, body))
        })
        .collect::<Vec<_>>();
    let mut standing = BTreeSet::new();
    loop {
        let environment = current.as_ref().unwrap_or(contracts);
        let mut round = Vec::new();
        standing.clear();
        for (name, parameter, parameters, body) in &defined {
            if withdrawn.contains(*name) {
                continue;
            }
            if parameters.get(*parameter).is_some_and(|parent| {
                !parent.is_empty() && borrowed_validated(body, parent, environment)
            }) {
                standing.insert((*name).clone());
            } else {
                round.push((*name).clone());
            }
        }
        if round.is_empty() {
            break;
        }
        let environment = current.get_or_insert_with(|| contracts.clone());
        for name in round {
            environment.withdraw_declaration(&name);
            withdrawn.push(name);
        }
    }
    for name in &standing {
        // Card VERDICT-CONTRACT-DEPENDENCIES (rule 13g).
        crate::contract_dependencies::validated(name, "13a");
    }
    if withdrawn.is_empty() {
        return None;
    }
    let mut settled = contracts.clone();
    for name in withdrawn {
        crate::contract_dependencies::withdrawn(&name, "13a", true);
        settled.withdraw_declaration(&name);
    }
    Some(settled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    #[test]
    fn the_measured_borrowed_bodies_validate() {
        let ret = words(
            "{ rd_kafka_op_type_t reqtype = rko -> rko_u . admin_result . reqtype & ~ 1 ; \
             * cntp = rd_list_cnt ( & rko -> rko_u . admin_result . results ) ; \
             return ( const rd_kafka_group_result_t * * ) rko -> rko_u . admin_result . results . rl_elems ; }",
        );
        assert!(borrowed_validated(
            &ret,
            "rko",
            &ResourceContracts::default()
        ));
        let item = words(
            "{ cJSON * current_element = NULL ; if ( ( object == NULL ) || ( name == NULL ) ) \
             { return NULL ; } current_element = object -> child ; \
             while ( ( current_element != NULL ) ) { current_element = current_element -> next ; } \
             if ( ( current_element == NULL ) ) { return NULL ; } return current_element ; }",
        );
        assert!(borrowed_validated(
            &item,
            "object",
            &ResourceContracts::default()
        ));
        let private = words(
            "{ rd_kafka_topic_partition_private_t * parpriv ; \
             if ( ! ( parpriv = rktpar -> _private ) ) { parpriv = rd_kafka_topic_partition_private_new ( ) ; \
             rktpar -> _private = parpriv ; } return parpriv ; }",
        );
        assert!(borrowed_validated(
            &private,
            "rktpar",
            &ResourceContracts::default()
        ));
    }

    #[test]
    fn a_body_returning_anything_else_does_not_validate() {
        // A fresh allocation not linked into the parent.
        let fresh = words("{ char * q ; q = make ( ) ; return q ; }");
        assert!(!borrowed_validated(
            &fresh,
            "p",
            &ResourceContracts::default()
        ));
        // Another formal.
        let other = words("{ return other -> child ; }");
        assert!(!borrowed_validated(
            &other,
            "p",
            &ResourceContracts::default()
        ));
        // The parent rebound.
        let rebound = words("{ p = p -> next ; return p ; }");
        assert!(!borrowed_validated(
            &rebound,
            "p",
            &ResourceContracts::default()
        ));
        // A local reassigned from a call.
        let called = words("{ T * c = p -> child ; c = lookup ( c ) ; return c ; }");
        assert!(!borrowed_validated(
            &called,
            "p",
            &ResourceContracts::default()
        ));
    }

    #[test]
    fn the_measured_out_slot_body_validates() {
        let reader = words(
            "{ size_t rof = slice -> rof ; size_t rlen ; const rd_segment_t * seg ; \
             for ( seg = slice -> seg ; seg && seg -> seg_absof + rof < slice -> end ; \
             seg = ( ( seg ) -> seg_link . tqe_next ) ) rof = 0 ; \
             if ( ! seg ) return 0 ; \
             * p = ( const void * ) ( seg -> seg_p + rof ) ; return rlen ; }",
        );
        let contracts = ResourceContracts::default();
        assert!(out_validated(&reader, "p", "slice", &contracts));
        let foreign = words("{ * p = other -> data ; return 0 ; }");
        assert!(!out_validated(&foreign, "p", "slice", &contracts));
    }

    /// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised writes of
    /// the parent or of a derived local are refused, while plain reads stay
    /// admitted.
    #[test]
    fn valid_locals_refuses_parenthesised_writes_and_keeps_plain_reads() {
        let contracts = ResourceContracts::default();
        for admitted in [
            "{ x = ( parent ) -> child ; return x ; }",
            "{ if ( parent ) { x = parent -> child ; return x ; } return NULL ; }",
            "{ if ( ( parent ) ) { return parent -> child ; } return NULL ; }",
        ] {
            assert!(
                borrowed_validated(&words(admitted), "parent", &contracts),
                "{admitted}"
            );
        }
        for refused in [
            "{ ( parent ) = other ; return parent -> child ; }",
            "{ ( ( parent ) ) = other ; return parent -> child ; }",
            "{ ( parent ) ++ ; return parent -> child ; }",
            "{ ( parent ) += 1 ; return parent -> child ; }",
            "{ x = parent -> child ; ( x ) = other ; return x ; }",
            "{ x = parent -> child ; ( x ) ++ ; return x ; }",
            "{ x = parent -> child ; -- ( x ) ; return x ; }",
            "{ x = parent -> child ; ( x ) += 1 ; return x ; }",
            "{ x = parent -> child ; y = x -> sub ; ( x ) = other ; return y ; }",
        ] {
            assert!(
                !borrowed_validated(&words(refused), "parent", &contracts),
                "{refused}"
            );
        }
    }

    #[test]
    fn local_slot_name_accepts_void_double_pointer_casts() {
        assert_eq!(local_slot_name(&words("& native")), Some("native"));
        assert_eq!(
            local_slot_name(&words("( void * * ) & native")),
            Some("native")
        );
        assert_eq!(
            local_slot_name(&words("( const void * * ) & native")),
            Some("native")
        );
        assert_eq!(local_slot_name(&words("( void * ) & native")), None);
        assert_eq!(local_slot_name(&words("& a -> b")), None);
    }

    #[test]
    fn reads_ignores_may_alias_peers_and_spared_frames() {
        use super::super::{AliasPeers, RefusedWrites};

        let indirect = LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            bases: vec!["topic".to_owned()],
            alias_reads: vec![AliasPeers {
                place: "topic".to_owned(),
                peers: vec!["prev".to_owned()],
            }],
            destination: Some("err".to_owned()),
            frame: Some(RefusedWrites::Sparing(BTreeSet::from([
                "prev".to_owned(),
                "spared".to_owned(),
            ]))),
            chains: Vec::new(),
            borrowed_destination: false,
            readback: None,
        };
        assert_eq!(reads(&indirect), BTreeSet::from(["topic".to_owned()]));

        let store = LegacyInstruction::ScalarMemberStore {
            typed_alternative: None,
            base: "topic".to_owned(),
            alias_read: Some(AliasPeers {
                place: "topic".to_owned(),
                peers: vec!["prev".to_owned()],
            }),
        };
        assert_eq!(reads(&store), BTreeSet::from(["topic".to_owned()]));

        let opaque = LegacyInstruction::OpaqueValue {
            destination: "out".to_owned(),
            alias_read: Some(AliasPeers {
                place: "topic".to_owned(),
                peers: vec!["prev".to_owned()],
            }),
        };
        assert_eq!(reads(&opaque), BTreeSet::from(["topic".to_owned()]));

        let plain_overwrite = LegacyInstruction::Alias {
            destination: "prev".to_owned(),
            source: "topic".to_owned(),
        };
        assert_eq!(
            reads(&plain_overwrite),
            BTreeSet::from(["topic".to_owned()])
        );

        let member_store = LegacyInstruction::Alias {
            destination: "prev->next".to_owned(),
            source: "topic".to_owned(),
        };
        assert_eq!(
            reads(&member_store),
            BTreeSet::from(["prev".to_owned(), "topic".to_owned()])
        );
    }
}

// Card BORROW-CREATED-INSERTED-CHILD: the single-source decision vectors of
// `QCore.BorrowInsertedChild` and the measured bodies.
#[cfg(test)]
#[path = "../tests/unit/borrow_inserted_child.rs"]
mod borrow_inserted_child_tests;
