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

import QCore.CallbackContracts

/-!
# Libevent debug and count query lock callbacks (card `W46-LIBEVENT-DEBUG-GETTER-CALLBACKS`)

Formalizes the fail-closed conformance boundary for
`W46-LIBEVENT-DEBUG-GETTER-CALLBACKS`: the eight Libevent debug/setup getters
and base count/priority queries (`event_get_events`, `event_get_priority`,
`event_get_fd`, `event_get_base`, `event_get_callback`,
`event_get_callback_arg`, `event_base_get_num_events`,
`event_base_get_npriorities`) cannot receive unconditional neutral custody
declarations because their debug-setup (`event_debug_assert_is_setup_`) or
locking path can invoke configured lock/unlock callbacks
(`evthread_lock_callbacks.lock`, `evthread_lock_callbacks.unlock`, or an opaque
lock callback slot).

A call to one of these queries may certify `AnalysisStatus.safe` **only** when:
1. the query callee has an explicit contract in force; and
2. both its lock and unlock callback closures decide as
   `QCore.CallbackContracts.Decision.identity` — either via a checked
   run-level configuration binding proving the closed callback set is empty
   (lock callbacks excluded), or via a closed non-empty set in which every
   configured callback candidate is contracted borrowed/no-custody-effect.

Whenever **any** of these conditions fails — an undeclared query, an open lock
or unlock callback configuration, an empty unit-only closure without run-level
facts, an uncontracted callback candidate, or a custody-effectful/releasing
callback candidate — the query call fails closed to `AnalysisStatus.unknown`
and blocks `AnalysisStatus.safe` in any enclosing caller.

Corresponds to:
* `crates/qcore-c-gateway/src/callback_contracts.rs`
  (`CandidateClass`, `Decision`, `classify`, `decide`, `decide_run`)
* `crates/qcore-c-gateway/src/member_run_facts.rs`
  (`RunMemberFacts::decides`, `RunMemberFacts::closure`)
* `crates/qcore-c-gateway/src/legacy_callback_route.rs`
  (`Parser::member_candidates`, `CallbackClause::MemberInvoked`)
* `crates/qcore-c-gateway/tests/w46_libevent_debug_getter_callbacks.rs`
-/

namespace QCore.W46LibeventDebugGetterCallbacks

open QCore.CallbackContracts

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Libevent debug/count query inventory and lock callback closures -/

/-- The eight Libevent debug-setup getters and base count/priority queries
    declined from unconditional neutral custody in W46. -/
inductive LibeventGetter where
  | eventGetEvents
  | eventGetPriority
  | eventGetFd
  | eventGetBase
  | eventGetCallback
  | eventGetCallbackArg
  | eventBaseGetNumEvents
  | eventBaseGetNpriorities
  deriving DecidableEq, Repr

/-- Effect classification of a configured lock/unlock callback candidate
    (mirrors `callback_contracts::classify`). -/
inductive LockCallbackClass where
  /-- No contract in force (undeclared, withdrawn, or foreign-unit `static`). -/
  | uncontracted
  /-- Contracted borrowed/no-custody-effect: all parameters `resource_borrowed`,
      `resource_return_none()`, no side-clause custody effects. -/
  | borrowedNoCustody
  /-- Custody-effectful: releases/consumes/stores a resource or returns owned. -/
  | custodyEffectful
  /-- Releases an element parameter (admissible only in a releasing registry,
      never at a lock callback invocation). -/
  | releasesElement
  deriving DecidableEq, Repr

/-- Projection into `QCore.CallbackContracts.CandidateClass`. -/
def toCandidateClass : LockCallbackClass → CandidateClass
  | .uncontracted => .missing
  | .borrowedNoCustody => .identity
  | .custodyEffectful => .effectful
  | .releasesElement => .releasesElement

/-- Result of closing a configured lock/unlock callback member or opaque slot. -/
inductive LockCallbackClosure where
  /-- Open configuration: opaque setter formal, unread unit, defined opaque
      record, unregistered slot, or unresolved function pointer. -/
  | openConfig
  /-- Closed set of callback candidates. -/
  | closed (candidates : List LockCallbackClass)
  deriving DecidableEq, Repr

/-- Decision of one lock/unlock callback closure, delegating to
    `QCore.CallbackContracts.decide` (non-registry invocation: `elements = false`). -/
def closureDecision (runClosedEmptyAllowed : Bool) : LockCallbackClosure → Decision
  | .openConfig => .refused
  | .closed [] =>
      if runClosedEmptyAllowed then .identity else .refused
  | .closed cs =>
      QCore.CallbackContracts.decide false (cs.map toCandidateClass) false

/-- A call site to one of the Libevent debug/count queries. -/
structure LibeventGetterCall where
  /-- Which Libevent debug getter or base count/priority query is called. -/
  getter : LibeventGetter
  /-- Whether the getter callee has an explicit contract in force. -/
  declaredContract : Bool
  /-- Closure of the configured `lock` callback member/slot. -/
  lockCallback : LockCallbackClosure
  /-- Closure of the configured `unlock` callback member/slot. -/
  unlockCallback : LockCallbackClosure
  /-- Whether run-level pre-pass facts (`RunMemberFacts`) are installed,
      permitting a closed empty callback set to discharge as zero invocations
      (checked configuration binding excluding lock callbacks). -/
  runClosedEmptyAllowed : Bool
  deriving DecidableEq, Repr

/-- Fail-closed verdict of a Libevent debug/count query call site. -/
def getterCallStatus (g : LibeventGetterCall) : AnalysisStatus :=
  if !g.declaredContract then .unknown
  else
    match closureDecision g.runClosedEmptyAllowed g.lockCallback,
          closureDecision g.runClosedEmptyAllowed g.unlockCallback with
    | .identity, .identity => .safe
    | _, _ => .unknown

/-- Verdict of an enclosing caller function with local status `baseStatus`
    that invokes the Libevent getter `g`. -/
def callerStatus (baseStatus : AnalysisStatus) (g : LibeventGetterCall) : AnalysisStatus :=
  joinStatus baseStatus (getterCallStatus g)

/-! ## 3. Helper lemmas on `closureDecision` -/

theorem closureDecision_open (r : Bool) :
    closureDecision r .openConfig = .refused := rfl

theorem closureDecision_unit_empty :
    closureDecision false (.closed []) = .refused := rfl

theorem closureDecision_run_empty :
    closureDecision true (.closed []) = .identity := rfl

theorem closureDecision_uncontracted (r : Bool) (cs : List LockCallbackClass)
    (hmem : LockCallbackClass.uncontracted ∈ cs) :
    closureDecision r (.closed cs) = .refused := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have hmap : CandidateClass.missing ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.uncontracted, hmem, rfl⟩
    have hany : ((c :: rest).map toCandidateClass).any (· == .missing) = true :=
      List.any_eq_true.mpr ⟨.missing, hmap, by decide⟩
    change QCore.CallbackContracts.decide false ((c :: rest).map toCandidateClass) false = .refused
    unfold QCore.CallbackContracts.decide
    rw [hany]
    simp

theorem closureDecision_effectful (r : Bool) (cs : List LockCallbackClass)
    (hmem : LockCallbackClass.custodyEffectful ∈ cs) :
    closureDecision r (.closed cs) = .refused := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have hmap : CandidateClass.effectful ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.custodyEffectful, hmem, rfl⟩
    have hany : ((c :: rest).map toCandidateClass).any
        (fun x => x == .effectful || (!false && x == .releasesElement)) = true :=
      List.any_eq_true.mpr ⟨.effectful, hmap, by decide⟩
    change QCore.CallbackContracts.decide false ((c :: rest).map toCandidateClass) false = .refused
    unfold QCore.CallbackContracts.decide
    rw [hany]
    simp

theorem closureDecision_releasing (r : Bool) (cs : List LockCallbackClass)
    (hmem : LockCallbackClass.releasesElement ∈ cs) :
    closureDecision r (.closed cs) = .refused := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have hmap : CandidateClass.releasesElement ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.releasesElement, hmem, rfl⟩
    have hany : ((c :: rest).map toCandidateClass).any
        (fun x => x == .effectful || (!false && x == .releasesElement)) = true :=
      List.any_eq_true.mpr ⟨.releasesElement, hmap, by decide⟩
    change QCore.CallbackContracts.decide false ((c :: rest).map toCandidateClass) false = .refused
    unfold QCore.CallbackContracts.decide
    rw [hany]
    simp

theorem closureDecision_all_borrowed (r : Bool) (cs : List LockCallbackClass)
    (hne : cs ≠ []) (hall : ∀ c ∈ cs, c = .borrowedNoCustody) :
    closureDecision r (.closed cs) = .identity := by
  cases cs with
  | nil => exact absurd rfl hne
  | cons c rest =>
    have hmap_all : ∀ x ∈ (c :: rest).map toCandidateClass, x = .identity := by
      intro x hx
      rcases List.mem_map.mp hx with ⟨y, hy, rfl⟩
      rw [hall y hy]
      rfl
    have hno_miss : ((c :: rest).map toCandidateClass).any (· == .missing) = false := by
      cases h : ((c :: rest).map toCandidateClass).any (· == .missing) with
      | false => rfl
      | true =>
        rcases List.any_eq_true.mp h with ⟨x, hx, hxeq⟩
        rw [hmap_all x hx] at hxeq
        cases hxeq
    have hno_eff : ((c :: rest).map toCandidateClass).any
        (fun x => x == .effectful || (!false && x == .releasesElement)) = false := by
      cases h : ((c :: rest).map toCandidateClass).any
          (fun x => x == .effectful || (!false && x == .releasesElement)) with
      | false => rfl
      | true =>
        rcases List.any_eq_true.mp h with ⟨x, hx, hxeq⟩
        rw [hmap_all x hx] at hxeq
        cases hxeq
    have hall_id : ((c :: rest).map toCandidateClass).all (· == .identity) = true := by
      apply List.all_eq_true.mpr
      intro x hx
      rw [hmap_all x hx]
      rfl
    change QCore.CallbackContracts.decide false ((c :: rest).map toCandidateClass) false = .identity
    unfold QCore.CallbackContracts.decide
    rw [hno_miss, hno_eff, hall_id]
    simp

/-! ## 4. Fail-closed refusal theorems -/

/-- An undeclared Libevent debug/count getter fails closed to `unknown`. -/
theorem undeclared_getter_blocks_safe (g : LibeventGetterCall)
    (h : g.declaredContract = false) :
    getterCallStatus g = .unknown := by
  simp [getterCallStatus, h]

/-- An open `lock` callback configuration fails closed to `unknown`. -/
theorem open_lock_callback_blocks_safe (g : LibeventGetterCall)
    (h : g.lockCallback = .openConfig) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract <;> simp [getterCallStatus, hdecl, h, closureDecision]

/-- An open `unlock` callback configuration fails closed to `unknown`. -/
theorem open_unlock_callback_blocks_safe (g : LibeventGetterCall)
    (h : g.unlockCallback = .openConfig) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract
  · simp [getterCallStatus, hdecl]
  · simp [getterCallStatus, hdecl, h, closureDecision]

/-- An empty lock callback closure at unit scope (without run-level pre-pass
    facts) fails closed to `unknown`. -/
theorem unit_empty_lock_callback_blocks_safe (g : LibeventGetterCall)
    (hrun : g.runClosedEmptyAllowed = false)
    (hempty : g.lockCallback = .closed []) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract <;> simp [getterCallStatus, hdecl, hrun, hempty, closureDecision]

/-- Any uncontracted candidate in the `lock` callback closure fails closed. -/
theorem uncontracted_lock_callback_blocks_safe (g : LibeventGetterCall)
    (cs : List LockCallbackClass)
    (hlock : g.lockCallback = .closed cs)
    (hmem : LockCallbackClass.uncontracted ∈ cs) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract
  · simp [getterCallStatus, hdecl]
  · have hdec := closureDecision_uncontracted g.runClosedEmptyAllowed cs hmem
    simp [getterCallStatus, hdecl, hlock, hdec]

/-- Any custody-effectful candidate in the `lock` callback closure fails closed. -/
theorem effectful_lock_callback_blocks_safe (g : LibeventGetterCall)
    (cs : List LockCallbackClass)
    (hlock : g.lockCallback = .closed cs)
    (hmem : LockCallbackClass.custodyEffectful ∈ cs) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract
  · simp [getterCallStatus, hdecl]
  · have hdec := closureDecision_effectful g.runClosedEmptyAllowed cs hmem
    simp [getterCallStatus, hdecl, hlock, hdec]

/-- Any element-releasing candidate in the `lock` callback closure fails closed. -/
theorem releasing_lock_callback_blocks_safe (g : LibeventGetterCall)
    (cs : List LockCallbackClass)
    (hlock : g.lockCallback = .closed cs)
    (hmem : LockCallbackClass.releasesElement ∈ cs) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract
  · simp [getterCallStatus, hdecl]
  · have hdec := closureDecision_releasing g.runClosedEmptyAllowed cs hmem
    simp [getterCallStatus, hdecl, hlock, hdec]

/-- Any uncontracted or effectful candidate in the `unlock` callback closure
    also fails closed even when `lock` is neutral. -/
theorem effectful_unlock_callback_blocks_safe (g : LibeventGetterCall)
    (cs : List LockCallbackClass)
    (hunlock : g.unlockCallback = .closed cs)
    (hmem : LockCallbackClass.custodyEffectful ∈ cs) :
    getterCallStatus g = .unknown := by
  cases hdecl : g.declaredContract
  · simp [getterCallStatus, hdecl]
  · have hdec := closureDecision_effectful g.runClosedEmptyAllowed cs hmem
    simp [getterCallStatus, hdecl, hunlock, hdec]

/-- Any getter call that evaluates to `unknown` blocks `safe` in any enclosing
    caller regardless of the caller's local status. -/
theorem unknown_getter_caller_never_safe (base : AnalysisStatus) (g : LibeventGetterCall)
    (h : getterCallStatus g = .unknown) :
    callerStatus base g ≠ .safe := by
  simp [callerStatus, h]
  exact joinStatus_unknown_never_safe base

/-! ## 5. Positive controls, characterization, and custody preservation -/

/-- Checked configuration binding excluding lock callbacks: a declared getter
    with run-level closed empty lock and unlock closures certifies `safe`. -/
theorem run_closed_empty_lock_callbacks_certifies_safe (g : LibeventGetterCall)
    (hdecl : g.declaredContract = true)
    (hrun : g.runClosedEmptyAllowed = true)
    (hlock : g.lockCallback = .closed [])
    (hunlock : g.unlockCallback = .closed []) :
    getterCallStatus g = .safe := by
  simp [getterCallStatus, hdecl, hrun, hlock, hunlock, closureDecision]

/-- Closed non-empty lock and unlock callback sets where every candidate is
    contracted borrowed/no-custody-effect certify `safe`. -/
theorem contracted_borrowed_lock_callbacks_certifies_safe (g : LibeventGetterCall)
    (lcs ucs : List LockCallbackClass)
    (hdecl : g.declaredContract = true)
    (hlock : g.lockCallback = .closed lcs)
    (hunlock : g.unlockCallback = .closed ucs)
    (hlne : lcs ≠ [])
    (hune : ucs ≠ [])
    (hlall : ∀ c ∈ lcs, c = .borrowedNoCustody)
    (huall : ∀ c ∈ ucs, c = .borrowedNoCustody) :
    getterCallStatus g = .safe := by
  have hl := closureDecision_all_borrowed g.runClosedEmptyAllowed lcs hlne hlall
  have hu := closureDecision_all_borrowed g.runClosedEmptyAllowed ucs hune huall
  simp [getterCallStatus, hdecl, hlock, hunlock, hl, hu]

/-- Exact necessary and sufficient characterization of `getterCallStatus g = .safe`. -/
theorem safe_iff_declared_and_both_callbacks_identity (g : LibeventGetterCall) :
    getterCallStatus g = .safe ↔
      g.declaredContract = true ∧
      closureDecision g.runClosedEmptyAllowed g.lockCallback = .identity ∧
      closureDecision g.runClosedEmptyAllowed g.unlockCallback = .identity := by
  constructor
  · intro h
    cases hdecl : g.declaredContract with
    | false =>
      simp [getterCallStatus, hdecl] at h
    | true =>
      simp [getterCallStatus, hdecl] at h
      cases hl : closureDecision g.runClosedEmptyAllowed g.lockCallback <;>
        cases hu : closureDecision g.runClosedEmptyAllowed g.unlockCallback <;>
        simp [hl, hu] at h
      exact ⟨rfl, rfl, rfl⟩
  · rintro ⟨hdecl, hl, hu⟩
    simp [getterCallStatus, hdecl, hl, hu]

/-- Any finite sequence of contracted borrowed/no-custody lock and unlock
    callback invocations during a Libevent getter preserves caller custody
    (direct lift of `QCore.CallbackContracts.invocations_of_identities_are_identity`). -/
theorem contracted_borrowed_lock_callbacks_preserve_custody
    {σ : Type} (s : σ) (effects : List (σ → σ))
    (h : ∀ e ∈ effects, ∀ t, e t = t) :
    QCore.CallbackContracts.run s effects = s :=
  QCore.CallbackContracts.invocations_of_identities_are_identity s effects h

/-! ## 6. Concrete conformance witness across all eight Libevent getters -/

/-- All eight Libevent debug/count queries covered by `W46-LIBEVENT-DEBUG-GETTER-CALLBACKS`. -/
def allEightGetters : List LibeventGetter :=
  [ .eventGetEvents
  , .eventGetPriority
  , .eventGetFd
  , .eventGetBase
  , .eventGetCallback
  , .eventGetCallbackArg
  , .eventBaseGetNumEvents
  , .eventBaseGetNpriorities
  ]

theorem concrete_w46_libevent_debug_getter_callbacks_witness :
    allEightGetters.length = 8 ∧
    allEightGetters.all (fun gt =>
      getterCallStatus
        { getter := gt
        , declaredContract := false
        , lockCallback := .closed []
        , unlockCallback := .closed []
        , runClosedEmptyAllowed := true
        } == .unknown) = true ∧
    allEightGetters.all (fun gt =>
      getterCallStatus
        { getter := gt
        , declaredContract := true
        , lockCallback := .openConfig
        , unlockCallback := .closed [.borrowedNoCustody]
        , runClosedEmptyAllowed := true
        } == .unknown) = true ∧
    allEightGetters.all (fun gt =>
      getterCallStatus
        { getter := gt
        , declaredContract := true
        , lockCallback := .closed [.custodyEffectful]
        , unlockCallback := .closed [.borrowedNoCustody]
        , runClosedEmptyAllowed := true
        } == .unknown) = true ∧
    allEightGetters.all (fun gt =>
      getterCallStatus
        { getter := gt
        , declaredContract := true
        , lockCallback := .closed []
        , unlockCallback := .closed []
        , runClosedEmptyAllowed := true
        } == .safe) = true ∧
    allEightGetters.all (fun gt =>
      getterCallStatus
        { getter := gt
        , declaredContract := true
        , lockCallback := .closed [.borrowedNoCustody]
        , unlockCallback := .closed [.borrowedNoCustody]
        , runClosedEmptyAllowed := false
        } == .safe) = true := by
  decide

end QCore.W46LibeventDebugGetterCallbacks
