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

import QCore.RelationalStoredReturnObjectType
import QCore.HandOffDirect

/-!
# HANDOFF-STORED-RETURN-OBJECT-TYPE (gateway rule 12m amended)

Rule 12m's direct-call reading of a hand-off declaration reads a test of
`(NAME = f(…))` — written, or made by the stored-return rewrite it shares
with rule 11r(2) — as a test of `f`'s result, and splits the handed object's
owner on it (`QCore.HandOffDirect`). It now admits the test only through the
same Clang reader rule 11r(11) uses, under `handoffHolds`: rule 11r(11)'s
predicate `holds`, or the identical type
(`crates/qcore-c-gateway/src/relational_object_type.rs`:
`handoff_spellings_hold`, `spellings_identical`;
`legacy_handoff_stored_object.rs`).

* **The identical type is the same admitted-conversion theorem.** An
  enumeration's values are those of its compatible integer type (C11
  6.7.2.2p4), so an object of the result's own type is the diagonal
  `holds c c`, which always holds (`holds_refl`); the store keeps the value
  and every constant test agrees by
  `RelationalStoredReturnObjectType.admitted_test_agrees`
  (`identical_test_agrees`, `handoff_admitted_test_agrees`).
* **The owner the stored test selects is the returned value's.** For an
  admitted pair, the edge the stored test takes is the edge the returned
  value takes (`stored_edge_is_returned_edge`), so `HandOffDirect`'s
  per-class soundness applies unchanged to the stored test
  (`a_stored_split_is_sound_per_class`).
* **Refused.** Every object rule 11r(11) refuses with a counterexample is not
  the result's type and is refused here too (`refused_objects_are_refused`).
* **Vectors.** `handoffVectors` bind `handoffHoldsWords` to the Rust
  predicate row for row (`relational_object_type::tests::the_handoff_vectors_match_the_lean_table`,
  which reads this file).

## What this is not

Faithful Clang types at the call, and that the identical resolved spelling
names the identical type in the unit (Clang writes a conversion between two
distinct types, and rule 12m's calling-body reading refuses such a store),
are trust boundary 28.
-/

namespace QCore.HandOffStoredReturnObjectType

open QCore.RelationalStoredReturnObjectType

/-! ## The admission -/

/-- `relational_object_type::handoff_spellings_hold` on types. -/
def handoffHolds (r o : IntType) : Bool := holds r o || decide (r = o)

/-- The diagonal: every type holds every value of itself. -/
theorem holds_refl (t : IntType) : holds t t = true := by
  unfold holds
  cases t.signed <;> simp

/-- On types, the identical type adds nothing to rule 11r(11)'s predicate:
the hand-off admission is the same predicate. -/
theorem handoff_holds_is_holds (r o : IntType) : handoffHolds r o = holds r o := by
  unfold handoffHolds
  by_cases h : r = o
  · subst h; simp [holds_refl]
  · simp [h]

/-- An object of the result's own type: the stored test is the returned
value's test, by the admitted-conversion theorem. -/
theorem identical_test_agrees (m : Model) (c : IntType) (v : Int) (hv : inRange m c v)
    (op : Op) (k : Int) : test m c (convert m c v) op k = test m c v op k :=
  admitted_test_agrees m c c (holds_refl c) v hv op k

/-- Every admitted pair: the stored test is the returned value's test. -/
theorem handoff_admitted_test_agrees (m : Model) (r o : IntType)
    (h : handoffHolds r o = true) (v : Int) (hv : inRange m r v) (op : Op) (k : Int) :
    test m o (convert m o v) op k = test m r v op k := by
  rw [handoff_holds_is_holds] at h
  exact admitted_test_agrees m r o h v hv op k

/-- Every object rule 11r(11) refuses for an `int` result, with its
counterexample on both models, is refused here too. -/
theorem refused_objects_are_refused :
    ∀ m ∈ [lp64, llp64], ∀ o ∈ [scharT, ucharT, shortT, ushortT, uintT, ulongT, ullongT],
      handoffHolds int o = false ∧ Counterexample m o := by
  intro m hm o ho
  rw [handoff_holds_is_holds]
  exact refused_int_objects_have_counterexamples m hm o ho

/-! ## The edge and the owner -/

/-- `RelationalPost`'s operators as this model's. -/
def toOp : RelationalPost.Op → Op
  | .eq => .eq | .ne => .ne | .lt => .lt | .le => .le | .gt => .gt | .ge => .ge

theorem rel_toOp (op : RelationalPost.Op) (x k : Int) :
    rel (toOp op) x k = RelationalPost.holds op k x := by
  cases op <;> simp [toOp, rel, RelationalPost.holds] <;> rfl

/-- For an admitted pair whose return type compares with the constant
unchanged (a signed result, or a non-negative constant within an unsigned
result's range: rule 12m reads only non-negative constants), the stored test
takes the edge the returned value takes. -/
theorem stored_edge_is_returned_edge (m : Model) (r o : IntType)
    (h : handoffHolds r o = true) (v : Int) (hv : inRange m r v) (t : RelationalPost.Rel)
    (hk : operand m r t.k = t.k) :
    test m o (convert m o v) (toOp t.op) t.k = t.sat v := by
  rw [handoff_admitted_test_agrees m r o h v hv, test, hk, rel_toOp]
  rfl

theorem operand_signed (m : Model) (r : IntType) (hs : r.signed = true) (k : Int) :
    operand m r k = k := by
  simp [operand, hs]

/-- The edge the stored value takes on the test whose true edge is `t`. -/
def storedEdge (m : Model) (o : IntType) (t : RelationalPost.Rel) (v : Int) :
    RelationalPost.Rel :=
  if test m o (convert m o v) (toOp t.op) t.k then t else ⟨t.op.neg, t.k⟩

/-- **The stored split is sound per result class**: whatever value the call
returns, an accepted edge the stored test takes has the guard's owner for
that value (`HandOffDirect.the_split_state_is_sound_per_class`). -/
theorem a_stored_split_is_sound_per_class (m : Model) (r o : IntType)
    (h : handoffHolds r o = true) (g : QCore.ReturnCodeHandOff.Guard)
    (t : RelationalPost.Rel) (v : Int) (hv : inRange m r v) (hk : operand m r t.k = t.k)
    (w : QCore.ReturnCodeHandOff.Owner)
    (hw : HandOffDirect.edgeOwner g (storedEdge m o t v) = some w) :
    w = QCore.ReturnCodeHandOff.ownerAfter g v := by
  have he : storedEdge m o t v = HandOffDirect.edgeOf t v := by
    unfold storedEdge HandOffDirect.edgeOf
    rw [stored_edge_is_returned_edge m r o h v hv t hk]
  rw [he] at hw
  exact HandOffDirect.the_split_state_is_sound_per_class g t v w hw

/-! ## The spellings -/

/-- `relational_object_type::spellings_identical`: equal after a top-level
`const`, not empty, and neither `volatile` nor `_Atomic`. -/
def identicalWords (r o : List String) : Bool :=
  let r' := r.filter (· != "const")
  let o' := o.filter (· != "const")
  !o'.isEmpty && r' == o'
    && !(o'.any (fun w => "volatile".toList.isPrefixOf w.toList
      || "_Atomic".toList.isPrefixOf w.toList))

/-- `relational_object_type::handoff_spellings_hold`. -/
def handoffHoldsWords (r o : List String) : Bool := holdsWords r o || identicalWords r o

/-- `relational_object_type::tests::HANDOFF_VECTORS`, row for row. -/
def handoffVectors : List (List String × List String × Bool) := [
  (["enum", "hx_res_t"], ["enum", "hx_res_t"], true),
  (["hx_res_t"], ["hx_res_t"], true),
  (["enum", "hx_res_t"], ["const", "enum", "hx_res_t"], true),
  (["_Bool"], ["_Bool"], true),
  (["int"], ["int"], true),
  (["int"], ["long"], true),
  (["unsigned", "int"], ["unsigned", "int"], true),
  (["enum", "hx_res_t"], ["int"], false),
  (["enum", "hx_res_t"], ["unsigned", "int"], false),
  (["enum", "hx_res_t"], ["long", "long"], false),
  (["enum", "hx_res_t"], ["char"], false),
  (["enum", "hx_res_t"], ["unsigned", "char"], false),
  (["enum", "hx_res_t"], ["short"], false),
  (["enum", "hx_res_t"], ["_Bool"], false),
  (["enum", "hx_res_t"], ["enum", "other"], false),
  (["enum", "hx_res_t"], ["volatile", "enum", "hx_res_t"], false),
  (["_Atomic(int)"], ["_Atomic(int)"], false),
  (["int"], ["enum", "hx_res_t"], false),
  (["int"], ["char"], false),
  (["enum", "hx_res_t"], [], false)
]

theorem handoff_vectors_hold :
    handoffVectors.all (fun (r, o, expected) => handoffHoldsWords r o == expected) = true := by
  decide

/-- On every row rule 11r(11)'s table admits, the hand-off admission agrees:
it widens the shared predicate by nothing but the identical type. -/
theorem shared_admissions_are_kept :
    objectVectors.all (fun (r, o, expected) => !expected || handoffHoldsWords r o) = true := by
  decide

end QCore.HandOffStoredReturnObjectType
