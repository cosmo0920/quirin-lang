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

import QCore.SlotMove

/-!
# The old object handed to the moving call (card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC, rule 12x amended)

The abstract rule implemented by `crates/qcore-c-gateway/src/slot_move_co_actual.rs`
(`decide_co_actuals`, `co_actual_call`) and its route-G hook in
`legacy_slot_move_borrow.rs`, contract specification §C04.15.

A slot move may free the object the slot designates. Its aliases die at the
call on every outcome: rule 12x refuses a read of one after the call, and this
amendment refuses one at the call, when another actual of the same call names
the slot's identity (the callee may read it after freeing it). The refusal is
`Unknown`, never an accusation.

## The theorems

* `an_aliased_call_never_moves`, `no_aliased_actual_changes_nothing`,
  `the_amendment_never_admits_more`: the amendment only turns a move into a
  refusal.
* `a_move_needs_one_unshared_identity_and_no_aliased_actual`: composed with
  rule 12x's table.
* `a_call_handing_the_callee_an_alias_is_refused`,
  `the_slot_read_at_its_own_call_is_refused`,
  `a_safe_call_hands_the_callee_no_alias`, `an_unaliased_call_is_the_move`,
  `a_safe_call_keeps_the_slot_and_its_obligation`: the replay.
* `co_actual_vectors_hold`, `co_actual_trace_vectors_hold`: the tables shared
  with Rust.

## What this is not

A model over abstract names and sites. That the gateway's co-actual names are
every identifier the call's other actuals mention, and that a name aliases the
slot when its binding targets the slot's identity, are review premises (trust
boundary 28), pinned by the shared vectors and
`crates/qcore-c-gateway/tests/slot_move_interior_borrow/in_place_realloc.rs`.
-/

namespace QCore.SlotMoveCoActual

open QCore.SlotMove

/-- `slot_move_co_actual::decide_co_actuals`. -/
def decideCoActuals : SlotOutcome → Bool → SlotOutcome
  | .move, true => .refuse
  | o, _ => o

theorem an_aliased_call_never_moves (o : SlotOutcome) : decideCoActuals o true ≠ .move := by
  cases o <;> simp [decideCoActuals]

theorem no_aliased_actual_changes_nothing (o : SlotOutcome) : decideCoActuals o false = o := by
  cases o <;> rfl

/-- The amendment never admits what rule 12x's table did not: its outcome is
the table's, or a refusal. -/
theorem the_amendment_never_admits_more (o : SlotOutcome) (a : Bool) :
    decideCoActuals o a = o ∨ decideCoActuals o a = .refuse := by
  cases o <;> cases a <;> simp [decideCoActuals]

theorem a_move_needs_one_unshared_identity_and_no_aliased_actual
    (b : SlotBinding) (n a : Bool) (h : decideCoActuals (decideSlot b n) a = .move) :
    b = .oneTracked false ∧ a = false := by
  cases a with
  | true => exact absurd h (an_aliased_call_never_moves _)
  | false =>
      rw [no_aliased_actual_changes_nothing] at h
      exact ⟨a_move_needs_one_identity_held_nowhere_else b n h, rfl⟩

/-! ## The replay -/

/-- Whether a name the call's other actuals read is bound to the slot's identity. -/
def aliased (st : State) (slot : Nat) (reads : List Nat) : Bool :=
  match lookup st.bound slot with
  | none => false
  | some s => reads.any (fun r => lookup st.bound r == some s)

/-- `slot_move_co_actual::co_actual_call`: one slot-moving call. -/
def call (st : State) (slot : Nat) (reads : List Nat) : State :=
  if aliased st slot reads then { st with refused := true } else step st (.move slot false)

/-- **A call handing the callee an alias of the slot's object is refused.** -/
theorem a_call_handing_the_callee_an_alias_is_refused (st : State) (slot s r : Nat)
    (reads : List Nat) (h : lookup st.bound slot = some s) (hr : r ∈ reads)
    (hb : lookup st.bound r = some s) : (call st slot reads).refused = true := by
  have ha : aliased st slot reads = true := by
    simp only [aliased, h]
    exact List.any_eq_true.mpr ⟨r, hr, by simp [hb]⟩
  simp [call, ha]

/-- `sm_cat(&b, b)`: the slot itself read at its own call. -/
theorem the_slot_read_at_its_own_call_is_refused (st : State) (slot s : Nat)
    (reads : List Nat) (h : lookup st.bound slot = some s) (hr : slot ∈ reads) :
    (call st slot reads).refused = true :=
  a_call_handing_the_callee_an_alias_is_refused st slot s slot reads h hr h

/-- **A call whose replay is not refused hands the callee no alias.** -/
theorem a_safe_call_hands_the_callee_no_alias (st : State) (slot s : Nat) (reads : List Nat)
    (h : lookup st.bound slot = some s) (hsafe : (call st slot reads).refused = false) :
    ∀ r ∈ reads, lookup st.bound r ≠ some s := by
  intro r hr hb
  have := a_call_handing_the_callee_an_alias_is_refused st slot s r reads h hr hb
  rw [this] at hsafe
  exact Bool.noConfusion hsafe

/-- Without an aliased actual the call is rule 12x's move. -/
theorem an_unaliased_call_is_the_move (st : State) (slot : Nat) (reads : List Nat)
    (h : aliased st slot reads = false) : call st slot reads = step st (.move slot false) := by
  simp [call, h]

/-- An admitted call keeps rule 12x's guarantee: the slot keeps its identity and
the live obligations. -/
theorem a_safe_call_keeps_the_slot_and_its_obligation (st : State) (slot s : Nat)
    (reads : List Nat) (h : lookup st.bound slot = some s) (ha : aliased st slot reads = false) :
    lookup (call st slot reads).bound slot = some s ∧ (call st slot reads).live = st.live := by
  rw [an_unaliased_call_is_the_move st slot reads ha]
  exact the_slot_keeps_its_identity_and_its_obligation st slot s h false

/-! ## Shared vectors -/

/-- `CO_ACTUAL_VECTORS` of `slot_move_co_actual.rs`, row by row. -/
def coActualVectors : List (SlotOutcome × Bool × SlotOutcome) := [
  (.move, false, .move),
  (.move, true, .refuse),
  (.nothing, false, .nothing),
  (.nothing, true, .nothing),
  (.refuse, false, .refuse),
  (.refuse, true, .refuse)
]

theorem co_actual_vectors_hold :
    coActualVectors.all (fun (o, a, r) => decideCoActuals o a == r) = true := by
  decide

/-- `CO_ACTUAL_TRACE_VECTORS`: a path, the moved slot, the names read by the
call's other actuals, and whether the call is refused. -/
def coActualTraceVectors : List (List Event × Nat × List Nat × Bool) := [
  ([.bind 0 1], 0, [0], true),
  ([.bind 0 1, .bind 1 1], 0, [1], true),
  ([.bind 0 1, .bind 1 2], 0, [1], false),
  ([.bind 0 1], 0, [], false),
  ([.bind 0 1, .bind 1 1, .bind 1 2], 0, [1], false)
]

theorem co_actual_trace_vectors_hold :
    coActualTraceVectors.all (fun (es, slot, reads, refused) =>
      (call (run State.empty es) slot reads).refused == refused) = true := by
  decide

end QCore.SlotMoveCoActual
