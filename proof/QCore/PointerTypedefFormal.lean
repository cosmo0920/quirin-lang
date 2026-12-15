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
# A formal declared through a pointer typedef to a scalar (card FQ-22, gateway rule 68a)

The abstract rule implemented by `crates/qcore-c-gateway/src/pointer_typedef_formal.rs`
and its hook in `typed_field_access.rs::read_parameters`.

The declaration reader gives each formal one element answer
(W43-INDIRECT-ACCESS-GENERAL): `SCALAR * name` points at a scalar element,
`SCALAR name [N]` is a scalar array, and every other declaration has none.
It read that answer from the specifier list and the declarator alone, so a
formal `A name` with `typedef SPEC * A;` had none where `SPEC * name` has one.

C11 6.7.8p3: a typedef name is a synonym for the type it names. Where every
typedef declaration of `A` in the unit is `typedef SPEC * A;` with one `SPEC`,
a formal declared exactly `A name` (no qualifier, no `*`, no array) has type
`SPEC *`. The model proves that rule 68a's reading through the agreeing alias
gives exactly the element the spelled declaration gets, that a disagreeing
alias, a qualified, starred or array formal and a non-scalar pointee give
nothing (the reader's earlier answer), and that an admitted reading names only
the pointer element.

Every consumer of the element answer (the index traversal, the subscript and
arithmetic readers, the typed roots) reads nothing else of the declaration
that differs between the two spellings: the declared type is `Opaque` under
both. So the reading admits nothing the spelled form does not.

## What this is not

A model of the lexical reader or of Clang. The Rust decision
(`formal_scalar_element`) is bound to the `decision-vectors/1` rows of
`tests/vectors/pointer_typedef_formal.vectors.json`
(`QCore.Vectors.PointerTypedefFormalVectors`); faithful tokenisation is trust
boundary 28.
-/

namespace QCore.PointerTypedefFormal

/-- A specifier list's class, as the shared classifier answers it. -/
inductive Spec where
  | scalar
  | struct (tag : Nat)
  | void
  | unresolved
  deriving DecidableEq, Repr

/-- A spelled declaration: its specifier class, its star count and its array
dimension count. -/
structure Decl where
  spec : Spec
  stars : Nat
  dims : Nat
  deriving DecidableEq, Repr

/-- The element answer of the declaration reader. -/
inductive Element where
  /-- `SCALAR * name`. -/
  | pointer
  /-- `SCALAR name [N]`. -/
  | array
  deriving DecidableEq, Repr

/-- The reader on a spelled declaration (`scalar_element`). -/
def element (d : Decl) : Option Element :=
  if d.spec = .scalar then
    if d.stars = 1 ∧ d.dims = 0 then some .pointer
    else if d.stars = 0 ∧ d.dims = 1 then some .array
    else none
  else none

/-- What the unit's typedef declarations of one alias say: every one agrees on
`typedef SPEC * A;` (`some SPEC`) or not (`none`). -/
abbrev AliasFact := Option Spec

/-- A formal spelled through the alias: whether its specifier list is the
alias alone (no qualifier or storage class), and its own stars and
dimensions. -/
structure AliasFormal where
  plain : Bool
  stars : Nat
  dims : Nat
  deriving DecidableEq, Repr

/-- The formal's own shape admits the reading: the alias alone, no `*`, no
array. -/
def plainShape (f : AliasFormal) : Bool :=
  f.plain && f.stars == 0 && f.dims == 0

/-- Rule 68a: the element of a formal spelled through the alias. -/
def elementAlias (fact : AliasFact) (f : AliasFormal) : Option Element :=
  match fact with
  | some spec => if plainShape f then element ⟨spec, 1, 0⟩ else none
  | none => none

/-- The synonym reading: an agreeing alias formal `A name` gets exactly the
element `SPEC * name` gets. -/
theorem an_agreeing_alias_formal_is_its_pointer_spelling (spec : Spec) :
    elementAlias (some spec) ⟨true, 0, 0⟩ = element ⟨spec, 1, 0⟩ := by
  simp [elementAlias, plainShape]

/-- A disagreeing (or non-single-pointer) alias reads nothing. -/
theorem a_disagreeing_alias_reads_nothing (f : AliasFormal) :
    elementAlias none f = none := rfl

/-- A qualified or storage-classed formal reads nothing. -/
theorem a_qualified_formal_reads_nothing (fact : AliasFact) (stars dims : Nat) :
    elementAlias fact ⟨false, stars, dims⟩ = none := by
  cases fact <;> simp [elementAlias, plainShape]

/-- A pointer to the alias, or an array of it, reads nothing. -/
theorem a_starred_or_array_formal_reads_nothing (fact : AliasFact) (f : AliasFormal)
    (h : f.stars ≠ 0 ∨ f.dims ≠ 0) : elementAlias fact f = none := by
  cases fact with
  | none => rfl
  | some spec =>
      rcases h with h | h <;> simp [elementAlias, plainShape, h]

/-- A record, `void` or unresolved pointee reads nothing. -/
theorem a_non_scalar_pointee_reads_nothing (spec : Spec) (h : spec ≠ .scalar)
    (f : AliasFormal) : elementAlias (some spec) f = none := by
  cases hp : plainShape f <;> simp [elementAlias, element, hp, h]

/-- An admitted reading is only ever the pointer element. -/
theorem an_admitted_reading_is_the_pointer_element (fact : AliasFact) (f : AliasFormal)
    (e : Element) (h : elementAlias fact f = some e) : e = .pointer := by
  cases fact with
  | none => simp [elementAlias] at h
  | some spec =>
      cases hp : plainShape f <;> cases spec <;>
        simp [elementAlias, element, hp] at h <;> exact h.symm

/-- Rule 68a's decision on the Rust's terms (`formal_scalar_element`). -/
def admits (agreeing plainFormal scalarPointee : Bool) : Bool :=
  agreeing && plainFormal && scalarPointee

/-- The decision fails closed: it admits only when every premise holds. -/
theorem the_decision_fails_closed (a p s : Bool) (h : admits a p s = true) :
    a = true ∧ p = true ∧ s = true := by
  cases a <;> cases p <;> cases s <;> simp [admits] at h ⊢

/-- The decision is the model's: on an alias fact and a formal, the Rust's
three premises admit exactly when the model reads the pointer element. -/
theorem the_decision_is_the_models (fact : AliasFact) (f : AliasFormal) :
    (elementAlias fact f = some .pointer) ↔
      admits fact.isSome (plainShape f) (fact == some .scalar) = true := by
  cases fact with
  | none => simp [elementAlias, admits]
  | some spec =>
      cases hp : plainShape f <;> cases spec <;> simp [elementAlias, element, admits, hp]

end QCore.PointerTypedefFormal
