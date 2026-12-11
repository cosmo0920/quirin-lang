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
# CT17 proof leg — worker error payload contains owned result

Case CT17 (`compiler/tests/fixtures/ct/CT17/case.qr`): "Worker error payload
contains owned result — Join transfers it exactly once."

Under the scripted arm `allocation_outcomes: [true, true, false]`, CT17's own
artifact allocates parent buffer `1` (payload 42), spawns child `1`, child
allocates local buffer `4294967297` (payload 7), fails on its second
allocation, drops its local buffer, and raises `Recovery::Failed(1)` carrying
buffer `1` out through the completion capsule (`errorWithBuffer`). The parent
joins child `1`, reads `42` from buffer `1`, drops buffer `1`, and completes
with `42`.

Bound by `compiler/tests/ct17_proof_leg.rs::ct17_artifact_is_the_lean_proved_error_payload_transfer_shape`.
-/

namespace QCore.Ct17ErrorPayloadTransfer

open QCore.TaskTraceFailures

def payloadBuffer : Nat := 1
def workerLocalBuffer : Nat := 4294967297

def parentAlloc : FEvent := .allocated 0 payloadBuffer 42
def spawnWorker : FEvent := .spawned 1 1
def workerAlloc : FEvent := .allocated 1 workerLocalBuffer 7
def workerAllocFailed : FEvent := .allocationFailed 1
def workerDrop : FEvent := .dropped 1 workerLocalBuffer
def workerErrorPayload : FEvent := .completed 1 (.errorWithBuffer tagRecoveryFailed payloadBuffer)
def joinWorker : FEvent := .joined 1
def parentRead : FEvent := .read 0 payloadBuffer 42
def parentDrop : FEvent := .dropped 0 payloadBuffer
def rootResult : FEvent := .completed 0 (.i32 42)

def referenceRun : List FEvent :=
  [ parentAlloc
  , spawnWorker
  , workerAlloc
  , workerAllocFailed
  , workerDrop
  , workerErrorPayload
  , joinWorker
  , parentRead
  , parentDrop
  , rootResult
  ]

def parentOrder : List FEvent :=
  [parentAlloc, spawnWorker, joinWorker, parentRead, parentDrop, rootResult]

def workerOrder : List FEvent :=
  [workerAlloc, workerAllocFailed, workerDrop, workerErrorPayload]

theorem ct17_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct17_trace_digest : mixTrace referenceRun = 4568957135432331187 := by decide

/-- Total decision procedure for CT17's owned error-payload transfer property. -/
def dischargesErrorPayloadTransfer (trace : List FEvent) : Bool :=
  trace.length == 10
    && projection trace 0 == parentOrder
    && projection trace 1 == workerOrder
    && trace.countP (isAllocationOf payloadBuffer) == 1
    && trace.countP (isReleaseOf payloadBuffer) == 1
    && trace.countP (isAllocationOf workerLocalBuffer) == 1
    && trace.countP (isReleaseOf workerLocalBuffer) == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1

theorem ct17_reference_run_discharges_error_payload_transfer :
    dischargesErrorPayloadTransfer referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_worker_cleans_local_and_carries_payload {t : List FEvent}
    (h : dischargesErrorPayloadTransfer t = true) :
    workerOrder.Sublist t := by
  simp only [dischargesErrorPayloadTransfer, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_parent_receives_reads_and_releases_payload_after_join {t : List FEvent}
    (h : dischargesErrorPayloadTransfer t = true) :
    parentOrder.Sublist t := by
  simp only [dischargesErrorPayloadTransfer, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_payload_buffer_is_released_once_by_parent {t : List FEvent}
    (h : dischargesErrorPayloadTransfer t = true) :
    t.countP (isAllocationOf payloadBuffer) = 1
      ∧ t.countP (isReleaseOf payloadBuffer) = 1
      ∧ parentDrop ∈ t := by
  simp only [dischargesErrorPayloadTransfer, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.2, h.1.1.1.1.2, ?_⟩
  have hmem : parentDrop ∈ projection t 0 := by
    rw [h.1.1.1.1.1.1.1.2]; simp [parentOrder]
  exact mem_of_mem_projection hmem

theorem discharged_worker_local_buffer_is_released_once_by_worker {t : List FEvent}
    (h : dischargesErrorPayloadTransfer t = true) :
    t.countP (isAllocationOf workerLocalBuffer) = 1
      ∧ t.countP (isReleaseOf workerLocalBuffer) = 1
      ∧ workerDrop ∈ t := by
  simp only [dischargesErrorPayloadTransfer, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.2, h.1.1.2, ?_⟩
  have hmem : workerDrop ∈ projection t 1 := by
    rw [h.1.1.1.1.1.1.2]; simp [workerOrder]
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

theorem every_admitted_rendering_discharges_error_payload_transfer {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesErrorPayloadTransfer observed = true := by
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
  have hmem_wa : workerAlloc ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_wd : workerDrop ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_wc : workerErrorPayload ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [workerOrder])
  have hmem_jn : joinWorker ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_pa : observed.countP (isAllocationOf payloadBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pa
  have hc_pd : observed.countP (isReleaseOf payloadBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_pd
  have hc_wa : observed.countP (isAllocationOf workerLocalBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_wa
  have hc_wd : observed.countP (isReleaseOf workerLocalBuffer) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_wd
  have hc_wc : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_wc
  have hc_jn : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_jn
  simp [dischargesErrorPayloadTransfer, hlen, referenceRun, hp0, hp1,
    hc_pa, hc_pd, hc_wa, hc_wd, hc_wc, hc_jn]

/-! ## Named refusals (controls) -/

theorem an_undelivered_payload_is_refused :
    dischargesErrorPayloadTransfer
      [parentAlloc, spawnWorker, workerAlloc, workerAllocFailed, workerDrop,
        .completed 1 (.error tagRecoveryFailed), joinWorker, parentRead, parentDrop, rootResult]
      = false := by decide

theorem an_unreleased_payload_is_refused :
    dischargesErrorPayloadTransfer
      [parentAlloc, spawnWorker, workerAlloc, workerAllocFailed, workerDrop,
        workerErrorPayload, joinWorker, parentRead, rootResult] = false := by decide

theorem a_leaked_worker_local_is_refused :
    dischargesErrorPayloadTransfer
      [parentAlloc, spawnWorker, workerAlloc, workerAllocFailed,
        workerErrorPayload, joinWorker, parentRead, parentDrop, rootResult] = false := by decide

theorem a_wrong_payload_generation_is_refused :
    dischargesErrorPayloadTransfer
      [parentAlloc, spawnWorker, workerAlloc, workerAllocFailed, workerDrop,
        .completed 1 (.errorWithBuffer tagRecoveryFailed 2), joinWorker,
        parentRead, parentDrop, rootResult] = false := by decide

theorem a_parent_drop_before_join_is_refused :
    dischargesErrorPayloadTransfer
      [parentAlloc, spawnWorker, workerAlloc, workerAllocFailed, workerDrop,
        workerErrorPayload, parentDrop, joinWorker, parentRead, rootResult] = false := by decide

end QCore.Ct17ErrorPayloadTransfer
