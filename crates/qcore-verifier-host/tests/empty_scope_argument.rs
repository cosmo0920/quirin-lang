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

//! Conformance tests for `G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT`
//! (`docs/REEVALUATION_SPEC.md` §6): core-derived, independently checked
//! no-obligations arguments at the `qcore-verifier-host` firewall.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_schemas::reason::ReasonCategory;
use qcore_verifier_host::{
    ContractObservationWitness, DerivationIncomplete, EMPTY_SCOPE_PLUGIN_ID, NoObligationsArgument,
    NoObligationsChecker, NoObligationsOrigin, Obligation, ObligationProperty, ObligationScope,
    ObligationSubject, PLUGIN_EVIDENCE_VERSION_V2, PLUGIN_PROTOCOL_VERSION, PluginEntrypoint,
    PluginId, PluginLimits, PluginManifest, PluginTrustClass, ProposedEvidenceV2, ProposedVerdict,
    ProviderFailure, Reproducibility, SemanticWitness, SupportedTarget, TargetProfile, TaskBounds,
    UnitIdentity, VERIFICATION_TASK_VERSION, VerificationRequest, VerificationRequestV2,
    VerificationResponse, VerificationResponseV2, VerificationTask, VerifierCapability,
    VerifierProvider, VerifierRegistry, WitnessChecker, certify_empty_scope,
};

fn unit() -> UnitIdentity {
    UnitIdentity {
        source_digest: "1".repeat(64),
        build_digest: "2".repeat(64),
        translation_unit: "empty_scope_fixture.qc".into(),
    }
}

fn target() -> TargetProfile {
    TargetProfile {
        library: "empty-fixture".into(),
        profile: "empty.v1".into(),
        revision: "1.0.0".into(),
        dialect: "qcore-r0.3".into(),
        platform: "linux-x86_64".into(),
        backend: "core-verifier".into(),
    }
}

fn empty_task() -> VerificationTask {
    let task = VerificationTask {
        task_version: VERIFICATION_TASK_VERSION,
        unit: unit(),
        target: target(),
        semantic_profile: "qcore.observation_hooks.v1".into(),
        contract_sources: BTreeMap::new(),
        bounds: TaskBounds::observed_runs(),
        assumptions: BTreeMap::from([("observations_trusted".into(), true)]),
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        obligations: Vec::new(),
        derivation_incomplete: Vec::new(),
    };
    task.validate().unwrap();
    task
}

fn nonempty_task() -> VerificationTask {
    let mut task = empty_task();
    let subject = ObligationSubject::ObservedContract {
        function: "hook_a".into(),
        contract_module: "contracts/a.qc".into(),
    };
    let obligation_id = task.obligation_id(
        VerifierCapability::ObservationHooks,
        ObligationProperty::ObservationChecked,
        &subject,
    );
    task.obligations.push(Obligation {
        obligation_id,
        capability: VerifierCapability::ObservationHooks,
        property: ObligationProperty::ObservationChecked,
        subject,
        scope: ObligationScope::ObservedRuns {
            run_ids: BTreeSet::new(),
        },
        bounds: TaskBounds::observed_runs(),
        assumptions: task.assumptions.clone(),
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
    });
    task.validate().unwrap();
    task
}

fn manifest() -> PluginManifest {
    PluginManifest {
        plugin_id: PluginId::new("test.empty_scope_provider").unwrap(),
        package_version: "1.0.0".into(),
        protocol_versions: BTreeSet::from([PLUGIN_PROTOCOL_VERSION]),
        evidence_versions: BTreeSet::from([PLUGIN_EVIDENCE_VERSION_V2]),
        entrypoint: PluginEntrypoint::BuiltIn,
        package_digest: "builtin:test.empty_scope_provider".into(),
        targets: vec![SupportedTarget {
            library: "empty-fixture".into(),
            revisions: BTreeSet::from(["*".into()]),
            profiles: BTreeSet::from(["empty.v1".into()]),
            dialects: BTreeSet::from(["qcore-r0.3".into()]),
            platforms: BTreeSet::from(["*".into()]),
            backends: BTreeSet::from(["core-verifier".into()]),
        }],
        capabilities: BTreeSet::from([VerifierCapability::ObservationHooks]),
        required_foreign_summaries: BTreeSet::new(),
        required_observation_hooks: BTreeSet::new(),
        filesystem_inputs: BTreeSet::new(),
        network_access: false,
        limits: PluginLimits::default(),
        trust_class: PluginTrustClass::FirstParty,
        certificate_checker: "test.empty-scope.replay".into(),
        lean_theorem_family: "QCore.EmptyScopeArgument".into(),
    }
}

fn request(task: &VerificationTask) -> VerificationRequestV2 {
    VerificationRequestV2 {
        protocol_version: PLUGIN_PROTOCOL_VERSION,
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        request_id: "req-empty-scope-1".into(),
        plugin_id: manifest().plugin_id,
        capability: VerifierCapability::ObservationHooks,
        unit: task.unit.clone(),
        target: task.target.clone(),
        assumptions: task.assumptions.clone(),
        task_digest: task.task_digest(),
        obligations: task
            .obligations_for(VerifierCapability::ObservationHooks)
            .into_iter()
            .cloned()
            .collect(),
        facts: Vec::new(),
        source_effect: None,
        counter_effect: None,
        reactor_program: None,
        teardown_source: None,
        call_use_source: None,
        cleanup_replay_source: None,
        composition_source: None,
    }
}

struct EmptySafeProvider {
    manifest: PluginManifest,
    extra_coverage: Option<String>,
}

impl VerifierProvider for EmptySafeProvider {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    fn verify(
        &self,
        _request: &VerificationRequest,
    ) -> Result<VerificationResponse, ProviderFailure> {
        Err(ProviderFailure::Protocol("v2 only".into()))
    }

    fn verify_v2(
        &self,
        request: &VerificationRequestV2,
    ) -> Result<VerificationResponseV2, ProviderFailure> {
        let mut coverage: BTreeSet<String> = request
            .obligations
            .iter()
            .map(|o| o.obligation_id.clone())
            .collect();
        if let Some(extra) = &self.extra_coverage {
            coverage.insert(extra.clone());
        }
        Ok(VerificationResponseV2 {
            protocol_version: request.protocol_version,
            request_id: request.request_id.clone(),
            plugin_id: request.plugin_id.clone(),
            verdict: ProposedVerdict::Safe,
            evidence: Some(ProposedEvidenceV2 {
                evidence_version: request.evidence_version,
                unit: request.unit.clone(),
                capability: request.capability,
                coverage,
                assumptions_used: request.assumptions.clone(),
                reproducibility: Reproducibility {
                    provider_version: self.manifest.package_version.clone(),
                    package_digest: self.manifest.package_digest.clone(),
                    deterministic: true,
                },
                witness: SemanticWitness::ContractObservation(ContractObservationWitness {
                    task_digest: request.task_digest.clone(),
                    runs: Vec::new(),
                }),
            }),
            diagnostics: Vec::new(),
            taint: qcore_schemas::taint::TaintMask::empty(),
        })
    }
}

struct AcceptingWitnessChecker;

impl WitnessChecker for AcceptingWitnessChecker {
    fn capability(&self) -> VerifierCapability {
        VerifierCapability::ObservationHooks
    }

    fn check(
        &self,
        task: &VerificationTask,
        _witness: &SemanticWitness,
    ) -> Result<BTreeSet<String>, String> {
        Ok(task.coverage_for(VerifierCapability::ObservationHooks))
    }
}

struct ExactEmptyScopeChecker {
    capability: VerifierCapability,
    expected_task: VerificationTask,
    expected_argument: NoObligationsArgument,
    force_reject: bool,
}

impl NoObligationsChecker for ExactEmptyScopeChecker {
    fn capability(&self) -> VerifierCapability {
        self.capability
    }

    fn verify_no_obligations(
        &self,
        task: &VerificationTask,
        argument: &NoObligationsArgument,
    ) -> Result<(), String> {
        if self.force_reject {
            return Err("independent core re-check refused the empty-scope argument".into());
        }
        if *task != self.expected_task {
            return Err("task does not match core-derived empty task".into());
        }
        if *argument != self.expected_argument {
            return Err("argument does not match core-derived argument".into());
        }
        Ok(())
    }
}

fn core_arg(task: &VerificationTask) -> NoObligationsArgument {
    NoObligationsArgument::core_derived(
        task,
        VerifierCapability::ObservationHooks,
        BTreeSet::from(["required_hooks:0".into()]),
        "core observation-hook derivation completed with 0 required hooks",
    )
    .expect("valid core-derived empty-scope argument")
}

#[test]
fn genuinely_empty_scope_with_verified_core_argument_certifies_safe() {
    let task = empty_task();
    let argument = core_arg(&task);
    let checker = ExactEmptyScopeChecker {
        capability: VerifierCapability::ObservationHooks,
        expected_task: task.clone(),
        expected_argument: argument.clone(),
        force_reject: false,
    };

    // 1. Direct core empty-scope certification.
    let direct = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &argument,
        &checker,
    );
    assert_eq!(direct.verdict, ProposedVerdict::Safe, "{direct:?}");
    let cert = direct.certificate.expect("direct empty-scope certificate");
    assert_eq!(cert.plugin_id().as_str(), EMPTY_SCOPE_PLUGIN_ID);
    assert!(cert.coverage().is_empty());
    assert_eq!(cert.no_obligations_argument(), Some(&argument));
    assert_eq!(cert.task_digest(), Some(task.task_digest().as_str()));

    // 2. Through VerifierRegistry::verify_v2_with_no_obligations.
    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(EmptySafeProvider {
            manifest: manifest(),
            extra_coverage: None,
        }))
        .unwrap();
    let outcome = registry.verify_v2_with_no_obligations(
        &request(&task),
        &task,
        None,
        Some((&argument, &checker)),
    );
    assert_eq!(outcome.verdict, ProposedVerdict::Safe, "{outcome:?}");
    let cert = outcome.certificate.expect("v2 empty-scope certificate");
    assert!(cert.coverage().is_empty());
    assert_eq!(cert.no_obligations_argument(), Some(&argument));
}

#[test]
fn provider_asserted_empty_scope_is_strictly_refused() {
    let task = empty_task();
    let mut provider_arg = core_arg(&task);
    provider_arg.origin = NoObligationsOrigin::ProviderAsserted;
    let checker = ExactEmptyScopeChecker {
        capability: VerifierCapability::ObservationHooks,
        expected_task: task.clone(),
        expected_argument: provider_arg.clone(),
        force_reject: false,
    };

    // Direct path refuses with QP016 before checker runs.
    let direct = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &provider_arg,
        &checker,
    );
    assert_eq!(direct.verdict, ProposedVerdict::Unknown);
    assert!(direct.certificate.is_none());
    assert_eq!(direct.diagnostics[0].code, "QP016");

    // Firewall verify_v2_with_no_obligations refuses with QP016.
    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(EmptySafeProvider {
            manifest: manifest(),
            extra_coverage: None,
        }))
        .unwrap();
    let outcome = registry.verify_v2_with_no_obligations(
        &request(&task),
        &task,
        Some(&AcceptingWitnessChecker),
        Some((&provider_arg, &checker)),
    );
    assert_eq!(outcome.verdict, ProposedVerdict::Unknown);
    assert!(outcome.certificate.is_none());
    assert_eq!(outcome.diagnostics[0].code, "QP016");

    // Plain verify_v2 without a core argument still refuses with QP016.
    let plain = registry.verify_v2(&request(&task), &task, Some(&AcceptingWitnessChecker));
    assert_eq!(plain.verdict, ProposedVerdict::Unknown);
    assert!(plain.certificate.is_none());
    assert_eq!(plain.diagnostics[0].code, "QP016");
}

#[test]
fn tampered_mismatched_and_nonempty_arguments_are_strictly_refused() {
    let task = empty_task();
    let valid_arg = core_arg(&task);
    let checker = ExactEmptyScopeChecker {
        capability: VerifierCapability::ObservationHooks,
        expected_task: task.clone(),
        expected_argument: valid_arg.clone(),
        force_reject: false,
    };

    // 1. Tampered inventory_digest -> QP009.
    let mut bad_digest = valid_arg.clone();
    bad_digest.inventory_digest = "0".repeat(64);
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &bad_digest,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 2. Tampered inspected_items without recomputing digest -> QP009.
    let mut bad_items = valid_arg.clone();
    bad_items.inspected_items.insert("forged:item".into());
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &bad_items,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 3. Tampered task_digest -> QP009.
    let mut bad_task_digest = valid_arg.clone();
    bad_task_digest.task_digest = "f".repeat(64);
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &bad_task_digest,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 4. Empty rationale -> QP009.
    let mut empty_rationale = valid_arg.clone();
    empty_rationale.rationale = "   ".into();
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &empty_rationale,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 5. Wrong schema version -> QP009.
    let mut bad_version = valid_arg.clone();
    bad_version.argument_version = 99;
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &bad_version,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 6. Incomplete derivation on task -> QP016.
    let mut incomplete = task.clone();
    incomplete.derivation_incomplete.push(DerivationIncomplete {
        capability: VerifierCapability::ObservationHooks,
        category: ReasonCategory::MissingPremise,
        reason: "incomplete".into(),
    });
    let mut inc_arg = valid_arg.clone();
    inc_arg.task_digest = incomplete.task_digest();
    inc_arg.inventory_digest = NoObligationsArgument::compute_inventory_digest(
        &incomplete,
        VerifierCapability::ObservationHooks,
        &inc_arg.inspected_items,
        &inc_arg.rationale,
    );
    let res = certify_empty_scope(
        &incomplete,
        VerifierCapability::ObservationHooks,
        &inc_arg,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP016");

    // 7. Non-empty obligations claiming no-obligations -> QP009 (both direct and verify_v2).
    let nonempty = nonempty_task();
    assert!(
        NoObligationsArgument::core_derived(
            &nonempty,
            VerifierCapability::ObservationHooks,
            BTreeSet::new(),
            "claimed empty",
        )
        .is_err()
    );
    let mut forged_for_nonempty = valid_arg.clone();
    forged_for_nonempty.task_digest = nonempty.task_digest();
    forged_for_nonempty.inventory_digest = NoObligationsArgument::compute_inventory_digest(
        &nonempty,
        VerifierCapability::ObservationHooks,
        &forged_for_nonempty.inspected_items,
        &forged_for_nonempty.rationale,
    );
    let res = certify_empty_scope(
        &nonempty,
        VerifierCapability::ObservationHooks,
        &forged_for_nonempty,
        &checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(EmptySafeProvider {
            manifest: manifest(),
            extra_coverage: None,
        }))
        .unwrap();
    let res = registry.verify_v2_with_no_obligations(
        &request(&nonempty),
        &nonempty,
        Some(&AcceptingWitnessChecker),
        Some((&forged_for_nonempty, &checker)),
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 8. Independent checker rejects -> QP009.
    let rejecting_checker = ExactEmptyScopeChecker {
        capability: VerifierCapability::ObservationHooks,
        expected_task: task.clone(),
        expected_argument: valid_arg.clone(),
        force_reject: true,
    };
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &valid_arg,
        &rejecting_checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");

    // 9. Wrong checker capability -> QP016.
    let wrong_cap_checker = ExactEmptyScopeChecker {
        capability: VerifierCapability::ChunkLifecycle,
        expected_task: task.clone(),
        expected_argument: valid_arg.clone(),
        force_reject: false,
    };
    let res = certify_empty_scope(
        &task,
        VerifierCapability::ObservationHooks,
        &valid_arg,
        &wrong_cap_checker,
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP016");

    // 10. Provider claims non-empty coverage on an empty scope -> QP009.
    let mut bad_cov_registry = VerifierRegistry::default();
    bad_cov_registry
        .register(Arc::new(EmptySafeProvider {
            manifest: manifest(),
            extra_coverage: Some("phantom:obligation".into()),
        }))
        .unwrap();
    let res = bad_cov_registry.verify_v2_with_no_obligations(
        &request(&task),
        &task,
        None,
        Some((&valid_arg, &checker)),
    );
    assert_eq!(res.verdict, ProposedVerdict::Unknown);
    assert_eq!(res.diagnostics[0].code, "QP009");
}
