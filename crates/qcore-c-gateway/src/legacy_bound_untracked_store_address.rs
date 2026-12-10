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

//! Card **R135-2** (gateway rule 118): flow-side adapter for bound-untracked
//! roots in scalar member stores (`LegacyInstruction::ScalarMemberStore`),
//! multi-hop scalar chains (`chain_statement`), and single-hop borrowed
//! member-address actuals (`ContractCall::aggregate_addresses`).
//!
//! Pure decisions live in [`crate::bound_untracked_store_address`]; this
//! module reads the flow state and lazily settles per-function eligibility
//! from the Clang AST only when a candidate node is present.

use std::collections::BTreeSet;

use crate::bound_untracked::rooted_at;
use crate::bound_untracked_store_address::{
    AddressShape, CallPosition, StoreKind, admit_borrowed_address, admit_scalar_store,
    eligible_root_by_name,
};
use crate::indirect_chain_access::AccessChain;

/// Lazily populate `cfg.bound_untracked_roots` for every root referenced by a
/// `ScalarMemberStore`, a scalar-field `AggregateStore`, a non-consumed
/// `ContractCall::aggregate_reads`, or a `ContractCall::aggregate_addresses`
/// node in `cfg`. Bodies with none of these never consult Clang.
///
/// Eligible root names are stored as `"root"`; eligible scalar-field
/// `AggregateStore` places are additionally stored as `"root->field"` so
/// pointer-field `AggregateStore` nodes on the same root stay refused.
pub(super) fn settle(cfg: &mut super::LegacyCfg, parser: &super::Parser<'_>) {
    let mut candidates = BTreeSet::new();
    let mut scalar_store_places: Vec<(String, String)> = Vec::new();
    for node in &cfg.nodes {
        match &node.instruction {
            super::LegacyInstruction::ScalarMemberStore { base, .. } => {
                candidates.insert(base.clone());
            }
            super::LegacyInstruction::AggregateStore { place } => {
                if let (Some(owner), Some(field)) = (
                    crate::aggregate_store::place_owner(place),
                    crate::aggregate_store::place_field(place),
                ) {
                    let tag = match parser.typed_types.declared_type(owner) {
                        Some(crate::typed_field_access::DeclaredType::RecordPointer(tag)) => {
                            Some(tag.as_str())
                        }
                        _ => parser.store_bases.base_tag(owner, &parser.typed_types),
                    };
                    if tag.is_some_and(|tag| {
                        parser.typed_model.record_definition_is_complete(tag)
                            && parser.typed_model.scalar_field(tag, field)
                    }) {
                        candidates.insert(owner.to_owned());
                        scalar_store_places.push((owner.to_owned(), place.clone()));
                    }
                }
            }
            super::LegacyInstruction::ContractCall {
                aggregate_reads,
                aggregate_consumed,
                aggregate_addresses,
                ..
            } => {
                for owner in aggregate_addresses {
                    candidates.insert(owner.clone());
                }
                for place in aggregate_reads {
                    if !aggregate_consumed.contains(place)
                        && let Some(owner) = crate::aggregate_store::place_owner(place)
                    {
                        candidates.insert(owner.to_owned());
                    }
                }
            }
            _ => {}
        }
    }
    if candidates.is_empty() {
        return;
    }
    let Some(index) = parser.typed_positions_index() else {
        return;
    };
    for name in candidates {
        if eligible_root_by_name(&index.function, &name) {
            cfg.bound_untracked_roots.insert(name);
        }
    }
    for (owner, place) in scalar_store_places {
        if cfg.bound_untracked_roots.contains(&owner) {
            cfg.bound_untracked_roots.insert(place);
        }
    }
}

/// Populate `root_bound_untracked` on dereferenced chains produced by
/// `indirect_chain_access::chain_statement` (`scalar_chains`). Lazily consults
/// Clang only when a chain has a dereferenced root not already covered by
/// `root_never_bound`.
pub(super) fn mark_scalar_chains(parser: &super::Parser<'_>, chains: &mut [AccessChain]) {
    if !chains.iter().any(|chain| {
        chain.dereferenced_root && !chain.root_never_bound && !chain.root_bound_untracked
    }) {
        return;
    }
    let Some(index) = parser.typed_positions_index() else {
        return;
    };
    for chain in chains {
        if chain.dereferenced_root && !chain.root_never_bound && !chain.root_bound_untracked {
            chain.root_bound_untracked = eligible_root_by_name(&index.function, &chain.root);
        }
    }
}

/// Whether `ScalarMemberStore { base, .. }` is admitted under rule 118's
/// bound-untracked premise in `state`.
pub(super) fn scalar_member_store_admitted(
    state: &super::AbstractState,
    base: &str,
    eligible: bool,
) -> bool {
    admit_scalar_store(
        StoreKind::Scalar,
        eligible,
        super::bound_untracked_route::binding_class(state, base),
        state.pointers.keys().any(|place| rooted_at(place, base)),
        state.unmodeled,
        state.widened,
    )
}

/// Whether a `ContractCall::aggregate_addresses` owner (already checked by
/// `aggregate_store::member_address_actuals` to be a single-hop `&owner->field`
/// on a non-pointer addressable member at a declared `Borrowed` formal) is
/// admitted under rule 118's bound-untracked premise in `state`.
pub(super) fn borrowed_member_address_admitted(
    state: &super::AbstractState,
    owner: &str,
    eligible: bool,
) -> bool {
    admit_borrowed_address(
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        eligible,
        super::bound_untracked_route::binding_class(state, owner),
        state.pointers.keys().any(|place| rooted_at(place, owner)),
        state.unmodeled,
        state.widened,
    )
}
