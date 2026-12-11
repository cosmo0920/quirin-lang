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
# Borrowed-actual scalar array decay, scalar-member casts, and `(void *)&scalar` (card R135-5, gateway rule 121)

The abstract rules implemented by `crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs`
(`admit_deferred_root`, `admit_void_cast_scalar_address`, `admit_scalar_cast_or_element`,
`DEFERRED_ROOT_VECTORS`, `VOID_CAST_VECTORS`, `SCALAR_CAST_ELEMENT_VECTORS`) and its
thin hooks in `typed_access_positions.rs`, `variadic_tail.rs`, `legacy_variadics.rs`,
and `legacy_c.rs`.
-/

namespace QCore.BorrowedActualArrayDecayAndScalarCast

inductive ActualPosition where
  | borrowed
  | variadicDataTail
  | custody
  deriving DecidableEq, Repr

inductive PointerActualKind where
  | memberRead
  | decayedScalarArray
  | otherAddress
  deriving DecidableEq, Repr

structure DeferredRootInput where
  position : ActualPosition
  kind : PointerActualKind
  rootsDeferred : Bool
  deriving DecidableEq, Repr

/-- `borrowed_actual_decay_cast::admit_deferred_root`. -/
def admitDeferredRoot (input : DeferredRootInput) : Bool :=
  match input.position with
  | .borrowed | .variadicDataTail =>
      match input.kind with
      | .memberRead | .decayedScalarArray => input.rootsDeferred
      | .otherAddress => false
  | .custody => false

theorem deferred_root_refuses_custody (kind : PointerActualKind) (deferred : Bool) :
    admitDeferredRoot ⟨.custody, kind, deferred⟩ = false := by
  rfl

theorem deferred_root_refuses_other_address (pos : ActualPosition) (deferred : Bool) :
    admitDeferredRoot ⟨pos, .otherAddress, deferred⟩ = false := by
  cases pos <;> rfl

theorem deferred_root_requires_eligible_root (input : DeferredRootInput)
    (h : admitDeferredRoot input = true) :
    input.rootsDeferred = true ∧ input.position ≠ .custody ∧ input.kind ≠ .otherAddress := by
  cases input with
  | mk pos kind deferred =>
      cases pos <;> cases kind <;> simp [admitDeferredRoot] at h
      all_goals exact ⟨h, by simp, by simp⟩

inductive LocalObjectKind where
  | scalar
  | pointer
  | record
  | union_
  | array
  | other
  deriving DecidableEq, Repr

structure VoidCastScalarAddressInput where
  position : ActualPosition
  typesReadable : Bool
  objectKind : LocalObjectKind
  holdsIdentity : Bool
  protected_ : Bool
  deriving DecidableEq, Repr

inductive VoidCastScalarAddressOutcome where
  | admitAndForgetScalar
  | refuse
  deriving DecidableEq, Repr

/-- `borrowed_actual_decay_cast::admit_void_cast_scalar_address`. -/
def admitVoidCastScalarAddress (input : VoidCastScalarAddressInput) :
    VoidCastScalarAddressOutcome :=
  match input.position, input.typesReadable, input.objectKind, input.holdsIdentity, input.protected_ with
  | .borrowed, true, .scalar, false, false => .admitAndForgetScalar
  | .variadicDataTail, true, .scalar, false, false => .admitAndForgetScalar
  | _, _, _, _, _ => .refuse

theorem void_cast_refuses_non_scalar (input : VoidCastScalarAddressInput)
    (h : input.objectKind ≠ .scalar) :
    admitVoidCastScalarAddress input = .refuse := by
  cases input with
  | mk pos readable kind id prot =>
      cases pos <;> cases readable <;> cases kind <;> cases id <;> cases prot <;>
        simp [admitVoidCastScalarAddress] at h ⊢

theorem void_cast_refuses_custody (readable : Bool) (kind : LocalObjectKind)
    (id prot : Bool) :
    admitVoidCastScalarAddress ⟨.custody, readable, kind, id, prot⟩ = .refuse := by
  rfl

theorem void_cast_refuses_identity_or_protected (input : VoidCastScalarAddressInput)
    (h : input.holdsIdentity = true ∨ input.protected_ = true ∨ input.typesReadable = false) :
    admitVoidCastScalarAddress input = .refuse := by
  cases input with
  | mk pos readable kind id prot =>
      cases pos <;> cases readable <;> cases kind <;> cases id <;> cases prot <;>
        simp [admitVoidCastScalarAddress] at h ⊢

theorem void_cast_admit_requires_all_premises (input : VoidCastScalarAddressInput) :
    admitVoidCastScalarAddress input = .admitAndForgetScalar ↔
      (input.position = .borrowed ∨ input.position = .variadicDataTail) ∧
      input.typesReadable = true ∧
      input.objectKind = .scalar ∧
      input.holdsIdentity = false ∧
      input.protected_ = false := by
  cases input with
  | mk pos readable kind id prot =>
      cases pos <;> cases readable <;> cases kind <;> cases id <;> cases prot <;>
        simp [admitVoidCastScalarAddress]

inductive ElementKind where
  | scalar
  | pointer
  | record
  | other
  deriving DecidableEq, Repr

inductive IndexKind where
  | none
  | constantScalar
  | modeledScalar
  | unmodeled
  deriving DecidableEq, Repr

inductive CastKind where
  | none
  | scalarToScalar
  | pointerOrOther
  deriving DecidableEq, Repr

structure ScalarCastOrElementInput where
  position : ActualPosition
  elementKind : ElementKind
  indexKind : IndexKind
  castKind : CastKind
  rootValid : Bool
  deriving DecidableEq, Repr

/-- `borrowed_actual_decay_cast::admit_scalar_cast_or_element`. -/
def admitScalarCastOrElement (input : ScalarCastOrElementInput) : Bool :=
  match input.position, input.elementKind, input.indexKind, input.castKind, input.rootValid with
  | .borrowed, .scalar, .none, .none, true => true
  | .borrowed, .scalar, .none, .scalarToScalar, true => true
  | .borrowed, .scalar, .constantScalar, .none, true => true
  | .borrowed, .scalar, .constantScalar, .scalarToScalar, true => true
  | .borrowed, .scalar, .modeledScalar, .none, true => true
  | .borrowed, .scalar, .modeledScalar, .scalarToScalar, true => true
  | .variadicDataTail, .scalar, .none, .none, true => true
  | .variadicDataTail, .scalar, .none, .scalarToScalar, true => true
  | .variadicDataTail, .scalar, .constantScalar, .none, true => true
  | .variadicDataTail, .scalar, .constantScalar, .scalarToScalar, true => true
  | .variadicDataTail, .scalar, .modeledScalar, .none, true => true
  | .variadicDataTail, .scalar, .modeledScalar, .scalarToScalar, true => true
  | _, _, _, _, _ => false

theorem scalar_cast_element_refuses_non_scalar (input : ScalarCastOrElementInput)
    (h : input.elementKind ≠ .scalar) :
    admitScalarCastOrElement input = false := by
  cases input with
  | mk pos ek ik ck rv =>
      cases pos <;> cases ek <;> cases ik <;> cases ck <;> cases rv <;>
        simp [admitScalarCastOrElement] at h ⊢

theorem scalar_cast_element_refuses_unmodeled_index (input : ScalarCastOrElementInput)
    (h : input.indexKind = .unmodeled) :
    admitScalarCastOrElement input = false := by
  cases input with
  | mk pos ek ik ck rv =>
      subst h
      cases pos <;> cases ek <;> cases ck <;> cases rv <;> rfl

theorem scalar_cast_element_refuses_custody (input : ScalarCastOrElementInput)
    (h : input.position = .custody) :
    admitScalarCastOrElement input = false := by
  cases input with
  | mk pos ek ik ck rv =>
      subst h
      cases ek <;> cases ik <;> cases ck <;> cases rv <;> rfl

theorem scalar_cast_element_refuses_pointer_cast (input : ScalarCastOrElementInput)
    (h : input.castKind = .pointerOrOther) :
    admitScalarCastOrElement input = false := by
  cases input with
  | mk pos ek ik ck rv =>
      subst h
      cases pos <;> cases ek <;> cases ik <;> cases rv <;> rfl

end QCore.BorrowedActualArrayDecayAndScalarCast
