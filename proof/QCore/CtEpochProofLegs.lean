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

import QCore.EpochAccounting

/-!
# CTP-5 — Epoch route proof legs (`CT35`, `CT36`, `CT38`, `CT39`)

Route (b) binding: binds the published `FlatEpochBoundV1` certificate figures
(for accept cases `CT35`, `CT36`) and the refused epoch shapes and diagnostic
codes (for reject cases `CT38`, `CT39`) to `QCore.EpochAccounting` theorems over
the same declared quantities and the four `FlatEpochBoundV1` premises carried
explicitly as premises (`Premises`, `FlatEpochBoundV1Premises`).

The named Rust runners live in `compiler/tests/ct_epoch_proof_legs.rs` and
derive every quantity from each case's own `compiler/tests/fixtures/ct/CT<N>/case.qr`
through the real compiler pipeline (`compile_files`), comparing the published
figures and premise flags wholesale against the digests proved here.

Boundary: declared task footprints, declared runtime overhead, disjoint shared
storage cells, and absence of a schedule model are **premises** (constraint 28),
not proved facts about any allocator, OS stack, or native execution.
-/

namespace QCore.CtEpochProofLegs

open QCore
open QCore.EpochAccounting

def AXIS_MEMORY : Axis := 0
def AXIS_EFFORT : Axis := 1

/-- Construct a two-axis `QuantVector` (`memory`, `effort`). -/
def qv (memory effort : Nat) : QuantVector :=
  fun a =>
    if a == AXIS_MEMORY then memory
    else if a == AXIS_EFFORT then effort
    else 0

/-- The four `FlatEpochBoundV1` premises carried on every published certificate. -/
structure Premises where
  declaredRuntimeOverhead : Bool
  declaredTaskFootprints : Bool
  disjointSharedStorageCells : Bool
  noScheduleModel : Bool
  deriving DecidableEq, Repr

/-- The premise predicate required by every `FlatEpochBoundV1` certificate. -/
def FlatEpochBoundV1Premises (p : Premises) : Prop :=
  p.declaredRuntimeOverhead = true ∧
    p.declaredTaskFootprints = true ∧
    p.disjointSharedStorageCells = true ∧
    p.noScheduleModel = true

/-- The canonical full-premise witness. -/
def allFourPremises : Premises := ⟨true, true, true, true⟩

def boolBit (b : Bool) : Nat := if b then 1 else 0

/-- All 9 published certificate quantities on both axes, task count, and the four
    premise bits — compared wholesale by the Rust proof legs. -/
def certFigures (epoch : Epoch) (p : Premises) : List Nat :=
  [ epoch.tasks.length
  , unionOf epoch.cells AXIS_MEMORY
  , unionOf epoch.cells AXIS_EFFORT
  , sumBy Task.privatePeak epoch.tasks AXIS_MEMORY
  , sumBy Task.privatePeak epoch.tasks AXIS_EFFORT
  , overhead epoch AXIS_MEMORY
  , overhead epoch AXIS_EFFORT
  , epochPeak epoch AXIS_MEMORY
  , epochPeak epoch AXIS_EFFORT
  , completedResidency epoch AXIS_MEMORY
  , completedResidency epoch AXIS_EFFORT
  , residency epoch (allPhases .joined epoch.tasks) AXIS_MEMORY
  , residency epoch (allPhases .joined epoch.tasks) AXIS_EFFORT
  , workTotal epoch AXIS_MEMORY
  , workTotal epoch AXIS_EFFORT
  , grantedCredits epoch AXIS_MEMORY
  , grantedCredits epoch AXIS_EFFORT
  , epoch.allocation AXIS_MEMORY
  , epoch.allocation AXIS_EFFORT
  , boolBit p.declaredRuntimeOverhead
  , boolBit p.declaredTaskFootprints
  , boolBit p.disjointSharedStorageCells
  , boolBit p.noScheduleModel
  ]

/-- Refusal summary for an allocation-exceeded epoch (`CT38`, `Q637`). -/
def creditRefusalFigures (epoch : Epoch) (code : Nat) : List Nat :=
  [ epoch.tasks.length
  , grantedCredits epoch AXIS_MEMORY
  , grantedCredits epoch AXIS_EFFORT
  , epoch.allocation AXIS_MEMORY
  , epoch.allocation AXIS_EFFORT
  , code
  ]

/-- Refusal summary for a well-accounted epoch asking for wall-clock latency
    (`CT39`, `Q639`): the full certificate figures plus the refusal code. -/
def wallClockRefusalFigures (epoch : Epoch) (p : Premises) (code : Nat) : List Nat :=
  certFigures epoch p ++ [code]

def DIGEST_SEED : Nat := 1469598103934665603
def DIGEST_MUL : Nat := 1000003
def DIGEST_MOD : Nat := 2 ^ 64

/-- Deterministic 64-bit fold matching Rust wrapping `u64` arithmetic. -/
def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * DIGEST_MUL + x + 1) % DIGEST_MOD) DIGEST_SEED

-- ---------------------------------------------------------------------------
-- CT35 — Shared 4096-byte page read by two tasks, counted once
-- ---------------------------------------------------------------------------

def ct35SharedCell : Cell := ⟨0, qv 4096 0⟩
def ct35SecondCell : Cell := ⟨1, qv 4096 0⟩

def ct35ReaderTask : Task :=
  ⟨qv 1024 0, qv 0 0, qv 0 0, qv 0 10, qv 4096 100⟩

def ct35Epoch : Epoch :=
  { cells := [ct35SharedCell, ct35SharedCell]
  , tasks := [ct35ReaderTask, ct35ReaderTask]
  , perTask := qv 128 0
  , perEpoch := qv 512 0
  , allocation := qv 65536 1000
  }

/-- Control (`two_cells.qr`): two distinct 4096-byte cells each read by both tasks. -/
def ct35TwoCellsEpoch : Epoch :=
  { ct35Epoch with
    cells := [ct35SharedCell, ct35SecondCell, ct35SharedCell, ct35SecondCell] }

theorem ct35_wellformed : ct35Epoch.Wellformed := by
  intro task mem
  simp only [ct35Epoch, List.mem_cons, List.not_mem_nil, or_false] at mem
  rcases mem with rfl | rfl <;>
    exact ⟨fun _ => Nat.le_refl _, fun a => by simp [ct35ReaderTask, qv]⟩

theorem ct35_shared_cell_counted_once :
    unionOf ct35Epoch.cells AXIS_MEMORY = 4096 ∧
      unionOf ct35Epoch.cells AXIS_MEMORY < sumOf ct35Epoch.cells AXIS_MEMORY := by
  refine ⟨by decide, ?_⟩
  exact a_double_counted_cell_is_strictly_larger ct35SharedCell AXIS_MEMORY (by decide)

theorem ct35_residency_bounded (p : Premises) (hp : FlatEpochBoundV1Premises p)
    (phases : List Phase) :
    p.disjointSharedStorageCells = true ∧
      QuantVector.Le (residency ct35Epoch phases) (epochPeak ct35Epoch) :=
  ⟨hp.2.2.1, residency_is_bounded_by_the_epoch_peak ct35_wellformed phases⟩

theorem ct35_all_running_attains_peak :
    residency ct35Epoch (allPhases .running ct35Epoch.tasks) AXIS_MEMORY = 6912 := by
  rw [the_all_running_configuration_attains_the_bound]
  decide

theorem ct35_two_cells_control_counts_8192 :
    unionOf ct35TwoCellsEpoch.cells AXIS_MEMORY = 8192 ∧
      epochPeak ct35TwoCellsEpoch AXIS_MEMORY = 11008 := by
  refine ⟨by decide, by decide⟩

theorem ct35_cert_digest : mixNats (certFigures ct35Epoch allFourPremises) = 13223280224764068708 := by decide

-- ---------------------------------------------------------------------------
-- CT36 — Concurrent private peaks 3072 and 5120 summed, not maximized
-- ---------------------------------------------------------------------------

def ct36StageA : Task :=
  ⟨qv 3072 0, qv 0 0, qv 0 0, qv 0 10, qv 8192 100⟩

def ct36StageB : Task :=
  ⟨qv 5120 0, qv 0 0, qv 0 0, qv 0 20, qv 8192 100⟩

def ct36Epoch : Epoch :=
  { cells := []
  , tasks := [ct36StageA, ct36StageB]
  , perTask := qv 128 0
  , perEpoch := qv 512 0
  , allocation := qv 65536 1000
  }

/-- Control (`maximized_allocation.qr`): zero overhead, allocation 8191 < 8192. -/
def ct36MaxControlEpoch : Epoch :=
  { cells := []
  , tasks := [ct36StageA, ct36StageB]
  , perTask := qv 0 0
  , perEpoch := qv 0 0
  , allocation := qv 8191 1000
  }

theorem ct36_wellformed : ct36Epoch.Wellformed := by
  intro task mem
  simp only [ct36Epoch, List.mem_cons, List.not_mem_nil, or_false] at mem
  rcases mem with rfl | rfl <;>
    exact ⟨fun _ => Nat.le_refl _, fun a => by simp [ct36StageA, ct36StageB, qv]⟩

theorem ct36_peaks_summed_not_maximized :
    sumBy Task.privatePeak ct36Epoch.tasks AXIS_MEMORY = 8192 ∧
      maxBy Task.privatePeak ct36Epoch.tasks AXIS_MEMORY <
        sumBy Task.privatePeak ct36Epoch.tasks AXIS_MEMORY := by
  refine ⟨by decide, by decide⟩

theorem ct36_all_running_exceeds_max_plus_overhead :
    maxBy Task.privatePeak ct36Epoch.tasks AXIS_MEMORY + overhead ct36Epoch AXIS_MEMORY <
      residency ct36Epoch (allPhases .running ct36Epoch.tasks) AXIS_MEMORY := by
  rw [the_all_running_configuration_attains_the_bound]
  decide

theorem ct36_residency_bounded (p : Premises) (hp : FlatEpochBoundV1Premises p)
    (phases : List Phase) :
    p.declaredRuntimeOverhead = true ∧
      QuantVector.Le (residency ct36Epoch phases) (epochPeak ct36Epoch) :=
  ⟨hp.1, residency_is_bounded_by_the_epoch_peak ct36_wellformed phases⟩

theorem ct36_maximized_control_exceeds_allocation :
    ¬ QuantVector.Le (epochPeak ct36MaxControlEpoch) ct36MaxControlEpoch.allocation := by
  intro h
  have hmem := h AXIS_MEMORY
  have hlt : ct36MaxControlEpoch.allocation AXIS_MEMORY <
      epochPeak ct36MaxControlEpoch AXIS_MEMORY := by decide
  omega

theorem ct36_cert_digest : mixNats (certFigures ct36Epoch allFourPremises) = 9665270271716356014 := by decide

-- ---------------------------------------------------------------------------
-- CT38 — Reject: child credits (6144 + 6144 = 12288) exceed allocation (8192)
-- ---------------------------------------------------------------------------

def ct38ChildTask : Task :=
  ⟨qv 1024 0, qv 0 0, qv 0 0, qv 0 10, qv 6144 100⟩

def ct38Epoch : Epoch :=
  { cells := []
  , tasks := [ct38ChildTask, ct38ChildTask]
  , perTask := qv 0 0
  , perEpoch := qv 0 0
  , allocation := qv 8192 1000
  }

def ct38ControlChild : Task :=
  ⟨qv 1024 0, qv 0 0, qv 0 0, qv 0 10, qv 4096 100⟩

/-- Control (`split_within_total.qr`): 4096 + 4096 = 8192 fits allocation 8192. -/
def ct38ControlEpoch : Epoch :=
  { ct38Epoch with tasks := [ct38ControlChild, ct38ControlChild] }

theorem ct38_each_task_fits_its_own_credit :
    ∀ task ∈ ct38Epoch.tasks, QuantVector.Le (demand ct38Epoch task) task.credit := by
  intro task mem axis
  simp only [ct38Epoch, List.mem_cons, List.not_mem_nil, or_false] at mem
  rcases mem with rfl | rfl <;>
    · simp only [demand, ct38Epoch, ct38ChildTask, QuantVector.add, qv]
      split
      · decide
      · split
        · decide
        · decide

theorem ct38_credits_exceed_allocation :
    ¬ QuantVector.Le (grantedCredits ct38Epoch) ct38Epoch.allocation :=
  credits_beyond_the_allocation_are_not_covered (axis := AXIS_MEMORY) (by decide)

theorem ct38_control_credits_fit_allocation :
    QuantVector.Le (grantedCredits ct38ControlEpoch) ct38ControlEpoch.allocation := by
  intro axis
  simp only [grantedCredits, sumBy, ct38ControlEpoch, ct38Epoch, ct38ControlChild,
    QuantVector.add, QuantVector.zero, qv]
  split
  · decide
  · split
    · decide
    · decide

theorem ct38_refusal_digest : mixNats (creditRefusalFigures ct38Epoch 637) = 11862442871576823146 := by decide

-- ---------------------------------------------------------------------------
-- CT39 — Reject: work bound read as wall-clock latency (Q639)
-- ---------------------------------------------------------------------------

def ct39StageA : Task :=
  ⟨qv 3072 0, qv 0 0, qv 0 0, qv 0 400, qv 8192 500⟩

def ct39StageB : Task :=
  ⟨qv 5120 0, qv 0 0, qv 0 0, qv 0 400, qv 8192 500⟩

def ct39Epoch : Epoch :=
  { cells := []
  , tasks := [ct39StageA, ct39StageB]
  , perTask := qv 128 0
  , perEpoch := qv 512 0
  , allocation := qv 65536 1000
  }

theorem ct39_epoch_itself_is_well_accounted :
    ct39Epoch.Wellformed ∧
      QuantVector.Le (grantedCredits ct39Epoch) ct39Epoch.allocation ∧
      workTotal ct39Epoch AXIS_EFFORT = 800 := by
  refine ⟨?_, ?_, by decide⟩
  · intro task mem
    simp only [ct39Epoch, List.mem_cons, List.not_mem_nil, or_false] at mem
    rcases mem with rfl | rfl <;>
      exact ⟨fun _ => Nat.le_refl _, fun a => by simp [ct39StageA, ct39StageB, qv]⟩
  · intro axis
    simp only [grantedCredits, sumBy, ct39Epoch, ct39StageA, ct39StageB,
      QuantVector.add, QuantVector.zero, qv]
    split
    · decide
    · split
      · decide
      · decide

theorem ct39_same_work_different_finish_times :
    ∃ starts₁ starts₂ : List Nat,
      totalWork [400, 400] = workTotal ct39Epoch AXIS_EFFORT ∧
        finishTime starts₁ [400, 400] ≠ finishTime starts₂ [400, 400] := by
  refine ⟨[0, 0], [0, 400], by decide, by decide⟩

theorem ct39_no_wall_clock_bound_from_work (p : Premises) (hp : FlatEpochBoundV1Premises p) :
    p.noScheduleModel = true ∧
      ¬ ∃ latency : Nat → Nat,
          ∀ works starts : List Nat, latency (totalWork works) = finishTime starts works :=
  ⟨hp.2.2.2, no_function_of_the_work_total_is_the_finish_time⟩

theorem ct39_refusal_digest : mixNats (wallClockRefusalFigures ct39Epoch allFourPremises 639) = 3131034886892928688 := by decide

end QCore.CtEpochProofLegs
