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
# Owned call result stores into records with inline unions and through union paths
(card W44-CALL-RESULT-UNION-PATH)

The abstract model of `crates/qcore-c-gateway/src/call_result_union_path.rs`
and its hooks in `typed_field_access.rs` and `aggregate_store.rs`.

Two narrow, fail-closed admissions for O04-B08's aggregate store:

1. **Plain member of a `struct` holding an inline aggregate**
   (`alteration->user = rd_strdup(username)`). Distinct top-level members of a
   `struct` occupy disjoint storage (C11 6.7.2.1p15), so skipping an inline
   aggregate (`union { ... } u;`) preserves the top-level plain pointer members
   without admitting any member inside the inline aggregate.
2. **Named union member path under single-arm exclusivity**
   (`b->u.str = rd_strdup(s)` and `rko->rko_u.err.errstr = rd_strdup(buf)`).
   All arms of a union overlap in storage (C11 6.7.2.1p16), so a write through
   another arm clobbers the linked identity. The path is admitted only when the
   enclosing record is a single `struct` definition, the union path denotes a
   single pointer, every evaluated mention of `BASE->U` in the body selects the
   same arm (never another arm, never the whole union or whole struct arm), and
   no address `&BASE->U...` is taken.

## What this is not

A model of C tokenisation, Clang, or the gateway's full transfer function. The
two Rust decisions (`admits_plain_member_in_inline_union_record` and
`admits_union_path_member`) are bound to `admitsPlain` and `admitsUnionPath` by
`tests/vectors/call_result_union_path.vectors.json`
(`QCore.Vectors.CallResultUnionPathVectors`). Faithful tokenisation is trust
boundary 28.
-/

namespace QCore.CallResultUnionPath

/-! ## Part 1: Plain members of a `struct` holding an inline aggregate -/

/-- A top-level member declaration of a `struct` body. -/
inductive TopMember where
  /-- A top-level plain single-pointer member (disjoint from inline aggregates). -/
  | plainPtr (name : String)
  /-- A top-level plain non-pointer member. -/
  | plainOther (name : String)
  /-- A cleanly delimited inline `struct`/`union`/`enum` `{ ... }`. -/
  | inlineAggregate (name : Option String)
  /-- Any unreadable top-level declaration (bitfield, `=`, unparsed declarator). -/
  | unreadable
  deriving DecidableEq, Repr

def TopMember.isInlineAggregate : TopMember → Bool
  | .inlineAggregate _ => true
  | _ => false

/-- Extract top-level plain pointer member names from a `struct` body,
    skipping inline aggregates and failing closed on any `unreadable` member. -/
def readPlainPointers : List TopMember → Option (List String)
  | [] => some []
  | .unreadable :: _ => none
  | .inlineAggregate _ :: rest => readPlainPointers rest
  | .plainOther _ :: rest => readPlainPointers rest
  | .plainPtr name :: rest => (readPlainPointers rest).map (name :: ·)

/-- Decision 1 (bound to Rust `admits_plain_member_in_inline_union_record`). -/
def admitsPlain (singleStructDef bodyValid plainSinglePtr : Bool) : Bool :=
  singleStructDef && bodyValid && plainSinglePtr

/-- Every premise of `admitsPlain` is necessary (fail-closed). -/
theorem admitsPlain_fails_closed (s b p : Bool) (h : admitsPlain s b p = true) :
    s = true ∧ b = true ∧ p = true := by
  cases s <;> cases b <;> cases p <;> simp [admitsPlain] at h ⊢

/-- A top-level `union` tag or ambiguous record (`singleStructDef = false`)
    admits no plain member. -/
theorem union_record_is_refused (b p : Bool) :
    admitsPlain false b p = false := rfl

/-- Any unreadable top-level member refuses the whole record. -/
theorem unreadable_member_refuses_record (body : List TopMember)
    (h : TopMember.unreadable ∈ body) : readPlainPointers body = none := by
  induction body with
  | nil => cases h
  | cons d rest ih =>
    cases d with
    | unreadable => rfl
    | inlineAggregate _ =>
      exact ih (by cases h with | tail _ h => exact h)
    | plainOther _ =>
      exact ih (by cases h with | tail _ h => exact h)
    | plainPtr _ =>
      simp only [readPlainPointers]
      rw [ih (by cases h with | tail _ h => exact h)]
      rfl

/-- Skipping inline aggregates preserves every top-level plain pointer member:
    the reading equals reading the same body with its inline aggregates removed. -/
theorem inline_aggregate_disjoint_from_plain_members (body : List TopMember) :
    readPlainPointers body =
      readPlainPointers (body.filter fun d => !d.isInlineAggregate) := by
  induction body with
  | nil => rfl
  | cons d rest ih =>
    cases d with
    | unreadable => rfl
    | inlineAggregate _ =>
      rw [List.filter_cons_of_neg (by simp [TopMember.isInlineAggregate])]
      exact ih
    | plainOther _ =>
      rw [List.filter_cons_of_pos (by rfl)]
      exact ih
    | plainPtr _ =>
      rw [List.filter_cons_of_pos (by rfl)]
      simp only [readPlainPointers]
      rw [ih]

/-- Every member returned by `readPlainPointers` is a top-level `plainPtr`
    declaration — never an inline aggregate or a member inside one. -/
theorem read_plain_pointer_is_top_level (body : List TopMember)
    (ptrs : List String) (h : readPlainPointers body = some ptrs)
    (name : String) (hn : name ∈ ptrs) : TopMember.plainPtr name ∈ body := by
  induction body generalizing ptrs with
  | nil =>
    simp only [readPlainPointers, Option.some.injEq] at h
    subst h; cases hn
  | cons d rest ih =>
    cases d with
    | unreadable => simp [readPlainPointers] at h
    | inlineAggregate _ =>
      exact List.mem_cons_of_mem _ (ih ptrs h hn)
    | plainOther _ =>
      exact List.mem_cons_of_mem _ (ih ptrs h hn)
    | plainPtr n =>
      simp only [readPlainPointers] at h
      cases hr : readPlainPointers rest with
      | none => rw [hr] at h; cases h
      | some restPtrs =>
        rw [hr] at h
        simp only [Option.map_some, Option.some.injEq] at h
        subst h
        cases hn with
        | head => exact List.mem_cons_self
        | tail _ hmem => exact List.mem_cons_of_mem _ (ih restPtrs hr hmem)

/-! ## Part 2: Union member paths under single-arm exclusivity -/

/-- Decision 2 (bound to Rust `admits_union_path_member`). -/
def admitsUnionPath (singleStructDef bodyValid unionPathSinglePtr
    exclusiveArm noAddressTaken : Bool) : Bool :=
  singleStructDef && bodyValid && unionPathSinglePtr && exclusiveArm && noAddressTaken

/-- Every premise of `admitsUnionPath` is necessary (fail-closed). -/
theorem admitsUnionPath_fails_closed (s b u e a : Bool)
    (h : admitsUnionPath s b u e a = true) :
    s = true ∧ b = true ∧ u = true ∧ e = true ∧ a = true := by
  cases s <;> cases b <;> cases u <;> cases e <;> cases a <;>
    simp [admitsUnionPath] at h ⊢

/-- An access to a union member `BASE->U` in the function body. -/
inductive UnionAccess where
  /-- Access to a specific `(arm, subField)` of the union (for a direct arm,
      `subField = arm`; for a struct arm `U.ARM.SUB`, `arm = ARM`, `subField = SUB`). -/
  | armField (arm : String) (subField : String)
  /-- A bare union access (`BASE->U = ...`), whole struct-arm access
      (`BASE->U.ARM = ...`), or address-of (`&BASE->U...`). -/
  | wholeOrAddress
  deriving DecidableEq, Repr

/-- Whole-body single-arm exclusivity predicate for arm `a`. -/
def isExclusiveArm (a : String) (accesses : List UnionAccess) : Bool :=
  accesses.all fun
    | .armField arm _ => arm == a
    | .wholeOrAddress => false

/-- Any access to a different union arm `b ≠ a` breaks exclusivity. -/
theorem other_arm_access_breaks_exclusivity (a b sub : String)
    (accesses : List UnionAccess) (hne : b ≠ a)
    (hmem : UnionAccess.armField b sub ∈ accesses) :
    isExclusiveArm a accesses = false := by
  unfold isExclusiveArm
  rw [List.all_eq_false]
  exact ⟨.armField b sub, hmem, by simp [hne]⟩

/-- Any bare union access or address-of breaks exclusivity. -/
theorem whole_or_address_breaks_exclusivity (a : String)
    (accesses : List UnionAccess)
    (hmem : UnionAccess.wholeOrAddress ∈ accesses) :
    isExclusiveArm a accesses = false := by
  unfold isExclusiveArm
  rw [List.all_eq_false]
  exact ⟨.wholeOrAddress, hmem, by simp⟩

/-! ### Overlapping union storage and custody preservation -/

/-- Custody state of the linked leaf identity inside a union cell. -/
inductive CellState where
  /-- Empty (no owned identity linked). -/
  | empty
  /-- Linked to owned identity `id` under active `(arm, leaf)`. -/
  | linked (arm : String) (leaf : String) (id : Nat)
  /-- Clobbered by an overlapping union arm write or external alias: any
      previously linked owned identity is leaked/lost. -/
  | clobbered
  deriving DecidableEq, Repr

/-- Effect of one union access/write on a union cell holding `(arm, leaf)`.
    Writing a different arm clobbers the cell; writing a disjoint sibling field
    of the *same* `struct` arm preserves the link; writing the same `(arm, leaf)`
    replaces the link (keeping the old identity owed). -/
def stepCell (cell : CellState) (acc : UnionAccess) (newId : Option Nat) :
    CellState × Option Nat :=
  match cell, acc with
  | .clobbered, _ => (.clobbered, none)
  | _, .wholeOrAddress => (.clobbered, none)
  | .empty, .armField arm sub =>
      match newId with
      | some id => (.linked arm sub id, none)
      | none => (.empty, none)
  | .linked curArm curLeaf curId, .armField arm sub =>
      if arm != curArm then
        -- Overlapping union arm write: clobbers the linked identity!
        (.clobbered, some curId)
      else if sub != curLeaf then
        -- Disjoint sibling field of the same struct arm: link preserved!
        (.linked curArm curLeaf curId, none)
      else
        -- Overwrite of the exact same leaf: old identity stays owed!
        match newId with
        | some id => (.linked curArm curLeaf id, some curId)
        | none => (.empty, some curId)

/-- Writing through an overlapping union arm `b ≠ a` clobbers the linked
    identity and exposes the leaked `id`. -/
theorem overlapping_arm_write_clobbers_link (a b leaf sub : String) (id : Nat)
    (newId : Option Nat) (hne : b ≠ a) :
    stepCell (.linked a leaf id) (.armField b sub) newId = (.clobbered, some id) := by
  simp [stepCell, hne]

/-- Under single-arm exclusivity, a write to a disjoint sibling field `sub ≠ leaf`
    of the *same* struct arm `a` preserves the linked identity intact. -/
theorem exclusive_arm_preserves_link_across_sibling_writes
    (a leaf sub : String) (id : Nat) (newId : Option Nat) (hsub : sub ≠ leaf) :
    stepCell (.linked a leaf id) (.armField a sub) newId = (.linked a leaf id, none) := by
  simp [stepCell, hsub]

/-- Overwriting the same union leaf with a second owned call result never
    silently discharges the first owned identity: `some oldId` is returned. -/
theorem overwriting_same_leaf_keeps_old_identity_owed
    (a leaf : String) (oldId newId : Nat) :
    stepCell (.linked a leaf oldId) (.armField a leaf) (some newId) =
      (.linked a leaf newId, some oldId) := by
  simp [stepCell]

/-- Non-vacuity: both decision routes admit valid witnesses. -/
theorem non_vacuity :
    admitsPlain true true true = true ∧
    admitsUnionPath true true true true true = true := by
  decide

end QCore.CallResultUnionPath
