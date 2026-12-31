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

//! Card **CG11-POINTER-VALUED-STORES** (gateway rule 10v): the flow decision
//! of one admitted pointer store, the `PointerStore` arm of
//! [`super::transfer`]. The classification and the decision table are
//! [`crate::pointer_store`]; the Lean model is `QCore.PointerStore`.
//!
//! Every premise is decided on the state at the node. When one fails the node
//! is exactly its **fallback**, the gate's own refusal, byte for byte (the
//! refusal, its write frame and the refused hand-on rule), so a store that
//! stays refused behaves as it did before this card.
//!
//! 1. **The owner.** The destination's chain resolves
//!    ([`crate::indirect_chain_access::chain_owner`]) with its root *and* the
//!    object the member lives in both untracked. A tracked owner may hold an
//!    owning field (only O04-B08's field-link store rewrites one), and a
//!    tracked root's untracked child is not a caller's object the premise
//!    speaks of: both refuse. A member of a never-bound record object of this
//!    frame, selected with `.` only, carries no chain and is untracked by the
//!    reader's premise.
//! 2. **The value.** A name of function-pointer type must be bound to no
//!    identity on any reaching path (no binding, or a known target-free one).
//! 3. **The old value.** No binding of a place rooted at the destination's
//!    root carries a target or is unknown: the projection holds nothing about
//!    the member's old value that the store could drop.
//! 4. **The store.** The access (the destination's per-hop obligations, and an
//!    address value's) is applied by the ordinary transfer, then every binding
//!    of a place rooted at the root is forgotten: its fact no longer describes
//!    the object. No status, marker, field link or containment changes.

use std::collections::BTreeSet;

use crate::indirect_chain_access::{AccessChain, Owner, chain_owner};
use crate::pointer_store::{Decision, OwnerClass, PointerStore, ValueClass, decide};

/// Card CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT (rule 72): the owner class of a
/// rule-72 slot, its root and final object read under rule 14n's named
/// premise exactly where the slot's own chain obligation is.
fn owned_out_owner_class(
    function: &str,
    line: usize,
    state: &super::AbstractState,
    store: &PointerStore,
) -> OwnerClass {
    let Some(chain) = &store.owner else {
        return OwnerClass::Unresolved;
    };
    let root = AccessChain {
        links: Vec::new(),
        ..chain.clone()
    };
    let read = |chain: &AccessChain| {
        super::null_premise_route::chain_owner_premised(function, line, state, chain)
    };
    match (read(&root), read(chain)) {
        (Ok(Owner::Untracked), Ok(Owner::Untracked)) => OwnerClass::Untracked,
        (Ok(_), Ok(_)) => OwnerClass::Tracked,
        _ => OwnerClass::Unresolved,
    }
}

/// The owner class of the destination (`QCore.PointerStore.ownerClass`).
fn owner_class(state: &super::AbstractState, store: &PointerStore) -> OwnerClass {
    let Some(chain) = &store.owner else {
        return OwnerClass::Untracked;
    };
    let root = AccessChain {
        links: Vec::new(),
        ..chain.clone()
    };
    match (chain_owner(state, &root), chain_owner(state, chain)) {
        (Ok(Owner::Untracked), Ok(Owner::Untracked)) => OwnerClass::Untracked,
        (Ok(_), Ok(_)) => OwnerClass::Tracked,
        _ => OwnerClass::Unresolved,
    }
}

/// Whether `place` is a place (not the plain name) rooted at `root`.
pub(super) fn rooted_at(place: &str, root: &str) -> bool {
    if place == root {
        return false;
    }
    if crate::may_alias::place_root(place) == Some(root) {
        return true;
    }
    let trimmed = place.trim_start_matches(['*', '(', '&', ' ']);
    let prefixed = trimmed.len() != place.len();
    trimmed.strip_prefix(root).is_some_and(|rest| {
        rest.starts_with("->")
            || rest.starts_with('.')
            || rest.starts_with('[')
            || (prefixed && (rest.is_empty() || rest.starts_with(')')))
    })
}

/// The class a stored value was classified with (the classifier admits only
/// neutral ones).
fn value_class(code: &str) -> ValueClass {
    match code {
        "null" => ValueClass::Null,
        "string" => ValueClass::StringLiteral,
        "function" => ValueClass::Function,
        "function-pointer-name" => ValueClass::FunctionPointerName,
        "self-address" => ValueClass::SelfAddress,
        "interior-address" => ValueClass::InteriorAddress,
        crate::member_store_retention::RETAINED => ValueClass::RetainedFormal,
        crate::owned_out_member::OWNED_OUT => ValueClass::OwnedOut,
        // Card K3-POINTER-VALUED-STORES (rule 10v amended).
        "same-object-derived" => ValueClass::SameObjectDerived,
        // Card K3-SELF-OR-LITERAL-ERRMSG-STORE (rule 10v amended).
        "self-or-neutral" => ValueClass::SelfOrNeutral,
        // Card K3-STATIC-RESULT-POINTER-STORES (rule 10v amended).
        "static-result-call" => ValueClass::StaticResultCall,
        _ => ValueClass::Other,
    }
}

pub(super) fn transfer(
    function: &str,
    node: &super::LegacyCfgNode,
    state: super::AbstractState,
    caller_sites: &BTreeSet<usize>,
    diagnostics: &mut BTreeSet<super::LegacyDiagnostic>,
    base: &dyn Fn(
        &super::LegacyCfgNode,
        super::AbstractState,
        &mut BTreeSet<super::LegacyDiagnostic>,
    ) -> super::AbstractState,
) -> super::AbstractState {
    let super::LegacyInstruction::PointerStore {
        store,
        access,
        fallback,
    } = &node.instruction
    else {
        return base(node, state, diagnostics);
    };
    // Card CG10-OWNED-OUT-MEMBER-TRACKED-OWNER (rule 72 extended): a plain
    // heap out slot delivered into a direct member `R->m` of a frame-allocated
    // owner `R` links the fresh site into `state.field_links[(owner, m)]`
    // (O04-B08). Any unresolved, nullable, aliased, ambiguous, caller-owned,
    // released, or unknown-prior-slot state refuses fail-closed via `fallback`
    // (with any prior `IndirectScalarAccess` catching UAF on a released `R`).
    if store.value == crate::owned_out_member::OWNED_OUT
        && let Some(delivery) = &store.tracked_out
    {
        use crate::owned_out_member::{
            SlotContractKind, TrackedDecision, TrackedOwnerStatus, decide_tracked_delivery,
        };
        let resolved = super::resolved_aggregate_owner(&state, &store.root, caller_sites);
        let owner_status = if resolved.is_some() {
            TrackedOwnerStatus::LiveFrame
        } else if let Some(pointer) = state.pointers.get(&store.root) {
            if pointer.unknown || !pointer.derivation.is_identity() || pointer.targets.is_empty() {
                TrackedOwnerStatus::Unresolved
            } else if pointer.targets.len() > 1 {
                TrackedOwnerStatus::Ambiguous
            } else if pointer.may_be_null {
                TrackedOwnerStatus::Nullable
            } else {
                let site = *pointer.targets.first().expect("single target");
                if caller_sites.contains(&site) {
                    TrackedOwnerStatus::Caller
                } else if state.nullable_sites.contains(&site) {
                    TrackedOwnerStatus::Nullable
                } else if state
                    .resources
                    .get(&site)
                    .is_some_and(|&status| status & super::RELEASED != 0)
                {
                    TrackedOwnerStatus::Released
                } else {
                    TrackedOwnerStatus::Unresolved
                }
            }
        } else {
            TrackedOwnerStatus::Unresolved
        };
        let prior_unmodeled = state.pointers.get(&store.place).is_some_and(|pointer| {
            pointer.unknown
                || !pointer.derivation.is_identity()
                || pointer.targets.iter().any(|site| {
                    caller_sites.contains(site) || state.unresolved_effect_sites.contains(site)
                })
        });
        let tracked_decision = decide_tracked_delivery(
            SlotContractKind::Plain {
                nullable: delivery.nullable,
            },
            true,
            owner_status,
            prior_unmodeled,
        );
        let (Some(owner_site), TrackedDecision::AdmitLink) = (resolved, tracked_decision) else {
            let flow_decision = if prior_unmodeled {
                Decision::OwnedField
            } else {
                Decision::UnresolvedOwner
            };
            let owner = owned_out_owner_class(function, node.line, &state, store);
            crate::pointer_store::record_flow(function, node.line, store, owner, flow_decision);
            return base(&super::with_instruction(node, fallback), state, diagnostics);
        };
        let mut state = base(&super::with_instruction(node, access), state, diagnostics);
        if super::resolved_aggregate_owner(&state, &store.root, caller_sites) != Some(owner_site) {
            crate::pointer_store::record_flow(
                function,
                node.line,
                store,
                OwnerClass::Unresolved,
                Decision::UnresolvedOwner,
            );
            return base(&super::with_instruction(node, fallback), state, diagnostics);
        }
        crate::pointer_store::record_flow(
            function,
            node.line,
            store,
            OwnerClass::Tracked,
            Decision::Admit,
        );
        super::create_resource(&mut state, &store.place, delivery.site, delivery.nullable);
        state
            .field_links
            .entry(owner_site)
            .or_default()
            .insert(delivery.field.clone(), BTreeSet::from([delivery.site]));
        super::field_link_join_route::stored(&mut state, owner_site, &delivery.field);
        state.null_member_places.remove(&store.place);
        if delivery.nullable {
            state.null_member_places.insert(store.place.clone());
        }
        return state;
    }
    // 2. The value.
    let carries = store.name.as_ref().is_some_and(|name| {
        state
            .pointers
            .get(name)
            .is_some_and(|pointer| !pointer.targets.is_empty() || pointer.unknown)
    });
    // 1. The owner.
    let owner = if store.value == crate::owned_out_member::OWNED_OUT {
        owned_out_owner_class(function, node.line, &state, store)
    } else {
        owner_class(&state, store)
    };
    // Card CG10-MEMBER-STORE-RETAINED-BY (rule 70): a retained formal is
    // decided by rule 70's table; every other value by rule 10v's.
    let mut decision = match value_class(store.value) {
        ValueClass::RetainedFormal => crate::member_store_retention::decide(carries, owner),
        // Card CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT (rule 72): the delivered
        // custody carries no name; the owner alone decides.
        ValueClass::OwnedOut => crate::owned_out_member::decide(owner),
        value => decide(value, carries, owner),
    };
    // 3. The old value.
    if decision == Decision::Admit
        && state.pointers.iter().any(|(place, pointer)| {
            rooted_at(place, &store.root) && (!pointer.targets.is_empty() || pointer.unknown)
        })
    {
        decision = Decision::OwnedField;
    }
    // Card W43-RESULT-ALIAS-CONST-WRITE: a pointer store through a
    // `const_dropped` derived base may modify read-only/const storage
    // (C11 6.7.3p6) and must refuse fail-closed via `fallback` (`Unknown`,
    // never `Safe`).
    if decision == Decision::Admit
        && (super::base_is_const_dropped(&state, &store.root)
            || store.owner.as_ref().is_some_and(|chain| {
                chain.dereferenced_root && super::base_is_const_dropped(&state, &chain.root)
            }))
    {
        decision = Decision::UnresolvedOwner;
    }
    crate::pointer_store::record_flow(function, node.line, store, owner, decision);
    if decision != Decision::Admit {
        return base(&super::with_instruction(node, fallback), state, diagnostics);
    }
    // 4. The store.
    let mut state = base(&super::with_instruction(node, access), state, diagnostics);
    state
        .pointers
        .retain(|place, _| !rooted_at(place, &store.root));
    // Card RECORD-VALUE-NULL-MEMBER-DEREF: record when a member place
    // (e.g. `p->q`) is stored as NULL or possibly-null so subsequent
    // intermediate-link dereferences (`p->q->n`) refuse fail-closed, and clear
    // the place on a non-null overwrite.
    state.null_member_places.remove(&store.place);
    let stored_may_be_null = matches!(
        value_class(store.value),
        ValueClass::Null | ValueClass::StaticResultCall
    ) || store.name.as_ref().is_some_and(|name| {
        state
            .pointers
            .get(name)
            .is_some_and(|pointer| pointer.may_be_null)
    });
    if stored_may_be_null {
        state.null_member_places.insert(store.place.clone());
    }
    state
}

/// Card CG11: what either reading of a pointer store may write (its access's
/// frame, or its fallback refusal's).
pub(super) fn readings(
    instruction: &super::LegacyInstruction,
) -> Option<[&super::LegacyInstruction; 2]> {
    match instruction {
        super::LegacyInstruction::PointerStore {
            access, fallback, ..
        } => Some([access.as_ref(), fallback.as_ref()]),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_pointer_store.rs"]
mod tests;
