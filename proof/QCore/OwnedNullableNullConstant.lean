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
# A null pointer constant at an owned nullable position (card FQ-25, rule 122)

Follow-up OWNED-NULLABLE-NULL-CONSTANT-ACTUAL. Contract specification §C04.2:
`resource_owned(p, nullable)` requires live tracked custody at `p` "unless
modeled NULL under `nullable`". The gateway read only a place actual there, so
`onig_search(reg, s, e, s, e, 0, 0)` and `((void *) 0)` were refused although
the position is nullable.

`crates/qcore-c-gateway/src/owned_null_constant.rs` (`read_position`,
`null_positions`) reads such an actual as **no object**: a heap position
declared `resource_owned(p, nullable)`, which no other clause of the
declaration names (no kind, no result, owner, container, counted-user, link,
confined-write, interior or failure-use clause) of a callee the plain
function map declares under its own name, whose actual is one of
§C04.5.1's spellings of the pointer literal `0` (`0`, an integer suffix,
matched parentheses, the exact `(void *)` cast). The position then checks
nothing and moves nothing (it is read as `resource_borrowed`). Every other
position and actual is read as before.

## What is proved

* The reading admits only that one combination
  (`no_object_only_at_a_plain_nullable_owned_null_constant`), and it is a
  strict widening of the old check (`every_old_admission_stands`): a nonnull
  position, a named position and every other actual keep their old outcome
  (`a_nonnull_position_is_unchanged`, `a_named_position_is_unchanged`,
  `another_actual_is_unchanged`).
* It is sound against the callee's precondition: a null pointer meets
  `resource_owned(p, nullable)` and never `resource_owned(p, nonnull)`
  (`a_no_object_reading_meets_the_requirement`,
  `null_never_meets_a_nonnull_requirement`).
* It moves no obligation: the admitted position's effect is the identity on
  the resource state (`a_no_object_reading_changes_no_obligation`).

## What this is not

That the §C04.5.1 spellings denote the null pointer (C11 6.3.2.3p3) is a
premise of the structural recogniser in the Rust
(`legacy_literal_premise.rs`, `null_pointer_constant_spelling`), pinned by
its unit tests (trust boundary 28), and so is the correspondence of this
model to the gateway, maintained by review and by the shared decision vectors
(`crates/qcore-c-gateway/tests/vectors/owned_null_constant.vectors.json`).
-/

namespace QCore.OwnedNullableNullConstant

/-- The declared mode of the position. -/
inductive PositionMode where
  | ownedNullable
  | ownedNonnull
  | otherMode
  deriving DecidableEq, Repr

/-- The actual, as the structural recogniser classes it. -/
inductive ActualClass where
  | nullConstant
  | other
  deriving DecidableEq, Repr

/-- How the position is read. -/
inductive Reading where
  | noObject
  | asBefore
  deriving DecidableEq, Repr

/-- One position: its mode, whether a kind or any other clause names it (a
minted callee's positions, whose extra clauses live outside the custody
contract, count as named), and the actual's class. -/
structure PositionInput where
  mode : PositionMode
  named : Bool
  actual : ActualClass
  deriving DecidableEq, Repr

/-- `owned_null_constant::read_position`. -/
def readPosition (i : PositionInput) : Reading :=
  match i.mode, i.named, i.actual with
  | .ownedNullable, false, .nullConstant => .noObject
  | _, _, _ => .asBefore

/-- The gateway's check at the position: the old outcome `old`, unless the
position is read as no object, which checks nothing. -/
def check (i : PositionInput) (old : Bool) : Bool :=
  match readPosition i with
  | .noObject => true
  | .asBefore => old

theorem no_object_only_at_a_plain_nullable_owned_null_constant (i : PositionInput)
    (h : readPosition i = .noObject) :
    i.mode = .ownedNullable ∧ i.named = false ∧ i.actual = .nullConstant := by
  rcases i with ⟨m, n, a⟩
  cases m <;> cases n <;> cases a <;> simp_all [readPosition]

theorem every_old_admission_stands (i : PositionInput) (old : Bool) (h : old = true) :
    check i old = true := by
  unfold check; split <;> simp [h]

theorem a_new_admission_is_a_no_object_reading (i : PositionInput) (old : Bool)
    (hnew : check i old = true) (hold : old = false) : readPosition i = .noObject := by
  unfold check at hnew
  split at hnew
  · assumption
  · simp_all

theorem a_nonnull_position_is_unchanged (i : PositionInput) (old : Bool)
    (h : i.mode = .ownedNonnull) : check i old = old := by
  rcases i with ⟨m, n, a⟩
  subst h
  simp [check, readPosition]

theorem a_named_position_is_unchanged (i : PositionInput) (old : Bool)
    (h : i.named = true) : check i old = old := by
  rcases i with ⟨m, n, a⟩
  simp only at h
  subst h
  cases m <;> cases a <;> simp [check, readPosition]

theorem another_actual_is_unchanged (i : PositionInput) (old : Bool)
    (h : i.actual = .other) : check i old = old := by
  rcases i with ⟨m, n, a⟩
  simp only at h
  subst h
  cases m <;> cases n <;> simp [check, readPosition]

/-- What a pointer actual denotes at the call. -/
inductive Value where
  | null
  | object (live : Bool)
  deriving DecidableEq, Repr

/-- `resource_owned(p, n)`'s callee precondition (§C04.2): NULL only under
`nullable`, otherwise a live object. -/
def ownedRequirement (nullable : Bool) : Value → Bool
  | .null => nullable
  | .object live => live

/-- Premise (trust boundary 28): a §C04.5.1 spelling denotes the null
pointer; nothing is assumed of any other actual. -/
def denotes : ActualClass → Value → Prop
  | .nullConstant, v => v = .null
  | .other, _ => True

theorem a_no_object_reading_meets_the_requirement (i : PositionInput)
    (h : readPosition i = .noObject) (v : Value) (hv : denotes i.actual v) :
    i.mode = .ownedNullable ∧ ownedRequirement true v = true := by
  obtain ⟨hm, _, ha⟩ := no_object_only_at_a_plain_nullable_owned_null_constant i h
  rw [ha] at hv
  simp only [denotes] at hv
  subst hv
  exact ⟨hm, rfl⟩

theorem null_never_meets_a_nonnull_requirement : ownedRequirement false .null = false := rfl

/-- An abstract resource state: each tracked site and its status. -/
abbrev State := List (Nat × Nat)

/-- The position's effect on the state: an owned position and a no-object
reading both check and never move custody. -/
def effect : Reading → State → State
  | .noObject, s => s
  | .asBefore, s => s

theorem a_no_object_reading_changes_no_obligation (s : State) :
    effect .noObject s = s := rfl

end QCore.OwnedNullableNullConstant
