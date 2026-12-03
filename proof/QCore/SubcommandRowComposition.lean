/-
SPDX-License-Identifier: Apache-2.0

Subcommand plugin claim composition into audit report function and unit rows
(`SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS`).

Proves monotonicity (`Safe < Pending < Unknown < Unsafe`), fail-closed handling
of uncertified claims / failed runs / untrusted host reports, preservation of
`Safe` only when host, run, trust, and every applied claim are `Safe`, and
isolation of functions with no matching applied contract claims.
-/

namespace QCore.SubcommandRowComposition

inductive Verdict where
  | safe
  | pending
  | unknown
  | violation
  deriving DecidableEq, Repr

def rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .violation => 3

def join (a b : Verdict) : Verdict :=
  if rank a ≤ rank b then b else a

def foldVerdicts (init : Verdict) (vs : List Verdict) : Verdict :=
  vs.foldl join init

/-- Composed verdict for one function row given its host status, host trust
    downgrade (`safe` when bound, `unknown` when unbound/tampered), plugin run
    verdict, and the list of verdicts from matching applied-contract claims. -/
def composeFunctionRow
    (hostStatus : Verdict)
    (trustFloor : Verdict)
    (runVerdict : Verdict)
    (matchedClaims : List Verdict) : Verdict :=
  let base := join hostStatus trustFloor
  if matchedClaims.isEmpty then
    base
  else
    foldVerdicts (join base runVerdict) matchedClaims

/-- Composed verdict for one unit row given its host unit status, host trust
    floor, and the already-composed function row verdicts in that unit. -/
def composeUnitRow
    (hostUnitStatus : Verdict)
    (trustFloor : Verdict)
    (composedFunctions : List Verdict) : Verdict :=
  foldVerdicts (join hostUnitStatus trustFloor) composedFunctions

theorem rank_join_left (a b : Verdict) : rank a ≤ rank (join a b) := by
  cases a <;> cases b <;> decide

theorem rank_join_right (a b : Verdict) : rank b ≤ rank (join a b) := by
  cases a <;> cases b <;> decide

theorem rank_fold_init (init : Verdict) (vs : List Verdict) :
    rank init ≤ rank (foldVerdicts init vs) := by
  induction vs generalizing init with
  | nil => exact Nat.le_refl _
  | cons v rest ih =>
      exact Nat.le_trans (rank_join_left init v) (ih (join init v))

theorem rank_fold_mem (init : Verdict) (vs : List Verdict) (v : Verdict) (h : v ∈ vs) :
    rank v ≤ rank (foldVerdicts init vs) := by
  induction vs generalizing init with
  | nil => cases h
  | cons head rest ih =>
      simp only [List.mem_cons] at h
      cases h with
      | inl heq =>
          subst heq
          exact Nat.le_trans (rank_join_right init v) (rank_fold_init (join init v) rest)
      | inr hrest =>
          exact ih (join init head) hrest

theorem composeFunctionRow_monotone
    (hostStatus trustFloor runVerdict : Verdict)
    (matchedClaims : List Verdict) :
    rank hostStatus ≤ rank (composeFunctionRow hostStatus trustFloor runVerdict matchedClaims) := by
  unfold composeFunctionRow
  split
  · exact rank_join_left hostStatus trustFloor
  · exact Nat.le_trans
      (rank_join_left hostStatus trustFloor)
      (Nat.le_trans
        (rank_join_left (join hostStatus trustFloor) runVerdict)
        (rank_fold_init _ matchedClaims))

theorem composeUnitRow_monotone
    (hostUnitStatus trustFloor : Verdict)
    (composedFunctions : List Verdict) :
    rank hostUnitStatus ≤ rank (composeUnitRow hostUnitStatus trustFloor composedFunctions) := by
  unfold composeUnitRow
  exact Nat.le_trans
    (rank_join_left hostUnitStatus trustFloor)
    (rank_fold_init _ composedFunctions)

theorem matched_non_safe_claim_prevents_safe
    (hostStatus trustFloor runVerdict v : Verdict)
    (matchedClaims : List Verdict)
    (hmem : v ∈ matchedClaims)
    (hnot : v ≠ Verdict.safe) :
    composeFunctionRow hostStatus trustFloor runVerdict matchedClaims ≠ Verdict.safe := by
  intro hsafe
  have hne : matchedClaims.isEmpty = false := by
    cases matchedClaims with
    | nil => cases hmem
    | cons _ _ => rfl
  unfold composeFunctionRow at hsafe
  rw [hne] at hsafe
  simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
  have hle := rank_fold_mem (join (join hostStatus trustFloor) runVerdict) matchedClaims v hmem
  rw [hsafe] at hle
  cases v with
  | safe => exact hnot rfl
  | pending => simp [rank] at hle
  | unknown => simp [rank] at hle
  | violation => simp [rank] at hle

theorem failed_run_prevents_safe_on_linked_function
    (hostStatus trustFloor : Verdict)
    (matchedClaims : List Verdict)
    (hnonempty : matchedClaims.isEmpty = false) :
    composeFunctionRow hostStatus trustFloor Verdict.unknown matchedClaims ≠ Verdict.safe := by
  intro hsafe
  unfold composeFunctionRow at hsafe
  rw [hnonempty] at hsafe
  simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
  have hle := Nat.le_trans
    (rank_join_right (join hostStatus trustFloor) Verdict.unknown)
    (rank_fold_init (join (join hostStatus trustFloor) Verdict.unknown) matchedClaims)
  rw [hsafe] at hle
  simp [rank] at hle

theorem untrusted_host_report_prevents_safe_function
    (hostStatus runVerdict : Verdict)
    (matchedClaims : List Verdict) :
    composeFunctionRow hostStatus Verdict.unknown runVerdict matchedClaims ≠ Verdict.safe := by
  intro hsafe
  unfold composeFunctionRow at hsafe
  dsimp only at hsafe
  split at hsafe
  · have hle := rank_join_right hostStatus Verdict.unknown
    rw [hsafe] at hle
    simp [rank] at hle
  · have hle := Nat.le_trans
      (rank_join_right hostStatus Verdict.unknown)
      (Nat.le_trans
        (rank_join_left (join hostStatus Verdict.unknown) runVerdict)
        (rank_fold_init _ matchedClaims))
    rw [hsafe] at hle
    simp [rank] at hle

theorem unmatched_claims_leave_bound_function_unchanged
    (hostStatus runVerdict : Verdict) :
    composeFunctionRow hostStatus Verdict.safe runVerdict [] = hostStatus := by
  cases hostStatus <;> cases runVerdict <;> decide

theorem certified_safe_preserves_safe :
    composeFunctionRow Verdict.safe Verdict.safe Verdict.safe [Verdict.safe] = Verdict.safe := by
  decide

end QCore.SubcommandRowComposition
