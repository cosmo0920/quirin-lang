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

import QCore.Transferability
import QCore.MutexShareCrossArms

/-!
# Card `MUTEX-SHARE-CROSS-ARM-D-REVIVAL`: Arm D transfer-class agreement & revival boundary

Formalizes the fail-closed transfer-class agreement and lookup gate for Arm D
of `lower_declared_share` (`crates/qcore-frontend/src/source_mutex.rs`),
building on `QCore.Transferability` and `QCore.MutexShareCrossArms`.

Arm D (`let Some(resource) = declared_resource else { return Err(...); }`) is
unreachable in the current closed vocabulary only because:
1. Among `fedKinds`, only `Kind.protectedResource` admits `shareUnderMutex`, and
2. Across `allKinds`, `Kind.protectedResource` is the unique kind carrying
   `expectedPayloadClass = .movedOnly (some .checkedMutex) (some .checkedMutex) (some .checkedMutex)`.

Because the transferability judgment reads a kind's `Class` and nothing else,
introducing a second mutex-bearing kind (e.g. under `FB-SYSTEM-EXTENSIONS`)
revives Arm D. This module proves:
* **Transfer-class agreement gate (`armDGate`)**: admission holds if and only
  if the transferability judgment admits `(payloadKind, shareUnderMutex, mutexShare)`
  under `checkedMutex`, the declared transfer class agrees with both
  `transferable payloadKind` and `expectedPayloadClass`, the candidate class
  set is uniquely `[declaredClass]` (non-empty and unambiguous), and the single
  `resource_of` lookup succeeds (`some rid`).
* **Fail-closed refusals**: transfer-class mismatch, empty or ambiguous
  candidate transfer classes, non-admitting kinds, `ownedBuffer` class
  mismatch, and unregistered payloads (`declaredResource = none`) are all
  refused fail-closed.
* **Revival backstop (`extendedArmDLookup`)**: in an extended vocabulary with a
  second mutex-bearing kind carrying `expectedPayloadClass`, the class-level
  judgment admits that kind, reviving Arm D, and Arm D refuses it fail-closed
  whenever it is not registered in `resource_of`.
-/

namespace QCore.MutexShareCrossArmDRevival

open QCore.Transferability
open QCore.MutexShareCrossArms

/-! ## 1. Payload transfer-class agreement gate -/

/-- The canonical transfer class of a `protected N` payload on the checked-mutex
    route. -/
def expectedPayloadClass : Class :=
  transferable .protectedResource

/-- Input to Arm D's transfer-class agreement and resource-lookup gate. -/
structure ArmDInput where
  /-- Classified kind fed to `admitsCapture`. -/
  payloadKind : Kind
  /-- Transfer class expected/claimed at the crossing boundary. -/
  declaredClass : Class
  /-- Candidate transfer classes resolved for the payload name (must be a
      singleton agreeing with `declaredClass`; length 0 or >= 2 is ambiguous). -/
  candidateClasses : List Class
  /-- Result of the single `state.resource_of.get(resource_name)` lookup. -/
  declaredResource : Option Nat
  deriving DecidableEq, Repr

/-- Fail-closed decision of Arm D's transfer-class agreement gate. -/
inductive ArmDDecision where
  | admitted (resource : Nat)
  | refusedJudgment
  | refusedClassMismatch
  | refusedAmbiguousClass
  | refusedUnregisteredPayload
  deriving DecidableEq, Repr

/-- Whether an `ArmDDecision` admits the crossing. -/
def ArmDDecision.isAdmitted : ArmDDecision → Bool
  | .admitted _ => true
  | _ => false

/-- Fail-closed Arm D gate: checks the transferability judgment, exact
    transfer-class agreement, candidate-class uniqueness (no ambiguity), and
    the Arm D `resource_of` lookup backstop. -/
def armDGate (input : ArmDInput) : ArmDDecision :=
  match admitsCapture input.payloadKind .shareUnderMutex .mutexShare with
  | some (.shareUnderMutex .checkedMutex) =>
      if input.declaredClass != transferable input.payloadKind ||
          input.declaredClass != expectedPayloadClass then
        .refusedClassMismatch
      else if input.candidateClasses != [input.declaredClass] then
        .refusedAmbiguousClass
      else
        match input.declaredResource with
        | some rid => .admitted rid
        | none => .refusedUnregisteredPayload
  | _ => .refusedJudgment

/-! ## 2. Exact characterization and fail-closed theorems -/

/-- Master characterization: `armDGate` admits `rid` if and only if the
    transferability judgment admits under `checkedMutex`, the declared transfer
    class agrees with both `transferable input.payloadKind` and
    `expectedPayloadClass`, the candidate class list is uniquely
    `[input.declaredClass]`, and `declaredResource = some rid`. -/
theorem arm_d_admitted_iff (input : ArmDInput) (rid : Nat) :
    armDGate input = .admitted rid ↔
      admitsCapture input.payloadKind .shareUnderMutex .mutexShare =
        some (.shareUnderMutex .checkedMutex) ∧
      input.declaredClass = transferable input.payloadKind ∧
      input.declaredClass = expectedPayloadClass ∧
      input.candidateClasses = [input.declaredClass] ∧
      input.declaredResource = some rid := by
  unfold armDGate
  cases hAdm : admitsCapture input.payloadKind .shareUnderMutex .mutexShare with
  | none =>
      simp
  | some tr =>
      cases tr with
      | duplicate => simp
      | moveCustody => simp
      | lendShare _ => simp
      | lendWriteRange _ => simp
      | shareUnderMutex prot =>
          cases prot with
          | countedReadShares => simp
          | disjointWriteLeases => simp
          | checkedMutex =>
              by_cases hCls2 : input.declaredClass = expectedPayloadClass
              · by_cases hCls1 : expectedPayloadClass = transferable input.payloadKind
                · by_cases hCand : input.candidateClasses = [transferable input.payloadKind]
                  · cases hRes : input.declaredResource with
                    | none =>
                        simp [hCls2, hCls1, hCand]
                    | some r =>
                        simp [hCls2, hCls1, hCand]
                  · simp [hCls2, hCls1, hCand]
                · simp [hCls2, hCls1]
              · simp [hCls2]

/-- Negative control 1: if the declared transfer class disagrees with the
    payload kind's transfer class, `armDGate` never admits. -/
theorem mismatched_kind_class_refused (input : ArmDInput)
    (h : input.declaredClass ≠ transferable input.payloadKind) :
    (armDGate input).isAdmitted = false := by
  cases hDec : armDGate input with
  | admitted rid =>
      have hAdm := (arm_d_admitted_iff input rid).mp hDec
      exact False.elim (h hAdm.2.1)
  | refusedJudgment => rfl
  | refusedClassMismatch => rfl
  | refusedAmbiguousClass => rfl
  | refusedUnregisteredPayload => rfl

/-- Negative control 2: if the declared transfer class disagrees with
    `expectedPayloadClass`, `armDGate` never admits. -/
theorem mismatched_expected_class_refused (input : ArmDInput)
    (h : input.declaredClass ≠ expectedPayloadClass) :
    (armDGate input).isAdmitted = false := by
  cases hDec : armDGate input with
  | admitted rid =>
      have hAdm := (arm_d_admitted_iff input rid).mp hDec
      exact False.elim (h hAdm.2.2.1)
  | refusedJudgment => rfl
  | refusedClassMismatch => rfl
  | refusedAmbiguousClass => rfl
  | refusedUnregisteredPayload => rfl

/-- Negative control 3: ambiguous candidate transfer classes (any list whose
    length is not 1, including empty or multi-class candidates) are never
    admitted. -/
theorem ambiguous_candidate_classes_refused (input : ArmDInput)
    (h : input.candidateClasses.length ≠ 1) :
    (armDGate input).isAdmitted = false := by
  cases hDec : armDGate input with
  | admitted rid =>
      have hAdm := (arm_d_admitted_iff input rid).mp hDec
      rw [hAdm.2.2.2.1] at h
      exact False.elim (h rfl)
  | refusedJudgment => rfl
  | refusedClassMismatch => rfl
  | refusedAmbiguousClass => rfl
  | refusedUnregisteredPayload => rfl

/-- Negative control 4: a singleton candidate class that differs from
    `declaredClass` is never admitted. -/
theorem wrong_singleton_candidate_class_refused (input : ArmDInput) (c : Class)
    (hList : input.candidateClasses = [c]) (hNe : c ≠ input.declaredClass) :
    (armDGate input).isAdmitted = false := by
  cases hDec : armDGate input with
  | admitted rid =>
      have hAdm := (arm_d_admitted_iff input rid).mp hDec
      rw [hList] at hAdm
      have hEq : c = input.declaredClass := by simpa using hAdm.2.2.2.1
      exact False.elim (hNe hEq)
  | refusedJudgment => rfl
  | refusedClassMismatch => rfl
  | refusedAmbiguousClass => rfl
  | refusedUnregisteredPayload => rfl

/-- Negative control 5: Arm D's lookup backstop — if `declaredResource = none`,
    `armDGate` never admits. -/
theorem unregistered_payload_refused (input : ArmDInput)
    (h : input.declaredResource = none) :
    (armDGate input).isAdmitted = false := by
  cases hDec : armDGate input with
  | admitted rid =>
      have hAdm := (arm_d_admitted_iff input rid).mp hDec
      rw [h] at hAdm
      exact absurd hAdm.2.2.2.2 (by simp)
  | refusedJudgment => rfl
  | refusedClassMismatch => rfl
  | refusedAmbiguousClass => rfl
  | refusedUnregisteredPayload => rfl

/-- Negative control 6: `ownedBuffer` admits `shareUnderMutex` on the task
    route, but its transfer class differs from `expectedPayloadClass`, so
    `armDGate` refuses it fail-closed for every declared class, candidate list,
    and resource lookup. -/
theorem owned_buffer_class_differs_from_payload_class :
    transferable .ownedBuffer ≠ expectedPayloadClass := by
  decide

theorem owned_buffer_refused_by_arm_d_gate (declaredClass : Class)
    (candidates : List Class) (res : Option Nat) :
    (armDGate
      { payloadKind := .ownedBuffer
        declaredClass := declaredClass
        candidateClasses := candidates
        declaredResource := res }).isAdmitted = false := by
  by_cases h : declaredClass = expectedPayloadClass
  · apply mismatched_kind_class_refused
    intro hEq
    rw [h] at hEq
    exact owned_buffer_class_differs_from_payload_class hEq.symm
  · exact mismatched_expected_class_refused _ h

/-- Uniqueness in the closed kind vocabulary: `Kind.protectedResource` is the
    unique kind in `allKinds` whose transfer class equals `expectedPayloadClass`. -/
theorem unique_kind_carries_expected_payload_class :
    ∀ k ∈ allKinds, transferable k = expectedPayloadClass ↔ k = .protectedResource := by
  decide

/-- Every kind in `allKinds` other than `protectedResource` and `ownedBuffer`
    is refused by `admitsCapture` under `shareUnderMutex`. -/
theorem non_mutex_sharing_kinds_refused_by_judgment :
    ∀ k ∈ allKinds, k ≠ .protectedResource → k ≠ .ownedBuffer →
      admitsCapture k .shareUnderMutex .mutexShare = none := by
  decide

/-- Positive control: a canonical `protectedResource` with matching
    `expectedPayloadClass`, unambiguous singleton candidate list, and registered
    resource id `rid` is admitted with `rid`. -/
theorem canonical_protected_resource_admitted (rid : Nat) :
    armDGate
      { payloadKind := .protectedResource
        declaredClass := expectedPayloadClass
        candidateClasses := [expectedPayloadClass]
        declaredResource := some rid } = .admitted rid := by
  rfl

/-! ## 3. Extended-vocabulary revival model (`FB-SYSTEM-EXTENSIONS`) -/

/-- Extended kind vocabulary modeling the revival condition of card
    `MUTEX-SHARE-CROSS-ARM-D-REVIVAL`: a second mutex-bearing kind
    (`secondMutexKind`, e.g. from `FB-SYSTEM-EXTENSIONS`) carrying the exact
    same `expectedPayloadClass` as `protectedResource`. -/
inductive ExtendedKind where
  | protectedResource
  | secondMutexKind
  | ownedBuffer
  | mutexGeneration
  | unmodeled
  deriving DecidableEq, Repr

/-- Transfer class assignment on the extended vocabulary: both
    `protectedResource` and `secondMutexKind` carry `expectedPayloadClass`. -/
def extendedTransferable : ExtendedKind → Class
  | .protectedResource => expectedPayloadClass
  | .secondMutexKind => expectedPayloadClass
  | .ownedBuffer => transferable .ownedBuffer
  | .mutexGeneration => transferable .mutexGeneration
  | .unmodeled => transferable .unmodeled

/-- Arm D's lowering pipeline on the extended vocabulary: consults the
    class-level judgment `admitsOfClass`, then enforces Arm D's `resource_of`
    lookup (`declaredResource`). -/
def extendedArmDLookup (k : ExtendedKind) (declaredResource : Option Nat) : ArmDDecision :=
  match admitsOfClass (extendedTransferable k) .shareUnderMutex with
  | some (.shareUnderMutex .checkedMutex) =>
      match declaredResource with
      | some rid => .admitted rid
      | none => .refusedUnregisteredPayload
  | _ => .refusedJudgment

/-- In the extended vocabulary, `secondMutexKind` is admitted by the
    class-level judgment because the judgment reads only `Class`. -/
theorem second_mutex_kind_admits_by_class :
    admitsOfClass (extendedTransferable .secondMutexKind) .shareUnderMutex =
      some (.shareUnderMutex .checkedMutex) := by
  decide

/-- **Revival theorem (fail-closed backstop)**: when `secondMutexKind` is not
    registered in `resource_of` (`declaredResource = none`), it passes the
    class-level judgment, reaches Arm D, and is refused fail-closed with
    `.refusedUnregisteredPayload`. -/
theorem second_mutex_kind_revives_arm_d_and_fails_closed :
    extendedArmDLookup .secondMutexKind none = .refusedUnregisteredPayload ∧
      (extendedArmDLookup .secondMutexKind none).isAdmitted = false := by
  refine ⟨rfl, rfl⟩

/-- Similarly, `ownedBuffer` without a `resource_of` entry reaches Arm D under
    the class-level judgment and is refused fail-closed. -/
theorem owned_buffer_revives_arm_d_and_fails_closed :
    extendedArmDLookup .ownedBuffer none = .refusedUnregisteredPayload ∧
      (extendedArmDLookup .ownedBuffer none).isAdmitted = false := by
  refine ⟨rfl, rfl⟩

/-- Non-mutex-bearing extended kinds (`mutexGeneration`, `unmodeled`) are
    stopped before Arm D by the class-level judgment itself. -/
theorem non_mutex_extended_kinds_refused_before_arm_d (res : Option Nat) :
    extendedArmDLookup .mutexGeneration res = .refusedJudgment ∧
      extendedArmDLookup .unmodeled res = .refusedJudgment := by
  refine ⟨rfl, rfl⟩

/-- Exact admission characterization for `extendedArmDLookup`: admission occurs
    if and only if the kind's class admits `shareUnderMutex` under
    `checkedMutex` AND `declaredResource = some rid`. -/
theorem extended_arm_d_admits_iff (k : ExtendedKind) (res : Option Nat) (rid : Nat) :
    extendedArmDLookup k res = .admitted rid ↔
      (k = .protectedResource ∨ k = .secondMutexKind ∨ k = .ownedBuffer) ∧
      res = some rid := by
  cases k <;> cases res <;> simp [extendedArmDLookup, extendedTransferable, expectedPayloadClass,
    transferable, admitsOfClass]

end QCore.MutexShareCrossArmDRevival
