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
# Enumeration probe under per-unit frontend target flags

Card **ABI-ENUM-UNIT-FRONTEND-FLAGS** (gateway rule 12u, paired with CG30's
`CTargetIdentity` admission in `c_frontend_identity.rs`,
`legacy_dialect_hook.rs`, `typed_access_path.rs`, and
`legacy_enum_projection.rs`).

## What is modelled

1. **Frontend flag admission** (`admitFlags`): models `CTargetIdentity::admit_flags`
   and the closed `CFrontendFlag` vocabulary. Only 64-bit targets (`lp64`,
   `llp64`) are admitted; `-fshort-enums`, `-m32`, ILP32/unknown targets,
   duplicate `--target` or `-mabi`, and simultaneous `--target` + `-arch` are
   refused before any reader runs.
2. **Probe transport** (`probeUnitEnum`): models `typed_access_path::enter_source`
   and `typed_access_path::appended_declarations` forwarding the unit's admitted
   target flags to Clang, failing closed when no source scope is active, when
   the unit spells the reserved probe prefix, or when Clang fails to answer.
3. **Contract comparison & verdict** (`decideEnumAbi`, `evaluateEnumAbi`):
   models `AbiAgreement::read` comparing Clang's probed `Scalar` (via
   `QCore.AbiEnumConstPointer.projection`) against the contract's declared
   `Scalar`, withdrawing on any refusal or width/signedness mismatch into
   `Verdict.unknown` (never `Verdict.safe`).

## What is proved

* Unadmitted flags (`-fshort-enums`, `-m32`, ILP32/unknown targets, duplicate
  target/ABI, or `--target` + `-arch`) are always refused and never yield `safe`.
* Absent source scope, forged probe prefix, failed Clang launch, or
  unprojectable Clang facts always withdraw (`unreadableDeclaration`) and never
  yield `safe`.
* Any width or signedness mismatch between Clang's target answer and the
  contract declaration withdraws (`parameterTypeDisagreement` /
  `returnTypeDisagreement`) and never yields `safe`.
* Pointer-width declarations (`isize`, `usize`) are never `safe` for an
  enumeration.
* `safe` implies admitted frontend flags, a clean Clang probe, and exact scalar
  agreement.
* Concrete LP64 vs LLP64 witness: a non-negative enumeration (`u32` on LP64,
  `i32` on LLP64) agrees only with the scalar matching the unit's target.
-/

namespace QCore.AbiEnumUnitFrontendFlags

open QCore.AbiEnumConstPointer

/-! ## Data models and frontend flags -/

inductive DataModel where
  | lp64
  | llp64
  | ilp32
  | unknown
  deriving DecidableEq, Repr

/-- Closed model of unit frontend flags relevant to enumeration ABI layout.
`shortEnums` and `m32` are outside `CFrontendFlag` and therefore refused. -/
inductive FrontendFlag where
  | target (dm : DataModel)
  | abi (dm : DataModel)
  | arch (dm : DataModel)
  | shortEnums
  | m32
  | otherSafe
  deriving DecidableEq, Repr

def isAdmitted64 : DataModel → Bool
  | .lp64 => true
  | .llp64 => true
  | .ilp32 => false
  | .unknown => false

structure TargetAccumulator where
  triple : Option DataModel := none
  abi : Option DataModel := none
  arch : Option DataModel := none
  deriving DecidableEq, Repr

/-- Step one flag through `CTargetIdentity::admit_flags`. -/
def stepFlag (acc : TargetAccumulator) : FrontendFlag → Option TargetAccumulator
  | .target dm =>
    if acc.triple.isSome || !isAdmitted64 dm then none
    else some { acc with triple := some dm }
  | .abi dm =>
    if acc.abi.isSome || !isAdmitted64 dm then none
    else some { acc with abi := some dm }
  | .arch dm =>
    if !isAdmitted64 dm then none
    else some { acc with arch := acc.arch.or (some dm) }
  | .shortEnums => none
  | .m32 => none
  | .otherSafe => some acc

def foldFlags (acc : TargetAccumulator) : List FrontendFlag → Option TargetAccumulator
  | [] => some acc
  | f :: fs =>
    match stepFlag acc f with
    | some acc' => foldFlags acc' fs
    | none => none

/-- Finalize `CTargetIdentity::data_model` + `admit`: `--target` and `-arch`
cannot both be present; otherwise returns the effective data model (or `none`
for host default). -/
def finalizeTarget (acc : TargetAccumulator) : Option (Option DataModel) :=
  if acc.triple.isSome && acc.arch.isSome then
    none
  else
    let base := acc.triple.or acc.arch
    let effective := acc.abi.or base
    match effective with
    | none => some none
    | some dm => if isAdmitted64 dm then some (some dm) else none

/-- Full frontend flag admission (`CTargetIdentity::admit_flags`). -/
def admitFlags (flags : List FrontendFlag) : Option (Option DataModel) :=
  match foldFlags {} flags with
  | some acc => finalizeTarget acc
  | none => none

/-! ## Probe environment, ABI decisions, and verdicts -/

inductive SlotKind where
  | parameter
  | returnValue
  deriving DecidableEq, Repr

inductive AbiRefusal where
  | unadmittedFrontendFlag
  | unreadableDeclaration
  | parameterTypeDisagreement
  | returnTypeDisagreement
  deriving DecidableEq, Repr

inductive AbiDecision where
  | agreed
  | withdrawn (refusal : AbiRefusal)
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

/-- What `typed_access_path::appended_declarations` observes when probing an
enumeration under the unit's effective data model. -/
structure ProbeEnv where
  sourceScopeActive : Bool
  forgedProbePrefix : Bool
  clangAnswer : DataModel → Option ClangFacts

def probeUnitEnum (env : ProbeEnv) (effectiveModel : DataModel) : Option Scalar :=
  if !env.sourceScopeActive || env.forgedProbePrefix then
    none
  else
    match env.clangAnswer effectiveModel with
    | some facts => projection facts
    | none => none

def disagreementFor : SlotKind → AbiRefusal
  | .parameter => .parameterTypeDisagreement
  | .returnValue => .returnTypeDisagreement

/-- Decide ABI agreement for one contracted enumeration slot under the unit's
frontend flags and host default model. -/
def decideEnumAbi (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar) : AbiDecision :=
  match admitFlags flags with
  | none => .withdrawn .unadmittedFrontendFlag
  | some maybeModel =>
    let effective := maybeModel.getD hostDefault
    match probeUnitEnum env effective with
    | none => .withdrawn .unreadableDeclaration
    | some probed =>
      if probed == declared then .agreed
      else .withdrawn (disagreementFor slot)

def verdictOfDecision : AbiDecision → Verdict
  | .agreed => .safe
  | .withdrawn _ => .unknown

def evaluateEnumAbi (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar) : Verdict :=
  verdictOfDecision (decideEnumAbi hostDefault flags env slot declared)

/-! ## Frontend flag admission theorems -/

theorem foldFlags_none_of_step_none (acc : TargetAccumulator) (f : FrontendFlag)
    (fs : List FrontendFlag) (h : stepFlag acc f = none) :
    foldFlags acc (f :: fs) = none := by
  simp [foldFlags, h]

theorem foldFlags_mem_refused (acc : TargetAccumulator) (flags : List FrontendFlag)
    (bad : FrontendFlag) (hmem : bad ∈ flags)
    (hbad : ∀ a, stepFlag a bad = none) :
    foldFlags acc flags = none := by
  induction flags generalizing acc with
  | nil => cases hmem
  | cons f fs ih =>
    simp only [List.mem_cons] at hmem
    cases hmem with
    | inl heq =>
      subst heq
      simp [foldFlags, hbad]
    | inr htail =>
      unfold foldFlags
      cases hstep : stepFlag acc f with
      | none => rfl
      | some acc' => exact ih acc' htail

/-- `-fshort-enums` is always refused by `admitFlags`. -/
theorem shortEnums_refused (flags : List FrontendFlag)
    (h : FrontendFlag.shortEnums ∈ flags) :
    admitFlags flags = none := by
  unfold admitFlags
  rw [foldFlags_mem_refused {} flags .shortEnums h (fun _ => rfl)]

/-- `-m32` is always refused by `admitFlags`. -/
theorem m32_refused (flags : List FrontendFlag)
    (h : FrontendFlag.m32 ∈ flags) :
    admitFlags flags = none := by
  unfold admitFlags
  rw [foldFlags_mem_refused {} flags .m32 h (fun _ => rfl)]

/-- An ILP32 `--target=` is always refused by `admitFlags`. -/
theorem ilp32_target_refused (flags : List FrontendFlag)
    (h : FrontendFlag.target .ilp32 ∈ flags) :
    admitFlags flags = none := by
  unfold admitFlags
  have hbad : ∀ a, stepFlag a (.target .ilp32) = none := by
    intro a; simp [stepFlag, isAdmitted64]
  rw [foldFlags_mem_refused {} flags (.target .ilp32) h hbad]

/-- An unknown `--target=` is always refused by `admitFlags`. -/
theorem unknown_target_refused (flags : List FrontendFlag)
    (h : FrontendFlag.target .unknown ∈ flags) :
    admitFlags flags = none := by
  unfold admitFlags
  have hbad : ∀ a, stepFlag a (.target .unknown) = none := by
    intro a; simp [stepFlag, isAdmitted64]
  rw [foldFlags_mem_refused {} flags (.target .unknown) h hbad]

/-- Combining `--target=` and `-arch` is refused even when both are 64-bit. -/
theorem target_and_arch_refused (dm1 dm2 : DataModel) :
    admitFlags [.target dm1, .arch dm2] = none := by
  cases dm1 <;> cases dm2 <;> rfl

/-- Duplicate `--target=` is refused. -/
theorem duplicate_target_refused (dm1 dm2 : DataModel) :
    admitFlags [.target dm1, .target dm2] = none := by
  cases dm1 <;> cases dm2 <;> rfl

/-! ## Fail-closed ABI & verdict theorems -/

theorem unadmitted_flags_withdraw (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (href : admitFlags flags = none) :
    decideEnumAbi hostDefault flags env slot declared =
      .withdrawn .unadmittedFrontendFlag := by
  simp [decideEnumAbi, href]

theorem unadmitted_flags_never_safe (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (href : admitFlags flags = none) :
    evaluateEnumAbi hostDefault flags env slot declared = .unknown ∧
    evaluateEnumAbi hostDefault flags env slot declared ≠ .safe := by
  simp [evaluateEnumAbi, decideEnumAbi, verdictOfDecision, href]

theorem missing_source_scope_never_safe (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (hno : env.sourceScopeActive = false) :
    evaluateEnumAbi hostDefault flags env slot declared = .unknown ∧
    evaluateEnumAbi hostDefault flags env slot declared ≠ .safe := by
  unfold evaluateEnumAbi decideEnumAbi
  cases hadm : admitFlags flags with
  | none => simp [verdictOfDecision]
  | some m => simp [probeUnitEnum, hno, verdictOfDecision]

theorem forged_probe_prefix_never_safe (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (hforged : env.forgedProbePrefix = true) :
    evaluateEnumAbi hostDefault flags env slot declared = .unknown ∧
    evaluateEnumAbi hostDefault flags env slot declared ≠ .safe := by
  unfold evaluateEnumAbi decideEnumAbi
  cases hadm : admitFlags flags with
  | none => simp [verdictOfDecision]
  | some m => simp [probeUnitEnum, hforged, verdictOfDecision]

theorem failed_clang_probe_never_safe (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (hfail : ∀ dm, env.clangAnswer dm = none) :
    evaluateEnumAbi hostDefault flags env slot declared = .unknown ∧
    evaluateEnumAbi hostDefault flags env slot declared ≠ .safe := by
  unfold evaluateEnumAbi decideEnumAbi
  cases hadm : admitFlags flags with
  | none => simp [verdictOfDecision]
  | some m => simp [probeUnitEnum, hfail, verdictOfDecision]

theorem mismatched_scalar_never_safe (hostDefault : DataModel) (flags : List FrontendFlag)
    (env : ProbeEnv) (slot : SlotKind) (declared probed : Scalar) (m : Option DataModel)
    (hadm : admitFlags flags = some m)
    (hprobe : probeUnitEnum env (m.getD hostDefault) = some probed)
    (hne : probed ≠ declared) :
    decideEnumAbi hostDefault flags env slot declared =
      .withdrawn (disagreementFor slot) ∧
    evaluateEnumAbi hostDefault flags env slot declared = .unknown := by
  have hbeq : (probed == declared) = false := beq_false_of_ne hne
  simp [evaluateEnumAbi, decideEnumAbi, hadm, hprobe, hbeq, verdictOfDecision]

/-- Pointer-width declarations (`isize`, `usize`) are never `safe` for an
enumeration under any frontend flags or Clang answer. -/
theorem pointer_width_declaration_never_safe (hostDefault : DataModel)
    (flags : List FrontendFlag) (env : ProbeEnv) (slot : SlotKind) :
    evaluateEnumAbi hostDefault flags env slot .isize ≠ .safe ∧
    evaluateEnumAbi hostDefault flags env slot .usize ≠ .safe := by
  have hgen : ∀ target : Scalar,
      (∀ facts, projection facts ≠ some target) →
      evaluateEnumAbi hostDefault flags env slot target ≠ .safe := by
    intro target hnever
    unfold evaluateEnumAbi decideEnumAbi
    cases hadm : admitFlags flags with
    | none => simp [verdictOfDecision]
    | some m =>
      simp only
      unfold probeUnitEnum
      cases hact : env.sourceScopeActive with
      | false => simp [verdictOfDecision]
      | true =>
        cases hforg : env.forgedProbePrefix with
        | true => simp [verdictOfDecision]
        | false =>
          simp only [Bool.not_true, Bool.false_or, Bool.false_eq_true, ↓reduceIte]
          cases hans : env.clangAnswer (m.getD hostDefault) with
          | none => simp [verdictOfDecision]
          | some facts =>
            cases hproj : projection facts with
            | none => simp [hproj, verdictOfDecision]
            | some s =>
              have hne : s ≠ target := fun heq => hnever facts (heq ▸ hproj)
              simp [hproj, verdictOfDecision, hne]
  exact ⟨hgen .isize (fun f => (an_enumeration_never_reads_as_a_pointer_width f).1),
         hgen .usize (fun f => (an_enumeration_never_reads_as_a_pointer_width f).2)⟩

/-- `safe` implies admitted frontend flags, a clean probe, and exact scalar match. -/
theorem safe_implies_admitted_and_exact_match (hostDefault : DataModel)
    (flags : List FrontendFlag) (env : ProbeEnv) (slot : SlotKind) (declared : Scalar)
    (hsafe : evaluateEnumAbi hostDefault flags env slot declared = .safe) :
    ∃ m, admitFlags flags = some m ∧
      env.sourceScopeActive = true ∧
      env.forgedProbePrefix = false ∧
      probeUnitEnum env (m.getD hostDefault) = some declared := by
  unfold evaluateEnumAbi decideEnumAbi at hsafe
  cases hadm : admitFlags flags with
  | none => simp [hadm, verdictOfDecision] at hsafe
  | some m =>
    simp only [hadm] at hsafe
    cases hprobe : probeUnitEnum env (m.getD hostDefault) with
    | none => simp [hprobe, verdictOfDecision] at hsafe
    | some probed =>
      simp only [hprobe] at hsafe
      cases hcmp : (probed == declared) with
      | false => simp [hcmp, verdictOfDecision] at hsafe
      | true =>
        have heq : probed = declared := eq_of_beq hcmp
        subst heq
        have hprobe_orig := hprobe
        unfold probeUnitEnum at hprobe
        cases hact : env.sourceScopeActive with
        | false => simp [hact] at hprobe
        | true =>
          cases hforg : env.forgedProbePrefix with
          | true => simp [hact, hforg] at hprobe
          | false => exact ⟨m, rfl, rfl, rfl, hprobe_orig⟩

theorem joinVerdict_unknown_never_safe (v : Verdict) :
    joinVerdict .unknown v ≠ .safe ∧ joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

/-! ## Concrete cross-target witness (LP64 vs LLP64) -/

/-- For `enum mode_e { MODE_A = 0, MODE_B = 1 }`:
* under LP64 (`x86_64-pc-linux-gnu`), Clang answers `unsigned int` (`noNegative`);
* under LLP64 (`x86_64-pc-windows-msvc`), Clang answers `int` (`negative`). -/
def nonNegativeEnumEnv : ProbeEnv where
  sourceScopeActive := true
  forgedProbePrefix := false
  clangAnswer := fun dm =>
    match dm with
    | .lp64 => some noNegative
    | .llp64 => some negative
    | _ => none

theorem cross_target_nonnegative_enum_distinguished :
    evaluateEnumAbi .lp64 [.target .lp64] nonNegativeEnumEnv .parameter .u32 = .safe ∧
    evaluateEnumAbi .lp64 [.target .lp64] nonNegativeEnumEnv .parameter .i32 = .unknown ∧
    evaluateEnumAbi .lp64 [.target .llp64] nonNegativeEnumEnv .parameter .i32 = .safe ∧
    evaluateEnumAbi .lp64 [.target .llp64] nonNegativeEnumEnv .parameter .u32 = .unknown ∧
    evaluateEnumAbi .lp64 [.shortEnums] nonNegativeEnumEnv .parameter .u32 = .unknown ∧
    evaluateEnumAbi .lp64 [.m32] nonNegativeEnumEnv .parameter .i32 = .unknown ∧
    evaluateEnumAbi .lp64 [.target .ilp32] nonNegativeEnumEnv .parameter .i32 = .unknown := by
  decide

end QCore.AbiEnumUnitFrontendFlags
