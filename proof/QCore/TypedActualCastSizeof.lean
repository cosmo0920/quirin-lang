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
# Typed call-actual pointer casts and unevaluated `sizeof` operands (card FL-05, `W44-CALL-ARGUMENT-UNTYPED-ACTUAL`)

The abstract fail-closed rules implemented by
`crates/qcore-c-gateway/src/typed_actual_cast_sizeof.rs`
(`admit_unevaluated_sizeof`, `admit_pointer_cast_actual`,
with the decision vectors generated from
`crates/qcore-c-gateway/tests/vectors/typed_actual_cast_sizeof.vectors.json`
into `QCore.Vectors.TypedActualCastSizeofVectors`) and wired into
`typed_access_positions.rs` (`StatementIndex::argument`) and
`legacy_call_argument_access.rs`.
-/

namespace QCore.TypedActualCastSizeof

inductive ActualPosition where
  | borrowed
  | variadicDataTail
  | custody
  deriving DecidableEq, Repr

inductive SizeofOperandEval where
  | unevaluated
  | evaluated
  | refused
  deriving DecidableEq, Repr

structure UnevaluatedSizeofInput where
  position : ActualPosition
  isSizeof : Bool
  operandEval : SizeofOperandEval
  deriving DecidableEq, Repr

/-- `typed_actual_cast_sizeof::admit_unevaluated_sizeof`. -/
def admitUnevaluatedSizeof (input : UnevaluatedSizeofInput) : Bool :=
  match input.position, input.isSizeof, input.operandEval with
  | .borrowed, true, .unevaluated => true
  | .variadicDataTail, true, .unevaluated => true
  | _, _, _ => false

theorem unevaluated_sizeof_refuses_custody (isSizeof : Bool) (eval : SizeofOperandEval) :
    admitUnevaluatedSizeof ⟨.custody, isSizeof, eval⟩ = false := by
  rfl

theorem unevaluated_sizeof_refuses_evaluated_operand (pos : ActualPosition) (isSizeof : Bool) :
    admitUnevaluatedSizeof ⟨pos, isSizeof, .evaluated⟩ = false := by
  cases pos <;> cases isSizeof <;> rfl

theorem unevaluated_sizeof_refuses_refused_operand (pos : ActualPosition) (isSizeof : Bool) :
    admitUnevaluatedSizeof ⟨pos, isSizeof, .refused⟩ = false := by
  cases pos <;> cases isSizeof <;> rfl

theorem unevaluated_sizeof_refuses_non_sizeof (pos : ActualPosition) (eval : SizeofOperandEval) :
    admitUnevaluatedSizeof ⟨pos, false, eval⟩ = false := by
  cases pos <;> cases eval <;> rfl

theorem unevaluated_sizeof_admit_characterization (input : UnevaluatedSizeofInput) :
    admitUnevaluatedSizeof input = true ↔
      (input.position = .borrowed ∨ input.position = .variadicDataTail) ∧
      input.isSizeof = true ∧
      input.operandEval = .unevaluated := by
  cases input with
  | mk pos isSz eval =>
      cases pos <;> cases isSz <;> cases eval <;> simp [admitUnevaluatedSizeof]

inductive CastClass where
  | byteView
  | typedView
  | punnedView
  | qualifier
  | scalar
  | pointerToInteger
  | integerToPointer
  | nullPointer
  | functionPointer
  | other
  deriving DecidableEq, Repr

def isIdentityPreservingPointerCast : CastClass → Bool
  | .byteView | .typedView | .qualifier => true
  | .punnedView | .scalar | .pointerToInteger | .integerToPointer | .nullPointer
  | .functionPointer | .other => false

inductive CastPointee where
  | byte
  | scalar
  | taggedStruct
  | other
  deriving DecidableEq, Repr

structure PointerCastActualInput where
  position : ActualPosition
  castClass : CastClass
  volatileOrAtomicResult : Bool
  pointee : CastPointee
  deriving DecidableEq, Repr

/-- `typed_actual_cast_sizeof::admit_pointer_cast_actual`. -/
def admitPointerCastActual (input : PointerCastActualInput) : Bool :=
  match input.position with
  | .borrowed | .variadicDataTail =>
      isIdentityPreservingPointerCast input.castClass &&
      !input.volatileOrAtomicResult &&
      input.pointee != .other
  | .custody => false

theorem pointer_cast_refuses_custody (cls : CastClass) (vol : Bool) (pt : CastPointee) :
    admitPointerCastActual ⟨.custody, cls, vol, pt⟩ = false := by
  rfl

theorem pointer_cast_refuses_volatile_or_atomic (pos : ActualPosition) (cls : CastClass)
    (pt : CastPointee) :
    admitPointerCastActual ⟨pos, cls, true, pt⟩ = false := by
  cases pos <;> cases cls <;> cases pt <;> rfl

theorem pointer_cast_refuses_other_pointee (pos : ActualPosition) (cls : CastClass) (vol : Bool) :
    admitPointerCastActual ⟨pos, cls, vol, .other⟩ = false := by
  cases pos <;> cases cls <;> cases vol <;> rfl

theorem pointer_cast_refuses_non_identity_preserving (input : PointerCastActualInput)
    (h : isIdentityPreservingPointerCast input.castClass = false) :
    admitPointerCastActual input = false := by
  cases input with
  | mk pos cls vol pt =>
      cases pos <;> cases cls <;> cases vol <;> cases pt <;>
        simp [admitPointerCastActual, isIdentityPreservingPointerCast] at h ⊢

theorem pointer_cast_admit_characterization (input : PointerCastActualInput) :
    admitPointerCastActual input = true ↔
      (input.position = .borrowed ∨ input.position = .variadicDataTail) ∧
      isIdentityPreservingPointerCast input.castClass = true ∧
      input.volatileOrAtomicResult = false ∧
      input.pointee ≠ .other := by
  cases input with
  | mk pos cls vol pt =>
      cases pos <;> cases cls <;> cases vol <;> cases pt <;>
        simp [admitPointerCastActual, isIdentityPreservingPointerCast]

/-- `typed_actual_cast_sizeof::CastChainInput`: whether every link of a chain
of explicit casts was admitted, and the composed conversion from the innermost
operand to the outermost result. -/
structure CastChainInput where
  linksAdmitted : Bool
  position : ActualPosition
  castClass : CastClass
  volatileOrAtomicResult : Bool
  pointee : CastPointee
  deriving DecidableEq, Repr

/-- The composed conversion of a chain as a single cast's input. -/
def CastChainInput.composed (input : CastChainInput) : PointerCastActualInput :=
  ⟨input.position, input.castClass, input.volatileOrAtomicResult, input.pointee⟩

/-- `typed_actual_cast_sizeof::admit_cast_chain`: a chain of explicit casts
peeled around one actual is admitted only when every link is admitted and so
is the composed conversion from the innermost operand to the outermost result
(two non-punned links through `void *` can compose to a punned view). -/
def admitCastChain (input : CastChainInput) : Bool :=
  input.linksAdmitted && admitPointerCastActual input.composed

theorem cast_chain_refuses_refused_link (pos : ActualPosition) (cls : CastClass) (vol : Bool)
    (pt : CastPointee) :
    admitCastChain ⟨false, pos, cls, vol, pt⟩ = false := by
  rfl

theorem cast_chain_refuses_punned_composition (links : Bool) (pos : ActualPosition) (vol : Bool)
    (pt : CastPointee) :
    admitCastChain ⟨links, pos, .punnedView, vol, pt⟩ = false := by
  cases links <;> cases pos <;> cases vol <;> cases pt <;> rfl

theorem cast_chain_admit_characterization (input : CastChainInput) :
    admitCastChain input = true ↔
      input.linksAdmitted = true ∧ admitPointerCastActual input.composed = true := by
  cases input with
  | mk links pos cls vol pt => cases links <;> simp [admitCastChain]

end QCore.TypedActualCastSizeof
