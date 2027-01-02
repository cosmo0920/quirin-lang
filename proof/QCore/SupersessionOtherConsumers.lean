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

import QCore.ContractSupersession
import QCore.ReasonCategory
import QCore.VerdictSemigroup

/-!
# Uniform contract-conflict refusal across all environment consumers

Card **SUPERSESSION-OTHER-CONSUMERS** (contract specification §C06.6;
follow-up to `CONTRACT-SUPERSESSION`).

Previously, `ResourceContracts::contract_conflict` withheld a conflicted
callee from every table, so every consumer refused its calls, but only the
legacy-C gateway named `contract-conflict`; non-legacy consumers
(`source.extern-call.v1`, unchecked-linkage waivers, `source.ffi.v1`,
`source.quant-variant.v1`) either reported an uncontracted callee under a
different reason or — in the `#c_ffi` and `unsafe extern fn` paths — could
consult pre-supersession or absent-contract branches.

This module models every environment consumer's lookup of a callee given the
loader's supersession decision (`QCore.ContractSupersession.decide`) and
proves:

* **Uniform refusal on conflict.** Every consumer — legacy-C gateway, checked
  extern-call, unchecked-linkage waiver, FFI (`#c_ffi` and ordinary), and
  quant-variant — refuses a conflicted callee with verdict `Unknown` and
  reason category `ReasonCategory.Category.contractConflict`.
* **No consumer silently picks a candidate or waives a conflict.** On
  `Outcome.conflict`, no consumer admits a contract, no consumer yields
  `Safe` or `Pending`, and no consumer classifies the refusal as
  `missingPremise` or `awaitingHumanReview`.
* **Clean supersession parity.** When `decide` yields `Outcome.inForce t`,
  no consumer raises `contractConflict`; every non-waiver consumer observes
  the single winning text `t`, and the waiver route refuses because a
  declared contract exists.
* **Set-invariance across consumers.** Because `decide` depends only on the
  set of candidates (`decide_congr`), every consumer's outcome is invariant
  under candidate reordering and duplication.
-/

namespace QCore.SupersessionOtherConsumers

open QCore.ContractSupersession
open QCore.ReasonCategory
open QCore.VerdictSemigroup

/-- Every environment consumer route that consults `ResourceContracts`. -/
inductive Consumer where
  | legacyC
  | externCall
  | uncheckedWaiver
  | ffiRoute
  | quantVariant
  deriving DecidableEq, Repr

/-- What a consumer observes when resolving a callee against the loaded
environment. -/
inductive ConsumerOutcome where
  /-- The consumer admits the single winning declaration `text`. -/
  | admitted (text : Nat)
  /-- The consumer refuses the callee with verdict `verdict` and closed reason
  category `category`. -/
  | refused (verdict : V) (category : Category)
  deriving DecidableEq, Repr

/-- Resolve a callee on consumer `r` given the supersession outcome `o` of its
candidate declarations (empty list means undeclared / absent). -/
def resolve (r : Consumer) (cands : List Cand) : ConsumerOutcome :=
  match cands with
  | [] =>
    match r with
    | .uncheckedWaiver => .admitted 0
    | _ => .refused .unknown .missingPremise
  | _ :: _ =>
    match decide cands with
    | .conflict => .refused .unknown .contractConflict
    | .inForce t =>
      match r with
      | .uncheckedWaiver => .refused .unknown .missingPremise
      | _ => .admitted t

/-- Extract the verdict a consumer outcome contributes to its enclosing unit
row (`some .unknown` on refusal, `none` when admitted to further checking). -/
def outcomeVerdict : ConsumerOutcome → Option V
  | .admitted _ => none
  | .refused v _ => some v

/-- Extract the reason category of a refusal, if any. -/
def outcomeCategory : ConsumerOutcome → Option Category
  | .admitted _ => none
  | .refused _ c => some c

/-! ## Uniform contract-conflict refusal across all consumers -/

/-- Whenever a non-empty candidate set decides to `.conflict`, every consumer
refuses with verdict `Unknown` and category `contractConflict`. -/
theorem every_consumer_refuses_conflict_with_contract_conflict
    (r : Consumer) {cands : List Cand}
    (hne : cands ≠ []) (hconf : decide cands = .conflict) :
    resolve r cands = .refused .unknown .contractConflict := by
  cases cands with
  | nil => exact absurd rfl hne
  | cons c cs =>
    simp only [resolve, hconf]

/-- All consumers agree with the legacy-C gateway on every conflicted callee. -/
theorem all_consumers_agree_with_legacy_c_on_conflict
    (r : Consumer) {cands : List Cand}
    (hne : cands ≠ []) (hconf : decide cands = .conflict) :
    resolve r cands = resolve .legacyC cands := by
  rw [every_consumer_refuses_conflict_with_contract_conflict r hne hconf,
      every_consumer_refuses_conflict_with_contract_conflict .legacyC hne hconf]

/-- On a conflicted callee, no consumer ever admits a declaration. -/
theorem no_consumer_admits_on_conflict
    (r : Consumer) {cands : List Cand}
    (hne : cands ≠ []) (hconf : decide cands = .conflict) (t : Nat) :
    resolve r cands ≠ .admitted t := by
  rw [every_consumer_refuses_conflict_with_contract_conflict r hne hconf]
  intro h
  cases h

/-- On a conflicted callee, no consumer ever emits `missingPremise` (the old
uncontracted-callee fallback) or `awaitingHumanReview`. -/
theorem conflict_never_misclassified_as_missing_premise
    (r : Consumer) {cands : List Cand}
    (hne : cands ≠ []) (hconf : decide cands = .conflict) :
    outcomeCategory (resolve r cands) ≠ some .missingPremise ∧
    outcomeCategory (resolve r cands) ≠ some .awaitingHumanReview := by
  rw [every_consumer_refuses_conflict_with_contract_conflict r hne hconf]
  simp [outcomeCategory]

/-- Joining a conflicted callee's refusal into any row verdict `v` never yields
`Safe` and never yields `Pending`. -/
theorem conflict_join_never_safe_or_pending
    (r : Consumer) {cands : List Cand}
    (hne : cands ≠ []) (hconf : decide cands = .conflict) (v : V) :
    match outcomeVerdict (resolve r cands) with
    | some u => V.join v u ≠ .safe ∧ V.join v u ≠ .pending
    | none => False := by
  rw [every_consumer_refuses_conflict_with_contract_conflict r hne hconf]
  simp only [outcomeVerdict]
  exact ⟨a_conflict_is_never_safe v, a_conflict_is_never_pending v⟩

/-- In particular, an unchecked-linkage waiver (`unsafe extern fn`) cannot
bypass a contract conflict. -/
theorem waiver_cannot_bypass_conflict
    {cands : List Cand} (hne : cands ≠ []) (hconf : decide cands = .conflict) :
    resolve .uncheckedWaiver cands = .refused .unknown .contractConflict :=
  every_consumer_refuses_conflict_with_contract_conflict .uncheckedWaiver hne hconf

/-- Two conflicting candidates with equal stamps and different texts trigger
`contractConflict` on every consumer. -/
theorem equal_stamp_tie_refused_on_every_consumer
    (r : Consumer) {cands : List Cand} {c d : Cand}
    (hc : c ∈ cands) (hd : d ∈ cands)
    (hsame : c.stamp = d.stamp)
    (htop : ∀ x ∈ cands, x.key ≤ c.key) (hdiff : c.text ≠ d.text) :
    resolve r cands = .refused .unknown .contractConflict := by
  have hne : cands ≠ [] := by intro h; rw [h] at hc; cases hc
  have hconf : decide cands = .conflict :=
    a_tie_is_a_conflict hc hd hsame htop hdiff
  exact every_consumer_refuses_conflict_with_contract_conflict r hne hconf

/-- Any candidate with an unusable stamp (unpinned, missing, malformed, stale)
triggers `contractConflict` on every consumer. -/
theorem unusable_stamp_refused_on_every_consumer
    (r : Consumer) {cands : List Cand} {c : Cand}
    (hc : c ∈ cands) (hnone : c.stamp = none) :
    resolve r cands = .refused .unknown .contractConflict := by
  have hne : cands ≠ [] := by intro h; rw [h] at hc; cases hc
  have hconf : decide cands = .conflict := an_unusable_stamp_is_a_conflict hc hnone
  exact every_consumer_refuses_conflict_with_contract_conflict r hne hconf

/-! ## Clean supersession parity -/

/-- When `decide` selects a winning text `t`, every non-waiver consumer admits
that exact winning text `t`. -/
theorem non_waiver_consumer_admits_in_force
    (r : Consumer) (hnw : r ≠ .uncheckedWaiver)
    {cands : List Cand} {t : Nat}
    (hne : cands ≠ []) (hin : decide cands = .inForce t) :
    resolve r cands = .admitted t := by
  cases cands with
  | nil => exact absurd rfl hne
  | cons c cs =>
    cases r with
    | legacyC => simp only [resolve, hin]
    | externCall => simp only [resolve, hin]
    | uncheckedWaiver => exact absurd rfl hnw
    | ffiRoute => simp only [resolve, hin]
    | quantVariant => simp only [resolve, hin]

/-- When `decide` selects a winning text `t`, no consumer ever emits
`contractConflict`. -/
theorem in_force_never_emits_contract_conflict
    (r : Consumer) {cands : List Cand} {t : Nat}
    (hne : cands ≠ []) (hin : decide cands = .inForce t) :
    outcomeCategory (resolve r cands) ≠ some .contractConflict := by
  cases cands with
  | nil => exact absurd rfl hne
  | cons c cs =>
    simp only [resolve, hin]
    cases r <;> simp [outcomeCategory]

/-! ## Order and multiplicity invariance across consumers -/

/-- Because `decide` reads only the set of candidates, every consumer's
resolution is invariant under candidate equivalence (order and multiplicity). -/
theorem resolve_congr (r : Consumer) {a b : List Cand} (same : Equiv a b) :
    resolve r a = resolve r b := by
  cases a with
  | nil =>
    cases b with
    | nil => rfl
    | cons y ys =>
      have : y ∈ ([] : List Cand) := (same y).mpr List.mem_cons_self
      cases this
  | cons x xs =>
    cases b with
    | nil =>
      have : x ∈ ([] : List Cand) := (same x).mp List.mem_cons_self
      cases this
    | cons y ys =>
      simp only [resolve, decide_congr same]

end QCore.SupersessionOtherConsumers
