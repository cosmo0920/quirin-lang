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
# Arena/Pool Result Mode Conformance Boundary (Card W47-ARENA-POOL-RESULT-MODE)

Formalizes the fail-closed resource-custody boundary for arena/pool allocators
under both `resource_return_arena_or_owned(arena, nullable)` and
`resource_return_interior(arena, nullable)`:

1. A created arena/pool `a` is an owned resource: exiting without destroying
   `a` is `Verdict.unsafe_` (`Leak`), even though individual pool-allocated
   results carry no standalone `q_free` obligation.
2. Allocating a result `p` from a live pool `a` binds `p` to `(a, epoch a)`
   without invalidating earlier allocations from `a`.
3. Passing a pool-allocated pointer `p` to `q_free(p)` is always `Verdict.unsafe_`
   (`InvalidRelease`), regardless of any subsequent operations.
4. Using `p` after `destroyPool a` or `resetPool a` is always `Verdict.unsafe_`
   (`UseAfterRelease`), regardless of any subsequent operations.
5. Allocating from a destroyed pool is `Verdict.unsafe_`.
6. Undecided arena nullness (`ArenaActual.unknown`) and uncontracted pool
   operations (`uncontractedReset`) refuse fail-closed (`refused = true`,
   never `Verdict.safe`).
7. Allocating from a live pool, using the results while the pool is live
   (including multiple concurrent allocations from the same pool), and
   destroying the pool cleanly without post-destroy use certifies `Verdict.safe`.
-/

namespace QCore.ArenaPoolResultMode

abbrev PoolId := Nat
abbrev HandleId := Nat
abbrev Epoch := Nat

/-- Contract return mode for an arena/pool allocation call. -/
inductive PoolMode where
  | arenaOrOwned
  | interior
  deriving DecidableEq, Repr

/-- Abstract nullness of the arena argument at an allocation call site. -/
inductive ArenaActual where
  | null
  | nonnull (a : PoolId)
  | unknown
  deriving DecidableEq, Repr

/-- Resolved custody decision for a pool allocation call. -/
inductive PoolDecision where
  | heapOwned
  | poolDerived (a : PoolId)
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Fail-closed decision table for pool allocation modes. -/
def resolvePoolAlloc : PoolMode → ArenaActual → PoolDecision
  | .arenaOrOwned, .null => .heapOwned
  | .arenaOrOwned, .nonnull a => .poolDerived a
  | .arenaOrOwned, .unknown => .refuseUnknown
  | .interior, .nonnull a => .poolDerived a
  | .interior, .null => .refuseUnknown
  | .interior, .unknown => .refuseUnknown

/-- One live owned pool with its current invalidation epoch. -/
structure PoolEntry where
  id : PoolId
  epoch : Epoch
  deriving DecidableEq, Repr

/-- Custody kind of a tracked handle. -/
inductive HandleKind where
  | heapOwned
  | poolFrom (pool : PoolId) (epoch : Epoch)
  deriving DecidableEq, Repr

/-- Lifecycle status of a tracked handle. -/
inductive HandleStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- One tracked handle entry. -/
structure HandleEntry where
  id : HandleId
  kind : HandleKind
  status : HandleStatus
  deriving DecidableEq, Repr

/-- Abstract checker state over owned pools, handles, refusal, and safety violation. -/
structure State where
  nextId : HandleId
  livePools : List PoolEntry
  handles : List HandleEntry
  refused : Bool
  violated : Bool
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Trace events for arena/pool lifecycles and result handles. -/
inductive Event where
  | createPool (a : PoolId)
  | allocFromPool (mode : PoolMode) (actual : ArenaActual)
  | useHandle (h : HandleId)
  | freeHandle (h : HandleId)
  | resetPool (a : PoolId)
  | destroyPool (a : PoolId)
  | uncontractedReset
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0, livePools := [], handles := [], refused := false, violated := false }

def findPool (ps : List PoolEntry) (a : PoolId) : Option PoolEntry :=
  ps.find? (fun p => p.id == a)

def isLivePool (s : State) (a : PoolId) : Bool :=
  (findPool s.livePools a).isSome

def isLivePoolAtEpoch (s : State) (a : PoolId) (ep : Epoch) : Bool :=
  match findPool s.livePools a with
  | some p => p.epoch == ep
  | none => false

def bumpPoolEpoch (ps : List PoolEntry) (a : PoolId) : List PoolEntry :=
  ps.map (fun p => if p.id == a then { p with epoch := p.epoch + 1 } else p)

def removePool (ps : List PoolEntry) (a : PoolId) : List PoolEntry :=
  ps.filter (fun p => p.id != a)

def findHandle (hs : List HandleEntry) (h : HandleId) : Option HandleEntry :=
  hs.find? (fun e => e.id == h)

def releaseHandleList (hs : List HandleEntry) (h : HandleId) : List HandleEntry :=
  hs.map (fun e => if e.id == h then { e with status := .released } else e)

def hasLiveOwned (s : State) : Bool :=
  s.handles.any (fun e => e.kind == .heapOwned && e.status == .live)

def hasLivePool (s : State) : Bool :=
  !s.livePools.isEmpty

/-- Small-step transition for arena/pool allocation, use, free, reset, and destroy. -/
def step (s : State) : Event → State
  | .createPool a =>
      if isLivePool s a then
        { s with violated := true }
      else
        { s with livePools := { id := a, epoch := 0 } :: s.livePools }
  | .allocFromPool mode actual =>
      match resolvePoolAlloc mode actual with
      | .heapOwned =>
          { s with
            nextId := s.nextId + 1
            handles := { id := s.nextId, kind := .heapOwned, status := .live } :: s.handles }
      | .poolDerived a =>
          match findPool s.livePools a with
          | some p =>
              { s with
                nextId := s.nextId + 1
                handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles }
          | none =>
              { s with violated := true }
      | .refuseUnknown =>
          { s with refused := true }
  | .useHandle h =>
      match findHandle s.handles h with
      | some { kind := .heapOwned, status := .live, .. } => s
      | some { kind := .poolFrom a ep, status := .live, .. } =>
          if isLivePoolAtEpoch s a ep then s else { s with violated := true }
      | _ => { s with violated := true }
  | .freeHandle h =>
      match findHandle s.handles h with
      | some { kind := .heapOwned, status := .live, .. } =>
          { s with handles := releaseHandleList s.handles h }
      | _ => { s with violated := true }
  | .resetPool a =>
      if isLivePool s a then
        { s with livePools := bumpPoolEpoch s.livePools a }
      else
        { s with violated := true }
  | .destroyPool a =>
      if isLivePool s a then
        { s with livePools := removePool s.livePools a }
      else
        { s with violated := true }
  | .uncontractedReset =>
      { s with refused := true }

def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict: any safety violation is `unsafe_`, any fail-closed refusal is
`unknown`, any leaked heap-owned handle or leaked arena/pool is `unsafe_`,
otherwise `safe`. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else if hasLiveOwned s || hasLivePool s then .unsafe_
  else .safe

/-! ## Helper lemmas on pool lists -/

theorem findPool_removePool_self (ps : List PoolEntry) (a : PoolId) :
    findPool (removePool ps a) a = none := by
  induction ps with
  | nil => rfl
  | cons p rest ih =>
      simp only [removePool, List.filter]
      by_cases h : p.id = a
      · have hne : (p.id != a) = false := by simp [h]
        rw [hne]
        exact ih
      · have hne : (p.id != a) = true := by simp [h]
        rw [hne]
        simp only [findPool, List.find?]
        have heq : (p.id == a) = false := by simp [h]
        rw [heq]
        exact ih

theorem findPool_bumpPoolEpoch_self (ps : List PoolEntry) (a : PoolId) (p : PoolEntry)
    (h : findPool ps a = some p) :
    findPool (bumpPoolEpoch ps a) a = some { p with epoch := p.epoch + 1 } := by
  induction ps with
  | nil => simp [findPool] at h
  | cons q rest ih =>
      simp only [findPool, List.find?] at h
      by_cases hq : (q.id == a) = true
      · rw [hq] at h
        injection h with hp
        subst hp
        simp only [bumpPoolEpoch, List.map, findPool, List.find?]
        have hqid : q.id = a := beq_iff_eq.mp hq
        simp [hqid]
      · have hqf : (q.id == a) = false := Bool.eq_false_iff.mpr hq
        rw [hqf] at h
        simp only [bumpPoolEpoch, List.map, findPool, List.find?, hqf, Bool.false_eq_true,
          ↓reduceIte]
        exact ih h

/-! ## Decision-table soundness -/

theorem resolve_arenaOrOwned_null :
    resolvePoolAlloc .arenaOrOwned .null = .heapOwned := rfl

theorem resolve_arenaOrOwned_nonnull (a : PoolId) :
    resolvePoolAlloc .arenaOrOwned (.nonnull a) = .poolDerived a := rfl

theorem resolve_interior_nonnull (a : PoolId) :
    resolvePoolAlloc .interior (.nonnull a) = .poolDerived a := rfl

theorem resolve_unknown_refuses (mode : PoolMode) :
    resolvePoolAlloc mode .unknown = .refuseUnknown := by
  cases mode <;> rfl

theorem resolve_interior_null_refuses :
    resolvePoolAlloc .interior .null = .refuseUnknown := rfl

/-! ## Monotonicity of violation and fail-closed refusal -/

theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | createPool a =>
      dsimp only [step]
      split <;> simp [h]
  | allocFromPool mode actual =>
      dsimp only [step]
      cases resolvePoolAlloc mode actual with
      | heapOwned => exact h
      | poolDerived a =>
          dsimp only []
          cases findPool s.livePools a with
          | none => rfl
          | some _ => exact h
      | refuseUnknown => exact h
  | useHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | heapOwned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | poolFrom a ep =>
                  cases status with
                  | live =>
                      dsimp only []
                      split <;> simp [h]
                  | released => rfl
  | freeHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | heapOwned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | poolFrom _ _ => rfl
  | resetPool a =>
      dsimp only [step]
      split <;> simp [h]
  | destroyPool a =>
      dsimp only [step]
      split <;> simp [h]
  | uncontractedReset => exact h

theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_violated s e h)

theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | createPool a =>
      dsimp only [step]
      split <;> exact h
  | allocFromPool mode actual =>
      dsimp only [step]
      cases resolvePoolAlloc mode actual with
      | heapOwned => exact h
      | poolDerived a =>
          dsimp only []
          cases findPool s.livePools a with
          | none => exact h
          | some _ => exact h
      | refuseUnknown => rfl
  | useHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | heapOwned => cases status <;> exact h
              | poolFrom a ep =>
                  cases status with
                  | live =>
                      dsimp only []
                      split <;> exact h
                  | released => exact h
  | freeHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | heapOwned => cases status <;> exact h
              | poolFrom _ _ => exact h
  | resetPool a =>
      dsimp only [step]
      split <;> exact h
  | destroyPool a =>
      dsimp only [step]
      split <;> exact h
  | uncontractedReset => rfl

theorem run_preserves_refused (s : State) (es : List Event) (h : s.refused = true) :
    (run s es).refused = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_refused s e h)

theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    exitVerdict s = .unsafe_ := by
  simp [exitVerdict, h]

theorem refused_never_safe (s : State) (h : s.refused = true) :
    exitVerdict s ≠ .safe := by
  unfold exitVerdict
  cases s.violated <;> simp [h]

/-! ## Core conformance theorems: negative fail-closed controls -/

/-- Passing any pool-allocated result to `q_free(p)` immediately violates safety
(`InvalidRelease`), regardless of pool mode. -/
theorem free_pool_result_is_violated (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) :
    (step (step s (.allocFromPool mode (.nonnull a))) (.freeHandle s.nextId)).violated = true := by
  have hdec : resolvePoolAlloc mode (.nonnull a) = .poolDerived a := by
    cases mode <;> rfl
  simp [step, hdec, hlive, findHandle]

/-- Passing a pool-allocated result to `q_free(p)` yields `Verdict.unsafe_` under
every continuation `es` (never `Safe`). -/
theorem free_pool_result_never_safe (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) (es : List Event) :
    exitVerdict (run (step (step s (.allocFromPool mode (.nonnull a))) (.freeHandle s.nextId)) es) =
      .unsafe_ :=
  violated_is_unsafe _ (run_preserves_violated _ es (free_pool_result_is_violated s mode a p hlive))

/-- Using a pool-allocated result after `destroyPool a` immediately violates safety
(`UseAfterRelease`), regardless of pool mode. -/
theorem use_after_pool_destroy_is_violated (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) :
    (step (step (step s (.allocFromPool mode (.nonnull a))) (.destroyPool a))
      (.useHandle s.nextId)).violated = true := by
  have hdec : resolvePoolAlloc mode (.nonnull a) = .poolDerived a := by
    cases mode <;> rfl
  have h1 : step s (.allocFromPool mode (.nonnull a)) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles } := by
    simp [step, hdec, hlive]
  rw [h1]
  have hisLive : isLivePool
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles }
      a = true := by
    simp [isLivePool, hlive]
  have h2 : step
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles }
      (.destroyPool a) =
      { s with
        nextId := s.nextId + 1
        livePools := removePool s.livePools a
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles } := by
    simp [step, hisLive]
  rw [h2]
  simp [step, findHandle, isLivePoolAtEpoch, findPool_removePool_self]

/-- Using a pool-allocated result after `destroyPool a` yields `Verdict.unsafe_` under
every continuation `es` (never `Safe`). -/
theorem use_after_pool_destroy_never_safe (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) (es : List Event) :
    exitVerdict (run
      (step (step (step s (.allocFromPool mode (.nonnull a))) (.destroyPool a))
        (.useHandle s.nextId)) es) = .unsafe_ :=
  violated_is_unsafe _
    (run_preserves_violated _ es (use_after_pool_destroy_is_violated s mode a p hlive))

/-- Using a pool-allocated result after `resetPool a` violates safety because the
pool epoch advances while the handle carries the pre-reset epoch. -/
theorem use_after_pool_reset_is_violated (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) :
    (step (step (step s (.allocFromPool mode (.nonnull a))) (.resetPool a))
      (.useHandle s.nextId)).violated = true := by
  have hdec : resolvePoolAlloc mode (.nonnull a) = .poolDerived a := by
    cases mode <;> rfl
  have h1 : step s (.allocFromPool mode (.nonnull a)) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles } := by
    simp [step, hdec, hlive]
  rw [h1]
  have hisLive : isLivePool
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles }
      a = true := by
    simp [isLivePool, hlive]
  have h2 : step
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles }
      (.resetPool a) =
      { s with
        nextId := s.nextId + 1
        livePools := bumpPoolEpoch s.livePools a
        handles := { id := s.nextId, kind := .poolFrom a p.epoch, status := .live } :: s.handles } := by
    simp [step, hisLive]
  rw [h2]
  have hbump := findPool_bumpPoolEpoch_self s.livePools a p hlive
  have hne : (p.epoch + 1 == p.epoch) = false := by simp
  simp [step, findHandle, isLivePoolAtEpoch, hbump, hne]

/-- Using a pool-allocated result after `resetPool a` yields `Verdict.unsafe_` under
every continuation `es` (never `Safe`). -/
theorem use_after_pool_reset_never_safe (s : State) (mode : PoolMode) (a : PoolId) (p : PoolEntry)
    (hlive : findPool s.livePools a = some p) (es : List Event) :
    exitVerdict (run
      (step (step (step s (.allocFromPool mode (.nonnull a))) (.resetPool a))
        (.useHandle s.nextId)) es) = .unsafe_ :=
  violated_is_unsafe _
    (run_preserves_violated _ es (use_after_pool_reset_is_violated s mode a p hlive))

/-- Leaking the arena/pool itself at exit is `Verdict.unsafe_` (`Leak`), even when
the pool-allocated result is used cleanly while the pool is live. -/
theorem leaked_pool_is_unsafe (mode : PoolMode) (a : PoolId) :
    exitVerdict (run emptyState
      [.createPool a, .allocFromPool mode (.nonnull a), .useHandle 0]) = .unsafe_ := by
  cases mode <;>
    simp [run, emptyState, step, resolvePoolAlloc, isLivePool, findPool, findHandle,
      isLivePoolAtEpoch, exitVerdict, hasLiveOwned, hasLivePool]

/-- Allocating from a destroyed pool is `Verdict.unsafe_`. -/
theorem alloc_from_destroyed_pool_is_unsafe (mode : PoolMode) (a : PoolId) :
    exitVerdict (run emptyState
      [.createPool a, .destroyPool a, .allocFromPool mode (.nonnull a)]) = .unsafe_ := by
  cases mode <;>
    simp [run, emptyState, step, resolvePoolAlloc, isLivePool, findPool, removePool, exitVerdict]

/-- Undecided arena nullness refuses fail-closed and never certifies `Safe`. -/
theorem unknown_arena_actual_never_safe (s : State) (mode : PoolMode) (es : List Event) :
    exitVerdict (run (step s (.allocFromPool mode .unknown)) es) ≠ .safe := by
  have href : (step s (.allocFromPool mode .unknown)).refused = true := by
    cases mode <;> rfl
  exact refused_never_safe _ (run_preserves_refused _ es href)

/-- An uncontracted pool reset refuses fail-closed (`Unknown`) and never certifies `Safe`. -/
theorem uncontracted_reset_never_safe (s : State) (es : List Event) :
    exitVerdict (run (step s .uncontractedReset) es) ≠ .safe :=
  refused_never_safe _ (run_preserves_refused _ es rfl)

/-! ## Core conformance theorems: positive controls -/

/-- Allocating from a live pool, using the result while the pool is live, and
destroying the pool cleanly certifies `Verdict.safe`. -/
theorem pool_alloc_use_destroy_is_safe (mode : PoolMode) (a : PoolId) :
    exitVerdict (run emptyState
      [.createPool a, .allocFromPool mode (.nonnull a), .useHandle 0, .destroyPool a]) = .safe := by
  cases mode <;>
    simp [run, emptyState, step, resolvePoolAlloc, isLivePool, findPool, findHandle,
      isLivePoolAtEpoch, removePool, exitVerdict, hasLiveOwned, hasLivePool]

/-- Allocating a second block from the same pool does not invalidate the first
block (C04.3.1 arena distinction); destroying the pool cleanly certifies `Safe`. -/
theorem pool_multi_alloc_use_destroy_is_safe (mode : PoolMode) (a : PoolId) :
    exitVerdict (run emptyState
      [ .createPool a
      , .allocFromPool mode (.nonnull a)
      , .allocFromPool mode (.nonnull a)
      , .useHandle 0
      , .useHandle 1
      , .destroyPool a
      ]) = .safe := by
  cases mode <;>
    simp [run, emptyState, step, resolvePoolAlloc, isLivePool, findPool, findHandle,
      isLivePoolAtEpoch, removePool, exitVerdict, hasLiveOwned, hasLivePool]

/-- Resetting a pool invalidates prior handles, while a fresh post-reset
allocation used before `destroyPool a` certifies `Safe`. -/
theorem pool_reset_then_fresh_alloc_destroy_is_safe (mode : PoolMode) (a : PoolId) :
    exitVerdict (run emptyState
      [ .createPool a
      , .allocFromPool mode (.nonnull a)
      , .resetPool a
      , .allocFromPool mode (.nonnull a)
      , .useHandle 1
      , .destroyPool a
      ]) = .safe := by
  cases mode <;>
    simp [run, emptyState, step, resolvePoolAlloc, isLivePool, findPool, findHandle,
      isLivePoolAtEpoch, bumpPoolEpoch, removePool, exitVerdict, hasLiveOwned, hasLivePool]

/-- Under `arenaOrOwned`, a `NULL` arena yields a standalone heap-owned handle
that certifies `Safe` once passed to `q_free`. -/
theorem arena_or_owned_null_freed_is_safe :
    exitVerdict (run emptyState
      [.allocFromPool .arenaOrOwned .null, .useHandle 0, .freeHandle 0]) = .safe := by
  rfl

end QCore.ArenaPoolResultMode
