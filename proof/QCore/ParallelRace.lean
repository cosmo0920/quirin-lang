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
# Parallel-Race Soundness Model (`c.parallel.race.v1`)

Mathematical companion to `qcore_core::parallel_race` and `quant #parallel`
contracts (`guarded_by`, `immutable`, `thread_confined`, `spawn`, `join`).

Proves:
1. The verdict join lattice (`Safe < Unknown < Unsafe`) is commutative,
   associative, idempotent, fail-closed (`Unknown` never joins to `Safe`), and
   `Unsafe`-absorbing.
2. Mutual-exclusion lockset soundness: two distinct threads holding the same
   mutex under a single-owner lock map cannot access a `guarded_by` field
   simultaneously, and lockset intersection at CFG joins preserves soundness.
3. Immutability soundness: read-only accesses (`immutable`) never form a
   read-write or write-write data race.
4. Thread-confinement and join-before-free soundness: a `thread_confined`
   object accessed by a worker only while `Running` and by the master only
   before spawn or after a checked `Joined` barrier cannot suffer a concurrent
   access or cross-thread use-after-free.
5. Checker soundness: unmodeled paths never certify `Safe`, and unguarded
   `guarded_by` / `immutable` write / `FreeBeforeJoin` violations report
   `Unsafe`.
-/

namespace QCore.ParallelRace

/-- Three-value verdict for `c.parallel.race.v1` (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | Safe
  | Unknown
  | Unsafe
  deriving DecidableEq, Repr

/-- Lattice join on `Verdict` (`Safe < Unknown < Unsafe`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .Unsafe, _ => .Unsafe
  | _, .Unsafe => .Unsafe
  | .Unknown, _ => .Unknown
  | _, .Unknown => .Unknown
  | .Safe, .Safe => .Safe

theorem verdict_join_comm (a b : Verdict) : Verdict.join a b = Verdict.join b a := by
  cases a <;> cases b <;> rfl

theorem verdict_join_assoc (a b c : Verdict) :
    Verdict.join (Verdict.join a b) c = Verdict.join a (Verdict.join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem verdict_join_idem (a : Verdict) : Verdict.join a a = a := by
  cases a <;> rfl

theorem verdict_join_unknown_never_safe_left (v : Verdict) :
    Verdict.join .Unknown v ≠ .Safe := by
  cases v <;> decide

theorem verdict_join_unknown_never_safe_right (v : Verdict) :
    Verdict.join v .Unknown ≠ .Safe := by
  cases v <;> decide

theorem verdict_join_unsafe_absorbing_left (v : Verdict) :
    Verdict.join .Unsafe v = .Unsafe := by
  cases v <;> rfl

theorem verdict_join_unsafe_absorbing_right (v : Verdict) :
    Verdict.join v .Unsafe = .Unsafe := by
  cases v <;> rfl

/-- Read vs. write memory access kind. -/
inductive AccessKind where
  | Read
  | Write
  deriving DecidableEq, Repr

/-- Two concurrent accesses conflict iff at least one is a write. -/
def conflicting (k1 k2 : AccessKind) : Prop :=
  k1 = .Write ∨ k2 = .Write

/-- Soundness of a `must_held` lockset predicate for thread `t` under a
    single-owner mutex map `owner : Lock → Option Thread`. -/
def mustHeldSound {Thread Lock : Type}
    (held : Lock → Prop) (t : Thread) (owner : Lock → Option Thread) : Prop :=
  ∀ l, held l → owner l = some t

/-- Mutual exclusion: two distinct threads cannot simultaneously hold the same
    lock `l` under a single-owner mutex map. -/
theorem guarded_by_excludes_concurrent_access {Thread Lock : Type}
    {t1 t2 : Thread} {l : Lock}
    {held1 held2 : Lock → Prop}
    {owner : Lock → Option Thread}
    (hNe : t1 ≠ t2)
    (hSound1 : mustHeldSound held1 t1 owner)
    (hSound2 : mustHeldSound held2 t2 owner)
    (h1 : held1 l)
    (h2 : held2 l) : False := by
  have ho1 : owner l = some t1 := hSound1 l h1
  have ho2 : owner l = some t2 := hSound2 l h2
  rw [ho1] at ho2
  injection ho2 with hEq
  exact hNe hEq

/-- CFG join preserves `must_held` soundness: intersecting two sound locksets
    yields a lockset that is sound on every incoming path. -/
theorem lockset_intersection_preserves_soundness {Thread Lock : Type}
    {t : Thread} {heldA heldB : Lock → Prop}
    {owner : Lock → Option Thread}
    (hA : mustHeldSound heldA t owner) :
    mustHeldSound (fun l => heldA l ∧ heldB l) t owner := by
  intro l ⟨hInA, _⟩
  exact hA l hInA

/-- Immutability soundness: if neither concurrent access is a write, no data
    race (`conflicting`) can occur. -/
theorem immutable_excludes_data_race {k1 k2 : AccessKind}
    (h1 : k1 ≠ .Write) (h2 : k2 ≠ .Write) : ¬ conflicting k1 k2 := by
  intro hConf
  cases hConf with
  | inl hw1 => exact h1 hw1
  | inr hw2 => exact h2 hw2

/-- Lifecycle phase of a spawned worker thread relative to the master. -/
inductive ThreadPhase where
  | BeforeSpawn
  | Running
  | Joined
  deriving DecidableEq, Repr

/-- A worker executes only while `Running`. -/
def workerActive (p : ThreadPhase) : Prop := p = .Running

/-- A master respects `thread_confined` / join-before-free iff it accesses or
    frees the object only in `BeforeSpawn` or `Joined`. -/
def masterSafePhase (p : ThreadPhase) : Prop :=
  p = .BeforeSpawn ∨ p = .Joined

/-- Thread-confinement and join-before-free soundness: the master's safe phases
    are strictly disjoint from the worker's active phase, ruling out both
    concurrent master-worker access and cross-thread use-after-free. -/
theorem checked_join_excludes_concurrent_master_access_and_uaf
    {p : ThreadPhase}
    (hWorker : workerActive p)
    (hMaster : masterSafePhase p) : False := by
  rw [workerActive] at hWorker
  cases hMaster with
  | inl hBefore => rw [hWorker] at hBefore; cases hBefore
  | inr hJoined => rw [hWorker] at hJoined; cases hJoined

/-- Discipline attached to a field/root by `quant #parallel`. -/
inductive Discipline (Lock : Type) where
  | GuardedBy (lock : Lock)
  | Immutable
  | ThreadConfined
  deriving DecidableEq, Repr

/-- Single-access checker matching `qcore_core::parallel_race`. -/
def checkWorkerAccess {Lock : Type} [DecidableEq Lock]
    (disc : Discipline Lock) (kind : AccessKind) (mustHeld : List Lock) : Verdict :=
  match disc with
  | .GuardedBy l => if l ∈ mustHeld then .Safe else .Unsafe
  | .Immutable => if kind = .Write then .Unsafe else .Safe
  | .ThreadConfined => .Safe

/-- Single-release join-before-free checker matching `qcore_core::parallel_race`. -/
def checkMasterRelease (afterSpawn : Bool) (checkedJoined : Bool) : Verdict :=
  if afterSpawn && !checkedJoined then .Unsafe else .Safe

/-- Fold an unmodeled-control flag into a verdict (fail-closed). -/
def applyUnmodeled (unmodeled : Bool) (v : Verdict) : Verdict :=
  if unmodeled then Verdict.join .Unknown v else v

theorem unmodeled_never_certifies_safe (v : Verdict) :
    applyUnmodeled true v ≠ .Safe := by
  simp [applyUnmodeled]
  exact verdict_join_unknown_never_safe_left v

theorem unguarded_guarded_by_reports_unsafe {Lock : Type} [DecidableEq Lock]
    {l : Lock} {kind : AccessKind} {mustHeld : List Lock}
    (hNotHeld : l ∉ mustHeld) :
    checkWorkerAccess (.GuardedBy l) kind mustHeld = .Unsafe := by
  simp [checkWorkerAccess, hNotHeld]

theorem immutable_write_reports_unsafe {Lock : Type} [DecidableEq Lock]
    {mustHeld : List Lock} :
    checkWorkerAccess (Lock := Lock) .Immutable .Write mustHeld = .Unsafe := by
  rfl

theorem free_before_join_reports_unsafe :
    checkMasterRelease true false = .Unsafe := by
  rfl

theorem free_after_checked_join_is_safe :
    checkMasterRelease true true = .Safe := by
  rfl

/-- Async-signal-safety classification of a function reached from a POSIX
    signal handler (`signal-safety(7)`). -/
inductive SignalCallSafety where
  | Safe
  | Unsafe
  | UnknownExternal
  deriving DecidableEq, Repr

/-- Verdict of one call reachable from a registered signal handler. -/
def checkSignalCall : SignalCallSafety → Verdict
  | .Safe => .Safe
  | .Unsafe => .Unsafe
  | .UnknownExternal => .Unknown

/-- Fold signal-handler call verdicts across every reachable call site. -/
def checkSignalHandler : List SignalCallSafety → Verdict
  | [] => .Safe
  | c :: cs => Verdict.join (checkSignalCall c) (checkSignalHandler cs)

theorem unsafe_signal_call_reports_unsafe (cs : List SignalCallSafety)
    (hMem : SignalCallSafety.Unsafe ∈ cs) :
    checkSignalHandler cs = .Unsafe := by
  induction cs with
  | nil => cases hMem
  | cons c rest ih =>
      simp [checkSignalHandler]
      cases hMem with
      | head =>
          simp [checkSignalCall, verdict_join_unsafe_absorbing_left]
      | tail _ hIn =>
          rw [ih hIn]
          exact verdict_join_unsafe_absorbing_right _

theorem unknown_signal_call_never_safe (cs : List SignalCallSafety)
    (hMem : SignalCallSafety.UnknownExternal ∈ cs) :
    checkSignalHandler cs ≠ .Safe := by
  induction cs with
  | nil => cases hMem
  | cons c rest ih =>
      simp [checkSignalHandler]
      cases hMem with
      | head =>
          simp [checkSignalCall]
          exact verdict_join_unknown_never_safe_left _
      | tail _ hIn =>
          intro hSafe
          cases hc : checkSignalCall c <;> cases hr : checkSignalHandler rest <;>
            simp [hc, hr, Verdict.join] at hSafe
          exact ih hIn hr

theorem safe_signal_handler_all_safe (cs : List SignalCallSafety)
    (hSafe : checkSignalHandler cs = .Safe) :
    ∀ c ∈ cs, c = SignalCallSafety.Safe := by
  induction cs with
  | nil => intro _ hMem; cases hMem
  | cons c rest ih =>
      simp [checkSignalHandler] at hSafe
      cases hc : checkSignalCall c <;> cases hr : checkSignalHandler rest <;>
        simp [hc, hr, Verdict.join] at hSafe
      intro x hMem
      cases hMem with
      | head =>
          cases c <;> simp [checkSignalCall] at hc
          rfl
      | tail _ hIn =>
          exact ih hr x hIn

/-- Categorical operational severity attached to `Unsafe` diagnostics,
    orthogonal to the verdict lattice (`Safe < Unknown < Unsafe`). -/
inductive UnsafeSeverity where
  | Low
  | Medium
  | High
  | Critical
  deriving DecidableEq, Repr

def UnsafeSeverity.rank : UnsafeSeverity → Nat
  | .Low => 0
  | .Medium => 1
  | .High => 2
  | .Critical => 3

/-- Deterministic async-signal-safety severity classification.
    Signal identity alone never lowers severity: `Medium` requires BOTH a fatal
    crash signal AND a confirmed terminal crash-reporting path. -/
def classifyAsyncSignalSeverity (isFatalCrashSignal terminalCrashPath : Bool) : UnsafeSeverity :=
  if isFatalCrashSignal && terminalCrashPath then .Medium else .High

/-- CI threshold predicate: unclassified `Unsafe` (`none`) always blocks. -/
def meetsThreshold (sev : Option UnsafeSeverity) (threshold : UnsafeSeverity) : Bool :=
  match sev with
  | none => true
  | some s => decide (threshold.rank ≤ s.rank)

/-- Signal identity alone never lowers severity to `Medium` without a confirmed
    terminal crash-reporting path. -/
theorem nonterminal_signal_never_medium (isFatal : Bool) :
    classifyAsyncSignalSeverity isFatal false = .High := by
  cases isFatal <;> rfl

/-- Unclassified `Unsafe` findings always block at every CI threshold. -/
theorem unclassified_unsafe_always_blocks (t : UnsafeSeverity) :
    meetsThreshold none t = true := rfl

/-- Severity thresholds are monotone in the severity ordering. -/
theorem threshold_monotone (s1 s2 t : UnsafeSeverity)
    (hOrd : s1.rank ≤ s2.rank)
    (hBlocks : meetsThreshold (some s1) t = true) :
    meetsThreshold (some s2) t = true := by
  simp [meetsThreshold] at hBlocks ⊢
  exact Nat.le_trans hBlocks hOrd

/-- Attaching severity metadata to an `Unsafe` diagnostic never changes
    verdict composition (`Unsafe` remains `Unsafe`, never `Safe`). -/
theorem severity_never_alters_verdict (v : Verdict) (_sev : Option UnsafeSeverity) :
    Verdict.join .Unsafe v = .Unsafe :=
  verdict_join_unsafe_absorbing_left v

/-- Per-worker liveness predicate for a spawned worker carrying an optional
    thread-ID handle (`none` when uncaptured or unmodeled — fail-closed). -/
def workerLive {Tid : Type} [DecidableEq Tid]
    (checkedJoined : List Tid) (tid : Option Tid) : Bool :=
  match tid with
  | none => true
  | some t => !(t ∈ checkedJoined)

/-- Joining a worker's thread ID discharges that worker (`workerLive = false`). -/
theorem joined_worker_not_live {Tid : Type} [DecidableEq Tid]
    {checkedJoined : List Tid} {t : Tid} (hMem : t ∈ checkedJoined) :
    workerLive checkedJoined (some t) = false := by
  simp [workerLive, hMem]

/-- An unjoined worker remains live (`workerLive = true`). -/
theorem unjoined_worker_still_live {Tid : Type} [DecidableEq Tid]
    {checkedJoined : List Tid} {t : Tid} (hNotMem : t ∉ checkedJoined) :
    workerLive checkedJoined (some t) = true := by
  simp [workerLive, hNotMem]

/-- Fail-closed: a worker without a captured thread-ID handle is always treated
    as live, regardless of which other thread IDs have been joined. -/
theorem missing_tid_always_live {Tid : Type} [DecidableEq Tid]
    (checkedJoined : List Tid) :
    workerLive checkedJoined none = true := rfl

/-- Multi-worker shared-root soundness: joining worker `t1` discharges `t1`
    while keeping an unjoined sibling worker `t2` live on the same root. -/
theorem per_worker_join_preserves_unjoined_sibling {Tid : Type} [DecidableEq Tid]
    {checkedJoined : List Tid} {t1 t2 : Tid}
    (h1 : t1 ∈ checkedJoined) (h2 : t2 ∉ checkedJoined) :
    workerLive checkedJoined (some t1) = false ∧
    workerLive checkedJoined (some t2) = true :=
  ⟨joined_worker_not_live h1, unjoined_worker_still_live h2⟩

/-- Return-handle TID release soundness: releasing a root after spawning with
    a bound return-handle thread ID is `Safe` iff that thread ID is joined, and
    remains `Unsafe` (fail-closed) when unjoined or unbound. -/
theorem return_tid_release_sound {Tid : Type} [DecidableEq Tid]
    {checkedJoined : List Tid} {t : Tid} (hMem : t ∈ checkedJoined) :
    checkMasterRelease true (!(workerLive checkedJoined (some t))) = .Safe := by
  simp [workerLive, hMem, checkMasterRelease]

theorem unbound_return_tid_release_unsafe {Tid : Type} [DecidableEq Tid]
    (checkedJoined : List Tid) :
    checkMasterRelease true (!(workerLive checkedJoined none)) = .Unsafe := rfl

/-! ## Member accesses through an unread base

Card **UNREAD-MEMBER-SPELLINGS**. `((T *) p)->f`, `p[0].f`, `g(p)->f` and
`p->a->f` name no variable, so the extractor cannot record the access. Rust
`qcore_core::parallel_race::unread_refuses`, shared vectors
`tests/vectors/parallel_unread_access.vectors.json`. Which names stand in the
base, and that a call may return any of them, is a review premise (trust
boundary 28). -/

/-- Where the access stands. -/
inductive UnreadPosition where
  | workerEntry
  | checkedHelper
  | uncheckedHelper
  | master
  deriving DecidableEq, Repr

def unreadRefuses (position : UnreadPosition) (shared live : Bool) : Bool :=
  match position with
  | .workerEntry => shared
  | .checkedHelper => shared
  | .uncheckedHelper => false
  | .master => live

/-- No report with a shared unread access in a worker entry is `Safe`. -/
theorem an_unread_worker_access_is_never_safe (live : Bool) (v : Verdict) :
    applyUnmodeled (unreadRefuses .workerEntry true live) v ≠ .Safe := by
  simpa [unreadRefuses] using unmodeled_never_certifies_safe v

/-- Nor one with an unread access of the spawner while the worker is live. -/
theorem an_unread_master_access_is_never_safe (shared : Bool) (v : Verdict) :
    applyUnmodeled (unreadRefuses .master shared true) v ≠ .Safe := by
  simpa [unreadRefuses] using unmodeled_never_certifies_safe v

/-- An unread access never lowers a verdict to `Safe`. -/
theorem an_unread_access_keeps_unsafe (position : UnreadPosition) (shared live : Bool) :
    applyUnmodeled (unreadRefuses position shared live) .Unsafe = .Unsafe := by
  cases position <;> cases shared <;> cases live <;> rfl

/-! ## Detached-thread unlocked writes, global mutex re-init, and global races

Mirrors `qcore_core::parallel_race::{detached_unlocked_write_unsafe,
global_mutex_reinit_unsafe, unsynchronized_global_write_unsafe}`. -/

def detachedUnlockedWriteUnsafe (isDetached isWrite mayBeShared hasLock : Bool) : Bool :=
  isDetached && isWrite && mayBeShared && !hasLock

theorem detached_unlocked_write_flags_unsafe (isWrite mayBeShared : Bool)
    (hw : isWrite = true) (hs : mayBeShared = true) :
    detachedUnlockedWriteUnsafe true isWrite mayBeShared false = true := by
  subst hw; subst hs; rfl

theorem detached_locked_write_not_flagged (isDetached isWrite mayBeShared : Bool) :
    detachedUnlockedWriteUnsafe isDetached isWrite mayBeShared true = false := by
  cases isDetached <;> cases isWrite <;> cases mayBeShared <;> rfl

theorem detached_read_not_flagged (isDetached mayBeShared hasLock : Bool) :
    detachedUnlockedWriteUnsafe isDetached false mayBeShared hasLock = false := by
  cases isDetached <;> cases mayBeShared <;> cases hasLock <;> rfl

def globalMutexReinitUnsafeWithOnce (isGlobalMutex isMain singleOnceOnly : Bool) : Bool :=
  isGlobalMutex && !isMain && !singleOnceOnly

def globalMutexReinitUnsafe (isGlobalMutex isMain : Bool) : Bool :=
  globalMutexReinitUnsafeWithOnce isGlobalMutex isMain false

theorem global_mutex_reinit_with_once_matches_legacy (isGlobalMutex isMain : Bool) :
    globalMutexReinitUnsafeWithOnce isGlobalMutex isMain false =
      (isGlobalMutex && !isMain) := by
  cases isGlobalMutex <;> cases isMain <;> rfl

theorem global_mutex_init_single_once_safe (isGlobalMutex isMain : Bool) :
    globalMutexReinitUnsafeWithOnce isGlobalMutex isMain true = false := by
  cases isGlobalMutex <;> cases isMain <;> rfl

theorem global_mutex_reinit_not_single_once_unsafe :
    globalMutexReinitUnsafeWithOnce true false false = true := rfl

theorem global_mutex_init_in_main_with_once_safe (isGlobalMutex singleOnceOnly : Bool) :
    globalMutexReinitUnsafeWithOnce isGlobalMutex true singleOnceOnly = false := by
  cases isGlobalMutex <;> cases singleOnceOnly <;> rfl

theorem global_mutex_reinit_outside_main_unsafe :
    globalMutexReinitUnsafe true false = true := rfl

theorem global_mutex_init_in_main_safe (isGlobalMutex : Bool) :
    globalMutexReinitUnsafe isGlobalMutex true = false := by
  cases isGlobalMutex <;> rfl

def unsynchronizedGlobalWriteUnsafe (concurrent hasWrite commonLock : Bool) : Bool :=
  concurrent && hasWrite && !commonLock

theorem unsynchronized_global_write_is_unsafe :
    unsynchronizedGlobalWriteUnsafe true true false = true := rfl

theorem synchronized_global_write_not_unsafe (concurrent hasWrite : Bool) :
    unsynchronizedGlobalWriteUnsafe concurrent hasWrite true = false := by
  cases concurrent <;> cases hasWrite <;> rfl

/-! ## What a use does to a shared member

Card **PARALLEL-RACE-UNREAD-PLAIN-USES**. `p->buf[i] = v` writes the member when
it is an array and only reads it when it is a pointer; `f(&p->count)` may do
either or nothing. The extractor does not read the member's type or the callee,
so `extra` stands for what it does not know. Rust
`qcore_core::parallel_race::{guarded_verdict, immutable_verdict,
confined_verdict, uncovered_verdict, conflict_verdict}`, shared vectors
`tests/vectors/parallel_unread_access.vectors.json`. That a token sequence is
given the right use, and that a callee keeps no address, are review premises
(trust boundary 28). -/

inductive MemberUse where
  | read
  | write
  | writeThrough
  | addressPassed
  deriving DecidableEq, Repr

namespace MemberUse

/-- Whether the use writes the member, under what is not known. -/
def writes : MemberUse → Bool → Bool
  | .read, _ => false
  | .write, _ => true
  | .writeThrough, extra => extra
  | .addressPassed, extra => extra

/-- Whether the use touches the member at all. -/
def touches : MemberUse → Bool → Bool
  | .addressPassed, extra => extra
  | _, _ => true

/-- What the use does under every reading. -/
def proved : MemberUse → Option MemberUse
  | .read => some .read
  | .write => some .write
  | .writeThrough => some .read
  | .addressPassed => none

def mayWrite : MemberUse → Bool
  | .read => false
  | _ => true

def isIndirect : MemberUse → Bool
  | .writeThrough => true
  | .addressPassed => true
  | _ => false

end MemberUse

def guardedVerdict (use : MemberUse) (held : Bool) : Verdict :=
  if held then .Safe else if use.proved.isSome then .Unsafe else .Unknown

def immutableVerdict : MemberUse → Verdict
  | .read => .Safe
  | .write => .Unsafe
  | _ => .Unknown

def confinedVerdict (use : MemberUse) : Verdict :=
  if use.proved.isSome then .Unsafe else .Unknown

def uncoveredVerdict (use : MemberUse) (someLock : Bool) : Verdict :=
  if use.isIndirect && !someLock then .Unknown else .Safe

def conflictVerdict (first second : MemberUse) (synchronized : Bool) : Verdict :=
  if synchronized then .Safe
  else if (first.proved.any fun a => second.proved.any fun b => a.mayWrite || b.mayWrite) then
    .Unsafe
  else if first.mayWrite || second.mayWrite then .Unknown
  else .Safe

/-- Two unordered uses of one member race: both touch it and one writes. -/
def usesRace (a : MemberUse) (x : Bool) (b : MemberUse) (y : Bool) : Bool :=
  a.touches x && b.touches y && (a.writes x || b.writes y)

/-- `Safe` without synchronisation: no race, whatever is not known. -/
theorem a_safe_conflict_never_races (a b : MemberUse)
    (h : conflictVerdict a b false = .Safe) (x y : Bool) : usesRace a x b y = false := by
  cases a <;> cases b <;> cases x <;> cases y <;> revert h <;> decide

/-- `Unsafe`: a race, whatever is not known. -/
theorem an_unsafe_conflict_always_races (a b : MemberUse) (s : Bool)
    (h : conflictVerdict a b s = .Unsafe) (x y : Bool) : usesRace a x b y = true := by
  cases a <;> cases b <;> cases s <;> cases x <;> cases y <;> revert h <;> decide

theorem a_safe_immutable_use_never_writes (a : MemberUse)
    (h : immutableVerdict a = .Safe) (x : Bool) : a.writes x = false := by
  cases a <;> cases x <;> revert h <;> decide

theorem an_unsafe_immutable_use_always_writes (a : MemberUse)
    (h : immutableVerdict a = .Unsafe) (x : Bool) : a.writes x = true := by
  cases a <;> cases x <;> revert h <;> decide

/-- A guarded member is `Safe` only under its lock. -/
theorem a_guarded_use_without_the_lock_is_never_safe (a : MemberUse) :
    guardedVerdict a false ≠ .Safe := by
  cases a <;> decide

theorem an_unsafe_guarded_use_always_touches (a : MemberUse) (held : Bool)
    (h : guardedVerdict a held = .Unsafe) (x : Bool) : held = false ∧ a.touches x = true := by
  cases a <;> cases held <;> cases x <;> revert h <;> decide

theorem a_confined_use_is_never_safe (a : MemberUse) : confinedVerdict a ≠ .Safe := by
  cases a <;> decide

/-- An uncovered use that holds no lock is `Safe` only when it is exactly the
    read or write it is recorded as. -/
theorem a_safe_uncovered_use_is_direct (a : MemberUse)
    (h : uncoveredVerdict a false = .Safe) : a.proved = some a := by
  cases a <;> revert h <;> decide

/-! ## Threading-domain classification (`single_threaded` / `multi_threaded`) -/

inductive ThreadingDomain where
  | SingleThreaded
  | MultiThreaded
  | Unknown
  deriving DecidableEq, Repr

inductive RaceBlockingClass where
  | ConditionalLow
  | UnconditionalBlocking
  deriving DecidableEq, Repr

/-- Matches `qcore_core::parallel_race::classify_threading_conflict`:
    a race stays `Unsafe` (never `Safe`); if at least one conflicting function
    is contracted `SingleThreaded`, it is classified `ConditionalLow`, while
    `MultiThreaded` and `Unknown` pairs remain `UnconditionalBlocking`. -/
def classifyThreadingConflict (a b : ThreadingDomain) : Verdict × RaceBlockingClass :=
  match a, b with
  | .SingleThreaded, _ | _, .SingleThreaded => (.Unsafe, .ConditionalLow)
  | _, _ => (.Unsafe, .UnconditionalBlocking)

theorem threading_classification_never_flips_to_safe (a b : ThreadingDomain) :
    (classifyThreadingConflict a b).1 = .Unsafe := by
  cases a <;> cases b <;> decide

theorem multi_threaded_conflict_always_blocks :
    (classifyThreadingConflict .MultiThreaded .MultiThreaded).2 = .UnconditionalBlocking := by
  decide

theorem unknown_domain_conflict_fails_closed :
    (classifyThreadingConflict .Unknown .Unknown).2 = .UnconditionalBlocking := by
  decide

theorem single_threaded_vs_multi_threaded_is_conditional_unsafe :
    classifyThreadingConflict .SingleThreaded .MultiThreaded = (.Unsafe, .ConditionalLow) := by
  decide

/-! ## Immutable chained-member reads (`quant #parallel immutable_member`) -/

/-- Matches `qcore_core::parallel_race::immutable_member_unread_verdict`:
    for a member contracted immutable after parallel publication, a direct read
    through an unread base is `Safe`, a direct write is `Unsafe`, and any
    non-base cause (kept address / unclear operand) or indirect use stays
    `Unknown` (fail-closed). -/
def immutableMemberUnreadVerdict (isBase : Bool) (kind : MemberUse) : Verdict :=
  if !isBase then .Unknown
  else match kind with
    | .read => .Safe
    | .write => .Unsafe
    | .writeThrough => .Unknown
    | .addressPassed => .Unknown

theorem immutable_member_read_through_base_is_safe :
    immutableMemberUnreadVerdict true .read = .Safe := by
  decide

theorem immutable_member_write_through_base_is_unsafe :
    immutableMemberUnreadVerdict true .write = .Unsafe := by
  decide

theorem immutable_member_non_base_is_unknown (kind : MemberUse) :
    immutableMemberUnreadVerdict false kind = .Unknown := by
  cases kind <;> decide

theorem immutable_member_safe_never_writes (isBase : Bool) (kind : MemberUse)
    (h : immutableMemberUnreadVerdict isBase kind = .Safe) (x : Bool) :
    kind.writes x = false := by
  cases isBase <;> cases kind <;> cases x <;> revert h <;> decide

theorem immutable_member_unsafe_always_writes (isBase : Bool) (kind : MemberUse)
    (h : immutableMemberUnreadVerdict isBase kind = .Unsafe) (x : Bool) :
    kind.writes x = true := by
  cases isBase <;> cases kind <;> cases x <;> revert h <;> decide

/-! ## Per-object initialized members (`parallel_initialized`) and `read_only` call args -/

/-- Matches `qcore_core::parallel_race::parallel_initialized_unread_verdict`:
    a member contracted `parallel_initialized [PARENT.]FIELD by INIT_FN` may be
    written inside `INIT_FN` and read anywhere else; a write outside `INIT_FN`
    is `Unsafe`, and non-base / indirect uses remain `Unknown` (fail-closed). -/
def parallelInitializedUnreadVerdict (isBase inInitFn : Bool) (kind : MemberUse) : Verdict :=
  if !isBase then .Unknown
  else match kind with
    | .read => .Safe
    | .write => if inInitFn then .Safe else .Unsafe
    | .writeThrough => .Unknown
    | .addressPassed => .Unknown

theorem parallel_init_write_in_initializer_is_safe :
    parallelInitializedUnreadVerdict true true .write = .Safe := by
  decide

theorem parallel_init_read_outside_initializer_is_safe :
    parallelInitializedUnreadVerdict true false .read = .Safe := by
  decide

theorem parallel_init_write_outside_initializer_is_unsafe :
    parallelInitializedUnreadVerdict true false .write = .Unsafe := by
  decide

theorem parallel_init_non_base_is_unknown (inInitFn : Bool) (kind : MemberUse) :
    parallelInitializedUnreadVerdict false inInitFn kind = .Unknown := by
  cases inInitFn <;> cases kind <;> decide

theorem parallel_init_safe_outside_never_writes (isBase : Bool) (kind : MemberUse)
    (h : parallelInitializedUnreadVerdict isBase false kind = .Safe) (x : Bool) :
    kind.writes x = false := by
  cases isBase <;> cases kind <;> cases x <;> revert h <;> decide

theorem parallel_init_unsafe_always_writes (isBase inInitFn : Bool) (kind : MemberUse)
    (h : parallelInitializedUnreadVerdict isBase inInitFn kind = .Unsafe) (x : Bool) :
    kind.writes x = true := by
  cases isBase <;> cases inInitFn <;> cases kind <;> cases x <;> revert h <;> decide

/-- Passing `&obj->field` to a callee parameter contracted `read_only` is a
    direct read; an uncontracted parameter remains `addressPassed` (fail-closed). -/
def readOnlyArgUse (isReadOnlyParam : Bool) : MemberUse :=
  if isReadOnlyParam then .read else .addressPassed

theorem read_only_arg_never_writes (x : Bool) :
    (readOnlyArgUse true).writes x = false := by
  cases x <;> decide

theorem uncontracted_arg_stays_address_passed :
    readOnlyArgUse false = .addressPassed := by
  decide

/-! ## Whole-object writes and uncontracted external root calls

Card **PARALLEL-RACE-WHOLE-OBJECT-WRITES**. A store through a shared root
(`*ctx = other`, `ctx[0] = other`, `memset(ctx, ...)`, `memcpy(ctx, ...)`)
names no member and writes every member of the object; handing a shared root
to a callee with neither a body in the audited translation units nor a
contract refuses the report (`Unknown`). Mirrors
`qcore_core::parallel_race::{WHOLE_OBJECT_FIELD, whole_object_matches_field,
fields_may_conflict, whole_object_call_refuses}`. -/

/-- Target of a recorded access: one named member or the whole object (`*`). -/
inductive FieldTarget (Field : Type) where
  | member (f : Field)
  | wholeObject
  deriving DecidableEq, Repr

/-- Whether an access targeting `target` touches member `f`. -/
def targetTouchesMember {Field : Type} [DecidableEq Field]
    (target : FieldTarget Field) (f : Field) : Bool :=
  match target with
  | .member m => decide (m = f)
  | .wholeObject => true

/-- Whether two access targets may touch a common member. -/
def targetsMayConflict {Field : Type} [DecidableEq Field]
    (a b : FieldTarget Field) : Bool :=
  match a, b with
  | .wholeObject, _ => true
  | _, .wholeObject => true
  | .member f1, .member f2 => decide (f1 = f2)

/-- A whole-object access touches every member `f`. -/
theorem whole_object_touches_every_member {Field : Type} [DecidableEq Field] (f : Field) :
    targetTouchesMember (.wholeObject : FieldTarget Field) f = true := rfl

/-- Two targets conflict whenever there exists a member touched by both. -/
theorem common_member_implies_targets_conflict {Field : Type} [DecidableEq Field]
    (a b : FieldTarget Field) (f : Field)
    (ha : targetTouchesMember a f = true)
    (hb : targetTouchesMember b f = true) :
    targetsMayConflict a b = true := by
  cases a with
  | wholeObject => rfl
  | member f1 =>
    cases b with
    | wholeObject => rfl
    | member f2 =>
      simp [targetTouchesMember] at ha hb
      simp [targetsMayConflict, ha, hb]

/-- A whole-object write without a common lock conflicts with any direct
    concurrent access to any member `f`, reporting `Unsafe`. -/
theorem whole_object_write_conflicts_with_any_member_access {Field : Type} [DecidableEq Field]
    (f : Field) (otherUse : MemberUse) (hDirect : otherUse.proved.isSome = true) :
    targetsMayConflict (.wholeObject : FieldTarget Field) (.member f) = true ∧
    conflictVerdict .write otherUse false = .Unsafe := by
  refine ⟨rfl, ?_⟩
  cases otherUse <;> simp [MemberUse.proved, conflictVerdict, MemberUse.mayWrite] at hDirect ⊢

/-- A whole-object write against any `guarded_by` discipline without its lock
    reports `Unsafe`. -/
theorem whole_object_write_without_guard_is_unsafe {Field : Type} [DecidableEq Field]
    (f : Field) :
    targetTouchesMember (.wholeObject : FieldTarget Field) f = true ∧
    guardedVerdict .write false = .Unsafe :=
  ⟨rfl, rfl⟩

/-- A whole-object write against any `immutable` discipline reports `Unsafe`. -/
theorem whole_object_write_of_immutable_is_unsafe {Field : Type} [DecidableEq Field]
    (f : Field) :
    targetTouchesMember (.wholeObject : FieldTarget Field) f = true ∧
    immutableVerdict .write = .Unsafe :=
  ⟨rfl, rfl⟩

/-- Whether passing a shared root to a callee refuses the report.
    Mirrors `qcore_core::parallel_race::whole_object_call_refuses`. -/
def wholeObjectCallRefuses (hasBody hasContract : Bool)
    (position : UnreadPosition) (shared live : Bool) : Bool :=
  if hasBody || hasContract then false
  else unreadRefuses position shared live

/-- Passing a shared root to a callee with neither body nor contract in a
    worker entry is never certified `Safe`. -/
theorem uncontracted_bodyless_worker_call_never_safe (live : Bool) (v : Verdict) :
    applyUnmodeled (wholeObjectCallRefuses false false .workerEntry true live) v ≠ .Safe := by
  simpa [wholeObjectCallRefuses, unreadRefuses] using unmodeled_never_certifies_safe v

/-- Passing a shared root to a callee with neither body nor contract in a
    master while a worker is live is never certified `Safe`. -/
theorem uncontracted_bodyless_master_call_never_safe (shared : Bool) (v : Verdict) :
    applyUnmodeled (wholeObjectCallRefuses false false .master shared true) v ≠ .Safe := by
  simpa [wholeObjectCallRefuses, unreadRefuses] using unmodeled_never_certifies_safe v

/-- Passing a shared root to an uncontracted bodyless callee never lowers
    `Unsafe` to `Safe`. -/
theorem whole_object_call_keeps_unsafe (hasBody hasContract : Bool)
    (position : UnreadPosition) (shared live : Bool) :
    applyUnmodeled (wholeObjectCallRefuses hasBody hasContract position shared live) .Unsafe =
      .Unsafe := by
  cases hasBody <;> cases hasContract <;> cases position <;> cases shared <;> cases live <;> rfl

/-! ## Array-member decay (`PARALLEL-RACE-ARRAY-MEMBER-DECAY`)

An array member used as a value (`ctx->buf` where `buf` is declared `T buf[N]`)
decays in C to the address of `buf[0]`. Recording it as a plain read misses
writes through the decayed pointer (`memcpy(ctx->buf, x, 4)`,
`int *q = ctx->buf; q[0] = 1`, `work(ctx->buf)`). Mirrors
`qcore_core::parallel_race::{MemberDeclClass, ValueUseContext,
ArrayDecayOutcome, array_member_value_use}`. -/

/-- Classification of a member's declared type after accounting for subscripts. -/
inductive MemberDeclClass where
  | decayingArray
  | nonArray
  | unknownType
  deriving DecidableEq, Repr

/-- Syntactic value-use context around a member selection. -/
inductive ValueUseContext where
  | unevaluated
  | dereferencedRead
  | addressComparison
  | mutatingMemOp
  | readOnlyCallArg
  | unmodeledCallArg
  | pointerEscape
  | plainValue
  deriving DecidableEq, Repr

/-- Outcome of classifying a value-use of a member under array-member decay. -/
inductive ArrayDecayOutcome where
  | noAccess
  | access (use : MemberUse)
  | keptAddress
  deriving DecidableEq, Repr

/-- Mirrors `qcore_core::parallel_race::array_member_value_use`. -/
def arrayMemberValueUse (decl : MemberDeclClass) (ctx : ValueUseContext) : ArrayDecayOutcome :=
  match decl, ctx with
  | _, .unevaluated => .noAccess
  | _, .dereferencedRead => .access .read
  | .decayingArray, .addressComparison => .noAccess
  | .decayingArray, .mutatingMemOp => .access .write
  | .decayingArray, .readOnlyCallArg => .access .read
  | .decayingArray, .unmodeledCallArg => .access .addressPassed
  | .decayingArray, .pointerEscape => .keptAddress
  | .decayingArray, .plainValue => .keptAddress
  | .nonArray, .mutatingMemOp => .access .writeThrough
  | .unknownType, .mutatingMemOp => .access .writeThrough
  | .unknownType, .pointerEscape => .keptAddress
  | .nonArray, _ => .access .read
  | .unknownType, _ => .access .read

/-- A mutating memory operation (`memcpy`/`memset`/`memmove`/`bzero`) on a
    decaying array member records a direct write that conflicts (`Unsafe`) with
    any unsynchronized concurrent read. -/
theorem decaying_array_mutating_op_races_with_read :
    arrayMemberValueUse .decayingArray .mutatingMemOp = .access .write ∧
    conflictVerdict .write .read false = .Unsafe :=
  ⟨rfl, rfl⟩

/-- Passing a decaying array member to an unmodeled callee without a lock is
    never certified `Safe` under any discipline or conflict check. -/
theorem decaying_array_unmodeled_call_without_lock_never_safe :
    arrayMemberValueUse .decayingArray .unmodeledCallArg = .access .addressPassed ∧
    conflictVerdict .addressPassed .read false ≠ .Safe ∧
    guardedVerdict .addressPassed false ≠ .Safe ∧
    immutableVerdict .addressPassed ≠ .Safe ∧
    uncoveredVerdict .addressPassed false ≠ .Safe := by
  decide

/-- Escaping a decaying array member into a pointer (`int *q = ctx->buf`)
    refuses the report (`KeptAddress`) in a worker entry regardless of locks. -/
theorem decaying_array_escape_always_refuses_worker (live : Bool) (v : Verdict) :
    arrayMemberValueUse .decayingArray .pointerEscape = .keptAddress ∧
    applyUnmodeled (unreadRefuses .workerEntry true live) v ≠ .Safe :=
  ⟨rfl, an_unread_worker_access_is_never_safe live v⟩

/-- Escaping a decaying array member in a spawner while a worker is live
    refuses the report (`KeptAddress`). -/
theorem decaying_array_escape_always_refuses_master (shared : Bool) (v : Verdict) :
    arrayMemberValueUse .decayingArray .pointerEscape = .keptAddress ∧
    applyUnmodeled (unreadRefuses .master shared true) v ≠ .Safe :=
  ⟨rfl, an_unread_master_access_is_never_safe shared v⟩

/-- A decaying array member is never silently downgraded to a plain `.read`
    outside unevaluated, dereferenced-read, address-comparison, and proved
    read-only call contexts. -/
theorem decaying_array_non_readonly_never_plain_read (ctx : ValueUseContext)
    (h1 : ctx ≠ .unevaluated)
    (h2 : ctx ≠ .dereferencedRead)
    (h3 : ctx ≠ .addressComparison)
    (h4 : ctx ≠ .readOnlyCallArg) :
    arrayMemberValueUse .decayingArray ctx ≠ .access .read := by
  cases ctx <;> simp_all [arrayMemberValueUse]

/-- Read-only call arguments and dereferenced reads on a decaying array member
    preserve race-free read-only behavior (`Safe` beside concurrent read). -/
theorem decaying_array_readonly_preserves_safe :
    arrayMemberValueUse .decayingArray .readOnlyCallArg = .access .read ∧
    arrayMemberValueUse .decayingArray .dereferencedRead = .access .read ∧
    conflictVerdict .read .read false = .Safe :=
  ⟨rfl, rfl, rfl⟩

/-- Even when a member's declared type is unknown, a mutating memory operation
    or explicit pointer escape is never certified `Safe` without a lock. -/
theorem unknown_type_mutating_op_never_safe_without_lock :
    arrayMemberValueUse .unknownType .mutatingMemOp = .access .writeThrough ∧
    conflictVerdict .writeThrough .read false ≠ .Safe ∧
    arrayMemberValueUse .unknownType .pointerEscape = .keptAddress := by
  decide

end QCore.ParallelRace
