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

import QCore.CallbackLiteralPremise

/-!
# A literal-argument premise or obligation at a callback candidate

Card **CALLBACK-CANDIDATE-LITERAL-PREMISE** and card
**CALLBACK-CANDIDATE-OBLIGATION-PREMISE** (gateway rule 57 amended in place;
contract specification §C04.5, §C04.9–§C04.11). Beside
`QCore.CallbackLiteralPremise`, which models route G's rewrite of a *call* of
a premise-carrying declaration.

A callback candidate is not a call the rewrite sees: it is a function
designator handed to an invoker, and the library chooses the actuals, thread,
synchronization state and lifecycle state. Before these cards the callback
route classified a candidate by its contract alone, so a declaration carrying
a literal-argument premise or a loop-owner (rule 10p), thread-synchronization
or lifecycle obligation (rule 10q) with the identity's (or releasing) shape
was applied at an invocation. Modelled as the Rust code decides it
(`LiteralPremises::withdraws_candidate`, read by `Parser::candidate_withdrawn`
first in `classified_in` and by `Parser::candidate_contract` at a registration
and a constructed member registration):

* `guarded e n k`: a candidate `n` whose declaration carries a literal-argument
  premise, a loop-owner obligation, a thread-synchronization obligation or a
  lifecycle obligation, or any candidate under a poisoned premise set, is
  `missing` (no contract in force); every other candidate keeps the class `k`
  the route read before (its contract, its composition, its hand-off).
* `decide`: rule 13u's decision over the classes, extended by rule 13w's
  releasing registry: refused on any `missing`, `effectful` or `refused`
  class; applied when every class is the identity; releasing when every
  class releases its element.

Proved: a premise-carrying, obligation-carrying or poisoned candidate is
`missing` and a clean (premise- and obligation-free, unpoisoned) one is
classified as before; the guard never makes a class better; the guarded
decision applies (or releases) only where the old one did; an applied or
releasing decision has no premise- or obligation-carrying candidate; and a
clean set is decided as before. `cand_*` are the cards' vectors:
`flb_hash_table_add`'s identity shape, `rd_kafka_topic_partition_destroy0`'s
releasing shape, `d2i_PKCS12_bio`'s composed shape,
`flb_input_collector_running`'s loop-owner shape, `pthread_cond_signal`'s
thread-sync shape, and `flb_start`/`flb_destroy`'s lifecycle shapes.

## What this is not

Candidate resolution, the classification of a contract and the composition
of a candidate's own invocations are inputs (the class `k`), not modelled
here (trust boundary 28; `crates/qcore-c-gateway/tests/callback_literal_premise.rs`).
-/

namespace QCore.CallbackCandidatePremise

open QCore.CallbackLiteralPremise

/-- A candidate's class at one invocation, as the callback route reads it. -/
inductive Class where
  | missing
  | identity
  | releasesElement
  | effectful
  | refused
  deriving DecidableEq, Repr

/-- A candidate environment: `Environment` plus the three route-G caller
obligation sets (loop-owner, rule 10p; thread-synchronization and lifecycle,
rule 10q). -/
structure CandidateEnvironment extends Environment where
  loopOwner : Name → Bool := fun _ => false
  threadSync : Name → Bool := fun _ => false
  lifecycle : Name → Bool := fun _ => false

/-- Whether candidate `n` carries any route-G caller obligation. -/
def hasObligation (e : CandidateEnvironment) (n : Name) : Bool :=
  e.loopOwner n || e.threadSync n || e.lifecycle n

/-- Whether a candidate carries a literal-argument premise or caller
obligation, or the premise set is poisoned. Matches
`LiteralPremises::withdraws_candidate`. -/
def withdrawn (e : CandidateEnvironment) (n : Name) : Bool :=
  e.poisoned || !(e.premises n).isEmpty || hasObligation e n

/-- The class of candidate `n` after the cards, `k` the class before. -/
def guarded (e : CandidateEnvironment) (n : Name) (k : Class) : Class :=
  if withdrawn e n then .missing else k

/-- The outcome of an invocation (or a registry) over its candidates. -/
inductive Decision where
  | applied
  | releases
  | refused
  deriving DecidableEq, Repr

/-- Rule 13u's decision over the classes, with rule 13w's releasing
registry: an empty closed set is the caller's business (not modelled). -/
def decide (ks : List Class) : Decision :=
  if ks.all (fun k => k == .identity) then .applied
  else if ks.all (fun k => k == .releasesElement) then .releases
  else .refused

/-- The decision after the cards over named candidates. -/
def decideGuarded (e : CandidateEnvironment) (cs : List (Name × Class)) : Decision :=
  decide (cs.map fun c => guarded e c.1 c.2)

/-- The decision before the cards. -/
def decideOld (cs : List (Name × Class)) : Decision :=
  decide (cs.map fun c => c.2)

/-! ### The guard -/

theorem a_premise_carrying_candidate_is_missing {e : CandidateEnvironment} {n : Name} {k : Class}
    (h : e.premises n ≠ []) : guarded e n k = .missing := by
  have : (e.premises n).isEmpty = false := by
    cases hp : e.premises n with
    | nil => exact absurd hp h
    | cons _ _ => rfl
  simp [guarded, withdrawn, this]

theorem a_loop_owner_candidate_is_missing {e : CandidateEnvironment} {n : Name} {k : Class}
    (h : e.loopOwner n = true) : guarded e n k = .missing := by
  simp [guarded, withdrawn, hasObligation, h]

theorem a_thread_sync_candidate_is_missing {e : CandidateEnvironment} {n : Name} {k : Class}
    (h : e.threadSync n = true) : guarded e n k = .missing := by
  simp [guarded, withdrawn, hasObligation, h]

theorem a_lifecycle_candidate_is_missing {e : CandidateEnvironment} {n : Name} {k : Class}
    (h : e.lifecycle n = true) : guarded e n k = .missing := by
  simp [guarded, withdrawn, hasObligation, h]

theorem a_poisoned_set_leaves_no_candidate_contracted {e : CandidateEnvironment} {n : Name}
    {k : Class} (h : e.poisoned = true) : guarded e n k = .missing := by
  simp [guarded, withdrawn, h]

theorem a_premise_free_candidate_is_classified_as_before {e : CandidateEnvironment} {n : Name}
    {k : Class} (hp : e.premises n = []) (ho : hasObligation e n = false)
    (hq : e.poisoned = false) :
    guarded e n k = k := by
  simp [guarded, withdrawn, hp, ho, hq]

/-- The guard never makes a class better: it is the old class or `missing`. -/
theorem the_guard_only_withdraws {e : CandidateEnvironment} {n : Name} {k : Class} :
    guarded e n k = k ∨ guarded e n k = .missing := by
  unfold guarded
  cases withdrawn e n <;> simp

theorem a_contracted_class_has_no_premise {e : CandidateEnvironment} {n : Name} {k : Class}
    (h : guarded e n k ≠ .missing) :
    e.premises n = [] ∧ hasObligation e n = false ∧ e.poisoned = false := by
  unfold guarded withdrawn at h
  cases hq : e.poisoned with
  | true => simp [hq] at h
  | false =>
      cases ho : hasObligation e n with
      | true => simp [hq, ho] at h
      | false =>
          refine ⟨?_, rfl, rfl⟩
          cases hp : e.premises n with
          | nil => rfl
          | cons _ _ => simp [hq, ho, hp] at h

theorem no_obligation_means_each_set_false {e : CandidateEnvironment} {n : Name}
    (h : hasObligation e n = false) :
    e.loopOwner n = false ∧ e.threadSync n = false ∧ e.lifecycle n = false := by
  unfold hasObligation at h
  cases hl : e.loopOwner n <;> cases ht : e.threadSync n <;> cases hc : e.lifecycle n <;>
    simp [hl, ht, hc] at h ⊢

/-! ### The decision only refuses more -/

theorem applied_only_over_premise_free_identities {e : CandidateEnvironment}
    {cs : List (Name × Class)} (h : decideGuarded e cs = .applied) :
    ∀ c ∈ cs, e.premises c.1 = [] ∧ hasObligation e c.1 = false ∧ e.poisoned = false ∧
      c.2 = .identity := by
  intro c hc
  unfold decideGuarded decide at h
  cases hall : (cs.map fun c => guarded e c.1 c.2).all (fun k => k == .identity) with
  | false =>
      cases hrel : (cs.map fun c => guarded e c.1 c.2).all
          (fun k => k == .releasesElement) <;> simp [hall, hrel] at h
  | true =>
      have hk := List.all_eq_true.mp hall (guarded e c.1 c.2) (List.mem_map_of_mem hc)
      have hid : guarded e c.1 c.2 = .identity := by simpa using hk
      have hne : guarded e c.1 c.2 ≠ .missing := by rw [hid]; decide
      obtain ⟨hp, ho, hq⟩ := a_contracted_class_has_no_premise hne
      refine ⟨hp, ho, hq, ?_⟩
      rw [a_premise_free_candidate_is_classified_as_before hp ho hq] at hid
      exact hid

theorem releasing_only_over_premise_free_candidates {e : CandidateEnvironment}
    {cs : List (Name × Class)} (h : decideGuarded e cs = .releases) :
    ∀ c ∈ cs, e.premises c.1 = [] ∧ hasObligation e c.1 = false ∧ e.poisoned = false ∧
      c.2 = .releasesElement := by
  intro c hc
  unfold decideGuarded decide at h
  cases hall : (cs.map fun c => guarded e c.1 c.2).all (fun k => k == .identity) with
  | true => simp [hall] at h
  | false =>
      cases hrel : (cs.map fun c => guarded e c.1 c.2).all
          (fun k => k == .releasesElement) with
      | false => simp [hall, hrel] at h
      | true =>
          have hk := List.all_eq_true.mp hrel (guarded e c.1 c.2) (List.mem_map_of_mem hc)
          have hr : guarded e c.1 c.2 = .releasesElement := by simpa using hk
          have hne : guarded e c.1 c.2 ≠ .missing := by rw [hr]; decide
          obtain ⟨hp, ho, hq⟩ := a_contracted_class_has_no_premise hne
          refine ⟨hp, ho, hq, ?_⟩
          rw [a_premise_free_candidate_is_classified_as_before hp ho hq] at hr
          exact hr

/-- The guarded map is the old map on a premise- and obligation-free, unpoisoned set. -/
theorem guarded_map_is_old_when_premise_free {e : CandidateEnvironment}
    {cs : List (Name × Class)} (hp : ∀ c ∈ cs, e.premises c.1 = [])
    (ho : ∀ c ∈ cs, hasObligation e c.1 = false) (hq : e.poisoned = false) :
    (cs.map fun c => guarded e c.1 c.2) = cs.map fun c => c.2 := by
  apply List.map_congr_left
  intro c hc
  exact a_premise_free_candidate_is_classified_as_before (hp c hc) (ho c hc) hq

theorem a_premise_free_set_is_decided_as_before {e : CandidateEnvironment}
    {cs : List (Name × Class)} (hp : ∀ c ∈ cs, e.premises c.1 = [])
    (ho : ∀ c ∈ cs, hasObligation e c.1 = false) (hq : e.poisoned = false) :
    decideGuarded e cs = decideOld cs := by
  unfold decideGuarded decideOld
  rw [guarded_map_is_old_when_premise_free hp ho hq]

/-- Nothing is applied (or released) that was not before. -/
theorem the_guarded_decision_applies_only_where_the_old_did {e : CandidateEnvironment}
    {cs : List (Name × Class)} (h : decideGuarded e cs = .applied) :
    decideOld cs = .applied := by
  cases cs with
  | nil => rfl
  | cons c rest =>
      have hall := applied_only_over_premise_free_identities h
      rw [← a_premise_free_set_is_decided_as_before (fun c hc => (hall c hc).1)
        (fun c hc => (hall c hc).2.1) (hall c (by simp)).2.2.1]
      exact h

theorem the_guarded_registry_releases_only_where_the_old_did {e : CandidateEnvironment}
    {cs : List (Name × Class)} (h : decideGuarded e cs = .releases) :
    decideOld cs = .releases := by
  have hall := releasing_only_over_premise_free_candidates h
  cases cs with
  | nil => simp [decideGuarded, decide] at h
  | cons c rest =>
      rw [← a_premise_free_set_is_decided_as_before (fun c hc => (hall c hc).1)
        (fun c hc => (hall c hc).2.1) (hall c (by simp)).2.2.1]
      exact h

/-! ### The cards' vectors -/

/-- Names:
* `1`: a premise-carrying declaration (`flb_hash_table_add`,
  `rd_kafka_topic_partition_destroy0`, `d2i_PKCS12_bio`);
* `2`: the same declaration without a premise or obligation;
* `3`: a loop-owner declaration (`flb_input_collector_running`);
* `4`: a thread-synchronization declaration (`pthread_cond_signal`);
* `5`: a lifecycle declaration (`flb_start`, `flb_stop`, `flb_destroy`). -/
def candEnv : CandidateEnvironment where
  functions := fun n => n == 1 || n == 2 || n == 3 || n == 4 || n == 5
  retaining := fun _ => false
  premises := fun n => if n == 1 then [{ index := 2, literal := [0] }] else []
  poisoned := false
  loopOwner := fun n => n == 3
  threadSync := fun n => n == 4
  lifecycle := fun n => n == 5

/-- `flb_hash_table_add`'s identity shape was applied; now it refuses. -/
theorem cand_identity_shape_was_applied : decideOld [(1, .identity)] = .applied := by decide

theorem cand_identity_shape_refuses :
    decideGuarded candEnv [(1, .identity)] = .refused := by decide

/-- `rd_kafka_topic_partition_destroy0`'s releasing shape made a releasing
registry; now the registry is not one. -/
theorem cand_releasing_shape_was_releasing :
    decideOld [(1, .releasesElement)] = .releases := by decide

theorem cand_releasing_shape_refuses :
    decideGuarded candEnv [(1, .releasesElement), (2, .releasesElement)] = .refused := by
  decide

/-- A composed candidate (`d2i_PKCS12_bio`'s shape, read `identity` by its
composition) refuses before its composition is read. -/
theorem cand_composed_shape_refuses :
    decideGuarded candEnv [(2, .identity), (1, .identity)] = .refused := by decide

/-- The same declarations without a premise or obligation decide as before. -/
theorem cand_premise_free_identity_applies :
    decideGuarded candEnv [(2, .identity)] = .applied := by decide

theorem cand_premise_free_releasing_releases :
    decideGuarded candEnv [(2, .releasesElement)] = .releases := by decide

/-- `flb_input_collector_running`'s loop-owner shape was applied; now it refuses. -/
theorem cand_loop_owner_was_applied : decideOld [(3, .identity)] = .applied := by decide

theorem cand_loop_owner_refuses :
    decideGuarded candEnv [(3, .identity)] = .refused := by decide

/-- `pthread_cond_signal`'s thread-synchronization shape was applied; now it refuses. -/
theorem cand_thread_sync_was_applied : decideOld [(4, .identity)] = .applied := by decide

theorem cand_thread_sync_refuses :
    decideGuarded candEnv [(4, .identity)] = .refused := by decide

/-- `flb_start`/`flb_stop`'s lifecycle identity shape was applied; now it refuses. -/
theorem cand_lifecycle_was_applied : decideOld [(5, .identity)] = .applied := by decide

theorem cand_lifecycle_refuses :
    decideGuarded candEnv [(5, .identity)] = .refused := by decide

/-- `flb_destroy`'s lifecycle releasing shape made a releasing registry; now it refuses. -/
theorem cand_lifecycle_releasing_was_releasing :
    decideOld [(5, .releasesElement)] = .releases := by decide

theorem cand_lifecycle_releasing_refuses :
    decideGuarded candEnv [(5, .releasesElement)] = .refused := by decide

end QCore.CallbackCandidatePremise
