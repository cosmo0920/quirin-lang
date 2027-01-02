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

import QCore.LayoutExtents

/-!
# `container_of` list-lookup conformance boundary
(card CG17-CONTAINER-OF-LIST-LOOKUPS, gateway rule 11u)

Formalizes the fail-closed conformance boundary over `QCore.LayoutExtents`
matching `crates/qcore-c-gateway/src/layout_extents.rs`
(`container_of`, `member_provenance`, `container_shape`) and the route-G
adapter `crates/qcore-c-gateway/src/legacy_layout_extents.rs`
(`container_base`, `container_of_statement`, `container_of_return`).

## Fail-closed boundary (never `.safe`)

1. **Formal list-link pointer** (`struct Link *link` passed as a parameter and
   subtracted by `__builtin_offsetof(struct Node, link)`):
   `member_provenance` yields `.unestablished` (`not-a-member-address`), so
   `containerOf` yields `.unestablished` and the verdict stays `.unknown`.
2. **Loaded list head link** (`head->next` or a local initialized from
   `head->next`): `member_provenance` yields `.unestablished`, so the verdict
   stays `.unknown`.
3. **Unproven `container_of` followed by release** (`q_free(n)`): because the
   `container_of` binding itself is unestablished, the statement refuses and
   the function verdict stays `.unknown`.
4. **Mutated, addressed, shadowed, or non-automatic provenance locals**:
   `member_provenance` refuses (`written`, `shadowed`, `not-automatic`), so
   the verdict stays `.unknown`.
5. **Record or member path mismatch** (between cast target, `offsetof` record,
   and established member provenance): `container_base` / `containerOf` yields
   `.recordMismatch` or `.memberMismatch`, staying `.unknown`.

## Admitted positive controls (`.safe`)

1. **Direct `struct Node *` member access and direct `q_alloc()` / `q_free()`**
   without unproven `container_of`: `.directAdmitted`, verdict `.safe`.
2. **Established member provenance** (`&x->link` or an unmodified automatic
   local initialized to `&x->link`, with matching target record, offset record,
   and member path): `.enclosing base`, verdict `.safe`, backed by
   `QCore.LayoutExtents.the_round_trip_returns_the_enclosing_object`.
-/

namespace QCore.ContainerOfListLookups

open QCore.LayoutExtents
  (Provenance ContainerDecision Verdict containerOf memberAddress
   the_round_trip_returns_the_enclosing_object)

/-! ## Verdict join -/

/-- Fail-closed join on conformance verdicts (`safe < unknown`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .safe, .safe => .safe
  | _, _ => .unknown

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_unknown_left (b : Verdict) :
    joinVerdict .unknown b = .unknown := by
  cases b <;> rfl

theorem joinVerdict_unknown_right (a : Verdict) :
    joinVerdict a .unknown = .unknown := by
  cases a <;> rfl

/-! ## Pointer provenance extraction (`layout_extents::member_provenance`) -/

/-- Classification of the pointer operand passed to `container_of`, matching
`layout_extents::member_provenance`. -/
inductive PointerSource where
  /-- Direct member address `&x->m…` written in the `container_of` operand. -/
  | directMemberAddr (base record : Nat) (path : List Nat)
  /-- Automatic local pointer whose only write is an initializer `&x->m…`,
  with `x` unshadowed and neither local nor `x` written or addressed. -/
  | unmodifiedLocalMemberAddr (base record : Nat) (path : List Nat)
  /-- Formal parameter of link type (`struct Link *link`): no enclosing
  record provenance is established. -/
  | formalLinkParam
  /-- Loaded list link (`head->next`): element identity is not established by
  member provenance. -/
  | listHeadNextLoad
  /-- Local initialized from a list lookup or other non-member expression. -/
  | localFromListLookup
  /-- Local or base written or addressed after initialization. -/
  | writtenOrAddressedLocal
  /-- Base name shadowed in the function. -/
  | shadowedLocal
  /-- Non-automatic (`static` / external) local. -/
  | nonAutomaticLocal
  deriving DecidableEq, Repr

/-- `layout_extents::member_provenance`: only direct `&x->m…` or an
unmodified, unshadowed automatic local initialized to `&x->m…` establishes
`Provenance.memberOf`; every list-lookup or unverified source stays
`Provenance.unestablished`. -/
def establishProvenance : PointerSource → Provenance
  | .directMemberAddr base record path => .memberOf base record path
  | .unmodifiedLocalMemberAddr base record path => .memberOf base record path
  | .formalLinkParam => .unestablished
  | .listHeadNextLoad => .unestablished
  | .localFromListLookup => .unestablished
  | .writtenOrAddressedLocal => .unestablished
  | .shadowedLocal => .unestablished
  | .nonAutomaticLocal => .unestablished

theorem formal_link_unestablished :
    establishProvenance .formalLinkParam = .unestablished := rfl

theorem list_head_next_unestablished :
    establishProvenance .listHeadNextLoad = .unestablished := rfl

theorem local_from_list_lookup_unestablished :
    establishProvenance .localFromListLookup = .unestablished := rfl

theorem written_or_addressed_unestablished :
    establishProvenance .writtenOrAddressedLocal = .unestablished := rfl

/-! ## `container_of` decision (`legacy_layout_extents::container_base`) -/

/-- `legacy_layout_extents::container_base`: checks that the `offsetof`
record matches the cast target record before delegating to
`QCore.LayoutExtents.containerOf`. -/
def evaluateContainerOf (src : PointerSource) (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) : ContainerDecision :=
  if offsetRecord ≠ targetRecord then
    .recordMismatch
  else
    containerOf (establishProvenance src) targetRecord offsetPath

theorem offset_record_mismatch_refused (src : PointerSource) (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) (h : offsetRecord ≠ targetRecord) :
    evaluateContainerOf src targetRecord offsetRecord offsetPath = .recordMismatch := by
  simp [evaluateContainerOf, h]

theorem unestablished_source_never_encloses (src : PointerSource) (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) (h : establishProvenance src = .unestablished) :
    ∀ base, evaluateContainerOf src targetRecord offsetRecord offsetPath ≠ .enclosing base := by
  intro base
  unfold evaluateContainerOf
  by_cases hrec : offsetRecord ≠ targetRecord
  · simp [hrec]
  · simp [hrec, h, containerOf]

/-! ## Statement and function conformance boundary -/

/-- Classification of a lookup or access form at the CG17 `container_of`
conformance boundary. -/
inductive LookupForm where
  /-- Direct `struct Node *` member access (`n->val = 1;`) or direct
  `q_alloc()` / `q_free()` without unproven `container_of`. -/
  | directStructAccess
  /-- `container_of` expression used to bind or return an enclosing pointer. -/
  | containerOfLookup (src : PointerSource) (targetRecord offsetRecord : Nat)
      (offsetPath : List Nat)
  /-- `container_of` expression followed by a resource release (`q_free(n)`). -/
  | containerOfThenRelease (src : PointerSource) (targetRecord offsetRecord : Nat)
      (offsetPath : List Nat)
  deriving DecidableEq, Repr

/-- Outcome of evaluating one lookup form at the conformance boundary. -/
inductive LookupOutcome where
  | directAdmitted
  | containerDecision (d : ContainerDecision)
  deriving DecidableEq, Repr

/-- Evaluate one lookup form. -/
def evaluateLookup : LookupForm → LookupOutcome
  | .directStructAccess => .directAdmitted
  | .containerOfLookup src target offsetRec path =>
      .containerDecision (evaluateContainerOf src target offsetRec path)
  | .containerOfThenRelease src target offsetRec path =>
      .containerDecision (evaluateContainerOf src target offsetRec path)

/-- Verdict of a single lookup outcome: only `.directAdmitted` or
`.containerDecision (.enclosing _)` certifies `.safe`; `.unestablished`,
`.recordMismatch`, and `.memberMismatch` all stay `.unknown`. -/
def boundaryVerdict : LookupOutcome → Verdict
  | .directAdmitted => .safe
  | .containerDecision (.enclosing _) => .safe
  | .containerDecision .unestablished => .unknown
  | .containerDecision .recordMismatch => .unknown
  | .containerDecision .memberMismatch => .unknown

/-- Function-level verdict across all lookup forms in a function. -/
def functionBoundaryVerdict (outcomes : List LookupOutcome) : Verdict :=
  outcomes.foldl (fun acc o => joinVerdict acc (boundaryVerdict o)) .safe

private theorem foldl_join_unknown (xs : List LookupOutcome) :
    xs.foldl (fun acc o => joinVerdict acc (boundaryVerdict o)) .unknown = .unknown := by
  induction xs with
  | nil => rfl
  | cons x rest ih =>
      simp only [List.foldl, joinVerdict_unknown_left]
      exact ih

theorem functionBoundaryVerdict_safe_iff (xs : List LookupOutcome) :
    functionBoundaryVerdict xs = .safe ↔ ∀ x ∈ xs, boundaryVerdict x = .safe := by
  unfold functionBoundaryVerdict
  induction xs with
  | nil => simp
  | cons x rest ih =>
      simp only [List.foldl]
      cases hx : boundaryVerdict x with
      | safe =>
          simp only [joinVerdict]
          constructor
          · intro h y hy
            rcases List.mem_cons.mp hy with rfl | hy'
            · exact hx
            · exact ih.mp h y hy'
          · intro h
            exact ih.mpr (fun y hy => h y (List.mem_cons_of_mem x hy))
      | unknown =>
          rw [joinVerdict_unknown_right, foldl_join_unknown]
          constructor
          · intro h; cases h
          · intro h
            have := h x (List.mem_cons_self ..)
            rw [hx] at this
            cases this

/-! ## Boundary theorems: negative and positive controls -/

/-- Negative control: `container_of` over a formal list-link pointer
(`struct Link *link`) stays `.unknown`. -/
theorem formal_link_container_of_stays_unknown (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) :
    boundaryVerdict
      (evaluateLookup (.containerOfLookup .formalLinkParam targetRecord offsetRecord offsetPath)) =
      .unknown := by
  unfold evaluateLookup evaluateContainerOf
  by_cases h : offsetRecord ≠ targetRecord
  · simp [h, boundaryVerdict]
  · simp [h, establishProvenance, containerOf, boundaryVerdict]

/-- Negative control: `container_of` over a loaded list head link
(`head->next`) stays `.unknown`. -/
theorem list_head_next_container_of_stays_unknown (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) :
    boundaryVerdict
      (evaluateLookup (.containerOfLookup .listHeadNextLoad targetRecord offsetRecord offsetPath)) =
      .unknown := by
  unfold evaluateLookup evaluateContainerOf
  by_cases h : offsetRecord ≠ targetRecord
  · simp [h, boundaryVerdict]
  · simp [h, establishProvenance, containerOf, boundaryVerdict]

/-- Negative control: `container_of` over a local initialized from a list
lookup stays `.unknown`. -/
theorem local_list_lookup_container_of_stays_unknown (targetRecord offsetRecord : Nat)
    (offsetPath : List Nat) :
    boundaryVerdict
      (evaluateLookup
        (.containerOfLookup .localFromListLookup targetRecord offsetRecord offsetPath)) =
      .unknown := by
  unfold evaluateLookup evaluateContainerOf
  by_cases h : offsetRecord ≠ targetRecord
  · simp [h, boundaryVerdict]
  · simp [h, establishProvenance, containerOf, boundaryVerdict]

/-- Negative control: `container_of` over an unestablished pointer followed
by `q_free(n)` stays `.unknown`. -/
theorem container_of_unestablished_then_release_stays_unknown (src : PointerSource)
    (targetRecord offsetRecord : Nat) (offsetPath : List Nat)
    (h : establishProvenance src = .unestablished) :
    boundaryVerdict
      (evaluateLookup (.containerOfThenRelease src targetRecord offsetRecord offsetPath)) =
      .unknown := by
  unfold evaluateLookup evaluateContainerOf
  by_cases hrec : offsetRecord ≠ targetRecord
  · simp [hrec, boundaryVerdict]
  · simp [hrec, h, containerOf, boundaryVerdict]

/-- Negative control: a mismatched member path stays `.unknown`. -/
theorem member_mismatch_stays_unknown (base record : Nat) (srcPath offsetPath : List Nat)
    (hne : srcPath ≠ offsetPath) :
    boundaryVerdict
      (evaluateLookup
        (.containerOfLookup (.directMemberAddr base record srcPath) record record offsetPath)) =
      .unknown := by
  simp [evaluateLookup, evaluateContainerOf, establishProvenance, containerOf, hne,
    boundaryVerdict]

/-- Negative control: a mismatched record stays `.unknown`. -/
theorem record_mismatch_stays_unknown (base srcRecord targetRecord : Nat) (path : List Nat)
    (hne : srcRecord ≠ targetRecord) :
    boundaryVerdict
      (evaluateLookup
        (.containerOfLookup (.directMemberAddr base srcRecord path) targetRecord targetRecord path)) =
      .unknown := by
  simp [evaluateLookup, evaluateContainerOf, establishProvenance, containerOf, hne,
    boundaryVerdict]

/-- Positive control: direct `struct Node *` member access and direct
`q_alloc()` / `q_free()` certify `.safe`. -/
theorem direct_struct_access_certifies_safe :
    boundaryVerdict (evaluateLookup .directStructAccess) = .safe := rfl

/-- Positive control: `container_of` over an established direct member
address `&x->link` with matching record and path certifies `.safe`. -/
theorem established_member_container_of_certifies_safe (base record : Nat) (path : List Nat) :
    boundaryVerdict
      (evaluateLookup (.containerOfLookup (.directMemberAddr base record path) record record path)) =
      .safe := by
  simp [evaluateLookup, evaluateContainerOf, establishProvenance, containerOf, boundaryVerdict]

/-- Any unestablished `container_of` outcome in a function prevents `.safe`. -/
theorem any_unestablished_in_function_prevents_safe (xs : List LookupOutcome)
    (h : LookupOutcome.containerDecision .unestablished ∈ xs) :
    functionBoundaryVerdict xs = .unknown := by
  cases hfv : functionBoundaryVerdict xs with
  | unknown => rfl
  | safe =>
      have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ h
      cases this

/-- Any record or member mismatch outcome in a function prevents `.safe`. -/
theorem any_mismatch_in_function_prevents_safe (xs : List LookupOutcome)
    (h : LookupOutcome.containerDecision .recordMismatch ∈ xs ∨
         LookupOutcome.containerDecision .memberMismatch ∈ xs) :
    functionBoundaryVerdict xs = .unknown := by
  cases hfv : functionBoundaryVerdict xs with
  | unknown => rfl
  | safe =>
      rcases h with hrec | hmem
      · have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ hrec
        cases this
      · have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ hmem
        cases this

/-- End-to-end soundness: if a function certifies `.safe` at the `container_of`
conformance boundary, then every `containerOfLookup` in it had matching
`offsetRecord = targetRecord` and established member provenance, and by
`QCore.LayoutExtents.the_round_trip_returns_the_enclosing_object` subtracting
the member offset recovers the enclosing object's address. -/
theorem safe_function_implies_enclosing_round_trip
    (addr : Nat → Nat) (offsetOf : Nat → List Nat → Nat)
    (forms : List LookupForm)
    (hsafe : functionBoundaryVerdict (forms.map evaluateLookup) = .safe)
    (src : PointerSource) (targetRecord offsetRecord : Nat) (offsetPath : List Nat)
    (hmem : LookupForm.containerOfLookup src targetRecord offsetRecord offsetPath ∈ forms) :
    offsetRecord = targetRecord ∧
      ∃ base, establishProvenance src = .memberOf base targetRecord offsetPath ∧
        memberAddress addr offsetOf base targetRecord offsetPath -
          offsetOf targetRecord offsetPath = addr base := by
  have hout : evaluateLookup (.containerOfLookup src targetRecord offsetRecord offsetPath) ∈
      forms.map evaluateLookup := List.mem_map.mpr ⟨_, hmem, rfl⟩
  have hbv := (functionBoundaryVerdict_safe_iff _).mp hsafe _ hout
  simp only [evaluateLookup] at hbv
  unfold evaluateContainerOf at hbv
  by_cases hrec : offsetRecord ≠ targetRecord
  · simp [hrec, boundaryVerdict] at hbv
  · have hreq : offsetRecord = targetRecord := Classical.not_not.mp hrec
    simp only [hrec, ite_false] at hbv
    cases hdec : containerOf (establishProvenance src) targetRecord offsetPath with
    | enclosing base =>
        have hp := QCore.LayoutExtents.an_enclosing_answer_has_its_premise
          (establishProvenance src) targetRecord offsetPath base hdec
        exact ⟨hreq, base, hp, by simp [memberAddress]⟩
    | unestablished => rw [hdec] at hbv; cases hbv
    | recordMismatch => rw [hdec] at hbv; cases hbv
    | memberMismatch => rw [hdec] at hbv; cases hbv

/-! ## Concrete conformance vectors -/

/-- Concrete boundary vectors covering negative and positive controls:
`(form, expectedVerdict)`. -/
def boundaryVectors : List (LookupForm × Verdict) :=
  [ -- Negative controls: formal list-link pointer
    (.containerOfLookup .formalLinkParam 1 1 [2], .unknown)
    -- Negative controls: loaded list head link (head->next)
  , (.containerOfLookup .listHeadNextLoad 1 1 [2], .unknown)
    -- Negative control: local initialized from head->next
  , (.containerOfLookup .localFromListLookup 1 1 [2], .unknown)
    -- Negative controls: container_of followed by q_free(n)
  , (.containerOfThenRelease .formalLinkParam 1 1 [2], .unknown)
  , (.containerOfThenRelease .listHeadNextLoad 1 1 [2], .unknown)
    -- Negative controls: written/addressed, shadowed, non-automatic local
  , (.containerOfLookup .writtenOrAddressedLocal 1 1 [2], .unknown)
  , (.containerOfLookup .shadowedLocal 1 1 [2], .unknown)
  , (.containerOfLookup .nonAutomaticLocal 1 1 [2], .unknown)
    -- Negative controls: record mismatch and member mismatch
  , (.containerOfLookup (.directMemberAddr 7 1 [2]) 1 1 [3], .unknown)
  , (.containerOfLookup (.directMemberAddr 7 1 [2]) 4 4 [2], .unknown)
  , (.containerOfLookup (.directMemberAddr 7 1 [2]) 1 4 [2], .unknown)
    -- Positive control: direct struct Node * access / direct q_alloc/q_free
  , (.directStructAccess, .safe)
    -- Positive controls: established member provenance round trip
  , (.containerOfLookup (.directMemberAddr 7 1 [2]) 1 1 [2], .safe)
  , (.containerOfLookup (.unmodifiedLocalMemberAddr 7 1 [2]) 1 1 [2], .safe)
  , (.containerOfThenRelease (.directMemberAddr 7 1 [2]) 1 1 [2], .safe) ]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (f, v) => boundaryVerdict (evaluateLookup f) == v) = true := by
  decide

end QCore.ContainerOfListLookups
