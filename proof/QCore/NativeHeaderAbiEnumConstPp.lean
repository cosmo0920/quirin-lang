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

import QCore.AbiEnumConstPointer

/-!
# Native-library exported-header reader: fail-closed narrowing for enumerations,
pointers to pointers to `const`, GNU `transparent_union`, and `__extension__`

Card **NATIVE-HEADER-ABI-ENUM-CONST-PP** (Batch 87; paired with
`crates/qcore-core/src/native_library_header.rs` and
`QCore.AbiEnumConstPointer`).

## What is modelled

`qcore_core::native_library_header` reads raw exported `.h` texts without
invoking Clang, so it remains strictly narrower than the C gateway's
Clang-backed declared-ABI reader (rules 12u / 12v):

1. **Header pointer projection (`headerPointerProjection`)**: admits only
   `T *` (`ptrMutU8`), `const T *` (`ptrConstU8`), and `T **` (`ptrMutPtrMutU8`)
   with an unqualified slot. It refuses `const T **` / `T const **`
   (`(2, true, false)`), qualified pointer slots (`T * const *`,
   `const T * const *`), and depth `≥ 3`.
2. **Typedef-chain `const` preservation (`resolveTypedefPointer`)**: models
   `resolve_typedef` + `project_declarator` preserving `const` across multi-hop
   typedef chains (never silently dropping `const` on an inner pointee typedef)
   and refusing `const` applied to a typedef that is already a pointer.
3. **Raw header type projection (`projectRawHeaderType`)**: refuses
   enumeration values (no Clang target integer type), GNU `transparent_union`
   parameters (`transparent_union` is absent from `ERASABLE_ATTRIBUTES`), and
   leading `__extension__` declarations, while admitting plain scalars and the
   three pointer shapes above.
4. **Fail-closed gate & verdict (`checkHeaderSlot`, `evaluateHeaderSlot`)**:
   every refusal and every ABI disagreement maps to `Verdict.unknown` (never
   `Verdict.safe`).

## What is proved

* Enumerations, `const T **`, qualified pointer slots, depth `≥ 3` pointers,
  GNU `transparent_union`, and leading `__extension__` all refuse fail-closed
  and never yield `Verdict.safe`.
* Multi-hop typedef chains preserve `const` on the pointee (so `const byte_t *`
  reads as `ptrConstU8`, never `ptrMutU8`, and `cbyte_ptr_t *` refuses as
  `const T **`) and refuse `const` applied to an already-pointer typedef.
* The raw header pointer reader is strictly narrower than the C gateway's
  `QCore.AbiEnumConstPointer.pointer`: every shape it admits is admitted by the
  gateway, while `(2, true, false)` is admitted by the gateway and refused by
  the raw header reader.
* `Verdict.safe` implies the header position was readable and matched the
  manifest spelling exactly.
* Positive controls (`i32`, `T *`, `const T *`, `T **`) agree when matched and
  refuse on `const`ness disagreement.
-/

namespace QCore.NativeHeaderAbiEnumConstPp

open QCore.AbiEnumConstPointer

/-! ## Header ABI vocabulary and pointer projection -/

inductive HeaderAbi where
  | unit
  | bool_
  | i8 | u8 | i16 | u16 | i32 | u32 | i64 | u64 | isize | usize
  | f32 | f64
  | ptrMutU8
  | ptrConstU8
  | ptrMutPtrMutU8
  deriving DecidableEq, Repr

/-- Models `native_library_header::pointer_projection` together with the
qualified-slot check in `project_declarator`. -/
def headerPointerProjection (stars : Nat) (innerConst : Bool) (slotQualified : Bool) :
    Option HeaderAbi :=
  if slotQualified then
    none
  else
    match stars, innerConst with
    | 1, false => some .ptrMutU8
    | 1, true => some .ptrConstU8
    | 2, false => some .ptrMutPtrMutU8
    | _, _ => none

/-- Map a header pointer ABI spelling into `QCore.AbiEnumConstPointer.Pointer`. -/
def toGatewayPointer : HeaderAbi → Option Pointer
  | .ptrMutU8 => some .mutU8
  | .ptrConstU8 => some .constU8
  | .ptrMutPtrMutU8 => some .mutPtrMutU8
  | _ => none

/-! ## Multi-hop typedef chain resolution -/

/-- Models `resolve_typedef` + `project_declarator` combining an inner typedef
`(deeperStars, deeperConst)` with an outer declarator `(outerStars, outerConst)`:
if `outerConst` qualifies a typedef that is already a pointer (`deeperStars > 0`),
the slot is qualified and refuses fail-closed; otherwise `const` is preserved
into the combined `(stars, innerConst)`. -/
def resolveTypedefPointer (deeperStars : Nat) (deeperConst : Bool)
    (outerStars : Nat) (outerConst : Bool) : Option (Nat × Bool) :=
  if deeperStars > 0 && outerConst then
    none
  else
    some (deeperStars + outerStars, deeperConst || outerConst)

def projectTypedefPointer (deeperStars : Nat) (deeperConst : Bool)
    (outerStars : Nat) (outerConst : Bool) : Option HeaderAbi :=
  match resolveTypedefPointer deeperStars deeperConst outerStars outerConst with
  | none => none
  | some (stars, innerConst) => headerPointerProjection stars innerConst false

/-! ## Raw header type shapes (without Clang) -/

inductive RawHeaderType where
  | scalar (abi : HeaderAbi)
  | pointer (stars : Nat) (innerConst : Bool) (slotQualified : Bool)
  | enumValue
  | transparentUnion
  | leadingExtension
  deriving DecidableEq, Repr

/-- Models `project_declarator` / `project_scalar` in `native_library_header.rs`. -/
def projectRawHeaderType : RawHeaderType → Option HeaderAbi
  | .scalar abi => some abi
  | .pointer stars innerConst slotQualified =>
      headerPointerProjection stars innerConst slotQualified
  | .enumValue => none
  | .transparentUnion => none
  | .leadingExtension => none

/-! ## Header binding decisions and verdicts -/

inductive RefusalKind where
  | unreadable
  | disagreement
  deriving DecidableEq, Repr

inductive HeaderDecision where
  | agreed
  | refused (kind : RefusalKind)
  deriving DecidableEq, Repr

inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Four-value verdict join: `safe < pending < unknown < unsafe_`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

/-- Models `compare_reading` for one header position against a manifest spelling. -/
def checkHeaderSlot (headerTy : RawHeaderType) (manifestAbi : HeaderAbi) : HeaderDecision :=
  match projectRawHeaderType headerTy with
  | none => .refused .unreadable
  | some projected =>
      if projected == manifestAbi then .agreed
      else .refused .disagreement

def verdictOfDecision : HeaderDecision → Verdict
  | .agreed => .safe
  | .refused _ => .unknown

def evaluateHeaderSlot (headerTy : RawHeaderType) (manifestAbi : HeaderAbi) : Verdict :=
  verdictOfDecision (checkHeaderSlot headerTy manifestAbi)

/-! ## Fail-closed refusal theorems -/

/-- Without Clang, enumeration values are always refused by the raw header reader. -/
theorem enumValue_refused : projectRawHeaderType .enumValue = none := rfl

theorem enumValue_never_safe (manifestAbi : HeaderAbi) :
    evaluateHeaderSlot .enumValue manifestAbi ≠ .safe := by
  simp [evaluateHeaderSlot, checkHeaderSlot, projectRawHeaderType, verdictOfDecision]

/-- `const T **` / `T const **` is refused by `headerPointerProjection`. -/
theorem const_pp_refused : headerPointerProjection 2 true false = none := rfl

theorem const_pp_never_safe (manifestAbi : HeaderAbi) :
    evaluateHeaderSlot (.pointer 2 true false) manifestAbi ≠ .safe := by
  simp [evaluateHeaderSlot, checkHeaderSlot, projectRawHeaderType,
        headerPointerProjection, verdictOfDecision]

/-- Any qualified pointer slot (`T * const *`, `const T * const *`) is refused. -/
theorem qualified_slot_refused (stars : Nat) (innerConst : Bool) :
    headerPointerProjection stars innerConst true = none := by
  simp [headerPointerProjection]

theorem qualified_slot_never_safe (stars : Nat) (innerConst : Bool) (manifestAbi : HeaderAbi) :
    evaluateHeaderSlot (.pointer stars innerConst true) manifestAbi ≠ .safe := by
  simp [evaluateHeaderSlot, checkHeaderSlot, projectRawHeaderType,
        headerPointerProjection, verdictOfDecision]

/-- Pointer depth `≥ 3` is always refused. -/
theorem triple_pointer_refused (stars : Nat) (innerConst slotQualified : Bool) (h : stars ≥ 3) :
    headerPointerProjection stars innerConst slotQualified = none := by
  cases slotQualified
  · match stars with
    | 0 => omega
    | 1 => omega
    | 2 => omega
    | n + 3 => simp [headerPointerProjection]
  · simp [headerPointerProjection]

/-- GNU `transparent_union` parameters are refused without Clang. -/
theorem transparentUnion_refused : projectRawHeaderType .transparentUnion = none := rfl

theorem transparentUnion_never_safe (manifestAbi : HeaderAbi) :
    evaluateHeaderSlot .transparentUnion manifestAbi ≠ .safe := by
  simp [evaluateHeaderSlot, checkHeaderSlot, projectRawHeaderType, verdictOfDecision]

/-- Leading `__extension__` declarations are refused by the raw header reader. -/
theorem leadingExtension_refused : projectRawHeaderType .leadingExtension = none := rfl

theorem leadingExtension_never_safe (manifestAbi : HeaderAbi) :
    evaluateHeaderSlot .leadingExtension manifestAbi ≠ .safe := by
  simp [evaluateHeaderSlot, checkHeaderSlot, projectRawHeaderType, verdictOfDecision]

/-! ## Typedef-chain `const` preservation theorems -/

/-- `typedef uint8_t byte_t; typedef const byte_t *cstr_t;`: `const` on the inner
pointee is preserved and projects to `ptrConstU8`, never `ptrMutU8`. -/
theorem typedef_inner_const_preserved :
    projectTypedefPointer 0 false 1 true = some .ptrConstU8 ∧
    projectTypedefPointer 0 false 1 true ≠ some .ptrMutU8 := by
  decide

/-- `typedef uint8_t byte_t; typedef const byte_t *cstr_t; void f(cstr_t *out);`:
`const` carried by the inner typedef refuses at depth 2 instead of failing open
to `ptrMutPtrMutU8`. -/
theorem typedef_const_pp_refused :
    projectTypedefPointer 1 true 1 false = none := by
  decide

/-- `typedef uint8_t *ptr_t; void f(const ptr_t *out);`: `const` qualifying an
already-pointer typedef refuses fail-closed. -/
theorem typedef_qualified_slot_refused (deeperStars outerStars : Nat)
    (deeperConst : Bool) (h : deeperStars > 0) :
    projectTypedefPointer deeperStars deeperConst outerStars true = none := by
  simp [projectTypedefPointer, resolveTypedefPointer, h]

/-! ## Narrowing relation to the C gateway's declared-ABI reader -/

/-- Every pointer reading admitted by the raw header reader is also admitted
with the same spelling by the C gateway (`QCore.AbiEnumConstPointer.pointer`),
while `const T **` is admitted by the gateway and refused by the raw header
reader. -/
theorem header_pointer_strictly_narrower_than_gateway :
    (∀ stars innerConst slot abi,
      headerPointerProjection stars innerConst slot = some abi →
      ∃ gp, toGatewayPointer abi = some gp ∧
            QCore.AbiEnumConstPointer.pointer stars innerConst slot = some gp) ∧
    (QCore.AbiEnumConstPointer.pointer 2 true false = some .mutPtrConstU8 ∧
     headerPointerProjection 2 true false = none) := by
  constructor
  · intro stars innerConst slot abi h
    cases slot with
    | true => simp [headerPointerProjection] at h
    | false =>
      cases stars with
      | zero => simp [headerPointerProjection] at h
      | succ n =>
        cases n with
        | zero =>
          cases innerConst with
          | false =>
            simp [headerPointerProjection] at h
            subst h
            exact ⟨.mutU8, rfl, rfl⟩
          | true =>
            simp [headerPointerProjection] at h
            subst h
            exact ⟨.constU8, rfl, rfl⟩
        | succ m =>
          cases m with
          | zero =>
            cases innerConst with
            | false =>
              simp [headerPointerProjection] at h
              subst h
              exact ⟨.mutPtrMutU8, rfl, rfl⟩
            | true => simp [headerPointerProjection] at h
          | succ _ => simp [headerPointerProjection] at h
  · exact ⟨rfl, rfl⟩

/-! ## Soundness and positive controls -/

/-- `Verdict.safe` implies the header position projected cleanly and matched
the manifest spelling exactly. -/
theorem safe_implies_readable_and_matching (headerTy : RawHeaderType) (manifestAbi : HeaderAbi)
    (h : evaluateHeaderSlot headerTy manifestAbi = .safe) :
    projectRawHeaderType headerTy = some manifestAbi := by
  unfold evaluateHeaderSlot checkHeaderSlot at h
  cases hproj : projectRawHeaderType headerTy with
  | none =>
    simp [hproj, verdictOfDecision] at h
  | some projected =>
    simp only [hproj] at h
    by_cases heq : projected = manifestAbi
    · subst heq; rfl
    · have hbeq : (projected == manifestAbi) = false := beq_false_of_ne heq
      simp [hbeq, verdictOfDecision] at h

/-- Positive controls: plain scalar, `T *`, `const T *`, and `T **` agree with
matching manifest entries, and `const`ness disagreement yields `unknown`. -/
theorem positive_controls :
    evaluateHeaderSlot (.scalar .i32) .i32 = .safe ∧
    evaluateHeaderSlot (.pointer 1 false false) .ptrMutU8 = .safe ∧
    evaluateHeaderSlot (.pointer 1 true false) .ptrConstU8 = .safe ∧
    evaluateHeaderSlot (.pointer 2 false false) .ptrMutPtrMutU8 = .safe ∧
    evaluateHeaderSlot (.pointer 1 true false) .ptrMutU8 = .unknown := by
  decide

/-- Unknown never composes to Safe under verdict join. -/
theorem joinVerdict_unknown_never_safe (v : Verdict) :
    joinVerdict .unknown v ≠ .safe ∧ joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

end QCore.NativeHeaderAbiEnumConstPp
