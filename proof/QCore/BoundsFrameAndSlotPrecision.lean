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
import QCore.IndexExtentFrames

/-!
# Bounds frame and slot precision conformance boundary
(card CG24-FRAME-AND-SLOT-PRECISION, gateway rule 11e)

Formalizes the fail-closed conformance boundary over `QCore.IndexExtent` and
`QCore.IndexExtentFrames` matching `crates/qcore-c-gateway/src/index_extent.rs`
(`frame_of`, `apply_calls`, `loop_stmt`, `value_update`, `return_extent`,
`analyze_bounds_c11`) and `crates/qcore-core/src/index_extent_frames.rs`
(`CallFrame`, `Facts::call_frame`, `frame_at_call`).

## Fail-closed boundary (never `.safe`)

1. **No frame summary inference** (`helper(p); p[0] = 1;`):
   bounds frames are only declared or refuted, never inferred from a callee's
   body (`frameAtCall none ... = .unstated`). Calling an in-unit helper
   without a declared bounds frame applies `.unstated`, withdrawing every
   non-source pointer extent (`AllSource`), so `p[0] = 1` decides
   `.undecided .missingExtent` (`bounds-missing-extent`) and never certifies
   `.safe`. Likewise, a refuted declaration falls back to `.unstated`.
2. **Loop call invalidation** (`for (int i = 0; i < 4; i++) { touch(p); p[i] = 1; }`):
   a loop containing any call withdraws every non-source pointer extent at loop
   entry (`loopEntryWithCall true s = withdrawNonSource s`), and an unmodeled
   call inside the body also applies `.unstated`. Thus `p[i] = 1` has no extent
   (`.undecided .missingExtent`) and never certifies `.safe`.
3. **Reallocated slot receives no inferred extent**
   (`int *q = (int *)my_realloc(p, 16); q[0] = 1;` and `bounds_frame_moves` on
   `&p`): neither an uncontracted `realloc`-style return nor a moving slot
   frame infers a new extent for the reallocated pointer (`extent = none`), so
   the subsequent write decides `.undecided .missingExtent` and never certifies
   `.safe`.

## Admitted positive control (`.safe`)

- **Direct fixed-size automatic array write**
  (`int a[4]; for (int i = 0; i < 4; i++) { a[i] = 1; }`):
  a source-established fixed array retains its extent (`some (.const 4)`), and
  with an in-bounds index (`[0, 4)` or constant `0 ≤ i < 4`) `elementAccess`
  returns `.inBounds`, certifying `.safe`, backed by
  `QCore.IndexExtent.element_access_sound`.
-/

namespace QCore.BoundsFrameAndSlotPrecision

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   Describes elementAccess boundsVerdict
   element_access_sound safe_only_when_every_obligation_discharges)

open QCore.IndexExtentFrames
  (Mode Touch Frame PFact State
   withdrawNonSource callFrame Clear AllSource frameAtCall
   write_frame_withdraws_its_local move_frame_withdraws_declared_facts
   a_refuted_frame_is_unstated)

/-! ## State-level frame, loop, and slot-invalidation laws -/

/-- An undeclared callee (including an in-unit local helper with no bounds
declaration) receives no inferred frame summary: `frameAtCall` returns
`.unstated`. -/
theorem undeclared_helper_never_inferred (refuted held : Bool) :
    frameAtCall none refuted held = .unstated := by
  cases refuted <;> rfl

/-- Applying an unstated call frame withdraws every non-source pointer fact,
leaving only source-established objects (`AllSource`). -/
theorem unstated_call_withdraws_non_source (s : State) :
    AllSource (callFrame .unstated s) := by
  intro p hp
  exact (List.mem_filter.mp hp).2

/-- Applying a refuted declared frame withdraws every non-source pointer fact. -/
theorem refuted_frame_withdraws_non_source (d : Option (List Touch)) (held : Bool) (s : State) :
    AllSource (callFrame (frameAtCall d true held) s) := by
  rw [a_refuted_frame_is_unstated]
  exact unstated_call_withdraws_non_source s

/-- Loop-entry invalidation (`index_extent.rs::loop_stmt`): when a loop's
condition, increment, or body contains any call, all non-source pointer facts
are withdrawn at loop entry. -/
def loopEntryWithCall (hasCall : Bool) (s : State) : State :=
  if hasCall then withdrawNonSource s else s

/-- A loop containing an unmodeled (or any) call never preserves non-source
pointer extents at loop entry. -/
theorem loop_with_call_withdraws_non_source (s : State) :
    AllSource (loopEntryWithCall true s) := by
  intro p hp
  exact (List.mem_filter.mp hp).2

/-- A loop containing a call still preserves source-established object facts
(such as a fixed-size automatic array `int a[4]`). -/
theorem loop_with_call_keeps_source (s : State) (p : PFact)
    (hp : p ∈ s.pointers) (hsrc : p.source = true) :
    p ∈ (loopEntryWithCall true s).pointers := by
  exact List.mem_filter.mpr ⟨hp, hsrc⟩

/-- A moving slot frame (`bounds_frame_moves` receiving `&slot`) withdraws both
the slot variable's own facts (`Clear slot`) and every non-source pointer fact
(`AllSource`), leaving no inferred extent for the reallocated slot. -/
theorem moving_slot_frame_clears_slot_and_non_source
    (ts : List Touch) (held : Bool) (s : State) (slot : Nat)
    (ht : Touch.mk .moves (some slot) ∈ ts) :
    Clear slot (callFrame (.closed ts held) s) ∧
      AllSource (callFrame (.closed ts held) s) :=
  ⟨write_frame_withdraws_its_local ts held s .moves slot (by decide) ht,
   move_frame_withdraws_declared_facts ts held s (some slot) ht⟩

/-! ## Access provenance, obligations, and verdicts -/

/-- Provenance of the base pointer extent at an element write obligation
(`index_extent.rs::target`, `value_update`, `loop_stmt`, `apply_calls`). -/
inductive BaseExtentProvenance where
  /-- Source-established fixed-size automatic array (`int a[len];`). -/
  | directFixedArray (len : Nat)
  /-- Non-source pointer after calling an undeclared local helper
  (`helper(p); p[0] = 1;`): no frame summary is inferred. -/
  | afterUndeclaredHelper
  /-- Non-source pointer after calling a callee whose body refuted its declared
  bounds frame: caller falls back to `.unstated`. -/
  | afterRefutedFrame
  /-- Non-source pointer written inside a loop containing an unmodeled call
  (`for (int i = 0; i < 4; i++) { touch(p); p[i] = 1; }`). -/
  | inLoopWithUnmodeledCall
  /-- Pointer returned by an uncontracted `realloc`-style allocator
  (`int *q = (int *)my_realloc(p, 16); q[0] = 1;`): no extent inferred. -/
  | afterReallocReturn
  /-- Pointer slot rewritten by a `bounds_frame_moves` callee
  (`grow_slot(&p, 16); p[0] = 1;`): reallocated slot gets no inferred extent. -/
  | afterMovingSlotFrame
  deriving DecidableEq, Repr

/-- Extent available to `elementAccess` for each `BaseExtentProvenance`.
Only a source-established fixed array carries an extent here; every unmodeled,
refuted, loop-call-invalidated, or reallocated-slot provenance yields `none`. -/
def extentOf : BaseExtentProvenance → Option Count
  | .directFixedArray len => some (.const len)
  | .afterUndeclaredHelper => none
  | .afterRefutedFrame => none
  | .inLoopWithUnmodeledCall => none
  | .afterReallocReturn => none
  | .afterMovingSlotFrame => none

/-- A bounds write obligation with its base provenance, index fact, and
reachability flag. -/
structure WriteObligation where
  base : BaseExtentProvenance
  index : IndexFact
  reachable : Bool
  deriving DecidableEq, Repr

/-- Core decision of one write obligation (`index_extent.rs::decide_access`). -/
def decideObligation (o : WriteObligation) : Decision :=
  elementAccess (extentOf o.base) o.index

/-- Map a `Decision` and reachability flag to `QCore.IndexExtent.Outcome`
(`index_extent.rs::outcome_of`). -/
def outcomeOf (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided .missingExtent => .unresolved 0
  | .undecided .unsupportedRange => .unresolved 1
  | .undecided _ => .unresolved 2

/-- Unheld judgement pair `(actual, hypothetical)` for one write obligation. -/
def obligationJudgement (o : WriteObligation) : Outcome × Outcome :=
  let out := outcomeOf (decideObligation o) o.reachable
  (out, out)

/-- Function-level bounds verdict over write obligations and function-level
refusal reasons. -/
def functionVerdict (os : List WriteObligation) (reasons : Nat) : Verdict :=
  boundsVerdict (os.map obligationJudgement) reasons

/-! ## Fail-closed refusal laws (`bounds-missing-extent`, never `.safe`) -/

theorem undeclared_helper_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.afterUndeclaredHelper, idx, r⟩ = .undecided .missingExtent := rfl

theorem refuted_frame_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.afterRefutedFrame, idx, r⟩ = .undecided .missingExtent := rfl

theorem loop_unmodeled_call_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.inLoopWithUnmodeledCall, idx, r⟩ = .undecided .missingExtent := rfl

theorem realloc_return_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.afterReallocReturn, idx, r⟩ = .undecided .missingExtent := rfl

theorem moving_slot_frame_write_missing_extent (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.afterMovingSlotFrame, idx, r⟩ = .undecided .missingExtent := rfl

/-- Any obligation deciding `.undecided .missingExtent` prevents `.safe`. -/
theorem any_missing_extent_prevents_safe (os : List WriteObligation) (reasons : Nat)
    (o : WriteObligation) (ho : o ∈ os) (hd : decideObligation o = .undecided .missingExtent) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  have hmem : obligationJudgement o ∈ os.map obligationJudgement :=
    List.mem_map_of_mem ho
  have hclear := hdis.2 (obligationJudgement o) hmem
  simp [obligationJudgement, hd, outcomeOf, Outcome.clear] at hclear

theorem undeclared_helper_write_never_safe (os : List WriteObligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : ⟨.afterUndeclaredHelper, idx, r⟩ ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem refuted_frame_write_never_safe (os : List WriteObligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : ⟨.afterRefutedFrame, idx, r⟩ ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem loop_unmodeled_call_write_never_safe (os : List WriteObligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : ⟨.inLoopWithUnmodeledCall, idx, r⟩ ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem realloc_return_write_never_safe (os : List WriteObligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : ⟨.afterReallocReturn, idx, r⟩ ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

theorem moving_slot_frame_write_never_safe (os : List WriteObligation) (reasons : Nat)
    (idx : IndexFact) (r : Bool) (ho : ⟨.afterMovingSlotFrame, idx, r⟩ ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_missing_extent_prevents_safe os reasons _ ho rfl

/-! ## Positive controls and soundness of `.safe` -/

/-- A direct fixed-size automatic array write with a proved in-bounds constant
index (`0 ≤ i < n`) certifies `.safe`, and every index value is in bounds. -/
theorem direct_fixed_array_const_write_safe (n : Nat) (i : Int) (r : Bool)
    (hin : 0 ≤ i ∧ i < (n : Int)) :
    functionVerdict [⟨.directFixedArray n, .const i, r⟩] 0 = .safe ∧
      ∀ env v, Describes env (.const i) v → 0 ≤ v ∧ v < (n : Int) := by
  have hd : elementAccess (some (.const n)) (.const i) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hin]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, extentOf, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.const i) v hd hv

/-- A direct fixed-size automatic array write with a proved counted-loop index
(`0 ≤ i < n`, `0 < n`) certifies `.safe`, and every loop value is in bounds. -/
theorem direct_fixed_array_loop_write_safe (n : Nat) (r : Bool) (hn : 0 < n) :
    functionVerdict [⟨.directFixedArray n, .range 0 (.const n), r⟩] 0 = .safe ∧
      ∀ env v, Describes env (.range 0 (.const n)) v → 0 ≤ v ∧ v < (n : Int) := by
  have hne : n ≠ 0 := by omega
  have hd : elementAccess (some (.const n)) (.range 0 (.const n)) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hne]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, extentOf, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.range 0 (.const n)) v hd hv

/-- A `.safe` function has zero refusal reasons, and every write obligation
uses a source-established `directFixedArray` extent with an in-bounds index. -/
theorem safe_function_implies_source_extent_and_inBounds
    (os : List WriteObligation) (reasons : Nat)
    (hsafe : functionVerdict os reasons = .safe) :
    reasons = 0 ∧
      ∀ o ∈ os, ∃ n, o.base = .directFixedArray n ∧
        elementAccess (some (.const n)) o.index = .inBounds := by
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  refine ⟨hdis.1, fun o ho => ?_⟩
  have hclear := hdis.2 _ (List.mem_map_of_mem ho)
  simp only [obligationJudgement, decideObligation] at hclear
  cases hb : o.base with
  | directFixedArray n =>
      refine ⟨n, rfl, ?_⟩
      simp only [hb, extentOf] at hclear
      cases hres : elementAccess (some (.const n)) o.index with
      | inBounds => rfl
      | outOfBounds => simp [hres, outcomeOf, Outcome.clear] at hclear
      | undecided ref => cases ref <;> simp [hres, outcomeOf, Outcome.clear] at hclear
  | afterUndeclaredHelper =>
      simp [hb, extentOf, elementAccess, outcomeOf, Outcome.clear] at hclear
  | afterRefutedFrame =>
      simp [hb, extentOf, elementAccess, outcomeOf, Outcome.clear] at hclear
  | inLoopWithUnmodeledCall =>
      simp [hb, extentOf, elementAccess, outcomeOf, Outcome.clear] at hclear
  | afterReallocReturn =>
      simp [hb, extentOf, elementAccess, outcomeOf, Outcome.clear] at hclear
  | afterMovingSlotFrame =>
      simp [hb, extentOf, elementAccess, outcomeOf, Outcome.clear] at hclear

/-! ## Concrete conformance boundary vectors -/

/-- `(obligations, reasons, expected verdict)`. -/
def boundaryVectors : List (List WriteObligation × Nat × Verdict) := [
  -- (a) Undeclared local helper: helper(p); p[0] = 1; -> Unknown (never Safe)
  ([⟨.afterUndeclaredHelper, .const 0, false⟩], 0, .unknown),
  -- Refuted declared frame: caller sees unstated -> Unknown (never Safe)
  ([⟨.afterRefutedFrame, .const 0, false⟩], 0, .unknown),
  -- (b) Loop containing unmodeled call: for (i = 0; i < 4; i++) { touch(p); p[i] = 1; } -> Unknown
  ([⟨.inLoopWithUnmodeledCall, .range 0 (.const 4), false⟩], 0, .unknown),
  -- (c) Realloc-returned pointer: int *q = (int *)my_realloc(p, 16); q[0] = 1; -> Unknown
  ([⟨.afterReallocReturn, .const 0, false⟩], 0, .unknown),
  -- (c') Moving slot frame: grow_slot(&p, 16); p[0] = 1; -> Unknown
  ([⟨.afterMovingSlotFrame, .const 0, false⟩], 0, .unknown),
  -- Positive control: direct fixed-size automatic array loop write -> Safe
  ([⟨.directFixedArray 4, .range 0 (.const 4), false⟩], 0, .safe),
  -- Positive control: direct fixed-size automatic array constant write -> Safe
  ([⟨.directFixedArray 4, .const 0, true⟩], 0, .safe),
  -- Mixed: clean fixed-array write + realloc write -> Unknown
  ([⟨.directFixedArray 4, .const 0, true⟩,
    ⟨.afterReallocReturn, .const 0, false⟩], 0, .unknown)
]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (os, r, v) => functionVerdict os r == v) = true := by
  decide

end QCore.BoundsFrameAndSlotPrecision
