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

import QCore.BacklogLedger

/-!
FB-LEDGER-LOOP-SITES (gateway rule 92, amended; route T's list-iteration
region import). Rule 92 reads one iteration of a safe list loop as a set of
region paths, each marked as leaving the loop (its `break`) or continuing to
the next iteration, and admits the loop only when every region path carries
at most one transition and at most one unlink, and a continuing path carries
neither (`ledger_loop::path_admitted`). This module states:

* the decision and its vectors (`pathAdmitted`, `admit_vectors`, the Rust
  test `ledger_loop::tests::admit_vectors` row for row) and that a continuing
  admitted path is inert (`continuing_is_inert`);
* **at most once**: a run of the loop is any number of continuing
  iterations, then at most one leaving iteration; over admitted paths it
  carries at most one transition and at most one unlink (`at_most_once`),
  and per-iteration pairing composes to pairing for the loop
  (`pairing_composes`); without the `break` two matching iterations carry
  two (`no_break_breaks`);
* the ledger effect: with each iteration's transition a guarded saturating
  discharge (`QCore.BacklogLedger.satSub`), the loop's effect on the ledger
  is nothing or exactly the leaving iteration's one discharge
  (`loop_effect`), so it never wraps (`loop_does_not_wrap`).

No bound on the list's length is assumed and nothing is unrolled: the runs
are all finite lists of continuing iterations. Termination is not claimed.
The Rust/model correspondence, faithful Clang extraction (trust boundary 28)
and rule 92's premises (P-LEDGER-EXCLUSIVE, P-LEDGER-CALLEES) are premises.
-/
namespace QCore.LedgerLoop

open QCore.BacklogLedger (satSub satSub_le)

/-! ## The decision over one region path -/

/-- A region path: whether it leaves the loop, its transitions, its unlinks. -/
structure RPath where
  leaves : Bool
  transitions : Nat
  unlinks : Nat
  deriving DecidableEq, Repr

/-- `ledger_loop::path_admitted`. -/
def pathAdmitted (p : RPath) : Bool :=
  decide (p.transitions ≤ 1) && decide (p.unlinks ≤ 1) &&
    (p.leaves || p.transitions + p.unlinks == 0)

def admits (ps : List RPath) : Bool := ps.all pathAdmitted

/-- `admit_vectors` in `ledger_loop.rs`, row for row: the pinned iteration
(six leaving paths with one discharge or clamp and one unlink, one
continuing path with neither), no `break`, a discharge outside the match,
two in one iteration, an unlink on a continuing path, and the empty cases. -/
theorem admit_vectors :
    admits [⟨true, 1, 1⟩, ⟨true, 1, 1⟩, ⟨true, 1, 1⟩, ⟨true, 1, 1⟩, ⟨true, 1, 1⟩,
      ⟨true, 1, 1⟩, ⟨false, 0, 0⟩] = true ∧
    admits [⟨false, 1, 1⟩, ⟨false, 0, 0⟩] = false ∧
    admits [⟨true, 1, 1⟩, ⟨false, 1, 0⟩] = false ∧
    admits [⟨true, 2, 2⟩, ⟨false, 0, 0⟩] = false ∧
    admits [⟨false, 0, 1⟩] = false ∧
    admits [⟨false, 0, 0⟩] = true ∧
    admits [] = true := by
  decide

theorem continuing_is_inert (p : RPath) (h : pathAdmitted p = true)
    (hl : p.leaves = false) : p.transitions = 0 ∧ p.unlinks = 0 := by
  simp [pathAdmitted, hl] at h
  omega

theorem admitted_le_one (p : RPath) (h : pathAdmitted p = true) :
    p.transitions ≤ 1 ∧ p.unlinks ≤ 1 := by
  simp [pathAdmitted] at h
  omega

/-! ## Runs of the loop: at most once -/

/-- A run: the paths of the continuing iterations, in order, then the
leaving iteration's path if the loop was left by it (`none`: the list ran
out). -/
structure Run where
  continuing : List RPath
  last : Option RPath

/-- Every iteration takes one of the region's paths; the continuing ones
continue and the last one leaves. -/
def Run.Valid (ps : List RPath) (r : Run) : Prop :=
  (∀ p ∈ r.continuing, p ∈ ps ∧ p.leaves = false) ∧
    (∀ p, r.last = some p → p ∈ ps ∧ p.leaves = true)

def Run.transitions (r : Run) : Nat :=
  (r.continuing.map RPath.transitions).sum + (r.last.map RPath.transitions).getD 0

def Run.unlinks (r : Run) : Nat :=
  (r.continuing.map RPath.unlinks).sum + (r.last.map RPath.unlinks).getD 0

theorem sum_zero_of_inert (ps : List RPath) (h : admits ps = true) :
    ∀ (cs : List RPath), (∀ p ∈ cs, p ∈ ps ∧ p.leaves = false) →
      (cs.map RPath.transitions).sum = 0 ∧ (cs.map RPath.unlinks).sum = 0
  | [], _ => by simp
  | c :: cs, hc => by
    have hp := hc c (List.mem_cons_self ..)
    have hadm : pathAdmitted c = true := by
      simp only [admits, List.all_eq_true] at h
      exact h c hp.1
    have hz := continuing_is_inert c hadm hp.2
    have ih := sum_zero_of_inert ps h cs (fun p hm => hc p (List.mem_cons_of_mem _ hm))
    simp [hz.1, hz.2, ih.1, ih.2]

/-- **At most once.** Over admitted region paths, any run of the loop, of
any length, carries at most one transition and at most one unlink. -/
theorem at_most_once (ps : List RPath) (r : Run) (h : admits ps = true)
    (hr : r.Valid ps) : r.transitions ≤ 1 ∧ r.unlinks ≤ 1 := by
  have hz := sum_zero_of_inert ps h r.continuing hr.1
  unfold Run.transitions Run.unlinks
  rw [hz.1, hz.2]
  cases hl : r.last with
  | none => simp
  | some p =>
    have hp := (hr.2 p hl).1
    have hadm : pathAdmitted p = true := by
      simp only [admits, List.all_eq_true] at h
      exact h p hp
    have := admitted_le_one p hadm
    simp [this.1, this.2]

theorem sum_eq_of_paired :
    ∀ (cs : List RPath), (∀ p ∈ cs, p.transitions = p.unlinks) →
      (cs.map RPath.transitions).sum = (cs.map RPath.unlinks).sum
  | [], _ => by simp
  | c :: cs, hc => by
    have ih := sum_eq_of_paired cs (fun p hm => hc p (List.mem_cons_of_mem _ hm))
    simp [hc c (List.mem_cons_self ..), ih]

/-- Pairing per iteration composes: if every region path carries as many
transitions as unlinks, so does every run. -/
theorem pairing_composes (ps : List RPath) (r : Run)
    (h : ∀ p ∈ ps, p.transitions = p.unlinks) (hr : r.Valid ps) :
    r.transitions = r.unlinks := by
  unfold Run.transitions Run.unlinks
  rw [sum_eq_of_paired r.continuing (fun p hm => h p (hr.1 p hm).1)]
  cases hl : r.last with
  | none => simp
  | some p => simp [h p (hr.2 p hl).1]

/-- Without the `break`, the matching path continues: it is refused, and two
matching iterations would carry two transitions. -/
theorem no_break_breaks :
    admits [⟨false, 1, 1⟩] = false ∧
      (Run.mk [⟨false, 1, 1⟩, ⟨false, 1, 1⟩] none).transitions = 2 := by
  decide

/-! ## The loop's ledger effect -/

/-- One iteration as the ledger sees it: whether it leaves, its one
discharge amount (if it carries a transition; a clamp is `satSub`'s clamp
arm), and whether it unlinks. -/
structure Iter where
  leaves : Bool
  discharge : Option Nat
  unlinked : Bool

def Iter.path (i : Iter) : RPath :=
  ⟨i.leaves, if i.discharge.isSome then 1 else 0, if i.unlinked then 1 else 0⟩

def step (l : Nat) (i : Iter) : Nat :=
  match i.discharge with
  | none => l
  | some d => satSub l d

def runLedger (l : Nat) (cont : List Iter) (last : Option Iter) : Nat :=
  match last with
  | none => cont.foldl step l
  | some i => step (cont.foldl step l) i

theorem fold_inert :
    ∀ (l : Nat) (cont : List Iter),
      (∀ i ∈ cont, pathAdmitted i.path = true ∧ i.leaves = false) → cont.foldl step l = l
  | _, [], _ => rfl
  | l, i :: cont, h => by
    have hi := h i (List.mem_cons_self ..)
    have hz := continuing_is_inert i.path hi.1 (by simp [Iter.path, hi.2])
    have hd : i.discharge = none := by
      cases hdi : i.discharge with
      | none => rfl
      | some _ => simp [Iter.path, hdi] at hz
    simp only [List.foldl_cons, step, hd]
    exact fold_inert l cont (fun j hm => h j (List.mem_cons_of_mem _ hm))

/-- The loop's effect on the ledger is nothing, or exactly the leaving
iteration's one guarded discharge, however many iterations continued. -/
theorem loop_effect (l : Nat) (cont : List Iter) (last : Option Iter)
    (hc : ∀ i ∈ cont, pathAdmitted i.path = true ∧ i.leaves = false) :
    runLedger l cont last =
      match last.bind Iter.discharge with
      | none => l
      | some d => satSub l d := by
  have hf := fold_inert l cont hc
  cases last with
  | none => simp [runLedger, hf]
  | some i =>
    cases hd : i.discharge <;> simp [runLedger, hf, step, hd]

/-- So the loop never wraps the ledger. -/
theorem loop_does_not_wrap (l : Nat) (cont : List Iter) (last : Option Iter)
    (hc : ∀ i ∈ cont, pathAdmitted i.path = true ∧ i.leaves = false) :
    runLedger l cont last ≤ l := by
  rw [loop_effect l cont last hc]
  cases last.bind Iter.discharge with
  | none => exact Nat.le_refl l
  | some d => exact satSub_le l d

end QCore.LedgerLoop
