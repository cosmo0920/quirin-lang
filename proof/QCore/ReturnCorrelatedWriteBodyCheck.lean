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

import QCore.ReturnCorrelatedWrite

/-!
# Return-correlated write body check (card RETURN-CORRELATED-WRITE-BODY-CHECK)

The abstract decision implemented by
`crates/qcore-c-gateway/src/return_correlated_write.rs`
(`return_exit_confirms`, `body_confirms`) and wired into the source review's
defining-unit check
(`crates/qcore-c-gateway/src/index_extent/source_observations.rs`).

When a translation unit defines a function carrying a declared
`resource_on_return(OP, K, resource_written(p))` fact, the declaration is no
longer trusted as an unchecked external premise. Instead, the unit's body
must be modeled, have at least one modeled return exit, and every return exit
whose returned value satisfies `(OP, K)` — or is not provably outside
`(OP, K)` — must follow a store through `p`. Otherwise the written fact is
withdrawn fail-closed (`stands` becomes `false`), keeping callers' local
variables uninitialized (`Unknown`). External / non-defining units keep the
declared fact.

`tests/vectors/return_correlated_write_body_check.vectors.json` binds the
Rust decisions to `returnExitConfirmsArgs` and `bodyConfirmsSingleArgs`.
-/

namespace QCore.ReturnCorrelatedWriteBodyCheck

open QCore.RelationalPost
open QCore.ReturnCorrelatedWrite

export QCore.RelationalPost (Op)

/-- One modeled return exit of a defining function's body. -/
structure ReturnExit where
  /-- `*p` was stored on every path reaching this exit (or via a confirmed
  callee write implied by the declared relation). -/
  written : Bool
  /-- Statically known integer constant returned by this exit, or `none` if
  the returned expression is dynamic / unknown. -/
  retVal : Option Int
  deriving DecidableEq, Repr

/-- Whether a concrete returned value `v` is consistent with a modeled exit. -/
def exitConsistent (exit : ReturnExit) (v : Int) : Prop :=
  match exit.retVal with
  | some k => v = k
  | none => True

/-- `return_correlated_write::return_exit_confirms`. -/
def returnExitConfirms (exit : ReturnExit) (fact : Rel) : Bool :=
  if exit.written then
    true
  else
    match exit.retVal with
    | some v => !fact.sat v
    | none => false

/-- `return_correlated_write::body_confirms`. -/
def bodyConfirms (definedInUnit modeled : Bool) (exits : List ReturnExit) (fact : Rel) : Bool :=
  if !definedInUnit then
    true
  else
    modeled && !exits.isEmpty && exits.all (fun exit => returnExitConfirms exit fact)

/-- **Soundness of a single exit check.** If `returnExitConfirms exit fact`
holds, then every returned value `v` consistent with `exit` that lies in
`fact` has `exit.written = true`. -/
theorem returnExitConfirms_sound (exit : ReturnExit) (fact : Rel)
    (h : returnExitConfirms exit fact = true) (v : Int)
    (hcons : exitConsistent exit v) (hsat : fact.sat v = true) :
    exit.written = true := by
  cases hw : exit.written
  · simp only [returnExitConfirms, hw, Bool.false_eq_true, ↓reduceIte] at h
    cases hr : exit.retVal with
    | none =>
      simp only [hr] at h
      exact absurd h (by decide)
    | some k =>
      simp only [hr] at h
      simp only [exitConsistent, hr] at hcons
      subst hcons
      rw [hsat] at h
      exact absurd h (by decide)
  · rfl

/-- **Soundness of the defining-unit body check.** When a defining unit's body
confirms `fact`, the body is modeled, has at least one exit, and every exit
whose returned value can satisfy `fact` wrote `*p`. -/
theorem bodyConfirms_sound (modeled : Bool) (exits : List ReturnExit) (fact : Rel)
    (h : bodyConfirms true modeled exits fact = true) :
    modeled = true ∧ exits ≠ [] ∧
      ∀ exit ∈ exits, ∀ v, exitConsistent exit v → fact.sat v = true → exit.written = true := by
  simp only [bodyConfirms, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
    Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true] at h
  obtain ⟨⟨hm, hne⟩, hall⟩ := h
  refine ⟨hm, hne, ?_⟩
  intro exit hmem v hcons hsat
  exact returnExitConfirms_sound exit fact (hall exit hmem) v hcons hsat

/-- **Fail-closed on unmodeled bodies.** An unmodeled body in a defining unit
always withdraws the declared fact. -/
theorem unmodeled_body_withdraws (exits : List ReturnExit) (fact : Rel) :
    bodyConfirms true false exits fact = false := by
  simp [bodyConfirms]

/-- **Fail-closed on empty exits.** A defining body with no modeled returns
always withdraws the declared fact. -/
theorem empty_exits_withdraws (modeled : Bool) (fact : Rel) :
    bodyConfirms true modeled [] fact = false := by
  simp [bodyConfirms]

/-- **Fail-closed on an unwritten return in the class.** If any modeled return
returns a constant satisfying `fact` without writing `*p`, the body check
withdraws the fact. -/
theorem unwritten_in_class_withdraws (modeled : Bool) (exits : List ReturnExit) (fact : Rel)
    (exit : ReturnExit) (hmem : exit ∈ exits) (v : Int)
    (hw : exit.written = false) (hr : exit.retVal = some v) (hsat : fact.sat v = true) :
    bodyConfirms true modeled exits fact = false := by
  cases h : bodyConfirms true modeled exits fact
  · rfl
  · obtain ⟨_, _, hall⟩ := bodyConfirms_sound modeled exits fact h
    have hwritten := hall exit hmem v (by simp [exitConsistent, hr]) hsat
    rw [hw] at hwritten
    exact absurd hwritten (by decide)

/-- **Fail-closed on an unwritten dynamic return.** If any modeled return
returns an unknown/dynamic value without writing `*p`, the body check
withdraws the fact. -/
theorem unwritten_dynamic_withdraws (modeled : Bool) (exits : List ReturnExit) (fact : Rel)
    (exit : ReturnExit) (hmem : exit ∈ exits)
    (hw : exit.written = false) (hr : exit.retVal = none) :
    bodyConfirms true modeled exits fact = false := by
  cases h : bodyConfirms true modeled exits fact
  · rfl
  · obtain ⟨_, _, hall⟩ := bodyConfirms_sound modeled exits fact h
    have hcontra : returnExitConfirms exit fact = false := by
      simp [returnExitConfirms, hw, hr]
    simp only [bodyConfirms, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_true, List.all_eq_true] at h
    have htrue := h.2 exit hmem
    rw [hcontra] at htrue
    exact absurd htrue (by decide)

/-- **External / non-defining units keep the declared fact.** -/
theorem external_unit_keeps_fact (modeled : Bool) (exits : List ReturnExit) (fact : Rel) :
    bodyConfirms false modeled exits fact = true := by
  simp [bodyConfirms]

/-- **Withdrawal forces caller fail-closed.** When the defining-unit body
check withdraws the fact, the caller keeps `x` missing on every edge. -/
theorem withdrawn_body_keeps_missing (s : Site) (modeled : Bool) (exits : List ReturnExit)
    (edge : Option Rel) (fact : Rel)
    (hw : bodyConfirms true modeled exits fact = false) :
    missingAfter true { s with stands := s.stands && bodyConfirms true modeled exits fact }
      edge fact = true := by
  cases edge with
  | none => simp [missingAfter, discharges]
  | some e =>
    apply every_premise_is_needed
    left
    simp [hw]

/-- **Non-vacuity.** A valid `return -1` + `*p = v; return 0` body confirms
`eq 0` and discharges on `== 0`; an unwritten `return 0` or dynamic
`return rc` withdraws `eq 0` and keeps the caller missing. -/
theorem body_check_non_vacuous :
    bodyConfirms true true [⟨false, some (-1)⟩, ⟨true, some 0⟩] ⟨.eq, 0⟩ = true ∧
    bodyConfirms true true [⟨false, some 0⟩, ⟨true, some 0⟩] ⟨.eq, 0⟩ = false ∧
    bodyConfirms true true [⟨false, none⟩, ⟨true, some 0⟩] ⟨.eq, 0⟩ = false ∧
    missingAfter true
      { admitted with
        stands := admitted.stands &&
          bodyConfirms true true [⟨false, some (-1)⟩, ⟨true, some 0⟩] ⟨.eq, 0⟩ }
      (some ⟨.eq, 0⟩) ⟨.eq, 0⟩ = false := by
  decide

/-! ## The bound decisions -/

/-- `returnExitConfirms`, flattened for the vector table. -/
def returnExitConfirmsArgs (written knownRet : Bool) (retVal : Int) (fop : Op) (fk : Int) : Bool :=
  returnExitConfirms ⟨written, if knownRet then some retVal else none⟩ ⟨fop, fk⟩

/-- `bodyConfirms` on a zero- or one-exit body, flattened for the vector table. -/
def bodyConfirmsSingleArgs (definedInUnit modeled nonEmpty written knownRet : Bool) (retVal : Int)
    (fop : Op) (fk : Int) : Bool :=
  let exits := if nonEmpty then [⟨written, if knownRet then some retVal else none⟩] else []
  bodyConfirms definedInUnit modeled exits ⟨fop, fk⟩

theorem returnExitConfirmsArgs_sound (written knownRet : Bool) (retVal : Int)
    (fop : Op) (fk : Int)
    (h : returnExitConfirmsArgs written knownRet retVal fop fk = true) (v : Int)
    (hcons : exitConsistent ⟨written, if knownRet then some retVal else none⟩ v)
    (hsat : holds fop fk v = true) :
    written = true :=
  returnExitConfirms_sound ⟨written, if knownRet then some retVal else none⟩ ⟨fop, fk⟩
    h v hcons hsat

end QCore.ReturnCorrelatedWriteBodyCheck
