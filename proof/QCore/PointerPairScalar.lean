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

import QCore.PointerOffsetPlace

/-!
# The integer an operator over two pointers yields (card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 5, rule 78a)

The abstract rule implemented by `crates/qcore-c-gateway/src/pointer_pair_scalar.rs`
and its hook in `typed_access_path.rs` (`Reader::expression`).

## The C fact

C11 6.5.6p9 defines `P - Q` for two pointers into one array object only, as the
difference of their subscripts; 6.5.8p6, 6.5.9p3 and 6.5.3.3p5 give `P < Q`,
`P == Q` and `!P` the values 0 and 1. A pointer is rule 78's: an object and an
offset. The difference is a function of the two offsets
(`a_difference_names_no_object`), and adding it back rebuilds a pointer into
the object `Q` already points into (`a_difference_rebuilds_the_subtrahends_object`),
so an integer so made hands on no identity the program could not name. A null
operand has no object: `P - (char *)0` would be `P`'s address made an integer,
so the table refuses it (`a_difference_with_null_is_refused`).

## The rule

The operands are pointer loads with the loads' own obligations. The statement
is admitted exactly when the table admits the operand classes and every load's
root is live (`Outcome`); a released root is decided as it is for the pointer
load alone (`a_released_root_is_never_admitted`), and the statement changes no
custody (`the_statement_changes_no_custody`).

## What this is not

Faithful Clang extraction (operand types, cast kinds, the null constant), the
rebinding closure and the Rust-Lean correspondence are review premises (trust
boundary 28); the shared vectors (`QCore.Vectors.PointerPairScalarVectors`)
bind the Rust table mechanically. That both
operands of an executed difference lie in one array is C's constraint on the
program, not a fact this rule proves; bounds are outside the property.
-/

namespace QCore.PointerPairScalar

open QCore.PointerOffsetPlace (Ptr add)

/-! ## The C fact -/

/-- `P - Q` (C11 6.5.6p9): defined within one object only. -/
def diff (p q : Ptr) : Option Int :=
  if p.object = q.object then some (p.offset - q.offset) else none

/-- The same position in another object. -/
def moved (o : Nat) (p : Ptr) : Ptr := ⟨o, p.offset⟩

/-- Wherever the one array lies, its difference is the same integer. -/
theorem a_difference_names_no_object (p q : Ptr) (h : p.object = q.object) (o : Nat) :
    diff (moved o p) (moved o q) = diff p q := by
  simp [diff, moved, h]

/-- `Q + (P - Q)` is `P`, in `Q`'s own object. -/
theorem a_difference_rebuilds_the_subtrahends_object (p q : Ptr) (d : Int)
    (h : diff p q = some d) : add q d = p ∧ (add q d).object = q.object := by
  unfold diff at h
  split at h
  · next same =>
    cases h
    cases p; cases q
    simp_all [add]
    omega
  · cases h

/-- Any pointer rebuilt from a difference stays in the object it is added to. -/
theorem an_offset_never_changes_the_object (r : Ptr) (d : Int) :
    (add r d).object = r.object := rfl

/-! ## The operand table (`admitted`) -/

inductive Operator where
  | difference
  | comparison
  deriving DecidableEq, Repr

inductive Operand where
  | load
  | null
  | other
  deriving DecidableEq, Repr

def admitted : Operator → Operand → Operand → Bool
  | _, .load, .load => true
  | .comparison, .load, .null => true
  | .comparison, .null, .load => true
  | _, _, _ => false

theorem a_difference_with_null_is_refused (o : Operand) :
    admitted .difference o .null = false ∧ admitted .difference .null o = false := by
  cases o <;> simp [admitted]

/-- Every admitted pair reads at least one pointer from memory. -/
theorem an_admitted_pair_holds_a_load (op : Operator) (l r : Operand)
    (h : admitted op l r = true) : l = .load ∨ r = .load := by
  cases op <;> cases l <;> cases r <;> simp_all [admitted]

theorem an_other_operand_is_refused (op : Operator) (o : Operand) :
    admitted op .other o = false ∧ admitted op o .other = false := by
  cases op <;> cases o <;> simp [admitted]

/-! ## The statement -/

inductive Life where
  | live
  | released
  | unproved
  deriving DecidableEq, Repr

/-- The custody state: each root's life. -/
abbrev State := Nat → Life

inductive Outcome where
  | admitted (after : State)
  | useAfterRelease
  | unresolved
  | keepsTheRefusal

/-- The pointer load's own decision on one root. -/
def loadRoot (s : State) (root : Nat) : Life := s root

/-- The statement: the table first, then every root its loads read. -/
def statement (op : Operator) (l r : Operand) (roots : List Nat) (s : State) : Outcome :=
  if admitted op l r then
    if roots.any (fun root => loadRoot s root == .released) then .useAfterRelease
    else if roots.all (fun root => loadRoot s root == .live) then .admitted s
    else .unresolved
  else .keepsTheRefusal

theorem the_statement_changes_no_custody (op : Operator) (l r : Operand) (roots : List Nat)
    (s after : State) (h : statement op l r roots s = .admitted after) : after = s := by
  unfold statement at h
  split at h
  · split at h
    · cases h
    · split at h
      · cases h; rfl
      · cases h
  · cases h

/-- Every root an admitted statement reads is live: a released, escaped or
otherwise unproved one never is admitted. -/
theorem an_admitted_statement_reads_live_roots (op : Operator) (l r : Operand)
    (roots : List Nat) (s after : State) (h : statement op l r roots s = .admitted after) :
    ∀ root ∈ roots, s root = .live := by
  unfold statement at h
  split at h
  · split at h
    · cases h
    · split at h
      · next all => simpa [loadRoot, List.all_eq_true] using all
      · cases h
  · cases h

theorem a_released_root_is_never_admitted (op : Operator) (l r : Operand) (roots : List Nat)
    (s after : State) (root : Nat) (mem : root ∈ roots) (dead : s root = .released) :
    statement op l r roots s ≠ .admitted after := by
  intro h
  have := an_admitted_statement_reads_live_roots op l r roots s after h root mem
  rw [dead] at this
  cases this

/-- What the table refuses keeps the older refusal, whatever the state. -/
theorem a_refused_pair_keeps_the_refusal (op : Operator) (l r : Operand) (roots : List Nat)
    (s : State) (h : admitted op l r = false) : statement op l r roots s = .keepsTheRefusal := by
  simp [statement, h]

end QCore.PointerPairScalar
