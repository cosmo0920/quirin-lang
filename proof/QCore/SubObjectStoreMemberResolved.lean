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

import QCore.SubObjectStore

/-!
# Per-member resolution for sub-object stores (card W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED)

The abstract rule implemented by `crates/qcore-c-gateway/src/typed_field_access.rs`
(`SubObjectMemberClass`, `TypedAccessModel::read_sub_object_store_members`,
`TypedAccessModel::sub_object_store_member_class`) and
`crates/qcore-c-gateway/src/legacy_sub_object_store.rs` (`member_kind`, `read_destination`).

In C11 (6.7.2.1p15), the top-level members of a single-definition, non-`union`
`struct` occupy disjoint storage. Therefore:

1. An unreadable sibling member (a function-pointer declarator, a bitfield, an
   inline aggregate, or a qualified/array/multi-star member) is recorded as
   `MemberClass.unreadable` and refused on access, without refusing cleanly
   typed top-level scalar, enum-typedef, or single-pointer sibling members of
   the same `struct`.
2. An enumeration member — whether `enum TAG`, a typedef to `enum TAG`, or an
   agreeing defining-typedef `enum` (`typedef enum [TAG] { ... } E;`) — is
   classified as `MemberClass.scalar` (C11 6.2.5p16, 6.7.2.2).
3. Unions (`nonUnion = false`), ambiguous definitions (`definitions ≠ 1`),
   malformed bodies, `volatile`/`_Atomic` members, array or multi-star members,
   unreadable siblings themselves, anonymous inline-union arms, and duplicate or
   colliding member names all stay strictly fail-closed (`MemberClass.unreadable`
   → `none`).
4. All transfer-level custody obligations from `QCore.SubObjectStore` remain
   unchanged: tracked/owned pointer values, formal pointer values, tracked
   descriptors, pointer stores into tracked bases, and freed/null/unknown bases
   are refused (`none`), and admitted stores preserve the resource frame and
   forget only the target place.
-/

namespace QCore.SubObjectStoreMemberResolved

open QCore.IndirectScalarAccess (State resolves)
open QCore.SubObjectStore (forget tracked)

/-- Whether an admitted destination member holds a scalar or a single pointer. -/
inductive MemberKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- Per-member classification of a top-level `struct` member declaration. -/
inductive MemberClass where
  | scalar
  | pointer
  | unreadable
  deriving DecidableEq, Repr

/-- Source-level shape of one top-level member declaration in a `struct` body. -/
inductive MemberDecl where
  | arithmetic (nonVolatile : Bool) (nonAtomic : Bool) (stars : Nat) (isArray : Bool)
  | enumTagged (nonVolatile : Bool) (nonAtomic : Bool) (stars : Nat) (isArray : Bool)
  | enumTypedef (agreeing : Bool) (nonVolatile : Bool) (nonAtomic : Bool) (stars : Nat) (isArray : Bool)
  | recordPointer (nonVolatile : Bool) (nonAtomic : Bool) (stars : Nat) (isArray : Bool)
  | voidPointer (nonVolatile : Bool) (nonAtomic : Bool) (stars : Nat) (isArray : Bool)
  | functionPointer
  | bitfield
  | inlineAggregate
  | unionTypedef
  | unresolved
  deriving DecidableEq, Repr

/-- Classify a single top-level member declaration (`read_sub_object_store_members`). -/
def classifyDecl : MemberDecl → MemberClass
  | .arithmetic nv na stars arr =>
    if !nv || !na || arr then .unreadable
    else if stars == 0 then .scalar
    else if stars == 1 then .pointer
    else .unreadable
  | .enumTagged nv na stars arr =>
    if !nv || !na || arr then .unreadable
    else if stars == 0 then .scalar
    else if stars == 1 then .pointer
    else .unreadable
  | .enumTypedef agreeing nv na stars arr =>
    if !agreeing || !nv || !na || arr then .unreadable
    else if stars == 0 then .scalar
    else if stars == 1 then .pointer
    else .unreadable
  | .recordPointer nv na stars arr =>
    if !nv || !na || arr then .unreadable
    else if stars == 1 then .pointer
    else .unreadable
  | .voidPointer nv na stars arr =>
    if !nv || !na || arr then .unreadable
    else if stars == 1 then .pointer
    else .unreadable
  | .functionPointer => .unreadable
  | .bitfield => .unreadable
  | .inlineAggregate => .unreadable
  | .unionTypedef => .unreadable
  | .unresolved => .unreadable

/-- Summary of a record definition for per-member resolution. -/
structure RecordSummary where
  nonUnion : Bool
  definitions : Nat
  wellFormedBody : Bool
  /-- Top-level member declarations keyed by field id. -/
  members : Nat → Option MemberDecl
  /-- Field ids colliding with duplicate declarations or anonymous inline aggregate names. -/
  colliding : Nat → Bool

/-- Per-member lookup (`TypedAccessModel::sub_object_store_member_class`).
Returns `.unreadable` for unions, ambiguous definitions, malformed bodies,
colliding names, and absent/unreadable fields. -/
def lookupMemberClass (rec : RecordSummary) (field : Nat) : MemberClass :=
  if !rec.nonUnion || rec.definitions != 1 || !rec.wellFormedBody || rec.colliding field then
    .unreadable
  else
    match rec.members field with
    | none => .unreadable
    | some decl => classifyDecl decl

/-- Map `MemberClass` to `Option MemberKind` (`member_kind`). -/
def resolveMemberKind (rec : RecordSummary) (field : Nat) : Option MemberKind :=
  match lookupMemberClass rec field with
  | .scalar => some .scalar
  | .pointer => some .pointer
  | .unreadable => none

/-- Stored RHS value classification for the abstract transfer rule. -/
inductive ValueFact where
  | scalarCustodyFree
  | untrackedPointer
  | trackedPointer
  | formalPointer
  | trackedDescriptor
  deriving DecidableEq, Repr

/-- Admission predicate for one sub-object store whose member is resolved by
`resolveMemberKind`. Reuses `QCore.SubObjectStore`'s custody and base-resolution
premises verbatim. -/
def admitsResolvedMember
    (rec : RecordSummary)
    (field : Nat)
    (base : Option Nat)
    (val : ValueFact)
    (s : State) : Bool :=
  match resolveMemberKind rec field with
  | none => false
  | some kind =>
    let baseOk : Bool :=
      match base with
      | none => true
      | some b =>
        resolves s b &&
          match kind with
          | .scalar => true
          | .pointer => !tracked s b
    baseOk &&
      match kind, val with
      | .scalar, .scalarCustodyFree => true
      | .pointer, .untrackedPointer => true
      | _, _ => false

/-- Abstract transfer rule for one sub-object store whose member is resolved by
`resolveMemberKind`. -/
def transferResolvedMember
    (rec : RecordSummary)
    (field : Nat)
    (base : Option Nat)
    (place : Nat)
    (val : ValueFact)
    (s : State) : Option State :=
  if admitsResolvedMember rec field base val s then
    some (forget s place)
  else
    none

-- ============================================================================
-- Section 1: Sibling isolation and enum-typedef resolution
-- ============================================================================

/-- Replacing any distinct sibling member `other ≠ field` with an unreadable
member (function pointer, bitfield, inline aggregate) does not alter
`lookupMemberClass` for `field`. -/
theorem unreadable_sibling_does_not_affect_clean_member
    (rec : RecordSummary) (field other : Nat) (unreadableDecl : MemberDecl)
    (hne : other ≠ field) :
    let rec' : RecordSummary := {
      rec with
      members := fun f => if f == other then some unreadableDecl else rec.members f
    }
    lookupMemberClass rec' field = lookupMemberClass rec field := by
  simp only [lookupMemberClass]
  have hbeq : (field == other) = false := beq_false_of_ne (Ne.symm hne)
  simp [hbeq]

/-- An agreeing, unqualified, non-array defining-typedef `enum` member with
`stars = 0` classifies as `.scalar`. -/
theorem defining_enum_typedef_is_scalar :
    classifyDecl (.enumTypedef true true true 0 false) = .scalar := rfl

/-- A tagged `enum TAG` member with `stars = 0` classifies as `.scalar`. -/
theorem tagged_enum_is_scalar :
    classifyDecl (.enumTagged true true 0 false) = .scalar := rfl

-- ============================================================================
-- Section 2: Frame preservation and bounded write effect
-- ============================================================================

/-- Every admitted store preserves the resource identity frame verbatim. -/
theorem admitted_store_preserves_resource_frame
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat)
    (val : ValueFact) (s s' : State)
    (h : transferResolvedMember rec field base place val s = some s') :
    s'.status = s.status ∧
      s'.nullable = s.nullable ∧
      s'.unresolved = s.unresolved ∧
      s'.rest = s.rest := by
  unfold transferResolvedMember at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    exact ⟨rfl, rfl, rfl, rfl⟩
  · cases h

/-- Every admitted store forgets only the target `place`; every other place's
binding is preserved verbatim. -/
theorem admitted_store_forgets_only_target_place
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat)
    (val : ValueFact) (s s' : State)
    (h : transferResolvedMember rec field base place val s = some s') :
    s'.binding place = none ∧
      ∀ x, x ≠ place → s'.binding x = s.binding x := by
  unfold transferResolvedMember at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    exact ⟨by simp [forget], fun x hx => by simp [forget, hx]⟩
  · cases h

-- ============================================================================
-- Section 3: Fail-closed refusals
-- ============================================================================

/-- A `union` record refuses every member. -/
theorem union_record_refuses
    (rec : RecordSummary) (field : Nat) (h : rec.nonUnion = false) :
    resolveMemberKind rec field = none := by
  simp [resolveMemberKind, lookupMemberClass, h]

/-- A multiply-defined (ambiguous) or undefined record refuses every member. -/
theorem ambiguous_record_refuses
    (rec : RecordSummary) (field : Nat) (h : rec.definitions ≠ 1) :
    resolveMemberKind rec field = none := by
  have hne : (rec.definitions != 1) = true := bne_iff_ne.mpr h
  simp [resolveMemberKind, lookupMemberClass, hne]

/-- A malformed record body refuses every member. -/
theorem malformed_body_refuses
    (rec : RecordSummary) (field : Nat) (h : rec.wellFormedBody = false) :
    resolveMemberKind rec field = none := by
  simp [resolveMemberKind, lookupMemberClass, h]

/-- A member name colliding with a duplicate or anonymous inline aggregate refuses. -/
theorem colliding_member_refuses
    (rec : RecordSummary) (field : Nat) (h : rec.colliding field = true) :
    resolveMemberKind rec field = none := by
  simp [resolveMemberKind, lookupMemberClass, h]

/-- Storing into a function-pointer member itself always refuses. -/
theorem function_pointer_member_refuses
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat)
    (val : ValueFact) (s : State)
    (h : rec.members field = some .functionPointer) :
    transferResolvedMember rec field base place val s = none := by
  simp [transferResolvedMember, admitsResolvedMember, resolveMemberKind, lookupMemberClass, h, classifyDecl]

/-- Storing into a bitfield member itself always refuses. -/
theorem bitfield_member_refuses
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat)
    (val : ValueFact) (s : State)
    (h : rec.members field = some .bitfield) :
    transferResolvedMember rec field base place val s = none := by
  simp [transferResolvedMember, admitsResolvedMember, resolveMemberKind, lookupMemberClass, h, classifyDecl]

/-- Storing into an inline aggregate member itself always refuses. -/
theorem inline_aggregate_member_refuses
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat)
    (val : ValueFact) (s : State)
    (h : rec.members field = some .inlineAggregate) :
    transferResolvedMember rec field base place val s = none := by
  simp [transferResolvedMember, admitsResolvedMember, resolveMemberKind, lookupMemberClass, h, classifyDecl]

/-- Storing into a disagreeing enum typedef member refuses. -/
theorem disagreeing_enum_typedef_refuses (nv na arr : Bool) (stars : Nat) :
    classifyDecl (.enumTypedef false nv na stars arr) = .unreadable := by
  simp [classifyDecl]

/-- Storing into a `volatile` or `_Atomic` scalar member refuses. -/
theorem volatile_or_atomic_scalar_refuses (stars : Nat) (arr : Bool) :
    classifyDecl (.arithmetic false true stars arr) = .unreadable ∧
    classifyDecl (.arithmetic true false stars arr) = .unreadable := by
  simp [classifyDecl]

/-- Storing a tracked/owned pointer value always refuses. -/
theorem tracked_pointer_value_refuses
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat) (s : State) :
    transferResolvedMember rec field base place .trackedPointer s = none := by
  unfold transferResolvedMember admitsResolvedMember
  cases resolveMemberKind rec field with
  | none => simp
  | some kind => cases kind <;> simp

/-- Storing a formal pointer value always refuses. -/
theorem formal_pointer_value_refuses
    (rec : RecordSummary) (field : Nat) (base : Option Nat) (place : Nat) (s : State) :
    transferResolvedMember rec field base place .formalPointer s = none := by
  unfold transferResolvedMember admitsResolvedMember
  cases resolveMemberKind rec field with
  | none => simp
  | some kind => cases kind <;> simp

/-- Storing through a base that fails `resolves` (e.g. freed or null) refuses. -/
theorem unresolved_base_refuses
    (rec : RecordSummary) (field b place : Nat) (val : ValueFact) (s : State)
    (h : resolves s b = false) :
    transferResolvedMember rec field (some b) place val s = none := by
  unfold transferResolvedMember admitsResolvedMember
  cases resolveMemberKind rec field with
  | none => simp
  | some kind => simp [h]

/-- Storing a pointer into a tracked base refuses. -/
theorem pointer_store_into_tracked_base_refuses
    (rec : RecordSummary) (field b place : Nat) (val : ValueFact) (s : State)
    (hkind : resolveMemberKind rec field = some .pointer)
    (htracked : tracked s b = true) :
    transferResolvedMember rec field (some b) place val s = none := by
  simp [transferResolvedMember, admitsResolvedMember, hkind, htracked]

-- ============================================================================
-- Section 4: Non-vacuity witnesses
-- ============================================================================

def sampleBufStruct : RecordSummary where
  nonUnion := true
  definitions := 1
  wellFormedBody := true
  members := fun
    | 1 => some (.arithmetic true true 0 false)          -- int err
    | 2 => some (.arithmetic true true 1 false)          -- char *name
    | 3 => some (.enumTypedef true true true 0 false)    -- my_enum_t kind
    | 4 => some .functionPointer                         -- void (*cb)(int)
    | 5 => some .bitfield                                -- unsigned flags : 3
    | 6 => some .inlineAggregate                         -- union { ... } u
    | _ => none
  colliding := fun f => f == 7                           -- anonymous union arm

def sampleState : State :=
  { SubObjectStore.owner with binding := fun _ => none }

/-- Witness: scalar sibling in a struct with function-pointer, bitfield, and
inline-aggregate siblings is admitted. -/
theorem witness_scalar_sibling_admitted :
    ∃ s', transferResolvedMember sampleBufStruct 1 (some 10) 101 .scalarCustodyFree sampleState = some s' :=
  ⟨_, rfl⟩

/-- Witness: pointer sibling in the same struct is admitted for an untracked RHS. -/
theorem witness_pointer_sibling_admitted :
    ∃ s', transferResolvedMember sampleBufStruct 2 (some 10) 102 .untrackedPointer sampleState = some s' :=
  ⟨_, rfl⟩

/-- Witness: defining-typedef `enum` member is admitted as scalar. -/
theorem witness_enum_typedef_member_admitted :
    ∃ s', transferResolvedMember sampleBufStruct 3 (some 10) 103 .scalarCustodyFree sampleState = some s' :=
  ⟨_, rfl⟩

/-- Witness: storing into the function-pointer sibling itself is refused. -/
theorem witness_function_pointer_sibling_refused :
    transferResolvedMember sampleBufStruct 4 (some 10) 104 .untrackedPointer sampleState = none :=
  rfl

/-- Witness: storing into the bitfield sibling itself is refused. -/
theorem witness_bitfield_sibling_refused :
    transferResolvedMember sampleBufStruct 5 (some 10) 105 .scalarCustodyFree sampleState = none :=
  rfl

/-- Witness: storing into a colliding anonymous inline-union arm is refused. -/
theorem witness_anonymous_union_arm_refused :
    transferResolvedMember sampleBufStruct 7 (some 10) 107 .scalarCustodyFree sampleState = none :=
  rfl

/-- Witness: union record refuses even a cleanly typed scalar field. -/
theorem witness_union_record_refused :
    let u : RecordSummary := { sampleBufStruct with nonUnion := false }
    transferResolvedMember u 1 (some 10) 101 .scalarCustodyFree sampleState = none :=
  rfl

/-- Witness: owned pointer value stored into pointer sibling is refused. -/
theorem witness_owned_value_refused :
    transferResolvedMember sampleBufStruct 2 (some 10) 102 .trackedPointer sampleState = none :=
  rfl

end QCore.SubObjectStoreMemberResolved
