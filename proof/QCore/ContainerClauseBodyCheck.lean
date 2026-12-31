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
import QCore.RefutedContractWithdrawal

/-!
# Per-path body check for declared container clauses

Card **W45-CONTAINER-CLAUSE-BODY-CHECK** (contract spec §C04.8, §C06.4).

Declared container clauses (`resource_published(elem, container)` and
`resource_unpublished(elem)`) are checked per normal exit path against the
defining C function body (`crates/qcore-c-gateway/src/container_body_check.rs`)
and wired into `crates/qcore-audit/src/refuted_contracts.rs` as the third
§C06.4 refutation arm alongside counted-user and custody-duty refutations.

## Three-way soundness proved

* **Verified** (`verified_implies_every_path_satisfied`): `checkPaths outcomes =
  .verified` implies `outcomes` is non-empty and every normal exit path
  satisfied the declared link/unlink obligation.
* **Refuted** (`refuted_implies_reachable_contradiction`,
  `contradicted_path_always_refutes`,
  `refuted_container_clause_withdraws_caller`): `checkPaths outcomes = .refuted`
  iff some reachable normal exit path contradicted the declared clause, in
  which case the declaration enters the §C06.4 refutation table and every
  caller is held `Unknown` (`stale-evidence`), never `Safe` or `Pending`.
* **Undecided** (`empty_paths_fail_closed`, `opaque_path_never_verifies`,
  `opaque_only_is_undecided`, `undecided_neither_verifies_nor_refutes`):
  complex/opaque bodies fail closed — never verified and never falsely refuted.
* **Monotonicity** (`third_arm_monotone_over_existing_two_arms`): adding the
  container-clause refutation arm only ever widens the refutation table over
  the pre-existing counted-user and custody-duty arms.
-/

namespace QCore.ContainerClauseBodyCheck

open QCore.VerdictSemigroup
open QCore.RefutedContractWithdrawal

/-- The declared container clause checked against a defining body. -/
inductive ContainerClause where
  | published
  | unpublished
  deriving DecidableEq, Repr

/-- Per-path exit outcome of checking a defining body against a container
clause (Rust: `container_body_check::PathOutcome`). -/
inductive PathOutcome where
  | satisfied
  | contradicted
  | opaque
  deriving DecidableEq, Repr

/-- Three-way verdict of the container-clause body check
(Rust: `container_body_check::ContainerBodyVerdict`). -/
inductive ContainerBodyVerdict where
  | verified
  | refuted
  | undecided
  deriving DecidableEq, Repr

/-- Combine per-path normal exit outcomes into the three-way verdict
(Rust: `container_body_check::combine_path_outcomes`). -/
def checkPaths (outcomes : List PathOutcome) : ContainerBodyVerdict :=
  if outcomes.isEmpty then
    .undecided
  else if outcomes.any (· == .contradicted) then
    .refuted
  else if outcomes.all (· == .satisfied) then
    .verified
  else
    .undecided

/-- Whether the third §C06.4 refutation arm fires on this verdict. -/
def refutationArmTriggered (v : ContainerBodyVerdict) : Bool :=
  v == .refuted

/-- Combined §C06.4 refutation predicate across all three arms:
counted-user clause, custody duty, and container clause. -/
def thirdArmRefutes (countedUser custodyDuty : Bool) (container : ContainerBodyVerdict) : Bool :=
  countedUser || custodyDuty || refutationArmTriggered container

/-- An empty normal-exit list fails closed to `Undecided`. -/
theorem empty_paths_fail_closed :
    checkPaths [] = .undecided := by
  decide

/-- **Verified soundness**: `Verified` implies at least one normal exit path
and every normal exit path satisfied the declared link/unlink obligation. -/
theorem verified_implies_every_path_satisfied (outcomes : List PathOutcome)
    (h : checkPaths outcomes = .verified) :
    outcomes ≠ [] ∧ ∀ o ∈ outcomes, o = .satisfied := by
  cases outcomes with
  | nil => simp [checkPaths] at h
  | cons x xs =>
    unfold checkPaths at h
    simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte] at h
    by_cases hc : (x :: xs).any (· == .contradicted) = true
    · simp [hc] at h
    · simp only [hc] at h
      by_cases hs : (x :: xs).all (· == .satisfied) = true
      · refine ⟨List.cons_ne_nil x xs, ?_⟩
        intro o ho
        have := List.all_eq_true.mp hs o ho
        simpa using this
      · simp [hs] at h

/-- **Refuted soundness**: `Refuted` implies some reachable normal exit path
contradicted the declared container clause. -/
theorem refuted_implies_reachable_contradiction (outcomes : List PathOutcome)
    (h : checkPaths outcomes = .refuted) :
    ∃ o ∈ outcomes, o = .contradicted := by
  cases outcomes with
  | nil => simp [checkPaths] at h
  | cons x xs =>
    unfold checkPaths at h
    simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte] at h
    by_cases hc : (x :: xs).any (· == .contradicted) = true
    · obtain ⟨o, ho, heq⟩ := List.any_eq_true.mp hc
      exact ⟨o, ho, by simpa using heq⟩
    · simp only [hc] at h
      by_cases hs : (x :: xs).all (· == .satisfied) = true
      · simp [hs] at h
      · simp [hs] at h

/-- **Refuted sufficiency**: any reachable contradicting normal exit path
refutes the declared container clause. -/
theorem contradicted_path_always_refutes (outcomes : List PathOutcome)
    (h : PathOutcome.contradicted ∈ outcomes) :
    checkPaths outcomes = .refuted := by
  cases outcomes with
  | nil => simp at h
  | cons x xs =>
    unfold checkPaths
    have hany : (x :: xs).any (· == .contradicted) = true :=
      List.any_eq_true.mpr ⟨.contradicted, h, by decide⟩
    simp [hany]

/-- **Undecided fail-closed (never verifies)**: any opaque path prevents
`Verified`. -/
theorem opaque_path_never_verifies (outcomes : List PathOutcome)
    (h : PathOutcome.opaque ∈ outcomes) :
    checkPaths outcomes ≠ .verified := by
  intro hv
  have ⟨_, hall⟩ := verified_implies_every_path_satisfied outcomes hv
  have hcontra := hall .opaque h
  cases hcontra

/-- **Undecided fail-closed (never falsely refutes)**: when no path
contradicts and at least one path is opaque, the verdict is `Undecided`. -/
theorem opaque_only_is_undecided (outcomes : List PathOutcome)
    (hno : ∀ o ∈ outcomes, o ≠ .contradicted)
    (hop : PathOutcome.opaque ∈ outcomes) :
    checkPaths outcomes = .undecided := by
  cases outcomes with
  | nil => simp at hop
  | cons x xs =>
    unfold checkPaths
    have hnot_any : ¬ ((x :: xs).any (· == .contradicted) = true) := by
      intro ha
      obtain ⟨o, ho, heq⟩ := List.any_eq_true.mp ha
      exact hno o ho (by simpa using heq)
    have hnot_all : ¬ ((x :: xs).all (· == .satisfied) = true) := by
      intro hs
      have := List.all_eq_true.mp hs .opaque hop
      simp at this
    simp [hnot_any, hnot_all]

/-- **Undecided does not trigger refutation or verification**. -/
theorem undecided_neither_verifies_nor_refutes (outcomes : List PathOutcome)
    (h : checkPaths outcomes = .undecided) :
    checkPaths outcomes ≠ .verified ∧ refutationArmTriggered (checkPaths outcomes) = false := by
  rw [h]
  decide

/-- **Monotonicity**: adding the third refutation arm never drops a refutation
produced by the pre-existing counted-user or custody-duty arms. -/
theorem third_arm_monotone_over_existing_two_arms (countedUser custodyDuty : Bool)
    (container : ContainerBodyVerdict)
    (h : (countedUser || custodyDuty) = true) :
    thirdArmRefutes countedUser custodyDuty container = true := by
  unfold thirdArmRefutes
  rw [h]
  rfl

/-- **Cross-unit withdrawal**: when a defining unit refutes a declared
container clause (`checkPaths outcomes = .refuted`) and files `f` into the
refutation table, every caller of `f` in any unit is held `Unknown` (rank ≥ 2,
never `Safe` or `Pending`). -/
theorem refuted_container_clause_withdraws_caller {U : Type}
    (refutes : U → List Nat) (units : List U) (u : U) (inUnits : u ∈ units)
    (f : Nat) (outcomes : List PathOutcome)
    (href : checkPaths outcomes = .refuted)
    (files : refutationArmTriggered (checkPaths outcomes) = true → f ∈ refutes u)
    (items : List Item) (v : V) (calls : Item.call f v ∈ items) :
    f ∈ table refutes units ∧ 2 ≤ (verdict (table refutes units) items).rank := by
  have htrig : refutationArmTriggered (checkPaths outcomes) = true := by
    rw [href]
    rfl
  have inTable : f ∈ table refutes units :=
    (mem_table_iff refutes units f).mpr ⟨u, inUnits, files htrig⟩
  exact ⟨inTable, never_rests_on_a_refuted_specification (table refutes units) items f v calls inTable⟩

/-- Non-vacuity: concrete three-way outcomes and caller withdrawal. -/
theorem concrete_three_way_non_vacuity :
    checkPaths [.satisfied] = .verified ∧
    checkPaths [.contradicted] = .refuted ∧
    checkPaths [.contradicted, .satisfied] = .refuted ∧
    checkPaths [.opaque] = .undecided ∧
    checkPaths [.opaque, .satisfied] = .undecided ∧
    verdict [] [.call 7 .safe, .other .safe] = .safe ∧
    verdict [7] [.call 7 .safe, .other .safe] = .unknown := by
  decide

end QCore.ContainerClauseBodyCheck
