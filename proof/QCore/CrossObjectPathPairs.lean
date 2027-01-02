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

import QCore.DisjointFootprint

/-!
# Cross-object path pairs soundness boundary (card CG18-CROSS-OBJECT-PATH-PAIRS)

Formal Lean 4 parity model for gateway rule 11k (`CG18-FOOTPRINT-CONNECTION`,
`crates/qcore-c-gateway/src/footprint_connection.rs` and
`crates/qcore-c-gateway/src/elaboration.rs`):

* **No `P-DISTINCT-ALLOCATIONS-DISJOINT` in any gateway route.** Two distinct
  pointer bases `a` and `b` (two pointer formals, two allocations, or two
  distinct pointer-valued paths) may alias at runtime unless a disjointness
  premise is assumed. Because the custody gateway takes no allocator
  disjointness premise (`P-DISTINCT-ALLOCATIONS-DISJOINT`), `decide_members`
  compares base expressions structurally (`same_designation`) and refuses
  (`no-common-object`) whenever the bases differ.
* **Unsequenced conflicting pairs across distinct bases stay refused
  fail-closed.** Any unsequenced write/read, read/write, or write/write pair
  across `a->f` and `b->f` (or `a->f` and `b->g` even when `f ≠ g` have
  disjoint byte ranges) is refused as `NotDisjoint` (`Unknown`, never `Safe`).
* **Admitted controls.**
  1. Distinct non-overlapping `struct` fields of the **same** base object
     (`a->f` and `a->g`, not sharing a C11 bit-field storage unit) are decided
     disjoint by `QCore.DisjointFootprint.decideDisjointWith false` on one
     allocation generation and admitted.
  2. Sequenced statements (`;`) or comma-sequenced operands (`,`) do not form
     an unsequenced pair and are admitted even across distinct pointer bases
     (`a->x = b->x; b->x++;`).
  3. Two unsequenced reads commute without requiring disjointness.

Pinned by `crates/qcore-c-gateway/tests/cross_object_path_pairs.rs`.
-/

namespace QCore.CrossObjectPathPairs

open QCore.DisjointFootprint

/-- Structural designation identity of a pointer base expression
(`footprint_connection::same_designation`). -/
abbrev BaseId := Nat

/-- Referenced member declaration identity (`referencedMemberDecl`). -/
abbrev FieldId := Nat

/-- Record tag kind: only `struct` members can be proved disjoint by layout;
`union` members overlap. -/
inductive RecordKind where
  | structRec
  | unionRec
  deriving DecidableEq, Repr

/-- A member path place `base->field` with its owning record metadata and
Clang-extracted byte interval and optional bit-field storage unit. -/
structure PathPlace where
  base : BaseId
  recordId : Nat
  recordKind : RecordKind
  field : FieldId
  byteRange : Interval
  bitUnit : Option Nat
  deriving DecidableEq, Repr

/-- Whether an access reads or writes the path place. -/
inductive AccessKind where
  | read
  | write
  deriving DecidableEq, Repr

/-- One path-access event in an expression evaluation graph. -/
structure AccessEvent where
  kind : AccessKind
  place : PathPlace
  deriving DecidableEq, Repr

/-- Ordering relation between two access events (`EvalGraph::sequenced`). -/
inductive Ordering where
  | unsequenced
  | sequenced
  deriving DecidableEq, Repr

/-- Four-value verdict projection for the pair check (fail-closed). -/
inductive Verdict where
  | safe
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Decision of `footprint_connection::decide_members` on two path places. -/
inductive DisjointDecision where
  | admitted
  | refusedCrossObject
  | refusedSameMember
  | refusedUnionMember
  | refusedTwoRecords
  | refusedSharedUnit
  | refusedCoreModel
  deriving DecidableEq, Repr

/-- Gateway rule 11k (`decide_members` + `core_members_disjoint`):
admits two path places as disjoint ONLY when they share the exact same
structural base object (`left.base = right.base`), name distinct non-union
members of the same `struct` record, and `QCore.DisjointFootprint.decideDisjointWith false`
(explicitly WITHOUT `P-DISTINCT-ALLOCATIONS-DISJOINT`) decides them disjoint
within one allocation generation. -/
def gatewayMembersDisjoint (left right : PathPlace) : DisjointDecision :=
  if left.base ≠ right.base then
    .refusedCrossObject
  else if left.field = right.field then
    .refusedSameMember
  else if left.recordKind = .unionRec ∨ right.recordKind = .unionRec then
    .refusedUnionMember
  else if left.recordId ≠ right.recordId then
    .refusedTwoRecords
  else
    match decideDisjointWith false
        (.memory left.base 1 left.byteRange left.bitUnit)
        (.memory right.base 1 right.byteRange right.bitUnit) with
    | .disjoint => .admitted
    | .refused .sharedBitfieldUnit => .refusedSharedUnit
    | _ => .refusedCoreModel

/-- Result of `EvalGraph::check_with` on one pair of path-access events. -/
inductive PairCheckResult where
  | admitted
  | refusedNotDisjoint
  deriving DecidableEq, Repr

/-- Elaborator commutation check on a pair of path-access events under `ord`.
Sequenced events (`;`, `,`) and read/read pairs always commute; any
unsequenced write/read, read/write, or write/write pair commutes iff
`gatewayMembersDisjoint` admits the two places. -/
def checkAccessPair (ord : Ordering) (a b : AccessEvent) : PairCheckResult :=
  match ord with
  | .sequenced => .admitted
  | .unsequenced =>
      match a.kind, b.kind with
      | .read, .read => .admitted
      | _, _ =>
          match gatewayMembersDisjoint a.place b.place with
          | .admitted => .admitted
          | _ => .refusedNotDisjoint

/-- Fail-closed verdict mapping for a pair check: refusal never yields `Safe`. -/
def pairVerdict (ord : Ordering) (a b : AccessEvent) : Verdict :=
  match checkAccessPair ord a b with
  | .admitted => .safe
  | .refusedNotDisjoint => .unknown

-- ---------------------------------------------------------------------------
-- Core fail-closed theorems: cross-object path pairs refuse without premise
-- ---------------------------------------------------------------------------

/-- Two path places with distinct pointer bases (`a ≠ b`) are always refused
as `refusedCrossObject` by `gatewayMembersDisjoint`, regardless of fields or
byte ranges. -/
theorem cross_object_members_disjoint_refuses {left right : PathPlace}
    (distinct : left.base ≠ right.base) :
    gatewayMembersDisjoint left right = .refusedCrossObject := by
  simp [gatewayMembersDisjoint, distinct]

/-- An unsequenced write/read pair across two distinct pointer bases refuses
fail-closed (`refusedNotDisjoint`). -/
theorem unsequenced_write_read_cross_object_refuses {p q : PathPlace}
    (distinct : p.base ≠ q.base) :
    checkAccessPair .unsequenced ⟨.write, p⟩ ⟨.read, q⟩ = .refusedNotDisjoint := by
  simp [checkAccessPair, cross_object_members_disjoint_refuses distinct]

/-- An unsequenced read/write pair across two distinct pointer bases refuses
fail-closed (`refusedNotDisjoint`). -/
theorem unsequenced_read_write_cross_object_refuses {p q : PathPlace}
    (distinct : p.base ≠ q.base) :
    checkAccessPair .unsequenced ⟨.read, p⟩ ⟨.write, q⟩ = .refusedNotDisjoint := by
  simp [checkAccessPair, cross_object_members_disjoint_refuses distinct]

/-- An unsequenced write/write pair across two distinct pointer bases refuses
fail-closed (`refusedNotDisjoint`). -/
theorem unsequenced_write_write_cross_object_refuses {p q : PathPlace}
    (distinct : p.base ≠ q.base) :
    checkAccessPair .unsequenced ⟨.write, p⟩ ⟨.write, q⟩ = .refusedNotDisjoint := by
  simp [checkAccessPair, cross_object_members_disjoint_refuses distinct]

/-- Any unsequenced pair containing at least one write across two distinct
pointer bases (`a->f` and `b->f`, or `a->f` and `b->g`) yields `Unknown` and
never `Safe`. -/
theorem unsequenced_cross_object_conflicting_never_safe {a b : AccessEvent}
    (distinct : a.place.base ≠ b.place.base)
    (hasWrite : a.kind = .write ∨ b.kind = .write) :
    pairVerdict .unsequenced a b = .unknown ∧ pairVerdict .unsequenced a b ≠ .safe := by
  cases ha : a.kind <;> cases hb : b.kind
  · simp [ha, hb] at hasWrite
  · simp [pairVerdict, checkAccessPair, ha, hb, cross_object_members_disjoint_refuses distinct]
  · simp [pairVerdict, checkAccessPair, ha, hb, cross_object_members_disjoint_refuses distinct]
  · simp [pairVerdict, checkAccessPair, ha, hb, cross_object_members_disjoint_refuses distinct]

/-- Even when two cross-object accesses name distinct fields `f ≠ g` with
disjoint byte intervals inside the same `struct` record, an unsequenced
write/write or write/read pair still refuses (`Unknown`). -/
theorem unsequenced_cross_object_distinct_fields_refuses
    {baseA baseB recId fieldF fieldG : Nat} {rangeF rangeG : Interval}
    (distinctBases : baseA ≠ baseB)
    (_distinctFields : fieldF ≠ fieldG)
    (_disjointRanges : rangeF.disjoint rangeG = true)
    (kA kB : AccessKind)
    (hasWrite : kA = .write ∨ kB = .write) :
    pairVerdict .unsequenced
      ⟨kA, ⟨baseA, recId, .structRec, fieldF, rangeF, none⟩⟩
      ⟨kB, ⟨baseB, recId, .structRec, fieldG, rangeG, none⟩⟩ = .unknown := by
  exact (unsequenced_cross_object_conflicting_never_safe distinctBases hasWrite).1

/-- Core-model parity: without `P-DISTINCT-ALLOCATIONS-DISJOINT` (`fresh = false`),
`QCore.DisjointFootprint.decideDisjointWith` refuses any cross-allocation pair
with `.refused .crossAllocation`. -/
theorem core_without_premise_refuses_cross_allocation
    {allocL allocR genL genR : Nat} {bytesL bytesR : Interval} {unitL unitR : Option Nat}
    (distinct : allocL ≠ allocR) :
    decideDisjointWith false
        (.memory allocL genL bytesL unitL)
        (.memory allocR genR bytesR unitR) = .refused .crossAllocation := by
  simp [decideDisjointWith, decideMemoryWith, distinct]

/-- Soundness rationale (aliasing witness): without `P-DISTINCT-ALLOCATIONS-DISJOINT`,
any two syntactic pointer bases `a` and `b` admit a runtime pointer assignment
`env : BaseId → Nat` in which `a` and `b` alias the same object (`env a = env b`). -/
theorem aliasing_witness_for_distinct_bases (a b : BaseId) :
    ∃ env : BaseId → Nat, env a = env b :=
  ⟨fun _ => 0, rfl⟩

-- ---------------------------------------------------------------------------
-- Positive controls and same-base boundary
-- ---------------------------------------------------------------------------

/-- Distinct non-overlapping `struct` fields of the **same** base object
(`a->f` and `a->g`), not sharing a bit-field storage unit, are admitted by
`gatewayMembersDisjoint`. -/
theorem same_base_distinct_struct_fields_admitted {left right : PathPlace}
    (sameBase : left.base = right.base)
    (distinctField : left.field ≠ right.field)
    (leftStruct : left.recordKind = .structRec)
    (rightStruct : right.recordKind = .structRec)
    (sameRecord : left.recordId = right.recordId)
    (disjointBytes : left.byteRange.disjoint right.byteRange = true)
    (notSharedUnit : sharedUnit left.bitUnit right.bitUnit = false) :
    gatewayMembersDisjoint left right = .admitted := by
  have hneqBase : ¬(left.base ≠ right.base) := fun h => h sameBase
  have hneqRec : ¬(left.recordId ≠ right.recordId) := fun h => h sameRecord
  have hcore :
      decideDisjointWith false
          (.memory left.base 1 left.byteRange left.bitUnit)
          (.memory right.base 1 right.byteRange right.bitUnit) = .disjoint := by
    simp [decideDisjointWith, decideMemoryWith, decideMemory, sameBase, notSharedUnit, disjointBytes]
  simp [gatewayMembersDisjoint, hneqBase, distinctField, leftStruct, rightStruct, hneqRec, hcore]

/-- An unsequenced write/write or write/read pair on distinct non-overlapping
`struct` fields of the same base (`a->f` and `a->g`) is admitted (`Safe`). -/
theorem unsequenced_same_base_distinct_fields_safe {a b : AccessEvent}
    (sameBase : a.place.base = b.place.base)
    (distinctField : a.place.field ≠ b.place.field)
    (leftStruct : a.place.recordKind = .structRec)
    (rightStruct : b.place.recordKind = .structRec)
    (sameRecord : a.place.recordId = b.place.recordId)
    (disjointBytes : a.place.byteRange.disjoint b.place.byteRange = true)
    (notSharedUnit : sharedUnit a.place.bitUnit b.place.bitUnit = false) :
    pairVerdict .unsequenced a b = .safe := by
  have hadm := same_base_distinct_struct_fields_admitted
    sameBase distinctField leftStruct rightStruct sameRecord disjointBytes notSharedUnit
  cases ha : a.kind <;> cases hb : b.kind <;>
    simp [pairVerdict, checkAccessPair, ha, hb, hadm]

/-- Same base and same field (`a->f` and `a->f`) unsequenced with a write
still refuses fail-closed (`Unknown`). -/
theorem same_base_same_field_unsequenced_refuses {a b : AccessEvent}
    (sameBase : a.place.base = b.place.base)
    (sameField : a.place.field = b.place.field)
    (hasWrite : a.kind = .write ∨ b.kind = .write) :
    pairVerdict .unsequenced a b = .unknown := by
  have hneqBase : ¬(a.place.base ≠ b.place.base) := fun h => h sameBase
  have href : gatewayMembersDisjoint a.place b.place = .refusedSameMember := by
    simp [gatewayMembersDisjoint, hneqBase, sameField]
  cases ha : a.kind <;> cases hb : b.kind
  · simp [ha, hb] at hasWrite
  · simp [pairVerdict, checkAccessPair, ha, hb, href]
  · simp [pairVerdict, checkAccessPair, ha, hb, href]
  · simp [pairVerdict, checkAccessPair, ha, hb, href]

/-- Sequenced statements (`;`) or comma-sequenced expressions (`,`) are always
admitted (`Safe`), even across distinct pointer bases (`a->x = b->x; b->x++;`). -/
theorem sequenced_pair_always_admitted (a b : AccessEvent) :
    checkAccessPair .sequenced a b = .admitted ∧ pairVerdict .sequenced a b = .safe := by
  simp [checkAccessPair, pairVerdict]

/-- Two unsequenced reads commute (`Safe`) even across distinct pointer bases. -/
theorem unsequenced_read_read_admitted (p q : PathPlace) :
    pairVerdict .unsequenced ⟨.read, p⟩ ⟨.read, q⟩ = .safe := by
  rfl

-- ---------------------------------------------------------------------------
-- Concrete non-vacuity witnesses
-- ---------------------------------------------------------------------------

private def placeAX : PathPlace :=
  ⟨1, 10, .structRec, 0, ⟨0, 4⟩, none⟩

private def placeAY : PathPlace :=
  ⟨1, 10, .structRec, 1, ⟨4, 8⟩, none⟩

private def placeBX : PathPlace :=
  ⟨2, 10, .structRec, 0, ⟨0, 4⟩, none⟩

private def placeBY : PathPlace :=
  ⟨2, 10, .structRec, 1, ⟨4, 8⟩, none⟩

/-- Witness: `a->x = b->x++` (unsequenced write/write across distinct bases,
same field) refuses as `Unknown`. -/
theorem witness_cross_object_same_field_ww_refused :
    pairVerdict .unsequenced ⟨.write, placeAX⟩ ⟨.write, placeBX⟩ = .unknown := by
  decide

/-- Witness: `a->x = b->y++` (unsequenced write/write across distinct bases,
different fields) refuses as `Unknown`. -/
theorem witness_cross_object_distinct_fields_ww_refused :
    pairVerdict .unsequenced ⟨.write, placeAX⟩ ⟨.write, placeBY⟩ = .unknown := by
  decide

/-- Witness: `(a->x = 1) + b->x` (unsequenced write/read across distinct bases)
refuses as `Unknown`. -/
theorem witness_cross_object_wr_refused :
    pairVerdict .unsequenced ⟨.write, placeAX⟩ ⟨.read, placeBX⟩ = .unknown := by
  decide

/-- Witness: `a->x = a->y++` (unsequenced write/write on distinct `struct`
fields of one base object) is admitted (`Safe`). -/
theorem witness_same_base_distinct_fields_admitted :
    pairVerdict .unsequenced ⟨.write, placeAX⟩ ⟨.write, placeAY⟩ = .safe := by
  decide

/-- Witness: `a->x = b->x; b->x++;` (sequenced statements across distinct
pointer bases) is admitted (`Safe`). -/
theorem witness_sequenced_cross_object_admitted :
    pairVerdict .sequenced ⟨.write, placeAX⟩ ⟨.write, placeBX⟩ = .safe := by
  decide

end QCore.CrossObjectPathPairs
