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

import QCore.ContainerPublication

/-!
# Backlog OB-1 publication & indirect-access fail-closed model (card `W45-FB-BACKLOG-PUBLICATION-BLOCKED`)

Formalizes the rule-10d intrusive-container publication enforcement and the
fail-closed indirect-access preservation for Fluent Bit's segregated backlog
append/remove path (`sb_append_chunk_to_segregated_backlog`, obligation OB-1):

1. **Single-queue publication discharges `Safe` with unique membership.**
   Linking a live owned wrapper into a caller-supplied queue (`Container.callerFormal`)
   transitions custody from `.live` to `.published` with exactly one recorded
   queue, discharging the exit obligation as `AnalysisStatus.safe`.
2. **Double-publication into a second queue fails closed (`Unknown`).**
   Attempting a second `publishQueue` while the wrapper is already `.published`
   is refused by `ContainerPublication.step` (since only a `.live` identity can
   be published). The refusal is absorbing, so the verdict is `AnalysisStatus.unknown`
   and never `.safe`. Reachable `.ok` states maintain the OB-1 invariant
   `publishedQueues.length ≤ 1` (and `= 1` whenever `custody = .published`).
3. **Release after publication is `Unsafe` (`ReleaseAfterEscape`).**
   Calling `release` on a `.published` wrapper produces `.violation`, which is
   absorbing and yields `AnalysisStatus.unsafe_` (never `.safe`).
4. **Unmodeled indirect counter access preserves fail-closed `Unknown`.**
   Reading or updating the multi-hop byte counter
   `backlog->ins->fs_backlog_chunks_size` sets `unmodeled := true` without
   fabricating a custody leak. Once `unmodeled` is set, no subsequent operation
   (including a valid single-queue publication) can restore `AnalysisStatus.safe`;
   an otherwise discharged wrapper evaluates to `AnalysisStatus.unknown`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs` (`apply_with`, `settled_site`, `refuse`)
* `crates/qcore-c-gateway/tests/w45_fb_backlog_publication_blocked.rs`
-/

namespace QCore.W45FbBacklogPublicationBlocked

open QCore.ContainerPublication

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

/-- Projection of `ContainerPublication.Verdict` into `AnalysisStatus`. -/
def verdictToStatus : Verdict → AnalysisStatus
  | .safe => .safe
  | .unknown => .unknown
  | .provisionalUnsafe => .unsafe_

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

/-! ## 2. Backlog publication state machine with indirect-access tracking -/

/-- Operations along a segregated-backlog wrapper lifecycle. -/
inductive BacklogOp where
  /-- Rule 10d publication into queue `queueId` reached from `container`. -/
  | publishQueue (queueId : Nat) (container : Container)
  /-- Rule 10d unlink (`mk_list_del`), restoring direct custody. -/
  | unpublish
  /-- Custody release (`q_free`). -/
  | release
  /-- Return transfer (`return w`). -/
  | ret
  /-- Unmodeled multi-hop indirect access (e.g. `backlog->ins->fs_backlog_chunks_size`). -/
  | indirectCounterAccess
  deriving DecidableEq, Repr

/-- Tracked state of one owned backlog wrapper along a straight-line path. -/
structure BacklogState where
  custody : Status
  publishedQueues : List Nat
  unmodeled : Bool
  deriving DecidableEq, Repr

/-- Step outcome: continuing state, fail-closed custody refusal, or violation. -/
inductive BacklogOutcome where
  | ok (state : BacklogState)
  | refused
  | violation
  deriving DecidableEq, Repr

/-- Initial state immediately after acquiring a live wrapper (`q_alloc` + non-null check). -/
def initialLive : BacklogOutcome :=
  .ok ⟨.live, [], false⟩

/-- Single-step transition extending `QCore.ContainerPublication.step`. -/
def backlogStep (s : BacklogState) : BacklogOp → BacklogOutcome
  | .publishQueue q c =>
    match step s.custody (.publish c) with
    | .ok .published => .ok ⟨.published, q :: s.publishedQueues, s.unmodeled⟩
    | .ok st => .ok ⟨st, s.publishedQueues, s.unmodeled⟩
    | .refused => .refused
    | .violation => .violation
  | .unpublish =>
    match step s.custody .unpublish with
    | .ok .live => .ok ⟨.live, [], s.unmodeled⟩
    | .ok st => .ok ⟨st, s.publishedQueues, s.unmodeled⟩
    | .refused => .refused
    | .violation => .violation
  | .release =>
    match step s.custody .release with
    | .ok st => .ok ⟨st, s.publishedQueues, s.unmodeled⟩
    | .refused => .refused
    | .violation => .violation
  | .ret =>
    match step s.custody .ret with
    | .ok st => .ok ⟨st, s.publishedQueues, s.unmodeled⟩
    | .refused => .refused
    | .violation => .violation
  | .indirectCounterAccess =>
    .ok ⟨s.custody, s.publishedQueues, true⟩

/-- Execute a sequence of backlog operations; `.refused` and `.violation` absorb. -/
def runBacklog : BacklogOutcome → List BacklogOp → BacklogOutcome
  | outcome, [] => outcome
  | .ok s, op :: ops => runBacklog (backlogStep s op) ops
  | .refused, _ :: _ => .refused
  | .violation, _ :: _ => .violation

/-- Exit verdict for a backlog wrapper path:
    * `.violation` → `.unsafe_` (`ReleaseAfterEscape` / double release);
    * `.refused` → `.unknown` (fail-closed refusal, e.g. double publication);
    * `.ok s` with `.live` custody → `.unsafe_` (leak at exit);
    * `.ok s` with `s.unmodeled = true` → `.unknown` (fail-closed indirect access);
    * otherwise → `.safe`. -/
def backlogVerdict : BacklogOutcome → AnalysisStatus
  | .violation => .unsafe_
  | .refused => .unknown
  | .ok s =>
    if s.custody = .live then
      .unsafe_
    else if s.unmodeled then
      .unknown
    else
      .safe

theorem runBacklog_refused (ops : List BacklogOp) :
    runBacklog .refused ops = .refused := by
  cases ops <;> rfl

theorem runBacklog_violation (ops : List BacklogOp) :
    runBacklog .violation ops = .violation := by
  cases ops <;> rfl

/-! ## 3. OB-1 queue-uniqueness invariant -/

/-- Structural OB-1 queue-membership invariant for a continuing `BacklogState`:
    * while `.live`, the wrapper is in no queue (`publishedQueues = []`);
    * while `.published`, the wrapper is in exactly one queue (`publishedQueues.length = 1`);
    * in every continuing state, `publishedQueues.length ≤ 1`. -/
def QueueInvariant (s : BacklogState) : Prop :=
  (s.custody = .live → s.publishedQueues = []) ∧
  (s.custody = .published → s.publishedQueues.length = 1) ∧
  s.publishedQueues.length ≤ 1

theorem backlogStep_preserves_queueInvariant (s : BacklogState) (op : BacklogOp)
    (hInv : QueueInvariant s) (s' : BacklogState)
    (hStep : backlogStep s op = .ok s') :
    QueueInvariant s' := by
  rcases hInv with ⟨hLive, hPub, hLe⟩
  cases op with
  | publishQueue q c =>
    cases hc : s.custody <;> cases c <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    have hEmpty : s.publishedQueues = [] := hLive hc
    simp [QueueInvariant, hEmpty]
  | unpublish =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    simp [QueueInvariant]
  | release =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    have hEmpty : s.publishedQueues = [] := hLive hc
    simp [QueueInvariant, hEmpty]
  | ret =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    have hEmpty : s.publishedQueues = [] := hLive hc
    simp [QueueInvariant, hEmpty]
  | indirectCounterAccess =>
    simp [backlogStep] at hStep
    subst hStep
    exact ⟨hLive, hPub, hLe⟩

theorem runBacklog_preserves_queueInvariant (ops : List BacklogOp)
    (s s' : BacklogState) (hInv : QueueInvariant s)
    (hRun : runBacklog (.ok s) ops = .ok s') :
    QueueInvariant s' := by
  induction ops generalizing s with
  | nil =>
    simp [runBacklog] at hRun
    subst hRun
    exact hInv
  | cons op rest ih =>
    simp [runBacklog] at hRun
    cases hStep : backlogStep s op with
    | ok s1 =>
      rw [hStep] at hRun
      exact ih s1 (backlogStep_preserves_queueInvariant s op hInv s1 hStep) hRun
    | refused =>
      rw [hStep, runBacklog_refused] at hRun
      cases hRun
    | violation =>
      rw [hStep, runBacklog_violation] at hRun
      cases hRun

/-- Every continuing state reachable from `initialLive` satisfies OB-1's
    single-queue invariant (`publishedQueues.length ≤ 1`, and `= 1` while
    published). -/
theorem reachable_ok_satisfies_ob1_uniqueness (ops : List BacklogOp) (s : BacklogState)
    (hRun : runBacklog initialLive ops = .ok s) :
    QueueInvariant s := by
  apply runBacklog_preserves_queueInvariant ops ⟨.live, [], false⟩ s _ hRun
  simp [QueueInvariant]

/-! ## 4. Single-queue publication, double-publication refusal, release-after-publication -/

/-- Single-queue publication into a caller-supplied queue certifies `Safe`. -/
theorem single_queue_publication_safe (q : Nat) :
    backlogVerdict (runBacklog initialLive [.publishQueue q .callerFormal]) = .safe := by
  rfl

/-- Single-queue publication records exactly one queue `[q]`. -/
theorem single_queue_publication_records_one_queue (q : Nat) :
    runBacklog initialLive [.publishQueue q .callerFormal] = .ok ⟨.published, [q], false⟩ := by
  rfl

/-- Unlinking from queue `q1` and re-publishing into queue `q2` certifies `Safe`
    with unique membership `[q2]`. -/
theorem publish_unpublish_republish_safe (q1 q2 : Nat) :
    backlogVerdict
      (runBacklog initialLive
        [.publishQueue q1 .callerFormal, .unpublish, .publishQueue q2 .callerFormal]) = .safe := by
  rfl

/-- Double-publication into a second queue without an intervening unlink fails
    closed as `Unknown`. -/
theorem double_publication_refused (q1 q2 : Nat) (rest : List BacklogOp) :
    backlogVerdict
      (runBacklog initialLive
        (.publishQueue q1 .callerFormal :: .publishQueue q2 .callerFormal :: rest)) = .unknown := by
  simp [initialLive, runBacklog, backlogStep, step, runBacklog_refused, backlogVerdict]

/-- Double-publication into a second queue never certifies `Safe`. -/
theorem double_publication_never_safe (q1 q2 : Nat) (rest : List BacklogOp) :
    backlogVerdict
      (runBacklog initialLive
        (.publishQueue q1 .callerFormal :: .publishQueue q2 .callerFormal :: rest)) ≠ .safe := by
  rw [double_publication_refused]
  decide

/-- Publication into a non-caller container (e.g. a local list) fails closed as
    `Unknown`. -/
theorem publish_other_container_refused (q : Nat) (rest : List BacklogOp) :
    backlogVerdict (runBacklog initialLive (.publishQueue q .other :: rest)) = .unknown := by
  simp [initialLive, runBacklog, backlogStep, step, runBacklog_refused, backlogVerdict]

/-- Releasing a wrapper after publication produces `Unsafe` (`ReleaseAfterEscape`). -/
theorem release_after_publication_unsafe (q : Nat) (rest : List BacklogOp) :
    backlogVerdict
      (runBacklog initialLive (.publishQueue q .callerFormal :: .release :: rest)) = .unsafe_ := by
  simp [initialLive, runBacklog, backlogStep, step, runBacklog_violation, backlogVerdict]

/-- Releasing a wrapper after publication never certifies `Safe`. -/
theorem release_after_publication_never_safe (q : Nat) (rest : List BacklogOp) :
    backlogVerdict
      (runBacklog initialLive (.publishQueue q .callerFormal :: .release :: rest)) ≠ .safe := by
  rw [release_after_publication_unsafe]
  decide

/-! ## 5. Indirect-access fail-closed preservation (`backlog->ins->fs_backlog_chunks_size`) -/

/-- `unmodeled = true` is monotone across `backlogStep`: no subsequent
    operation can clear an unmodeled indirect access. -/
theorem unmodeled_step_monotone (s : BacklogState) (op : BacklogOp)
    (hUnm : s.unmodeled = true) (s' : BacklogState)
    (hStep : backlogStep s op = .ok s') :
    s'.unmodeled = true := by
  cases op with
  | publishQueue q c =>
    cases hc : s.custody <;> cases c <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    exact hUnm
  | unpublish =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    exact hUnm
  | release =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    exact hUnm
  | ret =>
    cases hc : s.custody <;> simp [backlogStep, step, hc] at hStep
    subst hStep
    exact hUnm
  | indirectCounterAccess =>
    simp [backlogStep] at hStep
    subst hStep
    rfl

/-- `unmodeled = true` is monotone across any sequence of operations. -/
theorem unmodeled_run_monotone (ops : List BacklogOp) (s s' : BacklogState)
    (hUnm : s.unmodeled = true)
    (hRun : runBacklog (.ok s) ops = .ok s') :
    s'.unmodeled = true := by
  induction ops generalizing s with
  | nil =>
    simp [runBacklog] at hRun
    subst hRun
    exact hUnm
  | cons op rest ih =>
    simp [runBacklog] at hRun
    cases hStep : backlogStep s op with
    | ok s1 =>
      rw [hStep] at hRun
      exact ih s1 (unmodeled_step_monotone s op hUnm s1 hStep) hRun
    | refused =>
      rw [hStep, runBacklog_refused] at hRun
      cases hRun
    | violation =>
      rw [hStep, runBacklog_violation] at hRun
      cases hRun

/-- Once an unmodeled indirect counter access occurs, no sequence of subsequent
    operations can certify `Safe`. -/
theorem indirect_counter_access_never_safe (s : BacklogState) (ops : List BacklogOp) :
    backlogVerdict (runBacklog (.ok s) (.indirectCounterAccess :: ops)) ≠ .safe := by
  simp only [runBacklog, backlogStep]
  cases hRun : runBacklog (.ok ⟨s.custody, s.publishedQueues, true⟩) ops with
  | violation => decide
  | refused => decide
  | ok s' =>
    have hUnm : s'.unmodeled = true :=
      unmodeled_run_monotone ops ⟨s.custody, s.publishedQueues, true⟩ s' rfl hRun
    simp [backlogVerdict, hUnm]
    split <;> decide

/-- `sb_append_chunk_to_segregated_backlog` shape: reading the indirect byte
    counter `backlog->ins->fs_backlog_chunks_size` before publishing the wrapper
    fails closed as `Unknown` (not `Safe`, and not a false custody leak). -/
theorem backlog_append_indirect_before_publish_unknown (q : Nat) :
    backlogVerdict
      (runBacklog initialLive [.indirectCounterAccess, .publishQueue q .callerFormal]) = .unknown := by
  rfl

/-- Updating the indirect byte counter after publishing the wrapper likewise
    fails closed as `Unknown`. -/
theorem backlog_append_indirect_after_publish_unknown (q : Nat) :
    backlogVerdict
      (runBacklog initialLive [.publishQueue q .callerFormal, .indirectCounterAccess]) = .unknown := by
  rfl

/-- Concrete conformance witness for `W45-FB-BACKLOG-PUBLICATION-BLOCKED`. -/
theorem concrete_w45_fb_backlog_publication_blocked_witness :
    backlogVerdict (runBacklog initialLive [.publishQueue 0 .callerFormal]) = .safe ∧
    backlogVerdict (runBacklog initialLive [.publishQueue 0 .callerFormal, .publishQueue 1 .callerFormal]) = .unknown ∧
    backlogVerdict (runBacklog initialLive [.publishQueue 0 .callerFormal, .release]) = .unsafe_ ∧
    backlogVerdict (runBacklog initialLive [.indirectCounterAccess, .publishQueue 0 .callerFormal]) = .unknown := by
  decide

end QCore.W45FbBacklogPublicationBlocked
