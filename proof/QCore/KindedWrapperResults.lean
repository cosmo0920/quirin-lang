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

import QCore.KindedCustody
import QCore.ResourceKinds

/-!
# Kinded wrapper results fail-closed boundary (card CG25-KINDED-WRAPPER-RESULTS)

Formalizes the fail-closed conformance boundary for wrapper functions returning
a possibly-NULL kinded resource handle across:

* `crates/qcore-c-gateway/src/legacy_summary.rs` (`propose_result`, `out_mode`,
  `result_matches`, `out_slots_match`), and
* `crates/qcore-c-gateway/src/legacy_c.rs` / `legacy_descriptor_custody.rs`
  (caller-side kinded handle acquisition, NULL refinement, kind-matched release,
  mismatched release, and leak detection).

## Boundary

1. **Inferred summaries stay heap-only (`legacy_summary.rs::propose_result`,
   `out_mode`)**:
   no summary is inferred for a non-heap returned handle (`!kind.is_heap()`) or
   non-heap out-slot. An uncontracted local or external wrapper returning a
   kinded handle therefore yields no summary and stays fail-closed
   (`Verdict.indeterminate`, never `Verdict.safe`).
2. **Declared kinded contracts validate exact kind and nullability
   (`legacy_summary.rs::result_matches`)**:
   a declared `Owned { kind, nullable }` result contract accepts an exit only
   when every returned site is fresh, escaped, of the exact declared `kind`,
   and compatible with `nullable`, and any `.none`/`.null` exit is permitted
   only when `nullable = true`.
3. **Caller-side custody under declared vs. uncontracted wrappers**:
   * Under an **uncontracted** wrapper, releasing the returned handle with a
     matching destructor, releasing it with a mismatched destructor, or
     forgetting to release it all stay fail-closed (`Verdict.indeterminate`,
     never `Verdict.safe`).
   * Under a **declared** nullable kinded acquisition:
     - checking NULL and releasing with the matching kinded destructor certifies
       `Verdict.safe` (on both the non-null and null branches);
     - releasing with a mismatched destructor (e.g., `heap` `free` on a
       `dynamicLibrary` or `stream` handle) discharges nothing and produces
       `.kindMismatchedRelease` and `.leak` (`Verdict.defect`);
     - leaking the handle without release produces `.leak` (`Verdict.defect`);
     - releasing without a NULL check under a non-null destructor stays
       non-`Safe` (`Verdict.indeterminate`).

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.KindedWrapperResults

open QCore.KindedCustody
open QCore.ResourceKinds

/-! ### Part 1: Summary inference boundary (`legacy_summary.rs::propose_result` & `out_mode`) -/

/-- Abstract exit return value (`legacy_summary.rs::ReturnedValue`). -/
inductive ReturnedValue where
  | none
  | null
  | site (id : Nat) (nullable : Bool) (escaped : Bool) (isParamSite : Bool) (kind : Kind)
  | ambiguous
  | derived
  deriving DecidableEq, Repr

/-- Abstract exit observation for result-mode inference and validation. -/
structure ExitObservation where
  returned : ReturnedValue
  pendingReplacementsEmpty : Bool
  deriving DecidableEq, Repr

/-- Abstract inferred `Owned` result mode (`ResourceReturnMode::Owned` or `None`). -/
inductive InferredResult where
  | none
  | owned (nullable : Bool)
  deriving DecidableEq, Repr

/-- Mirror of `legacy_summary.rs::propose_result`:
returns `none` (declines inference) on any ambiguous/derived return, non-empty
pending replacements, parameter-site or non-escaped site, or any non-heap kind
(`!kind.is_heap()`). -/
def proposeResultAux (observations : List ExitObservation)
    (returnsNothing : Bool) (seenSite : Bool) (anyNullable : Bool) : Option InferredResult :=
  match observations with
  | [] =>
      if !seenSite then some .none
      else some (.owned (returnsNothing || anyNullable))
  | obs :: rest =>
      match obs.returned with
      | .ambiguous | .derived => Option.none
      | .none | .null =>
          if !obs.pendingReplacementsEmpty then Option.none
          else proposeResultAux rest true seenSite anyNullable
      | .site _ nullable escaped isParamSite kind =>
          if isParamSite || !escaped || kind ≠ .heap || !obs.pendingReplacementsEmpty then
            Option.none
          else
            proposeResultAux rest returnsNothing true (anyNullable || nullable)

def proposeResult (observations : List ExitObservation) : Option InferredResult :=
  proposeResultAux observations false false false

/-- Helper: once a non-heap site appears in the remaining observations,
`proposeResultAux` returns `none`. -/
theorem proposeResultAux_non_heap_none (observations : List ExitObservation)
    (returnsNothing seenSite anyNullable : Bool)
    (obs : ExitObservation) (id : Nat) (nullable escaped isParamSite : Bool) (k : Kind)
    (hmem : obs ∈ observations)
    (hret : obs.returned = .site id nullable escaped isParamSite k)
    (hne : k ≠ .heap) :
    proposeResultAux observations returnsNothing seenSite anyNullable = Option.none := by
  induction observations generalizing returnsNothing seenSite anyNullable with
  | nil => cases hmem
  | cons hd tl ih =>
      simp only [List.mem_cons] at hmem
      rcases hmem with rfl | htl
      · simp [proposeResultAux, hret, hne]
      · unfold proposeResultAux
        cases hhd : hd.returned with
        | ambiguous => rfl
        | derived => rfl
        | none =>
            by_cases hp : hd.pendingReplacementsEmpty
            · simp [hp, ih _ _ _ htl]
            · simp [hp]
        | null =>
            by_cases hp : hd.pendingReplacementsEmpty
            · simp [hp, ih _ _ _ htl]
            · simp [hp]
        | site id' n' e' p' k' =>
            simp [ih _ _ _ htl]

/-- `legacy_summary.rs::propose_result` declines summary inference whenever any
exit returns a non-heap kinded handle. -/
theorem non_heap_result_not_inferred (observations : List ExitObservation)
    (obs : ExitObservation) (id : Nat) (nullable escaped isParamSite : Bool) (k : Kind)
    (hmem : obs ∈ observations)
    (hret : obs.returned = .site id nullable escaped isParamSite k)
    (hne : k ≠ .heap) :
    proposeResult observations = Option.none :=
  proposeResultAux_non_heap_none observations false false false obs id nullable escaped isParamSite k hmem hret hne

/-- Abstract out-slot observation (`legacy_summary.rs::OutSlotValue`). -/
inductive OutSlotValue where
  | site (nullable : Bool) (live : Bool) (kind : Kind)
  | null
  | unwritten
  | ambiguous
  deriving DecidableEq, Repr

/-- Mirror of `legacy_summary.rs::out_mode`: non-heap out slots are declined. -/
def proposeOutModeAux (slots : List OutSlotValue) (delivered nullable : Bool) : Option Bool :=
  match slots with
  | [] => if delivered then some nullable else Option.none
  | slot :: rest =>
      match slot with
      | .site siteNullable live kind =>
          if siteNullable || !live || kind ≠ .heap then Option.none
          else proposeOutModeAux rest true nullable
      | .null => proposeOutModeAux rest delivered true
      | .unwritten | .ambiguous => Option.none

def proposeOutMode (slots : List OutSlotValue) : Option Bool :=
  proposeOutModeAux slots false false

/-- `legacy_summary.rs::out_mode` declines summary inference for any non-heap
out-slot delivery. -/
theorem out_mode_non_heap_not_inferred (slots : List OutSlotValue)
    (siteNullable live : Bool) (k : Kind)
    (hmem : OutSlotValue.site siteNullable live k ∈ slots)
    (hne : k ≠ .heap) :
    proposeOutMode slots = Option.none := by
  have go : ∀ (l : List OutSlotValue) (d n : Bool),
      OutSlotValue.site siteNullable live k ∈ l → proposeOutModeAux l d n = Option.none := by
    intro l
    induction l with
    | nil => intro _ _ h; cases h
    | cons hd tl ih =>
        intro d n h
        simp only [List.mem_cons] at h
        rcases h with rfl | htl
        · simp [proposeOutModeAux, hne]
        · unfold proposeOutModeAux
          cases hd with
          | site sn lv k' =>
              simp [ih _ _ htl]
          | null => exact ih _ _ htl
          | unwritten => rfl
          | ambiguous => rfl
  exact go slots false false hmem

/-! ### Part 2: Declared kinded contract validation (`legacy_summary.rs::result_matches`) -/

/-- A declared `ResourceReturnMode::Owned` contract with its `result_kind`. -/
structure DeclaredResultContract where
  kind : Kind
  nullable : Bool
  deriving DecidableEq, Repr

/-- Mirror of `legacy_summary.rs::result_matches` for `ResourceReturnMode::Owned`. -/
def resultMatches (c : DeclaredResultContract) (obs : ExitObservation) : Bool :=
  match obs.returned with
  | .none | .null => c.nullable && obs.pendingReplacementsEmpty
  | .ambiguous | .derived => false
  | .site _ siteNullable escaped isParamSite kind =>
      decide (kind = c.kind)
        && !isParamSite
        && escaped
        && (c.nullable || !siteNullable)
        && obs.pendingReplacementsEmpty

/-- A validated returned site must have the exact declared resource kind. -/
theorem result_matches_requires_exact_kind (c : DeclaredResultContract)
    (obs : ExitObservation) (id : Nat) (siteNullable escaped isParamSite : Bool) (k : Kind)
    (hret : obs.returned = .site id siteNullable escaped isParamSite k)
    (hmatch : resultMatches c obs = true) :
    k = c.kind := by
  simp [resultMatches, hret] at hmatch
  exact hmatch.1.1.1.1

/-- A non-null declared contract rejects any `.null` exit. -/
theorem nonnull_contract_rejects_null_exit (k : Kind) (pendingEmpty : Bool) :
    resultMatches { kind := k, nullable := false }
      { returned := .null, pendingReplacementsEmpty := pendingEmpty } = false := by
  simp [resultMatches]

/-- A non-null declared contract rejects any possibly-null returned site. -/
theorem nonnull_contract_rejects_nullable_site (k k' : Kind)
    (id : Nat) (escaped isParamSite pendingEmpty : Bool) :
    resultMatches { kind := k, nullable := false }
      { returned := .site id true escaped isParamSite k',
        pendingReplacementsEmpty := pendingEmpty } = false := by
  simp [resultMatches]

/-- A guarded wrapper returning a fresh escaped handle of kind `k` on one path
and NULL on another validates against `DeclaredResultContract.mk k true`, while
a contract declaring a different kind `k' ≠ k` rejects the non-null path. -/
theorem nullable_kinded_contract_accepts_guarded_wrapper (k k' : Kind) (id : Nat)
    (hne : k' ≠ k) :
    resultMatches { kind := k, nullable := true }
        { returned := .site id false true false k, pendingReplacementsEmpty := true } = true
      ∧ resultMatches { kind := k, nullable := true }
        { returned := .null, pendingReplacementsEmpty := true } = true
      ∧ resultMatches { kind := k', nullable := true }
        { returned := .site id false true false k, pendingReplacementsEmpty := true } = false := by
  refine ⟨by simp [resultMatches], by simp [resultMatches], ?_⟩
  have hne' : k ≠ k' := fun h => hne h.symm
  simp [resultMatches, hne']

/-! ### Part 3: Caller-side kinded custody over `QCore.KindedCustody` -/

/-- A clean initial state where every site carries static kind `k` and nothing is bound. -/
def freshState (k : Kind) : State :=
  { status := fun _ => Option.none
    kind := fun _ => k
    binding := fun _ => Option.none
    mayFail := fun _ => false
    diagnostics := [] }

/-- Positive control (non-null branch): acquiring a nullable pointer-carried
handle of kind `k`, checking non-NULL, and releasing with matching kind `k`
certifies `Verdict.safe`. -/
theorem declared_nullable_checked_matched_nonnull_branch_safe
    (x site : Nat) (k : Kind) (hptr : k.isInteger = false) :
    let s := run (freshState k) [.acquire x site true, .nullTest x false, .release x k]
    classify (exitDiagnostics s [site]) = .safe := by
  simp [run, freshState, transfer, transferBase, exitDiagnostics, classify, update, hptr]

/-- Positive control (null branch): acquiring a nullable pointer-carried handle
of kind `k` and taking the NULL exit without releasing certifies `Verdict.safe`. -/
theorem declared_nullable_checked_null_branch_safe
    (x site : Nat) (k : Kind) (hptr : k.isInteger = false) :
    let s := run (freshState k) [.acquire x site true, .nullTest x true]
    classify (exitDiagnostics s [site]) = .safe := by
  simp [run, freshState, transfer, transferBase, exitDiagnostics, classify, update, hptr]

/-- Negative control (mismatched destructor): releasing a checked kinded handle
of kind `k` with a destructor of another kind `rk ≠ k` (e.g., `free` on a
`dynamicLibrary` or `stream` handle) emits both `.kindMismatchedRelease` and
`.leak`, classifying as `Verdict.defect` (`Unsafe`). -/
theorem declared_nullable_mismatched_release_is_defect
    (x site : Nat) (k rk : Kind) (hptr : k.isInteger = false) (hne : k ≠ rk) :
    let s := run (freshState k) [.acquire x site true, .nullTest x false, .release x rk]
    .kindMismatchedRelease site ∈ exitDiagnostics s [site]
      ∧ .leak site ∈ exitDiagnostics s [site]
      ∧ classify (exitDiagnostics s [site]) = .defect := by
  simp [run, freshState, transfer, transferBase, exitDiagnostics, classify, isSafetyIssue, update,
    hptr, hne]

/-- Negative control (leak): failing to release a checked nullable kinded handle
emits `.leak` and classifies as `Verdict.defect` (`Unsafe`). -/
theorem declared_nullable_leak_is_defect
    (x site : Nat) (k : Kind) (hptr : k.isInteger = false) :
    let s := run (freshState k) [.acquire x site true, .nullTest x false]
    .leak site ∈ exitDiagnostics s [site]
      ∧ classify (exitDiagnostics s [site]) = .defect := by
  simp [run, freshState, transfer, transferBase, exitDiagnostics, classify, isSafetyIssue, update,
    hptr]

/-- Negative control (uncontracted wrapper): when a wrapper has no declared or
inferred contract, the returned variable `x` carries no site binding
(`binding x = none`). Calling any destructor `rk` on it emits `.unknown` and
classifies as `Verdict.indeterminate` (`Unknown`), never `Verdict.safe`. -/
theorem uncontracted_wrapper_release_is_indeterminate
    (x site : Nat) (k rk : Kind) :
    let s := run (freshState k) [.release x rk]
    .unknown ∈ exitDiagnostics s [site]
      ∧ classify (exitDiagnostics s [site]) = .indeterminate := by
  simp [run, freshState, transfer, transferBase, exitDiagnostics, classify, isSafetyIssue]

/-! ### Part 4: Unified conformance boundary decision model -/

/-- Whether a wrapper function carries a declared kinded contract or not. -/
inductive WrapperSpec where
  | uncontracted
  | declared (kind : Kind) (nullable : Bool)
  deriving DecidableEq, Repr

/-- What the caller does with the handle returned by the wrapper. -/
inductive CallerAction where
  | matchedRelease (checkedNull : Bool)
  | mismatchedRelease (releaseKind : Kind) (checkedNull : Bool)
  | leak (checkedNull : Bool)
  deriving DecidableEq, Repr

/-- Overall caller verdict for the CG25-KINDED-WRAPPER-RESULTS boundary. -/
def evalCaller (spec : WrapperSpec) (action : CallerAction) : Verdict :=
  match spec with
  | .uncontracted => .indeterminate
  | .declared k nullable =>
      match action with
      | .matchedRelease checkedNull =>
          if nullable && !checkedNull then .indeterminate else .safe
      | .mismatchedRelease rk checkedNull =>
          if rk = k then
            if nullable && !checkedNull then .indeterminate else .safe
          else if nullable && !checkedNull then
            .indeterminate
          else
            .defect
      | .leak _ => .defect

/-- An uncontracted wrapper never certifies `Safe`, regardless of caller action. -/
theorem uncontracted_wrapper_never_safe (action : CallerAction) :
    evalCaller .uncontracted action = .indeterminate
      ∧ evalCaller .uncontracted action ≠ .safe := by
  simp [evalCaller]

/-- An unchecked nullable handle passed to a non-null destructor stays
fail-closed (`indeterminate`, never `safe`). -/
theorem unchecked_nullable_release_stays_indeterminate (k : Kind) :
    evalCaller (.declared k true) (.matchedRelease false) = .indeterminate := by
  simp [evalCaller]

/-- Unified boundary soundness theorem for CG25-KINDED-WRAPPER-RESULTS:
1. Uncontracted wrappers always stay `indeterminate` (fail-closed `Unknown`).
2. Declared nullable kinded wrappers with NULL check and matching destructor
   certify `safe`.
3. Declared nullable kinded wrappers released with a mismatched destructor
   (`rk ≠ k`) classify as `defect` (`Unsafe`).
4. Declared nullable kinded wrappers leaked without release classify as
   `defect` (`Unsafe`). -/
theorem kinded_wrapper_boundary_soundness (k rk : Kind) (hne : rk ≠ k) :
    evalCaller .uncontracted (.matchedRelease true) = .indeterminate
      ∧ evalCaller .uncontracted (.mismatchedRelease rk true) = .indeterminate
      ∧ evalCaller .uncontracted (.leak true) = .indeterminate
      ∧ evalCaller (.declared k true) (.matchedRelease true) = .safe
      ∧ evalCaller (.declared k true) (.mismatchedRelease rk true) = .defect
      ∧ evalCaller (.declared k true) (.leak true) = .defect := by
  simp [evalCaller, hne]

/-- Concrete pointer-kind conformance vectors (`dynamicLibrary`, `stream`,
`addrInfo`, `onigmoRegex`, `onigmoRegion`) against heap `free`. -/
theorem concrete_kinded_wrapper_vectors_hold :
    evalCaller .uncontracted (.matchedRelease true) = .indeterminate
      ∧ evalCaller (.declared .dynamicLibrary true) (.matchedRelease true) = .safe
      ∧ evalCaller (.declared .dynamicLibrary true) (.mismatchedRelease .heap true) = .defect
      ∧ evalCaller (.declared .dynamicLibrary true) (.leak true) = .defect
      ∧ evalCaller (.declared .stream true) (.matchedRelease true) = .safe
      ∧ evalCaller (.declared .stream true) (.mismatchedRelease .heap true) = .defect
      ∧ evalCaller (.declared .stream true) (.mismatchedRelease .dynamicLibrary true) = .defect
      ∧ evalCaller (.declared .addrInfo true) (.mismatchedRelease .heap true) = .defect
      ∧ evalCaller (.declared .onigmoRegex true) (.mismatchedRelease .heap true) = .defect
      ∧ evalCaller (.declared .onigmoRegion true) (.mismatchedRelease .heap true) = .defect := by
  decide

end QCore.KindedWrapperResults
