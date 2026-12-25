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
# C11 §6.5(7) Strict-Aliasing Distinct-Struct-Type Disjointness (Card U17)

Formalizes C11 §6.5(7) effective-type strict-aliasing disjointness for pointer
arguments pointing to distinct named `struct` types (`QCore.DistinctTypeDisjointness`),
directly unblocking the final base-aliasing step for Rule 11rb field-invariance
across calls (`flb_storage.c`, `flb_help.c`, `flb_sp.c`).

Matching `crates/qcore-contract/src/distinct_type_disjointness.rs`
(`PointeeKind`, `TypeRelation`, `AliasDecision`, `Verdict`, `flip_relation`,
`may_alias_under_c11`, `decide_alias`, `compose_decision`, `decide_arg_list`,
`decision_verdict`); the decision vectors Rust reads are single-sourced in
`crates/qcore-c-gateway/tests/vectors/distinct_type_disjointness.vectors.json`,
generated as `QCore.Vectors.DistinctTypeDisjointnessVectors`.

## Fail-closed C11 §6.5(7) semantics

* Two pointer expressions with pointee kinds `k1`, `k2` and structural type
  relation `rel` are provably `AliasDecision.disjoint` **if and only if**:
  1. `k1 = PointeeKind.namedStruct`,
  2. `k2 = PointeeKind.namedStruct`, and
  3. `rel = TypeRelation.distinctUnrelated` (distinct struct tags and neither
     struct directly or transitively embeds the other as a member).
* In all other cases — any character type (`char`/`signed char`/`unsigned char`,
  C11 §6.5(7) bullet 6), `void *` (type-erased), any `union` type (C11 §6.5(7)
  bullet 5), any unknown/unclassified type, same struct type (bullet 1), direct
  or nested member embedding in either direction (bullet 5), or unknown type
  relation — the evaluator returns `AliasDecision.possibleAlias` (fail-closed
  `Verdict.unknown`).
-/

namespace QCore.DistinctTypeDisjointness

/-- Canonical classification of a C pointer's pointee type after stripping
top-level qualifiers (`const`/`volatile`/`restrict`) and resolving `typedef`s. -/
inductive PointeeKind where
  /-- A named C `struct` tag type (e.g., `struct cio_chunk`, `struct flb_config`). -/
  | namedStruct
  /-- A C `union` type (may alias any of its members under C11 §6.5(7) bullet 5). -/
  | unionType
  /-- A C character type (`char`, `signed char`, `unsigned char`; C11 §6.5(7) bullet 6). -/
  | charType
  /-- `void` (`void *` / `const void *`, type-erased generic pointer). -/
  | voidType
  /-- Any unknown, incomplete, scalar-non-char, or unclassified type (fail-closed). -/
  | unknownType
  deriving DecidableEq, Repr

/-- Structural relationship between two pointee types `T1` and `T2` in the
translation unit's closed type environment. -/
inductive TypeRelation where
  /-- Distinct named types where neither directly nor transitively embeds the other. -/
  | distinctUnrelated
  /-- Identical canonical type (`T1 = T2`). -/
  | sameType
  /-- `T1` directly or transitively contains a member of type `T2`. -/
  | leftEmbedsRight
  /-- `T2` directly or transitively contains a member of type `T1`. -/
  | rightEmbedsLeft
  /-- Type definitions are incomplete/opaque or embedding cannot be ruled out. -/
  | unknownRelation
  deriving DecidableEq, Repr

/-- Aliasing decision for a pair of pointer arguments under C11 §6.5(7). -/
inductive AliasDecision where
  /-- Provably non-aliasing under C11 §6.5(7) effective-type rules. -/
  | disjoint
  /-- Aliasing cannot be ruled out (fail-closed). -/
  | possibleAlias
  deriving DecidableEq, Repr

/-- Fail-closed verdict mapping for an aliasing obligation. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Swap the orientation of a `TypeRelation` when swapping the two pointers. -/
def flipRelation : TypeRelation → TypeRelation
  | .distinctUnrelated => .distinctUnrelated
  | .sameType => .sameType
  | .leftEmbedsRight => .rightEmbedsLeft
  | .rightEmbedsLeft => .leftEmbedsRight
  | .unknownRelation => .unknownRelation

/-- C11 §6.5(7) conservative aliasing allowance predicate: returns `true` iff
C11 §6.5(7) effective-type rules (or fail-closed handling of `void`/unknown)
permit an object accessed through `k1*` and an object accessed through `k2*`
with relation `rel` to overlap in storage. -/
def mayAliasUnderC11 (k1 k2 : PointeeKind) (rel : TypeRelation) : Bool :=
  match k1, k2, rel with
  | .namedStruct, .namedStruct, .distinctUnrelated => false
  | _, _, _ => true

/-- Decide whether two pointer arguments with pointee kinds `k1`, `k2` and type
relation `rel` are provably disjoint under C11 §6.5(7) strict aliasing. -/
def decideAlias (k1 k2 : PointeeKind) (rel : TypeRelation) : AliasDecision :=
  match k1, k2, rel with
  | .namedStruct, .namedStruct, .distinctUnrelated => .disjoint
  | _, _, _ => .possibleAlias

/-- Conjunction of two aliasing decisions: `disjoint` iff both are `disjoint`. -/
def composeDecision (d1 d2 : AliasDecision) : AliasDecision :=
  match d1, d2 with
  | .disjoint, .disjoint => .disjoint
  | _, _ => .possibleAlias

/-- Evaluate aliasing disjointness of a guarded base pointer against a list of
call-argument pointer checks. Every argument must be provably `disjoint`. -/
def decideArgList (args : List (PointeeKind × PointeeKind × TypeRelation)) : AliasDecision :=
  args.foldr (fun entry acc => composeDecision (decideAlias entry.1 entry.2.1 entry.2.2) acc) .disjoint

/-- Map an `AliasDecision` to a fail-closed `Verdict`. -/
def decisionVerdict : AliasDecision → Verdict
  | .disjoint => .safe
  | .possibleAlias => .unknown

-- ============================================================================
-- Section 1: Relation orientation and symmetry
-- ============================================================================

theorem flip_relation_involutive (r : TypeRelation) :
    flipRelation (flipRelation r) = r := by
  cases r <;> rfl

theorem flip_relation_distinct_unrelated :
    flipRelation .distinctUnrelated = .distinctUnrelated := rfl

theorem flip_relation_same_type :
    flipRelation .sameType = .sameType := rfl

theorem flip_relation_unknown :
    flipRelation .unknownRelation = .unknownRelation := rfl

theorem decide_alias_symm (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias k2 k1 (flipRelation rel) = decideAlias k1 k2 rel := by
  cases k1 <;> cases k2 <;> cases rel <;> rfl

theorem may_alias_c11_symm (k1 k2 : PointeeKind) (rel : TypeRelation) :
    mayAliasUnderC11 k2 k1 (flipRelation rel) = mayAliasUnderC11 k1 k2 rel := by
  cases k1 <;> cases k2 <;> cases rel <;> rfl

-- ============================================================================
-- Section 2: Exact characterization & fail-closed refusal theorems
-- ============================================================================

theorem decide_alias_named_structs_distinct :
    decideAlias .namedStruct .namedStruct .distinctUnrelated = .disjoint := rfl

theorem decide_alias_disjoint_iff (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 k2 rel = .disjoint ↔
      k1 = .namedStruct ∧ k2 = .namedStruct ∧ rel = .distinctUnrelated := by
  cases k1 <;> cases k2 <;> cases rel <;> simp [decideAlias]

theorem char_left_always_possible_alias (k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias .charType k2 rel = .possibleAlias := by
  cases k2 <;> cases rel <;> rfl

theorem char_right_always_possible_alias (k1 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 .charType rel = .possibleAlias := by
  cases k1 <;> cases rel <;> rfl

theorem void_left_always_possible_alias (k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias .voidType k2 rel = .possibleAlias := by
  cases k2 <;> cases rel <;> rfl

theorem void_right_always_possible_alias (k1 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 .voidType rel = .possibleAlias := by
  cases k1 <;> cases rel <;> rfl

theorem union_left_always_possible_alias (k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias .unionType k2 rel = .possibleAlias := by
  cases k2 <;> cases rel <;> rfl

theorem union_right_always_possible_alias (k1 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 .unionType rel = .possibleAlias := by
  cases k1 <;> cases rel <;> rfl

theorem unknown_left_always_possible_alias (k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias .unknownType k2 rel = .possibleAlias := by
  cases k2 <;> cases rel <;> rfl

theorem unknown_right_always_possible_alias (k1 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 .unknownType rel = .possibleAlias := by
  cases k1 <;> cases rel <;> rfl

theorem same_type_always_possible_alias (k1 k2 : PointeeKind) :
    decideAlias k1 k2 .sameType = .possibleAlias := by
  cases k1 <;> cases k2 <;> rfl

theorem left_embeds_right_always_possible_alias (k1 k2 : PointeeKind) :
    decideAlias k1 k2 .leftEmbedsRight = .possibleAlias := by
  cases k1 <;> cases k2 <;> rfl

theorem right_embeds_left_always_possible_alias (k1 k2 : PointeeKind) :
    decideAlias k1 k2 .rightEmbedsLeft = .possibleAlias := by
  cases k1 <;> cases k2 <;> rfl

theorem unknown_relation_always_possible_alias (k1 k2 : PointeeKind) :
    decideAlias k1 k2 .unknownRelation = .possibleAlias := by
  cases k1 <;> cases k2 <;> rfl

-- ============================================================================
-- Section 3: C11 §6.5(7) soundness and concrete storage non-interference
-- ============================================================================

theorem decide_alias_c11_soundness (k1 k2 : PointeeKind) (rel : TypeRelation)
    (h : decideAlias k1 k2 rel = .disjoint) :
    mayAliasUnderC11 k1 k2 rel = false := by
  cases k1 <;> cases k2 <;> cases rel <;> simp_all [decideAlias, mayAliasUnderC11]

theorem decide_alias_disjoint_iff_not_may_alias (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decideAlias k1 k2 rel = .disjoint ↔ mayAliasUnderC11 k1 k2 rel = false := by
  cases k1 <;> cases k2 <;> cases rel <;> simp [decideAlias, mayAliasUnderC11]

/-- Abstract byte-addressable store mapping addresses (`Nat`) to stored values (`Int`). -/
abbrev Store := Nat → Int

/-- Store update at address `addr` with value `v`. -/
def writeStore (s : Store) (addr : Nat) (v : Int) : Store :=
  fun a => if a = addr then v else s a

/-- C11 §6.5(7) effective-type conformance predicate for two simultaneously
dereferenced addresses `a1` (via `k1*`) and `a2` (via `k2*`) with relation `rel`:
two conforming accesses may refer to the same address only if `mayAliasUnderC11`
permits aliasing. -/
def c11ConformingPair (k1 k2 : PointeeKind) (rel : TypeRelation) (a1 a2 : Nat) : Prop :=
  a1 = a2 → mayAliasUnderC11 k1 k2 rel = true

theorem disjoint_implies_distinct_addresses
    (k1 k2 : PointeeKind) (rel : TypeRelation) (a1 a2 : Nat)
    (hDisj : decideAlias k1 k2 rel = .disjoint)
    (hConf : c11ConformingPair k1 k2 rel a1 a2) :
    a1 ≠ a2 := by
  intro hEq
  have hTrue : mayAliasUnderC11 k1 k2 rel = true := hConf hEq
  have hFalse : mayAliasUnderC11 k1 k2 rel = false := decide_alias_c11_soundness k1 k2 rel hDisj
  rw [hFalse] at hTrue
  cases hTrue

theorem disjoint_storage_write_preserves_other
    (s : Store) (k1 k2 : PointeeKind) (rel : TypeRelation)
    (a1 a2 : Nat) (v : Int)
    (hDisj : decideAlias k1 k2 rel = .disjoint)
    (hConf : c11ConformingPair k1 k2 rel a1 a2) :
    writeStore s a1 v a2 = s a2 := by
  have hNe : a1 ≠ a2 := disjoint_implies_distinct_addresses k1 k2 rel a1 a2 hDisj hConf
  have hNeSymm : a2 ≠ a1 := fun h => hNe h.symm
  simp [writeStore, hNeSymm]

-- ============================================================================
-- Section 4: Precision-order monotonicity (forgetting never promotes)
-- ============================================================================

/-- Precision order on `PointeeKind`: `unknownType` is the least precise kind. -/
def kindLe (k1 k2 : PointeeKind) : Prop :=
  k1 = .unknownType ∨ k1 = k2

/-- Precision order on `TypeRelation`: `unknownRelation` is the least precise relation. -/
def relLe (r1 r2 : TypeRelation) : Prop :=
  r1 = .unknownRelation ∨ r1 = r2

/-- Precision/fail-closed order on `AliasDecision`: `possibleAlias ≤ disjoint`. -/
def decisionLe (d1 d2 : AliasDecision) : Prop :=
  d1 = .possibleAlias ∨ d1 = d2

theorem kind_le_refl (k : PointeeKind) : kindLe k k :=
  Or.inr rfl

theorem kind_le_trans {k1 k2 k3 : PointeeKind}
    (h12 : kindLe k1 k2) (h23 : kindLe k2 k3) : kindLe k1 k3 := by
  rcases h12 with rfl | rfl
  · exact Or.inl rfl
  · exact h23

theorem rel_le_refl (r : TypeRelation) : relLe r r :=
  Or.inr rfl

theorem rel_le_trans {r1 r2 r3 : TypeRelation}
    (h12 : relLe r1 r2) (h23 : relLe r2 r3) : relLe r1 r3 := by
  rcases h12 with rfl | rfl
  · exact Or.inl rfl
  · exact h23

theorem decision_le_refl (d : AliasDecision) : decisionLe d d :=
  Or.inr rfl

theorem decide_alias_monotone
    {k1' k1 k2' k2 : PointeeKind} {rel' rel : TypeRelation}
    (hk1 : kindLe k1' k1) (hk2 : kindLe k2' k2) (hrel : relLe rel' rel) :
    decisionLe (decideAlias k1' k2' rel') (decideAlias k1 k2 rel) := by
  rcases hk1 with rfl | rfl
  · rw [unknown_left_always_possible_alias]; exact Or.inl rfl
  · rcases hk2 with rfl | rfl
    · rw [unknown_right_always_possible_alias]; exact Or.inl rfl
    · rcases hrel with rfl | rfl
      · rw [unknown_relation_always_possible_alias]; exact Or.inl rfl
      · exact Or.inr rfl

theorem forgetting_left_kind_never_promotes (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decisionLe (decideAlias .unknownType k2 rel) (decideAlias k1 k2 rel) :=
  decide_alias_monotone (Or.inl rfl) (kind_le_refl k2) (rel_le_refl rel)

theorem forgetting_right_kind_never_promotes (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decisionLe (decideAlias k1 .unknownType rel) (decideAlias k1 k2 rel) :=
  decide_alias_monotone (kind_le_refl k1) (Or.inl rfl) (rel_le_refl rel)

theorem forgetting_relation_never_promotes (k1 k2 : PointeeKind) (rel : TypeRelation) :
    decisionLe (decideAlias k1 k2 .unknownRelation) (decideAlias k1 k2 rel) :=
  decide_alias_monotone (kind_le_refl k1) (kind_le_refl k2) (Or.inl rfl)

-- ============================================================================
-- Section 5: Composition across multiple call arguments & verdict mapping
-- ============================================================================

theorem compose_decision_comm (d1 d2 : AliasDecision) :
    composeDecision d1 d2 = composeDecision d2 d1 := by
  cases d1 <;> cases d2 <;> rfl

theorem compose_decision_assoc (d1 d2 d3 : AliasDecision) :
    composeDecision (composeDecision d1 d2) d3 =
      composeDecision d1 (composeDecision d2 d3) := by
  cases d1 <;> cases d2 <;> cases d3 <;> rfl

theorem compose_decision_idem (d : AliasDecision) :
    composeDecision d d = d := by
  cases d <;> rfl

theorem compose_decision_possible_alias_absorbs_left (d : AliasDecision) :
    composeDecision .possibleAlias d = .possibleAlias := by
  cases d <;> rfl

theorem compose_decision_disjoint_iff (d1 d2 : AliasDecision) :
    composeDecision d1 d2 = .disjoint ↔ d1 = .disjoint ∧ d2 = .disjoint := by
  cases d1 <;> cases d2 <;> simp [composeDecision]

theorem decide_arg_list_nil :
    decideArgList [] = .disjoint := rfl

theorem decide_arg_list_cons
    (x : PointeeKind × PointeeKind × TypeRelation)
    (xs : List (PointeeKind × PointeeKind × TypeRelation)) :
    decideArgList (x :: xs) =
      composeDecision (decideAlias x.1 x.2.1 x.2.2) (decideArgList xs) := rfl

theorem decide_arg_list_disjoint_iff
    (xs : List (PointeeKind × PointeeKind × TypeRelation)) :
    decideArgList xs = .disjoint ↔
      ∀ x ∈ xs, decideAlias x.1 x.2.1 x.2.2 = .disjoint := by
  induction xs with
  | nil => simp [decideArgList]
  | cons x xs ih =>
    rw [decide_arg_list_cons, compose_decision_disjoint_iff, ih]
    simp

theorem decide_arg_list_append
    (xs ys : List (PointeeKind × PointeeKind × TypeRelation)) :
    decideArgList (xs ++ ys) =
      composeDecision (decideArgList xs) (decideArgList ys) := by
  induction xs with
  | nil =>
    rw [List.nil_append, decide_arg_list_nil]
    cases decideArgList ys <;> rfl
  | cons x xs ih =>
    rw [List.cons_append, decide_arg_list_cons, decide_arg_list_cons, ih, compose_decision_assoc]

theorem decision_verdict_safe_iff (d : AliasDecision) :
    decisionVerdict d = .safe ↔ d = .disjoint := by
  cases d <;> simp [decisionVerdict]

theorem decision_verdict_possible_alias_is_unknown :
    decisionVerdict .possibleAlias = .unknown := rfl

-- ============================================================================
-- Section 6: Exhaustive finite-domain completeness
-- ============================================================================

def allPointeeKinds : List PointeeKind :=
  [.namedStruct, .unionType, .charType, .voidType, .unknownType]

def allTypeRelations : List TypeRelation :=
  [.distinctUnrelated, .sameType, .leftEmbedsRight, .rightEmbedsLeft, .unknownRelation]

def allAliasDecisions : List AliasDecision :=
  [.disjoint, .possibleAlias]

def allAliasInputs : List (PointeeKind × PointeeKind × TypeRelation) :=
  allPointeeKinds.flatMap fun k1 =>
    allPointeeKinds.flatMap fun k2 =>
      allTypeRelations.map fun rel => (k1, k2, rel)

theorem all_pointee_kinds_complete (k : PointeeKind) :
    k ∈ allPointeeKinds := by
  cases k <;> decide

theorem all_type_relations_complete (r : TypeRelation) :
    r ∈ allTypeRelations := by
  cases r <;> decide

theorem all_alias_decisions_complete (d : AliasDecision) :
    d ∈ allAliasDecisions := by
  cases d <;> decide

theorem all_alias_inputs_count :
    allAliasInputs.length = 125 := by
  rfl

theorem all_alias_inputs_complete (k1 k2 : PointeeKind) (r : TypeRelation) :
    (k1, k2, r) ∈ allAliasInputs := by
  simp only [allAliasInputs, List.mem_flatMap, List.mem_map]
  exact ⟨k1, all_pointee_kinds_complete k1, k2, all_pointee_kinds_complete k2,
    r, all_type_relations_complete r, rfl⟩

end QCore.DistinctTypeDisjointness
