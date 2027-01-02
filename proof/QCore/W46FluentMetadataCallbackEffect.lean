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
# Input-chunk metadata scalar queries reaching logging callbacks (card `W46-FLUENT-METADATA-CALLBACK-EFFECT`)

Formalizes the fail-closed conformance boundary for
`W46-FLUENT-METADATA-CALLBACK-EFFECT`: scalar metadata queries (such as
`flb_input_chunk_has_direct_routes` and `flb_input_chunk_get_event_type`
reaching `cio_meta_read` / `mmap_file` / `cio->options.log_cb`, and the
ChunkIO residency helpers carrying `resource_callback_member_invoked`) may
certify `AnalysisStatus.safe` **only** when:
1. the metadata query callee has an explicit contract in force;
2. the call does not publish an unchecked borrowed interior view via an out
   parameter; and
3. the logging/metadata callback member closure decides as
   `QCore.CallbackContracts.Decision.identity` — meaning either every
   candidate in a closed non-empty set is a contracted borrowed/no-custody-effect
   callback (`CallbackEffectClass.borrowedNoCustody`), or a run-level pre-pass
   proves the closed candidate set is empty (zero invocations possible).

Whenever **any** of these conditions fails — an undeclared query callee, an
unchecked interior-view out parameter, an open callback member set
(`callback-member-open`), an empty unit-only member set, an uncontracted
callback candidate (`callback-uncontracted`, including a foreign-unit `static`
`log_cb`), or a custody-effectful/releasing callback candidate
(`callback-effectful`) — the query call fails closed to `AnalysisStatus.unknown`
and blocks `AnalysisStatus.safe` in any enclosing caller.

Conversely, when the logging callback set is closed and every candidate is
contracted borrowed/no-custody-effect, any finite sequence of logging callback
invocations during the scalar query preserves caller custody
(`QCore.CallbackContracts.invocations_of_identities_are_identity`) and certifies
`AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/callback_contracts.rs`
  (`CandidateClass`, `Decision`, `classify`, `decide`, `decide_run`, `plain`)
* `crates/qcore-c-gateway/src/legacy_callback_route.rs`
  (`Parser::callback_operands`, `Parser::member_candidates`, `CallbackClause::MemberInvoked`)
* `crates/qcore-c-gateway/src/legacy_callback_member_attribution.rs`
  (`statement_member_refusal`, `Parser::callback_condition_refusal`)
* `crates/qcore-c-gateway/tests/w46_fluent_metadata_callback_effect.rs`
-/

namespace QCore.W46FluentMetadataCallbackEffect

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

/-! ## 2. Logging/metadata callback classification and member closure -/

/-- Effect classification of one logging/metadata callback candidate
    (mirrors `callback_contracts::classify`). -/
inductive CallbackEffectClass where
  /-- No contract in force (undeclared, withdrawn, or foreign-unit `static`). -/
  | uncontracted
  /-- Contracted borrowed/no-custody-effect: all parameters `resource_borrowed`,
      `resource_return_none()`, no counted-user or side-clause custody effects. -/
  | borrowedNoCustody
  /-- Custody-effectful: releases/consumes/stores a resource, returns owned,
      or alters counted users / interior-view obligations. -/
  | custodyEffectful
  /-- Releases an element parameter (admissible only in a releasing registry,
      never at a logging/metadata member invocation). -/
  | releasesElement
  deriving DecidableEq, Repr

/-- Projection into `QCore.CallbackContracts.CandidateClass`. -/
def toCandidateClass : CallbackEffectClass → CandidateClass
  | .uncontracted => .missing
  | .borrowedNoCustody => .identity
  | .custodyEffectful => .effectful
  | .releasesElement => .releasesElement

/-- Result of closing a logging/metadata callback member (e.g. `cio_options.log_cb`). -/
inductive CallbackMemberClosure where
  /-- Open member set: an opaque `void *` setter formal, unread unit, indirect
      store, or unresolved function pointer (`callback-member-open`). -/
  | openMember
  /-- Closed set of callback candidates. -/
  | closed (candidates : List CallbackEffectClass)
  deriving DecidableEq, Repr

/-- A scalar metadata query call site reaching a logging/metadata callback. -/
structure MetadataQueryCall where
  /-- Whether the metadata query callee itself has a contract in force. -/
  declaredContract : Bool
  /-- Whether the callee publishes an unchecked borrowed interior view via an
      out parameter (e.g. `input_chunk_metadata_view`). -/
  exposesBorrowedInteriorView : Bool
  /-- The closure of the logging/metadata callback member reached by the call. -/
  logCallback : CallbackMemberClosure
  /-- Whether run-level pre-pass facts are installed (`member_run_facts`),
      allowing a closed empty candidate set to decide as zero invocations
      (`decide_run`); at unit scope an empty set refuses (`decide`). -/
  runClosedEmptyAllowed : Bool
  deriving DecidableEq, Repr

/-- Decision of the logging/metadata callback member invocation, delegating to
    `QCore.CallbackContracts.decide` (non-registry invocation: `elements = false`). -/
def callbackDecision (q : MetadataQueryCall) : Decision :=
  match q.logCallback with
  | .openMember => .refused
  | .closed [] =>
      if q.runClosedEmptyAllowed then .identity else .refused
  | .closed cs =>
      QCore.CallbackContracts.decide false (cs.map toCandidateClass) false

/-- Fail-closed verdict of a scalar metadata query call site. -/
def queryCallStatus (q : MetadataQueryCall) : AnalysisStatus :=
  if !q.declaredContract then .unknown
  else if q.exposesBorrowedInteriorView then .unknown
  else match callbackDecision q with
    | .identity => .safe
    | .releasesElements => .unknown
    | .refused => .unknown

/-- Verdict of an enclosing caller function with local status `baseStatus`
    that invokes the scalar metadata query `q`. -/
def callerStatus (baseStatus : AnalysisStatus) (q : MetadataQueryCall) : AnalysisStatus :=
  joinStatus baseStatus (queryCallStatus q)

/-! ## 3. Fail-closed refusal theorems -/

/-- An undeclared scalar metadata query fails closed to `unknown`. -/
theorem undeclared_query_blocks_safe (q : MetadataQueryCall)
    (h : q.declaredContract = false) :
    queryCallStatus q = .unknown := by
  simp [queryCallStatus, h]

/-- An undeclared scalar metadata query prevents any caller from certifying `safe`. -/
theorem undeclared_query_caller_never_safe (base : AnalysisStatus) (q : MetadataQueryCall)
    (h : q.declaredContract = false) :
    callerStatus base q ≠ .safe := by
  rw [callerStatus, undeclared_query_blocks_safe q h]
  exact joinStatus_unknown_never_safe base

/-- An unchecked borrowed interior-view out parameter fails closed to `unknown`. -/
theorem interior_view_out_slot_blocks_safe (q : MetadataQueryCall)
    (h : q.exposesBorrowedInteriorView = true) :
    queryCallStatus q = .unknown := by
  unfold queryCallStatus
  cases hd : q.declaredContract <;> simp [h]

/-- An unchecked interior-view out parameter prevents any caller from certifying `safe`. -/
theorem interior_view_caller_never_safe (base : AnalysisStatus) (q : MetadataQueryCall)
    (h : q.exposesBorrowedInteriorView = true) :
    callerStatus base q ≠ .safe := by
  rw [callerStatus, interior_view_out_slot_blocks_safe q h]
  exact joinStatus_unknown_never_safe base

/-- An open logging callback member set (`callback-member-open`) refuses and
    blocks `safe`. -/
theorem open_log_callback_blocks_safe (q : MetadataQueryCall)
    (h : q.logCallback = .openMember) :
    queryCallStatus q = .unknown := by
  unfold queryCallStatus callbackDecision
  rw [h]
  cases q.declaredContract <;> cases q.exposesBorrowedInteriorView <;> rfl

/-- An open logging callback member set prevents any caller from certifying `safe`. -/
theorem open_log_callback_caller_never_safe (base : AnalysisStatus) (q : MetadataQueryCall)
    (h : q.logCallback = .openMember) :
    callerStatus base q ≠ .safe := by
  rw [callerStatus, open_log_callback_blocks_safe q h]
  exact joinStatus_unknown_never_safe base

/-- At unit scope (without run-level pre-pass facts), an empty callback member
    set refuses and blocks `safe`. -/
theorem unit_empty_log_callback_blocks_safe (q : MetadataQueryCall)
    (hclosed : q.logCallback = .closed [])
    (hunit : q.runClosedEmptyAllowed = false) :
    queryCallStatus q = .unknown := by
  unfold queryCallStatus callbackDecision
  rw [hclosed, hunit]
  cases q.declaredContract <;> cases q.exposesBorrowedInteriorView <;> rfl

/-- Any uncontracted candidate in the logging callback closure
    (`callback-uncontracted`) refuses and blocks `safe`. -/
theorem uncontracted_log_callback_blocks_safe (q : MetadataQueryCall)
    (cs : List CallbackEffectClass)
    (hclosed : q.logCallback = .closed cs)
    (hmem : CallbackEffectClass.uncontracted ∈ cs) :
    queryCallStatus q = .unknown := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have hmissing : CandidateClass.missing ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.uncontracted, hmem, rfl⟩
    have hdec : callbackDecision q = .refused := by
      simp only [callbackDecision, hclosed]
      exact QCore.CallbackContracts.decide_refuses_a_missing_contract
        false ((c :: rest).map toCandidateClass) false hmissing
    unfold queryCallStatus
    rw [hdec]
    cases q.declaredContract <;> cases q.exposesBorrowedInteriorView <;> rfl

/-- Any uncontracted logging callback candidate prevents any caller from
    certifying `safe`. -/
theorem uncontracted_log_callback_caller_never_safe (base : AnalysisStatus)
    (q : MetadataQueryCall) (cs : List CallbackEffectClass)
    (hclosed : q.logCallback = .closed cs)
    (hmem : CallbackEffectClass.uncontracted ∈ cs) :
    callerStatus base q ≠ .safe := by
  rw [callerStatus, uncontracted_log_callback_blocks_safe q cs hclosed hmem]
  exact joinStatus_unknown_never_safe base

/-- Any custody-effectful candidate in the logging callback closure
    (`callback-effectful`) refuses and blocks `safe`. -/
theorem effectful_log_callback_blocks_safe (q : MetadataQueryCall)
    (cs : List CallbackEffectClass)
    (hclosed : q.logCallback = .closed cs)
    (hmem : CallbackEffectClass.custodyEffectful ∈ cs) :
    queryCallStatus q = .unknown := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have heff : CandidateClass.effectful ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.custodyEffectful, hmem, rfl⟩
    have hdec : callbackDecision q = .refused := by
      simp only [callbackDecision, hclosed]
      exact QCore.CallbackContracts.decide_refuses_an_effectful_candidate
        false ((c :: rest).map toCandidateClass) false heff
    unfold queryCallStatus
    rw [hdec]
    cases q.declaredContract <;> cases q.exposesBorrowedInteriorView <;> rfl

/-- Any custody-effectful logging callback candidate prevents any caller from
    certifying `safe`. -/
theorem effectful_log_callback_caller_never_safe (base : AnalysisStatus)
    (q : MetadataQueryCall) (cs : List CallbackEffectClass)
    (hclosed : q.logCallback = .closed cs)
    (hmem : CallbackEffectClass.custodyEffectful ∈ cs) :
    callerStatus base q ≠ .safe := by
  rw [callerStatus, effectful_log_callback_blocks_safe q cs hclosed hmem]
  exact joinStatus_unknown_never_safe base

/-- A releasing candidate is effectful outside a registry and blocks `safe`. -/
theorem releasing_log_callback_blocks_safe (q : MetadataQueryCall)
    (cs : List CallbackEffectClass)
    (hclosed : q.logCallback = .closed cs)
    (hmem : CallbackEffectClass.releasesElement ∈ cs) :
    queryCallStatus q = .unknown := by
  cases cs with
  | nil => cases hmem
  | cons c rest =>
    have hrel : CandidateClass.releasesElement ∈ (c :: rest).map toCandidateClass :=
      List.mem_map.mpr ⟨.releasesElement, hmem, rfl⟩
    have hdec : callbackDecision q = .refused := by
      simp only [callbackDecision, hclosed]
      unfold QCore.CallbackContracts.decide
      have hany : ((c :: rest).map toCandidateClass).any
          (fun x => x == .effectful || (!false && x == .releasesElement)) = true :=
        List.any_eq_true.mpr ⟨.releasesElement, hrel, by decide⟩
      have hne : ((c :: rest).map toCandidateClass).isEmpty = false := rfl
      simp only [Bool.false_or, hne, Bool.false_eq_true, ↓reduceIte, hany]
      split <;> rfl
    unfold queryCallStatus
    rw [hdec]
    cases q.declaredContract <;> cases q.exposesBorrowedInteriorView <;> rfl

/-! ## 4. Necessary and sufficient characterization of `Safe` -/

/-- Whenever a scalar metadata query certifies `safe`, the callee is declared,
    exposes no unchecked interior-view out parameter, and its logging callback
    member closure is either a run-closed empty set or a closed non-empty set
    whose every candidate is `borrowedNoCustody`. -/
theorem safe_requires_contracted_borrowed_callbacks (q : MetadataQueryCall)
    (hsafe : queryCallStatus q = .safe) :
    q.declaredContract = true ∧
    q.exposesBorrowedInteriorView = false ∧
    ((q.logCallback = .closed [] ∧ q.runClosedEmptyAllowed = true) ∨
     (∃ cs, q.logCallback = .closed cs ∧ cs ≠ [] ∧
       ∀ c ∈ cs, c = .borrowedNoCustody)) := by
  unfold queryCallStatus at hsafe
  cases hd : q.declaredContract with
  | false => simp [hd] at hsafe
  | true =>
    cases hv : q.exposesBorrowedInteriorView with
    | true => simp [hd, hv] at hsafe
    | false =>
      simp only [hd, hv, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hsafe
      have hident : callbackDecision q = .identity := by
        cases hcb : callbackDecision q with
        | identity => rfl
        | releasesElements => simp [hcb] at hsafe
        | refused => simp [hcb] at hsafe
      refine ⟨rfl, rfl, ?_⟩
      cases hlog : q.logCallback with
      | openMember =>
        simp [callbackDecision, hlog] at hident
      | closed cs =>
        cases cs with
        | nil =>
          left
          simp only [callbackDecision, hlog] at hident
          cases hrun : q.runClosedEmptyAllowed with
          | false => simp [hrun] at hident
          | true => exact ⟨rfl, rfl⟩
        | cons c rest =>
          right
          refine ⟨c :: rest, rfl, List.cons_ne_nil c rest, ?_⟩
          simp only [callbackDecision, hlog] at hident
          have ⟨_, _, hall⟩ :=
            QCore.CallbackContracts.decide_identity_needs_identities hident
          intro x hx
          have hx' : toCandidateClass x = .identity :=
            hall (toCandidateClass x) (List.mem_map.mpr ⟨x, hx, rfl⟩)
          cases x <;> simp [toCandidateClass] at hx'
          rfl

/-! ## 5. Positive controls and caller custody preservation -/

/-- A declared metadata query with no unchecked interior view and a closed
    non-empty set of contracted borrowed/no-custody-effect logging callbacks
    certifies `safe`. -/
theorem contracted_borrowed_log_callback_certifies_safe (q : MetadataQueryCall)
    (cs : List CallbackEffectClass)
    (hdecl : q.declaredContract = true)
    (hview : q.exposesBorrowedInteriorView = false)
    (hclosed : q.logCallback = .closed cs)
    (hne : cs ≠ [])
    (hall : ∀ c ∈ cs, c = .borrowedNoCustody) :
    queryCallStatus q = .safe ∧ callerStatus .safe q = .safe := by
  cases cs with
  | nil => exact absurd rfl hne
  | cons c rest =>
    have hmap_all : ∀ x ∈ (c :: rest).map toCandidateClass, x = .identity := by
      intro x hx
      obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hx
      rw [hall y hy]
      rfl
    have hno_missing : ((c :: rest).map toCandidateClass).any (· == .missing) = false := by
      rw [Bool.eq_false_iff]
      intro h
      obtain ⟨x, hx, hxm⟩ := List.any_eq_true.mp h
      rw [hmap_all x hx] at hxm
      cases hxm
    have hno_eff : ((c :: rest).map toCandidateClass).any
        (fun x => x == .effectful || (!false && x == .releasesElement)) = false := by
      rw [Bool.eq_false_iff]
      intro h
      obtain ⟨x, hx, hxe⟩ := List.any_eq_true.mp h
      rw [hmap_all x hx] at hxe
      cases hxe
    have hall_id : ((c :: rest).map toCandidateClass).all (· == .identity) = true := by
      rw [List.all_eq_true]
      intro x hx
      rw [hmap_all x hx]
      rfl
    have hne_map : ((c :: rest).map toCandidateClass).isEmpty = false := rfl
    have hdec : callbackDecision q = .identity := by
      simp only [callbackDecision, hclosed, QCore.CallbackContracts.decide,
        Bool.false_or, hne_map, Bool.false_eq_true, ↓reduceIte,
        hno_missing, hno_eff, hall_id]
    have hq : queryCallStatus q = .safe := by
      simp [queryCallStatus, hdecl, hview, hdec]
    exact ⟨hq, by rw [callerStatus, hq, joinStatus_safe_left]⟩

/-- A declared metadata query with no unchecked interior view whose logging
    callback member is proven empty by the run-level pre-pass certifies `safe`. -/
theorem run_closed_empty_log_callback_certifies_safe (q : MetadataQueryCall)
    (hdecl : q.declaredContract = true)
    (hview : q.exposesBorrowedInteriorView = false)
    (hclosed : q.logCallback = .closed [])
    (hrun : q.runClosedEmptyAllowed = true) :
    queryCallStatus q = .safe ∧ callerStatus .safe q = .safe := by
  have hq : queryCallStatus q = .safe := by
    simp [queryCallStatus, callbackDecision, hdecl, hview, hclosed, hrun]
  exact ⟨hq, by rw [callerStatus, hq, joinStatus_safe_left]⟩

/-- Abstract semantic soundness of caller custody preservation:
    a callback candidate with `CallbackEffectClass.borrowedNoCustody` acts as
    the identity on caller custody state `σ`. Therefore, when a scalar metadata
    query certifies `safe` and every dynamic logging invocation comes from the
    admitted callback set, any finite sequence of logging invocations preserves
    the caller's custody state unchanged. -/
theorem contracted_borrowed_callbacks_preserve_custody {σ : Type}
    (q : MetadataQueryCall)
    (hsafe : queryCallStatus q = .safe)
    (sem : CallbackEffectClass → (σ → σ))
    (hborrowed : ∀ s, sem .borrowedNoCustody s = s)
    (invoked : List CallbackEffectClass)
    (hfrom : match q.logCallback with
      | .openMember => False
      | .closed cs => ∀ c ∈ invoked, c ∈ cs)
    (s : σ) :
    QCore.CallbackContracts.run s (invoked.map sem) = s := by
  obtain ⟨_, _, hcase⟩ := safe_requires_contracted_borrowed_callbacks q hsafe
  apply QCore.CallbackContracts.invocations_of_identities_are_identity
  intro e he t
  obtain ⟨c, hc, rfl⟩ := List.mem_map.mp he
  rcases hcase with ⟨hclosed, _⟩ | ⟨cs, hclosed, _, hall⟩
  · rw [hclosed] at hfrom
    exact absurd (hfrom c hc) (List.not_mem_nil)
  · rw [hclosed] at hfrom
    rw [hall c (hfrom c hc)]
    exact hborrowed t

/-! ## 6. Concrete conformance witness -/

/-- Concrete `W46-FLUENT-METADATA-CALLBACK-EFFECT` witness covering positive
    controls (contracted borrowed logger, run-closed empty logger) and negative
    fail-closed controls (undeclared query, interior-view out slot, open member,
    unit-empty member, uncontracted logger, custody-effectful logger, releasing
    logger). -/
theorem concrete_w46_fluent_metadata_callback_effect_witness :
    let qContracted : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [.borrowedNoCustody],
      runClosedEmptyAllowed := false
    }
    let qRunEmpty : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [],
      runClosedEmptyAllowed := true
    }
    let qUndeclared : MetadataQueryCall := {
      declaredContract := false,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [.borrowedNoCustody],
      runClosedEmptyAllowed := false
    }
    let qInteriorView : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := true,
      logCallback := .closed [.borrowedNoCustody],
      runClosedEmptyAllowed := false
    }
    let qOpenMember : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .openMember,
      runClosedEmptyAllowed := false
    }
    let qUnitEmpty : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [],
      runClosedEmptyAllowed := false
    }
    let qUncontracted : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [.borrowedNoCustody, .uncontracted],
      runClosedEmptyAllowed := false
    }
    let qEffectful : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [.custodyEffectful],
      runClosedEmptyAllowed := false
    }
    let qReleasing : MetadataQueryCall := {
      declaredContract := true,
      exposesBorrowedInteriorView := false,
      logCallback := .closed [.releasesElement],
      runClosedEmptyAllowed := false
    }
    callerStatus .safe qContracted = .safe ∧
    callerStatus .safe qRunEmpty = .safe ∧
    callerStatus .safe qUndeclared = .unknown ∧
    callerStatus .safe qInteriorView = .unknown ∧
    callerStatus .safe qOpenMember = .unknown ∧
    callerStatus .safe qUnitEmpty = .unknown ∧
    callerStatus .safe qUncontracted = .unknown ∧
    callerStatus .safe qEffectful = .unknown ∧
    callerStatus .safe qReleasing = .unknown := by
  decide

end QCore.W46FluentMetadataCallbackEffect
