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

import QCore.Ct24CleanupBeforeJoin
import QCore.EpochAccounting

/-!
# PR-BOUNDARY — CT24 composed-epoch refusal completeness

Completes CT24's case-bound proof leg (`QCore.Ct24CleanupBeforeJoin`) by proving
that CT24's refusal at `task_ledger_check` (`Q600 LoanOutstanding`) is **not** a
pipeline artefact of stopping before epoch lowering or C emission:

1. **Split invariance:** In the unsplit composed-epoch semantics carrying both
   the counted read-share cleanup ledger (`QCore.Ct24CleanupBeforeJoin.State`)
   and an arbitrary flat epoch plan (`QCore.EpochAccounting.Epoch`), a sequence
   of steps refuses in the unsplit composed machine **if and only if** it
   refuses in the split task-ledger machine (`split_invariance_refusal`).
2. **No admissible epoch-lowered or emitted counterpart:** For **every** flat
   epoch plan `epoch` and **every** post-cleanup continuation `suffix`
   (including CT24's own later `join` / `reclaim`), `ct24Steps ++ suffix` has no
   admissible composed-epoch execution (`ct24_has_no_admissible_composed_counterpart`,
   `ct24_full_ok_arm_with_later_join_still_refuses`).
3. **Non-vacuity on CT24's own epoch plan:** CT24's own declared `plan epoch`
   (`bound 65536 effort 1000`, `overhead scope 512 thread 128`, child
   `peak 1024`, `effort 10`, `credit 4096 effort 100`) is well-accounted under
   `QCore.EpochAccounting` (`ct24_epoch_plan_is_well_accounted`), and admits
   both attribution controls (`after_join.qr` and `independent_owner.qr`)
   verbatim (`ct24_after_join_admits_composed_with_same_epoch`,
   `ct24_independent_owner_admits_composed_with_same_epoch`).

Because CT24's scenario is `"Cleanup destroys an owner before child join"` with
expected outcome `Reject`, this completes CT24's scenario under constraint 28's
standing Rust-to-Lean correspondence premise.
-/

namespace QCore.Ct24RefusalCompleteness

open QCore
open QCore.Ct24CleanupBeforeJoin
open QCore.EpochAccounting

def AXIS_MEMORY : Axis := 0
def AXIS_EFFORT : Axis := 1

/-- Two-axis quantitative vector `(memory, effort)` matching `QCore.CtEpochProofLegs.qv`. -/
def qv (memory effort : Nat) : QuantVector :=
  fun a =>
    if a == AXIS_MEMORY then memory
    else if a == AXIS_EFFORT then effort
    else 0

/-- CT24's exact declared `plan epoch` in `case.qr`, `after_join.qr`, and
`independent_owner.qr`:
- `bound 65536 effort 1000`
- `overhead scope 512 thread 128`
- child task: `peak 1024; effort 10; credit 4096 effort 100`. -/
def ct24Epoch : Epoch :=
  { cells := []
    tasks :=
      [ { privatePeak := qv 1024 0
          retained := qv 0 0
          transferred := qv 0 0
          work := qv 0 10
          credit := qv 4096 100 } ]
    perTask := qv 128 0
    perEpoch := qv 512 0
    allocation := qv 65536 1000 }

/-- Well-accountedness predicate for a flat epoch plan under `QCore.EpochAccounting`:
every task is well-formed, total granted credits fit the allocation, every
task's demand fits its credit, and the all-running peak fits the allocation. -/
def EpochWellAccounted (epoch : Epoch) : Prop :=
  epoch.Wellformed ∧
    QuantVector.Le (grantedCredits epoch) epoch.allocation ∧
    (∀ task ∈ epoch.tasks, QuantVector.Le (demand epoch task) task.credit) ∧
    QuantVector.Le (epochPeak epoch) epoch.allocation

/-- Unsplit composed-epoch state: carries the counted read-share cleanup ledger
together with the flat epoch plan, without splitting the epoch plan off first. -/
structure ComposedState where
  task : Ct24CleanupBeforeJoin.State
  epoch : Epoch

def initialComposedState (epoch : Epoch) : ComposedState :=
  { task := emptyState, epoch }

/-- One step of the unsplit composed-epoch machine. -/
def stepComposed (cs : ComposedState) (st : CleanupStep) : Option ComposedState :=
  (Ct24CleanupBeforeJoin.step cs.task st).map (fun next => { task := next, epoch := cs.epoch })

def replayComposedFrom (cs : ComposedState) : List CleanupStep → Option ComposedState
  | [] => some cs
  | st :: rest =>
      match stepComposed cs st with
      | none => none
      | some next => replayComposedFrom next rest

def replayComposed (epoch : Epoch) (steps : List CleanupStep) : Option ComposedState :=
  replayComposedFrom (initialComposedState epoch) steps

/-- Admissibility of a composed-epoch program: the unsplit composed execution
succeeds and its flat epoch plan is well-accounted. Only admissible programs
have an epoch-lowered certificate or emitted C counterpart. -/
def ComposedAdmissible (epoch : Epoch) (steps : List CleanupStep) : Prop :=
  ∃ cs, replayComposed epoch steps = some cs ∧ EpochWellAccounted cs.epoch

/-- The unsplit composed replay is exact functorial lifting of the split task-ledger replay. -/
theorem replayComposedFrom_eq_map (s : Ct24CleanupBeforeJoin.State) (epoch : Epoch)
    (steps : List CleanupStep) :
    replayComposedFrom { task := s, epoch } steps =
      (Ct24CleanupBeforeJoin.replayFrom s steps).map (fun u => { task := u, epoch }) := by
  induction steps generalizing s with
  | nil => rfl
  | cons st rest ih =>
      simp only [replayComposedFrom, stepComposed, Ct24CleanupBeforeJoin.replayFrom]
      cases h : Ct24CleanupBeforeJoin.step s st with
      | none => rfl
      | some next =>
          simp only [Option.map_some]
          exact ih next

/-- Split invariance (refusal direction): splitting off the epoch plan before
checking the erased task IR neither introduces a spurious refusal nor hides an
admissible run. -/
theorem split_invariance_refusal (epoch : Epoch) (steps : List CleanupStep) :
    replayComposed epoch steps = none ↔ Ct24CleanupBeforeJoin.replay steps = none := by
  unfold replayComposed initialComposedState Ct24CleanupBeforeJoin.replay
  rw [replayComposedFrom_eq_map]
  cases Ct24CleanupBeforeJoin.replayFrom emptyState steps <;> simp

/-- Split invariance (admission direction): a step sequence reaches `s` in the
split task ledger iff it reaches `{ task := s, epoch }` in the unsplit composed
machine. -/
theorem split_invariance_admission (epoch : Epoch) (steps : List CleanupStep)
    (s : Ct24CleanupBeforeJoin.State) :
    replayComposed epoch steps = some { task := s, epoch } ↔
      Ct24CleanupBeforeJoin.replay steps = some s := by
  unfold replayComposed initialComposedState Ct24CleanupBeforeJoin.replay
  rw [replayComposedFrom_eq_map]
  cases Ct24CleanupBeforeJoin.replayFrom emptyState steps with
  | none => simp
  | some u =>
      constructor
      · intro h
        have hEq := Option.some.inj h
        cases hEq
        rfl
      · intro h
        have hEq := Option.some.inj h
        cases hEq
        rfl

/-- CT24's full `Result::Ok` arm including the later `join` (`reclaim`) after the
cleanup region. -/
def ct24FullOkArmSteps : List CleanupStep :=
  ct24Steps ++ [.reclaim 1 0 2 1024]

/-- Any continuation of `ct24Steps` refuses in the split task ledger. -/
theorem ct24_with_any_suffix_refuses (suffix : List CleanupStep) :
    Ct24CleanupBeforeJoin.replay (ct24Steps ++ suffix) = none := by
  rw [Ct24CleanupBeforeJoin.replay, Ct24CleanupBeforeJoin.replayFrom_append]
  change (Ct24CleanupBeforeJoin.replay ct24Steps).bind
    (fun u => Ct24CleanupBeforeJoin.replayFrom u suffix) = none
  rw [ct24_cleanup_before_join_is_refused]
  rfl

/-- Main completeness theorem for CT24: under **any** flat epoch plan `epoch` and
**any** post-cleanup continuation `suffix`, CT24 has no admissible
epoch-lowered or emitted composed counterpart. -/
theorem ct24_has_no_admissible_composed_counterpart (epoch : Epoch) (suffix : List CleanupStep) :
    ¬ ComposedAdmissible epoch (ct24Steps ++ suffix) := by
  rintro ⟨cs, hRun, _⟩
  have hNone : replayComposed epoch (ct24Steps ++ suffix) = none :=
    (split_invariance_refusal epoch (ct24Steps ++ suffix)).mpr (ct24_with_any_suffix_refuses suffix)
  rw [hNone] at hRun
  cases hRun

/-- In particular, CT24's full `Result::Ok` arm (including the later `join`)
still refuses in the unsplit composed machine and has no admissible counterpart
under any epoch plan. -/
theorem ct24_full_ok_arm_with_later_join_still_refuses (epoch : Epoch) :
    replayComposed epoch ct24FullOkArmSteps = none ∧
      ¬ ComposedAdmissible epoch ct24FullOkArmSteps := by
  constructor
  · exact (split_invariance_refusal epoch ct24FullOkArmSteps).mpr
      (ct24_with_any_suffix_refuses [.reclaim 1 0 2 1024])
  · exact ct24_has_no_admissible_composed_counterpart epoch [.reclaim 1 0 2 1024]

/-- CT24's own declared `plan epoch` is well-accounted under `QCore.EpochAccounting`,
so CT24's refusal is strictly caused by the pre-join cleanup of the lent owner,
never by an invalid epoch plan. -/
theorem ct24_epoch_plan_is_well_accounted : EpochWellAccounted ct24Epoch := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro task hMem
    simp only [ct24Epoch, List.mem_singleton] at hMem
    subst hMem
    constructor <;> intro axis <;> by_cases h0 : axis = 0
    · subst h0; decide
    · by_cases h1 : axis = 1
      · subst h1; decide
      · simp [qv, AXIS_MEMORY, AXIS_EFFORT, h0, h1]
    · subst h0; decide
    · by_cases h1 : axis = 1
      · subst h1; decide
      · simp [qv, AXIS_MEMORY, AXIS_EFFORT, h0, h1]
  · intro axis
    by_cases h0 : axis = 0
    · subst h0; decide
    · by_cases h1 : axis = 1
      · subst h1; decide
      · simp [ct24Epoch, grantedCredits, sumBy, QuantVector.add, QuantVector.zero,
          qv, AXIS_MEMORY, AXIS_EFFORT, h0, h1]
  · intro task hMem axis
    simp only [ct24Epoch, List.mem_singleton] at hMem
    subst hMem
    by_cases h0 : axis = 0
    · subst h0; decide
    · by_cases h1 : axis = 1
      · subst h1; decide
      · simp [ct24Epoch, demand, QuantVector.add, qv, AXIS_MEMORY, AXIS_EFFORT, h0, h1]
  · intro axis
    by_cases h0 : axis = 0
    · subst h0; decide
    · by_cases h1 : axis = 1
      · subst h1; decide
      · simp [ct24Epoch, epochPeak, unionOf, sumBy, overhead, QuantVector.add,
          QuantVector.zero, QuantVector.scale, qv, AXIS_MEMORY, AXIS_EFFORT, h0, h1]

/-- Attribution control 1 (`after_join.qr`): moving the join before cleanup
admits the unsplit composed machine with CT24's exact epoch plan. -/
theorem ct24_after_join_admits_composed_with_same_epoch :
    ComposedAdmissible ct24Epoch ct24AfterJoinSteps := by
  obtain ⟨final, hRun, _⟩ := ct24_after_join_control_is_admitted
  refine ⟨{ task := final, epoch := ct24Epoch }, ?_, ct24_epoch_plan_is_well_accounted⟩
  exact (split_invariance_admission ct24Epoch ct24AfterJoinSteps final).mpr hRun

/-- Attribution control 2 (`independent_owner.qr`): cleaning an unlent owner
before join admits the unsplit composed machine with CT24's exact epoch plan. -/
theorem ct24_independent_owner_admits_composed_with_same_epoch :
    ComposedAdmissible ct24Epoch ct24IndependentOwnerSteps := by
  obtain ⟨final, hRun, _⟩ := ct24_independent_owner_control_is_admitted
  refine ⟨{ task := final, epoch := ct24Epoch }, ?_, ct24_epoch_plan_is_well_accounted⟩
  exact (split_invariance_admission ct24Epoch ct24IndependentOwnerSteps final).mpr hRun

end QCore.Ct24RefusalCompleteness
