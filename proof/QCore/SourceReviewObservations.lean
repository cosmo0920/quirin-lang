-- SPDX-License-Identifier: Apache-2.0

import QCore.NullDeref

/-! The source review checks unresolved fixed-array writes and the possible
absence of a local argument's initialization on an incoming edge. The C AST,
source coordinates and declared out modes are premises of the reading. -/

namespace QCore.SourceReviewObservations

open QCore.NullDeref (Verdict)

structure Incoming where
  live : Bool
  missing : Bool

/-- A return eliminates an incoming edge. For two live edges the Rust state
keeps the union of their unresolved initializations. -/
def joinMissing (a b : Incoming) : Bool :=
  (a.live && a.missing) || (b.live && b.missing)

theorem live_missing_survives_join (a b : Incoming)
    (ha : a.live = true) (hm : a.missing = true) : joinMissing a b = true := by
  simp [joinMissing, ha, hm]

theorem dead_predecessor_adds_no_obligation (a b : Incoming) (ha : a.live = false) :
    joinMissing a b = (b.live && b.missing) := by simp [joinMissing, ha]

/-- A selected out mode initializes its directly addressed destination.
Any unselected, borrowed or withdrawn mode retains the previous possibility. -/
def afterOut (missing selectedOut : Bool) := missing && !selectedOut

theorem an_unselected_out_preserves_missing (m : Bool) : afterOut m false = m := by
  simp [afterOut]

theorem a_selected_out_discharges : afterOut true true = false := by decide

/-- Card OUT-PARAM-UNCONDITIONAL-WRITERS (`resource_written(p)`, contract
specification C04.2): a plain declaration that stores a complete value through
`p` on every normal return initializes the addressed local. Rust's
`source_observations::written_discharges` decides on the same five facts: the
callee is named directly (no cast or indirect callee), the declaration has no
return-code classes, its arity matches the call, the position is declared
written, and the actual is the uncast address `&NAME`. The Rust decision is
bound to the `decision-vectors/1` rows of
`tests/vectors/source_review_written.vectors.json`
(`QCore.Vectors.SourceReviewObservationsVectors`). Whether the declaration is true
of the callee's body is the reviewed contract, a premise of this reading. -/
def writtenDischarges (directCallee plainDeclaration arityMatches declaredWritten
    uncastAddress : Bool) : Bool :=
  directCallee && plainDeclaration && arityMatches && declaredWritten && uncastAddress

/-- The written reading fails closed: it discharges only when every fact holds. -/
theorem written_discharge_needs_every_fact (d p a w u : Bool)
    (h : writtenDischarges d p a w u = true) :
    d = true ∧ p = true ∧ a = true ∧ w = true ∧ u = true := by
  cases d <;> cases p <;> cases a <;> cases w <;> cases u <;> simp [writtenDischarges] at h ⊢

/-- A cast or indirect callee keeps the possibility of a missing initialization. -/
theorem indirect_callee_keeps_missing (p a w u : Bool) :
    afterOut true (writtenDischarges false p a w u) = true := by
  simp [afterOut, writtenDischarges]

/-- A cast address keeps the possibility of a missing initialization. -/
theorem cast_address_keeps_missing (d p a w : Bool) :
    afterOut true (writtenDischarges d p a w false) = true := by
  simp [afterOut, writtenDischarges]

/-- A position not declared written (a plain borrow) keeps the possibility. -/
theorem undeclared_position_keeps_missing (d p a u : Bool) :
    afterOut true (writtenDischarges d p a false u) = true := by
  simp [afterOut, writtenDischarges]

/-- A declaration with return-code classes is not read as an unconditional write. -/
theorem relational_declaration_keeps_missing (d a w u : Bool) :
    afterOut true (writtenDischarges d false a w u) = true := by
  simp [afterOut, writtenDischarges]

/-- With every fact, the declared write discharges the addressed local. -/
theorem a_declared_uncast_write_discharges :
    afterOut true (writtenDischarges true true true true true) = false := by decide

/-- On a compound boolean edge, only `&&` on the true edge and `||` on the
false edge establish both sub-conditions; the opposite edges stay fail-closed. -/
def compoundDischarge (isAnd truth leftSelected rightSelected : Bool) : Bool :=
  if isAnd == truth then leftSelected || rightSelected else false

theorem and_true_edge_discharges_either (l r : Bool) :
    compoundDischarge true true l r = (l || r) := by
  simp [compoundDischarge]

theorem or_false_edge_discharges_either (l r : Bool) :
    compoundDischarge false false l r = (l || r) := by
  simp [compoundDischarge]

theorem and_false_edge_fail_closed (l r : Bool) :
    compoundDischarge true false l r = false := by
  simp [compoundDischarge]

theorem or_true_edge_fail_closed (l r : Bool) :
    compoundDischarge false true l r = false := by
  simp [compoundDischarge]

/-- Jumping via `goto` eliminates fallthrough while delivering its state to the
target label; joining at the label preserves any missing initialization from
either the fallthrough edge or the `goto` edge. -/
theorem goto_label_join_preserves_missing (fallthrough gotoEdge : Incoming)
    (hg : gotoEdge.live = true) (hm : gotoEdge.missing = true) :
    joinMissing fallthrough gotoEdge = true := by
  simp [joinMissing, hg, hm]

/-- Review evidence is a separate field alongside the existing custody result. -/
structure Leaf where
  custody : Verdict
  observations : List String

def attach (leaf : Leaf) (rows : List String) : Leaf := {leaf with observations := rows}

theorem observations_preserve_custody (leaf : Leaf) (rows : List String) :
    (attach leaf rows).custody = leaf.custody := rfl

end QCore.SourceReviewObservations
