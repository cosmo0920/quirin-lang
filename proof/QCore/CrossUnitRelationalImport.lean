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

import QCore.CrossUnitObligationCarry
import QCore.CrossUnitSummary
import QCore.RelationalForwarding

/-! Card CROSS-UNIT-RELATIONAL-IMPORT (gateway rule 4c, amended): a home whose
summary is a validated relational disposition (rule 11r's exit-specific
route, rule 12s's forwarding route) crosses one import.

Before the card a relational home had no import channel, so the ATS2
review's acceptance case 3 (CFL -> CTraces -> span setter) stopped at the
import: its caller in another unit stayed uncontracted. Now the export
carries the home's whole disposition (`Record`: every class with its
disposition, and the standing of each declaration its row calls, the base
it forwards included) and its premises, the row's and the name's
(`exportOf`); the certificate check replays the home and admits the import
only when every condition of `Facts.conditions` holds (`decideImport`); and
the caller reads an admitted import through the declared-first lookup of
`QCore.CrossUnitSummary`.

The law:
* an admitted import's record is the replayed home's, so on every edge the
  caller selects exactly the class the home's unit selects
  (`QCore.RelationalPost.select`) and no class is widened
  (`an_imported_relation_is_the_replay`, `an_imported_edge_selects_the_home_class`);
* each mismatch withdraws it: a different link, a stale home, an imported
  home (one hop), a caller declaration, a replay that differs or no longer
  infers the relation, a changed refutation table, a refuted body, a refuted
  or changed base, and a premise neither replayed nor carried;
* a declaration in force in the caller wins (`CrossUnitSummary.lookup`);
* no premise is dropped: every premise of the replayed row and of the name
  is in the admitted slot, and reaches every caller row that reaches the
  name (`QCore.ArmObligations.rowGrain`).

Premises kept separate (trust boundary 28): the Rust/model correspondence,
pinned by `exportVectors` and `checkVectors` (read by the gateway's unit
test), and that the gateway's replay computes the home's disposition exactly
as the export did (rule 4c's replay; the certificate check re-derives it). -/
namespace QCore.CrossUnitRelationalImport

open QCore.RelationalPost
open QCore.ArmObligations

/-! ## Export -/

/-- The premises a relational export carries: the row's residual premises
(`none`: the row cannot cross) joined with the name's, withheld when the
name carries an open obligation. -/
def exportOf (row : Option (List String)) (declaration : List String) (closed : Bool) :
    Option (List String) :=
  match row with
  | some ps => if closed then some (ps ++ declaration) else none
  | none => none

/-- A row that cannot cross is never exported. -/
theorem a_row_that_cannot_cross_is_withheld (declaration : List String) (closed : Bool) :
    exportOf none declaration closed = none := rfl

/-- A name carrying an open obligation is never exported. -/
theorem an_open_name_is_withheld (row : Option (List String)) (declaration : List String) :
    exportOf row declaration false = none := by
  cases row <;> rfl

/-- Every premise of the row and of the name is exported. -/
theorem every_premise_is_exported (row declaration ps : List String)
    (h : exportOf (some row) declaration true = some ps) (n : String)
    (hn : n ∈ row ∨ n ∈ declaration) : n ∈ ps := by
  simp only [exportOf, ite_true, Option.some.injEq] at h
  rw [← h]
  exact List.mem_append.mpr hn

/-! ## Check -/

/-- One relational import's record: its classes (a relation and the
disposition it selects) and the standing of each base declaration. -/
structure Record (D β : Type) where
  classes : List (Rel × D)
  bases : List (String × β)
  deriving DecidableEq

/-- Why the check refuses, in decision order. -/
inductive Refusal where
  | linkDiffers
  | staleHome
  | importedHome
  | declared
  | relationDiffers
  | tableDiffers
  | homeRefuted
  | baseRefuted
  | baseDiffers
  | premisesDiffer
  deriving DecidableEq, Repr

/-- What the check reads of one import (`cross_unit_relational::Facts`). -/
structure Facts where
  linkMatches : Bool
  homeFresh : Bool
  homeUnimported : Bool
  undeclared : Bool
  relationMatches : Bool
  tableMatches : Bool
  homeRefuted : Bool
  baseRefuted : Bool
  basesMatch : Bool
  premisesMatch : Bool

/-- Each condition, `true` when it refuses, with its refusal. -/
def Facts.conditions (f : Facts) : List (Bool × Refusal) :=
  [(!f.linkMatches, .linkDiffers),
   (!f.homeFresh, .staleHome),
   (!f.homeUnimported, .importedHome),
   (!f.undeclared, .declared),
   (!f.relationMatches, .relationDiffers),
   (!f.tableMatches, .tableDiffers),
   (f.homeRefuted, .homeRefuted),
   (f.baseRefuted, .baseRefuted),
   (!f.basesMatch, .baseDiffers),
   (!f.premisesMatch, .premisesDiffer)]

/-- The first refusing condition. -/
def firstRefusal : List (Bool × Refusal) → Option Refusal
  | [] => none
  | (refuses, r) :: rest => if refuses then some r else firstRefusal rest

/-- The check's decision (`cross_unit_relational::decide`). -/
def decideImport (f : Facts) : Option Refusal := firstRefusal f.conditions

theorem firstRefusal_none_iff (cs : List (Bool × Refusal)) :
    firstRefusal cs = none ↔ ∀ c ∈ cs, c.1 = false := by
  induction cs with
  | nil => simp [firstRefusal]
  | cons c rest ih =>
    obtain ⟨b, r⟩ := c
    cases b <;> simp [firstRefusal, ih]

/-- Admission is exactly every condition holding. -/
theorem admitted_iff (f : Facts) :
    decideImport f = none ↔
      f.linkMatches = true ∧ f.homeFresh = true ∧ f.homeUnimported = true ∧
      f.undeclared = true ∧ f.relationMatches = true ∧ f.tableMatches = true ∧
      f.homeRefuted = false ∧ f.baseRefuted = false ∧ f.basesMatch = true ∧
      f.premisesMatch = true := by
  unfold decideImport
  rw [firstRefusal_none_iff]
  simp [Facts.conditions]

/-- A refusing condition withdraws the import. -/
theorem a_failed_condition_withdraws (f : Facts) (c : Bool × Refusal)
    (hc : c ∈ f.conditions) (h : c.1 = true) : decideImport f ≠ none := by
  intro hn
  have := (firstRefusal_none_iff f.conditions).mp hn c hc
  rw [h] at this
  cases this

/-- The caller's view of one held import of `name` and its replayed home. -/
structure Check (D β : Type) where
  name : String
  linkMatches : Bool
  homeFresh : Bool
  homeUnimported : Bool
  /-- A declaration (contract or disposition) of `name` in the caller. -/
  callerDeclares : Bool
  held : Record D β
  /-- The replayed home's record; `none` when it no longer infers it. -/
  replayed : Option (Record D β)
  callerTable : List String
  homeTable : List String
  callerBase : String → Option β
  slot : List String
  /-- The replayed export's premises; `none` when it is withheld. -/
  replayedPremises : Option (List String)

variable {D β : Type} [DecidableEq D] [DecidableEq β]

/-- The facts of a check, as `cross_unit_relational::standing` reads them. -/
def Check.facts (c : Check D β) : Facts where
  linkMatches := c.linkMatches
  homeFresh := c.homeFresh
  homeUnimported := c.homeUnimported
  undeclared := !c.callerDeclares
  relationMatches := c.replayed == some c.held
  tableMatches := c.callerTable == c.homeTable
  homeRefuted := c.callerTable.contains c.name
  baseRefuted := c.held.bases.any (fun b => c.callerTable.contains b.1)
  basesMatch := c.held.bases.all (fun b => c.callerBase b.1 == some b.2)
  premisesMatch := c.replayedPremises == some c.slot

/-- **An imported relation is the replayed home's.** -/
theorem an_imported_relation_is_the_replay (c : Check D β)
    (h : decideImport c.facts = none) : c.replayed = some c.held := by
  have := ((admitted_iff c.facts).mp h).2.2.2.2.1
  simpa [Check.facts] using this

/-- On every edge an admitted import selects exactly the class the home's
unit selects: no class, and so no entry requirement, is widened. -/
theorem an_imported_edge_selects_the_home_class (c : Check D β)
    (h : decideImport c.facts = none) (r : Record D β) (hr : c.replayed = some r)
    (e : Rel) : select c.held.classes e = select r.classes e := by
  rw [an_imported_relation_is_the_replay c h] at hr
  cases hr
  rfl

/-- Every base an admitted import rests on stands in the caller exactly as
in the home, and none is refuted. -/
theorem an_admitted_base_stands (c : Check D β) (h : decideImport c.facts = none)
    (b : String × β) (hb : b ∈ c.held.bases) :
    c.callerBase b.1 = some b.2 ∧ c.callerTable.contains b.1 = false := by
  have hs := (admitted_iff c.facts).mp h
  have hmatch := hs.2.2.2.2.2.2.2.2.1
  have hrefuted := hs.2.2.2.2.2.2.2.1
  simp only [Check.facts, List.all_eq_true, beq_iff_eq] at hmatch
  simp only [Check.facts, List.any_eq_false] at hrefuted
  refine ⟨hmatch b hb, ?_⟩
  have := hrefuted b hb
  simpa using this

/-- Withdrawal: a different link identity. -/
theorem a_different_link_withdraws (c : Check D β) (h : c.linkMatches = false) :
    decideImport c.facts = some .linkDiffers := by
  simp [decideImport, firstRefusal, Facts.conditions, Check.facts, h]

/-- Withdrawal: a stale home. -/
theorem a_stale_home_withdraws (c : Check D β) (hl : c.linkMatches = true)
    (h : c.homeFresh = false) : decideImport c.facts = some .staleHome := by
  simp [decideImport, firstRefusal, Facts.conditions, Check.facts, hl, h]

/-- Withdrawal: a home whose own environment holds an import (one hop). -/
theorem an_imported_home_withdraws (c : Check D β) (h : c.homeUnimported = false) :
    decideImport c.facts ≠ none :=
  a_failed_condition_withdraws c.facts (!c.homeUnimported, .importedHome)
    (by simp [Facts.conditions, Check.facts]) (by simp [h])

/-- A declaration in force in the caller wins: the import is withdrawn. -/
theorem a_caller_declaration_withdraws (c : Check D β) (h : c.callerDeclares = true) :
    decideImport c.facts ≠ none :=
  a_failed_condition_withdraws c.facts (!(!c.callerDeclares), .declared)
    (by simp [Facts.conditions, Check.facts]) (by simp [h])

/-- Withdrawal: a replayed home whose record differs, or that no longer
infers the relation (its body refuted, its row not `Safe`). -/
theorem a_different_replay_withdraws (c : Check D β) (h : c.replayed ≠ some c.held) :
    decideImport c.facts ≠ none := fun hn => h (an_imported_relation_is_the_replay c hn)

/-- Withdrawal: a changed refutation table. -/
theorem a_changed_table_withdraws (c : Check D β) (h : c.callerTable ≠ c.homeTable) :
    decideImport c.facts ≠ none :=
  a_failed_condition_withdraws c.facts (!(c.callerTable == c.homeTable), .tableDiffers)
    (by simp [Facts.conditions, Check.facts]) (by simp [h])

/-- Withdrawal: a refuted home body (rule 10g). -/
theorem a_refuted_body_withdraws (c : Check D β) (h : c.callerTable.contains c.name = true) :
    decideImport c.facts ≠ none :=
  a_failed_condition_withdraws c.facts (c.callerTable.contains c.name, .homeRefuted)
    (by simp [Facts.conditions, Check.facts]) h

/-- Withdrawal: a refuted base declaration. -/
theorem a_refuted_base_withdraws (c : Check D β) (b : String × β) (hb : b ∈ c.held.bases)
    (h : c.callerTable.contains b.1 = true) : decideImport c.facts ≠ none := fun hn =>
  by
    have := (an_admitted_base_stands c hn b hb).2
    rw [h] at this
    cases this

/-- Withdrawal: a changed base declaration. -/
theorem a_changed_base_withdraws (c : Check D β) (b : String × β) (hb : b ∈ c.held.bases)
    (h : c.callerBase b.1 ≠ some b.2) : decideImport c.facts ≠ none := fun hn =>
  h (an_admitted_base_stands c hn b hb).1

/-- Withdrawal: a premise neither replayed nor carried (the slot is not the
replayed export's premises, or the replay withholds the export). -/
theorem an_uncarried_premise_withdraws (c : Check D β)
    (h : c.replayedPremises ≠ some c.slot) : decideImport c.facts ≠ none := fun hn => by
  have := ((admitted_iff c.facts).mp hn).2.2.2.2.2.2.2.2.2
  simp [Check.facts] at this
  exact h this

/-- **No carried premise is dropped.** When the replayed export's premises
come from the home row and its name, every one of them is in an admitted
slot, and reaches every caller row that reaches the imported name. -/
theorem no_carried_premise_is_dropped (c : Check D β) (h : decideImport c.facts = none)
    (row declaration : List String) (closed : Bool)
    (hp : c.replayedPremises = exportOf (some row) declaration closed)
    (f : FrameCarriage) (hf : QCore.CrossUnitObligationCarry.frameEntry c.name c.slot ∈ f)
    (reach : String → Bool) (hr : reach c.name = true)
    (n : String) (hn : n ∈ row ∨ n ∈ declaration) :
    Obligation.premise n ∈ rowGrain f reach := by
  have hs := ((admitted_iff c.facts).mp h).2.2.2.2.2.2.2.2.2
  simp only [Check.facts, beq_iff_eq] at hs
  rw [hs] at hp
  have hslot : n ∈ c.slot := by
    cases closed with
    | false => simp [exportOf] at hp
    | true => exact every_premise_is_exported row declaration c.slot hp.symm n hn
  exact mem_rowGrain.mpr ⟨QCore.CrossUnitObligationCarry.frameEntry c.name c.slot, hf, hr,
    List.mem_map.mpr ⟨n, hslot, rfl⟩⟩

omit [DecidableEq D] in
/-- A declared disposition in force in the caller still wins over any
import of the name (`QCore.CrossUnitSummary.lookup`). -/
theorem a_declared_disposition_wins (declared : String → Option (List (Rel × D)))
    (imports : List (QCore.CrossUnitSummary.Home (List (Rel × D)))) (name : String)
    (classes : List (Rel × D)) (h : declared name = some classes) :
    QCore.CrossUnitSummary.lookup declared imports name = some classes :=
  QCore.CrossUnitSummary.declaration_wins declared imports name classes h

/-! ## Vectors -/

/-- Set equality of two premise lists (the Rust side holds sets). -/
def sameSet (a b : List String) : Bool := a.all (b.contains ·) && b.all (a.contains ·)

def sameExport : Option (List String) → Option (List String) → Bool
  | some a, some b => sameSet a b
  | none, none => true
  | _, _ => false

/-- The Rust table `EXPORT_VECTORS` (`cross_unit_relational.rs`): the row's
residual premises, the name's premises, whether the name is closed, and the
exported premises. -/
def exportVectors : List (Option (List String) × List String × Bool × Option (List String)) := [
  (some [], [], true, some []),
  (some ["p"], [], true, some ["p"]),
  (some [], ["e"], true, some ["e"]),
  (some ["p"], ["e"], true, some ["e", "p"]),
  (some ["e"], ["e"], true, some ["e"]),
  (some [], ["e"], false, none),
  (none, [], true, none),
  (none, ["e"], true, none)
]

theorem the_export_vectors_are_export :
    exportVectors.all (fun v => sameExport (exportOf v.1 v.2.1 v.2.2.1) v.2.2.2) = true := by
  decide

/-- Every fact admitting the import. -/
def admitted : Facts :=
  ⟨true, true, true, true, true, true, false, false, true, true⟩

/-- `admitted` with fact `i` (in `Facts` order) flipped. -/
def flip (f : Facts) : Nat → Facts
  | 0 => { f with linkMatches := !f.linkMatches }
  | 1 => { f with homeFresh := !f.homeFresh }
  | 2 => { f with homeUnimported := !f.homeUnimported }
  | 3 => { f with undeclared := !f.undeclared }
  | 4 => { f with relationMatches := !f.relationMatches }
  | 5 => { f with tableMatches := !f.tableMatches }
  | 6 => { f with homeRefuted := !f.homeRefuted }
  | 7 => { f with baseRefuted := !f.baseRefuted }
  | 8 => { f with basesMatch := !f.basesMatch }
  | 9 => { f with premisesMatch := !f.premisesMatch }
  | _ => f

/-- The Rust table `CHECK_VECTORS`: the one fact flipped from `admitted`
(`none`: none), and the decision. -/
def checkVectors : List (Option Nat × Option Refusal) := [
  (none, none),
  (some 0, some .linkDiffers),
  (some 1, some .staleHome),
  (some 2, some .importedHome),
  (some 3, some .declared),
  (some 4, some .relationDiffers),
  (some 5, some .tableDiffers),
  (some 6, some .homeRefuted),
  (some 7, some .baseRefuted),
  (some 8, some .baseDiffers),
  (some 9, some .premisesDiffer)
]

theorem the_check_vectors_are_decide :
    checkVectors.all (fun v =>
      decideImport (match v.1 with | some i => flip admitted i | none => admitted) == v.2)
      = true := by
  decide

end QCore.CrossUnitRelationalImport
