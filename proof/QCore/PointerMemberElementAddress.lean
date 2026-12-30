-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

/-!
# Pointer-member and array-member element address at Borrowed call actuals
(card `W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS`)

The abstract fail-closed decision implemented by
`crates/qcore-c-gateway/src/pointer_member_element_address.rs`
(`admit_pointer_member_element_address`, with decision vectors generated from
`crates/qcore-c-gateway/tests/vectors/pointer_member_element_address.vectors.json`
into `QCore.Vectors.PointerMemberElementAddressVectors`) and wired into
`legacy_call_argument_access.rs`.
-/

namespace QCore.PointerMemberElementAddress

inductive ActualPosition where
  | borrowed
  | variadicDataTail
  | custody
  deriving DecidableEq, Repr

inductive RecordBaseKind where
  | completeStruct
  | union
  | other
  deriving DecidableEq, Repr

inductive MemberKind where
  | pointer
  | array
  | other
  deriving DecidableEq, Repr

inductive IndexKind where
  | pureScalar
  | sideEffecting
  | other
  deriving DecidableEq, Repr

structure PointerMemberElementAddressInput where
  position : ActualPosition
  base : RecordBaseKind
  member : MemberKind
  index : IndexKind
  withheldCallee : Bool
  deriving DecidableEq, Repr

/-- `pointer_member_element_address::admit_pointer_member_element_address`. -/
def admitPointerMemberElementAddress (input : PointerMemberElementAddressInput) : Bool :=
  match input.position, input.base, input.member, input.index, input.withheldCallee with
  | .borrowed, .completeStruct, .pointer, .pureScalar, _ => true
  | .variadicDataTail, .completeStruct, .pointer, .pureScalar, _ => true
  | .borrowed, .completeStruct, .array, .pureScalar, false => true
  | .variadicDataTail, .completeStruct, .array, .pureScalar, false => true
  | _, _, _, _, _ => false

theorem refuses_custody (base : RecordBaseKind) (member : MemberKind)
    (index : IndexKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨.custody, base, member, index, withheld⟩ = false := by
  rfl

theorem refuses_union_base (pos : ActualPosition) (member : MemberKind)
    (index : IndexKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨pos, .union, member, index, withheld⟩ = false := by
  cases pos <;> cases member <;> cases index <;> cases withheld <;> rfl

theorem refuses_other_base (pos : ActualPosition) (member : MemberKind)
    (index : IndexKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨pos, .other, member, index, withheld⟩ = false := by
  cases pos <;> cases member <;> cases index <;> cases withheld <;> rfl

theorem refuses_other_member (pos : ActualPosition) (base : RecordBaseKind)
    (index : IndexKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨pos, base, .other, index, withheld⟩ = false := by
  cases pos <;> cases base <;> cases index <;> cases withheld <;> rfl

theorem refuses_withheld_array_member (pos : ActualPosition) (base : RecordBaseKind)
    (index : IndexKind) :
    admitPointerMemberElementAddress ⟨pos, base, .array, index, true⟩ = false := by
  cases pos <;> cases base <;> cases index <;> rfl

theorem refuses_side_effecting_index (pos : ActualPosition) (base : RecordBaseKind)
    (member : MemberKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨pos, base, member, .sideEffecting, withheld⟩ = false := by
  cases pos <;> cases base <;> cases member <;> cases withheld <;> rfl

theorem refuses_other_index (pos : ActualPosition) (base : RecordBaseKind)
    (member : MemberKind) (withheld : Bool) :
    admitPointerMemberElementAddress ⟨pos, base, member, .other, withheld⟩ = false := by
  cases pos <;> cases base <;> cases member <;> cases withheld <;> rfl

theorem admit_characterization (input : PointerMemberElementAddressInput) :
    admitPointerMemberElementAddress input = true ↔
      (input.position = .borrowed ∨ input.position = .variadicDataTail) ∧
      input.base = .completeStruct ∧
      input.index = .pureScalar ∧
      (input.member = .pointer ∨ (input.member = .array ∧ input.withheldCallee = false)) := by
  cases input with
  | mk pos base member index withheld =>
      cases pos <;> cases base <;> cases member <;> cases index <;> cases withheld <;>
        simp [admitPointerMemberElementAddress]

end QCore.PointerMemberElementAddress
