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

import QCore.MemberPrepassRoutes

/-!
# Member-facts scope re-check: raw text vs preprocessed text boundary (card `MEMBER-SCOPE-RECHECK-RAW-TEXT`)

Formalizes the exact premise boundary for `tokens-absent` exclusions in
`member-facts-scope.json` (`crates/qcore-audit/src/member_prepass.rs`, gateway
rule 12n):

* When an excluded unit exists on disk with no unresolved includes, the pre-pass
  re-verifies its `-E` preprocessed text directly (`RecheckMode.preprocessedAvailable`):
  any final closure token — including one synthesized by `##` macro pasting —
  drops the exclusion unconditionally, and any preprocessing failure drops the
  exclusion fail-closed.
* When an excluded unit is absent from disk or includes a build-time generated
  header that is absent (`RecheckMode.rawFallback`), its preprocessed text is
  unavailable; the re-check scans the raw text (after C translation phase-2 line
  splicing) of the unit, every resolved header, and every named generator source.
* **Exact premise boundary (`NoSynthesis`):** raw-text token absence implies
  preprocessed-text token absence if and only if no final closure token is
  synthesized solely by `##` token pasting or by an absent generated header /
  generator output beyond the scanned sources.
  * Under `NoSynthesis`, `rawAbsent = preprocessedAbsent`
    (`rawAbsent_eq_preprocessedAbsent_of_noSynthesis`), and held exclusions
    preserve the run's member closure (`held_exclusions_keep_run_set_under_premise`).
  * Without `NoSynthesis`, both `##` pasting (`pasting_can_hide_token_from_raw_text`)
    and absent generated headers (`absentHeader_can_hide_token_from_raw_text`)
    witness a strict gap where `rawAbsent = true` while `preprocessedAbsent = false`.
  * Whenever an exclusion is dropped (because a token appears, evidence fails, or
    `-E` fails) and the unit cannot be read as C, the run closure opens fail-closed
    (`dropped_unreadable_exclusion_opens_closure`).
-/

namespace QCore.MemberScopeRecheckRawText

open QCore.OpCallbacks (Closure UnitReading runClosure)
open QCore.MemberPrepassRoutes (Exclusion contribution prepassClosure)

/-- Identifier token spelled in C source or preprocessed output. -/
abbrev Token := String

/-- An excluded translation unit modeled by its three token sources:
* `rawTokens`: identifiers present in the unit's raw text (after phase-2 line
  splicing), every resolved header, and every named generator source;
* `pastedTokens`: identifiers formed by `##` macro token pasting;
* `absentHeaderTokens`: identifiers introduced by an absent generated header or
  generated output beyond the named generator sources. -/
structure ExcludedUnit where
  rawTokens : List Token
  pastedTokens : List Token
  absentHeaderTokens : List Token
  reading : UnitReading

/-- Effective token set of the unit's preprocessed text. -/
def preprocessedTokens (u : ExcludedUnit) : List Token :=
  u.rawTokens ++ u.pastedTokens ++ u.absentHeaderTokens

/-- Whether `tokens` contains any final closure token from `finalTokens`. -/
def hasToken (tokens : List Token) (finalTokens : List Token) : Bool :=
  finalTokens.any (fun t => tokens.contains t)

/-- Raw-text token absence: no final closure token appears in `u.rawTokens`. -/
def rawAbsent (u : ExcludedUnit) (finalTokens : List Token) : Bool :=
  !hasToken u.rawTokens finalTokens

/-- Preprocessed-text token absence: no final closure token appears in
`preprocessedTokens u`. -/
def preprocessedAbsent (u : ExcludedUnit) (finalTokens : List Token) : Bool :=
  !hasToken (preprocessedTokens u) finalTokens

/-- **Exact premise boundary (`NoSynthesis`)**: no final closure token is
synthesized solely by `##` pasting or by an absent generated header without
already appearing in the scanned raw text. -/
def NoSynthesis (u : ExcludedUnit) (finalTokens : List Token) : Prop :=
  ∀ t ∈ finalTokens, (t ∈ u.pastedTokens ∨ t ∈ u.absentHeaderTokens) → t ∈ u.rawTokens

/-- The two re-verification regimes of `member_prepass.rs`:
* `preprocessedAvailable preprocOk`: unit exists on disk with no unresolved
  includes, so `-E` is run (`preprocOk = false` drops fail-closed).
* `rawFallback evidenceOk`: unit is absent or has unresolved generated includes,
  so only raw text + resolved headers + generator sources are scanned
  (`evidenceOk = false` drops fail-closed). -/
inductive RecheckMode where
  | preprocessedAvailable (preprocOk : Bool)
  | rawFallback (evidenceOk : Bool)
  deriving DecidableEq, Repr

/-- Whether the `tokens-absent` exclusion holds under `mode`. -/
def recheckHolds (mode : RecheckMode) (u : ExcludedUnit) (finalTokens : List Token) : Bool :=
  match mode with
  | .preprocessedAvailable preprocOk => preprocOk && preprocessedAbsent u finalTokens
  | .rawFallback evidenceOk => evidenceOk && rawAbsent u finalTokens

/-- Convert a re-checked excluded unit into `QCore.MemberPrepassRoutes.Exclusion`. -/
def toExclusion (mode : RecheckMode) (u : ExcludedUnit) (finalTokens : List Token) : Exclusion :=
  { holds := recheckHolds mode u finalTokens, reading := u.reading }

/-! ## Helper lemmas on `hasToken` -/

private theorem hasToken_eq_true_iff (tokens finalTokens : List Token) :
    hasToken tokens finalTokens = true ↔ ∃ t ∈ finalTokens, t ∈ tokens := by
  unfold hasToken
  simp [List.any_eq_true]

private theorem hasToken_eq_false_iff (tokens finalTokens : List Token) :
    hasToken tokens finalTokens = false ↔ ∀ t ∈ finalTokens, t ∉ tokens := by
  unfold hasToken
  simp [List.any_eq_false]

/-! ## Exact premise boundary theorems -/

/-- Monotonicity: any token present in raw text is present in preprocessed text,
so raw-text detection never misses a directly spelled token. -/
theorem rawToken_implies_preprocessedToken {u : ExcludedUnit} {finalTokens : List Token}
    (h : rawAbsent u finalTokens = false) :
    preprocessedAbsent u finalTokens = false := by
  unfold rawAbsent at h
  unfold preprocessedAbsent
  rw [Bool.not_eq_false'] at h ⊢
  rw [hasToken_eq_true_iff] at h ⊢
  obtain ⟨t, htFinal, htRaw⟩ := h
  refine ⟨t, htFinal, ?_⟩
  unfold preprocessedTokens
  simp [htRaw]

/-- **Soundness under `NoSynthesis`**: when no final closure token is synthesized
by `##` pasting or absent generated headers, raw-text token absence coincides
exactly with preprocessed-text token absence. -/
theorem rawAbsent_eq_preprocessedAbsent_of_noSynthesis {u : ExcludedUnit}
    {finalTokens : List Token} (hPremise : NoSynthesis u finalTokens) :
    rawAbsent u finalTokens = preprocessedAbsent u finalTokens := by
  cases hRaw : rawAbsent u finalTokens with
  | false =>
    exact (rawToken_implies_preprocessedToken hRaw).symm
  | true =>
    unfold rawAbsent at hRaw
    unfold preprocessedAbsent
    rw [Bool.not_eq_true'] at hRaw
    rw [hasToken_eq_false_iff] at hRaw
    symm
    rw [Bool.not_eq_true', hasToken_eq_false_iff]
    intro t htFinal htPre
    unfold preprocessedTokens at htPre
    simp only [List.mem_append] at htPre
    rcases htPre with (htRaw | htPaste) | htAbsent
    · exact hRaw t htFinal htRaw
    · exact hRaw t htFinal (hPremise t htFinal (Or.inl htPaste))
    · exact hRaw t htFinal (hPremise t htFinal (Or.inr htAbsent))

/-- Corollary: under `NoSynthesis`, raw-text token absence implies
preprocessed-text token absence. -/
theorem rawAbsent_implies_preprocessedAbsent_of_noSynthesis {u : ExcludedUnit}
    {finalTokens : List Token} (hPremise : NoSynthesis u finalTokens)
    (hRaw : rawAbsent u finalTokens = true) :
    preprocessedAbsent u finalTokens = true := by
  rw [← rawAbsent_eq_preprocessedAbsent_of_noSynthesis hPremise]
  exact hRaw

/-- **Boundary tightness witness 1 (`##` macro pasting)**: without `NoSynthesis`,
a unit whose macro pastes `"handle"` and `"_s"` into `"handle_s"` passes the raw
text check (`rawAbsent = true`) while failing preprocessed-text absence
(`preprocessedAbsent = false`). -/
theorem pasting_can_hide_token_from_raw_text :
    ∃ (u : ExcludedUnit) (finalTokens : List Token),
      rawAbsent u finalTokens = true ∧ preprocessedAbsent u finalTokens = false := by
  refine ⟨{ rawTokens := ["PASTE", "handle", "_s"]
            pastedTokens := ["handle_s"]
            absentHeaderTokens := []
            reading := none },
          ["handle_s"], ?_, ?_⟩ <;> decide

/-- **Boundary tightness witness 2 (absent generated header)**: without
`NoSynthesis`, a unit whose absent generated header introduces `"err_cb"` passes
the raw text check (`rawAbsent = true`) while failing preprocessed-text absence
(`preprocessedAbsent = false`). -/
theorem absentHeader_can_hide_token_from_raw_text :
    ∃ (u : ExcludedUnit) (finalTokens : List Token),
      rawAbsent u finalTokens = true ∧ preprocessedAbsent u finalTokens = false := by
  refine ⟨{ rawTokens := ["aside_counter"]
            pastedTokens := []
            absentHeaderTokens := ["err_cb"]
            reading := none },
          ["err_cb"], ?_, ?_⟩ <;> decide

/-! ## Recheck-mode fail-closed and soundness theorems -/

/-- When preprocessing is available (`preprocessedAvailable`), a `##`-pasted final
token always drops the exclusion, even if raw text did not name it. -/
theorem preprocessedAvailable_catches_pasted_token {preprocOk : Bool} {u : ExcludedUnit}
    {finalTokens : List Token} {t : Token} (htFinal : t ∈ finalTokens)
    (htPaste : t ∈ u.pastedTokens) :
    recheckHolds (.preprocessedAvailable preprocOk) u finalTokens = false := by
  unfold recheckHolds preprocessedAbsent
  have hHas : hasToken (preprocessedTokens u) finalTokens = true := by
    rw [hasToken_eq_true_iff]
    refine ⟨t, htFinal, ?_⟩
    unfold preprocessedTokens
    simp [htPaste]
  simp [hHas]

/-- When preprocessing is available, a directly spelled raw token drops the
exclusion. -/
theorem preprocessedAvailable_catches_raw_token {preprocOk : Bool} {u : ExcludedUnit}
    {finalTokens : List Token} {t : Token} (htFinal : t ∈ finalTokens)
    (htRaw : t ∈ u.rawTokens) :
    recheckHolds (.preprocessedAvailable preprocOk) u finalTokens = false := by
  unfold recheckHolds preprocessedAbsent
  have hHas : hasToken (preprocessedTokens u) finalTokens = true := by
    rw [hasToken_eq_true_iff]
    refine ⟨t, htFinal, ?_⟩
    unfold preprocessedTokens
    simp [htRaw]
  simp [hHas]

/-- When preprocessing fails despite no unresolved includes, the exclusion is
dropped fail-closed. -/
theorem preprocessedAvailable_failed_preproc_drops (u : ExcludedUnit) (finalTokens : List Token) :
    recheckHolds (.preprocessedAvailable false) u finalTokens = false := rfl

/-- In raw-fallback mode, failed evidence (missing source, unresolved include
not in `generated`, or unreadable file) drops the exclusion fail-closed. -/
theorem rawFallback_failed_evidence_drops (u : ExcludedUnit) (finalTokens : List Token) :
    recheckHolds (.rawFallback false) u finalTokens = false := rfl

/-- In raw-fallback mode, any final token appearing in raw text (including after
phase-2 line splicing) drops the exclusion. -/
theorem rawFallback_named_raw_token_drops {evidenceOk : Bool} {u : ExcludedUnit}
    {finalTokens : List Token} {t : Token} (htFinal : t ∈ finalTokens)
    (htRaw : t ∈ u.rawTokens) :
    recheckHolds (.rawFallback evidenceOk) u finalTokens = false := by
  unfold recheckHolds rawAbsent
  have hHas : hasToken u.rawTokens finalTokens = true := by
    rw [hasToken_eq_true_iff]
    exact ⟨t, htFinal, htRaw⟩
  simp [hHas]

/-- Unconditional soundness of `preprocessedAvailable`: holding guarantees
preprocessed-text token absence with no synthesis premise required. -/
theorem recheckHolds_preprocessedAvailable_sound {preprocOk : Bool} {u : ExcludedUnit}
    {finalTokens : List Token}
    (h : recheckHolds (.preprocessedAvailable preprocOk) u finalTokens = true) :
    preprocessedAbsent u finalTokens = true := by
  unfold recheckHolds at h
  simp only [Bool.and_eq_true] at h
  exact h.2

/-- Premise-bounded soundness of `rawFallback`: under `NoSynthesis`, holding
guarantees preprocessed-text token absence. -/
theorem recheckHolds_rawFallback_sound_of_noSynthesis {evidenceOk : Bool} {u : ExcludedUnit}
    {finalTokens : List Token} (hPremise : NoSynthesis u finalTokens)
    (h : recheckHolds (.rawFallback evidenceOk) u finalTokens = true) :
    preprocessedAbsent u finalTokens = true := by
  unfold recheckHolds at h
  simp only [Bool.and_eq_true] at h
  exact rawAbsent_implies_preprocessedAbsent_of_noSynthesis hPremise h.2

/-! ## Closure-level fail-closed composition with `QCore.MemberPrepassRoutes` -/

/-- Whenever an exclusion is dropped (`recheckHolds = false`) and its unit
cannot be read as C (`u.reading = none`), the run's member closure opens
fail-closed. -/
theorem dropped_unreadable_exclusion_opens_closure {units : List UnitReading}
    {entries : List (RecheckMode × ExcludedUnit)} {finalTokens : List Token}
    {mode : RecheckMode} {u : ExcludedUnit}
    (hMem : (mode, u) ∈ entries)
    (hDrop : recheckHolds mode u finalTokens = false)
    (hUnread : u.reading = none) :
    prepassClosure units (entries.map (fun p => toExclusion p.1 p.2 finalTokens)) = .opened := by
  apply QCore.MemberPrepassRoutes.a_stale_exclusion_never_closes_a_member
    (e := toExclusion mode u finalTokens)
  · exact List.mem_map.mpr ⟨(mode, u), hMem, rfl⟩
  · exact hDrop
  · exact hUnread

/-- **Run-set preservation under the exact premise boundary**: if every
raw-fallback exclusion satisfies `NoSynthesis` (while `preprocessedAvailable`
exclusions need no premise) and every unit whose preprocessed text names no
final token reads as the empty closed set `some (.closed [])`, then held
exclusions preserve the exact run closure. -/
theorem held_exclusions_keep_run_set_under_premise {units : List UnitReading}
    {entries : List (RecheckMode × ExcludedUnit)} {finalTokens : List Token}
    (hPremise : ∀ p ∈ entries, ∀ evOk, p.1 = .rawFallback evOk → NoSynthesis p.2 finalTokens)
    (hSilent : ∀ p ∈ entries, preprocessedAbsent p.2 finalTokens = true →
      p.2.reading = some (.closed [])) :
    prepassClosure units (entries.map (fun p => toExclusion p.1 p.2 finalTokens)) =
      runClosure (units ++ (entries.map (fun p => toExclusion p.1 p.2 finalTokens)).map (·.reading)) := by
  apply QCore.MemberPrepassRoutes.held_exclusions_keep_the_run_set
  intro e he hHolds
  obtain ⟨⟨mode, u⟩, hMem, rfl⟩ := List.mem_map.mp he
  cases mode with
  | preprocessedAvailable preprocOk =>
    have hPre := recheckHolds_preprocessedAvailable_sound hHolds
    exact hSilent (RecheckMode.preprocessedAvailable preprocOk, u) hMem hPre
  | rawFallback evOk =>
    have hNoSyn := hPremise (RecheckMode.rawFallback evOk, u) hMem evOk rfl
    have hPre := recheckHolds_rawFallback_sound_of_noSynthesis hNoSyn hHolds
    exact hSilent (RecheckMode.rawFallback evOk, u) hMem hPre

end QCore.MemberScopeRecheckRawText
