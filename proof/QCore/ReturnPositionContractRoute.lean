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

import QCore.ReturnPositionEscape

/-!
# The contract route to `TrackedBasesAreBound` (FQ-71)

Rule 5b answers a `return` of an admitted pointer-valued access chain with
`returned_place: None`, and `QCore.ReturnPositionEscape` shows that answer agrees
with escaping the canonical place on every admitted chain **conditional on**
`TrackedBasesAreBound`: the projection tracks no place whose base the body does
not bind. The rule named one route to falsifying that premise, a widening of
member typing (`FB-BACKLOG-CUSTODY`). Follow-up
`RETURN-POSITION-PREMISE-CONTRACT-ROUTE` asked whether a contract declaration
carrying `resource_stored` or `resource_removed` is a second.

This module answers for the three ways such a declaration acts, each matching a
Rust fact measured at the card's base and pinned by the verdict-locked suite
`return_position_contract_route`:

* a `Stored` or `Removed` **parameter** effect changes only the site-keyed
  containment relation (`attach_contained_resource`,
  `detach_contained_resource`). It tracks no place, so it **preserves** the
  premise outright — `a_parameter_effect_preserves_the_premise`;
* every **actual** of a contracted call is bound by the lexical closure
  (`typed_field_access::bound_names` binds every name inside a call's argument
  list). Stated as the premise `ActualsAreBound`; under it a chain rooted at an
  actual is refused — `a_chain_on_a_contracted_actual_is_refused`;
* a `Removed` **result** binds the call's destination. A plain destination is
  written there (`x = …`), so bound; a member destination is a field store,
  refused before any effect unless its owner resolves to one live identity this
  body acquired (`resolved_aggregate_owner`), and such an owner is bound. Stated
  as `DestinationBasesBound`; under it the gated bind preserves the premise —
  `a_gated_result_bind_preserves_the_premise` — and
  `an_ungated_member_bind_breaks_the_premise` shows the owner gate is the
  load-bearing step, not decoration.

## What is a premise here

`ActualsAreBound` and `DestinationBasesBound` are faithful-extraction facts
about the Rust token readers, of the same kind as `TrackedBasesAreBound` itself
(constraint 28): stated, not proved. What is proved is that under them a
`Stored`/`Removed` declaration cannot put a tracked place on an admitted chain,
so the contract corpus is not a second route **while the gate and the closure
read as they do**. A future mode that binds a place-keyed binding at a member of
a name outside the call's actuals, without the owner gate, is exactly the case
`an_ungated_member_bind_breaks_the_premise` exhibits; rule 5b names that as the
contract-route trigger.
-/

namespace QCore.ReturnPositionContractRoute

open QCore.ChainedAccess
open QCore.ReturnPositionEscape

/-- The projection, as far as this premise reads it: a place-keyed tracked
    predicate (the `pointers` / `field_links` bindings, whose keys are places)
    and the site-keyed containment relation (`contained`, owner site to child
    site), which names no place. -/
structure Projection where
  tracked : Chain → Bool
  contained : List (Nat × Nat)

/-- A `Stored` or `Removed` parameter effect, by owner and child site. -/
inductive ParameterEffect where
  | stored (owner child : Nat)
  | removed (owner child : Nat)
  deriving DecidableEq

/-- `attach_contained_resource` / `detach_contained_resource`: the containment
    relation moves; no place binding does. -/
def applyParameter : ParameterEffect → Projection → Projection
  | .stored owner child, p => { p with contained := (owner, child) :: p.contained }
  | .removed owner child, p =>
      { p with contained := p.contained.filter (fun e => e != (owner, child)) }

/-! ## Parameter effects track no place -/

theorem a_parameter_effect_tracks_no_place (e : ParameterEffect) (p : Projection) :
    (applyParameter e p).tracked = p.tracked := by
  cases e <;> rfl

theorem a_parameter_effect_preserves_the_premise (e : ParameterEffect) (p : Projection)
    (inv : TrackedBasesAreBound p.tracked) :
    TrackedBasesAreBound (applyParameter e p).tracked := by
  rw [a_parameter_effect_tracks_no_place]
  exact inv

/-- So after any run of `Stored`/`Removed` parameter effects the two `return`
    answers still agree on every admitted chain. -/
theorem after_parameter_effects_the_answers_agree (es : List ParameterEffect)
    (p : Projection) (inv : TrackedBasesAreBound p.tracked)
    (c : Chain) (adm : admitsChain c = true) (s : ExitState) :
    escapeIfOwned (es.foldl (fun q e => applyParameter e q) p).tracked c s = s := by
  have keep : ∀ (es : List ParameterEffect) (q : Projection),
      (es.foldl (fun q e => applyParameter e q) q).tracked = q.tracked := by
    intro es
    induction es with
    | nil => intro q; rfl
    | cons e rest ih =>
      intro q
      simp only [List.foldl_cons]
      rw [ih, a_parameter_effect_tracks_no_place]
  rw [keep]
  exact the_two_answers_agree_on_every_admitted_chain p.tracked inv c adm s

/-! ## Actuals of a contracted call are bound -/

/-- The lexical closure's fact, stated as the premise it is: a chain whose base
    is an actual of a contracted call has a bound base. -/
def ActualsAreBound (isActual : Chain → Bool) : Prop :=
  ∀ c, isActual c = true → c.baseBound = true

theorem a_chain_on_a_contracted_actual_is_refused (isActual : Chain → Bool)
    (closure : ActualsAreBound isActual) (c : Chain) (actual : isActual c = true) :
    admitsChain c = false :=
  a_bound_root_never_admits_a_chain c (closure c actual)

/-! ## A `Removed` result binds only a gated destination -/

/-- The destination a contracted call's result is written to. -/
structure Destination where
  /-- The place bound. -/
  place : Chain
  /-- A member place (`o->f`), so the write is a field store. -/
  member : Bool
  /-- `resolved_aggregate_owner`: the member's owner is one live identity this
      body acquired. -/
  ownerResolves : Bool

/-- The extraction fact under the gate, stated as the premise it is: a plain
    destination is written by the assignment, and a resolved owner was written
    by the body that acquired it; either way the destination's base is bound. -/
def DestinationBasesBound (d : Destination) : Prop :=
  (d.member = false → d.place.baseBound = true)
    ∧ (d.ownerResolves = true → d.place.baseBound = true)

/-- The gated bind: a member store whose owner does not resolve is refused
    before any effect (`none`); otherwise the destination becomes tracked. -/
def bindResult (d : Destination) (p : Projection) : Option Projection :=
  if d.member && !d.ownerResolves then none
  else some { p with tracked := fun c => p.tracked c || decide (c = d.place) }

/-- The same bind with the owner gate removed. -/
def ungatedBind (d : Destination) (p : Projection) : Projection :=
  { p with tracked := fun c => p.tracked c || decide (c = d.place) }

theorem an_unresolved_member_destination_is_refused (d : Destination) (p : Projection)
    (member : d.member = true) (unresolved : d.ownerResolves = false) :
    bindResult d p = none := by
  simp [bindResult, member, unresolved]

theorem a_gated_result_bind_preserves_the_premise (d : Destination) (p p' : Projection)
    (inv : TrackedBasesAreBound p.tracked) (dest : DestinationBasesBound d)
    (bound : bindResult d p = some p') :
    TrackedBasesAreBound p'.tracked := by
  unfold bindResult at bound
  by_cases gate : (d.member && !d.ownerResolves) = true
  · simp [gate] at bound
  · simp only [gate, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at bound
    have baseBound : d.place.baseBound = true := by
      cases m : d.member with
      | false => exact dest.1 m
      | true =>
        cases r : d.ownerResolves with
        | true => exact dest.2 r
        | false => simp [m, r] at gate
    cases bound
    intro c tracked
    simp only [Bool.or_eq_true, decide_eq_true_eq] at tracked
    cases tracked with
    | inl h => exact inv c h
    | inr h => rw [h]; exact baseBound

/-- Non-vacuity, and why the owner gate is the load-bearing step: drop it and a
    member bind at an unbound owner tracks a place with an unbound base — on an
    admitted chain, the escape answers part (`without_the_base_premise_the_answers_part`). -/
theorem an_ungated_member_bind_breaks_the_premise :
    ∃ (d : Destination) (p : Projection),
      TrackedBasesAreBound p.tracked
        ∧ bindResult d p = none
        ∧ ¬ TrackedBasesAreBound (ungatedBind d p).tracked := by
  refine ⟨{ place := { baseMatches := true, baseBound := false, declarationsRead := true,
                       links := [], continuesAfterLast := false },
            member := true, ownerResolves := false },
          { tracked := fun _ => false, contained := [] }, ?_, ?_, ?_⟩
  · intro c h; simp at h
  · simp [bindResult]
  · intro h
    have := h { baseMatches := true, baseBound := false, declarationsRead := true,
                links := [], continuesAfterLast := false } (by simp [ungatedBind])
    simp at this

end QCore.ReturnPositionContractRoute
