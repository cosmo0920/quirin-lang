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

/-!
# Indirect reads handed to an uncontracted callee stay fail-closed
(card `W44-CALL-ARGUMENT-UNCONTRACTED`)

Formalizes the fail-closed conformance boundary for
`W44-CALL-ARGUMENT-UNCONTRACTED`: an indirect read (`s->count`, `arr[i]`,
`s->ptr`, `*p`, or a sub-object address `&s->field`) passed as an actual
argument to an uncontracted callee — a callee with neither a declared contract
nor a validated local summary nor a withheld declaration — must never be
admitted by the call-argument rule and must stay refused (non-`Safe`,
`Unknown` for an otherwise clean function, with or without tracked allocations
in the caller), whereas passing a recognised indirect read at a declared
`Borrowed` position or variadic data tail of a contracted/summarised callee
is admitted and can certify `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_call_argument_access.rs`
  (`Position`, `Position::of`, `Position::admits`, `candidate_arguments`,
  `probe_call_arguments`, `call_argument_access`)
* `crates/qcore-c-gateway/src/legacy_uncontracted_access.rs`
  (rule 12k: `uncontracted_access_attribution`,
  `uncontracted_return_attribution`, `uncontracted_refusal`)
* `crates/qcore-c-gateway/src/legacy_return_call_access.rs`
  (`return_call_argument_access`)
* `crates/qcore-c-gateway/tests/call_argument_uncontracted.rs`

Key invariants proved:
1. **Uncontracted position never admits:**
   for an uncontracted callee, `positionOf .uncontracted index = .uncontracted`
   and `(positionOf .uncontracted index).admits = false`, so `admittedActuals`
   is always empty regardless of the indirect-read shape (`s->count`,
   `arr[i]`, `s->ptr`, `*p`, `&s->field`).
2. **Fail-closed statement and function verdict:**
   `classifyCallWithIndirectActuals` never returns `.admittedContractCall` for
   an uncontracted callee; its verdict contribution is always `.unknown`, and
   no enclosing function can certify `.safe` (whether or not the caller holds
   tracked allocations, and in both statement and whole-call return forms).
3. **Rule 12k named re-attribution is verdict-preserving:**
   whether rule 12k re-attributes the lexical gate refusal
   (`indirect memory access is outside the resource projection`) to
   ``call to uncontracted function `F` `` or keeps the gate refusal, the
   verdict contribution stays `.unknown` and never promotes to `.safe`.
4. **Custody-taking positions stay refused:**
   a non-`Borrowed` custody parameter (`Owned`, `Consumed`, `Released`, `Out`,
   `Stored`, `Removed`) never satisfies `ArgPosition.admits`.
5. **Positive admission boundary:**
   passing a recognised indirect read (`s->count`, `arr[i]`, `s->ptr`, `*p`)
   at a declared `Borrowed` position or variadic data tail of a contracted or
   summarised callee is admitted and certifies `.safe` in a clean function.
-/

namespace QCore.CallArgumentUncontracted

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Indirect-read actual shapes, contract standing, and positions -/

/-- Indirect-read actual-argument shapes exercised by W44. -/
inductive ActualReadShape where
  /-- Scalar member read (`s->count`, `s.count`). -/
  | scalarMember
  /-- Subscript read (`arr[i]`). -/
  | subscript
  /-- Pointer member read (`s->ptr`, `s.ptr`). -/
  | pointerMember
  /-- Unary pointer dereference (`*p`). -/
  | deref
  /-- Non-pointer sub-object address (`&s->field`, `&arr[i]`). -/
  | subobjectAddress
  deriving DecidableEq, Repr

/-- Mirror of `ResourceParameterMode`. -/
inductive ParamMode where
  | borrowed
  | owned
  | consumed
  | released
  | out_
  | stored
  | removed
  deriving DecidableEq, Repr

/-- Contract standing of a direct callee at a call site. -/
inductive CalleeStanding where
  /-- Externally declared resource contract (`self.contracts.contract(callee)`). -/
  | declaredContract (params : List ParamMode) (variadicTail : Bool)
  /-- Validated local lifetime summary (`self.contracts.lifetime_summary(callee)`). -/
  | validatedSummary (params : List ParamMode)
  /-- Withheld retaining declaration (`self.contracts.retaining_contract(callee)`). -/
  | withheldContract (params : List ParamMode)
  /-- No contract, summary, or withheld declaration in force. -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Mirror of `legacy_call_argument_access.rs::Position`. -/
inductive ArgPosition where
  | borrowed
  | tail
  | custody (mode : ParamMode)
  | beyond
  | uncontracted
  deriving DecidableEq, Repr

/-- Classify parameter mode at `index` under `params` and `variadicTail`,
    mirroring `legacy_call_argument_access.rs::Position::of`. -/
def positionOfParams (params : List ParamMode) (variadicTail : Bool) (index : Nat) : ArgPosition :=
  match params[index]? with
  | some .borrowed => .borrowed
  | some mode => .custody mode
  | none => if variadicTail then .tail else .beyond

/-- Classify argument position `index` for a callee with `standing`,
    mirroring `candidate_arguments` in `legacy_call_argument_access.rs`. -/
def positionOf (standing : CalleeStanding) (index : Nat) : ArgPosition :=
  match standing with
  | .declaredContract params variadicTail => positionOfParams params variadicTail index
  | .validatedSummary params => positionOfParams params false index
  | .withheldContract params => positionOfParams params false index
  | .uncontracted => .uncontracted

/-- Mirror of `legacy_call_argument_access.rs::Position::admits`:
    only a declared `Borrowed` position or a declared variadic data tail
    admits an indirect read. -/
def ArgPosition.admits : ArgPosition → Bool
  | .borrowed => true
  | .tail => true
  | .custody _ => false
  | .beyond => false
  | .uncontracted => false

theorem uncontracted_position_is_uncontracted (index : Nat) :
    positionOf .uncontracted index = .uncontracted := rfl

theorem uncontracted_position_never_admits (index : Nat) :
    (positionOf .uncontracted index).admits = false := rfl

theorem custody_position_never_admits (mode : ParamMode) :
    (ArgPosition.custody mode).admits = false := rfl

theorem beyond_position_never_admits :
    ArgPosition.beyond.admits = false := rfl

theorem borrowed_position_admits :
    ArgPosition.borrowed.admits = true := rfl

theorem tail_position_admits :
    ArgPosition.tail.admits = true := rfl

/-! ## 3. Call-argument probe, rule 12k attribution, and verdict composition -/

/-- A call statement (or whole-call return) whose actual arguments contain at
    least one indirect memory read refused by the lexical gate. -/
structure CallSite where
  callee : String
  standing : CalleeStanding
  /-- Indirect-reading actuals `(argumentIndex, readShape)`. -/
  actuals : List (Nat × ActualReadShape)
  /-- Whether the enclosing caller also holds tracked heap/resource custody. -/
  hasTrackedAllocation : Bool
  /-- `true` for a whole-call `return f(args);`, `false` for a call statement. -/
  returnForm : Bool
  deriving DecidableEq, Repr

/-- Actuals admitted by `candidate_arguments` (`position.admits()`). -/
def admittedActuals (site : CallSite) : List (Nat × ActualReadShape) :=
  site.actuals.filter (fun entry => (positionOf site.standing entry.1).admits)

/-- Every indirect-reading actual at `site` sits at an admitting position, and
    there is at least one such actual. -/
def allActualsAdmitted (site : CallSite) : Bool :=
  !site.actuals.isEmpty &&
    site.actuals.all (fun entry => (positionOf site.standing entry.1).admits)

/-- Exact refusal description emitted by the lexical indirect-access gate. -/
def gateRefusalDescription : String :=
  "indirect memory access is outside the resource projection"

/-- Exact refusal description emitted by rule 12k (`legacy_uncontracted_access.rs::uncontracted_refusal`). -/
def uncontractedRefusalDescription (callee : String) : String :=
  "call to uncontracted function `" ++ callee ++ "`"

/-- Outcome of classifying a gate-refused call carrying indirect-reading actuals. -/
inductive StatementOutcome where
  | admittedContractCall (callee : String) (reads : List ActualReadShape)
  | refusedGate
  | refusedUncontracted (callee : String)
  deriving DecidableEq, Repr

/-- Diagnostic text of a refused outcome (`none` when admitted). -/
def StatementOutcome.refusalDescription : StatementOutcome → Option String
  | .admittedContractCall _ _ => none
  | .refusedGate => some gateRefusalDescription
  | .refusedUncontracted callee => some (uncontractedRefusalDescription callee)

/-- Combined classification mirroring `Parser::call_argument_access` (W44)
    followed by `Parser::uncontracted_access_attribution` /
    `Parser::uncontracted_return_attribution` (rule 12k). -/
def classifyCallWithIndirectActuals
    (site : CallSite)
    (rule12kRecognisesAll : Bool) : StatementOutcome :=
  match site.standing with
  | .uncontracted =>
      if rule12kRecognisesAll then
        .refusedUncontracted site.callee
      else
        .refusedGate
  | .declaredContract _ _ | .validatedSummary _ | .withheldContract _ =>
      if allActualsAdmitted site then
        .admittedContractCall site.callee (site.actuals.map Prod.snd)
      else
        .refusedGate

/-- Verdict contribution of one classified call statement. -/
def outcomeStatus : StatementOutcome → AnalysisStatus
  | .admittedContractCall _ _ => .safe
  | .refusedGate => .unknown
  | .refusedUncontracted _ => .unknown

/-- Whole-function verdict obtained by joining the rest of the function's
    status `bodyStatus` with the call's verdict contribution. -/
def functionStatus (bodyStatus : AnalysisStatus) (outcome : StatementOutcome) : AnalysisStatus :=
  joinStatus bodyStatus (outcomeStatus outcome)

/-! ## 4. Core fail-closed soundness theorems -/

/-- For any uncontracted callee, `admittedActuals` is always empty. -/
theorem uncontracted_admittedActuals_empty
    (site : CallSite)
    (hUncontracted : site.standing = .uncontracted) :
    admittedActuals site = [] := by
  unfold admittedActuals
  rw [hUncontracted]
  simp [positionOf, ArgPosition.admits]

/-- For any uncontracted callee, `allActualsAdmitted` is `false` whenever at
    least one indirect-reading actual is present. -/
theorem uncontracted_allActualsAdmitted_false
    (site : CallSite)
    (hUncontracted : site.standing = .uncontracted)
    (hNonEmpty : site.actuals ≠ []) :
    allActualsAdmitted site = false := by
  cases hAct : site.actuals with
  | nil => exact False.elim (hNonEmpty hAct)
  | cons head tail =>
      simp [allActualsAdmitted, hAct, hUncontracted, positionOf, ArgPosition.admits]

/-- An uncontracted call with indirect-reading actuals is never admitted. -/
theorem uncontracted_call_never_admitted
    (site : CallSite)
    (rule12kRecognisesAll : Bool)
    (hUncontracted : site.standing = .uncontracted)
    (c : String)
    (reads : List ActualReadShape) :
    classifyCallWithIndirectActuals site rule12kRecognisesAll ≠
      .admittedContractCall c reads := by
  unfold classifyCallWithIndirectActuals
  rw [hUncontracted]
  cases rule12kRecognisesAll <;> simp

/-- An uncontracted call with indirect-reading actuals always contributes
    `.unknown`. -/
theorem uncontracted_call_status_unknown
    (site : CallSite)
    (rule12kRecognisesAll : Bool)
    (hUncontracted : site.standing = .uncontracted) :
    outcomeStatus (classifyCallWithIndirectActuals site rule12kRecognisesAll) = .unknown := by
  unfold classifyCallWithIndirectActuals
  rw [hUncontracted]
  cases rule12kRecognisesAll <;> rfl

/-- No function containing an uncontracted call with indirect-reading actuals
    can certify `.safe`, regardless of `bodyStatus`, `hasTrackedAllocation`,
    or `returnForm`. -/
theorem uncontracted_call_function_never_safe
    (bodyStatus : AnalysisStatus)
    (site : CallSite)
    (rule12kRecognisesAll : Bool)
    (hUncontracted : site.standing = .uncontracted) :
    functionStatus bodyStatus (classifyCallWithIndirectActuals site rule12kRecognisesAll) ≠
      .safe := by
  unfold functionStatus
  rw [uncontracted_call_status_unknown site rule12kRecognisesAll hUncontracted]
  exact joinStatus_unknown_never_safe bodyStatus

/-- An otherwise clean function calling an uncontracted callee with indirect
    reads has verdict `.unknown`. -/
theorem clean_function_with_uncontracted_call_is_unknown
    (site : CallSite)
    (rule12kRecognisesAll : Bool)
    (hUncontracted : site.standing = .uncontracted) :
    functionStatus .safe (classifyCallWithIndirectActuals site rule12kRecognisesAll) = .unknown := by
  unfold functionStatus
  rw [uncontracted_call_status_unknown site rule12kRecognisesAll hUncontracted]
  rfl

/-- Rule 12k attribution (`rule12kRecognisesAll = true` vs `false`) preserves
    the `.unknown` verdict of an uncontracted call and changes only the
    refusal description. -/
theorem rule12k_attribution_preserves_unknown
    (site : CallSite)
    (hUncontracted : site.standing = .uncontracted) :
    outcomeStatus (classifyCallWithIndirectActuals site true) =
      outcomeStatus (classifyCallWithIndirectActuals site false) ∧
    outcomeStatus (classifyCallWithIndirectActuals site true) = .unknown ∧
    (classifyCallWithIndirectActuals site true).refusalDescription =
      some (uncontractedRefusalDescription site.callee) ∧
    (classifyCallWithIndirectActuals site false).refusalDescription =
      some gateRefusalDescription := by
  rw [uncontracted_call_status_unknown site true hUncontracted,
      uncontracted_call_status_unknown site false hUncontracted]
  refine ⟨rfl, rfl, ?_, ?_⟩
  · simp [classifyCallWithIndirectActuals, hUncontracted, StatementOutcome.refusalDescription]
  · simp [classifyCallWithIndirectActuals, hUncontracted, StatementOutcome.refusalDescription]

/-! ## 5. Shape-specific negative fail-closed controls -/

/-- Passing `s->count` to an uncontracted callee never certifies `.safe`. -/
theorem scalarMember_uncontracted_never_safe
    (callee : String) (tracked ret : Bool) (bodyStatus : AnalysisStatus) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .uncontracted
      actuals := [(0, .scalarMember)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus bodyStatus (classifyCallWithIndirectActuals site r12k) ≠ .safe := by
  intro site
  exact uncontracted_call_function_never_safe bodyStatus site r12k rfl

/-- Passing `arr[i]` to an uncontracted callee never certifies `.safe`. -/
theorem subscript_uncontracted_never_safe
    (callee : String) (tracked ret : Bool) (bodyStatus : AnalysisStatus) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .uncontracted
      actuals := [(0, .subscript)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus bodyStatus (classifyCallWithIndirectActuals site r12k) ≠ .safe := by
  intro site
  exact uncontracted_call_function_never_safe bodyStatus site r12k rfl

/-- Passing `s->ptr` to an uncontracted callee never certifies `.safe`. -/
theorem pointerMember_uncontracted_never_safe
    (callee : String) (tracked ret : Bool) (bodyStatus : AnalysisStatus) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .uncontracted
      actuals := [(0, .pointerMember)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus bodyStatus (classifyCallWithIndirectActuals site r12k) ≠ .safe := by
  intro site
  exact uncontracted_call_function_never_safe bodyStatus site r12k rfl

/-- Passing `*p` to an uncontracted callee never certifies `.safe`. -/
theorem deref_uncontracted_never_safe
    (callee : String) (tracked ret : Bool) (bodyStatus : AnalysisStatus) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .uncontracted
      actuals := [(0, .deref)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus bodyStatus (classifyCallWithIndirectActuals site r12k) ≠ .safe := by
  intro site
  exact uncontracted_call_function_never_safe bodyStatus site r12k rfl

/-! ## 6. Positive admission boundary controls -/

/-- Passing `s->count` to a contracted callee at a `Borrowed` position admits. -/
theorem contracted_borrowed_scalarMember_admits
    (callee : String) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.borrowed] false
      actuals := [(0, .scalarMember)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    classifyCallWithIndirectActuals site r12k =
      .admittedContractCall callee [.scalarMember] := by
  rfl

/-- Passing `s->count` to a contracted callee at a `Borrowed` position certifies `.safe`
    in an otherwise clean function. -/
theorem contracted_borrowed_scalarMember_certifies_safe
    (callee : String) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.borrowed] false
      actuals := [(0, .scalarMember)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus .safe (classifyCallWithIndirectActuals site r12k) = .safe := by
  rfl

/-- Passing `arr[i]` to a contracted callee at a `Borrowed` position admits. -/
theorem contracted_borrowed_subscript_admits
    (callee : String) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.borrowed] false
      actuals := [(0, .subscript)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    classifyCallWithIndirectActuals site r12k =
      .admittedContractCall callee [.subscript] := by
  rfl

/-- Passing `arr[i]` to a contracted callee at a `Borrowed` position certifies `.safe`
    in an otherwise clean function. -/
theorem contracted_borrowed_subscript_certifies_safe
    (callee : String) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.borrowed] false
      actuals := [(0, .subscript)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    functionStatus .safe (classifyCallWithIndirectActuals site r12k) = .safe := by
  rfl

/-- Passing an indirect read beyond the declared parameter vector of a
    contracted variadic data-tail callee admits and certifies `.safe`. -/
theorem contracted_variadic_tail_certifies_safe
    (callee : String) (shape : ActualReadShape) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.borrowed] true
      actuals := [(1, shape)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    classifyCallWithIndirectActuals site r12k = .admittedContractCall callee [shape] ∧
    functionStatus .safe (classifyCallWithIndirectActuals site r12k) = .safe := by
  exact ⟨rfl, rfl⟩

/-- Passing an indirect read at a `Borrowed` position of a validated local
    summary admits and certifies `.safe`. -/
theorem summarised_borrowed_certifies_safe
    (callee : String) (shape : ActualReadShape) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .validatedSummary [.borrowed]
      actuals := [(0, shape)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    classifyCallWithIndirectActuals site r12k = .admittedContractCall callee [shape] ∧
    functionStatus .safe (classifyCallWithIndirectActuals site r12k) = .safe := by
  exact ⟨rfl, rfl⟩

/-- Passing an indirect read at a custody-taking position (`Released`) of a
    contracted callee is refused by the position gate and stays `.unknown`. -/
theorem contracted_released_position_stays_unknown
    (callee : String) (shape : ActualReadShape) (tracked ret : Bool) (r12k : Bool) :
    let site : CallSite := {
      callee := callee
      standing := .declaredContract [.released] false
      actuals := [(0, shape)]
      hasTrackedAllocation := tracked
      returnForm := ret
    }
    classifyCallWithIndirectActuals site r12k = .refusedGate ∧
    functionStatus .safe (classifyCallWithIndirectActuals site r12k) = .unknown := by
  exact ⟨rfl, rfl⟩

/-! ## 7. Concrete conformance witness -/

/-- Concrete end-to-end conformance witness matching
    `crates/qcore-c-gateway/tests/call_argument_uncontracted.rs`:
    1. `uncontracted_int(s->count)` without tracked allocation → `.unknown`
    2. `uncontracted_int(arr[i])` with tracked allocation → `.unknown`
    3. `uncontracted_ptr(s->ptr)` without tracked allocation → `.unknown`
    4. `uncontracted_int(*p)` with tracked allocation → `.unknown`
    5. `r_use_int(s->count)` (contracted `Borrowed`) → `.safe`
    6. `r_use_int(arr[i])` (contracted `Borrowed`) → `.safe` -/
theorem concrete_call_argument_uncontracted_witness :
    let negMember : CallSite := {
      callee := "uncontracted_int", standing := .uncontracted,
      actuals := [(0, .scalarMember)], hasTrackedAllocation := false, returnForm := false
    }
    let negSubscript : CallSite := {
      callee := "uncontracted_int", standing := .uncontracted,
      actuals := [(0, .subscript)], hasTrackedAllocation := true, returnForm := false
    }
    let negPtrMember : CallSite := {
      callee := "uncontracted_ptr", standing := .uncontracted,
      actuals := [(0, .pointerMember)], hasTrackedAllocation := false, returnForm := false
    }
    let negDeref : CallSite := {
      callee := "uncontracted_int", standing := .uncontracted,
      actuals := [(0, .deref)], hasTrackedAllocation := true, returnForm := false
    }
    let posMember : CallSite := {
      callee := "r_use_int", standing := .declaredContract [.borrowed] false,
      actuals := [(0, .scalarMember)], hasTrackedAllocation := true, returnForm := false
    }
    let posSubscript : CallSite := {
      callee := "r_use_int", standing := .declaredContract [.borrowed] false,
      actuals := [(0, .subscript)], hasTrackedAllocation := false, returnForm := false
    }
    functionStatus .safe (classifyCallWithIndirectActuals negMember true) = .unknown ∧
    functionStatus .safe (classifyCallWithIndirectActuals negSubscript true) = .unknown ∧
    functionStatus .safe (classifyCallWithIndirectActuals negPtrMember true) = .unknown ∧
    functionStatus .safe (classifyCallWithIndirectActuals negDeref true) = .unknown ∧
    functionStatus .safe (classifyCallWithIndirectActuals posMember true) = .safe ∧
    functionStatus .safe (classifyCallWithIndirectActuals posSubscript true) = .safe := by
  decide

end QCore.CallArgumentUncontracted
