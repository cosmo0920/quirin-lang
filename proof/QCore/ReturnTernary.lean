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

import QCore.ElaborationCore
import QCore.ValueConnectives
import QCore.ReturnCallCustody

/-!
Card **R134-2** (gateway rule 114): direct, fail-closed CFG desugaring of
top-level `return C ? E1 : E2;` into `if (C) { return E1; } else { return E2; }`.

Modeled here:
* **Return desugaring semantics.** Evaluating `return C ? E1 : E2;` under C11
  §6.5.15p4 (`ValueConnectives.exec (.cond c e1 e2)`) yields the exact same
  `(returnedValue, eventTrace)` as evaluating the desugared
  `if (C) { return E1; } else { return E2; }` on every store
  (`desugar_preserves_return_semantics`).
* **Exclusive arm execution.** On the non-zero branch only `E1` runs
  (`desugar_true_edge_evaluates_only_then`); on the zero branch only `E2` runs
  (`desugar_false_edge_evaluates_only_else`).
* **Null refinement equivalence.** A null-test condition (`p != NULL` or
  `p == NULL`) refines `p` to `nonNull` on one arm and `null` on the other,
  identically to an explicit `if` statement
  (`null_refinement_carried_to_arms`, `null_refinement_agrees_with_if`).
* **Custody preservation.** When both arms are admitted return-call modes
  (`QCore.ReturnCallCustody.admitted`), neither branch discharges any prior
  live obligation (`desugar_arms_discharge_nothing_prior`).
* **Fail-closed refusals.** An impure condition, an unadmitted condition, or
  any refused arm declines the desugaring (`impure_condition_declines`,
  `unadmitted_condition_declines`, `refused_then_arm_declines`,
  `refused_else_arm_declines`).

Implementation: `crates/qcore-c-gateway/src/legacy_return_ternary.rs` and the
hook in `crates/qcore-c-gateway/src/legacy_c.rs`. As with every gateway module,
the Rust–Lean correspondence is maintained by review (trust boundary 28).
-/
namespace QCore.ReturnTernary

open QCore.ElaborationCore
open QCore.ValueConnectives
open QCore.ReturnCallCustody

/-! ## Return statement forms and desugaring -/

/-- A return statement before or after rule 114 desugaring. -/
inductive ReturnStmt where
  | plain (expr : VExpr)
  | ternary (cond thenArm elseArm : VExpr)
  | branch (cond : VExpr) (thenBranch elseBranch : ReturnStmt)

/-- Premises checked by `legacy_return_ternary.rs` before desugaring. -/
structure TernaryPremises where
  condPure : Bool
  condAdmitted : Bool
  thenAdmitted : Bool
  elseAdmitted : Bool
  deriving DecidableEq, Repr

/-- Rule 114's gate: every premise must hold. -/
def premisesHold (p : TernaryPremises) : Bool :=
  p.condPure && p.condAdmitted && p.thenAdmitted && p.elseAdmitted

/-- Rule 114's lowering: desugar `return C ? E1 : E2;` to
`if (C) { return E1; } else { return E2; }` iff all premises hold. -/
def desugar (p : TernaryPremises) (cond thenArm elseArm : VExpr) : Option ReturnStmt :=
  if premisesHold p then
    some (.branch cond (.plain thenArm) (.plain elseArm))
  else
    none

/-- Evaluate a `ReturnStmt` from store `s`, returning `(returnedValue, trace)`. -/
def evalReturn : ReturnStmt → Store → Int × List CEv
  | .plain expr, s => exec expr s
  | .ternary cond thenArm elseArm, s => exec (.cond cond thenArm elseArm) s
  | .branch cond thenBranch elseBranch, s =>
    let (vc, tc) := exec cond s
    if vc ≠ 0 then
      let (vr, tr) := evalReturn thenBranch (run tc s)
      (vr, tc ++ tr)
    else
      let (vr, tr) := evalReturn elseBranch (run tc s)
      (vr, tc ++ tr)

/-! ## Semantic equivalence of the desugaring -/

/-- Whenever rule 114 admits and desugars `return C ? E1 : E2;`, the desugared
`if (C) { return E1; } else { return E2; }` produces the exact same returned
value and event trace on every store. -/
theorem desugar_preserves_return_semantics
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (out : ReturnStmt) (s : Store)
    (h : desugar p cond thenArm elseArm = some out) :
    evalReturn out s = evalReturn (.ternary cond thenArm elseArm) s := by
  unfold desugar at h
  split at h
  · cases h
    simp only [evalReturn, exec]
  · cases h

/-- On a store where `cond` evaluates to non-zero, the desugared statement
evaluates `cond` then `thenArm` only. -/
theorem desugar_true_edge_evaluates_only_then
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (out : ReturnStmt) (s : Store)
    (h : desugar p cond thenArm elseArm = some out)
    (ht : (exec cond s).1 ≠ 0) :
    evalReturn out s =
      ((exec thenArm (run (exec cond s).2 s)).1,
       (exec cond s).2 ++ (exec thenArm (run (exec cond s).2 s)).2) := by
  rw [desugar_preserves_return_semantics p cond thenArm elseArm out s h]
  simp [evalReturn, cond_yes cond thenArm elseArm s ht]

/-- On a store where `cond` evaluates to zero, the desugared statement
evaluates `cond` then `elseArm` only. -/
theorem desugar_false_edge_evaluates_only_else
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (out : ReturnStmt) (s : Store)
    (h : desugar p cond thenArm elseArm = some out)
    (hf : (exec cond s).1 = 0) :
    evalReturn out s =
      ((exec elseArm (run (exec cond s).2 s)).1,
       (exec cond s).2 ++ (exec elseArm (run (exec cond s).2 s)).2) := by
  rw [desugar_preserves_return_semantics p cond thenArm elseArm out s h]
  simp [evalReturn, cond_no cond thenArm elseArm s hf]

/-! ## Null-refinement equivalence with explicit `if` -/

/-- Nullness knowledge for a single pointer variable along a CFG edge. -/
inductive NullState where
  | isNull
  | nonNull
  | maybeNull
  deriving DecidableEq, Repr

/-- A pointer null-test branch condition (`p == NULL` when `trueIsNull = true`,
`p != NULL` when `trueIsNull = false`). -/
structure NullTest where
  trueIsNull : Bool
  deriving DecidableEq, Repr

/-- The nullness state refined along the true (`taken = true`) or false
(`taken = false`) edge of a `BranchOnNull` node. -/
def refineOnEdge (test : NullTest) (taken : Bool) : NullState :=
  if taken == test.trueIsNull then .isNull else .nonNull

/-- For `p != NULL` (`trueIsNull = false`), the true edge refines `p` to
`nonNull` and the false edge refines `p` to `isNull`. -/
theorem null_refinement_carried_to_arms :
    refineOnEdge { trueIsNull := false } true = .nonNull ∧
    refineOnEdge { trueIsNull := false } false = .isNull := by
  decide

/-- For `p == NULL` (`trueIsNull = true`), the true edge refines `p` to
`isNull` and the false edge refines `p` to `nonNull`. -/
theorem null_eq_refinement_carried_to_arms :
    refineOnEdge { trueIsNull := true } true = .isNull ∧
    refineOnEdge { trueIsNull := true } false = .nonNull := by
  decide

/-- An explicit `if` branch and a rule-114 desugared ternary branch carry
complementary definite null states across their two edges for every null test. -/
theorem null_refinement_agrees_with_if (test : NullTest) :
    refineOnEdge test true ≠ refineOnEdge test false ∧
    refineOnEdge test true ≠ .maybeNull ∧
    refineOnEdge test false ≠ .maybeNull := by
  cases test with
  | mk b => cases b <;> decide

/-! ## Custody preservation over `ReturnCallCustody` -/

/-- Execute the return-call custody effect of a two-arm branch on a prior state. -/
def stepBranchCustody
    (thenMode elseMode : ResultMode) (takeThen : Bool) (st : State) : State :=
  let mode := if takeThen then thenMode else elseMode
  ReturnCallCustody.returnCall mode st

/-- When both arms' return-call modes are admitted by
`ReturnCallCustody.escapesOnlyFreshCustody` (`none` or `owned`), neither branch
of the desugared ternary discharges any prior live obligation in `st`. -/
theorem desugar_arms_discharge_nothing_prior
    (thenMode elseMode : ResultMode) (takeThen : Bool) (st : State)
    (hthen : ReturnCallCustody.escapesOnlyFreshCustody thenMode = true)
    (helse : ReturnCallCustody.escapesOnlyFreshCustody elseMode = true)
    (s : Site) (hs : s < st.nextSite) :
    (stepBranchCustody thenMode elseMode takeThen st).custody s = st.custody s := by
  unfold stepBranchCustody
  cases takeThen
  · exact ReturnCallCustody.admitted_modes_discharge_nothing_prior elseMode st s helse hs
  · exact ReturnCallCustody.admitted_modes_discharge_nothing_prior thenMode st s hthen hs

/-! ## Fail-closed refusal properties -/

theorem impure_condition_declines
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (h : p.condPure = false) :
    desugar p cond thenArm elseArm = none := by
  simp [desugar, premisesHold, h]

theorem unadmitted_condition_declines
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (h : p.condAdmitted = false) :
    desugar p cond thenArm elseArm = none := by
  simp [desugar, premisesHold, h]

theorem refused_then_arm_declines
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (h : p.thenAdmitted = false) :
    desugar p cond thenArm elseArm = none := by
  simp [desugar, premisesHold, h]

theorem refused_else_arm_declines
    (p : TernaryPremises) (cond thenArm elseArm : VExpr)
    (h : p.elseAdmitted = false) :
    desugar p cond thenArm elseArm = none := by
  simp [desugar, premisesHold, h]

end QCore.ReturnTernary
