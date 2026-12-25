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
# Intrusive Refcount Acquire (Unblock Card U4, contract spec §C04.17.2)

Formalizes the intrusive reference-count state machine for
`ensures normal resource_reference_acquired(p);` paired with
`resource_reference_dropped(p)` and `resource_return_kind(reference)`.

## The model

* `RefState` tracks the caller-held reference count (`count : Nat`) and a
  sticky `RefStatus` (`active`, `underflow`, `invalidAcquire`, `unknown`).
* `step` transitions a handle on `RefOp`:
  * `.acquire`: needs a live handle (`count >= 1`) and increments `count` by 1
    (`n ↦ n + 1`). Calling `.acquire` on `count == 0` transitions to
    `.invalidAcquire` (`Unsafe`).
  * `.drop`: decrements a live handle (`n + 1 ↦ n`). The drop is a final
    release iff the post-drop count is `0` (pre-drop `count == 1`). Calling
    `.drop` on `count == 0` transitions to `.underflow` (`Unsafe`).
  * `.unknownOp`: fail-closed transition to `.unknown` (`Unknown`).
  * Any non-active status is sticky across subsequent steps.
* `exitOutcome` / `exitVerdict`:
  * `.active` with `count == 0` → `.safe` (`Verdict.safe`).
  * `.active` with `count > 0` → `.leak count` (`Verdict.unsafe`, refused).
  * `.underflow` → `.doubleDrop` (`Verdict.unsafe`).
  * `.invalidAcquire` → `.acquireAfterRelease` (`Verdict.unsafe`).
  * `.unknown` → `.unknown` (`Verdict.unknown`).

## Theorems

* `acquire_requires_live_handle`, `acquire_on_live_increments_count`,
  `acquire_on_zero_refused`
* `drop_decrements_live`, `final_release_iff_zero`, `drop_on_zero_is_unsafe`
* `acquire_then_two_drops_is_safe`, `acquire_then_one_drop_leaks`
* `positive_count_at_exit_refused`, `safe_exit_implies_zero_active`
* `non_active_status_is_sticky`, `replay_preserves_non_active`,
  `unknown_op_is_fail_closed`
* `balanced_acquires_and_drops_safe`
* `decision_vectors_hold` (shared with `crates/qcore-contract/src/refcount_acquire.rs`)
-/

namespace QCore.IntrusiveRefcountAcquire

inductive Verdict where
  | Safe
  | Unsafe
  | Unknown
  deriving DecidableEq, Repr

inductive RefStatus where
  | active
  | underflow
  | invalidAcquire
  | unknown
  deriving DecidableEq, Repr

structure RefState where
  count : Nat
  status : RefStatus
  deriving DecidableEq, Repr

/-- A freshly acquired reference-counted handle starts live with count 1. -/
def RefState.initial : RefState :=
  { count := 1, status := .active }

inductive RefOp where
  | acquire
  | drop
  | unknownOp
  deriving DecidableEq, Repr

inductive ExitOutcome where
  | safe
  | leak (remaining : Nat)
  | doubleDrop
  | acquireAfterRelease
  | unknown
  deriving DecidableEq, Repr

/-- Single state-machine transition. Non-active states are sticky. -/
def step (s : RefState) (op : RefOp) : RefState :=
  match s.status with
  | .active =>
      match op with
      | .acquire =>
          match s.count with
          | 0 => { count := 0, status := .invalidAcquire }
          | n + 1 => { count := n + 2, status := .active }
      | .drop =>
          match s.count with
          | 0 => { count := 0, status := .underflow }
          | n + 1 => { count := n, status := .active }
      | .unknownOp =>
          { count := s.count, status := .unknown }
  | _ => s

/-- Replay a sequence of operations from an initial state. -/
def replay (s : RefState) (ops : List RefOp) : RefState :=
  ops.foldl step s

/-- True iff `op` is a valid drop that discharges the final reference (`1 ↦ 0`). -/
def isFinalRelease (s : RefState) (op : RefOp) : Bool :=
  match s.status, op, s.count with
  | .active, .drop, 1 => true
  | _, _, _ => false

/-- Detailed exit classification for a handle at function exit. -/
def exitOutcome (s : RefState) : ExitOutcome :=
  match s.status with
  | .active =>
      if s.count == 0 then .safe else .leak s.count
  | .underflow => .doubleDrop
  | .invalidAcquire => .acquireAfterRelease
  | .unknown => .unknown

/-- Fail-closed verdict at function exit. -/
def exitVerdict (s : RefState) : Verdict :=
  match exitOutcome s with
  | .safe => .Safe
  | .leak _ => .Unsafe
  | .doubleDrop => .Unsafe
  | .acquireAfterRelease => .Unsafe
  | .unknown => .Unknown

/-! ## Core transition theorems -/

/-- `acquire` succeeds (stays `.active`) only on a live handle (`count >= 1`),
and increments the caller-held reference count by 1. -/
theorem acquire_requires_live_handle (s : RefState)
    (h : (step s .acquire).status = .active) :
    s.status = .active ∧ s.count ≥ 1 ∧ (step s .acquire).count = s.count + 1 := by
  cases s with
  | mk c st =>
      cases st with
      | active =>
          cases c with
          | zero => simp [step] at h
          | succ n =>
              simp [step]
      | underflow => simp [step] at h
      | invalidAcquire => simp [step] at h
      | unknown => simp [step] at h

/-- On any live handle (`n >= 1`), `acquire` increments the count by 1 and stays active. -/
theorem acquire_on_live_increments_count (n : Nat) (hn : n ≥ 1) :
    step { count := n, status := .active } .acquire =
      { count := n + 1, status := .active } := by
  cases n with
  | zero => contradiction
  | succ k => rfl

/-- `acquire` on a released handle (`count == 0`) is refused as `Unsafe`. -/
theorem acquire_on_zero_refused :
    step { count := 0, status := .active } .acquire =
        { count := 0, status := .invalidAcquire } ∧
      exitOutcome (step { count := 0, status := .active } .acquire) = .acquireAfterRelease ∧
      exitVerdict (step { count := 0, status := .active } .acquire) = .Unsafe :=
  ⟨rfl, rfl, rfl⟩

/-- `drop` on a live handle (`n + 1`) decrements the count to `n`. -/
theorem drop_decrements_live (n : Nat) :
    step { count := n + 1, status := .active } .drop =
      { count := n, status := .active } :=
  rfl

/-- A drop of a live handle (`n + 1 ↦ n`) is a final release iff `n = 0`. -/
theorem final_release_iff_zero (n : Nat) :
    (isFinalRelease { count := n + 1, status := .active } .drop = true ↔ n = 0) ∧
      ((step { count := n + 1, status := .active } .drop).count = 0 ↔ n = 0) := by
  constructor
  · cases n with
    | zero => simp [isFinalRelease]
    | succ k => simp [isFinalRelease]
  · simp [step]

/-- `drop` on `count == 0` is refused as `Unsafe` (use-after-release / underflow). -/
theorem drop_on_zero_is_unsafe :
    step { count := 0, status := .active } .drop =
        { count := 0, status := .underflow } ∧
      exitOutcome (step { count := 0, status := .active } .drop) = .doubleDrop ∧
      exitVerdict (step { count := 0, status := .active } .drop) = .Unsafe :=
  ⟨rfl, rfl, rfl⟩

/-! ## Canonical trace theorems -/

/-- Starting from a live handle (`count = 1`), `acquire` followed by two `drop`s
discharges cleanly to `0` (`Safe`). -/
theorem acquire_then_two_drops_is_safe :
    replay RefState.initial [.acquire, .drop, .drop] =
        { count := 0, status := .active } ∧
      exitOutcome (replay RefState.initial [.acquire, .drop, .drop]) = .safe ∧
      exitVerdict (replay RefState.initial [.acquire, .drop, .drop]) = .Safe :=
  ⟨rfl, rfl, rfl⟩

/-- Starting from a live handle (`count = 1`), `acquire` followed by one `drop`
leaves `count == 1`, so the leaked reference is refused at exit. -/
theorem acquire_then_one_drop_leaks :
    replay RefState.initial [.acquire, .drop] =
        { count := 1, status := .active } ∧
      exitOutcome (replay RefState.initial [.acquire, .drop]) = .leak 1 ∧
      exitVerdict (replay RefState.initial [.acquire, .drop]) = .Unsafe :=
  ⟨rfl, rfl, rfl⟩

/-- Starting from a live handle (`count = 1`), `acquire` followed by three `drop`s
underflows on the third drop and is refused as `Unsafe`. -/
theorem acquire_then_three_drops_underflows :
    replay RefState.initial [.acquire, .drop, .drop, .drop] =
        { count := 0, status := .underflow } ∧
      exitOutcome (replay RefState.initial [.acquire, .drop, .drop, .drop]) = .doubleDrop ∧
      exitVerdict (replay RefState.initial [.acquire, .drop, .drop, .drop]) = .Unsafe :=
  ⟨rfl, rfl, rfl⟩

/-! ## Exit soundness and stickiness -/

/-- Any positive remaining count (`n >= 1`) at exit is a leak and is never `Safe`. -/
theorem positive_count_at_exit_refused (n : Nat) (hn : n ≥ 1) :
    exitOutcome { count := n, status := .active } = .leak n ∧
      exitVerdict { count := n, status := .active } = .Unsafe := by
  cases n with
  | zero => contradiction
  | succ k => simp [exitOutcome, exitVerdict]

/-- `Safe` exit holds only when the handle is `.active` with `count = 0`. -/
theorem safe_exit_implies_zero_active (s : RefState) (h : exitVerdict s = .Safe) :
    s = { count := 0, status := .active } := by
  cases s with
  | mk c st =>
      cases st with
      | active =>
          cases c with
          | zero => rfl
          | succ k => simp [exitVerdict, exitOutcome] at h
      | underflow => simp [exitVerdict, exitOutcome] at h
      | invalidAcquire => simp [exitVerdict, exitOutcome] at h
      | unknown => simp [exitVerdict, exitOutcome] at h

/-- Any non-active status is sticky across single steps. -/
theorem non_active_status_is_sticky (s : RefState) (h : s.status ≠ .active) (op : RefOp) :
    step s op = s := by
  cases s with
  | mk c st =>
      cases st with
      | active => exact absurd rfl h
      | underflow => rfl
      | invalidAcquire => rfl
      | unknown => rfl

/-- Any non-active status is sticky across arbitrary operation traces. -/
theorem replay_preserves_non_active (s : RefState) (h : s.status ≠ .active)
    (ops : List RefOp) :
    replay s ops = s := by
  induction ops with
  | nil => rfl
  | cons op rest ih =>
      simp only [replay, List.foldl_cons]
      rw [non_active_status_is_sticky s h op]
      exact ih

/-- An unknown operation is strictly fail-closed and can never yield `Safe`. -/
theorem unknown_op_is_fail_closed (s : RefState) (ops : List RefOp) :
    exitVerdict (replay (step s .unknownOp) ops) ≠ .Safe := by
  have hstatus : (step s .unknownOp).status ≠ .active := by
    cases s with
    | mk c st =>
        cases st <;> simp [step]
  rw [replay_preserves_non_active (step s .unknownOp) hstatus ops]
  intro hsafe
  have hzero := safe_exit_implies_zero_active (step s .unknownOp) hsafe
  have : (step s .unknownOp).status = .active := by rw [hzero]
  exact hstatus this

/-! ## General balanced acquire/drop theorem -/

private theorem replay_acquires (n k : Nat) :
    replay { count := n + 1, status := .active } (List.replicate k .acquire) =
      { count := n + 1 + k, status := .active } := by
  induction k generalizing n with
  | zero => simp [replay]
  | succ m ih =>
      simp only [List.replicate_succ, replay, List.foldl_cons]
      have hstep : step { count := n + 1, status := .active } .acquire =
          { count := (n + 1) + 1, status := .active } := rfl
      rw [hstep]
      have hrec := ih (n + 1)
      simp only [replay] at hrec
      rw [hrec]
      congr 1
      rw [Nat.add_assoc, Nat.add_comm 1 m, ← Nat.add_assoc]

private theorem replay_drops (k : Nat) :
    replay { count := k, status := .active } (List.replicate k .drop) =
      { count := 0, status := .active } := by
  induction k with
  | zero => simp [replay]
  | succ m ih =>
      simp only [List.replicate_succ, replay, List.foldl_cons]
      have hstep : step { count := m + 1, status := .active } .drop =
          { count := m, status := .active } := rfl
      rw [hstep]
      exact ih

private theorem replay_append (s : RefState) (a b : List RefOp) :
    replay s (a ++ b) = replay (replay s a) b := by
  simp [replay, List.foldl_append]

/-- Generalized balance soundness: starting from a live handle (`count = 1`),
`k` acquires followed by `k + 1` drops always discharges cleanly to `0` (`Safe`). -/
theorem balanced_acquires_and_drops_safe (k : Nat) :
    replay RefState.initial (List.replicate k .acquire ++ List.replicate (k + 1) .drop) =
        { count := 0, status := .active } ∧
      exitVerdict (replay RefState.initial
        (List.replicate k .acquire ++ List.replicate (k + 1) .drop)) = .Safe := by
  have hrep :
      replay RefState.initial (List.replicate k .acquire ++ List.replicate (k + 1) .drop) =
        { count := 0, status := .active } := by
    rw [replay_append]
    have h1 := replay_acquires 0 k
    simp only [Nat.zero_add] at h1
    change replay (replay { count := 1, status := .active } (List.replicate k .acquire))
      (List.replicate (k + 1) .drop) = { count := 0, status := .active }
    rw [h1]
    have hcomm : 1 + k = k + 1 := Nat.add_comm 1 k
    rw [hcomm]
    exact replay_drops (k + 1)
  exact ⟨hrep, by rw [hrep]; rfl⟩

/-! ## Shared decision vectors (mirrored in `crates/qcore-contract/src/refcount_acquire.rs`) -/

structure DecisionVector where
  initialCount : Nat
  ops : List RefOp
  expectedCount : Nat
  expectedOutcome : ExitOutcome
  expectedVerdict : Verdict
  deriving DecidableEq, Repr

def decisionVectors : List DecisionVector :=
  [ { initialCount := 1, ops := [.drop], expectedCount := 0,
      expectedOutcome := .safe, expectedVerdict := .Safe }
  , { initialCount := 1, ops := [.acquire, .drop, .drop], expectedCount := 0,
      expectedOutcome := .safe, expectedVerdict := .Safe }
  , { initialCount := 1, ops := [.acquire, .acquire, .drop, .drop, .drop], expectedCount := 0,
      expectedOutcome := .safe, expectedVerdict := .Safe }
  , { initialCount := 1, ops := [.acquire, .drop], expectedCount := 1,
      expectedOutcome := .leak 1, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.acquire], expectedCount := 2,
      expectedOutcome := .leak 2, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [], expectedCount := 1,
      expectedOutcome := .leak 1, expectedVerdict := .Unsafe }
  , { initialCount := 0, ops := [.drop], expectedCount := 0,
      expectedOutcome := .doubleDrop, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.drop, .drop], expectedCount := 0,
      expectedOutcome := .doubleDrop, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.acquire, .drop, .drop, .drop], expectedCount := 0,
      expectedOutcome := .doubleDrop, expectedVerdict := .Unsafe }
  , { initialCount := 0, ops := [.acquire], expectedCount := 0,
      expectedOutcome := .acquireAfterRelease, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.drop, .acquire], expectedCount := 0,
      expectedOutcome := .acquireAfterRelease, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.drop, .acquire, .drop], expectedCount := 0,
      expectedOutcome := .acquireAfterRelease, expectedVerdict := .Unsafe }
  , { initialCount := 1, ops := [.unknownOp, .drop], expectedCount := 1,
      expectedOutcome := .unknown, expectedVerdict := .Unknown }
  , { initialCount := 1, ops := [.acquire, .unknownOp, .drop, .drop], expectedCount := 2,
      expectedOutcome := .unknown, expectedVerdict := .Unknown }
  ]

def vectorHolds (v : DecisionVector) : Bool :=
  let final := replay { count := v.initialCount, status := .active } v.ops
  final.count == v.expectedCount &&
    exitOutcome final == v.expectedOutcome &&
    exitVerdict final == v.expectedVerdict

theorem decision_vectors_hold : decisionVectors.all vectorHolds = true := by
  decide

end QCore.IntrusiveRefcountAcquire
