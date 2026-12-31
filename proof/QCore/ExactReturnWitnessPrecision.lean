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

import QCore.ExactFormalReturn
import QCore.NullTriagePaths

/-!
Card **W48-EXACT-RETURN-WITNESS-PRECISION**: checked generic witness transport
for ignored vs used nonnullable-derived calls in
`crates/qcore-c-gateway/src/null_deref/witness.rs`.

Rule 36's initial fail-closed repair cut any path eagerly at a nonnullable
derived call whose base nullness was unresolved. That prevented false
infeasibility on used derived results (`an_unresolved_exact_alias_base_cannot_make_null_search_infeasible`),
but conservatively cut ignored derived calls (such as `memcpy(location, ...);`
before a subsequent `location[...]` dereference) and lost the base's
allocation-failure NULL witness.

Carrying an unresolved nonnullable-derived result lazily as a distinct
`PtrVal.unresolvedDerived` value separates the two cases cleanly:
- **Ignored derived call**: the returned `PtrVal` is discarded, so the base
  pointer retains its allocation/NULL state and subsequent dereferences of the
  base preserve NULL witness feasibility and precision.
- **Used/bound derived result**: any dereference, nullness test, comparison,
  or chained derived call on `unresolvedDerived` cuts the path as unresolved
  (`"unresolved"`, never `"infeasible"` and never false `Safe`).

What this is not: a proof of Clang AST extraction or of the Rust interpreter
loop (trust boundary 28's correspondence premise).
-/
namespace QCore.ExactReturnWitnessPrecision

/-- Abstract pointer value carried by the NULL witness path search. -/
inductive PtrVal where
  | null (alloc : Bool)
  | nonNull
  | allocOpaque (site : Nat)
  | otherOpaque
  | unresolvedDerived (callee : Nat)
  | uninit
  deriving DecidableEq, Repr

/-- Outcome of judging a target dereference on one path. -/
inductive TargetOutcome where
  | witness (alloc : Bool)
  | nonNullReached
  | unresolved
  | indeterminate
  deriving DecidableEq, Repr

/-- Whether a pointer value is unresolved as a nonnullable-derived base. -/
def isUnresolvedBase (isExact : Bool) : PtrVal → Bool
  | .nonNull => false
  | .null _ => !isExact
  | .allocOpaque _ => true
  | .otherOpaque => true
  | .unresolvedDerived _ => true
  | .uninit => true

/-- Result of a nonnullable derived call (`nullable = false`).
    A known `nonNull` base yields `nonNull`; an exact alias preserves a known
    `null` base; any unresolved base yields a lazy `unresolvedDerived` value
    rather than cutting the path eagerly. -/
def derivedResult (isExact : Bool) (callee : Nat) : PtrVal → PtrVal
  | .nonNull => .nonNull
  | .null alloc => if isExact then .null alloc else .unresolvedDerived callee
  | .allocOpaque _ => .unresolvedDerived callee
  | .otherOpaque => .unresolvedDerived callee
  | .unresolvedDerived _ => .unresolvedDerived callee
  | .uninit => .unresolvedDerived callee

/-- State of `(base, result)` after a derived call whose return value is
    discarded vs bound to a local. -/
structure StepState where
  base : PtrVal
  bound : Option PtrVal
  deriving DecidableEq, Repr

def stepIgnoredDerived (isExact : Bool) (callee : Nat) (base : PtrVal) : StepState :=
  let _ := derivedResult isExact callee base
  { base := base, bound := none }

def stepUsedDerived (isExact : Bool) (callee : Nat) (base : PtrVal) : StepState :=
  { base := base, bound := some (derivedResult isExact callee base) }

/-- Target dereference judgment matching `witness.rs::Run::judge`. -/
def judgeTarget : PtrVal → TargetOutcome
  | .null alloc => .witness alloc
  | .allocOpaque _ => .witness true
  | .nonNull => .nonNullReached
  | .otherOpaque => .nonNullReached
  | .unresolvedDerived _ => .unresolved
  | .uninit => .indeterminate

/-- Nullness test reading: `some true` = non-null, `some false` = null,
    `none` = cuts the path as unresolved. -/
def testPtr : PtrVal → Option Bool
  | .nonNull => some true
  | .null _ => some false
  | .allocOpaque _ => some false
  | .otherOpaque => some false
  | .unresolvedDerived _ => none
  | .uninit => none

/-- Pointer comparison admission: `none` cuts the path as unresolved. -/
def comparePtr (lhs rhs : PtrVal) : Option Bool :=
  match lhs, rhs with
  | .unresolvedDerived _, _ => none
  | _, .unresolvedDerived _ => none
  | .uninit, _ => none
  | _, .uninit => none
  | _, _ => some true

/-- Single-path triage conclusion tied to `QCore.NullTriagePaths.conclude`. -/
def concludePath : TargetOutcome → String
  | .witness _ => QCore.NullTriagePaths.conclude true false true
  | .nonNullReached => QCore.NullTriagePaths.conclude false false true
  | .unresolved => QCore.NullTriagePaths.conclude false false false
  | .indeterminate => "indeterminate"

/-! ## Ignored derived calls: precision and base preservation -/

theorem ignored_derived_preserves_base_ptr (isExact : Bool) (callee : Nat) (base : PtrVal) :
    (stepIgnoredDerived isExact callee base).base = base := by
  rfl

theorem ignored_derived_preserves_allocation_witness (isExact : Bool) (callee site : Nat) :
    let st := stepIgnoredDerived isExact callee (.allocOpaque site)
    judgeTarget st.base = .witness true ∧ concludePath (judgeTarget st.base) = "finding" := by
  exact ⟨rfl, rfl⟩

theorem ignored_derived_preserves_known_null_witness (isExact : Bool) (callee : Nat)
    (alloc : Bool) :
    let st := stepIgnoredDerived isExact callee (.null alloc)
    judgeTarget st.base = .witness alloc ∧ concludePath (judgeTarget st.base) = "finding" := by
  exact ⟨rfl, rfl⟩

theorem ignored_derived_preserves_nonnull_base (isExact : Bool) (callee : Nat) :
    let st := stepIgnoredDerived isExact callee .nonNull
    judgeTarget st.base = .nonNullReached ∧ concludePath (judgeTarget st.base) = "infeasible" := by
  exact ⟨rfl, rfl⟩

/-! ## Used/bound derived results: fail-closed soundness (no false Safe) -/

theorem unresolved_base_yields_unresolved_derived (isExact : Bool) (callee : Nat)
    (base : PtrVal) (h : isUnresolvedBase isExact base = true) :
    derivedResult isExact callee base = .unresolvedDerived callee := by
  cases base <;> cases isExact <;> simp [isUnresolvedBase, derivedResult] at h ⊢

theorem used_unresolved_base_never_infeasible (isExact : Bool) (callee : Nat)
    (base : PtrVal) (h : isUnresolvedBase isExact base = true) :
    let res := derivedResult isExact callee base
    judgeTarget res = .unresolved ∧
    concludePath (judgeTarget res) = "unresolved" ∧
    concludePath (judgeTarget res) ≠ "infeasible" := by
  have hres := unresolved_base_yields_unresolved_derived isExact callee base h
  simp [hres, judgeTarget, concludePath, QCore.NullTriagePaths.conclude]

theorem used_interior_null_base_never_infeasible (callee : Nat) (alloc : Bool) :
    let res := derivedResult false callee (.null alloc)
    judgeTarget res = .unresolved ∧ concludePath (judgeTarget res) ≠ "infeasible" := by
  simp [derivedResult, judgeTarget, concludePath, QCore.NullTriagePaths.conclude]

theorem used_exact_null_base_preserves_null_witness (callee : Nat) (alloc : Bool) :
    let res := derivedResult true callee (.null alloc)
    res = .null alloc ∧ judgeTarget res = .witness alloc ∧
    concludePath (judgeTarget res) = "finding" := by
  exact ⟨rfl, rfl, rfl⟩

theorem used_nonnull_base_preserves_nonnull (isExact : Bool) (callee : Nat) :
    derivedResult isExact callee .nonNull = .nonNull := by
  rfl

theorem used_unresolved_derived_test_cuts (isExact : Bool) (callee : Nat)
    (base : PtrVal) (h : isUnresolvedBase isExact base = true) :
    testPtr (derivedResult isExact callee base) = none := by
  have hres := unresolved_base_yields_unresolved_derived isExact callee base h
  simp [hres, testPtr]

theorem used_unresolved_derived_compare_left_cuts (callee : Nat) (other : PtrVal) :
    comparePtr (.unresolvedDerived callee) other = none := by
  rfl

theorem used_unresolved_derived_compare_right_cuts (other : PtrVal) (callee : Nat) :
    comparePtr other (.unresolvedDerived callee) = none := by
  cases other <;> rfl

theorem chained_derived_preserves_unresolved (isExact1 isExact2 : Bool)
    (callee1 callee2 : Nat) (base : PtrVal) (h : isUnresolvedBase isExact1 base = true) :
    let r1 := derivedResult isExact1 callee1 base
    let r2 := derivedResult isExact2 callee2 r1
    r2 = .unresolvedDerived callee2 ∧ concludePath (judgeTarget r2) ≠ "infeasible" := by
  dsimp only
  rw [unresolved_base_yields_unresolved_derived isExact1 callee1 base h]
  simp [derivedResult, judgeTarget, concludePath, QCore.NullTriagePaths.conclude]

/-! ## Concrete witnesses -/

/-- Ignored derived call (`memcpy(location, ...); location[len] = '/';`):
    the allocation base retains its allocation-failure NULL witness. -/
theorem concrete_ignored_memcpy_allocation_witness :
    let st := stepIgnoredDerived true 1 (.allocOpaque 42)
    st.bound = none ∧
    judgeTarget st.base = .witness true ∧
    concludePath (judgeTarget st.base) = "finding" := by
  decide

/-- Used exact alias over an unresolved external base
    (`p = external(); q = identity(p); return *q;`):
    the dereference concludes `"unresolved"` and never `"infeasible"`. -/
theorem concrete_used_external_exact_alias_negative_control :
    let st := stepUsedDerived true 2 .otherOpaque
    st.bound = some (.unresolvedDerived 2) ∧
    judgeTarget (derivedResult true 2 .otherOpaque) = .unresolved ∧
    concludePath (judgeTarget (derivedResult true 2 .otherOpaque)) = "unresolved" := by
  decide

end QCore.ExactReturnWitnessPrecision
