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

/-! Frame-interior custody for stack-allocated containers owning an interior
heap member (e.g. `msgpack_sbuffer mp_sbuf` owning `mp_sbuf.data` via
`resource_interior_limited_owned` / `resource_interior_limited_released`).

Models the abstract custody state of one frame container's interior pointer
member across initialization, zero-or-more reallocating writes (such as
callbacks invoked from `msgpack_pack_object`), explicit release
(`msgpack_sbuffer_destroy`), and move-out into an out-parameter slot
(`*out_buf = mp_sbuf.data`). -/
namespace QCore.FrameInteriorCustody

/-- Abstract custody state of a frame-allocated container's interior owned member. -/
inductive InteriorState where
  /-- Initialized to NULL or already released; holds no live allocation. -/
  | inactive
  /-- Possibly holds a live heap allocation (nullable owned interior buffer). -/
  | live
  /-- Interior buffer ownership has been moved out to a caller out-slot or local. -/
  | movedOut
  /-- Double-free, write-after-move, or move-after-move fault. -/
  | fault
  deriving DecidableEq, Repr

/-- Container initializer (`msgpack_sbuffer_init`): interior pointer starts NULL. -/
def interiorInit : InteriorState := .inactive

/-- Reallocating interior write (`resource_interior_limited_owned`, e.g. `msgpack_sbuffer_write`).
Replaces the single interior slot in place without leaking; forbidden after move-out. -/
def interiorWrite : InteriorState → InteriorState
  | .inactive => .live
  | .live => .live
  | .movedOut => .fault
  | .fault => .fault

/-- Zero or more interior writes (models loop / recursive callback invocations). -/
def repeatWrite : Nat → InteriorState → InteriorState
  | 0, s => s
  | n + 1, s => repeatWrite n (interiorWrite s)

/-- Container destructor (`resource_interior_limited_released`, e.g. `msgpack_sbuffer_destroy`).
Frees the interior buffer; forbidden after move-out (would double-free). -/
def interiorRelease : InteriorState → InteriorState
  | .inactive => .inactive
  | .live => .inactive
  | .movedOut => .fault
  | .fault => .fault

/-- Move-out transfer (`*out_buf = c.member`): transfers nullable owned custody
out of the frame container; forbidden after an earlier move-out. -/
def interiorMoveOut : InteriorState → InteriorState
  | .inactive => .movedOut
  | .live => .movedOut
  | .movedOut => .fault
  | .fault => .fault

/-- Exit obligation: `inactive` and `movedOut` carry no unreleased frame obligation;
`live` is a leak and `fault` is a violation. -/
def exitSafe : InteriorState → Bool
  | .inactive => true
  | .movedOut => true
  | .live => false
  | .fault => false

/-- Conservative CFG join on frame-interior custody states:
- `fault` absorbs everything.
- `live` beats `inactive` and `movedOut` (a possible leak on either branch stays live).
- `movedOut` beats `inactive` (a subsequent release or write would fault on the moved-out branch). -/
def join : InteriorState → InteriorState → InteriorState
  | .fault, _ => .fault
  | _, .fault => .fault
  | .live, _ => .live
  | _, .live => .live
  | .movedOut, _ => .movedOut
  | _, .movedOut => .movedOut
  | .inactive, .inactive => .inactive

/-- Reallocating interior writes are idempotent on abstract state. -/
theorem write_idempotent (s : InteriorState) :
    interiorWrite (interiorWrite s) = interiorWrite s := by
  cases s <;> rfl

/-- Zero or more interior writes preserve `{inactive, live}` without faulting or leaking. -/
theorem write_repeat_sound (n : Nat) (s : InteriorState)
    (hs : s = .inactive ∨ s = .live) :
    repeatWrite n s = .inactive ∨ repeatWrite n s = .live := by
  induction n generalizing s with
  | zero => exact hs
  | succ k ih =>
    apply ih (interiorWrite s)
    rcases hs with rfl | rfl <;> exact Or.inr rfl

/-- Leaving a live interior buffer unreleased at function exit is a leak. -/
theorem live_exit_is_leak : exitSafe .live = false := by
  decide

/-- Destroying a frame container after moving out its interior buffer is a fault. -/
theorem release_after_move_is_fault :
    interiorRelease .movedOut = .fault ∧ exitSafe .fault = false := by
  decide

/-- Writing into a frame container after moving out its interior buffer is a fault. -/
theorem write_after_move_is_fault :
    interiorWrite .movedOut = .fault ∧ exitSafe .fault = false := by
  decide

/-- Moving out a frame container's interior buffer twice is a fault. -/
theorem move_after_move_is_fault :
    interiorMoveOut .movedOut = .fault ∧ exitSafe .fault = false := by
  decide

/-- Init → write → move-out discharges the frame obligation cleanly. -/
theorem init_write_move_exit_safe :
    exitSafe (interiorMoveOut (interiorWrite interiorInit)) = true := by
  decide

/-- Init → write → destroy discharges the frame obligation cleanly. -/
theorem init_write_release_exit_safe :
    exitSafe (interiorRelease (interiorWrite interiorInit)) = true := by
  decide

/-- Join is commutative. -/
theorem join_comm (a b : InteriorState) : join a b = join b a := by
  cases a <;> cases b <;> rfl

/-- Join is idempotent. -/
theorem join_idem (a : InteriorState) : join a a = a := by
  cases a <;> rfl

/-- Join never hides an unsafe (leaking or faulted) branch. -/
theorem join_preserves_unsafe_left (a b : InteriorState) (h : exitSafe a = false) :
    exitSafe (join a b) = false := by
  cases a <;> cases b <;> simp_all [exitSafe, join]

end QCore.FrameInteriorCustody
