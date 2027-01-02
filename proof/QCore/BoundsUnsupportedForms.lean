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

import QCore.IndexExtent

/-!
# Bounds unsupported-forms conformance boundary
(card CG16-BOUNDS-UNSUPPORTED-FORMS, gateway rule 11s)

Formalizes the fail-closed conformance boundary over `QCore.IndexExtent`
matching `crates/qcore-c-gateway/src/index_extent.rs` (`eval`, `expr`, `stmt`,
`loop_stmt`, `switch_stmt`, `decide_access`, `analyze_bounds_c11`) and
`crates/qcore-core/src/index_extent.rs` (`element_access`, `formation`,
`bounds_verdict`).

## Fail-closed boundary (never `.safe`)

1. **Function-call-indexed write** (`a[opaque_idx()] = 1;`):
   `evalIndexForm .callIndexed = .unknown`, so `decideObligation` returns
   `.undecided .unsupportedRange` (`bounds-unsupported-range`), and
   `functionVerdict` never certifies `.safe`.
2. **Comma-expression index** (`a[(i = 1, i)] = 1;`):
   `evalIndexForm .commaExpr = .unknown`, so `decideObligation` returns
   `.undecided .unsupportedRange` and `functionVerdict` never certifies `.safe`.
3. **Conditional-expression index** (`a[c ? 0 : 1] = 1;`):
   `evalIndexForm .conditionalExpr = .unknown`, so `decideObligation` returns
   `.undecided .unsupportedRange` and `functionVerdict` never certifies `.safe`.
4. **Assignment-expression index** (`a[i = 1] = 1;`):
   `evalIndexForm .assignmentExpr = .unknown`, so `decideObligation` returns
   `.undecided .unsupportedRange` and `functionVerdict` never certifies `.safe`.
5. **Bitwise / opaque index expression** (`a[x ^ y] = 1;`):
   `evalIndexForm .bitwiseOpaque = .unknown`, so `decideObligation` returns
   `.undecided .unsupportedRange` and `functionVerdict` never certifies `.safe`.
6. **`goto` / label control flow** (`LabelStmt` resets state to `top_state`):
   `evalIndexForm .afterLabelReset = .unknown`, so a write indexed by a local
   across a label returns `.undecided .unsupportedRange` and never certifies
   `.safe`.
7. **`do ... while` post-test loop** (`do { a[i] = 1; } while (i < 4);`):
   the body runs before the post-condition is tested, so the post-condition
   never narrows `body_state` (`evalIndexForm .afterDoWhilePreEntry = .unknown`)
   and the write never certifies `.safe`.
8. **`switch` control flow** (`switch (c) { case 0: a[c] = 1; break; }`):
   `switch_stmt` does not refine the selector at `case` entries and withdraws
   switch-written locals (`evalIndexForm .afterSwitchCase = .unknown`), so the
   write never certifies `.safe`.
9. **Unread AST expression or statement form** (not in `READ_EXPRESSIONS` /
   `stmt`, e.g. `GenericSelectionExpr` or `StmtExpr`):
   records a function-level refusal reason (`reasons > 0`,
   `bounds-unsupported-form`), so `functionVerdict` never certifies `.safe`.

## Admitted positive controls (`.safe`)

1. **Fixed-size automatic array with proved constant in-bounds index**
   (`int a[4]; a[1] = 42;`): `elementAccess (some (.const 4)) (.const 1) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
2. **Fixed-size automatic array with proved loop-bounded in-bounds index**
   (`int a[4]; for (int i = 0; i < 4; i++) a[i] = 42;`):
   `elementAccess (some (.const 4)) (.range 0 (.const 4)) = .inBounds`,
   certifying `.safe`, backed by `QCore.IndexExtent.element_access_sound`.
-/

namespace QCore.BoundsUnsupportedForms

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   Describes elementAccess formation boundsVerdict
   element_access_sound safe_only_when_every_obligation_discharges)

/-! ## Index expression and control-flow forms -/

/-- Classification of the index expression / control-flow provenance at a
fixed-array bounds obligation (`index_extent.rs::eval`, `stmt`, `loop_stmt`,
`switch_stmt`). -/
inductive IndexForm where
  /-- Proved constant index (`a[1] = 42;`). -/
  | provedConst (i : Int)
  /-- Proved canonical counted-loop range (`for (int i = 0; i < n; i++) a[i] = 42;`). -/
  | provedLoopRange (lo : Int) (hi : Nat)
  /-- Function-call-indexed write (`a[opaque_idx()] = 1;`). -/
  | callIndexed
  /-- Comma-expression index (`a[(i = 1, i)] = 1;`). -/
  | commaExpr
  /-- Conditional-expression index (`a[c ? 0 : 1] = 1;`). -/
  | conditionalExpr
  /-- Assignment-expression index (`a[i = 1] = 1;`). -/
  | assignmentExpr
  /-- Bitwise or other unmodeled operator index (`a[x ^ y] = 1;`). -/
  | bitwiseOpaque
  /-- Local index read after a `goto` target label (`LabelStmt` -> `top_state`). -/
  | afterLabelReset
  /-- Index read inside a `do { ... } while (cond);` body before post-condition check. -/
  | afterDoWhilePreEntry
  /-- Index read inside a `switch` arm without selector refinement. -/
  | afterSwitchCase
  /-- Unread AST expression form (not in `READ_EXPRESSIONS`, e.g. `_Generic`). -/
  | unreadAstForm
  deriving DecidableEq, Repr

/-- Evaluation of an `IndexForm` into `QCore.IndexExtent.IndexFact`
(`index_extent.rs::eval`). Every unsupported expression or control-flow form
evaluates fail-closed to `.unknown`. -/
def evalIndexForm : IndexForm → IndexFact
  | .provedConst i => .const i
  | .provedLoopRange lo hi => .range lo (.const hi)
  | .callIndexed => .unknown
  | .commaExpr => .unknown
  | .conditionalExpr => .unknown
  | .assignmentExpr => .unknown
  | .bitwiseOpaque => .unknown
  | .afterLabelReset => .unknown
  | .afterDoWhilePreEntry => .unknown
  | .afterSwitchCase => .unknown
  | .unreadAstForm => .unknown

/-! ## Obligations and verdicts -/

/-- A fixed-array bounds obligation recorded in a function body. -/
inductive Obligation where
  /-- Fixed-size array element write/read `a[idx]` of length `len`. -/
  | fixedArrayWrite (len : Nat) (form : IndexForm) (reachable : Bool)
  /-- Fixed-size array pointer formation `a + idx` of length `len`. -/
  | fixedArrayFormation (len : Nat) (form : IndexForm) (reachable : Bool)
  deriving DecidableEq, Repr

/-- Core decision of one fixed-array obligation (`index_extent.rs::decide_access`). -/
def decideObligation : Obligation → Decision
  | .fixedArrayWrite len form _ => elementAccess (some (.const len)) (evalIndexForm form)
  | .fixedArrayFormation len form _ => formation (some (.const len)) (evalIndexForm form)

/-- Reachability flag of an obligation. -/
def obligationReachable : Obligation → Bool
  | .fixedArrayWrite _ _ r => r
  | .fixedArrayFormation _ _ r => r

/-- Map a `Decision` and reachability flag to `QCore.IndexExtent.Outcome`
(`index_extent.rs::outcome_of`). -/
def outcomeOf (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided .unsupportedRange => .unresolved 1
  | .undecided _ => .unresolved 0

/-- Unheld judgement pair `(actual, hypothetical)` for one obligation. -/
def obligationJudgement (o : Obligation) : Outcome × Outcome :=
  let out := outcomeOf (decideObligation o) (obligationReachable o)
  (out, out)

/-- Function-level bounds verdict over a list of obligations and extra
function-level refusal reasons (`bounds-unsupported-form`, etc.). -/
def functionVerdict (os : List Obligation) (reasons : Nat) : Verdict :=
  boundsVerdict (os.map obligationJudgement) reasons

/-! ## Unsupported-form refusal laws -/

theorem callIndexed_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .callIndexed r) = .undecided .unsupportedRange := rfl

theorem commaExpr_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .commaExpr r) = .undecided .unsupportedRange := rfl

theorem conditionalExpr_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .conditionalExpr r) = .undecided .unsupportedRange := rfl

theorem assignmentExpr_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .assignmentExpr r) = .undecided .unsupportedRange := rfl

theorem bitwiseOpaque_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .bitwiseOpaque r) = .undecided .unsupportedRange := rfl

theorem afterLabelReset_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .afterLabelReset r) = .undecided .unsupportedRange := rfl

theorem afterDoWhilePreEntry_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .afterDoWhilePreEntry r) = .undecided .unsupportedRange := rfl

theorem afterSwitchCase_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .afterSwitchCase r) = .undecided .unsupportedRange := rfl

theorem unreadAstForm_write_unsupported_range (len : Nat) (r : Bool) :
    decideObligation (.fixedArrayWrite len .unreadAstForm r) = .undecided .unsupportedRange := rfl

theorem unsupported_range_outcome_not_clear (r : Bool) :
    (outcomeOf (.undecided .unsupportedRange) r).clear = false ∧
      (outcomeOf (.undecided .unsupportedRange) r).isHeld = false := by
  simp [outcomeOf, Outcome.clear, Outcome.isHeld]

/-! ## Fail-closed function-verdict laws (never `.safe`) -/

/-- Any obligation whose decision is `.undecided .unsupportedRange` prevents
the function from certifying `.safe`. -/
theorem any_unsupported_range_prevents_safe (os : List Obligation) (reasons : Nat)
    (o : Obligation) (ho : o ∈ os) (hd : decideObligation o = .undecided .unsupportedRange) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  have hmem : obligationJudgement o ∈ os.map obligationJudgement :=
    List.mem_map_of_mem ho
  have hclear := hdis.2 (obligationJudgement o) hmem
  simp [obligationJudgement, hd, outcomeOf, Outcome.clear] at hclear

theorem callIndexed_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .callIndexed r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem commaExpr_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .commaExpr r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem conditionalExpr_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .conditionalExpr r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem assignmentExpr_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .assignmentExpr r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem bitwiseOpaque_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .bitwiseOpaque r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem afterLabelReset_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .afterLabelReset r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem afterDoWhilePreEntry_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .afterDoWhilePreEntry r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

theorem afterSwitchCase_write_never_safe (os : List Obligation) (reasons len : Nat) (r : Bool)
    (ho : .fixedArrayWrite len .afterSwitchCase r ∈ os) :
    functionVerdict os reasons ≠ .safe :=
  any_unsupported_range_prevents_safe os reasons _ ho rfl

/-- Any function-level unsupported-form reason (`reasons > 0`, e.g.
`bounds-unsupported-form`) prevents `.safe` even when all recorded obligations
are in bounds. -/
theorem unread_form_reason_never_safe (os : List Obligation) (reasons : Nat)
    (hpos : 0 < reasons) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  omega

/-! ## Positive controls and soundness of `.safe` -/

/-- A clean fixed-array constant write (`0 ≤ i < n`) certifies `.safe`, and
every value described by the index fact is in bounds. -/
theorem fixedArray_const_write_safe (n : Nat) (i : Int) (r : Bool)
    (hin : 0 ≤ i ∧ i < (n : Int)) :
    functionVerdict [.fixedArrayWrite n (.provedConst i) r] 0 = .safe ∧
      ∀ env v, Describes env (.const i) v → 0 ≤ v ∧ v < (n : Int) := by
  have hd : elementAccess (some (.const n)) (.const i) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hin]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, evalIndexForm, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.const i) v hd hv

/-- A clean fixed-array counted-loop write (`0 ≤ i < n`, `0 < n`) certifies
`.safe`, and every loop value is in bounds. -/
theorem fixedArray_loop_write_safe (n : Nat) (r : Bool) (hn : 0 < n) :
    functionVerdict [.fixedArrayWrite n (.provedLoopRange 0 n) r] 0 = .safe ∧
      ∀ env v, Describes env (.range 0 (.const n)) v → 0 ≤ v ∧ v < (n : Int) := by
  have hne : n ≠ 0 := by omega
  have hd : elementAccess (some (.const n)) (.range 0 (.const n)) = .inBounds := by
    simp [elementAccess, QCore.IndexExtent.contained, hne]
  refine ⟨?_, fun env v hv => ?_⟩
  · unfold functionVerdict boundsVerdict
    simp [obligationJudgement, decideObligation, evalIndexForm, hd, outcomeOf,
      Outcome.clear, Outcome.isHeld, QCore.IndexExtent.decide4]
    decide
  · simpa [Count.eval] using element_access_sound env (.const n) (.range 0 (.const n)) v hd hv

/-- A `.safe` function has zero unsupported-form reasons and every fixed-array
write uses a supported (non-`.unknown`) index form that decides `.inBounds`. -/
theorem safe_function_implies_supported_and_inBounds
    (os : List Obligation) (reasons : Nat)
    (hsafe : functionVerdict os reasons = .safe) :
    reasons = 0 ∧
      ∀ len form r, .fixedArrayWrite len form r ∈ os →
        evalIndexForm form ≠ .unknown ∧
          elementAccess (some (.const len)) (evalIndexForm form) = .inBounds := by
  have hdis := safe_only_when_every_obligation_discharges
    (os.map obligationJudgement) reasons hsafe
  refine ⟨hdis.1, fun len form r ho => ?_⟩
  have hclear := hdis.2 _ (List.mem_map_of_mem ho)
  simp only [obligationJudgement, decideObligation] at hclear
  cases hf : evalIndexForm form with
  | unknown =>
      simp [hf, elementAccess, QCore.IndexExtent.contained, outcomeOf, Outcome.clear] at hclear
  | const i =>
      have hdec : elementAccess (some (.const len)) (.const i) = .inBounds := by
        cases hres : elementAccess (some (.const len)) (.const i) with
        | inBounds => rfl
        | outOfBounds => simp [hf, hres, outcomeOf, Outcome.clear] at hclear
        | undecided ref =>
            cases ref <;> simp [hf, hres, outcomeOf, Outcome.clear] at hclear
      exact ⟨by simp, hdec⟩
  | range lo hi =>
      have hdec : elementAccess (some (.const len)) (.range lo hi) = .inBounds := by
        cases hres : elementAccess (some (.const len)) (.range lo hi) with
        | inBounds => rfl
        | outOfBounds => simp [hf, hres, outcomeOf, Outcome.clear] at hclear
        | undecided ref =>
            cases ref <;> simp [hf, hres, outcomeOf, Outcome.clear] at hclear
      exact ⟨by simp, hdec⟩

/-! ## Concrete conformance boundary vectors -/

/-- `(obligations, reasons, expected verdict)`. -/
def boundaryVectors : List (List Obligation × Nat × Verdict) := [
  -- Negative fail-closed controls: unsupported index/control forms -> Unknown (never Safe)
  ([.fixedArrayWrite 4 .callIndexed false], 0, .unknown),
  ([.fixedArrayWrite 4 .commaExpr true], 0, .unknown),
  ([.fixedArrayWrite 4 .conditionalExpr true], 0, .unknown),
  ([.fixedArrayWrite 4 .assignmentExpr true], 0, .unknown),
  ([.fixedArrayWrite 4 .bitwiseOpaque true], 0, .unknown),
  ([.fixedArrayWrite 4 .afterLabelReset false], 0, .unknown),
  ([.fixedArrayWrite 4 .afterDoWhilePreEntry false], 0, .unknown),
  ([.fixedArrayWrite 4 .afterSwitchCase false], 0, .unknown),
  ([.fixedArrayWrite 4 .unreadAstForm true], 1, .unknown),
  -- Function-level unsupported-form reason overrides clean in-bounds obligations -> Unknown
  ([.fixedArrayWrite 4 (.provedConst 1) true], 1, .unknown),
  -- Positive controls: proved constant or loop-bounded fixed-array writes -> Safe
  ([.fixedArrayWrite 4 (.provedConst 1) true], 0, .safe),
  ([.fixedArrayWrite 4 (.provedLoopRange 0 4) false], 0, .safe),
  -- Mixed: clean constant write + unsupported index write -> Unknown
  ([.fixedArrayWrite 4 (.provedConst 1) true,
    .fixedArrayWrite 4 .bitwiseOpaque true], 0, .unknown)
]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (os, r, v) => functionVerdict os r == v) = true := by
  decide

end QCore.BoundsUnsupportedForms
