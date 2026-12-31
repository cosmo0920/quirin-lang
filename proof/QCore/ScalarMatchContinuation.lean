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

import QCore.ScalarTypedErrors

/-! Continuing `match` arms on `source.scalar-calls.v1`
(card `W48-QR-TYPED-ERROR-CONTINUING-ARMS`).

Before this card, `match CALL { Result::Ok { value: v } => ..., Result::Err { error: e } => ... }`
was always a block terminator (`End::Match`) whose arms each ended in `return`,
`raise`, or another `match`. This module models the extension where a `match`
arm may end without a terminator (`End::Continue`), falling through to
continuation statements after the `match`:

* **Continuation agreement**: if the selected arm terminates early (`return` or
  `raise`), the continuation is skipped and the early outcome is returned; if
  the selected arm falls through, the continuation executes on the post-arm
  outer environment.
* **Scope soundness**: arm-local bindings (`v`, `e`, or `let` bindings inside an
  arm) are closed after the `match` and never leak into the post-match
  environment; outer bindings remain in scope and a well-scoped continuation
  never depends on arm-local slots.
* **Fail-closed termination & reachability**: a top-level function body ending
  in fallthrough (directly or via a top-level `match` arm) is refused, and a
  continuation after a `match` whose both arms terminate is refused as
  unreachable. -/
namespace QCore.ScalarMatchContinuation

open QCore.ScalarTypedErrors

/-- Whether a block is at function top level (must terminate) or inside a
`match` arm (may fall through to a following continuation). -/
inductive BlockRole where
  | topLevel
  | arm
  deriving DecidableEq, Repr

/-- How a block terminates in the continuing-arms IR. -/
inductive BlockEnd where
  | ret (slot : Nat)
  | raiseBound (errSlot : Nat)
  | raiseVariant (err : ArithError)
  | cont
  deriving DecidableEq, Repr

/-- Whether a block end falls through without returning or raising. -/
def endCanFallthrough : BlockEnd → Bool
  | .cont => true
  | .ret _ | .raiseBound _ | .raiseVariant _ => false

/-- Checking scope mirroring `FunctionCheck`'s monotonic slot counters and
closed arm-local slot sets. -/
structure Scope where
  locals : Nat
  errors : Nat
  closedLocals : Nat → Bool
  closedErrors : Nat → Bool

/-- A local slot is in scope iff it has been allocated and not closed. -/
def Scope.localInScope (s : Scope) (slot : Nat) : Bool :=
  decide (slot < s.locals) && !s.closedLocals slot

/-- An error slot is in scope iff it has been allocated and not closed. -/
def Scope.errorInScope (s : Scope) (slot : Nat) : Bool :=
  decide (slot < s.errors) && !s.closedErrors slot

/-- Close all slots allocated during a `match` arm (`[start, stop)`). -/
def closeRange (prev : Nat → Bool) (start stop : Nat) : Nat → Bool :=
  fun slot => prev slot || (decide (start ≤ slot) && decide (slot < stop))

/-- The post-match scope obtained after checking arms that allocated up to
`postLocals` and `postErrors` starting from `outer`. -/
def postMatchScope (outer : Scope) (postLocals postErrors : Nat) : Scope :=
  { locals := postLocals
    errors := postErrors
    closedLocals := closeRange outer.closedLocals outer.locals postLocals
    closedErrors := closeRange outer.closedErrors outer.errors postErrors }

/-- Check a block end under `role` and `scope`. -/
def checkEnd (role : BlockRole) (scope : Scope) : BlockEnd → Bool
  | .ret slot => scope.localInScope slot
  | .raiseBound errSlot => scope.errorInScope errSlot
  | .raiseVariant _ => true
  | .cont => role == .arm

/-- Check a continuing `match` statement: both arms are checked in `arm` role,
at least one arm falls through, and the continuation end `contEnd` is checked
in `postMatchScope` under the enclosing `role`. -/
def checkMatchStmt
    (role : BlockRole)
    (outer : Scope)
    (okEnd errEnd contEnd : BlockEnd)
    (postLocals postErrors : Nat) : Bool :=
  let okScope : Scope :=
    { outer with locals := outer.locals + 1 }
  let errScope : Scope :=
    { outer with errors := outer.errors + 1 }
  let armsValid := checkEnd .arm okScope okEnd && checkEnd .arm errScope errEnd
  let hasFallthrough := endCanFallthrough okEnd || endCanFallthrough errEnd
  let after := postMatchScope outer postLocals postErrors
  let contValid := checkEnd role after contEnd
  armsValid && hasFallthrough && contValid

/-- Check a top-level `End::Match` (no continuation follows): both arms must
terminate (`topLevel` role). -/
def checkTopLevelEndMatch
    (outer : Scope)
    (okEnd errEnd : BlockEnd) : Bool :=
  let okScope : Scope := { outer with locals := outer.locals + 1 }
  let errScope : Scope := { outer with errors := outer.errors + 1 }
  checkEnd .topLevel okScope okEnd && checkEnd .topLevel errScope errEnd

/-! ### Scope soundness theorems -/

/-- **Scope soundness (locals)**: no local slot bound inside a `match` arm
(`outer.locals ≤ slot < postLocals`) is in scope after the `match`. -/
theorem postMatchScope_rejects_arm_local
    (outer : Scope) (postLocals postErrors slot : Nat)
    (hge : outer.locals ≤ slot) (hlt : slot < postLocals) :
    (postMatchScope outer postLocals postErrors).localInScope slot = false := by
  simp [postMatchScope, Scope.localInScope, closeRange, hge, hlt]

/-- **Scope soundness (errors)**: no error slot bound inside a `match` arm
(`outer.errors ≤ slot < postErrors`) is in scope after the `match`. -/
theorem postMatchScope_rejects_arm_error
    (outer : Scope) (postLocals postErrors slot : Nat)
    (hge : outer.errors ≤ slot) (hlt : slot < postErrors) :
    (postMatchScope outer postLocals postErrors).errorInScope slot = false := by
  simp [postMatchScope, Scope.errorInScope, closeRange, hge, hlt]

/-- **Outer bindings preserved**: every local slot that was in scope before the
`match` remains in scope after the `match` (when slot counts grow monotonically). -/
theorem postMatchScope_preserves_outer_local
    (outer : Scope) (postLocals postErrors slot : Nat)
    (hmono : outer.locals ≤ postLocals)
    (hin : outer.localInScope slot = true) :
    (postMatchScope outer postLocals postErrors).localInScope slot = true := by
  simp only [Scope.localInScope, Bool.and_eq_true, decide_eq_true_eq,
    Bool.not_eq_true'] at hin
  rcases hin with ⟨hlt, hopen⟩
  have hltPost : slot < postLocals := Nat.lt_of_lt_of_le hlt hmono
  have hnotge : ¬ (outer.locals ≤ slot) := Nat.not_le.mpr hlt
  simp [postMatchScope, Scope.localInScope, closeRange, hltPost, hopen, hnotge]

/-- **Outer error bindings preserved**: every error slot in scope before the
`match` remains in scope after the `match`. -/
theorem postMatchScope_preserves_outer_error
    (outer : Scope) (postLocals postErrors slot : Nat)
    (hmono : outer.errors ≤ postErrors)
    (hin : outer.errorInScope slot = true) :
    (postMatchScope outer postLocals postErrors).errorInScope slot = true := by
  simp only [Scope.errorInScope, Bool.and_eq_true, decide_eq_true_eq,
    Bool.not_eq_true'] at hin
  rcases hin with ⟨hlt, hopen⟩
  have hltPost : slot < postErrors := Nat.lt_of_lt_of_le hlt hmono
  have hnotge : ¬ (outer.errors ≤ slot) := Nat.not_le.mpr hlt
  simp [postMatchScope, Scope.errorInScope, closeRange, hltPost, hopen, hnotge]

/-! ### Fail-closed termination & reachability theorems -/

/-- **Missing post-match terminator refused (direct)**: a top-level block cannot
end in `cont` (fallthrough). -/
theorem topLevel_cont_refused (scope : Scope) :
    checkEnd .topLevel scope .cont = false := rfl

/-- **Missing post-match terminator refused (top-level `End::Match`)**: if
either arm of a top-level `End::Match` falls through without a continuation,
checking refuses fail-closed. -/
theorem topLevel_endMatch_fallthrough_refused
    (outer : Scope) (okEnd errEnd : BlockEnd)
    (h : okEnd = .cont ∨ errEnd = .cont) :
    checkTopLevelEndMatch outer okEnd errEnd = false := by
  rcases h with rfl | rfl <;> simp [checkTopLevelEndMatch, checkEnd]

/-- **Missing post-match terminator refused (continuing `match` at top level)**:
if the continuation after a top-level `Statement::Match` ends in `cont`,
checking refuses fail-closed. -/
theorem topLevel_matchStmt_missing_terminator_refused
    (outer : Scope) (okEnd errEnd : BlockEnd) (postLocals postErrors : Nat) :
    checkMatchStmt .topLevel outer okEnd errEnd .cont postLocals postErrors = false := by
  simp [checkMatchStmt, checkEnd]

/-- **Dead continuation refused**: a `Statement::Match` whose both arms
terminate (neither can fall through) is refused fail-closed. -/
theorem dead_continuation_after_terminating_match_refused
    (role : BlockRole) (outer : Scope) (okEnd errEnd contEnd : BlockEnd)
    (postLocals postErrors : Nat)
    (hok : endCanFallthrough okEnd = false)
    (herr : endCanFallthrough errEnd = false) :
    checkMatchStmt role outer okEnd errEnd contEnd postLocals postErrors = false := by
  simp [checkMatchStmt, hok, herr]

/-! ### Continuation evaluation semantics & agreement -/

/-- Outcome of executing one `match` arm: either it terminates the function
early (`early`), or it falls through with an updated outer state (`fallthrough`). -/
inductive ArmFlow (σ : Type) where
  | early (outcome : Except ArithError Int)
  | fallthrough (state : σ)
  deriving Repr

/-- Evaluate a `match` statement followed by continuation `cont`:
* selects `okArm v` when scrutinee is `.ok v`, or `errArm e` when `.error e`;
* if the selected arm returns `.early out`, returns `out` without running `cont`;
* if the selected arm returns `.fallthrough s'`, runs `cont s'`. -/
def evalMatchCont {σ : Type}
    (scrutinee : Except ArithError Int)
    (okArm : Int → σ → ArmFlow σ)
    (errArm : ArithError → σ → ArmFlow σ)
    (cont : σ → Except ArithError Int)
    (state : σ) : Except ArithError Int :=
  let armResult :=
    match scrutinee with
    | .ok v => okArm v state
    | .error e => errArm e state
  match armResult with
  | .early out => out
  | .fallthrough state' => cont state'

/-- When the scrutinee is `.ok v` and the `Ok` arm terminates early, the
continuation is skipped and the arm's outcome is returned. -/
theorem evalMatchCont_ok_early {σ : Type}
    (v : Int) (okArm : Int → σ → ArmFlow σ) (errArm : ArithError → σ → ArmFlow σ)
    (cont : σ → Except ArithError Int) (state : σ) (out : Except ArithError Int)
    (h : okArm v state = .early out) :
    evalMatchCont (.ok v) okArm errArm cont state = out := by
  simp [evalMatchCont, h]

/-- When the scrutinee is `.ok v` and the `Ok` arm falls through to `state'`,
the continuation executes on `state'`. -/
theorem evalMatchCont_ok_fallthrough {σ : Type}
    (v : Int) (okArm : Int → σ → ArmFlow σ) (errArm : ArithError → σ → ArmFlow σ)
    (cont : σ → Except ArithError Int) (state state' : σ)
    (h : okArm v state = .fallthrough state') :
    evalMatchCont (.ok v) okArm errArm cont state = cont state' := by
  simp [evalMatchCont, h]

/-- When the scrutinee is `.error e` and the `Err` arm terminates early, the
continuation is skipped and the arm's outcome is returned. -/
theorem evalMatchCont_err_early {σ : Type}
    (e : ArithError) (okArm : Int → σ → ArmFlow σ) (errArm : ArithError → σ → ArmFlow σ)
    (cont : σ → Except ArithError Int) (state : σ) (out : Except ArithError Int)
    (h : errArm e state = .early out) :
    evalMatchCont (.error e) okArm errArm cont state = out := by
  simp [evalMatchCont, h]

/-- When the scrutinee is `.error e` and the `Err` arm falls through to `state'`,
the continuation executes on `state'`. -/
theorem evalMatchCont_err_fallthrough {σ : Type}
    (e : ArithError) (okArm : Int → σ → ArmFlow σ) (errArm : ArithError → σ → ArmFlow σ)
    (cont : σ → Except ArithError Int) (state state' : σ)
    (h : errArm e state = .fallthrough state') :
    evalMatchCont (.error e) okArm errArm cont state = cont state' := by
  simp [evalMatchCont, h]

/-! ### Non-leakage of arm-local slots into continuation evaluation -/

/-- Read a slot from a flat frame environment (matching `Frame.locals`). -/
def readSlot (frame : List Int) (slot : Nat) : Option Int :=
  frame[slot]?

/-- **Non-leakage**: if `slot` is in scope in `postMatchScope outer postLocals
postErrors` and `slot < postLocals`, then `slot < outer.locals` (it cannot be
an arm-local slot), so two frames that agree on all outer slots `< outer.locals`
yield the exact same value at `slot`. -/
theorem wellScoped_postMatch_slot_is_outer
    (outer : Scope) (postLocals postErrors slot : Nat)
    (hin : (postMatchScope outer postLocals postErrors).localInScope slot = true) :
    slot < outer.locals := by
  simp only [postMatchScope, Scope.localInScope, closeRange, Bool.and_eq_true,
    Bool.not_eq_true', Bool.or_eq_false_iff, Bool.and_eq_false_iff,
    decide_eq_false_iff_not] at hin
  rcases hin with ⟨hltPost, _, hnotRange⟩
  rcases hnotRange with hnotGe | hnotLt
  · exact Nat.lt_of_not_le hnotGe
  · exact absurd (of_decide_eq_true hltPost) hnotLt

theorem wellScoped_continuation_ignores_arm_slots
    (outer : Scope) (postLocals postErrors slot : Nat)
    (frame₁ frame₂ : List Int)
    (hin : (postMatchScope outer postLocals postErrors).localInScope slot = true)
    (hagree : ∀ i, i < outer.locals → readSlot frame₁ i = readSlot frame₂ i) :
    readSlot frame₁ slot = readSlot frame₂ slot :=
  hagree slot (wellScoped_postMatch_slot_is_outer outer postLocals postErrors slot hin)

end QCore.ScalarMatchContinuation
