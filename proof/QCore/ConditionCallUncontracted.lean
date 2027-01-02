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
# Uncontracted calls in controlling expressions stay fail-closed
(card `W44-CONDITION-CALL-UNCONTRACTED`)

Formalizes the fail-closed conformance boundary for
`W44-CONDITION-CALL-UNCONTRACTED`: a controlling expression (`if`, `while`,
`for`, `do-while`, or `switch`, including short-circuit `&&`/`||`, negation `!`,
and ternary `?:` trees) that invokes an uncontracted function — a callee with
neither a declared contract nor a validated local summary — must stay refused
(non-`Safe`, `Unknown` for an otherwise clean function), while a controlling
expression whose calls are all contracted or summarised with non-custody results
and custody-neutral residuals is admitted and can certify `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
  (`Tree`, `Position`, `Refusal::CallRefused`, `planned_condition`)
* `crates/qcore-c-gateway/src/legacy_condition_leaf_reads.rs`
  (rule 63 (2): `named_uncontracted_refusal`, `attributed_description`,
  `names_a_function`)
* `crates/qcore-c-gateway/src/legacy_condition_routes.rs`
  (`supported_expression`, `condition_call_instruction`, `condition_access`)
* `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`
  (fail-closed `LegacyInstruction::Unknown` fallback for branch, loop,
  for-loop, and do-while conditions)
* `crates/qcore-c-gateway/tests/condition_call_uncontracted.rs`

Key invariants proved:
1. **Uncontracted call refusal across all positions and connectives:**
   if any leaf of a controlling expression contains a direct call whose
   standing is `.uncontracted`, `allCallsAdmitted` is `false`,
   `classifyCondition` never returns `.admitted`, its verdict contribution is
   always `.unknown`, and no enclosing function can certify `.safe`.
2. **Short-circuit and ternary fail-closedness:**
   an uncontracted call on the right-hand side of `&&` or `||`, or inside any
   arm of `?:`, refuses the entire controlling expression.
3. **Rule 63 (2) named attribution is verdict-preserving:**
   attributing the first uncontracted function callee `F` as
   ``call to uncontracted function `F` in <position> condition`` keeps the
   outcome `.unknown` (never moves a verdict); a call through a function-pointer
   object (`isFunction = false`) keeps the generic position refusal, still
   `.unknown`.
4. **Positive admission boundary:**
   a controlling expression whose direct calls all carry a declared contract
   or a validated local summary, return no custody result, and have neutral
   residuals is admitted and certifies `.safe` in a clean function across `if`,
   `while`, `for`, `do-while`, and `&&`/`||`/`?:`.
-/

namespace QCore.ConditionCallUncontracted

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

/-! ## 2. Controlling-expression positions and Rule 63 (2) attribution -/

/-- Mirror of `legacy_condition_desugar.rs::Position`. -/
inductive ConditionPosition where
  | branch
  | loop_
  | forLoop
  | doWhile
  | switch_
  deriving DecidableEq, Repr

/-- Position suffix used by `legacy_condition_leaf_reads.rs::attributed_description`. -/
def positionSuffix : ConditionPosition → Option String
  | .branch => some "branch condition"
  | .loop_ => some "loop condition"
  | .forLoop => some "for-loop condition"
  | .doWhile => some "do-while condition"
  | .switch_ => none

/-- Exact diagnostic text emitted by rule 63 (2) (`named_uncontracted_refusal`)
    for a direct call to an uncontracted function `callee` at `pos`. -/
def attributedDescription (callee : String) (pos : ConditionPosition) : Option String :=
  match positionSuffix pos with
  | some suffix => some ("call to uncontracted function `" ++ callee ++ "` in " ++ suffix)
  | none => none

theorem attributedDescription_branch (callee : String) :
    attributedDescription callee .branch =
      some ("call to uncontracted function `" ++ callee ++ "` in " ++ "branch condition") := rfl

theorem attributedDescription_loop (callee : String) :
    attributedDescription callee .loop_ =
      some ("call to uncontracted function `" ++ callee ++ "` in " ++ "loop condition") := rfl

theorem attributedDescription_forLoop (callee : String) :
    attributedDescription callee .forLoop =
      some ("call to uncontracted function `" ++ callee ++ "` in " ++ "for-loop condition") := rfl

theorem attributedDescription_doWhile (callee : String) :
    attributedDescription callee .doWhile =
      some ("call to uncontracted function `" ++ callee ++ "` in " ++ "do-while condition") := rfl

theorem attributedDescription_switch_none (callee : String) :
    attributedDescription callee .switch_ = none := rfl

/-! ## 3. Direct calls and controlling-expression Boolean trees -/

/-- Contract standing of a direct callee inside a controlling expression. -/
inductive CalleeStanding where
  | declaredContract
  | validatedSummary
  | uncontracted
  deriving DecidableEq, Repr

/-- A direct call appearing inside a controlling-expression leaf. -/
structure DirectCall where
  callee : String
  standing : CalleeStanding
  /-- Mirrors `legacy_condition_leaf_reads.rs::names_a_function`: `true` for a
      function identifier, `false` for a function-pointer object. -/
  isFunction : Bool
  /-- `true` when the call returns an owned/reallocated/descriptor custody
      result that a controlling-expression leaf refuses. -/
  custodyResult : Bool
  deriving DecidableEq, Repr

/-- Whether a direct call has an established contract or validated summary. -/
def DirectCall.isContracted (c : DirectCall) : Bool :=
  match c.standing with
  | .declaredContract => true
  | .validatedSummary => true
  | .uncontracted => false

/-- Whether a direct call is admitted in a controlling-expression leaf. -/
def DirectCall.isAdmitted (c : DirectCall) : Bool :=
  c.isContracted && !c.custodyResult

/-- Mirror of `legacy_condition_desugar.rs::Tree`. -/
inductive ConditionExpr where
  | leaf (calls : List DirectCall) (neutralResidual : Bool)
  | and_ (lhs rhs : ConditionExpr)
  | or_ (lhs rhs : ConditionExpr)
  | not_ (inner : ConditionExpr)
  | ternary (cond thenArm elseArm : ConditionExpr)
  deriving DecidableEq, Repr

/-- Every leaf has a custody-neutral residual and every direct call is
    contracted/summarised with no custody result. -/
def ConditionExpr.allCallsAdmitted : ConditionExpr → Bool
  | .leaf calls neutralResidual =>
      neutralResidual && calls.all DirectCall.isAdmitted
  | .and_ lhs rhs => lhs.allCallsAdmitted && rhs.allCallsAdmitted
  | .or_ lhs rhs => lhs.allCallsAdmitted && rhs.allCallsAdmitted
  | .not_ inner => inner.allCallsAdmitted
  | .ternary cond thenArm elseArm =>
      cond.allCallsAdmitted && thenArm.allCallsAdmitted && elseArm.allCallsAdmitted

/-- Whether any leaf in the controlling expression calls an uncontracted
    callee. -/
def ConditionExpr.hasUncontractedCall : ConditionExpr → Bool
  | .leaf calls _ => calls.any (fun c => c.standing == .uncontracted)
  | .and_ lhs rhs => lhs.hasUncontractedCall || rhs.hasUncontractedCall
  | .or_ lhs rhs => lhs.hasUncontractedCall || rhs.hasUncontractedCall
  | .not_ inner => inner.hasUncontractedCall
  | .ternary cond thenArm elseArm =>
      cond.hasUncontractedCall || thenArm.hasUncontractedCall || elseArm.hasUncontractedCall

/-- Left-to-right scan for the first uncontracted function call in a leaf,
    mirroring `named_uncontracted_refusal` (`legacy_condition_leaf_reads.rs`). -/
def firstUncontractedInList : List DirectCall → Option String
  | [] => none
  | c :: rest =>
      match c.standing with
      | .uncontracted =>
          if c.isFunction then some c.callee else none
      | .declaredContract | .validatedSummary =>
          firstUncontractedInList rest

/-- Left-to-right scan across the controlling-expression tree for the first
    uncontracted function callee eligible for rule 63 (2) named attribution. -/
def ConditionExpr.firstUncontractedFunction : ConditionExpr → Option String
  | .leaf calls _ => firstUncontractedInList calls
  | .and_ lhs rhs =>
      match lhs.firstUncontractedFunction with
      | some f => some f
      | none => rhs.firstUncontractedFunction
  | .or_ lhs rhs =>
      match lhs.firstUncontractedFunction with
      | some f => some f
      | none => rhs.firstUncontractedFunction
  | .not_ inner => inner.firstUncontractedFunction
  | .ternary cond thenArm elseArm =>
      match cond.firstUncontractedFunction with
      | some f => some f
      | none =>
          match thenArm.firstUncontractedFunction with
          | some f => some f
          | none => elseArm.firstUncontractedFunction

/-! ## 4. Controlling-expression classification and verdict composition -/

/-- Outcome of classifying a controlling expression at `pos`. -/
inductive ConditionOutcome where
  | admitted
  | refusedUncontracted (callee : String) (pos : ConditionPosition)
  | refusedGeneric (pos : ConditionPosition)
  deriving DecidableEq, Repr

/-- Combined classification mirroring `planned_condition` (rule 5h) followed by
    `condition_leaf_reads` / `named_uncontracted_refusal` (rule 63 (2)) and the
    generic `LegacyInstruction::Unknown` fallback (`legacy_cfg_builder.rs`). -/
def classifyCondition (pos : ConditionPosition) (expr : ConditionExpr) : ConditionOutcome :=
  if expr.allCallsAdmitted then
    .admitted
  else
    match positionSuffix pos, expr.firstUncontractedFunction with
    | some _, some callee => .refusedUncontracted callee pos
    | _, _ => .refusedGeneric pos

/-- Verdict contributed by a controlling-expression outcome. Both refusal
    variants lower to `LegacyInstruction::Unknown`. -/
def outcomeStatus : ConditionOutcome → AnalysisStatus
  | .admitted => .safe
  | .refusedUncontracted _ _ => .unknown
  | .refusedGeneric _ => .unknown

/-- Resulting verdict of an enclosing function whose non-condition body has
    status `bodyStatus` and whose controlling expression at `pos` is `expr`. -/
def functionStatus
    (bodyStatus : AnalysisStatus)
    (pos : ConditionPosition)
    (expr : ConditionExpr) : AnalysisStatus :=
  joinStatus bodyStatus (outcomeStatus (classifyCondition pos expr))

/-! ## 5. Core fail-closed soundness theorems -/

private theorem list_all_admitted_false_of_any_uncontracted
    (calls : List DirectCall)
    (h : calls.any (fun c => c.standing == .uncontracted) = true) :
    calls.all DirectCall.isAdmitted = false := by
  induction calls with
  | nil => simp at h
  | cons c rest ih =>
      simp only [List.any_cons, Bool.or_eq_true] at h
      simp only [List.all_cons, Bool.and_eq_false_iff]
      cases h with
      | inl hc =>
          left
          have hstand : c.standing = .uncontracted := by simpa using hc
          simp [DirectCall.isAdmitted, DirectCall.isContracted, hstand]
      | inr hrest =>
          right
          exact ih hrest

/-- Any controlling expression containing an uncontracted call in any leaf
    fails `allCallsAdmitted`. -/
theorem uncontracted_call_never_admitted
    (expr : ConditionExpr)
    (h : expr.hasUncontractedCall = true) :
    expr.allCallsAdmitted = false := by
  induction expr with
  | leaf calls neutralResidual =>
      simp only [ConditionExpr.hasUncontractedCall] at h
      simp only [ConditionExpr.allCallsAdmitted, Bool.and_eq_false_iff]
      right
      exact list_all_admitted_false_of_any_uncontracted calls h
  | and_ lhs rhs ihL ihR =>
      simp only [ConditionExpr.hasUncontractedCall, Bool.or_eq_true] at h
      simp only [ConditionExpr.allCallsAdmitted, Bool.and_eq_false_iff]
      cases h with
      | inl hl => exact Or.inl (ihL hl)
      | inr hr => exact Or.inr (ihR hr)
  | or_ lhs rhs ihL ihR =>
      simp only [ConditionExpr.hasUncontractedCall, Bool.or_eq_true] at h
      simp only [ConditionExpr.allCallsAdmitted, Bool.and_eq_false_iff]
      cases h with
      | inl hl => exact Or.inl (ihL hl)
      | inr hr => exact Or.inr (ihR hr)
  | not_ inner ih =>
      simp only [ConditionExpr.hasUncontractedCall] at h
      simp only [ConditionExpr.allCallsAdmitted]
      exact ih h
  | ternary cond thenArm elseArm ihC ihT ihE =>
      simp only [ConditionExpr.hasUncontractedCall, Bool.or_eq_true] at h
      simp only [ConditionExpr.allCallsAdmitted, Bool.and_eq_false_iff]
      cases h with
      | inl hct =>
          cases hct with
          | inl hc => exact Or.inl (Or.inl (ihC hc))
          | inr ht => exact Or.inl (Or.inr (ihT ht))
      | inr he => exact Or.inr (ihE he)

/-- An uncontracted call anywhere in a controlling expression prevents
    `.admitted` at every controlling-expression position. -/
theorem uncontracted_condition_never_admitted
    (pos : ConditionPosition)
    (expr : ConditionExpr)
    (h : expr.hasUncontractedCall = true) :
    classifyCondition pos expr ≠ .admitted := by
  have hfalse := uncontracted_call_never_admitted expr h
  unfold classifyCondition
  rw [hfalse]
  simp only [Bool.false_eq_true, ↓reduceIte]
  cases hpos : positionSuffix pos <;> cases hfirst : expr.firstUncontractedFunction <;> simp

/-- An uncontracted call anywhere in a controlling expression always yields
    `.unknown` as the condition's verdict contribution. -/
theorem uncontracted_condition_status_unknown
    (pos : ConditionPosition)
    (expr : ConditionExpr)
    (h : expr.hasUncontractedCall = true) :
    outcomeStatus (classifyCondition pos expr) = .unknown := by
  have hfalse := uncontracted_call_never_admitted expr h
  unfold classifyCondition
  rw [hfalse]
  simp only [Bool.false_eq_true, ↓reduceIte]
  cases hpos : positionSuffix pos <;> cases hfirst : expr.firstUncontractedFunction <;> rfl

/-- No function whose controlling expression calls an uncontracted callee can
    certify `.safe`. -/
theorem uncontracted_condition_function_never_safe
    (bodyStatus : AnalysisStatus)
    (pos : ConditionPosition)
    (expr : ConditionExpr)
    (h : expr.hasUncontractedCall = true) :
    functionStatus bodyStatus pos expr ≠ .safe := by
  unfold functionStatus
  rw [uncontracted_condition_status_unknown pos expr h]
  exact joinStatus_unknown_never_safe bodyStatus

/-- An otherwise clean function whose controlling expression calls an
    uncontracted callee evaluates to `.unknown`. -/
theorem clean_function_with_uncontracted_condition_is_unknown
    (pos : ConditionPosition)
    (expr : ConditionExpr)
    (h : expr.hasUncontractedCall = true) :
    functionStatus .safe pos expr = .unknown := by
  unfold functionStatus
  rw [uncontracted_condition_status_unknown pos expr h]
  exact joinStatus_safe_unknown

/-- Rule 63 (2) named attribution never moves a verdict: a named refusal
    always has status `.unknown`. -/
theorem named_attribution_preserves_unknown
    (callee : String)
    (pos : ConditionPosition) :
    outcomeStatus (.refusedUncontracted callee pos) = .unknown := rfl

/-! ## 6. Position-, connective-, and control-specific theorems -/

/-- Standard contracted borrowed call (e.g. `r_borrow_code(p)`). -/
def borrowedCall (name : String) : DirectCall :=
  { callee := name
    standing := .declaredContract
    isFunction := true
    custodyResult := false }

/-- Standard validated local summary call (e.g. `clean_helper(p)`). -/
def summarisedCall (name : String) : DirectCall :=
  { callee := name
    standing := .validatedSummary
    isFunction := true
    custodyResult := false }

/-- Standard uncontracted direct function call (e.g. `uncontracted_check(p)`). -/
def uncontractedCall (name : String) : DirectCall :=
  { callee := name
    standing := .uncontracted
    isFunction := true
    custodyResult := false }

/-- Call through a function-pointer object (`isFunction = false`). -/
def uncontractedFnPtrCall (name : String) : DirectCall :=
  { callee := name
    standing := .uncontracted
    isFunction := false
    custodyResult := false }

theorem if_uncontracted_is_named_refusal (f : String) :
    classifyCondition .branch (.leaf [uncontractedCall f] true) =
      .refusedUncontracted f .branch := rfl

theorem while_uncontracted_is_named_refusal (f : String) :
    classifyCondition .loop_ (.leaf [uncontractedCall f] true) =
      .refusedUncontracted f .loop_ := rfl

theorem for_uncontracted_is_named_refusal (f : String) :
    classifyCondition .forLoop (.leaf [uncontractedCall f] true) =
      .refusedUncontracted f .forLoop := rfl

theorem doWhile_uncontracted_is_named_refusal (f : String) :
    classifyCondition .doWhile (.leaf [uncontractedCall f] true) =
      .refusedUncontracted f .doWhile := rfl

theorem short_circuit_and_rhs_uncontracted_never_safe
    (bodyStatus : AnalysisStatus) (pos : ConditionPosition) (g f : String) :
    functionStatus bodyStatus pos
      (.and_ (.leaf [borrowedCall g] true) (.leaf [uncontractedCall f] true)) ≠ .safe :=
  uncontracted_condition_function_never_safe bodyStatus pos _ rfl

theorem short_circuit_or_rhs_uncontracted_never_safe
    (bodyStatus : AnalysisStatus) (pos : ConditionPosition) (g f : String) :
    functionStatus bodyStatus pos
      (.or_ (.leaf [borrowedCall g] true) (.leaf [uncontractedCall f] true)) ≠ .safe :=
  uncontracted_condition_function_never_safe bodyStatus pos _ rfl

theorem ternary_else_uncontracted_never_safe
    (bodyStatus : AnalysisStatus) (pos : ConditionPosition) (g f : String) :
    functionStatus bodyStatus pos
      (.ternary (.leaf [] true) (.leaf [borrowedCall g] true) (.leaf [uncontractedCall f] true)) ≠ .safe :=
  uncontracted_condition_function_never_safe bodyStatus pos _ rfl

theorem function_pointer_keeps_generic_refusal (fp : String) (pos : ConditionPosition) :
    classifyCondition pos (.leaf [uncontractedFnPtrCall fp] true) = .refusedGeneric pos := by
  cases pos <;> rfl

theorem function_pointer_never_safe
    (bodyStatus : AnalysisStatus) (fp : String) (pos : ConditionPosition) :
    functionStatus bodyStatus pos (.leaf [uncontractedFnPtrCall fp] true) ≠ .safe :=
  uncontracted_condition_function_never_safe bodyStatus pos _ rfl

/-! ## 7. Positive controls: contracted and summarised callees certify `Safe` -/

theorem contracted_borrowed_condition_admits (pos : ConditionPosition) (g : String) :
    classifyCondition pos (.leaf [borrowedCall g] true) = .admitted := rfl

theorem contracted_borrowed_condition_certifies_safe (pos : ConditionPosition) (g : String) :
    functionStatus .safe pos (.leaf [borrowedCall g] true) = .safe := rfl

theorem summarised_local_condition_admits (pos : ConditionPosition) (h : String) :
    classifyCondition pos (.leaf [summarisedCall h] true) = .admitted := rfl

theorem summarised_local_condition_certifies_safe (pos : ConditionPosition) (h : String) :
    functionStatus .safe pos (.leaf [summarisedCall h] true) = .safe := rfl

theorem contracted_short_circuit_and_certifies_safe (pos : ConditionPosition) (g1 g2 : String) :
    functionStatus .safe pos
      (.and_ (.leaf [borrowedCall g1] true) (.leaf [borrowedCall g2] true)) = .safe := rfl

theorem contracted_short_circuit_or_certifies_safe (pos : ConditionPosition) (g1 g2 : String) :
    functionStatus .safe pos
      (.or_ (.leaf [borrowedCall g1] true) (.leaf [borrowedCall g2] true)) = .safe := rfl

/-! ## 8. Concrete conformance witness -/

theorem concrete_condition_call_uncontracted_witness :
    classifyCondition .branch (.leaf [uncontractedCall "uncontracted_check"] true) =
      .refusedUncontracted "uncontracted_check" .branch ∧
    classifyCondition .loop_ (.leaf [uncontractedCall "uncontracted_check"] true) =
      .refusedUncontracted "uncontracted_check" .loop_ ∧
    classifyCondition .forLoop (.leaf [uncontractedCall "uncontracted_check"] true) =
      .refusedUncontracted "uncontracted_check" .forLoop ∧
    classifyCondition .doWhile (.leaf [uncontractedCall "uncontracted_check"] true) =
      .refusedUncontracted "uncontracted_check" .doWhile ∧
    functionStatus .safe .branch
      (.and_ (.leaf [borrowedCall "r_borrow_code"] true)
             (.leaf [uncontractedCall "uncontracted_check"] true)) = .unknown ∧
    functionStatus .safe .branch
      (.or_ (.leaf [borrowedCall "r_borrow_code"] true)
            (.leaf [uncontractedCall "uncontracted_check"] true)) = .unknown ∧
    functionStatus .safe .branch
      (.ternary (.leaf [] true)
                (.leaf [borrowedCall "r_borrow_code"] true)
                (.leaf [uncontractedCall "uncontracted_check"] true)) = .unknown ∧
    functionStatus .safe .branch (.leaf [borrowedCall "r_borrow_code"] true) = .safe ∧
    functionStatus .safe .loop_ (.leaf [borrowedCall "r_borrow_code"] true) = .safe ∧
    functionStatus .safe .forLoop (.leaf [borrowedCall "r_borrow_code"] true) = .safe ∧
    functionStatus .safe .doWhile (.leaf [borrowedCall "r_borrow_code"] true) = .safe ∧
    functionStatus .safe .branch (.leaf [summarisedCall "clean_helper"] true) = .safe := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.ConditionCallUncontracted
