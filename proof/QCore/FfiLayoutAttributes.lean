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
# Layout-attributed FFI structs and unaligned-safe byte-level `memcpy` access

Card **W48-QR-FFI-LAYOUT-ATTRIBUTES**: models the layout-attribute admission
boundary in `crates/qcore-c-gateway/src/ffi_layout.rs` (`PackedAttr`,
`AlignedAttr`, `#pragma pack`'s `MaxFieldAlignmentAttr`) and the unaligned-safe
byte-level `memcpy` emission in `crates/qcore-core/src/ffi_c_emit.rs`.

## What is proved

* **Fail-closed attribute and shape boundary.** Only `PackedAttr`,
  `AlignedAttr`, and `MaxFieldAlignmentAttr` are admitted; every other
  attribute and every unsupported member shape (bit-field, flexible array
  member, anonymous member, union) is refused.
* **No alignment precondition for `memcpy`.** A byte-level `memcpy` load or
  store of `width` bytes at Clang's stated byte `offset` within `[0, sizeof(S))`
  (`offset + width ≤ obj.length`) is well-defined regardless of natural
  alignment (`offset % naturalAlign` need not be `0`), unlike direct pointer
  dereference which requires `offset % naturalAlign = 0`.
* **Round-trip and frame preservation.** Storing `val` at `offset` within
  bounds and loading `val.length` bytes at `offset` recovers `val` identically,
  preserves `sizeof(S)`, and leaves every disjoint field byte unchanged.
* **Out-of-bounds is fail-closed.** Any access with `offset + width > sizeof(S)`
  returns `none`.
* **Non-vacuity.** Concrete witnesses for `__attribute__((packed))`,
  `#pragma pack(push, 1)`, and `_Alignas(16)` demonstrate that packed members
  violate direct-dereference alignment yet succeed under `memcpy`.
-/

namespace QCore.FfiLayoutAttributes

/-- Record- or member-level attributes observed in Clang's typed AST. -/
inductive LayoutAttr where
  | packed
  | aligned (n : Nat)
  | maxFieldAlign (n : Nat)
  | other (name : String)
  deriving DecidableEq, Repr

/-- Whether `ffi_layout` admits the attribute. -/
def isAdmittedAttr : LayoutAttr → Bool
  | .packed => true
  | .aligned _ => true
  | .maxFieldAlign _ => true
  | .other _ => false

/-- Whether the attribute can lower a member's alignment below its natural
alignment, requiring byte-level `memcpy` emission in `ffi_c_emit`. -/
def requiresUnalignedAccess : LayoutAttr → Bool
  | .packed => true
  | .maxFieldAlign _ => true
  | .aligned _ => false
  | .other _ => false

/-- Member/record shapes that remain explicitly refused at `Q063`. -/
inductive UnsupportedShape where
  | bitfield
  | flexibleArray
  | anonymous
  | unionRecord
  deriving DecidableEq, Repr

/-- Every unsupported shape is refused (`false`). -/
def shapeAdmitted : UnsupportedShape → Bool
  | .bitfield => false
  | .flexibleArray => false
  | .anonymous => false
  | .unionRecord => false

/-- Unknown attributes are always refused. -/
theorem unknown_attr_refused (name : String) :
    isAdmittedAttr (.other name) = false := rfl

/-- Every unsupported shape stays refused. -/
theorem unsupported_shape_refused (s : UnsupportedShape) :
    shapeAdmitted s = false := by
  cases s <;> rfl

/-- Every packing attribute is admitted and triggers unaligned-safe emission. -/
theorem packing_attrs_trigger_memcpy (n : Nat) :
    (isAdmittedAttr .packed = true ∧ requiresUnalignedAccess .packed = true) ∧
    (isAdmittedAttr (.maxFieldAlign n) = true ∧
      requiresUnalignedAccess (.maxFieldAlign n) = true) := by
  exact ⟨⟨rfl, rfl⟩, ⟨rfl, rfl⟩⟩

/-- Description of one field access at Clang's reported byte offset. -/
structure FieldAccess where
  offset : Nat
  width : Nat
  naturalAlign : Nat
  deriving DecidableEq, Repr

/-- Direct typed pointer dereference (`*(T *)((char *)&s + offset)`): requires
both in-bounds extent and natural alignment (`offset % naturalAlign = 0`). -/
def directAccessWellDefined (objSize : Nat) (f : FieldAccess) : Prop :=
  f.offset + f.width ≤ objSize ∧ f.naturalAlign > 0 ∧ f.offset % f.naturalAlign = 0

/-- Byte-level `memcpy` access at `offsetof(struct S, f)` into/from an aligned
local of type `T`: requires only in-bounds extent, with no alignment
precondition on `offset`. -/
def memcpyAccessWellDefined (objSize : Nat) (f : FieldAccess) : Prop :=
  f.offset + f.width ≤ objSize

/-- Every well-defined direct access is also a well-defined `memcpy` access. -/
theorem direct_access_implies_memcpy_well_defined
    (objSize : Nat) (f : FieldAccess)
    (h : directAccessWellDefined objSize f) :
    memcpyAccessWellDefined objSize f :=
  h.1

/-- Byte-level `memcpy` load of `width` bytes starting at `offset`.
Returns `none` when out of bounds. -/
def memcpyLoad (obj : List UInt8) (offset width : Nat) : Option (List UInt8) :=
  if offset + width ≤ obj.length then
    some ((obj.drop offset).take width)
  else
    none

/-- Byte-level `memcpy` store of `val` starting at `offset`.
Returns `none` when out of bounds. -/
def memcpyStore (obj : List UInt8) (offset : Nat) (val : List UInt8) : Option (List UInt8) :=
  if offset + val.length ≤ obj.length then
    some (obj.take offset ++ val ++ obj.drop (offset + val.length))
  else
    none

/-- In-bounds `memcpyLoad` always succeeds and returns exactly `width` bytes,
regardless of `naturalAlign` (no alignment precondition). -/
theorem memcpy_load_well_defined
    (obj : List UInt8) (f : FieldAccess)
    (hBounds : memcpyAccessWellDefined obj.length f) :
    ∃ bytes, memcpyLoad obj f.offset f.width = some bytes ∧ bytes.length = f.width := by
  have h : f.offset + f.width ≤ obj.length := hBounds
  refine ⟨(obj.drop f.offset).take f.width, ?_, ?_⟩
  · simp [memcpyLoad, h]
  · simp only [List.length_take, List.length_drop]
    omega

/-- In-bounds `memcpyStore` always succeeds and preserves object size,
regardless of `naturalAlign` (no alignment precondition). -/
theorem memcpy_store_well_defined
    (obj : List UInt8) (offset : Nat) (val : List UInt8)
    (hBounds : offset + val.length ≤ obj.length) :
    ∃ out, memcpyStore obj offset val = some out ∧ out.length = obj.length := by
  refine ⟨obj.take offset ++ val ++ obj.drop (offset + val.length), ?_, ?_⟩
  · simp [memcpyStore, hBounds]
  · simp only [List.length_append, List.length_take, List.length_drop]
    omega

/-- Out-of-bounds `memcpyLoad` fails closed (`none`). -/
theorem memcpy_load_out_of_bounds_refused
    (obj : List UInt8) (offset width : Nat)
    (hOob : obj.length < offset + width) :
    memcpyLoad obj offset width = none := by
  have hNot : ¬ (offset + width ≤ obj.length) := by omega
  simp [memcpyLoad, hNot]

/-- Out-of-bounds `memcpyStore` fails closed (`none`). -/
theorem memcpy_store_out_of_bounds_refused
    (obj : List UInt8) (offset : Nat) (val : List UInt8)
    (hOob : obj.length < offset + val.length) :
    memcpyStore obj offset val = none := by
  have hNot : ¬ (offset + val.length ≤ obj.length) := by omega
  simp [memcpyStore, hNot]

/-- Helper: `drop` across an append whose prefix has exact length `n`. -/
private theorem drop_append_exact {α : Type} (xs ys : List α) (n : Nat) (h : xs.length = n) :
    (xs ++ ys).drop n = ys := by
  rw [List.drop_append_of_le_length (by omega), ← h, List.drop_length, List.nil_append]

/-- Helper: `take` across an append whose prefix has exact length `n`. -/
private theorem take_append_exact {α : Type} (xs ys : List α) (n : Nat) (h : xs.length = n) :
    (xs ++ ys).take n = xs := by
  rw [List.take_append_of_le_length (by omega), ← h, List.take_length]

/-- Round-trip soundness: storing `val` at any in-bounds `offset` (aligned or
misaligned) and loading `val.length` bytes from `offset` recovers `val`. -/
theorem memcpy_load_after_store
    (obj : List UInt8) (offset : Nat) (val : List UInt8)
    (hBounds : offset + val.length ≤ obj.length) :
    (memcpyStore obj offset val).bind (fun out => memcpyLoad out offset val.length) = some val := by
  have hTakeLen : (obj.take offset).length = offset := by
    simp only [List.length_take]
    omega
  have hOutLen : (obj.take offset ++ val ++ obj.drop (offset + val.length)).length = obj.length := by
    simp only [List.length_append, List.length_take, List.length_drop]
    omega
  simp only [memcpyStore, hBounds, ↓reduceIte, Option.bind_some, memcpyLoad, hOutLen]
  rw [List.append_assoc]
  rw [drop_append_exact (obj.take offset) (val ++ obj.drop (offset + val.length)) offset hTakeLen]
  rw [take_append_exact val (obj.drop (offset + val.length)) val.length rfl]

/-- Frame preservation (before): storing at `[offset, offset + val.length)`
does not change a field lying strictly before `offset`. -/
theorem memcpy_store_preserves_before
    (obj : List UInt8) (offset : Nat) (val : List UInt8)
    (otherOffset otherWidth : Nat)
    (hBounds : offset + val.length ≤ obj.length)
    (hBefore : otherOffset + otherWidth ≤ offset) :
    (memcpyStore obj offset val).bind (fun out => memcpyLoad out otherOffset otherWidth) =
      memcpyLoad obj otherOffset otherWidth := by
  have hOutLen : (obj.take offset ++ val ++ obj.drop (offset + val.length)).length = obj.length := by
    simp only [List.length_append, List.length_take, List.length_drop]
    omega
  have hOtherBounds : otherOffset + otherWidth ≤ obj.length := by omega
  have hTakeLen : (obj.take offset).length = offset := by
    simp only [List.length_take]
    omega
  simp only [memcpyStore, hBounds, ↓reduceIte, Option.bind_some, memcpyLoad, hOutLen, hOtherBounds]
  congr 1
  rw [List.append_assoc]
  rw [List.drop_append_of_le_length (by omega)]
  have hDropTakeLen : ((obj.take offset).drop otherOffset).length = offset - otherOffset := by
    simp only [List.length_drop, hTakeLen]
  rw [List.take_append_of_le_length (by omega)]
  rw [List.drop_take, List.take_take]
  simp [Nat.min_eq_left (by omega : otherWidth ≤ offset - otherOffset)]

/-- Frame preservation (after): storing at `[offset, offset + val.length)`
does not change a field lying at or after `offset + val.length`. -/
theorem memcpy_store_preserves_after
    (obj : List UInt8) (offset : Nat) (val : List UInt8)
    (otherOffset otherWidth : Nat)
    (hBounds : offset + val.length ≤ obj.length)
    (hOtherBounds : otherOffset + otherWidth ≤ obj.length)
    (hAfter : offset + val.length ≤ otherOffset) :
    (memcpyStore obj offset val).bind (fun out => memcpyLoad out otherOffset otherWidth) =
      memcpyLoad obj otherOffset otherWidth := by
  have hOutLen : (obj.take offset ++ val ++ obj.drop (offset + val.length)).length = obj.length := by
    simp only [List.length_append, List.length_take, List.length_drop]
    omega
  have hPrefixLen : (obj.take offset ++ val).length = offset + val.length := by
    simp only [List.length_append, List.length_take]
    omega
  simp only [memcpyStore, hBounds, ↓reduceIte, Option.bind_some, memcpyLoad, hOutLen, hOtherBounds]
  congr 1
  rw [List.drop_append]
  have hEmpty : (obj.take offset ++ val).drop otherOffset = [] :=
    List.drop_eq_nil_of_le (by omega)
  rw [hEmpty, List.nil_append, List.drop_drop, hPrefixLen]
  have hSum : offset + val.length + (otherOffset - (offset + val.length)) = otherOffset := by
    omega
  rw [hSum]

-- ============================================================
-- Non-vacuity witnesses
-- ============================================================

/-- `struct __attribute__((packed)) { uint8_t tag; uint32_t val; uint64_t big; }`
(sizeof = 13, align = 1): `val` at offset 1 with natural alignment 4 violates
direct pointer dereference (`1 % 4 ≠ 0`) yet is well-defined under `memcpy`. -/
theorem packed_member_refutes_direct_but_admits_memcpy :
    let valField : FieldAccess := { offset := 1, width := 4, naturalAlign := 4 }
    ¬ directAccessWellDefined 13 valField ∧ memcpyAccessWellDefined 13 valField := by
  constructor
  · intro ⟨_, _, hAlign⟩
    simp at hAlign
  · show 1 + 4 ≤ 13
    omega

/-- `#pragma pack(push, 1)` struct `{ uint8_t a; uint32_t b; uint16_t c; }`
(sizeof = 7, align = 1): `c` at offset 5 with natural alignment 2 violates
direct pointer dereference (`5 % 2 ≠ 0`) yet is well-defined under `memcpy`. -/
theorem pragma_pack_member_refutes_direct_but_admits_memcpy :
    let cField : FieldAccess := { offset := 5, width := 2, naturalAlign := 2 }
    ¬ directAccessWellDefined 7 cField ∧ memcpyAccessWellDefined 7 cField := by
  constructor
  · intro ⟨_, _, hAlign⟩
    simp at hAlign
  · show 5 + 2 ≤ 7
    omega

/-- `_Alignas(16)` member at offset 16 (sizeof = 32, natural alignment 4):
well-defined under both direct access and `memcpy`. -/
theorem aligned_member_admits_both :
    let bField : FieldAccess := { offset := 16, width := 4, naturalAlign := 4 }
    directAccessWellDefined 32 bField ∧ memcpyAccessWellDefined 32 bField := by
  refine ⟨⟨by decide, by decide, by decide⟩, ?_⟩
  show 16 + 4 ≤ 32
  omega

end QCore.FfiLayoutAttributes
