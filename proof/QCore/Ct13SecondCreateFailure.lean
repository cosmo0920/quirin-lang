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

import QCore.TaskTraceFailures

/-!
# CT13 proof leg — second create fails after first succeeds

Case CT13 (`compiler/tests/fixtures/ct/CT13/case.qr`): "Second create fails
after first succeeds — First task must still be joined."

Under the scripted arm `spawn_outcomes: [true, false]`, CT13's artifact
produces a 5-event two-actor trace over `QCore.TaskTraceFailures`:
`spawned 1 0`, `creationFailed 0`, `completed 1 (.i32 42)`, `joined 1`,
`completed 0 (.i32 42)`.

Bound by `compiler/tests/ct13_proof_leg.rs::ct13_artifact_is_the_lean_proved_second_create_failure_shape`.
-/

namespace QCore.Ct13SecondCreateFailure

open QCore.TaskTraceFailures

def spawnFirst : FEvent := .spawned 1 0
def failedSecond : FEvent := .creationFailed 0
def childOneResult : FEvent := .completed 1 (.i32 42)
def joinFirst : FEvent := .joined 1
def rootResult : FEvent := .completed 0 (.i32 42)

def referenceRun : List FEvent :=
  [spawnFirst, failedSecond, childOneResult, joinFirst, rootResult]

def parentOrder : List FEvent :=
  [spawnFirst, failedSecond, joinFirst, rootResult]

def isAnySpawn : FEvent → Bool
  | .spawned _ _ => true
  | _ => false

theorem ct13_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct13_trace_digest : mixTrace referenceRun = 2143685617637265337 := by decide

/-- Total decision procedure for CT13's second-create-failure recovery property. -/
def dischargesSecondCreateFailure (trace : List FEvent) : Bool :=
  trace.length == 5
    && projection trace 0 == parentOrder
    && projection trace 1 == [childOneResult]
    && trace.countP (isCreationOf 1) == 1
    && trace.countP isAnySpawn == 1
    && trace.countP isCreationFailure == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem ct13_reference_run_discharges_second_create_failure :
    dischargesSecondCreateFailure referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_parent_order_is_spawn_fail_join_complete {t : List FEvent}
    (h : dischargesSecondCreateFailure t = true) :
    parentOrder.Sublist t := by
  simp only [dischargesSecondCreateFailure, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_only_first_child_is_created {t : List FEvent}
    (h : dischargesSecondCreateFailure t = true) :
    t.countP (isCreationOf 1) = 1 ∧ t.countP isAnySpawn = 1 ∧ t.countP isCreationFailure = 1 := by
  simp only [dischargesSecondCreateFailure, Bool.and_eq_true, beq_iff_eq] at h
  exact ⟨h.1.1.1.1.2, h.1.1.1.2, h.1.1.2⟩

theorem discharged_first_child_completes_and_is_joined {t : List FEvent}
    (h : dischargesSecondCreateFailure t = true) :
    t.countP (isCompletionOf 1) = 1 ∧ t.countP (isJoinOf 1) = 1 ∧ childOneResult ∈ t := by
  simp only [dischargesSecondCreateFailure, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.2, h.2, ?_⟩
  have hmem : childOneResult ∈ projection t 1 := by
    rw [h.1.1.1.1.1.2]; simp
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

theorem every_admitted_rendering_discharges_second_create_failure {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesSecondCreateFailure observed = true := by
  have hlen := admitted_traces_have_same_length referenceRun observed hrel
  have hsub := admitted_traces_subset referenceRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences referenceRun observed hrel
  have hp0 : projection observed 0 = parentOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = [childOneResult] :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hmem_spawn : spawnFirst ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_fail : failedSecond ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_join : joinFirst ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_comp : childOneResult ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp)
  have hc_c1 : observed.countP (isCreationOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_spawn
  have hc_sp : observed.countP isAnySpawn = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_spawn
  have hc_cf : observed.countP isCreationFailure = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_fail
  have hc_cp : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_jn : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesSecondCreateFailure, hlen, referenceRun, hp0, hp1,
    hc_c1, hc_sp, hc_cf, hc_cp, hc_jn]

/-! ## Named refusals (controls) -/

theorem an_unjoined_first_child_is_refused :
    dischargesSecondCreateFailure
      [spawnFirst, failedSecond, childOneResult, rootResult] = false := by decide

theorem a_missing_creation_failure_is_refused :
    dischargesSecondCreateFailure
      [spawnFirst, childOneResult, joinFirst, rootResult] = false := by decide

theorem a_second_spawned_child_is_refused :
    dischargesSecondCreateFailure
      [spawnFirst, .spawned 2 0, childOneResult, joinFirst, rootResult] = false := by decide

theorem a_wrong_child_result_is_refused :
    dischargesSecondCreateFailure
      [spawnFirst, failedSecond, .completed 1 (.i32 7), joinFirst, rootResult] = false := by decide

theorem a_double_join_is_refused :
    dischargesSecondCreateFailure
      [spawnFirst, failedSecond, childOneResult, joinFirst, joinFirst, rootResult] = false := by decide

end QCore.Ct13SecondCreateFailure
