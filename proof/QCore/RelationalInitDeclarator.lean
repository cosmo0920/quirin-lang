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
# RELATIONAL-INIT-DECLARATOR (gateway rule 11r amended, (10))

Rule 11r reads `T rc; rc = f(…); if (rc OP K)` as the test of the call. This
card reads the initialized declaration `T rc = f(…); if (rc OP K)` the same
way, by splitting it into the assignment form first
(`crates/qcore-c-gateway/src/legacy_relational_init.rs`).

* **The two spellings are one program.** A statement language with a call
  that records its evaluation in a trace: an initialized declaration executes
  exactly as the bare declaration followed by the assignment, so every
  program containing one has the same final store and trace (on every branch)
  as the program with the split (`declaration_is_assignment`,
  `split_program_equivalent`). The call is evaluated once in both
  (`call_evaluated_once`).
* **The stored value is the returned value.** For an admitted type (a signed
  integer type at least as wide as `int`) the conversion of an `int` result is
  the identity, so a test of the object selects the returned value's class
  (`admitted_type_preserves_int`); an unsigned object changes `rc < 0`
  (`unsigned_reading_is_unsound`) and a `char` one `rc != 0`
  (`char_reading_is_unsound`), so neither is admitted.
* **The admitted declarations.** `admittedType` is the Rust specifier check;
  `typeVectors` bind it (`legacy_relational_init.rs`,
  `the_type_vectors_match_the_lean_table`).

## What this is not

A model of the reading's equivalence, not of C's full declaration grammar:
the admitted token shape (one plain declarator, the call as the whole
initializer, the test the next statement) is the Rust matcher's, pinned by
its unit and fixture tests. That the callee returns `int` is the disposition's
own premise (`-> i32` declared, or rule 11r(4)'s `int` helper).
-/

namespace QCore.RelationalInitDeclarator

/-! ## A statement language with traced calls -/

/-- An expression: a call of `f` returning the oracle value `v`, or a literal. -/
inductive Expr where
  | call (f : String) (v : Int)
  | lit (k : Int)
  deriving DecidableEq, Repr

/-- The store (a variable's value, `none` while indeterminate) and the trace
of evaluated calls. -/
structure State where
  store : String → Option Int
  trace : List String

def State.set (s : State) (x : String) (v : Option Int) : State :=
  { s with store := fun y => if y = x then v else s.store y }

/-- Evaluate an expression: its value and the state after its calls. -/
def eval (s : State) : Expr → Int × State
  | .call f v => (v, { s with trace := s.trace ++ [f] })
  | .lit k => (k, s)

inductive Stmt where
  /-- `T x;` or `T x = e;` -/
  | decl (x : String) (init : Option Expr)
  /-- `x = e;` -/
  | assign (x : String) (e : Expr)
  /-- `if (x != k) t else e` -/
  | ifne (x : String) (k : Int) (t e : List Stmt)

mutual
def exec (s : State) : Stmt → State
  | .decl x none => s.set x none
  | .decl x (some e) => let (v, s') := eval s e; s'.set x (some v)
  | .assign x e => let (v, s') := eval s e; s'.set x (some v)
  | .ifne x k t e =>
      if s.store x ≠ some k then execList s t else execList s e
def execList (s : State) : List Stmt → State
  | [] => s
  | st :: rest => execList (exec s st) rest
end

theorem execList_append (s : State) (p q : List Stmt) :
    execList s (p ++ q) = execList (execList s p) q := by
  induction p generalizing s with
  | nil => simp [execList]
  | cons st rest ih => simp [execList, ih]

theorem set_set (s : State) (x : String) (a b : Option Int) :
    (s.set x a).set x b = s.set x b := by
  cases s
  simp only [State.set, State.mk.injEq, and_true]
  funext y
  by_cases h : y = x <;> simp [h]

/-- `T x = e;` executes exactly as `T x; x = e;`. -/
theorem declaration_is_assignment (s : State) (x : String) (e : Expr) :
    exec s (.decl x (some e)) = execList s [.decl x none, .assign x e] := by
  cases e <;> simp [exec, execList, eval, State.set] <;>
    (funext y; by_cases h : y = x <;> simp [h])

/-- Every program containing the declaration, on every branch, ends in the
same store and trace as the program with the split. -/
theorem split_program_equivalent (s : State) (pre post : List Stmt) (x : String)
    (e : Expr) :
    execList s (pre ++ .decl x (some e) :: post)
      = execList s (pre ++ .decl x none :: .assign x e :: post) := by
  rw [execList_append, execList_append]
  simp only [execList]
  rw [declaration_is_assignment]
  simp [execList]

/-- The call is evaluated once in either spelling. -/
theorem call_evaluated_once (s : State) (x f : String) (v : Int) :
    (exec s (.decl x (some (.call f v)))).trace = s.trace ++ [f]
      ∧ (execList s [.decl x none, .assign x (.call f v)]).trace = s.trace ++ [f] := by
  simp [exec, execList, eval, State.set]

/-- After either spelling the object holds the returned value, which the
next test reads. -/
theorem the_object_holds_the_returned_value (s : State) (x f : String) (v : Int) :
    (exec s (.decl x (some (.call f v)))).store x = some v := by
  simp [exec, eval, State.set]

/-! ## The admitted types -/

/-- The object types the matcher can meet. -/
inductive CType where
  | int | long | unsigned | char | typedefName
  deriving DecidableEq, Repr

/-- The value an `int` result `v` has once stored (as by assignment,
C11 6.5.16.1p2, 6.3.1.3), for a 32-bit `int`, an 8-bit signed `char` and a
32-bit `unsigned`; a typedef name may stand for any of them. -/
def convert : CType → Int → Int
  | .int, v => v
  | .long, v => v
  | .unsigned, v => v % 4294967296
  | .char, v => (v + 128) % 256 - 128
  | .typedefName, v => (v + 128) % 256 - 128

def isInt (v : Int) : Prop := -2147483648 ≤ v ∧ v < 2147483648

/-- The types the Rust check admits. -/
def admitted : CType → Bool
  | .int | .long => true
  | _ => false

theorem admitted_type_preserves_int (t : CType) (h : admitted t = true) (v : Int) :
    convert t v = v := by
  cases t <;> simp_all [admitted, convert]

theorem unsigned_reading_is_unsound :
    ∃ v, isInt v ∧ decide (v < 0) ≠ decide (convert .unsigned v < 0) :=
  ⟨-1, by unfold isInt; decide, by decide⟩

theorem char_reading_is_unsound :
    ∃ v, isInt v ∧ decide (v ≠ 0) ≠ decide (convert .char v ≠ 0) :=
  ⟨256, by unfold isInt; decide, by decide⟩

/-! ## The specifier check -/

def specifiers : List String := ["const", "int", "long", "signed"]

/-- `legacy_relational_init::admitted_type`. -/
def admittedType (ss : List String) : Bool :=
  !ss.isEmpty && ss.all (specifiers.contains ·) && ss.any (· != "const")

def typeVectors : List (List String × Bool) := [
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

theorem type_vectors_hold :
    typeVectors.all (fun (ss, expected) => admittedType ss == expected) = true := by
  decide

end QCore.RelationalInitDeclarator
