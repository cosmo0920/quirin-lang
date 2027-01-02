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
# Custody-carrying descriptor predicate on traversal scalar rules
(card W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE)

Card `W43-INDEX-TRAVERSAL` admitted three scalar-fact rules for declared
non-pointer scalar variables (`TraversalNames::scalars`):

1. **One-sided scalar-fact join** (`AbstractState::join_with_options`):
   joining a target-free binding with an absent binding drops the binding to
   `none` rather than marking it `unknown`.
2. **Unbound scalar copy** (`LegacyInstruction::Alias`): copying an unbound
   declared scalar into a declared scalar leaves the destination unbound with
   no `UnknownAlias` refusal.
3. **Target-free scalar return** (`LegacyInstruction::EscapeIfOwned` and
   `observe_exit`): returning a declared scalar whose binding has no targets
   returns no custody.

Card `W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE` closes the soundness gap
between those three rules and `W43-DESCRIPTOR-RESOURCE-TRACKING`: any `int`
variable identified by the custody-carrying value predicate
(`DescriptorNames`) — whether bound to an opened descriptor, copied from one,
or declared as a descriptor formal — is excluded from `TraversalNames::scalars`
and re-checked by every scalar-fact join, copy, and return admission.

## What this models

* `isCustodyFreeScalar`: `declaredScalar && !isDescriptorName`.
* `joinOneSided`: the one-sided branch of `AbstractState::join_with_options`.
* `scalarCopy`: the unbound-copy branch of `LegacyInstruction::Alias`.
* `scalarReturn`: the `scalar_fact` branch of `EscapeIfOwned` / `observe_exit`.
* `combineTraversal`: the recursive CFG combination (`legacy_recursion.rs`),
  which takes the union of `descriptor_names` and the intersection of
  `scalars` excluding `descriptor_names`.

Faithful C declaration / descriptor-name extraction and Rust–Lean
correspondence remain review premises (trust boundary 28).
-/

namespace QCore.IndexTraversalDescriptorPredicate

/-- `TraversalNames::is_custody_free_scalar` in Rust: a declared scalar that
does not satisfy the custody-carrying value predicate (`descriptor_names`). -/
def isCustodyFreeScalar (declaredScalar isDescriptorName : Bool) : Bool :=
  declaredScalar && !isDescriptorName

/-- Minimal abstract pointer binding fields consulted by the scalar-fact
join, copy, and return rules. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  deriving DecidableEq, Repr

/-- Generic one-sided join arm of `AbstractState::join_with_options`:
an absent side widens the present binding to `unknown = true, mayBeNull = true`. -/
def genericOneSidedJoin (b : Binding) : Binding :=
  { b with unknown := true, mayBeNull := true }

/-- One-sided join of `AbstractState::join_with_options` with the
`W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE` guard. -/
def joinOneSided (declaredScalar isDescriptorName : Bool)
    (lhs rhs : Option Binding) : Option Binding :=
  let oneSidedScalarFact :=
    isCustodyFreeScalar declaredScalar isDescriptorName &&
      match lhs, rhs with
      | some p, none => p.targets.isEmpty
      | none, some p => p.targets.isEmpty
      | _, _ => false
  if oneSidedScalarFact then
    none
  else
    match lhs, rhs with
    | some p, none => some (genericOneSidedJoin p)
    | none, some p => some (genericOneSidedJoin p)
    | some p, some _ => some p
    | none, none => none

/-- The `LegacyInstruction::Alias` scalar-copy arm with the
`W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE` guard.
Returns `(destinationBinding, emitsUnknownAlias)`. -/
def scalarCopy (destDeclared destDescriptor srcDeclared srcDescriptor : Bool)
    (src : Option Binding) : Option Binding × Bool :=
  match src with
  | some b => (some b, false)
  | none =>
      if isCustodyFreeScalar destDeclared destDescriptor &&
          isCustodyFreeScalar srcDeclared srcDescriptor then
        (none, false)
      else
        (none, true)

/-- Outcome of `EscapeIfOwned` / `observe_exit` scalar-fact admission. -/
inductive ReturnOutcome where
  | noCustody
  | escapeOrRefuse
  deriving DecidableEq, Repr

/-- The `scalar_fact` guard of `EscapeIfOwned` and `observe_exit`. -/
def scalarReturn (declaredScalar isDescriptorName : Bool)
    (src : Option Binding) : ReturnOutcome :=
  match src with
  | none => .noCustody
  | some p =>
      if isCustodyFreeScalar declaredScalar isDescriptorName && p.targets.isEmpty then
        .noCustody
      else
        .escapeOrRefuse

/-- Fail-closed recursive combination of traversal scalar/descriptor flags
(`legacy_recursion.rs`): `descriptor_names` are unioned and `scalars` are
intersected and filtered against the combined `descriptor_names`. -/
def combineTraversal (s1 d1 s2 d2 : Bool) : Bool × Bool :=
  let d := d1 || d2
  let s := s1 && s2 && !d
  (s, d)

/-! ## Core predicate theorems -/

theorem descriptor_never_custody_free_scalar (declared : Bool) :
    isCustodyFreeScalar declared true = false := by
  cases declared <;> rfl

theorem non_descriptor_declared_scalar_is_custody_free :
    isCustodyFreeScalar true false = true := rfl

/-! ## Scalar-fact join soundness -/

theorem descriptor_one_sided_join_left_never_drops (declared : Bool) (p : Binding) :
    joinOneSided declared true (some p) none = some (genericOneSidedJoin p) := by
  cases declared <;> rfl

theorem descriptor_one_sided_join_right_never_drops (declared : Bool) (p : Binding) :
    joinOneSided declared true none (some p) = some (genericOneSidedJoin p) := by
  cases declared <;> rfl

theorem descriptor_target_free_join_marks_unknown (declared : Bool) (u m : Bool) :
    joinOneSided declared true (some ⟨[], u, m⟩) none = some ⟨[], true, true⟩ := by
  cases declared <;> rfl

theorem ordinary_scalar_one_sided_target_free_join_drops (u m : Bool) :
    joinOneSided true false (some ⟨[], u, m⟩) none = none ∧
      joinOneSided true false none (some ⟨[], u, m⟩) = none :=
  ⟨rfl, rfl⟩

theorem targeted_binding_one_sided_join_never_drops (declared isDesc : Bool)
    (site : Nat) (rest : List Nat) (u m : Bool) :
    joinOneSided declared isDesc (some ⟨site :: rest, u, m⟩) none =
      some ⟨site :: rest, true, true⟩ := by
  cases declared <;> cases isDesc <;> rfl

/-! ## Scalar copy soundness -/

theorem descriptor_unbound_copy_refuses_as_source
    (destDecl destDesc srcDecl : Bool) :
    (scalarCopy destDecl destDesc srcDecl true none).2 = true := by
  cases destDecl <;> cases destDesc <;> cases srcDecl <;> rfl

theorem descriptor_unbound_copy_refuses_as_dest
    (destDecl srcDecl srcDesc : Bool) :
    (scalarCopy destDecl true srcDecl srcDesc none).2 = true := by
  cases destDecl <;> cases srcDecl <;> cases srcDesc <;> rfl

theorem ordinary_scalar_unbound_copy_admitted :
    scalarCopy true false true false none = (none, false) := rfl

theorem bound_copy_preserves_binding
    (destDecl destDesc srcDecl srcDesc : Bool) (b : Binding) :
    scalarCopy destDecl destDesc srcDecl srcDesc (some b) = (some b, false) := rfl

/-! ## Scalar return soundness -/

theorem descriptor_return_never_treated_as_no_custody (declared : Bool) (p : Binding) :
    scalarReturn declared true (some p) = .escapeOrRefuse := by
  cases declared <;> rfl

theorem descriptor_target_free_return_refuses_custody_free_shortcut
    (declared u m : Bool) :
    scalarReturn declared true (some ⟨[], u, m⟩) = .escapeOrRefuse := by
  cases declared <;> rfl

theorem ordinary_scalar_target_free_return_is_no_custody (u m : Bool) :
    scalarReturn true false (some ⟨[], u, m⟩) = .noCustody := rfl

theorem targeted_binding_return_never_no_custody (declared isDesc : Bool)
    (site : Nat) (rest : List Nat) (u m : Bool) :
    scalarReturn declared isDesc (some ⟨site :: rest, u, m⟩) = .escapeOrRefuse := by
  cases declared <;> cases isDesc <;> rfl

/-! ## Recursive combination soundness -/

theorem recursion_combination_preserves_descriptor_exclusion
    (s1 d1 s2 d2 : Bool) (h : d1 = true ∨ d2 = true) :
    let (s, d) := combineTraversal s1 d1 s2 d2
    d = true ∧ s = false ∧ isCustodyFreeScalar s d = false := by
  rcases h with rfl | rfl <;> cases s1 <;> cases s2 <;>
    first | (cases d2 <;> decide) | (cases d1 <;> decide)

end QCore.IndexTraversalDescriptorPredicate
