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

import QCore.ReallocCoActual

/-!
# Tolerant co-actuals on reallocating calls (card REALLOC-CO-ACTUAL-TOLERANT-CALLEES, rule 109)

The abstract rule extending `QCore.ReallocCoActual` for contracts declaring
`resource_realloc_reads_before_free(p)` on a `resource_return_reallocated`
declaration (`crates/qcore-c-gateway/src/realloc_co_actual.rs`:
`position_checked`, `tolerant_co_actual_refused`;
`crates/qcore-contract/src/contract_loader.rs`).

Without any `resource_realloc_reads_before_free` clause (`tolerant = []`),
every non-reallocated actual position is checked, reproducing rule 109
(`empty_tolerance_matches_rule_109`). With declared tolerant positions
(e.g., `cfl_sds_cat`'s `str` read before freeing `s`, or `flb_sds_increase`'s
scalar `len` evaluated before the call), those positions are skipped while
every unannotated position—including variadic tails—stays checked fail-closed.
Tolerance never overrides a reallocation validation refusal
(`tolerant_decision_never_admits_validation_refusal`).
-/

namespace QCore.ReallocCoActualTolerant

open QCore.ReallocCoActual

/-- Loader validation for `resource_realloc_reads_before_free(idx)`:
requires a `resource_return_reallocated` result, `idx ≠ reallocParam`, and
a `resource_borrowed` parameter. -/
def validToleranceClause (isRealloc : Bool) (reallocParam : Nat)
    (paramIsBorrowed : Bool) (idx : Nat) : Bool :=
  isRealloc && (idx != reallocParam) && paramIsBorrowed

theorem non_realloc_contract_rejects_tolerance (rp idx : Nat) (b : Bool) :
    validToleranceClause false rp b idx = false := by
  simp [validToleranceClause]

theorem reallocated_param_cannot_be_tolerant (r b : Bool) (rp : Nat) :
    validToleranceClause r rp b rp = false := by
  simp [validToleranceClause]

theorem non_borrowed_param_cannot_be_tolerant (r : Bool) (rp idx : Nat) :
    validToleranceClause r rp false idx = false := by
  simp [validToleranceClause]

/-- `realloc_co_actual::position_checked`. -/
def positionChecked (reallocatedParam : Nat) (tolerant : List Nat) (idx : Nat) : Bool :=
  (idx != reallocatedParam) && !(tolerant.contains idx)

/-- The names collected from all checked actual positions. -/
def checkedReads (reallocatedParam : Nat) (tolerant : List Nat)
    (actuals : List (Nat × List Nat)) : List Nat :=
  (actuals.filter (fun p => positionChecked reallocatedParam tolerant p.1)).flatMap Prod.snd

/-- `realloc_co_actual::tolerant_co_actual_refused`. -/
def refusedTolerant (bs : List (Nat × Nat)) (reallocatedParam : Nat) (p : Nat)
    (tolerant : List Nat) (actuals : List (Nat × List Nat)) : Bool :=
  QCore.ReallocCoActual.refused bs p (checkedReads reallocatedParam tolerant actuals)

/-- Without any tolerance clause, rule 109 checks every non-reallocated actual. -/
theorem empty_tolerance_matches_rule_109 (bs : List (Nat × Nat))
    (rp p : Nat) (actuals : List (Nat × List Nat)) :
    refusedTolerant bs rp p [] actuals =
      QCore.ReallocCoActual.refused bs p
        ((actuals.filter (fun a => a.1 != rp)).flatMap Prod.snd) := by
  simp [refusedTolerant, checkedReads, positionChecked]

/-- An aliased name in an unannotated non-reallocated position is still refused
fail-closed. -/
theorem unannotated_aliased_co_actual_still_refused (bs : List (Nat × Nat))
    (rp p s idx r : Nat) (tolerant : List Nat) (actuals : List (Nat × List Nat))
    (names : List Nat)
    (hbound : bound bs p = some s)
    (hactual : (idx, names) ∈ actuals)
    (hne : idx ≠ rp)
    (hnotTol : idx ∉ tolerant)
    (hr : r ∈ names)
    (halias : bound bs r = some s) :
    refusedTolerant bs rp p tolerant actuals = true := by
  apply a_call_handing_the_callee_its_object_is_refused bs p s r _ hbound _ halias
  simp only [checkedReads, List.mem_flatMap, List.mem_filter]
  refine ⟨(idx, names), ⟨hactual, ?_⟩, hr⟩
  simp [positionChecked, hne, hnotTol]

/-- When every actual mentioning a name bound to `p`'s site is either the
reallocated parameter itself or in `tolerant`, the co-actual rule admits the
call. -/
theorem tolerant_only_co_actual_admitted (bs : List (Nat × Nat))
    (rp p s : Nat) (tolerant : List Nat) (actuals : List (Nat × List Nat))
    (hbound : bound bs p = some s)
    (honly : ∀ idx names r, (idx, names) ∈ actuals → r ∈ names →
      bound bs r = some s → idx = rp ∨ idx ∈ tolerant) :
    refusedTolerant bs rp p tolerant actuals = false := by
  simp only [refusedTolerant, QCore.ReallocCoActual.refused, hbound, List.any_eq_false]
  intro r hr
  simp only [checkedReads, List.mem_flatMap, List.mem_filter] at hr
  rcases hr with ⟨⟨idx, names⟩, ⟨hmem, hchk⟩, hrIn⟩
  simp only [positionChecked, Bool.and_eq_true, bne_iff_ne, Bool.not_eq_true'] at hchk
  rcases hchk with ⟨hne, hnotTol⟩
  intro hEq
  rw [beq_iff_eq] at hEq
  rcases honly idx names r hmem hrIn hEq with rfl | hTol
  · exact hne rfl
  · have hContains : tolerant.contains idx = true := List.contains_iff_mem.mpr hTol
    rw [hContains] at hnotTol
    exact Bool.noConfusion hnotTol

/-- Tolerance never overrides a reallocation validation refusal. -/
theorem tolerant_decision_never_admits_validation_refusal (bs : List (Nat × Nat))
    (rp p : Nat) (tolerant : List Nat) (actuals : List (Nat × List Nat)) :
    decideCoActuals .refuse (refusedTolerant bs rp p tolerant actuals) = .refuse := by
  cases refusedTolerant bs rp p tolerant actuals <;> rfl

/-- If a tolerant call is not refused, no unannotated non-reallocated actual
mentions a name bound to the reallocated object's site. -/
theorem safe_tolerant_call_has_no_unannotated_alias (bs : List (Nat × Nat))
    (rp p s : Nat) (tolerant : List Nat) (actuals : List (Nat × List Nat))
    (hbound : bound bs p = some s)
    (hsafe : refusedTolerant bs rp p tolerant actuals = false) :
    ∀ idx names r, (idx, names) ∈ actuals → idx ≠ rp → idx ∉ tolerant →
      r ∈ names → bound bs r ≠ some s := by
  intro idx names r hmem hne hnotTol hr halias
  have href := unannotated_aliased_co_actual_still_refused
    bs rp p s idx r tolerant actuals names hbound hmem hne hnotTol hr halias
  rw [href] at hsafe
  exact Bool.noConfusion hsafe

/-- Monotonicity: shrinking the tolerant set never turns a refusal into an
admission (removing tolerance is always at least as conservative). -/
theorem subset_tolerance_preserves_refusal (bs : List (Nat × Nat))
    (rp p : Nat) (t1 t2 : List Nat) (actuals : List (Nat × List Nat))
    (hsub : ∀ x, x ∈ t1 → x ∈ t2)
    (href : refusedTolerant bs rp p t2 actuals = true) :
    refusedTolerant bs rp p t1 actuals = true := by
  cases hbound : bound bs p with
  | none =>
      simp [refusedTolerant, QCore.ReallocCoActual.refused, hbound] at href
  | some s =>
      simp only [refusedTolerant, QCore.ReallocCoActual.refused, hbound,
        List.any_eq_true] at href ⊢
      rcases href with ⟨r, hr, hEq⟩
      refine ⟨r, ?_, hEq⟩
      simp only [checkedReads, List.mem_flatMap, List.mem_filter] at hr ⊢
      rcases hr with ⟨⟨idx, names⟩, ⟨hmem, hchk⟩, hrIn⟩
      refine ⟨(idx, names), ⟨hmem, ?_⟩, hrIn⟩
      simp only [positionChecked, Bool.and_eq_true, bne_iff_ne, Bool.not_eq_true'] at hchk ⊢
      refine ⟨hchk.1, ?_⟩
      cases h1 : t1.contains idx with
      | false => rfl
      | true =>
          have hMem1 : idx ∈ t1 := List.contains_iff_mem.mp h1
          have hMem2 : idx ∈ t2 := hsub idx hMem1
          have h2 : t2.contains idx = true := List.contains_iff_mem.mpr hMem2
          rw [h2] at hchk
          exact Bool.noConfusion hchk.2

/-- Shared trace vectors matching `realloc_co_actual::tests::tolerant_trace_vectors_match_lean_model`. -/
def tolerantTraceVectors :
    List (List (Nat × Nat) × Nat × Nat × List Nat × List (Nat × List Nat) × Bool) := [
  ([(0, 1)], 0, 0, [], [(0, [0]), (1, [0]), (2, [])], true),
  ([(0, 1)], 0, 0, [1], [(0, [0]), (1, [0]), (2, [])], false),
  ([(0, 1), (1, 1)], 0, 0, [1], [(0, [0]), (1, [1]), (2, [])], false),
  ([(0, 1)], 0, 0, [1], [(0, [0]), (1, [0]), (2, [0])], true),
  ([(0, 1)], 0, 0, [1], [(0, [0]), (1, [0])], false),
  ([(0, 1), (1, 1)], 0, 0, [1, 2], [(0, [0]), (1, [0]), (2, [0]), (3, [1])], true)
]

theorem tolerant_trace_vectors_hold :
    tolerantTraceVectors.all
      (fun (bs, rp, p, tol, actuals, expected) =>
        refusedTolerant bs rp p tol actuals == expected) = true := by
  decide

end QCore.ReallocCoActualTolerant
