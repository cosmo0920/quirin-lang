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
# Card `W48-QRLIB-LONG-SPELLING`: data-model-aware `c_long` / `c_ulong`

Formalizes the data-model width projection and C type compatibility rules for
`c_long` and `c_ulong` (C `long` and `unsigned long`):

1. **Data-model width projection soundness**: under a recorded target, `c_long`
   and `c_ulong` project to 64 bits on LP64 (Linux/macOS x86_64/aarch64) and
   32 bits on LLP64 (64-bit Windows) and ILP32 (32-bit platforms).
2. **Fail-closed without a recorded target**: without a recorded target (or
   with an unrecognized target data model), `c_long` / `c_ulong` width
   projection refuses (`none`) — never guessing LP64 or LLP64.
3. **Distinction from fixed-width `int64_t`**: on macOS (`int64_t = long long`,
   `long` is a distinct 64-bit type) and Windows LLP64 (`int64_t = long long`,
   `long` is 32-bit), `int64_t` is NOT C11-compatible with `long`, whereas
   `c_long` (emitted as `long`) IS C11-compatible with `long` on every
   platform.
4. **Value range soundness**: on LLP64/ILP32, every value outside the signed
   32-bit range `[-2^31, 2^31 - 1]` is rejected for `c_long`, whereas LP64
   admits the full signed 64-bit range `[-2^63, 2^63 - 1]`.
-/

namespace QCore.QrlibLongSpelling

/-- The C data model of a recorded target. -/
inductive CDataModel where
  | lp64
  | llp64
  | ilp32
  deriving DecidableEq, Repr

/-- Platform family relevant to C `long` vs `int64_t` type identity. -/
inductive PlatformAbi where
  /-- Linux LP64: `long` is 64-bit and `int64_t` is `typedef long`. -/
  | linuxLp64
  /-- macOS LP64: `long` is 64-bit, `int64_t` is `typedef long long` (distinct C type). -/
  | macosLp64
  /-- Windows LLP64: `long` is 32-bit, `int64_t` is `typedef long long`. -/
  | windowsLlp64
  /-- 32-bit ILP32: `long` is 32-bit, `int64_t` is `typedef long long`. -/
  | ilp32
  deriving DecidableEq, Repr

/-- Data model of each recognized platform ABI. -/
def PlatformAbi.dataModel : PlatformAbi → CDataModel
  | .linuxLp64 => .lp64
  | .macosLp64 => .lp64
  | .windowsLlp64 => .llp64
  | .ilp32 => .ilp32

/-- Recorded target: either a recognized platform ABI or an unrecognized target. -/
inductive RecordedTarget where
  | recognized (abi : PlatformAbi)
  | unrecognized
  deriving DecidableEq, Repr

/-- The C integer rank of a scalar type in C11. -/
inductive CIntType where
  | cInt32
  | cLong
  | cULong
  | cLongLong
  | cULongLong
  deriving DecidableEq, Repr

/-- The QCore scalar types contrasted by `W48-QRLIB-LONG-SPELLING`. -/
inductive Spelling where
  | i32
  | i64
  | u64
  | cLong
  | cULong
  deriving DecidableEq, Repr

/-- Width in bits of C `long` / `unsigned long` under a C data model. -/
def CDataModel.longBits : CDataModel → Nat
  | .lp64 => 64
  | .llp64 => 32
  | .ilp32 => 32

/-- Extract the C data model of a recorded target, failing closed on `none` or
    `unrecognized`. -/
def targetDataModel : Option RecordedTarget → Option CDataModel
  | none => none
  | some .unrecognized => none
  | some (.recognized abi) => some abi.dataModel

/-- Width in bits of a QCore spelling under an optional recorded target.
    `c_long` and `c_ulong` fail closed (`none`) without a recognized recorded
    target. -/
def spellingBits (s : Spelling) (target : Option RecordedTarget) : Option Nat :=
  match s with
  | .i32 => some 32
  | .i64 | .u64 => some 64
  | .cLong | .cULong => (targetDataModel target).map CDataModel.longBits

/-- Canonical C11 integer type emitted for each QCore spelling on a platform. -/
def canonicalCType (abi : PlatformAbi) : Spelling → CIntType
  | .i32 => .cInt32
  | .i64 =>
      match abi with
      | .linuxLp64 => .cLong
      | .macosLp64 | .windowsLlp64 | .ilp32 => .cLongLong
  | .u64 =>
      match abi with
      | .linuxLp64 => .cULong
      | .macosLp64 | .windowsLlp64 | .ilp32 => .cULongLong
  | .cLong => .cLong
  | .cULong => .cULong

/-- C11 compatibility between a QCore spelling's emitted C type and a header
    declaration's canonical C type on `abi`. -/
def headerCompatible (abi : PlatformAbi) (s : Spelling) (hdr : CIntType) : Bool :=
  decide (canonicalCType abi s = hdr)

/-- Signedness of a spelling. -/
def Spelling.isSigned : Spelling → Bool
  | .i32 | .i64 | .cLong => true
  | .u64 | .cULong => false

/-- Inclusive integer value range `(low, high)` for a spelling under `target`,
    failing closed (`none`) when the width is unknown. -/
def valueRange (s : Spelling) (target : Option RecordedTarget) : Option (Int × Int) :=
  match spellingBits s target with
  | none => none
  | some bits =>
      if s.isSigned then
        let half : Int := (2 : Int) ^ (bits - 1)
        some (-half, half - 1)
      else
        let bound : Int := (2 : Int) ^ bits
        some (0, bound - 1)

/-- Whether `v` is an admitted value of `s` under `target`. -/
def valueAdmitted (s : Spelling) (v : Int) (target : Option RecordedTarget) : Bool :=
  match valueRange s target with
  | none => false
  | some (lo, hi) => decide (lo ≤ v ∧ v ≤ hi)

-- ---------------------------------------------------------------------------
-- Theorems
-- ---------------------------------------------------------------------------

/-- On LP64 (Linux and macOS), `c_long` and `c_ulong` project to 64 bits. -/
theorem lp64_long_bits (abi : PlatformAbi) (h : abi.dataModel = .lp64) :
    spellingBits .cLong (some (.recognized abi)) = some 64 ∧
    spellingBits .cULong (some (.recognized abi)) = some 64 := by
  simp [spellingBits, targetDataModel, h, CDataModel.longBits]

/-- On LLP64 (64-bit Windows), `c_long` and `c_ulong` project to 32 bits. -/
theorem llp64_long_bits :
    spellingBits .cLong (some (.recognized .windowsLlp64)) = some 32 ∧
    spellingBits .cULong (some (.recognized .windowsLlp64)) = some 32 := by
  simp [spellingBits, targetDataModel, PlatformAbi.dataModel, CDataModel.longBits]

/-- On ILP32, `c_long` and `c_ulong` project to 32 bits. -/
theorem ilp32_long_bits :
    spellingBits .cLong (some (.recognized .ilp32)) = some 32 ∧
    spellingBits .cULong (some (.recognized .ilp32)) = some 32 := by
  simp [spellingBits, targetDataModel, PlatformAbi.dataModel, CDataModel.longBits]

/-- Fail-closed: without a recorded target, `c_long` and `c_ulong` have no width
    and admit no value. -/
theorem no_target_refuses_c_long (v : Int) :
    spellingBits .cLong none = none ∧
    spellingBits .cULong none = none ∧
    valueAdmitted .cLong v none = false ∧
    valueAdmitted .cULong v none = false := by
  simp [spellingBits, targetDataModel, valueAdmitted, valueRange]

/-- Fail-closed: an unrecognized recorded target also refuses `c_long`/`c_ulong`. -/
theorem unrecognized_target_refuses_c_long (v : Int) :
    spellingBits .cLong (some .unrecognized) = none ∧
    spellingBits .cULong (some .unrecognized) = none ∧
    valueAdmitted .cLong v (some .unrecognized) = false ∧
    valueAdmitted .cULong v (some .unrecognized) = false := by
  simp [spellingBits, targetDataModel, valueAdmitted, valueRange]

/-- `c_long` is C11-compatible with a `long` header declaration (such as
    `long lrint(double)`) on EVERY platform ABI. -/
theorem c_long_matches_long_everywhere (abi : PlatformAbi) :
    headerCompatible abi .cLong .cLong = true ∧
    headerCompatible abi .cULong .cULong = true := by
  simp [headerCompatible, canonicalCType]

/-- Fixed-width `int64_t` (`i64`) is NOT C11-compatible with `long` on macOS
    or Windows LLP64 (or ILP32) — explaining why `lrint` cannot be declared
    with `i64`. -/
theorem int64_incompatible_with_long_on_macos_and_windows :
    headerCompatible .macosLp64 .i64 .cLong = false ∧
    headerCompatible .windowsLlp64 .i64 .cLong = false ∧
    headerCompatible .ilp32 .i64 .cLong = false := by
  decide

/-- `c_long` is distinct from `long long` on every platform ABI. -/
theorem c_long_distinct_from_long_long (abi : PlatformAbi) :
    headerCompatible abi .cLong .cLongLong = false := by
  cases abi <;> decide

/-- A 64-bit value `2^31` is admitted for `c_long` on LP64 (Linux/macOS) but
    rejected on LLP64 (Windows x64) and ILP32. -/
theorem lp64_vs_llp64_range_separation :
    valueAdmitted .cLong (2 ^ 31) (some (.recognized .linuxLp64)) = true ∧
    valueAdmitted .cLong (2 ^ 31) (some (.recognized .macosLp64)) = true ∧
    valueAdmitted .cLong (2 ^ 31) (some (.recognized .windowsLlp64)) = false ∧
    valueAdmitted .cLong (2 ^ 31) (some (.recognized .ilp32)) = false := by
  decide

end QCore.QrlibLongSpelling
