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

import QCore.ValueRefinement

/-!
# Untrusted Verification Oracle Witness Checker (`QCore.VerificationOracle`)

Formal Lean 4 parity model for `qcore_core::verification_oracle`
(card `VERIFICATION-ORACLE-WITNESS-CHECK`):
- External solvers (Z3, Bitwuzla, CVC5) and fuzzers never enter the TCB.
- Oracle absence, timeout, or error always fails closed to `unknown`.
- Unvalidated counterexamples never yield `unsafe_`, and counterexamples never
  yield `safe`.
- Unverified invariant certificates never yield `safe`, and certificates never
  yield `unsafe_`.
- `safe` is returned only when the core's own interval-containment predicate
  (`certChecksOut`, backed by `QCore.ValueRefinement.checkRange`) holds, which
  guarantees every concrete integer in the certified interval lies within both
  the target `IntDomain` and the obligation's required interval.
- `unsafe_` is returned only when concrete replay confirms a violation.
-/

namespace QCore.VerificationOracle

open QCore.ValueRefinement

/-- Fail-closed kernel verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Outcome of replaying an oracle-proposed concrete counterexample in the core. -/
inductive ConcreteEvalOutcome where
  | violationConfirmed
  | noViolation
  | inconclusive
  deriving DecidableEq, Repr

/-- Core verification obligation: target integer domain and required interval. -/
structure OracleObligation where
  domain : IntDomain
  required : ValueInterval

/-- Response from an optional, untrusted external solver or fuzzer oracle. -/
inductive OracleResponse where
  | counterexample (inputs : List (String × Int))
  | invariantCertificate (domain : IntDomain) (interval : ValueInterval)
      (claimLo : Int) (claimHi : Int)
  | timedOut
  | absent
  | error (msg : String)

/-- Core-checked containment predicate for an untrusted invariant certificate. -/
def certChecksOut (obl : OracleObligation) (certDomain : IntDomain)
    (iv : ValueInterval) (claimLo claimHi : Int) : Bool :=
  decide (certDomain.min = obl.domain.min ∧ certDomain.max = obl.domain.max) &&
  decide (claimLo ≤ claimHi) &&
  !obl.required.isEmpty &&
  !iv.isEmpty &&
  (match iv.lo, iv.hi with
   | some l, some h => decide (l ≤ h ∧ claimLo ≤ l ∧ h ≤ claimHi)
   | _, _ => false) &&
  decide (checkRange obl.domain iv = .safe) &&
  decide (checkRange obl.domain ⟨some claimLo, some claimHi⟩ = .safe) &&
  (match obl.required.lo with
   | some rlo => decide (rlo ≤ claimLo)
   | none => true) &&
  (match obl.required.hi with
   | some rhi => decide (claimHi ≤ rhi)
   | none => true)

/-- Independently verify an untrusted oracle response against `obl`. -/
def verifyOracleResponse (obl : OracleObligation) (resp : OracleResponse)
    (eval : List (String × Int) → ConcreteEvalOutcome) : Verdict :=
  match resp with
  | .counterexample inputs =>
    match eval inputs with
    | .violationConfirmed => .unsafe_
    | .noViolation | .inconclusive => .unknown
  | .invariantCertificate certDomain iv claimLo claimHi =>
    if certChecksOut obl certDomain iv claimLo claimHi then .safe else .unknown
  | .timedOut | .absent | .error _ => .unknown

/-- Refine a prior core verdict using an untrusted oracle response; prior
    `safe` and `unsafe_` verdicts are never weakened. -/
def refineUnknownWithOracle (prior : Verdict) (obl : OracleObligation)
    (resp : OracleResponse) (eval : List (String × Int) → ConcreteEvalOutcome) : Verdict :=
  match prior with
  | .safe => .safe
  | .unsafe_ => .unsafe_
  | .unknown => verifyOracleResponse obl resp eval

/-! ## Fail-Closed Soundness Theorems -/

theorem absent_always_unknown (obl : OracleObligation)
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    verifyOracleResponse obl .absent eval = .unknown := rfl

theorem timedOut_always_unknown (obl : OracleObligation)
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    verifyOracleResponse obl .timedOut eval = .unknown := rfl

theorem error_always_unknown (obl : OracleObligation) (msg : String)
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    verifyOracleResponse obl (.error msg) eval = .unknown := rfl

theorem unvalidated_counterexample_is_unknown (obl : OracleObligation)
    (inputs : List (String × Int))
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (h : eval inputs ≠ .violationConfirmed) :
    verifyOracleResponse obl (.counterexample inputs) eval = .unknown := by
  simp only [verifyOracleResponse]
  cases hev : eval inputs with
  | violationConfirmed => exact absurd hev h
  | noViolation => rfl
  | inconclusive => rfl

theorem unvalidated_counterexample_never_unsafe (obl : OracleObligation)
    (inputs : List (String × Int))
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (h : eval inputs ≠ .violationConfirmed) :
    verifyOracleResponse obl (.counterexample inputs) eval ≠ .unsafe_ := by
  rw [unvalidated_counterexample_is_unknown obl inputs eval h]
  decide

theorem counterexample_never_safe (obl : OracleObligation)
    (inputs : List (String × Int))
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    verifyOracleResponse obl (.counterexample inputs) eval ≠ .safe := by
  simp only [verifyOracleResponse]
  cases eval inputs <;> decide

theorem unverified_certificate_is_unknown (obl : OracleObligation)
    (certDomain : IntDomain) (iv : ValueInterval) (claimLo claimHi : Int)
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (h : certChecksOut obl certDomain iv claimLo claimHi = false) :
    verifyOracleResponse obl (.invariantCertificate certDomain iv claimLo claimHi) eval =
      .unknown := by
  simp [verifyOracleResponse, h]

theorem unverified_certificate_never_safe (obl : OracleObligation)
    (certDomain : IntDomain) (iv : ValueInterval) (claimLo claimHi : Int)
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (h : certChecksOut obl certDomain iv claimLo claimHi = false) :
    verifyOracleResponse obl (.invariantCertificate certDomain iv claimLo claimHi) eval ≠
      .safe := by
  rw [unverified_certificate_is_unknown obl certDomain iv claimLo claimHi eval h]
  decide

theorem certificate_never_unsafe (obl : OracleObligation)
    (certDomain : IntDomain) (iv : ValueInterval) (claimLo claimHi : Int)
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    verifyOracleResponse obl (.invariantCertificate certDomain iv claimLo claimHi) eval ≠
      .unsafe_ := by
  simp only [verifyOracleResponse]
  split <;> decide

theorem safe_only_when_certificate_checks_out (obl : OracleObligation)
    (resp : OracleResponse)
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (hsafe : verifyOracleResponse obl resp eval = .safe) :
    ∃ certDomain iv claimLo claimHi,
      resp = .invariantCertificate certDomain iv claimLo claimHi ∧
      certChecksOut obl certDomain iv claimLo claimHi = true := by
  cases resp with
  | counterexample inputs =>
    exact absurd hsafe (counterexample_never_safe obl inputs eval)
  | invariantCertificate certDomain iv claimLo claimHi =>
    simp only [verifyOracleResponse] at hsafe
    split at hsafe
    · rename_i hchk
      exact ⟨certDomain, iv, claimLo, claimHi, rfl, hchk⟩
    · cases hsafe
  | timedOut => cases hsafe
  | absent => cases hsafe
  | error msg => cases hsafe

theorem unsafe_only_when_counterexample_confirmed (obl : OracleObligation)
    (resp : OracleResponse)
    (eval : List (String × Int) → ConcreteEvalOutcome)
    (hunsafe : verifyOracleResponse obl resp eval = .unsafe_) :
    ∃ inputs,
      resp = .counterexample inputs ∧
      eval inputs = .violationConfirmed := by
  cases resp with
  | counterexample inputs =>
    simp only [verifyOracleResponse] at hunsafe
    cases hev : eval inputs with
    | violationConfirmed => exact ⟨inputs, rfl, hev⟩
    | noViolation => simp [hev] at hunsafe
    | inconclusive => simp [hev] at hunsafe
  | invariantCertificate certDomain iv claimLo claimHi =>
    exact absurd hunsafe (certificate_never_unsafe obl certDomain iv claimLo claimHi eval)
  | timedOut => cases hunsafe
  | absent => cases hunsafe
  | error msg => cases hunsafe

theorem valid_certificate_implies_in_domain_and_required (obl : OracleObligation)
    (certDomain : IntDomain) (iv : ValueInterval) (claimLo claimHi : Int)
    (hchk : certChecksOut obl certDomain iv claimLo claimHi = true)
    (x : Int) (hx : iv.contains x) :
    (obl.domain.min ≤ x ∧ x ≤ obl.domain.max) ∧ obl.required.contains x := by
  unfold certChecksOut at hchk
  simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq] at hchk
  rcases hchk with ⟨⟨⟨⟨⟨⟨⟨⟨_, _⟩, _⟩, _⟩, hivBounds⟩, hivSafe⟩, _⟩, hrlo⟩, hrhi⟩
  have hdom : obl.domain.min ≤ x ∧ x ≤ obl.domain.max :=
    checkRange_safe_implies_in_domain obl.domain iv hivSafe x hx
  refine ⟨hdom, ?_⟩
  rcases hx with ⟨hxl, hxh⟩
  cases hlo : iv.lo with
  | none => simp [hlo] at hivBounds
  | some l =>
    cases hhi : iv.hi with
    | none => simp [hlo, hhi] at hivBounds
    | some h =>
      simp only [hlo, hhi, decide_eq_true_eq] at hivBounds hxl hxh
      constructor
      · cases hr : obl.required.lo with
        | none => trivial
        | some rlo =>
          simp only [hr, decide_eq_true_eq] at hrlo
          omega
      · cases hr : obl.required.hi with
        | none => trivial
        | some rhi =>
          simp only [hr, decide_eq_true_eq] at hrhi
          omega

theorem refine_never_weakens_unsafe (obl : OracleObligation)
    (resp : OracleResponse)
    (eval : List (String × Int) → ConcreteEvalOutcome) :
    refineUnknownWithOracle .unsafe_ obl resp eval = .unsafe_ := rfl

end QCore.VerificationOracle
