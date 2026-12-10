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

//! Card **R135-2** (gateway rule 118): bound-untracked roots (rule 11d) for
//! scalar member stores (`p->field = scalar`) and single-hop borrowed
//! member-address actuals (`&p->field` at a declared `Borrowed` formal).
//!
//! ## Soundness boundary
//!
//! Both positions are strictly custody-neutral when their root satisfies rule
//! 11d's per-path bound-untracked premise (`eligible_root`, `BindingClass::Absent`
//! or `BindingClass::TargetFree`, no rooted place bound, `!state.unmodeled`,
//! and `!state.widened`):
//!
//! 1. **Scalar member store (`p->field = scalar`):** writes only a scalar field
//!    of an untracked object from a scalar-only RHS; alters no tracked custody
//!    site, no pointer binding, and no field link. Pointer-valued member stores
//!    (`p->ptr = x`) are never admitted.
//! 2. **Single-hop borrowed member-address actual (`&p->field`):** passes the
//!    address of a single-hop non-pointer addressable member (`addressable_field`
//!    / Clang non-pointer non-array non-function-pointer type) to a declared
//!    `Borrowed` formal (never `Released`, `Consumed`, `Owned`, `Out`, `Stored`,
//!    `Removed`, or variadic tail), with `root_untracked_only` on the Clang
//!    chain path so tracked roots stay refused there. Multi-hop `&p->a->b` is
//!    never admitted.
//!
//! The Lean model is `QCore.BoundUntrackedStoreAndAddress`; its decision
//! vectors are [`STORE_VECTORS`] and [`ADDRESS_VECTORS`].

use serde_json::Value;

use crate::bound_untracked::{BindingClass, Premise, decide as rule11d_decide, eligible_root};
use crate::indirect_chain_access::AccessChain;
use crate::typed_c_ast::{children, kind};

/// Whether a member store writes a scalar field or a pointer field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreKind {
    Scalar,
    #[cfg_attr(not(test), allow(dead_code))]
    Pointer,
}

/// Whether a call-argument position is a declared `Borrowed` formal or a
/// custody-taking / other position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallPosition {
    Borrowed,
    #[cfg_attr(not(test), allow(dead_code))]
    Custody,
}

/// Shape of an address-of actual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddressShape {
    /// Exactly `&p->field` (one arrow member hop on an addressable non-pointer member).
    SingleHopArrow,
    /// Multi-hop (`&p->a->b`) or any other address expression.
    #[cfg_attr(not(test), allow(dead_code))]
    Other,
}

/// Whether rule 118's strengthened bound-untracked premise holds (rule 11d's
/// `decide` plus explicit `!widened`).
pub(crate) fn premise_holds(
    eligible: bool,
    binding: BindingClass,
    rooted: bool,
    path_refused: bool,
    widened: bool,
) -> bool {
    !widened && rule11d_decide(eligible, binding, rooted, path_refused) == Premise::Holds
}

/// Pure decision for a scalar member store through a bound-untracked root.
/// Mirrors `QCore.BoundUntrackedStoreAndAddress.admitScalarStore`.
pub(crate) fn admit_scalar_store(
    store_kind: StoreKind,
    eligible: bool,
    binding: BindingClass,
    rooted: bool,
    path_refused: bool,
    widened: bool,
) -> bool {
    store_kind == StoreKind::Scalar
        && premise_holds(eligible, binding, rooted, path_refused, widened)
}

/// Pure decision for a `&p->field` actual through a bound-untracked root.
/// Mirrors `QCore.BoundUntrackedStoreAndAddress.admitBorrowedAddress`.
pub(crate) fn admit_borrowed_address(
    position: CallPosition,
    shape: AddressShape,
    eligible: bool,
    binding: BindingClass,
    rooted: bool,
    path_refused: bool,
    widened: bool,
) -> bool {
    position == CallPosition::Borrowed
        && shape == AddressShape::SingleHopArrow
        && premise_holds(eligible, binding, rooted, path_refused, widened)
}

/// Find the unique `ParmVarDecl` / `VarDecl` id of `name` in `function` and
/// apply rule 11d's [`eligible_root`]. Returns `false` if `name` is absent,
/// declared more than once, static/extern, non-pointer, shadowed, or
/// address-taken (`&name`).
pub(crate) fn eligible_root_by_name(function: &Value, name: &str) -> bool {
    let mut found: Option<&str> = None;
    let mut duplicate = false;
    visit(function, &mut |node| {
        if matches!(kind(node), "ParmVarDecl" | "VarDecl") && node["name"].as_str() == Some(name) {
            if found.is_some() {
                duplicate = true;
            } else {
                found = node["id"].as_str();
            }
        }
    });
    if duplicate {
        return false;
    }
    found.is_some_and(|decl| eligible_root(function, name, decl))
}

/// Whether a Clang `&` expression `value` (already checked by `Reader::address`
/// for non-pointer, non-array, non-function-pointer, non-volatile, non-atomic
/// member type) is strictly a single-hop `&p->field` with one dereferenced
/// chain and no intermediate links (`&p->a->b` is refused).
pub(crate) fn is_single_hop_arrow_member_address(value: &Value, chains: &[AccessChain]) -> bool {
    if kind(value) != "UnaryOperator" || value["opcode"].as_str() != Some("&") {
        return false;
    }
    let Some(place) = children(value).first() else {
        return false;
    };
    if kind(place) != "MemberExpr" || place["isArrow"].as_bool() != Some(true) {
        return false;
    }
    let Some(mut base) = children(place).first() else {
        return false;
    };
    while kind(base) == "ImplicitCastExpr"
        && matches!(base["castKind"].as_str(), Some("LValueToRValue" | "NoOp"))
    {
        let Some(inner) = children(base).first() else {
            return false;
        };
        base = inner;
    }
    if kind(base) != "DeclRefExpr" {
        return false;
    }
    matches!(
        chains,
        [chain] if chain.dereferenced_root && chain.links.is_empty()
    )
}

fn visit<'a>(node: &'a Value, f: &mut impl FnMut(&'a Value)) {
    f(node);
    for child in children(node) {
        visit(child, f);
    }
}

/// Decision vectors shared with `proof/QCore/BoundUntrackedStoreAndAddress.lean`
/// (`storeVectors`): store_kind, eligible, binding, rooted, path_refused, widened, admitted.
#[cfg(test)]
pub(crate) const STORE_VECTORS: &[(StoreKind, bool, BindingClass, bool, bool, bool, bool)] = &[
    (
        StoreKind::Scalar,
        true,
        BindingClass::Absent,
        false,
        false,
        false,
        true,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::TargetFree,
        false,
        false,
        false,
        true,
    ),
    (
        StoreKind::Pointer,
        true,
        BindingClass::Absent,
        false,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        false,
        BindingClass::Absent,
        false,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Nullable,
        false,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Tracked,
        false,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Unresolved,
        false,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Absent,
        true,
        false,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Absent,
        false,
        true,
        false,
        false,
    ),
    (
        StoreKind::Scalar,
        true,
        BindingClass::Absent,
        false,
        false,
        true,
        false,
    ),
];

/// Decision vectors shared with `proof/QCore/BoundUntrackedStoreAndAddress.lean`
/// (`addressVectors`): position, shape, eligible, binding, rooted, path_refused, widened, admitted.
#[cfg(test)]
pub(crate) type AddressVector = (
    CallPosition,
    AddressShape,
    bool,
    BindingClass,
    bool,
    bool,
    bool,
    bool,
);

#[cfg(test)]
pub(crate) const ADDRESS_VECTORS: &[AddressVector] = &[
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Absent,
        false,
        false,
        false,
        true,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::TargetFree,
        false,
        false,
        false,
        true,
    ),
    (
        CallPosition::Custody,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Absent,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::Other,
        true,
        BindingClass::Absent,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        false,
        BindingClass::Absent,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Tracked,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Nullable,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Unresolved,
        false,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Absent,
        true,
        false,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Absent,
        false,
        true,
        false,
        false,
    ),
    (
        CallPosition::Borrowed,
        AddressShape::SingleHopArrow,
        true,
        BindingClass::Absent,
        false,
        false,
        true,
        false,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_vectors_match_decision() {
        for &(kind, eligible, binding, rooted, path_refused, widened, expected) in STORE_VECTORS {
            assert_eq!(
                admit_scalar_store(kind, eligible, binding, rooted, path_refused, widened),
                expected,
                "{kind:?} eligible={eligible} binding={binding:?} rooted={rooted} refused={path_refused} widened={widened}"
            );
        }
    }

    #[test]
    fn address_vectors_match_decision() {
        for &(pos, shape, eligible, binding, rooted, path_refused, widened, expected) in
            ADDRESS_VECTORS
        {
            assert_eq!(
                admit_borrowed_address(
                    pos,
                    shape,
                    eligible,
                    binding,
                    rooted,
                    path_refused,
                    widened
                ),
                expected,
                "{pos:?} {shape:?} eligible={eligible} binding={binding:?} rooted={rooted} refused={path_refused} widened={widened}"
            );
        }
    }
}
