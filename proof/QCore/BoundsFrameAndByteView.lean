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

import QCore.IndexExtentFrames

/-!
# Positive frame check and byte view of a quant object (card GLP-3, gateway rule 14g)

The abstract rules implemented by:
* `crates/qcore-c-gateway/src/index_extent/body_evidence.rs` (`frame_confirmed`,
  `FrameWalk`, `through`): the syntactic positive frame check for a pointer or
  slot parameter's declared `FrameMode`;
* `crates/qcore-c-gateway/src/index_extent/quant_checks.rs` (`byte_types`,
  `byte_view_of_quant_object`): pointer conversion between C byte types
  (`char`, `signed char`, `unsigned char`, through typedefs) of a pointer into
  a quant object.

Complements `QCore.BoundsBodyStanding` (rule 14f, coverage and standing) and
`QCore.IndexExtentFrames` (`Mode` and `Mode.rank`).

Bound to the real Rust functions by single-source vectors in
`crates/qcore-c-gateway/tests/vectors/bounds_frame_and_byte_view.vectors.json`
(`QCore.Vectors.BoundsFrameAndByteViewVectors`).

## What this is not

A model of C's AST or typedef resolution. Faithful Clang AST extraction and
typedef desugaring remain review premises (trust boundary 28).
-/

namespace QCore.BoundsFrameAndByteView

open QCore.IndexExtentFrames (Mode)

/-! ## Part 1: Positive frame check -/

/-- One syntactic occurrence of the parameter (or inline assembly) in the body. -/
inductive FrameUse where
  | readThrough
  | writeThrough
  | compare
  | callReads
  | callWrites
  | callMoves
  | callDerivedBase
  | callUnclosedOrHeld
  | returnParam
  | copyOrValue
  | writeTarget
  | addressOf
  | inlineAsm
  deriving DecidableEq, Repr

/-- Whether one syntactic occurrence is admitted under `(mode, hasRelation)`. -/
def frameUseAdmitted (mode : Mode) (hasRelation : Bool) : FrameUse → Bool
  | .readThrough => true
  | .compare => true
  | .writeThrough => mode != .reads
  | .callReads => Mode.rank .reads ≤ Mode.rank mode
  | .callWrites => Mode.rank .writes ≤ Mode.rank mode
  | .callMoves => Mode.rank .moves ≤ Mode.rank mode
  | .returnParam => hasRelation
  | .callDerivedBase => false
  | .callUnclosedOrHeld => false
  | .copyOrValue => false
  | .writeTarget => false
  | .addressOf => false
  | .inlineAsm => false

/-- Rule 14g(1): positive frame check (`body_evidence::frame_confirmed`). -/
def frameConfirmed
    (hasParam hasBody : Bool)
    (mode : Mode)
    (hasRelation : Bool)
    (uses : List FrameUse) : Bool :=
  hasParam && hasBody && uses.all (frameUseAdmitted mode hasRelation)

theorem reads_frame_refuses_write_through (hasRelation : Bool) :
    frameUseAdmitted .reads hasRelation .writeThrough = false := by
  rfl

theorem reads_frame_refuses_stronger_callee (hasRelation : Bool) :
    frameUseAdmitted .reads hasRelation .callWrites = false ∧
      frameUseAdmitted .reads hasRelation .callMoves = false :=
  ⟨rfl, rfl⟩

theorem writes_frame_refuses_move_callee (hasRelation : Bool) :
    frameUseAdmitted .writes hasRelation .callMoves = false := by
  rfl

theorem copy_assign_address_asm_always_refused (mode : Mode) (hasRelation : Bool) :
    frameUseAdmitted mode hasRelation .copyOrValue = false ∧
      frameUseAdmitted mode hasRelation .writeTarget = false ∧
      frameUseAdmitted mode hasRelation .addressOf = false ∧
      frameUseAdmitted mode hasRelation .inlineAsm = false ∧
      frameUseAdmitted mode hasRelation .callDerivedBase = false ∧
      frameUseAdmitted mode hasRelation .callUnclosedOrHeld = false :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

theorem return_param_needs_relation (mode : Mode) :
    frameUseAdmitted mode false .returnParam = false := by
  rfl

theorem frame_confirmed_missing_param_or_body_refused
    (hasParam hasBody : Bool) (mode : Mode) (hasRelation : Bool) (uses : List FrameUse)
    (h : hasParam = false ∨ hasBody = false) :
    frameConfirmed hasParam hasBody mode hasRelation uses = false := by
  rcases h with rfl | rfl
  · rfl
  · cases hasParam <;> rfl

theorem frame_confirmed_refuses_inline_asm
    (hasParam hasBody : Bool) (mode : Mode) (hasRelation : Bool) (uses : List FrameUse)
    (hm : FrameUse.inlineAsm ∈ uses) :
    frameConfirmed hasParam hasBody mode hasRelation uses = false := by
  cases hf : frameConfirmed hasParam hasBody mode hasRelation uses with
  | false => rfl
  | true =>
      unfold frameConfirmed at hf
      simp only [Bool.and_eq_true, List.all_eq_true] at hf
      have := hf.2 .inlineAsm hm
      simp [frameUseAdmitted] at this

theorem frame_confirmed_refuses_copy_assign_or_address
    (hasParam hasBody : Bool) (mode : Mode) (hasRelation : Bool) (uses : List FrameUse)
    (h : FrameUse.copyOrValue ∈ uses ∨ FrameUse.writeTarget ∈ uses ∨ FrameUse.addressOf ∈ uses) :
    frameConfirmed hasParam hasBody mode hasRelation uses = false := by
  cases hf : frameConfirmed hasParam hasBody mode hasRelation uses with
  | false => rfl
  | true =>
      unfold frameConfirmed at hf
      simp only [Bool.and_eq_true, List.all_eq_true] at hf
      rcases h with hm | hm | hm
      · have := hf.2 .copyOrValue hm; simp [frameUseAdmitted] at this
      · have := hf.2 .writeTarget hm; simp [frameUseAdmitted] at this
      · have := hf.2 .addressOf hm; simp [frameUseAdmitted] at this

theorem frame_confirmed_reads_never_writes_or_escalates
    (hasParam hasBody hasRelation : Bool) (uses : List FrameUse)
    (h : frameConfirmed hasParam hasBody .reads hasRelation uses = true) :
    FrameUse.writeThrough ∉ uses ∧ FrameUse.callWrites ∉ uses ∧ FrameUse.callMoves ∉ uses := by
  unfold frameConfirmed at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  refine ⟨fun hm => ?_, fun hm => ?_, fun hm => ?_⟩
  · have := h.2 .writeThrough hm; simp [frameUseAdmitted] at this
  · have := h.2 .callWrites hm; simp [frameUseAdmitted, Mode.rank] at this
  · have := h.2 .callMoves hm; simp [frameUseAdmitted, Mode.rank] at this

theorem frame_use_admitted_monotone
    (m1 m2 : Mode) (hasRelation : Bool) (u : FrameUse)
    (hle : Mode.rank m1 ≤ Mode.rank m2)
    (h : frameUseAdmitted m1 hasRelation u = true) :
    frameUseAdmitted m2 hasRelation u = true := by
  cases m1 <;> cases m2 <;> cases u <;> simp_all [Mode.rank, frameUseAdmitted]

theorem frame_confirmed_monotone_in_mode
    (hasParam hasBody : Bool) (m1 m2 : Mode) (hasRelation : Bool) (uses : List FrameUse)
    (hle : Mode.rank m1 ≤ Mode.rank m2)
    (h : frameConfirmed hasParam hasBody m1 hasRelation uses = true) :
    frameConfirmed hasParam hasBody m2 hasRelation uses = true := by
  unfold frameConfirmed at h ⊢
  simp only [Bool.and_eq_true, List.all_eq_true] at h ⊢
  exact ⟨h.1, fun u hu => frame_use_admitted_monotone m1 m2 hasRelation u hle (h.2 u hu)⟩

/-! ## Part 2: Byte view of a quant object -/

/-- Desugared pointee element type class (C17 6.5.3.4 byte types vs wider/other). -/
inductive ElementType where
  | char
  | signedChar
  | unsignedChar
  | widerOrOther
  deriving DecidableEq, Repr

/-- Whether an element type is one of C's three size-1 byte types. -/
def isByteType : ElementType → Bool
  | .char => true
  | .signedChar => true
  | .unsignedChar => true
  | .widerOrOther => false

/-- Rule 14g(2): `quant_checks::byte_types`. -/
def byteTypes (dst src : ElementType) : Bool :=
  isByteType dst && isByteType src

/-- Rule 14g(2): `Analysis::byte_view_of_quant_object`. -/
def byteViewAdmitted (isQuantObject : Bool) (dst src : ElementType) : Bool :=
  isQuantObject && byteTypes dst src

theorem byte_view_refuses_non_quant_object (dst src : ElementType) :
    byteViewAdmitted false dst src = false := by
  rfl

theorem byte_view_refuses_wider_type (isQuantObject : Bool) (dst src : ElementType)
    (h : dst = .widerOrOther ∨ src = .widerOrOther) :
    byteViewAdmitted isQuantObject dst src = false := by
  rcases h with rfl | rfl
  · cases isQuantObject <;> rfl
  · cases isQuantObject <;> cases dst <;> rfl

theorem byte_view_admitted_iff_quant_and_both_bytes
    (isQuantObject : Bool) (dst src : ElementType) :
    byteViewAdmitted isQuantObject dst src = true ↔
      isQuantObject = true ∧ isByteType dst = true ∧ isByteType src = true := by
  cases isQuantObject <;> cases dst <;> cases src <;> simp [byteViewAdmitted, byteTypes, isByteType]

end QCore.BoundsFrameAndByteView
