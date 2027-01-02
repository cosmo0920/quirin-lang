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

import QCore.BodyClauseStanding
import QCore.DeclaredEntryCheck

/-!
# Structural-only declarations leave custody clauses without body evidence (card VERDICT-STRUCTURAL-DECLARATION-CUSTODY-CLAUSES, rules 13g, 13i, 13j, 13m, 13n)

Formal parity for the fail-closed evidence classification implemented in:
* `crates/qcore-c-gateway/src/contract_dependencies.rs` (`UnitRecord`,
  `BodyOutcome`, `unit_evidence`),
* `crates/qcore-c-gateway/src/contract_clause_standing.rs` (`ClauseKind`,
  `covers`, `declaration_clauses`, `coverage_of`, `unit_coverage`),
* `crates/qcore-c-gateway/src/legacy_declared_entry_check.rs` (`checked`,
  `recorded`, `candidate`), and
* `crates/qcore-audit/src/contract_dependencies.rs` (`clause_standing_of`,
  `clause_standings`).

When a declaration's body is validated only by structural checks (rules `11r`,
`12w`, `13a`, `13c`, `13d`, `13y`, `12o`, `14e`, `30`, `50`), those checks
never record custody body evidence (`W4`, `entry`, `13m`). Consequently:
* Every `parameter` (`resource_borrowed`, `resource_released`, etc.) and plain
  `result` (`resource_return_none`, `resource_return_alias`, etc.) clause stays
  uncovered (`declaredAssumption`), never falsely promoted to `validated`.
* A structural-only declaration that carries any `parameter` or plain `result`
  clause is never `validated` as a whole (at most `partlyValidated`).
* Rule `13m` (`legacy_declared_entry_check`) never fires on a declaration
  without a W4 summary conflict (such as a retaining declaration or a
  function-map structural declaration with no W4 summary).
* Full custody body evidence (`W4`, `entry`, `13m`) covers every custody clause
  and validates a pure custody declaration when every examining unit validates
  it without failure.
-/

namespace QCore.VerdictStructuralDeclarationCustodyClauses

open QCore.ContractDependencies (Outcome unitOutcome)
open QCore.BodyClauseStanding
  (ClauseKind Evidence covers UnitView coveredIn everywhere Standing evidenceValidated standing)
open QCore.DeclaredEntryCheck (Body candidate evidence)

/-- A unit's evidence list contains only structural checks (no `w4`, `entry`, or `r13m`). -/
def isStructuralOnly (es : List Evidence) : Bool :=
  es.all Evidence.structural

/-- Per-clause standing for the run (matching `qcore-audit`'s `clause_standings`, rule 13j):
`validated` iff the declaration's run-level evidence standing is `validated` and
every examining unit's evidence covered `k`; otherwise `declaredAssumption`. -/
def clauseStanding (us : List UnitView) (k : ClauseKind) : Standing :=
  if evidenceValidated us && everywhere us k then .validated
  else .declaredAssumption

/-- Whether a custody clause requires full custody body evidence (`W4`, `entry`, `13m`),
i.e. a formal parameter mode or a plain result mode. -/
def needsCustodyBodyEvidence : ClauseKind → Bool
  | .parameter | .result => true
  | _ => false

/-- Result clause classification for a borrowed result: `borrowedResult` only for
a declaration in the function map (`inFunctionMap = true`); for a retaining
declaration (`inFunctionMap = false`) it is an ordinary `result` clause. -/
def borrowedResultClauseKind (inFunctionMap : Bool) : ClauseKind :=
  if inFunctionMap then .borrowedResult else .result

/-! ## Structural checks never cover parameter or plain result clauses -/

theorem structural_evidence_never_covers_parameter (e : Evidence)
    (hs : e.structural = true) : covers e .parameter = false := by
  cases e <;> simp_all [Evidence.structural, covers]

theorem structural_evidence_never_covers_plain_result (e : Evidence)
    (hs : e.structural = true) : covers e .result = false := by
  cases e <;> simp_all [Evidence.structural, covers]

theorem structural_evidence_never_covers_custody_core (e : Evidence) (k : ClauseKind)
    (hs : e.structural = true) (hk : needsCustodyBodyEvidence k = true) :
    covers e k = false := by
  cases k <;> simp [needsCustodyBodyEvidence] at hk
  · exact structural_evidence_never_covers_parameter e hs
  · exact structural_evidence_never_covers_plain_result e hs

theorem structural_only_unit_never_covers_parameter (u : UnitView)
    (hs : isStructuralOnly u.evidence = true) : coveredIn .parameter u = false := by
  unfold coveredIn
  have hnone : u.evidence.any (covers · .parameter) = false := by
    rw [List.any_eq_false]
    intro e he
    have hes : e.structural = true := List.all_eq_true.mp hs e he
    rw [structural_evidence_never_covers_parameter e hes]
    decide
  rw [hnone, Bool.and_false]

theorem structural_only_unit_never_covers_plain_result (u : UnitView)
    (hs : isStructuralOnly u.evidence = true) : coveredIn .result u = false := by
  unfold coveredIn
  have hnone : u.evidence.any (covers · .result) = false := by
    rw [List.any_eq_false]
    intro e he
    have hes : e.structural = true := List.all_eq_true.mp hs e he
    rw [structural_evidence_never_covers_plain_result e hes]
    decide
  rw [hnone, Bool.and_false]

/-! ## Fail-closed standing for structural-only declarations -/

theorem structural_only_unit_leaves_parameter_declared_assumption
    (us : List UnitView) (u : UnitView) (hu : u ∈ us)
    (hs : isStructuralOnly u.evidence = true) :
    clauseStanding us .parameter = .declaredAssumption := by
  unfold clauseStanding everywhere
  have hall : us.all (coveredIn .parameter) = false := by
    cases h : us.all (coveredIn .parameter)
    · rfl
    · have hc := List.all_eq_true.mp h u hu
      rw [structural_only_unit_never_covers_parameter u hs] at hc
      contradiction
  rw [hall, Bool.and_false]
  rfl

theorem structural_only_unit_leaves_plain_result_declared_assumption
    (us : List UnitView) (u : UnitView) (hu : u ∈ us)
    (hs : isStructuralOnly u.evidence = true) :
    clauseStanding us .result = .declaredAssumption := by
  unfold clauseStanding everywhere
  have hall : us.all (coveredIn .result) = false := by
    cases h : us.all (coveredIn .result)
    · rfl
    · have hc := List.all_eq_true.mp h u hu
      rw [structural_only_unit_never_covers_plain_result u hs] at hc
      contradiction
  rw [hall, Bool.and_false]
  rfl

theorem structural_only_declaration_with_parameter_never_validated
    (h : Bool) (cs : List ClauseKind) (us : List UnitView) (u : UnitView)
    (hp : ClauseKind.parameter ∈ cs) (hu : u ∈ us)
    (hs : isStructuralOnly u.evidence = true) :
    standing h cs us ≠ .validated := by
  intro hv
  have hc := QCore.BodyClauseStanding.validated_needs_every_clause hv .parameter hp u hu
  rw [structural_only_unit_never_covers_parameter u hs] at hc
  contradiction

theorem structural_only_declaration_with_plain_result_never_validated
    (h : Bool) (cs : List ClauseKind) (us : List UnitView) (u : UnitView)
    (hr : ClauseKind.result ∈ cs) (hu : u ∈ us)
    (hs : isStructuralOnly u.evidence = true) :
    standing h cs us ≠ .validated := by
  intro hv
  have hc := QCore.BodyClauseStanding.validated_needs_every_clause hv .result hr u hu
  rw [structural_only_unit_never_covers_plain_result u hs] at hc
  contradiction

/-! ## Retaining vs function-map borrowed result (rule 13a) -/

theorem retaining_borrowed_result_is_plain_result_uncovered_by_13a :
    borrowedResultClauseKind false = .result ∧
      covers .r13a (borrowedResultClauseKind false) = false := by
  decide

theorem function_map_borrowed_result_is_covered_by_13a_only :
    borrowedResultClauseKind true = .borrowedResult ∧
      covers .r13a (borrowedResultClauseKind true) = true ∧
      covers .r13a .parameter = false := by
  decide

/-! ## Rule 13m does not fire without a W4 summary conflict -/

theorem declared_entry_check_never_promotes_without_w4_conflict (b : Body)
    (hc : b.conflict = false) :
    candidate b = false ∧ Evidence.r13m ∉ evidence b := by
  constructor
  · simp [candidate, hc]
  · unfold evidence
    cases hs : b.summary <;> simp [hc]

/-! ## Concrete structural-only scenarios vs full custody evidence -/

/-- A `13c` reference-keep declaration (`resource_borrowed(#0)`, `resource_reference_kept(#0)`,
`resource_return_alias(#0, nonnull)`) validated only by `13c` is `partlyValidated`:
its reference clause is validated, while its formal and result stay `declaredAssumption`. -/
theorem structural_13c_keep_is_partly_validated :
    let cs : List ClauseKind := [.parameter, .reference, .result]
    let us : List UnitView := [⟨false, [.r13c]⟩]
    standing false cs us = .partlyValidated ∧
      clauseStanding us .reference = .validated ∧
      clauseStanding us .parameter = .declaredAssumption ∧
      clauseStanding us .result = .declaredAssumption := by
  decide

/-- A `13a` function-map borrowed-result declaration (`resource_borrowed(#0)`,
`resource_return_borrowed_from(#0, ...)`) validated only by `13a` is `partlyValidated`:
the borrowed result is validated, while its formal stays `declaredAssumption`. -/
theorem structural_13a_borrowed_result_leaves_formal_declared_assumption :
    let cs : List ClauseKind := [.parameter, .borrowedResult]
    let us : List UnitView := [⟨false, [.r13a]⟩]
    standing false cs us = .partlyValidated ∧
      clauseStanding us .borrowedResult = .validated ∧
      clauseStanding us .parameter = .declaredAssumption := by
  decide

/-- A `13d` returned-reference declaration (`resource_borrowed(#0)`,
`resource_return_owned(nullable) kind reference`) validated only by `13d` is
`partlyValidated`: the reference result is validated, while its formal stays
`declaredAssumption`. -/
theorem structural_13d_returned_reference_leaves_formal_declared_assumption :
    let cs : List ClauseKind := [.parameter, .referenceResult]
    let us : List UnitView := [⟨false, [.r13d]⟩]
    standing false cs us = .partlyValidated ∧
      clauseStanding us .referenceResult = .validated ∧
      clauseStanding us .parameter = .declaredAssumption := by
  decide

/-- A `12w` guarded-retention declaration validated only by `12w` is `partlyValidated`:
only its guard is validated; its formal, result, and retention stay `declaredAssumption`. -/
theorem structural_12w_guard_leaves_custody_declared_assumption :
    let cs : List ClauseKind := [.parameter, .result, .retention, .guard]
    let us : List UnitView := [⟨false, [.r12w]⟩]
    standing false cs us = .partlyValidated ∧
      clauseStanding us .guard = .validated ∧
      clauseStanding us .parameter = .declaredAssumption ∧
      clauseStanding us .result = .declaredAssumption ∧
      clauseStanding us .retention = .declaredAssumption := by
  decide

/-- Contrast: full custody body evidence (`W4`, `entry`, or `13m`) validates every
custody clause of a pure custody declaration (`[.parameter, .result]`). -/
theorem custody_evidence_validates_pure_custody_declaration (e : Evidence)
    (hc : e = .w4 ∨ e = .entry ∨ e = .r13m) :
    let cs : List ClauseKind := [.parameter, .result]
    let us : List UnitView := [⟨false, [e]⟩]
    standing false cs us = .validated ∧
      clauseStanding us .parameter = .validated ∧
      clauseStanding us .result = .validated := by
  rcases hc with rfl | rfl | rfl <;> decide

/-- Cross-unit monotonicity: even if one unit has full custody evidence (`W4` + `13a`),
another unit with only structural `13a` evidence keeps the formal `declaredAssumption`
and the declaration `partlyValidated`. -/
theorem cross_unit_structural_only_prevents_validation :
    let cs : List ClauseKind := [.parameter, .borrowedResult]
    let us : List UnitView := [⟨false, [.w4, .r13a]⟩, ⟨false, [.r13a]⟩]
    standing false cs us = .partlyValidated ∧
      clauseStanding us .borrowedResult = .validated ∧
      clauseStanding us .parameter = .declaredAssumption := by
  decide

/-- A failed unit overrides any structural or custody evidence: the declaration and
every clause remain `declaredAssumption`. -/
theorem failed_unit_overrides_evidence :
    let cs : List ClauseKind := [.parameter, .result]
    let us : List UnitView := [⟨false, [.w4]⟩, ⟨true, [.w4]⟩]
    standing false cs us = .declaredAssumption ∧
      clauseStanding us .parameter = .declaredAssumption ∧
      clauseStanding us .result = .declaredAssumption := by
  decide

/-- Concrete conformance witness covering structural-only (`13a`, `13c`, `13d`, `12w`, `11r`)
versus full custody (`w4`, `entry`, `13m`) evidence classification. -/
def structuralCustodyVectors : List (List ClauseKind × List UnitView × Standing) := [
  -- 13c reference keep (structural-only): partlyValidated
  ([.parameter, .reference, .result], [⟨false, [.r13c]⟩], .partlyValidated),
  -- 13a function-map borrowed result (structural-only): partlyValidated
  ([.parameter, .borrowedResult], [⟨false, [.r13a]⟩], .partlyValidated),
  -- 13a retaining declaration with slot move + parameter + plain result: partlyValidated
  ([.parameter, .result, .slotMove], [⟨false, [.r13a]⟩], .partlyValidated),
  -- 13d returned reference (structural-only): partlyValidated
  ([.parameter, .referenceResult], [⟨false, [.r13d]⟩], .partlyValidated),
  -- 12w guarded retention (structural-only): partlyValidated
  ([.parameter, .result, .retention, .guard], [⟨false, [.r12w]⟩], .partlyValidated),
  -- 11r exit class (structural-only): partlyValidated when parameter is also present
  ([.parameter, .exitClass], [⟨false, [.r11r]⟩], .partlyValidated),
  -- W4 full custody evidence on pure custody declaration: validated
  ([.parameter, .result], [⟨false, [.w4]⟩], .validated),
  -- entry full custody evidence on pure custody declaration: validated
  ([.parameter, .result], [⟨false, [.entry]⟩], .validated),
  -- 13m full custody evidence on pure custody declaration: validated
  ([.parameter, .result], [⟨false, [.r13m]⟩], .validated),
  -- Cross-unit mixed (W4+13a in unit 1, 13a-only in unit 2): partlyValidated
  ([.parameter, .borrowedResult], [⟨false, [.w4, .r13a]⟩, ⟨false, [.r13a]⟩], .partlyValidated),
  -- Failed unit overrides W4: declaredAssumption
  ([.parameter, .result], [⟨true, [.w4]⟩], .declaredAssumption),
  -- Unexamined declaration: declaredAssumption
  ([.parameter, .result], [], .declaredAssumption)
]

theorem structural_custody_vectors_hold :
    structuralCustodyVectors.all (fun v => standing false v.1 v.2.1 == v.2.2) = true := by
  decide

end QCore.VerdictStructuralDeclarationCustodyClauses
