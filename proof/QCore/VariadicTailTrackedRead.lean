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

import QCore.VariadicTailActuals

/-!
# Tracked identity reads in declared variadic tails (card W44-TAIL-NAME-ACTUALS)

Models the custody and liveness semantics of passing a plain-name tracked
pointer actual in a variadic tail position (such as `printf("%s", buf)`,
`fprintf(stderr, "%s", buf)`, `snprintf(out, n, "%s", buf)`, or
`mk_print(level, "%s", buf)`, including Monkey's `cb_debug_chunk_complete`).

In the gateway (`variadic_tail.rs` T8, `variadic_tail_actuals.rs` rule 12g,
`legacy_variadics.rs`, and `legacy_transfer.rs`):

* A callee declaring `resource_variadic_borrowed_tail()` lowers a plain-name
  tracked pointer actual in a trailing position as a `Borrowed` read
  (`VariadicTailActuals.Reading.borrowed`).
* A `live` tracked identity is admitted without releasing, consuming, or
  escaping ownership: if the caller subsequently releases it before exit, the
  exit discharges (`safe`); if the caller omits the release, the exit still
  reports a leak (`leak`, never suppressed).
* A `released` tracked identity is never admitted: a non-heap resource
  (`Stream`, `Descriptor`, etc.) accuses `UseAfterClose` (`Unsafe`,
  `legacy_transfer.rs:10495`), and a heap resource is refused as a released
  borrow (`UnknownAlias`, `ALIAS-LOCALS-BORROW-LIVENESS`).
* An `unknown` / unmodeled state refuses fail-closed (`Unknown`).
* A callee with no declared tail or only `resource_variadic_data_tail()`
  refuses a tracked identity fail-closed (`Unknown`), preserving
  `QCore.VariadicTailActuals.the_data_tail_is_never_widened`.
-/

namespace QCore.VariadicTailTrackedRead

open QCore.VariadicTailActuals

/-- The variadic tail declaration in force on the callee. -/
inductive TailContract where
  /-- Uncontracted callee or contracted callee with no variadic tail clause. -/
  | none
  /-- `resource_variadic_data_tail()`: data-only tail, refuses tracked identities. -/
  | dataOnly
  /-- `resource_variadic_borrowed_tail()`: trailing actuals are `Borrowed` reads. -/
  | borrowedTail
  deriving DecidableEq, Repr

/-- Resource kind of the tracked identity passed in the tail. -/
inductive ResourceKind where
  | heap
  | nonHeap
  deriving DecidableEq, Repr

/-- Abstract liveness state of the tracked identity entering the call. -/
inductive TrackedState where
  | live
  | released
  | unknown
  deriving DecidableEq, Repr

/-- Outcome of checking one tracked-identity actual at a variadic tail position. -/
inductive TailReadOutcome where
  /-- Admitted as a `Borrowed` read; returns the post-call tracked state. -/
  | admitted (post : TrackedState)
  /-- Accused `UseAfterClose` (`Unsafe`) for a released non-heap resource. -/
  | unsafeUseAfterClose
  /-- Refused (`Unknown`) for a released heap borrow (`UnknownAlias`). -/
  | refusedReleasedBorrow
  /-- Refused fail-closed (`Unknown`): no borrowed tail or unknown state. -/
  | refusedFailClosed
  deriving DecidableEq, Repr

/-- Function-exit custody verdict after optional post-call release. -/
inductive ExitVerdict where
  | safe
  | leak
  | unsafeUseAfterClose
  | unknown
  deriving DecidableEq, Repr

/-- Evaluate a plain-name tracked pointer actual at a variadic tail position. -/
def evalTailTrackedRead
    (tail : TailContract) (kind : ResourceKind) (pre : TrackedState) : TailReadOutcome :=
  match tail with
  | .none | .dataOnly => .refusedFailClosed
  | .borrowedTail =>
    match pre with
    | .live => .admitted .live
    | .released =>
      match kind with
      | .nonHeap => .unsafeUseAfterClose
      | .heap => .refusedReleasedBorrow
    | .unknown => .refusedFailClosed

/-- Evaluate the function exit given whether a valid release occurs after the
tail call. -/
def exitVerdictAfterTailRead
    (tail : TailContract) (kind : ResourceKind) (pre : TrackedState)
    (releasedAfter : Bool) : ExitVerdict :=
  match evalTailTrackedRead tail kind pre with
  | .admitted post =>
    match post, releasedAfter with
    | .live, true => .safe
    | .live, false => .leak
    | .released, _ => .unknown
    | .unknown, _ => .unknown
  | .unsafeUseAfterClose => .unsafeUseAfterClose
  | .refusedReleasedBorrow => .unknown
  | .refusedFailClosed => .unknown

/-! ## Ownership preservation and leak soundness -/

/-- A live tracked identity in a declared borrowed tail is admitted and
preserves `live` ownership unchanged (no release, no escape). -/
theorem live_borrowed_tail_read_preserves_live (kind : ResourceKind) :
    evalTailTrackedRead .borrowedTail kind .live = .admitted .live := by
  rfl

/-- Reading a live tracked identity in a variadic tail without freeing it
afterwards still reports `leak` (no leak suppression). -/
theorem live_borrowed_tail_read_does_not_suppress_leak (kind : ResourceKind) :
    exitVerdictAfterTailRead .borrowedTail kind .live false = .leak := by
  rfl

/-- Reading a live tracked identity in a variadic tail and then releasing it
discharges custody (`safe`). -/
theorem live_borrowed_tail_read_then_release_discharges (kind : ResourceKind) :
    exitVerdictAfterTailRead .borrowedTail kind .live true = .safe := by
  rfl

/-! ## Liveness checking and fail-closed refusals -/

/-- Passing a released non-heap resource (`Stream`, `Descriptor`) in a
declared borrowed tail accuses `UseAfterClose`. -/
theorem released_nonheap_borrowed_tail_accuses_use_after_close :
    evalTailTrackedRead .borrowedTail .nonHeap .released = .unsafeUseAfterClose := by
  rfl

/-- Passing a released heap allocation in a declared borrowed tail is refused
(never admitted as `Safe`). -/
theorem released_heap_borrowed_tail_is_refused :
    evalTailTrackedRead .borrowedTail .heap .released = .refusedReleasedBorrow := by
  rfl

/-- A released tracked identity is never admitted under any tail contract or
resource kind, and never yields a `safe` exit verdict. -/
theorem released_identity_never_admitted
    (tail : TailContract) (kind : ResourceKind) (post : TrackedState) :
    evalTailTrackedRead tail kind .released ≠ .admitted post := by
  cases tail <;> cases kind <;> simp [evalTailTrackedRead]

theorem released_identity_never_safe
    (tail : TailContract) (kind : ResourceKind) (releasedAfter : Bool) :
    exitVerdictAfterTailRead tail kind .released releasedAfter ≠ .safe := by
  cases tail <;> cases kind <;> simp [exitVerdictAfterTailRead, evalTailTrackedRead]

/-- A callee without `resource_variadic_borrowed_tail()` (either uncontracted /
no tail or `resource_variadic_data_tail()` only) refuses any tracked identity
fail-closed. -/
theorem non_borrowed_tail_refuses_fail_closed
    (tail : TailContract) (h : tail ≠ .borrowedTail)
    (kind : ResourceKind) (pre : TrackedState) :
    evalTailTrackedRead tail kind pre = .refusedFailClosed := by
  cases tail with
  | none => rfl
  | dataOnly => rfl
  | borrowedTail => exact absurd rfl h

/-- An unknown/unmodeled tracked state always refuses fail-closed. -/
theorem unknown_state_always_refuses_fail_closed
    (tail : TailContract) (kind : ResourceKind) :
    evalTailTrackedRead tail kind .unknown = .refusedFailClosed := by
  cases tail <;> rfl

/-- Only a `live` identity under `.borrowedTail` can ever be admitted. -/
theorem admitted_only_when_borrowed_tail_and_live
    (tail : TailContract) (kind : ResourceKind) (pre post : TrackedState)
    (h : evalTailTrackedRead tail kind pre = .admitted post) :
    tail = .borrowedTail ∧ pre = .live ∧ post = .live := by
  cases tail <;> cases pre <;> cases kind <;> simp_all [evalTailTrackedRead]

/-! ## Bridge to `QCore.VariadicTailActuals` -/

/-- A carrying, answered pointer name is refused under a data-only tail and
read as `borrowed n` under a borrowed tail. -/
theorem pointer_name_tail_reading_bridge
    (f : Facts) (n : Nat)
    (hCarries : f.carries n false = true)
    (hAnswered : f.answered n = true) :
    QCore.VariadicTailActuals.read f false (.name n false) = .refused .identityUnderDataTail ∧
    QCore.VariadicTailActuals.read f true (.name n false) = .borrowed n := by
  simp [QCore.VariadicTailActuals.read, classify, hCarries, hAnswered]

/-! ## Non-vacuity witnesses (`cb_debug_chunk_complete` shape) -/

theorem witness_cb_debug_chunk_complete_safe :
    exitVerdictAfterTailRead .borrowedTail .heap .live true = .safe := by
  decide

theorem witness_tail_read_without_free_leaks :
    exitVerdictAfterTailRead .borrowedTail .heap .live false = .leak := by
  decide

theorem witness_released_stream_use_after_close :
    exitVerdictAfterTailRead .borrowedTail .nonHeap .released false = .unsafeUseAfterClose := by
  decide

theorem witness_uncontracted_and_data_only_refuse :
    exitVerdictAfterTailRead .none .heap .live true = .unknown ∧
    exitVerdictAfterTailRead .dataOnly .heap .live true = .unknown := by
  decide

end QCore.VariadicTailTrackedRead
