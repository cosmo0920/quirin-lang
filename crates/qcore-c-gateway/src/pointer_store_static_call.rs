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

//! Card **K3-STATIC-RESULT-POINTER-STORES** (gateway rule 10v amended): a
//! pointer-valued store `P = callee(args...)` whose right-hand side is a
//! direct call to a contracted callee returning a custody-free / static
//! pointer (`ResourceReturnMode::None`), with every parameter borrowed and no
//! custody-transferring side clauses.
//!
//! ## Motivation
//!
//! Production patterns such as `rd_kafka_sasl_scram_conf_validate` store
//! `EVP_sha1()`, `EVP_sha256()`, or `EVP_sha512()` into nested aggregate
//! pointer members (`rk->rk_conf.sasl.scram_evp = EVP_sha256();`). OpenSSL
//! documents these built-in digest objects as static (non-owned,
//! never-released), and `evp_digest.qv` declares them with
//! `resource_return_none()`.
//!
//! ## Fail-closed boundaries
//!
//! A call RHS is admitted as an identity-free neutral value
//! (`ValueClass::StaticResultCall`) ONLY when:
//!
//! 1. The RHS (under parentheses and pointer-preserving `NoOp`/`BitCast` casts
//!    only) is a direct `CallExpr` to a `FunctionDecl`.
//! 2. `callee` has an active, non-held, non-withdrawn contract in
//!    [`ResourceContracts::contract`].
//! 3. `contract.result == ResourceReturnMode::None` (never `Owned`, `Derived`,
//!    `Reallocated`, `Removed`, or `ArenaOrOwned`).
//! 4. Every parameter mode is [`ResourceParameterMode::Borrowed`] and the
//!    contract carries no container effects, link preconditions, counted-user
//!    clauses, non-heap resource kinds, interior-limited effects, member-slot
//!    outs, pointer-nullness handoffs, event registrations, callback-return
//!    outs, conditional releases, struct-field arena returns, multi-parent
//!    borrows, or `owned_unless` clauses.
//! 5. The call itself classifies cleanly as a `ContractCall` whose borrowed
//!    actuals keep all of their normal liveness and non-null obligations.
//! 6. The destination satisfies all of rule 10v's existing obligations:
//!    untracked owner, no tracked old value rooted at the destination's root,
//!    no `const_dropped` base, and every per-hop chain obligation.
//!
//! The Lean model is `QCore.StaticResultPointerStores`; its decision vectors
//! are this module's [`DECISION_VECTORS`].

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use serde_json::Value;

#[cfg(test)]
use crate::pointer_store::OwnerClass;
use crate::typed_c_ast::{children, kind};

/// Classification of a direct callee's contract for a static-result pointer
/// store (`QCore.StaticResultPointerStores.CallContractKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallContractKind {
    /// Active, non-held, non-withdrawn contract with `ResourceReturnMode::None`,
    /// all `Borrowed` parameters, and no custody-transferring side clauses.
    StaticNone,
    /// `ResourceReturnMode::Owned { .. }`.
    Owned,
    /// `ResourceReturnMode::Derived { .. }`.
    Derived,
    /// `ResourceReturnMode::Reallocated { .. }`.
    Reallocated,
    /// `ResourceReturnMode::Removed { .. }` or `ArenaOrOwned { .. }`.
    OtherReturn,
    /// `ResourceReturnMode::None` but has a non-`Borrowed` parameter (e.g.
    /// `Released`, `Consumed`, `Out`, `Owned`, `Stored`, `Removed`) or a
    /// custody-transferring side clause.
    EffectfulParams,
    /// Uncontracted, held (review/pin/conflict/body-refuted), withdrawn, or
    /// guarded-interface callee.
    UncontractedOrHeld,
}

impl CallContractKind {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::StaticNone => "static-none",
            Self::Owned => "owned",
            Self::Derived => "derived",
            Self::Reallocated => "reallocated",
            Self::OtherReturn => "other-return",
            Self::EffectfulParams => "effectful-params",
            Self::UncontractedOrHeld => "uncontracted-or-held",
        }
    }
}

/// Whether `contract` for `callee` is strictly custody-free:
/// `ResourceReturnMode::None`, every parameter `Borrowed`, and no
/// custody-transferring side clauses on `contract` or `contracts`.
pub(crate) fn contract_is_static_none(
    contract: &ResourceFunctionContract,
    callee: &str,
    contracts: &ResourceContracts,
) -> bool {
    matches!(contract.result, ResourceReturnMode::None)
        && contract
            .parameters
            .iter()
            .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
        && !contract.has_container_effect()
        && contract.parameter_kinds.is_empty()
        && contract.result_kind.is_heap()
        && contract.counted_users.is_empty()
        && contract.link_members.is_empty()
        && contract.interior_limited.is_empty()
        && contract.member_slot_outs.is_empty()
        && contract.ptr_nullness_handoffs.is_empty()
        && contract.event_registrations.is_empty()
        && contract.callback_return_outs.is_empty()
        && contract.conditional_releases.is_empty()
        && contract.struct_field_arena_return.is_none()
        && contract.multi_parent_borrow.is_none()
        && contracts.owned_unless(callee).is_none()
}

/// Classify `callee` against `contracts`. Held, withdrawn, conflicted,
/// pin-mismatched, body-refuted, and guarded-interface callees return `None`
/// from `contracts.contract(callee)` and therefore classify as
/// [`CallContractKind::UncontractedOrHeld`].
pub(crate) fn classify_contract(callee: &str, contracts: &ResourceContracts) -> CallContractKind {
    let Some(contract) = contracts.contract(callee) else {
        return CallContractKind::UncontractedOrHeld;
    };
    match contract.result {
        ResourceReturnMode::Owned { .. } => CallContractKind::Owned,
        ResourceReturnMode::Derived { .. } => CallContractKind::Derived,
        ResourceReturnMode::Reallocated { .. } => CallContractKind::Reallocated,
        ResourceReturnMode::Removed { .. } | ResourceReturnMode::ArenaOrOwned { .. } => {
            CallContractKind::OtherReturn
        }
        ResourceReturnMode::None => {
            if contract_is_static_none(contract, callee, contracts) {
                CallContractKind::StaticNone
            } else {
                CallContractKind::EffectfulParams
            }
        }
    }
}

/// Pure admission predicate mirrored by
/// `QCore.StaticResultPointerStores.admitsStaticResultStore`.
#[cfg(test)]
pub(crate) fn admits_static_result_store(
    call_kind: CallContractKind,
    owner: OwnerClass,
    old_value_tracked: bool,
    const_dropped: bool,
) -> bool {
    call_kind == CallContractKind::StaticNone
        && owner == OwnerClass::Untracked
        && !old_value_tracked
        && !const_dropped
}

/// Peel parentheses and pointer-preserving `NoOp` / `BitCast` casts to a
/// direct `CallExpr` whose callee is a `FunctionDecl`. Returns `(call_node,
/// callee_name)`. Indirect calls through function pointers, non-call
/// expressions, and integer casts return `None`.
pub(crate) fn peel_direct_call(mut node: &Value) -> Option<(&Value, &str)> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(node["castKind"].as_str(), Some("NoOp" | "BitCast")) => {}
            _ => break,
        }
        node = children(node).first()?;
    }
    if kind(node) != "CallExpr" {
        return None;
    }
    let mut callee = children(node).first()?;
    loop {
        match kind(callee) {
            "ParenExpr" => {}
            "ImplicitCastExpr"
                if matches!(
                    callee["castKind"].as_str(),
                    Some("FunctionToPointerDecay" | "NoOp")
                ) => {}
            _ => break,
        }
        callee = children(callee).first()?;
    }
    if kind(callee) != "DeclRefExpr" {
        return None;
    }
    let decl = &callee["referencedDecl"];
    if decl["kind"].as_str() != Some("FunctionDecl") {
        return None;
    }
    let name = decl["name"].as_str()?;
    Some((node, name))
}

/// Decision vectors mechanically bound to
/// `proof/QCore/StaticResultPointerStores.lean` (`decisionVectors`).
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(&str, &str, bool, bool, bool)] = &[
    ("static-none", "untracked", false, false, true),
    ("static-none", "tracked", false, false, false),
    ("static-none", "unresolved", false, false, false),
    ("static-none", "untracked", true, false, false),
    ("static-none", "untracked", false, true, false),
    ("owned", "untracked", false, false, false),
    ("derived", "untracked", false, false, false),
    ("reallocated", "untracked", false, false, false),
    ("other-return", "untracked", false, false, false),
    ("effectful-params", "untracked", false, false, false),
    ("uncontracted-or-held", "untracked", false, false, false),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn call_kind(code: &str) -> CallContractKind {
        [
            CallContractKind::StaticNone,
            CallContractKind::Owned,
            CallContractKind::Derived,
            CallContractKind::Reallocated,
            CallContractKind::OtherReturn,
            CallContractKind::EffectfulParams,
            CallContractKind::UncontractedOrHeld,
        ]
        .into_iter()
        .find(|kind| kind.code() == code)
        .unwrap_or_else(|| panic!("unknown call kind {code}"))
    }

    fn owner(code: &str) -> OwnerClass {
        [
            OwnerClass::Untracked,
            OwnerClass::Tracked,
            OwnerClass::Unresolved,
        ]
        .into_iter()
        .find(|class| class.code() == code)
        .unwrap_or_else(|| panic!("unknown owner {code}"))
    }

    #[test]
    fn decision_vectors_hold() {
        for &(kind_code, owner_code, old_tracked, const_dropped, expected) in DECISION_VECTORS {
            assert_eq!(
                admits_static_result_store(
                    call_kind(kind_code),
                    owner(owner_code),
                    old_tracked,
                    const_dropped,
                ),
                expected,
                "{kind_code} {owner_code} {old_tracked} {const_dropped}"
            );
        }
    }

    #[test]
    fn lean_vectors_match_rust_table() {
        let lean = include_str!("../../../proof/QCore/StaticResultPointerStores.lean");
        let table = lean
            .split(
                "def decisionVectors : List (CallContractKind × OwnerClass × Bool × Bool × Bool) := [",
            )
            .nth(1)
            .expect("decisionVectors in StaticResultPointerStores.lean");
        let table = &table[..table.find("\n]").expect("end of decisionVectors")];
        let lean_code = |name: &str| -> String {
            let name = name.trim().trim_start_matches('.');
            let mut out = String::new();
            for ch in name.chars() {
                if ch.is_ascii_uppercase() {
                    out.push('-');
                    out.push(ch.to_ascii_lowercase());
                } else {
                    out.push(ch);
                }
            }
            out
        };
        let rows = table
            .lines()
            .filter(|line| line.trim_start().starts_with('('))
            .map(|line| {
                let line = line.trim().trim_end_matches(',');
                let line = &line[1..line.len() - 1];
                let fields = line.split(',').map(str::trim).collect::<Vec<_>>();
                (
                    lean_code(fields[0]),
                    lean_code(fields[1]),
                    fields[2] == "true",
                    fields[3] == "true",
                    fields[4] == "true",
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), DECISION_VECTORS.len());
        for (row, vector) in rows.iter().zip(DECISION_VECTORS) {
            assert_eq!(row.0, vector.0);
            assert_eq!(row.1, vector.1);
            assert_eq!(row.2, vector.2);
            assert_eq!(row.3, vector.3);
            assert_eq!(row.4, vector.4);
        }
    }
}
