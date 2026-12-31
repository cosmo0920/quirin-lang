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

import QCore.ReviewHoldStanding
import QCore.RefutedContractWithdrawal

/-!
# Cross-unit refutation of review-held declarations

Card **W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION** (gateway rule 10g & rule 10i as
amended; language specification §L21.2; contract specification §C06.1, §C06.4).

`W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL` (`QCore.ReviewHoldStanding`) keeps
a caller row `Pending` only when its function carries no standing reason in a
second analysis of the same unit with every held declaration in force as
written. However, if a held declaration `f` is defined in another unit (Unit A)
whose body would refute `f` once `f` is in force, Unit A's held-only first pass
did not check `f`'s body against `f`'s withheld contract, so `f` did not enter
the cross-unit refutation table and a caller of `f` in Unit B stayed `Pending`
even though accepting `f` would withdraw `f` (`Unknown`).

This module models the extended first-phase cross-unit refutation table, which
unions each unit's in-force refutations with the refutations discovered by
checking each defining unit's bodies against held declarations in force
(`held_contract_refutations` in `crates/qcore-audit/src/projection.rs` and
`refuted_contracts.rs`, applied via `ResourceContracts::held_refuted_by_body`
when `with_human_holds_in_force` lifts the holds in phase two).

## What is proved

* **Table inclusion** (`mem_crossUnitTable_of_heldRefute`,
  `mem_crossUnitTable_of_inForceRefute`): any declaration refuted by its
  defining unit under the in-force check enters the cross-unit refutation table.
* **Cross-unit withdrawal** (`caller_calling_refuted_held_decl_is_withdrawn_to_unknown`):
  if a held declaration's defining unit refutes it under the in-force check,
  every cross-unit caller whose held verdict is `Pending` is withdrawn to
  `Unknown` (never left `Pending`, never `Safe`, never `Unsafe`).
* **Non-refuted preservation** (`caller_of_unrefuted_held_decl_stays_pending`):
  if no defining unit refutes any held declaration the caller invokes and the
  caller has no standing source reason, the caller stays `Pending`.
* **No upgrade to `Safe`** (`cross_unit_refutation_never_upgrades_to_safe`,
  `held_caller_never_published_safe`, `withdrawal_never_upgrades_non_safe_to_safe`):
  cross-unit refutation is monotone in the refusing direction and never
  upgrades any non-`Safe` verdict to `Safe`.
* **Empty-table identity** (`empty_table_preserves_caller_verdict`): when no
  unit refutes any declaration, the published verdict reduces to the single-unit
  review-standing verdict.
* **Non-vacuity** (`two_unit_refuted_held_declaration_withdraws_caller`,
  `two_unit_conforming_held_declaration_keeps_caller_pending`).
-/

namespace QCore.ReviewHoldCrossUnitRefutation

open QCore.ReasonCategory
open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V
open QCore.ReviewHoldStanding
open QCore.RefutedContractWithdrawal

/-- The first-phase cross-unit refutation table over `units`: the union of
every unit's in-force refutations and held-declaration body refutations. -/
def crossUnitTable {U : Type} (inForceRefutes heldRefutes : U → List Nat)
    (units : List U) : List Nat :=
  units.flatMap (fun u => inForceRefutes u ++ heldRefutes u)

theorem mem_crossUnitTable_of_heldRefute {U : Type}
    (inForceRefutes heldRefutes : U → List Nat) {units : List U} {u : U} {f : Nat}
    (hu : u ∈ units) (hf : f ∈ heldRefutes u) :
    f ∈ crossUnitTable inForceRefutes heldRefutes units := by
  unfold crossUnitTable
  rw [List.mem_flatMap]
  exact ⟨u, hu, List.mem_append_right _ hf⟩

theorem mem_crossUnitTable_of_inForceRefute {U : Type}
    (inForceRefutes heldRefutes : U → List Nat) {units : List U} {u : U} {f : Nat}
    (hu : u ∈ units) (hf : f ∈ inForceRefutes u) :
    f ∈ crossUnitTable inForceRefutes heldRefutes units := by
  unfold crossUnitTable
  rw [List.mem_flatMap]
  exact ⟨u, hu, List.mem_append_left _ hf⟩

/-- A caller function analysed under the held pass (`held`) and the second pass
with human holds in force (`resolvedItems`), evaluated under a cross-unit
refutation table `R`. -/
structure Caller where
  held : List Link
  resolvedItems : List Item

namespace Caller

/-- The caller's first-pass (held) verdict. -/
def heldVerdict (c : Caller) : V :=
  fold (c.held.map Link.value)

/-- The caller's second-pass (in-force) verdict under cross-unit refutation
table `R`. -/
def resolvedVerdict (R : List Nat) (c : Caller) : V :=
  verdict R c.resolvedItems

/-- The published verdict of `c` under cross-unit refutation table `R`:
`ReviewHoldStanding.publish` applied to `c.heldVerdict` and
`c.resolvedVerdict R`. -/
def published (R : List Nat) (c : Caller) : V :=
  publish c.heldVerdict (c.resolvedVerdict R)

private theorem verdict_rank_ge_two_of_refuted_call {R : List Nat} {items : List Item}
    {f : Nat} {applied : V} (hcall : Item.call f applied ∈ items) (href : f ∈ R) :
    2 ≤ (verdict R items).rank := by
  have hmem : Item.value R (Item.call f applied) ∈ items.map (Item.value R) :=
    List.mem_map_of_mem (f := Item.value R) hcall
  have hle : (Item.value R (Item.call f applied)).rank ≤ (verdict R items).rank :=
    every_link_is_below_the_fold hmem
  have hval : Item.value R (Item.call f applied) = .unknown := by
    simp [Item.value, href, a_held_call_is_unknown]
  rw [hval] at hle
  exact hle

/-- Core withdrawal theorem: if a caller's held verdict is `Pending`, it calls
a held declaration `f`, and some defining unit `u ∈ units` refutes `f` under
the in-force check, then the caller is withdrawn from `Pending` to `Unknown`. -/
theorem caller_calling_refuted_held_decl_is_withdrawn_to_unknown {U : Type}
    (inForceRefutes heldRefutes : U → List Nat) {units : List U} {u : U} {f : Nat}
    {applied : V} (c : Caller)
    (hpending : c.heldVerdict = .pending)
    (hcall : Item.call f applied ∈ c.resolvedItems)
    (hu : u ∈ units)
    (href : f ∈ heldRefutes u) :
    c.published (crossUnitTable inForceRefutes heldRefutes units) = .unknown := by
  have hmem : f ∈ crossUnitTable inForceRefutes heldRefutes units :=
    mem_crossUnitTable_of_heldRefute inForceRefutes heldRefutes hu href
  have hrank : 2 ≤ (c.resolvedVerdict (crossUnitTable inForceRefutes heldRefutes units)).rank :=
    verdict_rank_ge_two_of_refuted_call hcall hmem
  unfold published publish
  rw [hpending]
  simp only [ite_true]
  cases hv : c.resolvedVerdict (crossUnitTable inForceRefutes heldRefutes units) with
  | safe => rw [hv] at hrank; simp [V.rank] at hrank
  | pending => rw [hv] at hrank; simp [V.rank] at hrank
  | unknown => decide
  | provisionalUnsafe => decide

private theorem verdict_rank_le_one_of_unrefuted (R : List Nat) (items : List Item)
    (hcalls : ∀ f applied, Item.call f applied ∈ items →
      f ∉ R ∧ (applied = .safe ∨ applied = .pending))
    (hothers : ∀ v, Item.other v ∈ items → v = .safe ∨ v = .pending) :
    (verdict R items).rank ≤ 1 := by
  unfold verdict
  induction items with
  | nil => simp [fold, V.rank]
  | cons x xs ih =>
    have hhead : (Item.value R x).rank ≤ 1 := by
      cases x with
      | call f applied =>
        obtain ⟨hnot, hlow⟩ := hcalls f applied (List.mem_cons.mpr (Or.inl rfl))
        simp only [Item.value, hnot, ite_false]
        rcases hlow with rfl | rfl <;> decide
      | other v =>
        have hlow := hothers v (List.mem_cons.mpr (Or.inl rfl))
        simp only [Item.value]
        rcases hlow with rfl | rfl <;> decide
    have htail : (fold (xs.map (Item.value R))).rank ≤ 1 :=
      ih
        (fun f a hm => hcalls f a (List.mem_cons.mpr (Or.inr hm)))
        (fun v hm => hothers v (List.mem_cons.mpr (Or.inr hm)))
    simp only [List.map_cons, fold]
    rw [join_rank]
    exact Nat.max_le.mpr ⟨hhead, htail⟩

/-- Preservation theorem: if a caller's held verdict is `Pending`, no
declaration it calls is refuted in `R`, and it has no standing source reason
above `Pending`, then it stays `Pending`. -/
theorem caller_of_unrefuted_held_decl_stays_pending (R : List Nat) (c : Caller)
    (hpending : c.heldVerdict = .pending)
    (hcalls : ∀ f applied, Item.call f applied ∈ c.resolvedItems →
      f ∉ R ∧ (applied = .safe ∨ applied = .pending))
    (hothers : ∀ v, Item.other v ∈ c.resolvedItems → v = .safe ∨ v = .pending) :
    c.published R = .pending := by
  have hle : (c.resolvedVerdict R).rank ≤ 1 :=
    verdict_rank_le_one_of_unrefuted R c.resolvedItems hcalls hothers
  unfold published publish
  rw [hpending]
  simp only [ite_true]
  cases hv : c.resolvedVerdict R with
  | safe => decide
  | pending => decide
  | unknown => rw [hv] at hle; simp [V.rank] at hle
  | provisionalUnsafe => rw [hv] at hle; simp [V.rank] at hle

/-- A caller with a non-`Safe` held verdict is never published `Safe` under any
cross-unit refutation table. -/
theorem held_caller_never_published_safe (R : List Nat) (c : Caller)
    (hnonSafe : c.heldVerdict ≠ .safe) :
    c.published R ≠ .safe := by
  unfold published publish
  split
  · rename_i hpend
    cases c.resolvedVerdict R <;> decide
  · exact hnonSafe

/-- Helper: enlarging the refutation table never lowers a single item's capped
value. -/
private theorem cap_item_value_monotone {R₁ R₂ : List Nat}
    (hsub : ∀ x ∈ R₁, x ∈ R₂) (item : Item) :
    (cap (Item.value R₁ item)).rank ≤ (cap (Item.value R₂ item)).rank := by
  cases item with
  | other v => exact Nat.le_refl _
  | call f applied =>
    by_cases h1 : f ∈ R₁
    · have h2 : f ∈ R₂ := hsub f h1
      simp [Item.value, h1, h2]
    · by_cases h2 : f ∈ R₂
      · simp only [Item.value, h1, h2, ite_false, ite_true, a_held_call_is_unknown, cap]
        exact cap_rank_le applied
      · simp [Item.value, h1, h2]

private theorem cap_verdict_monotone {R₁ R₂ : List Nat}
    (hsub : ∀ x ∈ R₁, x ∈ R₂) (items : List Item) :
    (cap (verdict R₁ items)).rank ≤ (cap (verdict R₂ items)).rank := by
  unfold verdict
  induction items with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.map_cons, fold, cap_join]
    rw [join_rank, join_rank]
    exact Nat.max_le.mpr
      ⟨Nat.le_trans (cap_item_value_monotone hsub x) (Nat.le_max_left _ _),
       Nat.le_trans ih (Nat.le_max_right _ _)⟩

/-- Enlarging the cross-unit refutation table never lowers the published
verdict. -/
theorem cross_unit_refutation_is_monotone_in_table {R₁ R₂ : List Nat}
    (hsub : ∀ x ∈ R₁, x ∈ R₂) (c : Caller) :
    (c.published R₁).rank ≤ (c.published R₂).rank := by
  unfold published publish
  split
  · rw [join_rank, join_rank]
    exact Nat.max_le.mpr
      ⟨Nat.le_max_left _ _,
       Nat.le_trans (cap_verdict_monotone hsub c.resolvedItems) (Nat.le_max_right _ _)⟩
  · exact Nat.le_refl _

/-- Cross-unit refutation never upgrades any non-`Safe` verdict to `Safe`: if
the caller is non-`Safe` under `R₁` and `R₁ ⊆ R₂`, it remains non-`Safe` under
`R₂`. -/
theorem cross_unit_refutation_never_upgrades_to_safe {R₁ R₂ : List Nat}
    (hsub : ∀ x ∈ R₁, x ∈ R₂) (c : Caller) (hnonSafe : c.published R₁ ≠ .safe) :
    c.published R₂ ≠ .safe := by
  intro hsafe
  have hle := cross_unit_refutation_is_monotone_in_table hsub c
  rw [hsafe] at hle
  cases hv : c.published R₁ with
  | safe => exact hnonSafe hv
  | pending => rw [hv] at hle; simp [V.rank] at hle
  | unknown => rw [hv] at hle; simp [V.rank] at hle
  | provisionalUnsafe => rw [hv] at hle; simp [V.rank] at hle

/-- In particular, adding held-declaration refutations to an existing in-force
refutation table never upgrades any non-`Safe` verdict to `Safe`. -/
theorem withdrawal_never_upgrades_non_safe_to_safe {U : Type}
    (inForceRefutes heldRefutes : U → List Nat) (units : List U) (c : Caller)
    (hnonSafe : c.published (crossUnitTable inForceRefutes (fun _ => []) units) ≠ .safe) :
    c.published (crossUnitTable inForceRefutes heldRefutes units) ≠ .safe := by
  apply cross_unit_refutation_never_upgrades_to_safe _ c hnonSafe
  intro x hx
  unfold crossUnitTable at hx ⊢
  rw [List.mem_flatMap] at hx ⊢
  obtain ⟨u, hu, hxu⟩ := hx
  simp only [List.append_nil] at hxu
  exact ⟨u, hu, List.mem_append_left _ hxu⟩

/-- Cross-unit refutation never lowers the held verdict. -/
theorem never_lowers_held_verdict (R : List Nat) (c : Caller) :
    c.heldVerdict.rank ≤ (c.published R).rank :=
  publish_never_lowers _ _

/-- Cross-unit refutation never publishes `Unsafe` unless the held analysis
itself already published `Unsafe`. -/
theorem never_publishes_unsafe_from_refutation (R : List Nat) (c : Caller)
    (hunsafe : c.published R = .provisionalUnsafe) :
    c.heldVerdict = .provisionalUnsafe :=
  the_second_analysis_never_publishes_unsafe hunsafe

/-- When the cross-unit refutation table is empty, the published verdict is
identical to the single-unit review-standing verdict under the empty table. -/
theorem empty_table_preserves_caller_verdict (c : Caller) :
    c.published [] = publish c.heldVerdict (verdict [] c.resolvedItems) :=
  rfl

/-! ## Non-vacuity examples -/

/-- Two-unit non-vacuity: Unit A (0) defines held declaration `f = 1` whose
body refutes `f`; Unit B (1) calls `f = 1` with no other reason. Unit B's
caller is withdrawn from `Pending` to `Unknown`. -/
theorem two_unit_refuted_held_declaration_withdraws_caller :
    let inForce : Nat → List Nat := fun _ => []
    let held : Nat → List Nat := fun u => if u = 0 then [1] else []
    let units : List Nat := [0, 1]
    let callerB : Caller := ⟨[Link.held .awaitingHumanReview], [Item.call 1 .safe]⟩
    callerB.heldVerdict = .pending ∧
      callerB.published (crossUnitTable inForce held units) = .unknown := by
  decide

/-- Two-unit non-vacuity: Unit A (0) defines held declaration `f = 1` whose
body conforms to `f` (no refutation); Unit B (1) calls `f = 1` with no other
reason. Unit B's caller stays `Pending`. -/
theorem two_unit_conforming_held_declaration_keeps_caller_pending :
    let inForce : Nat → List Nat := fun _ => []
    let held : Nat → List Nat := fun _ => []
    let units : List Nat := [0, 1]
    let callerB : Caller := ⟨[Link.held .awaitingHumanReview], [Item.call 1 .safe]⟩
    callerB.heldVerdict = .pending ∧
      callerB.published (crossUnitTable inForce held units) = .pending := by
  decide

end Caller

end QCore.ReviewHoldCrossUnitRefutation
