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
# Card `GATEWAY-RULES-PRODUCTION-SOURCE-SCANS`: production-source scan coverage completeness

Formalizes production-source scan coverage across workspace crates
(`crates/<pkg>/src/**/*.rs`), gateway rule packages
(`crates/gateway-rules/<pkg>/src/**/*.rs`, introduced by `RULE35-PILOT`), and
the compiler crate (`compiler/src/**/*.rs`):

1. **Path model & specification (`IsProductionSource`)**: defines the exact
   three production-source trees and excludes tests, manifests, non-`.rs`
   files, unwrapped `crates/gateway-rules/src/...` paths, and external trees
   such as `providers/`.
2. **Soundness & completeness (`completeScan_iff_spec`)**: proves the Boolean
   scanner `completeScan` (matching `tests/support/production_sources.rs`) is
   both sound and complete with respect to `IsProductionSource`.
3. **Rule-package coverage & legacy vacuity gap**: proves that `completeScan`
   covers every gateway rule package (including `rule-35-literal-decay`),
   whereas the legacy `crates/*/src` scanner (`legacyCratesScan`, modeling
   `relative.components().nth(1) == "src"`) misses every gateway rule package.
4. **Vacuity tripwire soundness**: proves that any tripwire violation planted
   in a gateway rule package is caught by `completeScan` and missed vacuously
   by `legacyCratesScan`.

Paired with:
* `tests/support/production_sources.rs`
* `crates/qcore-verification/tests/composition_bounds.rs`
* `crates/qcore-verification/tests/gateway_rules_production_source_scans.rs`
-/

namespace QCore.GatewayRulesProductionSourceScans

/-! ## 1. Normalized repository path model -/

/-- A normalized repository-relative path (only normal components) and its file
    extension (without leading dot). -/
structure RepoPath where
  segments : List String
  ext : String
  deriving DecidableEq, Repr

/-- Whether the path has the Rust source extension `.rs`. -/
def RepoPath.isRs (p : RepoPath) : Bool :=
  p.ext == "rs"

/-! ## 2. Declarative production-source specification -/

/-- Inductive specification of workspace production Rust source files:
    * `crates/<pkg>/src/<rel>` with `pkg ≠ "gateway-rules"`, `rel ≠ []`, `.rs`;
    * `crates/gateway-rules/<pkg>/src/<rel>` with `pkg ≠ "src"`, `pkg ≠ "tests"`, `rel ≠ []`, `.rs`;
    * `compiler/src/<rel>` with `rel ≠ []`, `.rs`. -/
inductive IsProductionSource : RepoPath → Prop where
  | topLevelCrate (pkg : String) (rel : List String)
      (hpkg : pkg ≠ "gateway-rules") (hrel : rel ≠ []) :
      IsProductionSource ⟨"crates" :: pkg :: "src" :: rel, "rs"⟩
  | gatewayRule (pkg : String) (rel : List String)
      (hpkg : pkg ≠ "src") (hnotTests : pkg ≠ "tests") (hrel : rel ≠ []) :
      IsProductionSource ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩
  | compiler (rel : List String) (hrel : rel ≠ []) :
      IsProductionSource ⟨"compiler" :: "src" :: rel, "rs"⟩

/-! ## 3. Legacy vs. complete production-source scanners -/

/-- Legacy `crates/*/src` scanner (`relative.components().nth(1) == "src"`).
    Skips every `crates/gateway-rules/<pkg>/src/...` package. -/
def legacyCratesScan (p : RepoPath) : Bool :=
  if p.isRs then
    match p.segments with
    | "crates" :: _ :: "src" :: _ :: _ => true
    | _ => false
  else
    false

/-- Top-level workspace crate matcher (`crates/<pkg>/src/...`, `<pkg> ≠ "gateway-rules"`). -/
def isTopLevelCrateSource (p : RepoPath) : Bool :=
  if p.isRs then
    match p.segments with
    | "crates" :: pkg :: "src" :: _ :: _ => pkg != "gateway-rules"
    | _ => false
  else
    false

/-- Gateway rule package matcher (`crates/gateway-rules/<pkg>/src/...`,
    `<pkg> ≠ "src"` and `<pkg> ≠ "tests"`). -/
def isGatewayRuleSource (p : RepoPath) : Bool :=
  if p.isRs then
    match p.segments with
    | "crates" :: "gateway-rules" :: pkg :: "src" :: _ :: _ =>
      (pkg != "src") && (pkg != "tests")
    | _ => false
  else
    false

/-- Compiler crate matcher (`compiler/src/...`). -/
def isCompilerSource (p : RepoPath) : Bool :=
  if p.isRs then
    match p.segments with
    | "compiler" :: "src" :: _ :: _ => true
    | _ => false
  else
    false

/-- Complete production-source scanner matching `tests/support/production_sources.rs`. -/
def completeScan (p : RepoPath) : Bool :=
  isTopLevelCrateSource p || isGatewayRuleSource p || isCompilerSource p

/-! ## 4. Soundness and completeness of `completeScan` -/

theorem isTopLevelCrateSource_sound {p : RepoPath}
    (h : isTopLevelCrateSource p = true) : IsProductionSource p := by
  cases p with
  | mk segs ext =>
    unfold isTopLevelCrateSource RepoPath.isRs at h
    cases hext : (ext == "rs")
    · simp [hext] at h
    · have hexteq : ext = "rs" := beq_iff_eq.mp hext
      subst hexteq
      simp only [hext, ↓reduceIte] at h
      match segs with
      | "crates" :: pkg :: "src" :: head :: tail =>
        have hpkg : pkg ≠ "gateway-rules" := by
          intro heq
          simp [heq] at h
        exact IsProductionSource.topLevelCrate pkg (head :: tail) hpkg (List.cons_ne_nil head tail)
      | [] => simp at h
      | [_] => simp at h
      | [_, _] => simp at h
      | [_, _, _] => simp at h
      | a :: b :: c :: d :: rest =>
        by_cases ha : a = "crates"
        · subst ha
          by_cases hc : c = "src"
          · subst hc
            have hb : b ≠ "gateway-rules" := by
              intro heq
              simp [heq] at h
            exact IsProductionSource.topLevelCrate b (d :: rest) hb (List.cons_ne_nil d rest)
          · simp [hc] at h
        · simp [ha] at h

theorem isGatewayRuleSource_sound {p : RepoPath}
    (h : isGatewayRuleSource p = true) : IsProductionSource p := by
  cases p with
  | mk segs ext =>
    unfold isGatewayRuleSource RepoPath.isRs at h
    cases hext : (ext == "rs")
    · simp [hext] at h
    · have hexteq : ext = "rs" := beq_iff_eq.mp hext
      subst hexteq
      simp only [hext, ↓reduceIte] at h
      match segs with
      | "crates" :: "gateway-rules" :: pkg :: "src" :: head :: tail =>
        have hpkg : pkg ≠ "src" := by
          intro heq
          simp [heq] at h
        have hnotTests : pkg ≠ "tests" := by
          intro heq
          simp [heq] at h
        exact IsProductionSource.gatewayRule pkg (head :: tail) hpkg hnotTests (List.cons_ne_nil head tail)
      | [] => simp at h
      | [_] => simp at h
      | [_, _] => simp at h
      | [_, _, _] => simp at h
      | [_, _, _, _] => simp at h
      | a :: b :: c :: d :: e :: rest =>
        by_cases ha : a = "crates"
        · subst ha
          by_cases hb : b = "gateway-rules"
          · subst hb
            by_cases hd : d = "src"
            · subst hd
              have hc : c ≠ "src" := by
                intro heq
                simp [heq] at h
              have hct : c ≠ "tests" := by
                intro heq
                simp [heq] at h
              exact IsProductionSource.gatewayRule c (e :: rest) hc hct (List.cons_ne_nil e rest)
            · simp [hd] at h
          · simp [hb] at h
        · simp [ha] at h

theorem isCompilerSource_sound {p : RepoPath}
    (h : isCompilerSource p = true) : IsProductionSource p := by
  cases p with
  | mk segs ext =>
    unfold isCompilerSource RepoPath.isRs at h
    cases hext : (ext == "rs")
    · simp [hext] at h
    · have hexteq : ext = "rs" := beq_iff_eq.mp hext
      subst hexteq
      simp only [hext, ↓reduceIte] at h
      match segs with
      | "compiler" :: "src" :: head :: tail =>
        exact IsProductionSource.compiler (head :: tail) (List.cons_ne_nil head tail)
      | [] => simp at h
      | [_] => simp at h
      | [_, _] => simp at h
      | a :: b :: c :: rest =>
        by_cases ha : a = "compiler"
        · subst ha
          by_cases hb : b = "src"
          · subst hb
            exact IsProductionSource.compiler (c :: rest) (List.cons_ne_nil c rest)
          · simp [hb] at h
        · simp [ha] at h

theorem completeScan_sound {p : RepoPath} (h : completeScan p = true) :
    IsProductionSource p := by
  unfold completeScan at h
  rcases Bool.or_eq_true _ _ |>.mp h with h12 | h3
  · rcases Bool.or_eq_true _ _ |>.mp h12 with h1 | h2
    · exact isTopLevelCrateSource_sound h1
    · exact isGatewayRuleSource_sound h2
  · exact isCompilerSource_sound h3

theorem completeScan_complete {p : RepoPath} (h : IsProductionSource p) :
    completeScan p = true := by
  cases h with
  | topLevelCrate pkg rel hpkg hrel =>
    cases rel with
    | nil => exact absurd rfl hrel
    | cons head tail =>
      unfold completeScan isTopLevelCrateSource RepoPath.isRs
      have hne : (pkg != "gateway-rules") = true := bne_iff_ne.mpr hpkg
      simp [hne]
  | gatewayRule pkg rel hpkg hnotTests hrel =>
    cases rel with
    | nil => exact absurd rfl hrel
    | cons head tail =>
      unfold completeScan isGatewayRuleSource RepoPath.isRs
      have hne : (pkg != "src") = true := bne_iff_ne.mpr hpkg
      have hnet : (pkg != "tests") = true := bne_iff_ne.mpr hnotTests
      simp [hne, hnet]
  | compiler rel hrel =>
    cases rel with
    | nil => exact absurd rfl hrel
    | cons head tail =>
      unfold completeScan isCompilerSource RepoPath.isRs
      simp

theorem completeScan_iff_spec (p : RepoPath) :
    completeScan p = true ↔ IsProductionSource p :=
  ⟨completeScan_sound, completeScan_complete⟩

/-! ## 5. Gateway rule coverage and legacy vacuity gap -/

/-- Every gateway rule package source (`crates/gateway-rules/<pkg>/src/<rel>.rs`
    with `pkg ≠ "src"`, `pkg ≠ "tests"`, and `rel ≠ []`) is covered by `completeScan`. -/
theorem completeScan_covers_gateway_rule (pkg : String) (rel : List String)
    (hpkg : pkg ≠ "src") (hnotTests : pkg ≠ "tests") (hrel : rel ≠ []) :
    completeScan ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩ = true :=
  completeScan_complete (IsProductionSource.gatewayRule pkg rel hpkg hnotTests hrel)

/-- Concrete pin for rule 35 (`rule-35-literal-decay`, introduced by `RULE35-PILOT`). -/
theorem completeScan_covers_rule35_literal_decay :
    completeScan ⟨["crates", "gateway-rules", "rule-35-literal-decay", "src", "lib.rs"], "rs"⟩ = true ∧
    completeScan ⟨["crates", "gateway-rules", "rule-35-literal-decay", "src", "literal_read.rs"], "rs"⟩ = true ∧
    completeScan ⟨["crates", "gateway-rules", "rule-35-literal-decay", "src", "array_member_decay.rs"], "rs"⟩ = true ∧
    completeScan ⟨["crates", "gateway-rules", "rule-35-literal-decay", "src", "toy.rs"], "rs"⟩ = true := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> decide

/-- The legacy `crates/*/src` scanner misses every gateway rule package source
    (`pkg ≠ "src"`). -/
theorem legacyScan_misses_all_gateway_rules (pkg : String) (rel : List String)
    (hpkg : pkg ≠ "src") :
    legacyCratesScan ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩ = false := by
  unfold legacyCratesScan RepoPath.isRs
  simp [hpkg]

/-- Monotonicity: on every top-level crate path (`pkg ≠ "gateway-rules"`),
    `completeScan` preserves every file matched by `legacyCratesScan`. -/
theorem completeScan_preserves_legacy_top_level (pkg : String) (rel : List String)
    (ext : String) (hpkg : pkg ≠ "gateway-rules")
    (h : legacyCratesScan ⟨"crates" :: pkg :: "src" :: rel, ext⟩ = true) :
    completeScan ⟨"crates" :: pkg :: "src" :: rel, ext⟩ = true := by
  unfold legacyCratesScan RepoPath.isRs at h
  cases hext : (ext == "rs")
  · simp [hext] at h
  · have hexteq : ext = "rs" := beq_iff_eq.mp hext
    subst hexteq
    cases rel with
    | nil => simp at h
    | cons head tail =>
      exact completeScan_complete
        (IsProductionSource.topLevelCrate pkg (head :: tail) hpkg (List.cons_ne_nil head tail))

/-! ## 6. Fail-closed negative controls -/

theorem completeScan_excludes_non_rs (p : RepoPath) (h : p.ext ≠ "rs") :
    completeScan p = false := by
  have hfalse : p.isRs = false := by
    unfold RepoPath.isRs
    exact beq_false_of_ne h
  unfold completeScan isTopLevelCrateSource isGatewayRuleSource isCompilerSource
  simp [hfalse]

theorem completeScan_excludes_gateway_rule_tests (pkg : String) (rest : List String) (ext : String) :
    completeScan ⟨"crates" :: "gateway-rules" :: pkg :: "tests" :: rest, ext⟩ = false := by
  unfold completeScan isTopLevelCrateSource isGatewayRuleSource isCompilerSource RepoPath.isRs
  cases hext : (ext == "rs")
  · simp
  · by_cases h : pkg = "src" <;> simp [h]

theorem completeScan_excludes_crate_tests (pkg : String) (rest : List String) (ext : String) :
    completeScan ⟨"crates" :: pkg :: "tests" :: rest, ext⟩ = false := by
  unfold completeScan isTopLevelCrateSource isGatewayRuleSource isCompilerSource RepoPath.isRs
  cases hext : (ext == "rs")
  · simp
  · by_cases h : pkg = "gateway-rules"
    · subst h
      cases rest with
      | nil => simp
      | cons head tail =>
        cases tail with
        | nil => simp
        | cons _ _ =>
          by_cases hh : head = "src" <;> simp [hh]
    · simp [h]

theorem completeScan_excludes_unwrapped_gateway_rules_src (rest : List String) (ext : String) :
    completeScan ⟨"crates" :: "gateway-rules" :: "src" :: rest, ext⟩ = false := by
  unfold completeScan isTopLevelCrateSource isGatewayRuleSource isCompilerSource RepoPath.isRs
  cases hext : (ext == "rs")
  · simp
  · cases rest with
    | nil => simp
    | cons head tail =>
      cases tail with
      | nil => simp
      | cons _ _ =>
        by_cases hh : head = "src" <;> simp [hh]

theorem completeScan_excludes_providers (rest : List String) (ext : String) :
    completeScan ⟨"providers" :: rest, ext⟩ = false := by
  unfold completeScan isTopLevelCrateSource isGatewayRuleSource isCompilerSource RepoPath.isRs
  cases hext : (ext == "rs") <;> simp

/-! ## 7. Vacuity tripwire soundness -/

/-- A vacuity tripwire holds over a file list under scanner `scan` iff no
    scanned file exhibits `violation`. -/
def tripwireHolds (scan : RepoPath → Bool) (violation : RepoPath → Bool)
    (files : List RepoPath) : Prop :=
  ∀ p, p ∈ files → scan p = true → violation p = false

/-- Any violation in a gateway rule production source causes the tripwire under
    `completeScan` to fail (never vacuously pass). -/
theorem tripwire_complete_catches_gateway_rule_violation
    (pkg : String) (rel : List String)
    (hpkg : pkg ≠ "src") (hnotTests : pkg ≠ "tests") (hrel : rel ≠ [])
    (violation : RepoPath → Bool) (files : List RepoPath)
    (hmem : ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩ ∈ files)
    (hviol : violation ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩ = true) :
    ¬ tripwireHolds completeScan violation files := by
  intro hholds
  have hscan := completeScan_covers_gateway_rule pkg rel hpkg hnotTests hrel
  have hfalse := hholds _ hmem hscan
  rw [hviol] at hfalse
  exact Bool.noConfusion hfalse

/-- By contrast, the legacy scanner vacuously passes a singleton repository
    containing a violating gateway rule source. -/
theorem tripwire_legacy_vacuous_on_gateway_rule_violation
    (pkg : String) (rel : List String) (hpkg : pkg ≠ "src")
    (violation : RepoPath → Bool) :
    tripwireHolds legacyCratesScan violation
      [⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩] := by
  intro p hmem hscan
  have heq : p = ⟨"crates" :: "gateway-rules" :: pkg :: "src" :: rel, "rs"⟩ :=
    List.mem_singleton.mp hmem
  subst heq
  have hmiss := legacyScan_misses_all_gateway_rules pkg rel hpkg
  rw [hmiss] at hscan
  exact Bool.noConfusion hscan

end QCore.GatewayRulesProductionSourceScans
