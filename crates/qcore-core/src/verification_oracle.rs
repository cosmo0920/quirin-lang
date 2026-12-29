// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Untrusted external verification oracle witness checker
//! (`VERIFICATION-ORACLE-WITNESS-CHECK`, `QCore.VerificationOracle`).
//!
//! External solvers (e.g. Z3, Bitwuzla, CVC5) or fuzzers must never enter
//! `qcore-core`'s Trusted Computing Base (TCB), but may optionally propose:
//! - Concrete counterexamples (`Unknown` -> validated `Unsafe`) that are
//!   replayed by a trusted concrete evaluator before any `Unsafe` verdict is
//!   accepted.
//! - Loop-invariant / interval certificates (`Unknown` -> core-checked `Safe`)
//!   that are independently verified against [`RefinementBase`] and
//!   [`ValueRefinementType::check_interval`] before any `Safe` verdict is
//!   accepted.
//!
//! Oracle absence, timeout, error, spurious counterexamples, or unverified
//! certificates always fail closed to [`RefinementVerdict::Unknown`].
//!
//! Lean 4 parity: `proof/QCore/VerificationOracle.lean`.

use crate::array_refinement::RefinementVerdict;
use crate::value_refinement::{
    IntDomain, OverflowKind, OverflowVerdict, RefinementBase, ValueInterval, ValueRefinementType,
};

/// Outcome of replaying an oracle-proposed concrete counterexample inside the
/// trusted core evaluator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConcreteEvalOutcome {
    /// Concrete replay reproduced a violation of the obligation.
    ViolationConfirmed,
    /// Concrete replay satisfied the obligation (spurious counterexample;
    /// still fails closed to `Unknown`, never `Safe`).
    NoViolation,
    /// Concrete replay could not complete (e.g. missing input binding or
    /// unsupported operation).
    Inconclusive,
}

/// Core verification obligation checked against an untrusted [`OracleResponse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleObligation {
    pub label: String,
    pub base: RefinementBase,
}

impl OracleObligation {
    /// Create an obligation over an arbitrary [`RefinementBase`].
    #[must_use]
    pub fn new(label: impl Into<String>, base: RefinementBase) -> Self {
        Self {
            label: label.into(),
            base,
        }
    }

    /// Create an obligation requiring all values to stay within the full
    /// representable range of `domain`.
    #[must_use]
    pub fn of_domain(label: impl Into<String>, domain: IntDomain) -> Self {
        Self::new(label, RefinementBase::of_domain(domain))
    }

    /// Create an obligation requiring all values to stay within `[lo, hi]` in
    /// `domain`.
    #[must_use]
    pub fn range(label: impl Into<String>, domain: IntDomain, lo: i128, hi: i128) -> Self {
        Self::new(label, RefinementBase::range(domain, lo, hi))
    }

    /// Evaluate a single concrete integer value against this obligation's
    /// target domain and required interval.
    #[must_use]
    pub const fn check_concrete_value(&self, value: i128) -> ConcreteEvalOutcome {
        if self.base.interval.is_empty() {
            return ConcreteEvalOutcome::Inconclusive;
        }
        let in_domain =
            value >= self.base.domain.min_value() && value <= self.base.domain.max_value();
        let in_required = self.base.interval.contains(value);
        if in_domain && in_required {
            ConcreteEvalOutcome::NoViolation
        } else {
            ConcreteEvalOutcome::ViolationConfirmed
        }
    }

    /// Independently check an untrusted invariant certificate against
    /// `self.base` and [`ValueRefinementType::check_interval`].
    ///
    /// Returns [`RefinementVerdict::Safe`] ONLY if:
    /// 1. The certificate's domain matches `self.base.domain`.
    /// 2. `claim_lo <= claim_hi` (non-empty claimed range).
    /// 3. Both `self.base.interval` and `interval` are non-empty, and
    ///    `interval` has finite endpoints `[iv_lo, iv_hi]` with
    ///    `claim_lo <= iv_lo <= iv_hi <= claim_hi`.
    /// 4. [`ValueRefinementType::check_interval`] proves both `interval` and
    ///    `[claim_lo, claim_hi]` fit within `self.base.domain` without overflow.
    /// 5. `[claim_lo, claim_hi]` (and therefore `interval`) is contained in
    ///    `self.base.interval`.
    ///
    /// Otherwise always fails closed to [`RefinementVerdict::Unknown`].
    #[must_use]
    pub const fn check_invariant_certificate(
        &self,
        domain: IntDomain,
        interval: ValueInterval,
        claim_lo: i128,
        claim_hi: i128,
    ) -> RefinementVerdict {
        let same_domain = domain.bit_width() == self.base.domain.bit_width()
            && domain.is_signed() == self.base.domain.is_signed();
        if !same_domain
            || claim_lo > claim_hi
            || self.base.interval.is_empty()
            || interval.is_empty()
        {
            return RefinementVerdict::Unknown;
        }

        let (Some(iv_lo), Some(iv_hi)) = (interval.lo, interval.hi) else {
            return RefinementVerdict::Unknown;
        };
        if iv_lo > iv_hi || iv_lo < claim_lo || iv_hi > claim_hi {
            return RefinementVerdict::Unknown;
        }

        let violation_kind = if self.base.domain.is_signed() {
            OverflowKind::SignedOverflow
        } else {
            OverflowKind::UnsignedWrap
        };
        let claimed = ValueInterval::range(claim_lo, claim_hi);
        let iv_verdict =
            ValueRefinementType::check_interval(self.base.domain, interval, violation_kind);
        let claim_verdict =
            ValueRefinementType::check_interval(self.base.domain, claimed, violation_kind);
        if !matches!(iv_verdict, OverflowVerdict::Safe)
            || !matches!(claim_verdict, OverflowVerdict::Safe)
        {
            return RefinementVerdict::Unknown;
        }

        if let Some(req_lo) = self.base.interval.lo
            && claim_lo < req_lo
        {
            return RefinementVerdict::Unknown;
        }
        if let Some(req_hi) = self.base.interval.hi
            && claim_hi > req_hi
        {
            return RefinementVerdict::Unknown;
        }

        RefinementVerdict::Safe
    }
}

/// Response returned by an optional, untrusted external verification oracle
/// (e.g. an out-of-process SMT solver or fuzzer plugin).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OracleResponse {
    /// Proposed concrete counterexample assignment `(var_name, value)`.
    Counterexample { inputs: Vec<(String, i128)> },
    /// Proposed loop-invariant / interval certificate to be independently
    /// checked by the core.
    InvariantCertificate {
        domain: IntDomain,
        interval: ValueInterval,
        claim_lo: i128,
        claim_hi: i128,
    },
    /// Oracle timed out before producing a witness.
    TimedOut,
    /// No oracle is configured or available.
    Absent,
    /// Oracle exited with an error or malformed output.
    Error(String),
}

/// Independently verify an untrusted [`OracleResponse`] against `obligation`.
///
/// - [`OracleResponse::Counterexample`]: replays `concrete_evaluator(&inputs)`;
///   returns [`RefinementVerdict::Unsafe`] ONLY if the concrete evaluator
///   returns [`ConcreteEvalOutcome::ViolationConfirmed`]; otherwise fails
///   closed to [`RefinementVerdict::Unknown`] (never trusts unvalidated
///   `Unsafe`, and never promotes a non-violating input to `Safe`).
/// - [`OracleResponse::InvariantCertificate`]: independently verifies the
///   claimed interval against [`RefinementBase`] /
///   [`ValueRefinementType::check_interval`]; returns
///   [`RefinementVerdict::Safe`] ONLY if the core's own checker proves
///   containment; otherwise fails closed to [`RefinementVerdict::Unknown`]
///   (never trusts unverified `Safe`).
/// - [`OracleResponse::TimedOut`], [`OracleResponse::Absent`],
///   [`OracleResponse::Error`]: always fail closed to
///   [`RefinementVerdict::Unknown`].
#[must_use]
pub fn verify_oracle_response<F>(
    obligation: &OracleObligation,
    response: &OracleResponse,
    concrete_evaluator: F,
) -> RefinementVerdict
where
    F: FnOnce(&[(String, i128)]) -> ConcreteEvalOutcome,
{
    match response {
        OracleResponse::Counterexample { inputs } => match concrete_evaluator(inputs) {
            ConcreteEvalOutcome::ViolationConfirmed => RefinementVerdict::Unsafe,
            ConcreteEvalOutcome::NoViolation | ConcreteEvalOutcome::Inconclusive => {
                RefinementVerdict::Unknown
            }
        },
        OracleResponse::InvariantCertificate {
            domain,
            interval,
            claim_lo,
            claim_hi,
        } => obligation.check_invariant_certificate(*domain, *interval, *claim_lo, *claim_hi),
        OracleResponse::TimedOut | OracleResponse::Absent | OracleResponse::Error(_) => {
            RefinementVerdict::Unknown
        }
    }
}

/// Refine a prior core verdict using an untrusted oracle response.
///
/// Only [`RefinementVerdict::Unknown`] consults the oracle; prior
/// [`RefinementVerdict::Safe`] and [`RefinementVerdict::Unsafe`] verdicts are
/// preserved unchanged so an untrusted oracle can never weaken an already
/// proved verdict.
#[must_use]
pub fn refine_unknown_with_oracle<F>(
    prior: RefinementVerdict,
    obligation: &OracleObligation,
    response: &OracleResponse,
    concrete_evaluator: F,
) -> RefinementVerdict
where
    F: FnOnce(&[(String, i128)]) -> ConcreteEvalOutcome,
{
    match prior {
        RefinementVerdict::Safe => RefinementVerdict::Safe,
        RefinementVerdict::Unsafe => RefinementVerdict::Unsafe,
        RefinementVerdict::Unknown => {
            verify_oracle_response(obligation, response, concrete_evaluator)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval_var_x(obligation: &OracleObligation, inputs: &[(String, i128)]) -> ConcreteEvalOutcome {
        match inputs.iter().find(|(k, _)| k == "x") {
            Some((_, v)) => obligation.check_concrete_value(*v),
            None => ConcreteEvalOutcome::Inconclusive,
        }
    }

    #[test]
    fn absent_timeout_and_error_always_fail_closed_to_unknown() {
        let obl = OracleObligation::of_domain("u8_add", IntDomain::U8);

        for response in [
            OracleResponse::Absent,
            OracleResponse::TimedOut,
            OracleResponse::Error("z3 crashed with exit 137".to_owned()),
        ] {
            let mut called = false;
            let verdict = verify_oracle_response(&obl, &response, |_| {
                called = true;
                ConcreteEvalOutcome::ViolationConfirmed
            });
            assert_eq!(verdict, RefinementVerdict::Unknown);
            assert!(
                !called,
                "concrete evaluator must not run for Absent/TimedOut/Error"
            );
        }
    }

    #[test]
    fn validated_counterexample_promotes_unknown_to_unsafe() {
        let obl = OracleObligation::of_domain("u8_add", IntDomain::U8);
        let resp = OracleResponse::Counterexample {
            inputs: vec![("x".to_owned(), 256)],
        };
        let verdict = verify_oracle_response(&obl, &resp, |inputs| eval_var_x(&obl, inputs));
        assert_eq!(verdict, RefinementVerdict::Unsafe);
    }

    #[test]
    fn unvalidated_or_spurious_counterexample_fails_closed_to_unknown() {
        let obl = OracleObligation::of_domain("u8_add", IntDomain::U8);

        // Spurious counterexample: x = 42 is within U8 -> NoViolation -> Unknown (never Unsafe, never Safe)
        let spurious = OracleResponse::Counterexample {
            inputs: vec![("x".to_owned(), 42)],
        };
        assert_eq!(
            verify_oracle_response(&obl, &spurious, |inputs| eval_var_x(&obl, inputs)),
            RefinementVerdict::Unknown
        );

        // Incomplete counterexample: missing variable "x" -> Inconclusive -> Unknown
        let incomplete = OracleResponse::Counterexample {
            inputs: vec![("y".to_owned(), 999)],
        };
        assert_eq!(
            verify_oracle_response(&obl, &incomplete, |inputs| eval_var_x(&obl, inputs)),
            RefinementVerdict::Unknown
        );
    }

    #[test]
    fn valid_invariant_certificate_promotes_unknown_to_safe() {
        let obl = OracleObligation::of_domain("i32_loop_idx", IntDomain::I32);
        let cert = OracleResponse::InvariantCertificate {
            domain: IntDomain::I32,
            interval: ValueInterval::range(0, 1024),
            claim_lo: 0,
            claim_hi: 1024,
        };
        let verdict = verify_oracle_response(&obl, &cert, |_| {
            panic!("concrete evaluator must not run for InvariantCertificate")
        });
        assert_eq!(verdict, RefinementVerdict::Safe);

        // Tighter sub-interval obligation is also discharged when certificate fits inside it
        let sub_obl = OracleObligation::range("buf_idx", IntDomain::U32, 0, 255);
        let sub_cert = OracleResponse::InvariantCertificate {
            domain: IntDomain::U32,
            interval: ValueInterval::range(0, 128),
            claim_lo: 0,
            claim_hi: 200,
        };
        assert_eq!(
            verify_oracle_response(&sub_obl, &sub_cert, |_| ConcreteEvalOutcome::Inconclusive),
            RefinementVerdict::Safe
        );
    }

    #[test]
    fn invalid_or_forged_invariant_certificate_fails_closed_to_unknown() {
        let obl = OracleObligation::range("u8_subrange", IntDomain::U8, 0, 100);

        let forged_cases = [
            // Domain mismatch (claims I32 for U8 obligation)
            OracleResponse::InvariantCertificate {
                domain: IntDomain::I32,
                interval: ValueInterval::range(0, 50),
                claim_lo: 0,
                claim_hi: 50,
            },
            // Interval overflows U8 domain
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(0, 300),
                claim_lo: 0,
                claim_hi: 300,
            },
            // Interval exceeds required sub-interval [0, 100] even though it fits U8
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(0, 150),
                claim_lo: 0,
                claim_hi: 150,
            },
            // Claim lies about interval (interval [0, 200] not contained in claim [0, 50])
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(0, 200),
                claim_lo: 0,
                claim_hi: 50,
            },
            // Unbounded (top) interval with finite claim
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::top(),
                claim_lo: 0,
                claim_hi: 50,
            },
            // Half-open interval
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval {
                    lo: Some(0),
                    hi: None,
                },
                claim_lo: 0,
                claim_hi: 50,
            },
            // Empty interval (lo > hi)
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(50, 10),
                claim_lo: 0,
                claim_hi: 100,
            },
            // Empty claim (claim_lo > claim_hi)
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(0, 10),
                claim_lo: 20,
                claim_hi: 10,
            },
            // Completely out-of-domain interval (must still fail closed to Unknown, never Unsafe)
            OracleResponse::InvariantCertificate {
                domain: IntDomain::U8,
                interval: ValueInterval::range(300, 400),
                claim_lo: 300,
                claim_hi: 400,
            },
        ];

        for resp in forged_cases {
            assert_eq!(
                verify_oracle_response(&obl, &resp, |_| ConcreteEvalOutcome::ViolationConfirmed),
                RefinementVerdict::Unknown,
                "forged certificate must fail closed to Unknown: {resp:?}"
            );
        }
    }

    #[test]
    fn refine_unknown_with_oracle_never_weakens_prior_unsafe_or_safe() {
        let obl = OracleObligation::of_domain("i16_val", IntDomain::I16);
        let valid_cert = OracleResponse::InvariantCertificate {
            domain: IntDomain::I16,
            interval: ValueInterval::range(0, 10),
            claim_lo: 0,
            claim_hi: 10,
        };
        let valid_cex = OracleResponse::Counterexample {
            inputs: vec![("x".to_owned(), 100_000)],
        };

        // Prior Unsafe cannot be weakened to Safe by a certificate
        assert_eq!(
            refine_unknown_with_oracle(RefinementVerdict::Unsafe, &obl, &valid_cert, |_| {
                ConcreteEvalOutcome::NoViolation
            }),
            RefinementVerdict::Unsafe
        );

        // Prior Safe is preserved without calling the oracle
        assert_eq!(
            refine_unknown_with_oracle(RefinementVerdict::Safe, &obl, &valid_cex, |_| {
                panic!("prior Safe must not invoke concrete evaluator")
            }),
            RefinementVerdict::Safe
        );

        // Prior Unknown can be discharged to Safe or Unsafe when verified
        assert_eq!(
            refine_unknown_with_oracle(RefinementVerdict::Unknown, &obl, &valid_cert, |_| {
                ConcreteEvalOutcome::Inconclusive
            }),
            RefinementVerdict::Safe
        );
        assert_eq!(
            refine_unknown_with_oracle(RefinementVerdict::Unknown, &obl, &valid_cex, |inputs| {
                eval_var_x(&obl, inputs)
            }),
            RefinementVerdict::Unsafe
        );
    }

    #[test]
    fn empty_obligation_interval_fails_closed() {
        let empty_obl = OracleObligation::range("vacuous", IntDomain::I32, 10, 5);
        assert_eq!(
            empty_obl.check_concrete_value(7),
            ConcreteEvalOutcome::Inconclusive
        );
        let cert = OracleResponse::InvariantCertificate {
            domain: IntDomain::I32,
            interval: ValueInterval::range(6, 6),
            claim_lo: 6,
            claim_hi: 6,
        };
        assert_eq!(
            verify_oracle_response(&empty_obl, &cert, |_| ConcreteEvalOutcome::Inconclusive),
            RefinementVerdict::Unknown
        );
    }
}
