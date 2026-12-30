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

//! Card **W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS**: pure fail-closed
//! decision for the element address `&p->f[n]` (or `&s.f[n]`) of a
//! pointer-valued or array-valued member at a `Borrowed` or variadic data-tail
//! call actual.
//!
//! ## Soundness boundary
//!
//! 1. **Positions.** Admitted **only** at a declared `Borrowed` parameter or a
//!    declared variadic data tail (`ActualPosition::Borrowed` or
//!    `ActualPosition::VariadicDataTail`). Every custody-taking position
//!    (`Owned`, `Consumed`, `Released`, `Out`, `Stored`, `Removed`),
//!    beyond-declaration without tail, and uncontracted callee
//!    (`ActualPosition::Custody`) stay refused fail-closed.
//! 2. **Base record.** The base must be a single complete non-union `struct`
//!    (`RecordBaseKind::CompleteStruct`). Unions (`RecordBaseKind::Union`) and
//!    incomplete, duplicated, or unreadable bases (`RecordBaseKind::Other`)
//!    stay refused.
//! 3. **Member.** The member `f` must be a non-`volatile`, non-`_Atomic`
//!    pointer-valued member (`MemberKind::Pointer`), or a 1D non-`volatile`,
//!    non-`_Atomic`, non-union array-valued member (`MemberKind::Array`) at a
//!    direct (non-withheld) contract position. Array-valued members at
//!    withheld declarations without descriptor cells remain governed by rule
//!    38a (`withheld_callee = true` refuses `MemberKind::Array`).
//! 4. **Index expression.** The index `n` must be a pure scalar expression
//!    with no memory access, no assignment, no `++`/`--`, and no function call
//!    (`IndexKind::PureScalar`). Bounds/extent are outside the resource
//!    projection (no extent claim is made).
//! 5. **Obligations.** Admitting `&p->f[n]` carries the root's dereference
//!    obligation on `p` (`IndirectScalarAccess`, so a released `p` yields
//!    `UseAfterRelease` -> `Unsafe`) and the member-read obligation on `p->f`
//!    (`ArgumentReads` with `pointer_bases` containing `p` and
//!    `pointer_places` containing `p->f`, refusing if `p` owns tracked
//!    sub-custody or `p->f` is bound).
//!
//! Lean parity: `proof/QCore/PointerMemberElementAddress.lean`
//! (`proof/AuditPointerMemberElementAddress.lean`); decision vectors are
//! single-sourced in
//! `tests/vectors/pointer_member_element_address.vectors.json` (generated
//! Lean: `QCore.Vectors.PointerMemberElementAddressVectors`).

/// Where a call actual sits relative to the callee's resource contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActualPosition {
    /// Declared `resource_borrowed(p)`.
    Borrowed,
    /// Trailing position of a callee declaring `resource_variadic_data_tail()`
    /// or `resource_variadic_borrowed_tail()`.
    VariadicDataTail,
    /// Any custody-taking position (`Owned`, `Consumed`, `Released`, `Out`,
    /// `Stored`, `Removed`), beyond-declaration without tail, or uncontracted.
    Custody,
}

/// Classification of the base record in `&p->f[n]` or `&s.f[n]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordBaseKind {
    /// Single complete non-union `struct` (keyword `struct TAG *` / `struct TAG`,
    /// or agreeing defining struct typedef `A *`).
    CompleteStruct,
    /// A `union` record (refused fail-closed).
    Union,
    /// Incomplete, duplicated, or unreadable base/record (refused fail-closed).
    Other,
}

/// Classification of the member `f` in `&p->f[n]` or `&s.f[n]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind {
    /// Pointer-valued member (non-volatile, non-`_Atomic`).
    Pointer,
    /// 1D non-volatile, non-`_Atomic`, non-union array-valued member.
    Array,
    /// Scalar, union, volatile/`_Atomic`, function-pointer, or unclassified
    /// member (refused fail-closed).
    Other,
}

/// Classification of the index expression `n` in `&p->f[n]` or `&s.f[n]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexKind {
    /// Pure scalar expression with no memory access, no assignment, no
    /// increment/decrement, and no call.
    PureScalar,
    /// Contains a side effect (`++`, `--`, `=`) or a function call.
    SideEffecting,
    /// Empty, non-scalar, or contains an unmodeled memory access.
    Other,
}

/// Input to [`admit_pointer_member_element_address`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerMemberElementAddressInput {
    pub position: ActualPosition,
    pub base: RecordBaseKind,
    pub member: MemberKind,
    pub index: IndexKind,
    /// Whether the callee's contract is a withheld (retaining/cell)
    /// declaration. Array-valued member element addresses at withheld
    /// declarations remain governed by rule 38a.
    pub withheld_callee: bool,
}

/// Pure fail-closed decision for `&p->f[n]` / `&s.f[n]` at a call actual.
#[must_use]
pub const fn admit_pointer_member_element_address(input: PointerMemberElementAddressInput) -> bool {
    matches!(
        input.position,
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail
    ) && matches!(input.base, RecordBaseKind::CompleteStruct)
        && matches!(input.index, IndexKind::PureScalar)
        && match input.member {
            MemberKind::Pointer => true,
            MemberKind::Array => !input.withheld_callee,
            MemberKind::Other => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;

    fn position(name: &str) -> ActualPosition {
        match name {
            "borrowed" => ActualPosition::Borrowed,
            "variadicDataTail" => ActualPosition::VariadicDataTail,
            "custody" => ActualPosition::Custody,
            other => panic!("unknown ActualPosition `{other}`"),
        }
    }

    fn base(name: &str) -> RecordBaseKind {
        match name {
            "completeStruct" => RecordBaseKind::CompleteStruct,
            "union" => RecordBaseKind::Union,
            "other" => RecordBaseKind::Other,
            other => panic!("unknown RecordBaseKind `{other}`"),
        }
    }

    fn member(name: &str) -> MemberKind {
        match name {
            "pointer" => MemberKind::Pointer,
            "array" => MemberKind::Array,
            "other" => MemberKind::Other,
            other => panic!("unknown MemberKind `{other}`"),
        }
    }

    fn index(name: &str) -> IndexKind {
        match name {
            "pureScalar" => IndexKind::PureScalar,
            "sideEffecting" => IndexKind::SideEffecting,
            "other" => IndexKind::Other,
            other => panic!("unknown IndexKind `{other}`"),
        }
    }

    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/pointer_member_element_address.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "pointer_member_element_address",
            |row| {
                admit_pointer_member_element_address(PointerMemberElementAddressInput {
                    position: position(row.str("position")),
                    base: base(row.str("base")),
                    member: member(row.str("member")),
                    index: index(row.str("index")),
                    withheld_callee: row.bool("withheld_callee"),
                })
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 13);
        harness.finish();
    }
}
