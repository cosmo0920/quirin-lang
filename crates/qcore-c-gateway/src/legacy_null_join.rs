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

//! Card **UNTRACKED-BASE-NULL-JOIN-DISCHARGE** (gateway rule 83): a binding
//! that is the null constant on some reaching path is never rule 14n's
//! premised alias.
//!
//! Rule 14n reads a target-free, `unknown`, possibly-null identity binding
//! non-null at a dereference under the named premise
//! `null-deref:F:LINE:VAR`, and never premises a *known* binding: the null
//! constant (`p = 0`, lowered to `Clear`: no target, known, possibly null)
//! refuses, so `const struct s *p = 0; return p->n + 1;` is `Unknown`
//! (`unknown_alias:p`). The pointer join forgets that knowledge. Where one
//! path binds `p` to the null constant and the other leaves it unbound (a
//! copy of an unbound formal takes rule 62's custody-free arm) or binds it to
//! a pointer read, [`super::AbstractState::join`] makes the joined binding
//! `unknown` and possibly null, which is exactly the premised shape. So
//! `const struct s *p = 0; if (f) p = f; return p->n + 1;` was `Safe` under
//! a premise the function's own null constant refutes on one path.
//!
//! This module keeps that knowledge beside the bindings, in
//! [`super::AbstractState::null_on_path`]: the names that may hold a
//! definitely-null binding on some path reaching this point.
//!
//! * **Join** ([`join`]): the union of both sides' sets, plus every name
//!   either side binds definitely null, restricted to names the joined state
//!   still binds.
//! * **Transfer** ([`transfer`]): a rebinding of a name removes it (the new
//!   value is the statement's own: an acquisition, a call result, a pointer
//!   read, a copy, the null constant again); a copy of a name in the set
//!   carries it to the destination.
//! * **Reading** ([`refuses_premise`]): rule 14n's premise refuses a name in
//!   the set, so the base and chain obligations refuse it (`unknown_alias`),
//!   as they refuse the definitely-null binding itself.
//!
//! Nothing else reads the set. A binding no reaching path held as the null
//! constant, a null test's non-null arm (its binding is not possibly null,
//! so it needs no premise), every tracked binding and every reading other
//! than the premise decide exactly as before, so the change only refuses
//! more (`QCore.NullJoinDischarge`).

use std::collections::{BTreeMap, BTreeSet};

use super::{
    AbstractPointer, AbstractState, Derivation, LegacyInstruction, LegacyNodeId, ValueGuardKey,
};

/// The null constant's binding: no target, known, possibly null. The shape
/// [`super::Derivation::join`] already calls definitely null.
/// `QCore.NullJoinDischarge.definitelyNull`.
pub(super) fn definitely_null(pointer: &AbstractPointer) -> bool {
    pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null
}

/// Whether `name` is a plain identifier (not a member or dereference place).
fn plain_name(name: &str) -> bool {
    crate::may_alias::place_root(name) == Some(name)
}

/// A target-free identity binding already proved non-null.
fn proved_nonnull_target_free(pointer: &AbstractPointer) -> bool {
    pointer.targets.is_empty()
        && pointer.unknown
        && !pointer.may_be_null
        && pointer.derivation.is_identity()
}

/// Whether `guard` is known null on `side` (either via a null guard on an
/// unbound name or via a definitely-null binding).
fn guard_null_on_side(side: &AbstractState, guard: &str) -> bool {
    side.guarded_null.contains(guard) || side.pointers.get(guard).is_some_and(definitely_null)
}

/// Card **NULL-JOIN-CORRELATED-GUARD**: whether `guard != NULL ==> var != NULL`
/// holds on `side` (`QCore.NullJoinCorrelatedGuard.holdsOnSide`).
fn correlation_holds_on_side(side: &AbstractState, var: &str, guard: &str) -> bool {
    if side
        .null_correlated
        .contains(&(var.to_owned(), guard.to_owned()))
    {
        return true;
    }
    match side.pointers.get(var) {
        Some(pointer) if proved_nonnull_target_free(pointer) => true,
        Some(pointer) if definitely_null(pointer) => guard_null_on_side(side, guard),
        _ => false,
    }
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: whether `pointer` is a
/// target-free, unknown loaded pointer (identity or `Derived(Borrowed)`) that
/// rule 14n / rule 120a may premise when not `null_on_path`.
fn loaded_target_free(pointer: &AbstractPointer) -> bool {
    pointer.targets.is_empty()
        && pointer.unknown
        && (pointer.derivation.is_identity()
            || matches!(
                pointer.derivation,
                Derivation::Derived {
                    extent: qcore_schemas::contract::DerivedExtent::Borrowed,
                    ..
                }
            ))
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: whether `guard` is known to be
/// false on `side` (either directly in `negated_value_guards`, or because
/// `active_value_guards` asserts the same `(base, field)` equals a distinct
/// integer literal).
fn value_guard_false_on_side(side: &AbstractState, guard: &ValueGuardKey) -> bool {
    if side.negated_value_guards.contains(guard) {
        return true;
    }
    if let Some(k) = guard.int_value() {
        return side.active_value_guards.iter().any(|other| {
            other.base == guard.base
                && other.field == guard.field
                && other.int_value().is_some_and(|ok| ok != k)
        });
    }
    false
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: whether `guard ==> var` was not
/// left at a `definitely_null` constant holds on `side`.
fn value_guard_correlation_holds_on_side(
    side: &AbstractState,
    var: &str,
    guard: &ValueGuardKey,
) -> bool {
    if side
        .value_guard_correlated
        .contains(&(var.to_owned(), guard.clone()))
    {
        return true;
    }
    match side.pointers.get(var) {
        Some(pointer) if proved_nonnull_target_free(pointer) => true,
        Some(pointer) if definitely_null(pointer) => value_guard_false_on_side(side, guard),
        _ => false,
    }
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: conservative check for whether
/// `instruction` may modify `guard.base` or `guard.base->guard.field`.
pub(super) fn instruction_may_write_value_guard(
    instruction: &LegacyInstruction,
    guard: &ValueGuardKey,
) -> bool {
    if super::rebound_names(instruction)
        .iter()
        .any(|name| *name == guard.base)
    {
        return true;
    }
    match instruction {
        LegacyInstruction::Unknown { .. } => true,
        LegacyInstruction::Clear { destination }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::MoveOut { destination, .. }
        | LegacyInstruction::InteriorMoveOut { destination, .. }
        | LegacyInstruction::PointerStep { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
            if destination == &guard.base
                || (guard.field.is_some()
                    && crate::may_alias::place_root(destination) == Some(guard.base.as_str())) =>
        {
            true
        }
        LegacyInstruction::CallbackFormalCall {
            destination,
            argument_names,
            ..
        } if destination.as_deref().is_some_and(|d| {
            d == guard.base
                || (guard.field.is_some()
                    && crate::may_alias::place_root(d) == Some(guard.base.as_str()))
        }) || (guard.field.is_some()
            && argument_names.iter().any(|arg| {
                arg == &guard.base || crate::may_alias::place_root(arg) == Some(guard.base.as_str())
            })) =>
        {
            true
        }
        LegacyInstruction::Release { source } | LegacyInstruction::Escape { source }
            if source == &guard.base =>
        {
            true
        }
        LegacyInstruction::ScalarMemberStore { base, .. }
            if guard.field.is_some() && base == &guard.base =>
        {
            true
        }
        LegacyInstruction::IndirectScalarAccess {
            frame: Some(_),
            bases,
            chains,
            ..
        } if guard.field.is_some() => {
            bases.iter().any(|b| b == &guard.base) || chains.iter().any(|c| c.root == guard.base)
        }
        LegacyInstruction::AggregateStore { place } if guard.field.is_some() => {
            crate::may_alias::place_root(place) == Some(guard.base.as_str())
        }
        LegacyInstruction::PointerStore { store, .. } if guard.field.is_some() => {
            store.root == guard.base || store.owner.as_ref().is_some_and(|c| c.root == guard.base)
        }
        LegacyInstruction::ElementStore { base, .. }
        | LegacyInstruction::ElementRelease { base, .. }
            if guard.field.is_some() && base == &guard.base =>
        {
            true
        }
        LegacyInstruction::ContractCall { arguments, .. } if guard.field.is_some() => {
            arguments.iter().flatten().any(|arg| {
                arg == &guard.base || crate::may_alias::place_root(arg) == Some(guard.base.as_str())
            })
        }
        _ => false,
    }
}

/// The join hook, run after the pointer join: `before` is the receiving side
/// as it was, `incoming` the other side, `state` the joined result.
pub(super) fn join(state: &mut AbstractState, before: &AbstractState, incoming: &AbstractState) {
    let mut names = before
        .null_on_path
        .union(&incoming.null_on_path)
        .cloned()
        .collect::<BTreeSet<_>>();
    for side in [before, incoming] {
        names.extend(
            side.pointers
                .iter()
                .filter(|(_, pointer)| definitely_null(pointer))
                .map(|(name, _)| name.clone()),
        );
    }
    names.retain(|name| state.pointers.contains_key(name));
    state.null_on_path = names;

    if before.null_correlated.is_empty() && incoming.null_correlated.is_empty() {
        state.null_correlated.clear();
    } else {
        let mut correlated = BTreeSet::new();
        for pair in before.null_correlated.union(&incoming.null_correlated) {
            let (var, guard) = pair;
            if correlation_holds_on_side(before, var, guard)
                && correlation_holds_on_side(incoming, var, guard)
            {
                correlated.insert(pair.clone());
            }
        }
        state.null_correlated = correlated;
    }

    // Card K5-LOOP-CARRIED-LOADED-DEREFERENCE: join value-guard facts.
    if before.active_value_guards.is_empty() || incoming.active_value_guards.is_empty() {
        state.active_value_guards.clear();
    } else {
        state.active_value_guards = before
            .active_value_guards
            .intersection(&incoming.active_value_guards)
            .cloned()
            .collect();
    }
    if before.negated_value_guards.is_empty() && incoming.negated_value_guards.is_empty() {
        state.negated_value_guards.clear();
    } else {
        state.negated_value_guards = before
            .negated_value_guards
            .union(&incoming.negated_value_guards)
            .filter(|g| {
                value_guard_false_on_side(before, g) && value_guard_false_on_side(incoming, g)
            })
            .cloned()
            .collect();
    }
    if before.value_guard_correlated.is_empty() && incoming.value_guard_correlated.is_empty() {
        state.value_guard_correlated.clear();
    } else {
        let mut vg_correlated = BTreeSet::new();
        for pair in before
            .value_guard_correlated
            .union(&incoming.value_guard_correlated)
        {
            let (var, guard) = pair;
            if value_guard_correlation_holds_on_side(before, var, guard)
                && value_guard_correlation_holds_on_side(incoming, var, guard)
            {
                vg_correlated.insert(pair.clone());
            }
        }
        state.value_guard_correlated = vg_correlated;
    }
    if before.guard_cleared_null.is_empty() || incoming.guard_cleared_null.is_empty() {
        state.guard_cleared_null.clear();
    } else {
        state.guard_cleared_null = before
            .guard_cleared_null
            .intersection(&incoming.guard_cleared_null)
            .cloned()
            .collect();
    }
}

/// The transfer hook, run after a node's transfer: `before` is the
/// `null_on_path` set on entry to the node, `before_pointers` and
/// `before_correlated` are the entry bindings and correlations, `output` is
/// the node's output state.
pub(super) fn transfer(
    instruction: &LegacyInstruction,
    before: &BTreeSet<String>,
    before_pointers: &BTreeMap<String, AbstractPointer>,
    before_correlated: &BTreeSet<(String, String)>,
    output: &mut AbstractState,
) {
    let mut names = before.clone();
    let mut correlated = before_correlated.clone();
    for name in super::rebound_names(instruction) {
        names.remove(name);
        correlated.retain(|(var, guard)| var != name && guard != name);
    }
    if let LegacyInstruction::Alias {
        destination,
        source,
    } = instruction
    {
        // `rebound_names` keeps plain names only; a copy into a member
        // place rebinds that place too.
        names.remove(destination);
        if before.contains(source) {
            names.insert(destination.clone());
        }
        correlated.retain(|(var, guard)| var != destination && guard != destination);
        if plain_name(destination) && plain_name(source) && destination != source {
            // Card NULL-JOIN-CORRELATED-GUARD: a direct target-free copy
            // `destination = source` establishes `source != NULL ==> destination != NULL`.
            // Requiring `output.pointers.get(destination) == before_pointers.get(source)`
            // excludes refused aliases (e.g. `&destination` taken), where the
            // destination gains a fresh `unknown` binding not matching `source`.
            let source_ptr = before_pointers.get(source);
            let target_free_identity =
                source_ptr.is_none_or(|ptr| ptr.targets.is_empty() && ptr.derivation.is_identity());
            let source_is_null = source_ptr.is_some_and(definitely_null);
            if target_free_identity
                && !source_is_null
                && output.pointers.get(destination) == source_ptr
            {
                correlated.insert((destination.clone(), source.clone()));
            }
            // Transitive copy (`q = p` where `(p, f)` held) carries the
            // correlation to `q`.
            for (var, guard) in before_correlated {
                if var == source && guard != destination {
                    correlated.insert((destination.clone(), guard.clone()));
                }
            }
        }
    }
    names.retain(|name| output.pointers.contains_key(name));
    output.null_on_path = names;
    output.null_correlated = correlated;
}

/// Card **NULL-JOIN-CORRELATED-GUARD**: on the non-null branch of a test of
/// `guard`, narrow every joined target-free `unknown` identity binding
/// correlated with `guard` to non-null (`may_be_null = false`). Never narrows
/// in a widened state, on the null branch, or for tracked/known/derived
/// bindings (`QCore.NullJoinCorrelatedGuard.narrowOnGuard`).
pub(super) fn narrow_correlated(state: &mut AbstractState, guard: &str) {
    if state.widened || state.null_correlated.is_empty() {
        return;
    }
    let vars: Vec<String> = state
        .null_correlated
        .iter()
        .filter(|(_, g)| g == guard)
        .map(|(var, _)| var.clone())
        .collect();
    for var in vars {
        if let Some(pointer) = state.pointers.get_mut(&var)
            && pointer.targets.is_empty()
            && pointer.unknown
            && pointer.may_be_null
            && pointer.derivation.is_identity()
        {
            pointer.may_be_null = false;
        }
    }
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: transfer value-guard facts
/// across `instruction`. Any write to a guard's base/field or to a
/// guard-cleared variable invalidates the correlation and re-inserts the
/// variable into `null_on_path` fail-closed.
pub(super) fn transfer_value_guards(
    instruction: &LegacyInstruction,
    before_active: &BTreeSet<ValueGuardKey>,
    before_negated: &BTreeSet<ValueGuardKey>,
    before_correlated: &BTreeSet<(String, ValueGuardKey)>,
    before_cleared: &BTreeSet<(String, ValueGuardKey)>,
    output: &mut AbstractState,
) {
    if before_active.is_empty()
        && before_negated.is_empty()
        && before_correlated.is_empty()
        && before_cleared.is_empty()
    {
        output.active_value_guards.clear();
        output.negated_value_guards.clear();
        output.value_guard_correlated.clear();
        output.guard_cleared_null.clear();
        return;
    }

    let mut active = before_active.clone();
    let mut negated = before_negated.clone();
    let mut correlated = before_correlated.clone();
    let mut cleared = before_cleared.clone();

    // 1. Invalidate any guard that this instruction may write.
    active.retain(|g| !instruction_may_write_value_guard(instruction, g));
    negated.retain(|g| !instruction_may_write_value_guard(instruction, g));
    correlated.retain(|(_, g)| !instruction_may_write_value_guard(instruction, g));
    let mut invalidated_vars: BTreeSet<String> = BTreeSet::new();
    cleared.retain(|(var, g)| {
        if instruction_may_write_value_guard(instruction, g) {
            invalidated_vars.insert(var.clone());
            false
        } else {
            true
        }
    });

    // 2. Rebinding a variable drops its correlation; if it was guard-cleared,
    //    re-poison `null_on_path` fail-closed so loop bodies that rebind the
    //    local cannot carry the guard-cleared assumption across iterations.
    let mut rebound: BTreeSet<&str> = super::rebound_names(instruction).into_iter().collect();
    if let LegacyInstruction::Alias { destination, .. } = instruction {
        rebound.insert(destination.as_str());
    }
    let mut invalidated_cleared: BTreeSet<String> = BTreeSet::new();
    for &name in &rebound {
        if cleared.iter().any(|(v, _)| v.as_str() == name) {
            invalidated_cleared.insert(name.to_owned());
            invalidated_vars.insert(name.to_owned());
        }
        cleared.retain(|(v, _)| v.as_str() != name);
        correlated.retain(|(v, _)| v.as_str() != name);
    }

    for var in invalidated_vars {
        if output.pointers.contains_key(&var) {
            output.null_on_path.insert(var);
        }
    }

    // 3. Establish correlation when a target-free loaded pointer is bound under
    //    an active value guard (and was not just invalidated from `cleared`).
    if !active.is_empty()
        && let LegacyInstruction::IndirectScalarAccess {
            destination: Some(dest),
            borrowed_destination: true,
            ..
        } = instruction
        && plain_name(dest)
        && !invalidated_cleared.contains(dest.as_str())
        && output.pointers.get(dest).is_some_and(loaded_target_free)
    {
        for g in &active {
            correlated.insert((dest.clone(), g.clone()));
        }
    }

    // 4. Carry correlation across direct copies `destination = source`.
    if let LegacyInstruction::Alias {
        destination,
        source,
    } = instruction
        && plain_name(destination)
        && plain_name(source)
        && destination != source
        && !invalidated_cleared.contains(destination.as_str())
        && !output.null_on_path.contains(destination)
    {
        for (var, g) in before_correlated {
            if var == source && !instruction_may_write_value_guard(instruction, g) {
                correlated.insert((destination.clone(), g.clone()));
            }
        }
    }

    cleared.retain(|(var, _)| output.pointers.contains_key(var));
    output.active_value_guards = active;
    output.negated_value_guards = negated;
    output.value_guard_correlated = correlated;
    output.guard_cleared_null = cleared;
}

/// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: refine value-guard facts along
/// `edge` leaving `node_id`. On the edge where `guard` holds, any correlated
/// target-free loaded binding has its `null_on_path` cleared (recorded in
/// `guard_cleared_null` so any later write to `guard` or the variable restores
/// `null_on_path` fail-closed). Never clears in a widened state or for tracked
/// bindings.
pub(crate) fn refine_value_guard_edge(
    node_id: LegacyNodeId,
    edge: usize,
    value_guard_branches: &BTreeMap<LegacyNodeId, (ValueGuardKey, bool)>,
    state: &mut AbstractState,
) -> bool {
    let Some((guard, true_is_eq)) = value_guard_branches.get(&node_id) else {
        return true;
    };
    let holds = (edge == 0 && *true_is_eq) || (edge == 1 && !*true_is_eq);
    if holds {
        if !state.widened && value_guard_false_on_side(state, guard) {
            return false;
        }
        state.negated_value_guards.remove(guard);
        state.active_value_guards.insert(guard.clone());
        if !state.widened && !state.value_guard_correlated.is_empty() {
            let vars: Vec<String> = state
                .value_guard_correlated
                .iter()
                .filter(|(_, g)| g == guard)
                .map(|(var, _)| var.clone())
                .collect();
            for var in vars {
                if state.pointers.get(&var).is_some_and(loaded_target_free)
                    && state.null_on_path.remove(&var)
                {
                    state.guard_cleared_null.insert((var, guard.clone()));
                }
            }
        }
    } else {
        if !state.widened && state.active_value_guards.contains(guard) {
            return false;
        }
        state.active_value_guards.remove(guard);
        state.negated_value_guards.insert(guard.clone());
    }
    true
}

/// Whether rule 14n's premise must refuse `base` here: some reaching path
/// held it as the null constant. `QCore.NullJoinDischarge.refusesPremise`.
pub(crate) fn refuses_premise(state: &AbstractState, base: &str) -> bool {
    state.null_on_path.contains(base)
}

#[cfg(test)]
#[path = "../tests/unit/legacy_null_join.rs"]
mod tests;
