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
# CT20 proof leg — in-scope handler joins siblings before rethrow

Case CT20 (`compiler/tests/fixtures/ct/CT20/case.qr`): "In-scope handler
joins siblings before rethrow — Accept with all result obligations accounted."

Under the scripted arm `spawn_outcomes: [true, false]`, CT20's artifact
allocates buffer `1`, spawns child `1` moving buffer `1`, fails on spawning
child `2` (`creationFailed 1`), and in the in-scope `Err` handler joins child
`1`, drops its returned buffer `1`, and rethrows `SpawnError`.

Bound by `compiler/tests/ct20_proof_leg.rs::ct20_artifact_is_the_lean_proved_handler_sibling_join_shape`.
-/

namespace QCore.Ct20HandlerSiblingJoin

open QCore.TaskTraceFailures

def parentAlloc : FEvent := .allocated 0 1 42
def spawnFirst : FEvent := .spawned 1 0
def failedSecond : FEvent := .creationFailed 1
def childOneReturn : FEvent := .completed 1 (.buffer 1)
def joinFirst : FEvent := .joined 1
def parentDrop : FEvent := .dropped 0 1
def rootRethrow : FEvent := .completed 0 (.error tagSpawnError)

def referenceRun : List FEvent :=
  [parentAlloc, spawnFirst, failedSecond, childOneReturn, joinFirst, parentDrop, rootRethrow]

def parentOrder : List FEvent :=
  [parentAlloc, spawnFirst, failedSecond, joinFirst, parentDrop, rootRethrow]

theorem ct20_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct20_trace_digest : mixTrace referenceRun = 8210211219386417604 := by decide

/-- Total decision procedure for CT20's in-scope handler sibling-join + rethrow. -/
def dischargesHandlerSiblingJoin (trace : List FEvent) : Bool :=
  trace.length == 7
    && projection trace 0 == parentOrder
    && projection trace 1 == [childOneReturn]
    && trace.countP (isAllocationOf 1) == 1
    && trace.countP (isReleaseOf 1) == 1
    && trace.countP (isCreationOf 1) == 1
    && trace.countP isCreationFailure == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem ct20_reference_run_discharges_handler_sibling_join :
    dischargesHandlerSiblingJoin referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_handler_joins_sibling_and_drops_result_before_rethrow {t : List FEvent}
    (h : dischargesHandlerSiblingJoin t = true) :
    parentOrder.Sublist t := by
  simp only [dischargesHandlerSiblingJoin, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_sibling_returns_the_allocated_buffer {t : List FEvent}
    (h : dischargesHandlerSiblingJoin t = true) :
    childOneReturn ∈ t ∧ t.countP (isCompletionOf 1) = 1 ∧ t.countP (isJoinOf 1) = 1 := by
  simp only [dischargesHandlerSiblingJoin, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨?_, h.1.2, h.2⟩
  have hmem : childOneReturn ∈ projection t 1 := by
    rw [h.1.1.1.1.1.1.2]; simp
  exact mem_of_mem_projection hmem

theorem discharged_buffer_is_released_once_by_parent {t : List FEvent}
    (h : dischargesHandlerSiblingJoin t = true) :
    t.countP (isAllocationOf 1) = 1 ∧ t.countP (isReleaseOf 1) = 1 ∧ parentDrop ∈ t := by
  simp only [dischargesHandlerSiblingJoin, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.2, h.1.1.1.1.2, ?_⟩
  have hmem : parentDrop ∈ projection t 0 := by
    rw [h.1.1.1.1.1.1.1.2]; simp [parentOrder]
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

theorem every_admitted_rendering_discharges_handler_sibling_join {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesHandlerSiblingJoin observed = true := by
  have hlen := admitted_traces_have_same_length referenceRun observed hrel
  have hsub := admitted_traces_subset referenceRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences referenceRun observed hrel
  have hp0 : projection observed 0 = parentOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = [childOneReturn] :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hmem_pa : parentAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_sp : spawnFirst ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_cf : failedSecond ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_jn : joinFirst ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_pd : parentDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_cp : childOneReturn ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp)
  have hc_a : observed.countP (isAllocationOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_r : observed.countP (isReleaseOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hc_sp : observed.countP (isCreationOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_sp
  have hc_cf : observed.countP isCreationFailure = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_cf
  have hc_cp : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_cp
  have hc_jn : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_jn
  simp [dischargesHandlerSiblingJoin, hlen, referenceRun, hp0, hp1,
    hc_a, hc_r, hc_sp, hc_cf, hc_cp, hc_jn]

/-! ## Named refusals (controls) -/

theorem an_unjoined_sibling_is_refused :
    dischargesHandlerSiblingJoin
      [parentAlloc, spawnFirst, failedSecond, childOneReturn, parentDrop, rootRethrow]
      = false := by decide

theorem an_undropped_returned_buffer_is_refused :
    dischargesHandlerSiblingJoin
      [parentAlloc, spawnFirst, failedSecond, childOneReturn, joinFirst, rootRethrow]
      = false := by decide

theorem a_missing_creation_failure_is_refused :
    dischargesHandlerSiblingJoin
      [parentAlloc, spawnFirst, childOneReturn, joinFirst, parentDrop, rootRethrow]
      = false := by decide

theorem a_wrong_rethrown_error_is_refused :
    dischargesHandlerSiblingJoin
      [parentAlloc, spawnFirst, failedSecond, childOneReturn, joinFirst, parentDrop,
        .completed 0 (.error tagAllocError)] = false := by decide

theorem a_wrong_returned_generation_is_refused :
    dischargesHandlerSiblingJoin
      [parentAlloc, spawnFirst, failedSecond, .completed 1 (.buffer 2),
        joinFirst, parentDrop, rootRethrow] = false := by decide

end QCore.Ct20HandlerSiblingJoin
