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

import QCore.MeasureConnect

/-!
# Reversed step parity for `measure chain` (card `CONNECT-CHAIN-SHARED-TIP-COMPARISONS`)

Formal model and soundness proofs for reversing a saved comparison step
(`--step RECORD#common->tip~`) in `quirin-audit measure chain`:

* **Row pair reversal (`swapPair`)**: exact involution, preserves listing
  status and move status.
* **Step reversal (`reverseStep`)**: swaps `before` and `after` sides,
  maps `recorded` through `swapPair`, preserves completeness flags
  (`compares`, `statusComplete`, `unmatched`, `unmatchedUnits`, `conflicted`)
  and evidence/dependency flags, and **fail-closed** clears `declaredMove`
  so a forward-direction declared check never attributes moves in the
  reversed direction.
* **Shared-tip chaining (`sharedTipChain`)**: joining `prev -> tip` with
  `common -> tip~` (reversed to `tip -> common`) joins if and only if both
  steps agree on `tool`, every identity field of `tip`, and every shared
  route's inputs on `tip` (with required fields recorded). Differing or
  unrecorded `tip` identities refuse the link fail-closed.
* **Reconstruction soundness (`sharedTipChain_recon_sound`)**: when `s1` is
  faithful to `(v_prev, v_tip)` and `s2` is faithful to `(v_common, v_tip)`,
  reconciling `[s1, reverseStep s2]` yields `v_prev`, `v_tip`, `v_common` at
  points `0`, `1`, `2`, and net transition `v_prev -> v_common`.
* **Fail-closed attribution (`sharedTipChain_reversed_new_safe_reviewed`)**:
  any new `Safe` produced by the reversed step is flagged for review and
  never auto-accepted by the forward comparison's `declaredMove`.
* **Status delta negation (`negDelta_involutive`, `negDelta_swap`)**:
  negating status deltas is an involution and matches swapping before/after
  totals.
-/

namespace QCore.MeasureChainReverse

open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V
open QCore.MeasureConnect

/-- Swap a recorded `(before, after)` verdict pair. -/
def swapPair : Option (V × V) → Option (V × V)
  | none => none
  | some (b, a) => some (a, b)

theorem swapPair_involutive (x : Option (V × V)) : swapPair (swapPair x) = x := by
  cases x with
  | none => rfl
  | some p => cases p; rfl

theorem swapPair_ne_none_iff (x : Option (V × V)) : swapPair x ≠ none ↔ x ≠ none := by
  cases x with
  | none => simp [swapPair]
  | some p => cases p; simp [swapPair]

def pairMoved : Option (V × V) → Bool
  | none => false
  | some (b, a) => decide (b ≠ a)

theorem pairMoved_swapPair (x : Option (V × V)) : pairMoved (swapPair x) = pairMoved x := by
  cases x with
  | none => rfl
  | some p =>
    cases p with
    | mk b a =>
      simp only [swapPair, pairMoved]
      by_cases h : b = a
      · subst h; simp
      · have h' : a ≠ b := Ne.symm h
        simp [h, h']

/-- Reverse a measurement step (`--step RECORD#BEFORE->AFTER~`), swapping
`before` and `after`, reversing every recorded verdict pair, and fail-closed
clearing `declaredMove` because forward-direction attribution does not cover
the reversed direction. -/
def reverseStep (s : Step) : Step :=
  { tool := s.tool
    before := s.after
    after := s.before
    compares := s.compares
    statusComplete := s.statusComplete
    unmatched := s.unmatched
    unmatchedUnits := s.unmatchedUnits
    conflicted := s.conflicted
    recorded := fun w => swapPair (s.recorded w)
    evidenceChanged := s.evidenceChanged
    declaredMove := fun _ => False
    dependencyChanged := s.dependencyChanged }

theorem reverseStep_before (s : Step) : (reverseStep s).before = s.after := rfl

theorem reverseStep_after (s : Step) : (reverseStep s).after = s.before := rfl

theorem reverseStep_recorded (s : Step) (w : Nat) :
    (reverseStep s).recorded w = swapPair (s.recorded w) := rfl

theorem reverseStep_drops_declared (s : Step) (w : Nat) :
    ¬ (reverseStep s).declaredMove w := by
  intro h
  exact h

theorem reverseStep_double_sides (s : Step) :
    (reverseStep (reverseStep s)).before = s.before ∧
    (reverseStep (reverseStep s)).after = s.after :=
  ⟨rfl, rfl⟩

theorem reverseStep_double_recorded (s : Step) (w : Nat) :
    (reverseStep (reverseStep s)).recorded w = s.recorded w := by
  simp [reverseStep, swapPair_involutive]

theorem reverseStep_involutive_of_undeclared (s : Step)
    (h : s.declaredMove = fun _ => False) :
    reverseStep (reverseStep s) = s := by
  cases s with
  | mk tool before after compares statusComplete unmatched unmatchedUnits conflicted
       recorded evidenceChanged declaredMove dependencyChanged =>
    simp only [reverseStep]
    congr 1
    · funext w
      exact swapPair_involutive (recorded w)
    · exact h.symm

theorem reverseStep_preserves_listed (s : Step) (w : Nat) :
    (reverseStep s).recorded w ≠ none ↔ s.recorded w ≠ none :=
  swapPair_ne_none_iff (s.recorded w)

theorem reverseStep_preserves_moved (s : Step) (w : Nat) :
    pairMoved ((reverseStep s).recorded w) = pairMoved (s.recorded w) :=
  pairMoved_swapPair (s.recorded w)

theorem reverseStep_preserves_completeness (s : Step) (r : Nat) :
    ((reverseStep s).compares r ↔ s.compares r) ∧
    ((reverseStep s).statusComplete r ↔ s.statusComplete r) ∧
    ((reverseStep s).unmatched r ↔ s.unmatched r) ∧
    ((reverseStep s).unmatchedUnits r ↔ s.unmatchedUnits r) ∧
    ((reverseStep s).conflicted r ↔ s.conflicted r) :=
  ⟨Iff.rfl, Iff.rfl, Iff.rfl, Iff.rfl, Iff.rfl⟩

/-- Single-step faithfulness to a `(before, after)` verdict pair for row `w`. -/
def StepFaithful (s : Step) (vBefore vAfter : V) (w : Nat) : Prop :=
  (∀ b a, s.recorded w = some (b, a) → b = vBefore ∧ a = vAfter) ∧
  (s.recorded w = none → vBefore = vAfter)

/-- Reversing a faithful step is faithful to the swapped verdicts. -/
theorem reverseStep_faithful {s : Step} {vBefore vAfter : V} {w : Nat}
    (hf : StepFaithful s vBefore vAfter w) :
    StepFaithful (reverseStep s) vAfter vBefore w := by
  constructor
  · intro b a hrev
    simp only [reverseStep] at hrev
    cases hrec : s.recorded w with
    | none => simp [hrec, swapPair] at hrev
    | some p =>
      cases p with
      | mk b0 a0 =>
        simp [hrec, swapPair] at hrev
        rcases hrev with ⟨rfl, rfl⟩
        have ⟨hb0, ha0⟩ := hf.1 b0 a0 hrec
        exact ⟨ha0, hb0⟩
  · intro hnone
    simp only [reverseStep] at hnone
    have horig : s.recorded w = none := by
      cases hrec : s.recorded w with
      | none => rfl
      | some p =>
        cases p
        simp [hrec, swapPair] at hnone
    exact (hf.2 horig).symm

/-- Two steps `s1` (`prev -> tip`) and `s2` (`common -> tip`) chained by
reversing `s2` into `tip -> common`. -/
def sharedTipChain (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V) : Chain :=
  { steps := [s1, reverseStep s2], rowRoute := rowRoute, report := report }

theorem sharedTipChain_step0 (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V) :
    (sharedTipChain s1 s2 rowRoute report).step 0 = s1 := rfl

theorem sharedTipChain_step1 (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V) :
    (sharedTipChain s1 s2 rowRoute report).step 1 = reverseStep s2 := rfl

/-- The link in `sharedTipChain s1 s2` joins iff `s1` and `s2` share the same
`tool`, agree on every identity field of their `after` (`tip`) sides (with
required fields recorded), share at least one route, and agree on every shared
route's recorded `after` (`tip`) inputs. -/
theorem sharedTipChain_joined_iff (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V) :
    (sharedTipChain s1 s2 rowRoute report).joined 0 1 ↔
      ((s1.tool = s2.tool ∧ s1.tool ≠ unrecorded) ∧
       (∀ f, f ≠ .tool → s1.after.id f = s2.after.id f ∧
          (f.required → s1.after.id f ≠ unrecorded)) ∧
       (∃ r, s1.compares r ∧ s2.compares r) ∧
       (∀ r, s1.compares r ∧ s2.compares r →
          s1.after.inputs r = s2.after.inputs r ∧ s1.after.inputs r ≠ unrecorded)) := by
  unfold Chain.joined Chain.next Chain.afterId Chain.beforeId Chain.compares
    Chain.afterInputs Chain.beforeInputs Chain.n
  simp only [sharedTipChain, Chain.step, reverseStep, List.getD, List.length_cons,
    List.length_nil, Nat.zero_add]
  constructor
  · intro ⟨⟨⟨_, hf⟩, hr⟩, hinp⟩
    refine ⟨?_, ?_, hr, hinp⟩
    · have ht := hf .tool
      simp only [ite_true, Field.required] at ht
      exact ⟨ht.1, ht.2 trivial⟩
    · intro f hne
      have hff := hf f
      simp only [hne, ite_false] at hff
      exact hff
  · intro ⟨⟨htEq, htRec⟩, hf, hr, hinp⟩
    refine ⟨⟨⟨⟨trivial, by omega⟩, ?_⟩, hr⟩, hinp⟩
    intro f
    by_cases h : f = .tool
    · subst h
      simp only [ite_true]
      exact ⟨htEq, fun _ => htRec⟩
    · simp only [h, ite_false]
      exact hf f h

/-- Fail-closed: if `s1` and `s2` differ on any non-tool identity field of
their `tip` side, the shared-tip link is refused. -/
theorem sharedTipChain_refused_of_differing_tip (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V)
    {f : Field} (hne : f ≠ .tool) (hdiff : s1.after.id f ≠ s2.after.id f) :
    ¬ (sharedTipChain s1 s2 rowRoute report).joined 0 1 := by
  intro hj
  have h := (sharedTipChain_joined_iff s1 s2 rowRoute report).mp hj
  exact hdiff (h.2.1 f hne).1

/-- Fail-closed: if a required field on the shared `tip` side is unrecorded,
the shared-tip link is refused. -/
theorem sharedTipChain_refused_of_unrecorded_tip (s1 s2 : Step) (rowRoute : Nat → Nat)
    (report : (Field → Ident) → Ident → Nat → V)
    {f : Field} (hne : f ≠ .tool) (hreq : f.required) (hunrec : s1.after.id f = unrecorded) :
    ¬ (sharedTipChain s1 s2 rowRoute report).joined 0 1 := by
  intro hj
  have h := (sharedTipChain_joined_iff s1 s2 rowRoute report).mp hj
  exact (h.2.1 f hne).2 hreq hunrec

/-- The 3-point truth function `0 ↦ vPrev`, `1 ↦ vTip`, `2 ↦ vCommon`. -/
def sharedTipTruth (vPrev vTip vCommon : V) : Nat → V
  | 0 => vPrev
  | 1 => vTip
  | _ => vCommon

/-- Faithfulness of `sharedTipChain` when `s1` is faithful to `(vPrev, vTip)`
and `s2` is faithful to `(vCommon, vTip)`. -/
theorem sharedTipChain_faithful {s1 s2 : Step} {rowRoute : Nat → Nat}
    {report : (Field → Ident) → Ident → Nat → V}
    {vPrev vTip vCommon : V} {w : Nat}
    (h1 : StepFaithful s1 vPrev vTip w)
    (h2 : StepFaithful s2 vCommon vTip w) :
    (sharedTipChain s1 s2 rowRoute report).Faithful (sharedTipTruth vPrev vTip vCommon) w := by
  intro i hi
  have hlen : (sharedTipChain s1 s2 rowRoute report).n = 2 := rfl
  rw [hlen] at hi
  match i with
  | 0 =>
    simpa [sharedTipChain, Chain.step, sharedTipTruth, StepFaithful] using h1
  | 1 =>
    have h2rev := reverseStep_faithful h2
    simpa [sharedTipChain, Chain.step, sharedTipTruth, StepFaithful] using h2rev
  | n + 2 => omega

/-- **Shared-tip reconstruction soundness**: for any row `w` listed by `s1` or
`s2`, reconciling `[s1, reverseStep s2]` yields `vPrev` at point 0 (`netBefore`),
`vTip` at point 1, and `vCommon` at point 2 (`netAfter`). -/
theorem sharedTipChain_recon_sound {s1 s2 : Step} {rowRoute : Nat → Nat}
    {report : (Field → Ident) → Ident → Nat → V}
    {vPrev vTip vCommon : V} {w : Nat}
    (h1 : StepFaithful s1 vPrev vTip w)
    (h2 : StepFaithful s2 vCommon vTip w)
    (hlisted : s1.recorded w ≠ none ∨ s2.recorded w ≠ none) :
    let ch := sharedTipChain s1 s2 rowRoute report
    ch.netBefore w = vPrev ∧ ch.verdict 1 w = vTip ∧ ch.netAfter w = vCommon := by
  intro ch
  have hf := sharedTipChain_faithful (rowRoute := rowRoute) (report := report) h1 h2
  have hlen : ch.n = 2 := rfl
  have hsome : ∃ i, i < ch.n ∧ (ch.step i).recorded w ≠ none := by
    cases hlisted with
    | inl h => exact ⟨0, by omega, h⟩
    | inr h =>
      refine ⟨1, by omega, ?_⟩
      simpa [ch, sharedTipChain, Chain.step] using (reverseStep_preserves_listed s2 w).mpr h
  have h0 := Chain.recon_sound ch hf hsome 0 (by omega)
  have h1' := Chain.recon_sound ch hf hsome 1 (by omega)
  have h2' := Chain.recon_sound ch hf hsome 2 (by omega)
  exact ⟨h0, h1', h2'⟩

/-- **Fail-closed attribution on reversed steps**: any new `Safe` in the
reversed step of `sharedTipChain` is flagged for review and never accepted,
regardless of `s2.declaredMove`. -/
theorem sharedTipChain_reversed_new_safe_reviewed {s1 s2 : Step} {rowRoute : Nat → Nat}
    {report : (Field → Ident) → Ident → Nat → V} {w : Nat}
    (hns : (sharedTipChain s1 s2 rowRoute report).newSafe 1 w) :
    (sharedTipChain s1 s2 rowRoute report).review 1 w ∧
    ¬ (sharedTipChain s1 s2 rowRoute report).accepted 1 w := by
  have hnotdecl : ¬ (sharedTipChain s1 s2 rowRoute report).declaredMove 1 w := by
    unfold Chain.declaredMove
    exact reverseStep_drops_declared s2 w
  exact ⟨⟨hns, hnotdecl⟩, fun hacc => hnotdecl hacc.2⟩

/-- Negating an integer status delta is an involution. -/
theorem negDelta_involutive (d : Int) : -(-d) = d := Int.neg_neg d

/-- Swapping before/after status counts negates the status delta. -/
theorem negDelta_swap (beforeCount afterCount : Int) :
    beforeCount - afterCount = -(afterCount - beforeCount) := by
  omega

end QCore.MeasureChainReverse
