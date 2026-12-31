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

//! Card **K7-UNION-MEMBER-ADDRESS-ACTUAL**: a union member's interior address
//! `&P->member` handed to a `Borrowed` formal of a contracted or `Safe`
//! same-unit callee (e.g. `LZ4_prepareTable(&ctx->internal_donotuse, …)` in
//! `LZ4_resetStream_fast` and `LZ4HC_init_internal(&state->internal_donotuse, …)`
//! in `LZ4_createHC`).
//!
//! By C11 6.7.2.1p16, a pointer to a union object points to each of its
//! members, so `&P->member` has the same address as `P`. The admission
//! requires all six premises in [`UnionMemberAddressFacts`]:
//!
//! 1. **Borrowed formal** (`borrowed_formal`): the actual sits at a `Borrowed`
//!    formal of a callee with a contract or `Safe` same-unit summary in force
//!    (never releasing, consuming, owned, out, stored, removed, beyond-arity,
//!    or uncontracted).
//! 2. **Uncast arrow address** (`uncast_union_arrow_address`): the actual is
//!    `&P->member` (modulo parentheses and Clang's implicit `NoOp` or
//!    `T * -> [const] void *` conversion), with no explicit `CStyleCastExpr`,
//!    and `P` is a `VarDecl` or `ParmVarDecl`. Cast spellings such as
//!    `&((LZ4_streamHC_t *)p)->internal_donotuse` (`LZ4_compressHC2_*`) and
//!    `(void *)&ctx->internal_donotuse` stay refused.
//! 3. **Complete non-volatile union** (`complete_non_volatile_union`): `member`
//!    is a non-bit-field member of a complete `union`
//!    ([`MemberStorage::Union`]), and neither the base pointer nor the member
//!    carries `volatile` or `_Atomic`.
//! 4. **Addressable member type** (`addressable_member_type`): `member`'s
//!    Clang type is not a pointer (`*`), array (`[`), or function type
//!    (`(*` / `)(`), admitting struct arms (including anonymous typedef
//!    structs like `LZ4_stream_t_internal`) and scalar arms.
//! 5. **Rule 10w punning check** (`not_punned`): the enclosing function does
//!    not store through, increment/decrement, or take the address of another
//!    member of the same union, nor write or address a whole object of the
//!    union's type ([`crate::union_bitfield::punned`]).
//! 6. **Custody-free sibling arms** (`siblings_custody_free`): every sibling
//!    arm of the union (every member other than `member`) is custody-free
//!    (transitively scalar, enumeration, or array thereof), so a write through
//!    `&P->member` cannot clobber a pointer/custody sibling arm.
//!
//! The recognised actual carries `P` as both a typed read base
//! (`IndirectScalarAccess`, catching null/UAF on `P`) and a pointer base
//! (`ArgumentReads`, refusing if `P` owns sub-custody).
//!
//! Lean 4 parity: `proof/QCore/UnionMemberAddressActual.lean`, audited by
//! `proof/AuditUnionMemberAddressActual.lean`.

use serde_json::Value;

use crate::typed_access_path::{StatementIndex, qual};
use crate::typed_c_ast::{children, kind};
use crate::union_bitfield::{MemberStorage, punned};

/// The admission decision for a union member address actual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Admit,
    Decline,
}

/// The six premises deciding whether `&P->member` on a union is admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnionMemberAddressFacts {
    /// Actual sits at a `Borrowed` formal of a contracted or `Safe` same-unit
    /// callee.
    pub(crate) borrowed_formal: bool,
    /// Actual is `&P->member` with no explicit cast and `P` a local/parameter.
    pub(crate) uncast_union_arrow_address: bool,
    /// `member` is a non-bit-field member of a complete `union`, and neither
    /// base nor member is `volatile` or `_Atomic`.
    pub(crate) complete_non_volatile_union: bool,
    /// `member` is a non-pointer, non-array, non-function object.
    pub(crate) addressable_member_type: bool,
    /// Rule 10w's union punning check passes (`!union_bitfield::punned`).
    pub(crate) not_punned: bool,
    /// Every sibling arm of the union is custody-free.
    pub(crate) siblings_custody_free: bool,
}

/// The pure decision function mirrored by
/// `QCore.UnionMemberAddressActual.decide`.
pub(crate) const fn decide(facts: UnionMemberAddressFacts) -> Decision {
    if facts.borrowed_formal
        && facts.uncast_union_arrow_address
        && facts.complete_non_volatile_union
        && facts.addressable_member_type
        && facts.not_punned
        && facts.siblings_custody_free
    {
        Decision::Admit
    } else {
        Decision::Decline
    }
}

/// The decision vectors shared with
/// `proof/QCore/UnionMemberAddressActual.lean` (`decisionVectors`).
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(bool, bool, bool, bool, bool, bool, Decision)] = &[
    (true, true, true, true, true, true, Decision::Admit),
    (false, true, true, true, true, true, Decision::Decline),
    (true, false, true, true, true, true, Decision::Decline),
    (true, true, false, true, true, true, Decision::Decline),
    (true, true, true, false, true, true, Decision::Decline),
    (true, true, true, true, false, true, Decision::Decline),
    (true, true, true, true, true, false, Decision::Decline),
];

/// Strip enclosing parentheses and Clang's implicit `NoOp` / `[const] void *`
/// `BitCast` conversions on an argument expression. Explicit casts
/// (`CStyleCastExpr`) are never stripped.
fn strip_outer_implicit_actual(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {
                node = children(node).first()?;
            }
            "ImplicitCastExpr" => match node["castKind"].as_str() {
                Some("NoOp") => {
                    node = children(node).first()?;
                }
                Some("BitCast")
                    if matches!(
                        qual(node).map(str::trim),
                        Some("void *" | "const void *")
                    ) =>
                {
                    node = children(node).first()?;
                }
                _ => return Some(node),
            },
            _ => return Some(node),
        }
    }
}

/// Strip enclosing parentheses only (never casts).
fn strip_parens(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    Some(node)
}

/// Strip enclosing parentheses and `LValueToRValue` / `NoOp` implicit casts on
/// the base of `->`. Explicit casts (`CStyleCastExpr`) are never stripped.
fn strip_arrow_base(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {
                node = children(node).first()?;
            }
            "ImplicitCastExpr"
                if matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp")) =>
            {
                node = children(node).first()?;
            }
            _ => return Some(node),
        }
    }
}

/// Extract the unqualified union pointee spelling from a pointer type string
/// such as `"union LZ4_stream_u *"` or `"const union LZ4_streamHC_u *const"`.
fn union_pointee_type(base_type: &str) -> Option<String> {
    let mut ty = base_type.trim();
    loop {
        let next = ty
            .strip_suffix("const")
            .or_else(|| ty.strip_suffix("restrict"))
            .or_else(|| ty.strip_suffix("__restrict"))
            .map(str::trim_end);
        match next {
            Some(trimmed) if trimmed.len() < ty.len() => ty = trimmed,
            _ => break,
        }
    }
    let pointee = ty.strip_suffix('*')?.trim();
    // Reject multi-level pointers (e.g. `union U **`).
    if pointee.contains('*') {
        return None;
    }
    let pointee = pointee
        .strip_prefix("const ")
        .unwrap_or(pointee)
        .strip_suffix(" const")
        .unwrap_or(pointee)
        .trim();
    (!pointee.is_empty()).then(|| pointee.to_owned())
}

/// Whether `member_type` is an addressable non-pointer, non-array,
/// non-function object type (allowing named and anonymous structs as well as
/// scalars).
fn is_addressable_member_type(member_type: &str) -> bool {
    !member_type.contains('*')
        && !member_type.contains('[')
        && !member_type.contains("(*")
        && !member_type.contains(")(")
        && !member_type.contains("volatile")
        && !member_type.contains("_Atomic")
}

/// Decide whether `actual` (the Clang AST node of a call argument) is an
/// admitted union member address `&P->member` at a `Borrowed` formal,
/// returning the base variable name `P` on admission.
pub(crate) fn extract_union_member_address_base(
    index: &StatementIndex,
    actual: &Value,
    borrowed_formal: bool,
) -> Option<String> {
    if !borrowed_formal {
        return None;
    }
    let addr = strip_outer_implicit_actual(actual)?;
    if kind(addr) != "UnaryOperator" || addr["opcode"].as_str() != Some("&") {
        return None;
    }
    let member_expr = strip_parens(children(addr).first()?)?;
    if kind(member_expr) != "MemberExpr" || member_expr["isArrow"].as_bool() != Some(true) {
        return None;
    }
    let base_expr = children(member_expr).first()?;
    let base_type = qual(base_expr)?;
    let member_type = qual(member_expr)?;
    let base_decl_ref = strip_arrow_base(base_expr)?;
    if kind(base_decl_ref) != "DeclRefExpr" {
        return None;
    }
    let decl_kind = base_decl_ref["referencedDecl"]["kind"].as_str()?;
    if !matches!(decl_kind, "VarDecl" | "ParmVarDecl") {
        return None;
    }
    let base_name = base_decl_ref["referencedDecl"]["name"].as_str()?;
    if base_name.is_empty() {
        return None;
    }
    let field_id = member_expr["referencedMemberDecl"].as_str()?;
    let field = index.fields.get(field_id)?.as_ref()?;
    let storage = index.records.storage(field, field_id);
    let union_id = index.records.union_owner.get(field_id)?;
    let union_type = union_pointee_type(base_type)?;

    let complete_non_volatile_union = storage == MemberStorage::Union
        && !base_type.contains("volatile")
        && !base_type.contains("_Atomic")
        && !member_type.contains("volatile")
        && !member_type.contains("_Atomic");
    let addressable_member_type = is_addressable_member_type(member_type);
    let not_punned = !punned(
        &index.function,
        &index.records,
        union_id,
        field_id,
        &union_type,
    );
    let siblings_custody_free = index.records.siblings_custody_free(union_id, field_id);

    let facts = UnionMemberAddressFacts {
        borrowed_formal,
        uncast_union_arrow_address: true,
        complete_non_volatile_union,
        addressable_member_type,
        not_punned,
        siblings_custody_free,
    };
    (decide(facts) == Decision::Admit).then(|| base_name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_hold() {
        for &(bf, ua, cnv, amt, np, scf, expected) in DECISION_VECTORS {
            let got = decide(UnionMemberAddressFacts {
                borrowed_formal: bf,
                uncast_union_arrow_address: ua,
                complete_non_volatile_union: cnv,
                addressable_member_type: amt,
                not_punned: np,
                siblings_custody_free: scf,
            });
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn exhaustive_decision_table_matches_conjunction() {
        let mut admitted = 0usize;
        for bits in 0u8..64 {
            let facts = UnionMemberAddressFacts {
                borrowed_formal: (bits & 1) != 0,
                uncast_union_arrow_address: (bits & 2) != 0,
                complete_non_volatile_union: (bits & 4) != 0,
                addressable_member_type: (bits & 8) != 0,
                not_punned: (bits & 16) != 0,
                siblings_custody_free: (bits & 32) != 0,
            };
            let got = decide(facts);
            if bits == 63 {
                assert_eq!(got, Decision::Admit);
                admitted += 1;
            } else {
                assert_eq!(got, Decision::Decline);
            }
        }
        assert_eq!(admitted, 1);
    }

    #[test]
    fn union_pointee_type_strips_pointer_and_const_qualifiers() {
        assert_eq!(
            union_pointee_type("union LZ4_stream_u *").as_deref(),
            Some("union LZ4_stream_u")
        );
        assert_eq!(
            union_pointee_type("union LZ4_streamHC_u *const").as_deref(),
            Some("union LZ4_streamHC_u")
        );
        assert_eq!(
            union_pointee_type("const union LZ4_stream_u *").as_deref(),
            Some("union LZ4_stream_u")
        );
        assert_eq!(union_pointee_type("union LZ4_stream_u **"), None);
        assert_eq!(union_pointee_type("union LZ4_stream_u"), None);
    }

    #[test]
    fn addressable_member_type_admits_named_and_anonymous_structs_and_refuses_pointers_arrays_functions()
     {
        assert!(is_addressable_member_type("struct LZ4_stream_t_internal"));
        assert!(is_addressable_member_type(
            "struct (unnamed struct at test.c:1:9)"
        ));
        assert!(is_addressable_member_type("long long"));
        assert!(!is_addressable_member_type("char *"));
        assert!(!is_addressable_member_type("unsigned long long[16]"));
        assert!(!is_addressable_member_type("void (*)(int)"));
        assert!(!is_addressable_member_type("volatile int"));
        assert!(!is_addressable_member_type("_Atomic int"));
    }
}
