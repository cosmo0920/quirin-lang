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

import QCore.NullConfigurationTravel

/-!
# Multi-configuration export soundness and fail-closed refusal (card NULL-SYSTEM-CONFIGURATION-AMBIGUITY)

Formalizes configuration-scoped cross-unit travel across build configurations
(e.g., static vs. shared system builds in `crates/qcore-core/src/null_triage.rs`
`travel_export` and `crates/qcore-audit/src/null_fold.rs` `fold` /
`Configurations`).

* **Configuration-scoped identity and preconditions**: each analysed
  definition carries its linkage (`external`), optional `SourceIdentity`
  `(library, file, bodyDigest)`, and `ExportedSummary`
  `(parameters, preconditions, returnsNonNull)`.
* **Soundness of agreeing export** (`export_agreeing_configs_sound`,
  `config_scoped_precondition_soundness`): when `exportAcrossConfigs ds = some s`,
  every analysed configuration `d ∈ ds` is external and has `d.summary = s`.
  Consequently, whichever build configuration a caller is linked against, `s`
  is sound for that configuration's preconditions and non-null return fact.
* **Fail-closed refusal on disagreement** (`disagreeing_preconditions_refuse_export`,
  `disagreeing_return_nonnull_refuses_export`, `disagreeing_arity_refuses_export`,
  `disagreeing_identity_refuses_export`, `missing_identity_refuses_multi_config_export`,
  `mixed_linkage_refuses_export`): any disagreement in exported preconditions,
  non-null return status, parameter arity, source identity / body digest, or
  linkage across configurations produces `.ambiguous` and exports `none`.
* **Configuration-to-row alignment** (`unitOfRow_unaligned_none`,
  `rowsOf_unaligned_broadcast`): unaligned caller configurations fail closed
  by refusing cross-unit result proofs (`none`) while broadcasting added
  precondition checks to every row of the function.
* **Verdict monotonicity** (`withTravelledChecks_monotone`): adding travelled
  checks never improves a row's verdict.
-/

namespace QCore.NullSystemConfigAmbiguity

open QCore.NullConfigurationTravel (TravelExport travelExport travelExport_exported)

/-- Source identity of a definition: `(library, file, bodyDigest)`. -/
structure SourceIdentity where
  library : Nat
  file : Nat
  bodyDigest : Nat
  deriving DecidableEq, Repr

/-- Exported null summary of one analysed definition: parameter arity,
inferred non-null parameter positions, and whether all returns are non-null. -/
structure ExportedSummary where
  parameters : Nat
  preconditions : List Nat
  returnsNonNull : Bool
  deriving DecidableEq, Repr

/-- One build configuration's analysed definition of a symbol. -/
structure ConfigDefinition where
  configId : Nat
  external : Bool
  identity : Option SourceIdentity
  summary : ExportedSummary
  deriving DecidableEq, Repr

/-- Every definition in `ds` has a source identity and all equal the first's. -/
def allOneIdentity : List ConfigDefinition → Bool
  | [] => false
  | d :: ds => d.identity.isSome && ds.all (fun e => e.identity == d.identity)

/-- Every definition in `ds` exports the exact same summary as the first's. -/
def allSummariesAgree : List ConfigDefinition → Bool
  | [] => true
  | d :: ds => ds.all (fun e => e.summary == d.summary)

/-- `travel_export` applied to a list of configuration definitions for one name. -/
def decideConfigExport (ds : List ConfigDefinition) : TravelExport :=
  travelExport ds.length (ds.countP (·.external)) (allOneIdentity ds) (allSummariesAgree ds)

/-- The summary exported across configurations: `some d.summary` iff
`decideConfigExport ds = .exported`, and `none` otherwise (fail-closed). -/
def exportAcrossConfigs : List ConfigDefinition → Option ExportedSummary
  | [] => none
  | d :: ds =>
    match decideConfigExport (d :: ds) with
    | .exported => some d.summary
    | .internal => none
    | .ambiguous => none

/-- Extraction helper for `exportAcrossConfigs ds = some s`. -/
theorem exportAcrossConfigs_eq_some {ds : List ConfigDefinition} {s : ExportedSummary}
    (h : exportAcrossConfigs ds = some s) :
    ∃ d rest, ds = d :: rest ∧ s = d.summary ∧ decideConfigExport ds = .exported := by
  cases ds with
  | nil => simp [exportAcrossConfigs] at h
  | cons d rest =>
    refine ⟨d, rest, rfl, ?_⟩
    cases hdec : decideConfigExport (d :: rest) with
    | exported =>
      simp only [exportAcrossConfigs, hdec, Option.some.injEq] at h
      exact ⟨h.symm, rfl⟩
    | internal =>
      simp only [exportAcrossConfigs, hdec] at h
      cases h
    | ambiguous =>
      simp only [exportAcrossConfigs, hdec] at h
      cases h

/-- **Soundness of agreeing export**: when `exportAcrossConfigs ds = some s`,
every analysed configuration `e ∈ ds` is external and has `e.summary = s`. -/
theorem export_agreeing_configs_sound (ds : List ConfigDefinition) (s : ExportedSummary)
    (h : exportAcrossConfigs ds = some s) :
    ∀ e ∈ ds, e.external = true ∧ e.summary = s := by
  obtain ⟨d, rest, rfl, rfl, hdec⟩ := exportAcrossConfigs_eq_some h
  obtain ⟨hzero, hcase⟩ := travelExport_exported hdec
  intro e he
  constructor
  · rcases hcase with hone | ⟨hall, _, _⟩
    · cases rest with
      | cons _ _ => simp at hone
      | nil =>
        simp only [List.mem_singleton] at he
        subst he
        cases hex : e.external
        · simp [hex] at hzero
        · rfl
    · exact (List.countP_eq_length.mp hall) e he
  · rcases List.mem_cons.mp he with rfl | hrest
    · rfl
    · rcases hcase with hone | ⟨_, _, hagree⟩
      · cases rest with
        | nil => simp at hrest
        | cons _ _ => simp at hone
      · simp only [allSummariesAgree, List.all_eq_true, beq_iff_eq] at hagree
        exact hagree e hrest

/-- Two external configurations sharing one source identity and agreeing on
their exported summary export that summary. -/
theorem export_two_agreeing_configs (d1 d2 : ConfigDefinition) (id : SourceIdentity)
    (hext1 : d1.external = true) (hext2 : d2.external = true)
    (hid1 : d1.identity = some id) (hid2 : d2.identity = some id)
    (hsum : d1.summary = d2.summary) :
    exportAcrossConfigs [d1, d2] = some d1.summary := by
  simp [exportAcrossConfigs, decideConfigExport, travelExport, allOneIdentity,
    allSummariesAgree, hext1, hext2, hid1, hid2, hsum]

/-- A sole external configuration exports its summary as before (rule 14v). -/
theorem sole_external_config_exports (d : ConfigDefinition) (hext : d.external = true) :
    exportAcrossConfigs [d] = some d.summary := by
  simp [exportAcrossConfigs, decideConfigExport, travelExport, hext]

/-- All internal configurations produce `.internal` and export nothing. -/
theorem all_internal_configs_export_nothing (ds : List ConfigDefinition)
    (hint : ∀ e ∈ ds, e.external = false) :
    decideConfigExport ds = .internal ∧ exportAcrossConfigs ds = none := by
  have hcount : ds.countP (·.external) = 0 := by
    rw [List.countP_eq_zero]
    intro e he
    simp [hint e he]
  have hdec : decideConfigExport ds = .internal := by
    simp [decideConfigExport, travelExport, hcount]
  refine ⟨hdec, ?_⟩
  cases ds with
  | nil => rfl
  | cons d rest => simp [exportAcrossConfigs, hdec]

/-- General fail-closed refusal: if `2 ≤ ds.length` and `allSummariesAgree ds = false`,
nothing is exported. -/
theorem disagreeing_summaries_refuse_export (ds : List ConfigDefinition)
    (hmany : 2 ≤ ds.length) (hdis : allSummariesAgree ds = false) :
    exportAcrossConfigs ds = none := by
  cases hexp : exportAcrossConfigs ds with
  | none => rfl
  | some s =>
    obtain ⟨d, rest, rfl, _, hdec⟩ := exportAcrossConfigs_eq_some hexp
    obtain ⟨_, hcase⟩ := travelExport_exported hdec
    rcases hcase with hone | ⟨_, _, hagree⟩
    · omega
    · simp [hdis] at hagree

/-- **Fail-closed refusal when two configurations disagree on exported preconditions**:
if `d1.summary.preconditions ≠ d2.summary.preconditions`, `exportAcrossConfigs [d1, d2] = none`,
and whenever at least one configuration is external, `decideConfigExport [d1, d2] = .ambiguous`. -/
theorem disagreeing_preconditions_refuse_export (d1 d2 : ConfigDefinition)
    (hpre : d1.summary.preconditions ≠ d2.summary.preconditions) :
    exportAcrossConfigs [d1, d2] = none ∧
      ((d1.external = true ∨ d2.external = true) →
        decideConfigExport [d1, d2] = .ambiguous) := by
  have hsum : d2.summary ≠ d1.summary := by
    intro heq
    exact hpre (congrArg ExportedSummary.preconditions heq.symm)
  have hdis : allSummariesAgree [d1, d2] = false := by
    simp [allSummariesAgree, hsum]
  refine ⟨disagreeing_summaries_refuse_export [d1, d2] (by simp) hdis, ?_⟩
  intro hext
  have hpos : [d1, d2].countP (·.external) ≠ 0 := by
    rcases hext with h1 | h2
    · simp [h1]
    · simp [h2]
  simp [decideConfigExport, travelExport, hpos, hdis]

/-- **Fail-closed refusal when two configurations disagree on `returnsNonNull`**. -/
theorem disagreeing_return_nonnull_refuses_export (d1 d2 : ConfigDefinition)
    (hret : d1.summary.returnsNonNull ≠ d2.summary.returnsNonNull) :
    exportAcrossConfigs [d1, d2] = none := by
  have hsum : d2.summary ≠ d1.summary := by
    intro heq
    exact hret (congrArg ExportedSummary.returnsNonNull heq.symm)
  have hdis : allSummariesAgree [d1, d2] = false := by
    simp [allSummariesAgree, hsum]
  exact disagreeing_summaries_refuse_export [d1, d2] (by simp) hdis

/-- **Fail-closed refusal when two configurations disagree on parameter arity**. -/
theorem disagreeing_arity_refuses_export (d1 d2 : ConfigDefinition)
    (harity : d1.summary.parameters ≠ d2.summary.parameters) :
    exportAcrossConfigs [d1, d2] = none := by
  have hsum : d2.summary ≠ d1.summary := by
    intro heq
    exact harity (congrArg ExportedSummary.parameters heq.symm)
  have hdis : allSummariesAgree [d1, d2] = false := by
    simp [allSummariesAgree, hsum]
  exact disagreeing_summaries_refuse_export [d1, d2] (by simp) hdis

/-- **Fail-closed refusal when two configurations have distinct source identities**
(e.g., different `bodyDigest`, `file`, or `library`), even if summaries agree. -/
theorem disagreeing_identity_refuses_export (d1 d2 : ConfigDefinition)
    (hid : d1.identity ≠ d2.identity) :
    exportAcrossConfigs [d1, d2] = none := by
  have hne : d2.identity ≠ d1.identity := fun h => hid h.symm
  have hone : allOneIdentity [d1, d2] = false := by
    simp [allOneIdentity, hne]
  cases hexp : exportAcrossConfigs [d1, d2] with
  | none => rfl
  | some s =>
    obtain ⟨_, _, _, _, hdec⟩ := exportAcrossConfigs_eq_some hexp
    obtain ⟨_, hcase⟩ := travelExport_exported hdec
    rcases hcase with hlen | ⟨_, hidTrue, _⟩
    · simp at hlen
    · simp [hone] at hidTrue

/-- **Fail-closed refusal when any configuration lacks a source identity**
in a multi-configuration definition (`2 ≤ ds.length`). -/
theorem missing_identity_refuses_multi_config_export (ds : List ConfigDefinition)
    (hmany : 2 ≤ ds.length) (hmiss : ∃ e ∈ ds, e.identity = none) :
    exportAcrossConfigs ds = none := by
  have hone : allOneIdentity ds = false := by
    cases ds with
    | nil => rfl
    | cons d rest =>
      obtain ⟨e, he, hnone⟩ := hmiss
      rcases List.mem_cons.mp he with rfl | hrest
      · simp [allOneIdentity, hnone]
      · cases hd : d.identity with
        | none => simp [allOneIdentity, hd]
        | some id =>
          have hfalse : rest.all (fun x => x.identity == some id) = false := by
            rw [List.all_eq_false]
            exact ⟨e, hrest, by simp [hnone]⟩
          simp [allOneIdentity, hd, hfalse]
  cases hexp : exportAcrossConfigs ds with
  | none => rfl
  | some s =>
    obtain ⟨d, rest, rfl, _, hdec⟩ := exportAcrossConfigs_eq_some hexp
    obtain ⟨_, hcase⟩ := travelExport_exported hdec
    rcases hcase with hlen | ⟨_, hidTrue, _⟩
    · omega
    · simp [hone] at hidTrue

/-- **Fail-closed refusal on mixed linkage** (one external, one internal). -/
theorem mixed_linkage_refuses_export (d1 d2 : ConfigDefinition)
    (hmix : d1.external ≠ d2.external) :
    decideConfigExport [d1, d2] = .ambiguous ∧ exportAcrossConfigs [d1, d2] = none := by
  cases h1 : d1.external <;> cases h2 : d2.external
  · exfalso; exact hmix (by rw [h1, h2])
  · simp [decideConfigExport, exportAcrossConfigs, travelExport, h1, h2]
  · simp [decideConfigExport, exportAcrossConfigs, travelExport, h1, h2]
  · exfalso; exact hmix (by rw [h1, h2])

/-!
## Semantic soundness of configuration-scoped export

Abstract each configuration `d`'s concrete semantics by:
* `faultsOnNull d pos`: passing null at parameter position `pos` faults in `d`;
* `neverReturnsNull d`: `d` never returns null.

A summary `s` is sound for configuration `d` when every exported precondition
in `s.preconditions` faults on null in `d`, and `s.returnsNonNull = true`
implies `neverReturnsNull d`.
-/

/-- Abstract per-configuration null semantics. -/
structure ConfigSemantics where
  faultsOnNull : ConfigDefinition → Nat → Prop
  neverReturnsNull : ConfigDefinition → Prop

/-- Soundness of an `ExportedSummary` with respect to a configuration's semantics. -/
def SummarySoundFor (sem : ConfigSemantics) (d : ConfigDefinition) (s : ExportedSummary) : Prop :=
  (∀ pos ∈ s.preconditions, sem.faultsOnNull d pos) ∧
    (s.returnsNonNull = true → sem.neverReturnsNull d)

/-- **End-to-end configuration-scoped soundness**: if every analysed
configuration `d ∈ ds` has a locally sound summary, and `exportAcrossConfigs ds = some s`,
then for ANY configuration `chosen ∈ ds` selected at link time, `s` is sound
for `chosen` (and `chosen` is external). -/
theorem config_scoped_precondition_soundness (sem : ConfigSemantics)
    (ds : List ConfigDefinition) (s : ExportedSummary)
    (hlocal : ∀ d ∈ ds, SummarySoundFor sem d d.summary)
    (hexp : exportAcrossConfigs ds = some s) :
    ∀ chosen ∈ ds, chosen.external = true ∧ SummarySoundFor sem chosen s := by
  intro chosen hmem
  obtain ⟨hext, hsum⟩ := export_agreeing_configs_sound ds s hexp chosen hmem
  refine ⟨hext, ?_⟩
  rw [← hsum]
  exact hlocal chosen hmem

/-!
## Configuration-to-row alignment (`Configurations` in `null_fold.rs`)
-/

/-- `Configurations::unit_of_row`: returns `some ordinal` when the file's units
and the function's rows correspond 1-to-1 (`rowCount == unitCount`), `some 0`
when there is a sole unit (`unitCount == 1`), and `none` otherwise (fail-closed:
no cross-unit result proof is applied to an unaligned row). -/
def unitOfRow (rowCount unitCount ordinal : Nat) : Option Nat :=
  if rowCount == unitCount then
    if ordinal < unitCount then some ordinal else none
  else if unitCount == 1 then
    some 0
  else
    none

/-- `Configurations::rows_of`: returns `[ordinal]` when aligned (`rowCount == unitCount`
and `ordinal < rowCount`), and broadcasts to `List.range rowCount` (every row of
the function) otherwise (fail-closed: an added check never improves a row). -/
def rowsOf (rowCount unitCount ordinal : Nat) : List Nat :=
  if rowCount == unitCount && ordinal < rowCount then
    [ordinal]
  else
    List.range rowCount

/-- Aligned configurations pair row `ordinal` with its exact unit `ordinal`. -/
theorem unitOfRow_aligned (k ordinal : Nat) (h : ordinal < k) :
    unitOfRow k k ordinal = some ordinal := by
  simp [unitOfRow, h]

/-- Unaligned multi-configuration files (`rowCount ≠ unitCount` and `unitCount ≠ 1`)
fail closed to `none` for result-proof attribution. -/
theorem unitOfRow_unaligned_none (rowCount unitCount ordinal : Nat)
    (hne : rowCount ≠ unitCount) (hmulti : unitCount ≠ 1) :
    unitOfRow rowCount unitCount ordinal = none := by
  simp [unitOfRow, hne, hmulti]

/-- Unaligned configurations broadcast added caller checks to every row
`0 .. rowCount - 1`. -/
theorem rowsOf_unaligned_broadcast (rowCount unitCount ordinal : Nat)
    (hne : rowCount ≠ unitCount) :
    rowsOf rowCount unitCount ordinal = List.range rowCount := by
  simp [rowsOf, hne]

/-!
## Verdict monotonicity under travelled checks
-/

/-- Four-value null verdict (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafeVerdict => 3

def Verdict.le (a b : Verdict) : Prop := a.rank ≤ b.rank

def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≤ b.rank then b else a

/-- Adding a travelled check's verdict to `base` never improves `base`. -/
theorem withTravelledChecks_monotone (base added : Verdict) :
    base.le (base.join added) := by
  unfold Verdict.le Verdict.join
  split
  · assumption
  · exact Nat.le_refl _

end QCore.NullSystemConfigAmbiguity
