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
# Per-variable counter and pointer step classification in unreadable functions
(Card W43-INDEX-TRAVERSAL-STEP-UNTYPED)

Models the per-variable `StepVarClass` side table in
`crates/qcore-c-gateway/src/typed_field_access.rs` (`FunctionTypes::step_vars`,
`step_is_scalar`, `step_pointer_kind`) and the step recognisers in
`crates/qcore-c-gateway/src/index_traversal.rs` (`counter_step`,
`pointer_step_untyped`):

1. **Per-variable step classification**: cleanly declared non-`volatile`,
   non-`_Atomic` scalar variables (arithmetic, `enum`, typedef'd scalar such as
   `size_t`/`uint32_t`/`ssize_t`, or defining `enum` typedef) and single-level
   pointers (`const` or `restrict` qualified `SCALAR *` or `struct T *`) remain
   classifiable even when an unrelated sibling declaration in the same function
   is opaque or unreadable (so `FunctionTypes::is_readable()` stays `false` for
   all shared consumers).
2. **Fail-closed poisoning and exclusions**:
   - Any conflicting redeclaration poisons the variable name to `unreadable`.
   - `void *`, multi-star pointers (`char **`), `volatile`/`_Atomic` variables
     or pointers, unions, and opaque/unreadable declarations classify as
     `unreadable` and are never admitted.
   - Arrays (`SCALAR a[N]`) may act as `source` in `p = a + k`, never as an
     in-place stepped destination.
   - Tracked descriptors and protected formals are never admitted as counter
     steps.
   - Stepping the sole name of a live tracked allocation is refused in transfer.
-/

namespace QCore.IndexTraversalStepUntyped

/-- Qualifier appearing on a declaration specifier or after `*` in a pointer
declarator. -/
inductive StepQualifier where
  | qualConst
  | qualRestrict
  | qualUnderRestrict
  | qualDoubleUnderRestrict
  | qualVolatile
  | qualAtomic
  | qualOther
  deriving DecidableEq, Repr

/-- Mirrors `IGNORED_SPECIFIERS` / `ADMITTED_POINTER_QUALIFIERS` vs
`REJECTING_QUALIFIERS` (`volatile`, `_Atomic`). -/
def admittedStepQualifier : StepQualifier → Bool
  | .qualConst => true
  | .qualRestrict => true
  | .qualUnderRestrict => true
  | .qualDoubleUnderRestrict => true
  | .qualVolatile => false
  | .qualAtomic => false
  | .qualOther => false

/-- Specifier class resolved by `TypedAccessModel` for step classification. -/
inductive SpecKind where
  | arithmetic
  | enumSpec
  | typedefScalar
  | definingEnumTypedef
  | namedStruct
  | voidSpec
  | unionSpec
  | opaqueSpec
  deriving DecidableEq, Repr

/-- Whether `spec` is a scalar specifier (mirrors `step_scalar_type_name`). -/
def isScalarSpec : SpecKind → Bool
  | .arithmetic => true
  | .enumSpec => true
  | .typedefScalar => true
  | .definingEnumTypedef => true
  | .namedStruct => false
  | .voidSpec => false
  | .unionSpec => false
  | .opaqueSpec => false

/-- Mirrors `typed_field_access::StepVarClass`. -/
inductive StepVarClass where
  | scalar
  | scalarPointer
  | recordPointer
  | scalarArray
  | unreadable
  deriving DecidableEq, Repr

/-- Mirrors `typed_field_access::classify_step_var`. -/
def classifyStepVar
    (spec : SpecKind)
    (stars : Nat)
    (isArray : Bool)
    (dims : Nat)
    (quals : List StepQualifier) : StepVarClass :=
  if !quals.all admittedStepQualifier then
    .unreadable
  else if isArray then
    if stars == 0 && dims == 1 && isScalarSpec spec then
      .scalarArray
    else
      .unreadable
  else
    match stars with
    | 0 =>
        if isScalarSpec spec then .scalar else .unreadable
    | 1 =>
        if isScalarSpec spec then
          .scalarPointer
        else if spec == .namedStruct then
          .recordPointer
        else
          .unreadable
    | _ => .unreadable

/-- Mirrors `typed_field_access::record_step_var`: conflicting redeclarations
poison the name to `.unreadable`. -/
def mergeStepVarClass (existing incoming : StepVarClass) : StepVarClass :=
  if existing == incoming then existing else .unreadable

/-- Whether a variable class is steppable in place as a pointer
(mirrors `index_traversal::steppable_untyped`). -/
def isSteppablePointer : StepVarClass → Bool
  | .scalarPointer => true
  | .recordPointer => true
  | _ => false

/-- Whether a variable class is a valid pointer-step source
(mirrors `FunctionTypes::step_pointer_kind(source).is_some()`). -/
def isPointerSource : StepVarClass → Bool
  | .scalarPointer => true
  | .recordPointer => true
  | .scalarArray => true
  | _ => false

/-- Admission predicate for `counter_step` (`i++`, `++i`, `i--`, `--i`,
`i += E`, `i -= E`) lowered to `ForgetScalar`. -/
def admitCounterStep
    (varClass : StepVarClass)
    (isDescriptor : Bool)
    (isProtectedFormal : Bool)
    (offsetPureScalar : Bool) : Bool :=
  (varClass == .scalar) && !isDescriptor && !isProtectedFormal && offsetPureScalar

/-- Admission predicate for `pointer_step_untyped` (`P++`, `P += E`,
`P = Q ± E`, `T * P = Q ± E`) lowered to `PointerStep` and checked by transfer. -/
def admitPointerStep
    (destClass : StepVarClass)
    (sourceClass : StepVarClass)
    (offsetPureScalar : Bool)
    (formalPermitted : Bool)
    (losesSoleTrackedName : Bool) : Bool :=
  isSteppablePointer destClass
    && isPointerSource sourceClass
    && offsetPureScalar
    && formalPermitted
    && !losesSoleTrackedName

/-- Abstract custody map over tracked allocation sites. -/
structure CustodyMap where
  live : Nat → Bool

/-- An admitted counter step forgets only scalar facts and preserves every
tracked site's custody liveness. -/
def transferCounterStep
    (varClass : StepVarClass)
    (isDescriptor isProtectedFormal offsetPureScalar : Bool)
    (c : CustodyMap) : Option CustodyMap :=
  if admitCounterStep varClass isDescriptor isProtectedFormal offsetPureScalar then
    some c
  else
    none

/-- An admitted pointer step derives an interior pointer without losing any
live allocation's sole name, preserving every tracked site's custody liveness. -/
def transferPointerStep
    (destClass sourceClass : StepVarClass)
    (offsetPureScalar formalPermitted losesSoleTrackedName : Bool)
    (c : CustodyMap) : Option CustodyMap :=
  if admitPointerStep destClass sourceClass offsetPureScalar formalPermitted losesSoleTrackedName then
    some c
  else
    none

/-! ## Decision vectors -/

def classifyVectors : List (SpecKind × Nat × Bool × Nat × List StepQualifier × StepVarClass) :=
  [ (.arithmetic, 0, false, 0, [], .scalar)
  , (.typedefScalar, 0, false, 0, [], .scalar)
  , (.definingEnumTypedef, 0, false, 0, [], .scalar)
  , (.arithmetic, 1, false, 0, [.qualConst], .scalarPointer)
  , (.arithmetic, 1, false, 0, [.qualConst, .qualRestrict], .scalarPointer)
  , (.namedStruct, 1, false, 0, [.qualRestrict], .recordPointer)
  , (.arithmetic, 0, true, 1, [], .scalarArray)
  , (.voidSpec, 1, false, 0, [], .unreadable)
  , (.arithmetic, 2, false, 0, [], .unreadable)
  , (.arithmetic, 0, false, 0, [.qualVolatile], .unreadable)
  , (.arithmetic, 0, false, 0, [.qualAtomic], .unreadable)
  , (.arithmetic, 1, false, 0, [.qualVolatile], .unreadable)
  , (.unionSpec, 1, false, 0, [], .unreadable)
  , (.opaqueSpec, 0, false, 0, [], .unreadable) ]

theorem classify_vectors_hold :
    classifyVectors.all (fun (s, st, arr, d, qs, exp) =>
      classifyStepVar s st arr d qs == exp) = true := by
  decide

def counterStepVectors : List (StepVarClass × Bool × Bool × Bool × Bool) :=
  [ (.scalar, false, false, true, true)
  , (.scalar, true, false, true, false)
  , (.scalar, false, true, true, false)
  , (.scalar, false, false, false, false)
  , (.scalarPointer, false, false, true, false)
  , (.unreadable, false, false, true, false) ]

theorem counter_step_vectors_hold :
    counterStepVectors.all (fun (vc, d, pf, off, exp) =>
      admitCounterStep vc d pf off == exp) = true := by
  decide

def pointerStepVectors : List (StepVarClass × StepVarClass × Bool × Bool × Bool × Bool) :=
  [ (.scalarPointer, .scalarPointer, true, true, false, true)
  , (.scalarPointer, .scalarArray, true, true, false, true)
  , (.recordPointer, .recordPointer, true, true, false, true)
  , (.unreadable, .unreadable, true, true, false, false)
  , (.scalarArray, .scalarArray, true, true, false, false)
  , (.scalar, .scalar, true, true, false, false)
  , (.scalarPointer, .scalarPointer, true, true, true, false)
  , (.scalarPointer, .scalarPointer, false, true, false, false)
  , (.scalarPointer, .scalarPointer, true, false, false, false) ]

theorem pointer_step_vectors_hold :
    pointerStepVectors.all (fun (dst, src, off, fp, ls, exp) =>
      admitPointerStep dst src off fp ls == exp) = true := by
  decide

/-! ## Soundness and fail-closed theorems -/

theorem void_pointer_never_steppable
    (stars : Nat) (isArray : Bool) (dims : Nat) (qs : List StepQualifier) :
    classifyStepVar .voidSpec stars isArray dims qs = .unreadable := by
  unfold classifyStepVar
  cases hq : qs.all admittedStepQualifier <;> cases isArray <;>
    (cases stars with
      | zero => simp [isScalarSpec]
      | succ n => cases n <;> simp [isScalarSpec])

theorem double_pointer_never_steppable
    (spec : SpecKind) (stars : Nat) (isArray : Bool) (dims : Nat)
    (qs : List StepQualifier) (h : stars ≥ 2) :
    classifyStepVar spec stars isArray dims qs = .unreadable := by
  obtain ⟨k, rfl⟩ := Nat.exists_eq_add_of_le h
  unfold classifyStepVar
  cases hq : qs.all admittedStepQualifier <;> cases isArray <;>
    simp [Nat.add_comm]

theorem volatile_rejected
    (spec : SpecKind) (stars : Nat) (isArray : Bool) (dims : Nat)
    (qs : List StepQualifier) (h : .qualVolatile ∈ qs) :
    classifyStepVar spec stars isArray dims qs = .unreadable := by
  have hall : qs.all admittedStepQualifier = false := by
    rw [List.all_eq_false]
    exact ⟨.qualVolatile, h, by decide⟩
  simp [classifyStepVar, hall]

theorem atomic_rejected
    (spec : SpecKind) (stars : Nat) (isArray : Bool) (dims : Nat)
    (qs : List StepQualifier) (h : .qualAtomic ∈ qs) :
    classifyStepVar spec stars isArray dims qs = .unreadable := by
  have hall : qs.all admittedStepQualifier = false := by
    rw [List.all_eq_false]
    exact ⟨.qualAtomic, h, by decide⟩
  simp [classifyStepVar, hall]

theorem conflicting_redeclaration_poisons
    (c1 c2 : StepVarClass) (h : c1 ≠ c2) :
    mergeStepVarClass c1 c2 = .unreadable := by
  unfold mergeStepVarClass
  have hne : (c1 == c2) = false := beq_false_of_ne h
  simp [hne]

theorem unreadable_is_absorbing_left (c : StepVarClass) :
    mergeStepVarClass .unreadable c = .unreadable := by
  cases c <;> decide

theorem unreadable_is_absorbing_right (c : StepVarClass) :
    mergeStepVarClass c .unreadable = .unreadable := by
  cases c <;> decide

theorem descriptor_counter_step_refused
    (c : StepVarClass) (pf off : Bool) :
    admitCounterStep c true pf off = false := by
  cases c <;> simp [admitCounterStep]

theorem non_scalar_counter_step_refused
    (c : StepVarClass) (d pf off : Bool) (h : c ≠ .scalar) :
    admitCounterStep c d pf off = false := by
  cases c <;> simp_all [admitCounterStep]

theorem unreadable_pointer_step_refused
    (src : StepVarClass) (off fp ls : Bool) :
    admitPointerStep .unreadable src off fp ls = false := by
  simp [admitPointerStep, isSteppablePointer]

theorem array_in_place_pointer_step_refused
    (src : StepVarClass) (off fp ls : Bool) :
    admitPointerStep .scalarArray src off fp ls = false := by
  simp [admitPointerStep, isSteppablePointer]

theorem sole_tracked_name_pointer_step_refused
    (dst src : StepVarClass) (off fp : Bool) :
    admitPointerStep dst src off fp true = false := by
  simp [admitPointerStep]

theorem admitted_counter_step_preserves_custody
    (vc : StepVarClass) (d pf off : Bool) (c post : CustodyMap) (site : Nat)
    (h : transferCounterStep vc d pf off c = some post) :
    post.live site = c.live site := by
  unfold transferCounterStep at h
  split at h
  · cases h
    rfl
  · cases h

theorem admitted_pointer_step_preserves_custody
    (dst src : StepVarClass) (off fp ls : Bool) (c post : CustodyMap) (site : Nat)
    (h : transferPointerStep dst src off fp ls c = some post) :
    post.live site = c.live site := by
  unfold transferPointerStep at h
  split at h
  · cases h
    rfl
  · cases h

end QCore.IndexTraversalStepUntyped
