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
# Field-keyed / type-keyed V/V* dispatch and unconfigured threaded-flag F over-approximation (card `W47-LOOP-OWNER-FIELD-KEYED-V-AND-F`)

Formalizes the fail-closed soundness invariants for card
`W47-LOOP-OWNER-FIELD-KEYED-V-AND-F` (gateway rule `10p`, thread-entry census):

1. **Four-value verdict lattice (`§L21.2`).** `Safe < Pending < Unknown < Unsafe`
   with monotone `joinStatus`; `Unknown` never collapses to `Safe`.

2. **Field-keyed and record-typed V/V* dispatch over-approximation
   (`thread_entry_census.rs`).**
   * An untyped dispatch (`DispatchTyping.untyped`) attributes every registrant
     of the field (`vtableReaches = true`).
   * A record-typed dispatch (`DispatchTyping.records rs`) attributes every
     registrant stored in any record `r ∈ rs` or stored untyped (`StoreKey.any`).
     Without instance-sensitive flow, two instances of the same record type
     (e.g. `in_tail` and `in_other` both in `struct flb_input_plugin`) are both
     reached from `ins->p->cb_pause`, never narrowing away a cross-thread caller.
   * An unmatched dispatch (`DispatchTyping.unmatched`, e.g. cast, union, or
     anonymous record) marks every registrant of the field unresolved, so the
     site can never discharge.
   * Cross-struct dispatch (disjoint record types, e.g. `struct flbgo_input_plugin`
     vs `struct flb_input_collector`) does not reach registrants whose store keys
     are strictly disjoint typed records.

3. **Hop F (threaded flag) unconfigured fork (`loop_owner.rs`,
   `thread_entry_census.rs`).**
   * Without configuration flow, a caller starts in `InstanceMode.either`.
   * Applying `ModeEffect.require .nonThreaded` or `ModeEffect.require .threaded`
     to `InstanceMode.either` forks into that required mode rather than pruning
     it; only a caller whose mode is already fixed to the opposite mode is pruned.
   * A test thread `T` (distinct from the engine owner `E` and worker owner `W`)
     entering `flb_input_pause` in `InstanceMode.either` reaches the
     `Require(NonThreaded)` branch `flb_input_plugin_pause` in `(T, NonThreaded)`,
     refusing every `cb_pause` registrant (`SiteDecision.refused`) even when
     same-owner contexts `(E, NonThreaded)` or `(W, Threaded)` also exist.
   * An unfixed `InstanceMode.either` context never discharges (`evalContext ≠ .discharged`).

4. **Run-wide `RunSyncFacts` admission and gateway call-site confinement
   (`sync_run_facts.rs`, `legacy_literal_premise.rs`).**
   * Refusal is absorbing across `recordSite` and monotonic `mergePairFacts`.
   * Any cross-thread refusal from field-keyed/type-keyed V/V* or unconfigured F
     keeps the gateway call site `AnalysisStatus.unknown` (never `Safe`).
   * Absent `RunSyncFacts` always fails closed as `AnalysisStatus.unknown`.
   * Same-owner positive control: when every derived context runs on the single
     derived owner of its fixed mode and custody is clean, the site discharges
     and certifies `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/thread_entry_census.rs`
  (`dispatch_typing`, `store_keys`, `mode_ranges`, `read_program`, `read_program_typed`)
* `crates/qcore-core/src/loop_owner.rs`
  (`Mode`, `ModeEffect`, `Context`, `Owners`, `OwnerVerdict`, `apply`, `derive`, `owner_verdict`)
* `crates/qcore-c-gateway/src/sync_run_facts.rs`
  (`SiteDecision`, `RunSyncFacts`, `partition_verdicts`, `merge_sets`, `loop_owner_discharged`)
* `crates/qcore-c-gateway/tests/w47_loop_owner_field_keyed_v_and_f.rs`
-/

namespace QCore.W47LoopOwnerFieldKeyedVAndF

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / four-value verdict lattice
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

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

/-! ## 2. Field-keyed and record-typed V/V* dispatch (`thread_entry_census.rs`) -/

/-- Mirror of `thread_entry_census::Typing` for a field dispatch site. -/
inductive DispatchTyping where
  /-- No typed reading for this dispatch: field-keyed over-approximation. -/
  | untyped
  /-- Clang named one or more record types (indexed by `Nat`) at this dispatch. -/
  | records (rs : List Nat)
  /-- Cast, union, or anonymous record: marks every registrant unresolved. -/
  | unmatched
  deriving DecidableEq, Repr

/-- Mirror of `thread_entry_census::Keyed` for a field store registration. -/
inductive StoreKey where
  /-- Untyped or unmatched store: matches every dispatch of the field. -/
  | any
  /-- Typed store into a specific record type (indexed by `Nat`). -/
  | record (r : Nat)
  deriving DecidableEq, Repr

/-- Mirror of `reached` in `thread_entry_census.rs`: whether a dispatch with
    `typing` attributes an edge to a registrant with `storeKeys`.
    For `unmatched`, the census emits no edge and instead marks every registrant
    of the field unresolved (modeled by `dispatchMarksUnresolved`). -/
def vtableReaches (typing : DispatchTyping) (storeKeys : List StoreKey) : Bool :=
  match typing with
  | .untyped => true
  | .unmatched => false
  | .records rs =>
      storeKeys.any (fun k =>
        match k with
        | .any => true
        | .record r => rs.contains r)

/-- Whether a field dispatch marks every registrant of that field unresolved. -/
def dispatchMarksUnresolved : DispatchTyping → Bool
  | .unmatched => true
  | .untyped | .records _ => false

theorem vtableReaches_untyped_sound (storeKeys : List StoreKey) :
    vtableReaches .untyped storeKeys = true := rfl

theorem vtableReaches_store_any_sound (rs : List Nat) (storeKeys : List StoreKey)
    (hmem : StoreKey.any ∈ storeKeys) :
    vtableReaches (.records rs) storeKeys = true := by
  simp only [vtableReaches, List.any_eq_true]
  exact ⟨StoreKey.any, hmem, rfl⟩

theorem vtableReaches_same_record_sound (rs : List Nat) (r : Nat)
    (storeKeys : List StoreKey) (hr : r ∈ rs)
    (hmem : StoreKey.record r ∈ storeKeys) :
    vtableReaches (.records rs) storeKeys = true := by
  simp only [vtableReaches, List.any_eq_true]
  refine ⟨StoreKey.record r, hmem, ?_⟩
  simp [hr]

theorem vtableReaches_disjoint_record_excluded (r1 r2 : Nat) (hne : r1 ≠ r2) :
    vtableReaches (.records [r1]) [.record r2] = false := by
  simp [vtableReaches, Ne.symm hne]

/-! ## 3. Hop F (threaded flag) and loop-owner context evaluation (`loop_owner.rs`) -/

/-- Mirror of `qcore_core::loop_owner::Mode`. -/
inductive InstanceMode where
  | nonThreaded
  | threaded
  | either
  deriving DecidableEq, Repr

/-- Mirror of `qcore_core::loop_owner::ModeEffect`. -/
inductive ModeEffect where
  | keep
  | require (m : InstanceMode)
  | dispatch (m : InstanceMode)
  deriving DecidableEq, Repr

/-- Mirror of `qcore_core::loop_owner::apply`. -/
def applyModeEffect (eff : ModeEffect) (mode : InstanceMode) : Option InstanceMode :=
  match eff with
  | .keep => some mode
  | .dispatch fixed => some fixed
  | .require req =>
      match mode with
      | .either => some req
      | current => if current == req then some current else none

theorem applyModeEffect_either_forks_nonThreaded :
    applyModeEffect (.require .nonThreaded) .either = some .nonThreaded := rfl

theorem applyModeEffect_either_forks_threaded :
    applyModeEffect (.require .threaded) .either = some .threaded := rfl

theorem applyModeEffect_threaded_prunes_nonThreaded :
    applyModeEffect (.require .nonThreaded) .threaded = none := rfl

theorem applyModeEffect_nonThreaded_prunes_threaded :
    applyModeEffect (.require .threaded) .nonThreaded = none := rfl

theorem applyModeEffect_dispatch_overrides (m fixed : InstanceMode) :
    applyModeEffect (.dispatch fixed) m = some fixed := rfl

/-- Mirror of `qcore_core::loop_owner::Context`. -/
structure ThreadContext where
  thread : Nat
  mode : InstanceMode
  deriving DecidableEq, Repr

/-- Mirror of `qcore_core::loop_owner::Owners`. -/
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

/-- Decide one derived `ThreadContext` against `LoopOwners`. -/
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

/-- Combine per-context decisions with the site's unresolved flag. -/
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

theorem evalContext_unfixed_mode_never_discharged (owners : LoopOwners) (t : Nat) :
    evalContext owners { thread := t, mode := .either } ≠ .discharged := by
  cases owners with
  | mk nt tw =>
    cases nt <;> cases tw <;> simp [evalContext]
    split <;> decide

theorem evalContext_cross_thread_nonThreaded (o t : Nat) (tw : Option Nat) (hne : t ≠ o) :
    evalContext { nonThreadedOwner := some o, threadedOwner := tw }
      { thread := t, mode := .nonThreaded } = .refused := by
  simp [evalContext, hne]

theorem evalContext_same_owner_nonThreaded (o : Nat) (tw : Option Nat) :
    evalContext { nonThreadedOwner := some o, threadedOwner := tw }
      { thread := o, mode := .nonThreaded } = .discharged := by
  simp [evalContext]

theorem evalContext_same_owner_threaded (nt : Option Nat) (o : Nat) :
    evalContext { nonThreadedOwner := nt, threadedOwner := some o }
      { thread := o, mode := .threaded } = .discharged := by
  simp [evalContext]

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

theorem evalSite_unresolved_never_discharged
    (owners : LoopOwners) (contexts : List ThreadContext) :
    evalSite true owners contexts ≠ .discharged := by
  simp only [evalSite, Bool.true_or, ↓reduceIte]
  split <;> decide

theorem unmatched_dispatch_never_discharged
    (owners : LoopOwners) (contexts : List ThreadContext) :
    evalSite (dispatchMarksUnresolved .unmatched) owners contexts ≠ .discharged :=
  evalSite_unresolved_never_discharged owners contexts

/-- Unconfigured F fork on test thread `t ≠ engineOwner`: when `t` starts in
    `either` and takes `require .nonThreaded`, it reaches `(t, nonThreaded)`,
    forcing `evalSite` to `.refused` even if legitimate same-owner contexts
    are also present. -/
theorem unconfigured_test_thread_refuses_nonThreaded_pause
    (hasUnresolved : Bool) (engineOwner workerOwner testThread : Nat)
    (extraContexts : List ThreadContext) (hne : testThread ≠ engineOwner) :
    let owners : LoopOwners :=
      { nonThreadedOwner := some engineOwner, threadedOwner := some workerOwner }
    let forkedMode := applyModeEffect (.require .nonThreaded) .either
    forkedMode = some .nonThreaded ∧
    evalSite hasUnresolved owners
      ({ thread := testThread, mode := .nonThreaded } :: extraContexts) = .refused := by
  refine ⟨rfl, ?_⟩
  exact evalSite_refused_context_forces_refused hasUnresolved
    { nonThreadedOwner := some engineOwner, threadedOwner := some workerOwner }
    ({ thread := testThread, mode := .nonThreaded } :: extraContexts)
    { thread := testThread, mode := .nonThreaded }
    (List.Mem.head extraContexts)
    (evalContext_cross_thread_nonThreaded engineOwner testThread (some workerOwner) hne)

theorem evalSite_same_owner_positive_control (o : Nat) (tw : Option Nat) :
    evalSite false { nonThreadedOwner := some o, threadedOwner := tw }
      [{ thread := o, mode := .nonThreaded }] = .discharged := by
  simp [evalSite, evalContext]

/-! ## 4. Run-wide `RunSyncFacts` admission and gateway confinement -/

/-- Mirror of per-pair state inside `RunSyncFacts`. -/
structure PairFacts where
  discharged : Bool
  refused : Bool
  deriving DecidableEq, Repr

def PairFacts.empty : PairFacts :=
  { discharged := false, refused := false }

def recordSite (pf : PairFacts) (d : SiteDecision) : PairFacts :=
  match d with
  | .discharged =>
      if pf.refused then
        { discharged := false, refused := true }
      else
        { discharged := true, refused := false }
  | .refused | .unresolved =>
      { discharged := false, refused := true }

def pairAdmitted (pf : PairFacts) : Bool :=
  pf.discharged && !pf.refused

def mergePairFacts (a b : PairFacts) : PairFacts :=
  let refused := a.refused || b.refused
  { discharged := (a.discharged || b.discharged) && !refused
    refused := refused }

theorem pairAdmitted_empty : pairAdmitted PairFacts.empty = false := rfl

theorem recordSite_refused_never_admitted (pf : PairFacts) :
    pairAdmitted (recordSite pf .refused) = false := by
  simp [recordSite, pairAdmitted]

theorem recordSite_unresolved_never_admitted (pf : PairFacts) :
    pairAdmitted (recordSite pf .unresolved) = false := by
  simp [recordSite, pairAdmitted]

theorem mergePairFacts_refused_absorbing_left (a b : PairFacts) (ha : a.refused = true) :
    pairAdmitted (mergePairFacts a b) = false := by
  simp [mergePairFacts, pairAdmitted, ha]

theorem mergePairFacts_refused_absorbing_right (a b : PairFacts) (hb : b.refused = true) :
    pairAdmitted (mergePairFacts a b) = false := by
  simp [mergePairFacts, pairAdmitted, hb]

/-- Gateway call-site decision for a declared `resource_loop_owner` operation. -/
def decideLoopOwnerSite (custodyStatus : AnalysisStatus)
    (installedFacts : Option PairFacts) : AnalysisStatus :=
  match installedFacts with
  | none => joinStatus custodyStatus .unknown
  | some pf =>
      if pairAdmitted pf then custodyStatus else joinStatus custodyStatus .unknown

theorem absent_facts_never_safe (custody : AnalysisStatus) :
    decideLoopOwnerSite custody none ≠ .safe := by
  simp only [decideLoopOwnerSite]
  exact joinStatus_unknown_never_safe custody

theorem refused_facts_never_safe (custody : AnalysisStatus) (pf : PairFacts)
    (href : pf.refused = true) :
    decideLoopOwnerSite custody (some pf) ≠ .safe := by
  have hnot : pairAdmitted pf = false := by simp [pairAdmitted, href]
  simp only [decideLoopOwnerSite, hnot, Bool.false_eq_true, ↓reduceIte]
  exact joinStatus_unknown_never_safe custody

theorem same_owner_discharged_safe :
    decideLoopOwnerSite .safe (some (recordSite PairFacts.empty .discharged)) = .safe := rfl

/-! ## 5. Concrete conformance witness -/

/-- End-to-end witness covering:
    1. Field-keyed / same-record V/V* over-approximation (`struct flb_input_plugin`
       = record `1`) attributes `flb_input_plugin_pause` to both `in_tail` and
       `in_other`, while disjoint record `struct flbgo_input_plugin` (record `2`)
       is excluded when typed.
    2. Unconfigured F (`either`) forks into `nonThreaded` on test thread `T = 3`
       (distinct from engine `E = 1`, worker `W = 2`), yielding `SiteDecision.refused`
       and gateway status `AnalysisStatus.unknown`.
    3. Unmatched dispatch typing marks registrants unresolved (`unknown`).
    4. Same-owner positive control `(E = 1, nonThreaded)` discharges and certifies
       `AnalysisStatus.safe`. -/
theorem concrete_w47_loop_owner_field_keyed_v_and_f_witness :
    let owners : LoopOwners := { nonThreadedOwner := some 1, threadedOwner := some 2 }
    -- (1) Same-record V/V* over-approximation reaches both plugins; disjoint record excluded.
    vtableReaches (.records [1]) [.record 1] = true ∧
    vtableReaches .untyped [.record 1] = true ∧
    vtableReaches (.records [2]) [.record 1] = false ∧
    -- (2) Unconfigured F forks on test thread T = 3 -> Refused -> Unknown.
    applyModeEffect (.require .nonThreaded) .either = some .nonThreaded ∧
    evalSite false owners
      [{ thread := 1, mode := .nonThreaded }, { thread := 3, mode := .nonThreaded }] = .refused ∧
    decideLoopOwnerSite .safe (some (recordSite PairFacts.empty .refused)) = .unknown ∧
    -- (3) Unmatched dispatch -> Unresolved -> Unknown.
    evalSite (dispatchMarksUnresolved .unmatched) owners
      [{ thread := 1, mode := .nonThreaded }] = .unresolved ∧
    decideLoopOwnerSite .safe (some (recordSite PairFacts.empty .unresolved)) = .unknown ∧
    -- (4) Same-owner positive control -> Discharged -> Safe.
    evalSite false owners [{ thread := 1, mode := .nonThreaded }] = .discharged ∧
    decideLoopOwnerSite .safe (some (recordSite PairFacts.empty .discharged)) = .safe := by
  decide

end QCore.W47LoopOwnerFieldKeyedVAndF
