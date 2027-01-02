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

import QCore.TypedSourceControl

/-!
# Route T control shape residuals (card CG09-CONTROL-SHAPE-RESIDUALS)

Formalizes the fail-closed soundness boundary for gateway rule 11l(5)
(`CG09-TYPED-SOURCE-CONTROL`, implemented in
`crates/qcore-c-gateway/src/typed_source.rs` and
`crates/qcore-c-gateway/src/typed_source_control.rs`):

* **Admitted structured control shapes** (under a valid `ControlAdmission`
  listing the acyclic forms `"switch"`, `"break"`, `"continue"`, `"goto"`):
  - `structuredSwitch`: `switch` with a promoted integer selector, compound
    body, top-level `case`/`default`, and no top-level declaration, ordinary
    label, nested `case`, or GNU case range;
  - `structuredBreak`: `break` targeting an enclosing `switch` or
    `do … while (0)`;
  - `structuredContinue`: `continue` targeting an enclosing `do … while (0)`;
  - `forwardGotoEnclosingCleanup`: forward `goto` to a later label in an
    enclosing block without skipping a local declaration.

* **Refused control shapes (fail-closed `Unknown`, never `Safe`, under EVERY
  `ControlAdmission`):**
  1. `gotoIntoInnerScope`: `goto` into a scope it does not enclose (an `if`
     arm, loop, or `switch` body) — refused by `finish`/`control::untaken`;
  2. `gotoSkippingDecl`: `goto` skipping a declaration into its own scope —
     refused by `control::enter_statement`;
  3. `switchTopLevelDecl`: a declaration or ordinary label at a `switch`
     body's top level — refused by `Importer::switch_item`;
  4. `duffsDeviceNestedCase`: a `case`/`default` label below a `switch` body's
     top level (Duff's device) — refused by `Importer::control_statement`;
  5. `gnuCaseRange`: a GNU case range (`case lo ... hi:`) — refused by
     `Importer::switch_item`;
  6. `backwardGoto`: a backward `goto` to a label already read in source order
     — refused by `Importer::control_statement` via `back_edge_refusal` (CG27).

Every theorem is audited in `proof/AuditRouteTControlShapeResiduals.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.RouteTControlShapeResiduals

open QCore.TypedSourceControl

/-! ## Control shape classification -/

/-- Control-flow shapes governed by gateway rule 11l(5) in Route T. -/
inductive ControlShape where
  /-- Well-structured `switch` with top-level `case`/`default` and `break`. -/
  | structuredSwitch
  /-- `break` targeting an enclosing `switch` or `do … while (0)`. -/
  | structuredBreak
  /-- `continue` targeting an enclosing `do … while (0)`. -/
  | structuredContinue
  /-- Forward `goto` to a later label in an enclosing block (no skipped decl). -/
  | forwardGotoEnclosingCleanup
  /-- Refused shape (1): `goto` into an `if` arm, loop, or `switch` body. -/
  | gotoIntoInnerScope
  /-- Refused shape (2): `goto` skipping a local declaration in its target scope. -/
  | gotoSkippingDecl
  /-- Refused shape (3): declaration or ordinary label at a `switch` top level. -/
  | switchTopLevelDecl
  /-- Refused shape (4): `case`/`default` label below a `switch` top level (Duff's device). -/
  | duffsDeviceNestedCase
  /-- Refused shape (5): GNU case range (`case 1 ... 3:`). -/
  | gnuCaseRange
  /-- Refused shape (6): backward `goto` to a label already read in source order. -/
  | backwardGoto
  deriving DecidableEq, Repr

/-- Named fail-closed refusal reasons emitted by `typed_source_control.rs`. -/
inductive RefusalReason where
  | notAdmitted (form : String)
  | backEdgeNoInvariant (form : String)
  | gotoTargetNotLaterEnclosing
  | gotoSkipsDeclaration
  | switchTopLevelDeclOrLabel
  | nestedCaseOutsideSwitchTopLevel
  | gnuCaseRangeOutsideRouteT
  deriving DecidableEq, Repr

/-- Route T outcome for a control shape. -/
inductive ShapeOutcome where
  | admitted
  | refused (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- The CG09 control-table form required by each shape. -/
def requiredForm : ControlShape → String
  | .structuredSwitch => "switch"
  | .structuredBreak => "break"
  | .structuredContinue => "continue"
  | .forwardGotoEnclosingCleanup => "goto"
  | .gotoIntoInnerScope => "goto"
  | .gotoSkippingDecl => "goto"
  | .switchTopLevelDecl => "switch"
  | .duffsDeviceNestedCase => "switch"
  | .gnuCaseRange => "switch"
  | .backwardGoto => "goto backward"

/-- Whether a control shape is structurally well-formed under rule 11l(5). -/
def ControlShape.isStructured : ControlShape → Bool
  | .structuredSwitch => true
  | .structuredBreak => true
  | .structuredContinue => true
  | .forwardGotoEnclosingCleanup => true
  | .gotoIntoInnerScope => false
  | .gotoSkippingDecl => false
  | .switchTopLevelDecl => false
  | .duffsDeviceNestedCase => false
  | .gnuCaseRange => false
  | .backwardGoto => false

/-- The consumer admission listing all four acyclic CG09 forms. -/
def acyclicAdmission : Admission := ["switch", "break", "continue", "goto"]

theorem acyclic_admission_valid : valid acyclicAdmission = true := by decide

/-- Route T's decision for a control shape under a consumer `Admission`.
Back-edges are refused before admission; unlisted forms are refused by name;
and all six rule 11l(5) residual shapes are refused by name even when the
consumer admits all acyclic forms. -/
def classifyShape (a : Admission) (s : ControlShape) : ShapeOutcome :=
  if s == .backwardGoto then
    .refused (.backEdgeNoInvariant "goto backward")
  else if !admit a (requiredForm s) then
    .refused (.notAdmitted (requiredForm s))
  else
    match s with
    | .structuredSwitch => .admitted
    | .structuredBreak => .admitted
    | .structuredContinue => .admitted
    | .forwardGotoEnclosingCleanup => .admitted
    | .gotoIntoInnerScope => .refused .gotoTargetNotLaterEnclosing
    | .gotoSkippingDecl => .refused .gotoSkipsDeclaration
    | .switchTopLevelDecl => .refused .switchTopLevelDeclOrLabel
    | .duffsDeviceNestedCase => .refused .nestedCaseOutsideSwitchTopLevel
    | .gnuCaseRange => .refused .gnuCaseRangeOutsideRouteT
    | .backwardGoto => .refused (.backEdgeNoInvariant "goto backward")

/-- Projection from `ShapeOutcome` into `TypedSourceControl.Outcome`. -/
def toImportOutcome : ShapeOutcome → Outcome
  | .admitted => .summary
  | .refused _ => .unknown

/-- Consumer verdict when importing a function containing `s` under `a`. -/
def shapeVerdict (a : Admission) (s : ControlShape) (v : Verdict) : Verdict :=
  consumerVerdict (toImportOutcome (classifyShape a s)) v

/-! ## Soundness theorems for all 6 refused shapes -/

/-- A shape is admitted only if it is structurally well-formed and its
required form is admitted by `a`. -/
theorem classify_admitted_iff (a : Admission) (s : ControlShape) :
    classifyShape a s = .admitted ↔
      s.isStructured = true ∧ admit a (requiredForm s) = true := by
  cases s <;> simp [classifyShape, ControlShape.isStructured, requiredForm]
  all_goals (try cases admit a _ <;> simp)

/-- Every non-structured residual shape is refused under ANY admission. -/
theorem unstructured_always_refused (a : Admission) (s : ControlShape)
    (h : s.isStructured = false) :
    classifyShape a s ≠ .admitted := by
  intro hadm
  have ⟨hs, _⟩ := (classify_admitted_iff a s).mp hadm
  rw [h] at hs
  cases hs

theorem gotoIntoInnerScope_refused (a : Admission) :
    classifyShape a .gotoIntoInnerScope ≠ .admitted :=
  unstructured_always_refused a .gotoIntoInnerScope rfl

theorem gotoSkippingDecl_refused (a : Admission) :
    classifyShape a .gotoSkippingDecl ≠ .admitted :=
  unstructured_always_refused a .gotoSkippingDecl rfl

theorem switchTopLevelDecl_refused (a : Admission) :
    classifyShape a .switchTopLevelDecl ≠ .admitted :=
  unstructured_always_refused a .switchTopLevelDecl rfl

theorem duffsDeviceNestedCase_refused (a : Admission) :
    classifyShape a .duffsDeviceNestedCase ≠ .admitted :=
  unstructured_always_refused a .duffsDeviceNestedCase rfl

theorem gnuCaseRange_refused (a : Admission) :
    classifyShape a .gnuCaseRange ≠ .admitted :=
  unstructured_always_refused a .gnuCaseRange rfl

theorem backwardGoto_refused (a : Admission) :
    classifyShape a .backwardGoto = .refused (.backEdgeNoInvariant "goto backward") := rfl

/-- Exact named refusals under `acyclicAdmission` for all six residual shapes. -/
theorem refused_reasons_under_acyclic :
    classifyShape acyclicAdmission .gotoIntoInnerScope = .refused .gotoTargetNotLaterEnclosing ∧
    classifyShape acyclicAdmission .gotoSkippingDecl = .refused .gotoSkipsDeclaration ∧
    classifyShape acyclicAdmission .switchTopLevelDecl = .refused .switchTopLevelDeclOrLabel ∧
    classifyShape acyclicAdmission .duffsDeviceNestedCase = .refused .nestedCaseOutsideSwitchTopLevel ∧
    classifyShape acyclicAdmission .gnuCaseRange = .refused .gnuCaseRangeOutsideRouteT ∧
    classifyShape acyclicAdmission .backwardGoto = .refused (.backEdgeNoInvariant "goto backward") := by
  decide

/-- Positive controls: well-structured `switch`, `break`, `continue`, and
forward `goto` to an enclosing-scope cleanup label are admitted under
`acyclicAdmission`. -/
theorem structured_shapes_admitted_under_acyclic :
    classifyShape acyclicAdmission .structuredSwitch = .admitted ∧
    classifyShape acyclicAdmission .structuredBreak = .admitted ∧
    classifyShape acyclicAdmission .structuredContinue = .admitted ∧
    classifyShape acyclicAdmission .forwardGotoEnclosingCleanup = .admitted := by
  decide

/-- Under `ControlAdmission.legacy`, even well-structured control shapes are
refused by name. -/
theorem legacy_refuses_all_control_shapes (s : ControlShape) :
    classifyShape legacy s ≠ .admitted := by
  intro hadm
  have ⟨_, ha⟩ := (classify_admitted_iff legacy s).mp hadm
  rw [legacy_admits_nothing] at ha
  cases ha

/-- Any refused shape yields `Outcome.unknown` and never `Verdict.safe` under
any consumer. -/
theorem refused_outcome_never_safe (o : ShapeOutcome) (v : Verdict)
    (h : o ≠ .admitted) :
    consumerVerdict (toImportOutcome o) v ≠ .safe := by
  cases o with
  | admitted => exact absurd rfl h
  | refused r =>
    simp only [toImportOutcome, consumerVerdict]
    cases v <;> decide

theorem unstructured_shape_never_safe (a : Admission) (s : ControlShape) (v : Verdict)
    (h : s.isStructured = false) :
    shapeVerdict a s v ≠ .safe :=
  refused_outcome_never_safe _ v (unstructured_always_refused a s h)

/-! ## Sequence composition: first refusal is sticky -/

/-- Route T checks every control shape in a function body; the first refusal
refuses the entire function fail-closed. -/
def checkShapes (a : Admission) : List ControlShape → ShapeOutcome
  | [] => .admitted
  | s :: rest =>
    match classifyShape a s with
    | .admitted => checkShapes a rest
    | .refused r => .refused r

theorem checkShapes_admitted_iff (a : Admission) (xs : List ControlShape) :
    checkShapes a xs = .admitted ↔ ∀ s ∈ xs, classifyShape a s = .admitted := by
  induction xs with
  | nil => simp [checkShapes]
  | cons x rest ih =>
    simp only [checkShapes, List.mem_cons]
    cases hx : classifyShape a x with
    | admitted =>
      rw [ih]
      constructor
      · intro h s hs
        rcases hs with rfl | hs
        · exact hx
        · exact h s hs
      · intro h s hs
        exact h s (Or.inr hs)
    | refused r =>
      constructor
      · intro h; cases h
      · intro h
        have := h x (Or.inl rfl)
        rw [hx] at this
        cases this

/-- A single refused residual shape anywhere in a function body refuses the
entire function and prevents `Verdict.safe` under any consumer. -/
theorem any_residual_refuses_function (a : Admission) (xs : List ControlShape)
    (s : ControlShape) (hmem : s ∈ xs) (hun : s.isStructured = false) (v : Verdict) :
    consumerVerdict (toImportOutcome (checkShapes a xs)) v ≠ .safe := by
  apply refused_outcome_never_safe
  intro hadm
  have hs := (checkShapes_admitted_iff a xs).mp hadm s hmem
  exact unstructured_always_refused a s hun hs

/-! ## Operational sub-models mirroring `typed_source_control.rs` -/

/-- Raw items found at the top level of a `switch` compound body, modelling
`Importer::switch_item` and `Importer::control_statement`. -/
inductive RawSwitchItem where
  | caseConst (c : Nat)
  | defaultLabel
  | ordinaryStmt
  | topLevelDecl
  | topLevelLabel
  | nestedCase
  | gnuRange
  deriving DecidableEq, Repr

/-- Top-level `switch` body validator (`Importer::switch_item`). -/
def checkSwitchBody : List RawSwitchItem → Option RefusalReason
  | [] => none
  | .caseConst _ :: rest => checkSwitchBody rest
  | .defaultLabel :: rest => checkSwitchBody rest
  | .ordinaryStmt :: rest => checkSwitchBody rest
  | .topLevelDecl :: _ => some .switchTopLevelDeclOrLabel
  | .topLevelLabel :: _ => some .switchTopLevelDeclOrLabel
  | .nestedCase :: _ => some .nestedCaseOutsideSwitchTopLevel
  | .gnuRange :: _ => some .gnuCaseRangeOutsideRouteT

theorem checkSwitchBody_refuses_topLevelDecl (pre post : List RawSwitchItem) :
    checkSwitchBody (pre ++ .topLevelDecl :: post) ≠ none := by
  induction pre with
  | nil => simp [checkSwitchBody]
  | cons x rest ih =>
    cases x <;> simp [checkSwitchBody, ih]

theorem checkSwitchBody_refuses_topLevelLabel (pre post : List RawSwitchItem) :
    checkSwitchBody (pre ++ .topLevelLabel :: post) ≠ none := by
  induction pre with
  | nil => simp [checkSwitchBody]
  | cons x rest ih =>
    cases x <;> simp [checkSwitchBody, ih]

theorem checkSwitchBody_refuses_nestedCase (pre post : List RawSwitchItem) :
    checkSwitchBody (pre ++ .nestedCase :: post) ≠ none := by
  induction pre with
  | nil => simp [checkSwitchBody]
  | cons x rest ih =>
    cases x <;> simp [checkSwitchBody, ih]

theorem checkSwitchBody_refuses_gnuRange (pre post : List RawSwitchItem) :
    checkSwitchBody (pre ++ .gnuRange :: post) ≠ none := by
  induction pre with
  | nil => simp [checkSwitchBody]
  | cons x rest ih =>
    cases x <;> simp [checkSwitchBody, ih]

theorem clean_switch_body_accepted :
    checkSwitchBody [.caseConst 1, .ordinaryStmt, .defaultLabel, .ordinaryStmt] = none := rfl

/-- Source-order label/goto scanner modelling `Importer::labels` in
`typed_source_control.rs`: recording each `LabelStmt` before its body ensures
every backward or self-targeting `goto` is detected and refused. -/
inductive LabelEvent where
  | defineLabel (id : Nat)
  | gotoLabel (id : Nat)
  deriving DecidableEq, Repr

def scanGotos : List Nat → List LabelEvent → Bool
  | _, [] => true
  | seen, .defineLabel id :: rest => scanGotos (id :: seen) rest
  | seen, .gotoLabel id :: rest => !seen.contains id && scanGotos seen rest

theorem scanGotos_keeps_seen (events : List LabelEvent) : ∀ (seen : List Nat) (id : Nat),
    id ∈ seen → scanGotos seen (events ++ [.gotoLabel id]) = false := by
  induction events with
  | nil =>
    intro seen id hmem
    simp [scanGotos, hmem]
  | cons ev rest ih =>
    intro seen id hmem
    cases ev with
    | defineLabel d =>
      simp only [List.cons_append, scanGotos]
      exact ih (d :: seen) id (List.mem_cons_of_mem d hmem)
    | gotoLabel g =>
      simp only [List.cons_append, scanGotos]
      rw [ih seen id hmem, Bool.and_false]

/-- Any `goto` to a label already defined earlier in source order is refused. -/
theorem backward_goto_scanner_refuses (mid : List LabelEvent) (seen : List Nat) (id : Nat) :
    scanGotos seen (.defineLabel id :: (mid ++ [.gotoLabel id])) = false := by
  simp only [scanGotos]
  exact scanGotos_keeps_seen mid (id :: seen) id List.mem_cons_self

/-- A forward `goto` followed by its label definition is accepted by the
source-order scanner. -/
theorem forward_goto_scanner_accepts (id : Nat) :
    scanGotos [] [.gotoLabel id, .defineLabel id] = true := by
  simp [scanGotos]

/-- Block-level forward-`goto` execution model mirroring `control::enter_statement`
and `finish` (`control::untaken`). -/
inductive BlockStep where
  | stmt
  | decl
  | label (id : Nat)
  | gotoFwd (id : Nat)
  | ifArmWithLabel (id : Nat)
  deriving DecidableEq, Repr

def stepContainsLabel (target : Nat) : BlockStep → Bool
  | .label id => id == target
  | .ifArmWithLabel id => id == target
  | _ => false

def hasLaterLabel (target : Nat) (rest : List BlockStep) : Bool :=
  rest.any (stepContainsLabel target)

/-- Execute a block's statements with an optional pending forward `goto`.
Returns `Except RefusalReason (Option Nat)` where `Except.ok none` means all
jumps were resolved cleanly. -/
def execBlock : Option Nat → List BlockStep → Except RefusalReason (Option Nat)
  | pending, [] => .ok pending
  | pending, step :: rest =>
    -- `enter_statement`: resume pending goto at top-level label; refuse decl if skipped.
    let pending' := match step, pending with
      | .label id, some t => if id == t then none else some t
      | _, p => p
    match step, pending' with
    | .decl, some t =>
      if hasLaterLabel t rest then
        .error .gotoSkipsDeclaration
      else
        execBlock (some t) rest
    | .gotoFwd id, none => execBlock (some id) rest
    | _, p => execBlock p rest

/-- `finish`: any pending `goto` remaining at function exit (e.g. targeting a
label inside an `if` arm, loop, or `switch` body) is refused by name. -/
def finishBlock (steps : List BlockStep) : ShapeOutcome :=
  match execBlock none steps with
  | .error r => .refused r
  | .ok none => .admitted
  | .ok (some _) => .refused .gotoTargetNotLaterEnclosing

/-- Operational witness: `goto` into an `if` arm leaves the jump untaken and
is refused at `finish`. -/
theorem exec_goto_into_if_arm_refused (id : Nat) :
    finishBlock [.gotoFwd id, .ifArmWithLabel id] = .refused .gotoTargetNotLaterEnclosing := by
  simp [finishBlock, execBlock]

/-- Operational witness: `goto` skipping a declaration into its target scope
is refused at the declaration by `enter_statement`. -/
theorem exec_goto_skipping_decl_refused (id : Nat) :
    finishBlock [.gotoFwd id, .decl, .label id] = .refused .gotoSkipsDeclaration := by
  simp [finishBlock, execBlock, hasLaterLabel, stepContainsLabel]

/-- Operational witness: forward `goto` to a later label in the same enclosing
block without skipping a declaration is admitted. -/
theorem exec_forward_goto_enclosing_admitted (id : Nat) :
    finishBlock [.gotoFwd id, .stmt, .label id] = .admitted := by
  simp [finishBlock, execBlock]

end QCore.RouteTControlShapeResiduals
