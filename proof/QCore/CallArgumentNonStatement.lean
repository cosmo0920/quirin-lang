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

/-! # Non-statement call-argument typed reads (card W44-CALL-ARGUMENT-NON-STATEMENT)

This module is the abstract Lean companion to conformance card
`W44-CALL-ARGUMENT-NON-STATEMENT`: extending W44's call-argument typed-read
admission (`legacy_call_argument_access.rs`) to contracted borrowed-argument
calls across all non-statement positions:

* `return` expressions (`return f(p->x);`, `return f(p->x) == 0;`)
* branch conditions (`if (f(p->x) == 0)`)
* `for` loop clauses (`for (init; cond; incr)`: `forInit`, `forCondition`,
  `forIncrement`).

Faithful C token/type extraction and the Rust-to-Lean correspondence remain
explicit review premises (standing constraint 28); this module proves the
fail-closed admission, obligation ordering, and base-liveness soundness
invariants of the unified non-statement rule:

1. **Fail-closed admission:** custody-taking parameter modes (`owned`,
   `consumed`, `released`, `releasedIfHeap`, `out`, `stored`, `removed`),
   uncontracted callees, untyped actuals, non-gate refusals, descriptor reads,
   and disallowed return-result modes are all refused (`lowerNonStatement = none`).
2. **Obligation ordering:** every admitted non-statement call emits its
   `checkBase` and `argumentReads` obligations strictly before `contractCall`
   (and before `returnExit` in return position).
3. **Base soundness:** any `released` base yields `useAfterRelease` (never
   `safe`), any `maybeNull` or `knownNull` base yields `unknown` (never
   `safe`), and only `liveNonNull` or `unbound` bases discharge (`safe`).
4. **Uniformity across positions:** `returnExpr`, `branchCondition`, `forInit`,
   `forCondition`, and `forIncrement` all enforce the same borrowed-actual
   admission and base-liveness obligations.
-/

namespace QCore.CallArgumentNonStatement

/-- Non-statement syntactic positions where a contracted call may carry typed
indirect actuals. -/
inductive NonStatementPosition where
  | returnWholeCall
  | returnScalarExpr
  | branchCondition
  | forInit
  | forCondition
  | forIncrement
  deriving DecidableEq, Repr

/-- Resource parameter custody mode at a callee's formal position. -/
inductive ParamMode where
  | borrowed
  | variadicTail
  | owned
  | consumed
  | released
  | releasedIfHeap
  | out
  | stored
  | removed
  | beyond
  deriving DecidableEq, Repr

/-- Contract standing of the callee. -/
inductive CalleeStanding where
  | contracted
  | uncontracted
  deriving DecidableEq, Repr

/-- Return-value custody class of the callee's contract. -/
inductive ResultClass where
  | none
  | owned
  | reallocated
  | derived
  | removed
  deriving DecidableEq, Repr

/-- Classification of an actual's indirect access shape. -/
inductive ActualShape where
  | typedScalarRead
  | typedPointerRead
  | typedMemberAddress
  | untyped
  deriving DecidableEq, Repr

/-- Abstract pointer state of a dereferenced base at the evaluation point. -/
inductive BaseState where
  | unbound
  | liveNonNull
  | maybeNull
  | knownNull
  | released
  deriving DecidableEq, Repr

/-- One actual expression at a non-statement call site. -/
structure CallActual where
  mode : ParamMode
  shape : ActualShape
  base : BaseState
  deriving DecidableEq, Repr

/-- A non-statement call site refused by the lexical indirect-access gate. -/
structure NonStatementCall where
  position : NonStatementPosition
  gateRefused : Bool
  readsDescriptor : Bool
  standing : CalleeStanding
  result : ResultClass
  actuals : List CallActual
  deriving DecidableEq, Repr

/-- Lowered instruction sequence emitted for an admitted non-statement call. -/
inductive LoweredStep where
  | checkBase : BaseState → LoweredStep
  | argumentReads : LoweredStep
  | contractCall : LoweredStep
  | returnExit : LoweredStep
  deriving DecidableEq, Repr

/-- Abstract transfer verdict for evaluating a lowered sequence. -/
inductive StepVerdict where
  | safe
  | unknown
  | useAfterRelease
  deriving DecidableEq, Repr

/-- Four-valued join over `StepVerdict` (`safe < unknown < useAfterRelease`). -/
def StepVerdict.join : StepVerdict → StepVerdict → StepVerdict
  | .useAfterRelease, _ => .useAfterRelease
  | _, .useAfterRelease => .useAfterRelease
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Premise 1: only `borrowed` and `variadicTail` positions admit a read. -/
def modeAdmits : ParamMode → Bool
  | .borrowed => true
  | .variadicTail => true
  | _ => false

/-- Whether a single actual is admitted: admitting mode and typed read shape. -/
def admitsActual (a : CallActual) : Bool :=
  modeAdmits a.mode && a.shape != .untyped

/-- Whether the callee's return custody class is accepted at `position`. -/
def positionAcceptsResult : NonStatementPosition → ResultClass → Bool
  | .returnWholeCall, .none => true
  | .returnWholeCall, .owned => true
  | .returnWholeCall, _ => false
  | .returnScalarExpr, .none => true
  | .returnScalarExpr, _ => false
  | .branchCondition, .none => true
  | .branchCondition, _ => false
  | .forCondition, .none => true
  | .forCondition, _ => false
  | .forInit, .none => true
  | .forInit, _ => false
  | .forIncrement, .none => true
  | .forIncrement, _ => false

/-- Full admission predicate for a non-statement call site. -/
def admitsCall (c : NonStatementCall) : Bool :=
  c.gateRefused
    && !c.readsDescriptor
    && c.standing == .contracted
    && positionAcceptsResult c.position c.result
    && !c.actuals.isEmpty
    && c.actuals.all admitsActual

/-- Lower an admitted non-statement call into its ordered instruction sequence,
or `none` (preserving the original refusal fail-closed). -/
def lowerNonStatement (c : NonStatementCall) : Option (List LoweredStep) :=
  if admitsCall c then
    let reads := c.actuals.map (fun a => LoweredStep.checkBase a.base)
    let tail :=
      match c.position with
      | .returnWholeCall | .returnScalarExpr =>
          [LoweredStep.argumentReads, LoweredStep.contractCall, LoweredStep.returnExit]
      | .branchCondition | .forInit | .forCondition | .forIncrement =>
          [LoweredStep.argumentReads, LoweredStep.contractCall]
    some (reads ++ tail)
  else
    none

/-- Transfer verdict of one lowered step. -/
def evalStep : LoweredStep → StepVerdict
  | .checkBase .unbound => .safe
  | .checkBase .liveNonNull => .safe
  | .checkBase .maybeNull => .unknown
  | .checkBase .knownNull => .unknown
  | .checkBase .released => .useAfterRelease
  | .argumentReads => .safe
  | .contractCall => .safe
  | .returnExit => .safe

/-- Transfer verdict of a lowered sequence (left-to-right join). -/
def evalTrace (steps : List LoweredStep) : StepVerdict :=
  steps.foldl (fun acc s => acc.join (evalStep s)) .safe

-- ============================================================================
-- 1. Fail-closed admission theorems
-- ============================================================================

theorem lowerNonStatement_some_iff (c : NonStatementCall) :
    (∃ steps, lowerNonStatement c = some steps) ↔ admitsCall c = true := by
  unfold lowerNonStatement
  cases h : admitsCall c <;> simp

theorem non_gate_refusal_stays_refused (c : NonStatementCall)
    (h : c.gateRefused = false) : lowerNonStatement c = none := by
  simp [lowerNonStatement, admitsCall, h]

theorem descriptor_read_refused (c : NonStatementCall)
    (h : c.readsDescriptor = true) : lowerNonStatement c = none := by
  simp [lowerNonStatement, admitsCall, h]

theorem uncontracted_callee_refused (c : NonStatementCall)
    (h : c.standing = .uncontracted) : lowerNonStatement c = none := by
  simp [lowerNonStatement, admitsCall, h]

theorem custody_position_refused (c : NonStatementCall) (a : CallActual)
    (hmem : a ∈ c.actuals) (hmode : modeAdmits a.mode = false) :
    lowerNonStatement c = none := by
  have hall : c.actuals.all admitsActual = false := by
    rw [List.all_eq_false]
    exact ⟨a, hmem, by simp [admitsActual, hmode]⟩
  simp [lowerNonStatement, admitsCall, hall]

theorem releasing_actual_refused (c : NonStatementCall) (a : CallActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .released) :
    lowerNonStatement c = none :=
  custody_position_refused c a hmem (by simp [hmode, modeAdmits])

theorem owned_actual_refused (c : NonStatementCall) (a : CallActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .owned) :
    lowerNonStatement c = none :=
  custody_position_refused c a hmem (by simp [hmode, modeAdmits])

theorem out_actual_refused (c : NonStatementCall) (a : CallActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .out) :
    lowerNonStatement c = none :=
  custody_position_refused c a hmem (by simp [hmode, modeAdmits])

theorem untyped_actual_refused (c : NonStatementCall) (a : CallActual)
    (hmem : a ∈ c.actuals) (hshape : a.shape = .untyped) :
    lowerNonStatement c = none := by
  have hall : c.actuals.all admitsActual = false := by
    rw [List.all_eq_false]
    exact ⟨a, hmem, by simp [admitsActual, hshape]⟩
  simp [lowerNonStatement, admitsCall, hall]

theorem reallocated_result_refused (c : NonStatementCall)
    (hres : c.result = .reallocated) : lowerNonStatement c = none := by
  have hpos : positionAcceptsResult c.position .reallocated = false := by
    cases c.position <;> rfl
  simp [lowerNonStatement, admitsCall, hres, hpos]

theorem admitted_actual_is_borrowed_or_tail (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps) (a : CallActual) (hmem : a ∈ c.actuals) :
    a.mode = .borrowed ∨ a.mode = .variadicTail := by
  have hadm : admitsCall c = true := (lowerNonStatement_some_iff c).mp ⟨steps, h⟩
  simp only [admitsCall, Bool.and_eq_true, List.all_eq_true] at hadm
  have ha : admitsActual a = true := hadm.2 a hmem
  have hm : modeAdmits a.mode = true := by
    simp [admitsActual] at ha
    exact ha.1
  cases hmode : a.mode <;> simp [hmode, modeAdmits] at hm
  · exact Or.inl rfl
  · exact Or.inr rfl

-- ============================================================================
-- 2. Obligation ordering theorems
-- ============================================================================

theorem reads_precede_call_in_non_return (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps)
    (hpos : c.position = .branchCondition ∨ c.position = .forInit
          ∨ c.position = .forCondition ∨ c.position = .forIncrement) :
    steps = c.actuals.map (fun a => LoweredStep.checkBase a.base)
            ++ [LoweredStep.argumentReads, LoweredStep.contractCall] := by
  unfold lowerNonStatement at h
  cases hadm : admitsCall c with
  | false => simp [hadm] at h
  | true =>
      simp [hadm] at h
      rcases hpos with hp | hp | hp | hp <;> simp [hp] at h <;> exact h.symm

theorem reads_precede_call_and_exit_in_return (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps)
    (hpos : c.position = .returnWholeCall ∨ c.position = .returnScalarExpr) :
    steps = c.actuals.map (fun a => LoweredStep.checkBase a.base)
            ++ [LoweredStep.argumentReads, LoweredStep.contractCall, LoweredStep.returnExit] := by
  unfold lowerNonStatement at h
  cases hadm : admitsCall c with
  | false => simp [hadm] at h
  | true =>
      simp [hadm] at h
      rcases hpos with hp | hp <;> simp [hp] at h <;> exact h.symm

-- ============================================================================
-- 3. Base-liveness and nullness soundness theorems
-- ============================================================================

private theorem join_safe_right (v : StepVerdict) : v.join .safe = v := by
  cases v <;> rfl

private theorem join_useAfterRelease_left (v : StepVerdict) :
    StepVerdict.useAfterRelease.join v = .useAfterRelease := by
  cases v <;> rfl

private theorem join_useAfterRelease_right (v : StepVerdict) :
    v.join .useAfterRelease = .useAfterRelease := by
  cases v <;> rfl

private theorem foldl_join_useAfterRelease (steps : List LoweredStep) :
    steps.foldl (fun (acc : StepVerdict) s => acc.join (evalStep s)) StepVerdict.useAfterRelease
      = StepVerdict.useAfterRelease := by
  induction steps with
  | nil => rfl
  | cons s rest ih =>
      simp only [List.foldl, join_useAfterRelease_left, ih]

private theorem foldl_join_ne_safe_of_acc_ne_safe (acc : StepVerdict) (hacc : acc ≠ .safe)
    (steps : List LoweredStep) :
    steps.foldl (fun a s => a.join (evalStep s)) acc ≠ .safe := by
  induction steps generalizing acc with
  | nil => exact hacc
  | cons s rest ih =>
      simp only [List.foldl]
      apply ih
      cases acc <;> cases evalStep s <;> simp [StepVerdict.join] at hacc ⊢

private theorem foldl_join_useAfterRelease_of_mem (acc : StepVerdict) (steps : List LoweredStep)
    (s : LoweredStep) (hmem : s ∈ steps) (heval : evalStep s = .useAfterRelease) :
    steps.foldl (fun a x => a.join (evalStep x)) acc = .useAfterRelease := by
  induction steps generalizing acc with
  | nil => cases hmem
  | cons hd tl ih =>
      simp only [List.foldl]
      cases hmem with
      | head =>
          rw [heval, join_useAfterRelease_right]
          exact foldl_join_useAfterRelease tl
      | tail _ htl =>
          exact ih (acc.join (evalStep hd)) htl

private theorem foldl_join_ne_safe_of_mem (acc : StepVerdict) (steps : List LoweredStep)
    (s : LoweredStep) (hmem : s ∈ steps) (heval : evalStep s ≠ .safe) :
    steps.foldl (fun a x => a.join (evalStep x)) acc ≠ .safe := by
  induction steps generalizing acc with
  | nil => cases hmem
  | cons hd tl ih =>
      simp only [List.foldl]
      cases hmem with
      | head =>
          apply foldl_join_ne_safe_of_acc_ne_safe
          cases acc <;> cases h : evalStep s <;> simp [StepVerdict.join] at heval ⊢
          · exact heval h
      | tail _ htl =>
          exact ih (acc.join (evalStep hd)) htl

private theorem foldl_join_safe_of_all_safe (steps : List LoweredStep)
    (hall : ∀ s ∈ steps, evalStep s = .safe) :
    steps.foldl (fun (a : StepVerdict) x => a.join (evalStep x)) StepVerdict.safe
      = StepVerdict.safe := by
  induction steps with
  | nil => rfl
  | cons hd tl ih =>
      simp only [List.foldl]
      have hhd : evalStep hd = .safe := hall hd (List.mem_cons_self ..)
      rw [hhd]
      change tl.foldl (fun (a : StepVerdict) x => a.join (evalStep x)) StepVerdict.safe
        = StepVerdict.safe
      exact ih (fun s hs => hall s (List.mem_cons_of_mem hd hs))

private theorem checkBase_mem_lowered (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps) (a : CallActual) (hmem : a ∈ c.actuals) :
    LoweredStep.checkBase a.base ∈ steps := by
  unfold lowerNonStatement at h
  cases hadm : admitsCall c with
  | false => simp [hadm] at h
  | true =>
      simp [hadm] at h
      rw [← h]
      exact List.mem_append_left _ (List.mem_map_of_mem hmem)

theorem released_base_is_accused (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps) (a : CallActual) (hmem : a ∈ c.actuals)
    (hrel : a.base = .released) :
    evalTrace steps = .useAfterRelease := by
  have hstep : LoweredStep.checkBase .released ∈ steps := by
    rw [← hrel]
    exact checkBase_mem_lowered c steps h a hmem
  exact foldl_join_useAfterRelease_of_mem .safe steps (.checkBase .released) hstep rfl

theorem unchecked_nullable_base_not_safe (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps) (a : CallActual) (hmem : a ∈ c.actuals)
    (hnull : a.base = .maybeNull) :
    evalTrace steps ≠ .safe := by
  have hstep : LoweredStep.checkBase .maybeNull ∈ steps := by
    rw [← hnull]
    exact checkBase_mem_lowered c steps h a hmem
  exact foldl_join_ne_safe_of_mem .safe steps (.checkBase .maybeNull) hstep (by decide)

theorem known_null_base_not_safe (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps) (a : CallActual) (hmem : a ∈ c.actuals)
    (hnull : a.base = .knownNull) :
    evalTrace steps ≠ .safe := by
  have hstep : LoweredStep.checkBase .knownNull ∈ steps := by
    rw [← hnull]
    exact checkBase_mem_lowered c steps h a hmem
  exact foldl_join_ne_safe_of_mem .safe steps (.checkBase .knownNull) hstep (by decide)

theorem live_or_unbound_bases_are_safe (c : NonStatementCall) (steps : List LoweredStep)
    (h : lowerNonStatement c = some steps)
    (hgood : ∀ a ∈ c.actuals, a.base = .liveNonNull ∨ a.base = .unbound) :
    evalTrace steps = .safe := by
  apply foldl_join_safe_of_all_safe
  unfold lowerNonStatement at h
  cases hadm : admitsCall c with
  | false => simp [hadm] at h
  | true =>
      simp [hadm] at h
      intro s hs
      rw [← h] at hs
      rcases List.mem_append.mp hs with hread | htail
      · rcases List.mem_map.mp hread with ⟨a, ha, rfl⟩
        rcases hgood a ha with hb | hb <;> simp [evalStep, hb]
      · cases hpos : c.position <;> simp [hpos] at htail
        all_goals
          rcases htail with rfl | rfl | rfl <;> rfl

-- ============================================================================
-- 4. Concrete witness examples across return, branch condition, and for clauses
-- ============================================================================

theorem return_borrowed_member_read_safe :
    ∃ steps,
      lowerNonStatement {
        position := .returnWholeCall
        gateRefused := true
        readsDescriptor := false
        standing := .contracted
        result := .none
        actuals := [{ mode := .borrowed, shape := .typedScalarRead, base := .liveNonNull }]
      } = some steps ∧ evalTrace steps = .safe := by
  exact ⟨_, rfl, rfl⟩

theorem branch_condition_borrowed_member_read_safe :
    ∃ steps,
      lowerNonStatement {
        position := .branchCondition
        gateRefused := true
        readsDescriptor := false
        standing := .contracted
        result := .none
        actuals := [{ mode := .borrowed, shape := .typedScalarRead, base := .liveNonNull }]
      } = some steps ∧ evalTrace steps = .safe := by
  exact ⟨_, rfl, rfl⟩

theorem for_init_borrowed_member_read_safe :
    ∃ steps,
      lowerNonStatement {
        position := .forInit
        gateRefused := true
        readsDescriptor := false
        standing := .contracted
        result := .none
        actuals := [{ mode := .borrowed, shape := .typedScalarRead, base := .liveNonNull }]
      } = some steps ∧ evalTrace steps = .safe := by
  exact ⟨_, rfl, rfl⟩

theorem for_condition_borrowed_member_read_safe :
    ∃ steps,
      lowerNonStatement {
        position := .forCondition
        gateRefused := true
        readsDescriptor := false
        standing := .contracted
        result := .none
        actuals := [{ mode := .borrowed, shape := .typedScalarRead, base := .liveNonNull }]
      } = some steps ∧ evalTrace steps = .safe := by
  exact ⟨_, rfl, rfl⟩

theorem for_increment_borrowed_member_read_safe :
    ∃ steps,
      lowerNonStatement {
        position := .forIncrement
        gateRefused := true
        readsDescriptor := false
        standing := .contracted
        result := .none
        actuals := [{ mode := .borrowed, shape := .typedScalarRead, base := .liveNonNull }]
      } = some steps ∧ evalTrace steps = .safe := by
  exact ⟨_, rfl, rfl⟩

end QCore.CallArgumentNonStatement
