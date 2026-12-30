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
# CUSTODY-BREAKAGE-OUT-PARAMETER-SINK: per-site delivery for a sanctioned out slot

When a function declares a return-code out-parameter disposition (rule 12s(2)),
more than `MAX_ALIAS_TARGETS` (8) mutually exclusive branches that each acquire
a fresh site into a local `t` and converge on `*out = t; return ok;` previously
hit two caps: `AbstractState::join` widened `t` past 8 targets to `unknown`,
and `observe_out_slot` rejected any multi-target slot as `Ambiguous`.

This module models the co-liveness relation (`CoLive`) and the per-site
sanctioned out-slot delivery decision (`slotDeliverable`):

* **Co-liveness monotonicity and lattice laws**: `recordCoLive_monotone`,
  `recordCoLive_marks_existing_live`, `recordCoLive_marks_self_reacquisition`,
  and join-semilattice laws (`joinCoLive_comm`, `joinCoLive_assoc`,
  `joinCoLive_idem`, `joinCoLive_monotone_left`, `joinCoLive_monotone_right`).
* **Precision vs soundness**: disjoint single-acquisition branches remain
  mutually exclusive across join (`disjoint_branches_stay_mutually_exclusive`),
  whereas sequential live acquisitions (`sequential_acquisitions_refute_mutual_exclusivity`)
  and loop self-reacquisition (`self_reacquisition_refutes_mutual_exclusivity`)
  refute mutual exclusivity.
* **Unique live delivery**: if `targets` is mutually exclusive under a co-live
  relation that over-approximates every pair of simultaneously live sites on a
  concrete path, then no two distinct sites in `targets` can be simultaneously
  live (`mutually_exclusive_at_most_one_live`).
* **Fail-closed delivery gate**: `slotDeliverable` requires a sanctioned slot,
  known identity-derived non-empty binding, mutual exclusivity, all sites live,
  fresh, kind-matched, nullability-consistent, and disjointly claimed.
* **Decision vectors**: `slotDeliverable` is decided on the 11 single-source
  rows in `crates/qcore-c-gateway/tests/vectors/widened_out_slot_delivery.vectors.json`
  (generated into `QCore.Vectors.WidenedOutSlotDeliveryVectors`).
-/

namespace QCore.WidenedOutSlotDelivery

abbrev Site := Nat

/-- Over-approximation of pairs of sites simultaneously live on some reaching
    path (including `(s, s)` when `s` is re-acquired while already live). -/
abbrev CoLive := Site → Site → Bool

/-- No pair of sites in `targets` (including `(a, a)`) is recorded co-live. -/
def mutuallyExclusive (coLive : CoLive) (targets : List Site) : Bool :=
  targets.all fun a => targets.all fun b => !(coLive a b)

/-- Record that `s` is becoming live alongside every site currently `live`. -/
def recordCoLive (live : Site → Bool) (coLive : CoLive) (s : Site) : CoLive :=
  fun a b => coLive a b || (a == s && live b) || (b == s && live a)

/-- Join of co-liveness relations across control-flow merge. -/
def joinCoLive (c1 c2 : CoLive) : CoLive :=
  fun a b => c1 a b || c2 a b

/-- Empty co-liveness relation (no two sites simultaneously live). -/
def emptyCoLive : CoLive := fun _ _ => false

theorem recordCoLive_monotone (live : Site → Bool) (coLive : CoLive) (s a b : Site)
    (h : coLive a b = true) : recordCoLive live coLive s a b = true := by
  simp [recordCoLive, h]

theorem recordCoLive_marks_existing_live (live : Site → Bool) (coLive : CoLive) (x s : Site)
    (hx : live x = true) :
    recordCoLive live coLive s x s = true ∧ recordCoLive live coLive s s x = true := by
  simp [recordCoLive, hx]

theorem recordCoLive_marks_self_reacquisition (live : Site → Bool) (coLive : CoLive) (s : Site)
    (hs : live s = true) :
    recordCoLive live coLive s s s = true := by
  simp [recordCoLive, hs]

theorem joinCoLive_comm (c1 c2 : CoLive) (a b : Site) :
    joinCoLive c1 c2 a b = joinCoLive c2 c1 a b := by
  simp [joinCoLive, Bool.or_comm]

theorem joinCoLive_assoc (c1 c2 c3 : CoLive) (a b : Site) :
    joinCoLive (joinCoLive c1 c2) c3 a b = joinCoLive c1 (joinCoLive c2 c3) a b := by
  simp [joinCoLive, Bool.or_assoc]

theorem joinCoLive_idem (c : CoLive) (a b : Site) :
    joinCoLive c c a b = c a b := by
  simp [joinCoLive]

theorem joinCoLive_monotone_left (c1 c2 : CoLive) (a b : Site)
    (h : c1 a b = true) : joinCoLive c1 c2 a b = true := by
  simp [joinCoLive, h]

theorem joinCoLive_monotone_right (c1 c2 : CoLive) (a b : Site)
    (h : c2 a b = true) : joinCoLive c1 c2 a b = true := by
  simp [joinCoLive, h]

/-- Two mutually exclusive branches that each acquire one fresh site from an
    empty live state remain mutually exclusive after joining. -/
theorem disjoint_branches_stay_mutually_exclusive (s1 s2 : Site) :
    let emptyLive : Site → Bool := fun _ => false
    let c1 := recordCoLive emptyLive emptyCoLive s1
    let c2 := recordCoLive emptyLive emptyCoLive s2
    mutuallyExclusive (joinCoLive c1 c2) [s1, s2] = true := by
  simp [mutuallyExclusive, joinCoLive, recordCoLive, emptyCoLive]

/-- Acquiring `s2` while `s1` is already live refutes mutual exclusivity of
    `[s1, s2]`. -/
theorem sequential_acquisitions_refute_mutual_exclusivity (s1 s2 : Site) :
    let liveAfter1 : Site → Bool := fun x => x == s1
    let c := recordCoLive liveAfter1 emptyCoLive s2
    mutuallyExclusive c [s1, s2] = false := by
  simp [mutuallyExclusive, recordCoLive, emptyCoLive]

/-- Re-acquiring `s` while `s` is already live refutes mutual exclusivity for
    any target list containing `s`. -/
theorem self_reacquisition_refutes_mutual_exclusivity (live : Site → Bool) (coLive : CoLive)
    (targets : List Site) (s : Site) (hs : live s = true) (hmem : s ∈ targets) :
    mutuallyExclusive (recordCoLive live coLive s) targets = false := by
  unfold mutuallyExclusive
  rw [List.all_eq_false]
  refine ⟨s, hmem, ?_⟩
  intro h
  rw [List.all_eq_true] at h
  have hss := h s hmem
  simp [recordCoLive, hs] at hss

/-- Soundness of mutual exclusivity: if `coLive` over-approximates every pair
    of distinct sites simultaneously live on a concrete path, and `targets` is
    mutually exclusive under `coLive`, then no two distinct sites in `targets`
    can be simultaneously live on that path. -/
theorem mutually_exclusive_at_most_one_live (coLive : CoLive) (targets : List Site)
    (pathLive : Site → Bool)
    (hSound : ∀ a b, pathLive a = true → pathLive b = true → a ≠ b → coLive a b = true)
    (hME : mutuallyExclusive coLive targets = true)
    (a b : Site) (ha : a ∈ targets) (hb : b ∈ targets)
    (hla : pathLive a = true) (hlb : pathLive b = true) :
    a = b := by
  apply Decidable.byContradiction
  intro hne
  have hco : coLive a b = true := hSound a b hla hlb hne
  unfold mutuallyExclusive at hME
  rw [List.all_eq_true] at hME
  have ha' := hME a ha
  rw [List.all_eq_true] at ha'
  have hab := ha' b hb
  simp [hco] at hab

/-! ## Single-source slot delivery decision (the decision vectors) -/

/-- The per-slot delivery predicate inputs, matching `widened_out_slot_delivery.vectors.json`. -/
structure SlotQuery where
  sanctioned : Bool
  known : Bool
  identityDerivation : Bool
  nonEmpty : Bool
  mutuallyExclusive : Bool
  allLive : Bool
  allFresh : Bool
  allKindMatch : Bool
  nullabilityOk : Bool
  disjointClaims : Bool
  deriving DecidableEq, Repr

/-- Whether a multi-site out slot is admitted as delivering a fresh resource. -/
def slotDeliverable (q : SlotQuery) : Bool :=
  q.sanctioned && q.known && q.identityDerivation && q.nonEmpty &&
    q.mutuallyExclusive && q.allLive && q.allFresh && q.allKindMatch &&
    q.nullabilityOk && q.disjointClaims

theorem slotDeliverable_requires_sanctioned (q : SlotQuery) (h : q.sanctioned = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

theorem slotDeliverable_requires_known (q : SlotQuery) (h : q.known = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

theorem slotDeliverable_requires_mutually_exclusive (q : SlotQuery)
    (h : q.mutuallyExclusive = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

theorem slotDeliverable_requires_all_live (q : SlotQuery) (h : q.allLive = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

theorem slotDeliverable_requires_all_fresh (q : SlotQuery) (h : q.allFresh = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

theorem slotDeliverable_requires_disjoint_claims (q : SlotQuery) (h : q.disjointClaims = false) :
    slotDeliverable q = false := by
  simp [slotDeliverable, h]

end QCore.WidenedOutSlotDelivery
