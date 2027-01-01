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
# Guard-Conditioned CallStatus Join & Return Lower-Bound Narrowing (`QCore.GuardedCallStatusJoin`)

Formalizes the soundness of card **GUARDED-CALL-STATUS-JOIN** in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`:

1. `narrowLowerBound lo edge`: narrowing a proven return lower bound `x ≥ lo`
   by a branch edge (`ret != lo`, `ret >= c`, `ret > c`, `ret == c`) preserves
   `x ≥ narrowLowerBound lo edge`.
2. `lowerBoundImplies lo fact`: if `x ≥ lo` and `lowerBoundImplies lo fact = true`,
   then `fact.holds x = true`.
3. `flb_sp_do_witness`: starting from `lo = -1` (`sp_process_data`), filtering
   `ret != -1` yields `lo = 0`, filtering `ret != 0` yields `lo = 1`, and
   `lowerBoundImplies 1 (Gt 0) = true`.
4. `guardedStatusPromote_requires_guard_unchanged`: when a guard base may have
   been mutated (`guardOk = false`), no guarded status is promoted (fail-closed).
-/

namespace QCore.GuardedCallStatusJoin

inductive RelOp where
  | eq
  | ne
  | lt
  | le
  | gt
  | ge
  deriving DecidableEq, Repr

structure RetRel where
  op : RelOp
  k : Int
  deriving DecidableEq, Repr

def RetRel.holds (r : RetRel) (x : Int) : Bool :=
  match r.op with
  | .eq => decide (x = r.k)
  | .ne => decide (x ≠ r.k)
  | .lt => decide (x < r.k)
  | .le => decide (x ≤ r.k)
  | .gt => decide (x > r.k)
  | .ge => decide (x ≥ r.k)

/-- Narrow a lower bound `lo` (`x ≥ lo`) under an observed branch edge `edge`. -/
def narrowLowerBound (lo : Int) (edge : RetRel) : Int :=
  match edge.op with
  | .ne => if edge.k == lo then lo + 1 else lo
  | .ge => max lo edge.k
  | .gt => max lo (edge.k + 1)
  | .eq => max lo edge.k
  | .lt => lo
  | .le => lo

/-- Whether `x ≥ lo` guarantees `fact.holds x = true`. -/
def lowerBoundImplies (lo : Int) (fact : RetRel) : Bool :=
  match fact.op with
  | .gt => decide (lo > fact.k)
  | .ge => decide (lo ≥ fact.k)
  | .ne => decide (lo > fact.k)
  | _ => false

theorem narrowLowerBound_sound (lo x : Int) (edge : RetRel)
    (hlo : x ≥ lo) (hedge : edge.holds x = true) :
    x ≥ narrowLowerBound lo edge := by
  cases edge with
  | mk op k =>
    cases op <;> simp [narrowLowerBound, RetRel.holds] at hedge ⊢ <;> omega

theorem lowerBoundImplies_sound (lo x : Int) (fact : RetRel)
    (hlo : x ≥ lo) (himp : lowerBoundImplies lo fact = true) :
    fact.holds x = true := by
  cases fact with
  | mk op k =>
    cases op <;> simp [lowerBoundImplies, RetRel.holds] at himp ⊢ <;> omega

/-- Exact `flb_sp_do` witness: `lo = -1` narrowed by `ret != -1` then `ret != 0`
yields `lo = 1`, which implies `ret > 0`. -/
theorem flb_sp_do_witness :
    let lo1 := narrowLowerBound (-1) ⟨.ne, -1⟩
    let lo2 := narrowLowerBound lo1 ⟨.ne, 0⟩
    lo1 = 0 ∧ lo2 = 1 ∧ lowerBoundImplies lo2 ⟨.gt, 0⟩ = true := by
  decide

/-- Negative control: if `lo = -2`, filtering `ret != -1` and `ret != 0` does NOT
advance `lo` past `-2` and does NOT imply `ret > 0`. -/
theorem negative_control_lo_minus_two :
    let lo1 := narrowLowerBound (-2) ⟨.ne, -1⟩
    let lo2 := narrowLowerBound lo1 ⟨.ne, 0⟩
    lo2 = -2 ∧ lowerBoundImplies lo2 ⟨.gt, 0⟩ = false := by
  decide

/-- Guarded status promotion requires the guard to remain unchanged across the join. -/
def guardedStatusPromote (guardOk : Bool) (lo : Int) (fact : RetRel) : Bool :=
  guardOk && lowerBoundImplies lo fact

theorem guardedStatusPromote_requires_guard_unchanged (lo : Int) (fact : RetRel) :
    guardedStatusPromote false lo fact = false := rfl

theorem guardedStatusPromote_sound (x lo : Int) (fact : RetRel)
    (hlo : x ≥ lo) (hp : guardedStatusPromote true lo fact = true) :
    fact.holds x = true := by
  simp [guardedStatusPromote] at hp
  exact lowerBoundImplies_sound lo x fact hlo hp

/-- Singleton interval refinement `[lo, hi]` with `lo = hi = v` implies
`fact.holds x = true` whenever `lo ≤ x ≤ hi`, `notNarrowed = true`, and
`fact.holds v = true`. Models two-sided sequential guards such as
`if (ret > 0) continue; if (ret < 0) goto invalid;` (`oauth2_jwks_parse_json`). -/
def singletonRefinementImplies (notNarrowed : Bool) (lo hi : Option Int)
    (fact : RetRel) : Bool :=
  match notNarrowed, lo, hi with
  | true, some l, some h => decide (l = h) && fact.holds l
  | _, _, _ => false

theorem singletonRefinementImplies_sound (x : Int) (lo hi : Option Int) (fact : RetRel)
    (hlo : match lo with | some l => l ≤ x | none => True)
    (hhi : match hi with | some h => x ≤ h | none => True)
    (himp : singletonRefinementImplies true lo hi fact = true) :
    fact.holds x = true := by
  cases lo with
  | none => simp [singletonRefinementImplies] at himp
  | some l =>
    cases hi with
    | none => simp [singletonRefinementImplies] at himp
    | some h =>
      simp [singletonRefinementImplies] at himp
      rcases himp with ⟨rfl, hfact⟩
      have hx : x = l := by omega
      subst hx
      exact hfact

theorem singletonRefinementImplies_fail_closed_narrowed (lo hi : Option Int) (fact : RetRel) :
    singletonRefinementImplies false lo hi fact = false := rfl

/-- Exact `oauth2_jwks_parse_json` witness: `ret > 0` excluded (`hi = 0`) and
`ret < 0` excluded (`lo = 0`) yields singleton `[0, 0]`, implying `ret == 0`. -/
theorem oauth2_jwks_parse_json_witness :
    singletonRefinementImplies true (some 0) (some 0) ⟨.eq, 0⟩ = true := by
  decide

/-- Negative control: `[0, 1]` or `(-inf, 0]` does NOT imply `ret == 0`. -/
theorem singletonRefinement_negative_controls :
    singletonRefinementImplies true (some 0) (some 1) ⟨.eq, 0⟩ = false ∧
    singletonRefinementImplies true none (some 0) ⟨.eq, 0⟩ = false := by
  decide

end QCore.GuardedCallStatusJoin
