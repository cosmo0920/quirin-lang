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

import QCore.WriteLendTasksExercise

/-!
# Range write-lease extent boundary `[0, 4)` (card `WRITE-LEND-TASKS-EXTENT`)

Card `WRITE-LEND-TASKS` proved pairwise disjointness and single-writer
exclusivity for range write leases crossing a spawn boundary, and card
`WRITE-LEND-TASKS-EXERCISE` proved that rebasing relative worker byte accesses
preserves exclusivity. Both models left the payload's **byte extent** check on
the Rust side (`qcore_core::task_execution::BUFFER_PAYLOAD_BYTES = 4` for the
task route's default `int32_t` `Buffer` payload, enforced in both
`qcore_frontend::source_tasks` and `qcore_core::task_execution`).

This module closes that boundary in Lean 4 by formalizing:

1. **The `[0, extent)` extent check** (`inExtent`, instantiated at
   `BUFFER_PAYLOAD_BYTES = 4` via `inBufferExtent`), which requires a range
   `[low, high)` to be nonempty (`low < high`) and bounded (`high ≤ extent`).
2. **Fail-closed refusal of out-of-extent, empty/inverted, overlapping, and
   excess-writer leases** (`admitsExtentLease`, `openExtentLease`), matching
   the frontend lowering, task checker, and scoped-task ledger gates.
3. **Preservation of extent containment and write exclusivity** across every
   reachable spawn/join interleaving (`ExtentReachable`): every outstanding
   lease stays inside `[0, extent)`, every admitted write touches a real byte
   `b < extent`, and `QCore.WriteLendTasksExercise.no_byte_is_written_by_two_parties`
   transfers directly.
4. **Task-record `bytes` field refusal** (amended by
   `W48-QR-TASK-RECORD-CAPTURES`): a record field of type `bytes` refuses on
   the task route, while `own<Buffer<T>>` is admitted.
5. **Non-vacuity contrast witnesses**: disjoint in-extent `[0, 2)` and `[2, 4)`
   range write leases succeed sequentially, whereas `[0, 5)`, `[2, 2)`,
   `[3, 1)`, and overlapping `[1, 3)` against `[0, 2)` are refused fail-closed.
-/

namespace QCore.WriteLendTasksExtent

open QCore.SlicePermissions
open QCore.WriteLendTasks
open QCore.WriteLendTasksExercise

/-! ## 1. The `[0, 4)` Buffer payload extent and extent-checked admission -/

/-- The byte extent of the task route's default `Buffer` payload (`int32_t`),
mirroring `qcore_core::task_execution::BUFFER_PAYLOAD_BYTES`. -/
def BUFFER_PAYLOAD_BYTES : Nat := 4

/-- Whether a half-open byte range `[low, high)` is nonempty and stays inside
`[0, extent)`. Mirrors the bounds check in `source_tasks.rs` and
`task_execution.rs`. -/
def inExtent (extent : Nat) (r : Range) : Bool :=
  decide (r.low < r.high) && decide (r.high ≤ extent)

/-- Specialisation of `inExtent` to the default 4-byte `Buffer` payload. -/
def inBufferExtent (r : Range) : Bool :=
  inExtent BUFFER_PAYLOAD_BYTES r

/-- Extent-checked lease admission: the range must lie inside `[0, extent)` AND
pass the ledger's disjointness and `MAX_WRITERS` check (`admitsLease`). -/
def admitsExtentLease (extent : Nat) (leases : List Lease) (r : Range) : Bool :=
  inExtent extent r && admitsLease leases r

/-- Open one extent-checked lease: total-or-nothing, refusing without mutating
state when either the extent check or the ledger check fails. -/
def openExtentLease (extent : Nat) (leases : List Lease) (holder : Nat) (r : Range) :
    Option (List Lease) :=
  if admitsExtentLease extent leases r then
    some ({ holder := holder, range := r } :: leases)
  else
    none

/-- Every ledger state reachable by extent-checked opens and closes. -/
inductive ExtentReachable (extent : Nat) : List Lease → Prop
  | start : ExtentReachable extent []
  | opened {s t : List Lease} {holder : Nat} {r : Range} :
      ExtentReachable extent s → openExtentLease extent s holder r = some t →
      ExtentReachable extent t
  | closed {s : List Lease} (holder : Nat) :
      ExtentReachable extent s → ExtentReachable extent (closeLease s holder)

/-! ## 2. Exact characterization of the extent check and fail-closed refusals -/

/-- `inExtent` holds iff `r.low < r.high ∧ r.high ≤ extent`. -/
theorem inExtent_iff (extent : Nat) (r : Range) :
    inExtent extent r = true ↔ r.low < r.high ∧ r.high ≤ extent := by
  simp [inExtent]

/-- Every byte inside an in-extent range is strictly below `extent`. -/
theorem inExtent_implies_every_byte_within_extent (extent : Nat) (r : Range) (b : Nat)
    (within : inExtent extent r = true) (inside : r.contains b = true) :
    b < extent := by
  rw [inExtent_iff] at within
  simp only [Range.contains, Bool.and_eq_true, decide_eq_true_eq] at inside
  omega

/-- Any range whose upper bound exceeds `extent` is refused fail-closed. -/
theorem out_of_extent_refused (extent : Nat) (leases : List Lease) (r : Range)
    (past : extent < r.high) :
    admitsExtentLease extent leases r = false := by
  have h : ¬(r.high ≤ extent) := Nat.not_le.mpr past
  simp [admitsExtentLease, inExtent, h]

/-- For the 4-byte `Buffer` payload, any range with `high > 4` is refused. -/
theorem buffer_out_of_extent_refused (leases : List Lease) (r : Range)
    (past : BUFFER_PAYLOAD_BYTES < r.high) :
    admitsExtentLease BUFFER_PAYLOAD_BYTES leases r = false :=
  out_of_extent_refused BUFFER_PAYLOAD_BYTES leases r past

/-- Opening an out-of-extent lease returns `none` (no state transition). -/
theorem open_out_of_extent_refused (extent : Nat) (leases : List Lease)
    (holder : Nat) (r : Range) (past : extent < r.high) :
    openExtentLease extent leases holder r = none := by
  simp [openExtentLease, out_of_extent_refused extent leases r past]

/-- Any empty (`low = high`) or inverted (`low > high`) range is refused
fail-closed. -/
theorem empty_or_inverted_range_refused (extent : Nat) (leases : List Lease) (r : Range)
    (empty : r.high ≤ r.low) :
    admitsExtentLease extent leases r = false := by
  have h : ¬(r.low < r.high) := Nat.not_lt.mpr empty
  simp [admitsExtentLease, inExtent, h]

/-- Any range overlapping an already-outstanding lease is refused fail-closed. -/
theorem overlapping_range_refused (extent : Nat) (leases : List Lease)
    (held : Lease) (mem : held ∈ leases) (r : Range)
    (ov : overlaps held.range r = true) :
    admitsExtentLease extent leases r = false := by
  unfold admitsExtentLease admitsLease
  have not_all : leases.all (fun lease => !overlaps lease.range r) = false := by
    rw [List.all_eq_false]
    exact ⟨held, mem, by simp [ov]⟩
  simp [not_all]

/-- A third simultaneous writer is refused fail-closed even if its range is
in-extent and disjoint. -/
theorem third_writer_refused (extent : Nat) (a b : Lease) (r : Range) :
    admitsExtentLease extent [a, b] r = false := by
  simp [admitsExtentLease, a_third_simultaneous_lease_is_refused]

/-! ## 3. Reachability invariants: extent containment and write exclusivity -/

/-- Every extent-reachable state is also reachable in the base lease ledger,
so all `WriteLendTasks` and `WriteLendTasksExercise` theorems apply directly. -/
theorem extent_reachable_implies_reachable {extent : Nat} {s : List Lease}
    (reach : ExtentReachable extent s) : Reachable s := by
  induction reach with
  | start => exact Reachable.start
  | opened reach_prev step ih =>
      rename_i prev t holder r
      unfold openExtentLease at step
      by_cases h : admitsExtentLease extent prev r = true
      · rw [ite_eq_left h] at step
        cases step
        have hadm : admitsLease prev r = true := by
          simp only [admitsExtentLease, Bool.and_eq_true] at h
          exact h.2
        have open_eq : openLease prev holder r = some ({ holder := holder, range := r } :: prev) := by
          simp [openLease, hadm]
        exact Reachable.opened ih open_eq
      · rw [ite_eq_right h] at step
        simp at step
  | closed holder _ ih =>
      exact Reachable.closed holder ih

/-- Every outstanding lease in an extent-reachable state stays inside
`[0, extent)`. -/
theorem extent_reachable_all_within_extent {extent : Nat} {s : List Lease}
    (reach : ExtentReachable extent s) :
    ∀ lease ∈ s, inExtent extent lease.range = true := by
  induction reach with
  | start =>
      intro _ h
      cases h
  | opened reach_prev step ih =>
      rename_i prev t holder r
      unfold openExtentLease at step
      by_cases h : admitsExtentLease extent prev r = true
      · rw [ite_eq_left h] at step
        cases step
        have hin : inExtent extent r = true := by
          simp only [admitsExtentLease, Bool.and_eq_true] at h
          exact h.1
        intro lease mem
        cases mem with
        | head => exact hin
        | tail _ mem_prev => exact ih lease mem_prev
      · rw [ite_eq_right h] at step
        simp at step
  | closed holder _ ih =>
      intro lease mem
      exact ih lease (List.mem_filter.mp mem).1

/-- Every byte written by an admitted write in an extent-reachable state is a
real byte of the payload (`w.byte < extent`). -/
theorem admitted_write_within_extent {extent : Nat} {s : List Lease}
    (reach : ExtentReachable extent s) {w : Write}
    (admitted : admitsWrite s w = true) :
    w.byte < extent := by
  obtain ⟨lease, mem, _, inside⟩ := an_admitted_write_lies_inside_its_writers_lease admitted
  have within := extent_reachable_all_within_extent reach lease mem
  exact inExtent_implies_every_byte_within_extent extent lease.range w.byte within inside

/-- Combining the rebasing law (`WriteLendTasksExercise`) with the extent check:
any relative index below a fitted worker footprint rebases into `[0, extent)`. -/
theorem rebased_write_within_extent (extent : Nat) (lease : Lease) (bound i : Nat)
    (within : inExtent extent lease.range = true)
    (fits : footprintFits lease.range bound = true)
    (below : i < bound) :
    rebase lease i < extent := by
  have hle : lease.range.low ≤ lease.range.high := by
    have := (inExtent_iff extent lease.range).mp within
    omega
  have inside : admitsIndex lease i = true :=
    (the_footprint_fit_is_exactly_the_rebasing_law lease bound hle).mp fits i below
  exact inExtent_implies_every_byte_within_extent extent lease.range (rebase lease i) within inside

/-- Write exclusivity in extent-checked states: two admitted writes to the same
byte come from the same writer, and that byte lies inside `[0, extent)`. -/
theorem extent_write_exclusivity {extent : Nat} {s : List Lease}
    (reach : ExtentReachable extent s) {a b : Write}
    (same_byte : a.byte = b.byte)
    (first : admitsWrite s a = true) (second : admitsWrite s b = true) :
    a.writer = b.writer ∧ a.byte < extent := by
  exact ⟨no_byte_is_written_by_two_parties (extent_reachable_implies_reachable reach)
    same_byte first second, admitted_write_within_extent reach first⟩

/-! ## 4. Task-record `bytes` field refusal (`W48-QR-TASK-RECORD-CAPTURES`) -/

/-- Record field shapes considered on the task route (`source_tasks/records.rs`). -/
inductive TaskRecordFieldKind where
  | scalar
  | ownedBuffer
  | nestedRecord
  | bytes
  deriving DecidableEq, Repr

/-- Whether a record field kind is admitted in a task module: `bytes` (the
buffer route's byte-extent buffer) crosses no spawn and refuses (`Q500`,
naming `WRITE-LEND-TASKS-EXTENT`). -/
def admitsTaskRecordField : TaskRecordFieldKind → Bool
  | .scalar => true
  | .ownedBuffer => true
  | .nestedRecord => true
  | .bytes => false

theorem bytes_field_refused_in_task_record :
    admitsTaskRecordField .bytes = false := rfl

theorem owned_buffer_field_admitted_in_task_record :
    admitsTaskRecordField .ownedBuffer = true := rfl

/-! ## 5. Concrete `[0, 4)` split witnesses and non-vacuity contrast -/

/-- Positive control: `[0, 2)` and `[2, 4)` are disjoint. -/
theorem split_halves_disjoint :
    overlaps ⟨0, 2⟩ ⟨2, 4⟩ = false := by
  decide

/-- Positive control: both `[0, 2)` and `[2, 4)` lie inside `[0, 4)`. -/
theorem split_halves_in_buffer_extent :
    inBufferExtent ⟨0, 2⟩ = true ∧ inBufferExtent ⟨2, 4⟩ = true := by
  decide

/-- Positive control: opening `[0, 2)` for worker 1 and `[2, 4)` for worker 2
succeeds and yields an `ExtentReachable 4` ledger state. -/
theorem split_halves_reachable :
    ExtentReachable BUFFER_PAYLOAD_BYTES
      [{ holder := 2, range := ⟨2, 4⟩ }, { holder := 1, range := ⟨0, 2⟩ }] := by
  have step1 : openExtentLease BUFFER_PAYLOAD_BYTES [] 1 ⟨0, 2⟩ =
      some [{ holder := 1, range := ⟨0, 2⟩ }] := by decide
  have step2 : openExtentLease BUFFER_PAYLOAD_BYTES [{ holder := 1, range := ⟨0, 2⟩ }] 2 ⟨2, 4⟩ =
      some [{ holder := 2, range := ⟨2, 4⟩ }, { holder := 1, range := ⟨0, 2⟩ }] := by decide
  exact ExtentReachable.opened (ExtentReachable.opened ExtentReachable.start step1) step2

/-- Non-vacuity contrast: disjoint `[0, 2)` + `[2, 4)` succeeds, while
out-of-extent `[0, 5)`, empty `[2, 2)`, inverted `[3, 1)`, and overlapping
`[1, 3)` against `[0, 2)` are all refused fail-closed. -/
theorem buffer_extent_positive_vs_negative_contrast :
    admitsExtentLease BUFFER_PAYLOAD_BYTES [] ⟨0, 2⟩ = true ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [{ holder := 1, range := ⟨0, 2⟩ }] ⟨2, 4⟩ = true ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [] ⟨0, 5⟩ = false ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [] ⟨4, 5⟩ = false ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [] ⟨2, 2⟩ = false ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [] ⟨3, 1⟩ = false ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [{ holder := 1, range := ⟨0, 2⟩ }] ⟨1, 3⟩ = false ∧
    admitsExtentLease BUFFER_PAYLOAD_BYTES [{ holder := 1, range := ⟨0, 2⟩ }] ⟨0, 2⟩ = false := by
  decide

end QCore.WriteLendTasksExtent
