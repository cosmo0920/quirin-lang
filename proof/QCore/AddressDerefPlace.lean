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

import QCore.ScalarStatementForms
import QCore.VerdictSemigroup

/-!
# Reading `*(&X)` as the named object `X` (card SCALAR-FORMS-ADDRESS-DEREF-PLACE)

Formalizes the C11 6.5.3.2p3 equivalence (`*&E` is `E`) implemented by
`crates/qcore-c-gateway/src/address_deref_place.rs` and wired into
`typed_access_path.rs` and `legacy_scalar_statement_forms.rs`.

## What is proved

* **Address-dereference equivalence.** `*(&X)` with optional parentheses and
  qualifier-only pointer conversions (and nested `*(&(*(&X)))`) reads as the
  exact named object `X`, inheriting `X`'s own storage/type class and carrying
  no pointer-dereference obligation (`address_deref_reads_as_named_object`,
  `address_deref_parens_and_qualifier_cast`, `address_deref_nested`,
  `address_deref_has_no_deref_obligation`).
* **Fail-closed negative controls.** Pointer arithmetic inside `*`
  (`*(&X + k)`), type-punning casts, byte-view/typed-view casts, `volatile`
  or `_Atomic` casts, and `const`-stripping casts are all refused
  (`pointer_arith_inside_deref_refused`, `type_punning_cast_refused`,
  `byte_view_cast_refused`, `volatile_cast_refused`,
  `const_removed_cast_refused`).
* **Bare pointer dereference preserved.** `*(p)` (no `&`) is never rewritten
  into a named object; it remains a real pointer dereference carrying a
  dereference obligation (`bare_pointer_deref_not_rewritten`,
  `bare_pointer_deref_needs_obligation`).
* **Non-scalar classes stay refused.** When `X` is a pointer, `volatile`,
  `static`, shadowed, aggregate, or protected formal, `*(&X)` inherits that
  exact class and is refused for scalar store lowering — never treated as a
  custody-free scalar store (`non_scalar_named_object_refused`,
  `pointer_object_address_deref_refused`).
* **Sound lowering and frame preservation.** An admitted scalar `*(&X) = v`
  lowers to `forget X`, refines the concrete scalar store, and leaves pointer
  bindings and owed custody unchanged (`scalar_address_deref_store_refines_forget`,
  `scalar_address_deref_preserves_frame`). A refused place keeps its `Unknown`
  verdict (`refused_place_never_safe`).
-/

namespace QCore.AddressDerefPlace

open QCore.ScalarStatementForms
open QCore.VerdictSemigroup (V fold)

/-- Pointer cast categories considered between `*` and `&`. -/
inductive CastKind where
  | qualifierOnly
  | volatileAdded
  | volatileRemoved
  | atomicQual
  | constRemoved
  | typePunning
  | byteView
  | typedView
  | other
  deriving DecidableEq, Repr

/-- Only a qualifier-only pointer conversion (same unqualified object/character
pointee type, no `volatile`/`_Atomic`, never stripping `const`) is transparent. -/
def castAdmitted : CastKind → Bool
  | .qualifierOnly => true
  | _ => false

/-- Abstract syntax of place expressions inspected by the typed reader. -/
inductive PlaceExpr where
  | named (x : Nat) (cls : Destination)
  | paren (e : PlaceExpr)
  | deref (e : PlaceExpr)
  | addr (e : PlaceExpr)
  | cast (ck : CastKind) (e : PlaceExpr)
  | ptrArith (base : PlaceExpr) (offset : Int)
  deriving DecidableEq, Repr

/-- Peel zero or more parentheses. -/
def peelParens : PlaceExpr → PlaceExpr
  | .paren e => peelParens e
  | e => e

/-- Peel parentheses and admitted qualifier-only pointer conversions between `*` and `&`. -/
def peelBetween : PlaceExpr → Option PlaceExpr
  | .paren e => peelBetween e
  | .cast ck e => if castAdmitted ck then peelBetween e else none
  | e => some e

/-- Rust `address_deref_place::unwrap_named_object`:
peels `*(&X)` (with optional parentheses and qualifier-only pointer casts,
including nested `*(&(*(&X)))`, bounded by `fuel`) to `(X, X's class)`. -/
def unwrapNamedObjectAux : Nat → PlaceExpr → Option (Nat × Destination)
  | 0, _ => none
  | fuel + 1, e =>
      match peelParens e with
      | .deref inner =>
          match peelBetween inner with
          | some (.addr target) =>
              match peelParens target with
              | .named x cls => some (x, cls)
              | next@(.deref _) => unwrapNamedObjectAux fuel next
              | _ => none
          | _ => none
      | _ => none

def unwrapNamedObject (e : PlaceExpr) : Option (Nat × Destination) :=
  unwrapNamedObjectAux 8 e

/-- Result of reading a place expression in the typed reader. -/
inductive PlaceReading where
  | namedObject (x : Nat) (cls : Destination)
  | pointerDeref (base : Nat)
  | refused
  deriving DecidableEq, Repr

/-- The typed reader's place reading:
1. If `unwrapNamedObject` succeeds, return `.namedObject x cls` (no dereference).
2. Else if the bare node is a named object, return `.namedObject x cls`.
3. Else if the bare node is a dereference of a pointer variable `*(p)` (no `&`),
   return `.pointerDeref p`.
4. Otherwise refuse. -/
def readPlace (e : PlaceExpr) : PlaceReading :=
  match unwrapNamedObject e with
  | some (x, cls) => .namedObject x cls
  | none =>
      match peelParens e with
      | .named x cls => .namedObject x cls
      | .deref inner =>
          match peelParens inner with
          | .named p .pointer => .pointerDeref p
          | _ => .refused
      | _ => .refused

/-- Whether the reading imposes a pointer-dereference obligation. -/
def needsDerefObligation : PlaceReading → Bool
  | .namedObject _ _ => false
  | .pointerDeref _ => true
  | .refused => false

/-- Lower a scalar store to a read place: only a `.namedObject x .scalarObject`
lowers to `Instr.forget x` with no dereference obligation. Every non-scalar
named object (pointer, volatile, static, shadowed, aggregate, protected formal)
and every refused place returns `none`. -/
def lowerNamedScalarStore : PlaceReading → Option Instr
  | .namedObject x .scalarObject => some (.forget x)
  | _ => none

/-! ## Positive theorems: C11 6.5.3.2p3 equivalence -/

theorem address_deref_reads_as_named_object (x : Nat) (cls : Destination) :
    readPlace (.deref (.addr (.named x cls))) = .namedObject x cls := rfl

theorem address_deref_parens_and_qualifier_cast (x : Nat) (cls : Destination) :
    readPlace (.paren (.deref (.cast .qualifierOnly (.paren (.addr (.paren (.named x cls))))))) =
      .namedObject x cls := rfl

theorem address_deref_nested (x : Nat) (cls : Destination) :
    readPlace (.deref (.paren (.addr (.paren (.deref (.paren (.addr (.named x cls)))))))) =
      .namedObject x cls := rfl

theorem address_deref_has_no_deref_obligation (x : Nat) (cls : Destination) :
    needsDerefObligation (readPlace (.deref (.paren (.addr (.named x cls))))) = false := rfl

theorem unwrap_implies_no_deref_obligation {e : PlaceExpr} {x : Nat} {cls : Destination}
    (h : unwrapNamedObject e = some (x, cls)) :
    readPlace e = .namedObject x cls ∧ needsDerefObligation (readPlace e) = false := by
  simp [readPlace, h, needsDerefObligation]

/-! ## Negative controls: fail-closed refusals -/

theorem pointer_arith_inside_deref_refused (x : Nat) (cls : Destination) (k : Int) :
    readPlace (.deref (.ptrArith (.addr (.named x cls)) k)) = .refused := rfl

theorem type_punning_cast_refused (x : Nat) (cls : Destination) :
    readPlace (.deref (.cast .typePunning (.paren (.addr (.named x cls))))) = .refused := rfl

theorem byte_view_cast_refused (x : Nat) (cls : Destination) :
    readPlace (.deref (.cast .byteView (.paren (.addr (.named x cls))))) = .refused := rfl

theorem volatile_cast_refused (x : Nat) (cls : Destination) :
    readPlace (.deref (.cast .volatileAdded (.paren (.addr (.named x cls))))) = .refused ∧
    readPlace (.deref (.cast .volatileRemoved (.paren (.addr (.named x cls))))) = .refused :=
  ⟨rfl, rfl⟩

theorem const_removed_cast_refused (x : Nat) (cls : Destination) :
    readPlace (.deref (.cast .constRemoved (.paren (.addr (.named x cls))))) = .refused := rfl

theorem bare_pointer_deref_not_rewritten (p : Nat) :
    readPlace (.deref (.paren (.named p .pointer))) = .pointerDeref p := rfl

theorem bare_pointer_deref_needs_obligation (p : Nat) :
    needsDerefObligation (readPlace (.deref (.paren (.named p .pointer)))) = true := rfl

theorem non_scalar_named_object_refused (x : Nat) (cls : Destination)
    (h : cls ≠ .scalarObject) :
    lowerNamedScalarStore (readPlace (.deref (.paren (.addr (.named x cls))))) = none := by
  cases cls <;> first | exact absurd rfl h | rfl

theorem pointer_object_address_deref_refused (x : Nat) (form : Form) (v : ValueClass) :
    lowerNamedScalarStore (readPlace (.deref (.paren (.addr (.named x .pointer))))) = none ∧
    decide form .pointer v = some .pointerDestination :=
  ⟨rfl, rfl⟩

/-! ## Soundness and frame preservation -/

theorem scalar_address_deref_store_refines_forget (x : Nat) (σ : State) (v : Int) :
    lowerNamedScalarStore (readPlace (.deref (.paren (.addr (.named x .scalarObject))))) =
      some (.forget x) ∧
    Run (.forget x) σ { σ with scalars := upd σ.scalars x v } :=
  ⟨rfl, Run.forget x σ v⟩

theorem scalar_address_deref_preserves_frame (x : Nat) {σ τ : State}
    (h : Run (.forget x) σ τ) :
    τ.bindings = σ.bindings ∧ τ.owed = σ.owed :=
  run_preserves_frame h

theorem refused_place_never_safe (rest : List V) :
    fold (V.unknown :: rest) ≠ V.safe :=
  a_declined_statement_is_never_safe rest

end QCore.AddressDerefPlace
