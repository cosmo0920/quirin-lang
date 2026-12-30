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

import QCore.VerdictSemigroup
import QCore.DeclaredModeAgreement

/-!
# A declared contract its own body refutes serves no caller

Card **W45-REFUTED-CONTRACT-WITHDRAWAL** (contract spec §C06.4, gateway
constraint 10g). A declared contract of a function whose body an audit
analyses is checked against that body; when the body refutes it (a refuted
counted-user clause of its own row, or a contradicted custody duty) every call
that would apply it is **held**: rewritten to an undeclared name whose refusal
carries the reason key `contract-refuted-by-body`, of category
`stale-evidence`. The refutation is found only where the defining unit is
analysed, so an audit runs in two phases: a first pass computes a table (the
union of every unit's refutations) and a second applies it to every unit.

The model abstracts one caller as a chain of items: a call to a declared
callee, with the value the call contributes when its declaration is applied,
or any other link. `verdict R items` folds the chain under the refuted set `R`
(`QCore.VerdictSemigroup.fold`). Units are abstract; `refutes u` is what the
first pass finds in unit `u`, and `analyse T u` is the second pass under table
`T`.

## What is proved

* **The held value** (`a_held_call_is_unknown`): a held call is `Unknown`,
  never `Pending` — `stale-evidence` is not a human-resolvable category.
* **A caller's verdict never rests on a refuted specification**
  (`never_rests_on_a_refuted_specification`,
  `the_verdict_ignores_what_a_refuted_contract_claims`): with a call to a
  refuted callee the verdict is neither `Safe` nor `Pending`, and it does not
  depend on what the refuted declaration would have contributed.
* **Withdrawal is monotone: it never raises a verdict towards `Safe`**
  (`withdrawal_never_certifies`): withdrawing more can only take a caller out
  of `Safe` or `Pending`, never into it; a caller left `Safe` or `Pending`
  under the larger set has the same verdict under the smaller.
* **Established and external contracts still serve**
  (`an_unrefuted_contract_still_serves`, `an_external_contract_is_never_in_the_table`).
* **Pinned together with refuted** (`pinned_pending_refuted_unknown_join_unknown`):
  a pin mismatch is `Pending`, a refutation `Unknown`, and their join `Unknown`.
* **The published phase is settled, or the run is refused** (card FQ-47;
  `publication_settled_iff`, `a_refutation_outside_the_table_refuses`,
  `a_settled_publication_holds_every_published_refutation`,
  `a_phase_refuting_less_is_settled`): a route publishes a phase only when
  every refutation its rows record is in the table it applied, so no published
  refutation serves a caller; otherwise it refuses the run.
* **Mode-refinement parity with the in-unit gate** (card
  **REFUTATION-MODE-REFINEMENT**; `modeRefuted_iff_withdrawal`,
  `every_mode_withdrawal_enters_the_refutation_table`,
  `mode_refutation_refines_duty_refutation`,
  `a_non_nullability_refinement_is_mode_refuted`,
  `a_nullability_only_refinement_is_not_mode_refuted`,
  `an_unchecked_declaration_is_not_mode_refuted`): any non-nullability mode
  withdrawal (`QCore.DeclaredModeAgreement.withdrawal`) in a defining unit is
  filed in the cross-unit refutation table, holding callers in every other
  unit, while nullability-only refinements and unchecked declarations stay
  unrefuted.
* **Non-vacuity** (`a_borrowed_over_owned_refinement_is_refuted_cross_unit`,
  `a_nullability_only_refinement_stays_unrefuted_and_serves`,
  `a_derived_nullability_only_refinement_stays_unrefuted`).

## What this is not

That the gateway finds exactly the refutations the rows record, holds exactly
the call sites of the table's names outside their own bodies, and that the
second pass reads the table only by membership are Rust boundaries; that the
route computes `publication` on every completed published phase is the Rust
binding `refuted_contracts::settled`, whose tests mirror the non-vacuity rows.
All are pinned by
`crates/qcore-c-gateway/tests/refuted_contract_withdrawal.rs` and
`crates/qcore-audit/src/refuted_contracts.rs`'s tests (trust boundary 28).
-/

namespace QCore.RefutedContractWithdrawal

open QCore.VerdictSemigroup
open QCore.ReasonCategory

/-- One link of a caller's chain. -/
inductive Item where
  /-- A call to the declared callee `f`, contributing `applied` when its
  declaration is applied. -/
  | call (f : Nat) (applied : V)
  /-- Any other link. -/
  | other (v : V)
  deriving DecidableEq, Repr

/-- The value of a held call: a call held for a refuted declaration. -/
def held : V := (Link.held .staleEvidence).value

/-- The value one item contributes under the refuted set `R`. -/
def Item.value (R : List Nat) : Item → V
  | .call f v => if f ∈ R then held else v
  | .other v => v

/-- A caller's verdict under the refuted set `R`. -/
def verdict (R : List Nat) (items : List Item) : V :=
  fold (items.map (Item.value R))

/-- The held value is `Unknown`. -/
theorem a_held_call_is_unknown : held = .unknown := by
  decide

/-- The held value is never `Pending`: a refutation is the tool's decision,
not a named human act. -/
theorem a_held_call_is_never_pending : held ≠ .pending := by
  decide

/-- With a call to a refuted callee, a caller is neither `Safe` nor
`Pending`. -/
theorem never_rests_on_a_refuted_specification (R : List Nat) (items : List Item)
    (f : Nat) (v : V) (member : Item.call f v ∈ items) (refuted : f ∈ R) :
    2 ≤ (verdict R items).rank := by
  have link : Item.value R (.call f v) ∈ items.map (Item.value R) :=
    List.mem_map_of_mem member
  have below := every_link_is_below_the_fold link
  simp only [Item.value, refuted, ite_true, a_held_call_is_unknown] at below
  exact below

/-- What a refuted declaration would contribute never reaches the verdict. -/
theorem the_verdict_ignores_what_a_refuted_contract_claims (R : List Nat) (f : Nat)
    (refuted : f ∈ R) (v w : V) : Item.value R (.call f v) = Item.value R (.call f w) := by
  simp [Item.value, refuted]

/-- An unrefuted contract is applied exactly as declared. -/
theorem an_unrefuted_contract_still_serves (R : List Nat) (f : Nat) (v : V)
    (standing : f ∉ R) : Item.value R (.call f v) = v := by
  simp [Item.value, standing]

/-- Withdrawal never raises a verdict towards `Safe`: an item's value under a
larger refuted set is either its value under the smaller one or the held
value. -/
theorem item_value_under_more (R R' : List Nat) (sub : ∀ f ∈ R, f ∈ R') (i : Item) :
    Item.value R' i = Item.value R i ∨ Item.value R' i = held := by
  cases i with
  | other v => exact Or.inl rfl
  | call f v =>
    by_cases h' : f ∈ R'
    · exact Or.inr (by simp [Item.value, h'])
    · have h : f ∉ R := fun h => h' (sub f h)
      exact Or.inl (by simp [Item.value, h, h'])

/-- Withdrawal never certifies: a caller `Safe` or `Pending` under a larger
refuted set has exactly that verdict under the smaller one. -/
theorem withdrawal_never_certifies (R R' : List Nat) (sub : ∀ f ∈ R, f ∈ R')
    (items : List Item) (low : (verdict R' items).rank ≤ 1) :
    verdict R items = verdict R' items := by
  have values : ∀ i ∈ items, Item.value R i = Item.value R' i := by
    intro i member
    rcases item_value_under_more R R' sub i with same | isHeld
    · exact same.symm
    · exfalso
      have link : Item.value R' i ∈ items.map (Item.value R') := List.mem_map_of_mem member
      have below : (Item.value R' i).rank ≤ (verdict R' items).rank :=
        every_link_is_below_the_fold link
      rw [isHeld, a_held_call_is_unknown] at below
      have two : V.unknown.rank = 2 := rfl
      omega
  unfold verdict
  congr 1
  exact List.map_congr_left values

/-- A pin mismatch is `Pending`, a refutation `Unknown`, and their join is
`Unknown`. -/
theorem pinned_pending_refuted_unknown_join_unknown :
    (Link.held .contractPinMismatch).value = .pending ∧ held = .unknown ∧
      V.join (Link.held .contractPinMismatch).value held = .unknown := by
  decide

/-! ## The table and the two phases -/

variable {U R : Type}

/-- The first phase's table: every unit's refutations. -/
def table (refutes : U → List Nat) (units : List U) : List Nat :=
  (units.map refutes).flatten

/-- The whole run: every unit analysed under the whole run's table. -/
def whole (refutes : U → List Nat) (analyse : List Nat → U → R) (units : List U) : List R :=
  units.map (analyse (table refutes units))

/-- Two phases over groups of units: each group's table, their union, then
each group analysed under the union. -/
def grouped (refutes : U → List Nat) (analyse : List Nat → U → R) (groups : List (List U)) :
    List (List R) :=
  let applied := (groups.map (table refutes)).flatten
  groups.map (fun group => group.map (analyse applied))

/-- The table of the groups' tables is the table of the whole run. -/
theorem the_union_of_group_tables_is_the_whole_table (refutes : U → List Nat)
    (groups : List (List U)) :
    (groups.map (table refutes)).flatten = table refutes groups.flatten := by
  unfold table
  induction groups with
  | nil => simp
  | cons group groups ih => simp [List.flatten_cons, List.map_append, ih]

/-- A grouped two-phase run, concatenated, is the whole run. -/
theorem two_phases_over_groups_equal_the_whole_run (refutes : U → List Nat)
    (analyse : List Nat → U → R) (groups : List (List U)) :
    (grouped refutes analyse groups).flatten = whole refutes analyse groups.flatten := by
  unfold grouped whole
  rw [the_union_of_group_tables_is_the_whole_table]
  induction groups with
  | nil => simp
  | cons group groups ih => simp [List.flatten_cons, List.map_append]

/-- A refutation is in the table exactly when some unit found it, whatever the
order of the units. -/
theorem mem_table_iff (refutes : U → List Nat) (units : List U) (f : Nat) :
    f ∈ table refutes units ↔ ∃ u ∈ units, f ∈ refutes u := by
  unfold table
  simp only [List.mem_flatten, List.mem_map]
  constructor
  · rintro ⟨l, ⟨u, member, rfl⟩, found⟩; exact ⟨u, member, found⟩
  · rintro ⟨u, member, found⟩; exact ⟨refutes u, ⟨u, member, rfl⟩, found⟩

/-- The table is independent of the order units are analysed or folded in:
under the premise that the second pass reads its table only by membership,
two orders of the same units give the same result for every unit. -/
theorem the_table_is_independent_of_unit_order (refutes : U → List Nat)
    (analyse : List Nat → U → R)
    (byMembership : ∀ T T' u, (∀ f, f ∈ T ↔ f ∈ T') → analyse T u = analyse T' u)
    (units units' : List U) (same : ∀ u, u ∈ units ↔ u ∈ units') (u : U) :
    analyse (table refutes units) u = analyse (table refutes units') u := by
  apply byMembership
  intro f
  rw [mem_table_iff, mem_table_iff]
  constructor
  · rintro ⟨v, member, found⟩; exact ⟨v, (same v).mp member, found⟩
  · rintro ⟨v, member, found⟩; exact ⟨v, (same v).mpr member, found⟩

/-- Externals are unaffected: a unit refutes only what it defines, so a name
no unit defines is never in the table, and its calls keep their declared
value. -/
theorem an_external_contract_is_never_in_the_table (refutes : U → List Nat)
    (defines : U → Nat → Prop) (onlyDefined : ∀ u f, f ∈ refutes u → defines u f)
    (units : List U) (f : Nat) (external : ∀ u ∈ units, ¬ defines u f) :
    f ∉ table refutes units := by
  rw [mem_table_iff]
  rintro ⟨u, member, found⟩
  exact external u member (onlyDefined u f found)

/-! ## The published phase is settled, or the run is refused

Card **FQ-47** (`REFUTED-TABLE-FIXPOINT-UNCHECKED`). The published phase holds
the calls of the table it *applied*, but its rows carry refutations of their
own. A declaration they refute outside the applied table was still serving its
callers in that phase. The route therefore publishes the phase only when every
published refutation is in the applied table (`publication`), and refuses the
run otherwise; the premise that a held call never creates a refutation is
checked, not assumed. -/

/-- What a route does with a completed published phase. -/
inductive Publication where
  /-- Every published refutation is in the applied table: publish. -/
  | settled
  /-- Some published refutation is outside the applied table: refuse. -/
  | refused
  deriving DecidableEq, Repr

/-- The route's decision on a published phase that applied `applied` and
whose rows refute `published` (Rust: `refuted_contracts::settled`). -/
def publication (applied published : List Nat) : Publication :=
  if published.all (fun f => f ∈ applied) then .settled else .refused

/-- A phase is published exactly when its refutations are a subset of the
table it applied. -/
theorem publication_settled_iff (applied published : List Nat) :
    publication applied published = .settled ↔ ∀ f ∈ published, f ∈ applied := by
  unfold publication
  by_cases h : published.all (fun f => f ∈ applied) = true
  · simp only [h, ite_true, true_iff]
    intro f member
    have := List.all_eq_true.mp h f member
    simpa using this
  · simp only [h, Bool.false_eq_true, ite_false, reduceCtorEq, false_iff]
    intro all
    apply h
    exact List.all_eq_true.mpr (fun f member => by simpa using all f member)

/-- Fail-closed: a refutation published outside the applied table refuses the
run. -/
theorem a_refutation_outside_the_table_refuses (applied published : List Nat) (f : Nat)
    (found : f ∈ published) (outside : f ∉ applied) :
    publication applied published = .refused := by
  cases h : publication applied published with
  | refused => rfl
  | settled => exact absurd ((publication_settled_iff applied published).mp h f found) outside

/-- A settled publication never rests on a declaration it refutes: a caller
with a call to any declaration the published rows refute is neither `Safe`
nor `Pending` under the applied table. -/
theorem a_settled_publication_holds_every_published_refutation
    (applied published : List Nat) (settled : publication applied published = .settled)
    (items : List Item) (f : Nat) (v : V) (found : f ∈ published)
    (member : Item.call f v ∈ items) :
    2 ≤ (verdict applied items).rank :=
  never_rests_on_a_refuted_specification applied items f v member
    ((publication_settled_iff applied published).mp settled f found)

/-- Refuting less than the table is settled: a held call may make a
refutation undecided, which only holds more callers. -/
theorem a_phase_refuting_less_is_settled (applied published : List Nat)
    (sub : ∀ f ∈ published, f ∈ applied) : publication applied published = .settled :=
  (publication_settled_iff applied published).mpr sub

/-! ## Non-vacuity -/

/-- Why the check exists: a declaration refuted only in the published phase,
outside the table it applied, would have served its caller as `Safe`; the
route refuses that phase, and accepts the same phase once the table holds it.
-/
theorem an_unsettled_phase_would_have_certified_its_caller :
    verdict [] [.call 7 .safe, .other .safe] = .safe ∧
      publication [] [7] = .refused ∧ publication [8] [8, 7] = .refused ∧
      publication [7] [7] = .settled ∧ publication [7, 8] [] = .settled := by
  decide

/-- A caller certified through a contract its body refutes is `Unknown` once
the contract is withdrawn, and the same caller is `Safe` when it is not. -/
theorem a_refuted_caller_moves_from_safe_to_unknown :
    verdict [] [.call 7 .safe, .other .safe] = .safe ∧
      verdict [7] [.call 7 .safe, .other .safe] = .unknown := by
  decide

/-- A caller with an independent violation stays provisional `Unsafe`. -/
theorem an_independent_violation_stays :
    verdict [7] [.call 7 .safe, .other .provisionalUnsafe] = .provisionalUnsafe := by
  decide

/-! ## Mode-refinement parity with the in-unit gate

Card **REFUTATION-MODE-REFINEMENT**. Card FQ-56 extended the in-unit mode gate
(`QCore.DeclaredModeAgreement.withdrawal`) to withdraw on any non-nullability
mode refinement (`mode-refinement-contradiction`), while keeping nullability-only
refinements admitted and comparing a declared `derived` result over an ordinary
`absent` result against the validated derived-result route (`compared`). The
cross-unit refutation table (`legacy_refuted_contract::refutations_against`) now
files the same `mode_withdrawal` decision (`modeRefuted`), so every declaration
withdrawn by the mode gate in its defining unit is also held in every other
translation unit. -/

/-- Whether a defining unit's mode gate files `f` into the cross-unit
refutation table (Rust: `legacy_refuted_contract::refutations_against` reading
`declared_modes::mode_withdrawal` over `compared_summary`). -/
def modeRefuted (e : DeclaredModeAgreement.Environment) (f : Nat) : Bool :=
  (DeclaredModeAgreement.withdrawal e f).isSome

/-- The pre-card duty-only refutation predicate, kept to state monotonicity. -/
def dutyOnlyRefuted (e : DeclaredModeAgreement.Environment) (f : Nat) : Bool :=
  match e.contracts f, e.derived f with
  | some d, some s => (DeclaredModeAgreement.contradiction d s).isSome
  | _, _ => false

/-- Exact parity: the cross-unit mode-refutation predicate agrees with the
in-unit mode gate (`DeclaredModeAgreement.withdrawal`). -/
theorem modeRefuted_iff_withdrawal (e : DeclaredModeAgreement.Environment) (f : Nat) :
    modeRefuted e f = true ↔ (DeclaredModeAgreement.withdrawal e f).isSome = true := by
  rfl

/-- Monotonicity over the pre-card duty-only table: every duty contradiction
is still filed as a mode refutation, whatever the derived-result alternative. -/
theorem mode_refutation_refines_duty_refutation (e : DeclaredModeAgreement.Environment) (f : Nat)
    (h : dutyOnlyRefuted e f = true) : modeRefuted e f = true := by
  unfold dutyOnlyRefuted at h
  unfold modeRefuted DeclaredModeAgreement.withdrawal
  cases hc : e.contracts f with
  | none => simp [hc] at h
  | some d =>
    cases hd : e.derived f with
    | none => simp [hc, hd] at h
    | some s =>
      simp only [hc, hd] at h ⊢
      cases hcontra : DeclaredModeAgreement.contradiction d s with
      | none => simp [hcontra] at h
      | some r =>
        rw [DeclaredModeAgreement.decision_compared_of_contradiction hcontra]
        rfl

/-- Any mode withdrawal in a defining unit enters the cross-unit refutation
table, so every caller in every unit is neither `Safe` nor `Pending`. -/
theorem every_mode_withdrawal_enters_the_refutation_table
    (env : U → DeclaredModeAgreement.Environment) (refutes : U → List Nat)
    (filesMode : ∀ u f, modeRefuted (env u) f = true → f ∈ refutes u)
    (units : List U) (u : U) (inUnits : u ∈ units)
    (f : Nat) (r : DeclaredModeAgreement.Refusal)
    (withdrawn : DeclaredModeAgreement.withdrawal (env u) f = some r)
    (items : List Item) (v : V) (calls : Item.call f v ∈ items) :
    f ∈ table refutes units ∧ 2 ≤ (verdict (table refutes units) items).rank := by
  have hmode : modeRefuted (env u) f = true := by
    simp [modeRefuted, withdrawn]
  have inTable : f ∈ table refutes units :=
    (mem_table_iff refutes units f).mpr ⟨u, inUnits, filesMode u f hmode⟩
  exact ⟨inTable, never_rests_on_a_refuted_specification (table refutes units) items f v calls inTable⟩

/-- A non-nullability parameter refinement in a defining unit is always filed
in the cross-unit refutation table, regardless of the derived-result
alternative. -/
theorem a_non_nullability_refinement_is_mode_refuted
    (e : DeclaredModeAgreement.Environment) (f : Nat)
    (d s : DeclaredModeAgreement.Contract)
    (hc : e.contracts f = some d) (hd : e.derived f = some s)
    (hlen : d.parameters.length = s.parameters.length)
    (hdiff : d.parameters.map DeclaredModeAgreement.eraseParameter ≠
             s.parameters.map DeclaredModeAgreement.eraseParameter) :
    modeRefuted e f = true := by
  unfold modeRefuted DeclaredModeAgreement.withdrawal
  simp only [hc, hd]
  have hne := DeclaredModeAgreement.a_parameter_refinement_still_withdraws d s (e.alternative f) hlen hdiff
  cases hdec : DeclaredModeAgreement.decision d (DeclaredModeAgreement.compared d s (e.alternative f)) with
  | none => exact absurd hdec hne
  | some _ => rfl

/-- A nullability-only refinement (whether ordinary, like `rd_kafka_mem_free`,
or on the narrowed `derived`-over-`absent` arm) is never filed as a mode
refutation. -/
theorem a_nullability_only_refinement_is_not_mode_refuted
    (e : DeclaredModeAgreement.Environment) (f : Nat)
    (d s : DeclaredModeAgreement.Contract)
    (hc : e.contracts f = some d) (hd : e.derived f = some s)
    (hpar : d.parameters.map DeclaredModeAgreement.eraseParameter =
            (DeclaredModeAgreement.compared d s (e.alternative f)).parameters.map
              DeclaredModeAgreement.eraseParameter)
    (hres : DeclaredModeAgreement.eraseResult d.result =
            DeclaredModeAgreement.eraseResult
              (DeclaredModeAgreement.compared d s (e.alternative f)).result) :
    modeRefuted e f = false := by
  unfold modeRefuted DeclaredModeAgreement.withdrawal
  simp only [hc, hd]
  rw [DeclaredModeAgreement.a_nullability_only_difference_never_withdraws
        d (DeclaredModeAgreement.compared d s (e.alternative f)) hpar hres]
  rfl

/-- An unchecked declaration (no defining body or no validated summary) or an
undeclared function is never mode-refuted. -/
theorem an_unchecked_declaration_is_not_mode_refuted
    (e : DeclaredModeAgreement.Environment) (f : Nat)
    (h : e.contracts f = none ∨ e.derived f = none) :
    modeRefuted e f = false := by
  unfold modeRefuted DeclaredModeAgreement.withdrawal
  rcases h with hc | hd
  · simp [hc]
  · cases e.contracts f <;> simp [hd]

/-- Non-vacuity (the FQ-56 census shape: `cio_chunk_unlock`,
`flb_oauth2_invalidate_token`, declared `borrowed`, derived `owned false`):
the old duty-only predicate missed it, `modeRefuted` files it, and its
cross-unit caller moves from `Safe` to `Unknown`. -/
theorem a_borrowed_over_owned_refinement_is_refuted_cross_unit :
    let e : DeclaredModeAgreement.Environment :=
      { contracts := fun _ => some ⟨[.borrowed], .absent⟩,
        derived := fun _ => some ⟨[.owned false], .absent⟩ }
    dutyOnlyRefuted e 7 = false ∧
      modeRefuted e 7 = true ∧
      verdict [] [.call 7 .safe, .other .safe] = .safe ∧
      verdict [7] [.call 7 .safe, .other .safe] = .unknown := by
  decide

/-- Non-vacuity (the `rd_kafka_mem_free` / `w_rel` nullability-only shape):
stays unrefuted and its cross-unit caller stays `Safe`. -/
theorem a_nullability_only_refinement_stays_unrefuted_and_serves :
    let e : DeclaredModeAgreement.Environment :=
      { contracts := fun _ => some ⟨[.released true], .absent⟩,
        derived := fun _ => some ⟨[.released false], .absent⟩ }
    modeRefuted e 7 = false ∧
      verdict [] [.call 7 .safe, .other .safe] = .safe := by
  decide

/-- Non-vacuity (the narrowed `derived`-over-`absent` arm): a nullability-only
difference against the validated derived-result route stays unrefuted, while
the same declaration without a validating route result is mode-refuted. -/
theorem a_derived_nullability_only_refinement_stays_unrefuted :
    let withAlt : DeclaredModeAgreement.Environment :=
      { contracts := fun _ => some ⟨[.borrowed], .derived 0 2 true false⟩,
        derived := fun _ => some ⟨[.borrowed], .absent⟩,
        alternative := fun _ => some (.derived 0 2 false false) }
    let withoutAlt : DeclaredModeAgreement.Environment :=
      { contracts := fun _ => some ⟨[.borrowed], .derived 0 2 true false⟩,
        derived := fun _ => some ⟨[.borrowed], .absent⟩,
        alternative := fun _ => none }
    modeRefuted withAlt 7 = false ∧ modeRefuted withoutAlt 7 = true := by
  decide

end QCore.RefutedContractWithdrawal
