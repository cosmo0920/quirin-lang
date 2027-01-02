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

import QCore.AggregateValue

/-!
# Soundness boundary for pointer-bearing copies and initial aliases
(card `CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES`, gateway rule 11f)

Complements `QCore.AggregateValue` by formalizing the recursive record-layout
and braced-initializer tree classification implemented in
`crates/qcore-c-gateway/src/aggregate_value.rs` (`TypeClass::join`,
`AggregateFacts::record_class`, `decide_copy`, `read_initializer`,
`Leaf::admitted`):

* **Whole-record copies with pointer members (direct or nested) refuse
  fail-closed.** Any record containing a pointer member directly, inside a
  nested record, or inside an array member classifies as `.pointerBearing`
  (or `.unread` when an unread member is also present), never `.custodyFree`.
  `decideCopy` therefore refuses it for every destination and source side
  (`"pointer-members"` when all members are read, `"unread-record"` otherwise).
* **Braced initializers with identity-carrying leaves refuse fail-closed.**
  An initializer tree is admitted iff every leaf in the tree (at top level or
  in any nested sub-list) is admitted (`Leaf.admitted = true`). Every
  identity-carrying leaf class — address, formal pointer, local pointer,
  pointer read, call, pointer-bearing nested aggregate, compound literal, or
  other — refuses the entire initializer.
* **Positive controls remain admitted.** Pure scalar-only record copies
  between typed sides (`d ≠ .other`, `s ≠ .other`) classify as `.custodyFree`
  and are admitted; zero-fill and scalar-only braced initializers are admitted
  and carry no tracked identity.
-/

namespace QCore.AggregatePointerCopyBoundary

open QCore.AggregateValue

/-! ## Recursive field-type classification (`TypeClass::join`, `record_class`) -/

/-- Recursive structure of a C member or element type for custody
classification. -/
inductive FieldTy where
  | scalar
  | pointer
  | array (elem : FieldTy)
  | record (members : List FieldTy)
  | unread
  deriving Repr

/-- Join of member classes, matching `TypeClass::join` in
`crates/qcore-c-gateway/src/aggregate_value.rs`:
`.unread` dominates; otherwise any `.pointer` or `.pointerBearing` yields
`.pointerBearing`; otherwise `.custodyFree`. -/
def joinCls : List Cls → Cls
  | [] => .custodyFree
  | c :: rest =>
      match c with
      | .unread => .unread
      | .pointer | .pointerBearing =>
          match joinCls rest with
          | .unread => .unread
          | _ => .pointerBearing
      | .scalar | .custodyFree => joinCls rest

mutual
  /-- Custody class of a `FieldTy`, matching `AggregateFacts::class_of_text`
  and `AggregateFacts::record_class`. -/
  def classifyField : FieldTy → Cls
    | .scalar => .scalar
    | .pointer => .pointer
    | .array e => classifyField e
    | .record ms => joinCls (classifyFields ms)
    | .unread => .unread

  def classifyFields : List FieldTy → List Cls
    | [] => []
    | m :: ms => classifyField m :: classifyFields ms
end

mutual
  /-- Whether a `FieldTy` transitively contains any pointer member (direct,
  through an array, or through a nested record). -/
  def hasPointerMember : FieldTy → Bool
    | .scalar => false
    | .pointer => true
    | .array e => hasPointerMember e
    | .record ms => anyPointerMember ms
    | .unread => false

  def anyPointerMember : List FieldTy → Bool
    | [] => false
    | m :: ms => hasPointerMember m || anyPointerMember ms
end

mutual
  /-- Whether a `FieldTy` transitively contains any `.unread` member. -/
  def hasUnreadMember : FieldTy → Bool
    | .scalar => false
    | .pointer => false
    | .array e => hasUnreadMember e
    | .record ms => anyUnreadMember ms
    | .unread => true

  def anyUnreadMember : List FieldTy → Bool
    | [] => false
    | m :: ms => hasUnreadMember m || anyUnreadMember ms
end

mutual
  /-- Whether a `FieldTy` is transitively composed only of scalars, arrays of
  scalars, and records of scalars. -/
  def isPureScalar : FieldTy → Bool
    | .scalar => true
    | .pointer => false
    | .array e => isPureScalar e
    | .record ms => allPureScalar ms
    | .unread => false

  def allPureScalar : List FieldTy → Bool
    | [] => true
    | m :: ms => isPureScalar m && allPureScalar ms
end

/-! ## Properties of `joinCls` -/

theorem joinCls_unread_dominates (cs : List Cls) (h : .unread ∈ cs) :
    joinCls cs = .unread := by
  induction cs with
  | nil => cases h
  | cons c rest ih =>
    simp only [List.mem_cons] at h
    rcases h with rfl | hrest
    · rfl
    · have ihr := ih hrest
      cases c <;> simp [joinCls, ihr]

theorem joinCls_not_unread_of_forall (cs : List Cls) (h : ∀ c ∈ cs, c ≠ .unread) :
    joinCls cs ≠ .unread := by
  induction cs with
  | nil => simp [joinCls]
  | cons c rest ih =>
    have hc : c ≠ .unread := h c (List.mem_cons_self ..)
    have hr : joinCls rest ≠ .unread := ih (fun x hx => h x (List.mem_cons_of_mem _ hx))
    cases c with
    | unread => exact absurd rfl hc
    | scalar => simpa [joinCls] using hr
    | custodyFree => simpa [joinCls] using hr
    | pointer =>
      simp only [joinCls]
      cases hrest : joinCls rest <;> simp_all
    | pointerBearing =>
      simp only [joinCls]
      cases hrest : joinCls rest <;> simp_all

theorem joinCls_pointer_bearing_of_mem (cs : List Cls)
    (hno : ∀ c ∈ cs, c ≠ .unread)
    (hp : ∃ c ∈ cs, c = .pointer ∨ c = .pointerBearing) :
    joinCls cs = .pointerBearing := by
  induction cs with
  | nil =>
    obtain ⟨_, hm, _⟩ := hp
    cases hm
  | cons c rest ih =>
    have hc : c ≠ .unread := hno c (List.mem_cons_self ..)
    have hno_rest : ∀ x ∈ rest, x ≠ .unread := fun x hx => hno x (List.mem_cons_of_mem _ hx)
    have hr_ne : joinCls rest ≠ .unread := joinCls_not_unread_of_forall rest hno_rest
    obtain ⟨x, hx, hxp⟩ := hp
    simp only [List.mem_cons] at hx
    rcases hx with rfl | hxrest
    · rcases hxp with rfl | rfl
      · unfold joinCls
        cases hrest : joinCls rest with
        | unread => exact absurd hrest hr_ne
        | scalar | pointer | custodyFree | pointerBearing => rfl
      · unfold joinCls
        cases hrest : joinCls rest with
        | unread => exact absurd hrest hr_ne
        | scalar | pointer | custodyFree | pointerBearing => rfl
    · have ihp := ih hno_rest ⟨x, hxrest, hxp⟩
      cases c with
      | unread => exact absurd rfl hc
      | scalar => simpa [joinCls] using ihp
      | custodyFree => simpa [joinCls] using ihp
      | pointer => simp [joinCls, ihp]
      | pointerBearing => simp [joinCls, ihp]

theorem joinCls_custody_free_of_all (cs : List Cls)
    (h : ∀ c ∈ cs, c = .scalar ∨ c = .custodyFree) :
    joinCls cs = .custodyFree := by
  induction cs with
  | nil => rfl
  | cons c rest ih =>
    have hc := h c (List.mem_cons_self ..)
    have hr := ih (fun x hx => h x (List.mem_cons_of_mem _ hx))
    rcases hc with rfl | rfl <;> simp [joinCls, hr]

theorem joinCls_eq_pointer_or_unread_of_mem (cs : List Cls)
    (hp : ∃ c ∈ cs, c = .pointer ∨ c = .pointerBearing) :
    joinCls cs = .pointerBearing ∨ joinCls cs = .unread := by
  by_cases hu : .unread ∈ cs
  · exact Or.inr (joinCls_unread_dominates cs hu)
  · exact Or.inl (joinCls_pointer_bearing_of_mem cs (fun c hc heq => hu (heq ▸ hc)) hp)

/-! ## Classification soundness for recursive records -/

theorem classifyFields_eq_map (ms : List FieldTy) :
    classifyFields ms = ms.map classifyField := by
  induction ms with
  | nil => rfl
  | cons m rest ih => simp [classifyFields, ih]

mutual
  theorem classify_unread_of_hasUnread :
      ∀ t : FieldTy, hasUnreadMember t = true → classifyField t = .unread
    | .scalar, h => by cases h
    | .pointer, h => by cases h
    | .array e, h => classify_unread_of_hasUnread e h
    | .unread, _ => rfl
    | .record ms, h => joinCls_unread_dominates (classifyFields ms) (classifyFields_unread_mem ms h)

  theorem classifyFields_unread_mem :
      ∀ ms : List FieldTy, anyUnreadMember ms = true → .unread ∈ classifyFields ms
    | [], h => by cases h
    | m :: rest, h => by
      simp only [anyUnreadMember, Bool.or_eq_true] at h
      simp only [classifyFields, List.mem_cons]
      rcases h with hm | hrest
      · exact Or.inl (classify_unread_of_hasUnread m hm).symm
      · exact Or.inr (classifyFields_unread_mem rest hrest)
end

mutual
  theorem classify_pointer_or_unread_of_hasPointer :
      ∀ t : FieldTy, hasPointerMember t = true →
        classifyField t = .pointer ∨ classifyField t = .pointerBearing ∨ classifyField t = .unread
    | .scalar, h => by cases h
    | .pointer, _ => Or.inl rfl
    | .array e, h => classify_pointer_or_unread_of_hasPointer e h
    | .unread, h => by cases h
    | .record ms, h => by
      obtain ⟨c, hc, hcp⟩ := classifyFields_pointer_mem ms h
      rcases hcp with rfl | rfl | rfl
      · rcases joinCls_eq_pointer_or_unread_of_mem (classifyFields ms) ⟨.pointer, hc, Or.inl rfl⟩ with hpb | hu
        · exact Or.inr (Or.inl hpb)
        · exact Or.inr (Or.inr hu)
      · rcases joinCls_eq_pointer_or_unread_of_mem (classifyFields ms) ⟨.pointerBearing, hc, Or.inr rfl⟩ with hpb | hu
        · exact Or.inr (Or.inl hpb)
        · exact Or.inr (Or.inr hu)
      · exact Or.inr (Or.inr (joinCls_unread_dominates (classifyFields ms) hc))

  theorem classifyFields_pointer_mem :
      ∀ ms : List FieldTy, anyPointerMember ms = true →
        ∃ c ∈ classifyFields ms, c = .pointer ∨ c = .pointerBearing ∨ c = .unread
    | [], h => by cases h
    | m :: rest, h => by
      simp only [anyPointerMember, Bool.or_eq_true] at h
      rcases h with hm | hrest
      · exact ⟨classifyField m, List.mem_cons_self .., classify_pointer_or_unread_of_hasPointer m hm⟩
      · obtain ⟨c, hc, hcp⟩ := classifyFields_pointer_mem rest hrest
        exact ⟨c, List.mem_cons_of_mem _ hc, hcp⟩
end

mutual
  theorem classify_not_unread_of_no_unread :
      ∀ t : FieldTy, hasUnreadMember t = false → classifyField t ≠ .unread
    | .scalar, _ => by decide
    | .pointer, _ => by decide
    | .array e, h => classify_not_unread_of_no_unread e h
    | .unread, h => by cases h
    | .record ms, h =>
      joinCls_not_unread_of_forall (classifyFields ms) (classifyFields_not_unread ms h)

  theorem classifyFields_not_unread :
      ∀ ms : List FieldTy, anyUnreadMember ms = false → ∀ c ∈ classifyFields ms, c ≠ .unread
    | [], _, _, hc => by cases hc
    | m :: rest, h, c, hc => by
      simp only [anyUnreadMember, Bool.or_eq_false_iff] at h
      simp only [classifyFields, List.mem_cons] at hc
      rcases hc with rfl | hcrest
      · exact classify_not_unread_of_no_unread m h.1
      · exact classifyFields_not_unread rest h.2 c hcrest
end

mutual
  theorem classify_pure_scalar :
      ∀ t : FieldTy, isPureScalar t = true →
        classifyField t = .scalar ∨ classifyField t = .custodyFree
    | .scalar, _ => Or.inl rfl
    | .pointer, h => by cases h
    | .array e, h => classify_pure_scalar e h
    | .unread, h => by cases h
    | .record ms, h =>
      Or.inr (joinCls_custody_free_of_all (classifyFields ms) (classifyFields_pure_scalar ms h))

  theorem classifyFields_pure_scalar :
      ∀ ms : List FieldTy, allPureScalar ms = true →
        ∀ c ∈ classifyFields ms, c = .scalar ∨ c = .custodyFree
    | [], _, _, hc => by cases hc
    | m :: rest, h, c, hc => by
      simp only [allPureScalar, Bool.and_eq_true] at h
      simp only [classifyFields, List.mem_cons] at hc
      rcases hc with rfl | hcrest
      · exact classify_pure_scalar m h.1
      · exact classifyFields_pure_scalar rest h.2 c hcrest
end

/-! ## Copy boundary theorems -/

/-- Any record containing a pointer member (direct or nested) refuses whole-record
copy fail-closed, for every destination and source side. -/
theorem record_with_pointer_member_refuses_copy (ms : List FieldTy) (d s : Side)
    (hptr : hasPointerMember (.record ms) = true) :
    decideCopy (classifyField (.record ms)) d s ≠ "admit" := by
  have hcls := classify_pointer_or_unread_of_hasPointer (.record ms) hptr
  rcases hcls with h | h | h <;> rw [h] <;> cases d <;> cases s <;> decide

/-- A well-read record containing a direct pointer member classifies as
`.pointerBearing` and refuses specifically as `"pointer-members"`. -/
theorem direct_pointer_member_refuses_as_pointer_members (ms : List FieldTy) (d s : Side)
    (hmem : .pointer ∈ ms)
    (hno : hasUnreadMember (.record ms) = false) :
    classifyField (.record ms) = .pointerBearing ∧
      decideCopy (classifyField (.record ms)) d s = "pointer-members" := by
  have hnotu : classifyField (.record ms) ≠ .unread :=
    classify_not_unread_of_no_unread (.record ms) hno
  have hcls : classifyField (.record ms) = .pointerBearing := by
    have hjoin := joinCls_eq_pointer_or_unread_of_mem (classifyFields ms)
      ⟨.pointer, by rw [classifyFields_eq_map]; exact List.mem_map_of_mem hmem, Or.inl rfl⟩
    rcases hjoin with hpb | hu
    · exact hpb
    · exact absurd hu hnotu
  refine ⟨hcls, ?_⟩
  rw [hcls]
  cases d <;> cases s <;> decide

/-- A record containing a nested record that holds a pointer member refuses
whole-record copy fail-closed. -/
theorem nested_pointer_member_refuses_copy (outer inner : List FieldTy) (d s : Side)
    (hsub : FieldTy.record inner ∈ outer)
    (hptr : hasPointerMember (.record inner) = true) :
    decideCopy (classifyField (.record outer)) d s ≠ "admit" := by
  apply record_with_pointer_member_refuses_copy outer d s
  change anyPointerMember outer = true
  induction outer with
  | nil => cases hsub
  | cons m rest ih =>
    simp only [List.mem_cons] at hsub
    simp only [anyPointerMember, Bool.or_eq_true]
    rcases hsub with rfl | hrest
    · exact Or.inl hptr
    · exact Or.inr (ih hrest)

/-- Any record containing an unread member (direct or nested) classifies as
`.unread` and refuses fail-closed as `"unread-record"`. -/
theorem unread_member_refuses_copy_fail_closed (ms : List FieldTy) (d s : Side)
    (hunread : hasUnreadMember (.record ms) = true) :
    classifyField (.record ms) = .unread ∧
      decideCopy (classifyField (.record ms)) d s = "unread-record" := by
  have hcls := classify_unread_of_hasUnread (.record ms) hunread
  refine ⟨hcls, ?_⟩
  rw [hcls]
  cases d <;> cases s <;> decide

/-- A pure scalar-only record classifies as `.custodyFree`. -/
theorem pure_scalar_record_is_custody_free (ms : List FieldTy)
    (hpure : allPureScalar ms = true) :
    classifyField (.record ms) = .custodyFree :=
  joinCls_custody_free_of_all (classifyFields ms) (classifyFields_pure_scalar ms hpure)

/-- Positive control: a pure scalar-only record copied between typed sides
(`d ≠ .other`, `s ≠ .other`) is admitted. -/
theorem pure_scalar_record_copy_admitted (ms : List FieldTy) (d s : Side)
    (hpure : allPureScalar ms = true)
    (hd : d ≠ .other) (hs : s ≠ .other) :
    decideCopy (classifyField (.record ms)) d s = "admit" := by
  rw [pure_scalar_record_is_custody_free ms hpure]
  exact (copy_admitted_exactly_when .custodyFree d s).mpr ⟨rfl, hd, hs⟩

/-! ## Braced initializer trees and identity-carrying leaves -/

/-- Recursive tree of a semantic `InitListExpr` (nested braced initializers
and leaf expressions), matching `read_initializer` in
`crates/qcore-c-gateway/src/aggregate_value.rs`. -/
inductive InitTree where
  | leaf (l : Leaf)
  | list (items : List InitTree)
  deriving Repr

mutual
  /-- Whether every leaf in the initializer tree is admitted. -/
  def InitTree.admitted : InitTree → Bool
    | .leaf l => l.admitted
    | .list items => InitTree.allAdmitted items

  def InitTree.allAdmitted : List InitTree → Bool
    | [] => true
    | t :: rest => t.admitted && InitTree.allAdmitted rest
end

mutual
  /-- Flattened list of leaves in the initializer tree, in traversal order. -/
  def InitTree.leaves : InitTree → List Leaf
    | .leaf l => [l]
    | .list items => InitTree.listLeaves items

  def InitTree.listLeaves : List InitTree → List Leaf
    | [] => []
    | t :: rest => t.leaves ++ InitTree.listLeaves rest
end

mutual
  theorem init_admitted_iff_all_leaves_admitted :
      ∀ t : InitTree, t.admitted = true ↔ ∀ l ∈ t.leaves, l.admitted = true
    | .leaf l => by simp [InitTree.admitted, InitTree.leaves]
    | .list items => allAdmitted_iff_listLeaves_admitted items

  theorem allAdmitted_iff_listLeaves_admitted :
      ∀ items : List InitTree,
        InitTree.allAdmitted items = true ↔ ∀ l ∈ InitTree.listLeaves items, l.admitted = true
    | [] => by simp [InitTree.allAdmitted, InitTree.listLeaves]
    | x :: rest => by
      simp only [InitTree.allAdmitted, Bool.and_eq_true, InitTree.listLeaves, List.mem_append]
      have hx := init_admitted_iff_all_leaves_admitted x
      have hrest := allAdmitted_iff_listLeaves_admitted rest
      constructor
      · intro ⟨h1, h2⟩ l hl
        rcases hl with hl1 | hl2
        · exact hx.mp h1 l hl1
        · exact hrest.mp h2 l hl2
      · intro hall
        exact ⟨hx.mpr (fun l hl => hall l (Or.inl hl)),
               hrest.mpr (fun l hl => hall l (Or.inr hl))⟩
end

/-- Any braced initializer tree containing an unadmitted (identity-carrying)
leaf at any depth refuses fail-closed (`admitted = false`). -/
theorem identity_carrying_leaf_refuses_init (t : InitTree) (l : Leaf)
    (hmem : l ∈ t.leaves) (hrefuse : l.admitted = false) :
    t.admitted = false := by
  cases hadm : t.admitted with
  | false => rfl
  | true =>
    have hl := (init_admitted_iff_all_leaves_admitted t).mp hadm l hmem
    rw [hrefuse] at hl
    cases hl

/-- Every named identity-carrying leaf class — address, formal pointer, local
pointer, pointer read, call, pointer-bearing nested aggregate, compound
literal, and other — refuses. -/
theorem named_identity_leaves_refuse :
    Leaf.address.admitted = false ∧
    Leaf.formalPointer.admitted = false ∧
    Leaf.localPointer.admitted = false ∧
    Leaf.pointerRead.admitted = false ∧
    Leaf.call.admitted = false ∧
    Leaf.pointerBearingRecord.admitted = false ∧
    Leaf.compoundLiteral.admitted = false ∧
    Leaf.other.admitted = false := by
  decide

/-- Positive control: a braced initializer tree whose leaves are all zero or
scalar is admitted. -/
theorem zero_and_scalar_init_admitted (t : InitTree)
    (h : ∀ l ∈ t.leaves, l = .zero ∨ l = .scalar) :
    t.admitted = true := by
  rw [init_admitted_iff_all_leaves_admitted]
  intro l hl
  rcases h l hl with rfl | rfl <;> rfl

/-- An admitted braced initializer tree holds no tracked identity under any
runtime identity assignment. -/
theorem admitted_init_tree_holds_no_identity (t : InitTree)
    (assign : Leaf → Option Nat)
    (hadm : t.admitted = true) :
    identities (t.leaves.map fun l => l.denote (assign l)) = [] := by
  have hall := (init_admitted_iff_all_leaves_admitted t).mp hadm
  have hpairs :
      (t.leaves.map fun l => l.denote (assign l)) =
        (t.leaves.map fun l => (l, assign l)).map (fun p => p.1.denote p.2) := by
    simp [List.map_map, Function.comp]
  rw [hpairs]
  apply an_admitted_initializer_holds_no_identity
  intro p hp
  rw [List.mem_map] at hp
  obtain ⟨l, hl, rfl⟩ := hp
  exact hall l hl

theorem exists_refused_leaf_of_not_all :
    ∀ ls : List Leaf, (¬ ∀ l ∈ ls, l.admitted = true) → ∃ l ∈ ls, l.admitted = false
  | [], h => absurd (fun _ hm => by cases hm) h
  | x :: rest, h => by
    cases hx : x.admitted with
    | false => exact ⟨x, List.mem_cons_self .., hx⟩
    | true =>
      have hnotrest : ¬ ∀ l ∈ rest, l.admitted = true := by
        intro hrest
        apply h
        intro l hl
        simp only [List.mem_cons] at hl
        rcases hl with rfl | hr
        · exact hx
        · exact hrest l hr
      obtain ⟨l, hl, hlf⟩ := exists_refused_leaf_of_not_all rest hnotrest
      exact ⟨l, List.mem_cons_of_mem _ hl, hlf⟩

/-- A refused braced initializer tree contains at least one leaf that may carry
a tracked identity (showing the refusal is tight, not vacuous). -/
theorem refused_init_tree_may_carry_identity (t : InitTree)
    (href : t.admitted = false) :
    ∃ l ∈ t.leaves, (l.denote (some 0)).identity = some 0 := by
  have hnotall : ¬ ∀ l ∈ t.leaves, l.admitted = true := by
    intro hall
    have ht := (init_admitted_iff_all_leaves_admitted t).mpr hall
    rw [href] at ht
    cases ht
  obtain ⟨l, hl, hlf⟩ := exists_refused_leaf_of_not_all t.leaves hnotall
  exact ⟨l, hl, an_unadmitted_leaf_may_carry_an_identity l hlf⟩

/-! ## Combined soundness boundary -/

/-- Combined soundness statement for card
`CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES`:
1. Any record with a direct or nested pointer member refuses whole-record copy
   fail-closed (preventing untracked alias creation and double release).
2. Pure scalar-only records remain admitted for whole-record copy between typed
   sides.
3. Any braced initializer containing an identity-carrying leaf refuses
   fail-closed, while zero/scalar initializers remain admitted and carry no
   tracked identity. -/
theorem copy_and_initializer_boundary_soundness
    (msPtr msScalar : List FieldTy) (d s : Side)
    (hptr : hasPointerMember (.record msPtr) = true)
    (hpure : allPureScalar msScalar = true)
    (hd : d ≠ .other) (hs : s ≠ .other)
    (tBad tGood : InitTree) (badLeaf : Leaf)
    (hbadMem : badLeaf ∈ tBad.leaves) (hbadRef : badLeaf.admitted = false)
    (hgood : ∀ l ∈ tGood.leaves, l = .zero ∨ l = .scalar)
    (assign : Leaf → Option Nat) :
    decideCopy (classifyField (.record msPtr)) d s ≠ "admit" ∧
    decideCopy (classifyField (.record msScalar)) d s = "admit" ∧
    tBad.admitted = false ∧
    tGood.admitted = true ∧
    identities (tGood.leaves.map fun l => l.denote (assign l)) = [] := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · exact record_with_pointer_member_refuses_copy msPtr d s hptr
  · exact pure_scalar_record_copy_admitted msScalar d s hpure hd hs
  · exact identity_carrying_leaf_refuses_init tBad badLeaf hbadMem hbadRef
  · exact zero_and_scalar_init_admitted tGood hgood
  · exact admitted_init_tree_holds_no_identity tGood assign
      (zero_and_scalar_init_admitted tGood hgood)

end QCore.AggregatePointerCopyBoundary
