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

import QCore.DeclaredEntryCheck

/-!
# Fail-closed standing for declared-assumption body-check residuals (card DECLARED-ASSUMPTION-BODY-CHECK-RESIDUALS)

Models the residual classes of non-libc declared assumptions that no body check
reaches after the declared-entry check (gateway rules 13m–13n,
`crates/qcore-c-gateway/src/legacy_declared_entry_check.rs`,
`crates/qcore-c-gateway/src/contract_dependencies.rs`, and
`crates/qcore-c-gateway/src/contract_clause_standing.rs`):

1. `rowRefusal`: body is a reported row whose analysis refuses;
2. `noCorpusBody`: no body in any analysed unit (unreached / external);
3. `headerNoW4Summary`: a header body in scope with no W4 summary;
4. `uncoveredClauseKind`: declaration carries a non-custody clause (container,
   counted-user, etc.) that neither `W4` nor `13m` covers;
5. `namedPremise`: declaration carries a named premise (`C04.18`) that no body
   check covers;
6. `failedOtherwise`: body failed a check or was refuted/withdrawn;
7. `noReturnSafeNoEvidence`: a no-return body that publishes no W4 summary.

This module proves that every residual stays fail-closed: unreached,
unvalidated, failing, or withdrawn declarations are never promoted to
`Standing.validated`, and non-custody / named-premise clauses are never covered
by `13m` or `W4`.
-/

namespace QCore.DeclaredAssumptionBodyCheckResiduals

open QCore.ContractDependencies (Outcome Standing standing unitOutcome)
open QCore.BodyClauseStanding (ClauseKind Evidence covers)
open QCore.DeclaredEntryCheck (Body candidate established evidence failed outcome)

/-- The seven residual classes of non-libc declared assumptions not validated
after the declared-entry check (rules 13m–13n). -/
inductive ResidualClass where
  | rowRefusal
  | noCorpusBody
  | headerNoW4Summary
  | uncoveredClauseKind
  | namedPremise
  | failedOtherwise
  | noReturnSafeNoEvidence
  deriving DecidableEq, Repr

/-- What a single translation unit observes for a declaration: either the unit
never reaches a body for it (`unreached`, e.g. external / cross-unit), or it
examines a body under the declared-entry check rules (`examined`). -/
inductive UnitObservation where
  | unreached
  | examined (body : Body)
  deriving DecidableEq, Repr

/-- The unit's body outcome, if the unit examined a body for the declaration. -/
def unitBodyOutcome : UnitObservation → Option Outcome
  | .unreached => none
  | .examined b => some (outcome b)

/-- The list of examined-unit outcomes across a multi-unit run. -/
def runOutcomes (obs : List UnitObservation) : List Outcome :=
  obs.filterMap unitBodyOutcome

/-- The run-level body standing of a declaration across its unit observations. -/
def runStanding (held : Bool) (obs : List UnitObservation) : Standing :=
  standing held (runOutcomes obs)

/-! ## Unreached / external declarations (class 2) -/

theorem unreached_yields_no_outcomes (obs : List UnitObservation)
    (h : ∀ o ∈ obs, o = .unreached) : runOutcomes obs = [] := by
  simp only [runOutcomes, List.filterMap_eq_nil_iff]
  intro a ha
  rw [h a ha]
  rfl

/-- A declaration whose body is never reached in any unit stays a declared
assumption (never promoted to `validated`). -/
theorem unreached_bodies_never_validate (obs : List UnitObservation)
    (h : ∀ o ∈ obs, o = .unreached) : runStanding false obs = .declaredAssumption := by
  simp [runStanding, unreached_yields_no_outcomes obs h, standing]

/-! ## Examined bodies with no W4 summary and no conflict (classes 3 and 7) -/

/-- A body examined in scope that has neither a W4 summary nor a conflict
records no evidence and is never `validated`. -/
theorem no_w4_summary_and_no_conflict_is_not_validated (b : Body)
    (hc : b.conflict = false) (hs : b.summary = false) :
    outcome b ≠ .validated := by
  unfold outcome evidence
  simp [hc, hs, unitOutcome]
  cases failed b <;> decide

/-! ## Failing or withdrawn declarations (classes 1 and 6) -/

/-- A declaration whose body is refuted, mode-withdrawn, specification-withdrawn,
or fails the declared-entry check on a conflict records `Outcome.failed`. -/
theorem failed_entry_check_or_withdrawal_is_failed (b : Body)
    (h : b.refuted = true ∨ b.modeWithdrawn = true ∨ b.specificationWithdrawn = true ∨
      (b.conflict = true ∧ b.entryHolds = false)) :
    outcome b = .failed := by
  rcases h with hr | hm | hs | ⟨hc, hh⟩
  · exact QCore.DeclaredEntryCheck.a_contradiction_still_fails b (Or.inl hr)
  · exact QCore.DeclaredEntryCheck.a_contradiction_still_fails b (Or.inr (Or.inl hm))
  · exact QCore.DeclaredEntryCheck.a_contradiction_still_fails b (Or.inr (Or.inr hs))
  · exact QCore.DeclaredEntryCheck.a_failed_check_keeps_the_conflict_a_failure b hc hh

/-! ## Multi-unit fail-closed aggregation -/

/-- If any examined unit's outcome is not `validated`, the run standing is
`declaredAssumption` (never `validated`). -/
theorem single_non_validated_unit_blocks_promotion (obs : List UnitObservation) (b : Body)
    (hmem : UnitObservation.examined b ∈ obs) (hnot : outcome b ≠ .validated) :
    runStanding false obs = .declaredAssumption := by
  have hmem_out : outcome b ∈ runOutcomes obs :=
    List.mem_filterMap.mpr ⟨.examined b, hmem, rfl⟩
  have hnot_all : (runOutcomes obs).all (· == .validated) = false := by
    cases hall : (runOutcomes obs).all (· == .validated)
    · rfl
    · have htrue := List.all_eq_true.mp hall (outcome b) hmem_out
      exact absurd (beq_iff_eq.mp htrue) hnot
  simp [runStanding, standing, hnot_all]

/-- In particular, a single failing unit blocks promotion even if other units
validated the declaration. -/
theorem single_failed_unit_blocks_promotion (obs : List UnitObservation) (b : Body)
    (hmem : UnitObservation.examined b ∈ obs) (hf : outcome b = .failed) :
    runStanding false obs = .declaredAssumption :=
  single_non_validated_unit_blocks_promotion obs b hmem (by rw [hf]; decide)

/-- A declaration whose run standing is `validated` must have at least one
examined body, and every examined body must have `outcome = .validated`
(no refutation, no withdrawal, and either a passing `13m` check or an equal
`W4` summary). -/
theorem validated_requires_reached_and_all_units_validated (obs : List UnitObservation)
    (hval : runStanding false obs = .validated) :
    (∃ b, UnitObservation.examined b ∈ obs) ∧
      (∀ b, UnitObservation.examined b ∈ obs →
        outcome b = .validated ∧
        b.refuted = false ∧
        b.modeWithdrawn = false ∧
        b.specificationWithdrawn = false ∧
        ((b.conflict = true ∧ b.eligible = true ∧ b.entryHolds = true) ∨
          (b.conflict = false ∧ b.summary = true))) := by
  have hcond : runOutcomes obs ≠ [] ∧ (runOutcomes obs).all (· == .validated) = true := by
    unfold runStanding standing at hval
    split at hval
    · cases hval
    · split at hval
      · rename_i hc
        exact hc
      · cases hval
  obtain ⟨hne, hall⟩ := hcond
  have hex : ∃ b, UnitObservation.examined b ∈ obs := by
    cases hout : runOutcomes obs with
    | nil => exact absurd hout hne
    | cons o os =>
      have hmem : o ∈ runOutcomes obs := by rw [hout]; exact List.mem_cons_self
      obtain ⟨u, hu, hmap⟩ := List.mem_filterMap.mp hmem
      cases u with
      | unreached => simp [unitBodyOutcome] at hmap
      | examined b => exact ⟨b, hu⟩
  refine ⟨hex, ?_⟩
  intro b hb
  have hmem_out : outcome b ∈ runOutcomes obs :=
    List.mem_filterMap.mpr ⟨.examined b, hb, rfl⟩
  have hbeq : (outcome b == .validated) = true :=
    List.all_eq_true.mp hall (outcome b) hmem_out
  have hout : outcome b = .validated := beq_iff_eq.mp hbeq
  refine ⟨hout, ?_⟩
  unfold outcome failed evidence established candidate at hout
  cases hr : b.refuted <;> cases hm : b.modeWithdrawn <;> cases hs : b.specificationWithdrawn <;>
    cases hc : b.conflict <;> cases hsum : b.summary <;> cases hel : b.eligible <;>
    cases heh : b.entryHolds <;> simp_all [unitOutcome]

/-! ## Uncovered clause kinds and named premises (classes 4 and 5) -/

/-- Neither `13m` nor `W4` covers any non-custody clause kind (such as
container, counted-user, retention, premise, variadic tail, or no-return). -/
theorem non_custody_clause_never_covered_by_13m_or_w4 (k : ClauseKind)
    (h : k.custody = false) :
    covers .r13m k = false ∧ covers .w4 k = false := by
  simp [covers, h]

/-- A declaration with a container or counted-user clause (`ownProjection = false`)
is never a candidate for `13m` and never receives `13m` evidence. -/
theorem counted_user_or_container_never_receives_13m (b : Body)
    (h : b.ownProjection = false) :
    candidate b = false ∧ Evidence.r13m ∉ evidence b := by
  have hcand : candidate b = false :=
    QCore.DeclaredEntryCheck.a_container_or_counted_user_declaration_is_never_checked b h
  refine ⟨hcand, ?_⟩
  unfold evidence established
  rw [hcand]
  cases b.conflict <;> cases b.summary <;> simp

/-- No piece of body evidence covers a named premise (`C04.18`). -/
theorem named_premise_never_covered_by_any_evidence (e : Evidence) :
    covers e .premise = false := by
  cases e <;> rfl

/-- No piece of body evidence covers a no-return clause. -/
theorem no_return_never_covered_by_any_evidence (e : Evidence) :
    covers e .noReturn = false := by
  cases e <;> rfl

end QCore.DeclaredAssumptionBodyCheckResiduals
