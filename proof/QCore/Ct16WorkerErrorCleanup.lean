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
# CT16 proof leg — worker typed error after partial local acquisition

Case CT16 (`compiler/tests/fixtures/ct/CT16/case.qr`): "Worker typed error
after partial local acquisition — Clean locals, return loans, carry declared
payload."

Scope: covers worker-local buffer cleanup on partial acquisition failure
(`allocation_outcomes: [true, false]`) and typed error propagation across
join; loans and owned error payloads are outside CT16's own semantic profile.

Bound by `compiler/tests/ct16_proof_leg.rs::ct16_artifact_is_the_lean_proved_worker_error_cleanup_shape`.
-/

namespace QCore.Ct16WorkerErrorCleanup

open QCore.TaskTraceFailures

def localBuffer : Nat := 4294967297

def spawnWorker : FEvent := .spawned 1 1
def localAlloc : FEvent := .allocated 1 localBuffer 7
def localAllocFailed : FEvent := .allocationFailed 1
def localDrop : FEvent := .dropped 1 localBuffer
def workerError : FEvent := .completed 1 (.error tagAllocError)
def joinWorker : FEvent := .joined 1
def rootError : FEvent := .completed 0 (.error tagAllocError)

def referenceRun : List FEvent :=
  [spawnWorker, localAlloc, localAllocFailed, localDrop, workerError, joinWorker, rootError]

def parentOrder : List FEvent :=
  [spawnWorker, joinWorker, rootError]

def workerOrder : List FEvent :=
  [localAlloc, localAllocFailed, localDrop, workerError]

theorem ct16_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct16_trace_digest : mixTrace referenceRun = 438119212658426400 := by decide

/-- Total decision procedure for CT16's partial-acquisition worker-error cleanup. -/
def dischargesWorkerErrorCleanup (trace : List FEvent) : Bool :=
  trace.length == 7
    && projection trace 0 == parentOrder
    && projection trace 1 == workerOrder
    && trace.countP (isAllocationOf localBuffer) == 1
    && trace.countP (isReleaseOf localBuffer) == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem ct16_reference_run_discharges_worker_error_cleanup :
    dischargesWorkerErrorCleanup referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_worker_cleans_partial_local_before_error {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    workerOrder.Sublist t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_parent_joins_before_propagating_error {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    parentOrder.Sublist t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_local_buffer_is_released_once_by_worker {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    t.countP (isAllocationOf localBuffer) = 1
      ∧ t.countP (isReleaseOf localBuffer) = 1
      ∧ localDrop ∈ t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.2, h.1.1.2, ?_⟩
  have hmem : localDrop ∈ projection t 1 := by
    rw [h.1.1.1.1.2]; simp [workerOrder]
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

theorem every_admitted_rendering_discharges_worker_error_cleanup {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesWorkerErrorCleanup observed = true := by
  have hlen := admitted_traces_have_same_length referenceRun observed hrel
  have hsub := admitted_traces_subset referenceRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences referenceRun observed hrel
  have hp0 : projection observed 0 = parentOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = workerOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hmem_alloc : localAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_drop : localDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_comp : workerError ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_join : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_a : observed.countP (isAllocationOf localBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_alloc
  have hc_r : observed.countP (isReleaseOf localBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_drop
  have hc_c : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_j : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesWorkerErrorCleanup, hlen, referenceRun, hp0, hp1, hc_a, hc_r, hc_c, hc_j]

/-! ## Named refusals (controls) -/

theorem a_leaked_local_buffer_is_refused :
    dischargesWorkerErrorCleanup
      [spawnWorker, localAlloc, localAllocFailed, workerError, joinWorker, rootError] = false := by decide

theorem a_drop_after_worker_error_is_refused :
    dischargesWorkerErrorCleanup
      [spawnWorker, localAlloc, localAllocFailed, workerError, localDrop, joinWorker, rootError] = false := by decide

theorem a_wrong_propagated_error_tag_is_refused :
    dischargesWorkerErrorCleanup
      [spawnWorker, localAlloc, localAllocFailed, localDrop, workerError, joinWorker,
        .completed 0 (.error tagSpawnError)] = false := by decide

theorem a_missing_join_is_refused :
    dischargesWorkerErrorCleanup
      [spawnWorker, localAlloc, localAllocFailed, localDrop, workerError, rootError] = false := by decide

theorem a_parent_releasing_workers_local_is_refused :
    dischargesWorkerErrorCleanup
      [spawnWorker, localAlloc, localAllocFailed, workerError, joinWorker,
        .dropped 0 localBuffer, rootError] = false := by decide

end QCore.Ct16WorkerErrorCleanup
