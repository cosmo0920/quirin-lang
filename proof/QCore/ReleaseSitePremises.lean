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

/-!
# The seven site premises of a conditional shallow release (rule 10b)

Card FQ-65 (follow-up `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED`).
`legacy_joined_provenance::release_site` settles a conditional local
acquisition's release only when **none** of seven refusing conditions holds at
the released site: the derived facts do not name the released pointer, the site
is not `LIVE`, it is nullable, it carries an unresolved effect, it contains
children, it owns field links, or it has a pending conditional replacement.

The published census before this card counted three of the seven. This module
states the decision and the census classification the card makes explicit, as
`site_premise_blockers` computes them, bound to it by the single-source vectors
`crates/qcore-c-gateway/tests/vectors/release_site_premises.vectors.json`:

* the release settles exactly when the blocker list is empty
  (`settles_iff_no_blocker`), so the census can never report a pass the
  decision refuses, nor the reverse;
* each premise, holding alone, refuses (`each_premise_alone_refuses`), so the
  decision is fail-closed in every one of its seven arms;
* the blocker list names exactly the premises that hold (`mem_blockers_iff`),
  so a seven-way census separates "blocked by `contained`" from "still blocked
  by naming";
* a three-way census is **not** enough: there are gates that pass all three
  counted premises and are still refused (`three_way_census_is_insufficient`);
* repairing naming alone settles no nullable site
  (`naming_alone_cannot_settle_a_nullable_site`), the prediction the follow-up
  asked a card to commit to about JOINED-PROVENANCE-CALL-FRAMES.

Structural: this models the gate's decision over its seven observed
conditions, not the conditions' derivation, which stays with the rules that
compute each state component.
-/

namespace QCore.ReleaseSitePremises

/-- One of the seven site premises, named by its refusing condition, in the
order `release_site`'s conjunction states them. -/
inductive SitePremise where
  | notNamedByFacts
  | notLive
  | nullableSite
  | unresolvedEffect
  | contained
  | fieldLinks
  | conditionalReplacements
  deriving DecidableEq, Repr

/-- A reached site-premise gate: for each premise, whether its refusing
condition holds at the released site. -/
structure Gate where
  unnamed : Bool
  notLive : Bool
  nullable : Bool
  unresolved : Bool
  contained : Bool
  fieldLinked : Bool
  replaced : Bool
  deriving DecidableEq, Repr

/-- Whether premise `p`'s refusing condition holds at `g`. -/
def holds : SitePremise → Gate → Bool
  | .notNamedByFacts, g => g.unnamed
  | .notLive, g => g.notLive
  | .nullableSite, g => g.nullable
  | .unresolvedEffect, g => g.unresolved
  | .contained, g => g.contained
  | .fieldLinks, g => g.fieldLinked
  | .conditionalReplacements, g => g.replaced

/-- Every premise, in the conjunction's order (`SitePremise::ALL`). -/
def allPremises : List SitePremise :=
  [.notNamedByFacts, .notLive, .nullableSite, .unresolvedEffect, .contained,
    .fieldLinks, .conditionalReplacements]

/-- The census classification: every premise that refuses, in order
(`site_premise_blockers`). -/
def blockers (g : Gate) : List SitePremise :=
  allPremises.filter (fun p => holds p g)

/-- The decision `release_site` has always stated: the seven-way disjunction
of refusing conditions, negated. -/
def settles (g : Gate) : Bool :=
  !(g.unnamed || g.notLive || g.nullable || g.unresolved || g.contained ||
    g.fieldLinked || g.replaced)

/-- Vector entry point for the census: whether `p` is among the blockers. -/
def blocksArgs (p : SitePremise)
    (unnamed notLive nullable unresolved contained fieldLinked replaced : Bool) : Bool :=
  (blockers ⟨unnamed, notLive, nullable, unresolved, contained, fieldLinked, replaced⟩).contains p

/-- **The census agrees with the decision**: the release settles exactly when
no premise refuses. -/
theorem settles_iff_no_blocker (g : Gate) : settles g = true ↔ blockers g = [] := by
  obtain ⟨a, b, c, d, e, f, h⟩ := g
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> cases h <;> decide

/-- **Fail-closed in every arm**: any one refusing condition refuses. -/
theorem each_premise_alone_refuses (p : SitePremise) (g : Gate) (hp : holds p g = true) :
    settles g = false := by
  obtain ⟨a, b, c, d, e, f, h⟩ := g
  cases p <;> simp_all [holds, settles]

/-- **Settling discharges every premise.** -/
theorem settling_passes_every_premise (g : Gate) (hs : settles g = true) (p : SitePremise) :
    holds p g = false := by
  cases hh : holds p g
  · rfl
  · have := each_premise_alone_refuses p g hh
    rw [hs] at this
    cases this

/-- **The census names exactly the refusing premises.** -/
theorem mem_blockers_iff (p : SitePremise) (g : Gate) : p ∈ blockers g ↔ holds p g = true := by
  cases p <;> simp [blockers, allPremises]

/-- The census never lists more than the seven premises. -/
theorem blockers_length_le (g : Gate) : (blockers g).length ≤ 7 := by
  unfold blockers
  exact Nat.le_trans (List.length_filter_le _ _) (by decide)

/-- **A three-way census is not enough**: a gate can pass naming,
nullability and unresolved effects — the three premises the earlier census
counted — and still be refused, by each of the three it never counted. -/
theorem three_way_census_is_insufficient :
    (∀ p ∈ [SitePremise.contained, .fieldLinks, .conditionalReplacements],
      ∃ g : Gate, g.unnamed = false ∧ g.nullable = false ∧ g.unresolved = false ∧
        blockers g = [p] ∧ settles g = false) := by
  intro p hp
  simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
  rcases hp with rfl | rfl | rfl
  · exact ⟨⟨false, false, false, false, true, false, false⟩, rfl, rfl, rfl, by decide, rfl⟩
  · exact ⟨⟨false, false, false, false, false, true, false⟩, rfl, rfl, rfl, by decide, rfl⟩
  · exact ⟨⟨false, false, false, false, false, false, true⟩, rfl, rfl, rfl, by decide, rfl⟩

/-- **Each uncounted premise is the sole blocker of its own gate**, so the
seven-way census attributes it rather than folding it into another arm. -/
theorem a_single_condition_is_the_sole_blocker (p : SitePremise) :
    blockers ⟨p = .notNamedByFacts, p = .notLive, p = .nullableSite, p = .unresolvedEffect,
      p = .contained, p = .fieldLinks, p = .conditionalReplacements⟩ = [p] := by
  cases p <;> decide

/-- **Naming alone settles no nullable site**: whatever a provenance repair
does to the naming premise, a site in `nullable_sites` stays refused. -/
theorem naming_alone_cannot_settle_a_nullable_site (g : Gate) (hn : g.nullable = true) :
    settles { g with unnamed := false } = false :=
  each_premise_alone_refuses .nullableSite _ hn

/-- The all-pass gate settles: the decision is not vacuously refusing. -/
theorem the_all_pass_gate_settles :
    settles ⟨false, false, false, false, false, false, false⟩ = true := rfl

end QCore.ReleaseSitePremises
