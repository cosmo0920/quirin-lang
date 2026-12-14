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

import QCore.PointerStoreDerived

/-!
# The destination's own value or a neutral value (card K3-SELF-OR-LITERAL-ERRMSG-STORE, rule 10v amended)

The abstract rule implemented by
`crates/qcore-c-gateway/src/pointer_store_self_or_neutral.rs` (`read`), its
hook in `pointer_store.rs` (`classify_store`), and the return reading in
`legacy_store_comma_return.rs` (`store_and_constant`, `store_comma_return`).

**The value.** A pointer store `P = P ? P : N` (or `P = P ? N : P`), the
condition a truth test of `P`, one arm a read of `P` and the other arm `N` a
null constant or a string literal, is read as
`PointerStore.Value.selfOrNeutral`. The class is neutral: the owner then
decides exactly as for every other neutral value (`decideStore`), and rule
10v's old-value check stands. The stored value is the place's current value or
a value with static storage, so the owner gains no reference it did not
already hold, beside static ones (`a_self_or_neutral_store_adds_no_reference`).

**The return.** `return (P = V), K;` with `K` an integer constant, in a
function with a scalar result, is the store `P = V;` then `return K;`
(C11 6.5.17p2: the left operand is a void expression, a sequence point
follows, and the value is the right operand's). It is read only when the
statement lowering reads the store as rule 10v's (`commaReturn`); the returned
constant carries no identity.

## What this is not

A model of Clang. Faithful extraction of types, cast kinds, declaration ids and
spellings is trust boundary 28; `readingVectors` and `commaVectors` bind the
Rust readings mechanically (`tests/unit/pointer_store_self_or_neutral.rs`,
`tests/unit/legacy_store_comma_return.rs`).
-/

namespace QCore.PointerStoreSelfOrNeutral

open QCore.PointerStore (Value OwnerClass Decision decideStore)
open QCore.PointerStoreDerived (Ptr Obj refs readMember setMember offset)

/-! ## The value reading -/

inductive Reading where
  | ownThen
  | ownElse
  | refused
  deriving DecidableEq, Repr

/-- The facts `read` decides on: the value (through parentheses and pointer
conversions) is a conditional; its condition tests the destination's place;
which arm reads that place; which arm is a null constant or a string
literal. -/
structure Facts where
  conditional : Bool
  testsPlace : Bool
  thenOwn : Bool
  elseOwn : Bool
  thenNeutral : Bool
  elseNeutral : Bool
  deriving DecidableEq, Repr

def read (f : Facts) : Reading :=
  if !(f.conditional && f.testsPlace) then .refused
  else if f.thenOwn && !f.elseOwn && f.elseNeutral then .ownThen
  else if f.elseOwn && !f.thenOwn && f.thenNeutral then .ownElse
  else .refused

/-- The class a reading gives the store's value: a refused conditional stays
`other`, the classifier's reading of it. -/
def valueOf : Reading → Value
  | .ownThen | .ownElse => .selfOrNeutral
  | .refused => .other

theorem not_a_conditional_refuses (f : Facts) (h : f.conditional = false) :
    read f = .refused := by
  simp [read, h]

theorem another_condition_refuses (f : Facts) (h : f.testsPlace = false) :
    read f = .refused := by
  simp [read, h]

theorem no_own_arm_refuses (f : Facts) (ht : f.thenOwn = false) (he : f.elseOwn = false) :
    read f = .refused := by
  simp [read, ht, he]

/-- The other arm must be neutral: a formal's pointer, a read of another place
or a call beside the own value keeps the refusal. -/
theorem a_non_neutral_other_arm_refuses (f : Facts) (ht : f.thenNeutral = false)
    (he : f.elseNeutral = false) : read f = .refused := by
  simp [read, ht, he]

/-- An admitted reading tests the place, reads it in exactly one arm, and has a
neutral value in the other. -/
theorem admitted_only_when (f : Facts) (h : read f ≠ .refused) :
    f.conditional = true ∧ f.testsPlace = true ∧
      ((f.thenOwn = true ∧ f.elseOwn = false ∧ f.elseNeutral = true) ∨
        (f.elseOwn = true ∧ f.thenOwn = false ∧ f.thenNeutral = true)) := by
  unfold read at h
  cases hc : f.conditional <;> cases hp : f.testsPlace <;> cases ht : f.thenOwn <;>
    cases he : f.elseOwn <;> cases htn : f.thenNeutral <;> cases hen : f.elseNeutral <;>
    simp_all

/-- A refused reading is the gate's refusal of a conditional (`valueShape`),
whatever the owner. -/
theorem a_refused_reading_keeps_the_refusal (o : OwnerClass) :
    decideStore (valueOf .refused) false o = .valueShape := by
  rfl

/-- An admitted reading decides exactly as rule 10v decides a neutral value: an
untracked owner admits, a tracked or unresolved owner refuses. -/
theorem an_admitted_reading_is_decided_by_the_owner (r : Reading) (h : r ≠ .refused)
    (o : OwnerClass) :
    decideStore (valueOf r) false o = .admit ↔ o = .untracked := by
  cases r <;> cases o <;> simp_all [valueOf, decideStore, Value.neutral]

/-- The Rust `DECISION_ROWS`: the owner and the decision for the class. -/
def decisionRows : List (OwnerClass × Decision) := [
  (.untracked, .admit),
  (.tracked, .ownedField),
  (.unresolved, .unresolvedOwner)
]

theorem decision_rows_hold :
    decisionRows.all (fun (o, d) => decideStore .selfOrNeutral false o == d) = true := by
  decide

/-- The Rust `READING_VECTORS`: a statement spelling and its reading. -/
def readingVectors : List (String × Reading) := [
  ("s->name = s->name ? s->name : \"x\"", .ownThen),
  ("s->name = (s)->name ? (s)->name : (\"x\")", .ownThen),
  ("s->name = s->name ? \"x\" : s->name", .ownElse),
  ("s->state = s->state ? s->state : 0", .ownThen),
  ("s->slots[i] = s->slots[i] ? s->slots[i] : \"x\"", .ownThen),
  ("s->name = t->name ? s->name : \"x\"", .refused),
  ("s->name = n ? s->name : \"x\"", .refused),
  ("s->name = s->name ? t->name : \"x\"", .refused),
  ("s->name = s->name ? s->name : b", .refused),
  ("s->name = s->name ? s->name : s->end", .refused),
  ("s->name = s->name ? s->end : \"x\"", .refused),
  ("s->name = s->name ? s->name : s->name", .refused)
]

/-- The facts each vector stands for (what Clang's AST gives `read`). -/
def vectorFacts : List Facts := [
  ⟨true, true, true, false, false, true⟩,
  ⟨true, true, true, false, false, true⟩,
  ⟨true, true, false, true, true, false⟩,
  ⟨true, true, true, false, false, true⟩,
  ⟨true, true, true, false, false, true⟩,
  ⟨true, false, true, false, false, true⟩,
  ⟨true, false, true, false, false, true⟩,
  ⟨true, true, false, false, false, true⟩,
  ⟨true, true, true, false, false, false⟩,
  ⟨true, true, true, false, false, false⟩,
  ⟨true, true, false, false, false, true⟩,
  ⟨true, true, true, true, false, false⟩
]

theorem reading_vectors_hold :
    (readingVectors.zip vectorFacts).all (fun ((_, r), f) => read f == r) = true ∧
      readingVectors.length = vectorFacts.length := by
  decide

/-! ## References -/

theorem offset_zero (p : Ptr) : offset p 0 = p := by
  cases p
  simp [offset]

/-- Storing a member's own value back adds no reference the owner did not
already hold. -/
theorem a_self_store_adds_no_reference (o : Obj) (m : Nat) (p : Ptr)
    (h : readMember m o.members = some p) :
    ∀ x, x ∈ refs (setMember o m p) → x ∈ refs o := by
  have := QCore.PointerStoreDerived.a_derived_store_adds_no_reference o m m p 0 h
  rwa [offset_zero] at this

/-- Storing a value whose provenance is static storage (a string literal; the
null constant is modelled the same way) adds no reference beside a static
one. -/
theorem a_neutral_store_adds_only_static (o : Obj) (m : Nat) (n : Ptr) (statics : List Nat)
    (hn : n.prov ∈ statics) :
    ∀ x, x ∈ refs (setMember o m n) → x ∈ refs o ∨ x ∈ statics := by
  intro x hx
  simp only [refs, setMember, List.map_map, List.mem_map, Function.comp] at hx
  obtain ⟨⟨k, v⟩, hmem, hval⟩ := hx
  by_cases hk : k = m
  · simp [hk] at hval
    subst hval
    exact Or.inr hn
  · simp [hk] at hval
    subst hval
    left
    simp only [refs, List.mem_map]
    exact ⟨(k, v), hmem, rfl⟩

/-- The store of `P ? P : N` (either branch C takes) adds no reference the
owner did not already hold, beside a static one. -/
theorem a_self_or_neutral_store_adds_no_reference (o : Obj) (m : Nat) (p n : Ptr)
    (statics : List Nat) (c : Bool) (h : readMember m o.members = some p)
    (hn : n.prov ∈ statics) :
    ∀ x, x ∈ refs (setMember o m (if c then p else n)) → x ∈ refs o ∨ x ∈ statics := by
  intro x hx
  cases c
  · exact a_neutral_store_adds_only_static o m n statics hn x hx
  · exact Or.inl (a_self_store_adds_no_reference o m p h x hx)

/-! ## The return comma -/

/-- The facts the return reading decides on: two comma operands; the left a
plain store into a pointer place; the right an integer constant; a scalar
function result; and the statement lowering's reading of the store as rule
10v's. -/
structure CommaFacts where
  twoOperands : Bool
  pointerStore : Bool
  integerConstant : Bool
  scalarResult : Bool
  storeAdmitted : Bool
  deriving DecidableEq, Repr

inductive Lowering where
  | storeThenConstant
  | refused
  deriving DecidableEq, Repr

def commaReturn (f : CommaFacts) : Lowering :=
  if f.twoOperands && f.pointerStore && f.integerConstant && f.scalarResult && f.storeAdmitted
  then .storeThenConstant else .refused

theorem the_return_comma_is_read_exactly_when (f : CommaFacts) :
    commaReturn f = .storeThenConstant ↔
      (f.twoOperands = true ∧ f.pointerStore = true ∧ f.integerConstant = true ∧
        f.scalarResult = true ∧ f.storeAdmitted = true) := by
  obtain ⟨a, b, c, d, e⟩ := f
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> simp [commaReturn]

theorem a_refused_store_keeps_the_return_refused (f : CommaFacts)
    (h : f.storeAdmitted = false) : commaReturn f = .refused := by
  simp [commaReturn, h]

theorem a_non_constant_value_keeps_the_return_refused (f : CommaFacts)
    (h : f.integerConstant = false) : commaReturn f = .refused := by
  simp [commaReturn, h]

theorem a_pointer_result_keeps_the_return_refused (f : CommaFacts)
    (h : f.scalarResult = false) : commaReturn f = .refused := by
  simp [commaReturn, h]

/-- C's comma over a state `σ`: the left operand's effect, then the right
operand's value. -/
def comma {σ : Type} (store : σ → σ) (k : Int) (s : σ) : σ × Int := (store s, k)

/-- The lowering: the store as a statement, then the return of the constant. -/
def storeThenReturn {σ : Type} (store : σ → σ) (k : Int) (s : σ) : σ × Int :=
  let after := store s
  (after, k)

/-- The lowering is C's comma: the same state and the same returned value. -/
theorem the_lowering_is_the_comma {σ : Type} (store : σ → σ) (k : Int) (s : σ) :
    storeThenReturn store k s = comma store k s := rfl

/-- The returned value is the constant whatever the store did, so the exit
escapes no identity. -/
theorem the_returned_value_is_the_constant {σ : Type} (store : σ → σ) (k : Int) (s : σ) :
    (comma store k s).2 = k := rfl

/-- The Rust `COMMA_VECTORS`: a return value spelling and whether
`store_and_constant` reads it. -/
def commaVectors : List (String × Bool) := [
  ("(s->name = s->name ? s->name : \"x\"), 0", true),
  ("(s->name = 0), 0", true),
  ("(s->name = \"x\"), -1", true),
  ("((s->name = \"x\")), (0)", true),
  ("(s->name = \"x\"), n", false),
  ("(s->n = 1), 0", false),
  ("(s->name = \"x\"), (s->name = \"y\"), 0", false),
  ("(s->name += 1), 0", false),
  ("(f()), 0", false)
]

end QCore.PointerStoreSelfOrNeutral
