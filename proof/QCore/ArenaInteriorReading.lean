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
# Arena Interior Reading Conformance Boundary (Card W47-ARENA-INTERIOR-READING)

Formalizes the fail-closed resource-custody and nullness boundary for
`resource_return_interior(arena, nullable)` (as used by `cfl_arena_calloc`):

1. An arena `a` created by `arena_create` is an owned resource: exiting without
   destroying `a` is `Verdict.unsafe_` (`Leak`), even though interior pointers
   returned from `a` carry no standalone `q_free` obligation.
2. Allocating an interior pointer `p` from a live arena `a` binds `p` to `a`
   with `mayBeNull := nullable`, without invalidating previously returned
   interior pointers from `a` (C04.3.1 arena distinction).
3. Passing an interior pointer `p` directly to `q_free(p)` is always
   `Verdict.unsafe_` (`InvalidRelease`), regardless of nullness or subsequent
   operations.
4. Using or dereferencing `p` after `arena_destroy(a)` is always
   `Verdict.unsafe_` (`UseAfterRelease`), regardless of whether `p` was
   NULL-checked or what follows.
5. Dereferencing a nullable interior pointer `p` without a prior NULL check
   refuses fail-closed (`refused = true`, never `Verdict.safe`).
6. Allocating from an already-destroyed arena is `Verdict.unsafe_`.
7. NULL-checking `p`, dereferencing and using it while `a` is live (including
   multiple concurrent interior allocations from `a`), and calling
   `arena_destroy(a)` cleanly certifies `Verdict.safe`.
-/

namespace QCore.ArenaInteriorReading

abbrev ArenaId := Nat
abbrev HandleId := Nat

/-- One interior pointer handle bound to its owning arena. -/
structure InteriorHandle where
  id : HandleId
  arena : ArenaId
  mayBeNull : Bool
  deriving DecidableEq, Repr

/-- Abstract checker state over live arenas, interior handles, refusal, and
safety violation. -/
structure State where
  nextId : HandleId
  liveArenas : List ArenaId
  handles : List InteriorHandle
  refused : Bool
  violated : Bool
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Trace events for arena interior allocation, NULL refinement, use,
dereference, direct free, and arena destruction. -/
inductive Event where
  | createArena (a : ArenaId)
  | allocInterior (a : ArenaId) (nullable : Bool)
  | nullCheck (h : HandleId)
  | derefInterior (h : HandleId)
  | useInterior (h : HandleId)
  | freeInterior (h : HandleId)
  | destroyArena (a : ArenaId)
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0, liveArenas := [], handles := [], refused := false, violated := false }

def isLiveArena (s : State) (a : ArenaId) : Bool :=
  s.liveArenas.any (fun id => id == a)

def removeArena (as : List ArenaId) (a : ArenaId) : List ArenaId :=
  as.filter (fun id => id != a)

def findHandle (hs : List InteriorHandle) (h : HandleId) : Option InteriorHandle :=
  hs.find? (fun e => e.id == h)

def refineNonNull (hs : List InteriorHandle) (h : HandleId) : List InteriorHandle :=
  hs.map (fun e => if e.id == h then { e with mayBeNull := false } else e)

def hasLiveArena (s : State) : Bool :=
  !s.liveArenas.isEmpty

/-- Small-step transition for `resource_return_interior(arena, nullable)`. -/
def step (s : State) : Event → State
  | .createArena a =>
      if isLiveArena s a then
        { s with violated := true }
      else
        { s with liveArenas := a :: s.liveArenas }
  | .allocInterior a nullable =>
      if isLiveArena s a then
        { s with
          nextId := s.nextId + 1
          handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles }
      else
        { s with violated := true }
  | .nullCheck h =>
      match findHandle s.handles h with
      | some _ => { s with handles := refineNonNull s.handles h }
      | none => { s with refused := true }
  | .derefInterior h =>
      match findHandle s.handles h with
      | some entry =>
          if !isLiveArena s entry.arena then
            { s with violated := true }
          else if entry.mayBeNull then
            { s with refused := true }
          else
            s
      | none => { s with violated := true }
  | .useInterior h =>
      match findHandle s.handles h with
      | some entry =>
          if isLiveArena s entry.arena then s else { s with violated := true }
      | none => { s with violated := true }
  | .freeInterior _ =>
      -- Direct `q_free(p)` on an interior pointer is always `InvalidRelease`.
      { s with violated := true }
  | .destroyArena a =>
      if isLiveArena s a then
        { s with liveArenas := removeArena s.liveArenas a }
      else
        { s with violated := true }

def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict: any safety violation is `unsafe_`, any fail-closed refusal is
`unknown`, any leaked arena is `unsafe_`, otherwise `safe`. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else if hasLiveArena s then .unsafe_
  else .safe

/-! ## Helper lemmas -/

theorem any_removeArena_self (as : List ArenaId) (a : ArenaId) :
    (removeArena as a).any (fun id => id == a) = false := by
  induction as with
  | nil => rfl
  | cons x rest ih =>
      simp only [removeArena, List.filter]
      by_cases h : x = a
      · have hne : (x != a) = false := by simp [h]
        rw [hne]
        exact ih
      · have hne : (x != a) = true := by simp [h]
        rw [hne]
        simp only [List.any]
        have heq : (x == a) = false := by simp [h]
        rw [heq]
        exact ih

theorem isLiveArena_removeArena_self (s : State) (a : ArenaId) :
    isLiveArena { s with liveArenas := removeArena s.liveArenas a } a = false :=
  any_removeArena_self s.liveArenas a

/-! ## Monotonicity of violation and fail-closed refusal -/

theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | createArena a =>
      dsimp only [step]
      split <;> simp [h]
  | allocInterior a nullable =>
      dsimp only [step]
      split <;> simp [h]
  | nullCheck id =>
      dsimp only [step]
      cases findHandle s.handles id <;> exact h
  | derefInterior id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some entry =>
          dsimp only []
          split
          · rfl
          · split <;> exact h
  | useInterior id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some entry =>
          dsimp only []
          split <;> simp [h]
  | freeInterior _ => rfl
  | destroyArena a =>
      dsimp only [step]
      split <;> simp [h]

theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_violated s e h)

theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | createArena a =>
      dsimp only [step]
      split <;> exact h
  | allocInterior a nullable =>
      dsimp only [step]
      split <;> exact h
  | nullCheck id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some _ => exact h
  | derefInterior id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => exact h
      | some entry =>
          dsimp only []
          split
          · exact h
          · split
            · rfl
            · exact h
  | useInterior id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => exact h
      | some entry =>
          dsimp only []
          split <;> exact h
  | freeInterior _ => exact h
  | destroyArena a =>
      dsimp only [step]
      split <;> exact h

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

/-- Direct `q_free(p)` on an interior pointer immediately violates safety
(`InvalidRelease`), regardless of nullness. -/
theorem free_interior_is_violated (s : State) (a : ArenaId) (nullable : Bool) :
    (step (step s (.allocInterior a nullable)) (.freeInterior s.nextId)).violated = true := by
  rfl

/-- Direct `q_free(p)` on an interior pointer yields `Verdict.unsafe_` under
every continuation `es` (never `Safe`). -/
theorem free_interior_never_safe (s : State) (a : ArenaId) (nullable : Bool) (es : List Event) :
    exitVerdict (run (step (step s (.allocInterior a nullable)) (.freeInterior s.nextId)) es) =
      .unsafe_ :=
  violated_is_unsafe _ (run_preserves_violated _ es (free_interior_is_violated s a nullable))

/-- Using an interior pointer after `destroyArena a` immediately violates safety
(`UseAfterRelease`). -/
theorem use_after_arena_destroy_is_violated (s : State) (a : ArenaId) (nullable : Bool)
    (hlive : isLiveArena s a = true) :
    (step (step (step s (.allocInterior a nullable)) (.destroyArena a))
      (.useInterior s.nextId)).violated = true := by
  have h1 : step s (.allocInterior a nullable) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles } := by
    simp [step, hlive]
  rw [h1]
  have hisLive : isLiveArena
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles }
      a = true := hlive
  have h2 : step
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles }
      (.destroyArena a) =
      { s with
        nextId := s.nextId + 1
        liveArenas := removeArena s.liveArenas a
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles } := by
    simp [step, hisLive]
  rw [h2]
  simp [step, findHandle, isLiveArena, any_removeArena_self]

/-- Using an interior pointer after `destroyArena a` yields `Verdict.unsafe_`
under every continuation `es`. -/
theorem use_after_arena_destroy_never_safe (s : State) (a : ArenaId) (nullable : Bool)
    (hlive : isLiveArena s a = true) (es : List Event) :
    exitVerdict (run
      (step (step (step s (.allocInterior a nullable)) (.destroyArena a))
        (.useInterior s.nextId)) es) = .unsafe_ :=
  violated_is_unsafe _
    (run_preserves_violated _ es (use_after_arena_destroy_is_violated s a nullable hlive))

/-- Dereferencing an interior pointer after `destroyArena a` immediately
violates safety (`UseAfterRelease`), regardless of nullness. -/
theorem deref_after_arena_destroy_is_violated (s : State) (a : ArenaId) (nullable : Bool)
    (hlive : isLiveArena s a = true) :
    (step (step (step s (.allocInterior a nullable)) (.destroyArena a))
      (.derefInterior s.nextId)).violated = true := by
  have h1 : step s (.allocInterior a nullable) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles } := by
    simp [step, hlive]
  rw [h1]
  have hisLive : isLiveArena
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles }
      a = true := hlive
  have h2 : step
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles }
      (.destroyArena a) =
      { s with
        nextId := s.nextId + 1
        liveArenas := removeArena s.liveArenas a
        handles := { id := s.nextId, arena := a, mayBeNull := nullable } :: s.handles } := by
    simp [step, hisLive]
  rw [h2]
  simp [step, findHandle, isLiveArena, any_removeArena_self]

/-- Dereferencing an interior pointer after `destroyArena a` yields
`Verdict.unsafe_` under every continuation `es`. -/
theorem deref_after_arena_destroy_never_safe (s : State) (a : ArenaId) (nullable : Bool)
    (hlive : isLiveArena s a = true) (es : List Event) :
    exitVerdict (run
      (step (step (step s (.allocInterior a nullable)) (.destroyArena a))
        (.derefInterior s.nextId)) es) = .unsafe_ :=
  violated_is_unsafe _
    (run_preserves_violated _ es (deref_after_arena_destroy_is_violated s a nullable hlive))

/-- Dereferencing a nullable interior pointer without a NULL check refuses
fail-closed (`refused = true`). -/
theorem unchecked_nullable_deref_is_refused (s : State) (a : ArenaId)
    (hlive : isLiveArena s a = true) :
    (step (step s (.allocInterior a true)) (.derefInterior s.nextId)).refused = true := by
  have h1 : step s (.allocInterior a true) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := true } :: s.handles } := by
    simp [step, hlive]
  rw [h1]
  have hisLive : isLiveArena
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, arena := a, mayBeNull := true } :: s.handles }
      a = true := hlive
  simp [step, findHandle, hisLive]

/-- Dereferencing a nullable interior pointer without a NULL check never
certifies `Verdict.safe` under any continuation `es`. -/
theorem unchecked_nullable_deref_never_safe (s : State) (a : ArenaId)
    (hlive : isLiveArena s a = true) (es : List Event) :
    exitVerdict (run (step (step s (.allocInterior a true)) (.derefInterior s.nextId)) es) ≠
      .safe :=
  refused_never_safe _
    (run_preserves_refused _ es (unchecked_nullable_deref_is_refused s a hlive))

/-- Leaking the arena itself at exit is `Verdict.unsafe_` (`Leak`), even when
the interior pointer is NULL-checked and used cleanly while the arena is live. -/
theorem leaked_arena_is_unsafe (a : ArenaId) :
    exitVerdict (run emptyState
      [.createArena a, .allocInterior a true, .nullCheck 0, .derefInterior 0, .useInterior 0]) =
      .unsafe_ := by
  simp [run, emptyState, step, isLiveArena, findHandle, refineNonNull, exitVerdict, hasLiveArena]

/-- Allocating an interior pointer from an already-destroyed arena is
`Verdict.unsafe_`. -/
theorem alloc_from_destroyed_arena_is_unsafe (a : ArenaId) (nullable : Bool) :
    exitVerdict (run emptyState
      [.createArena a, .destroyArena a, .allocInterior a nullable]) = .unsafe_ := by
  simp [run, emptyState, step, isLiveArena, removeArena, exitVerdict]

/-! ## Core conformance theorems: positive controls -/

/-- NULL-checking a nullable interior pointer, dereferencing and using it while
the arena is live, and calling `destroyArena a` cleanly certifies `Verdict.safe`. -/
theorem null_checked_deref_use_destroy_is_safe (a : ArenaId) :
    exitVerdict (run emptyState
      [ .createArena a
      , .allocInterior a true
      , .nullCheck 0
      , .derefInterior 0
      , .useInterior 0
      , .destroyArena a
      ]) = .safe := by
  simp [run, emptyState, step, isLiveArena, findHandle, refineNonNull, removeArena, exitVerdict,
    hasLiveArena]

/-- Allocating a second interior block from the same arena does not invalidate
the first (C04.3.1 arena distinction); NULL-checking and dereferencing both
before `destroyArena a` certifies `Verdict.safe`. -/
theorem multi_interior_alloc_null_checked_destroy_is_safe (a : ArenaId) :
    exitVerdict (run emptyState
      [ .createArena a
      , .allocInterior a true
      , .allocInterior a true
      , .nullCheck 0
      , .nullCheck 1
      , .derefInterior 0
      , .derefInterior 1
      , .destroyArena a
      ]) = .safe := by
  simp [run, emptyState, step, isLiveArena, findHandle, refineNonNull, removeArena, exitVerdict,
    hasLiveArena]

/-- A non-null interior pointer (`nullable = false`) may be dereferenced while
its arena is live without an extra NULL check, and destroying the arena
certifies `Verdict.safe`. -/
theorem nonnull_interior_deref_destroy_is_safe (a : ArenaId) :
    exitVerdict (run emptyState
      [ .createArena a
      , .allocInterior a false
      , .derefInterior 0
      , .destroyArena a
      ]) = .safe := by
  simp [run, emptyState, step, isLiveArena, findHandle, removeArena, exitVerdict, hasLiveArena]

end QCore.ArenaInteriorReading
