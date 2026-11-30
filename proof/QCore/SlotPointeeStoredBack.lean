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

import QCore.SlotMoveForms

/-!
# A slot pointee result stored back into its slot (card SLOT-POINTEE-RESULT-STORED-BACK, rule 12x amended)

The abstract rule implemented by
`crates/qcore-c-gateway/src/slot_pointee_stored_back.rs` (`decide_store_back`,
`stored_back_step`) and its route-G hooks in
`legacy_slot_pointee_stored_back.rs`.

`tmp = flb_sds_printf(&s, ...); if (!tmp) ...; s = tmp;`. Rule 12x (amended
by CFL-SDS-PRINTF-SLOT-MOVE-FORMS) binds `tmp` as a borrow of `s`'s object
(`QCore.SlotMoveForms`): the result is `*s` after the call, or NULL, and the
borrow ends at any change of `s`. So while the borrow lives and `tmp` is
non-null, `tmp == s`, and `s = tmp` is a no-op for custody: the slot keeps its
identity and obligation, every other borrow of it is untouched, and `tmp`'s
borrow ends. Every other store keeps the earlier reading, which this replay
marks undecided.

## The theorems

* `a_no_op_needs_a_live_non_null_pointee_of_the_one_identity`,
  `everything_else_is_ordinary`: the decision.
* `the_store_back_ends_the_stored_borrow`,
  `the_store_back_keeps_every_other_borrow`,
  `the_store_back_keeps_the_ended_names`,
  `the_store_back_adds_no_refusal`: the no-op (the slot, name 0, never
  changes: no event but r108's own moves or changes it).
* `a_use_of_the_stored_back_name_is_refused`,
  `a_possibly_null_store_back_is_undecided`,
  `a_store_back_of_a_non_borrow_is_undecided`,
  `a_store_back_after_a_change_is_undecided`, `a_refusal_stands`: the
  replay keeps r108's refusals.
* `the_forms_events_are_unchanged`: every earlier event steps as before.
* `stored_back_vectors_hold`, `stored_back_trace_vectors_hold`: the tables
  shared with Rust.

## What this is not

A model over abstract names. That a live borrow means the slot is unchanged
since the call (rule 12y's mutation reading, P-BORROW-FRAME), that only a
slot pointee record carries the mark (the route-G hook), and that the
non-null arm is the branch refinement's, are review premises (trust boundary
28), pinned by the shared vectors and
`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_pointee_stored_back.rs`.
-/

namespace QCore.SlotPointeeStoredBack

open QCore.SlotMoveForms

inductive StoredSource where
  | ownSlotPointee
  | other
  deriving DecidableEq, Repr

inductive StoreBackOutcome where
  | noOp
  | ordinary
  deriving DecidableEq, Repr

/-- `slot_pointee_stored_back::decide_store_back`. -/
def decideStoreBack : StoredSource → Bool → Bool → StoreBackOutcome
  | .ownSlotPointee, true, true => .noOp
  | _, _, _ => .ordinary

theorem a_no_op_needs_a_live_non_null_pointee_of_the_one_identity
    (s : StoredSource) (n o : Bool) (h : decideStoreBack s n o = .noOp) :
    s = .ownSlotPointee ∧ n = true ∧ o = true := by
  cases s <;> cases n <;> cases o <;> simp_all [decideStoreBack]

theorem everything_else_is_ordinary (s : StoredSource) (n o : Bool)
    (h : ¬ (s = .ownSlotPointee ∧ n = true ∧ o = true)) :
    decideStoreBack s n o = .ordinary := by
  cases s <;> cases n <;> cases o <;> simp_all [decideStoreBack]

/-! ## The replay -/

inductive SEvent where
  | forms (e : FEvent)
  /-- `slot = name`, `nonNull` when the arm proves `name` non-null. -/
  | storeBack (name : Nat) (nonNull : Bool)
  deriving DecidableEq, Repr

/-- `slot_pointee_stored_back::stored_back_step`. -/
def sstep (st : FState) : SEvent → FState
  | .forms e => fstep st e
  | .storeBack n nn =>
      match decideStoreBack (if st.borrows.contains n then .ownSlotPointee else .other) nn true with
      | .noOp => { st with borrows := st.borrows.filter (· != n), ended := st.ended ++ [n] }
      | .ordinary => { st with refused := true }

def srun (st : FState) : List SEvent → FState
  | [] => st
  | e :: es => srun (sstep st e) es

theorem the_forms_events_are_unchanged (st : FState) (e : FEvent) :
    sstep st (.forms e) = fstep st e := rfl

private theorem store_back_live (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    sstep st (.storeBack n true) =
      { st with borrows := st.borrows.filter (· != n), ended := st.ended ++ [n] } := by
  simp [sstep, h, decideStoreBack]

/-- **The stored name's borrow ends.** -/
theorem the_store_back_ends_the_stored_borrow (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    n ∉ (sstep st (.storeBack n true)).borrows ∧ n ∈ (sstep st (.storeBack n true)).ended := by
  rw [store_back_live st n h]
  simp

/-- **Every other borrow of the slot is untouched**: the slot did not change. -/
theorem the_store_back_keeps_every_other_borrow (st : FState) (n m : Nat)
    (h : n ∈ st.borrows) (hm : m ∈ st.borrows) (hne : m ≠ n) :
    m ∈ (sstep st (.storeBack n true)).borrows := by
  rw [store_back_live st n h]
  simp [hm, hne]

theorem the_store_back_keeps_the_ended_names (st : FState) (n m : Nat)
    (h : n ∈ st.borrows) (hm : m ∈ st.ended) :
    m ∈ (sstep st (.storeBack n true)).ended := by
  rw [store_back_live st n h]
  simp [hm]

/-- **The no-op adds no refusal.** -/
theorem the_store_back_adds_no_refusal (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    (sstep st (.storeBack n true)).refused = st.refused := by
  rw [store_back_live st n h]

/-- `s = tmp; use(tmp);`: refused. -/
theorem a_use_of_the_stored_back_name_is_refused (st : FState) (n : Nat) (h : n ∈ st.borrows) :
    (sstep (sstep st (.storeBack n true)) (.forms (.use n))).refused = true := by
  apply a_use_of_an_ended_name_is_refused
  exact (the_store_back_ends_the_stored_borrow st n h).2

/-- `s = tmp` where `tmp` may be NULL: not this rule's. -/
theorem a_possibly_null_store_back_is_undecided (st : FState) (n : Nat) :
    (sstep st (.storeBack n false)).refused = true := by
  have hd : ∀ s, decideStoreBack s false true = .ordinary := by
    intro s; cases s <;> rfl
  simp [sstep, hd]

/-- `s = other`: not a borrow of the slot, not this rule's. -/
theorem a_store_back_of_a_non_borrow_is_undecided (st : FState) (n : Nat) (nn : Bool)
    (h : n ∉ st.borrows) : (sstep st (.storeBack n nn)).refused = true := by
  simp [sstep, h, decideStoreBack]

/-- `tmp = f(&s); <change of s>; s = tmp;`: the change ended the borrow. -/
theorem a_store_back_after_a_change_is_undecided (st : FState) (n : Nat) (nn : Bool) :
    (sstep (fstep st .change) (.storeBack n nn)).refused = true := by
  apply a_store_back_of_a_non_borrow_is_undecided
  simp [fstep]

/-- A refusal stands for the rest of the path. -/
theorem a_refusal_stands (st : FState) (e : SEvent) (h : st.refused = true) :
    (sstep st e).refused = true := by
  cases e with
  | forms e => exact QCore.SlotMoveForms.a_refusal_stands st e h
  | storeBack n nn =>
      simp only [sstep]
      split <;> simp [h]

/-! ## Shared vectors -/

/-- `STORED_BACK_VECTORS` of `slot_pointee_stored_back.rs`, row by row. -/
def storedBackVectors : List (StoredSource × Bool × Bool × StoreBackOutcome) := [
  (.ownSlotPointee, true, true, .noOp),
  (.ownSlotPointee, true, false, .ordinary),
  (.ownSlotPointee, false, true, .ordinary),
  (.ownSlotPointee, false, false, .ordinary),
  (.other, true, true, .ordinary),
  (.other, true, false, .ordinary),
  (.other, false, true, .ordinary),
  (.other, false, false, .ordinary)
]

theorem stored_back_vectors_hold :
    storedBackVectors.all (fun (s, n, o, r) => decideStoreBack s n o == r) = true := by
  decide

/-- `STORED_BACK_TRACE_VECTORS`: a path and whether it is refused. -/
def storedBackTraceVectors : List (List SEvent × Bool) := [
  ([.forms (.call (some 1) []), .storeBack 1 true, .forms .change], false),
  ([.forms (.call (some 1) []), .storeBack 1 true, .forms (.call (some 1) []), .storeBack 1 true],
    false),
  ([.forms (.call (some 1) []), .storeBack 1 false], true),
  ([.forms (.call (some 1) []), .forms (.call none []), .storeBack 1 true], true),
  ([.forms (.call (some 1) []), .storeBack 2 true], true),
  ([.forms (.call (some 1) []), .storeBack 1 true, .forms (.use 1)], true),
  ([.forms (.call (some 1) []), .storeBack 1 true, .forms (.use 0)], false),
  ([.forms (.call (some 1) []), .storeBack 1 true, .storeBack 1 true], true),
  ([.forms (.call (some 1) []), .storeBack 1 true, .forms (.consume 1)], true)
]

theorem stored_back_trace_vectors_hold :
    storedBackTraceVectors.all
      (fun (es, refused) => (srun FState.empty es).refused == refused) = true := by
  decide

end QCore.SlotPointeeStoredBack
