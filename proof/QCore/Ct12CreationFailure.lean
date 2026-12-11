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
# CT12 proof leg — creation fails before any child starts

Case CT12 (`compiler/tests/fixtures/ct/CT12/case.qr`): "Create fails before
any child starts — Capture state restored; no task obligation."

Under the default script CT12 produces CT01's 7-event `roundTrip` (which is why
`PROOF-LEG-BATCH` withdrew CT12 on the default script). Under the creation-
failure script (`spawn_outcomes: [false]`), CT12's own artifact produces a
distinct 5-event single-actor trace over `QCore.TaskTraceFailures`:
`allocated 0 1 42`, `creationFailed 0`, `read 0 1 42`, `dropped 0 1`,
`completed 0 (.i32 42)`.

Bound by `compiler/tests/ct12_proof_leg.rs::ct12_artifact_is_the_lean_proved_creation_failure_shape`.
-/

namespace QCore.Ct12CreationFailure

open QCore.TaskTraceFailures

def allocation : FEvent := .allocated 0 1 42
def failedCreate : FEvent := .creationFailed 0
def readBack : FEvent := .read 0 1 42
def release : FEvent := .dropped 0 1
def rootResult : FEvent := .completed 0 (.i32 42)

def referenceRun : List FEvent :=
  [allocation, failedCreate, readBack, release, rootResult]

def isAnySpawn : FEvent → Bool
  | .spawned _ _ => true
  | _ => false

def isAnyJoin : FEvent → Bool
  | .joined _ => true
  | _ => false

theorem ct12_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct12_trace_digest : mixTrace referenceRun = 5748388844315545111 := by decide

/-- Total decision procedure for CT12's creation-failure recovery property. -/
def dischargesCreationFailure (trace : List FEvent) : Bool :=
  trace.length == 5
    && projection trace 0 == referenceRun
    && trace.countP (isAllocationOf 1) == 1
    && trace.countP (isReleaseOf 1) == 1
    && trace.countP isCreationFailure == 1
    && trace.countP isAnySpawn == 0
    && trace.countP isAnyJoin == 0

theorem ct12_reference_run_discharges_creation_failure :
    dischargesCreationFailure referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_no_child_is_created_or_joined {t : List FEvent}
    (h : dischargesCreationFailure t = true) :
    t.countP isAnySpawn = 0 ∧ t.countP isAnyJoin = 0 := by
  simp only [dischargesCreationFailure, Bool.and_eq_true, beq_iff_eq] at h
  exact ⟨h.1.2, h.2⟩

theorem discharged_parent_restores_and_releases_buffer {t : List FEvent}
    (h : dischargesCreationFailure t = true) :
    referenceRun.Sublist t := by
  simp only [dischargesCreationFailure, Bool.and_eq_true, beq_iff_eq] at h
  rw [← h.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_release_is_unique {t : List FEvent}
    (h : dischargesCreationFailure t = true) :
    t.countP (isReleaseOf 1) = 1 ∧ release ∈ t := by
  simp only [dischargesCreationFailure, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.2, ?_⟩
  have hmem : release ∈ projection t 0 := by
    rw [h.1.1.1.1.1.2]; simp [referenceRun]
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

private theorem ct12_all_root : ∀ e ∈ referenceRun, actorOf e = some 0 := by
  intro e he
  simp only [referenceRun, List.mem_cons, List.not_mem_nil, or_false] at he
  rcases he with rfl | rfl | rfl | rfl | rfl <;> rfl

theorem an_admitted_rendering_is_the_reference_run {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    observed = referenceRun :=
  single_actor_admitted_rendering_eq hrel ct12_all_root (by decide)

theorem every_admitted_rendering_discharges_creation_failure {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesCreationFailure observed = true := by
  rw [an_admitted_rendering_is_the_reference_run hrel]
  exact ct12_reference_run_discharges_creation_failure

/-! ## Named refusals (controls) -/

theorem a_spawned_child_is_refused :
    dischargesCreationFailure
      [allocation, .spawned 1 0, readBack, release, rootResult] = false := by decide

theorem a_missing_creation_failure_is_refused :
    dischargesCreationFailure
      [allocation, readBack, release, rootResult] = false := by decide

theorem a_missing_release_is_refused :
    dischargesCreationFailure
      [allocation, failedCreate, readBack, rootResult] = false := by decide

theorem a_double_release_is_refused :
    dischargesCreationFailure
      [allocation, failedCreate, readBack, release, release, rootResult] = false := by decide

theorem a_wrong_restored_payload_is_refused :
    dischargesCreationFailure
      [allocation, failedCreate, .read 0 1 7, release, rootResult] = false := by decide

end QCore.Ct12CreationFailure
