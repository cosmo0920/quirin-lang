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
# PR-TASK / PR2-CT16 — CT16 remaining executed scenarios (`CT16/case.qr`)

`QCore.Ct16WorkerErrorCleanup` proves scenario 3 of the widened
`compiler/tests/fixtures/ct/CT16/case.qr` (`worker_second_allocation_failure`:
parent loan + partial local acquisition `worker_allocation_outcomes: {1: [true, false]}`
with `AllocError` propagation and digest `11011875861669219910`).

This module proves the other three executed scenarios of the widened
`CT16/case.qr` (plus the parent-allocation-failure edge):

1. `worker_typed_error` (`worker_allocation_outcomes: {1: [true, true]}`):
   the parent lends `parentBuffer` to the worker; the worker reads the loan,
   acquires both local buffers, explicitly drops `second` then `first` (LIFO),
   raises `WorkerError::Failed`; the parent joins, regains the returned loan,
   writes, reads, and drops `parentBuffer`, and propagates `WorkerError::Failed`.
2. `worker_first_allocation_failure` (`worker_allocation_outcomes: {1: [false]}`):
   the parent lends `parentBuffer` to the worker; the worker reads the loan,
   its first local allocation fails, zero local buffers are allocated or
   released; the parent joins, regains the returned loan, writes, reads, and
   drops `parentBuffer`, and propagates `AllocError`.
3. `creation_failure` (`spawn_outcomes: [false]`):
   the parent allocates `parentBuffer`, thread creation fails, no child is
   created, loaned, or joined, the parent drops `parentBuffer`, and propagates
   `SpawnError`.
4. `parent_allocation_failure` (`allocation_outcomes: [false]`):
   the parent's own allocation fails before spawn; zero buffers or loans are
   created, and the parent propagates `AllocError`.

Together with `QCore.Ct16WorkerErrorCleanup`, every error path of the widened
`CT16/case.qr` is Lean-proved with closure over every F02-admitted rendering
and loan-return refusal controls.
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
def parentAllocFailed : FEvent := .allocationFailed 0

/-! ## Scenario 1: `worker_typed_error` (`{1: [true, true]}`) -/

def typedErrorRun : List FEvent :=
  [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
    localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError,
    joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
    parentDrop, rootTypedError]

def typedErrorParentOrder : List FEvent :=
  [parentAlloc, spawnWorker, loanToWorker, joinWorker, returnLoan,
    parentWriteAfterReturn, parentReadAfterWrite, parentDrop, rootTypedError]

def typedErrorWorkerOrder : List FEvent :=
  [workerReadLoan, localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError]

theorem typed_error_run_is_an_admitted_causal_order :
    declare typedErrorRun = 0 := by decide

def dischargesTypedErrorCleanup (trace : List FEvent) : Bool :=
  trace.length == 15
    && projection trace 0 == typedErrorParentOrder
    && projection trace 1 == typedErrorWorkerOrder
    && trace.countP (isAllocationOf parentBuffer) == 1
    && trace.countP (isReleaseOf parentBuffer) == 1
    && trace.countP (isLoanEventOf 1 parentBuffer) == 1
    && trace.countP (isReturnEventOf 1 parentBuffer) == 1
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
  rw [← h.1.1.1.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem typed_error_parent_joins_before_propagating_error {t : List FEvent}
    (h : dischargesTypedErrorCleanup t = true) :
    typedErrorParentOrder.Sublist t := by
  simp only [dischargesTypedErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.1.1.1.1.1.2]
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
      rw [h.1.1.1.1.1.1.1.1.1.1.2]; simp [typedErrorWorkerOrder]
    exact mem_of_mem_projection hmem
  · have hmem : localDrop1 ∈ projection t 1 := by
      rw [h.1.1.1.1.1.1.1.1.1.1.2]; simp [typedErrorWorkerOrder]
    exact mem_of_mem_projection hmem

theorem typed_error_parent_loan_returned_and_buffer_released {t : List FEvent}
    (h : dischargesTypedErrorCleanup t = true) :
    t.countP (isLoanEventOf 1 parentBuffer) = 1
      ∧ t.countP (isReturnEventOf 1 parentBuffer) = 1
      ∧ t.countP (isAllocationOf parentBuffer) = 1
      ∧ t.countP (isReleaseOf parentBuffer) = 1
      ∧ returnLoan ∈ t
      ∧ parentDrop ∈ t := by
  simp only [dischargesTypedErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.1.1.2, h.1.1.1.1.1.1.2, h.1.1.1.1.1.1.1.1.1.2, h.1.1.1.1.1.1.1.1.2, ?_, ?_⟩
  · have hmem : returnLoan ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.1.1.2]; simp [typedErrorParentOrder]
    exact mem_of_mem_projection hmem
  · have hmem : parentDrop ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.1.1.2]; simp [typedErrorParentOrder]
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
  have hmem_pa : parentAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [typedErrorParentOrder])
  have hmem_pd : parentDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [typedErrorParentOrder])
  have hmem_loan : loanToWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [typedErrorParentOrder])
  have hmem_ret : returnLoan ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [typedErrorParentOrder])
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
  have hc_pa : observed.countP (isAllocationOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_pd : observed.countP (isReleaseOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hc_loan : observed.countP (isLoanEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_loan
  have hc_ret : observed.countP (isReturnEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_ret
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
    hc_pa, hc_pd, hc_loan, hc_ret, hc_a1, hc_r1, hc_a2, hc_r2, hc_c, hc_j]

theorem typed_error_leaked_second_buffer_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc1, localAlloc2, localDrop1, workerTypedError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootTypedError] = false := by decide

theorem typed_error_leaked_first_buffer_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc1, localAlloc2, localDrop2, workerTypedError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootTypedError] = false := by decide

theorem typed_error_wrong_error_tag_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem typed_error_loan_not_returned_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError,
        joinWorker, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootTypedError] = false := by decide

theorem typed_error_loan_used_after_error_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker,
        localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError,
        workerReadLoan, joinWorker, returnLoan, parentWriteAfterReturn,
        parentReadAfterWrite, parentDrop, rootTypedError] = false := by decide

theorem typed_error_double_return_is_refused :
    dischargesTypedErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc1, localAlloc2, localDrop2, localDrop1, workerTypedError,
        joinWorker, returnLoan, returnLoan, parentWriteAfterReturn,
        parentReadAfterWrite, parentDrop, rootTypedError] = false := by decide

/-! ## Scenario 2: `worker_first_allocation_failure` (`{1: [false]}`) -/

def firstAllocFailRun : List FEvent :=
  [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
    localAllocFailed, workerError,
    joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
    parentDrop, rootError]

def firstAllocFailWorkerOrder : List FEvent :=
  [workerReadLoan, localAllocFailed, workerError]

theorem first_alloc_fail_run_is_an_admitted_causal_order :
    declare firstAllocFailRun = 0 := by decide

def dischargesFirstAllocFailure (trace : List FEvent) : Bool :=
  trace.length == 12
    && projection trace 0 == parentOrder
    && projection trace 1 == firstAllocFailWorkerOrder
    && trace.countP (isAllocationOf parentBuffer) == 1
    && trace.countP (isReleaseOf parentBuffer) == 1
    && trace.countP (isLoanEventOf 1 parentBuffer) == 1
    && trace.countP (isReturnEventOf 1 parentBuffer) == 1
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
  have hmem_pa : parentAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_pd : parentDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_loan : loanToWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_ret : returnLoan ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_pa : observed.countP (isAllocationOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_pd : observed.countP (isReleaseOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hc_loan : observed.countP (isLoanEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_loan
  have hc_ret : observed.countP (isReturnEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_ret
  have hno_a : observed.countP (isAllocationOf localBuffer1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [firstAllocFailRun, parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAllocFailed, workerError, joinWorker, returnLoan,
        parentWriteAfterReturn, parentReadAfterWrite, parentDrop, rootError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
  have hno_r : observed.countP (isReleaseOf localBuffer1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [firstAllocFailRun, parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAllocFailed, workerError, joinWorker, returnLoan,
        parentWriteAfterReturn, parentReadAfterWrite, parentDrop, rootError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
  have hmem_comp : workerError ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [firstAllocFailWorkerOrder])
  have hmem_join : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_c : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_j : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesFirstAllocFailure, hlen, firstAllocFailRun, hp0, hp1,
    hc_pa, hc_pd, hc_loan, hc_ret, hno_a, hno_r, hc_c, hc_j]

theorem first_alloc_fail_missing_join_is_refused :
    dischargesFirstAllocFailure
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAllocFailed, workerError,
        returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem first_alloc_fail_loan_not_returned_is_refused :
    dischargesFirstAllocFailure
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAllocFailed, workerError,
        joinWorker, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

/-! ## Scenario 4: `creation_failure` (`spawn_outcomes: [false]`) -/

def creationFailRun : List FEvent :=
  [parentAlloc, creationFailedEvt, parentDrop, rootSpawnError]

theorem creation_fail_run_is_an_admitted_causal_order :
    declare creationFailRun = 0 := by decide

def dischargesCreationFailure (trace : List FEvent) : Bool :=
  trace.length == 4
    && projection trace 0 == creationFailRun
    && projection trace 1 == []
    && trace.countP (isAllocationOf parentBuffer) == 1
    && trace.countP (isReleaseOf parentBuffer) == 1
    && trace.countP (isLoanEventOf 1 parentBuffer) == 0
    && trace.countP (isReturnEventOf 1 parentBuffer) == 0
    && trace.countP (isCompletionOf 1) == 0
    && trace.countP (isJoinOf 1) == 0

theorem creation_fail_run_discharges :
    dischargesCreationFailure creationFailRun = true := by decide

theorem every_admitted_rendering_discharges_creation_failure {observed : List FEvent}
    (hrel : relate creationFailRun observed = 0) :
    dischargesCreationFailure observed = true := by
  have hlen := admitted_traces_have_same_length creationFailRun observed hrel
  have hsub := admitted_traces_subset creationFailRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences creationFailRun observed hrel
  have hp0 : projection observed 0 = creationFailRun :=
    (admitted_traces_preserve_projection creationFailRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = [] := by
    unfold projection
    rw [List.filter_eq_nil_iff]
    intro e he
    have hmem := hsub e he
    simp [creationFailRun, parentAlloc, creationFailedEvt, parentDrop, rootSpawnError] at hmem
    rcases hmem with rfl | rfl | rfl | rfl <;> decide
  have hmem_pa : parentAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [creationFailRun])
  have hmem_pd : parentDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [creationFailRun])
  have hc_pa : observed.countP (isAllocationOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_pd : observed.countP (isReleaseOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hno_loan : observed.countP (isLoanEventOf 1 parentBuffer) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, parentAlloc, creationFailedEvt, parentDrop, rootSpawnError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl <;> decide
  have hno_ret : observed.countP (isReturnEventOf 1 parentBuffer) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, parentAlloc, creationFailedEvt, parentDrop, rootSpawnError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl <;> decide
  have hno_c : observed.countP (isCompletionOf 1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, parentAlloc, creationFailedEvt, parentDrop, rootSpawnError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl <;> decide
  have hno_j : observed.countP (isJoinOf 1) = 0 :=
    List.countP_eq_zero.mpr fun e he => by
      have hmem := hsub e he
      simp [creationFailRun, parentAlloc, creationFailedEvt, parentDrop, rootSpawnError] at hmem
      rcases hmem with rfl | rfl | rfl | rfl <;> decide
  simp [dischargesCreationFailure, hlen, creationFailRun, hp0, hp1,
    hc_pa, hc_pd, hno_loan, hno_ret, hno_c, hno_j]

theorem creation_fail_with_spurious_join_is_refused :
    dischargesCreationFailure
      [parentAlloc, creationFailedEvt, joinWorker, parentDrop, rootSpawnError] = false := by decide

theorem creation_fail_leaked_parent_buffer_is_refused :
    dischargesCreationFailure
      [parentAlloc, creationFailedEvt, rootSpawnError] = false := by decide

/-! ## Edge Scenario 5: `parent_allocation_failure` (`allocation_outcomes: [false]`) -/

def parentAllocFailRun : List FEvent :=
  [parentAllocFailed, rootError]

theorem parent_alloc_fail_run_is_an_admitted_causal_order :
    declare parentAllocFailRun = 0 := by decide

def dischargesParentAllocFailure (trace : List FEvent) : Bool :=
  trace.length == 2
    && projection trace 0 == parentAllocFailRun
    && projection trace 1 == []
    && trace.countP (isAllocationOf parentBuffer) == 0
    && trace.countP (isReleaseOf parentBuffer) == 0
    && trace.countP (isLoanEventOf 1 parentBuffer) == 0
    && trace.countP (isReturnEventOf 1 parentBuffer) == 0

theorem parent_alloc_fail_run_discharges :
    dischargesParentAllocFailure parentAllocFailRun = true := by decide

theorem every_admitted_rendering_discharges_parent_alloc_failure {observed : List FEvent}
    (hrel : relate parentAllocFailRun observed = 0) :
    dischargesParentAllocFailure observed = true := by
  have heq := single_actor_admitted_rendering_eq hrel (by decide) (by decide)
  subst heq
  decide

end QCore.Ct16AllScenarios
