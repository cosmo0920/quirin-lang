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

import QCore.TypedPlace

/-!
# A pointer offset read as its subscript (cards K7-RESIDUAL-CAUSES & K7-OFFSET-RESIDUAL-FORMS, rule 78)

The abstract rule implemented by `crates/qcore-c-gateway/src/pointer_offset_place.rs`
(`offset_operands`, `unwind_offsets`, `MAX_OFFSET_DEPTH`) and its hooks in
`typed_access_path.rs` (`Reader::path`, `Reader::statement`) and `typed_place.rs`
(`tracked_chain`).

## The C fact

C11 6.5.2.1p2 defines `E1[E2]` as `(*((E1)+(E2)))`, C11 6.5.2.3p4 defines
`E1->E2` as `(*(E1)).E2`, and 6.5.6p8 makes `P + I` (and `I + P`) the pointer
`I` elements past `P`, `P - I` the pointer `I` elements before it. A pointer
value is modelled as an object and an element offset; the object an indirection
designates is its operand's value. So `*(P + I)` designates what `P[I]`
designates, `*(P - I)` what `P[-I]` designates, `(P + I)[K]` what `P[I + K]`
designates, `(P + I)->f` what `P[I].f` designates, and `*((P + I) + J)` what
`P[I + J]` designates (`deref_offset_is_subscript`,
`deref_difference_is_subscript`, `subscript_of_offset`, `arrow_of_offset`,
`nested_offset_is_subscript`).

## The reader

`stepsOf` is the reader's walk over a spelled place (with this rule) and
`stepsOld` the walk before it. Bounded unwinding (`unwindOffsets maxOffsetDepth`,
with `maxOffsetDepth = 8`) unwinds 1..=8 admitted offsets whose index
expressions read, and refuses deeper nesting fail-closed
(`an_over_depth_offset_is_refused`). An admitted offset chain under `*`, `[]`,
or `->` makes the exact subscript step (followed by `.` for `->`) on the
innermost pointer operand, so the place, every decision taken on it
(`TypedPlace.decidePlace`) and its lowering are the subscript spelling's
(`a_deref_offset_reads_as_the_subscript`,
`an_offset_subscript_reads_as_the_subscript`,
`an_arrow_offset_reads_as_subscript_dot`,
`a_nested_offset_reads_as_the_subscript`,
`the_decision_is_the_subscripts`,
`the_arrow_offset_decision_is_the_subscripts`).
Scalar compound assignment (`admitCompoundAssign`) requires scalar destination
and scalar operand, refusing pointer/aggregate/volatile compound assignments
(`a_pointer_compound_assign_is_refused`,
`a_scalar_compound_assign_reads_offset_as_subscript`).
A form `offset_operands` refuses keeps the reader's older refusal
(`a_refused_offset_keeps_the_refusal`), and every older reading stands
(`every_older_reading_stands`).

## What this is not

Faithful Clang extraction (operand types, opcodes, the transparent casts the
reader strips) and the Rust-Lean correspondence are review premises (trust
boundary 28); `offsetVectors` binds the Rust table mechanically
(`pointer_offset_place.rs`'s unit test). Bounds are outside the property, as
for every subscript.
-/

namespace QCore.PointerOffsetPlace

open QCore.TypedPlace (Step RootKind decidePlace)

/-! ## The C fact -/

/-- A pointer value: an object and an element offset into it. -/
structure Ptr where
  object : Nat
  offset : Int
  deriving DecidableEq, Repr

/-- `P + I` (C11 6.5.6p8). -/
def add (p : Ptr) (i : Int) : Ptr := ⟨p.object, p.offset + i⟩

/-- The object `*P` designates. -/
def deref (p : Ptr) : Ptr := p

/-- `P[I]`, by its definition `*((P)+(I))` (C11 6.5.2.1p2). -/
def subscript (p : Ptr) (i : Int) : Ptr := deref (add p i)

theorem deref_offset_is_subscript (p : Ptr) (i : Int) : deref (add p i) = subscript p i := rfl

/-- `*(P - I)` is `P[-I]`. -/
theorem deref_difference_is_subscript (p : Ptr) (i : Int) :
    deref (add p (-i)) = subscript p (-i) := rfl

/-- `(P + I)[K]` is `P[I + K]`. -/
theorem subscript_of_offset (p : Ptr) (i k : Int) :
    subscript (add p i) k = subscript p (i + k) := by
  simp [subscript, deref, add, Int.add_assoc]

/-- Member selection on a designated object (`X.f`). -/
def dot (p : Ptr) : Ptr := p

/-- Arrow selection `P->f`, by C11 6.5.2.3p4 defined as `(*(P)).f`. -/
def arrow (p : Ptr) : Ptr := dot (deref p)

/-- `(P + I)->f` is `P[I].f`. -/
theorem arrow_of_offset (p : Ptr) (i : Int) :
    arrow (add p i) = dot (subscript p i) := rfl

/-- `*((P + I) + J)` is `P[I + J]`. -/
theorem nested_offset_is_subscript (p : Ptr) (i j : Int) :
    deref (add (add p i) j) = subscript p (i + j) := by
  simp [subscript, deref, add, Int.add_assoc]

/-! ## The operand table (`offset_operands`) -/

inductive Operand where
  | pointer
  | integer
  | other
  deriving DecidableEq, Repr

inductive Op where
  | add
  | sub
  | other
  deriving DecidableEq, Repr

/-- A binary operator node: its opcode, its operands' classes and whether its
    own type is an object pointer. -/
structure Offset where
  op : Op
  left : Operand
  right : Operand
  pointerResult : Bool
  deriving DecidableEq, Repr

/-- `offset_operands`: `some true` when the pointer operand is on the left,
    `some false` when on the right, `none` when refused. -/
def side (o : Offset) : Option Bool :=
  if o.pointerResult then
    match o.op, o.left, o.right with
    | .add, .pointer, .integer => some true
    | .sub, .pointer, .integer => some true
    | .add, .integer, .pointer => some false
    | _, _, _ => none
  else none

def admitted (o : Offset) : Bool := (side o).isSome

/-- The Rust `OFFSET_VECTORS`. -/
def offsetVectors : List (Offset × Bool) := [
  (⟨.add, .pointer, .integer, true⟩, true),
  (⟨.add, .integer, .pointer, true⟩, true),
  (⟨.sub, .pointer, .integer, true⟩, true),
  (⟨.sub, .integer, .pointer, true⟩, false),
  (⟨.sub, .pointer, .pointer, false⟩, false),
  (⟨.add, .pointer, .other, true⟩, false),
  (⟨.add, .other, .pointer, true⟩, false),
  (⟨.add, .integer, .integer, false⟩, false),
  (⟨.add, .pointer, .integer, false⟩, false),
  (⟨.other, .pointer, .integer, true⟩, false)
]

theorem offset_vectors_hold :
    offsetVectors.all (fun (o, a) => admitted o == a) = true := by
  decide

/-- A difference of two pointers is an integer: never read as an offset. -/
theorem a_pointer_difference_is_refused (b : Bool) :
    admitted ⟨.sub, .pointer, .pointer, b⟩ = false := by
  cases b <;> rfl

/-- `I - P` is not a C pointer; never read. -/
theorem an_integer_minus_a_pointer_is_refused (b : Bool) :
    admitted ⟨.sub, .integer, .pointer, b⟩ = false := by
  cases b <;> rfl

/-- A sum whose type is not an object pointer is never read as an offset. -/
theorem a_non_pointer_result_is_refused (op : Op) (l r : Operand) :
    admitted ⟨op, l, r, false⟩ = false := rfl

/-- A floating or otherwise unlisted operand is refused. -/
theorem an_other_operand_is_refused (op : Op) (l : Operand) (b : Bool) :
    admitted ⟨op, l, .other, b⟩ = false ∧ admitted ⟨op, .other, l, b⟩ = false := by
  cases op <;> cases l <;> cases b <;> decide

/-! ## The reader -/

/-- A spelled place: a root, member, subscript and indirection steps, and an
    offset node (whose other operand is an index expression the reader reads
    as a scalar; `indexOk` says whether that read succeeded). -/
inductive Spelled where
  | root (kind : RootKind)
  | arrow (base : Spelled)
  | dot (base : Spelled)
  | index (base : Spelled)
  | deref (base : Spelled)
  | offset (o : Offset) (indexOk : Bool) (pointer : Spelled)
  | other
  deriving Repr

/-- Whether a subscript's base reads a pointer from memory
    (`union_bitfield::subscript_hop`): an array root decays, anything else
    is a pointer value. -/
def Spelled.hop : Spelled → Bool
  | .root .array => false
  | _ => true

def indexStep (b : Spelled) : Step := if b.hop then .indexPointer else .indexArray

def derefStep (b : Spelled) : Step := if b.hop then .derefPointer else .derefArray

/-- The walk before this rule: an offset node is an unlisted form. -/
def stepsOld : Spelled → Option (List Step)
  | .root _ => some []
  | .arrow b => (stepsOld b).map (· ++ [.arrow])
  | .dot b => (stepsOld b).map (· ++ [.dot])
  | .index b => (stepsOld b).map (· ++ [indexStep b])
  | .deref b => (stepsOld b).map (· ++ [derefStep b])
  | .offset _ _ _ => none
  | .other => none

/-- Not an offset node. -/
def Spelled.plain : Spelled → Bool
  | .offset _ _ _ => false
  | _ => true

/-- Maximum nested pointer-offset depth (`MAX_OFFSET_DEPTH` in Rust). -/
def maxOffsetDepth : Nat := 8

mutual
/-- Unwind up to `fuel` further admitted offsets and return `(stepsOf p, indexStep p)`
    for the innermost non-offset pointer operand `p`, or `none` if any offset or
    index is refused or if nesting exceeds `fuel`. -/
def stepsUnwound : Nat → Spelled → Option (List Step × Step)
  | 0, .offset _ _ _ => none
  | 0, p => (stepsOf p).map (fun s => (s, indexStep p))
  | fuel + 1, .offset o ok p =>
      if admitted o && ok then stepsUnwound fuel p else none
  | _ + 1, p => (stepsOf p).map (fun s => (s, indexStep p))

/-- The walk with this rule (cards K7-RESIDUAL-CAUSES and
    K7-OFFSET-RESIDUAL-FORMS): bounded admitted offsets whose index expressions
    read are the subscript step on their innermost pointer operand, under `*`,
    `[]`, and `->` (with `.` following the subscript under `->`). -/
def stepsOf : Spelled → Option (List Step)
  | .root _ => some []
  | .arrow (.offset o ok p) =>
      if admitted o && ok then
        (stepsUnwound (maxOffsetDepth - 1) p).map (fun (s, st) => s ++ [st, .dot])
      else none
  | .arrow b => (stepsOf b).map (· ++ [.arrow])
  | .dot b => (stepsOf b).map (· ++ [.dot])
  | .index (.offset o ok p) =>
      if admitted o && ok then
        (stepsUnwound (maxOffsetDepth - 1) p).map (fun (s, st) => s ++ [st])
      else none
  | .index b => (stepsOf b).map (· ++ [indexStep b])
  | .deref (.offset o ok p) =>
      if admitted o && ok then
        (stepsUnwound (maxOffsetDepth - 1) p).map (fun (s, st) => s ++ [st])
      else none
  | .deref b => (stepsOf b).map (· ++ [derefStep b])
  | .offset _ _ _ => none
  | .other => none
end

theorem stepsUnwound_plain (fuel : Nat) (p : Spelled) (hp : p.plain = true) :
    stepsUnwound fuel p = (stepsOf p).map (fun s => (s, indexStep p)) := by
  cases fuel <;> cases p <;> simp_all [Spelled.plain, stepsUnwound]

/-- `*(P + I)` reads as `P[I]`. -/
theorem a_deref_offset_reads_as_the_subscript (o : Offset) (p : Spelled)
    (h : admitted o = true) (hp : p.plain = true) :
    stepsOf (.deref (.offset o true p)) = stepsOf (.index p) := by
  cases p <;> simp_all [Spelled.plain, stepsOf, stepsUnwound, maxOffsetDepth, Option.map_map, Function.comp_def]

/-- `(P + I)[K]` reads as `P[I + K]`: one subscript step on `P`. -/
theorem an_offset_subscript_reads_as_the_subscript (o : Offset) (p : Spelled)
    (h : admitted o = true) (hp : p.plain = true) :
    stepsOf (.index (.offset o true p)) = stepsOf (.index p) := by
  cases p <;> simp_all [Spelled.plain, stepsOf, stepsUnwound, maxOffsetDepth, Option.map_map, Function.comp_def]

/-- `(P + I)->f` reads as `P[I].f` (`indexStep p` followed by `.dot`). -/
theorem an_arrow_offset_reads_as_subscript_dot (o : Offset) (p : Spelled)
    (h : admitted o = true) (hp : p.plain = true) :
    stepsOf (.arrow (.offset o true p)) = stepsOf (.dot (.index p)) := by
  cases p <;> simp_all [Spelled.plain, stepsOf, stepsUnwound, maxOffsetDepth, Option.map_map, Function.comp_def, List.append_assoc]

/-- `*((P + I) + J)` reads as `P[I + J]`. -/
theorem a_nested_offset_reads_as_the_subscript (o1 o2 : Offset) (p : Spelled)
    (h1 : admitted o1 = true) (h2 : admitted o2 = true) (hp : p.plain = true) :
    stepsOf (.deref (.offset o1 true (.offset o2 true p))) = stepsOf (.index p) := by
  cases p <;> simp_all [Spelled.plain, stepsOf, stepsUnwound, maxOffsetDepth, Option.map_map, Function.comp_def]

/-- Nesting `n` identical offsets around `p`. -/
def nestOffsets (o : Offset) (ok : Bool) : Nat → Spelled → Spelled
  | 0, p => p
  | n + 1, p => .offset o ok (nestOffsets o ok n p)

theorem stepsUnwound_over_depth (o : Offset) (ok : Bool) (n : Nat) (p : Spelled) :
    stepsUnwound n (nestOffsets o ok (n + 1) p) = none := by
  induction n with
  | zero => simp [nestOffsets, stepsUnwound]
  | succ k ih =>
    simp only [nestOffsets, stepsUnwound]
    split
    · exact ih
    · rfl

/-- Nesting deeper than `maxOffsetDepth` is refused fail-closed under `*`,
    `[]`, and `->`. -/
theorem an_over_depth_offset_is_refused (o : Offset) (ok : Bool) (p : Spelled) :
    let over := nestOffsets o ok (maxOffsetDepth + 1) p
    stepsOf (.deref over) = none ∧
      stepsOf (.index over) = none ∧
      stepsOf (.arrow over) = none := by
  intro over
  have hu : stepsUnwound (maxOffsetDepth - 1) (nestOffsets o ok maxOffsetDepth p) = none :=
    stepsUnwound_over_depth o ok (maxOffsetDepth - 1) p
  refine ⟨?_, ?_, ?_⟩
  · simp only [over, nestOffsets, stepsOf]
    split
    · simp [hu]
    · rfl
  · simp only [over, nestOffsets, stepsOf]
    split
    · simp [hu]
    · rfl
  · simp only [over, nestOffsets, stepsOf]
    split
    · simp [hu]
    · rfl

/-- The place's decision (rule 10t's table) is the subscript spelling's. -/
theorem the_decision_is_the_subscripts (o : Offset) (p : Spelled) (k : RootKind)
    (h : admitted o = true) (hp : p.plain = true) :
    (stepsOf (.deref (.offset o true p))).map (decidePlace k) =
      (stepsOf (.index p)).map (decidePlace k) := by
  rw [a_deref_offset_reads_as_the_subscript o p h hp]

/-- `(P + I)->f` carries the exact tracked-root decision of `P[I].f`. -/
theorem the_arrow_offset_decision_is_the_subscripts (o : Offset) (p : Spelled) (k : RootKind)
    (h : admitted o = true) (hp : p.plain = true) :
    (stepsOf (.arrow (.offset o true p))).map (decidePlace k) =
      (stepsOf (.dot (.index p))).map (decidePlace k) := by
  rw [an_arrow_offset_reads_as_subscript_dot o p h hp]

/-- A refused offset, or one whose index expression the reader refuses,
    keeps the older refusal under `*`, `[]`, and `->`. -/
theorem a_refused_offset_keeps_the_refusal (o : Offset) (ok : Bool) (p : Spelled)
    (h : admitted o = false ∨ ok = false) :
    stepsOf (.deref (.offset o ok p)) = none ∧
      stepsOf (.index (.offset o ok p)) = none ∧
      stepsOf (.arrow (.offset o ok p)) = none := by
  rcases h with h | h <;> simp [stepsOf, h]

/-- A bare offset is never a place (the reader is asked for a place, not a
    pointer value). -/
theorem a_bare_offset_is_not_a_place (o : Offset) (ok : Bool) (p : Spelled) :
    stepsOf (.offset o ok p) = none := by
  simp [stepsOf]

theorem stepsOf_arrow_plain (b : Spelled) (h : b.plain = true) :
    stepsOf (.arrow b) = (stepsOf b).map (· ++ [.arrow]) := by
  cases b <;> simp_all [Spelled.plain, stepsOf]

theorem stepsOf_index_plain (b : Spelled) (h : b.plain = true) :
    stepsOf (.index b) = (stepsOf b).map (· ++ [indexStep b]) := by
  cases b <;> simp_all [Spelled.plain, stepsOf]

theorem stepsOf_deref_plain (b : Spelled) (h : b.plain = true) :
    stepsOf (.deref b) = (stepsOf b).map (· ++ [derefStep b]) := by
  cases b <;> simp_all [Spelled.plain, stepsOf]

theorem stepsOld_offset (o : Offset) (ok : Bool) (p : Spelled) :
    stepsOld (.offset o ok p) = none := rfl

/-- Every reading the walk made before this rule stands, step for step. -/
theorem every_older_reading_stands (e : Spelled) (s : List Step)
    (h : stepsOld e = some s) : stepsOf e = some s := by
  induction e generalizing s with
  | root k => simpa [stepsOld, stepsOf] using h
  | arrow b ih =>
    simp only [stepsOld, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, rfl⟩ := h
    have hp : b.plain = true := by
      cases b <;> simp_all [Spelled.plain, stepsOld_offset]
    rw [stepsOf_arrow_plain b hp, ih t ht]
    rfl
  | dot b ih =>
    simp only [stepsOld, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, rfl⟩ := h
    simp [stepsOf, ih t ht]
  | index b ih =>
    simp only [stepsOld, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, rfl⟩ := h
    have hp : b.plain = true := by
      cases b <;> simp_all [Spelled.plain, stepsOld_offset]
    rw [stepsOf_index_plain b hp, ih t ht]
    rfl
  | deref b ih =>
    simp only [stepsOld, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, rfl⟩ := h
    have hp : b.plain = true := by
      cases b <;> simp_all [Spelled.plain, stepsOld_offset]
    rw [stepsOf_deref_plain b hp, ih t ht]
    rfl
  | offset o ok p _ => simp [stepsOld] at h
  | other => simp [stepsOld] at h

/-! ## Scalar compound assignment (`Reader::statement`) -/

/-- A compound-assignment destination: a local scalar variable or a place. -/
inductive CompoundDest where
  | scalarLocal
  | place (p : Spelled)
  deriving Repr

/-- `Reader::statement`'s `CompoundAssignOperator` arm: requires both operands
    to be scalar, and reads every place's steps and per-hop obligations. -/
def admitCompoundAssign (lhsScalar rhsScalar : Bool)
    (dest : CompoundDest) (rhs : Spelled) : Option (Option (List Step) × List Step) :=
  if lhsScalar && rhsScalar then
    let lhsSteps : Option (Option (List Step)) :=
      match dest with
      | .scalarLocal => some none
      | .place p => (stepsOf p).map some
    match lhsSteps, stepsOf rhs with
    | some l, some r => some (l, r)
    | _, _ => none
  else none

/-- A non-scalar (e.g. pointer or aggregate) compound assignment is refused. -/
theorem a_pointer_compound_assign_is_refused (rhsScalar : Bool)
    (dest : CompoundDest) (rhs : Spelled) :
    admitCompoundAssign false rhsScalar dest rhs = none := rfl

/-- `s += *(P + I)` reads identically to `s += P[I]`. -/
theorem a_scalar_compound_assign_reads_offset_as_subscript (o : Offset) (p : Spelled)
    (h : admitted o = true) (hp : p.plain = true) :
    admitCompoundAssign true true .scalarLocal (.deref (.offset o true p)) =
      admitCompoundAssign true true .scalarLocal (.index p) := by
  simp [admitCompoundAssign, a_deref_offset_reads_as_the_subscript o p h hp]

/-- The census's two shapes: `*(str + 1)` on a pointer formal and
    `(b->content + b->offset)[0]` read as `str[1]` and `b->content[b->offset]`. -/
theorem the_census_shapes_read :
    stepsOf (.deref (.offset ⟨.add, .pointer, .integer, true⟩ true (.root .pointer))) =
        some [.indexPointer] ∧
      stepsOf (.index (.offset ⟨.add, .pointer, .integer, true⟩ true
        (.arrow (.root .pointer)))) = some [.arrow, .indexPointer] := by
  simp [stepsOf, stepsUnwound, maxOffsetDepth, admitted, side, indexStep, Spelled.hop]

/-- The three K7-OFFSET-RESIDUAL-FORMS shapes: `(b + 1)->n`, `*((s + i) + j)`,
    and `s += *(a + i)` read as `b[1].n`, `s[i + j]`, and `s += a[i]`. -/
theorem the_residual_forms_read :
    let addOff : Offset := ⟨.add, .pointer, .integer, true⟩
    stepsOf (.arrow (.offset addOff true (.root .pointer))) =
        some [.indexPointer, .dot] ∧
      stepsOf (.deref (.offset addOff true (.offset addOff true (.root .pointer)))) =
        some [.indexPointer] ∧
      admitCompoundAssign true true .scalarLocal
        (.deref (.offset addOff true (.root .pointer))) =
        some (none, [.indexPointer]) := by
  simp [admitCompoundAssign, stepsOf, stepsUnwound, maxOffsetDepth, admitted, side,
        indexStep, Spelled.hop]

end QCore.PointerOffsetPlace
