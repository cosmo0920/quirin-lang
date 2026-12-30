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

//! The checker-plugin firewall (card **W45-USER-CONTRACT-PLUGINS**; contract
//! specification §C11.1).
//!
//! A user may attach an out-of-process checker to a declared contract. It is
//! an ordinary process provider: the same package verification, protocol-v1
//! framing, evidence-v2 envelope, deadline, output bound, execution profile
//! and quotas as every other provider, dispatched through
//! [`VerifierRegistry`]. It is never run in-process. What this module adds is
//! the classification of its answer into the four-value verdict:
//!
//! | The plugin | Its verdict |
//! |---|---|
//! | proposed `Safe`, and the registry issued a [`CoreCertificate`] (a trusted-core [`WitnessChecker`] replayed the witness against the core's own obligation inventory) | `Safe` |
//! | proposed `Safe` with no evidence (`QP008`), or with evidence for which no core checker exists (`QP016`) | `Pending` (`plugin-claim-uncertified`) |
//! | proposed `Unsafe`, and a trusted-core [`CounterexampleChecker`] validated its witness for a non-empty set of the core's obligations | `Unsafe` (provisional) |
//! | proposed `Unsafe` with no witness, or with no counterexample checker for the capability (`QP010`) | `Pending` (`plugin-claim-uncertified`) |
//! | proposed `Unknown` | `Unknown` |
//! | a request or task gate (`QP001`–`QP005`), a spawn failure, crash, timeout, quota or output-limit breach or protocol error (`QP006`), an invalid envelope (`QP007`), or evidence that does not bind or that the checker refutes (`QP009`) | `Unknown` |
//!
//! `Pending` is the answer only where the claim was never *checked* — there
//! was nothing checkable, or nothing to check it with — so a person can
//! resolve it by supplying a certificate or witness the audit checks. A claim
//! that was checked and failed, or that does not bind to the request, is not
//! resolved by a person's act and stays `Unknown`. Neither is ever `Safe`.
//!
//! The certificate is unforgeable by construction: [`CoreCertificate`] has no
//! public constructor, and the registry issues one only from the witness
//! replay. No production counterexample checker exists, so no plugin `Unsafe`
//! is validated today; every one is `Pending`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::plugin::{PluginId, ProposedEvidence, Reproducibility};
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::sha256_hex;
use qcore_schemas::verdict::{PendingReason, ReasonedVerdict};

use super::{
    CoreCertificate, EvidenceRejection, ObligationProperty, ObligationSubject,
    PLUGIN_EVIDENCE_VERSION_V2, PluginDiagnostic, PluginManifest, ProposedEvidenceV2,
    ProposedVerdict, SemanticWitness, VerificationRequestV2, VerificationTask, VerifierCapability,
    VerifierRegistry, WitnessChecker,
};

/// The trusted-core counterpart of [`WitnessChecker`] for a violation claim.
///
/// Like every witness checker, implementations belong to trusted-core crates;
/// no provider-reachable code influences one. It replays a counterexample
/// witness against the core's own task and returns the obligations the
/// witness shows violated. An empty set, or an obligation outside the core's
/// inventory, is a refusal.
pub trait CounterexampleChecker {
    /// The capability this checker validates counterexamples for.
    fn capability(&self) -> VerifierCapability;

    /// Replays `witness` and returns the violated obligation identifiers.
    ///
    /// # Errors
    ///
    /// A witness that does not show a violation is refused with a reason.
    fn check(
        &self,
        task: &VerificationTask,
        witness: &SemanticWitness,
    ) -> Result<BTreeSet<String>, String>;
}

/// A checker plugin's answer, classified by the firewall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginClaim {
    /// `Safe`, with the certificate the registry issued.
    CertifiedSafe(Box<CoreCertificate>),
    /// `Unsafe`, with the obligations a trusted counterexample checker showed
    /// violated.
    ValidatedUnsafe { violated: BTreeSet<String> },
    /// `Safe` proposed with nothing the audit could check.
    UncertifiedSafe { code: String, reason: String },
    /// `Unsafe` proposed with nothing the audit could validate.
    UnvalidatedUnsafe { code: String, reason: String },
    /// The plugin answered `Unknown`.
    Undecided { diagnostics: Vec<PluginDiagnostic> },
    /// A gate, transport, envelope or evidence failure.
    Failure { code: String, reason: String },
}

impl PluginClaim {
    /// The claim's contribution to a chain, with its reason.
    #[must_use]
    pub fn verdict(&self, plugin: &str) -> ReasonedVerdict {
        match self {
            Self::CertifiedSafe(_) => ReasonedVerdict::safe(),
            Self::ValidatedUnsafe { violated } => ReasonedVerdict::violation(
                "plugin-counterexample",
                format!(
                    "`{plugin}` supplied a counterexample the audit validated for {} obligation(s)",
                    violated.len()
                ),
            ),
            Self::UncertifiedSafe { code, reason } => ReasonedVerdict::pending(
                PendingReason::PluginClaimUncertified,
                format!(
                    "plugin claim uncertified: `{plugin}` proposed Safe without a certificate \
                     the audit checks independently ({code}: {reason})"
                ),
            ),
            Self::UnvalidatedUnsafe { code, reason } => ReasonedVerdict::pending(
                PendingReason::PluginClaimUncertified,
                format!(
                    "plugin claim uncertified: `{plugin}` proposed Unsafe without a witness \
                     the audit validates ({code}: {reason})"
                ),
            ),
            Self::Undecided { diagnostics } => ReasonedVerdict::unknown(
                ReasonCategory::IncompleteObligationCoverage,
                format!(
                    "`{plugin}` answered Unknown{}",
                    diagnostics
                        .iter()
                        .map(|diagnostic| format!("; {}: {}", diagnostic.code, diagnostic.message))
                        .collect::<String>()
                ),
            )
            .expect("an analyser category that is not human-resolvable"),
            Self::Failure { code, reason } => ReasonedVerdict::unknown(
                ReasonCategory::ProviderFailure,
                format!("selected provider `{plugin}` failed ({code}: {reason})"),
            )
            .expect("an analyser category that is not human-resolvable"),
        }
    }

    /// The diagnostic code of a refusal, if the claim is one.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            Self::UncertifiedSafe { code, .. }
            | Self::UnvalidatedUnsafe { code, .. }
            | Self::Failure { code, .. } => Some(code),
            _ => None,
        }
    }
}

/// A checker plugin's answer as it gave it, beside the firewall's
/// classification (card W48-PLUGIN-VERDICT-PRESERVATION).
///
/// The classification decides the verdict; this keeps what it does not
/// carry, so a composed row can still say what each plugin itself answered.
/// Nothing here is evidence: [`Self::claim`] is the only part that reaches a
/// verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAnswer {
    /// The verdict the plugin proposed, or `None` when no response was read
    /// (a request or task gate, a spawn, transport or protocol failure).
    pub proposed: Option<ProposedVerdict>,
    /// The plugin's own diagnostics, in its order.
    pub diagnostics: Vec<PluginDiagnostic>,
    /// The firewall's classification.
    pub claim: PluginClaim,
    /// Monotonic Linux-kernel-style taint mask reported by the plugin.
    pub taint: qcore_schemas::taint::TaintMask,
}

/// The first diagnostic of a host refusal, as a failure.
fn refusal(outcome: &super::VerificationOutcome) -> PluginClaim {
    let (code, reason) = outcome
        .diagnostics
        .first()
        .map(|diagnostic| (diagnostic.code.clone(), diagnostic.message.clone()))
        .unwrap_or_else(|| ("QP006".into(), "the host refused the request".into()));
    PluginClaim::Failure { code, reason }
}

impl VerifierRegistry {
    /// Dispatch a checker plugin's evidence-v2 request and classify its
    /// answer (see the module table). `checker` is the trusted-core witness
    /// checker for `request.capability`, `counterexample` its violation
    /// counterpart; `None` means the audit has none, which leaves a `Safe` or
    /// an `Unsafe` proposal uncertified.
    #[must_use]
    pub fn verify_plugin_claim(
        &self,
        request: &VerificationRequestV2,
        task: &VerificationTask,
        checker: Option<&dyn WitnessChecker>,
        counterexample: Option<&dyn CounterexampleChecker>,
    ) -> PluginClaim {
        self.verify_plugin_answer(request, task, checker, counterexample)
            .claim
    }

    /// [`Self::verify_plugin_claim`], keeping beside the classification what
    /// the plugin itself answered (card W48-PLUGIN-VERDICT-PRESERVATION): its
    /// proposed verdict and its own diagnostics, which the classified claim
    /// alone does not carry for a `Safe`, an `Unsafe` or a refuted answer.
    #[must_use]
    pub fn verify_plugin_answer(
        &self,
        request: &VerificationRequestV2,
        task: &VerificationTask,
        checker: Option<&dyn WitnessChecker>,
        counterexample: Option<&dyn CounterexampleChecker>,
    ) -> PluginAnswer {
        let (manifest, response) = match self.dispatch_v2(request, task) {
            Ok(dispatched) => dispatched,
            Err(outcome) => {
                return PluginAnswer {
                    proposed: None,
                    diagnostics: Vec::new(),
                    claim: refusal(&outcome),
                    taint: qcore_schemas::taint::TaintMask::empty(),
                };
            }
        };
        let proposed = response.verdict;
        let diagnostics = response.diagnostics.clone();
        let taint = response.taint.clone();
        let claim = self.classify_v2(manifest, request, task, checker, counterexample, response);
        PluginAnswer {
            proposed: Some(proposed),
            diagnostics,
            claim,
            taint,
        }
    }

    /// Classify one dispatched response (the module table).
    fn classify_v2(
        &self,
        manifest: &PluginManifest,
        request: &VerificationRequestV2,
        task: &VerificationTask,
        checker: Option<&dyn WitnessChecker>,
        counterexample: Option<&dyn CounterexampleChecker>,
        response: super::VerificationResponseV2,
    ) -> PluginClaim {
        let proposed = response.verdict;
        let evidence = response.evidence.clone();
        let outcome = self.check_response_v2(manifest, request, task, checker, None, response);
        match (proposed, outcome.verdict) {
            (ProposedVerdict::Safe, ProposedVerdict::Safe) => match outcome.certificate {
                Some(certificate) => PluginClaim::CertifiedSafe(Box::new(certificate)),
                None => refusal(&outcome),
            },
            (ProposedVerdict::Safe, _) => match outcome.diagnostics.first() {
                Some(first)
                    if matches!(first.code.as_str(), "QP008" | "QP016")
                        && !task.coverage_for(request.capability).is_empty() =>
                {
                    PluginClaim::UncertifiedSafe {
                        code: first.code.clone(),
                        reason: first.message.clone(),
                    }
                }
                _ => refusal(&outcome),
            },
            (ProposedVerdict::Unsafe, _)
                if outcome
                    .diagnostics
                    .first()
                    .is_some_and(|first| first.code == "QP010") =>
            {
                self.classify_unsafe(manifest, request, task, evidence.as_ref(), counterexample)
            }
            (ProposedVerdict::Unknown, ProposedVerdict::Unknown)
                if outcome
                    .diagnostics
                    .first()
                    .is_none_or(|first| !first.code.starts_with("QP")) =>
            {
                PluginClaim::Undecided {
                    diagnostics: outcome.diagnostics,
                }
            }
            _ => refusal(&outcome),
        }
    }

    /// An `Unsafe` proposal that passed the response envelope: validated by a
    /// trusted counterexample checker, uncertified without a witness or a
    /// checker, and a failure when the witness does not bind or is refuted.
    fn classify_unsafe(
        &self,
        manifest: &PluginManifest,
        request: &VerificationRequestV2,
        task: &VerificationTask,
        evidence: Option<&ProposedEvidenceV2>,
        counterexample: Option<&dyn CounterexampleChecker>,
    ) -> PluginClaim {
        let Some(evidence) = evidence else {
            return PluginClaim::UnvalidatedUnsafe {
                code: "QP010".into(),
                reason: "unverified provider allegation: the Unsafe proposal carries no witness"
                    .into(),
            };
        };
        if let Err(EvidenceRejection { code, reason }) = check_envelope(manifest, request, evidence)
        {
            return PluginClaim::Failure {
                code: code.into(),
                reason,
            };
        }
        let Some(checker) =
            counterexample.filter(|checker| checker.capability() == request.capability)
        else {
            return PluginClaim::UnvalidatedUnsafe {
                code: "QP010".into(),
                reason: "unverified provider allegation: evidence v2 has no counterexample \
                         checker"
                    .into(),
            };
        };
        let required = task.coverage_for(request.capability);
        match checker.check(task, &evidence.witness) {
            Ok(violated) if !violated.is_empty() && violated.is_subset(&required) => {
                PluginClaim::ValidatedUnsafe { violated }
            }
            Ok(_) => PluginClaim::Failure {
                code: "QP009".into(),
                reason: "the counterexample names no obligation of the core's inventory".into(),
            },
            Err(reason) => PluginClaim::Failure {
                code: "QP009".into(),
                reason,
            },
        }
    }
}

/// The evidence envelope every v2 proposal must bind to its request: the same
/// identity checks the certificate path applies before any replay.
fn check_envelope(
    manifest: &PluginManifest,
    request: &VerificationRequestV2,
    evidence: &ProposedEvidenceV2,
) -> Result<(), EvidenceRejection> {
    let reject = |reason: &str| EvidenceRejection {
        code: "QP009",
        reason: reason.to_owned(),
    };
    if evidence.evidence_version != request.evidence_version
        || evidence.evidence_version < PLUGIN_EVIDENCE_VERSION_V2
    {
        return Err(reject(
            "the evidence version does not match the negotiated request",
        ));
    }
    if evidence.unit != request.unit
        || evidence.capability != request.capability
        || evidence.assumptions_used != request.assumptions
        || evidence.reproducibility.provider_version != manifest.package_version
        || evidence.reproducibility.package_digest != manifest.package_digest
        || !evidence.reproducibility.deterministic
    {
        return Err(reject(
            "the core counterexample checker rejected the evidence envelope",
        ));
    }
    if evidence.witness.task_digest() != request.task_digest {
        return Err(reject(
            "the witness is bound to a different verification task",
        ));
    }
    Ok(())
}

/// Trusted-core certificate checker for an external `quirin-audit` subcommand
/// claim (`W45-SUBCOMMAND-CERTIFICATE-ROUTE`).
///
/// Implementations live in trusted-core crates only. A checker replays the
/// certificate artifact bytes against the core-derived `VerificationTask`, the
/// executed plugin's SHA-256 and the exact request digest, returning the set of
/// discharged obligation identifiers on success.
pub trait SubcommandCertificateChecker {
    /// Only a checker that independently evaluates the claimed property
    /// may opt in. Record validators check binding and coverage only.
    fn independently_replays(&self) -> bool {
        false
    }

    /// Versioned schema string of the certificate artifact this checker replays.
    fn schema(&self) -> &'static str;

    /// Replay `certificate_bytes` and return the discharged obligation IDs.
    ///
    /// # Errors
    ///
    /// Any unbound, malformed, or refuted certificate returns an error reason.
    fn verify(
        &self,
        task: &VerificationTask,
        plugin_sha256: &str,
        request_sha256: &str,
        certificate_sha256: &str,
        certificate_bytes: &[u8],
    ) -> Result<BTreeSet<String>, String>;
}

/// Certify a subcommand plugin's `Safe` claim through a trusted-core
/// [`SubcommandCertificateChecker`], issuing an unforgeable [`CoreCertificate`]
/// only when the digest binds, replay succeeds, and every obligation of `task`
/// is discharged.
///
/// Fail-closed: any empty obligation set, digest mismatch, replay refusal, or
/// incomplete obligation coverage returns `PluginClaim::Failure` (`QP009` ->
/// `Unknown`), never `Safe` and never `Pending`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn certify_subcommand_claim(
    plugin_id: &PluginId,
    capability: VerifierCapability,
    task: &VerificationTask,
    plugin_sha256: &str,
    request_sha256: &str,
    certificate_sha256: &str,
    certificate_bytes: &[u8],
    checker: &dyn SubcommandCertificateChecker,
) -> PluginClaim {
    let fail = |reason: String| PluginClaim::Failure {
        code: "QP009".into(),
        reason,
    };
    if task.obligations.is_empty() {
        return fail("subcommand verification task carries no obligations".into());
    }
    if sha256_hex(certificate_bytes) != certificate_sha256 {
        return fail("certificate artifact bytes do not match the declared SHA-256".into());
    }
    let discharged = match checker.verify(
        task,
        plugin_sha256,
        request_sha256,
        certificate_sha256,
        certificate_bytes,
    ) {
        Ok(discharged) => discharged,
        Err(reason) => return fail(reason),
    };
    let expected: BTreeSet<String> = task
        .obligations
        .iter()
        .map(|obligation| obligation.obligation_id.clone())
        .collect();
    if discharged != expected {
        return fail(format!(
            "certificate discharged {} obligation(s), expected exact cover of {}",
            discharged.len(),
            expected.len()
        ));
    }
    if !checker.independently_replays() {
        return PluginClaim::UncertifiedSafe {
            code: "QP016".into(),
            reason: "the bound subcommand claim needs independent semantic review".into(),
        };
    }
    let obligation_bounds: BTreeMap<_, _> = task
        .obligations
        .iter()
        .map(|obligation| (obligation.obligation_id.clone(), obligation.bounds.clone()))
        .collect();
    PluginClaim::CertifiedSafe(Box::new(CoreCertificate {
        plugin_id: plugin_id.clone(),
        capability,
        unit: task.unit.clone(),
        evidence: ProposedEvidence {
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            unit: task.unit.clone(),
            capability,
            claims: Vec::new(),
            coverage: discharged,
            assumptions_used: task.assumptions.clone(),
            reproducibility: Reproducibility {
                provider_version: checker.schema().to_owned(),
                package_digest: plugin_sha256.to_owned(),
                deterministic: true,
            },
        },
        witness: None,
        no_obligations_argument: None,
        obligation_bounds,
        task_digest: Some(request_sha256.to_owned()),
        task: Some(task.clone()),
    }))
}

/// Binding validator for user-contract checker plugins
/// (`quirin.user-contract-check.v1`).
///
/// Accepts only [`SemanticWitness::UserContractCheck`] witnesses (other
/// witness variants fall through to `QP016` / `Pending` via
/// [`WitnessChecker::accepts_witness`]), and reports the claimed coverage only when:
/// 1. `task.semantic_profile == "quirin.user-contract-check.v1"`,
/// 2. `witness.task_digest == task.task_digest()`,
/// 3. `witness.semantic_profile == task.semantic_profile`,
/// 4. `witness.module_sha256 == task.unit.source_digest` and matches a
///    core-recorded `task.contract_sources` digest,
/// 5. every obligation in `task.obligations` is `ParameterModeRespected` over
///    a named function, and
/// 6. `witness.discharged_functions` names only functions in `task.obligations`
///    (exact cover is enforced by `VerifierRegistry::check_evidence_v2`).
#[derive(Clone, Copy, Debug, Default)]
pub struct UserContractWitnessChecker;

impl UserContractWitnessChecker {
    pub const SEMANTIC_PROFILE: &'static str = "quirin.user-contract-check.v1";
}

impl WitnessChecker for UserContractWitnessChecker {
    fn capability(&self) -> VerifierCapability {
        VerifierCapability::ResourceContracts
    }

    fn accepts_witness(&self, witness: &SemanticWitness) -> bool {
        matches!(witness, SemanticWitness::UserContractCheck(_))
    }

    fn check(
        &self,
        task: &VerificationTask,
        witness: &SemanticWitness,
    ) -> Result<BTreeSet<String>, String> {
        let SemanticWitness::UserContractCheck(witness) = witness else {
            return Err("expected a user-contract check witness".into());
        };
        if task.semantic_profile != Self::SEMANTIC_PROFILE {
            return Err(format!(
                "unexpected semantic profile `{}` (expected `{}`)",
                task.semantic_profile,
                Self::SEMANTIC_PROFILE
            ));
        }
        if witness.task_digest != task.task_digest() {
            return Err("user-contract witness `task_digest` does not match the core task".into());
        }
        if witness.semantic_profile != task.semantic_profile {
            return Err(format!(
                "user-contract witness semantic profile `{}` does not match `{}`",
                witness.semantic_profile, task.semantic_profile
            ));
        }
        if witness.module_sha256 != task.unit.source_digest {
            return Err(
                "user-contract witness `module_sha256` does not match the bound module digest"
                    .into(),
            );
        }
        if !task
            .contract_sources
            .values()
            .any(|digest| digest == &witness.module_sha256)
        {
            return Err(
                "user-contract witness `module_sha256` is not in the core task's contract_sources"
                    .into(),
            );
        }
        let mut expected_by_symbol: BTreeMap<&str, &str> = BTreeMap::new();
        for obligation in &task.obligations {
            if obligation.capability != VerifierCapability::ResourceContracts
                || obligation.property != ObligationProperty::ParameterModeRespected
            {
                return Err(format!(
                    "obligation `{}` is not a ResourceContracts/ParameterModeRespected obligation",
                    obligation.obligation_id
                ));
            }
            let ObligationSubject::Function { symbol, .. } = &obligation.subject else {
                return Err(format!(
                    "obligation `{}` does not target a function subject",
                    obligation.obligation_id
                ));
            };
            expected_by_symbol.insert(symbol.as_str(), obligation.obligation_id.as_str());
        }
        if expected_by_symbol.is_empty() {
            return Err("user-contract verification task carries no function obligations".into());
        }
        let mut discharged = BTreeSet::new();
        for symbol in &witness.discharged_functions {
            let Some(obligation_id) = expected_by_symbol.get(symbol.as_str()) else {
                return Err(format!(
                    "user-contract witness names unknown function `{symbol}` not in core task"
                ));
            };
            discharged.insert((*obligation_id).to_owned());
        }
        Ok(discharged)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        ContractObservationWitness, Obligation, ObligationScope, PLUGIN_PROTOCOL_VERSION,
        PluginEntrypoint, PluginLimits, PluginTrustClass, ProviderFailure, SupportedTarget,
        TargetProfile, TaskBounds, UnitIdentity, UserContractCheckWitness,
        VERIFICATION_TASK_VERSION, VerificationRequest, VerificationResponse,
        VerificationResponseV2, VerifierProvider,
    };
    use qcore_schemas::verdict::Verdict;

    struct StaticProvider {
        manifest: PluginManifest,
        response: VerificationResponseV2,
    }

    impl VerifierProvider for StaticProvider {
        fn manifest(&self) -> &PluginManifest {
            &self.manifest
        }

        fn verify(
            &self,
            _request: &VerificationRequest,
        ) -> Result<VerificationResponse, ProviderFailure> {
            Err(ProviderFailure::Protocol("v1 unused".into()))
        }

        fn verify_v2(
            &self,
            _request: &VerificationRequestV2,
        ) -> Result<VerificationResponseV2, ProviderFailure> {
            Ok(self.response.clone())
        }
    }

    fn sample_task(module_sha: &str) -> VerificationTask {
        let tu = "quirin-provider-openssl:openssl/ssl.qv".to_owned();
        let mut task = VerificationTask {
            task_version: VERIFICATION_TASK_VERSION,
            unit: UnitIdentity {
                source_digest: module_sha.to_owned(),
                build_digest: "b".repeat(64),
                translation_unit: tu.clone(),
            },
            target: TargetProfile {
                library: "openssl".into(),
                revision: "0.1.0".into(),
                profile: "user-contract".into(),
                dialect: "qcore-resource-v1".into(),
                platform: "any".into(),
                backend: "quirin-audit".into(),
            },
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            contract_sources: BTreeMap::from([(tu.clone(), module_sha.to_owned())]),
            bounds: TaskBounds::single_path(),
            assumptions: BTreeMap::new(),
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            obligations: Vec::new(),
            derivation_incomplete: Vec::new(),
        };
        for symbol in ["SSL_CTX_new", "SSL_CTX_free"] {
            let subject = ObligationSubject::Function {
                symbol: symbol.into(),
                translation_unit: tu.clone(),
            };
            let id = task.obligation_id(
                VerifierCapability::ResourceContracts,
                ObligationProperty::ParameterModeRespected,
                &subject,
            );
            task.obligations.push(Obligation {
                obligation_id: id,
                capability: VerifierCapability::ResourceContracts,
                property: ObligationProperty::ParameterModeRespected,
                subject,
                scope: ObligationScope::Functions {
                    symbols: BTreeSet::from([symbol.into()]),
                },
                bounds: TaskBounds::single_path(),
                assumptions: BTreeMap::new(),
                evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            });
        }
        task.obligations.sort();
        task
    }

    fn run_with_witness_and_taint(
        task: &VerificationTask,
        witness: Option<SemanticWitness>,
        taint: qcore_schemas::taint::TaintMask,
    ) -> PluginAnswer {
        let plugin_id = PluginId::new("openssl.contract_check").unwrap();
        let manifest = PluginManifest {
            plugin_id: plugin_id.clone(),
            package_version: "0.1.0".into(),
            protocol_versions: BTreeSet::from([PLUGIN_PROTOCOL_VERSION]),
            evidence_versions: BTreeSet::from([PLUGIN_EVIDENCE_VERSION_V2]),
            entrypoint: PluginEntrypoint::BuiltIn,
            package_digest: format!("builtin:{plugin_id}"),
            targets: vec![SupportedTarget {
                library: "openssl".into(),
                revisions: BTreeSet::from(["0.1.0".into()]),
                profiles: BTreeSet::from(["user-contract".into()]),
                dialects: BTreeSet::from(["qcore-resource-v1".into()]),
                platforms: BTreeSet::from(["*".into()]),
                backends: BTreeSet::from(["quirin-audit".into()]),
            }],
            capabilities: BTreeSet::from([VerifierCapability::ResourceContracts]),
            required_foreign_summaries: BTreeSet::new(),
            required_observation_hooks: BTreeSet::new(),
            filesystem_inputs: BTreeSet::new(),
            network_access: false,
            limits: PluginLimits::default(),
            trust_class: PluginTrustClass::ThirdParty,
            certificate_checker: "openssl.contract_check".into(),
            lean_theorem_family: "QCore.UserContractWitnessReplay".into(),
        };
        let digest = task.task_digest();
        let request = VerificationRequestV2 {
            protocol_version: PLUGIN_PROTOCOL_VERSION,
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            request_id: "req-1".into(),
            plugin_id: plugin_id.clone(),
            capability: VerifierCapability::ResourceContracts,
            target: task.target.clone(),
            unit: task.unit.clone(),
            facts: Vec::new(),
            assumptions: task.assumptions.clone(),
            task_digest: digest.clone(),
            obligations: task.obligations.clone(),
            source_effect: None,
            counter_effect: None,
            reactor_program: None,
            teardown_source: None,
            call_use_source: None,
            cleanup_replay_source: None,
            composition_source: None,
        };
        let evidence = witness.map(|witness| ProposedEvidenceV2 {
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            unit: task.unit.clone(),
            capability: VerifierCapability::ResourceContracts,
            coverage: task
                .obligations
                .iter()
                .map(|o| o.obligation_id.clone())
                .collect(),
            assumptions_used: task.assumptions.clone(),
            reproducibility: Reproducibility {
                provider_version: manifest.package_version.clone(),
                package_digest: manifest.package_digest.clone(),
                deterministic: true,
            },
            witness,
        });
        let response = VerificationResponseV2 {
            protocol_version: PLUGIN_PROTOCOL_VERSION,
            request_id: "req-1".into(),
            plugin_id,
            verdict: ProposedVerdict::Safe,
            evidence,
            diagnostics: Vec::new(),
            taint,
        };
        let mut registry = VerifierRegistry::default();
        registry
            .register(Arc::new(StaticProvider { manifest, response }))
            .unwrap();
        registry.verify_plugin_answer(&request, task, Some(&UserContractWitnessChecker), None)
    }

    fn run_with_witness(task: &VerificationTask, witness: Option<SemanticWitness>) -> PluginClaim {
        run_with_witness_and_taint(task, witness, qcore_schemas::taint::TaintMask::empty()).claim
    }

    #[test]
    fn bound_user_claim_stays_pending_and_mismatches_are_unknown() {
        let module_sha = "a".repeat(64);
        let task = sample_task(&module_sha);
        let digest = task.task_digest();

        // 1. An exact echo of the request still supplies no semantic proof.
        let valid = SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: digest.clone(),
            module_sha256: module_sha.clone(),
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            discharged_functions: BTreeSet::from(["SSL_CTX_new".into(), "SSL_CTX_free".into()]),
        });
        let claim = run_with_witness(&task, Some(valid));
        assert_eq!(claim.code(), Some("QP016"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Pending);

        // 2. Wrong module_sha256 -> Failure (QP009) -> Unknown.
        let bad_sha = SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: digest.clone(),
            module_sha256: "f".repeat(64),
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            discharged_functions: BTreeSet::from(["SSL_CTX_new".into(), "SSL_CTX_free".into()]),
        });
        let claim = run_with_witness(&task, Some(bad_sha));
        assert_eq!(claim.code(), Some("QP009"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Unknown);

        // 3. Incomplete discharged_functions -> Failure (QP009) -> Unknown.
        let incomplete = SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: digest.clone(),
            module_sha256: module_sha.clone(),
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            discharged_functions: BTreeSet::from(["SSL_CTX_new".into()]),
        });
        let claim = run_with_witness(&task, Some(incomplete));
        assert_eq!(claim.code(), Some("QP009"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Unknown);

        // 4. Extra unknown function -> Failure (QP009) -> Unknown.
        let extra = SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: digest.clone(),
            module_sha256: module_sha,
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            discharged_functions: BTreeSet::from([
                "SSL_CTX_new".into(),
                "SSL_CTX_free".into(),
                "SSL_unknown".into(),
            ]),
        });
        let claim = run_with_witness(&task, Some(extra));
        assert_eq!(claim.code(), Some("QP009"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Unknown);

        // 5. Unrecognized witness variant (ContractObservation) -> UncertifiedSafe (QP016) -> Pending.
        let other = SemanticWitness::ContractObservation(ContractObservationWitness {
            task_digest: digest,
            runs: Vec::new(),
        });
        let claim = run_with_witness(&task, Some(other));
        assert_eq!(claim.code(), Some("QP016"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Pending);

        // 6. Missing evidence -> UncertifiedSafe (QP008) -> Pending.
        let claim = run_with_witness(&task, None);
        assert_eq!(claim.code(), Some("QP008"));
        assert_eq!(claim.verdict("openssl").verdict(), Verdict::Pending);
    }

    #[test]
    fn tainted_plugin_extension_response_stays_pending_and_propagates_taint() {
        use qcore_schemas::taint::{TaintFlag, TaintMask};

        let module_sha = "b".repeat(64);
        let task = sample_task(&module_sha);
        let digest = task.task_digest();
        let witness = SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: digest,
            module_sha256: module_sha,
            semantic_profile: UserContractWitnessChecker::SEMANTIC_PROFILE.into(),
            discharged_functions: BTreeSet::from(["SSL_CTX_new".into(), "SSL_CTX_free".into()]),
        });
        let expected_taint = TaintMask::singleton(TaintFlag::PluginExtensionNoLeanProof);
        let answer = run_with_witness_and_taint(&task, Some(witness), expected_taint.clone());
        assert_eq!(answer.claim.code(), Some("QP016"));
        assert_eq!(answer.claim.verdict("custom").verdict(), Verdict::Pending);
        assert_eq!(answer.taint, expected_taint);
    }
}
