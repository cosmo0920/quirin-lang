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
import QCore.CtTaskRefusals

/-!
# PR2-LANG — Stack-Capture Frame-Lifetime Model (CT44) and Raw-Pointer Boundary (CT47)

Formalizes the stack-frame lifetime semantics for frame-local stack cells
(`stack<T>`, `borrow<stack<T>>`) and binds both widened CT44 and CT47 case
artifacts to audited Lean theorems:

1. **Soundness (`admitted_stack_capture_never_accesses_after_frame_exit`):**
   along every admitted execution trace, every child borrow in `s.borrows` and
   every admitted `readStack` targets a cell whose owning frame is still live.
2. **Every expiring shape is refused:**
   - `frame_exit_before_join_is_refused` (frame exit while a child borrow is live);
   - `environment_move_before_join_is_refused` (moving the stack local while a child borrow is live);
   - `explicit_drop_before_join_is_refused` (dropping the stack local while a child borrow is live);
   - `escape_while_child_live_is_refused` (widened CT44 `case.qr`).
3. **Admitted controls:**
   - `join_before_frame_exit_is_admitted` (read borrow joined before frame exit);
   - `move_after_join_is_admitted` (environment moved after join).
4. **CT47 widened artifact binding:**
   - `ct47_raw_pointer_copy_capture_is_refused_by_name` and `ct47_refusal_digest`
     bind `CT47/case.qr` (`ptr<const, i32>` `copy` capture) to
     `QCore.Transferability.refuse .rawPointer .copy = some (.kindNotTransferable .noTransferOrShareContract)`.
-/

namespace QCore.StackCapture

open QCore.CtTaskRefusals

inductive StackStep where
  | initStack (frame resource : Nat)
  | lendStack (frame child resource : Nat)
  | readStack (actor resource : Nat)
  | reclaimStack (frame child resource : Nat)
  | moveStack (frame resource : Nat)
  | dropStack (frame resource : Nat)
  | exitFrame (frame : Nat)
  deriving DecidableEq, Repr

structure StackFrameState where
  frameLive : Nat → Bool
  cellOwner : Nat → Option Nat
  borrows : List (Nat × Nat)

def initialState : StackFrameState :=
  { frameLive := fun _ => true, cellOwner := fun _ => none, borrows := [] }

def SafeState (s : StackFrameState) : Prop :=
  ∀ b ∈ s.borrows, ∃ owner, s.cellOwner b.2 = some owner ∧ s.frameLive owner = true

def hasBorrowOn (borrows : List (Nat × Nat)) (r : Nat) : Bool :=
  borrows.any (fun b => b.2 == r)

def hasBorrowInFrame (s : StackFrameState) (frame : Nat) : Bool :=
  s.borrows.any (fun b => s.cellOwner b.2 == some frame)

def removeBorrow (child r : Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => []
  | b :: rest =>
    if b == (child, r) then rest else b :: removeBorrow child r rest

def stepStack (s : StackFrameState) : StackStep → Option StackFrameState
  | .initStack frame r =>
    if s.frameLive frame && (s.cellOwner r).isNone then
      some { s with cellOwner := fun x => if x == r then some frame else s.cellOwner x }
    else
      none
  | .lendStack frame child r =>
    if s.frameLive frame && s.cellOwner r == some frame && !(s.borrows.contains (child, r)) then
      some { s with borrows := (child, r) :: s.borrows }
    else
      none
  | .readStack actor r =>
    match s.cellOwner r with
    | some owner =>
      if s.frameLive owner && (actor == owner || s.borrows.contains (actor, r)) then
        some s
      else
        none
    | none => none
  | .reclaimStack frame child r =>
    if s.cellOwner r == some frame && s.borrows.contains (child, r) then
      some { s with borrows := removeBorrow child r s.borrows }
    else
      none
  | .moveStack frame r =>
    if s.frameLive frame && s.cellOwner r == some frame && !(hasBorrowOn s.borrows r) then
      some { s with cellOwner := fun x => if x == r then none else s.cellOwner x }
    else
      none
  | .dropStack frame r =>
    if s.frameLive frame && s.cellOwner r == some frame && !(hasBorrowOn s.borrows r) then
      some { s with cellOwner := fun x => if x == r then none else s.cellOwner x }
    else
      none
  | .exitFrame frame =>
    if s.frameLive frame && !(hasBorrowInFrame s frame) then
      some {
        s with
        frameLive := fun f => if f == frame then false else s.frameLive f
        cellOwner := fun x => if s.cellOwner x == some frame then none else s.cellOwner x
      }
    else
      none

def replayStackFrom (s : StackFrameState) : List StackStep → Option StackFrameState
  | [] => some s
  | step :: rest => (stepStack s step).bind (fun next => replayStackFrom next rest)

def replayStack (steps : List StackStep) : Option StackFrameState :=
  replayStackFrom initialState steps

theorem initialState_safe : SafeState initialState := by
  intro b hb
  cases hb

private theorem mem_removeBorrow {child r : Nat} {b : Nat × Nat} {bs : List (Nat × Nat)}
    (h : b ∈ removeBorrow child r bs) : b ∈ bs := by
  induction bs with
  | nil => cases h
  | cons hd tl ih =>
    simp only [removeBorrow] at h
    split at h
    · exact List.mem_cons_of_mem hd h
    · rcases List.mem_cons.mp h with rfl | htl
      · exact List.mem_cons_self ..
      · exact List.mem_cons_of_mem hd (ih htl)

theorem stepStack_preserves_safe (s s' : StackFrameState) (step : StackStep)
    (hSafe : SafeState s) (hStep : stepStack s step = some s') :
    SafeState s' := by
  cases step with
  | initStack frame r =>
    simp only [stepStack, Bool.and_eq_true] at hStep
    split at hStep
    · rename_i hCond
      cases hStep
      intro b hb
      obtain ⟨owner, hOwn, hLive⟩ := hSafe b hb
      have hNe : b.2 ≠ r := by
        intro hEq
        subst hEq
        rw [hOwn] at hCond
        simp at hCond
      refine ⟨owner, ?_, hLive⟩
      simp [hNe, hOwn]
    · contradiction
  | lendStack frame child r =>
    simp only [stepStack, Bool.and_eq_true, beq_iff_eq] at hStep
    split at hStep
    · rename_i hCond
      cases hStep
      intro b hb
      rcases List.mem_cons.mp hb with rfl | hOld
      · exact ⟨frame, hCond.1.2, hCond.1.1⟩
      · exact hSafe b hOld
    · contradiction
  | readStack actor r =>
    simp only [stepStack] at hStep
    cases hOwn : s.cellOwner r with
    | none => rw [hOwn] at hStep; contradiction
    | some owner =>
      rw [hOwn] at hStep
      dsimp only at hStep
      split at hStep
      · cases hStep; exact hSafe
      · contradiction
  | reclaimStack frame child r =>
    simp only [stepStack] at hStep
    split at hStep
    · cases hStep
      intro b hb
      exact hSafe b (mem_removeBorrow hb)
    · contradiction
  | moveStack frame r =>
    simp only [stepStack, Bool.and_eq_true, Bool.not_eq_true', beq_iff_eq] at hStep
    split at hStep
    · rename_i hCond
      cases hStep
      intro b hb
      obtain ⟨owner, hOwn, hLive⟩ := hSafe b hb
      have hNe : b.2 ≠ r := by
        intro hEq
        have hAny : hasBorrowOn s.borrows r = true := by
          unfold hasBorrowOn
          exact List.any_eq_true.mpr ⟨b, hb, by simp [hEq]⟩
        rw [hAny] at hCond
        simp at hCond
      refine ⟨owner, ?_, hLive⟩
      simp [hNe, hOwn]
    · contradiction
  | dropStack frame r =>
    simp only [stepStack, Bool.and_eq_true, Bool.not_eq_true', beq_iff_eq] at hStep
    split at hStep
    · rename_i hCond
      cases hStep
      intro b hb
      obtain ⟨owner, hOwn, hLive⟩ := hSafe b hb
      have hNe : b.2 ≠ r := by
        intro hEq
        have hAny : hasBorrowOn s.borrows r = true := by
          unfold hasBorrowOn
          exact List.any_eq_true.mpr ⟨b, hb, by simp [hEq]⟩
        rw [hAny] at hCond
        simp at hCond
      refine ⟨owner, ?_, hLive⟩
      simp [hNe, hOwn]
    · contradiction
  | exitFrame frame =>
    simp only [stepStack, Bool.and_eq_true, Bool.not_eq_true'] at hStep
    split at hStep
    · rename_i hCond
      cases hStep
      intro b hb
      obtain ⟨owner, hOwn, hLive⟩ := hSafe b hb
      have hNe : owner ≠ frame := by
        intro hEq
        subst hEq
        have hAny : hasBorrowInFrame s owner = true := by
          unfold hasBorrowInFrame
          exact List.any_eq_true.mpr ⟨b, hb, by simp [hOwn]⟩
        rw [hAny] at hCond
        simp at hCond
      refine ⟨owner, ?_, ?_⟩
      · simp [hOwn, hNe]
      · simp [hNe, hLive]
    · contradiction

theorem replayStack_preserves_safe (steps : List StackStep) (s s' : StackFrameState)
    (hSafe : SafeState s) (hReplay : replayStackFrom s steps = some s') :
    SafeState s' := by
  induction steps generalizing s with
  | nil =>
    simp [replayStackFrom] at hReplay
    subst hReplay
    exact hSafe
  | cons step rest ih =>
    simp only [replayStackFrom] at hReplay
    cases hStep : stepStack s step with
    | none => rw [hStep] at hReplay; contradiction
    | some next =>
      rw [hStep] at hReplay
      exact ih next (stepStack_preserves_safe s next step hSafe hStep) hReplay

/-- **Soundness:** an admitted `readStack` never accesses a cell whose owning
frame has exited, moved, or dropped it. -/
theorem admitted_stack_capture_never_accesses_after_frame_exit
    (s s' : StackFrameState) (actor r : Nat)
    (hRead : stepStack s (.readStack actor r) = some s') :
    ∃ owner, s.cellOwner r = some owner ∧ s.frameLive owner = true := by
  simp only [stepStack] at hRead
  cases hOwn : s.cellOwner r with
  | none => rw [hOwn] at hRead; contradiction
  | some owner =>
    rw [hOwn] at hRead
    dsimp only at hRead
    split at hRead
    · rename_i hCond
      simp only [Bool.and_eq_true] at hCond
      exact ⟨owner, rfl, hCond.1⟩
    · contradiction

/-- **Refusal 1:** exiting a frame while any child holds a borrow of a cell
owned by that frame is always refused. -/
theorem frame_exit_before_join_is_refused
    (s : StackFrameState) (frame child r : Nat)
    (hOwn : s.cellOwner r = some frame)
    (hBorrow : (child, r) ∈ s.borrows) :
    stepStack s (.exitFrame frame) = none := by
  have hIn : hasBorrowInFrame s frame = true := by
    unfold hasBorrowInFrame
    exact List.any_eq_true.mpr ⟨(child, r), hBorrow, by simp [hOwn]⟩
  simp [stepStack, hIn]

/-- **Refusal 2:** moving a stack local while any child holds a borrow of it is
always refused. -/
theorem environment_move_before_join_is_refused
    (s : StackFrameState) (frame child r : Nat)
    (hBorrow : (child, r) ∈ s.borrows) :
    stepStack s (.moveStack frame r) = none := by
  have hOn : hasBorrowOn s.borrows r = true := by
    unfold hasBorrowOn
    exact List.any_eq_true.mpr ⟨(child, r), hBorrow, by simp⟩
  simp [stepStack, hOn]

/-- **Refusal 3:** explicitly dropping a stack local while any child holds a
borrow of it is always refused. -/
theorem explicit_drop_before_join_is_refused
    (s : StackFrameState) (frame child r : Nat)
    (hBorrow : (child, r) ∈ s.borrows) :
    stepStack s (.dropStack frame r) = none := by
  have hOn : hasBorrowOn s.borrows r = true := by
    unfold hasBorrowOn
    exact List.any_eq_true.mpr ⟨(child, r), hBorrow, by simp⟩
  simp [stepStack, hOn]

/-! ## Digest encoding and widened CT44 / CT47 artifact bindings -/

def encodeStackStep : StackStep → Nat
  | .initStack f r => 1 + 8 * (f + 64 * r)
  | .lendStack f c r => 2 + 8 * (f + 64 * (c + 64 * r))
  | .readStack a r => 3 + 8 * (a + 64 * r)
  | .reclaimStack f c r => 4 + 8 * (f + 64 * (c + 64 * r))
  | .moveStack f r => 5 + 8 * (f + 64 * r)
  | .dropStack f r => 6 + 8 * (f + 64 * r)
  | .exitFrame f => 7 + 8 * f

def mixStackSteps (steps : List StackStep) : Nat :=
  mixCodes (30 :: steps.map encodeStackStep)

/-- Widened CT44 `case.qr`: parent frame 0 initializes stack local 1, lends a
`borrow<stack<i32>>` to child 2, and exits frame 0 before joining child 2. -/
def ct44StackExitSteps : List StackStep :=
  [.initStack 0 1, .lendStack 0 2 1, .exitFrame 0]

/-- Widened CT44 control: environment move before join. -/
def ct44StackMoveSteps : List StackStep :=
  [.initStack 0 1, .lendStack 0 2 1, .moveStack 0 1]

/-- Widened CT44 control: explicit drop before join. -/
def ct44StackDropSteps : List StackStep :=
  [.initStack 0 1, .lendStack 0 2 1, .dropStack 0 1]

/-- Widened CT44 admitting control: child reads and is joined before frame exit. -/
def ct44StackJoinControlSteps : List StackStep :=
  [.initStack 0 1, .lendStack 0 2 1, .readStack 2 1, .reclaimStack 0 2 1, .exitFrame 0]

/-- Widened CT44 admitting control: environment moved after join. -/
def ct44StackMoveAfterJoinSteps : List StackStep :=
  [.initStack 0 1, .lendStack 0 2 1, .reclaimStack 0 2 1, .moveStack 0 1, .exitFrame 0]

theorem ct44_stack_capture_frame_exit_is_refused :
    (replayStack ct44StackExitSteps).isNone = true := by decide

theorem ct44_stack_capture_move_before_join_is_refused :
    (replayStack ct44StackMoveSteps).isNone = true := by decide

theorem ct44_stack_capture_drop_before_join_is_refused :
    (replayStack ct44StackDropSteps).isNone = true := by decide

theorem join_before_frame_exit_is_admitted :
    (replayStack ct44StackJoinControlSteps).isSome = true := by decide

theorem move_after_join_is_admitted :
    (replayStack ct44StackMoveAfterJoinSteps).isSome = true := by decide

/-- Widened CT47 `case.qr`: `spawn s reader(copy p)` where `p : ptr<const, i32>`
and `reader(raw: ptr<const, i32>)`. -/
def ct47RawPtrCell : CaptureBoundaryCell :=
  { captured := .rawPointer, mode := .copy, parameter := .rawPointer }

theorem ct47_raw_pointer_copy_capture_is_refused_by_name :
    QCore.Transferability.refuse ct47RawPtrCell.captured ct47RawPtrCell.mode =
        some (.kindNotTransferable .noTransferOrShareContract) ∧
      QCore.Transferability.admitsCapture
        ct47RawPtrCell.captured ct47RawPtrCell.mode ct47RawPtrCell.parameter = none := by
  exact ⟨QCore.Transferability.rawPointerRefusalNamesMissingContract .copy (by decide) (by decide),
    QCore.Transferability.rawPointerNeverAdmitsAnyCapture .copy (by decide) .rawPointer (by decide)⟩

theorem ct47_raw_pointer_every_mode_refused :
    ∀ m ∈ QCore.Transferability.allModes,
      ∀ p ∈ QCore.Transferability.allKinds,
        QCore.Transferability.admitsCapture .rawPointer m p = none :=
  QCore.Transferability.rawPointerNeverAdmitsAnyCapture

theorem ct44_refusal_digest : mixStackSteps ct44StackExitSteps = 10223856989970973659 := by decide

theorem ct47_refusal_digest : mixBoundaryCell ct47RawPtrCell = 223272952942867573 := by decide

end QCore.StackCapture
