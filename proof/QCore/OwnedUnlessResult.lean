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
# A result owned unless its selecting argument is non-NULL (card R130-CFL-ARENA-EXT, gateway rule 111)

USER DECISION 2026-12-06: "We need to cover the contracts of CFL as much as
we can hold the information of their custody. if there's lack of capability
to handle them. we can extend the capability of custody."

`resource_return_owned_unless(p, n)` (contract spec §C04.3.7) states a
result with two arms, selected by the argument at `p`: the **heap** arm (the
argument is NULL: a fresh object the caller owns) and the **arena** arm (a
block the arena the argument designates keeps, recycled by the destructor,
dead with the arena). The gateway (`legacy_owned_unless.rs`) reads the
argument's binding at the call: definitely NULL decides the heap arm, a
tracked non-null identity decides the arena arm, anything else keeps both.

The module states the rule's verdict over an abstract summary of what one
path did with the result (`Trace`), and proves:

1. **Soundness of `Safe`**: a `Safe` verdict is correct on every arm the
   selection leaves in force (`safe_is_correct_on_every_arm`).
2. **`Unsafe` only on a decided heap arm**, and then validated on every arm
   in force (`unsafe_only_on_the_decided_heap_arm`,
   `unsafe_is_a_violation_on_every_arm`); an undecided selection is never
   `Unsafe` (`an_undecided_selection_is_never_unsafe`).
3. **The undecided join**: the undecided verdict is `Safe` only when both
   decided verdicts are (`the_undecided_join_is_safe_only_when_both_arms_are`).
4. **Release, hand-off and leak**: one release with no later use is `Safe` on
   every selection (`one_release_is_safe_on_both_arms`), and so is a hand-off
   to a parent (`a_hand_off_is_safe_on_both_arms`); a result left live is a
   leak on the decided heap arm, nothing on the decided arena arm, and a
   refusal undecided (`a_live_result_*`).
5. **The arena's end**: a use after it is never `Safe`
   (`a_use_after_the_arenas_end_is_never_safe`), and while the heap arm may
   hold, the end itself refuses (`an_undecided_arenas_end_refuses`).
6. **The heap arm is the owned reading** (`the_heap_arm_is_the_owned_reading`),
   and the rule vectors hold (`owned_unless_vectors_hold`).

## What this is not

A model of the transfer function, of the Clang reading or of the CFG: that a
path's `Trace` is what the body did with the result, and that the selecting
actual's binding at the call is the value the callee tests, are the
gateway's (trust boundary 28). That a declaration's two arms are what the C
body does is the declaration's trusted assumption (§C04.4.4).
-/

namespace QCore.OwnedUnlessResult

/-- The two arms of an owned-unless result. -/
inductive Arm where
  | heap
  | arena
  deriving DecidableEq, Repr

/-- The selecting actual's binding at the call. -/
inductive Selecting where
  /-- Definitely NULL: a null constant, a name bound to one, a refuted test. -/
  | null
  /-- A tracked non-null identity. -/
  | nonNull
  /-- Anything else: untracked, possibly NULL, unknown. -/
  | undecided
  deriving DecidableEq, Repr

/-- The arms a selection leaves in force. -/
def arms : Selecting → List Arm
  | .null => [.heap]
  | .nonNull => [.arena]
  | .undecided => [.heap, .arena]

/-- What one path did with the result, abstractly. -/
structure Trace where
  /-- How many times the result was released through the destructor. -/
  releases : Nat
  /-- Whether the result is still held, live, at the exit (neither released
  nor handed on). -/
  liveAtExit : Bool
  /-- Whether the result was used or released after its first release. -/
  usedAfterRelease : Bool
  /-- Whether the arena's identity left the body's custody while the result
  was live. -/
  arenaEndWhileLive : Bool
  /-- Whether the result was used or released after that. -/
  usedAfterArenaEnd : Bool
  deriving DecidableEq, Repr

/-- A violation on the heap arm: a double release, a use after release, or a
leak. The arena is NULL there, so its "end" is no event. -/
def heapViolation (t : Trace) : Bool :=
  decide (2 ≤ t.releases) || t.usedAfterRelease || (t.liveAtExit && t.releases == 0)

/-- A fault on the arena arm: a double release (the arena's free list), a use
after release (a recycled block), a use after the arena's end. Never a leak:
the arena keeps the block. -/
def arenaFault (t : Trace) : Bool :=
  decide (2 ≤ t.releases) || t.usedAfterRelease || t.usedAfterArenaEnd

/-- Whether the path is correct on one arm. -/
def okOn : Arm → Trace → Bool
  | .heap, t => !heapViolation t
  | .arena, t => !arenaFault t

/-- The verdicts this rule publishes: `safe`, `unknown`, and `violation`
(the gateway's `Unsafe`); the four-value order is `safe < pending < unknown
< unsafe`. -/
inductive Verdict where
  | safe
  | unknown
  | violation
  deriving DecidableEq, Repr

/-- The ordinary owned reading (`resource_return_owned`). -/
def ownedVerdict (t : Trace) : Verdict :=
  if heapViolation t then .violation else .safe

/-- Rule 111's verdict. The decided heap arm is the owned reading. The
decided arena arm accuses nothing (a fault is a refusal) and owes nothing.
Undecided, both arms must be correct, the arena's end while the result is
live refuses, and nothing is accused. -/
def verdict : Selecting → Trace → Verdict
  | .null, t => ownedVerdict t
  | .nonNull, t => if arenaFault t then .unknown else .safe
  | .undecided, t =>
      if t.arenaEndWhileLive || heapViolation t || arenaFault t then .unknown else .safe

/-! ## 1. Soundness of `Safe` -/

theorem safe_is_correct_on_every_arm (s : Selecting) (t : Trace)
    (h : verdict s t = .safe) : ∀ a ∈ arms s, okOn a t = true := by
  intro a ha
  cases s with
  | null =>
      simp [arms] at ha
      subst ha
      simp [verdict, ownedVerdict] at h
      simp [okOn, h]
  | nonNull =>
      simp [arms] at ha
      subst ha
      simp [verdict] at h
      simp [okOn, h]
  | undecided =>
      simp [verdict] at h
      obtain ⟨⟨hend, hheap⟩, harena⟩ := h
      simp [arms] at ha
      rcases ha with ha | ha <;> subst ha <;> simp [okOn, hheap, harena]

/-! ## 2. `Unsafe` only on a decided heap arm -/

theorem unsafe_only_on_the_decided_heap_arm (s : Selecting) (t : Trace)
    (h : verdict s t = .violation) : s = .null ∧ heapViolation t = true := by
  cases s with
  | null =>
      simp [verdict, ownedVerdict] at h
      exact ⟨rfl, by simpa using h⟩
  | nonNull =>
      simp [verdict] at h
      split at h <;> cases h
  | undecided =>
      simp [verdict] at h
      split at h <;> cases h

theorem unsafe_is_a_violation_on_every_arm (s : Selecting) (t : Trace)
    (h : verdict s t = .violation) : ∀ a ∈ arms s, okOn a t = false := by
  obtain ⟨hs, hv⟩ := unsafe_only_on_the_decided_heap_arm s t h
  subst hs
  intro a ha
  simp [arms] at ha
  subst ha
  simp [okOn, hv]

theorem an_undecided_selection_is_never_unsafe (t : Trace) :
    verdict .undecided t ≠ .violation := by
  intro h
  have := (unsafe_only_on_the_decided_heap_arm _ _ h).1
  cases this

theorem a_decided_arena_arm_is_never_unsafe (t : Trace) :
    verdict .nonNull t ≠ .violation := by
  intro h
  have := (unsafe_only_on_the_decided_heap_arm _ _ h).1
  cases this

/-! ## 3. The undecided join -/

/-- The selection a join of two paths' selections leaves: equal ones stay,
any disagreement keeps both arms. -/
def joinSelecting (one other : Selecting) : Selecting :=
  if one = other then one else .undecided

theorem the_join_keeps_every_arm (one other : Selecting) (a : Arm)
    (h : a ∈ arms one ∨ a ∈ arms other) : a ∈ arms (joinSelecting one other) := by
  unfold joinSelecting
  split
  · next heq => subst heq; rcases h with h | h <;> exact h
  · cases a <;> simp [arms]

theorem the_undecided_join_is_safe_only_when_both_arms_are (t : Trace)
    (h : verdict .undecided t = .safe) :
    verdict .null t = .safe ∧ verdict .nonNull t = .safe := by
  simp [verdict] at h
  obtain ⟨⟨_, hheap⟩, harena⟩ := h
  exact ⟨by simp [verdict, ownedVerdict, hheap], by simp [verdict, harena]⟩

/-! ## 4. Release, hand-off and leak -/

/-- One release, nothing after it, nothing left. -/
def releasedOnce : Trace :=
  { releases := 1, liveAtExit := false, usedAfterRelease := false,
    arenaEndWhileLive := false, usedAfterArenaEnd := false }

/-- Handed on to a parent (`eq 0` consumption): no release, nothing left. -/
def handedOn : Trace :=
  { releases := 0, liveAtExit := false, usedAfterRelease := false,
    arenaEndWhileLive := false, usedAfterArenaEnd := false }

/-- Left live at the exit. -/
def leftLive : Trace :=
  { releases := 0, liveAtExit := true, usedAfterRelease := false,
    arenaEndWhileLive := false, usedAfterArenaEnd := false }

theorem one_release_is_safe_on_both_arms (s : Selecting) : verdict s releasedOnce = .safe := by
  cases s <;> decide

theorem a_hand_off_is_safe_on_both_arms (s : Selecting) : verdict s handedOn = .safe := by
  cases s <;> decide

theorem a_live_result_is_a_leak_on_the_decided_heap_arm :
    verdict .null leftLive = .violation := by decide

theorem a_live_result_owes_nothing_on_the_decided_arena_arm :
    verdict .nonNull leftLive = .safe := by decide

theorem a_live_result_refuses_undecided : verdict .undecided leftLive = .unknown := by decide

theorem a_double_release_is_accused_only_on_the_decided_heap_arm (t : Trace)
    (h : 2 ≤ t.releases) :
    verdict .null t = .violation ∧ verdict .nonNull t = .unknown ∧
      verdict .undecided t = .unknown := by
  have hh : heapViolation t = true := by simp [heapViolation, h]
  have ha : arenaFault t = true := by simp [arenaFault, h]
  refine ⟨by simp [verdict, ownedVerdict, hh], by simp [verdict, ha], by simp [verdict, ha]⟩

/-! ## 5. The arena's end -/

theorem a_use_after_the_arenas_end_is_never_safe (s : Selecting) (t : Trace)
    (hs : s ≠ .null) (h : t.usedAfterArenaEnd = true) : verdict s t ≠ .safe := by
  have ha : arenaFault t = true := by simp [arenaFault, h]
  cases s with
  | null => exact absurd rfl hs
  | nonNull => simp [verdict, ha]
  | undecided => simp [verdict, ha]

theorem an_undecided_arenas_end_refuses (t : Trace) (h : t.arenaEndWhileLive = true) :
    verdict .undecided t = .unknown := by
  simp [verdict, h]

/-! ## 6. The heap arm, and the vectors -/

theorem the_heap_arm_is_the_owned_reading (t : Trace) : verdict .null t = ownedVerdict t := rfl

/-- The rule's vectors: the selection, the trace, the verdict. Bound to the
gateway's unit pins (`tests/unit/owned_unless.rs`), which run the same cases
through the analyzer. -/
def ownedUnlessVectors : List (Selecting × Trace × Verdict) :=
  [ (.null, releasedOnce, .safe), (.null, leftLive, .violation),
    (.null, { releasedOnce with releases := 2, usedAfterRelease := true }, .violation),
    (.undecided, releasedOnce, .safe), (.undecided, leftLive, .unknown),
    (.undecided, { releasedOnce with releases := 2, usedAfterRelease := true }, .unknown),
    (.undecided, handedOn, .safe),
    (.undecided, { releasedOnce with arenaEndWhileLive := true }, .unknown),
    (.nonNull, leftLive, .safe), (.nonNull, releasedOnce, .safe),
    (.nonNull, { leftLive with arenaEndWhileLive := true, usedAfterArenaEnd := true }, .unknown) ]

theorem owned_unless_vectors_hold :
    ownedUnlessVectors.all (fun (s, t, v) => verdict s t == v) = true := by decide

end QCore.OwnedUnlessResult
