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

import QCore.MutexInvariant
import QCore.MutexShareCross

/-! # Card CONF-10: the task route's Buffer shared under a checked mutex

The Rust module `qcore_core::task_mutex_share` composes the unedited
`ScopedTaskLedger` and the unedited `CheckedMutexInvariantV1` checker over
**one** composed trace: every composed event is a ledger act, a mutex event,
or both, and four composition rules decide what neither checker can see.

This module states what that composition establishes.

* §1–§2. The **mutex projection** is positionwise and an append homomorphism,
  so card `MUTEX-SHARE-CROSS`'s trace theorem transfers to the composed trace
  without re-proof: any reach of a protected Buffer, by any task, at any point
  of any admitted composed schedule, names a guard its own task holds over the
  Buffer's protector. Nothing is added to the mutex model.
* §3. The three **gates**, as the decision functions the Rust module calls,
  bound to it by `task_mutex_share.vectors.json`, each with its exact
  admission condition.
* §4. The **custody kernel**: the composition rules as a step function over
  an abstract custody state, and the trace invariant they exist for — *while a
  share of a Buffer is outstanding, its lender still holds that Buffer's
  custody* — preserved by every admitted step, hence along every admitted
  trace. That is what makes the share sound independently of the one
  interleaving a trace records: no admitted trace releases a Buffer a child
  may still reach.

## Not proved here

The ledger's own rules (reservation, commit, completion, join, scope exit)
are the unedited Rust ledger's, tested on the composed traces; §4 abstracts
the ledger's custody as a list of `(buffer, custodian)` pairs, and that
correspondence is maintained by review (constraint 28). The source spelling
is `QCore.TaskMutexShareSource`'s and the C rendering's control flow is
`QCore.TaskMutexEmission`'s. Nothing is claimed about contention, data races,
deadlock or the C memory model. -/

namespace QCore.TaskMutexShare

open QCore.Concurrency.MutexInvariant

/-! ### 1. The composed alphabet and its mutex projection -/

/-- The task route's Buffer has no extent: its whole payload is one atom. -/
def payloadExtent : Nat := 1

/-- The whole-payload footprint of a Buffer. -/
def payload (b : ResourceId) : Footprint :=
  { resource := b, start := 0, stop := payloadExtent }

/-- One declared share: `share BUFFER under MUTEX`. -/
structure Share where
  buffer : ResourceId
  mutex : MutexId
  deriving DecidableEq, Repr

inductive BufferAccess where
  | read
  | write
  deriving DecidableEq, Repr

def BufferAccess.kind : BufferAccess → AccessKind
  | .read => .read
  | .write => .write

/-- The composed alphabet, mirroring `ComposedEvent`. `closeInvariant` is the
declared witness and `closeUnwritten` the checked one, as in the mutex model. -/
inductive CEvent where
  | acquire (buffer : ResourceId)
  | enterScope (task scope : Nat)
  | exitScope (task scope : Nat)
  | protect (task : TaskId) (mutex : MutexId) (buffer : ResourceId)
      (invariant : InvariantId)
  | spawn (parent : TaskId) (scope : Nat) (child : TaskId) (shares : List Share)
  | lock (task : TaskId) (mutex : MutexId) (guard : GuardId)
  | openInvariant (task : TaskId) (guard : GuardId)
  | closeInvariant (task : TaskId) (guard : GuardId) (invariant : InvariantId)
  | closeUnwritten (task : TaskId) (guard : GuardId)
  | unlock (task : TaskId) (guard : GuardId)
  | access (task : TaskId) (buffer : ResourceId) (acc : BufferAccess)
      (guard : Option GuardId)
  | complete (child : TaskId)
  | join (parent child : TaskId)
  | unprotect (task : TaskId) (mutex : MutexId)
  | drop (task : TaskId) (buffer : ResourceId)
  deriving DecidableEq, Repr

/-- One composed event's mutex events: none or one. -/
def projectEvent : CEvent → List Event
  | .acquire _ => []
  | .enterScope _ _ => []
  | .exitScope _ _ => []
  | .protect t m b i => [.createMutex t m [payload b] i]
  | .spawn p _ c _ => [.spawn p c]
  | .lock t m g => [.lock t m g]
  | .openInvariant t g => [.openInvariant t g]
  | .closeInvariant t g i => [.closeInvariant t g i]
  | .closeUnwritten t g => [.closeUnwritten t g]
  | .unlock t g => [.unlock t g]
  | .access t b a g => [.access t (payload b) a.kind g]
  | .complete _ => []
  | .join p c => [.join p c]
  | .unprotect t m => [.destroyMutex t m]
  | .drop t b => [.destroy t b]

/-- The program the unedited mutex checker is given. -/
def projectTrace (tr : List CEvent) : List Event := tr.flatMap projectEvent

/-- Positionwise: each composed event contributes at most one mutex event. -/
theorem projectEvent_length_le_one (e : CEvent) : (projectEvent e).length ≤ 1 := by
  cases e <;> simp [projectEvent]

/-- The projection is an append homomorphism: projecting a schedule is
projecting its parts, so a prefix of the composed trace is a prefix of the
mutex program. -/
theorem projectTrace_append (l r : List CEvent) :
    projectTrace (l ++ r) = projectTrace l ++ projectTrace r := by
  simp [projectTrace, List.flatMap_append]

/-- A composed reach projects to exactly the mutex model's access of the
Buffer's whole payload. -/
theorem projectTrace_access (pre post : List CEvent) (t : TaskId) (b : ResourceId)
    (a : BufferAccess) (g : Option GuardId) :
    projectTrace (pre ++ .access t b a g :: post) =
      projectTrace pre ++ Event.access t (payload b) a.kind g :: projectTrace post := by
  simp [projectTrace, projectEvent, List.flatMap_append]

/-! ### 2. The protocol, transferred along the projection -/

/-- **The card's soundness statement for reach.** In any composed schedule
whose mutex projection the unedited model admits, a reach of a Buffer that a
live generation protects — by the creator, by a child holding a declared
share, by anyone — names a guard, the reaching task holds it, and its
generation is the Buffer's protector. `pre` is arbitrary, so this holds at
every point of every admitted interleaving. Proved by transporting
`MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol` along
`projectTrace_access`; the mutex model is not edited. -/
theorem aSharedBufferIsReachableOnlyThroughTheProtocol
    {s mid final : State} {pre post : List CEvent} {task : TaskId}
    {b : ResourceId} {a : BufferAccess} {g : Option GuardId} {m : MutexId}
    (prefixRuns : run s (projectTrace pre) = some mid)
    (protectedBy : mid.protectorOf (payload b) = some m)
    (whole : run s (projectTrace (pre ++ .access task b a g :: post)) = some final) :
    ∃ guard record, g = some guard ∧ mid.guardOf guard = some record ∧
      record.holder = task ∧ mid.protectorOf (payload b) = some record.mutex := by
  rw [projectTrace_access] at whole
  exact QCore.MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol
    prefixRuns protectedBy whole

/-- In particular an *unguarded* reach of a protected Buffer is never part of
an admitted composed schedule — the creator's no more than the child's. -/
theorem anUnguardedReachOfAProtectedBufferIsNeverAdmitted
    {s mid final : State} {pre post : List CEvent} {task : TaskId}
    {b : ResourceId} {a : BufferAccess} {m : MutexId}
    (prefixRuns : run s (projectTrace pre) = some mid)
    (protectedBy : mid.protectorOf (payload b) = some m) :
    run s (projectTrace (pre ++ .access task b a none :: post)) ≠ some final := by
  intro whole
  obtain ⟨_, _, named, _⟩ :=
    aSharedBufferIsReachableOnlyThroughTheProtocol prefixRuns protectedBy whole
  cases named

/-! ### 3. The gates, bound to Rust by decision vectors -/

inductive ShareGate where
  | admit
  | absent
  | mismatched
  | noCustody
  deriving DecidableEq, Repr

/-- Rule 1, `task_mutex_share::share_gate`: the generation, then its
footprint, then the creator's custody. -/
def shareGate (live protectsBuffer creatorCustody : Bool) : ShareGate :=
  if !live then .absent
  else if !protectsBuffer then .mismatched
  else if !creatorCustody then .noCustody
  else .admit

inductive ReachGate where
  | custodian
  | mediated
  | undeclared
  deriving DecidableEq, Repr

/-- Rule 2, `task_mutex_share::reach_gate`. -/
def reachGate (custodian declaredShare : Bool) : ReachGate :=
  if custodian then .custodian else if declaredShare then .mediated else .undeclared

/-- Rule 3, `task_mutex_share::release_gate`. -/
def releaseGate (shareOutstanding : Bool) : Bool := !shareOutstanding

/-- A share is admitted exactly when the generation is live, protects this
very Buffer, and the creator holds the Buffer's custody. -/
theorem shareGate_admit_iff (l p c : Bool) :
    shareGate l p c = .admit ↔ l = true ∧ p = true ∧ c = true := by
  cases l <;> cases p <;> cases c <;> decide

/-- A reach is refused exactly when the task is neither custodian nor sharer. -/
theorem reachGate_undeclared_iff (c d : Bool) :
    reachGate c d = .undeclared ↔ c = false ∧ d = false := by
  cases c <;> cases d <;> decide

/-- A release is admitted exactly when no share is outstanding. -/
theorem releaseGate_iff (o : Bool) : releaseGate o = true ↔ o = false := by
  cases o <;> decide

/-! ### 4. The custody kernel and the invariant it keeps -/

/-- The composition's abstract state: the ledger's custody, the live
generations and the outstanding shares by holder. -/
structure KState where
  custody : List (ResourceId × TaskId)
  generations : List (MutexId × ResourceId)
  shares : List (TaskId × Share)

def KState.custodian (s : KState) (t : TaskId) (b : ResourceId) : Bool :=
  decide ((b, t) ∈ s.custody)

def KState.live (s : KState) (m : MutexId) : Bool :=
  s.generations.any (fun p => p.1 == m)

def KState.protects (s : KState) (m : MutexId) (b : ResourceId) : Bool :=
  decide ((m, b) ∈ s.generations)

def KState.declared (s : KState) (t : TaskId) (b : ResourceId) : Bool :=
  s.shares.any (fun p => p.1 == t && p.2.buffer == b)

def KState.bufferShared (s : KState) (b : ResourceId) : Bool :=
  s.shares.any (fun p => p.2.buffer == b)

def KState.mutexShared (s : KState) (m : MutexId) : Bool :=
  s.shares.any (fun p => p.2.mutex == m)

/-- Every declared share of one creation passes the share gate. -/
def KState.admitsShares (s : KState) (parent : TaskId) (shares : List Share) : Bool :=
  shares.all (fun sh =>
    shareGate (s.live sh.mutex) (s.protects sh.mutex sh.buffer)
      (s.custodian parent sh.buffer) == .admit)

/-- The composition rules as a step. Ledger-only and mutex-only premises are
the two checkers'; this step decides exactly what the Rust composition
decides, over the custody it reads from the ledger. -/
def kstep (s : KState) : CEvent → Option KState
  | .acquire b => some { s with custody := (b, 0) :: s.custody }
  | .protect t m b _ =>
      if s.custodian t b && !s.live m then
        some { s with generations := (m, b) :: s.generations }
      else none
  | .spawn p _ c shares =>
      if s.admitsShares p shares then
        some { s with shares := shares.map (fun sh => (c, sh)) ++ s.shares }
      else none
  | .access t b _ _ =>
      if reachGate (s.custodian t b) (s.declared t b) == .undeclared then none
      else some s
  | .join _ c => some { s with shares := s.shares.filter (fun p => p.1 != c) }
  | .unprotect _ m =>
      if releaseGate (s.mutexShared m) then
        some { s with generations := s.generations.filter (fun p => p.1 != m) }
      else none
  | .drop t b =>
      if releaseGate (s.bufferShared b) && s.custodian t b then
        some { s with custody := s.custody.filter (fun p => p.1 != b) }
      else none
  | _ => some s

def krun (s : KState) : List CEvent → Option KState
  | [] => some s
  | e :: rest => (kstep s e).bind (fun next => krun next rest)

/-- Rule 3, stated on the step: while a share of `b` is outstanding, `b` is
not dropped — by anyone. -/
theorem aSharedBufferIsNeverDropped {s : KState} {t : TaskId} {b : ResourceId}
    (shared : s.bufferShared b = true) : kstep s (.drop t b) = none := by
  simp [kstep, releaseGate, shared]

/-- Rule 3, the generation: while a share under `m` is outstanding, `m` is
not destroyed. -/
theorem aSharingGenerationIsNeverDestroyed {s : KState} {t : TaskId} {m : MutexId}
    (shared : s.mutexShared m = true) : kstep s (.unprotect t m) = none := by
  simp [kstep, releaseGate, shared]

/-- Rule 2, stated on the step: a task that is neither the Buffer's custodian
nor the holder of a declared share of it does not reach it. -/
theorem anUndeclaredReachIsRefused {s : KState} {t : TaskId} {b : ResourceId}
    {a : BufferAccess} {g : Option GuardId}
    (notCustodian : s.custodian t b = false) (notDeclared : s.declared t b = false) :
    kstep s (.access t b a g) = none := by
  simp [kstep, reachGate, notCustodian, notDeclared]

/-- Rule 1, stated on the step: a creation whose declared share names no live
generation is refused. -/
theorem aShareNamingNoGenerationIsRefused {s : KState} {p c : TaskId} {sc : Nat}
    {sh : Share} {rest : List Share} (absent : s.live sh.mutex = false) :
    kstep s (.spawn p sc c (sh :: rest)) = none := by
  simp [kstep, KState.admitsShares, shareGate, absent]

/-- **The invariant.** Every outstanding share's Buffer is still in some
task's custody. -/
def Pinned (s : KState) : Prop :=
  ∀ c sh, (c, sh) ∈ s.shares → ∃ t, (sh.buffer, t) ∈ s.custody

private theorem admitted_share_has_custody {s : KState} {p : TaskId}
    {shares : List Share} (ok : s.admitsShares p shares = true) :
    ∀ sh ∈ shares, (sh.buffer, p) ∈ s.custody := by
  intro sh mem
  have gate := (List.all_eq_true.mp ok) sh mem
  have admit : shareGate (s.live sh.mutex) (s.protects sh.mutex sh.buffer)
      (s.custodian p sh.buffer) = .admit := by simpa using gate
  have custody := ((shareGate_admit_iff _ _ _).mp admit).2.2
  simpa [KState.custodian] using custody

/-- Every admitted step keeps the lender's custody pinned. -/
theorem kstep_preserves_pinned {s next : KState} {e : CEvent}
    (pinned : Pinned s) (step : kstep s e = some next) : Pinned next := by
  cases e with
  | acquire b =>
      simp only [kstep, Option.some.injEq] at step
      subst step
      intro c sh mem
      obtain ⟨t, held⟩ := pinned c sh mem
      exact ⟨t, List.mem_cons_of_mem _ held⟩
  | protect t m b i =>
      simp only [kstep] at step
      split at step
      · simp only [Option.some.injEq] at step
        subst step
        exact pinned
      · cases step
  | spawn p sc c shares =>
      simp only [kstep] at step
      split at step
      · rename_i ok
        simp only [Option.some.injEq] at step
        subst step
        intro c' sh mem
        rcases List.mem_append.mp mem with fresh | old
        · obtain ⟨sh', mem', eq⟩ := List.mem_map.mp fresh
          cases eq
          exact ⟨p, admitted_share_has_custody ok sh mem'⟩
        · exact pinned c' sh old
      · cases step
  | access t b a g =>
      simp only [kstep] at step
      split at step
      · cases step
      · simp only [Option.some.injEq] at step
        subst step
        exact pinned
  | join p c =>
      simp only [kstep, Option.some.injEq] at step
      subst step
      intro c' sh mem
      exact pinned c' sh (List.mem_filter.mp mem).1
  | unprotect t m =>
      simp only [kstep] at step
      split at step
      · simp only [Option.some.injEq] at step
        subst step
        exact pinned
      · cases step
  | drop t b =>
      simp only [kstep] at step
      split at step
      · rename_i ok
        simp only [Option.some.injEq] at step
        subst step
        have unshared : s.bufferShared b = false := by
          simp only [Bool.and_eq_true, releaseGate, Bool.not_eq_true'] at ok
          exact ok.1
        intro c sh mem
        obtain ⟨u, held⟩ := pinned c sh mem
        have other : sh.buffer ≠ b := by
          intro same
          have : s.bufferShared b = true := by
            simp only [KState.bufferShared, List.any_eq_true]
            exact ⟨(c, sh), mem, by simp [same]⟩
          rw [unshared] at this
          cases this
        exact ⟨u, List.mem_filter.mpr ⟨held, by simp [other]⟩⟩
      · cases step
  | enterScope _ _ | exitScope _ _ | lock _ _ _ | openInvariant _ _
  | closeInvariant _ _ _ | closeUnwritten _ _ | unlock _ _ | complete _ =>
      simp only [kstep, Option.some.injEq] at step
      subst step
      exact pinned

/-- **The custody theorem.** Along every admitted composed trace, from a
state with no outstanding share, every outstanding share's Buffer is still in
custody — no admitted trace releases a Buffer a child may still reach,
whatever interleaving the trace records. -/
theorem theLenderKeepsCustodyWhileShared :
    ∀ {s final : KState} {tr : List CEvent},
      Pinned s → krun s tr = some final → Pinned final := by
  intro s final tr
  induction tr generalizing s with
  | nil =>
      intro pinned done
      simp only [krun, Option.some.injEq] at done
      subst done
      exact pinned
  | cons e rest ih =>
      intro pinned done
      simp only [krun] at done
      cases stepped : kstep s e with
      | none => rw [stepped] at done; cases done
      | some next =>
          rw [stepped] at done
          exact ih (kstep_preserves_pinned pinned stepped) done

/-- The initial state — no custody, no generation, no share — is pinned. -/
theorem theEmptyStateIsPinned : Pinned { custody := [], generations := [], shares := [] } := by
  intro _ _ mem
  cases mem

end QCore.TaskMutexShare
