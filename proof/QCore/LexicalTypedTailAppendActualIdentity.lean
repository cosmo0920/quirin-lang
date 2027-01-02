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

import QCore.ScalarPrecedence

/-!
# Tail append actual-read identity refusal after scalar discharge
(card `LEXICAL-TYPED-TAIL-APPEND-ACTUAL-IDENTITY`)

Formalizes the fail-closed boundary observed at `plugins/in_tail/tail_file.c:1838`
(`tail_signal_manager(file->config)`) after card
`LEXICAL-ROUTES-PREEMPT-TYPED-FALLBACKS` discharges a preceding lexical scalar
route (such as `ctx` scalar increments/stores):

1. **Scalar discharge is strictly local to scalar obligations**:
   - Selecting an independently discharged typed scalar plan via
     `QCore.ScalarPrecedence.select` discharges only the scalar instruction's
     own obligations; it never synthesizes a resource binding for a subsequent
     call actual root (`file`), never waives a preceding uncontracted or
     out-of-premise call (such as `flb_hash_table_add`), and never suppresses a
     custody violation (`Leak`).
2. **Conservative leaf refinement (`Unsupported` -> `UnknownAlias`)**:
   - Replacing the older generic unsupported indirect-access leaf at a
     member-read call actual (`tail_signal_manager(file->config)`) with the
     actual-read identity refusal `UnknownAlias "file"` keeps the function
     verdict `Unknown` (never `Safe`).
   - Any non-live root identity (`unresolved`, `released`, `literalNull`,
     `aliasedToReleased`) on a `memberRead root field` actual refuses with
     `UnknownAlias root` and verdict `Unknown`.
3. **Preceding effect refusal and custody preservation**:
   - A preceding refused call effect (e.g., `flb_hash_table_add` outside its
     declared literal-argument premise) keeps the function `Unknown` even if
     the scalar route discharges and the call actual resolves.
   - A custody leak (`Leak`) stays `Unsafe` regardless of scalar discharge or
     actual-read refusals (composition respects `safe < unknown < unsafe_`).
4. **Exact positive discharge characterization**:
   - The combined sequence reaches `Safe` if and only if:
     (a) the scalar step discharges (`ScalarPrecedence.discharged`),
     (b) all preceding call/literal-argument premises discharged,
     (c) no custody violation occurred, and
     (d) the call actual is either a pure scalar argument (`scalarArg`) or has
         a settled live identity (`resolvedLive`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_scalar_precedence.rs`
* `crates/qcore-c-gateway/src/legacy_classify.rs` (`borrowed_actual_bases`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`borrowed_actual_bases`
  `UnknownAlias` check, `require_unaliased_reads`, `scalar_precedence::alternative`)
* `crates/qcore-c-gateway/src/legacy_null_premise.rs` (`base_resolves`)
* `crates/qcore-c-gateway/tests/lexical_typed_tail_append_actual_identity.rs`
-/

namespace QCore.LexicalTypedTailAppendActualIdentity

open QCore.ScalarPrecedence (Plan discharged select)

/-! ## 1. Domain types -/

/-- Resolution state of a pointer root read at a call actual (e.g., `file` in
    `tail_signal_manager(file->config)`). -/
inductive ActualIdentityStatus where
  | resolvedLive
  | unresolved
  | released
  | literalNull
  | aliasedToReleased
  deriving DecidableEq, Repr

/-- Syntactic shape of the call actual passed to `tail_signal_manager(...)` or
    a scalar positive-control callee. -/
inductive ActualShape where
  | memberRead (root : String) (field : String)
  | directFormal (name : String)
  | scalarArg
  deriving DecidableEq, Repr

/-- Status of preceding call effects and literal-argument premises (such as
    `flb_hash_table_add` in `flb_tail_file_append`). -/
inductive PrecedingEffectStatus where
  | allDischarged
  | refusedEffect
  deriving DecidableEq, Repr

/-- Whether an owned resource custody violation (`Leak`) is present. -/
inductive CustodyViolation where
  | none
  | leak
  deriving DecidableEq, Repr

/-- Diagnostic leaf emitted by the gateway. -/
inductive DiagnosticLeaf where
  | genericIndirectAccess
  | scalarRouteRefusal
  | unknownAlias (name : String)
  | precedingEffectRefusal
  | custodyLeak
  deriving DecidableEq, Repr

/-- Three-valued static verdict ordered `safe < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join of verdicts (`Safe < Unknown < Unsafe`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem verdict_join_comm (a b : Verdict) : a.join b = b.join a := by
  cases a <;> cases b <;> rfl

theorem verdict_join_unknown_ne_safe (a : Verdict) : a.join .unknown ≠ .safe := by
  cases a <;> decide

theorem verdict_join_unsafe_eq_unsafe (a : Verdict) : a.join .unsafe_ = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. Step-by-step evaluation model -/

/-- Outcome of evaluating a function slice containing a lexical scalar step,
    a preceding call-effect premise, a call actual read, and custody checking. -/
structure EvalResult where
  verdict : Verdict
  diagnostics : List DiagnosticLeaf
  deriving DecidableEq, Repr

/-- Evaluate the lexical scalar step via `QCore.ScalarPrecedence.select`.
    Discharging this step clears only `scalarRouteRefusal`; it cannot touch
    actual-read identities, preceding effects, or custody. -/
def evalScalarStep (old : Plan) (typed : Option Plan) : EvalResult :=
  if discharged (select old typed) then
    { verdict := .safe, diagnostics := [] }
  else
    { verdict := .unknown, diagnostics := [.scalarRouteRefusal] }

/-- Evaluate the call actual obligation (`borrowed_actual_bases` + `base_resolves`
    + `require_unaliased_reads` on `ContractCall`). -/
def evalCallActual (shape : ActualShape) (idStatus : ActualIdentityStatus) : EvalResult :=
  match shape with
  | .scalarArg => { verdict := .safe, diagnostics := [] }
  | .directFormal name =>
      match idStatus with
      | .resolvedLive => { verdict := .safe, diagnostics := [] }
      | _ => { verdict := .unknown, diagnostics := [.unknownAlias name] }
  | .memberRead root _ =>
      match idStatus with
      | .resolvedLive => { verdict := .safe, diagnostics := [] }
      | _ => { verdict := .unknown, diagnostics := [.unknownAlias root] }

/-- Evaluate the preceding call-effect / literal-argument premise. -/
def evalPrecedingEffect (prec : PrecedingEffectStatus) : EvalResult :=
  match prec with
  | .allDischarged => { verdict := .safe, diagnostics := [] }
  | .refusedEffect => { verdict := .unknown, diagnostics := [.precedingEffectRefusal] }

/-- Evaluate custody leak checking. -/
def evalCustody (custody : CustodyViolation) : EvalResult :=
  match custody with
  | .none => { verdict := .safe, diagnostics := [] }
  | .leak => { verdict := .unsafe_, diagnostics := [.custodyLeak] }

/-- Compose two evaluation results by joining verdicts and concatenating
    diagnostics. -/
def EvalResult.combine (a b : EvalResult) : EvalResult :=
  { verdict := a.verdict.join b.verdict
    diagnostics := a.diagnostics ++ b.diagnostics }

/-- Full sequence evaluation: scalar step -> preceding effect -> call actual ->
    custody check. -/
def evalSequence
    (old : Plan)
    (typed : Option Plan)
    (prec : PrecedingEffectStatus)
    (shape : ActualShape)
    (idStatus : ActualIdentityStatus)
    (custody : CustodyViolation) : EvalResult :=
  ((evalScalarStep old typed).combine (evalPrecedingEffect prec)).combine
    ((evalCallActual shape idStatus).combine (evalCustody custody))

/-- Old pre-precedence generic indirect-access refusal at the same call site. -/
def evalLegacyGenericRefusal : EvalResult :=
  { verdict := .unknown, diagnostics := [.genericIndirectAccess] }

/-! ## 3. Core soundness and fail-closed preservation theorems -/

/-- Refining the older generic unsupported indirect-access refusal to the
    conservative actual-read refusal (`UnknownAlias root`) preserves the
    `Unknown` verdict and never promotes to `Safe`. -/
theorem generic_refusal_refinement_preserves_unknown
    (root field : String) (idStatus : ActualIdentityStatus)
    (hnonlive : idStatus ≠ .resolvedLive) :
    (evalCallActual (.memberRead root field) idStatus).verdict = evalLegacyGenericRefusal.verdict ∧
    (evalCallActual (.memberRead root field) idStatus).verdict ≠ .safe ∧
    DiagnosticLeaf.unknownAlias root ∈
      (evalCallActual (.memberRead root field) idStatus).diagnostics := by
  cases idStatus with
  | resolvedLive => exact absurd rfl hnonlive
  | unresolved => exact ⟨rfl, by simp [evalCallActual], by simp [evalCallActual]⟩
  | released => exact ⟨rfl, by simp [evalCallActual], by simp [evalCallActual]⟩
  | literalNull => exact ⟨rfl, by simp [evalCallActual], by simp [evalCallActual]⟩
  | aliasedToReleased => exact ⟨rfl, by simp [evalCallActual], by simp [evalCallActual]⟩

/-- Even when the lexical scalar route discharges (`discharged (select old typed) = true`),
    a `memberRead root field` actual whose root is not `resolvedLive` emits
    `UnknownAlias root` and keeps the sequence `Unknown` (never `Safe`) when no
    custody leak is present. -/
theorem unresolved_member_read_after_scalar_discharge_stays_unknown
    (old : Plan) (typed : Option Plan)
    (prec : PrecedingEffectStatus)
    (root field : String) (idStatus : ActualIdentityStatus)
    (hnonlive : idStatus ≠ .resolvedLive) :
    (evalSequence old typed prec (.memberRead root field) idStatus .none).verdict = .unknown ∧
    (evalSequence old typed prec (.memberRead root field) idStatus .none).verdict ≠ .safe ∧
    DiagnosticLeaf.unknownAlias root ∈
      (evalSequence old typed prec (.memberRead root field) idStatus .none).diagnostics := by
  have hcall :
      evalCallActual (.memberRead root field) idStatus =
        { verdict := .unknown, diagnostics := [.unknownAlias root] } := by
    cases idStatus with
    | resolvedLive => exact absurd rfl hnonlive
    | unresolved => rfl
    | released => rfl
    | literalNull => rfl
    | aliasedToReleased => rfl
  unfold evalSequence EvalResult.combine evalScalarStep evalPrecedingEffect evalCustody
  rw [hcall]
  cases discharged (select old typed) <;> cases prec <;>
    exact ⟨rfl, by simp [Verdict.join], by simp⟩

/-- A preceding refused call effect (such as `flb_hash_table_add` outside its
    literal-argument premise) is never waived by a lexical scalar route
    discharge: without a custody leak, the verdict remains `Unknown` and retains
    `precedingEffectRefusal`. -/
theorem preceding_effect_refusal_never_waived
    (old : Plan) (typed : Option Plan)
    (shape : ActualShape) (idStatus : ActualIdentityStatus) :
    (evalSequence old typed .refusedEffect shape idStatus .none).verdict = .unknown ∧
    (evalSequence old typed .refusedEffect shape idStatus .none).verdict ≠ .safe ∧
    DiagnosticLeaf.precedingEffectRefusal ∈
      (evalSequence old typed .refusedEffect shape idStatus .none).diagnostics := by
  unfold evalSequence EvalResult.combine evalScalarStep evalPrecedingEffect evalCustody
  cases hcall : (evalCallActual shape idStatus).verdict with
  | safe =>
      cases discharged (select old typed) <;> exact ⟨rfl, by simp [Verdict.join], by simp⟩
  | unknown =>
      cases discharged (select old typed) <;> exact ⟨rfl, by simp [Verdict.join], by simp⟩
  | unsafe_ =>
      exfalso
      cases shape with
      | scalarArg => simp [evalCallActual] at hcall
      | directFormal _ => cases idStatus <;> simp [evalCallActual] at hcall
      | memberRead _ _ => cases idStatus <;> simp [evalCallActual] at hcall

/-- A custody leak (`Leak`) is always preserved as `Unsafe`, regardless of
    scalar route discharge, preceding effect refusals, or actual-read refusals. -/
theorem custody_leak_never_suppressed
    (old : Plan) (typed : Option Plan)
    (prec : PrecedingEffectStatus)
    (shape : ActualShape) (idStatus : ActualIdentityStatus) :
    (evalSequence old typed prec shape idStatus .leak).verdict = .unsafe_ ∧
    DiagnosticLeaf.custodyLeak ∈
      (evalSequence old typed prec shape idStatus .leak).diagnostics := by
  unfold evalSequence EvalResult.combine evalCustody
  constructor
  · simp [verdict_join_unsafe_eq_unsafe]
  · simp

/-! ## 4. Positive controls and exact `Safe` necessity characterization -/

/-- Positive control: a pure scalar call actual after a discharged scalar route
    with no preceding refusal and no custody leak certifies `Safe`. -/
theorem scalar_actual_positive_control_safe
    (old : Plan) (typed : Option Plan)
    (hscalar : discharged (select old typed) = true) :
    evalSequence old typed .allDischarged .scalarArg .unresolved .none =
      { verdict := .safe, diagnostics := [] } := by
  simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
    evalCallActual, evalCustody, Verdict.join, hscalar]

/-- Positive control: a direct formal with a settled live identity after a
    discharged scalar route with no preceding refusal and no custody leak
    certifies `Safe`. -/
theorem direct_formal_positive_control_safe
    (old : Plan) (typed : Option Plan) (name : String)
    (hscalar : discharged (select old typed) = true) :
    evalSequence old typed .allDischarged (.directFormal name) .resolvedLive .none =
      { verdict := .safe, diagnostics := [] } := by
  simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
    evalCallActual, evalCustody, Verdict.join, hscalar]

/-- Positive control: a member-read actual whose root has a settled live
    identity after a discharged scalar route with no preceding refusal and no
    custody leak certifies `Safe`. -/
theorem resolved_member_read_positive_control_safe
    (old : Plan) (typed : Option Plan) (root field : String)
    (hscalar : discharged (select old typed) = true) :
    evalSequence old typed .allDischarged (.memberRead root field) .resolvedLive .none =
      { verdict := .safe, diagnostics := [] } := by
  simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
    evalCallActual, evalCustody, Verdict.join, hscalar]

/-- Exact necessity theorem: `Safe` requires every premise — scalar discharge,
    preceding effect discharge, no custody leak, and either a scalar argument or
    a `resolvedLive` actual identity. -/
theorem safe_requires_all_premises
    (old : Plan) (typed : Option Plan)
    (prec : PrecedingEffectStatus)
    (shape : ActualShape) (idStatus : ActualIdentityStatus)
    (custody : CustodyViolation)
    (hsafe : (evalSequence old typed prec shape idStatus custody).verdict = .safe) :
    discharged (select old typed) = true ∧
    prec = .allDischarged ∧
    custody = .none ∧
    (shape = .scalarArg ∨ idStatus = .resolvedLive) := by
  cases hsc : discharged (select old typed) with
  | false =>
      cases prec <;> cases custody <;> cases shape <;> cases idStatus <;>
        simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
          evalCallActual, evalCustody, Verdict.join, hsc] at hsafe
  | true =>
      cases prec with
      | refusedEffect =>
          cases custody <;> cases shape <;> cases idStatus <;>
            simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
              evalCallActual, evalCustody, Verdict.join, hsc] at hsafe
      | allDischarged =>
          cases custody with
          | leak =>
              cases shape <;> cases idStatus <;>
                simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
                  evalCallActual, evalCustody, Verdict.join, hsc] at hsafe
          | none =>
              cases shape with
              | scalarArg =>
                  exact ⟨rfl, rfl, rfl, Or.inl rfl⟩
              | directFormal _ =>
                  cases idStatus with
                  | resolvedLive => exact ⟨rfl, rfl, rfl, Or.inr rfl⟩
                  | unresolved | released | literalNull | aliasedToReleased =>
                      simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
                        evalCallActual, evalCustody, Verdict.join, hsc] at hsafe
              | memberRead _ _ =>
                  cases idStatus with
                  | resolvedLive => exact ⟨rfl, rfl, rfl, Or.inr rfl⟩
                  | unresolved | released | literalNull | aliasedToReleased =>
                      simp [evalSequence, EvalResult.combine, evalScalarStep, evalPrecedingEffect,
                        evalCallActual, evalCustody, Verdict.join, hsc] at hsafe

/-! ## 5. Concrete decidable control matrix -/

private def refusedLexicalPlan : Plan :=
  { effect := { destination := none, frame := none }
    scalarOnly := true
    obligations := [false]
    aliases := [true] }

private def dischargedTypedPlan : Plan :=
  { effect := { destination := none, frame := none }
    scalarOnly := true
    obligations := [true]
    aliases := [true] }

/-- Concrete decidable control matrix reproducing `tail_signal_manager(file->config)`
    after a lexical scalar route discharges, alongside positive and leak controls. -/
theorem control_tail_append_actual_identity_matrix :
    -- 1. Unresolved `file->config` after scalar discharge -> Unknown + UnknownAlias "file"
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.memberRead "file" "config") .unresolved .none) =
      { verdict := .unknown, diagnostics := [.unknownAlias "file"] } ∧
    -- 2. Released `file->config` after scalar discharge -> Unknown + UnknownAlias "file"
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.memberRead "file" "config") .released .none) =
      { verdict := .unknown, diagnostics := [.unknownAlias "file"] } ∧
    -- 3. Literal-null `file->config` after scalar discharge -> Unknown + UnknownAlias "file"
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.memberRead "file" "config") .literalNull .none) =
      { verdict := .unknown, diagnostics := [.unknownAlias "file"] } ∧
    -- 4. Aliased-to-released `file->config` after scalar discharge -> Unknown + UnknownAlias "file"
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.memberRead "file" "config") .aliasedToReleased .none) =
      { verdict := .unknown, diagnostics := [.unknownAlias "file"] } ∧
    -- 5. Preceding refused call (`flb_hash_table_add`) + unresolved `file->config` -> Unknown
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .refusedEffect
      (.memberRead "file" "config") .unresolved .none) =
      { verdict := .unknown, diagnostics := [.precedingEffectRefusal, .unknownAlias "file"] } ∧
    -- 6. Custody leak stays Unsafe even with scalar discharge
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.directFormal "cfg") .resolvedLive .leak).verdict = .unsafe_ ∧
    -- 7. Direct formal positive control -> Safe
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.directFormal "cfg") .resolvedLive .none) =
      { verdict := .safe, diagnostics := [] } ∧
    -- 8. Scalar positive control -> Safe
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      .scalarArg .unresolved .none) =
      { verdict := .safe, diagnostics := [] } ∧
    -- 9. Resolved live member-read positive control -> Safe
    (evalSequence refusedLexicalPlan (some dischargedTypedPlan) .allDischarged
      (.memberRead "file" "config") .resolvedLive .none) =
      { verdict := .safe, diagnostics := [] } := by
  decide

end QCore.LexicalTypedTailAppendActualIdentity
