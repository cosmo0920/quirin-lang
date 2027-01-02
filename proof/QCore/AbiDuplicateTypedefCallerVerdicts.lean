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

import QCore.DuplicateTypedefReading

/-!
# Caller verdict movement after duplicate `va_list` typedef agreement (card `ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS`)

Formalizes the caller-level verdict semantics of `rd_kafka_error_new_v`-shaped
callees (`code: i32`, `fmt: ptr<const, u8>`, `ap: va_list` -> owned nullable
`ptr<mut, u8>`) once duplicate `va_list` typedef recordings compose under
`QCore.DuplicateTypedefReading`:

1. **Callee ABI gate (`decideVaListCalleeAbi`)**:
   - The `va_list` typedef recordings in the translation unit compose via
     `QCore.DuplicateTypedefReading.compose` to the exact builtin spelling
     (`vaListSpelling = 0`) at pointer depth `0`, AND the remaining declared
     parameter/return ABI agrees (`declMatches = true`).
   - Any failure to compose (empty, unread, aggregate/shape, disagreeing
     block-scope shadow, or pointer-to-`va_list` with `stars > 0`) withdraws
     the declaration with `AbiRefusal.unreadableDeclaration`.
   - Any parameter/return ABI mismatch withdraws the declaration with
     `AbiRefusal.parameterTypeDisagreement`.
2. **Caller verdict attribution (`callerVerdict`)**:
   - Withdrawn declaration → fail-closed `Unknown` (never `Safe`).
   - Agreed declaration + unbalanced `va_list` protocol (e.g. missing `va_end`)
     → fail-closed `Unknown`.
   - Agreed declaration + balanced `va_list` protocol + released/transferred
     owned nullable result → `Safe`.
   - Agreed declaration + balanced `va_list` protocol + leaked owned nullable
     result → `Unsafe`.
3. **Verdict movement from base (pre-FQ-44) to tip (FQ-44)**:
   - Under `composeBase` (pre-FQ-44), every pair of distinct `va_list`
     recordings refused, so every caller started at `Unknown`.
   - Widening `composeBase` to `compose` never moves any `Safe` caller to
     non-`Safe` (`no_safe_regression_from_duplicate_typedef_widening`).
   - Once the glibc + Clang `va_list` pair agrees, balanced callers move
     `Unknown → Safe` and leaking callers move `Unknown → Unsafe`, while
     disagreeing/mismatched typedefs remain fail-closed `Unknown`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_declared_abi.rs`
  (`read_typedefs`, `compose_duplicate_readings`, `exact_reading`,
  `BUILTIN_VA_LIST`, `project_scalar`)
* `crates/qcore-c-gateway/tests/abi_duplicate_typedef_caller_verdicts.rs`
-/

namespace QCore.AbiDuplicateTypedefCallerVerdicts

open QCore.DuplicateTypedefReading (Exact fold compose composeBase)

/-! ## 1. `va_list` ABI agreement decision -/

/-- The opaque spelling identifier for `__builtin_va_list`, matching
    `QCore.DuplicateTypedefReading.the_va_list_pair_composes`. -/
abbrev vaListSpelling : Nat := 0

/-- ABI refusal reason for a withdrawn `rd_kafka_error_new_v`-shaped callee. -/
inductive AbiRefusal where
  | unreadableDeclaration
  | parameterTypeDisagreement
  deriving DecidableEq, Repr

/-- Per-unit ABI agreement decision for the `va_list` callee. -/
inductive AbiDecision where
  | agreed
  | withdrawn (reason : AbiRefusal)
  deriving DecidableEq, Repr

/-- Decide ABI agreement for a `rd_kafka_error_new_v`-shaped callee given:
    * `composeFn`: the typedef composition rule (`composeBase` or `compose`);
    * `vaRecordings`: the resolved recordings of the `va_list` parameter typedef;
    * `declMatches`: whether the remaining parameter/return ABI projections match. -/
def decideCalleeAbi
    (composeFn : List Exact → Option (Nat × Nat))
    (vaRecordings : List Exact)
    (declMatches : Bool) : AbiDecision :=
  match composeFn vaRecordings with
  | some (w, 0) =>
      if w = vaListSpelling then
        if declMatches then .agreed else .withdrawn .parameterTypeDisagreement
      else
        .withdrawn .parameterTypeDisagreement
  | some (_, _ + 1) =>
      -- `va_list *` is never an admissible `va_list` parameter projection.
      .withdrawn .unreadableDeclaration
  | none =>
      .withdrawn .unreadableDeclaration

/-! ## 2. Caller protocol, custody disposition, and 3-valued verdict -/

/-- State of the `va_start`/`va_end` protocol in the caller. -/
inductive VaProtocolState where
  | balanced
  | unbalanced
  deriving DecidableEq, Repr

/-- Custody disposition of the owned nullable result returned by the callee. -/
inductive OwnedResultDisposition where
  | releasedOrTransferred
  | leaked
  deriving DecidableEq, Repr

/-- Published analysis verdict for the caller. -/
inductive CallerVerdict where
  | safe
  | unsafeVerdict
  | unknown
  deriving DecidableEq, Repr

/-- Caller verdict under the callee's ABI decision, `va_list` protocol state,
    and owned-result custody disposition. -/
def callerVerdict
    (abi : AbiDecision)
    (va : VaProtocolState)
    (disp : OwnedResultDisposition) : CallerVerdict :=
  match abi with
  | .withdrawn _ => .unknown
  | .agreed =>
      match va with
      | .unbalanced => .unknown
      | .balanced =>
          match disp with
          | .releasedOrTransferred => .safe
          | .leaked => .unsafeVerdict

/-- End-to-end caller verdict under the base (pre-FQ-44) typedef reader. -/
def baseCallerVerdict
    (vaRecordings : List Exact)
    (declMatches : Bool)
    (va : VaProtocolState)
    (disp : OwnedResultDisposition) : CallerVerdict :=
  callerVerdict (decideCalleeAbi composeBase vaRecordings declMatches) va disp

/-- End-to-end caller verdict under the tip (FQ-44) typedef reader. -/
def tipCallerVerdict
    (vaRecordings : List Exact)
    (declMatches : Bool)
    (va : VaProtocolState)
    (disp : OwnedResultDisposition) : CallerVerdict :=
  callerVerdict (decideCalleeAbi compose vaRecordings declMatches) va disp

/-! ## 3. Base withdrawal and no `Safe` → non-`Safe` regression -/

/-- Pre-FQ-44 (`composeBase`) withdrew every duplicate-typedef `va_list` callee,
    leaving every caller at `Unknown`. -/
theorem base_always_withdraws_duplicate_typedef
    (vaRecordings : List Exact) (declMatches : Bool) :
    decideCalleeAbi composeBase vaRecordings declMatches =
      .withdrawn .unreadableDeclaration := rfl

theorem base_caller_verdict_is_unknown
    (vaRecordings : List Exact) (declMatches : Bool)
    (va : VaProtocolState) (disp : OwnedResultDisposition) :
    baseCallerVerdict vaRecordings declMatches va disp = .unknown := rfl

/-- Widening `composeBase` to `compose` never moves a `Safe` caller to a
    non-`Safe` verdict (vacuously and structurally monotone from `Unknown`). -/
theorem no_safe_regression_from_duplicate_typedef_widening
    (vaRecordings : List Exact) (declMatches : Bool)
    (va : VaProtocolState) (disp : OwnedResultDisposition)
    (hBase : baseCallerVerdict vaRecordings declMatches va disp = .safe) :
    tipCallerVerdict vaRecordings declMatches va disp = .safe := by
  cases hBase

/-! ## 4. Exact verdict attribution after glibc + Clang `va_list` agreement -/

/-- The measured glibc + Clang `va_list` recording pair:
    `typedef __gnuc_va_list va_list;` (resolved through `__builtin_va_list`)
    beside `typedef __builtin_va_list va_list;`. -/
def glibcClangVaListPair : List Exact :=
  [fold (.spelled vaListSpelling 0) 0, .spelled vaListSpelling 0]

theorem glibc_clang_va_list_agrees :
    decideCalleeAbi compose glibcClangVaListPair true = .agreed := by
  decide

/-- Balanced caller with released/transferred owned result moves `Unknown → Safe`. -/
theorem balanced_caller_moves_unknown_to_safe :
    baseCallerVerdict glibcClangVaListPair true .balanced .releasedOrTransferred = .unknown ∧
    tipCallerVerdict glibcClangVaListPair true .balanced .releasedOrTransferred = .safe := by
  decide

/-- Leaking caller that drops the owned nullable result moves `Unknown → Unsafe`. -/
theorem leaking_caller_moves_unknown_to_unsafe :
    baseCallerVerdict glibcClangVaListPair true .balanced .leaked = .unknown ∧
    tipCallerVerdict glibcClangVaListPair true .balanced .leaked = .unsafeVerdict := by
  decide

/-- Caller with an unbalanced `va_list` protocol (e.g. missing `va_end`) stays `Unknown`. -/
theorem unbalanced_va_protocol_stays_unknown (disp : OwnedResultDisposition) :
    tipCallerVerdict glibcClangVaListPair true .unbalanced disp = .unknown := by
  cases disp <;> decide

/-! ## 5. Fail-closed guarantees on ABI disagreement and typedef mismatch -/

/-- Any disagreeing pair of recordings (such as block-scope `typedef int va_list;`
    shadowing `__builtin_va_list`) withdraws the callee and forces `Unknown`. -/
theorem disagreeing_typedef_forces_unknown
    (rs : List Exact) (a b : Exact)
    (ha : a ∈ rs) (hb : b ∈ rs) (hne : a ≠ b)
    (declMatches : Bool) (va : VaProtocolState) (disp : OwnedResultDisposition) :
    tipCallerVerdict rs declMatches va disp = .unknown := by
  have hnone : compose rs = none :=
    QCore.DuplicateTypedefReading.disagreeing_recordings_refuse rs a b ha hb hne
  simp [tipCallerVerdict, decideCalleeAbi, hnone, callerVerdict]

/-- Any unread recording (e.g. an unrecognised array typedef `typedef int k_va_t[4];`)
    withdraws the callee and forces `Unknown`. -/
theorem unread_typedef_forces_unknown
    (rs : List Exact) (h : Exact.unread ∈ rs)
    (declMatches : Bool) (va : VaProtocolState) (disp : OwnedResultDisposition) :
    tipCallerVerdict rs declMatches va disp = .unknown := by
  have hnone : compose rs = none :=
    QCore.DuplicateTypedefReading.an_unread_recording_refuses rs h
  simp [tipCallerVerdict, decideCalleeAbi, hnone, callerVerdict]

/-- Any shape recording without type identity (aggregate / otherShape)
    withdraws the callee and forces `Unknown`. -/
theorem shape_typedef_forces_unknown
    (rs : List Exact) (e : Exact)
    (hs : ∀ w k, e ≠ .spelled w k) (h : e ∈ rs)
    (declMatches : Bool) (va : VaProtocolState) (disp : OwnedResultDisposition) :
    tipCallerVerdict rs declMatches va disp = .unknown := by
  have hnone : compose rs = none :=
    QCore.DuplicateTypedefReading.a_shape_recording_refuses rs e hs h
  simp [tipCallerVerdict, decideCalleeAbi, hnone, callerVerdict]

/-- A pointer-to-`va_list` (`stars > 0`) never agrees and forces `Unknown`. -/
theorem pointer_to_va_list_forces_unknown
    (rs : List Exact) (w s : Nat) (h : compose rs = some (w, s + 1))
    (declMatches : Bool) (va : VaProtocolState) (disp : OwnedResultDisposition) :
    tipCallerVerdict rs declMatches va disp = .unknown := by
  simp [tipCallerVerdict, decideCalleeAbi, h, callerVerdict]

/-- Any parameter/return ABI disagreement (`declMatches = false`) withdraws the
    callee and forces `Unknown` even when `va_list` typedefs compose. -/
theorem abi_mismatch_forces_unknown
    (rs : List Exact) (va : VaProtocolState) (disp : OwnedResultDisposition) :
    tipCallerVerdict rs false va disp = .unknown := by
  cases hc : compose rs with
  | none =>
      simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict]
  | some p =>
      rcases p with ⟨w, k⟩
      cases k with
      | zero =>
          by_cases hw : w = vaListSpelling
          · simp [tipCallerVerdict, decideCalleeAbi, hc, hw, callerVerdict]
          · simp [tipCallerVerdict, decideCalleeAbi, hc, hw, callerVerdict]
      | succ k' =>
          simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict]

/-! ## 6. Soundness characterization of `Safe` -/

/-- A `Safe` caller verdict requires that every `va_list` typedef recording
    resolved to `__builtin_va_list` at pointer depth `0`, the remaining ABI
    agreed, the `va_list` protocol was balanced, and the owned result was
    released or transferred. -/
theorem safe_requires_agreed_va_list_and_balanced_custody
    {rs : List Exact} {declMatches : Bool}
    {va : VaProtocolState} {disp : OwnedResultDisposition}
    (hSafe : tipCallerVerdict rs declMatches va disp = .safe) :
    (∀ r ∈ rs, r = .spelled vaListSpelling 0) ∧
    declMatches = true ∧
    va = .balanced ∧
    disp = .releasedOrTransferred := by
  cases hc : compose rs with
  | none =>
      simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict] at hSafe
  | some p =>
      rcases p with ⟨w, k⟩
      cases k with
      | succ k' =>
          simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict] at hSafe
      | zero =>
          by_cases hw : w = vaListSpelling
          · subst hw
            cases declMatches with
            | false =>
                simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict] at hSafe
            | true =>
                cases va with
                | unbalanced =>
                    simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict] at hSafe
                | balanced =>
                    cases disp with
                    | leaked =>
                        simp [tipCallerVerdict, decideCalleeAbi, hc, callerVerdict] at hSafe
                    | releasedOrTransferred =>
                        refine ⟨?_, rfl, rfl, rfl⟩
                        exact QCore.DuplicateTypedefReading.a_composed_reading_is_every_recordings_reading
                          rs vaListSpelling 0 hc
          · simp [tipCallerVerdict, decideCalleeAbi, hc, hw, callerVerdict] at hSafe

/-! ## 7. Concrete decidable control matrix -/

/-- Concrete control matrix exercising:
    1. glibc + Clang `va_list` agreement + balanced custody → `Safe`
    2. glibc + Clang `va_list` agreement + leaked owned result → `Unsafe`
    3. glibc + Clang `va_list` agreement + missing `va_end` → `Unknown`
    4. block-scope shadowing (`__builtin_va_list` vs `int`) → `Unknown`
    5. unread shape shadowing (`__builtin_va_list` vs `unread`) → `Unknown`
    6. pointer-to-`va_list` (`va_list *`) → `Unknown`
    7. parameter ABI mismatch (`declMatches = false`) → `Unknown` -/
theorem control_abi_duplicate_typedef_caller_verdicts_matrix :
    tipCallerVerdict glibcClangVaListPair true .balanced .releasedOrTransferred = .safe ∧
    tipCallerVerdict glibcClangVaListPair true .balanced .leaked = .unsafeVerdict ∧
    tipCallerVerdict glibcClangVaListPair true .unbalanced .releasedOrTransferred = .unknown ∧
    tipCallerVerdict [.spelled vaListSpelling 0, .spelled 1 0] true .balanced .releasedOrTransferred = .unknown ∧
    tipCallerVerdict [.spelled vaListSpelling 0, .unread] true .balanced .releasedOrTransferred = .unknown ∧
    tipCallerVerdict [.spelled vaListSpelling 1, .spelled vaListSpelling 1] true .balanced .releasedOrTransferred = .unknown ∧
    tipCallerVerdict glibcClangVaListPair false .balanced .releasedOrTransferred = .unknown := by
  decide

end QCore.AbiDuplicateTypedefCallerVerdicts
