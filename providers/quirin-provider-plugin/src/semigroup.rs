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

//! Semigroup composition for provider auditing results (spec §L21.2).
//!
//! Every provider crate depends on `quirin-provider-plugin` and publishes its
//! per-provider audit outcomes as [`ProviderAuditResult`]. Composing multiple
//! providers' results uses [`AuditSemigroup::combine`]:
//!
//! * **Verdict**: the §L21.2 four-value join semilattice
//!   `Safe < Pending < Unknown < Unsafe` (`Verdict::join`).
//! * **Diagnostics**: associative list concatenation preserving order.
//! * **Assumptions & contributing providers**: associative, commutative,
//!   idempotent set union (`BTreeSet`).
//!
//! Because this is a semigroup (not a monoid with a `Safe` empty element),
//! composing an empty set of providers returns `None` from [`compose_all`] and
//! fails closed to `Verdict::Unknown` via [`compose_or_unknown`].

use std::collections::BTreeSet;

use qcore_schemas::plugin::{PluginDiagnostic, ProposedVerdict, VerificationResponseV2};
pub use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};

/// Associative composition of provider audit results (`a.combine(b)`).
///
/// Implementations must satisfy associativity:
/// `a.combine(b).combine(c) == a.combine(b.combine(c))`.
pub trait AuditSemigroup: Sized {
    /// Combine two audit results into one fail-closed composite result.
    #[must_use]
    fn combine(self, other: Self) -> Self;
}

impl AuditSemigroup for Verdict {
    fn combine(self, other: Self) -> Self {
        self.join(other)
    }
}

/// One provider's (or composed providers') audit result under the §L21.2
/// four-value verdict lattice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAuditResult {
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<PluginDiagnostic>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub assumptions: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub providers: BTreeSet<String>,
}

impl ProviderAuditResult {
    /// Construct a single-provider audit result with `verdict`.
    #[must_use]
    pub fn new(provider: impl Into<String>, verdict: Verdict) -> Self {
        let mut providers = BTreeSet::new();
        providers.insert(provider.into());
        Self {
            verdict,
            diagnostics: Vec::new(),
            assumptions: BTreeSet::new(),
            providers,
        }
    }

    /// Construct a certified `Safe` result for `provider`.
    #[must_use]
    pub fn safe(provider: impl Into<String>) -> Self {
        Self::new(provider, Verdict::Safe)
    }

    /// Construct a `Pending` result carrying one diagnostic.
    #[must_use]
    pub fn pending(provider: impl Into<String>, diagnostic: PluginDiagnostic) -> Self {
        let mut result = Self::new(provider, Verdict::Pending);
        result.diagnostics.push(diagnostic);
        result
    }

    /// Construct an `Unknown` result carrying one diagnostic.
    #[must_use]
    pub fn unknown(provider: impl Into<String>, diagnostic: PluginDiagnostic) -> Self {
        let mut result = Self::new(provider, Verdict::Unknown);
        result.diagnostics.push(diagnostic);
        result
    }

    /// Construct a validated `Unsafe` result carrying one diagnostic.
    #[must_use]
    pub fn unsafe_finding(provider: impl Into<String>, diagnostic: PluginDiagnostic) -> Self {
        let mut result = Self::new(provider, Verdict::Unsafe);
        result.diagnostics.push(diagnostic);
        result
    }

    /// Attach an explicit run assumption to this result.
    #[must_use]
    pub fn with_assumption(mut self, assumption: impl Into<String>) -> Self {
        self.assumptions.insert(assumption.into());
        self
    }

    /// Attach diagnostics to this result.
    #[must_use]
    pub fn with_diagnostics(
        mut self,
        diagnostics: impl IntoIterator<Item = PluginDiagnostic>,
    ) -> Self {
        self.diagnostics.extend(diagnostics);
        self
    }

    /// Lift a plugin's [`ProposedVerdict`] through the fail-closed firewall:
    /// `Safe` and `Unsafe` stand only when `certified` is `true`, otherwise
    /// they classify as `Pending`; `Unknown` always stays `Unknown`.
    #[must_use]
    pub fn from_proposed(
        provider: impl Into<String>,
        proposed: ProposedVerdict,
        certified: bool,
        diagnostics: Vec<PluginDiagnostic>,
        assumptions: impl IntoIterator<Item = String>,
    ) -> Self {
        let verdict = match proposed {
            ProposedVerdict::Safe if certified => Verdict::Safe,
            ProposedVerdict::Unsafe if certified => Verdict::Unsafe,
            ProposedVerdict::Safe | ProposedVerdict::Unsafe => Verdict::Pending,
            ProposedVerdict::Unknown => Verdict::Unknown,
        };
        let mut result = Self::new(provider, verdict);
        result.diagnostics = diagnostics;
        result.assumptions.extend(assumptions);
        result
    }

    /// Lift a checker plugin's [`VerificationResponseV2`] into a composable
    /// [`ProviderAuditResult`].
    #[must_use]
    pub fn from_response(
        provider: impl Into<String>,
        response: &VerificationResponseV2,
        certified: bool,
    ) -> Self {
        Self::from_proposed(
            provider,
            response.verdict,
            certified,
            response.diagnostics.clone(),
            std::iter::empty(),
        )
    }
}

impl AuditSemigroup for ProviderAuditResult {
    fn combine(mut self, other: Self) -> Self {
        self.verdict = self.verdict.join(other.verdict);
        self.diagnostics.extend(other.diagnostics);
        self.assumptions.extend(other.assumptions);
        self.providers.extend(other.providers);
        self
    }
}

/// Semigroup reduction over a sequence of results; returns `None` when empty
/// (never fabricating `Safe`).
#[must_use]
pub fn compose_all<S: AuditSemigroup>(items: impl IntoIterator<Item = S>) -> Option<S> {
    items.into_iter().reduce(AuditSemigroup::combine)
}

/// Fail-closed composition of provider audit results: returns `Verdict::Unknown`
/// with `missing_reason` if no provider contributed a result.
#[must_use]
pub fn compose_or_unknown(
    items: impl IntoIterator<Item = ProviderAuditResult>,
    missing_reason: impl Into<String>,
) -> ProviderAuditResult {
    compose_all(items).unwrap_or_else(|| ProviderAuditResult {
        verdict: Verdict::Unknown,
        diagnostics: vec![PluginDiagnostic {
            code: "QP000".into(),
            message: missing_reason.into(),
            fact_id: None,
        }],
        assumptions: BTreeSet::new(),
        providers: BTreeSet::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diag(code: &str, msg: &str) -> PluginDiagnostic {
        PluginDiagnostic {
            code: code.into(),
            message: msg.into(),
            fact_id: None,
        }
    }

    #[test]
    fn verdict_and_audit_result_satisfy_semigroup_associativity() {
        for &a in &Verdict::ALL {
            for &b in &Verdict::ALL {
                for &c in &Verdict::ALL {
                    assert_eq!(a.combine(b).combine(c), a.combine(b.combine(c)));

                    let ra = ProviderAuditResult::new("p1", a)
                        .with_assumption("a1")
                        .with_diagnostics([diag("D1", "m1")]);
                    let rb = ProviderAuditResult::new("p2", b)
                        .with_assumption("a2")
                        .with_diagnostics([diag("D2", "m2")]);
                    let rc = ProviderAuditResult::new("p3", c)
                        .with_assumption("a3")
                        .with_diagnostics([diag("D3", "m3")]);

                    let lhs = ra.clone().combine(rb.clone()).combine(rc.clone());
                    let rhs = ra.combine(rb.combine(rc));
                    assert_eq!(lhs, rhs);
                }
            }
        }
    }

    #[test]
    fn compose_is_fail_closed_and_firewall_respects_certification() {
        let empty = compose_or_unknown(Vec::new(), "no provider answered");
        assert_eq!(empty.verdict, Verdict::Unknown);
        assert!(empty.providers.is_empty());

        let uncertified_safe = ProviderAuditResult::from_proposed(
            "quirin-provider-cmetrics",
            ProposedVerdict::Safe,
            false,
            vec![],
            ["cmetrics-assumption".into()],
        );
        assert_eq!(uncertified_safe.verdict, Verdict::Pending);

        let certified_safe = ProviderAuditResult::safe("quirin-provider-libc");
        let combined = compose_all([certified_safe, uncertified_safe]).unwrap();
        assert_eq!(combined.verdict, Verdict::Pending);
        assert_eq!(
            combined.providers,
            BTreeSet::from([
                "quirin-provider-cmetrics".to_owned(),
                "quirin-provider-libc".to_owned(),
            ])
        );
        assert!(combined.assumptions.contains("cmetrics-assumption"));
    }
}
