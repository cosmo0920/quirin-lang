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

//! Card **REFUSED-REMOVED-RESULT-STORE-ACCUSATION** (gateway rule 5l (7)): a
//! declared removal the projection refused before its effect.
//!
//! `other->head = z_detach(owner, item);` through a caller-held `other` is
//! refused at lowering, so the call's `resource_removed(item, owner)` effect
//! never applies. In C the call ran. The projection kept `item` contained in
//! `owner`, and every later correct statement read that stale membership as a
//! violation: `q_free(item)` a custody conflict, `q_free(owner); q_free(item)`
//! a double release. The unresolved-effect mark alone does not stop either,
//! since both are read off the containment, not off a residual.
//!
//! # The rule
//!
//! Where a `Removed` position's effect is refused, every containment the call
//! may have ended ([`may_have_detached`]) is ended here too: the child leaves
//! the owner's set and takes the status the declared effect gives it (`LIVE`),
//! and it and all it holds carry an unresolved effect. A name that denotes no
//! settled identity may denote any owner, or any child.
//!
//! # Direction
//!
//! The node reports its refusal, so the function is never `Safe` through this
//! rule, and the unresolved mark keeps the child from being reported leaked,
//! attached again, or read as settled. What it withdraws is only what rested on
//! the membership. A release before the call, a second release after it, and a
//! conflict on a member the call does not name, under an owner it does not
//! name, or on a path that skips the call, are all reported as before
//! (`tests/refused_removal_hand_on.rs`).
//!
//! Lean parity: `QCore.RefusedRemoval`, bound by
//! `tests/vectors/refused_removal.vectors.json`.

use std::collections::BTreeSet;

use super::{
    AbstractState, CONTAINED, LIVE, ResourceContracts, ResourceParameterMode, TYPE_OPERATORS,
    call_arguments, canonical_place, cast_place, is_identifier, is_null_constant,
    refused_operands, strip_parentheses,
};

/// One declared removal a refused statement's text names: the places of its
/// owner and its item, `None` where the actual spells no place.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefusedRemoval {
    pub owner: Option<String>,
    pub item: Option<String>,
}

/// Every declared removal the complete text of one refused statement calls.
/// A call inside a type operator's operand is not evaluated, and a null item
/// removes nothing.
pub(super) fn named_removals(texts: &[&str], contracts: &ResourceContracts) -> Vec<RefusedRemoval> {
    let mut removals = Vec::new();
    let mut index = 0;
    while index + 1 < texts.len() {
        if TYPE_OPERATORS.contains(&texts[index]) {
            index = if texts[index + 1] == "(" {
                crate::member_handoff::matching(texts, index + 1, "(", ")").unwrap_or(texts.len())
            } else {
                // `sizeof f(x)`: the operand's own callee is not called.
                index + 1
            } + 1;
            continue;
        }
        if is_identifier(texts[index])
            && texts[index + 1] == "("
            && let Some(contract) = contracts.contract(texts[index])
        {
            let arguments = call_arguments(texts, index).unwrap_or_default();
            for (parameter, mode) in contract.parameters.iter().enumerate() {
                let ResourceParameterMode::Removed {
                    owner_parameter, ..
                } = mode
                else {
                    continue;
                };
                let item = arguments.get(parameter);
                if item.is_some_and(|item| is_null_constant(item)) {
                    continue;
                }
                removals.push(RefusedRemoval {
                    owner: arguments
                        .get(*owner_parameter)
                        .and_then(|owner| canonical_place(owner)),
                    item: item.and_then(|item| canonical_place(item)),
                });
            }
        }
        index += 1;
    }
    removals
}

/// Whether a refused removal may have ended one containment: `owner` and
/// `item` say whether the call's actual denotes that owner and that child,
/// `None` where the actual denotes no settled identity.
pub(super) fn may_have_detached(owner: Option<bool>, item: Option<bool>) -> bool {
    owner != Some(false) && item != Some(false)
}

/// Whether the actual at `place` denotes `site`, `None` when it denotes no
/// settled identity.
fn denotes(state: &AbstractState, place: Option<&str>, site: usize) -> Option<bool> {
    let pointer = state.pointers.get(place?)?;
    (!pointer.unknown && pointer.derivation.is_identity()).then(|| pointer.targets.contains(&site))
}

/// The rule (module header), for one refused removal of `item` from `owner`.
pub(super) fn apply(state: &mut AbstractState, owner: Option<&str>, item: Option<&str>) {
    let detached = state
        .contained
        .iter()
        .flat_map(|(&holder, children)| children.iter().map(move |&child| (holder, child)))
        .filter(|&(holder, child)| {
            state
                .resources
                .get(&child)
                .is_some_and(|status| status & CONTAINED != 0)
                && may_have_detached(denotes(state, owner, holder), denotes(state, item, child))
        })
        .collect::<Vec<_>>();
    for &(holder, child) in &detached {
        if let Some(children) = state.contained.get_mut(&holder) {
            children.remove(&child);
            if children.is_empty() {
                state.contained.remove(&holder);
            }
        }
    }
    let children = detached
        .into_iter()
        .map(|(_, child)| child)
        .collect::<BTreeSet<_>>();
    for child in &children {
        // A path on which another owner holds the child keeps its bit.
        let held = state.contained.values().any(|held| held.contains(child));
        if let Some(status) = state.resources.get_mut(child) {
            *status = (*status & if held { !0 } else { !CONTAINED }) | LIVE;
        }
    }
    refused_operands::withdraw(state, &children);
}

/// C keywords and non-call constructs that may be followed by `(`.
fn is_non_call_keyword(name: &str) -> bool {
    matches!(
        name,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "return"
            | "goto"
            | "_Generic"
            | "_Static_assert"
            | "static_assert"
            | "__attribute__"
            | "__extension__"
            | "__asm__"
            | "__asm"
            | "asm"
    )
}

/// The place an uncontracted call's argument hands to the callee: a plain or
/// cast place, or the base place of an address-of expression (`&owner`,
/// `&owner->head`). Null constants and unreadable expressions return `None`.
fn uncontracted_argument_place(argument: &[&str]) -> Option<String> {
    let argument = strip_parentheses(argument);
    if is_null_constant(argument) {
        return None;
    }
    if let Some(rest) = argument.strip_prefix(&["&"]) {
        let rest = strip_parentheses(rest);
        let place = canonical_place(rest).or_else(|| cast_place(rest))?;
        let base = place
            .split_once("->")
            .or_else(|| place.split_once('.'))
            .map_or(place.as_str(), |(base, _)| base);
        return Some(base.to_owned());
    }
    canonical_place(argument).or_else(|| cast_place(argument))
}

/// Card **UNCONTRACTED-CALL-CONTAINMENT-ACCUSATION**: every place handed as an
/// argument to an uncontracted call that the complete text of one refused
/// statement evaluates. Calls inside a type operator's operand are not
/// evaluated, contracted calls follow their declared contract (never this
/// list), and C keywords followed by `(` are not calls.
pub(super) fn uncontracted_owners(texts: &[&str], contracts: &ResourceContracts) -> Vec<String> {
    let mut owners = Vec::new();
    let mut index = 0;
    while index + 1 < texts.len() {
        if TYPE_OPERATORS.contains(&texts[index]) {
            index = if texts[index + 1] == "(" {
                crate::member_handoff::matching(texts, index + 1, "(", ")").unwrap_or(texts.len())
            } else {
                index + 1
            } + 1;
            continue;
        }
        if is_identifier(texts[index])
            && texts[index + 1] == "("
            && !is_non_call_keyword(texts[index])
            && contracts.contract(texts[index]).is_none()
        {
            for argument in call_arguments(texts, index).unwrap_or_default() {
                if let Some(place) = uncontracted_argument_place(argument)
                    && !owners.contains(&place)
                {
                    owners.push(place);
                }
            }
        }
        index += 1;
    }
    owners
}

/// Card **UNCONTRACTED-CALL-CONTAINMENT-ACCUSATION**: an uncontracted call
/// handed a place that denotes a tracked object may have detached any child
/// contained in it. A place that is unbound or carries no tracked targets
/// (such as a caller-held formal or scalar) does not denote a container
/// handed to the call, so it leaves unrelated containers untouched.
pub(super) fn apply_uncontracted_owner(state: &mut AbstractState, owner: &str) {
    let Some(pointer) = state.pointers.get(owner) else {
        return;
    };
    if pointer.targets.is_empty() {
        return;
    }
    apply(state, Some(owner), None);
}

#[cfg(test)]
#[path = "../tests/unit/legacy_refused_removal.rs"]
mod tests;
