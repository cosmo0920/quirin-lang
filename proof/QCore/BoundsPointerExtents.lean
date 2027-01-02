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

import QCore.IndexExtent

/-!
# Bounds pointer-extents conformance boundary
(card CG16-BOUNDS-POINTER-EXTENTS, gateway rule 11s)

Formalizes the fail-closed conformance boundary over `QCore.IndexExtent`
matching `crates/qcore-c-gateway/src/index_extent.rs` (`target`, `decide_access`,
`call`, `apply_calls`, `record`, `analyze_bounds_c11`) and
`crates/qcore-core/src/index_extent.rs` (`element_access`, `formation`,
`bounds_verdict`).

## Fail-closed boundary (never `.safe`)

1. **Formal pointer parameter with no extent contract** (`int *p; p[0] = 1;`):
   `originExtent .formalParam = none`, so `decideObligation` returns
   `.undecided .missingExtent` (`bounds-missing-extent`), and `functionVerdict`
   never certifies `.safe`.
2. **Pointer loaded from a struct field** (`s->buf[0] = 1;` or `s.buf[0] = 1;`):
   `originExtent .structField = none`, so `decideObligation` returns
   `.undecided .missingExtent` and `functionVerdict` never certifies `.safe`.
3. **Pointer returned by a call with no extent contract** (`get_ptr()[0] = 1;`
   or `int *p = get_ptr(); p[0] = 1;`):
   `originExtent .uncontractedCallReturn = none`, so `decideObligation` returns
   `.undecided .missingExtent` and `functionVerdict` never certifies `.safe`.
4. **Pointer whose extent was lost across an unmodeled step** (or a pointer
   passed as an actual to an uncontracted callee):
   `decideObligation` returns `.undecided .missingExtent` and `functionVerdict`
   never certifies `.safe`.
5. **Out-of-bounds write into a fixed-size automatic array** (`int a[4]; a[4] = 1;`):
   `decideObligation` returns `.outOfBounds`; when definitely reached it
   certifies `.unsafe`, otherwise `.unknown`, and in neither case `.safe`.

## Admitted positive controls (`.safe`)

1. **Fixed-size automatic array with proved constant in-bounds index**
   (`int a[4]; a[2] = 1;`): `elementAccess (some (.const 4)) (.const 2) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
2. **Fixed-size automatic array with proved loop-bounded in-bounds index**
   (`int a[4]; for (int i = 0; i < 4; i++) a[i] = 0;`):
   `elementAccess (some (.const 4)) (.range 0 (.const 4)) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
-/

namespace QCore.BoundsPointerExtents

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   Describes elementAccess formation boundsVerdict
   element_access_sound safe_only_when_every_obligation_discharges
   unsafe_only_for_a_reachable_violation)

/-! ## Pointer origin and established extent -/

/-- Classification of the pointer base at a bounds obligation. -/
inductive PointerOrigin where
  /-- Fixed-size automatic array (`T a[N]`): source-established extent of `len` elements. -/
  | fixedAutoArray (len : Nat)
  /-- Formal pointer parameter (`int *p`) with no bounds contract. -/
  | formalParam
  /-- Pointer loaded from a struct field (`s->buf` / `s.buf`) with no extent. -/
  | structField
  /-- Pointer returned by a call with no extent contract (`get_ptr()`). -/
  | uncontractedCallReturn
  /-- Pointer passed across an unmodeled step that withdrew its non-source extent. -/
  | afterUnmodeledStep
  deriving DecidableEq, Repr

/-- Source-established extent of a pointer origin (`index_extent.rs::target`). -/
def originExtent : PointerOrigin → Option Count
  | .fixedAutoArray len => some (.const len)
  | .formalParam => none
  | .structField => none
  | .uncontractedCallReturn => none
  | .afterUnmodeledStep => none

/-! ## Obligations and outcomes -/

/-- A single bounds obligation recorded in a function body. -/
inductive Obligation where
  /-- Element write/read access `base[idx]` (with reachability flag). -/
  | writeAccess (origin : PointerOrigin) (idx : IndexFact) (reachable : Bool)
  /-- Pointer arithmetic formation `base + offset` (with reachability flag). -/
  | formationOp (origin : PointerOrigin) (offset : IndexFact) (reachable : Bool)
  /-- Passing a pointer actual to a callee that states no bounds contract. -/
  | uncontractedCallActual (origin : PointerOrigin)
  deriving DecidableEq, Repr

/-- Core decision of one obligation (`index_extent.rs::decide_access` and `call`). -/
def decideObligation : Obligation → Decision
  | .writeAccess origin idx _ => elementAccess (originExtent origin) idx
  | .formationOp origin off _ => formation (originExtent origin) off
  | .uncontractedCallActual _ => .undecided .missingExtent

/-- Reachability flag of an obligation. -/
def obligationReachable : Obligation → Bool
  | .writeAccess _ _ r => r
  | .formationOp _ _ r => r
  | .uncontractedCallActual _ => false

/-- Map a `Decision` and reachability flag to a `QCore.IndexExtent.Outcome`
(`index_extent.rs::outcome_of`). -/
def outcomeOf (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided .missingExtent => .unresolved 0
  | .undecided _ => .unresolved 1

/-- Unheld judgement pair `(actual, hypothetical)` for one obligation. -/
def obligationJudgement (o : Obligation) : Outcome × Outcome :=
  let out := outcomeOf (decideObligation o) (obligationReachable o)
  (out, out)

/-- Function-level bounds verdict over a list of obligations and extra
function-level refusal reasons (`QCore.IndexExtent.boundsVerdict`). -/
def functionVerdict (os : List Obligation) (reasons : Nat) : Verdict :=
  boundsVerdict (os.map obligationJudgement) reasons

/-! ## Missing-extent refusal laws -/

theorem formalParam_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation (.writeAccess .formalParam idx r) = .undecided .missingExtent := rfl

theorem structField_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation (.writeAccess .structField idx r) = .undecided .missingExtent := rfl

theorem uncontractedCallReturn_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation (.writeAccess .uncontractedCallReturn idx r) = .undecided .missingExtent := rfl

theorem afterUnmodeledStep_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation (.writeAccess .afterUnmodeledStep idx r) = .undecided .missingExtent := rfl

theorem uncontractedCallActual_missing_extent (origin : PointerOrigin) :
    decideObligation (.uncontractedCallActual origin) = .undecided .missingExtent := rfl

theorem missing_extent_outcome_not_clear (r : Bool) :
    (outcomeOf (.undecided .missingExtent) r).clear = false ∧
      (outcomeOf (.undecided .missingExtent) r).isHeld = false := by
  simp [outcomeOf, Outcome.clear, Outcome.isHeld]

/-! ## Fail-closed function-verdict laws (never `.safe`) -/

/-- Any obligation whose decision is `.undecided .missingExtent` prevents the
function from certifying `.safe`. -/
theorem any_missing_extent_prevents_safe (os : List Obligation) (reasons : Nat)
    (o : Obligation) (ho : o ∈ os) (hd : decideObligation o = .undecided .missingExtent) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  have hmem : obligationJudgement o ∈ os.map obligationJudgement :=
    List.mem_map_of_mem ho
  have hclear := hdis.2 (obligationJudgement o) hmem
  simp [obligationJudgement, hd, outcomeOf, Outcome.clear] at hclear

theorem formalParam_write_never_safe (os : List Obligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : .writeAccess .formalParam idx r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem structField_write_never_safe (os : List Obligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : .writeAccess .structField idx r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem uncontractedCallReturn_write_never_safe (os : List Obligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : .writeAccess .uncontractedCallReturn idx r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem afterUnmodeledStep_write_never_safe (os : List Obligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : .writeAccess .afterUnmodeledStep idx r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem uncontractedCallActual_never_safe (os : List Obligation) (reasons : Nat)
    (origin : PointerOrigin) (ho : .uncontractedCallActual origin ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

/-- An out-of-bounds constant write to a fixed-size automatic array (`i < 0` or
`i ≥ n`) never certifies `.safe`, whether or not reachability is established. -/
theorem oob_fixedArray_write_never_safe (os : List Obligation) (reasons : Nat)
    (n : Nat) (i : Int) (r : Bool) (hoob : ¬ (0 ≤ i ∧ i < (n : Int)))
    (ho : .writeAccess (.fixedAutoArray n) (.const i) r ∈ os) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  have hmem : obligationJudgement (.writeAccess (.fixedAutoArray n) (.const i) r) ∈
      os.map obligationJudgement := List.mem_map_of_mem ho
  have hclear := hdis.2 _ hmem
  have hd : decideObligation (.writeAccess (.fixedAutoArray n) (.const i) r) = .outOfBounds := by
    simp [decideObligation, originExtent, elementAccess, QCore.IndexExtent.contained, hoob]
  simp [obligationJudgement, hd, outcomeOf, Outcome.clear] at hclear

/-- A definitely reachable out-of-bounds constant write to a fixed-size automatic
array certifies `.unsafe`. -/
theorem oob_reachable_fixedArray_write_is_unsafe (os : List Obligation) (reasons : Nat)
    (n : Nat) (i : Int) (hoob : ¬ (0 ≤ i ∧ i < (n : Int)))
    (ho : .writeAccess (.fixedAutoArray n) (.const i) true ∈ os) :
    functionVerdict os reasons = .«unsafe» := by
  have hd : decideObligation (.writeAccess (.fixedAutoArray n) (.const i) true) = .outOfBounds := by
    simp [decideObligation, originExtent, elementAccess, QCore.IndexExtent.contained, hoob]
  have hmem : obligationJudgement (.writeAccess (.fixedAutoArray n) (.const i) true) ∈
      os.map obligationJudgement := List.mem_map_of_mem ho
  have hany : (os.map obligationJudgement).any (fun j => j.1 == .violation true) = true := by
    rw [List.any_eq_true]
    exact ⟨obligationJudgement (.writeAccess (.fixedAutoArray n) (.const i) true), hmem, by
      simp [obligationJudgement, obligationReachable, hd, outcomeOf]⟩
  unfold functionVerdict boundsVerdict
  rw [hany]
  simp [QCore.IndexExtent.decide4]

/-! ## Positive controls and soundness of `.safe` -/

/-- A fixed-size automatic array write with a proved in-bounds constant index
(`0 ≤ i < n`) certifies `.safe`, and its index is sound. -/
theorem fixedArray_const_inBounds_safe (n : Nat) (i : Int) (r : Bool)
    (hin : 0 ≤ i ∧ i < (n : Int)) :
    functionVerdict [.writeAccess (.fixedAutoArray n) (.const i) r] 0 = .safe ∧
      ∀ env v, Describes env (.const i) v → 0 ≤ v ∧ v < (n : Int) := by
  have hd : elementAccess (some (.const n)) (.const i) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hin]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, originExtent, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.const i) v hd hv

/-- A fixed-size automatic array write with a proved loop-bounded index
(`0 ≤ i < n`, `0 < n`) certifies `.safe`, and every loop value is in bounds. -/
theorem fixedArray_loop_inBounds_safe (n : Nat) (r : Bool) (hn : 0 < n) :
    functionVerdict [.writeAccess (.fixedAutoArray n) (.range 0 (.const n)) r] 0 = .safe ∧
      ∀ env v, Describes env (.range 0 (.const n)) v → 0 ≤ v ∧ v < (n : Int) := by
  have hne : n ≠ 0 := by omega
  have hd : elementAccess (some (.const n)) (.range 0 (.const n)) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hne]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, originExtent, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.range 0 (.const n)) v hd hv

/-- Every write obligation in a `.safe` function has an established extent and
decides `.inBounds`. -/
theorem safe_function_implies_every_write_has_extent_and_inBounds
    (os : List Obligation) (reasons : Nat)
    (hsafe : functionVerdict os reasons = .safe) :
    reasons = 0 ∧
      ∀ origin idx r, .writeAccess origin idx r ∈ os →
        originExtent origin ≠ none ∧ elementAccess (originExtent origin) idx = .inBounds := by
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  refine ⟨hdis.1, fun origin idx r ho => ?_⟩
  have hclear := hdis.2 _ (List.mem_map_of_mem ho)
  simp only [obligationJudgement, decideObligation] at hclear
  cases he : originExtent origin with
  | none =>
      simp [he, elementAccess, outcomeOf, Outcome.clear] at hclear
  | some c =>
      have hdec : elementAccess (some c) idx = .inBounds := by
        cases hres : elementAccess (some c) idx with
        | inBounds => rfl
        | outOfBounds => simp [he, hres, outcomeOf, Outcome.clear] at hclear
        | undecided ref =>
            cases ref <;> simp [he, hres, outcomeOf, Outcome.clear] at hclear
      exact ⟨by simp, hdec⟩

/-! ## Concrete conformance boundary vectors -/

/-- `(obligations, reasons, expected verdict)`. -/
def boundaryVectors : List (List Obligation × Nat × Verdict) := [
  -- Negative fail-closed controls: missing extent -> Unknown (never Safe)
  ([.writeAccess .formalParam (.const 0) true], 0, .unknown),
  ([.writeAccess .structField (.const 0) true], 0, .unknown),
  ([.writeAccess .uncontractedCallReturn (.const 0) true], 0, .unknown),
  ([.writeAccess .afterUnmodeledStep (.const 0) true], 0, .unknown),
  ([.uncontractedCallActual (.fixedAutoArray 4)], 0, .unknown),
  -- Out-of-bounds fixed-size array write -> Unsafe when reachable, Unknown otherwise
  ([.writeAccess (.fixedAutoArray 4) (.const 4) true], 0, .«unsafe»),
  ([.writeAccess (.fixedAutoArray 4) (.const 4) false], 0, .unknown),
  -- Positive controls: fixed-size automatic array with proved constant or loop index -> Safe
  ([.writeAccess (.fixedAutoArray 4) (.const 2) true], 0, .safe),
  ([.writeAccess (.fixedAutoArray 4) (.range 0 (.const 4)) false], 0, .safe),
  -- Mixed: one in-bounds fixed array write + one missing-extent write -> Unknown
  ([.writeAccess (.fixedAutoArray 4) (.const 2) true,
    .writeAccess .formalParam (.const 0) true], 0, .unknown)
]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (os, r, v) => functionVerdict os r == v) = true := by
  decide

end QCore.BoundsPointerExtents
