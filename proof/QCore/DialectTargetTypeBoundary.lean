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

import QCore.DialectTargetIdentity

/-!
# Dialect, target, flag, and extension type boundary (card CG30-DIALECTS-FLAGS-TYPES)

Formalizes the end-to-end fail-closed conformance boundary of
`crates/qcore-c-gateway/src/c_frontend_identity.rs` and
`crates/qcore-c-gateway/src/legacy_dialect_hook.rs`, building on the core
identity proofs in `QCore.DialectTargetIdentity`.

## Boundary

1. **Closed frontend configuration (dialect, target, ABI, semantic flags)**:
   * Unadmitted `-std=` dialect spellings (e.g., `c18`, `c2x`, `gnu23`, `c++17`),
     unadmitted semantic flags (e.g., `-fwrapv`, `-ffast-math`, `-fshort-enums`),
     duplicate or conflicting target/ABI/arch selections, and non-64-bit
     (`ILP32`) or unrecorded target data models are refused fail-closed
     (`Unknown`, never `Safe`).
   * Default, `LP64`, and `LLP64` 64-bit data models with closed-vocabulary
     dialect and flags are admitted.
2. **Registered dialect differences & digit separators**:
   * Under C23 and C2y, registered unadopted differences (including `nullptr`,
     `bool`, `constexpr`, `[[...]]`, `_Decimal32`/`_Decimal64`/`_Decimal128`,
     and C2y `_Countof` / `0o` / named jumps / condition declarations) and
     digit separators (`1'000`) are refused fail-closed (`Unknown`, never
     `Safe`).
3. **Extension types and AST nodes**:
   * `_Complex` / `_Imaginary` / `ImaginaryLiteral` / `__real` / `__imag`,
     `_BitInt` / `_ExtInt`, fixed-point (`_Fract`/`_Accum`/`_Sat`), and
     uncontracted GNU/Clang vector or matrix types (`vector_size`,
     `ext_vector_type`, shuffle/convert/matrix) are refused fail-closed in
     every dialect (`addRefusal`, never `Safe`, preserving validated `Unsafe`).
   * Only scalar-lane SIMD vector values used exclusively through contracted
     pure-borrowed SIMD callees are admitted as an explicit narrow exception.
4. **Positive control**:
   * Standard C11 LP64/LLP64 scalar/pointer code (e.g., `__SIZE_TYPE__` with
     `q_alloc()` / `q_free()`) with no refused flags, dialect differences, or
     extensions certifies `Safe` when all custody obligations discharge.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.DialectTargetTypeBoundary

open QCore.DialectTargetIdentity

/-- Result of parsing `-std=` against the closed dialect vocabulary
(`CCompilerDialect::from_std_name`). -/
inductive DialectFlag where
  | admitted (d : Dialect)
  | unsupported
  deriving DecidableEq, Repr

/-- Classification of a compiler flag at the closed `CFrontendFlag` boundary. -/
inductive FlagAdmission where
  /-- Flag is in the closed `CFrontendFlag` vocabulary with a recorded
  preservation argument. -/
  | admitted
  /-- Semantic-changing or unknown flag (`-fwrapv`, `-ffast-math`,
  `-fshort-enums`, `-funsigned-char`, etc.) outside `CFrontendFlag`. -/
  | unsupportedSemanticFlag
  deriving DecidableEq, Repr

/-- Structured target/ABI/arch selection state (`CTargetIdentity::admit_flags`). -/
inductive TargetSelection where
  | valid (triple : Option DataModel) (abi : Option DataModel)
  /-- Duplicate `--target`, duplicate `-mabi`, `--target` + `-arch` conflict,
  or unrecorded target/ABI/architecture component. -/
  | invalidOrConflicting
  deriving DecidableEq, Repr

/-- Complete frontend configuration checked before analysis. -/
structure FrontendConfig where
  dialect : DialectFlag
  flags : FlagAdmission
  target : TargetSelection
  deriving DecidableEq, Repr

/-- Whether `FrontendConfig` passes closed-vocabulary admission. -/
def admitFrontendConfig (cfg : FrontendConfig) : Option Dialect :=
  match cfg.dialect, cfg.flags, cfg.target with
  | .admitted d, .admitted, .valid triple abi =>
      if admitDataModel (effectiveModel triple abi) then some d else none
  | _, _, _ => none

/-- Abstract classification of dialect-specific syntax in a translation unit. -/
inductive DialectFeature where
  | baselineC11
  | c23Difference    -- e.g. `nullptr`, `bool`, `constexpr`, `_Decimal32`
  | c2yDifference    -- e.g. `_Countof`, `0o` octal, named `break`, if-decl
  | digitSeparator   -- e.g. `1'000`
  deriving DecidableEq, Repr

/-- Whether `feature` is refused under `d` (`refuse_dialect_differences`,
`digit_separator_refusal`, `dialect_refusal_in_ast`). -/
def dialectFeatureRefused (d : Dialect) (feature : DialectFeature) : Bool :=
  match feature with
  | .baselineC11 => false
  | .c23Difference => match d with
      | .c23 | .c2y => true
      | _ => false
  | .c2yDifference => match d with
      | .c2y => true
      | _ => false
  | .digitSeparator => match d with
      | .c23 | .c2y => true
      | _ => false

/-- Abstract classification of extension types/nodes (`CExtensionFamily`). -/
inductive ExtensionKind where
  | none
  | complex      -- `_Complex`, `_Imaginary`, `ImaginaryLiteral`, `__real`/`__imag`
  | vector       -- GNU `vector_size`, `ext_vector_type`, shuffle/convert/matrix
  | bitPrecise   -- `_BitInt`, `_ExtInt`
  | fixedPoint   -- `_Fract`, `_Accum`, `_Sat`
  deriving DecidableEq, Repr

/-- Whether an extension use is refused (`extension_in_ast_with_contracted_simd`).
Only scalar-lane `vector` uses that are exclusively through contracted
pure-borrowed SIMD callees (`contractedSimd = true`) are admitted. -/
def extensionRefused (ext : ExtensionKind) (contractedSimd : Bool) : Bool :=
  match ext with
  | .none => false
  | .vector => !contractedSimd
  | .complex | .bitPrecise | .fixedPoint => true

/-- End-to-end boundary evaluation for one definition:
1. Refused frontend configuration → `.unknown` (unit rejected before analysis).
2. Refused dialect difference / digit separator → `.unknown` (body withdrawn).
3. Refused extension type/node → `addRefusal baseVerdict` (joins `.unknown`).
4. Otherwise → `baseVerdict`. -/
def evaluateBoundary
    (cfg : FrontendConfig)
    (feature : DialectFeature)
    (ext : ExtensionKind)
    (contractedSimd : Bool)
    (baseVerdict : Verdict) : Verdict :=
  match admitFrontendConfig cfg with
  | Option.none => .unknown
  | some d =>
      if dialectFeatureRefused d feature then
        analyze (withdraw [.read baseVerdict])
      else if extensionRefused ext contractedSimd then
        addRefusal baseVerdict
      else
        baseVerdict

-- ---------------------------------------------------------------------------
-- Core fail-closed theorems
-- ---------------------------------------------------------------------------

theorem unsupported_dialect_flag_refused
    (flags : FlagAdmission) (target : TargetSelection)
    (feature : DialectFeature) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨.unsupported, flags, target⟩ feature ext contractedSimd base = .unknown := by
  rfl

theorem unsupported_semantic_flag_refused
    (dialect : DialectFlag) (target : TargetSelection)
    (feature : DialectFeature) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨dialect, .unsupportedSemanticFlag, target⟩ feature ext contractedSimd base =
      .unknown := by
  cases dialect <;> rfl

theorem invalid_or_conflicting_target_refused
    (dialect : DialectFlag) (flags : FlagAdmission)
    (feature : DialectFeature) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨dialect, flags, .invalidOrConflicting⟩ feature ext contractedSimd base =
      .unknown := by
  cases dialect <;> cases flags <;> rfl

theorem ilp32_triple_refused
    (d : Dialect) (feature : DialectFeature) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨.admitted d, .admitted, .valid (some .ilp32) Option.none⟩
      feature ext contractedSimd base = .unknown := by
  rfl

theorem ilp32_abi_overrides_and_refuses_any_triple
    (d : Dialect) (triple : Option DataModel)
    (feature : DialectFeature) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨.admitted d, .admitted, .valid triple (some .ilp32)⟩
      feature ext contractedSimd base = .unknown := by
  simp [evaluateBoundary, admitFrontendConfig, ilp32_abi_refused]

theorem complex_extension_always_refused
    (cfg : FrontendConfig) (feature : DialectFeature)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary cfg feature .complex contractedSimd base ≠ .safe := by
  unfold evaluateBoundary
  cases hcfg : admitFrontendConfig cfg with
  | none => simp
  | some d =>
      by_cases hf : dialectFeatureRefused d feature
      · simp [hf, withdrawn_is_unknown]
      · simp [hf, extensionRefused, refusal_never_safe]

theorem uncontracted_vector_extension_refused
    (cfg : FrontendConfig) (feature : DialectFeature) (base : Verdict) :
    evaluateBoundary cfg feature .vector false base ≠ .safe := by
  unfold evaluateBoundary
  cases hcfg : admitFrontendConfig cfg with
  | none => simp
  | some d =>
      by_cases hf : dialectFeatureRefused d feature
      · simp [hf, withdrawn_is_unknown]
      · simp [hf, extensionRefused, refusal_never_safe]

theorem bit_precise_extension_always_refused
    (cfg : FrontendConfig) (feature : DialectFeature)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary cfg feature .bitPrecise contractedSimd base ≠ .safe := by
  unfold evaluateBoundary
  cases hcfg : admitFrontendConfig cfg with
  | none => simp
  | some d =>
      by_cases hf : dialectFeatureRefused d feature
      · simp [hf, withdrawn_is_unknown]
      · simp [hf, extensionRefused, refusal_never_safe]

theorem fixed_point_extension_always_refused
    (cfg : FrontendConfig) (feature : DialectFeature)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary cfg feature .fixedPoint contractedSimd base ≠ .safe := by
  unfold evaluateBoundary
  cases hcfg : admitFrontendConfig cfg with
  | none => simp
  | some d =>
      by_cases hf : dialectFeatureRefused d feature
      · simp [hf, withdrawn_is_unknown]
      · simp [hf, extensionRefused, refusal_never_safe]

theorem c23_difference_refused_under_c23_and_c2y
    (d : Dialect) (hd : d = .c23 ∨ d = .c2y)
    (target : TargetSelection) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨.admitted d, .admitted, target⟩ .c23Difference ext contractedSimd base =
      .unknown := by
  rcases hd with rfl | rfl <;>
  · cases target with
    | invalidOrConflicting => rfl
    | valid triple abi =>
        unfold evaluateBoundary admitFrontendConfig
        cases h : admitDataModel (effectiveModel triple abi) <;>
          simp [h, dialectFeatureRefused, withdrawn_is_unknown]

theorem digit_separator_refused_under_c23_and_c2y
    (d : Dialect) (hd : d = .c23 ∨ d = .c2y)
    (target : TargetSelection) (ext : ExtensionKind)
    (contractedSimd : Bool) (base : Verdict) :
    evaluateBoundary ⟨.admitted d, .admitted, target⟩ .digitSeparator ext contractedSimd base =
      .unknown := by
  rcases hd with rfl | rfl <;>
  · cases target with
    | invalidOrConflicting => rfl
    | valid triple abi =>
        unfold evaluateBoundary admitFrontendConfig
        cases h : admitDataModel (effectiveModel triple abi) <;>
          simp [h, dialectFeatureRefused, withdrawn_is_unknown]

theorem extension_refusal_preserves_violated
    (cfg : FrontendConfig) (d : Dialect)
    (hcfg : admitFrontendConfig cfg = some d)
    (feature : DialectFeature) (hf : dialectFeatureRefused d feature = false)
    (ext : ExtensionKind) (contractedSimd : Bool)
    (hext : extensionRefused ext contractedSimd = true) :
    evaluateBoundary cfg feature ext contractedSimd .violated = .violated := by
  simp [evaluateBoundary, hcfg, hf, hext, refusal_keeps_unsafe]

-- ---------------------------------------------------------------------------
-- Positive controls & exact characterization of Safe
-- ---------------------------------------------------------------------------

theorem standard_c11_lp64_and_llp64_certify_safe
    (triple : Option DataModel)
    (ht : triple = Option.none ∨ triple = some .lp64 ∨ triple = some .llp64) :
    evaluateBoundary ⟨.admitted .c11, .admitted, .valid triple Option.none⟩
      .baselineC11 .none false .safe = .safe := by
  rcases ht with rfl | rfl | rfl <;> rfl

theorem safe_requires_admitted_boundary
    (cfg : FrontendConfig) (feature : DialectFeature)
    (ext : ExtensionKind) (contractedSimd : Bool) (base : Verdict)
    (hsafe : evaluateBoundary cfg feature ext contractedSimd base = .safe) :
    ∃ d, admitFrontendConfig cfg = some d ∧
      dialectFeatureRefused d feature = false ∧
      extensionRefused ext contractedSimd = false ∧
      base = .safe := by
  unfold evaluateBoundary at hsafe
  cases hcfg : admitFrontendConfig cfg with
  | none =>
      simp [hcfg] at hsafe
  | some d =>
      simp [hcfg] at hsafe
      by_cases hf : dialectFeatureRefused d feature
      · simp [hf, withdrawn_is_unknown] at hsafe
      · simp [hf] at hsafe
        by_cases he : extensionRefused ext contractedSimd
        · simp [he] at hsafe
          exact absurd hsafe (refusal_never_safe base)
        · simp [he] at hsafe
          exact ⟨d, rfl, Bool.eq_false_iff.mpr hf, Bool.eq_false_iff.mpr he, hsafe⟩

-- ---------------------------------------------------------------------------
-- Alignment with QCore.DialectTargetIdentity
-- ---------------------------------------------------------------------------

theorem alignment_with_identity_admit_data_model
    (d : Dialect) (triple abi : Option DataModel) :
    (admitFrontendConfig ⟨.admitted d, .admitted, .valid triple abi⟩).isSome =
      admitDataModel (effectiveModel triple abi) := by
  unfold admitFrontendConfig
  cases h : admitDataModel (effectiveModel triple abi) <;> simp [h]

theorem alignment_with_identity_evidence_separation
    {cache : List (Key × Verdict)} {k : Key}
    (h : ∀ entry ∈ cache, entry.1.dialect ≠ k.dialect) :
    lookup cache k = Option.none :=
  no_reuse_across_dialects h

theorem alignment_with_identity_target_separation
    {cache : List (Key × Verdict)} {k : Key}
    (h : ∀ entry ∈ cache, entry.1.target ≠ k.target ∨ entry.1.abi ≠ k.abi) :
    lookup cache k = Option.none :=
  no_reuse_across_targets h

end QCore.DialectTargetTypeBoundary
