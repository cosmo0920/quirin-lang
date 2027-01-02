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
# 3-Way Null-Deref Triage Discipline for Unresolved Paths
(card `NULL-TRIAGE-UNRESOLVED-PATHS`)

Formalizes the fail-closed 3-way triage discipline implemented across
`crates/qcore-core/src/null_paths.rs`, `crates/qcore-core/src/null_triage.rs`,
`crates/qcore-c-gateway/src/null_deref.rs`, and
`crates/qcore-c-gateway/src/null_deref/witness.rs`:

1. **Proved infeasible -> `Safe`**: only when every path is explored completely
   (`complete = true`) and neither an exact nor an inexact path reaches the
   dereference NULL (`exactReach = false ∧ inexactReach = false`) is the
   candidate removed (`removesCandidate = true`) and its check discharged to
   `Safe`.
2. **Validated reachable witness -> `Unsafe`**: only an exact (untainted) path
   reaching the dereference NULL (`exactReach = true`) produces a `finding`,
   which promotes the row verdict to provisional `Unsafe`.
3. **Unresolved -> `Unknown` (fail-closed)**: whenever no exact witness is
   found and either an inexact path reaches the dereference NULL
   (`inexactReach = true`, e.g. correlated condition after call, call result
   without achievability, ordered pointer comparison) or exploration is
   incomplete (`complete = false`, e.g. loop iteration bound, search/step
   budget, unread AST form, unenterable label), triage concludes `.unresolved`.
   An unresolved candidate is never removed (`removesCandidate = false`),
   never promoted to `Safe`, and never promoted to an unvalidated `Unsafe`.

Companion Rust integration suite:
`crates/qcore-c-gateway/tests/null_triage_unresolved_paths.rs`.
-/

namespace QCore.NullTriageUnresolvedPaths

/-! ## Four-valued verdict lattice (§L21.2) -/

/-- Four-valued verdict lattice: `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice join `safe < pending < unknown < unsafe_`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_eq_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_unsafe_left (b : Verdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

theorem joinVerdict_unsafe_right (a : Verdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinVerdict_unknown_never_safe_left (b : Verdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinVerdict_unknown_never_safe_right (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## Branch readings and exploration steps (`qcore_core::null_paths`) -/

/-- Consumer's reading of one branch condition on a path. -/
inductive Reading where
  | decided (value : Bool)
  | exact
  | inexact
  deriving DecidableEq, Repr

/-- Outcome of exploring one arm of a branch. -/
inductive StepOutcome where
  | taken
  | infeasible
  | takenInexact
  deriving DecidableEq, Repr

/-- Pure exploration step (`qcore_core::null_paths::explore`). -/
def explore : Reading → Bool → StepOutcome
  | .decided v, arm => if v = arm then .taken else .infeasible
  | .exact, _ => .taken
  | .inexact, _ => .takenInexact

/-- An inexact arm never keeps a path exact. -/
theorem inexact_arm_never_exact (arm : Bool) :
    explore .inexact arm ≠ .taken := by
  simp [explore]

/-! ## Triage status, exploration summary, and conclusion rule -/

/-- Triage classification of one strong-source NULL dereference candidate
(mirrors `qcore_core::null_triage::Triage`). -/
inductive TriageStatus where
  | finding
  | infeasible
  | unresolved
  | indeterminate
  deriving DecidableEq, Repr

/-- Summary of exploring paths to a candidate dereference
(mirrors `qcore_core::null_paths::Explored`). -/
structure ExploredSummary where
  exactReach : Bool
  inexactReach : Bool
  complete : Bool
  deriving DecidableEq, Repr

/-- Pure conclusion rule (`qcore_core::null_paths::conclude`). -/
def triageConclude (e : ExploredSummary) : TriageStatus :=
  if e.exactReach then
    .finding
  else if e.inexactReach || !e.complete then
    .unresolved
  else
    .infeasible

/-- Whether triage removes the candidate check (`qcore_core::null_paths::removes`). -/
def removesCandidate : TriageStatus → Bool
  | .infeasible => true
  | _ => false

theorem conclude_finding_iff (e : ExploredSummary) :
    triageConclude e = .finding ↔ e.exactReach = true := by
  cases e with
  | mk ex inx cmp =>
      cases ex <;> cases inx <;> cases cmp <;> simp [triageConclude]

theorem conclude_infeasible_iff (e : ExploredSummary) :
    triageConclude e = .infeasible ↔
      e.exactReach = false ∧ e.inexactReach = false ∧ e.complete = true := by
  cases e with
  | mk ex inx cmp =>
      cases ex <;> cases inx <;> cases cmp <;> simp [triageConclude]

theorem conclude_unresolved_iff (e : ExploredSummary) :
    triageConclude e = .unresolved ↔
      e.exactReach = false ∧ (e.inexactReach = true ∨ e.complete = false) := by
  cases e with
  | mk ex inx cmp =>
      cases ex <;> cases inx <;> cases cmp <;> simp [triageConclude]

theorem conclude_unresolved_of_inexact_reach (e : ExploredSummary)
    (hNoExact : e.exactReach = false) (hInexact : e.inexactReach = true) :
    triageConclude e = .unresolved := by
  rw [conclude_unresolved_iff]
  exact ⟨hNoExact, Or.inl hInexact⟩

theorem conclude_unresolved_of_incomplete (e : ExploredSummary)
    (hNoExact : e.exactReach = false) (hIncomplete : e.complete = false) :
    triageConclude e = .unresolved := by
  rw [conclude_unresolved_iff]
  exact ⟨hNoExact, Or.inr hIncomplete⟩

theorem removesCandidate_eq_true_iff (t : TriageStatus) :
    removesCandidate t = true ↔ t = .infeasible := by
  cases t <;> simp [removesCandidate]

theorem unresolved_never_removed : removesCandidate .unresolved = false := rfl
theorem indeterminate_never_removed : removesCandidate .indeterminate = false := rfl
theorem finding_never_removed : removesCandidate .finding = false := rfl

/-! ## 3-way verdict discipline (single candidate and function composition) -/

/-- Check outcome after applying triage removal (`null_deref.rs`). -/
inductive CheckOutcome where
  | proved
  | candidate
  deriving DecidableEq, Repr

/-- Only `.infeasible` rewrites a strong-source candidate to `.proved`. -/
def applyTriageCheck (t : TriageStatus) : CheckOutcome :=
  if removesCandidate t then .proved else .candidate

/-- Base null verdict of one check (`core::null_verdict`). -/
def checkVerdict : CheckOutcome → Verdict
  | .proved => .safe
  | .candidate => .unknown

/-- Row verdict with findings (`qcore_core::null_triage::triaged_verdict`). -/
def triagedVerdict (base : Verdict) (findings : Nat) : Verdict :=
  if findings > 0 then joinVerdict base .unsafe_ else base

/-- End-to-end verdict contributed by a single strong-source candidate. -/
def candidateVerdict (t : TriageStatus) : Verdict :=
  let base := checkVerdict (applyTriageCheck t)
  let findings := if t = .finding then 1 else 0
  triagedVerdict base findings

/-- Branch 1 of the 3-way discipline: proved infeasible certifies `Safe`. -/
theorem infeasible_certifies_safe :
    candidateVerdict .infeasible = .safe := rfl

/-- Branch 2 of the 3-way discipline: a validated reachable witness yields `Unsafe`. -/
theorem validated_finding_yields_unsafe :
    candidateVerdict .finding = .unsafe_ := rfl

/-- Branch 3 of the 3-way discipline: an unresolved candidate stays `Unknown`. -/
theorem unresolved_stays_unknown :
    candidateVerdict .unresolved = .unknown := rfl

/-- An unresolved candidate is never promoted to `Safe`. -/
theorem unresolved_never_safe :
    candidateVerdict .unresolved ≠ .safe := by
  decide

/-- An unresolved candidate is never promoted to an unvalidated `Unsafe`. -/
theorem unresolved_never_unsafe :
    candidateVerdict .unresolved ≠ .unsafe_ := by
  decide

/-- An indeterminate candidate also stays `Unknown` (neither `Safe` nor `Unsafe`). -/
theorem indeterminate_stays_unknown :
    candidateVerdict .indeterminate = .unknown := rfl

/-- Complete 3-way partition of `triageConclude` into `{Safe, Unsafe, Unknown}`. -/
theorem triage_three_way_partition (e : ExploredSummary) :
    (e.exactReach = true ∧ candidateVerdict (triageConclude e) = .unsafe_) ∨
    (e.exactReach = false ∧ e.inexactReach = false ∧ e.complete = true ∧
      candidateVerdict (triageConclude e) = .safe) ∨
    (e.exactReach = false ∧ (e.inexactReach = true ∨ e.complete = false) ∧
      candidateVerdict (triageConclude e) = .unknown) := by
  cases e with
  | mk ex inx cmp =>
      cases ex <;> cases inx <;> cases cmp <;>
        simp [triageConclude, candidateVerdict, applyTriageCheck,
              removesCandidate, checkVerdict, triagedVerdict, joinVerdict]

/-! ## Function-level verdict composition over multiple candidates -/

/-- Function-level verdict across a list of strong-source candidates. -/
def functionVerdict : List TriageStatus → Verdict
  | [] => .safe
  | t :: ts => joinVerdict (candidateVerdict t) (functionVerdict ts)

/-- If every candidate is proved infeasible, the function verdict is `Safe`. -/
theorem functionVerdict_all_infeasible_is_safe (ts : List TriageStatus)
    (h : ∀ t ∈ ts, t = .infeasible) :
    functionVerdict ts = .safe := by
  induction ts with
  | nil => rfl
  | cons t rest ih =>
      have ht : t = .infeasible := h t (List.mem_cons_self ..)
      have hrest : ∀ x ∈ rest, x = .infeasible :=
        fun x hx => h x (List.mem_cons_of_mem t hx)
      simp [functionVerdict, ht, infeasible_certifies_safe, ih hrest, joinVerdict]

/-- If any candidate has a validated finding, the function verdict is `Unsafe`. -/
theorem functionVerdict_with_finding_is_unsafe (ts : List TriageStatus)
    (h : .finding ∈ ts) :
    functionVerdict ts = .unsafe_ := by
  induction ts with
  | nil => cases h
  | cons t rest ih =>
      rcases List.mem_cons.mp h with rfl | hrest
      · simp [functionVerdict, validated_finding_yields_unsafe, joinVerdict_unsafe_left]
      · simp [functionVerdict, ih hrest, joinVerdict_unsafe_right]

/-- If any candidate is unresolved, the function verdict is never `Safe`. -/
theorem functionVerdict_unresolved_never_safe (ts : List TriageStatus)
    (h : .unresolved ∈ ts) :
    functionVerdict ts ≠ .safe := by
  induction ts with
  | nil => cases h
  | cons t rest ih =>
      rcases List.mem_cons.mp h with rfl | hrest
      · simp only [functionVerdict, unresolved_stays_unknown]
        exact joinVerdict_unknown_never_safe_left _
      · intro hsafe
        have hboth := (joinVerdict_eq_safe_iff _ _).mp hsafe
        exact ih hrest hboth.2

/-- If a function has an unresolved candidate and no validated finding, its
verdict is strictly `Unknown` (neither `Safe` nor unvalidated `Unsafe`). -/
theorem functionVerdict_unresolved_without_finding_is_unknown
    (ts : List TriageStatus)
    (hUnres : .unresolved ∈ ts)
    (hNoFind : .finding ∉ ts) :
    functionVerdict ts = .unknown := by
  have hNotUnsafe : ∀ xs : List TriageStatus, .finding ∉ xs → functionVerdict xs ≠ .unsafe_ := by
    intro xs
    induction xs with
    | nil => intro _; decide
    | cons x rest ih =>
        intro hnf
        have hx : x ≠ .finding := fun heq => hnf (heq ▸ List.mem_cons_self ..)
        have hrest : .finding ∉ rest := fun hmem => hnf (List.mem_cons_of_mem x hmem)
        have hrestNe := ih hrest
        simp only [functionVerdict]
        cases x with
        | finding => exact absurd rfl hx
        | infeasible =>
            simp only [infeasible_certifies_safe]
            cases hv : functionVerdict rest <;> simp [joinVerdict] at hrestNe ⊢
            exact hrestNe hv
        | unresolved =>
            simp only [unresolved_stays_unknown]
            cases hv : functionVerdict rest <;> simp [joinVerdict] at hrestNe ⊢
            exact hrestNe hv
        | indeterminate =>
            simp only [indeterminate_stays_unknown]
            cases hv : functionVerdict rest <;> simp [joinVerdict] at hrestNe ⊢
            exact hrestNe hv
  have hNotSafe := functionVerdict_unresolved_never_safe ts hUnres
  have hNotUns := hNotUnsafe ts hNoFind
  have hNotPending : ∀ xs : List TriageStatus, functionVerdict xs ≠ .pending := by
    intro xs
    induction xs with
    | nil => decide
    | cons x rest ih =>
        simp only [functionVerdict]
        cases x <;> cases hv : functionVerdict rest <;>
          simp [candidateVerdict, applyTriageCheck, removesCandidate, checkVerdict,
                triagedVerdict, joinVerdict] at ih ⊢
        all_goals exact ih hv
  have hNotPend := hNotPending ts
  cases hv : functionVerdict ts with
  | safe => exact absurd hv hNotSafe
  | pending => exact absurd hv hNotPend
  | unknown => rfl
  | unsafe_ => exact absurd hv hNotUns

/-! ## Two-phase search model (`witness.rs::search`) -/

/-- Two-phase search combining Phase 1 (exact-only) and Phase 2 (inexact
exploration for infeasibility only). Matches `witness.rs::search`. -/
def twoPhaseTriage (phase1 phase2 : ExploredSummary) : TriageStatus :=
  if phase1.exactReach then
    .finding
  else if !phase1.inexactReach && phase1.complete then
    .infeasible
  else if phase2.exactReach then
    .finding
  else
    triageConclude phase2

/-- When Phase 1 stops unresolved (incomplete) and Phase 2 sees an inexact
reach with no exact witness, `twoPhaseTriage` stays `.unresolved` -> `Unknown`. -/
theorem twoPhase_inexact_reach_stays_unknown
    (p1 p2 : ExploredSummary)
    (hp1NoExact : p1.exactReach = false)
    (hp1Incomplete : p1.complete = false)
    (hp2NoExact : p2.exactReach = false)
    (hp2Inexact : p2.inexactReach = true) :
    twoPhaseTriage p1 p2 = .unresolved ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .unknown := by
  simp [twoPhaseTriage, hp1NoExact, hp1Incomplete, hp2NoExact,
        triageConclude, hp2Inexact, candidateVerdict, applyTriageCheck,
        removesCandidate, checkVerdict, triagedVerdict]

/-- When Phase 1 stops unresolved and Phase 2 is also incomplete (e.g. loop
iteration bound or search budget) with no exact witness, `twoPhaseTriage`
stays `.unresolved` -> `Unknown`. -/
theorem twoPhase_incomplete_stays_unknown
    (p1 p2 : ExploredSummary)
    (hp1NoExact : p1.exactReach = false)
    (hp1Incomplete : p1.complete = false)
    (hp2NoExact : p2.exactReach = false)
    (hp2Incomplete : p2.complete = false) :
    twoPhaseTriage p1 p2 = .unresolved ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .unknown := by
  simp [twoPhaseTriage, hp1NoExact, hp1Incomplete, hp2NoExact,
        triageConclude, hp2Incomplete, candidateVerdict, applyTriageCheck,
        removesCandidate, checkVerdict, triagedVerdict]

/-! ## Concrete positive and negative controls -/

/-- Negative control: correlated condition re-read after a call reaches the
dereference NULL only through an inexact arm -> `.unresolved` and `Unknown`. -/
theorem correlated_condition_after_call_stays_unknown :
    let p1 : ExploredSummary := { exactReach := false, inexactReach := false, complete := false }
    let p2 : ExploredSummary := { exactReach := false, inexactReach := true, complete := true }
    twoPhaseTriage p1 p2 = .unresolved ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .unknown ∧
    candidateVerdict (twoPhaseTriage p1 p2) ≠ .safe ∧
    candidateVerdict (twoPhaseTriage p1 p2) ≠ .unsafe_ := by
  decide

/-- Negative control: loop iteration bound cuts off exploration with no exact
witness -> `.unresolved` and `Unknown`. -/
theorem loop_iteration_bound_stays_unknown :
    let p1 : ExploredSummary := { exactReach := false, inexactReach := false, complete := false }
    let p2 : ExploredSummary := { exactReach := false, inexactReach := false, complete := false }
    twoPhaseTriage p1 p2 = .unresolved ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .unknown ∧
    candidateVerdict (twoPhaseTriage p1 p2) ≠ .safe ∧
    candidateVerdict (twoPhaseTriage p1 p2) ≠ .unsafe_ := by
  decide

/-- Positive control: complete Phase 2 exploration with no NULL reach proves
infeasibility and certifies `Safe`. -/
theorem complete_inexact_exploration_infeasible_certifies_safe :
    let p1 : ExploredSummary := { exactReach := false, inexactReach := false, complete := false }
    let p2 : ExploredSummary := { exactReach := false, inexactReach := false, complete := true }
    twoPhaseTriage p1 p2 = .infeasible ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .safe := by
  decide

/-- Validated witness control: exact NULL path produces `.finding` and `Unsafe`. -/
theorem exact_null_witness_yields_unsafe :
    let p1 : ExploredSummary := { exactReach := true, inexactReach := false, complete := true }
    let p2 : ExploredSummary := { exactReach := false, inexactReach := false, complete := true }
    twoPhaseTriage p1 p2 = .finding ∧
    candidateVerdict (twoPhaseTriage p1 p2) = .unsafe_ := by
  decide

end QCore.NullTriageUnresolvedPaths
