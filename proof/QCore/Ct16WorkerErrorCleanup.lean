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
# CT16 proof leg — worker typed error after partial local acquisition with parent loan

Case CT16 (`compiler/tests/fixtures/ct/CT16/case.qr`): "Worker typed error
after partial local acquisition — Clean locals, return loans, carry declared
payload."

Card `PR2-CT16` widens `CT16/case.qr` (route c) so the parent allocates a
parent-owned buffer (`parentBuffer = 1`), lends a read share to the worker at
spawn, and regains exclusive write authority (`written`, `read`, `dropped`)
after the join on every worker error path before propagating the declared
error.

This module proves scenario 3 (`worker_second_allocation_failure`,
`worker_allocation_outcomes: {1: [true, false]}` → `AllocError`, digest
`11011875861669219910`):
- worker reads the borrowed parent buffer, acquires one local buffer, fails
  the second allocation, drops the local buffer, and raises `AllocError`;
- parent joins, regains the returned loan, exercises exclusive write/read and
  drops the parent buffer, and propagates `AllocError` verbatim;
- closure over every F02-admitted rendering;
- named refusal mutants for local cleanup, join ordering, error tag
  preservation, and loan return (loan not returned, loan used after worker
  error, double return of loan, parent write before loan return).

Bound by `compiler/tests/ct16_proof_leg.rs::ct16_artifact_is_the_lean_proved_worker_error_cleanup_shape`.
-/

namespace QCore.Ct16WorkerErrorCleanup

open QCore.TaskTraceFailures

def parentBuffer : Nat := 1
def localBuffer : Nat := 4294967297

def parentAlloc : FEvent := .allocated 0 parentBuffer 7
def spawnWorker : FEvent := .spawned 1 1
def loanToWorker : FEvent := .loaned 1 parentBuffer
def workerReadLoan : FEvent := .read 1 parentBuffer 7
def localAlloc : FEvent := .allocated 1 localBuffer 7
def localAllocFailed : FEvent := .allocationFailed 1
def localDrop : FEvent := .dropped 1 localBuffer
def workerError : FEvent := .completed 1 (.error tagAllocError)
def joinWorker : FEvent := .joined 1
def returnLoan : FEvent := .returned 1 parentBuffer
def parentWriteAfterReturn : FEvent := .written 0 parentBuffer 11
def parentReadAfterWrite : FEvent := .read 0 parentBuffer 11
def parentDrop : FEvent := .dropped 0 parentBuffer
def rootError : FEvent := .completed 0 (.error tagAllocError)

def referenceRun : List FEvent :=
  [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
    localAlloc, localAllocFailed, localDrop, workerError,
    joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
    parentDrop, rootError]

def parentOrder : List FEvent :=
  [parentAlloc, spawnWorker, loanToWorker, joinWorker, returnLoan,
    parentWriteAfterReturn, parentReadAfterWrite, parentDrop, rootError]

def workerOrder : List FEvent :=
  [workerReadLoan, localAlloc, localAllocFailed, localDrop, workerError]

theorem ct16_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct16_trace_digest : mixTrace referenceRun = 11011875861669219910 := by decide

/-- Total decision procedure for CT16's partial-acquisition worker-error cleanup
and parent loan return. -/
def dischargesWorkerErrorCleanup (trace : List FEvent) : Bool :=
  trace.length == 14
    && projection trace 0 == parentOrder
    && projection trace 1 == workerOrder
    && trace.countP (isAllocationOf parentBuffer) == 1
    && trace.countP (isReleaseOf parentBuffer) == 1
    && trace.countP (isLoanEventOf 1 parentBuffer) == 1
    && trace.countP (isReturnEventOf 1 parentBuffer) == 1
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
  rw [← h.1.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_parent_joins_before_propagating_error {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    parentOrder.Sublist t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_local_buffer_is_released_once_by_worker {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    t.countP (isAllocationOf localBuffer) = 1
      ∧ t.countP (isReleaseOf localBuffer) = 1
      ∧ localDrop ∈ t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.2, h.1.1.2, ?_⟩
  have hmem : localDrop ∈ projection t 1 := by
    rw [h.1.1.1.1.1.1.1.1.2]; simp [workerOrder]
  exact mem_of_mem_projection hmem

theorem discharged_parent_loan_is_returned_and_parent_buffer_released_once {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    t.countP (isLoanEventOf 1 parentBuffer) = 1
      ∧ t.countP (isReturnEventOf 1 parentBuffer) = 1
      ∧ t.countP (isAllocationOf parentBuffer) = 1
      ∧ t.countP (isReleaseOf parentBuffer) = 1
      ∧ returnLoan ∈ t
      ∧ parentWriteAfterReturn ∈ t
      ∧ parentDrop ∈ t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.2, h.1.1.1.1.2, h.1.1.1.1.1.1.1.2, h.1.1.1.1.1.1.2, ?_, ?_, ?_⟩
  · have hmem : returnLoan ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.2]; simp [parentOrder]
    exact mem_of_mem_projection hmem
  · have hmem : parentWriteAfterReturn ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.2]; simp [parentOrder]
    exact mem_of_mem_projection hmem
  · have hmem : parentDrop ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.2]; simp [parentOrder]
    exact mem_of_mem_projection hmem

theorem discharged_declared_error_is_carried_across_join {t : List FEvent}
    (h : dischargesWorkerErrorCleanup t = true) :
    workerError ∈ t ∧ rootError ∈ t := by
  simp only [dischargesWorkerErrorCleanup, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨?_, ?_⟩
  · have hmem : workerError ∈ projection t 1 := by
      rw [h.1.1.1.1.1.1.1.1.2]; simp [workerOrder]
    exact mem_of_mem_projection hmem
  · have hmem : rootError ∈ projection t 0 := by
      rw [h.1.1.1.1.1.1.1.1.1.2]; simp [parentOrder]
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
  have hmem_pa : parentAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_pd : parentDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_loan : loanToWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_ret : returnLoan ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_alloc : localAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_drop : localDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_comp : workerError ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_join : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_pa : observed.countP (isAllocationOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_pd : observed.countP (isReleaseOf parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hc_loan : observed.countP (isLoanEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_loan
  have hc_ret : observed.countP (isReturnEventOf 1 parentBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_ret
  have hc_a : observed.countP (isAllocationOf localBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_alloc
  have hc_r : observed.countP (isReleaseOf localBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_drop
  have hc_c : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_comp
  have hc_j : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_join
  simp [dischargesWorkerErrorCleanup, hlen, referenceRun, hp0, hp1,
    hc_pa, hc_pd, hc_loan, hc_ret, hc_a, hc_r, hc_c, hc_j]

/-! ## Named refusals (controls) -/

theorem a_leaked_local_buffer_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, workerError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem a_drop_after_worker_error_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, workerError, localDrop,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem a_wrong_propagated_error_tag_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, localDrop, workerError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, .completed 0 (.error tagSpawnError)] = false := by decide

theorem a_missing_join_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, localDrop, workerError,
        returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem a_parent_releasing_workers_local_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, workerError,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, .dropped 0 localBuffer, rootError] = false := by decide

theorem a_loan_not_returned_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, localDrop, workerError,
        joinWorker, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem a_loan_used_after_worker_error_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker,
        localAlloc, localAllocFailed, localDrop, workerError, workerReadLoan,
        joinWorker, returnLoan, parentWriteAfterReturn, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

theorem a_double_return_of_loan_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, localDrop, workerError,
        joinWorker, returnLoan, returnLoan, parentWriteAfterReturn,
        parentReadAfterWrite, parentDrop, rootError] = false := by decide

theorem a_parent_write_before_loan_return_is_refused :
    dischargesWorkerErrorCleanup
      [parentAlloc, spawnWorker, loanToWorker, workerReadLoan,
        localAlloc, localAllocFailed, localDrop, workerError,
        joinWorker, parentWriteAfterReturn, returnLoan, parentReadAfterWrite,
        parentDrop, rootError] = false := by decide

end QCore.Ct16WorkerErrorCleanup
