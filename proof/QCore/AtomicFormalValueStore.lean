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
# Scalar `_Atomic` formal-value store routing (card CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER)

Gateway rule 11i (`crates/qcore-c-gateway/src/legacy_atomic_route.rs`).

When the lexical classifier names `*a = v` (or `*a = 0`) as an indirect-place
out-parameter candidate (`Alias` / `Clear` on `*a`) instead of `Unknown`,
`atomic_routed_statement` consults `classify_qualified_with` and
`lower_qualified_store`:

* Non-`_Atomic` indirect stores pass through untouched (`non_atomic_out_parameter_unchanged`).
* A direct scalar `_Atomic` store of a neutral scalar formal/local, literal, or
  enumerator (`*a = v`, `*a = 2`, `*a = 0`) lowers to the same dereference +
  write-frame obligation (`IndirectScalarAccess`), so it is `Safe` iff the
  pointer base is valid and non-null.
* Pointer-valued `_Atomic` stores (`_Atomic(void *) *a; *a = p;`), tracked
  descriptors, non-direct atomic objects (union/bitfield/cast), and freed or
  unchecked-nullable `_Atomic` pointer bases are never `Safe`.
-/

namespace QCore.AtomicFormalValueStore

/-- What the lexical classifier produced before statement fallback rule 11i. -/
inductive BaseInstruction where
  | unknownOther
  | indirectOutAlias
  | indirectOutClear
  | otherAdmitted
deriving DecidableEq, Repr

/-- Whether the AST destination lvalue carries an `_Atomic` qualifier. -/
inductive PlaceQualifier where
  | atomicQualified
  | nonAtomic
deriving DecidableEq, Repr

/-- The pointee/object shape checked by `classify_qualified_with` and
`atomic_object_pointer`. -/
inductive ObjectPointeeClass where
  | directScalarAtomicPointee
  | pointerAtomicPointee
  | unionOrBitfieldOrCast
  | nonPointerOrOther
deriving DecidableEq, Repr

/-- The stored value shape checked by `classify_qualified_with` and
`neutral_value_with`. -/
inductive StoreValueClass where
  | scalarLiteral
  | scalarFormalOrLocal
  | scalarEnum
  | pointerValue
  | trackedDescriptor
  | opaqueOrAggregate
deriving DecidableEq, Repr

/-- Abstract custody state of the dereferenced pointer base `a`. -/
inductive BasePointerState where
  | validNonNull
  | freed
  | uncheckedNullable
deriving DecidableEq, Repr

/-- Decision returned by `atomic_routed_statement` for a qualified store. -/
inductive RouteDecision where
  | routedScalarStore
  | refusedNamedAtomic
  | passThroughUnchanged
deriving DecidableEq, Repr

/-- Custody verdict after transfer checks the base pointer's dereference
obligation. -/
inductive CustodyVerdict where
  | safe
  | unsafe_
  | unknown
deriving DecidableEq, Repr

/-- Positive neutral-scalar value test (`neutral_value_with`). -/
def isNeutralScalarValue : StoreValueClass → Bool
  | .scalarLiteral => true
  | .scalarFormalOrLocal => true
  | .scalarEnum => true
  | .pointerValue => false
  | .trackedDescriptor => false
  | .opaqueOrAggregate => false

/-- Whether rule 11i inspects this base instruction. -/
def hookConsiders : BaseInstruction → Bool
  | .unknownOther => true
  | .indirectOutAlias => true
  | .indirectOutClear => true
  | .otherAdmitted => false

/-- Rule 11i routing decision for a qualified store statement. -/
def routeQualifiedStore
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass) : RouteDecision :=
  if !hookConsiders base then
    .passThroughUnchanged
  else
    match qual with
    | .nonAtomic => .passThroughUnchanged
    | .atomicQualified =>
      match pointee with
      | .directScalarAtomicPointee =>
        if isNeutralScalarValue val then
          .routedScalarStore
        else
          .refusedNamedAtomic
      | .pointerAtomicPointee => .refusedNamedAtomic
      | .unionOrBitfieldOrCast => .refusedNamedAtomic
      | .nonPointerOrOther => .refusedNamedAtomic

/-- Custody verdict produced by transfer on a routed or refused atomic store.
Non-atomic pass-throughs are left to the existing out-parameter check (modeled
as `unknown` without an out-parameter contract). -/
def evalVerdict
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass)
    (ptrState : BasePointerState) : CustodyVerdict :=
  match routeQualifiedStore base qual pointee val with
  | .routedScalarStore =>
    match ptrState with
    | .validNonNull => .safe
    | .freed => .unsafe_
    | .uncheckedNullable => .unsafe_
  | .refusedNamedAtomic => .unknown
  | .passThroughUnchanged => .unknown

/-- A scalar `_Atomic` store of a scalar formal (`*a = v`) through a direct
scalar atomic pointer formal routes to `routedScalarStore`. -/
theorem scalar_formal_atomic_store_routed :
    routeQualifiedStore
      .indirectOutAlias
      .atomicQualified
      .directScalarAtomicPointee
      .scalarFormalOrLocal = .routedScalarStore := rfl

/-- On a direct scalar `_Atomic` pointee, storing a scalar formal (`*a = v`)
produces the exact same route decision and custody verdict as storing a literal
(`*a = 2`). -/
theorem scalar_formal_matches_literal_store (ptrState : BasePointerState) :
    routeQualifiedStore
      .indirectOutAlias .atomicQualified .directScalarAtomicPointee .scalarFormalOrLocal
    = routeQualifiedStore
      .unknownOther .atomicQualified .directScalarAtomicPointee .scalarLiteral
    ∧ evalVerdict
      .indirectOutAlias .atomicQualified .directScalarAtomicPointee .scalarFormalOrLocal ptrState
    = evalVerdict
      .unknownOther .atomicQualified .directScalarAtomicPointee .scalarLiteral ptrState := by
  cases ptrState <;> exact ⟨rfl, rfl⟩

/-- A pointer-valued `_Atomic` store is never `safe`. -/
theorem pointer_valued_atomic_store_never_safe
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (ptrState : BasePointerState) :
    evalVerdict base qual pointee .pointerValue ptrState ≠ .safe := by
  cases base <;> cases qual <;> cases pointee <;> cases ptrState <;> decide

/-- A store through an `_Atomic(T *) *` pointer-pointee object is never `safe`. -/
theorem pointer_pointee_atomic_store_never_safe
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (val : StoreValueClass)
    (ptrState : BasePointerState) :
    evalVerdict base qual .pointerAtomicPointee val ptrState ≠ .safe := by
  cases base <;> cases qual <;> cases val <;> cases ptrState <;> decide

/-- Storing a tracked descriptor through an `_Atomic` pointer is never `safe`. -/
theorem tracked_descriptor_atomic_store_never_safe
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (ptrState : BasePointerState) :
    evalVerdict base qual pointee .trackedDescriptor ptrState ≠ .safe := by
  cases base <;> cases qual <;> cases pointee <;> cases ptrState <;> decide

/-- Storing through a freed `_Atomic` pointer base is never `safe`. -/
theorem freed_atomic_base_never_safe
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass) :
    evalVerdict base qual pointee val .freed ≠ .safe := by
  cases base <;> cases qual <;> cases pointee <;> cases val <;> decide

/-- Storing through an unchecked-nullable `_Atomic` pointer base is never `safe`. -/
theorem unchecked_nullable_atomic_base_never_safe
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass) :
    evalVerdict base qual pointee val .uncheckedNullable ≠ .safe := by
  cases base <;> cases qual <;> cases pointee <;> cases val <;> decide

/-- Non-atomic out-parameter stores (`Alias` / `Clear` on a non-`_Atomic`
place) are always passed through untouched. -/
theorem non_atomic_out_parameter_unchanged
    (base : BaseInstruction)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass) :
    routeQualifiedStore base .nonAtomic pointee val = .passThroughUnchanged := by
  cases base <;> rfl

/-- Soundness characterization: `evalVerdict` is `safe` only when the store is
`_Atomic`-qualified on a direct scalar pointee, stores a neutral scalar value,
and dereferences a valid non-null base pointer. -/
theorem safe_requires_valid_scalar_direct_atomic
    (base : BaseInstruction)
    (qual : PlaceQualifier)
    (pointee : ObjectPointeeClass)
    (val : StoreValueClass)
    (ptrState : BasePointerState)
    (h : evalVerdict base qual pointee val ptrState = .safe) :
    qual = .atomicQualified
    ∧ pointee = .directScalarAtomicPointee
    ∧ isNeutralScalarValue val = true
    ∧ ptrState = .validNonNull := by
  cases base <;> cases qual <;> cases pointee <;> cases val <;> cases ptrState <;>
    simp_all [evalVerdict, routeQualifiedStore, hookConsiders, isNeutralScalarValue]

end QCore.AtomicFormalValueStore
