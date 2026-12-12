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

//! The runtime a checker plugin is written against.
//!
//! A checker is an ordinary provider executable: it embeds its manifest
//! template in its own bytes (so the host binds the installed manifest to it
//! without running it), reads one protocol-v1 frame carrying an evidence-v2
//! request from standard input, and writes one response frame. This module is
//! the shared provider transport ([`quirin_plugin_runtime`]) with a
//! checker's proposal function plugged in:
//!
//! ```ignore
//! fn main() {
//!     let template = concat!(
//!         "<<<qcore.provider-template.v1:begin>>>\n",
//!         include_str!("../checker-template.json"),
//!         "<<<qcore.provider-template.v1:end>>>"
//!     );
//!     if let Err(error) = quirin_provider_plugin::checker::run(template, propose) {
//!         eprintln!("checker: {error}");
//!         std::process::exit(2);
//!     }
//! }
//! ```
//!
//! What a checker proposes is a **claim**, not a verdict. The audit's firewall
//! counts a `Safe` only with a certificate its own trusted checker replays,
//! and an `Unsafe` only with a witness its own trusted checker validates;
//! anything else a checker says is `Pending` (a claim) or `Unknown` (a
//! failure). There is no way to write a checker that the audit trusts.

use std::collections::BTreeSet;

use qcore_schemas::plugin::{
    PluginDiagnostic, PluginManifest, ProposedEvidenceV2, ProposedVerdict, Reproducibility,
    VerificationRequestV2, VerificationResponseV2,
};
use qcore_schemas::witness::{
    SemanticWitness, USER_CONTRACT_BODY_PROFILE, UserContractBodyWitness, UserContractCheckWitness,
    UserContractMode,
};

/// The semantic profile checked by the trusted-core `UserContractWitnessChecker`.
pub const USER_CONTRACT_SEMANTIC_PROFILE: &str = "quirin.user-contract-check.v1";

/// A checker's proposal: the response to one request, or `None` for the
/// transport's own `Unknown` ("no semantic witness for this capability").
pub type Propose = fn(&VerificationRequestV2, &PluginManifest) -> Option<VerificationResponseV2>;

/// Serve one request with `propose`.
///
/// # Errors
///
/// A damaged template, an installed manifest that differs from it, or a
/// malformed request frame.
pub fn run(template: &str, propose: Propose) -> Result<(), String> {
    quirin_plugin_runtime::run_with_v2(template, Some(propose))
}

/// A response to `request` from `manifest`'s plugin, with one diagnostic
/// under the plugin's own code space.
#[must_use]
pub fn respond(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
    verdict: ProposedVerdict,
    note: &str,
    evidence: Option<ProposedEvidenceV2>,
) -> VerificationResponseV2 {
    VerificationResponseV2 {
        protocol_version: request.protocol_version,
        request_id: request.request_id.clone(),
        plugin_id: manifest.plugin_id.clone(),
        verdict,
        diagnostics: vec![PluginDiagnostic {
            code: format!("{}.note", manifest.plugin_id),
            message: note.to_owned(),
            fact_id: None,
        }],
        evidence,
        taint: qcore_schemas::taint::TaintMask::empty(),
    }
}

/// The function symbols a request's obligations name, in order.
#[must_use]
pub fn requested_functions(request: &VerificationRequestV2) -> Vec<&str> {
    request
        .obligations
        .iter()
        .filter_map(|obligation| match &obligation.subject {
            qcore_schemas::obligation::ObligationSubject::Function { symbol, .. } => {
                Some(symbol.as_str())
            }
            _ => None,
        })
        .collect()
}

/// Build bound evidence-v2 [`ProposedEvidenceV2`] carrying a
/// [`SemanticWitness::UserContractCheck`] witness when `discharged_functions`
/// is a non-empty exact cover of [`requested_functions(request)`].
///
/// Returns `None` if the request has no function obligations, if any requested
/// function was not discharged, or if `discharged_functions` names a symbol
/// outside the request. Checkers (OpenSSL, libcurl, onigmo, or custom user
/// crates) can supply this binding with [`respond`] or
/// [`respond_with_user_contract_witness`]. It records a claim only. The
/// host cannot certify C semantics from a list of discharged functions.
#[must_use]
pub fn user_contract_evidence(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
    discharged_functions: &BTreeSet<String>,
) -> Option<ProposedEvidenceV2> {
    let expected: BTreeSet<String> = requested_functions(request)
        .into_iter()
        .map(str::to_owned)
        .collect();
    if expected.is_empty()
        || expected.len() != request.obligations.len()
        || *discharged_functions != expected
    {
        return None;
    }
    Some(ProposedEvidenceV2 {
        evidence_version: request.evidence_version,
        unit: request.unit.clone(),
        capability: request.capability,
        coverage: request
            .obligations
            .iter()
            .map(|obligation| obligation.obligation_id.clone())
            .collect(),
        assumptions_used: request.assumptions.clone(),
        reproducibility: Reproducibility {
            provider_version: manifest.package_version.clone(),
            package_digest: manifest.package_digest.clone(),
            deterministic: true,
        },
        witness: SemanticWitness::UserContractCheck(UserContractCheckWitness {
            task_digest: request.task_digest.clone(),
            module_sha256: request.unit.source_digest.clone(),
            semantic_profile: USER_CONTRACT_SEMANTIC_PROFILE.to_owned(),
            discharged_functions: discharged_functions.clone(),
        }),
    })
}

/// Propose plain parameter and result modes for independent body replay.
///
/// Only an operator-pinned body request carries this profile. Supply exactly
/// one mode per bound function. The host replays the full held C11 unit
/// against an empty contract environment before comparing any proposal.
#[must_use]
pub fn user_contract_body_evidence(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
    mut modes: Vec<UserContractMode>,
) -> Option<ProposedEvidenceV2> {
    if request.assumptions.get(USER_CONTRACT_BODY_PROFILE) != Some(&true)
        || request.capability != qcore_schemas::plugin::VerifierCapability::ResourceContracts
        || request.obligations.iter().any(|obligation| {
            obligation.property
                != qcore_schemas::obligation::ObligationProperty::UserContractBodyModes
        })
        || modes.len() != request.obligations.len()
    {
        return None;
    }
    modes.sort_by(|a, b| a.function.cmp(&b.function));
    let symbols = modes.iter().map(|m| m.function.clone()).collect();
    let mut evidence = user_contract_evidence(request, manifest, &symbols)?;
    evidence.witness = SemanticWitness::UserContractBody(UserContractBodyWitness {
        task_digest: request.task_digest.clone(),
        implementation_sha256: request.unit.source_digest.clone(),
        modes,
    });
    Some(evidence)
}

/// Convenience wrapper around [`respond`] that attaches
/// [`user_contract_evidence`] when `verdict == ProposedVerdict::Safe` and all
/// bound obligations were discharged; non-`Safe` verdicts never attach a
/// witness.
#[must_use]
pub fn respond_with_user_contract_witness(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
    verdict: ProposedVerdict,
    note: &str,
    discharged_functions: &BTreeSet<String>,
) -> VerificationResponseV2 {
    let evidence = if verdict == ProposedVerdict::Safe {
        user_contract_evidence(request, manifest, discharged_functions)
    } else {
        None
    };
    respond(request, manifest, verdict, note, evidence)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use qcore_schemas::obligation::{
        Obligation, ObligationProperty, ObligationScope, ObligationSubject, TaskBounds,
    };
    use qcore_schemas::plugin::{
        PLUGIN_PROTOCOL_VERSION, PluginEntrypoint, PluginId, PluginLimits, PluginTrustClass,
        SupportedTarget, TargetProfile, UnitIdentity, VerifierCapability,
    };
    use qcore_schemas::witness::PLUGIN_EVIDENCE_VERSION_V2;

    fn sample_request_and_manifest() -> (VerificationRequestV2, PluginManifest) {
        let plugin_id = PluginId::new("libcurl.contract_check").unwrap();
        let manifest = PluginManifest {
            plugin_id: plugin_id.clone(),
            package_version: "0.1.0".into(),
            protocol_versions: BTreeSet::from([PLUGIN_PROTOCOL_VERSION]),
            evidence_versions: BTreeSet::from([PLUGIN_EVIDENCE_VERSION_V2]),
            entrypoint: PluginEntrypoint::BuiltIn,
            package_digest: format!("builtin:{plugin_id}"),
            targets: vec![SupportedTarget {
                library: "libcurl".into(),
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
            certificate_checker: "libcurl.contract_check".into(),
            lean_theorem_family: "QCore.UserContractWitnessReplay".into(),
        };
        let tu = "quirin-provider-libcurl:libcurl/easy.qv".to_owned();
        let obligations = ["curl_easy_init", "curl_easy_cleanup"]
            .into_iter()
            .map(|symbol| Obligation {
                obligation_id: format!("ob::{symbol}"),
                capability: VerifierCapability::ResourceContracts,
                property: ObligationProperty::ParameterModeRespected,
                subject: ObligationSubject::Function {
                    symbol: symbol.into(),
                    translation_unit: tu.clone(),
                },
                scope: ObligationScope::Functions {
                    symbols: BTreeSet::from([symbol.into()]),
                },
                bounds: TaskBounds::single_path(),
                assumptions: BTreeMap::new(),
                evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            })
            .collect();
        let request = VerificationRequestV2 {
            protocol_version: PLUGIN_PROTOCOL_VERSION,
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
            request_id: "req-1".into(),
            plugin_id,
            capability: VerifierCapability::ResourceContracts,
            target: TargetProfile {
                library: "libcurl".into(),
                revision: "0.1.0".into(),
                profile: "user-contract".into(),
                dialect: "qcore-resource-v1".into(),
                platform: "any".into(),
                backend: "quirin-audit".into(),
            },
            unit: UnitIdentity {
                source_digest: "a".repeat(64),
                build_digest: "b".repeat(64),
                translation_unit: tu,
            },
            facts: Vec::new(),
            assumptions: BTreeMap::new(),
            task_digest: "c".repeat(64),
            obligations,
            source_effect: None,
            counter_effect: None,
            reactor_program: None,
            teardown_source: None,
            call_use_source: None,
            cleanup_replay_source: None,
            composition_source: None,
        };
        (request, manifest)
    }

    #[test]
    fn body_proposals_require_the_profile_and_exact_unique_modes() {
        use qcore_schemas::contract::ResourceReturnMode;
        let (mut request, manifest) = sample_request_and_manifest();
        let mode = |symbol: &str| UserContractMode {
            function: symbol.into(),
            parameters: vec![],
            result: ResourceReturnMode::None,
        };
        let a = mode("curl_easy_init");
        let b = mode("curl_easy_cleanup");
        let propose =
            |req: &VerificationRequestV2, modes| user_contract_body_evidence(req, &manifest, modes);
        assert!(propose(&request, vec![a.clone(), b.clone()]).is_none());
        request
            .assumptions
            .insert(USER_CONTRACT_BODY_PROFILE.into(), true);
        assert!(propose(&request, vec![a.clone(), b.clone()]).is_none());
        for obligation in &mut request.obligations {
            obligation.property = ObligationProperty::UserContractBodyModes;
        }
        assert!(propose(&request, vec![a.clone()]).is_none());
        assert!(propose(&request, vec![a.clone(), a.clone()]).is_none());
        let evidence = propose(&request, vec![a.clone(), b.clone()]).unwrap();
        let SemanticWitness::UserContractBody(body) = evidence.witness else {
            panic!("wrong witness")
        };
        assert_eq!(body.modes, [b, a]);
        assert_eq!(body.implementation_sha256, request.unit.source_digest);
        assert_eq!(body.task_digest, request.task_digest);
    }

    #[test]
    fn user_contract_evidence_emits_bound_witness_only_on_exact_cover_and_safe() {
        let (request, manifest) = sample_request_and_manifest();
        let full = BTreeSet::from(["curl_easy_init".into(), "curl_easy_cleanup".into()]);

        // 1. Exact cover + Safe -> emits bound SemanticWitness::UserContractCheck.
        let response = respond_with_user_contract_witness(
            &request,
            &manifest,
            ProposedVerdict::Safe,
            "all obligations discharged",
            &full,
        );
        let evidence = response.evidence.expect("exact cover emits evidence");
        assert_eq!(
            evidence.coverage,
            BTreeSet::from(["ob::curl_easy_init".into(), "ob::curl_easy_cleanup".into()])
        );
        match evidence.witness {
            SemanticWitness::UserContractCheck(witness) => {
                assert_eq!(witness.task_digest, request.task_digest);
                assert_eq!(witness.module_sha256, request.unit.source_digest);
                assert_eq!(witness.semantic_profile, USER_CONTRACT_SEMANTIC_PROFILE);
                assert_eq!(witness.discharged_functions, full);
            }
            other => panic!("unexpected witness variant: {other:?}"),
        }

        // 2. Incomplete cover -> None.
        let partial = BTreeSet::from(["curl_easy_init".into()]);
        assert!(user_contract_evidence(&request, &manifest, &partial).is_none());

        // 3. Extra unknown symbol -> None.
        let extra = BTreeSet::from([
            "curl_easy_init".into(),
            "curl_easy_cleanup".into(),
            "curl_unknown".into(),
        ]);
        assert!(user_contract_evidence(&request, &manifest, &extra).is_none());

        // 4. Non-Safe verdict -> never attaches a witness.
        let failed = respond_with_user_contract_witness(
            &request,
            &manifest,
            ProposedVerdict::Unknown,
            "failed",
            &full,
        );
        assert!(failed.evidence.is_none());
    }
}
