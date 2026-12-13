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
`UNEVALUATED_SIZEOF_VECTORS`, `POINTER_CAST_VECTORS`) and wired into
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

/-- `typed_actual_cast_sizeof::admit_cast_chain`: a chain of explicit casts
peeled around one actual is admitted only when every link is admitted and so
is the composed conversion from the innermost operand to the outermost result
(two non-punned links through `void *` can compose to a punned view). -/
def admitCastChain (linksAdmitted : Bool) (composed : PointerCastActualInput) : Bool :=
  linksAdmitted && admitPointerCastActual composed

theorem cast_chain_refuses_refused_link (composed : PointerCastActualInput) :
    admitCastChain false composed = false := by
  rfl

theorem cast_chain_refuses_punned_composition (pos : ActualPosition) (links vol : Bool)
    (pt : CastPointee) :
    admitCastChain links ⟨pos, .punnedView, vol, pt⟩ = false := by
  cases links <;> cases pos <;> cases vol <;> cases pt <;> rfl

theorem cast_chain_admit_characterization (links : Bool) (composed : PointerCastActualInput) :
    admitCastChain links composed = true ↔
      links = true ∧ admitPointerCastActual composed = true := by
  cases links <;> simp [admitCastChain]

/-- Shared decision vectors matching `UNEVALUATED_SIZEOF_VECTORS` in Rust. -/
def unevaluatedSizeofVectors : List (UnevaluatedSizeofInput × Bool) :=
  [ (⟨.borrowed, true, .unevaluated⟩, true)
  , (⟨.variadicDataTail, true, .unevaluated⟩, true)
  , (⟨.custody, true, .unevaluated⟩, false)
  , (⟨.borrowed, false, .unevaluated⟩, false)
  , (⟨.borrowed, true, .evaluated⟩, false)
  , (⟨.borrowed, true, .refused⟩, false)
  , (⟨.variadicDataTail, true, .evaluated⟩, false)
  ]

theorem unevaluated_sizeof_vectors_hold :
    unevaluatedSizeofVectors.all (fun row => admitUnevaluatedSizeof row.1 == row.2) = true := by
  decide

/-- Shared decision vectors matching `POINTER_CAST_VECTORS` in Rust. -/
def pointerCastVectors : List (PointerCastActualInput × Bool) :=
  [ (⟨.borrowed, .byteView, false, .byte⟩, true)
  , (⟨.borrowed, .typedView, false, .taggedStruct⟩, true)
  , (⟨.borrowed, .punnedView, false, .scalar⟩, false)
  , (⟨.borrowed, .qualifier, false, .byte⟩, true)
  , (⟨.variadicDataTail, .byteView, false, .byte⟩, true)
  , (⟨.custody, .byteView, false, .byte⟩, false)
  , (⟨.borrowed, .byteView, true, .byte⟩, false)
  , (⟨.borrowed, .typedView, false, .other⟩, false)
  , (⟨.borrowed, .scalar, false, .scalar⟩, false)
  , (⟨.borrowed, .pointerToInteger, false, .other⟩, false)
  , (⟨.borrowed, .integerToPointer, false, .byte⟩, false)
  , (⟨.borrowed, .nullPointer, false, .byte⟩, false)
  , (⟨.borrowed, .functionPointer, false, .other⟩, false)
  , (⟨.borrowed, .other, false, .byte⟩, false)
  ]

theorem pointer_cast_vectors_hold :
    pointerCastVectors.all (fun row => admitPointerCastActual row.1 == row.2) = true := by
  decide

/-- Shared decision vectors matching `CAST_CHAIN_VECTORS` in Rust. -/
def castChainVectors : List (Bool × PointerCastActualInput × Bool) :=
  [ (true, ⟨.borrowed, .byteView, false, .byte⟩, true)
  , (true, ⟨.borrowed, .punnedView, false, .taggedStruct⟩, false)
  , (false, ⟨.borrowed, .qualifier, false, .byte⟩, false)
  ]

theorem cast_chain_vectors_hold :
    castChainVectors.all (fun row => admitCastChain row.1 row.2.1 == row.2.2) = true := by
  decide

end QCore.TypedActualCastSizeof
