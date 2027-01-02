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
# Bounds symbolic-ranges conformance boundary
(card CG16-BOUNDS-SYMBOLIC-RANGES, gateway rule 11s)

Formalizes the fail-closed conformance boundary over `QCore.IndexExtent`
matching `crates/qcore-c-gateway/src/index_extent.rs` (`eval`, `guard`,
`comparison`, `counted`, `decide_access`, `record`, `analyze_bounds_c11`) and
`crates/qcore-core/src/index_extent.rs` (`element_access`, `narrow`,
`bounds_verdict`).

## Fail-closed boundary (never `.safe`)

1. **Unguarded symbolic parameter index** (`int a[8]; a[i] = 1;`):
   `indexFactOf .unguardedParam = .unknown`, so `decideAccess` returns
   `.undecided .unsupportedRange` (`bounds-unsupported-range`), and
   `functionVerdict` never certifies `.safe`.
2. **Upper-only guarded signed index** (`if (i < 8) a[i] = 1;` where signed
   `int i` may be negative):
   `indexFactOf (.upperOnlySigned typeMin hi) = .range typeMin (.const hi)`
   with `typeMin < 0`, so `decideAccess` returns `.undecided .rangeNotContained`
   (or `.undecided .emptyRange` if `hi ≤ typeMin`), never `.inBounds`, and
   `functionVerdict` never certifies `.safe`.
3. **Lower-only guarded signed index** (`if (i >= 0) a[i] = 1;` where `i` may
   be `≥ 8`):
   `indexFactOf (.lowerOnlySigned lo typeMaxPlusOne) = .range lo (.const typeMaxPlusOne)`
   with `n < typeMaxPlusOne`, so `decideAccess` returns
   `.undecided .rangeNotContained` and `functionVerdict` never certifies `.safe`.
4. **Range not contained / off-by-one** (`if (i >= 0 && i <= 8) a[i] = 1;`,
   narrowed to `[0, 9)` against extent `8`):
   `decideAccess` returns `.undecided .rangeNotContained` and `functionVerdict`
   never certifies `.safe`.
5. **Non-linear arithmetic index** (`a[i * j] = 1;`, even when `i` and `j` are
   individually bounded):
   `indexFactOf .nonLinearArith = .unknown`, so `decideAccess` returns
   `.undecided .unsupportedRange` and `functionVerdict` never certifies `.safe`.
6. **Contradictory / empty range** (`if (i >= 8 && i < 4) a[i] = 1;`):
   `decideAccess` returns `.undecided .emptyRange` (no vacuous truth) and
   `functionVerdict` never certifies `.safe`.
7. **Symbolic guard against a constant extent** (`if (i >= 0 && i < m) a[i] = 1;`):
   `decideAccess` returns `.undecided .symbolMismatch` and `functionVerdict`
   never certifies `.safe`.

## Admitted positive controls (`.safe`)

1. **Tightly guarded in-bounds index** (`if (i >= 0 && i < 8) a[i] = 1;`):
   `elementAccess (some (.const 8)) (.range 0 (.const 8)) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
2. **Canonical bounded loop** (`for (int i = 0; i < 8; i++) a[i] = 1;`):
   `elementAccess (some (.const 8)) (.range 0 (.const 8)) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
-/

namespace QCore.BoundsSymbolicRanges

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   Describes elementAccess boundsVerdict
   element_access_sound safe_only_when_every_obligation_discharges)

/-! ## Index expressions and their extracted `IndexFact`s -/

/-- Classification of an index expression evaluated by `index_extent.rs`. -/
inductive IndexExpr where
  /-- Unguarded symbolic parameter (`a[i] = 1`). -/
  | unguardedParam
  /-- Upper-only guarded signed variable (`if (i < hi)` with signed type lower bound `typeMin < 0`). -/
  | upperOnlySigned (typeMin : Int) (hi : Nat)
  /-- Lower-only guarded variable (`if (i >= lo)` with type upper bound `typeMaxPlusOne`). -/
  | lowerOnlySigned (lo : Int) (typeMaxPlusOne : Nat)
  /-- Guarded half-open range `[lo, hi)` (e.g. `if (i >= lo && i < hi)` or `i <= hi - 1`). -/
  | guardedRange (lo : Int) (hi : Nat)
  /-- Non-linear arithmetic index (`a[i * j] = 1`). -/
  | nonLinearArith
  /-- Canonical counted `for` loop (`for (int i = start; i < hi; i++)`). -/
  | canonicalCountedLoop (start : Int) (hi : Nat)
  /-- Symbolic upper-bound guard (`if (i >= lo && i < sym)`). -/
  | symbolicGuard (lo : Int) (sym : Nat)
  deriving DecidableEq, Repr

/-- The `IndexFact` produced by `index_extent.rs` (`eval`, `comparison`, `counted`). -/
def indexFactOf : IndexExpr → IndexFact
  | .unguardedParam => .unknown
  | .upperOnlySigned typeMin hi => .range typeMin (.const hi)
  | .lowerOnlySigned lo typeMaxPlusOne => .range lo (.const typeMaxPlusOne)
  | .guardedRange lo hi => .range lo (.const hi)
  | .nonLinearArith => .unknown
  | .canonicalCountedLoop start hi => .range start (.const hi)
  | .symbolicGuard lo sym => .range lo (.sym sym)

/-! ## Obligations, outcomes, and function verdicts -/

/-- A single array-element bounds obligation against a known extent. -/
inductive Obligation where
  | arrayAccess (extent : Count) (expr : IndexExpr) (reachable : Bool)
  deriving DecidableEq, Repr

/-- Core decision of an element access (`index_extent.rs::decide_access`). -/
def decideAccess (extent : Count) (expr : IndexExpr) : Decision :=
  elementAccess (some extent) (indexFactOf expr)

def decideObligation : Obligation → Decision
  | .arrayAccess extent expr _ => decideAccess extent expr

def obligationReachable : Obligation → Bool
  | .arrayAccess _ _ r => r

/-- Map a `Decision` and reachability flag to a `QCore.IndexExtent.Outcome`
(`index_extent.rs::outcome_of`). -/
def outcomeOf (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided .unsupportedRange => .unresolved 1
  | .undecided .rangeNotContained => .unresolved 2
  | .undecided .symbolMismatch => .unresolved 3
  | .undecided .emptyRange => .unresolved 4
  | .undecided _ => .unresolved 0

/-- Unheld judgement pair `(actual, hypothetical)` for one obligation. -/
def obligationJudgement (o : Obligation) : Outcome × Outcome :=
  let out := outcomeOf (decideObligation o) (obligationReachable o)
  (out, out)

/-- Function-level bounds verdict over a list of obligations and extra
function-level refusal reasons (`QCore.IndexExtent.boundsVerdict`). -/
def functionVerdict (os : List Obligation) (reasons : Nat) : Verdict :=
  boundsVerdict (os.map obligationJudgement) reasons

/-! ## Refusal laws for indices outside CG16's bounded value subset -/

theorem unguardedParam_unsupported_range (extent : Count) :
    decideAccess extent .unguardedParam = .undecided .unsupportedRange := rfl

theorem nonLinearArith_unsupported_range (extent : Count) :
    decideAccess extent .nonLinearArith = .undecided .unsupportedRange := rfl

theorem upperOnlySigned_range_not_contained (extent : Count) (typeMin : Int) (hi : Nat)
    (hneg : typeMin < 0) :
    decideAccess extent (.upperOnlySigned typeMin hi) = .undecided .rangeNotContained := by
  have hlt : ¬ ((hi : Int) ≤ typeMin) := by omega
  simp [decideAccess, indexFactOf, elementAccess, QCore.IndexExtent.contained, hlt, hneg]

theorem lowerOnlySigned_range_not_contained (n : Nat) (lo : Int) (typeMaxPlusOne : Nat)
    (hlo : 0 ≤ lo) (hnonempty : lo < (typeMaxPlusOne : Int)) (hexceeds : n < typeMaxPlusOne) :
    decideAccess (.const n) (.lowerOnlySigned lo typeMaxPlusOne) =
      .undecided .rangeNotContained := by
  have h1 : ¬ ((typeMaxPlusOne : Int) ≤ lo) := by omega
  have h2 : ¬ (lo < 0) := by omega
  have h3 : ¬ (typeMaxPlusOne ≤ n) := by omega
  simp [decideAccess, indexFactOf, elementAccess, QCore.IndexExtent.contained, h1, h2, h3]

theorem offByOne_range_not_contained (n : Nat) (lo : Int)
    (hlo : 0 ≤ lo) (hnonempty : lo < ((n + 1 : Nat) : Int)) :
    decideAccess (.const n) (.guardedRange lo (n + 1)) = .undecided .rangeNotContained := by
  have h1 : ¬ ((n : Int) + 1 ≤ lo) := by omega
  have h2 : ¬ (lo < 0) := by omega
  have h3 : ¬ (n + 1 ≤ n) := by omega
  simp [decideAccess, indexFactOf, elementAccess, QCore.IndexExtent.contained, h1, h2, h3]

theorem emptyRange_refused (extent : Count) (lo : Int) (hi : Nat)
    (hempty : (hi : Int) ≤ lo) :
    decideAccess extent (.guardedRange lo hi) = .undecided .emptyRange := by
  simp [decideAccess, indexFactOf, elementAccess, QCore.IndexExtent.contained, hempty]

theorem symbolicGuard_against_constExtent_mismatch (n : Nat) (lo : Int) (sym : Nat)
    (hlo : 0 ≤ lo) :
    decideAccess (.const n) (.symbolicGuard lo sym) = .undecided .symbolMismatch := by
  have h2 : ¬ (lo < 0) := by omega
  simp [decideAccess, indexFactOf, elementAccess, QCore.IndexExtent.contained, h2]

/-! ## Fail-closed function-verdict laws (never `.safe`) -/

/-- Any obligation whose decision is `.undecided r` prevents the function from
certifying `.safe`. -/
theorem any_undecided_prevents_safe (os : List Obligation) (reasons : Nat)
    (o : Obligation) (ref : Refusal) (ho : o ∈ os) (hd : decideObligation o = .undecided ref) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  have hmem : obligationJudgement o ∈ os.map obligationJudgement :=
    List.mem_map_of_mem ho
  have hclear := hdis.2 (obligationJudgement o) hmem
  cases ref <;> simp [obligationJudgement, hd, outcomeOf, Outcome.clear] at hclear

theorem unguardedParam_never_safe (os : List Obligation) (reasons : Nat)
    (extent : Count) (r : Bool) (ho : .arrayAccess extent .unguardedParam r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .unsupportedRange ho rfl

theorem nonLinearArith_never_safe (os : List Obligation) (reasons : Nat)
    (extent : Count) (r : Bool) (ho : .arrayAccess extent .nonLinearArith r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .unsupportedRange ho rfl

theorem upperOnlySigned_never_safe (os : List Obligation) (reasons : Nat)
    (extent : Count) (typeMin : Int) (hi : Nat) (r : Bool) (hneg : typeMin < 0)
    (ho : .arrayAccess extent (.upperOnlySigned typeMin hi) r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .rangeNotContained ho
    (upperOnlySigned_range_not_contained extent typeMin hi hneg)

theorem lowerOnlySigned_never_safe (os : List Obligation) (reasons : Nat)
    (n : Nat) (lo : Int) (typeMaxPlusOne : Nat) (r : Bool)
    (hlo : 0 ≤ lo) (hnonempty : lo < (typeMaxPlusOne : Int)) (hexceeds : n < typeMaxPlusOne)
    (ho : .arrayAccess (.const n) (.lowerOnlySigned lo typeMaxPlusOne) r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .rangeNotContained ho
    (lowerOnlySigned_range_not_contained n lo typeMaxPlusOne hlo hnonempty hexceeds)

theorem offByOne_never_safe (os : List Obligation) (reasons : Nat)
    (n : Nat) (lo : Int) (r : Bool)
    (hlo : 0 ≤ lo) (hnonempty : lo < ((n + 1 : Nat) : Int))
    (ho : .arrayAccess (.const n) (.guardedRange lo (n + 1)) r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .rangeNotContained ho
    (offByOne_range_not_contained n lo hlo hnonempty)

theorem emptyRange_never_safe (os : List Obligation) (reasons : Nat)
    (extent : Count) (lo : Int) (hi : Nat) (r : Bool) (hempty : (hi : Int) ≤ lo)
    (ho : .arrayAccess extent (.guardedRange lo hi) r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .emptyRange ho
    (emptyRange_refused extent lo hi hempty)

theorem symbolicGuard_against_constExtent_never_safe (os : List Obligation) (reasons : Nat)
    (n : Nat) (lo : Int) (sym : Nat) (r : Bool) (hlo : 0 ≤ lo)
    (ho : .arrayAccess (.const n) (.symbolicGuard lo sym) r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_undecided_prevents_safe os reasons _ .symbolMismatch ho
    (symbolicGuard_against_constExtent_mismatch n lo sym hlo)

/-! ## Positive controls and soundness of `.safe` -/

/-- A tightly guarded in-bounds range (`0 ≤ lo < hi ≤ n`) certifies `.safe`,
and every value in `[lo, hi)` satisfies `0 ≤ v < n`. -/
theorem guardedRange_inBounds_safe (n : Nat) (lo : Int) (hi : Nat) (r : Bool)
    (hlo : 0 ≤ lo) (hnonempty : lo < (hi : Int)) (hle : hi ≤ n) :
    functionVerdict [.arrayAccess (.const n) (.guardedRange lo hi) r] 0 = .safe ∧
      ∀ env v, Describes env (.range lo (.const hi)) v → 0 ≤ v ∧ v < (n : Int) := by
  have h1 : ¬ ((hi : Int) ≤ lo) := by omega
  have h2 : ¬ (lo < 0) := by omega
  have hd : elementAccess (some (.const n)) (.range lo (.const hi)) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, h1, h2, hle]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, decideAccess, indexFactOf, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.range lo (.const hi)) v hd hv

/-- A canonical counted `for` loop (`for (int i = 0; i < n; i++)` with `0 < n`)
certifies `.safe`, and every loop value satisfies `0 ≤ v < n`. -/
theorem canonicalCountedLoop_inBounds_safe (n : Nat) (r : Bool) (hn : 0 < n) :
    functionVerdict [.arrayAccess (.const n) (.canonicalCountedLoop 0 n) r] 0 = .safe ∧
      ∀ env v, Describes env (.range 0 (.const n)) v → 0 ≤ v ∧ v < (n : Int) := by
  have hne : n ≠ 0 := by omega
  have hd : elementAccess (some (.const n)) (.range 0 (.const n)) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hne]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, decideAccess, indexFactOf, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.range 0 (.const n)) v hd hv

/-- Every access in a `.safe` function decides `.inBounds`, so every value
described by its extracted `IndexFact` lies in `[0, extent)`. -/
theorem safe_function_implies_every_access_inBounds
    (os : List Obligation) (reasons : Nat)
    (hsafe : functionVerdict os reasons = .safe) :
    reasons = 0 ∧
      ∀ extent expr r, .arrayAccess extent expr r ∈ os →
        decideAccess extent expr = .inBounds ∧
          ∀ env v, Describes env (indexFactOf expr) v → 0 ≤ v ∧ v < (extent.eval env : Int) := by
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  refine ⟨hdis.1, fun extent expr r ho => ?_⟩
  have hclear := hdis.2 _ (List.mem_map_of_mem ho)
  simp only [obligationJudgement, decideObligation] at hclear
  have hdec : decideAccess extent expr = .inBounds := by
    cases hres : decideAccess extent expr with
    | inBounds => rfl
    | outOfBounds => simp [hres, outcomeOf, Outcome.clear] at hclear
    | undecided ref =>
        cases ref <;> simp [hres, outcomeOf, Outcome.clear] at hclear
  exact ⟨hdec, fun env v hv => element_access_sound env extent (indexFactOf expr) v hdec hv⟩

/-! ## Concrete conformance boundary vectors -/

/-- `(obligations, reasons, expected verdict)` for `int a[8]` (`INT_MIN = -2147483648`,
`INT_MAX + 1 = 2147483648`). -/
def boundaryVectors : List (List Obligation × Nat × Verdict) := [
  -- Negative fail-closed controls: never Safe
  ([.arrayAccess (.const 8) .unguardedParam true], 0, .unknown),
  ([.arrayAccess (.const 8) (.upperOnlySigned (-2147483648) 8) false], 0, .unknown),
  ([.arrayAccess (.const 8) (.lowerOnlySigned 0 2147483648) false], 0, .unknown),
  ([.arrayAccess (.const 8) (.guardedRange 0 9) false], 0, .unknown),
  ([.arrayAccess (.const 8) .nonLinearArith true], 0, .unknown),
  ([.arrayAccess (.const 8) (.guardedRange 8 4) false], 0, .unknown),
  ([.arrayAccess (.const 8) (.symbolicGuard 0 1) false], 0, .unknown),
  -- Positive controls: tightly bounded range and canonical counted loop -> Safe
  ([.arrayAccess (.const 8) (.guardedRange 0 8) false], 0, .safe),
  ([.arrayAccess (.const 8) (.canonicalCountedLoop 0 8) false], 0, .safe),
  -- Mixed: one in-bounds guarded access + one off-by-one access -> Unknown
  ([.arrayAccess (.const 8) (.guardedRange 0 8) false,
    .arrayAccess (.const 8) (.guardedRange 0 9) false], 0, .unknown)
]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (os, r, v) => functionVerdict os r == v) = true := by
  decide

end QCore.BoundsSymbolicRanges
