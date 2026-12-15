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
# A return-correlated write (card OUT-PARAM-ON-RETURN-INIT, gateway rule 123)

The abstract rule implemented by
`crates/qcore-c-gateway/src/return_correlated_write.rs` (`discharges`,
`missing_after`) and `ReturnRelation::implies`
(`crates/qcore-schemas/src/relational_post.rs`), applied by the source
review's must-initialize walk
(`crates/qcore-c-gateway/src/index_extent/source_observations.rs`).

A declaration states `resource_on_return(OP, K, resource_written(p))`
(contract specification §C04.13.3): on every normal return whose value `v`
satisfies `v OP K` (`fact`), the callee stored a value into the whole object
`p` designates. That is the premise, `Written fact v := fact.sat v`. At
`f(…, &x, …)` the walk keeps `x` possibly missing, and removes it only on a
branch edge whose condition proves a relation `e` on the call's result, when
the declaration stands, the actual is exactly `&x`, the result reaches the
condition directly or through a protected witness, and `e` implies `fact`.

* `discharged_use_is_written`: on a discharging edge, **every** return value
  that reaches it lies in the written class, so `x` was written on every path
  that reaches the use (the obligation is discharged on that path).
* `a_reaching_unwritten_value_keeps_missing`: if any value reaching the edge
  lies outside the written class, `x` stays missing (fail-closed). The
  failing branch, a different constant and a weaker relation are instances
  (`failure_branch_keeps_missing`, `wrong_constant_keeps_missing`,
  `weaker_relation_keeps_missing`); an untested, discarded or overwritten
  result has no edge (`untested_result_keeps_missing`), and an unprotected
  witness, an inexact actual or a withdrawn declaration refuse
  (`every_premise_is_needed`).
* `the_rule_only_removes`: the rule never adds a missing initialization and
  never removes one it was not given; it changes no custody.
* `the_measured_shapes_discharge`: non-vacuity, on the Fluent Bit shapes.

Faithful extraction of C (that `&x` with no conversion names the whole of `x`
in the callee's pointee type, and that a protected witness is written only by
the assignments the walk reads) and the declared write itself are premises
(trust boundary 28). `tests/vectors/return_correlated_write.vectors.json`
binds the Rust decision to `dischargesArgs` and `impliesArgs`.
-/

namespace QCore.ReturnCorrelatedWrite

open QCore.RelationalPost

-- The relation operators, re-exported for the bound vector table.
export QCore.RelationalPost (Op)

/-- The complement relation, `!(x OP k)`. -/
def negRel (r : Rel) : Rel := ⟨r.op.neg, r.k⟩

theorem negRel_sat (r : Rel) (x : Int) : (negRel r).sat x = !r.sat x := by
  simp only [negRel, Rel.sat]
  exact QCore.RelationalPost.neg_sat r.op r.k x

/-- `ReturnRelation::implies`: no value satisfies `e` and not `f`. -/
def implies (e f : Rel) : Bool := !meets e (negRel f)

/-- `implies` is sound: every value satisfying `e` satisfies `f`. -/
theorem implies_sound (e f : Rel) (h : implies e f = true) (x : Int)
    (he : e.sat x = true) : f.sat x = true := by
  cases hf : f.sat x
  · have hn : (negRel f).sat x = true := by rw [negRel_sat, hf]; rfl
    have hm := meets_complete e (negRel f) x he hn
    rw [implies, hm] at h
    exact absurd h (by decide)
  · rfl

/-- `implies` is complete: it answers `true` whenever `e` entails `f`. -/
theorem implies_complete (e f : Rel) (h : ∀ x, e.sat x = true → f.sat x = true) :
    implies e f = true := by
  cases hm : meets e (negRel f)
  · rw [implies, hm]; rfl
  · obtain ⟨x, he, hn⟩ := meets_sound _ _ hm
    rw [negRel_sat, h x he] at hn
    exact absurd hn (by decide)

/-- The facts about one written position at one call site. -/
structure Site where
  /-- The declaration stands at this arity (not withdrawn, pinned). -/
  stands : Bool
  /-- The actual is exactly `&x`. -/
  exactActual : Bool
  /-- The result reaches the condition directly or through a protected
  automatic witness. -/
  witness : Bool
  deriving DecidableEq, Repr

/-- `return_correlated_write::discharges`: `none` is a result no condition
tests (discarded, overwritten, or not yet tested). -/
def discharges (s : Site) (edge : Option Rel) (fact : Rel) : Bool :=
  match edge with
  | some e => s.stands && s.exactActual && s.witness && implies e fact
  | none => false

/-- `return_correlated_write::missing_after`. -/
def missingAfter (missing : Bool) (s : Site) (edge : Option Rel) (fact : Rel) : Bool :=
  missing && !discharges s edge fact

/-- The premise: the callee wrote `x` on every return in the written class. -/
def Written (fact : Rel) (v : Int) : Prop := fact.sat v = true

/-- **Discharged on every reaching path.** On a discharging edge every
returned value consistent with the edge is one on which the callee wrote
`x`. -/
theorem discharged_use_is_written (s : Site) (e fact : Rel)
    (h : discharges s (some e) fact = true) (v : Int) (hv : e.sat v = true) :
    Written fact v := by
  simp only [discharges, Bool.and_eq_true] at h
  exact implies_sound e fact h.2 v hv

/-- **Fail-closed.** A value reaching the edge outside the written class
keeps `x` missing. -/
theorem a_reaching_unwritten_value_keeps_missing (s : Site) (e fact : Rel) (v : Int)
    (hv : e.sat v = true) (hf : fact.sat v = false) :
    missingAfter true s (some e) fact = true := by
  cases hd : discharges s (some e) fact
  · simp [missingAfter, hd]
  · have := discharged_use_is_written s e fact hd v hv
    simp [Written, hf] at this

/-- Every relation has a value outside it. -/
theorem exists_outside (f : Rel) : ∃ v, f.sat v = false := by
  obtain ⟨o, k⟩ := f
  cases o
  · exact ⟨k + 1, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩
  · exact ⟨k, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩
  · exact ⟨k, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩
  · exact ⟨k + 1, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩
  · exact ⟨k, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩
  · exact ⟨k - 1, by simp only [Rel.sat, holds, decide_eq_false_iff_not]; omega⟩

/-- The failing branch (the negated relation) never discharges. -/
theorem failure_branch_keeps_missing (s : Site) (fact : Rel) :
    missingAfter true s (some (negRel fact)) fact = true := by
  obtain ⟨v, hv⟩ := exists_outside fact
  apply a_reaching_unwritten_value_keeps_missing s (negRel fact) fact v _ hv
  rw [negRel_sat, hv]; rfl

/-- A test against another constant never discharges an `eq` write. -/
theorem wrong_constant_keeps_missing (s : Site) (k k' : Int) (h : k' ≠ k) :
    missingAfter true s (some ⟨.eq, k'⟩) ⟨.eq, k⟩ = true :=
  a_reaching_unwritten_value_keeps_missing s _ _ k' (by simp [Rel.sat, holds])
    (by simp [Rel.sat, holds, h])

/-- `r >= 0` does not prove `r == 0`. -/
theorem weaker_relation_keeps_missing (s : Site) :
    missingAfter true s (some ⟨.ge, 0⟩) ⟨.eq, 0⟩ = true :=
  a_reaching_unwritten_value_keeps_missing s _ _ 1 (by decide) (by decide)

/-- A result no condition tests (ignored, overwritten, used before the test)
never discharges. -/
theorem untested_result_keeps_missing (s : Site) (fact : Rel) :
    missingAfter true s none fact = true := by
  simp [missingAfter, discharges]

/-- Each site premise is needed: dropping any one keeps `x` missing. -/
theorem every_premise_is_needed (s : Site) (e fact : Rel)
    (h : s.stands = false ∨ s.exactActual = false ∨ s.witness = false) :
    missingAfter true s (some e) fact = true := by
  rcases h with h | h | h <;> simp [missingAfter, discharges, h]

/-- The rule only removes, and only what it was given. -/
theorem the_rule_only_removes (m : Bool) (s : Site) (edge : Option Rel) (fact : Rel) :
    (missingAfter m s edge fact = true → m = true) ∧ missingAfter false s edge fact = false := by
  constructor
  · intro h
    simp only [missingAfter, Bool.and_eq_true] at h
    exact h.1
  · simp [missingAfter]

/-- The full site the measured shapes meet. -/
def admitted : Site := ⟨true, true, true⟩

/-- Non-vacuity on the Fluent Bit shapes: `if (r == 0)`, `if (r != 0) return;`
(its false edge), `if (!r)`, and a `== 8` test of a `!= -1` write. -/
theorem the_measured_shapes_discharge :
    missingAfter true admitted (some ⟨.eq, 0⟩) ⟨.eq, 0⟩ = false ∧
    missingAfter true admitted (some (negRel ⟨.ne, 0⟩)) ⟨.eq, 0⟩ = false ∧
    missingAfter true admitted (some ⟨.eq, 8⟩) ⟨.ne, -1⟩ = false := by
  decide

/-! ## The bound decision -/

/-- `discharges`, flattened for the vector table: `tested = false` is the
untested result. -/
def dischargesArgs (stands exactActual witness tested : Bool) (eop : Op) (ek : Int)
    (fop : Op) (fk : Int) : Bool :=
  discharges ⟨stands, exactActual, witness⟩ (if tested then some ⟨eop, ek⟩ else none) ⟨fop, fk⟩

/-- `ReturnRelation::implies`, flattened for the vector table. -/
def impliesArgs (eop : Op) (ek : Int) (fop : Op) (fk : Int) : Bool :=
  implies ⟨eop, ek⟩ ⟨fop, fk⟩

theorem dischargesArgs_sound (stands exactActual witness tested : Bool) (eop : Op) (ek : Int)
    (fop : Op) (fk : Int)
    (h : dischargesArgs stands exactActual witness tested eop ek fop fk = true) (v : Int)
    (hv : holds eop ek v = true) : holds fop fk v = true := by
  cases tested
  · simp [dischargesArgs, discharges] at h
  · exact discharged_use_is_written _ ⟨eop, ek⟩ ⟨fop, fk⟩ (by simpa [dischargesArgs] using h) v hv

end QCore.ReturnCorrelatedWrite
