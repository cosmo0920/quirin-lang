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
# Owner byte-write refusal and whole-payload write boundary (`WRITE-LEND-EXERCISE-OWNER-BYTE-WRITE`)

Lean 4 boundary proof for card `WRITE-LEND-EXERCISE-OWNER-BYTE-WRITE`,
mirroring:
- `crates/qcore-frontend/src/source_tasks.rs` (`lease_byte_write`,
  `qcore_buffer_write`, `field_buffer_access`),
- `crates/qcore-core/src/task_execution.rs` (`TaskInstructionKind::WriteBuffer`,
  `TaskInstructionKind::WriteBufferByte`, `ByteAuthority`), and
- `crates/qcore-core/src/scoped_tasks.rs` (`TaskLedger::use_resource`,
  `TaskLedger::outstanding`, `ResourceState::WriteLeased`,
  `ResourceState::Loaned`).

This module formalizes four properties:

1. **No unmodeled owner byte write.** The owner's only write footprint is the
   whole payload (`WriteKind.wholePayload`). An owner byte write
   (`WriteKind.byteAt i`) is always refused fail-closed with
   `.refusedOwnerByteWrite` — whether a write lease is live, a read share is
   live, the byte lies outside every live lease, or the owner holds exclusive
   custody after join.
2. **Whole-payload conflict with any active lease or read share.** Because the
   owner's only write footprint is the whole payload `[0, extent)`, it overlaps
   every nonempty lease inside `[0, extent)` (`whole_payload_overlaps_every_nonempty_lease`).
   Accordingly, an owner whole-payload write is refused fail-closed while any
   write lease or read share remains outstanding, including after a partial
   join that leaves a sibling holder live.
3. **Worker authority boundaries.** A read share never admits any write
   (whole-payload or byte-wise), and a range write lease admits only in-bounds
   relative byte writes (`i < r.high - r.low`), never a whole-payload write.
4. **Post-join whole-payload write admission.** Once every active write lease
   or read share has been reclaimed at join, custody returns to `.exclusive`
   and the owner's whole-payload write is admitted.
-/

namespace QCore.WriteLendOwnerByteWrite

open QCore.SlicePermissions
open QCore.WriteLendTasks
open QCore.WriteLendTasksExercise

/-- Authority held by the party attempting a buffer write, mirroring
    `qcore_core::task_execution::ByteAuthority`. -/
inductive PartyAuthority where
  | owner
  | lease (holder : Nat) (range : Range)
  | readShare (holder : Nat) (share : Nat)
  deriving DecidableEq, Repr

/-- Write operation footprint: whole-payload (`TaskInstructionKind::WriteBuffer`)
    or single-byte (`TaskInstructionKind::WriteBufferByte`). -/
inductive WriteKind where
  | wholePayload
  | byteAt (index : Nat)
  deriving DecidableEq, Repr

/-- Custody state of an owned buffer in the scoped-task ledger, mirroring
    `ResourceState::Live`, `ResourceState::WriteLeased`, and
    `ResourceState::Loaned`. -/
inductive ResourceCustody where
  | exclusive
  | writeLeased (leases : List Lease)
  | readShared (shares : List (Nat × Nat))
  deriving DecidableEq, Repr

/-- Outcome of checking a write operation against custody and authority. -/
inductive WriteDecision where
  | admitted
  | refusedOwnerByteWrite
  | refusedReadShareNoWrite
  | refusedLeaseWholeWrite
  | refusedLeaseByteOutOfRange
  | refusedLeaseOutstanding
  | refusedShareOutstanding
  deriving DecidableEq, Repr

/-- Decide whether `auth` may perform `op` under `custody`. -/
def decideWrite (custody : ResourceCustody) (auth : PartyAuthority) (op : WriteKind) :
    WriteDecision :=
  match auth, op with
  | .owner, .byteAt _ => .refusedOwnerByteWrite
  | .owner, .wholePayload =>
      match custody with
      | .exclusive => .admitted
      | .writeLeased leases =>
          if leases.isEmpty then .admitted else .refusedLeaseOutstanding
      | .readShared shares =>
          if shares.isEmpty then .admitted else .refusedShareOutstanding
  | .lease _ _, .wholePayload => .refusedLeaseWholeWrite
  | .lease holder r, .byteAt i =>
      if admitsIndex { holder := holder, range := r } i then
        .admitted
      else
        .refusedLeaseByteOutOfRange
  | .readShare _ _, _ => .refusedReadShareNoWrite

/-- Reclaim a worker's range write lease at join (`TaskLedger::reclaim_lease`). -/
def reclaimLease (custody : ResourceCustody) (holder : Nat) : ResourceCustody :=
  match custody with
  | .writeLeased leases =>
      let remaining := closeLease leases holder
      if remaining.isEmpty then .exclusive else .writeLeased remaining
  | other => other

/-- Reclaim a worker's fractional read share at join (`TaskLedger::reclaim_share`). -/
def reclaimShare (custody : ResourceCustody) (holder : Nat) : ResourceCustody :=
  match custody with
  | .readShared shares =>
      let remaining := shares.filter (fun entry => !(entry.1 == holder))
      if remaining.isEmpty then .exclusive else .readShared remaining
  | other => other

/-! ## 1. No unmodeled owner byte write -/

/-- An owner byte write is always refused fail-closed, regardless of custody
    state or byte index. -/
theorem owner_byte_write_always_refused (custody : ResourceCustody) (i : Nat) :
    decideWrite custody .owner (.byteAt i) = .refusedOwnerByteWrite := rfl

/-- Even when byte `i` lies strictly outside an active write lease, an owner
    byte write is still refused fail-closed: there is no unmodeled per-byte
    owner exclusion bypass. -/
theorem owner_byte_write_refused_even_outside_live_lease (lease : Lease) (i : Nat)
    (_outside : lease.range.contains i = false) :
    decideWrite (.writeLeased [lease]) .owner (.byteAt i) = .refusedOwnerByteWrite := rfl

/-- Even while a read share is active, an owner byte write is refused
    fail-closed. -/
theorem owner_byte_write_refused_while_share_active (holder share i : Nat) :
    decideWrite (.readShared [(holder, share)]) .owner (.byteAt i) = .refusedOwnerByteWrite := rfl

/-- Even under exclusive custody (e.g., after every worker has joined), an
    owner byte write remains refused fail-closed. -/
theorem owner_byte_write_refused_even_when_exclusive (i : Nat) :
    decideWrite .exclusive .owner (.byteAt i) = .refusedOwnerByteWrite := rfl

/-- The owner's only admitted write footprint is the whole payload. -/
theorem owner_only_admitted_write_is_whole_payload {custody : ResourceCustody} {op : WriteKind}
    (admitted : decideWrite custody .owner op = .admitted) :
    op = .wholePayload := by
  cases op with
  | wholePayload => rfl
  | byteAt _ => simp [decideWrite] at admitted

/-! ## 2. Whole-payload conflict with active leases and read shares -/

/-- The owner's whole-payload footprint `[0, extent)` overlaps every nonempty
    lease contained within `[0, extent)` — the geometric reason any active
    lease suspends the owner's whole-payload write. -/
theorem whole_payload_overlaps_every_nonempty_lease (r : Range) (extent : Nat)
    (nonempty : r.low < r.high) (inBounds : r.high ≤ extent) :
    overlaps { low := 0, high := extent } r = true := by
  unfold overlaps
  simp only [decide_eq_true_eq]
  omega

/-- While any write lease is outstanding, an owner whole-payload write is
    refused fail-closed with `.refusedLeaseOutstanding`. -/
theorem owner_whole_write_refused_while_lease_active (leases : List Lease)
    (outstanding : leases ≠ []) :
    decideWrite (.writeLeased leases) .owner .wholePayload = .refusedLeaseOutstanding := by
  cases leases with
  | nil => exact absurd rfl outstanding
  | cons _ _ => rfl

/-- While any read share is outstanding, an owner whole-payload write is
    refused fail-closed with `.refusedShareOutstanding`. -/
theorem owner_whole_write_refused_while_share_active (shares : List (Nat × Nat))
    (outstanding : shares ≠ []) :
    decideWrite (.readShared shares) .owner .wholePayload = .refusedShareOutstanding := by
  cases shares with
  | nil => exact absurd rfl outstanding
  | cons _ _ => rfl

/-- Joining only one of two distinct lease holders leaves the sibling's lease
    live, so the owner's whole-payload write remains refused. -/
theorem owner_whole_write_refused_after_partial_lease_join (l1 l2 : Lease)
    (distinct : l2.holder ≠ l1.holder) :
    decideWrite (reclaimLease (.writeLeased [l1, l2]) l1.holder) .owner .wholePayload =
      .refusedLeaseOutstanding := by
  have hneq : (l2.holder == l1.holder) = false := beq_false_of_ne distinct
  simp [reclaimLease, closeLease, decideWrite, hneq]

/-- Joining only one of two distinct read-share holders leaves the sibling's
    share live, so the owner's whole-payload write remains refused. -/
theorem owner_whole_write_refused_after_partial_share_join (h1 s1 h2 s2 : Nat)
    (distinct : h2 ≠ h1) :
    decideWrite (reclaimShare (.readShared [(h1, s1), (h2, s2)]) h1) .owner .wholePayload =
      .refusedShareOutstanding := by
  have hneq : (h2 == h1) = false := beq_false_of_ne distinct
  simp [reclaimShare, decideWrite, hneq]

/-- Under `.writeLeased leases`, owner whole-payload write admission agrees
    exactly with `QCore.WriteLendTasks.ownerMayWrite`. -/
theorem owner_whole_write_matches_write_lend_tasks_suspension (leases : List Lease) :
    decideWrite (.writeLeased leases) .owner .wholePayload = .admitted ↔
      ownerMayWrite leases = true := by
  cases leases with
  | nil => simp [decideWrite, ownerMayWrite]
  | cons _ _ => simp [decideWrite, ownerMayWrite]

/-! ## 3. Worker authority boundaries (read share and lease holder) -/

/-- A read share grants no write authority of any kind, whole-payload or
    byte-wise. -/
theorem read_share_never_admits_write (custody : ResourceCustody) (holder share : Nat)
    (op : WriteKind) :
    decideWrite custody (.readShare holder share) op = .refusedReadShareNoWrite := rfl

/-- A range write lease holder cannot perform a whole-payload write. -/
theorem lease_holder_whole_write_refused (custody : ResourceCustody) (holder : Nat) (r : Range) :
    decideWrite custody (.lease holder r) .wholePayload = .refusedLeaseWholeWrite := rfl

/-- A range write lease holder's byte write at relative index `i` is admitted
    iff `i` lies below the lease's extent `r.high - r.low`. -/
theorem lease_holder_byte_write_admitted_iff_below_extent (custody : ResourceCustody)
    (holder : Nat) (r : Range) (i : Nat) (nonempty : r.low ≤ r.high) :
    decideWrite custody (.lease holder r) (.byteAt i) = .admitted ↔ i < r.high - r.low := by
  have h := admits_index_iff_below_extent { holder := holder, range := r } i nonempty
  unfold decideWrite
  cases hIdx : admitsIndex { holder := holder, range := r } i
  · simp [hIdx] at h ⊢
    omega
  · simp [hIdx] at h ⊢
    exact h

/-! ## 4. Post-join owner whole-payload write admission (positive controls) -/

/-- Under exclusive custody, an owner whole-payload write is admitted. -/
theorem owner_whole_write_admitted_when_exclusive :
    decideWrite .exclusive .owner .wholePayload = .admitted := rfl

/-- After joining the sole lease holder, custody returns to `.exclusive` and
    the owner's whole-payload write is admitted. -/
theorem owner_whole_write_admitted_after_sole_lease_join (lease : Lease) :
    reclaimLease (.writeLeased [lease]) lease.holder = .exclusive ∧
    decideWrite (reclaimLease (.writeLeased [lease]) lease.holder) .owner .wholePayload =
      .admitted := by
  simp [reclaimLease, closeLease, decideWrite]

/-- After joining both lease holders, custody returns to `.exclusive` and the
    owner's whole-payload write is admitted. -/
theorem owner_whole_write_admitted_after_both_leases_join (l1 l2 : Lease)
    (distinct : l2.holder ≠ l1.holder) :
    let after1 := reclaimLease (.writeLeased [l1, l2]) l1.holder
    let after2 := reclaimLease after1 l2.holder
    after2 = .exclusive ∧ decideWrite after2 .owner .wholePayload = .admitted := by
  have hneq : (l2.holder == l1.holder) = false := beq_false_of_ne distinct
  simp [reclaimLease, closeLease, decideWrite, hneq]

/-- After joining the sole read-share holder, custody returns to `.exclusive`
    and the owner's whole-payload write is admitted. -/
theorem owner_whole_write_admitted_after_sole_share_join (holder share : Nat) :
    reclaimShare (.readShared [(holder, share)]) holder = .exclusive ∧
    decideWrite (reclaimShare (.readShared [(holder, share)]) holder) .owner .wholePayload =
      .admitted := by
  simp [reclaimShare, decideWrite]

/-- After joining both read-share holders, custody returns to `.exclusive` and
    the owner's whole-payload write is admitted. -/
theorem owner_whole_write_admitted_after_both_shares_join (h1 s1 h2 s2 : Nat)
    (distinct : h2 ≠ h1) :
    let after1 := reclaimShare (.readShared [(h1, s1), (h2, s2)]) h1
    let after2 := reclaimShare after1 h2
    after2 = .exclusive ∧ decideWrite after2 .owner .wholePayload = .admitted := by
  have hneq : (h2 == h1) = false := beq_false_of_ne distinct
  simp [reclaimShare, decideWrite, hneq]

end QCore.WriteLendOwnerByteWrite
