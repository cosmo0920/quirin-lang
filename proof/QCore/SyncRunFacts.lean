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
# Run-wide 10p / 10q census discharge facts (`QCore.SyncRunFacts`)

Abstract model of the fail-closed pre-pass discharge bridge between whole-program
`10p` (`resource_loop_owner`) and `10q` (`resource_thread_sync`) censuses and the
per-unit literal-premise gate (`crates/qcore-c-gateway/src/sync_run_facts.rs`,
`crates/qcore-c-gateway/src/legacy_literal_premise.rs`,
`crates/qcore-audit/src/sync_prepass.rs`).

Properties proved:
* `absent_facts_always_refuse`: without installed run facts, every `10p` and `10q`
  obligated call is refused.
* `empty_sites_never_discharge`: a `(caller, callee)` pair with no census site is
  never discharged.
* `any_non_discharged_site_refuses`: a single `refused` or `unresolved` site for
  `(caller, callee)` prevents discharge of that pair.
* `discharged_implies_all_sites_discharged`: a discharged pair has at least one
  site and every site recorded for it is `discharged`.
* `other_premises_not_bypassed`: discharging a `10p` or `10q` obligation never
  bypasses an unmet literal-argument or lifecycle premise on the same callee.
* `sync_run_facts_vectors_hold`: concrete decision vectors matching Rust unit tests.
-/

namespace QCore.SyncRunFacts

/-- Outcome of one whole-program census site for a `(caller, callee)` pair. -/
inductive SiteDecision where
  | discharged
  | refused
  | unresolved
  deriving DecidableEq, Repr

/-- One census site record for a `(caller, callee)` obligation. -/
structure SiteRecord where
  caller : String
  callee : String
  decision : SiteDecision
  deriving DecidableEq, Repr

/-- Whether every census site recorded for `(caller, callee)` is `discharged`,
with at least one site present. -/
def allSitesDischarged (sites : List SiteRecord) (caller callee : String) : Bool :=
  let matching := sites.filter (fun s => s.caller == caller && s.callee == callee)
  !matching.isEmpty && matching.all (fun s => s.decision == SiteDecision.discharged)

/-- Installed run-wide census facts for `10p` and `10q`. -/
structure RunFacts where
  loopOwnerSites : List SiteRecord
  threadSyncSites : List SiteRecord
  deriving DecidableEq, Repr

/-- Obligations declared on a callee. -/
structure CalleeObligations where
  hasLoopOwner : Bool
  hasThreadSync : Bool
  hasOtherUnmetPremise : Bool
  deriving DecidableEq, Repr

/-- Gate outcome for one call site in `legacy_literal_premise`. -/
inductive GateOutcome where
  | admit
  | refuseLoopOwner
  | refuseThreadSync
  | refuseOtherPremise
  deriving DecidableEq, Repr

/-- Per-call-site premise gate matching `restrict_to_declared_literals`. -/
def evalGate (facts : Option RunFacts) (ob : CalleeObligations)
    (caller callee : String) : GateOutcome :=
  if ob.hasLoopOwner then
    match facts with
    | some rf =>
      if allSitesDischarged rf.loopOwnerSites caller callee then
        if ob.hasThreadSync then
          if allSitesDischarged rf.threadSyncSites caller callee then
            if ob.hasOtherUnmetPremise then .refuseOtherPremise else .admit
          else .refuseThreadSync
        else if ob.hasOtherUnmetPremise then .refuseOtherPremise else .admit
      else .refuseLoopOwner
    | none => .refuseLoopOwner
  else if ob.hasThreadSync then
    match facts with
    | some rf =>
      if allSitesDischarged rf.threadSyncSites caller callee then
        if ob.hasOtherUnmetPremise then .refuseOtherPremise else .admit
      else .refuseThreadSync
    | none => .refuseThreadSync
  else if ob.hasOtherUnmetPremise then
    .refuseOtherPremise
  else
    .admit

theorem absent_facts_always_refuse_loop_owner
    (ob : CalleeObligations) (caller callee : String)
    (hLoop : ob.hasLoopOwner = true) :
    evalGate none ob caller callee = .refuseLoopOwner := by
  simp [evalGate, hLoop]

theorem absent_facts_always_refuse_thread_sync
    (ob : CalleeObligations) (caller callee : String)
    (hNoLoop : ob.hasLoopOwner = false)
    (hSync : ob.hasThreadSync = true) :
    evalGate none ob caller callee = .refuseThreadSync := by
  simp [evalGate, hNoLoop, hSync]

theorem empty_sites_never_discharge (caller callee : String) :
    allSitesDischarged [] caller callee = false := by
  simp [allSitesDischarged]

theorem any_non_discharged_site_refuses
    (sites : List SiteRecord) (s : SiteRecord) (caller callee : String)
    (hMem : s ∈ sites)
    (hCaller : s.caller = caller)
    (hCallee : s.callee = callee)
    (hBad : s.decision ≠ SiteDecision.discharged) :
    allSitesDischarged sites caller callee = false := by
  unfold allSitesDischarged
  have hMatch : s ∈ sites.filter (fun x => x.caller == caller && x.callee == callee) := by
    rw [List.mem_filter]
    exact ⟨hMem, by simp [hCaller, hCallee]⟩
  have hAllFalse :
      (sites.filter (fun x => x.caller == caller && x.callee == callee)).all
        (fun x => x.decision == SiteDecision.discharged) = false := by
    cases hAll :
        (sites.filter (fun x => x.caller == caller && x.callee == callee)).all
          (fun x => x.decision == SiteDecision.discharged) with
    | false => rfl
    | true =>
      rw [List.all_eq_true] at hAll
      have hDec := hAll s hMatch
      exact False.elim (hBad (beq_iff_eq.mp hDec))
  simp [hAllFalse]

theorem discharged_implies_all_sites_discharged
    (sites : List SiteRecord) (caller callee : String)
    (hOk : allSitesDischarged sites caller callee = true) :
    (∃ s ∈ sites, s.caller = caller ∧ s.callee = callee) ∧
    (∀ s ∈ sites, s.caller = caller → s.callee = callee → s.decision = SiteDecision.discharged) := by
  unfold allSitesDischarged at hOk
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff_exists_mem,
    List.all_eq_true, beq_iff_eq] at hOk
  rcases hOk with ⟨⟨s, hSMem⟩, hAll⟩
  rw [List.mem_filter] at hSMem
  rcases hSMem with ⟨hIn, hPred⟩
  simp only [Bool.and_eq_true, beq_iff_eq] at hPred
  refine ⟨⟨s, hIn, hPred.1, hPred.2⟩, ?_⟩
  intro t hTIn hTC hTE
  have hTMatch : t ∈ sites.filter (fun x => x.caller == caller && x.callee == callee) := by
    rw [List.mem_filter]
    exact ⟨hTIn, by simp [hTC, hTE]⟩
  exact hAll t hTMatch

theorem other_premises_not_bypassed
    (facts : Option RunFacts) (ob : CalleeObligations) (caller callee : String)
    (hOther : ob.hasOtherUnmetPremise = true) :
    evalGate facts ob caller callee ≠ .admit := by
  unfold evalGate
  cases hLoop : ob.hasLoopOwner <;> cases hSync : ob.hasThreadSync <;>
    cases facts with
    | none => simp [hOther]
    | some rf =>
      cases h1 : allSitesDischarged rf.loopOwnerSites caller callee <;>
        cases h2 : allSitesDischarged rf.threadSyncSites caller callee <;>
        simp [hOther, h1, h2]

theorem sync_run_facts_vectors_hold :
    let rf : RunFacts := {
      loopOwnerSites := [
        { caller := "ok_fn", callee := "flb_input_collector_pause", decision := .discharged },
        { caller := "ok_fn", callee := "flb_input_collector_pause", decision := .discharged },
        { caller := "mixed_refused", callee := "flb_input_collector_pause", decision := .discharged },
        { caller := "mixed_refused", callee := "flb_input_collector_pause", decision := .refused },
        { caller := "mixed_unresolved", callee := "flb_input_collector_resume", decision := .discharged },
        { caller := "mixed_unresolved", callee := "flb_input_collector_resume", decision := .unresolved }
      ],
      threadSyncSites := [
        { caller := "waiter", callee := "pthread_cond_wait", decision := .discharged },
        { caller := "bad_waiter", callee := "pthread_cond_wait", decision := .discharged },
        { caller := "bad_waiter", callee := "pthread_cond_wait", decision := .refused }
      ]
    }
    let loopOb : CalleeObligations := { hasLoopOwner := true, hasThreadSync := false, hasOtherUnmetPremise := false }
    let syncOb : CalleeObligations := { hasLoopOwner := false, hasThreadSync := true, hasOtherUnmetPremise := false }
    evalGate (some rf) loopOb "ok_fn" "flb_input_collector_pause" = .admit ∧
    evalGate (some rf) loopOb "mixed_refused" "flb_input_collector_pause" = .refuseLoopOwner ∧
    evalGate (some rf) loopOb "mixed_unresolved" "flb_input_collector_resume" = .refuseLoopOwner ∧
    evalGate (some rf) syncOb "waiter" "pthread_cond_wait" = .admit ∧
    evalGate (some rf) syncOb "bad_waiter" "pthread_cond_wait" = .refuseThreadSync := by
  decide

end QCore.SyncRunFacts
