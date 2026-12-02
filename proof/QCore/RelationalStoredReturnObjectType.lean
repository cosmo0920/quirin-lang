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
# RELATIONAL-STORED-RETURN-OBJECT-TYPE (gateway rule 11r amended, (11))

Rule 11r reads a test of `(NAME = f(…))` — written, produced by (2)'s
stored-return rewrite, or by (10)'s split of a declaration — as a test of
`f`'s returned value. C tests the value stored, converted to `NAME`'s type,
against the constant after the usual arithmetic conversions. This module
models both and proves when they agree
(`crates/qcore-c-gateway/src/relational_object_type.rs`,
`legacy_relational_object_type.rs`).

* **Types by rank.** An integer type is its signedness and its conversion rank
  (`signed char`/`unsigned char` 1 … `long long` 5, `__int128` 6). A data model
  gives each rank a width; C requires the widths to be nondecreasing in rank
  (C11 6.2.5p8), which is all the proofs assume, so they hold on LP64 and
  LLP64 alike (`lp64`, `llp64` satisfy it).
* **Admitted.** `holds r o`: both signed with `o`'s rank at least `r`'s, or
  both unsigned of the same rank. Then every value of `r` converts to `o`
  unchanged (`admitted_conversion_preserves_value`) and every constant test
  of the stored value decides as the test of the returned value
  (`admitted_test_agrees`), so the reading selects the returned value's
  class (`admitted_class_preserved`).
* **Refused, each with a counterexample** for an `int` return on both models:
  `signed char`/`unsigned char` (plain `char` is one of them), `short`,
  `unsigned short`, `unsigned int`, `unsigned long`, `unsigned long long` and
  `_Bool` (`refused_int_objects_have_counterexamples`, `bool_reading_is_unsound`);
  a wider unsigned object for an unsigned return changes a negative constant
  (`wider_unsigned_is_unsound`).
* **One predicate.** `objectVectors` bind `holdsWords` to the Rust predicate
  row for row (`relational_object_type::the_object_vectors_match_the_lean_table`),
  and rule 11r(10)'s declaration check is the same predicate on the specifier
  vectors of `QCore.RelationalInitDeclarator` (`declaration_check_is_shared`).

## What this is not

Conversion to a signed type out of range is implementation-defined in C11
(6.3.1.3p3); `convert` models the modular result Clang gives, and the
counterexamples into signed narrower types rely on it (every refused type
also has a counterexample that is not out of range for unsigned objects).
Faithful Clang types at the call are trust boundary 28.
-/

namespace QCore.RelationalStoredReturnObjectType

/-! ## Integer types and data models -/

structure IntType where
  signed : Bool
  rank : Nat
  deriving DecidableEq, Repr

def int : IntType := ⟨true, 3⟩

/-- A data model: a width (at least 1 bit) per rank, nondecreasing in rank. -/
structure Model where
  width : Nat → Nat
  positive : ∀ r, 1 ≤ width r
  monotone : ∀ a b, a ≤ b → width a ≤ width b

def lp64Width (r : Nat) : Nat :=
  if r ≤ 1 then 8 else if r ≤ 2 then 16 else if r ≤ 3 then 32 else if r ≤ 5 then 64 else 128

def llp64Width (r : Nat) : Nat :=
  if r ≤ 1 then 8 else if r ≤ 2 then 16 else if r ≤ 4 then 32 else if r ≤ 5 then 64 else 128

def lp64 : Model where
  width := lp64Width
  positive := by intro r; unfold lp64Width; repeat' split
                 all_goals omega
  monotone := by
    intro a b h; unfold lp64Width; repeat' split
    all_goals omega

def llp64 : Model where
  width := llp64Width
  positive := by intro r; unfold llp64Width; repeat' split
                 all_goals omega
  monotone := by
    intro a b h; unfold llp64Width; repeat' split
    all_goals omega

def half (m : Model) (t : IntType) : Int := (2 : Int) ^ (m.width t.rank - 1)
def modulus (m : Model) (t : IntType) : Int := (2 : Int) ^ m.width t.rank

theorem modulus_eq (m : Model) (t : IntType) : modulus m t = 2 * half m t := by
  unfold modulus half
  have h := m.positive t.rank
  rw [← Int.pow_succ']
  congr 1
  omega

theorem half_pos (m : Model) (t : IntType) : 0 < half m t := by
  unfold half; exact Int.pow_pos (by decide)

/-- The values of `t` under `m`. -/
def inRange (m : Model) (t : IntType) (v : Int) : Prop :=
  if t.signed then -half m t ≤ v ∧ v < half m t else 0 ≤ v ∧ v < modulus m t

/-- The value `v` has once stored in an object of type `t` (C11 6.3.1.3; the
modular result for an out-of-range signed conversion, as Clang gives). -/
def convert (m : Model) (t : IntType) (v : Int) : Int :=
  if t.signed then (v + half m t) % modulus m t - half m t else v % modulus m t

theorem convert_in_range (m : Model) (t : IntType) (v : Int) (h : inRange m t v) :
    convert m t v = v := by
  unfold convert
  unfold inRange at h
  have hm := modulus_eq m t
  cases hs : t.signed <;> simp only [hs, ↓reduceIte, Bool.false_eq_true] at h ⊢
  · exact Int.emod_eq_of_lt h.1 h.2
  · rw [Int.emod_eq_of_lt (by omega) (by omega)]
    omega

/-! ## The comparison C makes -/

inductive Op where
  | eq | ne | lt | le | gt | ge
  deriving DecidableEq, Repr

def rel : Op → Int → Int → Bool
  | .eq, a, b => a == b
  | .ne, a, b => a != b
  | .lt, a, b => decide (a < b)
  | .le, a, b => decide (a ≤ b)
  | .gt, a, b => decide (a > b)
  | .ge, a, b => decide (a ≥ b)

/-- The `int` constant's value in the comparison with an operand of type `t`
(C11 6.3.1.8): unchanged unless `t` is unsigned of rank at least `int`'s,
where it converts to `t`. -/
def operand (m : Model) (t : IntType) (k : Int) : Int :=
  if !t.signed && 3 ≤ t.rank then k % modulus m t else k

/-- The test `x OP k` of a value `x` of type `t`. -/
def test (m : Model) (t : IntType) (x : Int) (op : Op) (k : Int) : Bool :=
  rel op x (operand m t k)

/-! ## The admitted pairs -/

/-- `relational_object_type::holds_every_value`. -/
def holds (r o : IntType) : Bool :=
  match r.signed, o.signed with
  | true, true => decide (r.rank ≤ o.rank)
  | false, false => decide (r.rank = o.rank)
  | _, _ => false

theorem pow_le_pow {a b : Nat} (h : a ≤ b) : (2 : Int) ^ a ≤ (2 : Int) ^ b := by
  have := Nat.pow_le_pow_right (show 0 < 2 by decide) h
  have h2 : ((2 ^ a : Nat) : Int) ≤ ((2 ^ b : Nat) : Int) := Int.ofNat_le.mpr this
  simpa using h2

theorem admitted_range (m : Model) (r o : IntType) (h : holds r o = true) (v : Int)
    (hv : inRange m r v) : inRange m o v := by
  unfold holds at h
  unfold inRange at hv ⊢
  cases hr : r.signed <;> cases ho : o.signed <;> simp only [hr, ho] at h hv ⊢ <;>
    simp at h hv ⊢
  · -- both unsigned, same rank
    unfold modulus at hv ⊢
    rw [← h]; exact hv
  · -- both signed, wider object
    have hw := m.monotone _ _ h
    have : half m r ≤ half m o := by
      unfold half; exact pow_le_pow (by omega)
    omega

/-- Every value of an admitted return type is stored unchanged. -/
theorem admitted_conversion_preserves_value (m : Model) (r o : IntType)
    (h : holds r o = true) (v : Int) (hv : inRange m r v) : convert m o v = v :=
  convert_in_range m o v (admitted_range m r o h v hv)

/-- The test of the stored value decides every constant comparison as the
test of the returned value. -/
theorem admitted_test_agrees (m : Model) (r o : IntType) (h : holds r o = true)
    (v : Int) (hv : inRange m r v) (op : Op) (k : Int) :
    test m o (convert m o v) op k = test m r v op k := by
  rw [admitted_conversion_preserves_value m r o h v hv]
  unfold holds at h
  unfold test operand
  cases hr : r.signed <;> cases ho : o.signed <;> simp only [hr, ho] at h ⊢ <;> simp at h ⊢
  · have : o = r := by
      cases o; cases r; simp_all
    subst this; rfl

/-- A return-code class: the returned values satisfying `v OP k`. The class
an edge of the stored test selects is the class of the returned value. -/
theorem admitted_class_preserved (m : Model) (o : IntType) (h : holds int o = true)
    (v : Int) (hv : inRange m int v) (op : Op) (k : Int) :
    test m o (convert m o v) op k = rel op v k := by
  rw [admitted_test_agrees m int o h v hv op k]
  rfl

/-! ## The refused objects, each with a counterexample -/

def scharT : IntType := ⟨true, 1⟩
def ucharT : IntType := ⟨false, 1⟩
def shortT : IntType := ⟨true, 2⟩
def ushortT : IntType := ⟨false, 2⟩
def uintT : IntType := ⟨false, 3⟩
def ulongT : IntType := ⟨false, 4⟩
def ullongT : IntType := ⟨false, 5⟩

/-- A counterexample for an `int` return stored in `o` under `m`: a value of
`int` and a constant test the stored value decides otherwise. -/
def Counterexample (m : Model) (o : IntType) : Prop :=
  ∃ v op k, inRange m int v ∧ test m o (convert m o v) op k ≠ test m int v op k

theorem refused_int_objects_have_counterexamples :
    ∀ m ∈ [lp64, llp64], ∀ o ∈ [scharT, ucharT, shortT, ushortT, uintT, ulongT, ullongT],
      holds int o = false ∧ Counterexample m o := by
  intro m hm o ho
  simp only [List.mem_cons, List.not_mem_nil, or_false] at hm ho
  rcases hm with rfl | rfl <;>
  rcases ho with rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
  first
  | exact ⟨by decide, 256, .ne, 0, by
      simp only [inRange, int, half, lp64, llp64, lp64Width, llp64Width]; decide, by decide⟩
  | exact ⟨by decide, 65536, .ne, 0, by
      simp only [inRange, int, half, lp64, llp64, lp64Width, llp64Width]; decide, by decide⟩
  | exact ⟨by decide, -1, .lt, 0, by
      simp only [inRange, int, half, lp64, llp64, lp64Width, llp64Width]; decide, by decide⟩

/-- `_Bool` maps every nonzero value to 1 (C11 6.3.1.2). -/
def convertBool (v : Int) : Int := if v = 0 then 0 else 1

theorem bool_reading_is_unsound :
    rel .lt (convertBool (-1)) 0 ≠ rel .lt (-1) 0 := by decide

/-- A wider unsigned object for an unsigned return: the value is kept but a
negative constant converts to another value (LP64 `unsigned int` returned
into `unsigned long long`, `rc == -1`). -/
theorem wider_unsigned_is_unsound :
    holds uintT ullongT = false ∧ inRange lp64 uintT 4294967295
      ∧ test lp64 ullongT (convert lp64 ullongT 4294967295) .eq (-1)
        ≠ test lp64 uintT 4294967295 .eq (-1) := by
  refine ⟨by decide, ?_, ?_⟩
  · simp [inRange, modulus, uintT, lp64, lp64Width]
  · simp only [test, operand, convert, modulus, uintT, ullongT, lp64, lp64Width]
    decide

/-! ## The spellings: one predicate for both forms -/

/-- The resolved spellings the Rust reader ranks (`RANKED`), as words. -/
def ranked : List (List String × IntType) := [
  (["signed", "char"], ⟨true, 1⟩), (["unsigned", "char"], ⟨false, 1⟩),
  (["short"], ⟨true, 2⟩), (["unsigned", "short"], ⟨false, 2⟩),
  (["int"], ⟨true, 3⟩), (["unsigned", "int"], ⟨false, 3⟩),
  (["long"], ⟨true, 4⟩), (["unsigned", "long"], ⟨false, 4⟩),
  (["long", "long"], ⟨true, 5⟩), (["unsigned", "long", "long"], ⟨false, 5⟩),
  (["__int128"], ⟨true, 6⟩), (["unsigned", "__int128"], ⟨false, 6⟩),
  -- Specifier spellings the lexical declaration reader meets, which
  -- `CTypeId::from_specifiers` normalizes to the ones above.
  (["signed"], ⟨true, 3⟩), (["signed", "int"], ⟨true, 3⟩),
  (["long", "int"], ⟨true, 4⟩), (["long", "long", "int"], ⟨true, 5⟩)
]

/-- `relational_object_type::integer_type`: a top-level `const` ignored. -/
def integerType (ws : List String) : Option IntType :=
  (ranked.find? (fun (s, _) => s == ws.filter (· != "const"))).map (·.2)

/-- `relational_object_type::spellings_hold`. -/
def holdsWords (r o : List String) : Bool :=
  match integerType r, integerType o with
  | some a, some b => holds a b
  | _, _ => false

/-- `relational_object_type::tests::OBJECT_VECTORS`, row for row. -/
def objectVectors : List (List String × List String × Bool) := [
  (["int"], ["int"], true),
  (["int"], ["const", "int"], true),
  (["int"], ["long"], true),
  (["int"], ["long", "long"], true),
  (["int"], ["__int128"], true),
  (["int"], ["char"], false),
  (["int"], ["signed", "char"], false),
  (["int"], ["unsigned", "char"], false),
  (["int"], ["short"], false),
  (["int"], ["unsigned", "short"], false),
  (["int"], ["unsigned", "int"], false),
  (["int"], ["unsigned", "long"], false),
  (["int"], ["unsigned", "long", "long"], false),
  (["int"], ["_Bool"], false),
  (["int"], ["volatile", "int"], false),
  (["int"], ["_Atomic(int)"], false),
  (["int"], ["enum", "e"], false),
  (["int"], ["double"], false),
  (["int"], ["int", "*"], false),
  (["long"], ["int"], false),
  (["long"], ["long", "long"], true),
  (["short"], ["int"], true),
  (["unsigned", "int"], ["unsigned", "int"], true),
  (["unsigned", "int"], ["unsigned", "long"], false),
  (["unsigned", "int"], ["long", "long"], false),
  (["unsigned", "int"], ["int"], false)
]

theorem object_vectors_hold :
    objectVectors.all (fun (r, o, expected) => holdsWords r o == expected) = true := by
  decide

/-- Rule 11r(10)'s specifier set (`legacy_relational_init::SPECIFIERS`). -/
def specifiers : List String := ["const", "int", "long", "signed"]

/-- `legacy_relational_init::admitted_type`: the scanned specifiers, then the
shared predicate against an `int` return. -/
def declarationAdmitted (ss : List String) : Bool :=
  ss.all (specifiers.contains ·) && holdsWords ["int"] ss

/-- The declaration vectors of RELATIONAL-INIT-DECLARATOR
(`QCore.RelationalInitDeclarator.typeVectors`), restated: the declaration
check is the shared predicate on each of them. -/
def declarationVectors : List (List String × Bool) := [
  (["int"], true),
  (["const", "int"], true),
  (["long"], true),
  (["long", "long", "int"], true),
  (["signed"], true),
  (["const"], false),
  ([], false),
  (["unsigned"], false),
  (["unsigned", "int"], false),
  (["char"], false),
  (["short"], false),
  (["volatile", "int"], false),
  (["static", "int"], false),
  (["register", "int"], false),
  (["status_t"], false)
]

theorem declaration_check_is_shared :
    declarationVectors.all (fun (ss, expected) => declarationAdmitted ss == expected)
      = true := by
  decide

end QCore.RelationalStoredReturnObjectType
