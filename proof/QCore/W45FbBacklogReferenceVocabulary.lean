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
# Wrapper-to-chunk reference conservation and v1 fail-closed boundary (card `W45-FB-BACKLOG-REFERENCE-VOCABULARY`)

Formalizes the storage-backlog OB-2 and OB-3 reference-relation obligations and
the `resource_contract_v1` fail-closed boundary (`sb_append_chunk_to_segregated_backlogs`,
`sb_segregate_chunks`, `cb_queue_chunks`):

1. **Verdict lattice (`§L21.2`):**
   `Safe < Pending < Unknown < Unsafe` with monotone join; any `Unknown`
   refusal prevents `Safe` certification.

2. **OB-2 & OB-3 wrapper-to-chunk reference conservation:**
   Models a collection of chunks (`ChunkStatus.live` / `ChunkStatus.closed`)
   and active wrapper-to-chunk references `WrapperRef := (wrapperId, queueId, chunkId)`.
   * **OB-2 (`Ob2Invariant`):** no chunk is closed while any live wrapper refers
     to it (`∀ r ∈ refs, chunks r.chunkId = .live`). Closing a chunk while a
     wrapper still refers to it (the `-3` partial fan-out arm of
     `sb_append_chunk_to_segregated_backlogs`) triggers `.ob2Violation` (UAF).
   * **OB-3 (`Ob3Invariant`):** at most one wrapper per `(chunkId, queueId)` pair
     in `refs`. Attaching a second distinct wrapper for the same chunk into the
     same queue triggers `.ob3Violation`.
   * Every continuing `.ok` step and trace from `initialRefState` conserves both
     `Ob2Invariant` and `Ob3Invariant`; detaching all referring wrappers before
     closing the chunk succeeds and preserves both invariants.

3. **v1 capability boundary & zero-reach of a relation clause alone:**
   `resource_contract_v1` states only argument and result custody and provides
   none of the three mechanisms OB-2/OB-3 require:
   * a C09 wrapper-to-chunk reference relation (`hasReferenceRelation = false`),
   * return-conditioned clauses (`hasReturnConditionedClause = false`), and
   * per-element abstract identities for list iteration (`hasPerElementIdentity = false`).
   Under `v1Capabilities`, every OB-2/OB-3 target classifies fail-closed as
   `AnalysisStatus.unknown` (never `.safe`, never an upstream defect claim).
   Even with a reference relation alone (`⟨true, false, false⟩`), list-element
   close (`stream->chunks` / wrapper element) and return-conditioned loop
   fan-out remain `.unknown`.

4. **Gateway v1 fail-closed enforcement (`legacy_container_publication`,
   `legacy_retained_by`, `legacy_c`):**
   * Single wrapper carrying one live chunk into a caller queue (rule 12d)
     certifies `AnalysisStatus.safe`.
   * Releasing a retaining wrapper holder before closing the retained chunk
     (rule 12t) certifies `AnalysisStatus.safe`.
   * Publishing a second wrapper referencing an already-carried chunk fails
     closed as `AnalysisStatus.unknown` (never `.safe`).
   * Closing a chunk after a wrapper carried it into a queue reports
     `AnalysisStatus.unsafe_` (`ReleaseAfterEscape`, never `.safe`).
   * Closing an untracked element chunk iterated from `stream->chunks` without
     per-element identity fails closed as `AnalysisStatus.unknown` (never `.safe`).
   * Closing a chunk while a wrapper still retains it (rule 12t
     `refuse_release_of_held`) fails closed as `AnalysisStatus.unknown`
     (never `.safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs` (rules 10d, 12d)
* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (rule 12t `refuse_release_of_held`, `holder_released`, `report_exit`)
* `crates/qcore-c-gateway/src/legacy_c.rs`
* `crates/qcore-c-gateway/tests/w45_fb_backlog_reference_vocabulary.rs`
-/

namespace QCore.W45FbBacklogReferenceVocabulary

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

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-! ## 2. OB-2 & OB-3 wrapper-to-chunk reference conservation model -/

/-- Lifecycle status of a storage chunk. -/
inductive ChunkStatus where
  | live
  | closed
  deriving DecidableEq, Repr

/-- A live backlog wrapper `wrapperId` linked into queue `queueId` referring
    to chunk `chunkId`. -/
structure WrapperRef where
  wrapperId : Nat
  queueId : Nat
  chunkId : Nat
  deriving DecidableEq, Repr

/-- Abstract heap state of chunks (tracked via the closed-chunk set) and active
    wrapper-to-chunk references. -/
structure RefState where
  closedChunks : List Nat
  refs : List WrapperRef
  deriving DecidableEq, Repr

/-- Whether chunk `c` has been closed. -/
def isClosed (s : RefState) (c : Nat) : Bool :=
  s.closedChunks.contains c

/-- Initial state: no chunk is closed and no wrapper references exist. -/
def initialRefState : RefState :=
  { closedChunks := [], refs := [] }

/-- Whether any active wrapper refers to `chunkId`. -/
def hasOutstandingRef (refs : List WrapperRef) (chunkId : Nat) : Bool :=
  refs.any (fun r => r.chunkId == chunkId)

/-- Whether queue `queueId` already holds a wrapper referring to `chunkId`
    (OB-3 check). -/
def hasQueueChunkRef (refs : List WrapperRef) (queueId chunkId : Nat) : Bool :=
  refs.any (fun r => r.queueId == queueId && r.chunkId == chunkId)

/-- Whether `wrapperId` is already present in `refs`. -/
def hasWrapper (refs : List WrapperRef) (wrapperId : Nat) : Bool :=
  refs.any (fun r => r.wrapperId == wrapperId)

/-- OB-2 invariant: no chunk is closed while a wrapper refers to it. -/
def Ob2Invariant (s : RefState) : Prop :=
  ∀ r ∈ s.refs, isClosed s r.chunkId = false

/-- OB-3 invariant: at most one wrapper per `(chunkId, queueId)` pair. -/
def Ob3Invariant (s : RefState) : Prop :=
  ∀ r1 ∈ s.refs, ∀ r2 ∈ s.refs,
    r1.chunkId = r2.chunkId → r1.queueId = r2.queueId → r1.wrapperId = r2.wrapperId

/-- Operations on the wrapper-to-chunk reference graph. -/
inductive RefOp where
  /-- Attach wrapper `w` in queue `q` referring to chunk `c`. -/
  | attachWrapper (w q c : Nat)
  /-- Detach / destroy wrapper `w`, removing its chunk reference. -/
  | detachWrapper (w : Nat)
  /-- Close chunk `c` (`cio_chunk_close` / `flb_input_chunk_destroy`). -/
  | closeChunk (c : Nat)
  deriving DecidableEq, Repr

/-- Outcome of a reference-graph transition. -/
inductive RefOutcome where
  | ok (state : RefState)
  /-- OB-2 violation: closing a chunk with an outstanding wrapper reference,
      or attaching a wrapper to an already-closed chunk (use-after-free). -/
  | ob2Violation
  /-- OB-3 violation: attaching a second wrapper for the same chunk in the
      same queue (or reusing a live wrapper identity). -/
  | ob3Violation
  /-- Double close of an already-closed chunk. -/
  | doubleClose
  deriving DecidableEq, Repr

/-- Single-step transition enforcing OB-2 and OB-3. -/
def refStep (s : RefState) : RefOp → RefOutcome
  | .attachWrapper w q c =>
    if isClosed s c then
      .ob2Violation
    else if hasQueueChunkRef s.refs q c || hasWrapper s.refs w then
      .ob3Violation
    else
      .ok { closedChunks := s.closedChunks, refs := ⟨w, q, c⟩ :: s.refs }
  | .detachWrapper w =>
    .ok { closedChunks := s.closedChunks, refs := s.refs.filter (fun r => r.wrapperId != w) }
  | .closeChunk c =>
    if isClosed s c then
      .doubleClose
    else if hasOutstandingRef s.refs c then
      .ob2Violation
    else
      .ok {
        closedChunks := c :: s.closedChunks
        refs := s.refs
      }

/-- Execute a list of operations; violations absorb. -/
def runRef : RefOutcome → List RefOp → RefOutcome
  | out, [] => out
  | .ok s, op :: ops => runRef (refStep s op) ops
  | .ob2Violation, _ :: _ => .ob2Violation
  | .ob3Violation, _ :: _ => .ob3Violation
  | .doubleClose, _ :: _ => .doubleClose

theorem runRef_ob2Violation (ops : List RefOp) :
    runRef .ob2Violation ops = .ob2Violation := by
  cases ops <;> rfl

theorem runRef_ob3Violation (ops : List RefOp) :
    runRef .ob3Violation ops = .ob3Violation := by
  cases ops <;> rfl

theorem runRef_doubleClose (ops : List RefOp) :
    runRef .doubleClose ops = .doubleClose := by
  cases ops <;> rfl

private theorem hasOutstandingRef_false_forall
    (refs : List WrapperRef) (c : Nat)
    (h : hasOutstandingRef refs c = false) :
    ∀ r ∈ refs, r.chunkId ≠ c := by
  intro r hmem heq
  have hany : hasOutstandingRef refs c = true := by
    simp only [hasOutstandingRef, List.any_eq_true]
    exact ⟨r, hmem, by simp [heq]⟩
  rw [hany] at h
  cases h

private theorem hasQueueChunkRef_false_forall
    (refs : List WrapperRef) (q c : Nat)
    (h : hasQueueChunkRef refs q c = false) :
    ∀ r ∈ refs, ¬ (r.queueId = q ∧ r.chunkId = c) := by
  intro r hmem ⟨hq, hc⟩
  have hany : hasQueueChunkRef refs q c = true := by
    simp only [hasQueueChunkRef, List.any_eq_true]
    exact ⟨r, hmem, by simp [hq, hc]⟩
  rw [hany] at h
  cases h

/-- Every continuing `refStep` conserves `Ob2Invariant`. -/
theorem refStep_preserves_ob2 (s : RefState) (op : RefOp)
    (hOb2 : Ob2Invariant s) (s' : RefState)
    (hStep : refStep s op = .ok s') :
    Ob2Invariant s' := by
  cases op with
  | attachWrapper w q c =>
    simp only [refStep] at hStep
    cases hc : isClosed s c with
    | true => simp [hc] at hStep
    | false =>
      simp only [hc, Bool.false_eq_true, ↓reduceIte] at hStep
      cases hdup : (hasQueueChunkRef s.refs q c || hasWrapper s.refs w) with
      | true => simp [hdup] at hStep
      | false =>
        simp only [hdup, Bool.false_eq_true, ↓reduceIte, RefOutcome.ok.injEq] at hStep
        subst hStep
        intro r hmem
        simp only [List.mem_cons] at hmem
        cases hmem with
        | inl heq =>
          subst heq
          exact hc
        | inr htail =>
          exact hOb2 r htail
  | detachWrapper w =>
    simp only [refStep, RefOutcome.ok.injEq] at hStep
    subst hStep
    intro r hmem
    simp only [List.mem_filter] at hmem
    exact hOb2 r hmem.1
  | closeChunk c =>
    simp only [refStep] at hStep
    cases hc : isClosed s c with
    | true => simp [hc] at hStep
    | false =>
      simp only [hc, Bool.false_eq_true, ↓reduceIte] at hStep
      cases href : hasOutstandingRef s.refs c with
      | true => simp [href] at hStep
      | false =>
        simp only [href, Bool.false_eq_true, ↓reduceIte, RefOutcome.ok.injEq] at hStep
        subst hStep
        intro r hmem
        have hne : r.chunkId ≠ c := hasOutstandingRef_false_forall s.refs c href r hmem
        have hprev : isClosed s r.chunkId = false := hOb2 r hmem
        simp [isClosed] at hprev ⊢
        exact ⟨hne, hprev⟩

/-- Every continuing `refStep` conserves `Ob3Invariant`. -/
theorem refStep_preserves_ob3 (s : RefState) (op : RefOp)
    (hOb3 : Ob3Invariant s) (s' : RefState)
    (hStep : refStep s op = .ok s') :
    Ob3Invariant s' := by
  cases op with
  | attachWrapper w q c =>
    simp only [refStep] at hStep
    cases hc : isClosed s c with
    | true => simp [hc] at hStep
    | false =>
      simp only [hc, Bool.false_eq_true, ↓reduceIte] at hStep
      cases hq : hasQueueChunkRef s.refs q c with
      | true => simp [hq] at hStep
      | false =>
        cases hw : hasWrapper s.refs w with
        | true => simp [hq, hw] at hStep
        | false =>
          simp only [hq, hw, Bool.or_false, Bool.false_eq_true, ↓reduceIte, RefOutcome.ok.injEq] at hStep
          subst hStep
          have hno := hasQueueChunkRef_false_forall s.refs q c hq
          intro r1 h1 r2 h2 hchunk hqueue
          simp only [List.mem_cons] at h1 h2
          rcases h1 with rfl | h1' <;> rcases h2 with rfl | h2'
          · rfl
          · exfalso
            exact hno r2 h2' ⟨hqueue.symm, hchunk.symm⟩
          · exfalso
            exact hno r1 h1' ⟨hqueue, hchunk⟩
          · exact hOb3 r1 h1' r2 h2' hchunk hqueue
  | detachWrapper w =>
    simp only [refStep, RefOutcome.ok.injEq] at hStep
    subst hStep
    intro r1 h1 r2 h2 hchunk hqueue
    simp only [List.mem_filter] at h1 h2
    exact hOb3 r1 h1.1 r2 h2.1 hchunk hqueue
  | closeChunk c =>
    simp only [refStep] at hStep
    cases hc : isClosed s c with
    | true => simp [hc] at hStep
    | false =>
      simp only [hc, Bool.false_eq_true, ↓reduceIte] at hStep
      cases href : hasOutstandingRef s.refs c with
      | true => simp [href] at hStep
      | false =>
        simp only [href, Bool.false_eq_true, ↓reduceIte, RefOutcome.ok.injEq] at hStep
        subst hStep
        exact hOb3

private theorem runRef_preserves_ob2_and_ob3_aux (ops : List RefOp) :
    ∀ (s s' : RefState), Ob2Invariant s → Ob3Invariant s →
      runRef (.ok s) ops = .ok s' → Ob2Invariant s' ∧ Ob3Invariant s' := by
  induction ops with
  | nil =>
    intro s s' h2 h3 h
    simp only [runRef, RefOutcome.ok.injEq] at h
    subst h
    exact ⟨h2, h3⟩
  | cons op rest ih =>
    intro s s' h2 h3 h
    simp only [runRef] at h
    cases hStep : refStep s op with
    | ok s1 =>
      rw [hStep] at h
      exact ih s1 s'
        (refStep_preserves_ob2 s op h2 s1 hStep)
        (refStep_preserves_ob3 s op h3 s1 hStep)
        h
    | ob2Violation =>
      rw [hStep, runRef_ob2Violation] at h
      cases h
    | ob3Violation =>
      rw [hStep, runRef_ob3Violation] at h
      cases h
    | doubleClose =>
      rw [hStep, runRef_doubleClose] at h
      cases h

/-- Every continuing trace from `initialRefState` conserves both OB-2 and OB-3. -/
theorem runRef_preserves_ob2_and_ob3 (ops : List RefOp) (s' : RefState)
    (hRun : runRef (.ok initialRefState) ops = .ok s') :
    Ob2Invariant s' ∧ Ob3Invariant s' := by
  apply runRef_preserves_ob2_and_ob3_aux ops initialRefState s'
  · intro r hmem; cases hmem
  · intro r1 h1; cases h1
  · exact hRun

/-- Partial fan-out (`-3` arm of `sb_append_chunk_to_segregated_backlogs`):
    attaching wrapper `w1` in queue `q1` for chunk `c` and closing `c` without
    detaching `w1` triggers `.ob2Violation` (use-after-free). -/
theorem partial_fanout_close_triggers_ob2_violation
    (w1 q1 c : Nat) (rest : List RefOp) :
    runRef (.ok initialRefState) (.attachWrapper w1 q1 c :: .closeChunk c :: rest) =
      .ob2Violation := by
  simp [initialRefState, isClosed, runRef, refStep, hasQueueChunkRef, hasWrapper,
        hasOutstandingRef, runRef_ob2Violation]

/-- OB-3 violation: attaching a second distinct wrapper `w2` for the same chunk
    `c` in the same queue `q` triggers `.ob3Violation`. -/
theorem duplicate_wrapper_same_queue_triggers_ob3_violation
    (w1 w2 q c : Nat) (rest : List RefOp) :
    runRef (.ok initialRefState) (.attachWrapper w1 q c :: .attachWrapper w2 q c :: rest) =
      .ob3Violation := by
  simp [initialRefState, isClosed, runRef, refStep, hasQueueChunkRef, hasWrapper,
        runRef_ob3Violation]

/-- Positive control: detaching wrapper `w1` before closing chunk `c` succeeds
    and preserves OB-2 and OB-3. -/
theorem detach_then_close_succeeds (w1 q1 c : Nat) :
    ∃ s', runRef (.ok initialRefState)
      [.attachWrapper w1 q1 c, .detachWrapper w1, .closeChunk c] = .ok s' ∧
      Ob2Invariant s' ∧ Ob3Invariant s' := by
  refine ⟨{ closedChunks := [c], refs := [] }, ?_, ?_, ?_⟩
  · simp [initialRefState, isClosed, runRef, refStep, hasQueueChunkRef, hasWrapper, hasOutstandingRef]
  · intro r hmem; cases hmem
  · intro r1 h1; cases h1

/-! ## 3. v1 vocabulary capability boundary (fail-closed `Unknown`) -/

/-- The three vocabulary capabilities required to discharge OB-2 and OB-3 on
    the storage-backlog slice (`W45-FB-BACKLOG-REFERENCE-VOCABULARY`). -/
structure VocabularyCapabilities where
  /-- C09 wrapper-to-chunk reference relation (close requires no outstanding ref). -/
  hasReferenceRelation : Bool
  /-- Return-conditioned summary clauses for fan-out loop callees. -/
  hasReturnConditionedClause : Bool
  /-- Per-element abstract identities for admitted list iterations (`stream->chunks`). -/
  hasPerElementIdentity : Bool
  deriving DecidableEq, Repr

/-- `resource_contract_v1` states none of the three mechanisms. -/
def v1Capabilities : VocabularyCapabilities :=
  ⟨false, false, false⟩

/-- A relation clause alone without return-conditioned clauses or per-element
    identity (measured reach 0 on the storage-backlog slice). -/
def relationOnlyCapabilities : VocabularyCapabilities :=
  ⟨true, false, false⟩

/-- Full discharge capabilities (`W45-FB-BACKLOG-REFERENCE-VOCABULARY` DISCHARGE). -/
def fullBacklogCapabilities : VocabularyCapabilities :=
  ⟨true, true, true⟩

/-- OB-2 / OB-3 verification targets in the storage-backlog slice. -/
inductive BacklogObTarget where
  /-- OB-2 partial fan-out close (`sb_append_chunk_to_segregated_backlogs` `-3` arm). -/
  | ob2PartialFanoutClose
  /-- OB-3 per-queue uniqueness (at most one wrapper per chunk per queue). -/
  | ob3PerQueueUniqueness
  /-- Closing a chunk iterated from `stream->chunks` (`sb_segregate_chunks`). -/
  | perElementListClose
  /-- Fan-out insertion inside a loop whose callee returns status codes. -/
  | returnConditionedLoopFanout
  deriving DecidableEq, Repr

/-- Fail-closed classification of a backlog OB-2/OB-3 target given available
    vocabulary capabilities: any missing required capability yields `.unknown`
    (never `.safe`). -/
def classifyBacklogTarget (caps : VocabularyCapabilities) : BacklogObTarget → AnalysisStatus
  | .ob2PartialFanoutClose =>
    if caps.hasReferenceRelation && caps.hasReturnConditionedClause && caps.hasPerElementIdentity then
      .safe
    else
      .unknown
  | .ob3PerQueueUniqueness =>
    if caps.hasReferenceRelation && caps.hasPerElementIdentity then
      .safe
    else
      .unknown
  | .perElementListClose =>
    if caps.hasReferenceRelation && caps.hasPerElementIdentity then
      .safe
    else
      .unknown
  | .returnConditionedLoopFanout =>
    if caps.hasReferenceRelation && caps.hasReturnConditionedClause then
      .safe
    else
      .unknown

/-- Under `resource_contract_v1`, every OB-2 / OB-3 target classifies
    fail-closed as `AnalysisStatus.unknown`. -/
theorem v1_all_backlog_targets_unknown (t : BacklogObTarget) :
    classifyBacklogTarget v1Capabilities t = .unknown := by
  cases t <;> rfl

/-- Under `resource_contract_v1`, no OB-2 / OB-3 target ever certifies `Safe`. -/
theorem v1_all_backlog_targets_never_safe (t : BacklogObTarget) :
    classifyBacklogTarget v1Capabilities t ≠ .safe := by
  rw [v1_all_backlog_targets_unknown]
  decide

/-- A reference-relation clause alone (without return-conditioned clauses or
    per-element identity) still leaves every storage-backlog slice target
    fail-closed (`Unknown`, measured reach 0). -/
theorem relation_alone_all_slice_targets_unknown (t : BacklogObTarget) :
    classifyBacklogTarget relationOnlyCapabilities t = .unknown := by
  cases t <;> rfl

/-- Full discharge capabilities enable certification of every target. -/
theorem full_capabilities_discharge_all_targets (t : BacklogObTarget) :
    classifyBacklogTarget fullBacklogCapabilities t = .safe := by
  cases t <;> rfl

/-! ## 4. Gateway v1 enforcement boundary (`legacy_container_publication`, `legacy_retained_by`) -/

/-- Concrete v1 gateway scenarios tested in
    `crates/qcore-c-gateway/tests/w45_fb_backlog_reference_vocabulary.rs`. -/
inductive GatewayV1Scenario where
  /-- Positive control (rule 12d): one wrapper carries one live chunk into a
      caller queue and exits cleanly. -/
  | singleWrapperCarriedChunk
  /-- Positive control (rule 12t): retaining wrapper is destroyed before the
      retained chunk is closed. -/
  | releaseHolderThenCloseChunk
  /-- OB-3 / fan-out negative control (rule 12d): a second wrapper links an
      already-carried chunk and attempts publication into a queue. -/
  | secondWrapperSameChunk
  /-- OB-2 negative control (rule 12d): closing a chunk after a wrapper
      carried it into a caller queue (`ReleaseAfterEscape`). -/
  | closeCarriedChunk
  /-- Per-element identity negative control (rule 5l): closing an untracked
      element chunk iterated from `stream->chunks`. -/
  | closeUntrackedElementChunk
  /-- Rule 12t negative control (`refuse_release_of_held`): closing a chunk
      while a wrapper still retains it. -/
  | closeHeldChunk
  /-- Rule 12t negative control (`report_exit`): publishing a retaining
      wrapper and returning while it still holds the chunk. -/
  | returnWithRetainingWrapper
  deriving DecidableEq, Repr

/-- Verdict enforced by the gateway for each v1 scenario. -/
def gatewayV1Verdict : GatewayV1Scenario → AnalysisStatus
  | .singleWrapperCarriedChunk => .safe
  | .releaseHolderThenCloseChunk => .safe
  | .secondWrapperSameChunk => .unknown
  | .closeCarriedChunk => .unsafe_
  | .closeUntrackedElementChunk => .unknown
  | .closeHeldChunk => .unknown
  | .returnWithRetainingWrapper => .unknown

theorem v1_single_wrapper_carried_chunk_safe :
    gatewayV1Verdict .singleWrapperCarriedChunk = .safe := rfl

theorem v1_release_holder_then_close_chunk_safe :
    gatewayV1Verdict .releaseHolderThenCloseChunk = .safe := rfl

theorem v1_second_wrapper_same_chunk_unknown :
    gatewayV1Verdict .secondWrapperSameChunk = .unknown := rfl

theorem v1_close_carried_chunk_unsafe :
    gatewayV1Verdict .closeCarriedChunk = .unsafe_ := rfl

theorem v1_close_untracked_element_chunk_unknown :
    gatewayV1Verdict .closeUntrackedElementChunk = .unknown := rfl

theorem v1_close_held_chunk_unknown :
    gatewayV1Verdict .closeHeldChunk = .unknown := rfl

theorem v1_return_with_retaining_wrapper_unknown :
    gatewayV1Verdict .returnWithRetainingWrapper = .unknown := rfl

/-- None of the five OB-2 / OB-3 negative scenarios ever certifies `Safe` in v1. -/
theorem v1_negative_scenarios_never_safe :
    gatewayV1Verdict .secondWrapperSameChunk ≠ .safe ∧
    gatewayV1Verdict .closeCarriedChunk ≠ .safe ∧
    gatewayV1Verdict .closeUntrackedElementChunk ≠ .safe ∧
    gatewayV1Verdict .closeHeldChunk ≠ .safe ∧
    gatewayV1Verdict .returnWithRetainingWrapper ≠ .safe := by
  decide

/-- Concrete conformance witness for `W45-FB-BACKLOG-REFERENCE-VOCABULARY`. -/
theorem concrete_w45_fb_backlog_reference_vocabulary_witness :
    classifyBacklogTarget v1Capabilities .ob2PartialFanoutClose = .unknown ∧
    classifyBacklogTarget v1Capabilities .ob3PerQueueUniqueness = .unknown ∧
    classifyBacklogTarget relationOnlyCapabilities .perElementListClose = .unknown ∧
    classifyBacklogTarget fullBacklogCapabilities .ob2PartialFanoutClose = .safe ∧
    runRef (.ok initialRefState) [.attachWrapper 1 10 100, .closeChunk 100] = .ob2Violation ∧
    runRef (.ok initialRefState) [.attachWrapper 1 10 100, .attachWrapper 2 10 100] = .ob3Violation ∧
    gatewayV1Verdict .singleWrapperCarriedChunk = .safe ∧
    gatewayV1Verdict .closeUntrackedElementChunk = .unknown ∧
    gatewayV1Verdict .closeHeldChunk = .unknown := by
  decide

end QCore.W45FbBacklogReferenceVocabulary
