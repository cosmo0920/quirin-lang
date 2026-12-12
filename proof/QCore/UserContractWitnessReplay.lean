/-
SPDX-License-Identifier: Apache-2.0

Binding validation for user-contract checker plugins
(`quirin.user-contract-check.v1`, `UserContractWitnessChecker`).

Proves fail-closed classification:
- Missing evidence -> `Pending` (`QP008`)
- Unrecognized witness variant -> `Pending` (`QP016`)
- Bound `UserContractCheck` witness with digest/profile mismatch, extra unknown
  symbol, or incomplete obligation cover -> `Unknown` (`QP009`)
- A complete echo of the core task is still only a claim. This witness
  format provides no premise from which a body property can be proved.
-/

namespace QCore.UserContractWitnessReplay

inductive Verdict where
  | safe
  | pending
  | unknown
  | violation
  deriving DecidableEq, Repr

inductive WitnessProposal where
  | none
  | unrecognizedKind
  | userContractCheck
      (taskDigestMatches : Bool)
      (profileMatches : Bool)
      (moduleDigestMatches : Bool)
      (contractSourceMatches : Bool)
      (nonEmptyObligations : Bool)
      (noUnknownFunctions : Bool)
      (exactCover : Bool)
  deriving DecidableEq, Repr

def classifySafeProposal : WitnessProposal → Verdict
  | .none => .pending
  | .unrecognizedKind => .pending
  | .userContractCheck
      taskOk profileOk modOk srcOk nonEmptyOk noUnknownOk exactOk =>
      if taskOk && profileOk && modOk && srcOk && nonEmptyOk && noUnknownOk && exactOk then
        .pending
      else
        .unknown

theorem missing_evidence_is_pending :
    classifySafeProposal .none = .pending := rfl

theorem unrecognized_witness_kind_is_pending :
    classifySafeProposal .unrecognizedKind = .pending := rfl

theorem bad_task_digest_is_unknown
    (profileOk modOk srcOk nonEmptyOk noUnknownOk exactOk : Bool) :
    classifySafeProposal
      (.userContractCheck false profileOk modOk srcOk nonEmptyOk noUnknownOk exactOk) = .unknown := by
  rfl

theorem bad_module_digest_is_unknown
    (taskOk profileOk srcOk nonEmptyOk noUnknownOk exactOk : Bool) :
    classifySafeProposal
      (.userContractCheck taskOk profileOk false srcOk nonEmptyOk noUnknownOk exactOk) = .unknown := by
  cases taskOk <;> cases profileOk <;> rfl

theorem incomplete_cover_is_unknown
    (taskOk profileOk modOk srcOk nonEmptyOk noUnknownOk : Bool) :
    classifySafeProposal
      (.userContractCheck taskOk profileOk modOk srcOk nonEmptyOk noUnknownOk false) = .unknown := by
  cases taskOk <;> cases profileOk <;> cases modOk <;> cases srcOk <;> cases nonEmptyOk <;>
    cases noUnknownOk <;> rfl

theorem unknown_function_is_unknown
    (taskOk profileOk modOk srcOk nonEmptyOk exactOk : Bool) :
    classifySafeProposal
      (.userContractCheck taskOk profileOk modOk srcOk nonEmptyOk false exactOk) = .unknown := by
  cases taskOk <;> cases profileOk <;> cases modOk <;> cases srcOk <;> cases nonEmptyOk <;>
    cases exactOk <;> rfl

theorem echo_cannot_certify (p : WitnessProposal) :
    classifySafeProposal p ≠ .safe := by
  cases p <;> simp [classifySafeProposal]
  split <;> decide

theorem exact_echo_needs_review :
    classifySafeProposal (.userContractCheck true true true true true true true) = .pending := rfl

/-- An invalid envelope fails before looking for a counterexample checker. -/
def unsafeWithEvidence (bound : Bool) (replay : Option Bool) : Verdict :=
  if bound then
    match replay with
    | none => .pending
    | some false => .unknown
    | some true => .violation
  else .unknown

theorem stale_counterexample_is_unknown (replay : Option Bool) :
    unsafeWithEvidence false replay = .unknown := rfl

theorem violation_requires_replay (bound : Bool) (replay : Option Bool)
    (h : unsafeWithEvidence bound replay = .violation) :
    bound = true ∧ replay = some true := by
  cases bound with
  | false => cases h
  | true =>
    cases replay with
    | none => cases h
    | some ok => cases ok <;> first | exact ⟨rfl, rfl⟩ | cases h

end QCore.UserContractWitnessReplay
