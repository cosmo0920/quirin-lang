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

/-! # Card `MUTEX-SHARE-CROSS-ARM-C-REVIVAL`: Arm C protocol-agreement gate

Formalizes the fail-closed protocol-agreement gate in `lower_declared_share`
Arm C (`crates/qcore-frontend/src/source_mutex.rs`) and its counterpart in
`crates/qcore-frontend/src/source_task_mutex.rs`.

## Background

Card `MUTEX-SHARE-CROSS-ARMS` proved that Arm C (`Ok(other)`) is unreachable
today because `admits` constructs `ShareProtocol::CheckedMutex` as a literal on
the `ShareUnderMutex` admitting branch. However, the arm is kept as a
fail-closed backstop because introducing a second mutex-family protocol (such
as `rwLock` or `recursiveMutex`, currently represented refusals under
constraint 27), or restoring a pass-through judgment, turns that literal into a
variable and revives Arm C.

Moreover, `receivedKind` inspects only the `Transfer` constructor
(`.shareUnderMutex _ => .mutexShare`) and never its protocol payload, so a
mismatched protocol passes the received-kind gate and reaches Arm C.

## What this module proves

1. **Exact protocol-agreement gate over the current protocol vocabulary**
   (`armCProtocolGate`):
   * Admits if and only if the result is `some (.shareUnderMutex .checkedMutex)`.
   * Refuses every non-`checkedMutex` protocol (`countedReadShares`,
     `disjointWriteLeases`) and every non-`shareUnderMutex` transfer form
     (`duplicate`, `moveCustody`, `lendShare`, `lendWriteRange`) fail-closed
     via Arm C (`.refusedProtocolMismatch`).
   * Refuses `none` via the judgment arm (`.refusedByJudgment`).
2. **Literal judgment vs. pass-through judgment**:
   * Under the literal `admitsCaptureMutex`, Arm C is never triggered for any
     kind in `allKinds`; among `fedKinds`, admission holds iff the kind is
     `protectedResource`.
   * Under the pre-card pass-through judgment (`admitsPassThrough`), an
     `ownedBuffer` is admitted with `countedReadShares`, passes `receivedKind`
     as `mutexShare`, and is caught fail-closed by Arm C.
3. **Revival under an extended mutex-family protocol vocabulary**
   (`ExtendedProtocol` adding `rwLock` and `recursiveMutex`):
   * `extendedArmCGate` admits if and only if the transfer is
     `some (.shareUnderMutex .checkedMutex)`.
   * Every non-`checkedMutex` protocol (`countedReadShares`,
     `disjointWriteLeases`, `rwLock`, `recursiveMutex`) passes
     `extendedReceivedKind` as `.mutexShare` and is refused fail-closed by
     Arm C (`.refusedProtocolMismatch`), never admitted.
   * No non-`checkedMutex` protocol can ever yield `.admitted`. -/

namespace QCore.MutexShareCrossArmCRevival

/-! ### 1. Closed vocabularies mirroring `qcore_core::transfer` -/

/-- Current sharing protocols in `qcore_core::transfer::ShareProtocol`. -/
inductive ShareProtocol where
  | countedReadShares
  | checkedMutex
  | disjointWriteLeases
  deriving DecidableEq, Repr

/-- Every constructor of `ShareProtocol`. -/
def allProtocols : List ShareProtocol :=
  [.countedReadShares, .checkedMutex, .disjointWriteLeases]

/-- Completeness of `allProtocols`. -/
theorem protocolInventoryIsComplete (p : ShareProtocol) : p ∈ allProtocols := by
  cases p <;> decide

/-- Boundary kinds relevant to `lower_declared_share` and mutex crossings. -/
inductive BoundaryKind where
  | scalar
  | ownedBuffer
  | protectedResource
  | mutexShare
  | mutexGeneration
  | readLoan
  | writeLease
  | stackLocal
  | rawPointer
  | unmodeled
  deriving DecidableEq, Repr

/-- Every constructor of `BoundaryKind`. -/
def allKinds : List BoundaryKind :=
  [ .scalar, .ownedBuffer, .protectedResource, .mutexShare, .mutexGeneration,
    .readLoan, .writeLease, .stackLocal, .rawPointer, .unmodeled ]

/-- Completeness of `allKinds`. -/
theorem kindInventoryIsComplete (k : BoundaryKind) : k ∈ allKinds := by
  cases k <;> decide

/-- The three kinds `lower_declared_share` classifies a payload name into. -/
def fedKinds : List BoundaryKind :=
  [.protectedResource, .mutexGeneration, .unmodeled]

/-- Admitted transfers mirroring `qcore_core::transfer::AdmittedTransfer`. -/
inductive AdmittedTransfer where
  | duplicate
  | moveCustody
  | lendShare (protocol : ShareProtocol)
  | lendWriteRange (protocol : ShareProtocol)
  | shareUnderMutex (protocol : ShareProtocol)
  deriving DecidableEq, Repr

/-- Received kind delivered by an admitted transfer (mirrors `received_kind`
in `crates/qcore-core/src/transfer.rs`): inspects only the transfer
constructor, never the protocol payload. -/
def receivedKind : AdmittedTransfer → BoundaryKind
  | .duplicate => .scalar
  | .moveCustody => .ownedBuffer
  | .lendShare _ => .readLoan
  | .lendWriteRange _ => .writeLease
  | .shareUnderMutex _ => .mutexShare

/-- Current literal-protocol mutex capture judgment: constructs
`ShareProtocol::CheckedMutex` as a literal for `protectedResource` and
`ownedBuffer`, and refuses every other kind. -/
def admitsCaptureMutex (k : BoundaryKind) : Option AdmittedTransfer :=
  match k with
  | .protectedResource | .ownedBuffer => some (.shareUnderMutex .checkedMutex)
  | _ => none

/-- Pre-card pass-through judgment: passes through the kind's read-sharing
protocol without checking that it is `checkedMutex`. -/
def admitsPassThrough (k : BoundaryKind) : Option AdmittedTransfer :=
  match k with
  | .protectedResource => some (.shareUnderMutex .checkedMutex)
  | .ownedBuffer | .stackLocal => some (.shareUnderMutex .countedReadShares)
  | _ => none

/-! ### 2. Arm C protocol-agreement gate over the current vocabulary -/

/-- Outcome of the three-arm `match` in `lower_declared_share`
(`crates/qcore-frontend/src/source_mutex.rs`). -/
inductive ArmCOutcome where
  /-- `Ok(AdmittedTransfer::ShareUnderMutex(ShareProtocol::CheckedMutex))` -/
  | admitted
  /-- Arm C: `Ok(other)` — protocol or transfer-form mismatch, refused fail-closed. -/
  | refusedProtocolMismatch
  /-- `Err(refusal)` — refused by the transferability judgment itself. -/
  | refusedByJudgment
  deriving DecidableEq, Repr

/-- Exact model of the three-arm `match` in `lower_declared_share`. -/
def armCProtocolGate : Option AdmittedTransfer → ArmCOutcome
  | some (.shareUnderMutex .checkedMutex) => .admitted
  | some _ => .refusedProtocolMismatch
  | none => .refusedByJudgment

/-- Admission iff the transfer is `some (.shareUnderMutex .checkedMutex)`. -/
theorem armCProtocolGate_admitted_iff (res : Option AdmittedTransfer) :
    armCProtocolGate res = .admitted ↔ res = some (.shareUnderMutex .checkedMutex) := by
  cases res with
  | none => simp [armCProtocolGate]
  | some t =>
    cases t with
    | duplicate => simp [armCProtocolGate]
    | moveCustody => simp [armCProtocolGate]
    | lendShare p => simp [armCProtocolGate]
    | lendWriteRange p => simp [armCProtocolGate]
    | shareUnderMutex p =>
      cases p <;> simp [armCProtocolGate]

/-- Any non-`checkedMutex` protocol carried by `.shareUnderMutex` is refused
fail-closed by Arm C. -/
theorem armCProtocolGate_refuses_non_checked_mutex_protocol (p : ShareProtocol)
    (hp : p ≠ .checkedMutex) :
    armCProtocolGate (some (.shareUnderMutex p)) = .refusedProtocolMismatch := by
  cases p with
  | countedReadShares => rfl
  | checkedMutex => exact absurd rfl hp
  | disjointWriteLeases => rfl

/-- Any non-`shareUnderMutex` transfer form is refused fail-closed by Arm C. -/
theorem armCProtocolGate_refuses_non_mutex_transfers (p : ShareProtocol) :
    armCProtocolGate (some .duplicate) = .refusedProtocolMismatch ∧
    armCProtocolGate (some .moveCustody) = .refusedProtocolMismatch ∧
    armCProtocolGate (some (.lendShare p)) = .refusedProtocolMismatch ∧
    armCProtocolGate (some (.lendWriteRange p)) = .refusedProtocolMismatch :=
  ⟨rfl, rfl, rfl, rfl⟩

/-- Judgment refusal (`none`) maps to `.refusedByJudgment`, never admitted. -/
theorem armCProtocolGate_refuses_none :
    armCProtocolGate none = .refusedByJudgment :=
  rfl

/-- Under the current literal judgment, Arm C is never triggered for any kind
in `allKinds`. -/
theorem currentJudgment_never_hits_armC :
    ∀ k ∈ allKinds,
      armCProtocolGate (admitsCaptureMutex k) ≠ .refusedProtocolMismatch := by
  decide

/-- Under the current literal judgment, `armCProtocolGate` admits a kind in
`allKinds` iff it is `.protectedResource` or `.ownedBuffer`. -/
theorem currentJudgment_admits_iff_protected_or_buffer :
    ∀ k ∈ allKinds,
      armCProtocolGate (admitsCaptureMutex k) = .admitted ↔
        (k = .protectedResource ∨ k = .ownedBuffer) := by
  decide

/-- Over the kinds `lower_declared_share` feeds (`fedKinds`), the gate admits
iff the kind is `.protectedResource`. -/
theorem currentJudgment_fedKinds_admits_iff_protected :
    ∀ k ∈ fedKinds,
      armCProtocolGate (admitsCaptureMutex k) = .admitted ↔
        k = .protectedResource := by
  decide

/-- Under the pass-through judgment, `ownedBuffer` carries `countedReadShares`,
passes `receivedKind` as `.mutexShare`, and is caught fail-closed by Arm C. -/
theorem passThrough_reaches_armC_for_ownedBuffer :
    admitsPassThrough .ownedBuffer = some (.shareUnderMutex .countedReadShares) ∧
    receivedKind (.shareUnderMutex .countedReadShares) = .mutexShare ∧
    armCProtocolGate (admitsPassThrough .ownedBuffer) = .refusedProtocolMismatch :=
  ⟨rfl, rfl, rfl⟩

/-! ### 3. Revival condition: extended mutex-family protocol vocabulary -/

/-- Extended sharing protocol vocabulary modelling the revival condition of
card `MUTEX-SHARE-CROSS-ARM-C-REVIVAL`: adding a second mutex-family protocol
(`rwLock` or `recursiveMutex`, currently represented refusals under constraint
27) turns `ShareUnderMutex`'s protocol payload from a literal into a variable. -/
inductive ExtendedProtocol where
  | countedReadShares
  | checkedMutex
  | disjointWriteLeases
  | rwLock
  | recursiveMutex
  deriving DecidableEq, Repr

/-- Every constructor of `ExtendedProtocol`. -/
def allExtendedProtocols : List ExtendedProtocol :=
  [.countedReadShares, .checkedMutex, .disjointWriteLeases, .rwLock, .recursiveMutex]

/-- Completeness of `allExtendedProtocols`. -/
theorem extendedProtocolInventoryIsComplete (p : ExtendedProtocol) :
    p ∈ allExtendedProtocols := by
  cases p <;> decide

/-- Admitted transfers over `ExtendedProtocol`. -/
inductive ExtendedTransfer where
  | duplicate
  | moveCustody
  | lendShare (protocol : ExtendedProtocol)
  | lendWriteRange (protocol : ExtendedProtocol)
  | shareUnderMutex (protocol : ExtendedProtocol)
  deriving DecidableEq, Repr

/-- Arm C's protocol-agreement gate over `ExtendedTransfer`: admits ONLY
`some (.shareUnderMutex .checkedMutex)`, and refuses every other `some _`
fail-closed via Arm C (`.refusedProtocolMismatch`). -/
def extendedArmCGate : Option ExtendedTransfer → ArmCOutcome
  | some (.shareUnderMutex .checkedMutex) => .admitted
  | some _ => .refusedProtocolMismatch
  | none => .refusedByJudgment

/-- Received-kind projection over `ExtendedTransfer`, mirroring `receivedKind`:
inspects only the `ExtendedTransfer` constructor and ignores the protocol
payload. -/
def extendedReceivedKind : ExtendedTransfer → BoundaryKind
  | .duplicate => .scalar
  | .moveCustody => .ownedBuffer
  | .lendShare _ => .readLoan
  | .lendWriteRange _ => .writeLease
  | .shareUnderMutex _ => .mutexShare

/-- **Main soundness theorem for Arm C revival**: `extendedArmCGate` admits if
and only if the transfer is `some (.shareUnderMutex .checkedMutex)`. -/
theorem extendedArmCGate_admitted_iff (res : Option ExtendedTransfer) :
    extendedArmCGate res = .admitted ↔ res = some (.shareUnderMutex .checkedMutex) := by
  cases res with
  | none => simp [extendedArmCGate]
  | some t =>
    cases t with
    | duplicate => simp [extendedArmCGate]
    | moveCustody => simp [extendedArmCGate]
    | lendShare p => simp [extendedArmCGate]
    | lendWriteRange p => simp [extendedArmCGate]
    | shareUnderMutex p =>
      cases p <;> simp [extendedArmCGate]

/-- Any `ExtendedProtocol` other than `.checkedMutex` is refused fail-closed by
Arm C (`.refusedProtocolMismatch`), never admitted. -/
theorem extendedArmCGate_refuses_non_checked_mutex (p : ExtendedProtocol)
    (hp : p ≠ .checkedMutex) :
    extendedArmCGate (some (.shareUnderMutex p)) = .refusedProtocolMismatch := by
  cases p with
  | countedReadShares => rfl
  | checkedMutex => exact absurd rfl hp
  | disjointWriteLeases => rfl
  | rwLock => rfl
  | recursiveMutex => rfl

/-- If `extendedArmCGate` admits a `.shareUnderMutex p` transfer, then `p` MUST
be `.checkedMutex`. -/
theorem extendedArmCGate_admits_only_checked_mutex (p : ExtendedProtocol)
    (h : extendedArmCGate (some (.shareUnderMutex p)) = .admitted) :
    p = .checkedMutex := by
  rw [extendedArmCGate_admitted_iff] at h
  cases h
  rfl

/-- Positive control: `.checkedMutex` is admitted by `extendedArmCGate`. -/
theorem extendedArmCGate_positive_checked_mutex :
    extendedArmCGate (some (.shareUnderMutex .checkedMutex)) = .admitted :=
  rfl

/-- `extendedReceivedKind` maps EVERY `.shareUnderMutex p` to `.mutexShare`,
proving that the received-kind gate cannot distinguish `.checkedMutex` from any
mismatched or newly introduced mutex-family protocol. -/
theorem receivedKind_does_not_intercept_mismatched_protocol (p : ExtendedProtocol) :
    extendedReceivedKind (.shareUnderMutex p) = .mutexShare :=
  rfl

/-- All non-`checkedMutex` protocols in `allExtendedProtocols` pass
`extendedReceivedKind` as `.mutexShare` and are caught fail-closed by Arm C. -/
theorem armC_catches_all_non_checked_mutex_protocols :
    ∀ p ∈ allExtendedProtocols,
      p ≠ .checkedMutex →
        extendedReceivedKind (.shareUnderMutex p) = .mutexShare ∧
        extendedArmCGate (some (.shareUnderMutex p)) = .refusedProtocolMismatch := by
  decide

/-- Concrete revival witness for `rwLock`: passes `extendedReceivedKind` as
`.mutexShare` and is refused fail-closed by Arm C. -/
theorem armC_revival_witness_rwLock :
    extendedReceivedKind (.shareUnderMutex .rwLock) = .mutexShare ∧
    extendedArmCGate (some (.shareUnderMutex .rwLock)) = .refusedProtocolMismatch :=
  ⟨rfl, rfl⟩

/-- Concrete revival witness for `recursiveMutex`: passes
`extendedReceivedKind` as `.mutexShare` and is refused fail-closed by Arm C. -/
theorem armC_revival_witness_recursiveMutex :
    extendedReceivedKind (.shareUnderMutex .recursiveMutex) = .mutexShare ∧
    extendedArmCGate (some (.shareUnderMutex .recursiveMutex)) = .refusedProtocolMismatch :=
  ⟨rfl, rfl⟩

end QCore.MutexShareCrossArmCRevival
