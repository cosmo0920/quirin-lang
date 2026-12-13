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

import QCore.PremiseFlow
import QCore.GuardedDecomposition
import QCore.VerdictSemigroup

/-! Total-or-reject checked semantic consumer and versioned invalidation model
for bounded production premise flows (`PREMISE-FLOW-PRODUCTION-DISCHARGE`,
first sound slice). All source/model extraction correspondences remain
explicitly maintained assumptions; neither refutation nor invalidation ever
constructs `VerdictSemigroup.V.provisionalUnsafe`.

Held atom and guarded evidence is antecedent evidence, not source truth: a
`discharged` outcome contributes `safe` only together with an independent
source/prose/environment/feasible-path correspondence (`corresponded`), which
no Rust producer supplies in this slice. `safeAdmitted` and `classifyFlags` are
bound to Rust (`safe_admitted`, `classify_outcome`) by the decision-vector
tables in `crates/qcore-contract/tests/vectors/premise_flow_consumer.vectors.json`. -/
namespace QCore.PremiseFlowConsumer
open HypothesisGraph

def complete9 (c : Context) : Bool :=
  !c.artifact.isEmpty &&
  !c.property.isEmpty &&
  !c.profile.isEmpty &&
  !c.scope.isEmpty &&
  !c.bounds.isEmpty &&
  !c.assumptions.isEmpty &&
  !c.source.isEmpty &&
  !c.build.isEmpty &&
  !c.version.isEmpty

def admissibleWarrant : Warrant → Bool
  | .observed => true
  | _ => false

inductive ConsumerOutcome where
  | discharged | open | refuted
  deriving DecidableEq, BEq

structure AtomEvidence where
  atomId : Nat
  context : Context
  disposition : Disposition
  warrant : Warrant
  digestOk : Bool
  deriving DecidableEq

structure GuardedEvidence where
  symbolId : Nat
  context : Context
  disposition : Disposition
  warrant : Warrant
  digestOk : Bool
  deriving DecidableEq

structure ConsumerRequest where
  epoch : Nat
  targetInScope : Bool
  identitiesMatch : Bool
  legacyPreserved : Bool
  heldContext : Context
  presentedContext : Context
  flowExpr : PremiseFlow.Expr
  roles : Nat → Option GuardedDecomposition.Role
  lowered : GuardedDecomposition.Lowered
  atomEvidence : List AtomEvidence
  guardedEvidence : List GuardedEvidence
  atomsComplete : Bool
  guardedComplete : Bool
  dispositionsConsistent : Bool
  atomValuation : Nat → Disposition
  guardedValuation : Nat → Disposition

def guardDischarged (v : Nat → Disposition) (g : GuardedDecomposition.Guard) : Bool :=
  if g.forbidden then
    decide (GuardedDecomposition.evalGuard v g = .inactive)
  else
    decide (GuardedDecomposition.evalGuard v g = .satisfied)

/-- Outcome classification over the five obligation flags; mirrors Rust
`premise_flow_consumer::classify_outcome`. -/
def classifyFlags (anyRefuted flowSupported guardsOk altsOk termsOk : Bool) :
    ConsumerOutcome :=
  if anyRefuted then
    .refuted
  else if flowSupported && guardsOk && altsOk && termsOk then
    .discharged
  else
    .open

def classify (req : ConsumerRequest) : ConsumerOutcome :=
  let flowDisp := PremiseFlow.evaluate req.atomValuation req.flowExpr
  let guardStatuses := req.lowered.guards.map (GuardedDecomposition.evalGuard req.guardedValuation)
  let altStatuses := req.lowered.alternatives.map (GuardedDecomposition.evalAlternative req.guardedValuation)
  let termStatuses := req.lowered.terminals.map (GuardedDecomposition.evalTerminal req.guardedValuation)
  let anyRefuted :=
    decide (flowDisp = .refuted) ||
    guardStatuses.any (fun s => decide (s = .refuted)) ||
    altStatuses.any (fun s => decide (s = .refuted)) ||
    termStatuses.any (fun s => decide (s = .refuted))
  let guardsOk := req.lowered.guards.all (guardDischarged req.guardedValuation)
  let altsOk := !altStatuses.isEmpty && altStatuses.all (fun s => decide (s = .satisfied))
  let termsOk :=
    termStatuses.all (fun s => decide (s = .satisfied) || decide (s = .inactive)) &&
    termStatuses.any (fun s => decide (s = .satisfied))
  classifyFlags anyRefuted (decide (flowDisp = .supported)) guardsOk altsOk termsOk

def atomEvidenceOk (held : Context) (e : AtomEvidence) : Bool :=
  decide (e.context = held) && admissibleWarrant e.warrant && e.digestOk

def guardedEvidenceOk (held : Context) (e : GuardedEvidence) : Bool :=
  decide (e.context = held) && admissibleWarrant e.warrant && e.digestOk

def consume (req : ConsumerRequest) : Option ConsumerOutcome :=
  if req.epoch == 0 then none
  else if !req.targetInScope then none
  else if !req.identitiesMatch then none
  else if !req.legacyPreserved then none
  else if !complete9 req.heldContext then none
  else if !decide (req.heldContext = req.presentedContext) then none
  else if !GuardedDecomposition.admissible req.roles req.lowered then none
  else if !req.atomsComplete || !req.guardedComplete || !req.dispositionsConsistent then none
  else if !req.atomEvidence.all (atomEvidenceOk req.heldContext) then none
  else if !req.guardedEvidence.all (guardedEvidenceOk req.heldContext) then none
  else some (classify req)

/-- Safe-admission decision; mirrors Rust `premise_flow_consumer::safe_admitted`. -/
def safeAdmitted (discharged corresponded activeEpochPositive epochMatches
    contextComplete contextMatches revoked : Bool) : Bool :=
  discharged && corresponded && activeEpochPositive && epochMatches &&
    contextComplete && contextMatches && !revoked

def verdictContribution (outcome : ConsumerOutcome) (corresponded : Bool)
    (held expected : Context) (dischargeEpoch activeEpoch : Nat) (revoked : Bool) :
    VerdictSemigroup.V :=
  if safeAdmitted (decide (outcome = .discharged)) corresponded (decide (activeEpoch > 0))
      (decide (dischargeEpoch = activeEpoch)) (complete9 expected)
      (decide (held = expected)) revoked then
    .safe
  else
    .unknown

def composeVerdict (caller : VerdictSemigroup.V) (outcome : ConsumerOutcome)
    (corresponded : Bool) (held expected : Context) (dischargeEpoch activeEpoch : Nat)
    (revoked : Bool) : VerdictSemigroup.V :=
  VerdictSemigroup.V.join caller
    (verdictContribution outcome corresponded held expected dischargeEpoch activeEpoch revoked)

def invalidate (dischargeEpoch nextEpoch : Nat) (held presented : Context)
    (edges : Nat → List Nat) (changed : List Nat) : Option (ConsumerOutcome × List Nat) :=
  if !complete9 presented || !decide (held = presented) ||
      decide (nextEpoch ≤ dischargeEpoch) || changed.isEmpty then
    none
  else
    some (.open, GuardedDecomposition.propagate edges changed)

theorem zero_epoch_refuses (req : ConsumerRequest) (h : req.epoch = 0) :
    consume req = none := by
  simp [consume, h]

theorem out_of_scope_refuses (req : ConsumerRequest) (h : req.targetInScope = false) :
    consume req = none := by
  unfold consume
  by_cases he : req.epoch == 0 <;> simp [he, h]

theorem stale_identity_refuses (req : ConsumerRequest) (h : req.identitiesMatch = false) :
    consume req = none := by
  unfold consume
  by_cases h1 : req.epoch == 0 <;> by_cases h2 : req.targetInScope = false <;>
    simp [h1, h2, h]

theorem erased_legacy_refuses (req : ConsumerRequest) (h : req.legacyPreserved = false) :
    consume req = none := by
  unfold consume
  by_cases h1 : req.epoch == 0 <;> by_cases h2 : req.targetInScope = false <;>
    by_cases h3 : req.identitiesMatch = false <;> simp [h1, h2, h3, h]

theorem incomplete_context_refuses (req : ConsumerRequest) (h : complete9 req.heldContext = false) :
    consume req = none := by
  unfold consume
  by_cases h1 : req.epoch == 0 <;> by_cases h2 : req.targetInScope = false <;>
    by_cases h3 : req.identitiesMatch = false <;> by_cases h4 : req.legacyPreserved = false <;>
    simp [h1, h2, h3, h4, h]

theorem foreign_context_refuses (req : ConsumerRequest)
    (h : req.heldContext ≠ req.presentedContext) :
    consume req = none := by
  unfold consume
  by_cases h1 : req.epoch == 0 <;> by_cases h2 : req.targetInScope = false <;>
    by_cases h3 : req.identitiesMatch = false <;> by_cases h4 : req.legacyPreserved = false <;>
    by_cases h5 : complete9 req.heldContext = false <;> simp [h1, h2, h3, h4, h5, h]

theorem inadmissible_guarded_refuses (req : ConsumerRequest)
    (h : GuardedDecomposition.admissible req.roles req.lowered = false) :
    consume req = none := by
  unfold consume
  by_cases h1 : req.epoch == 0 <;> by_cases h2 : req.targetInScope = false <;>
    by_cases h3 : req.identitiesMatch = false <;> by_cases h4 : req.legacyPreserved = false <;>
    by_cases h5 : complete9 req.heldContext = false <;>
    by_cases h6 : req.heldContext = req.presentedContext <;>
    simp [h1, h2, h3, h4, h5, h6, h]

private theorem list_all_false_of_mem {α : Type} {p : α → Bool} {xs : List α} {x : α}
    (hmem : x ∈ xs) (hfalse : p x = false) : xs.all p = false := by
  cases h : xs.all p with
  | false => rfl
  | true =>
    have hpx := List.all_eq_true.mp h x hmem
    rw [hfalse] at hpx
    contradiction

theorem non_observed_atom_warrant_refuses (req : ConsumerRequest) (e : AtomEvidence)
    (hmem : e ∈ req.atomEvidence) (hw : e.warrant ≠ .observed) :
    consume req = none := by
  have hbad : atomEvidenceOk req.heldContext e = false := by
    cases hw' : e.warrant with
    | observed => exact False.elim (hw hw')
    | derived | declared | humanReviewed | providerProposed =>
      simp [atomEvidenceOk, admissibleWarrant, hw']
  have hall : req.atomEvidence.all (atomEvidenceOk req.heldContext) = false :=
    list_all_false_of_mem hmem hbad
  unfold consume
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  simp [hall]

theorem non_observed_guarded_warrant_refuses (req : ConsumerRequest) (e : GuardedEvidence)
    (hmem : e ∈ req.guardedEvidence) (hw : e.warrant ≠ .observed) :
    consume req = none := by
  have hbad : guardedEvidenceOk req.heldContext e = false := by
    cases hw' : e.warrant with
    | observed => exact False.elim (hw hw')
    | derived | declared | humanReviewed | providerProposed =>
      simp [guardedEvidenceOk, admissibleWarrant, hw']
  have hall : req.guardedEvidence.all (guardedEvidenceOk req.heldContext) = false :=
    list_all_false_of_mem hmem hbad
  unfold consume
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  simp [hall]

theorem foreign_atom_context_refuses (req : ConsumerRequest) (e : AtomEvidence)
    (hmem : e ∈ req.atomEvidence) (hctx : e.context ≠ req.heldContext) :
    consume req = none := by
  have hbad : atomEvidenceOk req.heldContext e = false := by
    simp [atomEvidenceOk, hctx]
  have hall : req.atomEvidence.all (atomEvidenceOk req.heldContext) = false :=
    list_all_false_of_mem hmem hbad
  unfold consume
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  simp [hall]

/-- A refuted antecedent or obligation always wins the classification. -/
theorem classify_refuted_wins (f g a t : Bool) :
    classifyFlags true f g a t = .refuted := by
  simp [classifyFlags]

/-- `discharged` needs every obligation family discharged and none refuted. -/
theorem classifyFlags_discharged_all (r f g a t : Bool)
    (h : classifyFlags r f g a t = .discharged) :
    r = false ∧ f = true ∧ g = true ∧ a = true ∧ t = true := by
  cases r <;> cases f <;> cases g <;> cases a <;> cases t <;>
    simp_all [classifyFlags]

theorem classifyFlags_discharged_flow (r f g a t : Bool)
    (h : classifyFlags r f g a t = .discharged) : f = true :=
  (classifyFlags_discharged_all r f g a t h).2.1

theorem discharged_implies_flow_supported (req : ConsumerRequest)
    (h : consume req = some .discharged) :
    PremiseFlow.evaluate req.atomValuation req.flowExpr = .supported := by
  have hcls : classify req = .discharged := by
    unfold consume at h
    repeat (split at h; · contradiction)
    exact Option.some.inj h
  unfold classify at hcls
  dsimp only at hcls
  exact of_decide_eq_true (classifyFlags_discharged_flow _ _ _ _ _ hcls)

theorem verdict_contribution_never_unsafe (outcome : ConsumerOutcome) (corresponded : Bool)
    (held expected : Context) (dEpoch aEpoch : Nat) (revoked : Bool) :
    verdictContribution outcome corresponded held expected dEpoch aEpoch revoked ≠
      .provisionalUnsafe := by
  unfold verdictContribution
  split <;> simp

theorem open_or_refuted_contributes_unknown (outcome : ConsumerOutcome) (corresponded : Bool)
    (held expected : Context) (dEpoch aEpoch : Nat) (revoked : Bool)
    (h : outcome ≠ .discharged) :
    verdictContribution outcome corresponded held expected dEpoch aEpoch revoked = .unknown := by
  simp [verdictContribution, safeAdmitted, h]

/-- Held evidence alone never yields `safe`: without an independent
source/prose/environment/feasible-path correspondence the contribution is
`unknown`, whatever the outcome. -/
theorem uncorresponded_contributes_unknown (outcome : ConsumerOutcome)
    (held expected : Context) (dEpoch aEpoch : Nat) (revoked : Bool) :
    verdictContribution outcome false held expected dEpoch aEpoch revoked = .unknown := by
  simp [verdictContribution, safeAdmitted]

theorem revoked_or_stale_epoch_contributes_unknown (outcome : ConsumerOutcome)
    (corresponded : Bool) (held expected : Context) (dEpoch aEpoch : Nat) (revoked : Bool)
    (h : revoked = true ∨ dEpoch ≠ aEpoch) :
    verdictContribution outcome corresponded held expected dEpoch aEpoch revoked = .unknown := by
  rcases h with rfl | hne
  · simp [verdictContribution, safeAdmitted]
  · simp [verdictContribution, safeAdmitted, hne]

/-- `safe` is contributed only when every admission condition holds. -/
theorem safe_contribution_requires_all (outcome : ConsumerOutcome) (corresponded : Bool)
    (held expected : Context) (dEpoch aEpoch : Nat) (revoked : Bool)
    (h : verdictContribution outcome corresponded held expected dEpoch aEpoch revoked = .safe) :
    outcome = .discharged ∧ corresponded = true ∧ aEpoch > 0 ∧ dEpoch = aEpoch ∧
      complete9 expected = true ∧ held = expected ∧ revoked = false := by
  unfold verdictContribution at h
  split at h
  next hs =>
    simp only [safeAdmitted, Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq] at hs
    obtain ⟨⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩, h7⟩ := hs
    exact ⟨h1, h2, h3, h4, h5, h6, h7⟩
  next => contradiction

theorem discharged_cannot_rescue_non_safe (caller : VerdictSemigroup.V)
    (outcome : ConsumerOutcome) (corresponded : Bool) (held expected : Context)
    (dEpoch aEpoch : Nat) (revoked : Bool) (hc : caller ≠ .safe) :
    composeVerdict caller outcome corresponded held expected dEpoch aEpoch revoked ≠ .safe := by
  unfold composeVerdict
  cases h : verdictContribution outcome corresponded held expected dEpoch aEpoch revoked <;>
    cases caller <;> simp_all [VerdictSemigroup.V.join, VerdictSemigroup.V.rank]

theorem invalidation_foreign_context_refuses (dEpoch nEpoch : Nat)
    (held presented : Context) (edges : Nat → List Nat) (changed : List Nat)
    (h : held ≠ presented) :
    invalidate dEpoch nEpoch held presented edges changed = none := by
  simp [invalidate, h]

theorem invalidation_non_advancing_epoch_refuses (dEpoch nEpoch : Nat)
    (held presented : Context) (edges : Nat → List Nat) (changed : List Nat)
    (h : nEpoch ≤ dEpoch) :
    invalidate dEpoch nEpoch held presented edges changed = none := by
  simp [invalidate, h]

theorem invalidation_returns_open_not_refuted (dEpoch nEpoch : Nat)
    (held presented : Context) (edges : Nat → List Nat) (changed : List Nat)
    (out : ConsumerOutcome) (recheck : List Nat)
    (h : invalidate dEpoch nEpoch held presented edges changed = some (out, recheck)) :
    out = .open := by
  unfold invalidate at h
  split at h
  · contradiction
  · exact (Prod.mk.inj (Option.some.inj h)).1.symm

theorem invalidation_retains_downstream_recheck (dEpoch nEpoch : Nat)
    (held presented : Context) (edges : Nat → List Nat) (changed : List Nat)
    (out : ConsumerOutcome) (recheck : List Nat) (s target : Nat)
    (h : invalidate dEpoch nEpoch held presented edges changed = some (out, recheck))
    (hs : s ∈ changed) (hedge : target ∈ edges s) :
    target ∈ recheck := by
  unfold invalidate at h
  split at h
  · contradiction
  · have hrec : GuardedDecomposition.propagate edges changed = recheck :=
      (Prod.mk.inj (Option.some.inj h)).2
    rw [← hrec]
    exact GuardedDecomposition.dependency_is_marked_for_recheck edges changed s target hs hedge

end QCore.PremiseFlowConsumer
