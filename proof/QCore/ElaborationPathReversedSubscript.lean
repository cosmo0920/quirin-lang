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
# Elaboration `path_place` on reversed subscripts (card `ELABORATION-PATH-REVERSED-SUBSCRIPT`)

The abstract model of `crates/qcore-c-gateway/src/elaboration.rs` (`select_subscript_side`,
`subscript_base`, and `path_place`).

## Problem

In Clang's JSON AST (`clang -Xclang -ast-dump=json`), `ArraySubscriptExpr`'s
`inner` array is `[LHS, RHS]` in source order, not `[base, index]`. C11
6.5.2.1p2 permits reversed subscripts `n[p]`, where `LHS` has integer type and
`RHS` has pointer type. Previously `path_place` unconditionally followed
`children(cursor).first()`, which rooted `n[p]` at the integer operand `n` and
missed the pointer base `p` (both on direct path elaboration and on
`address_reads` such as `a[n[p]]`).

## Decision and soundness

`selectBase` requires exactly one pointer operand and one integer operand,
selecting `lhs` for `(pointer, integer)`, `rhs` for `(integer, pointer)`, and
refusing (`none`) every other pair (untyped, ambiguous, both pointers, both
integers). Consequently:

- an integer LHS is never selected as the base (`integer_lhs_never_selected_as_base`);
- any untyped/other operand is refused fail-closed (`other_operand_always_refused`);
- whenever a side is selected, that side is a pointer and the other side is an
  integer (`selected_side_is_pointer`, `selected_other_side_is_integer`);
- `pathPlace` resolves a reversed subscript `idx[base]` to the exact same
  `Place` (same root object, same `indirect` flag, same step list) as
  `base[idx]` (`reversed_subscript_matches_normal_place`);
- a reversed subscript on a pointer or array never roots at the integer LHS
  (`reversed_pointer_subscript_roots_at_pointer`,
  `reversed_array_subscript_roots_at_array`).
-/

namespace QCore.ElaborationPathReversedSubscript

/-- Operand class of one child of an `ArraySubscriptExpr`. -/
inductive SubscriptOperand where
  | pointer
  | integer
  | other
  deriving DecidableEq, Repr

/-- Which child of `[LHS, RHS]` carries the pointer base. -/
inductive SubscriptSide where
  | lhs
  | rhs
  deriving DecidableEq, Repr

/-- Mirrors `elaboration::select_subscript_side`. -/
def selectBase (lhs rhs : SubscriptOperand) : Option SubscriptSide :=
  match lhs, rhs with
  | .pointer, .integer => some .lhs
  | .integer, .pointer => some .rhs
  | _, _ => none

/-- Exhaustive 9-entry decision table mirroring `elaboration::SUBSCRIPT_VECTORS`. -/
def subscriptVectors : List (SubscriptOperand × SubscriptOperand × Option SubscriptSide) := [
  (.pointer, .integer, some .lhs),
  (.integer, .pointer, some .rhs),
  (.pointer, .pointer, none),
  (.integer, .integer, none),
  (.pointer, .other, none),
  (.other, .pointer, none),
  (.integer, .other, none),
  (.other, .integer, none),
  (.other, .other, none)
]

theorem subscript_vectors_hold :
    subscriptVectors.all (fun (l, r, expected) => selectBase l r == expected) = true := by
  decide

theorem normal_selects_lhs :
    selectBase .pointer .integer = some .lhs := rfl

theorem reversed_selects_rhs :
    selectBase .integer .pointer = some .rhs := rfl

theorem both_pointers_refused :
    selectBase .pointer .pointer = none := rfl

theorem both_integers_refused :
    selectBase .integer .integer = none := rfl

/-- An integer LHS is never selected as the subscript base. -/
theorem integer_lhs_never_selected_as_base (rhs : SubscriptOperand) :
    selectBase .integer rhs ≠ some .lhs := by
  cases rhs <;> decide

/-- Any untyped or non-pointer/non-integer operand is refused fail-closed. -/
theorem other_operand_always_refused (op : SubscriptOperand) :
    selectBase .other op = none ∧ selectBase op .other = none := by
  cases op <;> decide

/-- Whenever `selectBase` succeeds, the chosen operand is a pointer. -/
theorem selected_side_is_pointer (lhs rhs : SubscriptOperand) (side : SubscriptSide)
    (h : selectBase lhs rhs = some side) :
    (match side with | .lhs => lhs | .rhs => rhs) = .pointer := by
  cases lhs <;> cases rhs <;> cases side <;> simp [selectBase] at h ⊢

/-- Whenever `selectBase` succeeds, the non-chosen operand is an integer. -/
theorem selected_other_side_is_integer (lhs rhs : SubscriptOperand) (side : SubscriptSide)
    (h : selectBase lhs rhs = some side) :
    (match side with | .lhs => rhs | .rhs => lhs) = .integer := by
  cases lhs <;> cases rhs <;> cases side <;> simp [selectBase] at h ⊢

/-! ## Abstract `path_place` resolution -/

/-- Steps accumulated by `path_place`. -/
inductive PathStep where
  | index
  | deref
  | field (arrow : Bool) (name : String)
  deriving DecidableEq, Repr

/-- Resolved storage place of a path. -/
structure Place where
  root : Nat
  indirect : Bool
  steps : List PathStep
  deriving DecidableEq, Repr

/-- Abstract AST of an lvalue expression fed to `path_place`. -/
inductive PathExpr where
  | declRef (id : Nat)
  | arrayDecay (inner : PathExpr)
  | lvalueCast (inner : PathExpr)
  | subscript (lhs rhs : PathExpr) (lhsClass rhsClass : SubscriptOperand)
  | deref (inner : PathExpr)
  | member (base : PathExpr) (arrow : Bool) (name : String)
  | other
  deriving DecidableEq, Repr

/-- Recursive specification of `elaboration::path_place`. -/
def pathPlaceAux (e : PathExpr) (indirect : Bool) (steps : List PathStep) : Option Place :=
  match e with
  | .declRef id => some ⟨id, indirect, steps⟩
  | .arrayDecay inner => pathPlaceAux inner indirect steps
  | .lvalueCast inner => pathPlaceAux inner true steps
  | .subscript lhs rhs lhsClass rhsClass =>
      match selectBase lhsClass rhsClass with
      | some .lhs => pathPlaceAux lhs indirect (.index :: steps)
      | some .rhs => pathPlaceAux rhs indirect (.index :: steps)
      | none => none
  | .deref inner => pathPlaceAux inner true (.deref :: steps)
  | .member base arrow name => pathPlaceAux base (indirect || arrow) (.field arrow name :: steps)
  | .other => none

def pathPlace (e : PathExpr) : Option Place :=
  pathPlaceAux e false []

/-- C11 6.5.2.1p2 parity: `idx[base]` resolves to the exact same `Place` as `base[idx]`. -/
theorem reversed_subscript_matches_normal_place (base idx : PathExpr) :
    pathPlace (.subscript idx base .integer .pointer) =
      pathPlace (.subscript base idx .pointer .integer) := rfl

/-- A reversed subscript on a pointer variable `p` resolves to root `p` with `indirect = true`,
    never to the integer operand `n`. -/
theorem reversed_pointer_subscript_roots_at_pointer (p n : Nat) (h : p ≠ n) :
    pathPlace (.subscript (.lvalueCast (.declRef n)) (.lvalueCast (.declRef p)) .integer .pointer) =
      some ⟨p, true, [.index]⟩ ∧
    pathPlace (.subscript (.lvalueCast (.declRef n)) (.lvalueCast (.declRef p)) .integer .pointer) ≠
      some ⟨n, true, [.index]⟩ := by
  refine ⟨rfl, ?_⟩
  intro heq
  simp [pathPlace, pathPlaceAux, selectBase] at heq
  exact h heq

/-- A reversed subscript on an array `a` (decayed via `ArrayToPointerDecay`) resolves to root `a`
    with `indirect = false`, matching `a[n]` and never producing `indirect = true` rooted at `n`. -/
theorem reversed_array_subscript_roots_at_array (a n : Nat) :
    pathPlace (.subscript (.lvalueCast (.declRef n)) (.arrayDecay (.declRef a)) .integer .pointer) =
      some ⟨a, false, [.index]⟩ ∧
    pathPlace (.subscript (.lvalueCast (.declRef n)) (.arrayDecay (.declRef a)) .integer .pointer) ≠
      some ⟨n, true, [.index]⟩ := by
  refine ⟨rfl, ?_⟩
  intro heq
  simp [pathPlace, pathPlaceAux, selectBase] at heq

/-- An ambiguous or untyped subscript is refused fail-closed by `pathPlace`. -/
theorem untyped_subscript_refused (lhs rhs : PathExpr) (op : SubscriptOperand) :
    pathPlace (.subscript lhs rhs .other op) = none ∧
    pathPlace (.subscript lhs rhs op .other) = none := by
  cases op <;> exact ⟨rfl, rfl⟩

end QCore.ElaborationPathReversedSubscript
