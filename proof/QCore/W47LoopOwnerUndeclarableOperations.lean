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
# Loop-owner obligation confinement for collector registration and Monkey event operations (card `W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS`)

Formalizes the fail-closed conformance boundary for
`W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS` (gateway rule `10p`, contract
specification `§C04.9`):

1. **Undeclared and custody-only loop operations fail closed.** Collector
   registrations (`flb_input_set_collector_{time,event,socket,server}`),
   Monkey event-loop operations (`mk_event_{add,timeout_create,del,
   timeout_destroy}`), and undeclarable pause/resume wrappers
   (`flb_input_chunk_{protect,set_limits}`) touch loop-owned state not covered
   by `epoll_ctl` thread safety. Calling an undeclared operation or one whose
   declaration omits `requires resource_loop_owner(...)` never discharges the
   loop-owner obligation (`AnalysisStatus.unknown`, never `AnalysisStatus.safe`).

2. **Per-unit analysis without run-wide census facts fails closed.** Even when
   an operation declares `requires resource_loop_owner(p, read|mutate)`, the
   per-unit resource route derives no thread identity and rewrites every call
   under `qcore_premise_unmet__loop_owner__<callee>` unless `RunSyncFacts`
   installed on the analyzing thread explicitly discharges `(caller, callee)`.

3. **Thread-entry / loop-owner census confinement (`qcore_core::loop_owner`).**
   A site discharges only when at least one context is derived, no unresolved
   hop or yielding coroutine reaches it, every derived context fixes the
   instance mode (`nonThreaded` or `threaded`, never `either`), and every
   context's thread equals the single derived owner of that mode's loop. Any
   single cross-thread context refuses the site (`SiteDecision.refused`), and
   `RunSyncFacts` refusal is absorbing across monotonic per-unit merges.

4. **Callback-candidate withdrawal and poisoned premises.** An obligation-carrying
   declaration met as a callback candidate (function designator) is always
   withdrawn (`AnalysisStatus.unknown`), and poisoned premises withdraw every
   call site (`AnalysisStatus.unknown`).

5. **Same-owner positive control.** A declared `resource_loop_owner` operation
   whose `(caller, callee)` pair is discharged by `RunSyncFacts` (every site
   on the single derived loop owner, no refusal/unresolved) and whose custody
   and nullability obligations hold certifies `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-core/src/loop_owner.rs`
  (`Mode`, `Context`, `Owners`, `OwnerVerdict`, `derive`, `owner_verdict`)
* `crates/qcore-c-gateway/src/sync_run_facts.rs`
  (`SiteDecision`, `RunSyncFacts`, `partition_verdicts`, `merge_sets`,
   `loop_owner_discharged`)
* `crates/qcore-c-gateway/src/legacy_literal_premise.rs`
  (`LiteralPremises::loop_owner`, `LiteralPremises::withdraws_candidate`,
   `restrict_to_declared_literals`)
* `crates/qcore-c-gateway/tests/w47_loop_owner_undeclarable_operations.rs`
-/

namespace QCore.W47LoopOwnerUndeclarableOperations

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

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-! ## 2. Loop-owned operation classes and declaration status -/

/-- Operation families touching loop-owned state (`W47-LOOP-OWNER-CONTRACTS`
    and `W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS`). -/
inductive LoopOperationClass where
  /-- `flb_input_collector_{running,pause,resume,delete}` -/
  | collectorControl
  /-- `flb_input_set_collector_{time,event,socket,server}` -/
  | collectorRegistration
  /-- `mk_event_{add,timeout_create,del,timeout_destroy}` -/
  | monkeyEventOp
  /-- `flb_input_chunk_{protect,set_limits}` wrapping undeclarable pause/resume -/
  | pauseResumeWrapper
  deriving DecidableEq, Repr

/-- Whether a callee carries a `requires resource_loop_owner(...)` obligation. -/
inductive DeclarationStatus where
  /-- No contract in the environment (e.g. undeclared pause/resume wrappers). -/
  | undeclared
  /-- Custody/retention declared without `requires resource_loop_owner(...)`. -/
  | custodyOnlyWithoutOwner
  /-- Declared with `requires resource_loop_owner(p, read|mutate)`. -/
  | declaredWithLoopOwner
  deriving DecidableEq, Repr

/-! ## 3. Thread-entry / loop-owner derivation (`qcore_core::loop_owner`) -/

/-- Mirror of `qcore_core::loop_owner::Mode`. -/
inductive InstanceMode where
  | nonThreaded
  | threaded
  | either
  deriving DecidableEq, Repr

/-- Mirror of `qcore_core::loop_owner::Context`. -/
structure ThreadContext where
  thread : Nat
  mode : InstanceMode
  deriving DecidableEq, Repr

/-- Mirror of `qcore_core::loop_owner::Owners`: single derived owner thread
    for the engine loop (`nonThreaded`) and worker loop (`threaded`). -/
structure LoopOwners where
  nonThreadedOwner : Option Nat
  threadedOwner : Option Nat
  deriving DecidableEq, Repr

/-- Mirror of `qcore_c_gateway::sync_run_facts::SiteDecision` /
    `qcore_core::loop_owner::OwnerVerdict`. -/
inductive SiteDecision where
  | discharged
  | refused
  | unresolved
  deriving DecidableEq, Repr

/-- Decide one derived `ThreadContext` against the derived `LoopOwners`.
    Matches `qcore_core::loop_owner::owner_verdict`:
    * A fixed mode (`nonThreaded` or `threaded`) with a derived owner discharges
      iff `ctx.thread = owner`; any other thread refuses (`SiteDecision.refused`).
    * An unfixed mode (`either`) refuses when `ctx.thread` matches neither
      derived owner, and otherwise stays `unresolved` (never discharges).
    * A missing owner leaves the context `unresolved`. -/
def evalContext (owners : LoopOwners) (ctx : ThreadContext) : SiteDecision :=
  match ctx.mode with
  | .nonThreaded =>
      match owners.nonThreadedOwner with
      | some o => if ctx.thread = o then .discharged else .refused
      | none => .unresolved
  | .threaded =>
      match owners.threadedOwner with
      | some o => if ctx.thread = o then .discharged else .refused
      | none => .unresolved
  | .either =>
      match owners.nonThreadedOwner, owners.threadedOwner with
      | some o1, some o2 =>
          if ctx.thread ≠ o1 ∧ ctx.thread ≠ o2 then .refused else .unresolved
      | _, _ => .unresolved

/-- Combine a list of per-context decisions with the site's unresolved flag.
    Matches `qcore_core::loop_owner::owner_verdict`:
    * Any single `refused` context refuses the whole site immediately.
    * Otherwise, any unresolved hop (`hasUnresolved = true`) or empty context
      list (`contexts = []`) yields `unresolved` (never vacuously discharged).
    * Otherwise, if every context is `discharged`, yields `discharged`; else
      `unresolved`. -/
def evalSite (hasUnresolved : Bool) (owners : LoopOwners) (contexts : List ThreadContext) :
    SiteDecision :=
  let decisions := contexts.map (evalContext owners)
  if decisions.any (fun d => d == .refused) then
    .refused
  else if hasUnresolved || contexts.isEmpty then
    .unresolved
  else if decisions.all (fun d => d == .discharged) then
    .discharged
  else
    .unresolved

theorem evalContext_same_owner_nonThreaded (o : Nat) (tw : Option Nat) :
    evalContext { nonThreadedOwner := some o, threadedOwner := tw }
      { thread := o, mode := .nonThreaded } = .discharged := by
  simp [evalContext]

theorem evalContext_same_owner_threaded (nt : Option Nat) (o : Nat) :
    evalContext { nonThreadedOwner := nt, threadedOwner := some o }
      { thread := o, mode := .threaded } = .discharged := by
  simp [evalContext]

theorem evalContext_cross_thread_nonThreaded (o t : Nat) (tw : Option Nat) (hne : t ≠ o) :
    evalContext { nonThreadedOwner := some o, threadedOwner := tw }
      { thread := t, mode := .nonThreaded } = .refused := by
  simp [evalContext, hne]

theorem evalContext_cross_thread_threaded (nt : Option Nat) (o t : Nat) (hne : t ≠ o) :
    evalContext { nonThreadedOwner := nt, threadedOwner := some o }
      { thread := t, mode := .threaded } = .refused := by
  simp [evalContext, hne]

theorem evalContext_unfixed_mode_never_discharged (owners : LoopOwners) (t : Nat) :
    evalContext owners { thread := t, mode := .either } ≠ .discharged := by
  cases owners with
  | mk nt tw =>
    cases nt <;> cases tw <;> simp [evalContext]
    split <;> decide

theorem evalSite_empty_contexts_never_discharged (hasUnresolved : Bool) (owners : LoopOwners) :
    evalSite hasUnresolved owners [] = .unresolved := by
  simp [evalSite]

theorem evalSite_unresolved_flag_never_discharged
    (owners : LoopOwners) (contexts : List ThreadContext) :
    evalSite true owners contexts ≠ .discharged := by
  simp only [evalSite, Bool.true_or, ↓reduceIte]
  split <;> decide

theorem evalSite_refused_context_forces_refused
    (hasUnresolved : Bool) (owners : LoopOwners) (contexts : List ThreadContext)
    (ctx : ThreadContext) (hmem : ctx ∈ contexts)
    (href : evalContext owners ctx = .refused) :
    evalSite hasUnresolved owners contexts = .refused := by
  unfold evalSite
  have hany : (contexts.map (evalContext owners)).any (fun d => d == .refused) = true := by
    rw [List.any_eq_true]
    refine ⟨.refused, ?_, rfl⟩
    exact List.mem_map.mpr ⟨ctx, hmem, href⟩
  simp [hany]

theorem evalSite_single_same_owner_discharged (o : Nat) (tw : Option Nat) :
    evalSite false { nonThreadedOwner := some o, threadedOwner := tw }
      [{ thread := o, mode := .nonThreaded }] = .discharged := by
  simp [evalSite, evalContext]

/-! ## 4. Run-wide `RunSyncFacts` admission and monotonic merge (`sync_run_facts.rs`) -/

/-- Mirror of per-pair state inside `RunSyncFacts`: tracks both whether a pair
    was discharged in any unit and whether it was refused/unresolved in any unit. -/
structure PairFacts where
  discharged : Bool
  refused : Bool
  deriving DecidableEq, Repr

/-- Empty / default facts for a pair: neither discharged nor refused. -/
def PairFacts.empty : PairFacts :=
  { discharged := false, refused := false }

/-- Record one `SiteDecision` into a pair's facts. -/
def recordSite (pf : PairFacts) (d : SiteDecision) : PairFacts :=
  match d with
  | .discharged =>
      if pf.refused then
        { discharged := false, refused := true }
      else
        { discharged := true, refused := false }
  | .refused | .unresolved =>
      { discharged := false, refused := true }

/-- Mirror of `RunSyncFacts::loop_owner_discharged`. -/
def pairAdmitted (pf : PairFacts) : Bool :=
  pf.discharged && !pf.refused

/-- Mirror of `RunSyncFacts::merge` (`merge_sets`): refusal is absorbing. -/
def mergePairFacts (a b : PairFacts) : PairFacts :=
  let refused := a.refused || b.refused
  { discharged := (a.discharged || b.discharged) && !refused
    refused := refused }

theorem pairAdmitted_empty : pairAdmitted PairFacts.empty = false := rfl

theorem recordSite_refused_never_admitted (pf : PairFacts) :
    pairAdmitted (recordSite pf .refused) = false := by
  rfl

theorem recordSite_unresolved_never_admitted (pf : PairFacts) :
    pairAdmitted (recordSite pf .unresolved) = false := by
  rfl

theorem recordSite_after_refused_stays_refused (d : SiteDecision) :
    pairAdmitted (recordSite { discharged := false, refused := true } d) = false := by
  cases d <;> rfl

theorem mergePairFacts_refused_absorbing_left (a b : PairFacts) (href : a.refused = true) :
    pairAdmitted (mergePairFacts a b) = false := by
  cases a; cases b; simp [mergePairFacts, pairAdmitted] at href ⊢; simp [href]

theorem mergePairFacts_refused_absorbing_right (a b : PairFacts) (href : b.refused = true) :
    pairAdmitted (mergePairFacts a b) = false := by
  cases a; cases b; simp [mergePairFacts, pairAdmitted] at href ⊢; simp [href]

theorem mergePairFacts_comm (a b : PairFacts) :
    mergePairFacts a b = mergePairFacts b a := by
  cases a; cases b
  simp [mergePairFacts, Bool.or_comm]

theorem mergePairFacts_admitted_iff (a b : PairFacts) :
    pairAdmitted (mergePairFacts a b) = true ↔
      (a.discharged = true ∨ b.discharged = true) ∧ a.refused = false ∧ b.refused = false := by
  cases a with | mk ad ar =>
  cases b with | mk bd br =>
  cases ad <;> cases ar <;> cases bd <;> cases br <;> decide

/-! ## 5. Gateway call-site confinement (`legacy_literal_premise.rs`) -/

/-- Complete input to the loop-owner call-site decision in the gateway. -/
structure LoopCallSite where
  opClass : LoopOperationClass
  declStatus : DeclarationStatus
  premisesPoisoned : Bool
  syncFacts : Option PairFacts
  custodyAndNullSafe : Bool
  asCallbackCandidate : Bool
  deriving DecidableEq, Repr

/-- Fail-closed verdict for a call site touching a loop-owned operation:
    * Callback candidates carrying a loop-owner obligation (or undeclared) are
      withdrawn (`AnalysisStatus.unknown`).
    * Undeclared operations (no contract) fail closed (`AnalysisStatus.unknown`).
    * Custody-only declarations without `requires resource_loop_owner(...)`
      leave the loop-owner obligation unchecked (`AnalysisStatus.unknown` under
      loop-owner conformance).
    * Poisoned premises refuse every call (`AnalysisStatus.unknown`).
    * Absent `RunSyncFacts` (`none`, per-unit route) refuse every
      `resource_loop_owner` call (`AnalysisStatus.unknown`).
    * Only when `declaredWithLoopOwner`, not poisoned, not a callback
      candidate, `syncFacts = some pf` with `pairAdmitted pf = true`, and
      `custodyAndNullSafe = true` does the call certify `AnalysisStatus.safe`. -/
def decideLoopCallSite (site : LoopCallSite) : AnalysisStatus :=
  if site.asCallbackCandidate then
    .unknown
  else
    match site.declStatus with
    | .undeclared => .unknown
    | .custodyOnlyWithoutOwner => .unknown
    | .declaredWithLoopOwner =>
        if site.premisesPoisoned then
          .unknown
        else
          match site.syncFacts with
          | none => .unknown
          | some pf =>
              if pairAdmitted pf && site.custodyAndNullSafe then
                .safe
              else
                .unknown

theorem undeclared_operation_never_safe (site : LoopCallSite)
    (h : site.declStatus = .undeclared) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at h
    subst h
    cases cb <;> rfl

theorem custody_only_without_owner_never_safe (site : LoopCallSite)
    (h : site.declStatus = .custodyOnlyWithoutOwner) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at h
    subst h
    cases cb <;> rfl

theorem callback_candidate_withdrawn_never_safe (site : LoopCallSite)
    (h : site.asCallbackCandidate = true) :
    decideLoopCallSite site = .unknown := by
  simp [decideLoopCallSite, h]

theorem poisoned_premises_never_safe (site : LoopCallSite)
    (h : site.premisesPoisoned = true) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at h
    subst h
    cases cb <;> cases ds <;> rfl

theorem absent_sync_facts_never_safe (site : LoopCallSite)
    (h : site.syncFacts = none) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at h
    subst h
    cases cb <;> cases ds <;> cases pp <;> rfl

theorem refused_sync_facts_never_safe (site : LoopCallSite) (pf : PairFacts)
    (hsf : site.syncFacts = some pf) (href : pf.refused = true) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at hsf
    subst hsf
    cases pf with | mk pd pr =>
    simp only at href
    subst href
    cases cb <;> cases ds <;> cases pp <;> cases pd <;> cases cn <;> rfl

theorem undischarged_sync_facts_never_safe (site : LoopCallSite) (pf : PairFacts)
    (hsf : site.syncFacts = some pf) (hnd : pf.discharged = false) :
    decideLoopCallSite site = .unknown := by
  cases site with
  | mk oc ds pp sf cn cb =>
    simp only at hsf
    subst hsf
    cases pf with | mk pd pr =>
    simp only at hnd
    subst hnd
    cases cb <;> cases ds <;> cases pp <;> cases pr <;> cases cn <;> rfl

theorem same_owner_positive_control_safe (oc : LoopOperationClass) :
    decideLoopCallSite
      { opClass := oc
        declStatus := .declaredWithLoopOwner
        premisesPoisoned := false
        syncFacts := some { discharged := true, refused := false }
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .safe := by
  rfl

theorem decideLoopCallSite_safe_iff (site : LoopCallSite) :
    decideLoopCallSite site = .safe ↔
      site.asCallbackCandidate = false ∧
      site.declStatus = .declaredWithLoopOwner ∧
      site.premisesPoisoned = false ∧
      ∃ pf, site.syncFacts = some pf ∧
            pf.discharged = true ∧
            pf.refused = false ∧
            site.custodyAndNullSafe = true := by
  cases site with
  | mk oc ds pp sf cn cb =>
    cases cb
    · cases ds
      · simp [decideLoopCallSite]
      · simp [decideLoopCallSite]
      · cases pp
        · cases sf with
          | none => simp [decideLoopCallSite]
          | some pf =>
            cases pf with | mk pd pr =>
            cases pd <;> cases pr <;> cases cn <;> simp [decideLoopCallSite, pairAdmitted]
        · simp [decideLoopCallSite]
    · simp [decideLoopCallSite]

theorem enclosing_function_with_refused_loop_op_never_safe
    (otherStatus : AnalysisStatus) (site : LoopCallSite)
    (h : decideLoopCallSite site = .unknown) :
    joinStatus otherStatus (decideLoopCallSite site) ≠ .safe := by
  rw [h]
  exact joinStatus_unknown_never_safe otherStatus

/-! ## 6. Concrete conformance witness (`W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS`) -/

/-- End-to-end concrete witness exercising:
    1. Undeclared collector registration (`flb_input_set_collector_time`) → `unknown`.
    2. Custody-only Monkey event op (`mk_event_add`) without `resource_loop_owner` → `unknown`.
    3. Undeclared pause/resume wrapper (`flb_input_chunk_protect`) → `unknown`.
    4. Declared `resource_loop_owner` without `RunSyncFacts` (per-unit route) → `unknown`.
    5. Declared `resource_loop_owner` with cross-thread census refusal → `unknown`.
    6. Declared `resource_loop_owner` with same-owner discharged census facts → `safe`. -/
theorem concrete_w47_loop_owner_undeclarable_operations_witness :
    let owners : LoopOwners := { nonThreadedOwner := some 1, threadedOwner := some 2 }
    let sameOwnerDecision :=
      evalSite false owners [{ thread := 1, mode := .nonThreaded }]
    let crossThreadDecision :=
      evalSite false owners [{ thread := 2, mode := .nonThreaded }]
    let unfixedModeDecision :=
      evalSite false owners [{ thread := 1, mode := .either }]
    let mergedMixed :=
      mergePairFacts
        (recordSite PairFacts.empty sameOwnerDecision)
        (recordSite PairFacts.empty crossThreadDecision)
    sameOwnerDecision = .discharged ∧
    crossThreadDecision = .refused ∧
    unfixedModeDecision = .unresolved ∧
    pairAdmitted mergedMixed = false ∧
    decideLoopCallSite
      { opClass := .collectorRegistration
        declStatus := .undeclared
        premisesPoisoned := false
        syncFacts := some { discharged := true, refused := false }
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .unknown ∧
    decideLoopCallSite
      { opClass := .monkeyEventOp
        declStatus := .custodyOnlyWithoutOwner
        premisesPoisoned := false
        syncFacts := some { discharged := true, refused := false }
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .unknown ∧
    decideLoopCallSite
      { opClass := .pauseResumeWrapper
        declStatus := .undeclared
        premisesPoisoned := false
        syncFacts := some { discharged := true, refused := false }
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .unknown ∧
    decideLoopCallSite
      { opClass := .collectorControl
        declStatus := .declaredWithLoopOwner
        premisesPoisoned := false
        syncFacts := none
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .unknown ∧
    decideLoopCallSite
      { opClass := .collectorControl
        declStatus := .declaredWithLoopOwner
        premisesPoisoned := false
        syncFacts := some mergedMixed
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .unknown ∧
    decideLoopCallSite
      { opClass := .collectorControl
        declStatus := .declaredWithLoopOwner
        premisesPoisoned := false
        syncFacts := some (recordSite PairFacts.empty sameOwnerDecision)
        custodyAndNullSafe := true
        asCallbackCandidate := false } = .safe := by
  decide

end QCore.W47LoopOwnerUndeclarableOperations
