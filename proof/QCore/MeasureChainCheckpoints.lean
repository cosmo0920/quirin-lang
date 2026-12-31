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
import QCore.MeasureChainReverse

/-!
# Figure checkpoints for `measure chain` (card `CONNECT-CHAIN-FIGURE-CHECKPOINTS`)

Formal model and soundness proofs for unjoined figure/row checkpoints
(`--checkpoint RECORD[#BEFORE->AFTER[~]]`) in `quirin-audit measure chain`:

* **Structural non-bridging (`checkpoints_never_bridge_broken_link`,
  `checkpoints_preserve_joined_iff`, `checkpoints_preserve_verdict`,
  `checkpoints_preserve_completeness`, `checkpoints_preserve_review`)**:
  checkpoints live alongside a `Chain`, never inside `Chain.steps`. Adding
  any checkpoints (even placed ones with matching inputs and figure totals)
  never bridges a broken link, never alters reconstructed verdicts, never
  upgrades route completeness, and never suppresses unattributed-`Safe`
  review.
* **Fail-closed placement (`Placed`, `placement_refused_of_differing_inputs`,
  `placement_refused_of_unrecorded_inputs`,
  `placement_refused_of_unrecorded_totals`,
  `placement_refused_of_mismatched_totals`)**:
  a checkpoint is placed on `(step, route)` only when both records compare
  the route, carry recorded equal inputs on both sides, carry recorded
  before/after figure totals, and match at least one endpoint's totals
  (`before`, `after`, or `both`).
* **Intra-step cancellation surfacing (`unlisted_move_surfaces_cancellation`,
  `unlisted_return_surfaces_cancellation`,
  `complete_cancellation_pair_surfaces_both`,
  `intra_step_cancellation_faithful_to_intermediate`,
  `step_matching_move_not_divergent`,
  `unchanged_checkpoint_row_not_divergent`,
  `cancellation_requires_placement`)**:
  placed checkpoints faithfully surface rows that moved out and back inside
  a step (including rows unlisted in the step because their net move was
  zero), while never fabricating cancellations from unplaced checkpoints or
  from checkpoint rows that agree with the step's endpoints.
-/

namespace QCore.MeasureChainCheckpoints

open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V
open QCore.MeasureConnect
open QCore.MeasureChainReverse

/-- Recorded figure totals (`totals.{before,after}.function_status`), or
`none` when unrecorded. -/
abbrev Totals := Option (V → Nat)

/-- How a checkpoint's figure totals align with a step's totals. -/
inductive CheckpointAnchor where
  | before
  | after
  | both
  deriving DecidableEq, Repr

/-- Per-route figure totals carried by a chain step. -/
structure StepTotals where
  beforeTotals : Nat → Totals
  afterTotals : Nat → Totals

/-- An unjoined figure/row checkpoint record (`--checkpoint`). -/
structure Checkpoint where
  beforeInputs : Nat → Ident
  afterInputs : Nat → Ident
  compares : Nat → Prop
  beforeTotals : Nat → Totals
  afterTotals : Nat → Totals
  recorded : Nat → Option (V × V)

/-- Equal recorded per-route inputs between a step and a checkpoint. -/
def EqualInputs (s : Step) (cp : Checkpoint) (r : Nat) : Prop :=
  s.compares r ∧ cp.compares r ∧
  s.before.inputs r ≠ unrecorded ∧ s.after.inputs r ≠ unrecorded ∧
  cp.beforeInputs r = s.before.inputs r ∧ cp.afterInputs r = s.after.inputs r

/-- Recorded figure-total alignment between a step and a checkpoint on route `r`. -/
def FiguresMatch (st : StepTotals) (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor) : Prop :=
  (∃ sb sa cb ca,
    st.beforeTotals r = some sb ∧ st.afterTotals r = some sa ∧
    cp.beforeTotals r = some cb ∧ cp.afterTotals r = some ca ∧
    match a with
    | .before => cb = sb ∧ ca ≠ sa
    | .after => cb ≠ sb ∧ ca = sa
    | .both => cb = sb ∧ ca = sa)

/-- Fail-closed placement of `cp` on `(s, st, r)` at anchor `a`. -/
def Placed (s : Step) (st : StepTotals) (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor) : Prop :=
  EqualInputs s cp r ∧ FiguresMatch st cp r a

/-- A chain annotated with unjoined figure checkpoints. Checkpoints are stored
separately from `chain.steps` so link verification, reconstruction,
completeness, and attribution remain strictly determined by `chain`. -/
structure ChainedWithCheckpoints where
  chain : Chain
  stepTotals : Nat → StepTotals
  checkpoints : List Checkpoint

namespace ChainedWithCheckpoints

def joined (cc : ChainedWithCheckpoints) (i j : Nat) : Prop :=
  cc.chain.joined i j

def verdict (cc : ChainedWithCheckpoints) (p w : Nat) : V :=
  cc.chain.verdict p w

def chainComplete (cc : ChainedWithCheckpoints) (r : Nat) : Prop :=
  cc.chain.chainComplete r

def review (cc : ChainedWithCheckpoints) (i w : Nat) : Prop :=
  cc.chain.review i w

end ChainedWithCheckpoints

/-! ## Non-bridging and chain-invariance theorems -/

/-- Adding any checkpoints never alters whether a link between steps joins. -/
theorem checkpoints_preserve_joined_iff (c : Chain) (st : Nat → StepTotals)
    (cps : List Checkpoint) (i j : Nat) :
    (ChainedWithCheckpoints.mk c st cps).joined i j ↔ c.joined i j :=
  Iff.rfl

/-- **Non-bridging (fail-closed)**: a broken link in `c` remains refused
regardless of which checkpoints are supplied, even if they have matching
inputs and totals. -/
theorem checkpoints_never_bridge_broken_link (c : Chain) (st : Nat → StepTotals)
    (cps : List Checkpoint) (i j : Nat) (hbroken : ¬ c.joined i j) :
    ¬ (ChainedWithCheckpoints.mk c st cps).joined i j :=
  hbroken

/-- Adding checkpoints never alters any reconstructed verdict of the chain. -/
theorem checkpoints_preserve_verdict (c : Chain) (st : Nat → StepTotals)
    (cps : List Checkpoint) (p w : Nat) :
    (ChainedWithCheckpoints.mk c st cps).verdict p w = c.verdict p w :=
  rfl

/-- Adding checkpoints never alters route completeness. -/
theorem checkpoints_preserve_completeness (c : Chain) (st : Nat → StepTotals)
    (cps : List Checkpoint) (r : Nat) :
    (ChainedWithCheckpoints.mk c st cps).chainComplete r ↔ c.chainComplete r :=
  Iff.rfl

/-- Adding checkpoints never suppresses unattributed-`Safe` review flags. -/
theorem checkpoints_preserve_review (c : Chain) (st : Nat → StepTotals)
    (cps : List Checkpoint) (i w : Nat) :
    (ChainedWithCheckpoints.mk c st cps).review i w ↔ c.review i w :=
  Iff.rfl

/-! ## Fail-closed placement refusals -/

theorem placement_refused_of_differing_inputs (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor)
    (hdiff : cp.beforeInputs r ≠ s.before.inputs r ∨ cp.afterInputs r ≠ s.after.inputs r) :
    ¬ Placed s st cp r a := by
  intro ⟨⟨_, _, _, _, hbi, hai⟩, _⟩
  cases hdiff with
  | inl h => exact h hbi
  | inr h => exact h hai

theorem placement_refused_of_unrecorded_inputs (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor)
    (hunrec : s.before.inputs r = unrecorded ∨ s.after.inputs r = unrecorded ∨
              cp.beforeInputs r = unrecorded ∨ cp.afterInputs r = unrecorded) :
    ¬ Placed s st cp r a := by
  intro ⟨⟨_, _, hsbi, hsai, hbi, hai⟩, _⟩
  rcases hunrec with h | h | h | h
  · exact hsbi h
  · exact hsai h
  · rw [hbi] at h; exact hsbi h
  · rw [hai] at h; exact hsai h

theorem placement_refused_of_unrecorded_totals (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor)
    (hunrec : st.beforeTotals r = none ∨ st.afterTotals r = none ∨
              cp.beforeTotals r = none ∨ cp.afterTotals r = none) :
    ¬ Placed s st cp r a := by
  intro ⟨_, sb, sa, cb, ca, hsb, hsa, hcb, hca, _⟩
  rcases hunrec with h | h | h | h
  · rw [h] at hsb; cases hsb
  · rw [h] at hsa; cases hsa
  · rw [h] at hcb; cases hcb
  · rw [h] at hca; cases hca

theorem placement_refused_of_mismatched_totals (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r : Nat) (a : CheckpointAnchor)
    (hdiff : cp.beforeTotals r ≠ st.beforeTotals r ∧ cp.afterTotals r ≠ st.afterTotals r) :
    ¬ Placed s st cp r a := by
  intro ⟨_, sb, sa, cb, ca, hsb, hsa, hcb, hca, hmatch⟩
  cases a with
  | before =>
    have hb : cb = sb := hmatch.1
    apply hdiff.1
    rw [hcb, hsb, hb]
  | after =>
    have ha : ca = sa := hmatch.2
    apply hdiff.2
    rw [hca, hsa, ha]
  | both =>
    have hb : cb = sb := hmatch.1
    apply hdiff.1
    rw [hcb, hsb, hb]

/-! ## Intra-step cancellation surfacing -/

/-- A verdict `v` observed on row `w` by checkpoint `cp` (at `anchor`) that
the enclosing step `s`'s endpoints do not exhibit. -/
def DivergentVerdict (s : Step) (cp : Checkpoint) (a : CheckpointAnchor) (w : Nat) (v : V) : Prop :=
  match s.recorded w with
  | none =>
    ∃ cb ca, cp.recorded w = some (cb, ca) ∧ cb ≠ ca ∧
      (((a = .before ∨ a = .both) ∧ v = ca) ∨ (a = .after ∧ v = cb))
  | some (sb, sa) =>
    ∃ cb ca, cp.recorded w = some (cb, ca) ∧ (v = cb ∨ v = ca) ∧ v ≠ sb ∧ v ≠ sa

/-- An intra-step cancellation on row `w` in `(s, st, r)` surfaced by a placed
checkpoint `cp` at intermediate verdict `v`: `s` has no net verdict change on
`w` (unlisted or equal ends) while `cp` exhibits `v` distinct from the step's
endpoint verdict. -/
def IntraStepCancellation (s : Step) (st : StepTotals) (cp : Checkpoint)
    (r : Nat) (w : Nat) (v : V) : Prop :=
  ∃ a, Placed s st cp r a ∧
    (s.recorded w = none ∨ ∃ e, s.recorded w = some (e, e)) ∧
    DivergentVerdict s cp a w v

/-- A complete intra-step cancellation pair: `cp1` anchored at `before` moves
`w` from `vEnd` to `vMid`, and `cp2` anchored at `after` returns `w` from
`vMid` to `vEnd`, while step `s` has no net verdict change on `w`. -/
def CompleteCancellationPair (s : Step) (st : StepTotals) (cp1 cp2 : Checkpoint)
    (r : Nat) (w : Nat) (vEnd vMid : V) : Prop :=
  vEnd ≠ vMid ∧
  Placed s st cp1 r .before ∧
  Placed s st cp2 r .after ∧
  (s.recorded w = none ∨ s.recorded w = some (vEnd, vEnd)) ∧
  cp1.recorded w = some (vEnd, vMid) ∧
  cp2.recorded w = some (vMid, vEnd)

/-- A placed checkpoint anchored at `before` (or `both`) that moves an
unlisted row `w` from `vEnd` to `vMid` (`vEnd ≠ vMid`) surfaces an
intra-step cancellation at `vMid`. -/
theorem unlisted_move_surfaces_cancellation (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r w : Nat) (a : CheckpointAnchor) (vEnd vMid : V)
    (ha : a = .before ∨ a = .both)
    (hplaced : Placed s st cp r a)
    (hunlisted : s.recorded w = none)
    (hcp : cp.recorded w = some (vEnd, vMid))
    (hne : vEnd ≠ vMid) :
    IntraStepCancellation s st cp r w vMid := by
  refine ⟨a, hplaced, Or.inl hunlisted, ?_⟩
  simp only [DivergentVerdict, hunlisted]
  exact ⟨vEnd, vMid, hcp, hne, Or.inl ⟨ha, rfl⟩⟩

/-- A placed checkpoint anchored at `after` that returns an unlisted row `w`
from `vMid` to `vEnd` (`vMid ≠ vEnd`) surfaces an intra-step cancellation
at `vMid`. -/
theorem unlisted_return_surfaces_cancellation (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r w : Nat) (vMid vEnd : V)
    (hplaced : Placed s st cp r .after)
    (hunlisted : s.recorded w = none)
    (hcp : cp.recorded w = some (vMid, vEnd))
    (hne : vMid ≠ vEnd) :
    IntraStepCancellation s st cp r w vMid := by
  refine ⟨.after, hplaced, Or.inl hunlisted, ?_⟩
  simp only [DivergentVerdict, hunlisted]
  exact ⟨vMid, vEnd, hcp, hne, Or.inr ⟨trivial, rfl⟩⟩

/-- A complete cancellation pair (`cp1: vEnd -> vMid` at `before`,
`cp2: vMid -> vEnd` at `after`) surfaces `IntraStepCancellation` at `vMid`
from both checkpoints. -/
theorem complete_cancellation_pair_surfaces_both (s : Step) (st : StepTotals)
    (cp1 cp2 : Checkpoint) (r w : Nat) (vEnd vMid : V)
    (hpair : CompleteCancellationPair s st cp1 cp2 r w vEnd vMid) :
    IntraStepCancellation s st cp1 r w vMid ∧
    IntraStepCancellation s st cp2 r w vMid := by
  rcases hpair with ⟨hne, hp1, hp2, hstep, hcp1, hcp2⟩
  cases hstep with
  | inl hunlisted =>
    exact ⟨unlisted_move_surfaces_cancellation s st cp1 r w .before vEnd vMid
             (Or.inl rfl) hp1 hunlisted hcp1 hne,
           unlisted_return_surfaces_cancellation s st cp2 r w vMid vEnd
             hp2 hunlisted hcp2 (Ne.symm hne)⟩
  | inr hsame =>
    constructor
    · refine ⟨.before, hp1, Or.inr ⟨vEnd, hsame⟩, ?_⟩
      simp only [DivergentVerdict, hsame]
      exact ⟨vEnd, vMid, hcp1, Or.inr rfl, Ne.symm hne, Ne.symm hne⟩
    · refine ⟨.after, hp2, Or.inr ⟨vEnd, hsame⟩, ?_⟩
      simp only [DivergentVerdict, hsame]
      exact ⟨vMid, vEnd, hcp2, Or.inl rfl, Ne.symm hne, Ne.symm hne⟩

/-- A checkpoint row whose verdict pair equals the step's own recorded pair
never produces a divergent verdict. -/
theorem step_matching_move_not_divergent (s : Step) (cp : Checkpoint)
    (a : CheckpointAnchor) (w : Nat) (sb sa v : V)
    (hs : s.recorded w = some (sb, sa))
    (hcp : cp.recorded w = some (sb, sa)) :
    ¬ DivergentVerdict s cp a w v := by
  simp only [DivergentVerdict, hs]
  intro ⟨cb, ca, hrec, hor, hnsb, hnsa⟩
  rw [hcp] at hrec
  injection hrec with hpair
  injection hpair with hcb hca
  subst hcb hca
  cases hor with
  | inl h => exact hnsb h
  | inr h => exact hnsa h

/-- A checkpoint row that did not move (`v -> v`) on an unlisted step row
never produces a divergent verdict. -/
theorem unchanged_checkpoint_row_not_divergent (s : Step) (cp : Checkpoint)
    (a : CheckpointAnchor) (w : Nat) (v v' : V)
    (hs : s.recorded w = none)
    (hcp : cp.recorded w = some (v, v)) :
    ¬ DivergentVerdict s cp a w v' := by
  simp only [DivergentVerdict, hs]
  intro ⟨cb, ca, hrec, hne, _⟩
  rw [hcp] at hrec
  injection hrec with hpair
  injection hpair with hcb hca
  subst hcb hca
  exact hne rfl

/-- Fail-closed: an intra-step cancellation is surfaced only when the
checkpoint is legitimately placed on `(s, st, r)`. -/
theorem cancellation_requires_placement (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r w : Nat) (v : V)
    (h : IntraStepCancellation s st cp r w v) :
    ∃ a, Placed s st cp r a := by
  rcases h with ⟨a, hplaced, _, _⟩
  exact ⟨a, hplaced⟩

/-- Faithfulness of checkpoint cancellation surfacing: when step `s` is
faithful to unchanged endpoints `(vEnd, vEnd)` and a placed `before`-anchored
checkpoint `cp` faithfully records `(vEnd, vMid)` with `vEnd ≠ vMid`, the
intermediate verdict `vMid` is surfaced as an intra-step cancellation. -/
theorem intra_step_cancellation_faithful_to_intermediate (s : Step) (st : StepTotals)
    (cp : Checkpoint) (r w : Nat) (vEnd vMid : V)
    (hs : StepFaithful s vEnd vEnd w)
    (hplaced : Placed s st cp r .before)
    (hcp : cp.recorded w = some (vEnd, vMid))
    (hne : vEnd ≠ vMid) :
    IntraStepCancellation s st cp r w vMid := by
  cases hrec : s.recorded w with
  | none =>
    exact unlisted_move_surfaces_cancellation s st cp r w .before vEnd vMid
      (Or.inl rfl) hplaced hrec hcp hne
  | some p =>
    cases p with
    | mk sb sa =>
      have ⟨hsb, hsa⟩ := hs.1 sb sa hrec
      rw [hsb, hsa] at hrec
      refine ⟨.before, hplaced, Or.inr ⟨vEnd, hrec⟩, ?_⟩
      simp only [DivergentVerdict, hrec]
      exact ⟨vEnd, vMid, hcp, Or.inr rfl, Ne.symm hne, Ne.symm hne⟩

end QCore.MeasureChainCheckpoints
