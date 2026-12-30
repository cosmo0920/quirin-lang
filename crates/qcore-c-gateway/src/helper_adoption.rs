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

//! Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: derived adoption summary for a
//! same-unit helper that stores an unrebound formal `q` into a pointer member
//! `m` of the fresh result `R` it returns (`obj->m = q; return obj;`).
//!
//! Card CB-3 (gateway rule 74aa, [`crate::untracked_member_store`]) withholds
//! every ordinary derived summary from a body with an admitted pointer-member
//! store of a pointer the body never binds, so callers never read `q` as
//! `Borrowed`. This module supplies the positive reading, strictly withheld
//! from [`ResourceContracts::functions`]:
//!
//! 1. **Body**: every untracked pointer-member store of the body writes a
//!    distinct unrebound formal `q` into a distinct pointer member `m` of the
//!    same returned fresh result `R`; every path from entry to every exit
//!    returning `R` executes each adoption store with `R` and `R->m` unmodified
//!    afterwards; and no exit returning NULL (nor any other non-`R` exit) is
//!    reachable from an adoption store. The body's underlying contract validates
//!    as `Safe` with `Owned { nullable }` result and each adopted formal
//!    `Borrowed`.
//! 2. **Call**: the summary is installed only in
//!    [`ResourceContracts::insert_helper_adoption`] (never in `functions`), so
//!    consumers that know nothing of helper adoption still see an uncontracted
//!    callee. At a call site lowered by [`crate::legacy_c::helper_adoption`],
//!    the call creates the fresh result site and attaches `field_links` from
//!    the result site at `m` to each adopted actual's tracked identity (O04-B08),
//!    failing closed if the actual is derived, unknown, or untracked.
//! 3. **Result null edge**: on the `result == NULL` branch, `remove_null_site`
//!    drops the result site's outgoing `field_links` and `contained` edges as
//!    well as its incoming ones, so the adopted actual's live obligation stays
//!    with the caller.
//!
//! The Lean model is `QCore.HelperAdoption`; its single-source decision vectors
//! live in `tests/vectors/helper_adoption.vectors.json`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::helper_adoption::{HelperAdoptionContract, HelperAdoptionMember};

use crate::legacy_c::{
    ExitObservation, LegacyCfg, LegacyInstruction, ReturnedValue, Token, find_function_body,
    matching,
};

/// Whether a body with untracked pointer-member stores publishes a derived
/// helper adoption summary (withheld from the plain function map) or stays
/// withheld altogether. `QCore.HelperAdoption.BodyDecision` is the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyDecision {
    /// Publish the derived adoption summary in `ResourceContracts::helper_adoptions`.
    PublishAdoption,
    /// Withhold every summary; callers see an uncontracted callee.
    Withhold,
}

impl BodyDecision {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::PublishAdoption => "publishAdoption",
            Self::Withhold => "withhold",
        }
    }
}

/// Pure decision function for body-level helper adoption eligibility.
/// `QCore.HelperAdoption.decideBody` is the same function.
pub(crate) fn decide_body(
    has_untracked_store: bool,
    all_stores_unrebound_formal_to_result: bool,
    store_on_all_result_paths: bool,
    null_exit_reachable_from_store: bool,
    result_owned: bool,
) -> BodyDecision {
    if has_untracked_store
        && all_stores_unrebound_formal_to_result
        && store_on_all_result_paths
        && !null_exit_reachable_from_store
        && result_owned
    {
        BodyDecision::PublishAdoption
    } else {
        BodyDecision::Withhold
    }
}

/// Classification of the caller's actual passed at an adopted formal position.
/// `QCore.HelperAdoption.ActualClass` is the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActualClass {
    /// A tracked identity pointer with non-empty targets and `!unknown`.
    TrackedIdentity,
    /// A known null pointer constant (`0` / `NULL` / known-null binding).
    NullConstant,
    /// A derived pointer (`!derivation.is_identity()`): cannot own a member link.
    DerivedPointer,
    /// An unknown binding or an untracked pointer (e.g. caller's borrowed formal).
    UnknownOrUntracked,
}

/// Call-site decision for one adopted member link.
/// `QCore.HelperAdoption.CallDecision` is the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallDecision {
    /// Attach `field_links[result_site][field] = actual.targets`.
    LinkActual,
    /// Nothing to link (null actual).
    NoLink,
    /// Fail closed with `UnknownAlias` and `mark_unresolved_effect`.
    Refuse,
}

impl CallDecision {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::LinkActual => "linkActual",
            Self::NoLink => "noLink",
            Self::Refuse => "refuse",
        }
    }
}

/// Pure decision function for call-site actual handling.
/// `QCore.HelperAdoption.decideActual` is the same function.
pub(crate) fn decide_actual(class: ActualClass) -> CallDecision {
    match class {
        ActualClass::TrackedIdentity => CallDecision::LinkActual,
        ActualClass::NullConstant => CallDecision::NoLink,
        ActualClass::DerivedPointer | ActualClass::UnknownOrUntracked => CallDecision::Refuse,
    }
}

struct DerivingState {
    body_texts: Vec<String>,
    adoptions: Option<Vec<HelperAdoptionMember>>,
}

thread_local! {
    /// Active only while [`infer`] validates one candidate helper body.
    static DERIVING: RefCell<Option<DerivingState>> = const { RefCell::new(None) };
}

/// Whether `name` is never assigned, compound-assigned, incremented,
/// decremented, or address-taken in `body_texts`.
fn unrebound_in_tokens(body_texts: &[String], name: &str) -> bool {
    let is_assign_op = |op: &str| {
        matches!(
            op,
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
        )
    };
    for (idx, tok) in body_texts.iter().enumerate() {
        if tok != name {
            continue;
        }
        // Check token immediately before: `& name`, `++ name`, `-- name`.
        if idx > 0 {
            let prev = body_texts[idx - 1].as_str();
            if prev == "&" {
                return false;
            }
            if idx >= 2
                && ((prev == "+" && body_texts[idx - 2] == "+")
                    || (prev == "-" && body_texts[idx - 2] == "-"))
            {
                return false;
            }
            if matches!(prev, "++" | "--") {
                return false;
            }
        }
        // Check token immediately after: `name =` (not `==`), `name +=` etc.,
        // `name ++`, `name --`.
        if let Some(next) = body_texts.get(idx + 1).map(String::as_str) {
            // Skip `x->name` or `x.name` member mentions when checking if `name`
            // itself is rebound.
            let is_member_mention = idx > 0
                && (body_texts[idx - 1] == "."
                    || (idx >= 2 && body_texts[idx - 2] == "-" && body_texts[idx - 1] == ">")
                    || body_texts[idx - 1] == "->");
            if is_member_mention {
                continue;
            }
            if is_assign_op(next) {
                if next == "=" && body_texts.get(idx + 2).map(String::as_str) == Some("=") {
                    // `name == ...`, not assignment.
                } else {
                    return false;
                }
            }
            // Byte-by-byte compound assignment (`+` `=`, `-` `=`, etc.) or `++`/`--`.
            if let Some(after) = body_texts.get(idx + 2).map(String::as_str)
                && matches!(
                    (next, after),
                    ("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^", "=") | ("+", "+") | ("-", "-")
                )
            {
                return false;
            }
            if matches!(next, "++" | "--") {
                return false;
            }
        }
    }
    true
}

/// Whether `instruction` modifies or releases `var` or overwrites `place`.
fn modifies_var_or_place(instruction: &LegacyInstruction, var: &str, place: &str) -> bool {
    match instruction {
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::MoveOut { destination, .. }
        | LegacyInstruction::InteriorMoveOut { destination, .. } => {
            destination == var || destination == place
        }
        LegacyInstruction::Release { source } => source == var || source == place,
        LegacyInstruction::ContractCall {
            destination,
            arguments,
            contract,
            ..
        } => {
            if destination.as_deref() == Some(var) || destination.as_deref() == Some(place) {
                return true;
            }
            for (arg, mode) in arguments.iter().zip(&contract.parameters) {
                if (arg.as_deref() == Some(var) || arg.as_deref() == Some(place))
                    && !matches!(mode, ResourceParameterMode::Borrowed)
                {
                    return true;
                }
            }
            false
        }
        LegacyInstruction::AggregateStore { place: p } => p == place,
        LegacyInstruction::Unknown { .. } => true,
        _ => false,
    }
}

/// Whether `instruction` writes to `var` in the CFG.
fn cfg_writes_var(cfg: &LegacyCfg, var: &str) -> bool {
    cfg.nodes.iter().any(|node| match &node.instruction {
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::MoveOut { destination, .. }
        | LegacyInstruction::InteriorMoveOut { destination, .. } => destination == var,
        LegacyInstruction::ContractCall { destination, .. } => destination.as_deref() == Some(var),
        _ => false,
    })
}

/// Check the CFG path conditions for adopting `base->field` into returned `base`:
/// - `result_exits`: exit nodes returning `base` (`EscapeIfOwned { source }` or
///   `Escape { source }` with `source == base` and not `NULL_RETURN_PLACE`).
/// - Every path from `cfg.entry` to every result exit passes through an
///   `AggregateStore { place }` for every adopted `place`.
/// - No non-result exit (e.g. `return 0;` / NULL return) is reachable from any
///   adoption store.
/// - No modification/release of `base` or overwrite of `place` is reachable
///   strictly after an adoption store.
fn check_cfg_paths(cfg: &LegacyCfg, base: &str, places: &[&str]) -> (bool, bool) {
    let mut result_exits = BTreeSet::new();
    let mut other_exits = BTreeSet::new();
    for (idx, node) in cfg.nodes.iter().enumerate() {
        if !node.is_exit {
            continue;
        }
        let is_result_exit = matches!(
            &node.instruction,
            LegacyInstruction::EscapeIfOwned { source } | LegacyInstruction::Escape { source }
                if source == base && source != crate::legacy_c::return_call::NULL_RETURN_PLACE
        );
        if is_result_exit {
            result_exits.insert(idx);
        } else {
            other_exits.insert(idx);
        }
    }
    if result_exits.is_empty() {
        return (false, true);
    }

    let mut store_on_all_result_paths = true;
    let mut null_exit_reachable_from_store = false;

    for &place in places {
        let store_nodes: BTreeSet<usize> = cfg
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, node)| match &node.instruction {
                LegacyInstruction::AggregateStore { place: p } if p == place => Some(idx),
                _ => None,
            })
            .collect();
        if store_nodes.is_empty() {
            return (false, true);
        }

        // (a) BFS from entry without passing through `store_nodes`: must not
        // reach any `result_exit`.
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        let entry = cfg.entry;
        if !store_nodes.contains(&entry) && visited.insert(entry) {
            queue.push_back(entry);
        }
        while let Some(curr) = queue.pop_front() {
            if result_exits.contains(&curr) {
                store_on_all_result_paths = false;
                break;
            }
            if let Some(node) = cfg.nodes.get(curr) {
                for &next in &node.successors {
                    if !store_nodes.contains(&next) && visited.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }

        // (b) BFS from every `store_node`'s successors:
        // - must not reach any `other_exit` (no NULL / other exit after store)
        // - must not modify/release `base` or overwrite `place` after store.
        let mut after_visited = BTreeSet::new();
        let mut after_queue = VecDeque::new();
        for &s in &store_nodes {
            if let Some(node) = cfg.nodes.get(s) {
                for &next in &node.successors {
                    if after_visited.insert(next) {
                        after_queue.push_back(next);
                    }
                }
            }
        }
        while let Some(curr) = after_queue.pop_front() {
            if other_exits.contains(&curr) {
                null_exit_reachable_from_store = true;
            }
            if let Some(node) = cfg.nodes.get(curr) {
                if modifies_var_or_place(&node.instruction, base, place) {
                    store_on_all_result_paths = false;
                }
                for &next in &node.successors {
                    if after_visited.insert(next) {
                        after_queue.push_back(next);
                    }
                }
            }
        }
    }

    (store_on_all_result_paths, null_exit_reachable_from_store)
}

/// The W4 summary gate's question (relaxing rule 74aa ONLY while [`infer`]
/// validates a candidate helper body): whether `cfg`'s untracked member stores
/// satisfy all helper adoption premises.
pub(crate) fn summary_admits(
    cfg: &LegacyCfg,
    parameter_names: &[Option<String>],
    observations: &[ExitObservation],
    contract: &ResourceFunctionContract,
) -> bool {
    DERIVING.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(state) = guard.as_mut() else {
            return false;
        };

        let has_untracked_store = !cfg.untracked_member_stores.is_empty();
        let result_owned = matches!(contract.result, ResourceReturnMode::Owned { .. })
            && observations
                .iter()
                .any(|obs| matches!(obs.returned, ReturnedValue::Site { .. }));

        // Map parameter name -> index.
        let param_indices: BTreeMap<&str, usize> = parameter_names
            .iter()
            .enumerate()
            .filter_map(|(idx, name)| name.as_deref().map(|n| (n, idx)))
            .collect();

        let mut common_base: Option<&str> = None;
        let mut seen_fields = BTreeSet::new();
        let mut seen_params = BTreeSet::new();
        let mut adoptions = Vec::new();
        let mut places = Vec::new();
        let mut all_stores_ok = has_untracked_store;

        for (place, value_name) in &cfg.untracked_member_stores {
            let (Some(owner), Some(field)) = (
                crate::aggregate_store::place_owner(place),
                crate::aggregate_store::place_field(place),
            ) else {
                all_stores_ok = false;
                break;
            };
            match common_base {
                None => common_base = Some(owner),
                Some(b) if b != owner => {
                    all_stores_ok = false;
                    break;
                }
                Some(_) => {}
            }
            let Some(&param_idx) = param_indices.get(value_name.as_str()) else {
                all_stores_ok = false;
                break;
            };
            if contract.parameters.get(param_idx) != Some(&ResourceParameterMode::Borrowed) {
                all_stores_ok = false;
                break;
            }
            if !seen_fields.insert(field) || !seen_params.insert(param_idx) {
                all_stores_ok = false;
                break;
            }
            if !unrebound_in_tokens(&state.body_texts, value_name)
                || cfg_writes_var(cfg, value_name)
            {
                all_stores_ok = false;
                break;
            }
            adoptions.push(HelperAdoptionMember {
                parameter: param_idx,
                field: field.to_owned(),
            });
            places.push(place.as_str());
        }

        let (store_on_all_result_paths, null_exit_reachable_from_store) =
            if all_stores_ok && let Some(base) = common_base {
                check_cfg_paths(cfg, base, &places)
            } else {
                (false, true)
            };

        if decide_body(
            has_untracked_store,
            all_stores_ok,
            store_on_all_result_paths,
            null_exit_reachable_from_store,
            result_owned,
        ) == BodyDecision::PublishAdoption
        {
            adoptions.sort();
            state.adoptions = Some(adoptions);
            true
        } else {
            false
        }
    })
}

/// Derive a validated [`HelperAdoptionContract`] for `name`, withheld from the
/// plain function map. Returns `None` unless every soundness premise holds.
pub(crate) fn infer(
    tokens: &[Token],
    name: &str,
    environment: &ResourceContracts,
    validate: impl Fn(&[Token], &str, &ResourceContracts) -> Option<ResourceFunctionContract>,
) -> Option<HelperAdoptionContract> {
    let (body_start, _) = find_function_body(tokens, name)?;
    let body_end = matching(tokens, body_start, "{", "}")?;
    let body_texts = tokens[body_start + 1..body_end]
        .iter()
        .map(|tok| tok.text.clone())
        .collect::<Vec<_>>();

    DERIVING.with(|cell| {
        *cell.borrow_mut() = Some(DerivingState {
            body_texts,
            adoptions: None,
        });
    });
    let contract = validate(tokens, name, environment);
    let adoptions = DERIVING.with(|cell| cell.borrow_mut().take().and_then(|s| s.adoptions));

    let (contract, adoptions) = (contract?, adoptions?);
    let summary = HelperAdoptionContract {
        contract,
        adoptions,
    };
    summary.owned_reading()?;
    Some(summary)
}

#[cfg(test)]
#[path = "../tests/unit/helper_adoption.rs"]
mod tests;
