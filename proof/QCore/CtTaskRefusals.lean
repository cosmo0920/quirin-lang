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

import QCore.ScopedTasks
import QCore.ReadShare
import QCore.ErrorPayload
import QCore.TaskExecution
import QCore.Transferability

/-!
# CTP-2 — task-route refusal proof legs (CT02, CT04, CT05, CT18, CT19, CT44, CT47)

Route (b) binding (following the `CT07-TWO-THREAD-PROOF-LEG` ledger-binding
precedent, without growing the F02 trace alphabet). Each of the seven Reject
cases on the `task` route is bound directly from its own fixture through the
real pipeline to the existing Lean model that states why its shape is refused:

* **CT02** (`QCore.ScopedTasks`): parent uses a buffer after successful `move`
  capture; `reserved_resource_is_unavailable_to_parent` refuses the use, while
  the `Err` branch's rollback (`rollback_restores_original_custody`) restores it.
* **CT04** (`QCore.ReadShare`): parent writes while two children hold read
  shares totalling `FULL` (512 + 512 = 1024);
  `an_outstanding_share_suspends_exclusive_authority` refuses the write, while
  reclaiming both shares restores it.
* **CT05** (`QCore.ReadShare`): two children each request `FULL` (1024) of one
  buffer; `excess_allocation_of_authority_is_refused` refuses the second lend,
  while complementary shares (511 + 513 = 1024) are admitted.
* **CT18** (`QCore.ErrorPayload`): worker raises a payload-carrying error with
  its borrowed capture (`borrow<Buffer>`) rather than an owned buffer;
  `a_foreign_payload_refuses_the_completion` refuses the completion, while a
  worker-owned buffer is admitted.
* **CT19** (`QCore.TaskExecution`): parent `?` exits a `thread scope` while a
  sibling child is still unjoined; `an_unlent_frame_keeps_the_plain_refusal`
  produces `some .scopeBusy`, while joining the sibling first admits the exit.
* **CT44** (`QCore.ReadShare`): parent drops a frame-owned buffer while a child
  holds a `FULL` read share; `an_outstanding_share_suspends_exclusive_authority`
  refuses `release`, while dropping after join is admitted. (Boundary: QCore
  has no stack-allocated capturable resource; this binds the frame-owned heap
  buffer shape.)
* **CT47** (`QCore.Transferability`): `copy` capture of `own<Buffer>` at a
  spawn boundary; `copyOfTheOwnedBufferIsRefusedForItsMode` refuses the mode
  while classifying the kind as sendable, and all three named contracts
  (`move`, `lend`, `lendWrite`) are admitted. (Boundary: QCore has no raw
  pointer type; this binds the bit-copy of `own<Buffer>`.)

What this does **not** establish: verified Rust-to-Lean extraction (the binding
is the checked-digest transcription pattern established by F02 and CT07), or
any runtime/native property of refused programs (refused programs emit no C).
-/

namespace QCore.CtTaskRefusals

/-! ## Shared F02-style digest mixing -/

def digestModulus : Nat := 18446744073709551616
def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003

def mixCodes (codes : List Nat) : Nat :=
  codes.foldl (fun acc code => (acc * digestMul + code + 1) % digestModulus) digestSeed

/-! ## CT02 — parent use after move capture (`QCore.ScopedTasks`) -/

inductive MoveStep where
  | alloc (owner resource : Nat)
  | moveOut (owner reservation resource : Nat)
  | rollback (owner reservation resource : Nat)
  | useBy (task resource : Nat)
  deriving DecidableEq, Repr

def encodeMoveStep : MoveStep → Nat
  | .alloc owner resource => 1 + 8 * (owner + 64 * resource)
  | .moveOut owner reservation resource => 2 + 8 * (owner + 64 * (reservation + 64 * resource))
  | .rollback owner reservation resource => 3 + 8 * (owner + 64 * (reservation + 64 * resource))
  | .useBy task resource => 4 + 8 * (task + 64 * resource)

def mixMoveSteps (steps : List MoveStep) : Nat :=
  mixCodes (steps.map encodeMoveStep)

def activePhases : Nat → QCore.ScopedTasks.Phase := fun _ => .active

def stepMove (custody : QCore.ScopedTasks.Custody) :
    MoveStep → Option QCore.ScopedTasks.Custody
  | .alloc owner resource =>
      some (fun r => if r = resource then some (.task owner) else custody r)
  | .moveOut owner reservation resource =>
      QCore.ScopedTasks.transfer custody [resource] (.task owner) (.reservation reservation)
  | .rollback owner reservation resource =>
      QCore.ScopedTasks.transfer custody [resource] (.reservation reservation) (.task owner)
  | .useBy task resource =>
      if QCore.ScopedTasks.canUse activePhases custody task resource then some custody else none

def replayMoveFrom (custody : QCore.ScopedTasks.Custody) :
    List MoveStep → Option QCore.ScopedTasks.Custody
  | [] => some custody
  | step :: rest => (stepMove custody step).bind (fun next => replayMoveFrom next rest)

def replayMove (steps : List MoveStep) : Option QCore.ScopedTasks.Custody :=
  replayMoveFrom (fun _ => none) steps

/-- CT02's `Ok`-branch move-then-read sequence: allocate resource 1 for parent 0,
move it to reservation 1 at `spawn`, then read it in parent 0. -/
def ct02Steps : List MoveStep :=
  [.alloc 0 1, .moveOut 0 1 1, .useBy 0 1]

/-- CT02's `Err`-branch control: spawn creation fails, rolling back custody to
parent 0 before parent 0 reads. -/
def ct02RollbackSteps : List MoveStep :=
  [.alloc 0 1, .moveOut 0 1 1, .rollback 0 1 1, .useBy 0 1]

theorem ct02_refusal_digest : mixMoveSteps ct02Steps = 9018323067133542641 := by decide

theorem ct02_use_after_move_is_refused : replayMove ct02Steps = none := by
  have hAlloc : stepMove (fun _ => none) (.alloc 0 1) =
      some (fun r => if r = 1 then some (.task 0) else none) := rfl
  have hMove : QCore.ScopedTasks.transfer
      (fun r => if r = 1 then some (.task 0) else none)
      [1] (.task 0) (.reservation 1) =
      some (fun r => if r ∈ ([1] : List Nat) then some (.reservation 1)
        else if r = 1 then some (.task 0) else none) := by
    unfold QCore.ScopedTasks.transfer
    simp
  have hUnavail := QCore.ScopedTasks.reserved_resource_is_unavailable_to_parent
    hMove activePhases 1 (by simp)
  simp only [replayMove, replayMoveFrom, ct02Steps, hAlloc, Option.bind_some]
  change (stepMove _ (.moveOut 0 1 1)).bind (fun next => replayMoveFrom next [.useBy 0 1]) = none
  simp only [stepMove, hMove, Option.bind_some, replayMoveFrom, hUnavail, Bool.false_eq_true,
    ↓reduceIte, Option.bind_none]

theorem ct02_rollback_restores_parent_use :
    (replayMove ct02RollbackSteps).isSome = true := by
  have hMove : QCore.ScopedTasks.transfer
      (fun r => if r = 1 then some (.task 0) else none)
      [1] (.task 0) (.reservation 1) =
      some (fun r => if r ∈ ([1] : List Nat) then some (.reservation 1)
        else if r = 1 then some (.task 0) else none) := by
    unfold QCore.ScopedTasks.transfer
    simp
  have hBack := QCore.ScopedTasks.rollback_restores_original_custody hMove
  simp only [replayMove, replayMoveFrom, ct02RollbackSteps, stepMove, Option.bind_some, hMove, hBack]
  simp [QCore.ScopedTasks.canUse, activePhases]

/-! ## CT04, CT05, CT44 — read-share ledger refusals (`QCore.ReadShare`) -/

inductive ShareStep where
  | alloc (owner resource : Nat)
  | write (task resource : Nat)
  | lend (resource creator borrower share : Nat)
  | reclaim (resource owner borrower share : Nat)
  | release (task resource : Nat)
  deriving DecidableEq, Repr

def encodeShareStep : ShareStep → Nat
  | .alloc owner resource => 1 + 8 * (owner + 64 * resource)
  | .write task resource => 2 + 8 * (task + 64 * resource)
  | .lend resource creator borrower share =>
      3 + 8 * (resource + 64 * (creator + 64 * (borrower + 64 * share)))
  | .reclaim resource owner borrower share =>
      4 + 8 * (resource + 64 * (owner + 64 * (borrower + 64 * share)))
  | .release task resource => 5 + 8 * (task + 64 * resource)

def mixShareSteps (steps : List ShareStep) : Nat :=
  mixCodes (steps.map encodeShareStep)

def stepShare (custody : QCore.ReadShare.Custody) :
    ShareStep → Option QCore.ReadShare.Custody
  | .alloc owner resource =>
      some (fun r => if r = resource then some (.owned owner) else custody r)
  | .write task resource =>
      if QCore.ReadShare.canWrite custody task resource then some custody else none
  | .lend resource creator borrower share =>
      QCore.ReadShare.lend custody resource creator (.borrower borrower) share
  | .reclaim resource owner borrower share =>
      QCore.ReadShare.reclaim custody resource owner (.borrower borrower) share
  | .release task resource =>
      QCore.ReadShare.release custody resource task

def replayShareFrom (custody : QCore.ReadShare.Custody) :
    List ShareStep → Option QCore.ReadShare.Custody
  | [] => some custody
  | step :: rest => (stepShare custody step).bind (fun next => replayShareFrom next rest)

def replayShare (steps : List ShareStep) : Option QCore.ReadShare.Custody :=
  replayShareFrom (fun _ => none) steps

/-- CT04: parent writes resource 1 while children 2 and 3 hold 512 + 512 = 1024. -/
def ct04Steps : List ShareStep :=
  [.alloc 0 1, .write 0 1, .lend 1 0 2 512, .lend 1 0 3 512, .write 0 1]

/-- CT04 control (`write_after_joins.qr`): write moved after both joins. -/
def ct04ControlSteps : List ShareStep :=
  [.alloc 0 1, .write 0 1, .lend 1 0 2 512, .lend 1 0 3 512,
   .reclaim 1 0 2 512, .reclaim 1 0 3 512, .write 0 1, .release 0 1]

theorem ct04_refusal_digest : mixShareSteps ct04Steps = 18325425717855086559 := by decide

private theorem replayShareFrom_append (s : QCore.ReadShare.Custody) (xs ys : List ShareStep) :
    replayShareFrom s (xs ++ ys) = (replayShareFrom s xs).bind (fun u => replayShareFrom u ys) := by
  induction xs generalizing s with
  | nil => rfl
  | cons x rest ih =>
    simp only [List.cons_append, replayShareFrom]
    cases stepShare s x with
    | none => rfl
    | some u => exact ih u

theorem ct04_write_while_shared_is_refused : replayShare ct04Steps = none := by
  have hSome : (replayShare (ct04Steps.take 4)).isSome = true := by decide
  obtain ⟨c, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hLoaned : c 1 = some (.loaned 0 [(.borrower 2, 512), (.borrower 3, 512)]) := by
    have hVal : (replayShare (ct04Steps.take 4)).map (fun f => f 1) =
        some (some (.loaned 0 [(.borrower 2, 512), (.borrower 3, 512)])) := by decide
    rw [hRun] at hVal
    exact Option.some.inj hVal
  have hNoWrite := (QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority c hLoaned 0).2.1
  have hSplit : ct04Steps = ct04Steps.take 4 ++ [.write 0 1] := rfl
  have hStep : stepShare c (.write 0 1) = none := by
    simp [stepShare, hNoWrite]
  rw [hSplit, replayShare, replayShareFrom_append]
  change (replayShare (ct04Steps.take 4)).bind (fun u => replayShareFrom u [.write 0 1]) = none
  rw [hRun]
  simp [replayShareFrom, hStep]

theorem ct04_control_write_after_joins_is_admitted :
    (replayShare ct04ControlSteps).isSome = true := by decide

/-- CT05: two children each request `FULL` (1024) of resource 1. -/
def ct05Steps : List ShareStep :=
  [.alloc 0 1, .write 0 1, .lend 1 0 2 1024, .lend 1 0 3 1024]

/-- CT05 control (`remainder_fits.qr`): 511 + 513 = 1024 fits within `FULL`. -/
def ct05ControlSteps : List ShareStep :=
  [.alloc 0 1, .write 0 1, .lend 1 0 2 511, .lend 1 0 3 513]

theorem ct05_refusal_digest : mixShareSteps ct05Steps = 13615006610560772852 := by decide

theorem ct05_second_full_share_is_refused : replayShare ct05Steps = none := by
  have hSome : (replayShare (ct05Steps.take 3)).isSome = true := by decide
  obtain ⟨c, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hLoaned : c 1 = some (.loaned 0 [(.borrower 2, 1024)]) := by
    have hVal : (replayShare (ct05Steps.take 3)).map (fun f => f 1) =
        some (some (.loaned 0 [(.borrower 2, 1024)])) := by decide
    rw [hRun] at hVal
    exact Option.some.inj hVal
  have hExcess : QCore.ReadShare.FULL <
      QCore.ReadShare.lentTotal [(.borrower 2, 1024)] + 1024 := by
    decide
  have hRefused := QCore.ReadShare.excess_allocation_of_authority_is_refused
    (creator := 0) (holder := .borrower 3) c hLoaned hExcess
  have hSplit : ct05Steps = ct05Steps.take 3 ++ [.lend 1 0 3 1024] := rfl
  rw [hSplit, replayShare, replayShareFrom_append]
  change (replayShare (ct05Steps.take 3)).bind (fun u => replayShareFrom u [.lend 1 0 3 1024]) = none
  rw [hRun]
  simp [replayShareFrom, stepShare, hRefused]

theorem ct05_control_remainder_fits_is_admitted :
    (replayShare ct05ControlSteps).isSome = true := by decide

/-- CT44: parent drops resource 1 while child 2 holds a `FULL` read share. -/
def ct44Steps : List ShareStep :=
  [.alloc 0 1, .lend 1 0 2 1024, .release 0 1]

/-- CT44 control (`drop_after_join.qr`): parent reclaims child 2's share before drop. -/
def ct44ControlSteps : List ShareStep :=
  [.alloc 0 1, .lend 1 0 2 1024, .reclaim 1 0 2 1024, .release 0 1]

theorem heap_buffer_drop_control_digest_ct44 : mixShareSteps ct44Steps = 9020470589489090381 := by decide

theorem ct44_drop_before_join_is_refused : replayShare ct44Steps = none := by
  have hSome : (replayShare (ct44Steps.take 2)).isSome = true := by decide
  obtain ⟨c, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hLoaned : c 1 = some (.loaned 0 [(.borrower 2, 1024)]) := by
    have hVal : (replayShare (ct44Steps.take 2)).map (fun f => f 1) =
        some (some (.loaned 0 [(.borrower 2, 1024)])) := by decide
    rw [hRun] at hVal
    exact Option.some.inj hVal
  have hNoRelease :=
    (QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority c hLoaned 0).2.2
  have hSplit : ct44Steps = ct44Steps.take 2 ++ [.release 0 1] := rfl
  rw [hSplit, replayShare, replayShareFrom_append]
  change (replayShare (ct44Steps.take 2)).bind (fun u => replayShareFrom u [.release 0 1]) = none
  rw [hRun]
  simp [replayShareFrom, stepShare, hNoRelease]

theorem ct44_control_drop_after_join_is_admitted :
    (replayShare ct44ControlSteps).isSome = true := by decide

/-! ## CT18 — worker error payload with borrowed capture (`QCore.ErrorPayload`) -/

structure PayloadRaiseShape where
  child : Nat
  payloadOwner : Nat
  tag : Nat
  resource : Nat
  deriving DecidableEq, Repr

def mixPayloadShape (shape : PayloadRaiseShape) : Nat :=
  mixCodes [10, shape.child, shape.payloadOwner, shape.tag, shape.resource]

def payloadCustody (shape : PayloadRaiseShape) : QCore.ErrorPayload.Custody :=
  fun r => if r = shape.resource then some (.owned shape.payloadOwner) else none

def admitsPayloadRaise (shape : PayloadRaiseShape) : Bool :=
  (QCore.ErrorPayload.complete
    (payloadCustody shape) shape.child
    (.errorWithBuffer shape.tag shape.resource) [shape.resource]).isSome

/-- CT18: worker 1 raises `Recovery::Failed(payload)` where `payload` is
borrowed from parent 0 (`payloadOwner = 0 ≠ 1`). -/
def ct18Shape : PayloadRaiseShape :=
  { child := 1, payloadOwner := 0, tag := 1, resource := 1 }

/-- CT18 control (`owned_payload.qr`): worker 1 raises its own allocated buffer. -/
def ct18OwnedControl : PayloadRaiseShape :=
  { child := 1, payloadOwner := 1, tag := 1, resource := 1 }

theorem ct18_refusal_digest : mixPayloadShape ct18Shape = 2214846155721839451 := by decide

theorem ct18_borrowed_payload_is_refused :
    QCore.ErrorPayload.complete
      (payloadCustody ct18Shape) ct18Shape.child
      (.errorWithBuffer ct18Shape.tag ct18Shape.resource) [ct18Shape.resource] = none := by
  apply QCore.ErrorPayload.a_foreign_payload_refuses_the_completion
  simp [payloadCustody, ct18Shape]

theorem ct18_check_refuses : admitsPayloadRaise ct18Shape = false := by
  simp [admitsPayloadRaise, ct18_borrowed_payload_is_refused]

theorem ct18_control_owned_payload_is_admitted :
    admitsPayloadRaise ct18OwnedControl = true := by
  simp [admitsPayloadRaise, payloadCustody, ct18OwnedControl, QCore.ErrorPayload.complete,
    QCore.ErrorPayload.ownedBy, QCore.ErrorPayload.canUseExclusively, QCore.ErrorPayload.carried]

/-! ## CT19 — parent `?` bypasses live sibling task (`QCore.TaskExecution`) -/

inductive ScopeStep where
  | enterScope (scope : Nat)
  | spawnChild (scope child : Nat)
  | joinChild (scope child : Nat)
  | exitScope (scope : Nat)
  deriving DecidableEq, Repr

def encodeScopeStep : ScopeStep → Nat
  | .enterScope scope => 1 + 8 * scope
  | .spawnChild scope child => 2 + 8 * (scope + 64 * child)
  | .joinChild scope child => 3 + 8 * (scope + 64 * child)
  | .exitScope scope => 4 + 8 * scope

def mixScopeSteps (steps : List ScopeStep) : Nat :=
  mixCodes (steps.map encodeScopeStep)

/-- Replay a scope's child lifecycle, consulting `QCore.TaskExecution.scopeExit`
at `exitScope` with no lent resources (the copy-scalar task profile). -/
def stepScope (live : List Nat) : ScopeStep → Option (List Nat)
  | .enterScope _ => some live
  | .spawnChild _ child => some (child :: live)
  | .joinChild _ child => some (live.filter (fun c => c != child))
  | .exitScope _ =>
      match QCore.TaskExecution.scopeExit (!live.isEmpty) (fun _ => 0) [] with
      | none => some live
      | some _ => none

def replayScopeFrom (live : List Nat) : List ScopeStep → Option (List Nat)
  | [] => some live
  | step :: rest => (stepScope live step).bind (fun next => replayScopeFrom next rest)

def replayScope (steps : List ScopeStep) : Option (List Nat) :=
  replayScopeFrom [] steps

/-- CT19's `?` failure edge on the second spawn: enter scope 1, spawn child 1,
then exit scope 1 while child 1 is still live. -/
def ct19Steps : List ScopeStep :=
  [.enterScope 1, .spawnChild 1 1, .exitScope 1]

/-- CT19 control (`joined_sibling.qr`): child 1 is joined before the second
spawn's `?` error edge exits scope 1. -/
def ct19ControlSteps : List ScopeStep :=
  [.enterScope 1, .spawnChild 1 1, .joinChild 1 1, .exitScope 1]

theorem ct19_refusal_digest : mixScopeSteps ct19Steps = 9017819031349439321 := by decide

theorem ct19_exit_with_live_sibling_is_scope_busy :
    QCore.TaskExecution.scopeExit true (fun _ => 0) [] = some .scopeBusy ∧
      replayScope ct19Steps = none := by
  have hBusy : QCore.TaskExecution.scopeExit true (fun _ => 0) [] = some .scopeBusy :=
    QCore.TaskExecution.an_unlent_frame_keeps_the_plain_refusal (fun _ h => nomatch h)
  refine ⟨hBusy, ?_⟩
  simp [replayScope, replayScopeFrom, ct19Steps, stepScope, hBusy]

theorem ct19_control_joined_sibling_is_admitted :
    replayScope ct19ControlSteps = some [] := by decide

/-! ## CT47 — copy capture of owned buffer (`QCore.Transferability`) -/

structure CaptureBoundaryCell where
  captured : QCore.Transferability.Kind
  mode : QCore.Transferability.Mode
  parameter : QCore.Transferability.Kind
  deriving DecidableEq, Repr

def encodeKind : QCore.Transferability.Kind → Nat
  | .unit => 0
  | .i32 => 1
  | .fixedScalar => 2
  | .ownedBuffer => 3
  | .readLoan => 4
  | .writeLease => 5
  | .threadScope => 6
  | .taskHandle => 7
  | .taskResult => 8
  | .errorValue => 9
  | .knownErrorTag => 10
  | .protectedResource => 11
  | .mutexShare => 12
  | .mutexGeneration => 13
  | .guard => 14
  | .protectedFact => 15
  | .stackLocal => 17
  | .stackBorrow => 18
  | .rawPointer => 19
  | .unmodeled => 16

def encodeMode : QCore.Transferability.Mode → Nat
  | .copy => 0
  | .move => 1
  | .lend => 2
  | .write => 3
  | .lendWrite => 4
  | .shareUnderMutex => 5

def mixBoundaryCell (cell : CaptureBoundaryCell) : Nat :=
  mixCodes [20, encodeKind cell.captured, encodeMode cell.mode, encodeKind cell.parameter]

/-- CT47's spawn capture boundary cell: `spawn s reader(copy buffer)` where
`buffer : own<Buffer>` and `reader(payload: borrow<Buffer>)`. -/
def ct47Cell : CaptureBoundaryCell :=
  { captured := .ownedBuffer, mode := .copy, parameter := .readLoan }

/-- CT47's three accepted controls supplying each contract the refusal names. -/
def ct47MoveControl : CaptureBoundaryCell :=
  { captured := .ownedBuffer, mode := .move, parameter := .ownedBuffer }

def ct47ReadShareControl : CaptureBoundaryCell :=
  { captured := .ownedBuffer, mode := .lend, parameter := .readLoan }

def ct47WriteLeaseControl : CaptureBoundaryCell :=
  { captured := .ownedBuffer, mode := .lendWrite, parameter := .writeLease }

theorem owned_buffer_copy_control_digest_ct47 : mixBoundaryCell ct47Cell = 223256952846867414 := by decide

theorem ct47_copy_capture_is_refused_for_its_mode :
    QCore.Transferability.refuse ct47Cell.captured ct47Cell.mode = some .modeNotAdmittedForKind ∧
      QCore.Transferability.sendable (QCore.Transferability.transferable ct47Cell.captured) = true ∧
      QCore.Transferability.admitsCapture ct47Cell.captured ct47Cell.mode ct47Cell.parameter = none := by
  have hMode := QCore.Transferability.copyOfTheOwnedBufferIsRefusedForItsMode
  exact ⟨hMode.1, hMode.2, by decide⟩

theorem ct47_all_three_named_contracts_are_admitted :
    QCore.Transferability.admitsCapture
        ct47MoveControl.captured ct47MoveControl.mode ct47MoveControl.parameter =
        some .moveCustody ∧
      QCore.Transferability.admitsCapture
        ct47ReadShareControl.captured ct47ReadShareControl.mode ct47ReadShareControl.parameter =
        some (.lendShare .countedReadShares) ∧
      QCore.Transferability.admitsCapture
        ct47WriteLeaseControl.captured ct47WriteLeaseControl.mode ct47WriteLeaseControl.parameter =
        some (.lendWriteRange .disjointWriteLeases) := by
  decide

end QCore.CtTaskRefusals
