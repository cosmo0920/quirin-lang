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

import QCore.ArmObligations
import QCore.DestroyerHelperComposition

/-!
# Card `SCHED-DESTROYER-PREMISES`: `mk_http_thread_destroy`'s scheduler premises are Open source truth on every row resting on it

Conformance Lean 4 model bridging:
- `QCore.ArmObligations` (`crates/qcore-c-gateway/src/arm_obligations.rs`,
  row-grain obligation carriage and open-obligation fail-closedness),
- `QCore.DestroyerHelperComposition` (gateway rule 51 /
  `RULE50-CONSUMER-COMPOSITION`, which removes `scheduler_callback_footprint`
  only by composing `mk_thread_destroy`'s `cb_destroy` member invocation over a
  closed empty run set), and
- `crates/qcore-c-gateway/src/contract_dependencies.rs` (transitive
  declaration reachability for direct and indirect consumers, and isolation of
  non-reaching rows).

## Modelled invariants

1. **Seven open source-truth premises**: after rule 51 replaces
   `scheduler_callback_footprint` with closed-empty helper composition, the
   seven remaining premises on `mk_http_thread_destroy`
   (`scheduler_exact_parent_embedding`, `scheduler_tls_params_owned`,
   `scheduler_callee_live`, `scheduler_borrowed_chain_live`,
   `scheduler_valid_membership`, `scheduler_no_later_alias_use`,
   `scheduler_valgrind_request_neutral`) remain Open source truth.
2. **Explicit propagation, never silently dropped**: every row whose derivation
   reaches `mk_http_thread_destroy` (directly or transitively through an
   in-unit summary) carries every one of those seven premises explicitly.
3. **Open-obligation fail-closedness**: under any outer-runtime scenario whose
   envelope does not cover every premise of the destroyer, the uncovered
   premise is carried as an `Obligation.open`, forcing the row's verdict out of
   `Safe` (`Safe → Unknown`, `Unsafe` preserved, never improved).
4. **Non-reaching row isolation**: a row in the same translation unit whose
   derivation does not reach the destroyer carries none of the destroyer's
   declaration-attributed premises or open obligations and keeps its verdict.
5. **Rule 51 helper-composition gate**: removing `scheduler_callback_footprint`
   is sound only when `mk_thread_destroy`'s `cb_destroy` run set is closed
   empty (`RunSet.closed []`); unread, open, or non-empty run sets refuse
   (`Unknown`, never `Safe`).

No `sorry`, no project axioms, and no reliance on `String.lt == List.lt`.
-/

namespace QCore.SchedDestroyerPremises

open QCore.ArmObligations
open QCore.DestroyerHelperComposition

-- ============================================================================
-- 1. The seven open source-truth premises of `mk_http_thread_destroy`
-- ============================================================================

/-- The seven scheduler destroyer premises that remain Open source truth on
`mk_http_thread_destroy` after `RULE50-CONSUMER-COMPOSITION` (gateway rule 51)
replaced `scheduler_callback_footprint` with closed-empty composition of
`mk_thread_destroy`'s `cb_destroy` invocation. -/
inductive SchedPremise where
  | exactParentEmbedding
  | tlsParamsOwned
  | calleeLive
  | borrowedChainLive
  | validMembership
  | noLaterAliasUse
  | valgrindRequestNeutral
  deriving DecidableEq, Repr

/-- Canonical contract identifier for each open scheduler premise. -/
def SchedPremise.atomName : SchedPremise → String
  | .exactParentEmbedding => "scheduler_exact_parent_embedding"
  | .tlsParamsOwned => "scheduler_tls_params_owned"
  | .calleeLive => "scheduler_callee_live"
  | .borrowedChainLive => "scheduler_borrowed_chain_live"
  | .validMembership => "scheduler_valid_membership"
  | .noLaterAliasUse => "scheduler_no_later_alias_use"
  | .valgrindRequestNeutral => "scheduler_valgrind_request_neutral"

/-- The complete list of all seven open source-truth premises. -/
def allSchedPremises : List SchedPremise := [
  .exactParentEmbedding,
  .tlsParamsOwned,
  .calleeLive,
  .borrowedChainLive,
  .validMembership,
  .noLaterAliasUse,
  .valgrindRequestNeutral
]

theorem allSchedPremises_length : allSchedPremises.length = 7 := rfl

theorem mem_allSchedPremises (p : SchedPremise) : p ∈ allSchedPremises := by
  cases p <;> decide

theorem atomName_injective (p q : SchedPremise) (h : p.atomName = q.atomName) : p = q := by
  cases p <;> cases q <;> simp [SchedPremise.atomName] at h <;> rfl

/-- The destroyer's declaration name and its rule-51 composed helper name. -/
def destroyerDecl : String := "mk_http_thread_destroy"
def helperDecl : String := "mk_thread_destroy"

-- ============================================================================
-- 2. Outer-runtime envelope coverage and obligation encoding
-- ============================================================================

/-- An outer-runtime envelope lists the scheduler premises it explicitly
covers. An empty envelope (no covering outer contract) leaves all seven
premises uncovered. -/
abbrev Envelope := List SchedPremise

/-- Whether `env` covers premise `p`. -/
def Envelope.covers (env : Envelope) (p : SchedPremise) : Bool :=
  env.contains p

/-- Whether `env` covers every one of the seven scheduler premises. -/
def Envelope.coversAll (env : Envelope) : Bool :=
  allSchedPremises.all env.covers

/-- Obligation emitted for one scheduler premise under `env`:
- when `env` covers `p`, it is carried as a named `Obligation.premise`;
- when `env` does not cover `p`, it is carried as an `Obligation.open`
  (keeping every resting row out of `Safe`). -/
def premiseObligation (env : Envelope) (p : SchedPremise) : Obligation :=
  if env.covers p then .premise p.atomName else .open p.atomName

/-- The full carried obligation list for `mk_http_thread_destroy` under `env`:
every one of the seven premises is always present (either as a covered premise
or as an open obligation) — none is ever silently dropped. -/
def destroyerCarried (env : Envelope) : Carried :=
  allSchedPremises.map (premiseObligation env)

theorem destroyerCarried_preserves_all_seven (env : Envelope) (p : SchedPremise) :
    premiseObligation env p ∈ destroyerCarried env := by
  exact List.mem_map_of_mem (mem_allSchedPremises p)

theorem uncovered_premise_is_open (env : Envelope) (p : SchedPremise)
    (huncov : env.covers p = false) :
    Obligation.open p.atomName ∈ destroyerCarried env := by
  have hmem := destroyerCarried_preserves_all_seven env p
  simpa [premiseObligation, huncov] using hmem

theorem uncovered_premise_makes_hasOpen_true (env : Envelope) (p : SchedPremise)
    (huncov : env.covers p = false) :
    hasOpen (destroyerCarried env) = true := by
  simp only [hasOpen, List.any_eq_true]
  exact ⟨.open p.atomName, uncovered_premise_is_open env p huncov, rfl⟩

theorem empty_envelope_hasOpen : hasOpen (destroyerCarried []) = true := by
  exact uncovered_premise_makes_hasOpen_true [] .exactParentEmbedding rfl

theorem full_envelope_hasOpen_false (env : Envelope) (hfull : env.coversAll = true) :
    hasOpen (destroyerCarried env) = false := by
  rw [Bool.eq_false_iff]
  intro hopen
  simp only [hasOpen, destroyerCarried, List.any_map, List.any_eq_true] at hopen
  obtain ⟨p, hp, hcomp⟩ := hopen
  have hcov : env.covers p = true := List.all_eq_true.mp hfull p hp
  simp [Function.comp, premiseObligation, hcov, Obligation.isOpen] at hcomp

theorem coversAll_iff_not_hasOpen (env : Envelope) :
    env.coversAll = true ↔ hasOpen (destroyerCarried env) = false := by
  constructor
  · exact full_envelope_hasOpen_false env
  · intro hno
    simp only [Envelope.coversAll, List.all_eq_true]
    intro p _
    cases hc : env.covers p with
    | true => rfl
    | false =>
      have hopen := uncovered_premise_makes_hasOpen_true env p hc
      rw [hopen] at hno
      cases hno

-- ============================================================================
-- 3. Rule 51 helper-composition gate (replacing `scheduler_callback_footprint`)
-- ============================================================================

/-- Obligation emitted by rule 51's composition of `mk_thread_destroy`'s
`cb_destroy` member invocation over `cbRunSet`:
- closed empty (`RunSet.closed []`) discharges the callback footprint under
  the closed-world premise `P-CG22-MEMBER-CLOSED-WORLD`;
- any other run set (`unread`, `opened`, or `closed (c :: cs)`) leaves an open
  obligation, keeping the resting row out of `Safe`. -/
def helperCompositionObligation (cbRunSet : RunSet) : Obligation :=
  if invokesNothing cbRunSet then
    .premise "P-CG22-MEMBER-CLOSED-WORLD"
  else
    .open "rule51_cb_destroy_not_closed_empty"

theorem helperComposition_closed_empty_not_open :
    (helperCompositionObligation (.closed [])).isOpen = false := rfl

theorem helperComposition_unread_is_open :
    (helperCompositionObligation .unread).isOpen = true := rfl

theorem helperComposition_opened_is_open :
    (helperCompositionObligation .opened).isOpen = true := rfl

theorem helperComposition_nonempty_is_open (c : String) (cs : List String) :
    (helperCompositionObligation (.closed (c :: cs))).isOpen = true := rfl

/-- Combined carried obligations for a call reaching `mk_http_thread_destroy`
under outer envelope `env` and rule-51 callback run set `cbRunSet`. -/
def combinedDestroyerCarried (env : Envelope) (cbRunSet : RunSet) : Carried :=
  helperCompositionObligation cbRunSet :: destroyerCarried env

theorem combined_hasOpen_of_uncovered_premise (env : Envelope) (cbRunSet : RunSet)
    (p : SchedPremise) (huncov : env.covers p = false) :
    hasOpen (combinedDestroyerCarried env cbRunSet) = true := by
  simp only [combinedDestroyerCarried, hasOpen, List.any_cons]
  have h := uncovered_premise_makes_hasOpen_true env p huncov
  simp [hasOpen] at h
  simp [h]

theorem combined_hasOpen_of_non_closed_empty_cb (env : Envelope) (cbRunSet : RunSet)
    (hcb : invokesNothing cbRunSet = false) :
    hasOpen (combinedDestroyerCarried env cbRunSet) = true := by
  simp [combinedDestroyerCarried, hasOpen, helperCompositionObligation, hcb, Obligation.isOpen]

-- ============================================================================
-- 4. Declaration-grain reachability and row application
-- ============================================================================

/-- One unit's call-graph reachability relation to `mk_http_thread_destroy`,
modelling `contract_dependencies::attribution::reaching` and
`arm_obligations::FrameCarriage::row`. -/
structure UnitReach where
  /-- Direct callers of `mk_http_thread_destroy` (e.g., `sched_thread_cleanup`). -/
  directCallers : List String
  /-- In-unit call edges `(caller, callee)` for transitive summary closure. -/
  inUnitEdges : List (String × String)
  deriving DecidableEq, Repr

/-- Bounded transitive reachability of `mk_http_thread_destroy` from `fnName`
within `fuel` hops. -/
def UnitReach.reaches (g : UnitReach) : Nat → String → Bool
  | 0, fnName => g.directCallers.contains fnName
  | fuel + 1, fnName =>
    g.directCallers.contains fnName ||
    g.inUnitEdges.any (fun e => e.1 == fnName && g.reaches fuel e.2)

/-- Applying `mk_http_thread_destroy`'s declaration-attributed obligations to
row `r` of function `fnName`:
- if `fnName` reaches `mk_http_thread_destroy` (directly or transitively),
  `r` receives `combinedDestroyerCarried env cbRunSet` via `ArmObligations.apply`;
- if `fnName` does NOT reach `mk_http_thread_destroy`, `r` is untouched. -/
def applySchedRow (g : UnitReach) (fuel : Nat) (env : Envelope) (cbRunSet : RunSet)
    (fnName : String) (r : Row) : Row :=
  if g.reaches fuel fnName then
    apply (combinedDestroyerCarried env cbRunSet) r
  else
    r

/-- Every direct caller reaches the destroyer at any fuel. -/
theorem direct_caller_reaches (g : UnitReach) (fuel : Nat) (fnName : String)
    (hdir : g.directCallers.contains fnName = true) :
    g.reaches fuel fnName = true := by
  cases fuel with
  | zero => exact hdir
  | succ n => simp only [UnitReach.reaches, hdir, Bool.true_or]

/-- One-hop transitive propagation: if `caller` calls `callee` in-unit and
`callee` reaches the destroyer in `fuel` hops, then `caller` reaches it in
`fuel + 1` hops. -/
theorem transitive_caller_reaches (g : UnitReach) (fuel : Nat) (caller callee : String)
    (hedge : (caller, callee) ∈ g.inUnitEdges)
    (hcallee : g.reaches fuel callee = true) :
    g.reaches (fuel + 1) caller = true := by
  simp only [UnitReach.reaches, Bool.or_eq_true, List.any_eq_true]
  right
  exact ⟨(caller, callee), hedge, by simp [hcallee]⟩

/-- Every reaching row carries all seven scheduler premises (never silently dropped). -/
theorem reaching_row_carries_all_seven_premises (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hreach : g.reaches fuel fnName = true) (p : SchedPremise) :
    premiseObligation env p ∈ (applySchedRow g fuel env cbRunSet fnName r).carried := by
  simp only [applySchedRow, hreach, ite_true]
  exact (the_row_carries_every_obligation (combinedDestroyerCarried env cbRunSet) r).1
    (premiseObligation env p)
    (List.mem_cons_of_mem _ (destroyerCarried_preserves_all_seven env p))

/-- Every reaching row also carries the rule-51 helper-composition obligation. -/
theorem reaching_row_carries_helper_composition (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hreach : g.reaches fuel fnName = true) :
    helperCompositionObligation cbRunSet ∈
      (applySchedRow g fuel env cbRunSet fnName r).carried := by
  simp only [applySchedRow, hreach, ite_true]
  exact (the_row_carries_every_obligation (combinedDestroyerCarried env cbRunSet) r).1
    (helperCompositionObligation cbRunSet)
    (List.mem_cons_self ..)

/-- Fail-closed: if ANY of the seven scheduler premises is uncovered by `env`,
every reaching row is kept out of `Safe` (even if its base verdict was `Safe`). -/
theorem reaching_row_uncovered_premise_never_safe (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hreach : g.reaches fuel fnName = true)
    (p : SchedPremise) (huncov : env.covers p = false) :
    (applySchedRow g fuel env cbRunSet fnName r).verdict ≠ .safe := by
  simp only [applySchedRow, hreach, ite_true]
  exact an_open_obligation_is_never_safe (combinedDestroyerCarried env cbRunSet) r
    (combined_hasOpen_of_uncovered_premise env cbRunSet p huncov)

/-- Fail-closed under empty outer-runtime envelope: every reaching row moves
out of `Safe` (matching `Safe -> Unknown` in every loaded outer-runtime
scenario). -/
theorem reaching_row_empty_envelope_moves_safe_to_unknown (g : UnitReach) (fuel : Nat)
    (cbRunSet : RunSet) (fnName : String) (carried0 : Carried)
    (hreach : g.reaches fuel fnName = true) :
    (applySchedRow g fuel [] cbRunSet fnName ⟨.safe, carried0⟩).verdict = .unknown := by
  simp only [applySchedRow, hreach, ite_true, apply]
  have hopen : hasOpen (combinedDestroyerCarried [] cbRunSet) = true :=
    combined_hasOpen_of_uncovered_premise [] cbRunSet .exactParentEmbedding rfl
  simp [hopen, Verdict.join]

/-- Fail-closed under rule 51: if `mk_thread_destroy`'s `cb_destroy` run set is
not closed empty, every reaching row is kept out of `Safe` even when `env`
covers all seven premises. -/
theorem reaching_row_non_closed_empty_cb_never_safe (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hreach : g.reaches fuel fnName = true)
    (hcb : invokesNothing cbRunSet = false) :
    (applySchedRow g fuel env cbRunSet fnName r).verdict ≠ .safe := by
  simp only [applySchedRow, hreach, ite_true]
  exact an_open_obligation_is_never_safe (combinedDestroyerCarried env cbRunSet) r
    (combined_hasOpen_of_non_closed_empty_cb env cbRunSet hcb)

/-- Monotonicity: applying scheduler destroyer obligations never improves a
row's verdict (`Safe < Pending < Unknown < Unsafe`), and preserves `Unsafe`. -/
theorem applySchedRow_never_improves (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row) :
    r.verdict.rank ≤ (applySchedRow g fuel env cbRunSet fnName r).verdict.rank := by
  unfold applySchedRow
  split
  · exact the_carriage_never_improves (combinedDestroyerCarried env cbRunSet) r
  · exact Nat.le_refl _

theorem applySchedRow_preserves_unsafe (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (carried0 : Carried) :
    (applySchedRow g fuel env cbRunSet fnName ⟨.«unsafe», carried0⟩).verdict = .«unsafe» := by
  unfold applySchedRow
  split
  · simp only [apply]
    split <;> rfl
  · rfl

/-- Non-reaching row isolation: a function in the same translation unit whose
derivation does not reach `mk_http_thread_destroy` is completely unaffected
(its verdict and carried obligations are unchanged). -/
theorem non_reaching_row_unaffected (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hno : g.reaches fuel fnName = false) :
    applySchedRow g fuel env cbRunSet fnName r = r := by
  simp [applySchedRow, hno]

/-- Well-formedness preservation: `applySchedRow` preserves `Row.wellFormed`
on every row of the translation unit (reaching or non-reaching). -/
theorem applySchedRow_preserves_wellFormed (g : UnitReach) (fuel : Nat)
    (env : Envelope) (cbRunSet : RunSet) (fnName : String) (r : Row)
    (hwf : r.wellFormed) :
    (applySchedRow g fuel env cbRunSet fnName r).wellFormed := by
  unfold applySchedRow
  split
  · exact the_carriage_keeps_rows_well_formed (combinedDestroyerCarried env cbRunSet) r hwf
  · exact hwf

-- ============================================================================
-- 5. Concrete conformance witness
-- ============================================================================

/-- Concrete Monkey-shaped translation unit graph:
- `sched_thread_cleanup` calls `mk_http_thread_destroy` directly,
- `mk_sched_threads_destroy_conn` calls `mk_http_thread_destroy` directly,
- `worker_shutdown` calls `sched_thread_cleanup` transitively,
- `unrelated_alloc_free` does not reach `mk_http_thread_destroy`. -/
def sampleGraph : UnitReach := {
  directCallers := ["sched_thread_cleanup", "mk_sched_threads_destroy_conn"]
  inUnitEdges := [("worker_shutdown", "sched_thread_cleanup")]
}

/-- Concrete end-to-end conformance witness for `SCHED-DESTROYER-PREMISES`. -/
theorem concrete_sched_destroyer_premises_witness :
    -- 1. Direct caller under empty envelope moves Safe -> Unknown.
    (applySchedRow sampleGraph 2 [] (.closed []) "sched_thread_cleanup" ⟨.safe, []⟩).verdict = .unknown ∧
    -- 2. Transitive caller under empty envelope moves Safe -> Unknown.
    (applySchedRow sampleGraph 2 [] (.closed []) "worker_shutdown" ⟨.safe, []⟩).verdict = .unknown ∧
    -- 3. Non-reaching row in the same unit stays Safe with empty obligations.
    applySchedRow sampleGraph 2 [] (.closed []) "unrelated_alloc_free" ⟨.safe, []⟩ = ⟨.safe, []⟩ ∧
    -- 4. Full envelope + closed empty cb_destroy keeps direct & transitive rows Safe.
    (applySchedRow sampleGraph 2 allSchedPremises (.closed []) "sched_thread_cleanup" ⟨.safe, []⟩).verdict = .safe ∧
    (applySchedRow sampleGraph 2 allSchedPremises (.closed []) "worker_shutdown" ⟨.safe, []⟩).verdict = .safe ∧
    -- 5. Full envelope + non-empty cb_destroy run set refuses (Safe -> Unknown).
    (applySchedRow sampleGraph 2 allSchedPremises (.closed ["custom_cb"]) "sched_thread_cleanup" ⟨.safe, []⟩).verdict = .unknown ∧
    -- 6. Partial envelope (missing one premise) still refuses (Safe -> Unknown).
    (applySchedRow sampleGraph 2 (allSchedPremises.tail) (.closed []) "mk_sched_threads_destroy_conn" ⟨.safe, []⟩).verdict = .unknown := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.SchedDestroyerPremises
