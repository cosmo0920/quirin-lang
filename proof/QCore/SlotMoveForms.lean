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

import QCore.SlotMoveCoActual

/-!
# A slot mover's pointee result and borrowed tail (card CFL-SDS-PRINTF-SLOT-MOVE-FORMS, rule 12x amended)

The abstract rule implemented by `crates/qcore-c-gateway/src/slot_move_forms.rs`
(`decide_result`, `forms_step`) and its route-G hooks in
`legacy_slot_move_forms.rs`, contract specification §C04.3.6 and §C04.15.

`resource_return_slot_pointee(s)`: the call returns `*s` after the call, or
NULL, owning nothing. Where rule 12x's table moves `&L`, a result bound to a
plain name other than `L` is a borrow of `L`'s object; a discarded result binds
nothing; every other use is refused. Any later change of the slot ends the
borrow, so a later use is refused, never accused, and a borrow (or the slot's
object) read by the moving call itself is refused, as is a borrow consumed (a
release, a return, a store through a place). A borrowed variadic tail adds
actuals to the call's reads and nothing else.

## The theorems

* `the_result_never_admits_what_the_table_refused`, `a_borrow_needs_a_move`,
  `a_borrow_needs_one_unshared_identity_and_no_aliased_actual`,
  `the_result_never_binds_the_slot`, `a_result_used_elsewhere_is_refused`,
  `a_discarded_result_is_the_table`: the call-site decision only ever adds
  refusals to rule 12x's table, amended by the co-actual refusal.
* `a_use_after_a_change_is_refused`, `a_use_of_an_ended_name_is_refused`,
  `a_borrow_read_by_the_moving_call_is_refused`,
  `the_slot_read_at_its_own_call_is_refused`,
  `a_consumed_borrow_is_refused`, `the_result_bound_to_the_slot_is_refused`,
  `a_refusal_stands`: the replay.
* `result_vectors_hold`, `forms_trace_vectors_hold`: the tables shared with
  Rust.

## What this is not

A model over abstract names. That the gateway's borrow is rule 12y's derived
`Borrowed` binding (which owns nothing, so a release or an escape of it is
refused) and that every instruction that may change the slot ends it (rule
12y's mutation reading), are review premises (trust boundary 28), pinned by the
shared vectors and
`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_move_forms.rs`.
The slot's own identity and obligation are rule 12x's (`QCore.SlotMove`).
-/

namespace QCore.SlotMoveForms

open QCore.SlotMove
open QCore.SlotMoveCoActual

inductive ResultUse where
  | discarded
  | name
  | other
  deriving DecidableEq, Repr

inductive ResultOutcome where
  | unbound
  | borrow
  | refuse
  deriving DecidableEq, Repr

/-- `slot_move_forms::decide_result`. -/
def decideResult : SlotOutcome → ResultUse → Bool → ResultOutcome
  | .refuse, _, _ => .refuse
  | _, .discarded, _ => .unbound
  | .move, .name, false => .borrow
  | _, _, _ => .refuse

theorem the_result_never_admits_what_the_table_refused (u : ResultUse) (n : Bool) :
    decideResult .refuse u n = .refuse := by
  cases u <;> rfl

theorem a_borrow_needs_a_move (o : SlotOutcome) (u : ResultUse) (n : Bool)
    (h : decideResult o u n = .borrow) : o = .move ∧ u = .name ∧ n = false := by
  cases o <;> cases u <;> cases n <;> simp_all [decideResult]

theorem a_borrow_needs_one_unshared_identity_and_no_aliased_actual
    (b : SlotBinding) (nl a : Bool) (u : ResultUse) (n : Bool)
    (h : decideResult (decideCoActuals (decideSlot b nl) a) u n = .borrow) :
    b = .oneTracked false ∧ a = false := by
  have hm := (a_borrow_needs_a_move _ _ _ h).1
  exact a_move_needs_one_unshared_identity_and_no_aliased_actual b nl a hm

theorem the_result_never_binds_the_slot (o : SlotOutcome) :
    decideResult o .name true ≠ .borrow := by
  cases o <;> simp [decideResult]

theorem a_result_used_elsewhere_is_refused (o : SlotOutcome) (n : Bool) :
    decideResult o .other n = .refuse := by
  cases o <;> cases n <;> rfl

/-- A discarded result binds nothing, and refuses exactly where the table
refused. -/
theorem a_discarded_result_is_the_table (o : SlotOutcome) (n : Bool) :
    decideResult o .discarded n = (if o = .refuse then .refuse else .unbound) := by
  cases o <;> cases n <;> rfl

/-! ## The replay -/

/-- The slot is name 0. -/
structure FState where
  borrows : List Nat
  ended : List Nat
  refused : Bool
  deriving DecidableEq, Repr

def FState.empty : FState := ⟨[], [], false⟩

inductive FEvent where
  /-- `r = f(&slot, …)` (or a discarded result), reading `reads`. -/
  | call (result : Option Nat) (reads : List Nat)
  | use (name : Nat)
  /-- Anything that may change the slot. -/
  | change
  /-- A release, a return or a store through a place of `name`. -/
  | consume (name : Nat)
  deriving DecidableEq, Repr

/-- `slot_move_forms::forms_step`. -/
def fstep (st : FState) : FEvent → FState
  | .call result reads =>
      if reads.any (fun r => r == 0 || st.borrows.contains r || st.ended.contains r) then
        { st with refused := true }
      else
        let ended := st.ended ++ st.borrows
        match result with
        | some 0 => { borrows := [], ended := ended, refused := true }
        | some n => { borrows := [n], ended := ended.filter (· != n), refused := st.refused }
        | none => { borrows := [], ended := ended, refused := st.refused }
  | .use n => if st.ended.contains n then { st with refused := true } else st
  | .change => { st with borrows := [], ended := st.ended ++ st.borrows }
  | .consume n =>
      if st.borrows.contains n || st.ended.contains n then { st with refused := true } else st

def frun (st : FState) : List FEvent → FState
  | [] => st
  | e :: es => frun (fstep st e) es

theorem a_use_of_an_ended_name_is_refused (st : FState) (n : Nat) (h : n ∈ st.ended) :
    (fstep st (.use n)).refused = true := by
  have hc : st.ended.contains n = true := List.contains_iff_mem.mpr h
  simp only [fstep]
  split <;> simp_all

/-- **A use of a borrow after any change of the slot is refused.** -/
theorem a_use_after_a_change_is_refused (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    (fstep (fstep st .change) (.use n)).refused = true := by
  apply a_use_of_an_ended_name_is_refused
  show n ∈ st.ended ++ st.borrows
  exact List.mem_append_right _ h

/-- **A borrow of the slot read by the moving call is refused.** -/
theorem a_borrow_read_by_the_moving_call_is_refused (st : FState) (result : Option Nat)
    (reads : List Nat) (n : Nat) (h : n ∈ st.borrows) (hr : n ∈ reads) :
    (fstep st (.call result reads)).refused = true := by
  have hb : st.borrows.contains n = true := List.contains_iff_mem.mpr h
  have ha : reads.any (fun r => r == 0 || st.borrows.contains r || st.ended.contains r) = true :=
    List.any_eq_true.mpr ⟨n, hr, by rw [hb]; simp⟩
  simp only [fstep]
  split <;> simp_all

/-- `f(&s, "%s", s)`: the slot's object in the call's own actuals. -/
theorem the_slot_read_at_its_own_call_is_refused (st : FState) (result : Option Nat)
    (reads : List Nat) (hr : 0 ∈ reads) : (fstep st (.call result reads)).refused = true := by
  have ha : reads.any (fun r => r == 0 || st.borrows.contains r || st.ended.contains r) = true :=
    List.any_eq_true.mpr ⟨0, hr, by simp⟩
  simp only [fstep]
  split <;> simp_all

theorem a_consumed_borrow_is_refused (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    (fstep st (.consume n)).refused = true := by
  have hb : (st.borrows.contains n || st.ended.contains n) = true := by
    rw [List.contains_iff_mem.mpr h]; rfl
  simp only [fstep]
  split <;> simp_all

/-- `s = f(&s, …)`: the result bound to the slot itself. -/
theorem the_result_bound_to_the_slot_is_refused (st : FState) :
    (fstep st (.call (some 0) [])).refused = true := by
  simp [fstep]

/-- A refusal stands for the rest of the path. -/
theorem a_refusal_stands (st : FState) (e : FEvent) (h : st.refused = true) :
    (fstep st e).refused = true := by
  cases e with
  | call result reads =>
      simp only [fstep]
      split
      · rfl
      · split <;> simp [h]
  | use n => simp only [fstep]; split <;> simp [h]
  | change => simp [fstep, h]
  | consume n => simp only [fstep]; split <;> simp [h]

/-! ## Shared vectors -/

/-- `RESULT_VECTORS` of `slot_move_forms.rs`, row by row. -/
def resultVectors : List (SlotOutcome × ResultUse × Bool × ResultOutcome) := [
  (.move, .discarded, false, .unbound),
  (.move, .name, false, .borrow),
  (.move, .name, true, .refuse),
  (.move, .other, false, .refuse),
  (.nothing, .discarded, false, .unbound),
  (.nothing, .name, false, .refuse),
  (.nothing, .other, false, .refuse),
  (.refuse, .discarded, false, .refuse),
  (.refuse, .name, false, .refuse),
  (.refuse, .other, false, .refuse)
]

theorem result_vectors_hold :
    resultVectors.all (fun (o, u, n, r) => decideResult o u n == r) = true := by
  decide

/-- `FORMS_TRACE_VECTORS`: a path and whether it is refused. -/
def formsTraceVectors : List (List FEvent × Bool) := [
  ([.call (some 1) [], .use 1, .change], false),
  ([.call (some 1) [], .change, .use 1], true),
  ([.call (some 1) [], .call none [], .use 1], true),
  ([.call (some 1) [], .call none [1]], true),
  ([.call none [0]], true),
  ([.call none [2]], false),
  ([.call (some 1) [], .consume 1], true),
  ([.call (some 0) []], true)
]

theorem forms_trace_vectors_hold :
    formsTraceVectors.all (fun (es, refused) => (frun FState.empty es).refused == refused) = true := by
  decide

end QCore.SlotMoveForms
