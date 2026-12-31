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

import QCore.ReviewHoldStanding

/-! # Concrete reasons of contract-pin-mismatch holds on the row they hold

Card **W47-PIN-MISMATCH-ROW-REASON** (contract spec §C06.2, gateway rule 10i,
`crates/qcore-audit/src/pin_hold_reasons.rs`).

Every published function row that records a contract-pin-mismatch held call
(`contract-pin-mismatch`, `Pending` under the standing rule) carries a
`pin_holds` member naming each withheld declaration and its concrete mismatch
reason (`no-lock`, `not-in-lock`, `contract-changed`, `source-changed`, etc.,
with its module, optional lock path, and difference detail).

This module proves:

1. **Completeness.** Every pin-held declaration in a published row appears in
   `pin_holds` with the exact mismatch reason the pin evaluation recorded, and
   nothing is invented outside the pin evaluation.
2. **Additivity.** When a row records no pin-held calls, `pin_holds` is empty
   (omitted in JSON); annotating a row never changes its verdict, and the
   mismatch reason never enters the verdict.
3. **Fail-closed.** If a row records a pin-held call (`qcore_pin_mismatch__`)
   that the pin evaluation cannot name (`env d = none`), annotation fails and
   publishes no row.
4. **Standing & composition.** A `Pending` row annotated with its pin holds
   stays `Pending` and names every hold, and report composition preserves
   every row's pin holds.
-/

namespace QCore.PinMismatchRowReason

open VerdictSemigroup
open QCore.ReviewHoldStanding

/-- The concrete mismatch reason a pin evaluation assigns to a withheld
pinned declaration (`qcore_schemas::contract_revision::PinMismatchReason`). -/
inductive PinMismatchReason where
  | noLock
  | notInLock
  | contractChanged
  | sourceChanged
  | tipUnresolved
  | libraryVersionChanged
  | dependencyChanged
  deriving DecidableEq, Repr

/-- The stable kebab-case spelling serialized in `pin_holds[*].reason`. -/
def PinMismatchReason.asStr : PinMismatchReason → String
  | .noLock => "no-lock"
  | .notInLock => "not-in-lock"
  | .contractChanged => "contract-changed"
  | .sourceChanged => "source-changed"
  | .tipUnresolved => "tip-unresolved"
  | .libraryVersionChanged => "library-version-changed"
  | .dependencyChanged => "dependency-changed"

theorem PinMismatchReason.asStr_injective {r₁ r₂ : PinMismatchReason}
    (h : r₁.asStr = r₂.asStr) : r₁ = r₂ := by
  cases r₁ <;> cases r₂ <;> simp [asStr] at h <;> rfl

/-- The pin-evaluation record withheld for one declaration
(`qcore_schemas::contract_revision::PinMismatch`). -/
structure PinMismatch where
  module : String
  reason : PinMismatchReason
  lock : Option String
  detail : String
  deriving DecidableEq, Repr

/-- One published `pin_holds` entry: the withheld declaration and its
concrete pin-mismatch record. -/
structure PinHold where
  declaration : String
  mismatch : PinMismatch
  deriving DecidableEq, Repr

/-- The pin-evaluation environment: the mismatch record of each declaration
withheld for a pin mismatch, `none` for a name not withheld. -/
abbrev PinEnv := String → Option PinMismatch

/-- `row_pin_holds`: every pin-held callee's concrete mismatch record, in
order; `none` when any held callee is absent from `env` (fail-closed). -/
def pinHoldsOf (env : PinEnv) : List String → Option (List PinHold)
  | [] => some []
  | d :: ds =>
    match env d, pinHoldsOf env ds with
    | some m, some rest => some (PinHold.mk d m :: rest)
    | _, _ => none

/-- Additivity: no pin-held calls produces an empty hold list (omitted in
JSON). -/
theorem pinHoldsOf_nil (env : PinEnv) : pinHoldsOf env [] = some [] := rfl

/-- Completeness: every pin-held declaration appears in `pin_holds` with its
exact mismatch record from the pin evaluation. -/
theorem pinHoldsOf_names_every_mismatch {env : PinEnv} {ds : List String} {hs : List PinHold}
    (published : pinHoldsOf env ds = some hs) {d : String} (held : d ∈ ds) {m : PinMismatch}
    (withheld : env d = some m) : PinHold.mk d m ∈ hs := by
  induction ds generalizing hs with
  | nil => simp at held
  | cons e es ih =>
    cases he : env e with
    | none => simp [pinHoldsOf, he] at published
    | some m' =>
      cases hr : pinHoldsOf env es with
      | none => simp [pinHoldsOf, he, hr] at published
      | some rest =>
        simp only [pinHoldsOf, he, hr, Option.some.injEq] at published
        subst published
        rcases List.mem_cons.mp held with same | tail
        · subst same
          rw [he, Option.some.injEq] at withheld
          subst withheld
          exact List.mem_cons_self ..
        · exact List.mem_cons_of_mem _ (ih hr tail)

/-- No invention: every published `pin_holds` entry corresponds to a pin-held
callee and its recorded mismatch in `env`. -/
theorem pinHoldsOf_invents_nothing {env : PinEnv} {ds : List String} {hs : List PinHold}
    (published : pinHoldsOf env ds = some hs) {h : PinHold} (member : h ∈ hs) :
    h.declaration ∈ ds ∧ env h.declaration = some h.mismatch := by
  induction ds generalizing hs with
  | nil =>
    simp only [pinHoldsOf, Option.some.injEq] at published
    subst published
    simp at member
  | cons e es ih =>
    cases he : env e with
    | none => simp [pinHoldsOf, he] at published
    | some m' =>
      cases hr : pinHoldsOf env es with
      | none => simp [pinHoldsOf, he, hr] at published
      | some rest =>
        simp only [pinHoldsOf, he, hr, Option.some.injEq] at published
        subst published
        rcases List.mem_cons.mp member with here | later
        · subst here
          exact ⟨List.mem_cons_self .., he⟩
        · obtain ⟨inTail, withheld⟩ := ih hr later
          exact ⟨List.mem_cons_of_mem _ inTail, withheld⟩

/-- Fail-closed: a pin-held callee the pin evaluation does not withhold
publishes no row at all. -/
theorem pinHoldsOf_refuses_an_unnamed_hold {env : PinEnv} {ds : List String} {d : String}
    (held : d ∈ ds) (unnamed : env d = none) : pinHoldsOf env ds = none := by
  induction ds with
  | nil => simp at held
  | cons e es ih =>
    rcases List.mem_cons.mp held with same | tail
    · subst same
      simp [pinHoldsOf, unnamed]
    · have rest := ih tail
      cases he : env e with
      | none => simp [pinHoldsOf, he]
      | some _ => simp [pinHoldsOf, he, rest]

/-- A row holding at least one pin-mismatch call names at least one concrete
mismatch reason. -/
theorem pinHoldsOf_nonempty {env : PinEnv} {d : String} {ds : List String} {hs : List PinHold}
    (published : pinHoldsOf env (d :: ds) = some hs) : hs ≠ [] := by
  cases he : env d with
  | none => simp [pinHoldsOf, he] at published
  | some m =>
    cases hr : pinHoldsOf env ds with
    | none => simp [pinHoldsOf, he, hr] at published
    | some rest =>
      simp only [pinHoldsOf, he, hr, Option.some.injEq] at published
      subst published
      simp

/-- A published row: the values its verdict folds and the `pin_holds` it
lists. -/
structure Published where
  values : List V
  pinHolds : List PinHold

def Published.verdict (p : Published) : V := fold p.values

/-- `annotate_unit` on one row. -/
def annotate (env : PinEnv) (callees : List String) (values : List V) : Option Published :=
  (pinHoldsOf env callees).map (Published.mk values)

theorem annotate_holds {env : PinEnv} {cs : List String} {values : List V} {p : Published}
    (annotated : annotate env cs values = some p) :
    p.values = values ∧ pinHoldsOf env cs = some p.pinHolds := by
  unfold annotate at annotated
  cases h : pinHoldsOf env cs with
  | none => simp [h] at annotated
  | some hs =>
    simp only [h, Option.map_some, Option.some.injEq] at annotated
    subst annotated
    exact ⟨rfl, rfl⟩

/-- Additivity: when a row holds no pin-mismatch calls, `annotate` succeeds
with an empty `pin_holds` list and unchanged values. -/
theorem annotate_empty_callees_has_no_holds (env : PinEnv) (values : List V) :
    annotate env [] values = some ⟨values, []⟩ := rfl

/-- Annotating `pin_holds` never changes a row's verdict. -/
theorem annotation_keeps_the_verdict {env : PinEnv} {cs : List String} {values : List V}
    {p : Published} (annotated : annotate env cs values = some p) :
    p.verdict = fold values := by
  unfold Published.verdict
  rw [(annotate_holds annotated).1]

/-- Adding pin holds never changes the verdict value. -/
theorem adding_pin_holds_never_changes_the_verdict (p : Published) (extra : List PinHold) :
    (Published.mk p.values (p.pinHolds ++ extra)).verdict = fold p.values := rfl

/-- The concrete mismatch reason never enters the verdict: two pin
environments that differ in reasons annotate a row to the same verdict. -/
theorem the_reason_never_changes_the_verdict {env env' : PinEnv} {cs : List String}
    {values : List V} {p p' : Published} (annotated : annotate env cs values = some p)
    (annotated' : annotate env' cs values = some p') : p.verdict = p'.verdict := by
  rw [annotation_keeps_the_verdict annotated, annotation_keeps_the_verdict annotated']

/-- Every pin-held declaration in a published row appears in `pin_holds` with
its concrete mismatch reason. -/
theorem every_pin_hold_names_its_concrete_reason {env : PinEnv} {cs : List String}
    {values : List V} {p : Published} (annotated : annotate env cs values = some p)
    {d : String} (held : d ∈ cs) {m : PinMismatch} (withheld : env d = some m) :
    PinHold.mk d m ∈ p.pinHolds :=
  pinHoldsOf_names_every_mismatch (annotate_holds annotated).2 held withheld

/-- Two pin holds on one row: both are listed. -/
theorem two_pin_holds_on_one_row_list_both {env : PinEnv} {d₁ d₂ : String}
    {m₁ m₂ : PinMismatch} {values : List V} {p : Published}
    (annotated : annotate env [d₁, d₂] values = some p)
    (first : env d₁ = some m₁) (second : env d₂ = some m₂) :
    PinHold.mk d₁ m₁ ∈ p.pinHolds ∧ PinHold.mk d₂ m₂ ∈ p.pinHolds :=
  ⟨every_pin_hold_names_its_concrete_reason annotated (by simp) first,
    every_pin_hold_names_its_concrete_reason annotated (by simp) second⟩

/-- Fail-closed: a row holding a pin-mismatch call the pin evaluation cannot
name is not published. -/
theorem an_unnamed_pin_hold_is_not_published {env : PinEnv} {cs : List String} {values : List V}
    {d : String} (held : d ∈ cs) (unnamed : env d = none) :
    annotate env cs values = none := by
  simp [annotate, pinHoldsOf_refuses_an_unnamed_hold held unnamed]

/-- Every published `pin_holds` entry came from `env` for a held callee. -/
theorem every_published_pin_hold_came_from_env {env : PinEnv} {cs : List String}
    {values : List V} {p : Published} (annotated : annotate env cs values = some p)
    {h : PinHold} (member : h ∈ p.pinHolds) :
    h.declaration ∈ cs ∧ env h.declaration = some h.mismatch :=
  pinHoldsOf_invents_nothing (annotate_holds annotated).2 member

/-- End to end with the standing rule: a row `Row.published` makes `Pending`,
annotated over what `settle` records (`Row.settled`), stays `Pending`, names
every pin hold's concrete reason, and has a non-empty `pin_holds` list when
at least one pin-mismatch call is held. -/
theorem a_pending_row_stays_pending_and_names_every_pin_hold (row : Row) {env : PinEnv}
    {cs : List String} {p : Published} (annotated : annotate env cs row.settled = some p)
    (pending : row.published = .pending) :
    p.verdict = .pending ∧
      (∀ d ∈ cs, ∀ m, env d = some m → PinHold.mk d m ∈ p.pinHolds) ∧
      (cs ≠ [] → p.pinHolds ≠ []) := by
  refine ⟨?_, fun d held m withheld =>
    every_pin_hold_names_its_concrete_reason annotated held withheld, ?_⟩
  · rw [annotation_keeps_the_verdict annotated, Row.the_settled_fold_is_published, pending]
  · intro nonempty
    obtain ⟨d, ds, rfl⟩ := List.exists_cons_of_ne_nil nonempty
    exact pinHoldsOf_nonempty (annotate_holds annotated).2

/-! ### Composition keeps every row's pin holds -/

def Published.reasoned (p : Published) : Reasoned PinHold := ⟨p.verdict, p.pinHolds⟩

/-- Rows composed into a unit, a report or a checkpoint composition: the join. -/
def compose : List (Reasoned PinHold) → Reasoned PinHold
  | [] => Reasoned.identity
  | r :: rs => Reasoned.join r (compose rs)

theorem compose_value (rs : List (Reasoned PinHold)) :
    (compose rs).value = fold (rs.map Reasoned.value) := by
  induction rs with
  | nil => rfl
  | cons r rs ih => simp [compose, Reasoned.join, fold, ih]

theorem compose_append (a b : List (Reasoned PinHold)) :
    compose (a ++ b) = Reasoned.join (compose a) (compose b) := by
  induction a with
  | nil => simp [compose, Reasoned.identity_join]
  | cons r rs ih => simp [compose, ih, Reasoned.join_assoc]

/-- A report merge (`AuditReport::absorb`) or a checkpoint composition never
loses a row's pin hold. -/
theorem composition_never_loses_a_pin_hold {rs : List (Reasoned PinHold)}
    {r : Reasoned PinHold} (member : r ∈ rs) {h : PinHold} (named : h ∈ r.reasons) :
    h ∈ (compose rs).reasons := by
  induction rs with
  | nil => simp at member
  | cons s ss ih =>
    rcases List.mem_cons.mp member with same | later
    · subst same
      exact Reasoned.join_keeps_reasons _ _ h (Or.inl named)
    · exact Reasoned.join_keeps_reasons _ _ h (Or.inr (ih later))

/-- Merging two reports keeps both reports' pin holds. -/
theorem a_merge_keeps_both_reports_pin_holds (a b : List (Reasoned PinHold)) :
    (compose (a ++ b)).reasons = (compose a).reasons ++ (compose b).reasons := by
  rw [compose_append]
  rfl

end QCore.PinMismatchRowReason
