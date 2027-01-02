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
# Unvalidated callee bodies publish no summary
(card `W44-CALLEE-BODY-DOES-NOT-VALIDATE`)

Formalizes the fail-closed conformance boundary for
`W44-CALLEE-BODY-DOES-NOT-VALIDATE`: a local helper whose own body does not
validate (whether `Unknown` due to an uncontracted call or inline assembly,
`Unsafe` due to a resource leak or double release, `Pending`, or carrying any
diagnostic, lifetime effect, removal effect, or unmatched exit observation)
must yield **no** summary to its callers, so every caller invoking it stays
non-`Safe` (`Unknown` for an otherwise clean caller), while a clean validated
local helper publishes its `Borrowed` summary and allows its caller to certify
`Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_summary.rs`
  (`observations_match_class_with_declared_const_dropped`,
  `observations_match_contract`, `infer_cfg_summary`, `infer_lifetime_summary`,
  `infer_validated_summary`, `derive_custody_summaries`)
* `crates/qcore-c-gateway/src/legacy_uncontracted_access.rs`
  (uncontracted-call refusal `"call to uncontracted function `<callee>`"`)
* `crates/qcore-c-gateway/tests/callee_body_unvalidated.rs`

Key invariants proved:
1. **Single publication gate:** `publishSummary` returns `some candidate` if
   and only if `status = .safe`, `diagnosticsEmpty = true`,
   `lifetimeEffectsEmpty = true`, `removalEffectsEmpty = true`, and
   `observationsMatch = true`.
2. **Fail-closed negative controls:**
   * Any non-`Safe` callee body (`Unknown`, `Unsafe`, or `Pending`) yields
     `none`, so its caller can never certify `Safe` and a clean caller is
     exactly `Unknown`.
   * Any diagnostic-bearing, lifetime-effect-bearing, removal-effect-bearing,
     or observation-mismatched body yields `none`.
   * Concrete local helpers with an uncontracted call (`Unknown`), inline
     `__asm__` (`Unknown`), a resource leak (`Unsafe`), or a double release
     (`Unsafe`) each yield `none` and force their clean caller to `Unknown`.
3. **Positive control:** a clean local helper calling a borrowed contract
   (`r_borrow_code(p)`) validates `Safe` with empty diagnostics and publishes
   its `Borrowed` summary, allowing its clean caller to certify `Safe`.
-/

namespace QCore.CalleeBodyUnvalidated

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Summary contracts and body validation gate (`legacy_summary.rs`) -/

/-- Parameter custody mode published by an inferred summary. -/
inductive ParamMode where
  | borrowed
  | owned (nullable : Bool)
  | released (nullable : Bool)
  | out (nullable : Bool)
  deriving DecidableEq, Repr

/-- Return custody mode published by an inferred summary. -/
inductive ReturnMode where
  | none_
  | owned (nullable : Bool)
  | derived (paramIndex : Nat)
  deriving DecidableEq, Repr

/-- Inferred summary contract for a local helper function. -/
structure SummaryContract where
  parameters : List ParamMode
  result : ReturnMode
  deriving DecidableEq, Repr

/-- Standard single-parameter `Borrowed` / `None` helper summary
    (e.g. `static void clean_helper(void *p) { r_borrow_code(p); }`). -/
def borrowedHelperSummary : SummaryContract :=
  { parameters := [.borrowed], result := .none_ }

/-- Mirror of the body validation checks in
    `observations_match_class_with_declared_const_dropped`
    (`crates/qcore-c-gateway/src/legacy_summary.rs`). -/
structure BodyValidation where
  status : AnalysisStatus
  diagnosticsEmpty : Bool
  lifetimeEffectsEmpty : Bool
  removalEffectsEmpty : Bool
  observationsMatch : Bool
  deriving DecidableEq, Repr

/-- Predicate matching the fail-closed summary publication gate in
    `legacy_summary.rs`: `summary.status == AnalysisStatus::Safe`,
    `summary.diagnostics.is_empty()`, `summary.lifetime_effects.is_empty()`,
    `!has_removal_effects(&summary.cfg)`, and all exit observations match. -/
def bodyValidates (v : BodyValidation) : Bool :=
  (v.status == .safe) &&
    v.diagnosticsEmpty &&
    v.lifetimeEffectsEmpty &&
    v.removalEffectsEmpty &&
    v.observationsMatch

/-- Single publication gate between an inferred candidate and the caller
    contract environment. -/
def publishSummary (v : BodyValidation) (candidate : SummaryContract) :
    Option SummaryContract :=
  if bodyValidates v then some candidate else none

/-! ## 3. Gate soundness theorems -/

theorem publishSummary_iff (v : BodyValidation) (candidate out : SummaryContract) :
    publishSummary v candidate = some out ↔
      v.status = .safe ∧
      v.diagnosticsEmpty = true ∧
      v.lifetimeEffectsEmpty = true ∧
      v.removalEffectsEmpty = true ∧
      v.observationsMatch = true ∧
      out = candidate := by
  constructor
  · intro h
    cases v with
    | mk status diag life rem obs =>
      cases status <;> cases diag <;> cases life <;> cases rem <;> cases obs <;>
        simp [publishSummary, bodyValidates] at h
      exact ⟨rfl, rfl, rfl, rfl, rfl, h.symm⟩
  · rintro ⟨h1, h2, h3, h4, h5, rfl⟩
    simp [publishSummary, bodyValidates, h1, h2, h3, h4, h5]

theorem non_safe_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.status ≠ .safe) :
    publishSummary v candidate = none := by
  unfold publishSummary bodyValidates
  cases hStatus : v.status with
  | safe => exact absurd hStatus h
  | pending => rfl
  | unknown => rfl
  | unsafe_ => rfl

theorem unknown_callee_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.status = .unknown) :
    publishSummary v candidate = none :=
  non_safe_never_publishes v candidate (by rw [h]; decide)

theorem unsafe_callee_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.status = .unsafe_) :
    publishSummary v candidate = none :=
  non_safe_never_publishes v candidate (by rw [h]; decide)

theorem pending_callee_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.status = .pending) :
    publishSummary v candidate = none :=
  non_safe_never_publishes v candidate (by rw [h]; decide)

theorem diagnostic_bearing_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.diagnosticsEmpty = false) :
    publishSummary v candidate = none := by
  unfold publishSummary bodyValidates
  rw [h]
  cases v.status <;> rfl

theorem lifetime_effect_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.lifetimeEffectsEmpty = false) :
    publishSummary v candidate = none := by
  unfold publishSummary bodyValidates
  rw [h]
  cases v.status <;> cases v.diagnosticsEmpty <;> rfl

theorem removal_effect_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.removalEffectsEmpty = false) :
    publishSummary v candidate = none := by
  unfold publishSummary bodyValidates
  rw [h]
  cases v.status <;> cases v.diagnosticsEmpty <;> cases v.lifetimeEffectsEmpty <;> rfl

theorem unmatched_observations_never_publishes (v : BodyValidation) (candidate : SummaryContract)
    (h : v.observationsMatch = false) :
    publishSummary v candidate = none := by
  unfold publishSummary bodyValidates
  rw [h]
  cases v.status <;> cases v.diagnosticsEmpty <;>
    cases v.lifetimeEffectsEmpty <;> cases v.removalEffectsEmpty <;> rfl

/-! ## 4. Caller call-site analysis -/

/-- Caller verdict after invoking a local helper whose published summary is
    `calleeSummary`. When `calleeSummary = none`, the call site is refused as
    `"call to uncontracted function `<callee>`"` (`AnalysisStatus.unknown`),
    joined with the caller's existing status. When `calleeSummary = some _`
    (and the caller satisfies the contract's preconditions), the call site
    discharges cleanly (`AnalysisStatus.safe`). -/
def analyzeCallerCall (calleeSummary : Option SummaryContract)
    (callerPrefix : AnalysisStatus) : AnalysisStatus :=
  match calleeSummary with
  | none => joinStatus callerPrefix .unknown
  | some _ => joinStatus callerPrefix .safe

theorem caller_of_unpublished_never_safe (v : BodyValidation) (candidate : SummaryContract)
    (callerPrefix : AnalysisStatus)
    (hNone : publishSummary v candidate = none) :
    analyzeCallerCall (publishSummary v candidate) callerPrefix ≠ .safe := by
  rw [hNone]
  exact joinStatus_unknown_never_safe callerPrefix

theorem clean_caller_of_unpublished_is_unknown (v : BodyValidation)
    (candidate : SummaryContract)
    (hNone : publishSummary v candidate = none) :
    analyzeCallerCall (publishSummary v candidate) .safe = .unknown := by
  rw [hNone]
  rfl

theorem caller_of_non_safe_callee_never_safe (v : BodyValidation)
    (candidate : SummaryContract) (callerPrefix : AnalysisStatus)
    (hNonSafe : v.status ≠ .safe) :
    analyzeCallerCall (publishSummary v candidate) callerPrefix ≠ .safe :=
  caller_of_unpublished_never_safe v candidate callerPrefix
    (non_safe_never_publishes v candidate hNonSafe)

theorem clean_caller_of_non_safe_callee_is_unknown (v : BodyValidation)
    (candidate : SummaryContract) (hNonSafe : v.status ≠ .safe) :
    analyzeCallerCall (publishSummary v candidate) .safe = .unknown :=
  clean_caller_of_unpublished_is_unknown v candidate
    (non_safe_never_publishes v candidate hNonSafe)

/-! ## 5. Concrete W44-CALLEE-BODY-DOES-NOT-VALIDATE scenarios -/

/-- Local helper body shapes exercised by `callee_body_unvalidated.rs`. -/
inductive HelperBodyKind where
  /-- Local helper calls an uncontracted function (`Unknown`). -/
  | uncontractedCall
  /-- Local helper contains inline `__asm__` (`Unknown`). -/
  | inlineAsm
  /-- Local helper allocates and leaks a resource (`Unsafe`). -/
  | resourceLeak
  /-- Local helper double-releases a resource (`Unsafe`). -/
  | doubleRelease
  /-- Clean local helper calling `r_borrow_code(p)` (`Safe`, `Borrowed`). -/
  | cleanBorrowed
  deriving DecidableEq, Repr

/-- Validation outcome produced for each helper body kind. -/
def validateHelperBody : HelperBodyKind → BodyValidation
  | .uncontractedCall =>
      { status := .unknown
        diagnosticsEmpty := false
        lifetimeEffectsEmpty := true
        removalEffectsEmpty := true
        observationsMatch := false }
  | .inlineAsm =>
      { status := .unknown
        diagnosticsEmpty := false
        lifetimeEffectsEmpty := true
        removalEffectsEmpty := true
        observationsMatch := false }
  | .resourceLeak =>
      { status := .unsafe_
        diagnosticsEmpty := false
        lifetimeEffectsEmpty := true
        removalEffectsEmpty := true
        observationsMatch := false }
  | .doubleRelease =>
      { status := .unsafe_
        diagnosticsEmpty := false
        lifetimeEffectsEmpty := true
        removalEffectsEmpty := true
        observationsMatch := false }
  | .cleanBorrowed =>
      { status := .safe
        diagnosticsEmpty := true
        lifetimeEffectsEmpty := true
        removalEffectsEmpty := true
        observationsMatch := true }

/-- Published summary for a local helper body kind. -/
def helperPublishedSummary (k : HelperBodyKind) : Option SummaryContract :=
  publishSummary (validateHelperBody k) borrowedHelperSummary

/-- Verdict of a clean caller `void subject(void *p) { helper(p); }`. -/
def cleanCallerVerdict (k : HelperBodyKind) : AnalysisStatus :=
  analyzeCallerCall (helperPublishedSummary k) .safe

theorem uncontracted_call_helper_yields_no_summary :
    helperPublishedSummary .uncontractedCall = none := rfl

theorem uncontracted_call_helper_caller_is_unknown :
    cleanCallerVerdict .uncontractedCall = .unknown := rfl

theorem inline_asm_helper_yields_no_summary :
    helperPublishedSummary .inlineAsm = none := rfl

theorem inline_asm_helper_caller_is_unknown :
    cleanCallerVerdict .inlineAsm = .unknown := rfl

theorem leak_helper_yields_no_summary :
    helperPublishedSummary .resourceLeak = none := rfl

theorem leak_helper_caller_is_unknown :
    cleanCallerVerdict .resourceLeak = .unknown := rfl

theorem double_release_helper_yields_no_summary :
    helperPublishedSummary .doubleRelease = none := rfl

theorem double_release_helper_caller_is_unknown :
    cleanCallerVerdict .doubleRelease = .unknown := rfl

theorem clean_helper_publishes_borrowed_summary :
    helperPublishedSummary .cleanBorrowed = some borrowedHelperSummary := rfl

theorem clean_helper_caller_certifies_safe :
    cleanCallerVerdict .cleanBorrowed = .safe := rfl

theorem unvalidated_helper_caller_never_safe (k : HelperBodyKind)
    (h : k ≠ .cleanBorrowed) :
    cleanCallerVerdict k = .unknown ∧ cleanCallerVerdict k ≠ .safe := by
  cases k with
  | uncontractedCall => exact ⟨rfl, by decide⟩
  | inlineAsm => exact ⟨rfl, by decide⟩
  | resourceLeak => exact ⟨rfl, by decide⟩
  | doubleRelease => exact ⟨rfl, by decide⟩
  | cleanBorrowed => exact absurd rfl h

/-- Concrete conformance witness covering all negative controls and the
    positive control in one decidable theorem. -/
theorem concrete_callee_body_unvalidated_witness :
    helperPublishedSummary .uncontractedCall = none ∧
    cleanCallerVerdict .uncontractedCall = .unknown ∧
    helperPublishedSummary .inlineAsm = none ∧
    cleanCallerVerdict .inlineAsm = .unknown ∧
    helperPublishedSummary .resourceLeak = none ∧
    cleanCallerVerdict .resourceLeak = .unknown ∧
    helperPublishedSummary .doubleRelease = none ∧
    cleanCallerVerdict .doubleRelease = .unknown ∧
    helperPublishedSummary .cleanBorrowed = some borrowedHelperSummary ∧
    cleanCallerVerdict .cleanBorrowed = .safe := by
  decide

end QCore.CalleeBodyUnvalidated
