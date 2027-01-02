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
# Read-share whole-payload-only boundary (`WRITE-LEND-EXERCISE-LOAN-BYTE-READ`)

Lean 4 boundary proof for card `WRITE-LEND-EXERCISE-LOAN-BYTE-READ`:
a counted read share (`borrow<Buffer>`, IR `ScalarType::ReadLoan`,
`ByteAuthority::Loan`) admits **only** the whole-payload read (`ReadBuffer`)
and refuses every byte-view operation (`ReadBufferByte`, `WriteBufferByte`)
and every write operation (`WriteBuffer`, `WriteBufferByte`) fail-closed.

Mirrors the three-layer enforcement in:
- `crates/qcore-frontend/src/source_tasks.rs` (`qcore_buffer_read`,
  `byte_read`, `qcore_buffer_write`, `lease_byte_write`),
- `crates/qcore-core/src/task_execution.rs` (`ReadBuffer`, `WriteBuffer`,
  `ReadBufferByte`, `WriteBufferByte`, `State::readable`, `State::buffer`,
  `State::authority`), and
- `crates/qcore-core/src/task_execution/reference.rs` (reference executor).

Why this refusal is kept fail-closed:
a read share is a *counted* share of the whole payload (`QCore.ReadShare`),
whereas a byte view operates on a *range* (`QCore.WriteLendTasksExercise`).
Giving a read share a byte view would require a cross-model rule relating
counted shares to byte ranges that no model in the tree states; the
whole-payload read a share already admits is strictly more information than
any single byte of it.
-/

namespace QCore.WriteLendLoanByteRead

open QCore.SlicePermissions
open QCore.WriteLendTasks
open QCore.WriteLendTasksExercise

/-- Buffer authority carried by a slot, mirroring `ByteAuthority` in
    `crates/qcore-core/src/task_execution.rs`. -/
inductive Authority where
  | owner
  | lease (l : Lease)
  | loan
  deriving DecidableEq, Repr

/-- Buffer operations over a payload slot, mirroring `TaskInstructionKind`'s
    `ReadBuffer`, `WriteBuffer`, `ReadBufferByte`, and `WriteBufferByte`. -/
inductive BufferOp where
  | readWhole
  | writeWhole
  | readByte (index : Nat)
  | writeByte (index : Nat)
  deriving DecidableEq, Repr

/-- Whether an operation is a byte-view operation (`ReadBufferByte` or
    `WriteBufferByte`). -/
def isByteOp : BufferOp → Bool
  | .readWhole => false
  | .writeWhole => false
  | .readByte _ => true
  | .writeByte _ => true

/-- Whether an operation mutates the payload (`WriteBuffer` or
    `WriteBufferByte`). -/
def isWriteOp : BufferOp → Bool
  | .readWhole => false
  | .writeWhole => true
  | .readByte _ => false
  | .writeByte _ => true

/-- Ledger and payload context at the point of a buffer operation. -/
structure AccessContext where
  /-- Payload byte extent (e.g. `4` for `i32`). -/
  payloadExtent : Nat
  /-- Whether any range write lease is currently outstanding on this buffer. -/
  hasOutstandingLease : Bool
  /-- Whether any counted read share is currently outstanding on this buffer. -/
  hasOutstandingLoan : Bool
  /-- Whether the payload is `bool` (whose byte view is read-only). -/
  isBoolPayload : Bool := false
  deriving DecidableEq, Repr

/-- Fail-closed decision for a buffer operation under an authority. -/
inductive AccessDecision where
  | admitted
  | refusedLoanByteRead
  | refusedLoanWrite
  | refusedOwnerByteWrite
  | refusedOwnerSuspendedByLease
  | refusedOwnerWriteWhileLoaned
  | refusedLeaseWholePayload
  | refusedIndexOutOfBounds
  | refusedBoolByteWrite
  deriving DecidableEq, Repr

/-- Decide whether `op` is admitted through `auth` in context `ctx`.
    Mirrors `check_function` in `crates/qcore-core/src/task_execution.rs`. -/
def decideAccess (auth : Authority) (ctx : AccessContext) (op : BufferOp) : AccessDecision :=
  match auth, op with
  | .loan, .readWhole => .admitted
  | .loan, .writeWhole => .refusedLoanWrite
  | .loan, .readByte _ => .refusedLoanByteRead
  | .loan, .writeByte _ => .refusedLoanWrite
  | .owner, .readWhole =>
      if ctx.hasOutstandingLease then .refusedOwnerSuspendedByLease
      else .admitted
  | .owner, .writeWhole =>
      if ctx.hasOutstandingLease then .refusedOwnerSuspendedByLease
      else if ctx.hasOutstandingLoan then .refusedOwnerWriteWhileLoaned
      else .admitted
  | .owner, .readByte i =>
      if ctx.hasOutstandingLease then .refusedOwnerSuspendedByLease
      else if i < ctx.payloadExtent then .admitted
      else .refusedIndexOutOfBounds
  | .owner, .writeByte _ => .refusedOwnerByteWrite
  | .lease _, .readWhole => .refusedLeaseWholePayload
  | .lease _, .writeWhole => .refusedLeaseWholePayload
  | .lease l, .readByte i =>
      if admitsIndex l i then .admitted
      else .refusedIndexOutOfBounds
  | .lease l, .writeByte i =>
      if ctx.isBoolPayload then .refusedBoolByteWrite
      else if admitsIndex l i then .admitted
      else .refusedIndexOutOfBounds

/-- Boolean admission predicate for `decideAccess`. -/
def admitsAccess (auth : Authority) (ctx : AccessContext) (op : BufferOp) : Bool :=
  decide (decideAccess auth ctx op = .admitted)

/-! ## 1. Read-share (`loan`) boundary theorems -/

/-- A read share always admits the whole-payload read. -/
theorem loan_admits_whole_payload_read (ctx : AccessContext) :
    decideAccess .loan ctx .readWhole = .admitted := rfl

/-- A read share refuses every byte-level read fail-closed, for every index
    and every payload/ledger context (`WRITE-LEND-EXERCISE-LOAN-BYTE-READ`). -/
theorem loan_refuses_byte_read (ctx : AccessContext) (i : Nat) :
    decideAccess .loan ctx (.readByte i) = .refusedLoanByteRead := rfl

/-- A read share refuses every byte-level write fail-closed. -/
theorem loan_refuses_byte_write (ctx : AccessContext) (i : Nat) :
    decideAccess .loan ctx (.writeByte i) = .refusedLoanWrite := rfl

/-- A read share refuses whole-payload writes fail-closed. -/
theorem loan_refuses_whole_payload_write (ctx : AccessContext) :
    decideAccess .loan ctx .writeWhole = .refusedLoanWrite := rfl

/-- **Exact characterization of read-share authority.** A read share admits an
    operation if and only if that operation is the whole-payload read. -/
theorem loan_admits_iff_whole_payload_read (ctx : AccessContext) (op : BufferOp) :
    admitsAccess .loan ctx op = true ↔ op = .readWhole := by
  cases op with
  | readWhole => simp [admitsAccess, decideAccess]
  | writeWhole => simp [admitsAccess, decideAccess]
  | readByte i => simp [admitsAccess, decideAccess]
  | writeByte i => simp [admitsAccess, decideAccess]

/-- No byte-view operation (read or write) is ever admitted through a read
    share. -/
theorem loan_admits_no_byte_view (ctx : AccessContext) (op : BufferOp)
    (hByte : isByteOp op = true) :
    admitsAccess .loan ctx op = false := by
  cases op with
  | readWhole => simp [isByteOp] at hByte
  | writeWhole => simp [isByteOp] at hByte
  | readByte i => simp [admitsAccess, decideAccess]
  | writeByte i => simp [admitsAccess, decideAccess]

/-- No write operation (whole-payload or byte-level) is ever admitted through
    a read share. -/
theorem loan_admits_no_write (ctx : AccessContext) (op : BufferOp)
    (hWrite : isWriteOp op = true) :
    admitsAccess .loan ctx op = false := by
  cases op with
  | readWhole => simp [isWriteOp] at hWrite
  | writeWhole => simp [admitsAccess, decideAccess]
  | readByte i => simp [isWriteOp] at hWrite
  | writeByte i => simp [admitsAccess, decideAccess]

/-- Read-share byte-read refusal is distinct from read-share write refusal,
    matching the two distinct IR diagnostics in `task_execution.rs`. -/
theorem loan_byte_read_and_write_refusals_distinct (ctx : AccessContext) (i : Nat) :
    decideAccess .loan ctx (.readByte i) ≠ decideAccess .loan ctx (.writeByte i) := by
  simp [decideAccess]

/-! ## 2. Non-vacuity and authority separation controls -/

/-- Positive control for the owner: an owner with no outstanding lease admits
    a byte read within the payload's extent (absolute index). -/
theorem owner_admits_byte_read_in_extent (ctx : AccessContext) (i : Nat)
    (hNoLease : ctx.hasOutstandingLease = false)
    (hInBounds : i < ctx.payloadExtent) :
    decideAccess .owner ctx (.readByte i) = .admitted := by
  simp [decideAccess, hNoLease, hInBounds]

/-- Owner byte reads share the whole-payload read's lease suspension gate:
    while any lease is outstanding, the owner's byte read is refused. -/
theorem owner_refuses_byte_read_while_lease_out (ctx : AccessContext) (i : Nat)
    (hLease : ctx.hasOutstandingLease = true) :
    decideAccess .owner ctx (.readByte i) = .refusedOwnerSuspendedByLease := by
  simp [decideAccess, hLease]

/-- Owner byte reads at or past the payload extent are refused fail-closed. -/
theorem owner_refuses_byte_read_past_extent (ctx : AccessContext) (i : Nat)
    (hNoLease : ctx.hasOutstandingLease = false)
    (hOut : ctx.payloadExtent ≤ i) :
    decideAccess .owner ctx (.readByte i) = .refusedIndexOutOfBounds := by
  have hNotLt : ¬ (i < ctx.payloadExtent) := Nat.not_lt.mpr hOut
  simp [decideAccess, hNoLease, hNotLt]

/-- Positive control for a write lease: a byte read at relative index `i` is
    admitted iff `i` lies below the lease's extent, via wave 36's rebasing law
    (`QCore.WriteLendTasksExercise.admits_index_iff_below_extent`). -/
theorem lease_admits_byte_read_iff_below_extent (l : Lease) (ctx : AccessContext) (i : Nat)
    (hNonempty : l.range.low ≤ l.range.high) :
    admitsAccess (.lease l) ctx (.readByte i) = true ↔
      i < l.range.high - l.range.low := by
  unfold admitsAccess decideAccess
  rw [← admits_index_iff_below_extent l i hNonempty]
  cases h : admitsIndex l i <;> simp [h]

/-- A write lease admits no whole-payload read or write, separating its
    authority cleanly from both `.owner` and `.loan`. -/
theorem lease_refuses_whole_payload_ops (l : Lease) (ctx : AccessContext) :
    decideAccess (.lease l) ctx .readWhole = .refusedLeaseWholePayload ∧
    decideAccess (.lease l) ctx .writeWhole = .refusedLeaseWholePayload :=
  ⟨rfl, rfl⟩

/-- Concrete regression vectors verified by kernel reduction. -/
theorem concrete_vectors_hold :
    let ctx : AccessContext :=
      { payloadExtent := 4, hasOutstandingLease := false, hasOutstandingLoan := true }
    let l : Lease := { holder := 1, range := { low := 0, high := 2 } }
    decideAccess .loan ctx .readWhole = .admitted ∧
    decideAccess .loan ctx (.readByte 0) = .refusedLoanByteRead ∧
    decideAccess .loan ctx (.writeByte 0) = .refusedLoanWrite ∧
    decideAccess .loan ctx .writeWhole = .refusedLoanWrite ∧
    decideAccess .owner ctx (.readByte 0) = .admitted ∧
    decideAccess .owner ctx (.readByte 4) = .refusedIndexOutOfBounds ∧
    decideAccess (.lease l) ctx (.readByte 1) = .admitted ∧
    decideAccess (.lease l) ctx (.readByte 2) = .refusedIndexOutOfBounds := by
  decide

end QCore.WriteLendLoanByteRead
