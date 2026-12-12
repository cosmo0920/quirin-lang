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
import QCore.Ct16WorkerErrorCleanup

/-!
# PR-TASK — CT16 remaining executed scenarios (`CT16/case.qr`)

`QCore.Ct16WorkerErrorCleanup` (card `CTP-1`) proves scenario 3 of
`compiler/tests/fixtures/ct/CT16/case.qr` (`worker_second_allocation_failure`:
partial local acquisition `worker_allocation_outcomes: {1: [true, false]}` with
`AllocError` propagation and digest `438119212658426400`).

This module proves the other three executed scenarios of the exact same
artifact `CT16/case.qr` without modifying `QCore.Ct16WorkerErrorCleanup` or any
existing digest:

1. `worker_typed_error` (`worker_allocation_outcomes: {1: [true, true]}`):
   the worker acquires both local buffers, explicitly drops `second` then
   `first` (LIFO), raises `WorkerError::Failed`, and the parent joins before
   propagating `WorkerError::Failed`.
2. `worker_first_allocation_failure` (`worker_allocation_outcomes: {1: [false]}`):
   the worker's first allocation fails, zero local buffers are allocated or
   released, and the parent joins before propagating `AllocError`.
3. `creation_failure` (`spawn_outcomes: [false]`):
   thread creation fails, no child is created or joined, zero local buffers are
   allocated, and the parent propagates `SpawnError`.

Together with `QCore.Ct16WorkerErrorCleanup`, all 4/4 executed scenarios of
`CT16/case.qr` are Lean-proved and bound to the case's own artifact. Loans and
owned error payloads remain outside CT16's semantic profile (owned error
payloads are proved on CT17).
-/

namespace QCore.Ct16AllScenarios

open QCore.TaskTraceFailures
open QCore.Ct16WorkerErrorCleanup

def localBuffer1 : Nat := localBuffer
def localBuffer2 : Nat := 4294967298

def localAlloc1 : FEvent := .allocated 1 localBuffer1 7
def localAlloc2 : FEvent := .allocated 1 localBuffer2 9
def localDrop2 : FEvent := .dropped 1 localBuffer2
def localDrop1 : FEvent := .dropped 1 localBuffer1
def workerTypedError : FEvent := .completed 1 (.error tagWorkerErrorFailed)
def rootTypedError : FEvent := .completed 0 (.error tagWorkerErrorFailed)

def creationFailedEvt : FEvent := .creationFailed 1
def rootSpawnError : FEvent := .completed 0 (.error tagSpawnError)

/-! ## Scenario 1: `worker_typed_error` (`{1: [true, true]}`) -/

def typedErrorRun : List FEvent :=
  [spawnWorker, localAlloc1, localAlloc2, localDrop2, localDrop1,
    workerTypedError, joinWorker, rootTypedError]

def typedErrorParentOrder : List FEvent :=
  [spawnWorker, joinWorker, rootTypedError]

def typedErrorWorkerOrder : List FEvent :=
  [localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError]

theorem typed_error_run_is_an_admitted_causal_order :
    declare typedErrorRun = 0 := by decide

def dischargesTypedErrorCleanup (trace : List FEvent) : Bool :=
  trace.length == 8
    && projection trace 0 == typedErrorParentOrder
    && projection trace 1 == typedErrorWorkerOrder
    && trace.countP (isAllocationOf localBuffer1) == 1
    && trace.countP (isReleaseOf localBuffer1) == 1
    && trace.countP (isAllocationOf localBuffer2) == 1
    && trace.countP (isReleaseOf localBuffer2) == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem typed_error_run_discharges_cleanup :
    dischargesTypedErrorCleanup typedErrorRun = true := by decide

theorem typed_error_worker_cleans_both_locals_lifo_before_error {t : List FEvent}
    (h : dischargesTypedErrorCleanup t = true) :
    typedErrorWorkerOrder.Sublist t := by
  simp only [dischargesTypedErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem typed_error_parent_joins_before_propagating_error {t : List FEvent}
    (h : dischargesTypedErrorCleanup t = true) :
    typedErrorParentOrder.Sublist t := by
  simp only [dischargesTypedErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem typed_error_both_buffers_released_once_by_worker {t : List FEvent}
    (h : dischargesTypedErrorCleanup t = true) :
    t.countP (isAllocationOf localBuffer1) = 1
      ∧ t.countP (isReleaseOf localBuffer1) = 1
      ∧ t.countP (isAllocationOf localBuffer2) = 1
      ∧ t.countP (isReleaseOf localBuffer2) = 1
      ∧ localDrop2 ∈ t
      ∧ localDrop1 ∈ t := by
  simp only [dischargesTypedErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.2, h.1.1.1.1.2, h.1.1.1.2, h.1.1.2, ?_, ?_⟩
  · have hmem : localDrop2 ∈ projection t 1 := by
      rw [h.1.1.1.1.1.1.2]; simp [typedErrorWorkerOrder]
    exact mem_of_mem_projection hmem
  · have hmem : localDrop1 ∈ projection t 1 := by
      rw [h.1.1.1.1.1.1.2]; simp [typedErrorWorkerOrder]
    exact mem_of_mem_projection hmem

theorem every_admitted_rendering_discharges_typed_error_cleanup {observed : List FEvent}
    (hrel : relate typedErrorRun observed = 0) :
    dischargesTypedErrorCleanup observed = true := by
  have hlen := admitted_traces_have_same_length typedErrorRun observed hrel
  have hsub := admitted_traces_subset typedErrorRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences typedErrorRun observed hrel
  have hp0 : projection observed 0 = typedErrorParentOrder :=
    (admitted_traces_preserve_projection typedErrorRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = typedErrorWorkerOrder :=
    (admitted_traces_preserve_projection typedErrorRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hmem_a1 : localAlloc1 ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [typedErrorWorkerOrder])
  have hmem_r1 : localDrop1 ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [typedErrorWorkerOrder])
  have hmem_a2 : localAlloc2 ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [typedErrorWorkerOrder])
  have hmem_r2 : localDrop2 ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [typedErrorWorkerOrder])
  have hmem_comp : workerTypedError ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [typedErrorWorkerOrder])
  have hmem_join : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [typedErrorParentOrder])
  have hc_a1 : observed.countP (isAllocationOf localBuffer1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_a1
  have hc_r1 : observed.countP (isReleaseOf localBuffer1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_r1
  have hc_a2 : observed.countP (isAllocationOf localBuffer2) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_a2
  have hc_r2 : observed.countP (isReleaseOf localBuffer2) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_r2
  have hc_c : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_j : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesTypedErrorCleanup, hlen, typedErrorRun, hp0, hp1,
    hc_a1, hc_r1, hc_a2, hc_r2, hc_c, hc_j]

theorem typed_error_leaked_second_buffer_is_refused :
    dischargesTypedErrorCleanup
      [spawnWorker, localAlloc1, localAlloc2, localDrop1,
        workerTypedError, joinWorker, rootTypedError] = false := by decide

theorem typed_error_leaked_first_buffer_is_refused :
    dischargesTypedErrorCleanup
      [spawnWorker, localAlloc1, localAlloc2, localDrop2,
        workerTypedError, joinWorker, rootTypedError] = false := by decide

theorem typed_error_wrong_error_tag_is_refused :
    dischargesTypedErrorCleanup
      [spawnWorker, localAlloc1, localAlloc2, localDrop2, localDrop1,
        workerTypedError, joinWorker, rootError] = false := by decide

/-! ## Scenario 2: `worker_first_allocation_failure` (`{1: [false]}`) -/

def firstAllocFailRun : List FEvent :=
  [spawnWorker, localAllocFailed, workerError, joinWorker, rootError]

def firstAllocFailWorkerOrder : List FEvent :=
  [localAllocFailed, workerError]

theorem first_alloc_fail_run_is_an_admitted_causal_order :
    declare firstAllocFailRun = 0 := by decide

def dischargesFirstAllocFailure (trace : List FEvent) : Bool :=
  trace.length == 5
    && projection trace 0 == parentOrder
    && projection trace 1 == firstAllocFailWorkerOrder
    && trace.countP (isAllocationOf localBuffer1) == 0
    && trace.countP (isReleaseOf localBuffer1) == 0
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem first_alloc_fail_run_discharges :
    dischargesFirstAllocFailure firstAllocFailRun = true := by decide

theorem every_admitted_rendering_discharges_first_alloc_failure {observed : List FEvent}
    (hrel : relate firstAllocFailRun observed = 0) :
    dischargesFirstAllocFailure observed = true := by
  have hlen := admitted_traces_have_same_length firstAllocFailRun observed hrel
  have hsub := admitted_traces_subset firstAllocFailRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences firstAllocFailRun observed hrel
  have hp0 : projection observed 0 = parentOrder :=
    (admitted_traces_preserve_projection firstAllocFailRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = firstAllocFailWorkerOrder :=
    (admitted_traces_preserve_projection firstAllocFailRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hno_a : observed.countP (isAllocationOf localBuffer1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [firstAllocFailRun, spawnWorker, localAllocFailed, workerError, joinWorker, rootError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl | rfl <;> decide
  have hno_r : observed.countP (isReleaseOf localBuffer1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [firstAllocFailRun, spawnWorker, localAllocFailed, workerError, joinWorker, rootError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl | rfl <;> decide
  have hmem_comp : workerError ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [firstAllocFailWorkerOrder])
  have hmem_join : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_c : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_j : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesFirstAllocFailure, hlen, firstAllocFailRun, hp0, hp1, hno_a, hno_r, hc_c, hc_j]

theorem first_alloc_fail_missing_join_is_refused :
    dischargesFirstAllocFailure
      [spawnWorker, localAllocFailed, workerError, rootError] = false := by decide

/-! ## Scenario 4: `creation_failure` (`spawn_outcomes: [false]`) -/

def creationFailRun : List FEvent :=
  [creationFailedEvt, rootSpawnError]

theorem creation_fail_run_is_an_admitted_causal_order :
    declare creationFailRun = 0 := by decide

def dischargesCreationFailure (trace : List FEvent) : Bool :=
  trace.length == 2
    && projection trace 0 == creationFailRun
    && projection trace 1 == []
    && trace.countP (isCompletionOf 1) == 0
    && trace.countP (isJoinOf 1) == 0

theorem creation_fail_run_discharges :
    dischargesCreationFailure creationFailRun = true := by decide

theorem every_admitted_rendering_discharges_creation_failure {observed : List FEvent}
    (hrel : relate creationFailRun observed = 0) :
    dischargesCreationFailure observed = true := by
  have hlen := admitted_traces_have_same_length creationFailRun observed hrel
  have hsub := admitted_traces_subset creationFailRun observed hrel
  have hp0 : projection observed 0 = creationFailRun :=
    (admitted_traces_preserve_projection creationFailRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = [] := by
    unfold projection
    rw [List.filter_eq_nil_iff]
    intro e he
    have hmem := hsub e he
    simp [creationFailRun, creationFailedEvt, rootSpawnError] at hmem
    rcases hmem with rfl | rfl <;> decide
  have hno_c : observed.countP (isCompletionOf 1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, creationFailedEvt, rootSpawnError] at hmem
      rcases hmem with rfl | rfl <;> decide
  have hno_j : observed.countP (isJoinOf 1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, creationFailedEvt, rootSpawnError] at hmem
      rcases hmem with rfl | rfl <;> decide
  simp [dischargesCreationFailure, hlen, creationFailRun, hp0, hp1, hno_c, hno_j]

theorem creation_fail_with_spurious_join_is_refused :
    dischargesCreationFailure
      [creationFailedEvt, joinWorker, rootSpawnError] = false := by decide

end QCore.Ct16AllScenarios
