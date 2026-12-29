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
# Relational Difference-Bound / Octagon Refinement Kernel (`QCore.OctagonRefinement`)

Formal Lean 4 parity model for `qcore_core::octagon_refinement::OctagonRefinementType`:
- Signed-variable Difference Bound Matrix (DBM) representation of octagonal
  constraints (`x - y ≤ c`, `x + y ≤ c`, `-x - y ≤ c`, `lo ≤ x ≤ hi`)
- Soundness of Floyd-Warshall transitive closure (`x - y ≤ c1 ∧ y - z ≤ c2 → x - z ≤ c1 + c2`)
- Soundness of integer tightening (`2 * x ≤ c → x ≤ c / 2`)
- Soundness of 3-variable sum-bound entailment (`offset + len ≤ cap`) and
  `remaining = total - written` buffer-loop invariants
- Soundness of conservative CFG `join` over octagonal states
- Fail-closed `unknown` verdict when unconstrained or infeasible
-/

namespace QCore.OctagonRefinement

/-- Fail-closed kernel verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Signed variable vertex in the octagonal DBM (`+v` or `-v`). -/
inductive SignedVar (V : Type) where
  | pos : V → SignedVar V
  | neg : V → SignedVar V
  deriving DecidableEq, Repr

/-- Evaluate a signed variable under an integer valuation `ρ`. -/
def evalSigned {V : Type} (ρ : V → Int) : SignedVar V → Int
  | .pos v => ρ v
  | .neg v => -(ρ v)

/-- Octagonal DBM state over variable type `V`:
`bound u v = some c` represents the constraint `evalSigned ρ u - evalSigned ρ v ≤ c`;
`bound u v = none` represents `+∞` (unconstrained). -/
structure OctagonState (V : Type) where
  bound : SignedVar V → SignedVar V → Option Int
  infeasible : Bool

/-- Unconstrained (top) octagon state. -/
def OctagonState.top (V : Type) : OctagonState V where
  bound := fun _ _ => none
  infeasible := false

/-- Concrete satisfaction semantics: `ρ` satisfies `oct` iff `oct` is feasible
and every finite DBM entry holds under `ρ`. -/
def OctagonState.satisfies {V : Type} (oct : OctagonState V) (ρ : V → Int) : Prop :=
  oct.infeasible = false ∧
  ∀ u v c, oct.bound u v = some c → evalSigned ρ u - evalSigned ρ v ≤ c

/-- Conservative CFG join of two octagonal states: keeps only bounds present
in both branches, widened to `max c1 c2`. -/
def OctagonState.join {V : Type} (a b : OctagonState V) : OctagonState V where
  bound := fun u v =>
    match a.bound u v, b.bound u v with
    | some c1, some c2 => some (if c1 ≥ c2 then c1 else c2)
    | _, _ => none
  infeasible := a.infeasible && b.infeasible

/-- Single Floyd-Warshall relaxation step for `(u, v)` through intermediate `k`. -/
def relaxBound (cur : Option Int) (ik kj : Option Int) : Option Int :=
  match ik, kj with
  | some c1, some c2 =>
    match cur with
    | some c0 => some (if c1 + c2 < c0 then c1 + c2 else c0)
    | none => some (c1 + c2)
  | _, _ => cur

/-- Fail-closed difference entailment `a - b ≤ c`. -/
def entailsDiffLe {V : Type} (oct : OctagonState V) (a b : V) (c : Int) : Verdict :=
  if oct.infeasible then .unknown
  else
    match oct.bound (.pos a) (.pos b) with
    | some ub =>
      if ub ≤ c then .safe
      else
        match oct.bound (.pos b) (.pos a) with
        | some negLb => if c + negLb < 0 then .unsafe_ else .unknown
        | none => .unknown
    | none =>
      match oct.bound (.pos b) (.pos a) with
      | some negLb => if c + negLb < 0 then .unsafe_ else .unknown
      | none => .unknown

/-- Fail-closed 2-variable sum entailment `a + b ≤ c`. -/
def entailsSumLe {V : Type} (oct : OctagonState V) (a b : V) (c : Int) : Verdict :=
  if oct.infeasible then .unknown
  else
    match oct.bound (.pos a) (.neg b) with
    | some ub =>
      if ub ≤ c then .safe
      else
        match oct.bound (.neg a) (.pos b) with
        | some negLb => if c + negLb < 0 then .unsafe_ else .unknown
        | none => .unknown
    | none =>
      match oct.bound (.neg a) (.pos b) with
      | some negLb => if c + negLb < 0 then .unsafe_ else .unknown
      | none => .unknown

/-- Unary lower bound extracted from `(-v) - (+v) ≤ c` (`-2v ≤ c`). -/
def lowerBound {V : Type} (oct : OctagonState V) (v : V) : Option Int :=
  match oct.bound (.neg v) (.pos v) with
  | some c => some (-(c / 2))
  | none => none

/-- Unary upper bound extracted from `(+v) - (-v) ≤ c` (`2v ≤ c`). -/
def upperBound {V : Type} (oct : OctagonState V) (v : V) : Option Int :=
  match oct.bound (.pos v) (.neg v) with
  | some c => some (c / 2)
  | none => none

/-- Fail-closed 3-variable sum entailment `a + b ≤ cap` (`offset + len ≤ cap`). -/
def entailsSumLeVar {V : Type} (oct : OctagonState V) (a b cap : V) : Verdict :=
  if oct.infeasible then .unknown
  else
    let safe1 : Bool :=
      match oct.bound (.pos a) (.neg b), lowerBound oct cap with
      | some ub, some capLo => decide (ub ≤ capLo)
      | _, _ => false
    let safe2 : Bool :=
      match oct.bound (.pos a) (.pos cap), upperBound oct b with
      | some d, some hiB => decide (d + hiB ≤ 0)
      | _, _ => false
    let safe3 : Bool :=
      match oct.bound (.pos b) (.pos cap), upperBound oct a with
      | some d, some hiA => decide (d + hiA ≤ 0)
      | _, _ => false
    if safe1 || safe2 || safe3 then .safe
    else
      let unsafe1 : Bool :=
        match oct.bound (.neg a) (.pos b), upperBound oct cap with
        | some negLb, some capHi => decide (capHi + negLb < 0)
        | _, _ => false
      let unsafe2 : Bool :=
        match oct.bound (.pos cap) (.pos a), lowerBound oct b with
        | some d, some loB => decide (d < loB)
        | _, _ => false
      let unsafe3 : Bool :=
        match oct.bound (.pos cap) (.pos b), lowerBound oct a with
        | some d, some loA => decide (d < loA)
        | _, _ => false
      if unsafe1 || unsafe2 || unsafe3 then .unsafe_
      else .unknown

/-! ## Soundness Theorems -/

/-- Transitive closure soundness: `x - y ≤ c1 ∧ y - z ≤ c2 → x - z ≤ c1 + c2`. -/
theorem transitive_closure_sound (x y z c1 c2 : Int)
    (h1 : x - y ≤ c1) (h2 : y - z ≤ c2) :
    x - z ≤ c1 + c2 := by
  omega

/-- DBM Floyd-Warshall relaxation preserves satisfaction for every valuation `ρ`. -/
theorem relaxBound_sound {V : Type} (oct : OctagonState V) (ρ : V → Int)
    (hsat : oct.satisfies ρ) (u k v : SignedVar V) (c : Int)
    (hrel : relaxBound (oct.bound u v) (oct.bound u k) (oct.bound k v) = some c) :
    evalSigned ρ u - evalSigned ρ v ≤ c := by
  unfold relaxBound at hrel
  cases huk : oct.bound u k with
  | none =>
    simp [huk] at hrel
    exact hsat.2 u v c hrel
  | some c1 =>
    cases hkv : oct.bound k v with
    | none =>
      simp [huk, hkv] at hrel
      exact hsat.2 u v c hrel
    | some c2 =>
      have h1 := hsat.2 u k c1 huk
      have h2 := hsat.2 k v c2 hkv
      cases huv : oct.bound u v with
      | none =>
        simp [huk, hkv, huv] at hrel
        omega
      | some c0 =>
        have h0 := hsat.2 u v c0 huv
        simp [huk, hkv, huv] at hrel
        split at hrel <;> omega

/-- Integer tightening soundness: `2 * x ≤ c → x ≤ c / 2` (floor division). -/
theorem int_tightening_upper_sound (x c : Int) (h : x - (-x) ≤ c) :
    x ≤ c / 2 := by
  omega

/-- Integer tightening lower-bound soundness: `-x - x ≤ c → -(c / 2) ≤ x`. -/
theorem int_tightening_lower_sound (x c : Int) (h : (-x) - x ≤ c) :
    -(c / 2) ≤ x := by
  omega

theorem upperBound_sound {V : Type} (oct : OctagonState V) (ρ : V → Int)
    (hsat : oct.satisfies ρ) (v : V) (hi : Int) (h : upperBound oct v = some hi) :
    ρ v ≤ hi := by
  unfold upperBound at h
  cases hb : oct.bound (.pos v) (.neg v) with
  | none => simp [hb] at h
  | some c =>
    simp [hb] at h
    have hsat' := hsat.2 (.pos v) (.neg v) c hb
    simp [evalSigned] at hsat'
    omega

theorem lowerBound_sound {V : Type} (oct : OctagonState V) (ρ : V → Int)
    (hsat : oct.satisfies ρ) (v : V) (lo : Int) (h : lowerBound oct v = some lo) :
    lo ≤ ρ v := by
  unfold lowerBound at h
  cases hb : oct.bound (.neg v) (.pos v) with
  | none => simp [hb] at h
  | some c =>
    simp [hb] at h
    have hsat' := hsat.2 (.neg v) (.pos v) c hb
    simp [evalSigned] at hsat'
    omega

/-- Soundness of `entailsDiffLe` when returning `safe`. -/
theorem entailsDiffLe_safe_sound {V : Type} (oct : OctagonState V) (a b : V) (c : Int)
    (hsafe : entailsDiffLe oct a b c = .safe) (ρ : V → Int) (hsat : oct.satisfies ρ) :
    ρ a - ρ b ≤ c := by
  unfold entailsDiffLe at hsafe
  rw [hsat.1] at hsafe
  simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
  cases hab : oct.bound (.pos a) (.pos b) with
  | none =>
    simp only [hab] at hsafe
    cases hba : oct.bound (.pos b) (.pos a) with
    | none => simp [hba] at hsafe
    | some negLb =>
      simp only [hba] at hsafe
      split at hsafe <;> cases hsafe
  | some ub =>
    simp only [hab] at hsafe
    by_cases hle : ub ≤ c
    · have h1 := hsat.2 (.pos a) (.pos b) ub hab
      simp [evalSigned] at h1
      omega
    · simp only [hle, ↓reduceIte] at hsafe
      cases hba : oct.bound (.pos b) (.pos a) with
      | none => simp [hba] at hsafe
      | some negLb =>
        simp only [hba] at hsafe
        split at hsafe <;> cases hsafe

/-- Soundness of `entailsSumLe` when returning `safe`. -/
theorem entailsSumLe_safe_sound {V : Type} (oct : OctagonState V) (a b : V) (c : Int)
    (hsafe : entailsSumLe oct a b c = .safe) (ρ : V → Int) (hsat : oct.satisfies ρ) :
    ρ a + ρ b ≤ c := by
  unfold entailsSumLe at hsafe
  rw [hsat.1] at hsafe
  simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
  cases hab : oct.bound (.pos a) (.neg b) with
  | none =>
    simp only [hab] at hsafe
    cases hba : oct.bound (.neg a) (.pos b) with
    | none => simp [hba] at hsafe
    | some negLb =>
      simp only [hba] at hsafe
      split at hsafe <;> cases hsafe
  | some ub =>
    simp only [hab] at hsafe
    by_cases hle : ub ≤ c
    · have h1 := hsat.2 (.pos a) (.neg b) ub hab
      simp [evalSigned] at h1
      omega
    · simp only [hle, ↓reduceIte] at hsafe
      cases hba : oct.bound (.neg a) (.pos b) with
      | none => simp [hba] at hsafe
      | some negLb =>
        simp only [hba] at hsafe
        split at hsafe <;> cases hsafe

/-- Soundness of 3-variable sum-bound entailment `offset + len ≤ cap`. -/
theorem entailsSumLeVar_safe_sound {V : Type} (oct : OctagonState V) (offset len cap : V)
    (hsafe : entailsSumLeVar oct offset len cap = .safe) (ρ : V → Int)
    (hsat : oct.satisfies ρ) :
    ρ offset + ρ len ≤ ρ cap := by
  unfold entailsSumLeVar at hsafe
  rw [hsat.1] at hsafe
  simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
  by_cases hcond :
      ((match oct.bound (.pos offset) (.neg len), lowerBound oct cap with
        | some ub, some capLo => decide (ub ≤ capLo)
        | _, _ => false) ||
       (match oct.bound (.pos offset) (.pos cap), upperBound oct len with
        | some d, some hiB => decide (d + hiB ≤ 0)
        | _, _ => false) ||
       (match oct.bound (.pos len) (.pos cap), upperBound oct offset with
        | some d, some hiA => decide (d + hiA ≤ 0)
        | _, _ => false)) = true
  · simp only [Bool.or_eq_true] at hcond
    rcases hcond with (h1 | h2) | h3
    · cases hsum : oct.bound (.pos offset) (.neg len) with
      | none => simp [hsum] at h1
      | some ub =>
        cases hlo : lowerBound oct cap with
        | none => simp [hsum, hlo] at h1
        | some capLo =>
          simp [hsum, hlo] at h1
          have hs := hsat.2 (.pos offset) (.neg len) ub hsum
          simp [evalSigned] at hs
          have hc := lowerBound_sound oct ρ hsat cap capLo hlo
          omega
    · cases hdiff : oct.bound (.pos offset) (.pos cap) with
      | none => simp [hdiff] at h2
      | some d =>
        cases hhi : upperBound oct len with
        | none => simp [hdiff, hhi] at h2
        | some hiB =>
          simp [hdiff, hhi] at h2
          have hd := hsat.2 (.pos offset) (.pos cap) d hdiff
          simp [evalSigned] at hd
          have hb := upperBound_sound oct ρ hsat len hiB hhi
          omega
    · cases hdiff : oct.bound (.pos len) (.pos cap) with
      | none => simp [hdiff] at h3
      | some d =>
        cases hhi : upperBound oct offset with
        | none => simp [hdiff, hhi] at h3
        | some hiA =>
          simp [hdiff, hhi] at h3
          have hd := hsat.2 (.pos len) (.pos cap) d hdiff
          simp [evalSigned] at hd
          have ha := upperBound_sound oct ρ hsat offset hiA hhi
          omega
  · simp only [hcond] at hsafe
    by_cases huns :
        ((match oct.bound (.neg offset) (.pos len), upperBound oct cap with
          | some negLb, some capHi => decide (capHi + negLb < 0)
          | _, _ => false) ||
         (match oct.bound (.pos cap) (.pos offset), lowerBound oct len with
          | some d, some loB => decide (d < loB)
          | _, _ => false) ||
         (match oct.bound (.pos cap) (.pos len), lowerBound oct offset with
          | some d, some loA => decide (d < loA)
          | _, _ => false)) = true
    · simp only [huns, ↓reduceIte] at hsafe
      cases hsafe
    · simp only [huns] at hsafe
      cases hsafe

/-- Soundness of `remaining = total - written` buffer-loop invariant:
if `remaining = total - written`, `chunk ≤ remaining`, and `total ≤ cap`,
then `written + chunk ≤ cap`. -/
theorem remaining_eq_total_sub_written_sound
    (remaining total written chunk cap : Int)
    (heq : remaining = total - written)
    (hchunk : chunk ≤ remaining)
    (htotal : total ≤ cap) :
    written + chunk ≤ cap := by
  omega

/-- Join soundness (left branch): any valuation satisfying `a` satisfies `a.join b`. -/
theorem join_sound_left {V : Type} (a b : OctagonState V) (ρ : V → Int)
    (hsat : a.satisfies ρ) :
    (a.join b).satisfies ρ := by
  constructor
  · simp [OctagonState.join, hsat.1]
  · intro u v c hbound
    simp [OctagonState.join] at hbound
    cases ha : a.bound u v with
    | none => simp [ha] at hbound
    | some c1 =>
      cases hb : b.bound u v with
      | none => simp [ha, hb] at hbound
      | some c2 =>
        simp [ha, hb] at hbound
        have h1 := hsat.2 u v c1 ha
        split at hbound <;> omega

/-- Join soundness (right branch): any valuation satisfying `b` satisfies `a.join b`. -/
theorem join_sound_right {V : Type} (a b : OctagonState V) (ρ : V → Int)
    (hsat : b.satisfies ρ) :
    (a.join b).satisfies ρ := by
  constructor
  · simp [OctagonState.join, hsat.1]
  · intro u v c hbound
    simp [OctagonState.join] at hbound
    cases ha : a.bound u v with
    | none => simp [ha] at hbound
    | some c1 =>
      cases hb : b.bound u v with
      | none => simp [ha, hb] at hbound
      | some c2 =>
        simp [ha, hb] at hbound
        have h2 := hsat.2 u v c2 hb
        split at hbound <;> omega

/-- Fail-closed: unconstrained (`top`) octagon returns `unknown` for difference entailment. -/
theorem top_entailsDiffLe_unknown {V : Type} (a b : V) (c : Int) :
    entailsDiffLe (OctagonState.top V) a b c = .unknown := rfl

/-- Fail-closed: unconstrained (`top`) octagon returns `unknown` for sum entailment. -/
theorem top_entailsSumLe_unknown {V : Type} (a b : V) (c : Int) :
    entailsSumLe (OctagonState.top V) a b c = .unknown := rfl

/-- Fail-closed: unconstrained (`top`) octagon returns `unknown` for `offset + len ≤ cap`. -/
theorem top_entailsSumLeVar_unknown {V : Type} (a b cap : V) :
    entailsSumLeVar (OctagonState.top V) a b cap = .unknown := rfl

/-- Fail-closed: an infeasible octagon never promotes `entailsSumLeVar` to `safe`. -/
theorem infeasible_entailsSumLeVar_unknown {V : Type} (oct : OctagonState V)
    (hinf : oct.infeasible = true) (a b cap : V) :
    entailsSumLeVar oct a b cap = .unknown := by
  simp [entailsSumLeVar, hinf]

end QCore.OctagonRefinement
