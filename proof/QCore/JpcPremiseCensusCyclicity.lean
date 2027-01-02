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

import QCore.ReleaseSitePremises

/-!
# Per-function cyclicity tagging and consumer attribution for the release-site premise census

Card `JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY`.

`legacy_joined_provenance::derive` dispatches each function's entry-reachable
CFG to either its single-pass acyclic route (`cyclic = false`) or its
greatest-fixed-point cyclic route (`cyclic = true`) according to Kahn's
topological-sort test `order.len() != reachable.len()`
(`classify_reachability`). When `release_site` is subsequently reached during
abstract transfer, `release_premise_census::PremiseVisit` now records both
`function` and `cyclic` alongside `(site, source, blockers)`.

This module formalizes and proves:
1. Per-function cyclicity classification partitions functions cleanly into
   disjoint `acyclic` and `cyclic` derivation arms (`armOf_cyclic_iff`,
   `armOf_acyclic_iff`, `arms_disjoint`).
2. Recording a `PremiseVisit` from a `FunctionContext` preserves both the
   function identity and the derivation arm (`recordVisit_preserves_function`,
   `recordVisit_preserves_arm`), agrees exactly with `ReleaseSitePremises.settles`
   (`recordVisit_settles_iff_gate`), and is non-interfering with the fail-closed
   release gate (`cyclicity_tag_never_changes_gate_decision`,
   `recordVisit_fail_closed_on_any_premise`).
3. Every census stream partitions cleanly by cyclicity and by consumed arm:
   `cyclic_acyclic_partition_count`, `cyclic_acyclic_visits_disjoint`,
   `consumed_partition_count`, `cyclic_consumed_requires_cyclic_and_settled`,
   and `acyclic_consumed_requires_acyclic_and_settled`.
4. Why the earlier untagged census was blind: two settled visits with identical
   `(site, blockers)` can originate from opposite arms
   (`untagged_census_blind_to_cyclicity`), whereas the tagged census attributes
   only the cyclic one to cyclic-arm consumption.
5. An on-cycle site that derives no binding (`g.unnamed = true`) is never
   attributed as a cyclic-arm consumer (`on_cycle_unattributed_site_never_consumed`).
-/

namespace QCore.JpcPremiseCensusCyclicity

open QCore.ReleaseSitePremises

/-- Which arm of `legacy_joined_provenance::derive` produced the joined
provenance facts for a function. -/
inductive DerivationArm where
  | acyclic
  | cyclic
  deriving DecidableEq, Repr

/-- Map the boolean `hasCycle` (`order.len() != reachable.len()`) to the
derivation arm it dispatches. -/
def classifyArm (hasCycle : Bool) : DerivationArm :=
  if hasCycle then .cyclic else .acyclic

/-- Per-function context recorded by `release_premise_census::enter`. -/
structure FunctionContext where
  name : String
  hasCycle : Bool
  deriving DecidableEq, Repr

/-- The derivation arm selected for `ctx`. -/
def armOf (ctx : FunctionContext) : DerivationArm :=
  classifyArm ctx.hasCycle

/-- One reached `release_site` premise gate recorded by
`release_premise_census::record` (`PremiseVisit`). -/
structure PremiseVisit where
  function : String
  cyclic : Bool
  site : Nat
  blockers : List SitePremise
  deriving DecidableEq, Repr

/-- Construct the census visit for a reached gate `g` at `site` under `ctx`. -/
def recordVisit (ctx : FunctionContext) (site : Nat) (g : Gate) : PremiseVisit :=
  ⟨ctx.name, ctx.hasCycle, site, blockers g⟩

/-- The derivation arm attributed to a recorded visit. -/
def visitArm (v : PremiseVisit) : DerivationArm :=
  classifyArm v.cyclic

/-- Whether a recorded visit settled (no refusing premise). -/
def visitSettles (v : PremiseVisit) : Bool :=
  v.blockers.isEmpty

/-- Whether a recorded visit represents a settled consumer of the cyclic arm. -/
def isCyclicConsumer (v : PremiseVisit) : Bool :=
  v.cyclic && visitSettles v

/-- Whether a recorded visit represents a settled consumer of the acyclic arm. -/
def isAcyclicConsumer (v : PremiseVisit) : Bool :=
  (!v.cyclic) && visitSettles v

/-- Visits in a census stream attributed to the cyclic arm. -/
def cyclicVisits (stream : List PremiseVisit) : List PremiseVisit :=
  stream.filter (fun v => v.cyclic)

/-- Visits in a census stream attributed to the acyclic arm. -/
def acyclicVisits (stream : List PremiseVisit) : List PremiseVisit :=
  stream.filter (fun v => !v.cyclic)

/-- All settled visits in a census stream. -/
def settledVisits (stream : List PremiseVisit) : List PremiseVisit :=
  stream.filter visitSettles

/-- Settled visits attributed to the cyclic arm. -/
def cyclicConsumedVisits (stream : List PremiseVisit) : List PremiseVisit :=
  stream.filter isCyclicConsumer

/-- Settled visits attributed to the acyclic arm. -/
def acyclicConsumedVisits (stream : List PremiseVisit) : List PremiseVisit :=
  stream.filter isAcyclicConsumer

theorem armOf_cyclic_iff (ctx : FunctionContext) :
    armOf ctx = .cyclic ↔ ctx.hasCycle = true := by
  cases h : ctx.hasCycle <;> simp [armOf, classifyArm, h]

theorem armOf_acyclic_iff (ctx : FunctionContext) :
    armOf ctx = .acyclic ↔ ctx.hasCycle = false := by
  cases h : ctx.hasCycle <;> simp [armOf, classifyArm, h]

theorem arms_disjoint (ctx : FunctionContext) :
    armOf ctx = .cyclic → armOf ctx ≠ .acyclic := by
  intro h
  rw [h]
  decide

theorem recordVisit_preserves_function (ctx : FunctionContext) (site : Nat) (g : Gate) :
    (recordVisit ctx site g).function = ctx.name := rfl

theorem recordVisit_preserves_arm (ctx : FunctionContext) (site : Nat) (g : Gate) :
    visitArm (recordVisit ctx site g) = armOf ctx := rfl

theorem recordVisit_settles_iff_gate (ctx : FunctionContext) (site : Nat) (g : Gate) :
    visitSettles (recordVisit ctx site g) = settles g := by
  unfold visitSettles recordVisit
  cases hs : settles g
  · cases hb : blockers g with
    | nil =>
      have htrue : settles g = true := (settles_iff_no_blocker g).mpr hb
      rw [hs] at htrue
      cases htrue
    | cons _ _ => rfl
  · have hnil : blockers g = [] := (settles_iff_no_blocker g).mp hs
    simp [hnil]

/-- **Non-interference**: tagging a visit with a function's cyclicity never
changes whether the `release_site` gate settles. -/
theorem cyclicity_tag_never_changes_gate_decision
    (ctx₁ ctx₂ : FunctionContext) (site : Nat) (g : Gate) :
    visitSettles (recordVisit ctx₁ site g) = visitSettles (recordVisit ctx₂ site g) := by
  rw [recordVisit_settles_iff_gate, recordVisit_settles_iff_gate]

/-- **Fail-closed soundness**: if any site premise refuses, the recorded visit
never settles and is attributed as neither a cyclic nor an acyclic consumer. -/
theorem recordVisit_fail_closed_on_any_premise
    (ctx : FunctionContext) (site : Nat) (g : Gate) (p : SitePremise)
    (hp : holds p g = true) :
    visitSettles (recordVisit ctx site g) = false ∧
    isCyclicConsumer (recordVisit ctx site g) = false ∧
    isAcyclicConsumer (recordVisit ctx site g) = false := by
  have hset : settles g = false := each_premise_alone_refuses p g hp
  have hv : visitSettles (recordVisit ctx site g) = false := by
    rw [recordVisit_settles_iff_gate, hset]
  refine ⟨hv, ?_, ?_⟩
  · simp [isCyclicConsumer, hv]
  · simp [isAcyclicConsumer, hv]

private theorem filter_compl_length {α : Type} (p : α → Bool) :
    ∀ xs : List α, (xs.filter p).length + (xs.filter (fun x => !p x)).length = xs.length
  | [] => rfl
  | x :: xs => by
    have ih := filter_compl_length p xs
    cases hx : p x <;> simp [List.filter, hx] <;> omega

/-- Every census stream partitions cleanly into cyclic and acyclic visits. -/
theorem cyclic_acyclic_partition_count (stream : List PremiseVisit) :
    (cyclicVisits stream).length + (acyclicVisits stream).length = stream.length :=
  filter_compl_length (fun (v : PremiseVisit) => v.cyclic) stream

/-- No visit can be attributed to both the cyclic and acyclic arms. -/
theorem cyclic_acyclic_visits_disjoint (stream : List PremiseVisit) (v : PremiseVisit) :
    v ∈ cyclicVisits stream → v ∉ acyclicVisits stream := by
  intro hc ha
  simp [cyclicVisits] at hc
  simp [acyclicVisits] at ha
  rw [hc.2] at ha
  cases ha.2

private theorem filter_split_and_length {α : Type} (p q : α → Bool) :
    ∀ xs : List α,
      (xs.filter (fun x => p x && q x)).length +
      (xs.filter (fun x => (!p x) && q x)).length =
      (xs.filter q).length
  | [] => rfl
  | x :: xs => by
    have ih := filter_split_and_length p q xs
    cases hp : p x <;> cases hq : q x <;> simp [List.filter, hp, hq] <;> omega

/-- Settled (consumed) visits partition cleanly into cyclic-arm consumers and
acyclic-arm consumers. -/
theorem consumed_partition_count (stream : List PremiseVisit) :
    (cyclicConsumedVisits stream).length + (acyclicConsumedVisits stream).length =
      (settledVisits stream).length :=
  filter_split_and_length (fun (v : PremiseVisit) => v.cyclic) visitSettles stream

theorem cyclic_consumed_requires_cyclic_and_settled
    (stream : List PremiseVisit) (v : PremiseVisit) :
    v ∈ cyclicConsumedVisits stream ↔
      v ∈ stream ∧ v.cyclic = true ∧ visitSettles v = true := by
  simp [cyclicConsumedVisits, isCyclicConsumer, Bool.and_eq_true]

theorem acyclic_consumed_requires_acyclic_and_settled
    (stream : List PremiseVisit) (v : PremiseVisit) :
    v ∈ acyclicConsumedVisits stream ↔
      v ∈ stream ∧ v.cyclic = false ∧ visitSettles v = true := by
  simp [acyclicConsumedVisits, isAcyclicConsumer, Bool.and_eq_true]

/-- **Why the untagged census was blind**: there exist an acyclic visit and a
cyclic visit with identical `(site, blockers)` (both settled), which only the
`(function, cyclic)` tag separates into acyclic vs cyclic-arm consumption. -/
theorem untagged_census_blind_to_cyclicity :
    ∃ vA vC : PremiseVisit,
      vA.site = vC.site ∧
      vA.blockers = vC.blockers ∧
      visitArm vA = .acyclic ∧
      visitArm vC = .cyclic ∧
      isCyclicConsumer vC = true ∧
      isCyclicConsumer vA = false ∧
      isAcyclicConsumer vA = true ∧
      isAcyclicConsumer vC = false := by
  let passGate : Gate := ⟨false, false, false, false, false, false, false⟩
  let vA := recordVisit ⟨"acyclic_fn", false⟩ 7 passGate
  let vC := recordVisit ⟨"cyclic_fn", true⟩ 7 passGate
  refine ⟨vA, vC, rfl, rfl, rfl, rfl, ?_, ?_, ?_, ?_⟩ <;> decide

/-- **On-cycle site protection**: a site created on a cycle derives no binding
(`g.unnamed = true`), so its visit under a cyclic function is never attributed
as a cyclic-arm consumer and carries `.notNamedByFacts` in its blockers. -/
theorem on_cycle_unattributed_site_never_consumed
    (fnName : String) (site : Nat) (g : Gate) (hUnnamed : g.unnamed = true) :
    let v := recordVisit ⟨fnName, true⟩ site g
    visitArm v = .cyclic ∧
    isCyclicConsumer v = false ∧
    SitePremise.notNamedByFacts ∈ v.blockers := by
  have hfail := recordVisit_fail_closed_on_any_premise ⟨fnName, true⟩ site g .notNamedByFacts hUnnamed
  have hmem : SitePremise.notNamedByFacts ∈ blockers g :=
    (mem_blockers_iff .notNamedByFacts g).mpr hUnnamed
  exact ⟨rfl, hfail.2.1, hmem⟩

end QCore.JpcPremiseCensusCyclicity
