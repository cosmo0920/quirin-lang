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

/-!
# Counted-user clause body evidence (card `VERDICT-COUNTED-USER-CLAUSE-EVIDENCE`)

Formalizes the fail-closed body-evidence recording and per-clause standing
discipline for counted-user declarations (`resource_user_added`,
`resource_user_dropped`, `resource_user_dropped_checked`,
`resource_user_release_check`, `resource_user_neutral`, and
`resource_user_exit`, contract specification `§C04.7`, `§C06.4`, `§C06.5`,
gateway rules `10e`, `13g`, `13i`–`13k`, `13m`):

1. **No evidence tag covers `ClauseKind.countedUser` (`contract_clause_standing.rs`)**:
   - Every evidence tag in `QCore.BodyClauseStanding.Evidence` (`W4`, `entry`,
     `11r`, `12w`, `13a`, `13c`, `13d`, `13m`, `13y`, `12o`, `14e`, `30`, `50`)
     satisfies `covers e .countedUser = false`.
   - `resource_user_neutral()` is checked only relative to premise `UC-FRAME`
     (a declaration without a counted-user clause is read as neutral), so
     recording the counted-user pass as body evidence would cover a premise
     rather than an exact reading.
   - `legacy_counted_users.rs` records per-clause `ClauseVerdict` values
     (`held`, `undecided`, `refuted`) on the row summary, and never calls
     `contract_dependencies::validated`.
2. **Entry evidence exclusion (`legacy_c.rs`)**:
   - `"entry"` body evidence is recorded only when
     `*contract == contract.custody_projection()`, which is false whenever a
     declaration carries any counted-user clause.
3. **Fail-closed recording across `held`, `undecided`, and `refuted` bodies**:
   - **Held**: W4 may validate the custody projection (covering custody clauses
     only), leaving every `ClauseKind.countedUser` clause uncovered. Standing
     is at most `partlyValidated` (when custody clauses are covered) or
     `declaredAssumption` (when none are covered) — never `validated`.
   - **Undecided**: the counted-user pass emits `Unsupported` (`Unknown`, never
     `Safe`), records no validation evidence for counted-user clauses, and
     never promotes the declaration to `validated`.
   - **Refuted**: `legacy_counted_users.rs` emits `CountedUser` (`Unsafe`),
     `legacy_refuted_contract.rs` records a `CountedUserClause` refutation and
     holds call sites in `settle`, and `legacy_c.rs` records
     `contract_dependencies::failed(name, "C06.4-own")`. Failure wins over any
     custody validation (`BodyOutcome.failed`), so `coveredIn` is `false` for
     all clauses (including custody clauses) and standing collapses to
     `declaredAssumption`.
4. **Hypothetical analyses (`contract_dependencies.rs`)**:
   - Under `hypothetical = true`, no body evidence (`validated` or `failed`) is
     recorded.

Corresponds to:
* `crates/qcore-c-gateway/src/contract_clause_standing.rs` (`ClauseKind::CountedUser`, `covers`, `unit_coverage`)
* `crates/qcore-c-gateway/src/contract_dependencies.rs` (`UnitRecord`, `BodyOutcome`, `unit_evidence`, `hypothetical`, `failed`)
* `crates/qcore-c-gateway/src/legacy_counted_users.rs` (`ClauseVerdict`, `check`, `evaluate`, `refuted_own_clauses`)
* `crates/qcore-c-gateway/src/legacy_refuted_contract.rs` (`refutations_in_unit`, `settle`)
* `crates/qcore-c-gateway/src/legacy_c.rs` (`entry` projection guard, `C06.4-own` failure recording)
* `crates/qcore-c-gateway/tests/verdict_counted_user_clause_evidence.rs`
-/

namespace QCore.VerdictCountedUserClauseEvidence

open QCore.ContractDependencies (Outcome unitOutcome)
open QCore.BodyClauseStanding (ClauseKind Evidence UnitView Standing covers coveredIn everywhere
  evidenceValidated standing)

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

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Counted-user clause taxonomy and verdict model -/

/-- Every counted-user clause form accepted by `contract_loader` (`§C04.7`). -/
inductive CountedUserClauseForm where
  | effectAdded
  | effectDropped
  | effectDroppedChecked
  | effectReleaseCheck
  | neutral
  | exitClause
  deriving DecidableEq, Repr

/-- All counted-user clause forms map to `ClauseKind.countedUser` in
    `contract_clause_standing::contract_clauses`. -/
def CountedUserClauseForm.toClauseKind : CountedUserClauseForm → ClauseKind
  | _ => .countedUser

/-- Mirror of `legacy_counted_users::ClauseVerdict`. -/
inductive ClauseVerdict where
  | held
  | undecided
  | refuted
  deriving DecidableEq, Repr

/-- Row-level analysis status contributed by a counted-user clause verdict.
    `held` contributes no violation or refusal (`safe`); `undecided` fails
    closed (`unknown`); `refuted` emits a provisional violation candidate
    (`unsafe_`). -/
def countedUserStatus : ClauseVerdict → AnalysisStatus
  | .held => .safe
  | .undecided => .unknown
  | .refuted => .unsafe_

/-- Whether a counted-user verdict triggers a §C06.4 body refutation
    (`legacy_refuted_contract::refutations_in_unit`). -/
def triggersC064Refutation : ClauseVerdict → Bool
  | .refuted => true
  | .held | .undecided => false

/-- Whether a declaration's contract equals its `custody_projection()`.
    Any counted-user clause makes the declaration strictly richer than its
    custody projection (`ResourceFunctionContract::custody_projection` clears
    `counted_users`). -/
def equalsCustodyProjection (hasCountedUserClause : Bool) : Bool :=
  !hasCountedUserClause

/-! ## 3. Unit body-evidence recording (`contract_dependencies.rs`, `legacy_c.rs`) -/

/-- Inputs to one unit's body-evidence recording for a declaration carrying
    at least one counted-user clause. -/
structure CountedUserBodyCheck where
  /-- Whether this analysis is running inside `contract_dependencies::hypothetical`. -/
  hypothetical : Bool
  /-- Whether W4 validated the declaration's custody projection (no conflict). -/
  w4CustodyMatch : Bool
  /-- Whether the declaration's own entry check passed (gated on
      `equalsCustodyProjection`). -/
  entryCheckPassed : Bool
  /-- Whether a custody conflict or other body check failed. -/
  custodyFailed : Bool
  /-- Outcome of `legacy_counted_users::check` on the function's own clauses. -/
  countedVerdict : ClauseVerdict
  deriving DecidableEq, Repr

/-- Custody evidence recorded for a declaration with a counted-user clause.
    * Inside a hypothetical analysis, nothing is recorded.
    * `entry` is gated on `equalsCustodyProjection true = false`, so it is
      never recorded for a counted-user declaration.
    * `legacy_counted_users` never calls `contract_dependencies::validated`. -/
def recordedEvidence (check : CountedUserBodyCheck) : List Evidence :=
  if check.hypothetical then
    []
  else
    let w4 := if check.w4CustodyMatch then [Evidence.w4] else []
    let entry :=
      if check.entryCheckPassed && equalsCustodyProjection true then [Evidence.entry] else []
    w4 ++ entry

/-- Whether the unit records a body failure (`failed` / `C06.4-own`).
    Inside a hypothetical analysis, nothing is recorded. -/
def recordedFailed (check : CountedUserBodyCheck) : Bool :=
  if check.hypothetical then
    false
  else
    check.custodyFailed || triggersC064Refutation check.countedVerdict

/-- Resulting `QCore.BodyClauseStanding.UnitView` for one unit examining a
    counted-user declaration. -/
def recordUnitView (check : CountedUserBodyCheck) : UnitView :=
  { failed := recordedFailed check, evidence := recordedEvidence check }

/-- Combined row status for a function whose custody analysis produced
    `custodyStatus` and whose counted-user body check produced `verdict`. -/
def combinedRowStatus (custodyStatus : AnalysisStatus) (verdict : ClauseVerdict) :
    AnalysisStatus :=
  joinStatus custodyStatus (countedUserStatus verdict)

/-- Caller-site status when calling a declaration whose own body produced
    `calleeVerdict` in this unit: a refuted callee is held by
    `refuted_contract::settle` (`__qcore_refuted_<name>`), forcing callers out
    of `Safe` to `Unknown`. -/
def callerStatusOnRefutedCallee (baseStatus : AnalysisStatus) (calleeVerdict : ClauseVerdict) :
    AnalysisStatus :=
  if triggersC064Refutation calleeVerdict then
    joinStatus baseStatus .unknown
  else
    baseStatus

/-! ## 4. Core non-promotion and fail-closed theorems -/

/-- No evidence tag in `QCore.BodyClauseStanding.Evidence` covers
    `ClauseKind.countedUser`. -/
theorem no_evidence_covers_counted_user (e : Evidence) :
    covers e .countedUser = false := by
  cases e <;> rfl

/-- Every counted-user clause form maps to a clause kind no evidence covers. -/
theorem no_evidence_covers_any_counted_user_form (e : Evidence) (f : CountedUserClauseForm) :
    covers e f.toClauseKind = false := by
  cases f <;> exact no_evidence_covers_counted_user e

/-- No unit view can ever cover a `ClauseKind.countedUser` clause. -/
theorem counted_user_clause_never_covered_in_unit (u : UnitView) :
    coveredIn .countedUser u = false := by
  unfold coveredIn
  have h : u.evidence.any (covers · .countedUser) = false := by
    induction u.evidence with
    | nil => rfl
    | cons e es ih =>
      simp [no_evidence_covers_counted_user e, ih]
  simp [h]

/-- A `ClauseKind.countedUser` clause is never covered across any nonempty
    list of examining units. -/
theorem counted_user_clause_never_everywhere (u : UnitView) (us : List UnitView) :
    everywhere (u :: us) .countedUser = false := by
  simp [everywhere, counted_user_clause_never_covered_in_unit]

/-- Any declaration whose clause list contains `ClauseKind.countedUser` is
    NEVER `Standing.validated`, regardless of what evidence any number of
    examining units record. -/
theorem declaration_with_counted_user_never_validated
    (held : Bool) (ks : List ClauseKind) (us : List UnitView)
    (hmem : ClauseKind.countedUser ∈ ks) :
    standing held ks us ≠ Standing.validated := by
  cases us with
  | nil =>
    cases held <;> simp [standing, evidenceValidated, QCore.ContractDependencies.standing]
  | cons u rest =>
    exact QCore.BodyClauseStanding.an_uncovered_clause_is_never_validated
      hmem (List.mem_cons_self) (counted_user_clause_never_covered_in_unit u)

/-- `entry` body evidence is never recorded for a declaration with a
    counted-user clause, because `*contract != contract.custody_projection()`. -/
theorem entry_evidence_excluded_for_counted_user (check : CountedUserBodyCheck) :
    Evidence.entry ∉ recordedEvidence check := by
  unfold recordedEvidence equalsCustodyProjection
  cases check.hypothetical <;> cases check.w4CustodyMatch <;> cases check.entryCheckPassed <;> decide

/-- Inside a hypothetical analysis (`contract_dependencies::hypothetical`),
    neither validation evidence nor failure evidence is recorded. -/
theorem hypothetical_records_no_evidence (check : CountedUserBodyCheck)
    (h : check.hypothetical = true) :
    recordUnitView check = { failed := false, evidence := [] } := by
  simp [recordUnitView, recordedFailed, recordedEvidence, h]

/-- Even when `legacy_counted_users` reports `ClauseVerdict.held` (e.g.
    `resource_user_neutral()` under premise `UC-FRAME`, or a satisfied
    `resource_user_exit`) and W4 validates the custody projection, a
    declaration with custody clauses and a counted-user clause reaches
    `Standing.partlyValidated` — never `Standing.validated`. -/
theorem held_counted_user_with_w4_is_partly_validated :
    let u := recordUnitView
      { hypothetical := false
        w4CustodyMatch := true
        entryCheckPassed := true
        custodyFailed := false
        countedVerdict := .held }
    standing false [.parameter, .result, .countedUser] [u] = Standing.partlyValidated := by
  decide

/-- When a body's counted-user check is `ClauseVerdict.undecided`, the row's
    combined status is never `Safe`. -/
theorem undecided_counted_user_never_safe (custodyStatus : AnalysisStatus) :
    combinedRowStatus custodyStatus .undecided ≠ .safe := by
  unfold combinedRowStatus countedUserStatus
  exact joinStatus_unknown_never_safe custodyStatus

/-- When a body's counted-user check is `ClauseVerdict.undecided`, the
    declaration is never `Standing.validated`. -/
theorem undecided_counted_user_never_validated
    (check : CountedUserBodyCheck) (ks : List ClauseKind)
    (hmem : ClauseKind.countedUser ∈ ks) :
    standing false ks [recordUnitView { check with countedVerdict := .undecided }] ≠
      Standing.validated := by
  exact declaration_with_counted_user_never_validated false ks _ hmem

/-- When a body's counted-user check is `ClauseVerdict.refuted` (outside a
    hypothetical analysis), `C06.4-own` sets `failed = true`, so the unit
    outcome is `Outcome.failed` even if W4 matched the custody projection. -/
theorem refuted_counted_user_fails_unit (check : CountedUserBodyCheck)
    (hnot_hyp : check.hypothetical = false)
    (href : check.countedVerdict = .refuted) :
    (recordUnitView check).failed = true ∧
      (recordUnitView check).outcome = Outcome.failed := by
  simp [recordUnitView, recordedFailed, triggersC064Refutation, hnot_hyp, href,
    UnitView.outcome, unitOutcome]

/-- A refuted counted-user body prevents EVERY clause of that declaration
    (including its custody clauses) from being covered in that unit. -/
theorem refuted_counted_user_covers_nothing (check : CountedUserBodyCheck)
    (hnot_hyp : check.hypothetical = false)
    (href : check.countedVerdict = .refuted)
    (k : ClauseKind) :
    coveredIn k (recordUnitView check) = false := by
  have hf : (recordUnitView check).failed = true :=
    (refuted_counted_user_fails_unit check hnot_hyp href).1
  simp [coveredIn, hf]

/-- A refuted counted-user declaration collapses to `Standing.declaredAssumption`
    in its defining unit (never `validated` or `partlyValidated`), even when W4
    matched the custody projection. -/
theorem refuted_counted_user_standing_is_declared_assumption
    (check : CountedUserBodyCheck) (ks : List ClauseKind)
    (hnot_hyp : check.hypothetical = false)
    (href : check.countedVerdict = .refuted) :
    standing false ks [recordUnitView check] = Standing.declaredAssumption := by
  have hfail : (recordUnitView check).outcome = Outcome.failed :=
    (refuted_counted_user_fails_unit check hnot_hyp href).2
  unfold standing evidenceValidated
  simp [hfail, QCore.ContractDependencies.standing]

/-- When a body's counted-user check is `ClauseVerdict.refuted`, the row's
    combined status is never `Safe`. -/
theorem refuted_counted_user_never_safe (custodyStatus : AnalysisStatus) :
    combinedRowStatus custodyStatus .refuted ≠ .safe := by
  unfold combinedRowStatus countedUserStatus
  exact joinStatus_unsafe_never_safe custodyStatus

/-- Calling a locally refuted counted-user declaration is held by
    `refuted_contract::settle` (`__qcore_refuted_<name>`), so the caller's
    status is never `Safe`. -/
theorem caller_of_refuted_counted_user_never_safe (baseStatus : AnalysisStatus) :
    callerStatusOnRefutedCallee baseStatus .refuted ≠ .safe := by
  unfold callerStatusOnRefutedCallee triggersC064Refutation
  exact joinStatus_unknown_never_safe baseStatus

/-! ## 5. Concrete control vectors -/

/-- Control matrix across held (neutral / exit), undecided, refuted, and
    hypothetical counted-user bodies. -/
theorem control_counted_user_evidence_matrix :
    -- 1. Held neutral body with W4 custody match: partlyValidated, never validated.
    standing false [.parameter, .result, .countedUser]
      [recordUnitView ⟨false, true, true, false, .held⟩] = Standing.partlyValidated ∧
    -- 2. Held counted-user body without W4 custody match: declaredAssumption.
    standing false [.parameter, .result, .countedUser]
      [recordUnitView ⟨false, false, false, false, .held⟩] = Standing.declaredAssumption ∧
    -- 3. Undecided counted-user body with W4 custody match: status Unknown, not validated.
    combinedRowStatus .safe .undecided = .unknown ∧
    standing false [.parameter, .result, .countedUser]
      [recordUnitView ⟨false, true, false, false, .undecided⟩] = Standing.partlyValidated ∧
    -- 4. Refuted counted-user body with W4 custody match: status Unsafe, C06.4-own fails unit.
    combinedRowStatus .safe .refuted = .unsafe_ ∧
    standing false [.parameter, .result, .countedUser]
      [recordUnitView ⟨false, true, false, false, .refuted⟩] = Standing.declaredAssumption ∧
    callerStatusOnRefutedCallee .safe .refuted = .unknown ∧
    -- 5. Hypothetical analysis records no evidence at all.
    recordUnitView ⟨true, true, true, true, .refuted⟩ = { failed := false, evidence := [] } := by
  refine ⟨by decide, by decide, by decide, by decide, by decide, by decide, by decide, rfl⟩

end QCore.VerdictCountedUserClauseEvidence
