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
# Arena-conditional return custody (Card U3, contract specification §C04.24)

Formalizes `resource_return_arena_or_owned(arena, nullable|nonnull)` over the
abstract nullness domain `ArenaActual := null | nonnull (a : Addr) | unknown`,
matching `crates/qcore-contract/src/arena_conditional.rs` (`ArenaActual`,
`ArenaReturnDecision`, `resolve_arena_actual`, `DECISION_VECTORS`).

## Semantics

A constructor taking a nullable arena pointer (`struct cfl_arena *arena`)
dispatches its return custody on the runtime nullness of `arena`:

* `arena == null`: allocates on the heap; the caller receives a fresh
  heap-owned obligation (`HandleKind.owned`) that must be released before exit.
  Leaking it at exit, double-freeing it, or using it after free is refused
  (`Verdict.unsafe_`).
* `arena == nonnull a`: carves memory from live arena `a`; the caller receives
  a region-borrowed handle (`HandleKind.borrowedFrom a`) with **no** caller
  `free` obligation. Exiting without freeing the handle is `Verdict.safe`,
  calling `free` on the arena-carved handle is refused (`Verdict.unsafe_`),
  and using the handle after `destroyArena a` is refused (`Verdict.unsafe_`).
* `arena == unknown`: refuses fail-closed (`Verdict.unknown`), preserving all
  existing heap obligations and never downgrading to `Verdict.safe` under any
  continuation.
-/

namespace QCore.ArenaConditionalReturn

abbrev Addr := Nat
abbrev HandleId := Nat

/-- Abstract nullness of the `arena` actual at a call site. -/
inductive ArenaActual where
  | null
  | nonnull (a : Addr)
  | unknown
  deriving DecidableEq, Repr

/-- Resolved return custody for `resource_return_arena_or_owned(arena, nullable|nonnull)`. -/
inductive ReturnCustody where
  | heapOwned (nullable : Bool)
  | borrowedFrom (a : Addr) (nullable : Bool)
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Fail-closed decision table matching `arena_conditional::resolve_arena_actual`. -/
def resolveArenaActual : ArenaActual → Bool → ReturnCustody
  | .null, nullable => .heapOwned nullable
  | .nonnull a, nullable => .borrowedFrom a nullable
  | .unknown, _ => .refuseUnknown

/-- Custody kind of a live or released handle in the abstract resource state. -/
inductive HandleKind where
  | owned
  | borrowedFrom (arena : Addr)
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

/-- Abstract checker state over arenas, handles, refusal, and safety violation. -/
structure State where
  nextId : HandleId
  liveArenas : List Addr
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

/-- Trace events for arena-conditional constructors and handle lifecycles. -/
inductive Event where
  | createArena (a : Addr)
  | callArenaOrOwned (actual : ArenaActual) (nullable : Bool)
  | useHandle (h : HandleId)
  | freeHandle (h : HandleId)
  | destroyArena (a : Addr)
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0, liveArenas := [], handles := [], refused := false, violated := false }

def isLiveArena (s : State) (a : Addr) : Bool :=
  s.liveArenas.contains a

def findHandle (hs : List HandleEntry) (h : HandleId) : Option HandleEntry :=
  hs.find? (fun e => e.id == h)

def releaseHandleList (hs : List HandleEntry) (h : HandleId) : List HandleEntry :=
  hs.map (fun e => if e.id == h then { e with status := .released } else e)

def hasLiveOwned (s : State) : Bool :=
  s.handles.any (fun e => e.kind == .owned && e.status == .live)

/-- Small-step transition for arena-conditional return and handle operations. -/
def step (s : State) : Event → State
  | .createArena a =>
      { s with liveArenas := a :: s.liveArenas }
  | .callArenaOrOwned actual nullable =>
      match resolveArenaActual actual nullable with
      | .heapOwned _ =>
          { s with
            nextId := s.nextId + 1
            handles := { id := s.nextId, kind := .owned, status := .live } :: s.handles }
      | .borrowedFrom a _ =>
          if isLiveArena s a then
            { s with
              nextId := s.nextId + 1
              handles := { id := s.nextId, kind := .borrowedFrom a, status := .live } :: s.handles }
          else
            { s with violated := true }
      | .refuseUnknown =>
          { s with refused := true }
  | .useHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } => s
      | some { kind := .borrowedFrom a, status := .live, .. } =>
          if isLiveArena s a then s else { s with violated := true }
      | _ => { s with violated := true }
  | .freeHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } =>
          { s with handles := releaseHandleList s.handles h }
      | _ => { s with violated := true }
  | .destroyArena a =>
      { s with liveArenas := s.liveArenas.filter (fun x => x != a) }

def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict: any violation is `unsafe_`, any fail-closed refusal is `unknown`,
any unreleased heap-owned handle is `unsafe_` (leak), otherwise `safe`. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else if hasLiveOwned s then .unsafe_
  else .safe

/-! ## Decision-table theorems -/

theorem resolve_null_yields_heap_owned (nullable : Bool) :
    resolveArenaActual .null nullable = .heapOwned nullable := rfl

theorem resolve_nonnull_yields_borrowed_from (a : Addr) (nullable : Bool) :
    resolveArenaActual (.nonnull a) nullable = .borrowedFrom a nullable := rfl

theorem resolve_unknown_refuses_fail_closed (nullable : Bool) :
    resolveArenaActual .unknown nullable = .refuseUnknown := rfl

theorem resolve_unknown_never_owned_or_borrowed (a : Addr) (n m : Bool) :
    resolveArenaActual .unknown n ≠ .heapOwned m ∧
      resolveArenaActual .unknown n ≠ .borrowedFrom a m := by
  constructor <;> simp [resolveArenaActual]

/-! ## Monotonicity of fail-closed refusal and violation -/

theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | createArena a => simpa [step] using h
  | callArenaOrOwned actual nullable =>
      cases actual with
      | null => simpa [step, resolveArenaActual] using h
      | nonnull a =>
          dsimp only [step, resolveArenaActual]
          split <;> exact h
      | unknown => rfl
  | useHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | owned =>
                  cases status <;> exact h
              | borrowedFrom a =>
                  cases status with
                  | live =>
                      dsimp only []
                      split <;> exact h
                  | released => exact h
  | freeHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind <;> cases status <;> exact h
  | destroyArena a => simpa [step] using h

theorem run_preserves_refused (s : State) (es : List Event) (h : s.refused = true) :
    (run s es).refused = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_refused s e h)

theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | createArena a => simpa [step] using h
  | callArenaOrOwned actual nullable =>
      cases actual with
      | null => simpa [step, resolveArenaActual] using h
      | nonnull a =>
          dsimp only [step, resolveArenaActual]
          split
          · exact h
          · rfl
      | unknown => simpa [step, resolveArenaActual] using h
  | useHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | owned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | borrowedFrom a =>
                  cases status with
                  | live =>
                      dsimp only []
                      split
                      · exact h
                      · rfl
                  | released => rfl
  | freeHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind status =>
              cases kind with
              | owned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | borrowedFrom _ => cases status <;> rfl
  | destroyArena a => simpa [step] using h

theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_violated s e h)

theorem refused_never_safe (s : State) (h : s.refused = true) :
    exitVerdict s ≠ .safe := by
  unfold exitVerdict
  cases s.violated <;> simp [h]

theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    exitVerdict s = .unsafe_ := by
  simp [exitVerdict, h]

/-! ## Null arm (`arena == null`): fresh heap-owned obligation -/

theorem null_arm_mints_live_owned (s : State) (nullable : Bool) :
    hasLiveOwned (step s (.callArenaOrOwned .null nullable)) = true := by
  simp [step, resolveArenaActual, hasLiveOwned]

theorem null_arm_exit_without_free_is_refused (s : State) (nullable : Bool) :
    exitVerdict (step s (.callArenaOrOwned .null nullable)) ≠ .safe := by
  have hown := null_arm_mints_live_owned s nullable
  unfold exitVerdict
  cases (step s (.callArenaOrOwned .null nullable)).violated <;>
    cases (step s (.callArenaOrOwned .null nullable)).refused <;>
    simp [hown]

theorem null_arm_leak_from_empty_is_unsafe (nullable : Bool) :
    exitVerdict (run emptyState [.callArenaOrOwned .null nullable]) = .unsafe_ := by
  cases nullable <;> rfl

theorem null_arm_freed_before_exit_is_safe (nullable : Bool) :
    exitVerdict (run emptyState [.callArenaOrOwned .null nullable, .useHandle 0, .freeHandle 0]) =
      .safe := by
  cases nullable <;> rfl

theorem null_arm_double_free_is_unsafe (nullable : Bool) :
    exitVerdict (run emptyState [.callArenaOrOwned .null nullable, .freeHandle 0, .freeHandle 0]) =
      .unsafe_ := by
  cases nullable <;> rfl

theorem null_arm_use_after_free_is_unsafe (nullable : Bool) :
    exitVerdict (run emptyState [.callArenaOrOwned .null nullable, .freeHandle 0, .useHandle 0]) =
      .unsafe_ := by
  cases nullable <;> rfl

/-! ## Non-null arm (`arena == nonnull a`): region-borrowed handle -/

theorem nonnull_arm_mints_no_owned_obligation (s : State) (a : Addr) (nullable : Bool)
    (hlive : isLiveArena s a = true) (hno : hasLiveOwned s = false) :
    hasLiveOwned (step s (.callArenaOrOwned (.nonnull a) nullable)) = false := by
  simp [step, resolveArenaActual, hlive, hasLiveOwned] at hno ⊢
  exact hno

theorem nonnull_arm_exit_without_free_is_safe (a : Addr) (nullable : Bool) :
    exitVerdict (run emptyState
      [.createArena a, .callArenaOrOwned (.nonnull a) nullable, .useHandle 0, .destroyArena a]) =
      .safe := by
  cases nullable <;> simp [run, emptyState, step, resolveArenaActual, isLiveArena, findHandle,
    exitVerdict, hasLiveOwned]

theorem nonnull_arm_free_is_violated (s : State) (a : Addr) (nullable : Bool)
    (hlive : isLiveArena s a = true) :
    (step (step s (.callArenaOrOwned (.nonnull a) nullable)) (.freeHandle s.nextId)).violated =
      true := by
  simp [step, resolveArenaActual, hlive, findHandle]

theorem nonnull_arm_free_is_refused (s : State) (a : Addr) (nullable : Bool)
    (hlive : isLiveArena s a = true) (es : List Event) :
    exitVerdict (run (step (step s (.callArenaOrOwned (.nonnull a) nullable)) (.freeHandle s.nextId)) es) =
      .unsafe_ :=
  violated_is_unsafe _ (run_preserves_violated _ es (nonnull_arm_free_is_violated s a nullable hlive))

theorem nonnull_arm_use_after_arena_destroy_is_violated (s : State) (a : Addr) (nullable : Bool)
    (hlive : isLiveArena s a = true) :
    (step (step (step s (.callArenaOrOwned (.nonnull a) nullable)) (.destroyArena a))
      (.useHandle s.nextId)).violated = true := by
  have h1 : step s (.callArenaOrOwned (.nonnull a) nullable) =
      { s with
        nextId := s.nextId + 1
        handles := { id := s.nextId, kind := .borrowedFrom a, status := .live } :: s.handles } := by
    simp [step, resolveArenaActual, hlive]
  rw [h1]
  simp [step, findHandle, isLiveArena]

theorem nonnull_arm_use_after_arena_destroy_is_refused (s : State) (a : Addr) (nullable : Bool)
    (hlive : isLiveArena s a = true) (es : List Event) :
    exitVerdict (run
      (step (step (step s (.callArenaOrOwned (.nonnull a) nullable)) (.destroyArena a))
        (.useHandle s.nextId)) es) = .unsafe_ :=
  violated_is_unsafe _
    (run_preserves_violated _ es (nonnull_arm_use_after_arena_destroy_is_violated s a nullable hlive))

theorem nonnull_arm_dead_arena_is_refused (s : State) (a : Addr) (nullable : Bool)
    (hdead : isLiveArena s a = false) :
    exitVerdict (step s (.callArenaOrOwned (.nonnull a) nullable)) = .unsafe_ := by
  simp [step, resolveArenaActual, hdead, exitVerdict]

/-! ## Unknown arm (`arena == unknown`): fail-closed refusal -/

theorem unknown_arm_sets_refused (s : State) (nullable : Bool) :
    (step s (.callArenaOrOwned .unknown nullable)).refused = true := rfl

theorem unknown_arm_preserves_live_owned (s : State) (nullable : Bool) :
    hasLiveOwned (step s (.callArenaOrOwned .unknown nullable)) = hasLiveOwned s := rfl

theorem unknown_arm_never_safe (s : State) (nullable : Bool) (es : List Event) :
    exitVerdict (run (step s (.callArenaOrOwned .unknown nullable)) es) ≠ .safe :=
  refused_never_safe _ (run_preserves_refused _ es rfl)

theorem unknown_arm_from_empty_is_unknown (nullable : Bool) :
    exitVerdict (run emptyState [.callArenaOrOwned .unknown nullable]) = .unknown := by
  cases nullable <;> rfl

/-! ## Shared decision vectors (pinned with `crates/qcore-contract/src/arena_conditional.rs`) -/

def decisionVectors : List (ArenaActual × Bool × ReturnCustody) :=
  [ (.null, true, .heapOwned true)
  , (.null, false, .heapOwned false)
  , (.nonnull 1, true, .borrowedFrom 1 true)
  , (.nonnull 1, false, .borrowedFrom 1 false)
  , (.unknown, true, .refuseUnknown)
  , (.unknown, false, .refuseUnknown)
  ]

theorem decision_vectors_hold :
    decisionVectors.all (fun (actual, nullable, expected) =>
      resolveArenaActual actual nullable == expected) = true := by
  decide

end QCore.ArenaConditionalReturn
