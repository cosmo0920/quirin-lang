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

/-! Soundness model for Cycle 3's out-slot relational forwarding amendment
(`legacy_relational_forwarding.rs`, amending rule 12s(2) / 11r(6)):
when a forwarding wrapper's unwritten exit class (e.g., `ne 0`, where the slot
parameter is `Borrowed` while the `eq 0` class declares `Out`) validates
directly against its own `Borrowed` class contract (without promoting the slot
to `Out`), any direct store `*slot = v` is still refused, while passing `slot`
straight through to a forwarded callee whose matching class is also `Borrowed`
leaves the slot unwritten and discharges zero local obligations. -/
namespace QCore.OutSlotRelationalForwarding

/-- Parameter mode of a slot position in one exit class. -/
inductive SlotMode where
  | outOwned
  | borrowed
  deriving DecidableEq, Repr

/-- Action performed on a slot parameter by a restricted class body. -/
inductive SlotAction where
  /-- Direct indirect store `*slot = v`. -/
  | directStore
  /-- Forwarded call passing `slot` to a callee whose matching class is `Out`. -/
  | forwardOut
  /-- Forwarded call passing `slot` to a callee whose matching class is `Borrowed`. -/
  | forwardBorrowed
  /-- Slot not touched at all. -/
  | untouched
  deriving DecidableEq, Repr

/-- Outcome of validating `action` under `mode`:
- `outOwned` sanctions `directStore` and `forwardOut` (producing a written slot),
  and refuses `forwardBorrowed` (passing an out-slot without an `Out` effect).
- `borrowed` refuses `directStore` and `forwardOut` (unsanctioned store), and
  admits `forwardBorrowed` and `untouched` (leaving the slot unwritten). -/
def validateAction (mode : SlotMode) (action : SlotAction) : Option Bool :=
  match mode, action with
  | .outOwned, .directStore => some true
  | .outOwned, .forwardOut => some true
  | .outOwned, .untouched => some false
  | .outOwned, .forwardBorrowed => none
  | .borrowed, .directStore => none
  | .borrowed, .forwardOut => none
  | .borrowed, .forwardBorrowed => some false
  | .borrowed, .untouched => some false

/-- Direct validation of an unwritten (`borrowed`) class never admits a direct
`*slot = v` store (fail-closed). -/
theorem borrowed_class_refuses_direct_store :
    validateAction .borrowed .directStore = none := by
  rfl

/-- Direct validation of an unwritten (`borrowed`) class never admits a
forwarded `Out` write (fail-closed). -/
theorem borrowed_class_refuses_forward_out :
    validateAction .borrowed .forwardOut = none := by
  rfl

/-- Direct validation of an unwritten (`borrowed`) class admits a forwarded
`Borrowed` pass-through and proves the slot remains unwritten (`false`). -/
theorem borrowed_class_admits_forward_borrowed_unwritten :
    validateAction .borrowed .forwardBorrowed = some false := by
  rfl

/-- Any action admitted by direct validation of a `borrowed` class leaves the
slot unwritten (`written = false`). -/
theorem borrowed_class_admitted_implies_unwritten (action : SlotAction) (written : Bool)
    (h : validateAction .borrowed action = some written) :
    written = false := by
  cases action <;> simp [validateAction] at h
  · exact h
  · exact h

/-- A two-class forwarding wrapper (`eq 0 -> outOwned`, `ne 0 -> borrowed`)
that forwards to a callee with matching modes validates on both classes:
written on `eq 0`, unwritten on `ne 0`. -/
theorem forwarding_wrapper_both_classes_sound :
    validateAction .outOwned .forwardOut = some true ∧
    validateAction .borrowed .forwardBorrowed = some false := by
  decide

end QCore.OutSlotRelationalForwarding
