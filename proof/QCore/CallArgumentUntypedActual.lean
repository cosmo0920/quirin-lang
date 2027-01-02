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
# Member-address call actuals over chain-readable records (card W44-CALL-ARGUMENT-UNTYPED-ACTUAL)

The abstract rule implemented by
`crates/qcore-c-gateway/src/typed_field_access.rs` (`ChainRecordMembers::non_pointer_fields`,
`TypedAccessModel::chain_addressable_field`),
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`parse_chain` `addressable_non_union`),
and `crates/qcore-c-gateway/src/legacy_call_argument_access.rs` (`member_address`,
`admits_member_address_actual`, `peel_parenthesised_chain_prefixes`,
`chain_call_actual_argument`).

At a `Borrowed` or variadic-tail position of a contracted callee, taking the
address of a clean non-`volatile`, non-`_Atomic` scalar, record/non-pointer
object, or fixed-size 1D scalar/record array member (`&ctx->lock`,
`&ctx->count`, `&s.count`, `&outer->inner->lock`, `&(outer->inner)->lock`) on a
single-definition, non-`union`, chain-readable `struct` (isolating bitfield,
function-pointer, and non-colliding inline-aggregate siblings) is admitted while
preserving the base's dereference obligation and every intermediate pointer
link's obligation, and while strictly keeping:

1. shared `recordComplete` (`record_definition_is_complete`) unchanged;
2. `union` records refused;
3. missing (`definitions = 0`) and two-definition ambiguous (`definitions ≥ 2`)
   records refused;
4. malformed record bodies refused;
5. addresses of bitfields, function-pointer members, inline aggregates,
   anonymous-union arms, `volatile`/`_Atomic` members, pointer/pointer-array
   members, and colliding names refused;
6. every custody-taking position (`released`, `consumed`, `owned`, `out`,
   `stored`, `removed`), beyond-arity position, uncontracted callee, and
   withheld callee refused;
7. freed bases accused as `useAfterRelease` and unchecked nullable bases refused
   as `unknown` fail-closed.
-/

namespace QCore.CallArgumentUntypedActual

/-- Record tag kind: `struct` or `union`. -/
inductive RecordKind where
  | struct_
  | union_
  deriving DecidableEq, Repr

/-- Structural status of a record body as read by the lexical record reader. -/
inductive BodyStatus where
  | complete
  | isolatedSiblings
  | malformed
  deriving DecidableEq, Repr

/-- Summary of a record tag in a translation unit. -/
structure RecordDef where
  kind : RecordKind
  definitions : Nat
  body : BodyStatus
  deriving DecidableEq, Repr

/-- Classification of the addressed member on the enclosing record. -/
inductive MemberKind where
  | scalar
  | recordObject
  | scalarArray
  | recordArray
  | pointer
  | pointerArray
  | bitfield
  | functionPointer
  | inlineAggregate
  | anonymousUnionArm
  | volatileOrAtomic
  | colliding
  | unknown
  deriving DecidableEq, Repr

/-- Parameter position of the call actual in the callee's contract. -/
inductive ActualPosition where
  | borrowed
  | variadicTail
  | released
  | consumed
  | owned
  | out
  | stored
  | removed
  | beyond
  | uncontracted
  deriving DecidableEq, Repr

/-- Abstract liveness/nullability state of the dereferenced base pointer. -/
inductive BaseState where
  | liveNonNull
  | untracked
  | freed
  | nullableUnchecked
  deriving DecidableEq, Repr

/-- Outcome of checking the dereferenced base's obligation. -/
inductive BaseVerdict where
  | ok
  | useAfterRelease
  | unknown
  deriving DecidableEq, Repr

/-- Shared `record_definition_is_complete`: unchanged from prior cards. -/
def recordComplete (r : RecordDef) : Bool :=
  r.kind == .struct_ && r.definitions == 1 && r.body == .complete

/-- Card W44-CHAIN-INCOMPLETE-RECORD: `record_definition_is_chain_readable`. -/
def recordChainReadable (r : RecordDef) : Bool :=
  r.kind == .struct_ && r.definitions == 1 &&
    (r.body == .complete || r.body == .isolatedSiblings)

/-- Whether a member class is a clean non-pointer, non-`volatile`, non-`_Atomic`
addressable sub-object. -/
def isCleanAddressableMember (m : MemberKind) : Bool :=
  match m with
  | .scalar | .recordObject | .scalarArray | .recordArray => true
  | .pointer | .pointerArray | .bitfield | .functionPointer
  | .inlineAggregate | .anonymousUnionArm | .volatileOrAtomic
  | .colliding | .unknown => false

/-- Card W44-CALL-ARGUMENT-UNTYPED-ACTUAL: `TypedAccessModel::chain_addressable_field`. -/
def chainAddressableField (r : RecordDef) (m : MemberKind) : Bool :=
  recordChainReadable r && isCleanAddressableMember m

/-- `Position::admits`: only `Borrowed` or declared variadic data tail. -/
def positionAdmits (p : ActualPosition) : Bool :=
  match p with
  | .borrowed | .variadicTail => true
  | .released | .consumed | .owned | .out | .stored | .removed
  | .beyond | .uncontracted => false

/-- Card W44-CALL-ARGUMENT-UNTYPED-ACTUAL: `admits_member_address_actual`. -/
def admitsMemberAddressActual
    (p : ActualPosition) (withheld : Bool) (r : RecordDef) (m : MemberKind) : Bool :=
  positionAdmits p && !withheld && chainAddressableField r m

/-- Dereference obligation checked on the base pointer of `&base->field` or
`&(a->b)->field`. -/
def baseCheckVerdict (s : BaseState) : BaseVerdict :=
  match s with
  | .liveNonNull | .untracked => .ok
  | .freed => .useAfterRelease
  | .nullableUnchecked => .unknown

/-! ## Soundness and preservation theorems -/

/-- Monotonicity: every complete record is chain-readable. -/
theorem complete_implies_chain_readable (r : RecordDef) :
    recordComplete r = true → recordChainReadable r = true := by
  intro h
  unfold recordComplete at h
  unfold recordChainReadable
  cases hk : r.kind <;> cases hb : r.body <;> simp_all

/-- A single-definition `struct` with isolated bitfield/fp/inline-aggregate
siblings is chain-readable while keeping shared `recordComplete = false`. -/
theorem isolated_siblings_preserves_record_complete (r : RecordDef)
    (hk : r.kind = .struct_) (hd : r.definitions = 1) (hb : r.body = .isolatedSiblings) :
    recordChainReadable r = true ∧ recordComplete r = false := by
  simp [recordChainReadable, recordComplete, hk, hd, hb]

/-- A `union` record never admits a member-address actual. -/
theorem union_refuses_member_address
    (p : ActualPosition) (w : Bool) (r : RecordDef) (m : MemberKind)
    (hu : r.kind = .union_) :
    chainAddressableField r m = false ∧ admitsMemberAddressActual p w r m = false := by
  simp [chainAddressableField, admitsMemberAddressActual, recordChainReadable, hu]

/-- A missing (`definitions = 0`) or ambiguous (`definitions ≥ 2`) record never
admits a member-address actual. -/
theorem ambiguous_refuses_member_address
    (p : ActualPosition) (w : Bool) (r : RecordDef) (m : MemberKind)
    (hneq : r.definitions ≠ 1) :
    chainAddressableField r m = false ∧ admitsMemberAddressActual p w r m = false := by
  simp [chainAddressableField, admitsMemberAddressActual, recordChainReadable, hneq]

/-- A malformed record body never admits a member-address actual. -/
theorem malformed_body_refuses_member_address
    (p : ActualPosition) (w : Bool) (r : RecordDef) (m : MemberKind)
    (hm : r.body = .malformed) :
    chainAddressableField r m = false ∧ admitsMemberAddressActual p w r m = false := by
  simp [chainAddressableField, admitsMemberAddressActual, recordChainReadable, hm]

/-- Taking the address of a bitfield member is always refused. -/
theorem bitfield_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .bitfield = false ∧
    admitsMemberAddressActual p w r .bitfield = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Taking the address of a function-pointer member is always refused. -/
theorem function_pointer_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .functionPointer = false ∧
    admitsMemberAddressActual p w r .functionPointer = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Taking the address of an anonymous-union arm is always refused. -/
theorem anonymous_union_arm_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .anonymousUnionArm = false ∧
    admitsMemberAddressActual p w r .anonymousUnionArm = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Taking the address of an inline-aggregate member is always refused. -/
theorem inline_aggregate_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .inlineAggregate = false ∧
    admitsMemberAddressActual p w r .inlineAggregate = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Taking the address of a `volatile` or `_Atomic` member is always refused. -/
theorem volatile_or_atomic_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .volatileOrAtomic = false ∧
    admitsMemberAddressActual p w r .volatileOrAtomic = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Taking the address of a pointer or pointer-array member is always refused. -/
theorem pointer_and_pointer_array_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    admitsMemberAddressActual p w r .pointer = false ∧
    admitsMemberAddressActual p w r .pointerArray = false := by
  simp [admitsMemberAddressActual, chainAddressableField, isCleanAddressableMember]

/-- Taking the address of a colliding member name is always refused. -/
theorem colliding_member_refused (p : ActualPosition) (w : Bool) (r : RecordDef) :
    chainAddressableField r .colliding = false ∧
    admitsMemberAddressActual p w r .colliding = false := by
  simp [chainAddressableField, admitsMemberAddressActual, isCleanAddressableMember]

/-- Every custody-taking parameter position (`Released`, `Consumed`, `Owned`,
`Out`, `Stored`, `Removed`) strictly refuses member-address admission. -/
theorem custody_positions_refused (w : Bool) (r : RecordDef) (m : MemberKind) :
    admitsMemberAddressActual .released w r m = false ∧
    admitsMemberAddressActual .consumed w r m = false ∧
    admitsMemberAddressActual .owned w r m = false ∧
    admitsMemberAddressActual .out w r m = false ∧
    admitsMemberAddressActual .stored w r m = false ∧
    admitsMemberAddressActual .removed w r m = false := by
  simp [admitsMemberAddressActual, positionAdmits]

/-- Beyond-arity and uncontracted positions strictly refuse admission. -/
theorem beyond_and_uncontracted_refused (w : Bool) (r : RecordDef) (m : MemberKind) :
    admitsMemberAddressActual .beyond w r m = false ∧
    admitsMemberAddressActual .uncontracted w r m = false := by
  simp [admitsMemberAddressActual, positionAdmits]

/-- Withheld callees strictly refuse chain member-address admission. -/
theorem withheld_callee_refused (p : ActualPosition) (r : RecordDef) (m : MemberKind) :
    admitsMemberAddressActual p true r m = false := by
  simp [admitsMemberAddressActual]

/-- A freed base pointer is accused as `useAfterRelease` (never `ok`). -/
theorem freed_base_accused_uaf :
    baseCheckVerdict .freed = .useAfterRelease ∧ baseCheckVerdict .freed ≠ .ok := by
  decide

/-- An unchecked nullable base pointer is refused as `unknown` (never `ok`). -/
theorem nullable_base_refused_unknown :
    baseCheckVerdict .nullableUnchecked = .unknown ∧
    baseCheckVerdict .nullableUnchecked ≠ .ok := by
  decide

/-- Clean scalar, record-object, scalar-array, and record-array members on a
single-definition `struct` with isolated siblings are admitted at both
`Borrowed` and variadic-tail positions (when non-withheld). -/
theorem clean_members_admitted_at_borrowed_and_tail (r : RecordDef)
    (hk : r.kind = .struct_) (hd : r.definitions = 1) (hb : r.body = .isolatedSiblings) :
    admitsMemberAddressActual .borrowed false r .scalar = true ∧
    admitsMemberAddressActual .borrowed false r .recordObject = true ∧
    admitsMemberAddressActual .borrowed false r .scalarArray = true ∧
    admitsMemberAddressActual .borrowed false r .recordArray = true ∧
    admitsMemberAddressActual .variadicTail false r .scalar = true ∧
    admitsMemberAddressActual .variadicTail false r .recordObject = true := by
  simp [admitsMemberAddressActual, positionAdmits, chainAddressableField,
        recordChainReadable, isCleanAddressableMember, hk, hd, hb]

/-! ## Non-vacuity witnesses -/

/-- Positive witness: `mtx_lock(&ctx->lock)` / `observe(&ctx->count)` on a
single-definition struct with isolated siblings admits while keeping
`recordComplete = false`. -/
theorem witness_isolated_siblings_member_address_admitted :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    recordComplete r = false ∧
    recordChainReadable r = true ∧
    admitsMemberAddressActual .borrowed false r .recordObject = true ∧
    admitsMemberAddressActual .borrowed false r .scalar = true ∧
    admitsMemberAddressActual .variadicTail false r .recordObject = true := by
  decide

/-- Negative witness: `x_free(&ctx->lock)` at a `Released` custody position refuses. -/
theorem witness_custody_release_refused :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    admitsMemberAddressActual .released false r .recordObject = false := by
  decide

/-- Negative witness: `union` member address refuses. -/
theorem witness_union_member_address_refused :
    let u : RecordDef := { kind := .union_, definitions := 1, body := .complete }
    admitsMemberAddressActual .borrowed false u .scalar = false := by
  decide

/-- Negative witness: `volatile` member address on a chain-readable struct refuses. -/
theorem witness_volatile_member_address_refused :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    admitsMemberAddressActual .borrowed false r .volatileOrAtomic = false := by
  decide

/-- Negative witness: anonymous-union arm address on a chain-readable struct refuses. -/
theorem witness_anonymous_union_arm_refused :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    admitsMemberAddressActual .borrowed false r .anonymousUnionArm = false := by
  decide

end QCore.CallArgumentUntypedActual
