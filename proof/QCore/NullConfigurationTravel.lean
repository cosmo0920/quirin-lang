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
# Cross-unit travel across configurations (card NULL-SYSTEM-CONFIGURATION-AMBIGUITY, rule 14v)

The export decision of `crates/qcore-core/src/null_triage.rs`
(`travel_export`) and the run fold's use of it in
`crates/qcore-audit/src/null_fold.rs`. A name's analysed definitions are the
run's units that define it. Rule 14v exported a summary only from a sole
external definition; a file analysed in several configurations (the system
route's static and shared variants) defines every name more than once, so
nothing travelled. The decision now also exports when the definitions are
one definition analysed in several configurations: every one external, one
source identity (library, file and the digest of the definition's own text)
and one summary.

* **The travelling summary is every configuration's own**
  (`an_exported_summary_is_every_definitions`): whichever configuration a
  caller is linked against, the clause it gains and the result it relies on
  are that configuration's summary.
* **Only external definitions travel** (`an_exported_definition_is_external`,
  `internal_definitions_export_nothing`).
* **A disagreement exports nothing** (`disagreeing_summaries_export_nothing`,
  `distinct_identities_export_nothing`), and a sole external definition
  exports as before (`a_sole_external_definition_exports`).
* Travel itself never improves a row (`QCore.NullTriage.travel_never_improves_a_row`).

## What this is not

A model of linking or of the walk: that a definition's summary is sound for
its own configuration is the walk's obligation (`QCore.NullDeref`), and that
the digest is taken over the definition's own text, with the unit's library
and file, is a review premise (trust boundary 28) pinned by the controls in
`crates/qcore-audit/src/null_fold.rs` and
`crates/qcore-c-gateway/tests/null_candidate_triage.rs`. Identity and summary
are abstracted to values compared for equality.
-/

namespace QCore.NullConfigurationTravel

/-- `null_triage::TravelExport`. -/
inductive TravelExport where
  | internal
  | exported
  | ambiguous
  deriving DecidableEq, Repr

/-- `null_triage::travel_export`: `definitions` analysed definitions of one
name, `external` of them external; one source identity; one summary. -/
def travelExport (definitions external : Nat) (oneIdentity summariesAgree : Bool) :
    TravelExport :=
  if external == 0 then .internal
  else if definitions == 1 || (external == definitions && oneIdentity && summariesAgree) then
    .exported
  else .ambiguous

/-- One analysed definition: linkage, source identity (`none` when the unit
gave no span) and exported summary, abstracted. -/
structure Definition where
  external : Bool
  identity : Option Nat
  summary : Nat
  deriving DecidableEq, Repr

/-- Every definition has an identity and all are the first's. -/
def oneIdentity : List Definition → Bool
  | [] => false
  | d :: ds => d.identity.isSome && ds.all (fun e => e.identity == d.identity)

/-- Every definition's summary is the first's. -/
def summariesAgree : List Definition → Bool
  | [] => true
  | d :: ds => ds.all (fun e => e.summary == d.summary)

/-- The fold: the first definition's summary when the decision exports. -/
def exported : List Definition → Option Nat
  | [] => none
  | d :: ds =>
    match travelExport (d :: ds).length ((d :: ds).countP (·.external))
        (oneIdentity (d :: ds)) (summariesAgree (d :: ds)) with
    | .exported => some d.summary
    | _ => none

/-- What an `exported` decision says. -/
theorem travelExport_exported {n x : Nat} {o a : Bool} (h : travelExport n x o a = .exported) :
    x ≠ 0 ∧ (n = 1 ∨ (x = n ∧ o = true ∧ a = true)) := by
  unfold travelExport at h
  by_cases hx : x = 0
  · simp [hx] at h
  · by_cases hc : (n == 1 || (x == n && o && a)) = true
    · simp only [Bool.or_eq_true, beq_iff_eq, Bool.and_eq_true] at hc
      rcases hc with h1 | ⟨⟨h2, h3⟩, h4⟩
      · exact ⟨hx, Or.inl h1⟩
      · exact ⟨hx, Or.inr ⟨h2, h3, h4⟩⟩
    · simp [hx, hc] at h

theorem exported_decision {ds : List Definition} {s : Nat} (h : exported ds = some s) :
    ∃ d rest, ds = d :: rest ∧ s = d.summary ∧
      travelExport ds.length (ds.countP (·.external)) (oneIdentity ds) (summariesAgree ds)
        = .exported := by
  cases ds with
  | nil => simp [exported] at h
  | cons d rest =>
    refine ⟨d, rest, rfl, ?_⟩
    cases hx : travelExport (d :: rest).length ((d :: rest).countP (·.external))
        (oneIdentity (d :: rest)) (summariesAgree (d :: rest)) with
    | exported =>
      simp only [exported, hx, Option.some.injEq] at h
      exact ⟨h.symm, rfl⟩
    | internal =>
      simp only [exported] at h
      rw [hx] at h
      simp at h
    | ambiguous =>
      simp only [exported] at h
      rw [hx] at h
      simp at h

/-- **The travelling summary is every configuration's own.** -/
theorem an_exported_summary_is_every_definitions (ds : List Definition) (s : Nat)
    (h : exported ds = some s) : ∀ e ∈ ds, e.summary = s := by
  obtain ⟨d, rest, rfl, rfl, hx⟩ := exported_decision h
  obtain ⟨_, hcase⟩ := travelExport_exported hx
  intro e he
  rcases List.mem_cons.mp he with rfl | hrest
  · rfl
  · rcases hcase with hone | ⟨_, _, hagree⟩
    · cases rest with
      | nil => simp at hrest
      | cons _ _ => simp at hone
    · simp only [summariesAgree, List.all_eq_true, beq_iff_eq] at hagree
      exact hagree e hrest

/-- **Only external definitions travel.** -/
theorem an_exported_definition_is_external (ds : List Definition) (s : Nat)
    (h : exported ds = some s) : ∀ e ∈ ds, e.external = true := by
  obtain ⟨d, rest, rfl, _, hx⟩ := exported_decision h
  obtain ⟨hzero, hcase⟩ := travelExport_exported hx
  intro e he
  rcases hcase with hone | ⟨hall, _, _⟩
  · cases rest with
    | cons _ _ => simp at hone
    | nil =>
      simp only [List.mem_singleton] at he
      subst he
      cases hd : e.external
      · simp [hd] at hzero
      · rfl
  · exact (List.countP_eq_length.mp hall) e he

/-- **A disagreeing summary exports nothing** when the name has several
definitions. -/
theorem disagreeing_summaries_export_nothing (ds : List Definition)
    (hmany : 2 ≤ ds.length) (hdis : summariesAgree ds = false) : exported ds = none := by
  cases hx : exported ds with
  | none => rfl
  | some s =>
    obtain ⟨d, rest, rfl, _, hdec⟩ := exported_decision hx
    obtain ⟨_, hcase⟩ := travelExport_exported hdec
    rcases hcase with hone | ⟨_, _, hagree⟩
    · omega
    · simp [hdis] at hagree

/-- **Two source identities (or a missing one) export nothing** when the
name has several definitions. -/
theorem distinct_identities_export_nothing (ds : List Definition)
    (hmany : 2 ≤ ds.length) (hdis : oneIdentity ds = false) : exported ds = none := by
  cases hx : exported ds with
  | none => rfl
  | some s =>
    obtain ⟨d, rest, rfl, _, hdec⟩ := exported_decision hx
    obtain ⟨_, hcase⟩ := travelExport_exported hdec
    rcases hcase with hone | ⟨_, hid, _⟩
    · omega
    · simp [hdis] at hid

/-- **Internal definitions export nothing.** -/
theorem internal_definitions_export_nothing (ds : List Definition)
    (hint : ∀ e ∈ ds, e.external = false) : exported ds = none := by
  cases hx : exported ds with
  | none => rfl
  | some s =>
    have hext := an_exported_definition_is_external ds s hx
    obtain ⟨d, rest, rfl, _, _⟩ := exported_decision hx
    have h1 := hext d List.mem_cons_self
    have h2 := hint d List.mem_cons_self
    simp [h1] at h2

/-- **A sole external definition exports**, as rule 14v did before. -/
theorem a_sole_external_definition_exports (d : Definition) (h : d.external = true) :
    exported [d] = some d.summary := by
  simp [exported, travelExport, h]

/-- Rule 14v's earlier decision is kept for a name with one definition. -/
theorem one_definition_decides_as_before (external : Nat) (o a : Bool) :
    travelExport 1 external o a = if external == 0 then .internal else .exported := by
  simp [travelExport]

end QCore.NullConfigurationTravel
