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

import QCore.TaskMutexShare
import QCore.Transferability

/-! # Card CONF-12: the task route's Buffer shared under a mutex, from source

`qcore_frontend::source_task_mutex` lowers a task-route spelling —
`let m = mutex guards b;`, `with lock` in task bodies, and a
`share b under m` capture into a `shared<Buffer>` worker parameter — into one
composed trace per CFG path and checks each with the unedited
`check_task_mutex_share` (card CONF-10, `QCore.TaskMutexShare`). The judgment
admits the pair through `Transferability.Class.movedOnly`'s new
`mediatedUnder` field (`Transferability.theTaskBuffersMutexGapIsClosed`).

This module states what the source half adds.

* §1. **The judgment's row and its proof leg.** The capture the lowering
  classifies is admitted exactly into a mutex share, and every reach of the
  shared Buffer along any admitted composed schedule is guarded by its own
  task — `TaskMutexShare.aSharedBufferIsReachableOnlyThroughTheProtocol`,
  carried to the source-level admission.
* §2. **The path plan.** The lowering's CFG paths are the success path and the
  failure edge of every fallible site, each under two child placements; the
  module is admitted only when every one of them is.
* §3. **The failure edge's release.** On a failure edge the lowering joins
  every outstanding child before it destroys a generation or drops a Buffer.
  Joining first clears every outstanding share, so the release that follows
  never trips rule 3; releasing first is refused by rule 3 itself.

## Not proved here

The Rust lowering's correspondence to `Step`/`release` (which source
statement becomes which step, and the span of each event) is maintained by
review and by the controls of `crates/qcore-frontend/tests/source_task_mutex.rs`
(constraint 28). The ledger's own rules are the unedited Rust ledger's. The C
rendering is `QCore.TaskMutexEmission`'s subject. Nothing is claimed about contention, data races in C, deadlock
or the C memory model. -/

namespace QCore.TaskMutexShareSource

open QCore.Concurrency.MutexInvariant
open QCore.TaskMutexShare

/-! ### 1. The judgment's row, and its proof leg -/

/-- The row the lowering consults: a `share … under …` of the task route's
Buffer is admitted exactly when the worker declares a `shared<Buffer>` (a
mutex share), and refused into any other parameter kind. -/
theorem theTaskBufferCrossesOnlyIntoAMutexShare :
    Transferability.admitsCapture .ownedBuffer .shareUnderMutex .mutexShare
        = some (.shareUnderMutex .checkedMutex) ∧
      (∀ parameter ∈ Transferability.allKinds, parameter ≠ .mutexShare →
        Transferability.admitsCapture .ownedBuffer .shareUnderMutex parameter = none) := by
  refine ⟨by decide, by decide⟩

/-- **The proof leg.** An admitted `share … under …` of the task route's
Buffer names the checked mutex, and in any composed schedule whose mutex
projection the model admits, a reach of the Buffer while a live generation
protects it — by the creator, by the child the share was declared for, or by
anyone — names a guard that its own task holds over the Buffer's protector. -/
theorem aTaskBufferShareIsReachableOnlyThroughTheProtocol
    {t : Transferability.Transfer}
    (admitted :
      Transferability.admitsCapture .ownedBuffer .shareUnderMutex .mutexShare = some t)
    {s mid final : State} {pre post : List CEvent} {task : TaskId}
    {b : ResourceId} {a : BufferAccess} {g : Option GuardId} {m : MutexId}
    (prefixRuns : run s (projectTrace pre) = some mid)
    (protectedBy : mid.protectorOf (payload b) = some m)
    (whole : run s (projectTrace (pre ++ .access task b a g :: post)) = some final) :
    t = .shareUnderMutex .checkedMutex ∧
      ∃ guard record, g = some guard ∧ mid.guardOf guard = some record ∧
        record.holder = task ∧ mid.protectorOf (payload b) = some record.mutex := by
  refine ⟨?_, aSharedBufferIsReachableOnlyThroughTheProtocol prefixRuns protectedBy whole⟩
  rw [theTaskBufferCrossesOnlyIntoAMutexShare.1] at admitted
  exact (Option.some.inj admitted).symm

/-! ### 2. The path plan -/

/-- One step of the creator's straight-line script, mirroring
`source_task_mutex::Step`: an event, a fallible allocation, a fallible spawn
carrying the child's body, or a join. -/
inductive Step where
  | event (e : CEvent)
  | alloc (b : ResourceId)
  | spawn (scope : Nat) (child : TaskId) (shares : List Share) (body : List CEvent)
  | join (child : TaskId)

def Step.fallible : Step → Bool
  | .alloc _ => true
  | .spawn _ _ _ _ => true
  | _ => false

/-- How a path ends: normally, or on the failure edge of the step at index `i`. -/
inductive Exit where
  | normal
  | failAt (i : Nat)
  deriving DecidableEq, Repr

/-- Where every child's body is placed: after its spawn, or before its join. -/
inductive Schedule where
  | afterSpawn
  | beforeJoin
  deriving DecidableEq, Repr

/-- The indices of the fallible steps, in order. -/
def fallibleSites (steps : List Step) : List Nat :=
  ((List.range steps.length).zip steps).filterMap
    (fun p => if p.2.fallible then some p.1 else none)

/-- The lowering's paths: the normal exit and each fallible site's failure
edge, each under both schedules — `lower`'s loop. -/
def paths (steps : List Step) : List (Exit × Schedule) :=
  (Exit.normal :: (fallibleSites steps).map Exit.failAt).flatMap
    (fun e => [(e, .afterSpawn), (e, .beforeJoin)])

theorem pathsCount (steps : List Step) :
    (paths steps).length = 2 * (1 + (fallibleSites steps).length) := by
  unfold paths
  generalize (fallibleSites steps) = sites
  induction sites with
  | nil => simp
  | cons _ rest ih =>
      simp only [List.map_cons, List.flatMap_cons, List.length_append, List.length_cons,
        List.length_nil] at ih ⊢
      omega

/-- Every fallible site has its failure path, under both schedules, and the
normal path is there too: no CFG path of the script goes unchecked. -/
theorem everyCfgPathIsChecked (steps : List Step) :
    (∀ sched, (Exit.normal, sched) ∈ paths steps) ∧
      ∀ i ∈ fallibleSites steps, ∀ sched, (Exit.failAt i, sched) ∈ paths steps := by
  constructor
  · intro sched
    cases sched <;> simp [paths]
  · intro i mem sched
    cases sched <;> simp only [paths, List.mem_flatMap, List.mem_cons, List.mem_map] <;>
      exact ⟨.failAt i, Or.inr ⟨i, mem, rfl⟩, by simp⟩

/-- The module is admitted exactly when every path's trace is: the lowering's
`check` is a conjunction, with no partial admission. -/
def admitted (check : Exit × Schedule → Bool) (steps : List Step) : Bool :=
  (paths steps).all check

theorem anAdmittedModuleAdmitsEveryPath (check : Exit × Schedule → Bool)
    (steps : List Step) (ok : admitted check steps = true) :
    ∀ p ∈ paths steps, check p = true :=
  List.all_eq_true.mp ok

/-! ### 3. The failure edge's release -/

/-- What the frame holds when a failure edge is taken, mirroring the Rust
`emit_path`'s tracked vectors. -/
structure Frame where
  buffers : List ResourceId
  generations : List (MutexId × ResourceId)
  outstanding : List (TaskId × List CEvent)
  scopes : List Nat

/-- The failure edge's release, in `release`'s order: every outstanding child
joined (its body first when it is placed before its join), then every live
generation destroyed and every live Buffer dropped, newest first, then every
open scope exited, innermost first. The creator is task 0. -/
def release (sched : Schedule) (f : Frame) : List CEvent :=
  f.outstanding.flatMap (fun c =>
      (if sched = .beforeJoin then c.2 else []) ++ [CEvent.join 0 c.1]) ++
    f.generations.reverse.map (fun g => CEvent.unprotect 0 g.1) ++
    f.buffers.reverse.map (fun b => CEvent.drop 0 b) ++
    f.scopes.reverse.map (fun s => CEvent.exitScope 0 s)

/-- The joins of the release, in order, without the children's bodies. -/
def joins (cs : List TaskId) : List CEvent := cs.map (fun c => CEvent.join 0 c)

/-- The kernel's join clears exactly the joined child's shares. -/
theorem krun_joins (s : KState) (cs : List TaskId) :
    krun s (joins cs) = some { s with shares := s.shares.filter (fun p => !cs.contains p.1) } := by
  induction cs generalizing s with
  | nil =>
      cases s with
      | mk custody generations shares =>
          simp only [joins, List.map_nil, krun, List.contains_nil, Bool.not_false,
            Option.some.injEq, KState.mk.injEq, true_and]
          exact (List.filter_eq_self.mpr (fun _ _ => rfl)).symm
  | cons c rest ih =>
      simp only [joins, List.map_cons, krun, kstep, Option.bind_some]
      have h := ih { s with shares := s.shares.filter (fun p => p.1 != c) }
      simp only [joins] at h
      rw [h, List.filter_filter]
      congr 3
      funext p
      simp only [List.contains_cons, Bool.not_or]
      rw [Bool.and_comm]
      rfl

/-- **The failure edge cannot trip rule 3.** When every outstanding share is
held by a child the edge joins, the joins clear every share, so the release
gate then admits the destruction of every generation and the drop of every
Buffer. Under `beforeJoin` each child's body comes first; the bodies are the
children's own critical sections and reaches, which change no custody, no
generation and no share — the kernel steps them as the identity or refuses
them, and a refused body refuses the path before any release. -/
theorem theFailureCleanupPassesTheReleaseGate (s : KState) (cs : List TaskId)
    (covered : ∀ p ∈ s.shares, p.1 ∈ cs) :
    ∃ s', krun s (joins cs) = some s' ∧ s'.shares = [] ∧
      (∀ m, releaseGate (s'.mutexShared m) = true) ∧
      (∀ b, releaseGate (s'.bufferShared b) = true) := by
  have cleared : s.shares.filter (fun p => !cs.contains p.1) = [] := by
    rw [List.filter_eq_nil_iff]
    intro p mem
    have held := covered p mem
    simp [held]
  refine ⟨_, krun_joins s cs, cleared, ?_, ?_⟩
  · intro m
    simp only [releaseGate, KState.mutexShared, cleared, List.any_nil, Bool.not_false]
  · intro b
    simp only [releaseGate, KState.bufferShared, cleared, List.any_nil, Bool.not_false]

/-- And the order is load-bearing: released before the joins, with any share
of the generation still outstanding, the destruction is refused by rule 3
(`TaskMutexShare.aSharingGenerationIsNeverDestroyed`), so the failure edge
could not have been admitted. -/
theorem releasingBeforeJoiningIsRefused {s : KState} {m : MutexId}
    (shared : s.mutexShared m = true) : kstep s (.unprotect 0 m) = none :=
  aSharingGenerationIsNeverDestroyed shared

private theorem flatMap_joins (l : List (TaskId × List CEvent)) :
    l.flatMap (fun c =>
        (if Schedule.afterSpawn = Schedule.beforeJoin then c.2 else []) ++ [CEvent.join 0 c.1])
      = joins (l.map Prod.fst) := by
  induction l with
  | nil => rfl
  | cons c rest ih =>
      rw [List.flatMap_cons, ih]
      simp [joins]

/-- The release this module defines begins with the joins: with the children's
bodies placed after their spawns, its prefix is exactly `joins` of the
outstanding children, before any `unprotect` or `drop`. -/
theorem theReleaseJoinsFirst (f : Frame) :
    release .afterSpawn f =
      joins (f.outstanding.map Prod.fst) ++
        f.generations.reverse.map (fun g => CEvent.unprotect 0 g.1) ++
        f.buffers.reverse.map (fun b => CEvent.drop 0 b) ++
        f.scopes.reverse.map (fun s => CEvent.exitScope 0 s) := by
  simp only [release, flatMap_joins]

/-! ### 4. CT46's composed shape on the task route

The normal path of `compiler/tests/fixtures/task_mutex_share/ct46_task_buffer.qr`,
children placed after their spawns, as the lowering produces it.
`compiler/tests/ct46_task_buffer_composed_leg.rs` renders the lowered trace in
this vocabulary and requires it to equal the literal between the markers. -/

def ct46TaskBufferTrace : List CEvent :=
  -- BEGIN ct46TaskBufferTrace
  [
  .acquire 1,
  .protect 0 1 1 1,
  .enterScope 0 1,
  .spawn 0 1 1 [⟨1, 1⟩],
  .lock 1 1 1,
  .openInvariant 1 1,
  .access 1 1 .write (some 1),
  .closeInvariant 1 1 1,
  .unlock 1 1,
  .complete 1,
  .lock 0 1 2,
  .access 0 1 .read (some 2),
  .unlock 0 2,
  .join 0 1,
  .exitScope 0 1,
  .unprotect 0 1,
  .drop 0 1
  ]
  -- END ct46TaskBufferTrace

/-- The custody kernel admits CT46's composed trace from the empty state: the
share passes rule 1, the child's reach passes rule 2 as a sharer, and the
release passes rule 3 because the join precedes it. -/
theorem ct46TaskBufferKernelAdmits :
    (krun { custody := [], generations := [], shares := [] } ct46TaskBufferTrace).isSome
      = true := by
  decide

/-- Every reach in CT46's composed trace — the child's write and the creator's
read — names a guard. -/
theorem ct46TaskBufferEveryReachIsGuarded :
    ct46TaskBufferTrace.all (fun e => match e with
      | .access _ _ _ g => g.isSome
      | _ => true) = true := by
  decide

/-- The trace really crosses: a spawn declares a share of the Buffer under the
generation that protects it, and the child (task 1) reaches the Buffer. -/
theorem ct46TaskBufferCrossesUnderItsGeneration :
    CEvent.protect 0 1 1 1 ∈ ct46TaskBufferTrace ∧
      CEvent.spawn 0 1 1 [⟨1, 1⟩] ∈ ct46TaskBufferTrace ∧
      CEvent.access 1 1 .write (some 1) ∈ ct46TaskBufferTrace := by
  decide

/-- And the kernel's custody invariant holds at its end: the lender kept the
Buffer's custody while the share was outstanding. -/
theorem ct46TaskBufferLenderKeptCustody :
    ∀ final, krun { custody := [], generations := [], shares := [] } ct46TaskBufferTrace
      = some final → Pinned final :=
  fun _ done => theLenderKeepsCustodyWhileShared theEmptyStateIsPinned done

end QCore.TaskMutexShareSource
