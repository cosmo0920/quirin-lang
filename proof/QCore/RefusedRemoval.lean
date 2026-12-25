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

import QCore.RefusedHandOnCustody

/-!
# A declared removal refused before its effect (card REFUSED-REMOVED-RESULT-STORE-ACCUSATION)

`crates/qcore-c-gateway/src/legacy_refused_removal.rs` (gateway rule 5l (7)).
`other->head = z_detach(owner, item);` through a caller-held `other` is refused
before the call's `resource_removed(item, owner)` effect applies. The
projection kept `item` contained in `owner`, and later correct releases were
accused from that stale membership. The rule ends, at the refusal, every
containment the call may have ended.

The model keeps the site-keyed containment as a finite list of edges
`(holder, child)` and four status readings per site. `owner` and `item` say
whether the call's actuals denote a site, `none` where an actual denotes no
settled identity.

## What this is not

Not an application of the declared effect: the child carries an unresolved
effect, so it is neither discharged nor accused of a leak, and the refusal
keeps the function out of `Safe`. That the refused text calls the removal, and
which places its actuals name, is read off the classifier's tokens (trust
boundary 28), pinned by
`crates/qcore-c-gateway/tests/refused_removal_hand_on.rs`.
-/

namespace QCore.RefusedRemoval

abbrev Site := Nat

/-- Whether a refused removal may have ended one containment. -/
def mayHaveDetached (owner item : Option Bool) : Bool :=
  owner != some false && item != some false

structure State where
  /-- Containment edges, holder first. -/
  contained : List (Site × Site)
  /-- The `CONTAINED` status bit. -/
  bit : Site → Bool
  live : Site → Bool
  released : Site → Bool
  unresolved : Site → Bool

/-- The edges the refused removal ends. -/
def cut (owner item : Site → Option Bool) (s : State) (e : Site × Site) : Bool :=
  s.bit e.2 && mayHaveDetached (owner e.1) (item e.2)

def kept (owner item : Site → Option Bool) (s : State) : List (Site × Site) :=
  s.contained.filter fun e => !cut owner item s e

/-- Some containment of `c` is ended. -/
def moved (owner item : Site → Option Bool) (s : State) (c : Site) : Bool :=
  s.contained.any fun e => e.2 == c && cut owner item s e

/-- The rule at a refused removal. -/
def refuseRemoval (owner item : Site → Option Bool) (s : State) : State where
  contained := kept owner item s
  bit c := if moved owner item s c then (kept owner item s).any (·.2 == c) else s.bit c
  live c := s.live c || moved owner item s c
  released := s.released
  unresolved c := s.unresolved c || moved owner item s c

/-- Releasing `c` directly is accused a custody conflict. -/
def conflict (s : State) (c : Site) : Bool := s.bit c

/-- Releasing `c` is accused a double release. -/
def doubleRelease (s : State) (c : Site) : Bool := s.released c

/-- `c` is accused of a leak at an exit. -/
def leaked (s : State) (c : Site) : Bool := s.live c && !s.unresolved c

/-- A release of `x`: it and everything it holds are released. -/
def release (x : Site) (s : State) : State :=
  { s with
    contained := s.contained.filter (·.1 != x)
    bit := fun c => s.bit c && !(c == x || s.contained.contains (x, c))
    released := fun c => s.released c || c == x || s.contained.contains (x, c) }

/-! ## The stale accusations are withdrawn -/

section Named

variable {owner item : Site → Option Bool} {s : State} {h c : Site}

private theorem named_is_cut (bit : s.bit c = true)
    (named : mayHaveDetached (owner h) (item c) = true) : cut owner item s (h, c) = true := by
  simp [cut, bit, named]

private theorem no_edge_is_kept (only : ∀ e ∈ s.contained, e.2 = c → e.1 = h)
    (bit : s.bit c = true) (named : mayHaveDetached (owner h) (item c) = true) :
    ∀ e ∈ kept owner item s, e.2 ≠ c := by
  intro e he hc
  obtain ⟨hm, hk⟩ := List.mem_filter.mp he
  have e_eq : e = (h, c) := Prod.ext (only e hm hc) hc
  rw [e_eq, named_is_cut bit named] at hk
  exact absurd hk (by decide)

/-- The item the refused call names may be released afterwards without a
custody conflict. -/
theorem a_named_item_is_no_conflict (edge : (h, c) ∈ s.contained)
    (only : ∀ e ∈ s.contained, e.2 = c → e.1 = h) (bit : s.bit c = true)
    (named : mayHaveDetached (owner h) (item c) = true) :
    conflict (refuseRemoval owner item s) c = false := by
  have hmoved : moved owner item s c = true :=
    List.any_eq_true.mpr ⟨(h, c), edge, by simp [named_is_cut bit named]⟩
  simp only [conflict, refuseRemoval, hmoved, ite_true]
  rw [Bool.eq_false_iff]
  intro hany
  obtain ⟨e, he, hc⟩ := List.any_eq_true.mp hany
  exact no_edge_is_kept only bit named e he (by simpa using hc)

/-- Releasing the owner first no longer releases the item, so the item's own
release is not a double release. -/
theorem a_named_item_outlives_its_owner
    (only : ∀ e ∈ s.contained, e.2 = c → e.1 = h) (bit : s.bit c = true)
    (named : mayHaveDetached (owner h) (item c) = true) (distinct : c ≠ h)
    (fresh : s.released c = false) :
    doubleRelease (release h (refuseRemoval owner item s)) c = false := by
  have hno : (kept owner item s).contains (h, c) = false := by
    rw [Bool.eq_false_iff]
    intro hin
    exact no_edge_is_kept only bit named (h, c) (by simpa using hin) rfl
  simp only [doubleRelease, release, refuseRemoval, fresh, hno]
  simpa using distinct

end Named

/-- The item is not accused of a leak either: the call may have handed it on. -/
theorem a_moved_item_is_not_leaked (owner item : Site → Option Bool) (s : State) (c : Site)
    (hm : moved owner item s c = true) : leaked (refuseRemoval owner item s) c = false := by
  simp [leaked, refuseRemoval, hm]

/-! ## What holds whatever the call did is kept -/

/-- A site the call's item actual does not denote keeps every reading. -/
theorem an_unnamed_item_is_untouched (owner item : Site → Option Bool) (s : State) (c : Site)
    (other : item c = some false) :
    conflict (refuseRemoval owner item s) c = conflict s c ∧
      doubleRelease (refuseRemoval owner item s) c = doubleRelease s c ∧
      leaked (refuseRemoval owner item s) c = leaked s c := by
  have hm : moved owner item s c = false := by
    rw [Bool.eq_false_iff]
    intro hany
    obtain ⟨e, _, he⟩ := List.any_eq_true.mp hany
    simp only [Bool.and_eq_true, beq_iff_eq] at he
    simp [cut, mayHaveDetached, he.1, other] at he
  simp [conflict, doubleRelease, leaked, refuseRemoval, hm]

/-- A child some owner the call does not name holds is still a conflict. -/
theorem another_owner_keeps_the_conflict (owner item : Site → Option Bool) (s : State)
    (h c : Site) (edge : (h, c) ∈ s.contained) (other : owner h = some false)
    (bit : s.bit c = true) : conflict (refuseRemoval owner item s) c = true := by
  have hk : (kept owner item s).any (·.2 == c) = true :=
    List.any_eq_true.mpr
      ⟨(h, c), List.mem_filter.mpr ⟨edge, by simp [cut, mayHaveDetached, other]⟩, by simp⟩
  simp [conflict, refuseRemoval, hk, bit]

/-- A release before the refused call is still a release. -/
theorem an_earlier_release_is_kept (owner item : Site → Option Bool) (s : State) (c : Site) :
    doubleRelease (refuseRemoval owner item s) c = doubleRelease s c := rfl

/-- Two releases after the refused call are still a double release. -/
theorem a_second_release_is_accused (owner item : Site → Option Bool) (s : State) (c : Site) :
    doubleRelease (release c (refuseRemoval owner item s)) c = true := by
  simp [doubleRelease, release]

/-- No leak is accused that was not accused before, or that the containment
did not hide. -/
theorem no_new_leak (owner item : Site → Option Bool) (s : State) (c : Site)
    (hl : leaked (refuseRemoval owner item s) c = true) : leaked s c = true := by
  simp only [leaked, refuseRemoval] at hl ⊢
  cases hm : moved owner item s c <;> simp_all

/-- No conflict is accused that was not accused before. -/
theorem no_new_conflict (owner item : Site → Option Bool) (s : State) (c : Site)
    (hc : conflict (refuseRemoval owner item s) c = true) : conflict s c = true := by
  simp only [conflict, refuseRemoval] at hc ⊢
  cases hm : moved owner item s c with
  | false => simpa [hm] using hc
  | true =>
    obtain ⟨e, _, he⟩ := List.any_eq_true.mp hm
    simp only [Bool.and_eq_true, beq_iff_eq, cut] at he
    exact he.1 ▸ he.2.1

/-- The refused node reports its refusal, so whatever is withdrawn the
function is never `Safe`. -/
theorem a_refused_removal_is_never_safe (violation : Bool) :
    QCore.RefusedHandOnCustody.classify violation true ≠ .safe :=
  QCore.RefusedHandOnCustody.a_withdrawal_by_the_rule_is_never_safe violation

/-! ## The defect -/

/-- `q_store(1, 2)`: the state the refused call runs in. -/
def stored : State where
  contained := [(1, 2)]
  bit c := c == 2
  live c := c == 1
  released _ := false
  unresolved _ := false

/-- Without the rule both correct release orders are accused; with it neither
is. -/
theorem the_skipped_effect_accused_correct_releases :
    conflict stored 2 = true ∧ doubleRelease (release 1 stored) 2 = true ∧
      conflict (refuseRemoval (fun h => some (h == 1)) (fun c => some (c == 2)) stored) 2
        = false ∧
      doubleRelease
        (release 1 (refuseRemoval (fun h => some (h == 1)) (fun c => some (c == 2)) stored)) 2
        = false := by
  decide

end QCore.RefusedRemoval
