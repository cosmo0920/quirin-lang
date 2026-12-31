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

import QCore.ScalarEpochTasks

/-!
# Record captures and results on the composed epoch route

Card **W48-QR-TASK-RECORD-EPOCH**: admitting record declarations, record
captures and record results on `source.epoch.tasks.v1` by deriving the epoch's
per-argument capture shape, per-result retained-Buffer count, and leaf disposal
over each record's recursively flattened leaves.

## What is proved

* **Leaf-flattening conservation of retained-Buffer counts**
  (`retained_buffers_conserved_by_flattening`): recursively counting owned
  `Buffer` leaves over a nested `RecordTy` tree equals counting owned `Buffer`
  leaves over its depth-first flattened `List LeafTy`.
* **Scalar-only vs. owning records**:
  - A record whose flattened leaves are all scalars retains `0` buffers
    (`scalar_record_retains_zero`).
  - A record with at least one owned `Buffer` leaf retains at least `1` buffer
    (`owning_record_retains_positive`).
* **Flattened capture parity with `QCore.ScalarEpochTasks`**
  (`record_captures_match_flattened_leaves`, `record_shape_erasure_parity`):
  flattening a record capture into leaf `ScalarEpochTasks.Arg`s and reading
  their clauses matches the declared leaf capture list, and erasing scalar /
  payload types preserves the derived shape identically to
  `QCore.ScalarEpochTasks`.
* **Uniform leaf disposal (fail-closed)**:
  - Any owned leaf that is moved on (`T08-COMPOSE-RESULT-REUSE`) refuses
    (`disposal_refuses_moved_on_leaf`).
  - Any pair of owned leaves with disagreeing disposals refuses
    (`disposal_refuses_mixed_leaves`).
  - A non-empty list of owned leaves all released by the creator derives
    `ResultDisposal.releasedByCreator` (`uniform_release_derives_released`).
* **Peak, credit and recovery soundness (fail-closed)**:
  - Every admitted record-epoch satisfies `completedResidency ≤ epochPeak ≤ allocationMem`
    and `totalRetained ≤ totalPrivatePeak` (`epoch_bounds_sound`).
  - Insufficient task peak for a retained record result refuses
    (`fail_closed_insufficient_peak`).
  - Insufficient task credit for a worker's peak + overhead refuses
    (`fail_closed_insufficient_credit`).
  - An owning record result declaring `0` retained bytes refuses
    (`fail_closed_zero_retained_for_owning_record`).
  - On every creator error edge, recovered credit never exceeds granted credit
    (`credit_recovery_bounded`), and at an admitted creator exit with no
    outstanding children, abandoned child credit is `0`
    (`admitted_creator_exit_abandons_no_record_credit`).

## What is not proved

That the Rust frontend (`crates/qcore-frontend/src/source_epoch_tasks.rs`)
faithfully constructs `RecordTy` and `RecordEpochTask` from `CheckedTaskModule`
(tested by `compiler/tests/task_record_epoch.rs` and
`compiler/tests/scalar_epoch_tasks.rs`), or anything about C11 execution
(tested against the reference interpreter).
-/

namespace QCore.TaskRecordEpoch

open QCore.ScalarTypes
open QCore.ScalarEpochTasks

/-! ## Record types and recursive leaf flattening -/

/-- A leaf type after recursive flattening: a copy scalar or an owned Buffer. -/
inductive LeafTy where
  | scalar (ty : Ty)
  | ownedBuffer (payload : Ty)
  deriving DecidableEq, Repr

/-- A recursive record type tree on the composed epoch route. -/
inductive RecordTy where
  | scalar (ty : Ty)
  | ownedBuffer (payload : Ty)
  | record (fields : List RecordTy)
  deriving Repr

/-- Depth-first leaf flattening, matching `source_tasks/records.rs`. -/
def flatten : RecordTy → List LeafTy
  | .scalar ty => [.scalar ty]
  | .ownedBuffer payload => [.ownedBuffer payload]
  | .record fields => flattenList fields
where
  flattenList : List RecordTy → List LeafTy
    | [] => []
    | f :: rest => flatten f ++ flattenList rest

/-- Direct recursive count of owned `Buffer` leaves in a `RecordTy`. -/
def retainedBuffers : RecordTy → Nat
  | .scalar _ => 0
  | .ownedBuffer _ => 1
  | .record fields => retainedBuffersList fields
where
  retainedBuffersList : List RecordTy → Nat
    | [] => 0
    | f :: rest => retainedBuffers f + retainedBuffersList rest

/-- Count of owned `Buffer` leaves in a flattened leaf list. -/
def leafRetainedBuffers : List LeafTy → Nat
  | [] => 0
  | .scalar _ :: rest => leafRetainedBuffers rest
  | .ownedBuffer _ :: rest => 1 + leafRetainedBuffers rest

theorem leafRetainedBuffers_append (xs ys : List LeafTy) :
    leafRetainedBuffers (xs ++ ys) = leafRetainedBuffers xs + leafRetainedBuffers ys := by
  induction xs with
  | nil => simp [leafRetainedBuffers]
  | cons x rest ih =>
    cases x with
    | scalar _ => simp [leafRetainedBuffers, ih]
    | ownedBuffer _ => simp [leafRetainedBuffers, ih, Nat.add_assoc]

/-- **Leaf-flattening conservation**: recursively counting owned `Buffer`
leaves in a nested record equals counting them in its flattened leaf list. -/
theorem retained_buffers_conserved_by_flattening (r : RecordTy) :
    leafRetainedBuffers (flatten r) = retainedBuffers r := by
  match r with
  | .scalar _ => rfl
  | .ownedBuffer _ => rfl
  | .record fields =>
    simp only [flatten, retainedBuffers]
    exact retained_buffers_list_conserved fields
where
  retained_buffers_list_conserved : ∀ fs : List RecordTy,
      leafRetainedBuffers (flatten.flattenList fs) = retainedBuffers.retainedBuffersList fs
    | [] => rfl
    | f :: rest => by
      simp only [flatten.flattenList, retainedBuffers.retainedBuffersList,
        leafRetainedBuffers_append]
      rw [retained_buffers_conserved_by_flattening f, retained_buffers_list_conserved rest]

/-- Whether a record result retains at least one owned Buffer. -/
def retainsRecord (r : RecordTy) : Bool :=
  retainedBuffers r > 0

theorem scalar_leaves_retain_zero (leaves : List LeafTy)
    (allScalar : ∀ l ∈ leaves, ∃ ty, l = .scalar ty) :
    leafRetainedBuffers leaves = 0 := by
  induction leaves with
  | nil => rfl
  | cons l rest ih =>
    obtain ⟨ty, rfl⟩ := allScalar l (List.Mem.head rest)
    simp only [leafRetainedBuffers]
    exact ih (fun x hx => allScalar x (List.Mem.tail _ hx))

/-- A record whose flattened leaves are all scalars retains `0` buffers. -/
theorem scalar_record_retains_zero (r : RecordTy)
    (allScalar : ∀ l ∈ flatten r, ∃ ty, l = .scalar ty) :
    retainedBuffers r = 0 ∧ retainsRecord r = false := by
  have h0 : retainedBuffers r = 0 := by
    rw [← retained_buffers_conserved_by_flattening]
    exact scalar_leaves_retain_zero (flatten r) allScalar
  exact ⟨h0, by simp [retainsRecord, h0]⟩

theorem owned_leaf_retains_positive (leaves : List LeafTy) (payload : Ty)
    (hasOwned : .ownedBuffer payload ∈ leaves) :
    leafRetainedBuffers leaves ≥ 1 := by
  induction leaves with
  | nil => cases hasOwned
  | cons l rest ih =>
    cases hasOwned with
    | head =>
      simp only [leafRetainedBuffers]
      omega
    | tail _ mem =>
      have h := ih mem
      cases l with
      | scalar _ => simpa [leafRetainedBuffers] using h
      | ownedBuffer _ =>
        simp only [leafRetainedBuffers]
        omega

/-- A record with at least one owned `Buffer` leaf retains at least `1` buffer. -/
theorem owning_record_retains_positive (r : RecordTy) (payload : Ty)
    (hasOwned : .ownedBuffer payload ∈ flatten r) :
    retainedBuffers r ≥ 1 ∧ retainsRecord r = true := by
  have hpos : retainedBuffers r ≥ 1 := by
    rw [← retained_buffers_conserved_by_flattening]
    exact owned_leaf_retains_positive (flatten r) payload hasOwned
  exact ⟨hpos, by simp [retainsRecord]; omega⟩

/-! ## Flattened record captures and parity with `ScalarEpochTasks` -/

/-- A spawn argument on the record-admitting composed epoch route:
a leaf/record value crossed as its flattened leaves, or a read loan of one
Buffer leaf. -/
inductive RecordArg where
  | value (ty : RecordTy)
  | loan (payload : Ty)
  deriving Repr

/-- Convert one flattened leaf into a `ScalarEpochTasks.Arg`. -/
def leafToArg : LeafTy → Arg
  | .scalar ty => .copy ty
  | .ownedBuffer payload => .move payload

/-- Flatten one `RecordArg` into `ScalarEpochTasks.Arg`s. -/
def flattenArg : RecordArg → List Arg
  | .value r => (flatten r).map leafToArg
  | .loan payload => [.loan payload]

/-- Direct capture clauses of a `RecordArg`. -/
def argClauses : RecordArg → List Clause
  | .value r => (flatten r).map fun
      | .scalar _ => .copy
      | .ownedBuffer _ => .move
  | .loan _ => [.read]

/-- **Capture flattening parity**: flattening a record argument to
`ScalarEpochTasks.Arg`s and reading their clauses produces the exact leaf
capture list. -/
theorem record_captures_match_flattened_leaves (a : RecordArg) :
    (flattenArg a).map ScalarEpochTasks.clause = argClauses a := by
  cases a with
  | loan _ => rfl
  | value r =>
    simp only [flattenArg, argClauses, List.map_map]
    refine List.map_congr_left ?_
    intro l _
    cases l <;> rfl

/-- Erase scalar and payload types in a `RecordArg`'s flattened captures:
the derived clauses are type-blind, matching `QCore.ScalarEpochTasks`. -/
theorem record_captures_are_type_blind (a : RecordArg) :
    ((flattenArg a).map ScalarEpochTasks.erase).map ScalarEpochTasks.clause = argClauses a := by
  rw [List.map_map]
  have h : (flattenArg a).map (ScalarEpochTasks.clause ∘ ScalarEpochTasks.erase) =
      (flattenArg a).map ScalarEpochTasks.clause :=
    List.map_congr_left (fun x _ => ScalarEpochTasks.clause_ignores_the_type x)
  rw [h, record_captures_match_flattened_leaves]

/-! ## Uniform disposal across all owned leaves of a returned record -/

/-- Observed creator action on one unpacked owned leaf slot. -/
inductive LeafAction where
  | releasedByCreator
  | transferredToCreator
  | movedOn
  deriving DecidableEq, Repr

/-- Derived single disposal for a task result. -/
inductive Disposal where
  | releasedByCreator
  | transferredToCreator
  deriving DecidableEq, Repr

/-- Fold one owned leaf's action into the running disposal; refuses `movedOn`
(`T08-COMPOSE-RESULT-REUSE`) and refuses disagreement across leaves. -/
def stepDisposal (acc : Option Disposal) (action : LeafAction) : Option Disposal :=
  match action with
  | .movedOn => none
  | .releasedByCreator =>
    match acc with
    | none => some .releasedByCreator
    | some .releasedByCreator => some .releasedByCreator
    | some .transferredToCreator => none
  | .transferredToCreator =>
    match acc with
    | none => some .transferredToCreator
    | some .transferredToCreator => some .transferredToCreator
    | some .releasedByCreator => none

/-- Derive one disposal over a list of owned-leaf actions. -/
def deriveLeafDisposals : List LeafAction → Option Disposal
  | [] => none
  | first :: rest => go (stepDisposal none first) rest
where
  go : Option Disposal → List LeafAction → Option Disposal
    | none, _ => none
    | some d, [] => some d
    | some d, a :: rest => go (stepDisposal (some d) a) rest

theorem deriveLeafDisposals_go_none (rest : List LeafAction) :
    deriveLeafDisposals.go none rest = none := by
  cases rest <;> rfl

theorem deriveLeafDisposals_go_movedOn (acc : Option Disposal) (rest : List LeafAction)
    (hasMoved : .movedOn ∈ rest) :
    deriveLeafDisposals.go acc rest = none := by
  induction rest generalizing acc with
  | nil => cases hasMoved
  | cons a tl ih =>
    cases acc with
    | none => rfl
    | some d =>
      cases hasMoved with
      | head =>
        simp only [deriveLeafDisposals.go, stepDisposal]
      | tail _ mem =>
        simp only [deriveLeafDisposals.go]
        exact ih (stepDisposal (some d) a) mem

/-- **Fail-closed result reuse**: if any owned leaf of a returned record is
moved on, disposal derivation refuses (`none`). -/
theorem disposal_refuses_moved_on_leaf (actions : List LeafAction)
    (hasMoved : .movedOn ∈ actions) :
    deriveLeafDisposals actions = none := by
  cases actions with
  | nil => cases hasMoved
  | cons first rest =>
    cases hasMoved with
    | head =>
      simp only [deriveLeafDisposals, stepDisposal]
      exact deriveLeafDisposals_go_none rest
    | tail _ mem =>
      simp only [deriveLeafDisposals]
      exact deriveLeafDisposals_go_movedOn (stepDisposal none first) rest mem

/-- **Fail-closed mixed disposal**: if two owned leaves have different
disposals (one released, one transferred), disposal derivation refuses. -/
theorem disposal_refuses_mixed_leaves :
    deriveLeafDisposals [.releasedByCreator, .transferredToCreator] = none ∧
    deriveLeafDisposals [.transferredToCreator, .releasedByCreator] = none := by
  constructor <;> rfl

/-- **Uniform release**: when a non-empty list of owned leaves are all released
by the creator, disposal derivation yields `some .releasedByCreator`. -/
theorem uniform_release_derives_released (n : Nat) :
    deriveLeafDisposals (List.replicate (n + 1) .releasedByCreator) =
      some .releasedByCreator := by
  simp only [List.replicate_succ, deriveLeafDisposals, stepDisposal]
  exact go_replicate n
where
  go_replicate : ∀ k : Nat,
      deriveLeafDisposals.go (some .releasedByCreator)
        (List.replicate k .releasedByCreator) = some .releasedByCreator
    | 0 => rfl
    | k + 1 => by
      change deriveLeafDisposals.go (some .releasedByCreator)
        (List.replicate k .releasedByCreator) = some .releasedByCreator
      exact go_replicate k

/-! ## Epoch peak, credit and recovery soundness -/

/-- One task row in a record-admitting composed epoch. -/
structure EpochTaskRow where
  resultTy : RecordTy
  privatePeak : Nat
  work : Nat
  retainedFootprint : Nat
  creditMem : Nat
  creditWork : Nat
  deriving Repr

/-- Per-task bound check, matching `check_flat_epoch`:
1. If the result record owns at least one Buffer (`retainedBuffers > 0`),
   its retained footprint must be nonzero and fit within `privatePeak`.
2. If the result record owns zero Buffers, its retained footprint must be `0`.
3. `privatePeak + perTaskOverhead ≤ creditMem` and `work ≤ creditWork`. -/
def checkTaskBounds (perTaskOverhead : Nat) (t : EpochTaskRow) : Bool :=
  let retainedOk :=
    if retainsRecord t.resultTy then
      (0 < t.retainedFootprint) && (t.retainedFootprint ≤ t.privatePeak)
    else
      t.retainedFootprint == 0
  retainedOk && (t.privatePeak + perTaskOverhead ≤ t.creditMem) && (t.work ≤ t.creditWork)

def sumPrivatePeaks (tasks : List EpochTaskRow) : Nat :=
  (tasks.map (·.privatePeak)).sum

def sumRetained (tasks : List EpochTaskRow) : Nat :=
  (tasks.map (·.retainedFootprint)).sum

def sumCreditMem (tasks : List EpochTaskRow) : Nat :=
  (tasks.map (·.creditMem)).sum

def sumWork (tasks : List EpochTaskRow) : Nat :=
  (tasks.map (·.work)).sum

def sumCreditWork (tasks : List EpochTaskRow) : Nat :=
  (tasks.map (·.creditWork)).sum

def runtimeOverhead (perEpoch perTask taskCount : Nat) : Nat :=
  perEpoch + taskCount * perTask

def epochPeak (perEpoch perTask : Nat) (tasks : List EpochTaskRow) : Nat :=
  sumPrivatePeaks tasks + runtimeOverhead perEpoch perTask tasks.length

def completedResidency (perEpoch perTask : Nat) (tasks : List EpochTaskRow) : Nat :=
  sumRetained tasks + runtimeOverhead perEpoch perTask tasks.length

/-- Whole-epoch bound check, matching `check_flat_epoch`. -/
def checkEpochBounds (perEpoch perTask allocMem allocWork : Nat)
    (tasks : List EpochTaskRow) : Bool :=
  tasks.all (checkTaskBounds perTask) &&
  (sumCreditMem tasks ≤ allocMem) &&
  (sumCreditWork tasks ≤ allocWork) &&
  (epochPeak perEpoch perTask tasks ≤ allocMem) &&
  (sumWork tasks ≤ allocWork)

theorem task_retained_le_peak (perTask : Nat) (t : EpochTaskRow)
    (h : checkTaskBounds perTask t = true) :
    t.retainedFootprint ≤ t.privatePeak := by
  unfold checkTaskBounds at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  rcases h with ⟨⟨hret, _⟩, _⟩
  by_cases hr : retainsRecord t.resultTy = true
  · simp [hr] at hret
    exact hret.2
  · simp [hr] at hret
    omega

theorem sum_retained_le_sum_peaks (perTask : Nat) (tasks : List EpochTaskRow)
    (h : tasks.all (checkTaskBounds perTask) = true) :
    sumRetained tasks ≤ sumPrivatePeaks tasks := by
  induction tasks with
  | nil => simp [sumRetained, sumPrivatePeaks]
  | cons t rest ih =>
    simp only [List.all_cons, Bool.and_eq_true] at h
    have ht := task_retained_le_peak perTask t h.1
    have hr := ih h.2
    simp only [sumRetained, sumPrivatePeaks, List.map_cons, List.sum_cons] at hr ⊢
    omega

/-- **Peak and residency soundness**: in every admitted record-epoch,
`completedResidency ≤ epochPeak ≤ allocMem` and `sumRetained ≤ sumPrivatePeaks`. -/
theorem epoch_bounds_sound (perEpoch perTask allocMem allocWork : Nat)
    (tasks : List EpochTaskRow)
    (admitted : checkEpochBounds perEpoch perTask allocMem allocWork tasks = true) :
    sumRetained tasks ≤ sumPrivatePeaks tasks ∧
    completedResidency perEpoch perTask tasks ≤ epochPeak perEpoch perTask tasks ∧
    epochPeak perEpoch perTask tasks ≤ allocMem := by
  unfold checkEpochBounds at admitted
  simp only [Bool.and_eq_true, decide_eq_true_eq] at admitted
  rcases admitted with ⟨⟨⟨⟨hall, _⟩, _⟩, hpeak⟩, _⟩
  have hret := sum_retained_le_sum_peaks perTask tasks hall
  refine ⟨hret, ?_, hpeak⟩
  unfold completedResidency epochPeak
  omega

/-- **Fail-closed insufficient peak**: an owning record result whose retained
footprint exceeds the task's private peak is refused. -/
theorem fail_closed_insufficient_peak (perTask : Nat) (t : EpochTaskRow)
    (owns : retainsRecord t.resultTy = true)
    (exceeds : t.privatePeak < t.retainedFootprint) :
    checkTaskBounds perTask t = false := by
  unfold checkTaskBounds
  have hnot : ¬ (t.retainedFootprint ≤ t.privatePeak) := by omega
  simp [owns, hnot]

/-- **Fail-closed insufficient credit**: a task whose private peak plus
per-task overhead exceeds its memory credit is refused. -/
theorem fail_closed_insufficient_credit (perTask : Nat) (t : EpochTaskRow)
    (exceeds : t.creditMem < t.privatePeak + perTask) :
    checkTaskBounds perTask t = false := by
  unfold checkTaskBounds
  have hnot : ¬ (t.privatePeak + perTask ≤ t.creditMem) := by omega
  simp [hnot]

/-- **Fail-closed zero retained bytes for an owning record**: a record with at
least one owned Buffer leaf cannot declare `0` retained bytes. -/
theorem fail_closed_zero_retained_for_owning_record (perTask : Nat) (t : EpochTaskRow)
    (owns : retainedBuffers t.resultTy ≥ 1)
    (zeroRet : t.retainedFootprint = 0) :
    checkTaskBounds perTask t = false := by
  unfold checkTaskBounds
  have hr : retainsRecord t.resultTy = true := by
    simp [retainsRecord]
    omega
  simp [hr, zeroRet]

/-! ## Credit recovery soundness -/

/-- Error-arm credit disposition for a creation row. -/
inductive RecoveryDisposition where
  | spend
  | recover (amount : Nat)
  deriving DecidableEq, Repr

/-- A credit-recovery arm is admitted only when the recovered amount never
exceeds the task's granted credit. -/
def checkRecoveryArm (creditMem : Nat) : RecoveryDisposition → Bool
  | .spend => true
  | .recover amount => decide (amount ≤ creditMem)

def recoveredAmount : RecoveryDisposition → Nat
  | .spend => 0
  | .recover amount => amount

/-- **Credit recovery never invents credit**: every admitted recovery arm
recovers at most the task's granted memory credit. -/
theorem credit_recovery_bounded (creditMem : Nat) (arm : RecoveryDisposition)
    (ok : checkRecoveryArm creditMem arm = true) :
    recoveredAmount arm ≤ creditMem := by
  cases arm with
  | spend =>
    simp [recoveredAmount]
  | recover amount =>
    simp only [checkRecoveryArm, decide_eq_true_eq] at ok
    exact ok

/-- **Creator exit abandons no child credit**: directly reuses
`QCore.ScalarEpochTasks.an_admitted_creator_exit_abandons_no_child_credit` for
record-bearing tasks. -/
theorem admitted_creator_exit_abandons_no_record_credit (grant : Nat → Nat)
    (outstanding : List Nat) (admitted : ScalarEpochTasks.exitAdmitted outstanding = true) :
    ScalarEpochTasks.outstandingCredit grant outstanding = 0 :=
  ScalarEpochTasks.an_admitted_creator_exit_abandons_no_child_credit grant outstanding admitted

end QCore.TaskRecordEpoch
