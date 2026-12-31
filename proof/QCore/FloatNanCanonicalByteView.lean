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

import QCore.Ieee754
import QCore.FloatPayloads

/-! Canonical NaN byte view for typed float `Buffer` payloads (card
`W48-QR-FLOAT-NAN-BYTE-VIEW`).

At every typed `Buffer<f32>`/`Buffer<f64>` allocation and whole-payload write,
both the Rust reference evaluator (`task_execution/reference.rs`) and the
emitted C11 helpers (`qcore_buffer_canonical_f32`/`qcore_buffer_canonical_f64`)
replace every NaN bit pattern (regardless of sign bit or payload) by the
unique canonical quiet NaN (`0x7FC00000` for `f32`, `0x7FF8000000000000` for
`f64`), leaving every non-NaN bit pattern (`-0.0`, `+0.0`, `±inf`, subnormals,
normals) bit-for-bit untouched.

Proved here with zero `sorry` and zero project axioms:
* `canonicalize_idempotent`, `canonicalizeF32_idempotent`,
  `canonicalizeF64_idempotent`: canonicalisation is idempotent on every bit
  pattern.
* `canonicalize_nan_eq`, `canonicalizeF32_nan`, `canonicalizeF64_nan`,
  `canonicalize_nan_bytes_unique`: every NaN (regardless of sign bit or
  payload) maps to the single canonical quiet NaN bit pattern and identical
  little-endian byte view (`[0x00, 0x00, 0xC0, 0x7F]` for `f32`,
  `[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF8, 0x7F]` for `f64`).
* `canonicalize_non_nan`, `canonicalizeF32_non_nan`, `canonicalizeF64_non_nan`:
  every non-NaN bit pattern is preserved bit-for-bit (including `-0.0`, `+0.0`,
  `±inf`, subnormals and normals), with its byte view unchanged.
* `canonicalize_preserves_decode`: canonicalisation preserves the IEEE 754
  datum denoted by every pattern.
* `canonicalize_preserves_pattern_width`: canonicalisation keeps every pattern
  within the format's byte width. -/
namespace QCore.FloatNanCanonicalByteView

open QCore.Ieee754
open QCore.FloatPayloads

/-- Whether bit pattern `bits` decodes to a NaN in format `f`. -/
def isNaNPattern (f : Format) (bits : Nat) : Bool :=
  decide (decode f bits = .nan)

/-- Canonicalise a bit pattern of format `f`: map every NaN to `quietNaN f`,
leaving every non-NaN pattern bit-for-bit unchanged. -/
def canonicalize (f : Format) (bits : Nat) : Nat :=
  if isNaNPattern f bits then quietNaN f else bits

/-- Canonicalise an `f32` (`binary32`) bit pattern. -/
def canonicalizeF32 (bits : Nat) : Nat :=
  canonicalize binary32 bits

/-- Canonicalise an `f64` (`binary64`) bit pattern. -/
def canonicalizeF64 (bits : Nat) : Nat :=
  canonicalize binary64 bits

/-- The canonical quiet NaN pattern is itself a NaN. -/
theorem isNaNPattern_quietNaN {f : Format} (hf : f.Valid) :
    isNaNPattern f (quietNaN f) = true := by
  unfold isNaNPattern
  exact decide_eq_true (decode_encode hf (d := .nan) trivial)

/-- **Every NaN maps to the unique canonical quiet NaN** regardless of sign bit
or payload. -/
theorem canonicalize_nan_eq (f : Format) {bits : Nat} (h : isNaNPattern f bits = true) :
    canonicalize f bits = quietNaN f := by
  simp [canonicalize, h]

/-- **Every non-NaN pattern is preserved bit-for-bit** (`-0.0`, `+0.0`, `±inf`,
subnormals, normals). -/
theorem canonicalize_non_nan (f : Format) {bits : Nat} (h : isNaNPattern f bits = false) :
    canonicalize f bits = bits := by
  simp [canonicalize, h]

/-- **Idempotence** for any valid IEEE 754 format. -/
theorem canonicalize_idempotent {f : Format} (hf : f.Valid) (bits : Nat) :
    canonicalize f (canonicalize f bits) = canonicalize f bits := by
  cases h : isNaNPattern f bits with
  | true =>
    simp [canonicalize, h, isNaNPattern_quietNaN hf]
  | false =>
    simp [canonicalize, h]

/-- **Semantic preservation**: canonicalisation never changes the IEEE 754
datum denoted by a bit pattern. -/
theorem canonicalize_preserves_decode {f : Format} (hf : f.Valid) (bits : Nat) :
    decode f (canonicalize f bits) = decode f bits := by
  cases h : isNaNPattern f bits with
  | true =>
    have hnan : decode f bits = .nan := of_decide_eq_true h
    rw [canonicalize_nan_eq f h, hnan]
    exact decode_encode hf (d := .nan) trivial
  | false =>
    rw [canonicalize_non_nan f h]

/-- **Width preservation**: canonicalising a pattern of width `f.width` keeps
it below `2 ^ f.width`. -/
theorem canonicalize_lt {f : Format} (hf : f.Valid) {bits : Nat} (hb : bits < 2 ^ f.width) :
    canonicalize f bits < 2 ^ f.width := by
  cases h : isNaNPattern f bits with
  | true =>
    rw [canonicalize_nan_eq f h]
    exact encode_lt hf (d := .nan) trivial
  | false =>
    rw [canonicalize_non_nan f h]
    exact hb

/-- **Uniqueness of the NaN byte view**: any two NaNs (regardless of sign bit
or payload) have identical canonical byte representations. -/
theorem canonicalize_nan_bytes_unique (f : Format) (n : Nat) {a b : Nat}
    (ha : isNaNPattern f a = true) (hb : isNaNPattern f b = true) :
    toBytes n (canonicalize f a) = toBytes n (canonicalize f b) := by
  rw [canonicalize_nan_eq f ha, canonicalize_nan_eq f hb]

/-! ## Binary32 (`f32`) and Binary64 (`f64`) instances -/

theorem canonicalizeF32_idempotent (bits : Nat) :
    canonicalizeF32 (canonicalizeF32 bits) = canonicalizeF32 bits :=
  canonicalize_idempotent binary32_valid bits

theorem canonicalizeF64_idempotent (bits : Nat) :
    canonicalizeF64 (canonicalizeF64 bits) = canonicalizeF64 bits :=
  canonicalize_idempotent binary64_valid bits

theorem canonicalizeF32_nan {bits : Nat} (h : isNaNPattern binary32 bits = true) :
    canonicalizeF32 bits = 0x7FC00000 := by
  rw [canonicalizeF32, canonicalize_nan_eq binary32 h, quietNaN_binary32]

theorem canonicalizeF64_nan {bits : Nat} (h : isNaNPattern binary64 bits = true) :
    canonicalizeF64 bits = 0x7FF8000000000000 := by
  rw [canonicalizeF64, canonicalize_nan_eq binary64 h, quietNaN_binary64]

theorem canonicalizeF32_non_nan {bits : Nat} (h : isNaNPattern binary32 bits = false) :
    canonicalizeF32 bits = bits :=
  canonicalize_non_nan binary32 h

theorem canonicalizeF64_non_nan {bits : Nat} (h : isNaNPattern binary64 bits = false) :
    canonicalizeF64 bits = bits :=
  canonicalize_non_nan binary64 h

/-- Canonical `f32` NaN little-endian bytes are `[0x00, 0x00, 0xC0, 0x7F]`. -/
theorem canonicalizeF32_nan_bytes {bits : Nat} (h : isNaNPattern binary32 bits = true) :
    toBytes 4 (canonicalizeF32 bits) = [0x00, 0x00, 0xC0, 0x7F] := by
  rw [canonicalizeF32_nan h]
  decide

/-- Canonical `f64` NaN little-endian bytes are
`[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF8, 0x7F]`. -/
theorem canonicalizeF64_nan_bytes {bits : Nat} (h : isNaNPattern binary64 bits = true) :
    toBytes 8 (canonicalizeF64 bits) = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF8, 0x7F] := by
  rw [canonicalizeF64_nan h]
  decide

/-- Concrete witness: signed zeros (`+0.0`, `-0.0`), infinities (`+inf`, `-inf`),
and negative/signaling/payload NaNs behave as specified in both `f32` and `f64`. -/
theorem canonicalizeF32_witnesses :
    canonicalizeF32 0x00000000 = 0x00000000 ∧
    canonicalizeF32 0x80000000 = 0x80000000 ∧
    toBytes 4 (canonicalizeF32 0x80000000) = [0x00, 0x00, 0x00, 0x80] ∧
    canonicalizeF32 0x7F800000 = 0x7F800000 ∧
    canonicalizeF32 0xFF800000 = 0xFF800000 ∧
    canonicalizeF32 0xFFC00000 = 0x7FC00000 ∧
    canonicalizeF32 0x7F800001 = 0x7FC00000 ∧
    canonicalizeF32 0xFFFFFFFF = 0x7FC00000 := by
  decide

theorem canonicalizeF64_witnesses :
    canonicalizeF64 0x0000000000000000 = 0x0000000000000000 ∧
    canonicalizeF64 0x8000000000000000 = 0x8000000000000000 ∧
    toBytes 8 (canonicalizeF64 0x8000000000000000) =
      [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80] ∧
    canonicalizeF64 0x7FF0000000000000 = 0x7FF0000000000000 ∧
    canonicalizeF64 0xFFF0000000000000 = 0xFFF0000000000000 ∧
    canonicalizeF64 0xFFF8000000000000 = 0x7FF8000000000000 ∧
    canonicalizeF64 0x7FF0000000000001 = 0x7FF8000000000000 ∧
    canonicalizeF64 0xFFFFFFFFFFFFFFFF = 0x7FF8000000000000 := by
  decide

end QCore.FloatNanCanonicalByteView
