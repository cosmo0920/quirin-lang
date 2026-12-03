/-
SPDX-License-Identifier: Apache-2.0

Trusted-core witness replay for user-contract checker plugins
(`quirin.user-contract-check.v1`, `UserContractWitnessChecker`).

Proves fail-closed classification:
- Missing evidence -> `Pending` (`QP008`)
- Unrecognized witness variant -> `Pending` (`QP016`)
- Bound `UserContractCheck` witness with digest/profile mismatch, extra unknown
  symbol, or incomplete obligation cover -> `Unknown` (`QP009`)
- Certified `Safe` requires exact task digest, profile, module digest, and exact
  obligation cover over a non-empty obligation inventory.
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
        .safe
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

theorem certified_safe_requires_full_binding (p : WitnessProposal)
    (h : classifySafeProposal p = .safe) :
    p = .userContractCheck true true true true true true true := by
  cases p with
  | none => cases h
  | unrecognizedKind => cases h
  | userContractCheck taskOk profileOk modOk srcOk nonEmptyOk noUnknownOk exactOk =>
      cases taskOk <;> cases profileOk <;> cases modOk <;> cases srcOk <;> cases nonEmptyOk <;>
        cases noUnknownOk <;> cases exactOk <;> first | rfl | cases h

theorem accepted_case_reachable :
    classifySafeProposal (.userContractCheck true true true true true true true) = .safe := rfl

end QCore.UserContractWitnessReplay
