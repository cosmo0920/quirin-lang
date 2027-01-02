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
# No `releases-its-formal` destructor summary is admitted for a body that is not
fully modeled (card `W44-CALLEE-DESTRUCTOR-SUMMARY`)

Formalizes the fail-closed conformance boundary for
`W44-CALLEE-DESTRUCTOR-SUMMARY`: an interprocedural `Released` summary
("releases its formal and touches nothing else the caller tracks") may be
published for a local destructor callee **only** when the two-step infer-then-
validate gate confirms that:
1. the destructor body is fully modeled and defect-free (`AnalysisStatus.safe`,
   zero diagnostics, zero lifetime/removal/untracked-store effects, and every
   body construct is modeled — no uncontracted call, inline `asm`, or
   unsupported construct);
2. at least one exit is reachable; and
3. every reachable exit disposes of the formal as `Released` (or `Absent` on a
   null-guarded path when `nullable = true`), with no path leaving the formal
   `Live` (e.g., conditional skip of `q_free(p)`).

If any condition fails, no summary is published at all, so the call site in any
caller stays an uncontracted call and the caller remains non-`Safe` (`Unknown`
on an otherwise clean caller). Conversely, a fully modeled clean local `static`
destructor releasing its formal `p` via `q_free(p)` (unconditionally or under a
null guard) validates and publishes `Released`, certifying a clean caller `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_summary.rs`
  (`infer_cfg_summary`, `parameter_mode`, `observations_match_contract`,
  `parameter_matches`, `weaken_null_guarded_releases`)
* `crates/qcore-c-gateway/tests/callee_destructor_summary.rs`

Key invariants proved:
1. **Unmodeled body refusal:** Any uncontracted call, inline `asm`, or
   unsupported construct in the destructor body forces summary refusal
   (`SummaryOutcome.refusedUnmodeledBody`) and keeps every caller non-`Safe`
   (`Unknown` on a clean caller).
2. **Non-`Safe` / diagnostic / empty-exit refusal:** Non-`Safe` body status,
   any diagnostic, or zero reachable exits refuse summary publication.
3. **Conditional-skip refusal:** Any reachable exit leaving the formal `Live`
   refuses summary publication (`SummaryOutcome.refusedInconsistentExit`), even
   when the body is otherwise clean and null-guarded.
4. **Positive admission:** A fully modeled, clean destructor whose reachable
   exits all release the formal (or leave it `Absent` under a null guard)
   publishes a validated `Released` summary and certifies a clean caller `Safe`.
-/

namespace QCore.CalleeDestructorSummary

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

/-! ## 2. Destructor body model and exit dispositions -/

/-- Mirror of `SiteDisposition` in `crates/qcore-c-gateway/src/legacy_c.rs`. -/
inductive SiteDisposition where
  | live
  | released
  | escaped
  | contained
  | absent
  | mixed
  deriving DecidableEq, Repr

/-- Classification of statements/constructs inside a local destructor body. -/
inductive BodyConstruct where
  | modeledRelease
  | modeledNeutral
  | uncontractedCall
  | inlineAsm
  | unsupportedConstruct
  deriving DecidableEq, Repr

/-- Whether a single body construct is fully modeled by the resource projection. -/
def constructModeled : BodyConstruct → Bool
  | .modeledRelease => true
  | .modeledNeutral => true
  | .uncontractedCall => false
  | .inlineAsm => false
  | .unsupportedConstruct => false

/-- Whether every construct in a destructor body is fully modeled. -/
def bodyFullyModeled (stmts : List BodyConstruct) : Bool :=
  stmts.all constructModeled

theorem bodyFullyModeled_false_of_unmodeled (stmts : List BodyConstruct)
    (c : BodyConstruct) (hMem : c ∈ stmts) (hUnm : constructModeled c = false) :
    bodyFullyModeled stmts = false := by
  unfold bodyFullyModeled
  cases hAll : stmts.all constructModeled with
  | false => rfl
  | true =>
      have hTrue := List.all_eq_true.mp hAll c hMem
      rw [hUnm] at hTrue
      cases hTrue

/-- Mirror of the destructor body facts checked by `infer_cfg_summary` and
    `observations_match_contract` in `legacy_summary.rs`. -/
structure DestructorBody where
  bodyStatus : AnalysisStatus
  hasDiagnostics : Bool
  hasLifetimeEffects : Bool
  hasRemovalEffects : Bool
  hasUntrackedStoreOrPointerStore : Bool
  statements : List BodyConstruct
  exitDispositions : List SiteDisposition
  nullGuarded : Bool
  deriving DecidableEq, Repr

/-- Mirror of `parameter_matches(ResourceParameterMode::Released { nullable }, observed)`
    in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
def exitMatchesReleased (nullable : Bool) (d : SiteDisposition) : Bool :=
  (d == .released) || (nullable && (d == .absent))

theorem exitMatchesReleased_live_false (nullable : Bool) :
    exitMatchesReleased nullable .live = false := by
  cases nullable <;> rfl

theorem exitMatchesReleased_released_true (nullable : Bool) :
    exitMatchesReleased nullable .released = true := by
  cases nullable <;> rfl

theorem exitMatchesReleased_absent_true :
    exitMatchesReleased true .absent = true := rfl

theorem exitMatchesReleased_absent_nonnull_false :
    exitMatchesReleased false .absent = false := rfl

/-- Condition (1) of `observations_match_contract`: the destructor body must be
    fully modeled, `Safe`, diagnostic-free, and free of unrepresented effects. -/
def bodyCleanForSummary (b : DestructorBody) : Bool :=
  (b.bodyStatus == .safe) &&
  !b.hasDiagnostics &&
  !b.hasLifetimeEffects &&
  !b.hasRemovalEffects &&
  !b.hasUntrackedStoreOrPointerStore &&
  bodyFullyModeled b.statements

/-- Outcome of the two-step destructor summary admission gate. -/
inductive SummaryOutcome where
  | admittedReleased (nullable : Bool)
  | refusedUnmodeledBody
  | refusedNoReachableExit
  | refusedInconsistentExit
  deriving DecidableEq, Repr

/-- Mirror of the destructor summary admission gate (`infer_cfg_summary` +
    `observations_match_contract` + `weaken_null_guarded_releases`). -/
def admitDestructorSummary (b : DestructorBody) : SummaryOutcome :=
  if !bodyCleanForSummary b then
    .refusedUnmodeledBody
  else if b.exitDispositions.isEmpty then
    .refusedNoReachableExit
  else if b.exitDispositions.all (exitMatchesReleased false) then
    .admittedReleased false
  else if b.nullGuarded && b.exitDispositions.all (exitMatchesReleased true) then
    .admittedReleased true
  else
    .refusedInconsistentExit

/-- Whether a `Released` summary is published into the caller's environment. -/
def summaryPublished (b : DestructorBody) : Bool :=
  match admitDestructorSummary b with
  | .admittedReleased _ => true
  | _ => false

/-- Caller verdict when invoking `callee` to release a tracked resource:
    a published `Released` summary discharges the call cleanly (joining `.safe`);
    any refused summary leaves the call uncontracted (joining `.unknown`). -/
def callerVerdict (callee : DestructorBody) (callerPrefix : AnalysisStatus) : AnalysisStatus :=
  if summaryPublished callee then
    joinStatus callerPrefix .safe
  else
    joinStatus callerPrefix .unknown

/-! ## 3. Fail-closed refusal soundness theorems -/

theorem unmodeled_construct_refuses_summary (b : DestructorBody)
    (c : BodyConstruct) (hMem : c ∈ b.statements) (hUnm : constructModeled c = false) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    summaryPublished b = false := by
  have hMod : bodyFullyModeled b.statements = false :=
    bodyFullyModeled_false_of_unmodeled b.statements c hMem hUnm
  have hClean : bodyCleanForSummary b = false := by
    unfold bodyCleanForSummary
    simp [hMod]
  have hAdm : admitDestructorSummary b = .refusedUnmodeledBody := by
    unfold admitDestructorSummary
    simp [hClean]
  refine ⟨hAdm, ?_⟩
  unfold summaryPublished
  rw [hAdm]

theorem unmodeled_construct_keeps_caller_non_safe (b : DestructorBody)
    (prefixStatus : AnalysisStatus)
    (c : BodyConstruct) (hMem : c ∈ b.statements) (hUnm : constructModeled c = false) :
    callerVerdict b prefixStatus ≠ .safe := by
  have hPub := (unmodeled_construct_refuses_summary b c hMem hUnm).2
  unfold callerVerdict
  rw [hPub]
  exact joinStatus_unknown_never_safe prefixStatus

theorem unmodeled_construct_clean_caller_is_unknown (b : DestructorBody)
    (c : BodyConstruct) (hMem : c ∈ b.statements) (hUnm : constructModeled c = false) :
    callerVerdict b .safe = .unknown := by
  have hPub := (unmodeled_construct_refuses_summary b c hMem hUnm).2
  unfold callerVerdict
  rw [hPub]
  rfl

theorem uncontracted_call_refuses_summary (b : DestructorBody)
    (hMem : BodyConstruct.uncontractedCall ∈ b.statements) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    callerVerdict b .safe = .unknown :=
  ⟨(unmodeled_construct_refuses_summary b .uncontractedCall hMem rfl).1,
   unmodeled_construct_clean_caller_is_unknown b .uncontractedCall hMem rfl⟩

theorem inline_asm_refuses_summary (b : DestructorBody)
    (hMem : BodyConstruct.inlineAsm ∈ b.statements) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    callerVerdict b .safe = .unknown :=
  ⟨(unmodeled_construct_refuses_summary b .inlineAsm hMem rfl).1,
   unmodeled_construct_clean_caller_is_unknown b .inlineAsm hMem rfl⟩

theorem unsupported_construct_refuses_summary (b : DestructorBody)
    (hMem : BodyConstruct.unsupportedConstruct ∈ b.statements) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    callerVerdict b .safe = .unknown :=
  ⟨(unmodeled_construct_refuses_summary b .unsupportedConstruct hMem rfl).1,
   unmodeled_construct_clean_caller_is_unknown b .unsupportedConstruct hMem rfl⟩

theorem non_safe_body_refuses_summary (b : DestructorBody)
    (hNotSafe : b.bodyStatus ≠ .safe) (prefixStatus : AnalysisStatus) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    callerVerdict b prefixStatus ≠ .safe := by
  have hEq : (b.bodyStatus == .safe) = false := beq_false_of_ne hNotSafe
  have hClean : bodyCleanForSummary b = false := by
    unfold bodyCleanForSummary
    simp [hEq]
  have hAdm : admitDestructorSummary b = .refusedUnmodeledBody := by
    unfold admitDestructorSummary
    simp [hClean]
  refine ⟨hAdm, ?_⟩
  unfold callerVerdict summaryPublished
  rw [hAdm]
  exact joinStatus_unknown_never_safe prefixStatus

theorem diagnostics_refuse_summary (b : DestructorBody)
    (hDiag : b.hasDiagnostics = true) (prefixStatus : AnalysisStatus) :
    admitDestructorSummary b = .refusedUnmodeledBody ∧
    callerVerdict b prefixStatus ≠ .safe := by
  have hClean : bodyCleanForSummary b = false := by
    unfold bodyCleanForSummary
    simp [hDiag]
  have hAdm : admitDestructorSummary b = .refusedUnmodeledBody := by
    unfold admitDestructorSummary
    simp [hClean]
  refine ⟨hAdm, ?_⟩
  unfold callerVerdict summaryPublished
  rw [hAdm]
  exact joinStatus_unknown_never_safe prefixStatus

theorem no_reachable_exit_refuses_summary (b : DestructorBody)
    (hEmpty : b.exitDispositions = []) (prefixStatus : AnalysisStatus) :
    summaryPublished b = false ∧
    callerVerdict b prefixStatus ≠ .safe := by
  have hPub : summaryPublished b = false := by
    unfold summaryPublished admitDestructorSummary
    cases hClean : bodyCleanForSummary b <;> simp [hEmpty]
  refine ⟨hPub, ?_⟩
  unfold callerVerdict
  rw [hPub]
  exact joinStatus_unknown_never_safe prefixStatus

theorem conditional_skip_refuses_summary (b : DestructorBody)
    (hLive : SiteDisposition.live ∈ b.exitDispositions)
    (prefixStatus : AnalysisStatus) :
    summaryPublished b = false ∧
    callerVerdict b prefixStatus ≠ .safe := by
  have hNotAllFalse : b.exitDispositions.all (exitMatchesReleased false) = false := by
    cases h : b.exitDispositions.all (exitMatchesReleased false) with
    | false => rfl
    | true =>
        have hTrue := List.all_eq_true.mp h .live hLive
        simp [exitMatchesReleased_live_false] at hTrue
  have hNotAllTrue : b.exitDispositions.all (exitMatchesReleased true) = false := by
    cases h : b.exitDispositions.all (exitMatchesReleased true) with
    | false => rfl
    | true =>
        have hTrue := List.all_eq_true.mp h .live hLive
        simp [exitMatchesReleased_live_false] at hTrue
  have hPub : summaryPublished b = false := by
    unfold summaryPublished admitDestructorSummary
    cases hClean : bodyCleanForSummary b <;>
      cases hEmpty : b.exitDispositions.isEmpty <;>
      simp [hNotAllFalse, hNotAllTrue]
  refine ⟨hPub, ?_⟩
  unfold callerVerdict
  rw [hPub]
  exact joinStatus_unknown_never_safe prefixStatus

/-! ## 4. Positive admission theorems -/

theorem clean_unconditional_destructor_admitted (b : DestructorBody)
    (hClean : bodyCleanForSummary b = true)
    (hNonEmpty : b.exitDispositions.isEmpty = false)
    (hAllRel : ∀ d ∈ b.exitDispositions, d = .released) :
    admitDestructorSummary b = .admittedReleased false ∧
    callerVerdict b .safe = .safe := by
  have hAll : b.exitDispositions.all (exitMatchesReleased false) = true := by
    apply List.all_eq_true.mpr
    intro d hd
    rw [hAllRel d hd]
    rfl
  have hAdm : admitDestructorSummary b = .admittedReleased false := by
    unfold admitDestructorSummary
    simp [hClean, hNonEmpty, hAll]
  refine ⟨hAdm, ?_⟩
  unfold callerVerdict summaryPublished
  rw [hAdm]
  rfl

theorem clean_null_guarded_destructor_admitted (b : DestructorBody)
    (hClean : bodyCleanForSummary b = true)
    (hNonEmpty : b.exitDispositions.isEmpty = false)
    (hGuarded : b.nullGuarded = true)
    (hAllRelOrAbs : ∀ d ∈ b.exitDispositions, d = .released ∨ d = .absent) :
    summaryPublished b = true ∧
    callerVerdict b .safe = .safe := by
  have hAllTrue : b.exitDispositions.all (exitMatchesReleased true) = true := by
    apply List.all_eq_true.mpr
    intro d hd
    rcases hAllRelOrAbs d hd with rfl | rfl <;> rfl
  have hPub : summaryPublished b = true := by
    unfold summaryPublished admitDestructorSummary
    cases hAllFalse : b.exitDispositions.all (exitMatchesReleased false) <;>
      simp [hClean, hNonEmpty, hGuarded, hAllTrue]
  refine ⟨hPub, ?_⟩
  unfold callerVerdict
  rw [hPub]
  rfl

/-! ## 5. Concrete negative and positive controls -/

/-- Local destructor calling an uncontracted helper before `q_free(p)`. -/
def uncontractedCallDestructor : DestructorBody :=
  { bodyStatus := .unknown
    hasDiagnostics := true
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.uncontractedCall, .modeledRelease]
    exitDispositions := [.released]
    nullGuarded := false }

/-- Local destructor executing inline `asm` before `q_free(p)`. -/
def inlineAsmDestructor : DestructorBody :=
  { bodyStatus := .unknown
    hasDiagnostics := true
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.inlineAsm, .modeledRelease]
    exitDispositions := [.released]
    nullGuarded := false }

/-- Local destructor with an unsupported construct alongside `q_free(p)`. -/
def unsupportedConstructDestructor : DestructorBody :=
  { bodyStatus := .unknown
    hasDiagnostics := true
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.unsupportedConstruct, .modeledRelease]
    exitDispositions := [.released]
    nullGuarded := false }

/-- Local destructor that conditionally skips `q_free(p)` (`if (flag) q_free(p);`). -/
def conditionalSkipDestructor : DestructorBody :=
  { bodyStatus := .safe
    hasDiagnostics := false
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.modeledNeutral, .modeledRelease]
    exitDispositions := [.released, .live]
    nullGuarded := false }

/-- Clean fully modeled local `static` destructor releasing `p` via `q_free(p)`. -/
def cleanStaticDestructor : DestructorBody :=
  { bodyStatus := .safe
    hasDiagnostics := false
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.modeledRelease]
    exitDispositions := [.released]
    nullGuarded := false }

/-- Clean fully modeled null-guarded local `static` destructor:
    `if (p != (void *)0) { q_free(p); }`. -/
def cleanNullGuardedDestructor : DestructorBody :=
  { bodyStatus := .safe
    hasDiagnostics := false
    hasLifetimeEffects := false
    hasRemovalEffects := false
    hasUntrackedStoreOrPointerStore := false
    statements := [.modeledNeutral, .modeledRelease]
    exitDispositions := [.released, .absent]
    nullGuarded := true }

theorem uncontracted_call_destructor_stays_unknown :
    admitDestructorSummary uncontractedCallDestructor = .refusedUnmodeledBody ∧
    callerVerdict uncontractedCallDestructor .safe = .unknown := ⟨rfl, rfl⟩

theorem inline_asm_destructor_stays_unknown :
    admitDestructorSummary inlineAsmDestructor = .refusedUnmodeledBody ∧
    callerVerdict inlineAsmDestructor .safe = .unknown := ⟨rfl, rfl⟩

theorem unsupported_construct_destructor_stays_unknown :
    admitDestructorSummary unsupportedConstructDestructor = .refusedUnmodeledBody ∧
    callerVerdict unsupportedConstructDestructor .safe = .unknown := ⟨rfl, rfl⟩

theorem conditional_skip_destructor_stays_unknown :
    admitDestructorSummary conditionalSkipDestructor = .refusedInconsistentExit ∧
    callerVerdict conditionalSkipDestructor .safe = .unknown := ⟨rfl, rfl⟩

theorem clean_static_destructor_certifies_safe :
    admitDestructorSummary cleanStaticDestructor = .admittedReleased false ∧
    callerVerdict cleanStaticDestructor .safe = .safe := ⟨rfl, rfl⟩

theorem clean_null_guarded_destructor_certifies_safe :
    admitDestructorSummary cleanNullGuardedDestructor = .admittedReleased true ∧
    callerVerdict cleanNullGuardedDestructor .safe = .safe := ⟨rfl, rfl⟩

/-- End-to-end conformance witness combining all four fail-closed negative
    controls and both admitted positive controls. -/
theorem concrete_callee_destructor_summary_witness :
    callerVerdict uncontractedCallDestructor .safe = .unknown ∧
    callerVerdict inlineAsmDestructor .safe = .unknown ∧
    callerVerdict unsupportedConstructDestructor .safe = .unknown ∧
    callerVerdict conditionalSkipDestructor .safe = .unknown ∧
    callerVerdict cleanStaticDestructor .safe = .safe ∧
    callerVerdict cleanNullGuardedDestructor .safe = .safe :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.CalleeDestructorSummary
