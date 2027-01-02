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

import QCore.RelationalPost

/-!
# Return-code disposition test positions (card CG23-DISPOSITION-TEST-POSITIONS)

Formalizes the fail-closed test-position boundary of gateway rule 11r
(`CG23-RELATIONAL-POSTCONDITIONS`, implemented in
`crates/qcore-c-gateway/src/relational_post.rs` and
`crates/qcore-c-gateway/src/legacy_relational_post.rs`):

* A return-code disposition is instantiated **only** by a whole `if` condition:
  - `wholeIfCall`: the `if` condition directly tests the call against an
    integer constant (`if (f(&p) == 0)` and the other `Shape` forms admitted by
    `read_test`).
  - `immediateAssignThenIf`: the call is assigned to a variable in the
    immediately preceding statement and tested by the next `if`
    (`rc = f(&p); if (rc == 0)`), which `tested_stored_returns` rewrites into
    the whole `if` condition.
* Every other syntactic position refuses fail-closed (`relational-untested`,
  never `safe`):
  - `whileCond` (loop conditions: `while`/`for`/`do`),
  - `compoundConnective` (`&&`/`||`/`?:` connectives in a condition),
  - `switchSelector` (`switch (f(&p))`),
  - `interveningStatement` (`rc = f(&p); x = 1; if (rc == 0)`),
  - `untestedCall` (`f(&p);`).
-/

namespace QCore.DispositionTestPositions

open QCore.RelationalPost

/-! ## Test positions and instantiation -/

/-- Syntactic positions where a call to a callee carrying a return-code
disposition may appear. -/
inductive TestPosition where
  /-- Whole `if` condition directly testing the call (`if (f(&p) == 0)`). -/
  | wholeIfCall (shape : Shape)
  /-- Assignment in the immediately preceding statement tested by the next `if`
  (`rc = f(&p); if (rc == 0)`). -/
  | immediateAssignThenIf (shape : Shape)
  /-- Loop condition (`while (f(&p) == 0)`, `for`, `do`). -/
  | whileCond
  /-- Compound connective in a condition (`if (flag && f(&p) == 0)`, `||`, `?:`). -/
  | compoundConnective
  /-- Switch selector (`switch (f(&p))`). -/
  | switchSelector
  /-- Intervening statement between assignment and `if`
  (`rc = f(&p); x = 1; if (rc == 0)`). -/
  | interveningStatement
  /-- Untested call (`f(&p);`). -/
  | untestedCall
  deriving Repr

/-- Every non-admitted test position that refuses fail-closed. -/
def refusedTestPositions : List TestPosition := [
  .whileCond,
  .compoundConnective,
  .switchSelector,
  .interveningStatement,
  .untestedCall
]

/-- Result of attempting to instantiate a return-code disposition at a
`TestPosition`. -/
inductive InstantiationResult (D : Type) where
  | instantiated (trueDisp falseDisp : D)
  | refused (reason : String)
  deriving DecidableEq, Repr

/-- Stable refusal reason key matching `relational_post::UNTESTED`. -/
def untestedReason : String := "relational-untested"

variable {D : Type} [DecidableEq D]

/-- Instantiate a return-code disposition for a whole `if` condition shape:
both edges must select a unique disposition; otherwise refuse fail-closed. -/
def instantiateWholeIf (cs : List (Rel × D)) (shape : Shape) : InstantiationResult D :=
  let t := trueEdge shape
  let f : Rel := ⟨t.op.neg, t.k⟩
  match select cs t, select cs f with
  | some dT, some dF => .instantiated dT dF
  | _, _ => .refused untestedReason

/-- Position-gated instantiation of a return-code disposition. Only
`wholeIfCall` and `immediateAssignThenIf` can instantiate; all other positions
refuse fail-closed with `relational-untested`. -/
def instantiateAt (cs : List (Rel × D)) : TestPosition → InstantiationResult D
  | .wholeIfCall shape => instantiateWholeIf cs shape
  | .immediateAssignThenIf shape => instantiateWholeIf cs shape
  | .whileCond => .refused untestedReason
  | .compoundConnective => .refused untestedReason
  | .switchSelector => .refused untestedReason
  | .interveningStatement => .refused untestedReason
  | .untestedCall => .refused untestedReason

/-! ## Non-admitted positions refuse fail-closed -/

theorem whileCond_refuses (cs : List (Rel × D)) :
    instantiateAt cs .whileCond = .refused untestedReason := rfl

theorem compoundConnective_refuses (cs : List (Rel × D)) :
    instantiateAt cs .compoundConnective = .refused untestedReason := rfl

theorem switchSelector_refuses (cs : List (Rel × D)) :
    instantiateAt cs .switchSelector = .refused untestedReason := rfl

theorem interveningStatement_refuses (cs : List (Rel × D)) :
    instantiateAt cs .interveningStatement = .refused untestedReason := rfl

theorem untestedCall_refuses (cs : List (Rel × D)) :
    instantiateAt cs .untestedCall = .refused untestedReason := rfl

/-- Every non-admitted test position refuses fail-closed with
`relational-untested` for every relational contract. -/
theorem non_admitted_positions_refuse (cs : List (Rel × D)) (pos : TestPosition)
    (h : pos ∈ refusedTestPositions) :
    instantiateAt cs pos = .refused untestedReason := by
  simp only [refusedTestPositions, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl | rfl <;> rfl

/-- No non-admitted test position ever instantiates a disposition. -/
theorem non_admitted_positions_never_instantiate (cs : List (Rel × D)) (pos : TestPosition)
    (h : pos ∈ refusedTestPositions) (dT dF : D) :
    instantiateAt cs pos ≠ .instantiated dT dF := by
  rw [non_admitted_positions_refuse cs pos h]
  intro hEq
  cases hEq

/-! ## Admitted whole-`if` boundary and edge soundness -/

/-- The immediately-preceding-assignment rewrite instantiates identically to
a direct whole-`if` call test of the same shape. -/
theorem immediateAssignThenIf_agrees_with_wholeIfCall (cs : List (Rel × D)) (shape : Shape) :
    instantiateAt cs (.immediateAssignThenIf shape) = instantiateAt cs (.wholeIfCall shape) := rfl

/-- Instantiation succeeds if and only if the position is one of the two
admitted whole-`if` positions and both edges uniquely select a disposition. -/
theorem instantiateAt_eq_instantiated_iff (cs : List (Rel × D)) (pos : TestPosition) (dT dF : D) :
    instantiateAt cs pos = .instantiated dT dF ↔
      ∃ shape,
        (pos = .wholeIfCall shape ∨ pos = .immediateAssignThenIf shape) ∧
        select cs (trueEdge shape) = some dT ∧
        select cs ⟨(trueEdge shape).op.neg, (trueEdge shape).k⟩ = some dF := by
  constructor
  · intro h
    cases pos with
    | wholeIfCall shape =>
        refine ⟨shape, Or.inl rfl, ?_⟩
        simp only [instantiateAt, instantiateWholeIf] at h
        cases hT : select cs (trueEdge shape) <;>
          cases hF : select cs ⟨(trueEdge shape).op.neg, (trueEdge shape).k⟩ <;>
          simp [hT, hF] at h
        exact ⟨congrArg some h.1, congrArg some h.2⟩
    | immediateAssignThenIf shape =>
        refine ⟨shape, Or.inr rfl, ?_⟩
        simp only [instantiateAt, instantiateWholeIf] at h
        cases hT : select cs (trueEdge shape) <;>
          cases hF : select cs ⟨(trueEdge shape).op.neg, (trueEdge shape).k⟩ <;>
          simp [hT, hF] at h
        exact ⟨congrArg some h.1, congrArg some h.2⟩
    | whileCond => simp [instantiateAt] at h
    | compoundConnective => simp [instantiateAt] at h
    | switchSelector => simp [instantiateAt] at h
    | interveningStatement => simp [instantiateAt] at h
    | untestedCall => simp [instantiateAt] at h
  · rintro ⟨shape, hpos | hpos, hT, hF⟩
    · subst hpos
      simp [instantiateAt, instantiateWholeIf, hT, hF]
    · subst hpos
      simp [instantiateAt, instantiateWholeIf, hT, hF]

/-- Only the two admitted whole-`if` positions can ever instantiate a
return-code disposition. -/
theorem instantiated_only_at_whole_if_positions (cs : List (Rel × D)) (pos : TestPosition)
    (dT dF : D) (h : instantiateAt cs pos = .instantiated dT dF) :
    ∃ shape, pos = .wholeIfCall shape ∨ pos = .immediateAssignThenIf shape := by
  obtain ⟨shape, hpos, _, _⟩ := (instantiateAt_eq_instantiated_iff cs pos dT dF).mp h
  exact ⟨shape, hpos⟩

/-- **Edge soundness of admitted instantiation.** Whenever `instantiateAt`
succeeds at an admitted whole-`if` position of `shape`, every returned value
`x` lying in class `(c, d) ∈ cs` selects `dT` on C's true edge and `dF` on C's
false edge. -/
theorem instantiated_edge_soundness (cs : List (Rel × D)) (pos : TestPosition)
    (shape : Shape) (dT dF : D)
    (hpos : pos = .wholeIfCall shape ∨ pos = .immediateAssignThenIf shape)
    (hinst : instantiateAt cs pos = .instantiated dT dF)
    (c : Rel) (d : D) (hc : (c, d) ∈ cs) (x : Int) (hx : c.sat x = true) :
    d = if cTrue shape x then dT else dF := by
  have hwhole : instantiateWholeIf cs shape = .instantiated dT dF := by
    rcases hpos with rfl | rfl <;> exact hinst
  simp only [instantiateWholeIf] at hwhole
  cases hT : select cs (trueEdge shape) with
  | none => simp [hT] at hwhole
  | some vT =>
      cases hF : select cs ⟨(trueEdge shape).op.neg, (trueEdge shape).k⟩ with
      | none => simp [hT, hF] at hwhole
      | some vF =>
          simp only [hT, hF, InstantiationResult.instantiated.injEq] at hwhole
          rcases hwhole with ⟨rfl, rfl⟩
          rw [← test_shape_is_exact shape x]
          by_cases ht : (trueEdge shape).sat x = true
          · simp only [ht, ↓reduceIte]
            exact the_edge_disposition_is_the_returned_class cs (trueEdge shape) c d hc x hx vT
              (by simpa [ht] using hT)
          · simp only [ht, Bool.false_eq_true, ↓reduceIte]
            exact the_edge_disposition_is_the_returned_class cs (trueEdge shape) c d hc x hx vF
              (by simpa [ht] using hF)

/-! ## Positive controls on the `eq 0 / ne 0` disposition -/

theorem wholeIfCall_eq_zero_instantiates :
    instantiateAt Fixture.eqZeroNeZero.classes (.wholeIfCall (.cmp .eq 0)) =
      .instantiated .a .b := by
  decide

theorem immediateAssignThenIf_eq_zero_instantiates :
    instantiateAt Fixture.eqZeroNeZero.classes (.immediateAssignThenIf (.cmp .eq 0)) =
      .instantiated .a .b := by
  decide

/-! ## Fail-closed function verdict soundness -/

/-- Analysis verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Whether an `InstantiationResult` is refused. -/
def InstantiationResult.isRefused {D : Type} : InstantiationResult D → Bool
  | .instantiated _ _ => false
  | .refused _ => true

/-- Abstract statement model for disposition call sites in a function body. -/
inductive Stmt (D : Type) where
  | nop
  | callAt (cs : List (Rel × D)) (pos : TestPosition)
  | seq (first second : Stmt D)
  deriving Repr

/-- Fail-closed refusal propagation over `Stmt`. -/
def evalRefused (refused : Bool) : Stmt D → Bool
  | .nop => refused
  | .callAt cs pos => refused || (instantiateAt cs pos).isRefused
  | .seq first second => evalRefused (evalRefused refused first) second

/-- Final verdict of a function body. -/
def bodyVerdict (s : Stmt D) : Verdict :=
  if evalRefused false s then .unknown else .safe

/-- Once refused, no subsequent statement can clear the refusal flag. -/
theorem refused_is_sticky (s : Stmt D) : evalRefused true s = true := by
  induction s with
  | nop => rfl
  | callAt cs pos => simp [evalRefused]
  | seq first second ih1 ih2 => simp [evalRefused, ih1, ih2]

/-- Any non-admitted test position yields verdict `unknown` (never `safe`). -/
theorem non_admitted_position_verdict_unknown (cs : List (Rel × D)) (pos : TestPosition)
    (h : pos ∈ refusedTestPositions) :
    bodyVerdict (.callAt cs pos) = .unknown ∧
      bodyVerdict (.callAt cs pos) ≠ .safe := by
  rw [bodyVerdict, evalRefused, non_admitted_positions_refuse cs pos h]
  simp [InstantiationResult.isRefused]

/-- Positive controls: both admitted whole-`if` positions (`if (f(&p) == 0)`
and `rc = f(&p); if (rc == 0)`) certify `safe` on the `eq 0 / ne 0`
disposition. -/
theorem admitted_positions_verdict_safe :
    bodyVerdict (.callAt Fixture.eqZeroNeZero.classes (.wholeIfCall (.cmp .eq 0))) = .safe ∧
    bodyVerdict (.callAt Fixture.eqZeroNeZero.classes (.immediateAssignThenIf (.cmp .eq 0))) =
      .safe := by
  decide

end QCore.DispositionTestPositions
