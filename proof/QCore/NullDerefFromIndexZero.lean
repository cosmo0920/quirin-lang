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

import QCore.DerefDecomposition

/-!
# Conformance boundary for `NULL-DEREF-FROM-INDEX-ZERO-BOUNDS`

A discharged index-zero bounds check (`p[0]` against a sound extent `len ≥ 1`)
implies non-nullability of `p` (`existence p`, `p.isNull = false`), whereas:

* a pointer with **no established extent** (`int *p; p[0] = 1;`) yields
  `Decision.undecided Refusal.missingExtent` and stays fail-closed
  (`Verdict.unknown`, never `Verdict.safe`);
* a **zero-length** or **one-past-the-end** extent (`len = 0`) yields
  `Decision.outOfBounds` and stays non-`Safe`;
* a **NULL pointer** (`int *p = 0; p[0] = 1;`) has extent `0`, so no sound
  bounds fact can discharge `p[0]`;
* a **symbolic extent** without a proved lower bound `≥ 1` stays fail-closed
  (`Decision.undecided Refusal.symbolMismatch`, never `Decision.inBounds`);
* the **converse fails**: non-nullability (`existence p`) does not entail
  index-zero bounds safety (e.g. one-past-the-end pointers or non-null pointers
  with no established extent).

Built directly on `QCore.IndexExtent`, `QCore.NullDeref`, and
`QCore.DerefDecomposition` with no new axioms or placeholders.
-/

namespace QCore.NullDerefFromIndexZero

open QCore.IndexExtent (Count IndexFact Decision Refusal Outcome Verdict
  elementAccess element_access_sound Describes boundsVerdict)
open QCore.IndexQuant (admitted reading bothInBounds)
open QCore.DerefDecomposition (Ptr existence extentCovers ExtentSound
  null_has_no_extent zeroCheck zeroCheck_admits_index_zero callerDecision
  checks_zero_entails_null_deref checks_zero_entails_extent
  null_deref_does_not_entail_checks_zero onePast)

/-! ## Direct index-zero bounds discharge and non-null entailment -/

/-- A discharged index-zero element access (`p[0]`) guarantees that the
evaluated extent count is at least 1. -/
theorem index_zero_in_bounds_implies_positive_count (env : Nat → Nat) (n : Count)
    (h : elementAccess (some n) (.const 0) = .inBounds) :
    1 ≤ n.eval env := by
  have hsound := element_access_sound env n (.const 0) 0 h (by simp [Describes])
  omega

/-- Constant-extent characterization of `p[0]` bounds discharge: `p[0]` is in
bounds if and only if the constant extent is at least 1. -/
theorem index_zero_const_extent_iff (n : Nat) :
    elementAccess (some (.const n)) (.const 0) = .inBounds ↔ 1 ≤ n := by
  constructor
  · intro h
    simpa [Count.eval] using index_zero_in_bounds_implies_positive_count (fun _ => 0) (.const n) h
  · intro h
    unfold elementAccess QCore.IndexExtent.contained
    simp
    omega

/-- Bridge between direct element-0 access (`p[0]`) and the `quant checks`
call-side decision for `#i == 0` (`QCore.DerefDecomposition.callerDecision`). -/
theorem index_zero_in_bounds_iff_caller_decision (ρ : Nat → Int) (n : Count) :
    elementAccess (some n) (.const 0) = .inBounds ↔
      callerDecision (some n) 0 (admitted (reading ρ zeroCheck)) = some .inBounds := by
  rw [zeroCheck_admits_index_zero]
  simp only [callerDecision, QCore.IndexQuant.requirement, Option.some.injEq, Int.add_zero]
  constructor
  · intro h
    simp [bothInBounds, h]
  · intro h
    exact (QCore.IndexQuant.both_in_bounds_sound _ _ h).1

/-- Core positive entailment: a discharged `p[0]` bounds check against a count
sound for `p` implies `p` is non-null (`existence p`), has extent `≥ 1`
(`extentCovers p`), and may soundly be read `.nonNull` by `QCore.NullDeref`. -/
theorem index_zero_in_bounds_implies_non_null (env : Nat → Nat) (n : Count) (p : Ptr)
    (hs : ExtentSound env n p)
    (h : elementAccess (some n) (.const 0) = .inBounds) :
    existence p ∧ extentCovers p ∧ ∀ ps, QCore.NullDeref.sound (.nonNull ps) p.isNull := by
  have hcall : callerDecision (some n) 0 (admitted (reading (fun _ => 0) zeroCheck)) =
      some .inBounds :=
    (index_zero_in_bounds_iff_caller_decision (fun _ => 0) n).mp h
  have hnd := checks_zero_entails_null_deref env (fun _ => 0) n p hs hcall
  have hext := checks_zero_entails_extent env (fun _ => 0) n p hs hcall
  exact ⟨hnd.1, hext, hnd.2.2⟩

/-! ## Fail-closed promotion from index-zero bounds to `QCore.NullDeref.Nullness` -/

/-- Promote a pointer's nullness to `.nonNull [.address]` only when its
index-zero bounds check is discharged (`.inBounds`); otherwise keep the
fallback nullness untouched (fail-closed). -/
def promoteFromIndexZero (d : Decision) (fallback : QCore.NullDeref.Nullness) :
    QCore.NullDeref.Nullness :=
  match d with
  | .inBounds => .nonNull [.address]
  | _ => fallback

/-- Soundness of `promoteFromIndexZero`: whenever the index-zero decision comes
from a sound extent count and the fallback is sound for `p.isNull`, the
promoted nullness is sound for `p.isNull`. -/
theorem promoteFromIndexZero_sound (env : Nat → Nat) (n : Count) (p : Ptr)
    (fallback : QCore.NullDeref.Nullness)
    (hs : ExtentSound env n p)
    (hf : QCore.NullDeref.sound fallback p.isNull) :
    QCore.NullDeref.sound (promoteFromIndexZero (elementAccess (some n) (.const 0)) fallback)
      p.isNull := by
  cases hd : elementAccess (some n) (.const 0) with
  | inBounds =>
      have hnn := index_zero_in_bounds_implies_non_null env n p hs hd
      simpa [promoteFromIndexZero] using hnn.2.2 [.address]
  | outOfBounds => simpa [promoteFromIndexZero] using hf
  | undecided _ => simpa [promoteFromIndexZero] using hf

/-- Fail-closed non-promotion: any non-`inBounds` index-zero decision preserves
the fallback nullness and never fabricates a `.nonNull` proof. -/
theorem promoteFromIndexZero_fail_closed (d : Decision) (fallback : QCore.NullDeref.Nullness)
    (hd : d ≠ .inBounds) :
    promoteFromIndexZero d fallback = fallback := by
  cases d with
  | inBounds => exact absurd rfl hd
  | outOfBounds => rfl
  | undecided _ => rfl

/-- When index-zero bounds discharge, the promoted nullness discharges
`QCore.NullDeref.check` as `.proved`. -/
theorem promoted_index_zero_discharges_null_check (fallback : QCore.NullDeref.Nullness)
    (reachable : Bool) :
    QCore.NullDeref.check (promoteFromIndexZero .inBounds fallback) reachable = .proved := rfl

/-! ## Fail-closed negative controls (never `InBounds`, never `Safe`) -/

/-- A pointer with no established extent (`int *p; p[0] = 1;`) is refused as
`missingExtent`, never `inBounds`. -/
theorem missing_extent_index_zero_undecided :
    elementAccess none (.const 0) = .undecided .missingExtent := rfl

/-- A missing extent never certifies `inBounds` for any index. -/
theorem missing_extent_never_in_bounds (idx : IndexFact) :
    elementAccess none idx ≠ .inBounds :=
  (QCore.IndexExtent.missing_extent_never_in_bounds idx).1

/-- A zero-length extent (`len = 0`) rejects `p[0]` as `outOfBounds`. -/
theorem zero_extent_index_zero_out_of_bounds :
    elementAccess (some (.const 0)) (.const 0) = .outOfBounds := rfl

/-- A NULL pointer has extent 0, so no sound bounds count can discharge `p[0]`. -/
theorem null_pointer_never_discharges_index_zero (env : Nat → Nat) (n : Count)
    (hs : ExtentSound env n .null) :
    elementAccess (some n) (.const 0) ≠ .inBounds := by
  intro h
  have hpos := index_zero_in_bounds_implies_positive_count env n h
  have hzero := null_has_no_extent env n hs
  omega

/-- A symbolic extent without a proved positive lower bound stays fail-closed
(`symbolMismatch`), never `inBounds`. -/
theorem symbolic_extent_index_zero_undecided (s : Nat) :
    elementAccess (some (.sym s)) (.const 0) = .undecided .symbolMismatch := rfl

/-- Converse failure: a non-null one-past-the-end pointer satisfies `existence`
yet no sound count can discharge `p[0]`. -/
theorem non_null_one_past_never_discharges_index_zero (env : Nat → Nat) (n : Count)
    (hs : ExtentSound env n onePast) :
    existence onePast ∧ elementAccess (some n) (.const 0) ≠ .inBounds := by
  refine ⟨rfl, ?_⟩
  intro h
  have hcall := (index_zero_in_bounds_iff_caller_decision (fun _ => 0) n).mp h
  exact null_deref_does_not_entail_checks_zero.2.2 env (fun _ => 0) n hs hcall

/-! ## Verdict-level conformance controls (`boundsVerdict`) -/

/-- Translating a single `Decision` for `p[0]` (with no held premises) into a
bounds judgement `(actual, hypothetical)`. -/
def decisionToOutcome (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided _ => .unresolved 0

/-- Negative control: `int *p; p[0] = 1;` (missing extent) yields
`Verdict.unknown` (never `.safe`). -/
theorem missing_extent_verdict_is_unknown (reachable : Bool) :
    let o := decisionToOutcome (elementAccess none (.const 0)) reachable
    boundsVerdict [(o, o)] 0 = .unknown := by
  cases reachable <;> decide

/-- Negative control: a reachable `p[0]` on a zero-length / one-past pointer
yields `Verdict.«unsafe»` (never `.safe`). -/
theorem zero_extent_reachable_verdict_is_unsafe :
    let o := decisionToOutcome (elementAccess (some (.const 0)) (.const 0)) true
    boundsVerdict [(o, o)] 0 = .«unsafe» := by
  decide

/-- Positive control: automatic fixed array `int a[4]; a[0] = 1;` discharges
`p[0]` as `inBounds`, certifies `Verdict.safe`, and establishes non-nullability
for any pointer with extent 4. -/
theorem fixed_array_four_index_zero_safe (p : Ptr) (hs : ExtentSound (fun _ => 0) (.const 4) p) :
    let d := elementAccess (some (.const 4)) (.const 0)
    let o := decisionToOutcome d true
    d = .inBounds ∧ boundsVerdict [(o, o)] 0 = .safe ∧ existence p := by
  have hd : elementAccess (some (.const 4)) (.const 0) = .inBounds := by decide
  have hv : boundsVerdict [(decisionToOutcome .inBounds true, decisionToOutcome .inBounds true)] 0 =
      .safe := by decide
  have hnn := index_zero_in_bounds_implies_non_null (fun _ => 0) (.const 4) p hs hd
  exact ⟨hd, by simpa [hd] using hv, hnn.1⟩

end QCore.NullDerefFromIndexZero
