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

import QCore.ArmObligations

/-! Card CROSS-UNIT-OBLIGATION-CARRY (gateway rule 4c, amended): a W4 home
row's residual rule-package obligations cross one import.

Card ARM-OBLIGATIONS withheld a `Safe` home row carrying a package
obligation, because the import had no slot for it. Now the export carries the
row's named premises (`exportOf`); the caller's environment holds them in the
import's slot; the certificate check accepts an import only when, besides
the existing link, identity and replay conditions, the slot equals the
replayed home row's premises (`check`); and every unit analysis of the
caller carries the slot into its frame attributed to the imported name, so
the caller's rows that reach the import carry it
(`QCore.ArmObligations.rowGrain`).

The law: a home with an open obligation, a diagnostic or a non-`Safe` row
never crosses; a crossing home's every premise is in the slot; an accepted
import's every replayed premise reaches every caller row that reaches the
import (it is never dropped); and an import whose slot, link identity or
home identity disagrees with the replay is refused, so the caller's result
built on it is withdrawn. Carriage only adds premises, so it never improves
a verdict.

Premises kept separate (trust boundary 28): the Rust/model correspondence,
pinned by `exportVectors` and `checkVectors` (read by the gateway's unit
test), and that the gateway's replay computes the home row exactly as the
export did (rule 4c's replay; the certificate check re-derives it). -/
namespace QCore.CrossUnitObligationCarry

open QCore.ArmObligations

/-- What the exporter reads of one home row. -/
structure HomeRow where
  safe : Bool
  clean : Bool
  carried : Carried

/-- The named premises of a carried list. -/
def premises (c : Carried) : List String :=
  c.filterMap fun
    | .premise n => some n
    | .open _ => none

/-- The export decision: the residual premises, or `none` (withheld). -/
def exportOf (r : HomeRow) : Option (List String) :=
  if r.safe && r.clean && !hasOpen r.carried then some (premises r.carried) else none

/-- What the certificate check compares for one held home. -/
structure Import where
  linkAgrees : Bool
  identityAgrees : Bool
  slot : List String

/-- The check of one import against its replayed home row: the existing
conditions, a home that still crosses, and a slot equal to its premises. -/
def check (i : Import) (replayed : HomeRow) : Bool :=
  i.linkAgrees && i.identityAgrees &&
    match exportOf replayed with
    | some ps => decide (i.slot = ps)
    | none => false

/-- The caller's frame entry for an accepted import of `name`. -/
def frameEntry (name : String) (slot : List String) : Anchor × Carried :=
  (.declaration name, slot.map Obligation.premise)

theorem mem_premises {c : Carried} {n : String} :
    n ∈ premises c ↔ Obligation.premise n ∈ c := by
  induction c with
  | nil => simp [premises]
  | cons o rest ih =>
    cases o <;> simp [premises] at ih ⊢ <;> simp [ih]

/-- A home with an open obligation never crosses. -/
theorem an_open_obligation_never_crosses (r : HomeRow) (h : hasOpen r.carried = true) :
    exportOf r = none := by
  simp [exportOf, h]

/-- A home row that is not `Safe`, or has a diagnostic, never crosses. -/
theorem an_unsafe_or_unclean_home_never_crosses (r : HomeRow)
    (h : r.safe = false ∨ r.clean = false) : exportOf r = none := by
  rcases h with h | h <;> simp [exportOf, h]

/-- A crossing home's every premise is in its export. -/
theorem every_premise_crosses (r : HomeRow) (ps : List String) (h : exportOf r = some ps)
    (n : String) (hn : Obligation.premise n ∈ r.carried) : n ∈ ps := by
  unfold exportOf at h
  split at h
  · cases h
    exact mem_premises.mpr hn
  · cases h

/-- An accepted import's slot is exactly its replayed home's premises. -/
theorem an_accepted_slot_is_the_replay (i : Import) (r : HomeRow)
    (h : check i r = true) : exportOf r = some i.slot := by
  unfold check at h
  cases he : exportOf r with
  | none => simp [he] at h
  | some ps =>
    simp [he] at h
    rw [h.2]

/-- Withdrawal: a slot that differs from the replayed premises refuses the
import, whatever else agrees. -/
theorem a_mismatched_slot_is_refused (i : Import) (r : HomeRow) (ps : List String)
    (he : exportOf r = some ps) (h : i.slot ≠ ps) : check i r = false := by
  simp [check, he, h]

/-- Withdrawal: a mismatched link identity refuses the import. -/
theorem a_mismatched_link_is_refused (i : Import) (r : HomeRow)
    (h : i.linkAgrees = false) : check i r = false := by
  simp [check, h]

/-- Withdrawal: a stale home (its identity differs) refuses the import. -/
theorem a_stale_home_is_refused (i : Import) (r : HomeRow)
    (h : i.identityAgrees = false) : check i r = false := by
  simp [check, h]

/-- Withdrawal: a replayed home that no longer crosses (refuted, not `Safe`,
or now resting on an open obligation) refuses the import. -/
theorem a_refuted_home_is_refused (i : Import) (r : HomeRow) (h : exportOf r = none) :
    check i r = false := by
  simp [check, h]

/-- The carriage never drops one: every premise of an accepted import's
replayed home reaches every caller row that reaches the imported name. -/
theorem a_carried_obligation_is_never_dropped (i : Import) (r : HomeRow) (name : String)
    (h : check i r = true) (f : FrameCarriage) (hf : frameEntry name i.slot ∈ f)
    (reach : String → Bool) (hr : reach name = true)
    (n : String) (hn : Obligation.premise n ∈ r.carried) :
    Obligation.premise n ∈ rowGrain f reach := by
  have hs := an_accepted_slot_is_the_replay i r h
  have hmem : n ∈ i.slot := every_premise_crosses r i.slot hs n hn
  exact mem_rowGrain.mpr ⟨frameEntry name i.slot, hf, hr,
    List.mem_map.mpr ⟨n, hmem, rfl⟩⟩

/-- A carried import obligation is a premise: it never keeps a caller row
out of `Safe` by itself, and never improves one. -/
theorem the_carriage_is_premises_alone (name : String) (slot : List String) :
    hasOpen (frameEntry name slot).2 = false := by
  simp [frameEntry, hasOpen, Obligation.isOpen]

theorem the_carriage_keeps_the_verdict (name : String) (slot : List String) (row : Row) :
    (apply (frameEntry name slot).2 row).verdict = row.verdict :=
  premises_alone_keep_the_verdict _ row (the_carriage_is_premises_alone name slot)

/-- The Rust table `EXPORT_VECTORS` (`cross_unit_carry.rs`): `Safe`, no
diagnostic, an open obligation carried, the premises, and the export. -/
def exportVectors : List (Bool × Bool × Bool × List String × Option (List String)) := [
  (true, true, false, [], some []),
  (true, true, false, ["p"], some ["p"]),
  (true, true, false, ["p", "q"], some ["p", "q"]),
  (true, true, true, ["p"], none),
  (true, false, false, ["p"], none),
  (false, true, false, ["p"], none),
  (false, false, true, [], none)
]

/-- The home row a vector stands for. -/
def vectorRow (safe clean openCarried : Bool) (ps : List String) : HomeRow :=
  { safe, clean,
    carried := ps.map Obligation.premise ++ (if openCarried then [.open "k"] else []) }

theorem the_export_vectors_are_export :
    exportVectors.all (fun v =>
      exportOf (vectorRow v.1 v.2.1 v.2.2.1 v.2.2.2.1) == v.2.2.2.2) = true := by
  decide

/-- The Rust table `CHECK_VECTORS`: the slot, the replayed home's premises,
and whether the check accepts (link and identity agreeing). -/
def checkVectors : List (List String × List String × Bool) := [
  ([], [], true),
  (["p"], ["p"], true),
  (["p", "q"], ["p", "q"], true),
  ([], ["p"], false),
  (["p"], [], false),
  (["p"], ["q"], false),
  (["p"], ["p", "q"], false)
]

theorem the_check_vectors_are_check :
    checkVectors.all (fun v =>
      check ⟨true, true, v.1⟩ (vectorRow true true false v.2.1) == v.2.2) = true := by
  decide

end QCore.CrossUnitObligationCarry
