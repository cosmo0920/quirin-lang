// SPDX-License-Identifier: Apache-2.0

//! Independent replay for admitted provider resource checkers. A provider can
//! propose parameter and result modes. Only the gateway sees the held body,
//! and it derives its own summaries with an empty contract environment.

use qcore_c_gateway::legacy_c::{
    AbiOutcome, C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate_for, declared_abi_census, legacy_certificate_expected_context,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_contract::load_path_manifest::CheckerBinding;
use qcore_schemas::contract::{
    ContractTrust, ResourceContracts, ResourceFunctionContract, ResourceSummaryRecord,
};
use qcore_schemas::sha256_hex;
use qcore_schemas::witness::{USER_CONTRACT_BODY_PROFILE, UserContractBodyWitness};
use qcore_verifier_host::{
    Obligation, ObligationProperty, ObligationScope, ObligationSubject, PLUGIN_EVIDENCE_VERSION_V2,
    SemanticWitness, TargetProfile, TaskBounds, UnitIdentity, UserContractWitnessChecker,
    VERIFICATION_TASK_VERSION, VerificationTask, VerifierCapability, WitnessChecker,
};
use std::collections::{BTreeMap, BTreeSet};

pub const SEMANTIC_PROFILE: &str = UserContractWitnessChecker::SEMANTIC_PROFILE;

/// The core-derived task of one binding.
#[must_use]
pub fn checker_task(binding: &CheckerBinding) -> VerificationTask {
    let translation_unit = format!("{}:{}", binding.user_crate, binding.module);
    let mut task = VerificationTask {
        task_version: VERIFICATION_TASK_VERSION,
        unit: UnitIdentity {
            source_digest: binding.module_sha256.clone(),
            build_digest: sha256_hex(
                format!("{}@{}", binding.user_crate, binding.crate_version).as_bytes(),
            ),
            translation_unit: translation_unit.clone(),
        },
        target: TargetProfile {
            library: binding.crate_namespace.clone(),
            revision: binding.crate_version.clone(),
            profile: "user-contract".into(),
            dialect: "qcore-resource-v1".into(),
            platform: "any".into(),
            backend: "quirin-audit".into(),
        },
        semantic_profile: SEMANTIC_PROFILE.into(),
        contract_sources: BTreeMap::from([(
            translation_unit.clone(),
            binding.module_sha256.clone(),
        )]),
        bounds: TaskBounds::single_path(),
        assumptions: BTreeMap::new(),
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        obligations: Vec::new(),
        derivation_incomplete: Vec::new(),
    };
    if let Some(held) = &binding.replay {
        task.semantic_profile = USER_CONTRACT_BODY_PROFILE.into();
        task.unit.source_digest.clone_from(&held.pin().sha256);
        // Bind authorization and the reviewed linkage premise before deriving IDs.
        task.unit.build_digest = sha256_hex(
            &serde_json::to_vec(&(
                &task.unit.build_digest,
                &binding.module_sha256,
                held.catalog_sha256(),
                held.pin(),
            ))
            .expect("replay identity is serializable"),
        );
        task.contract_sources
            .insert("operator-catalog".into(), held.catalog_sha256().into());
        task.assumptions
            .insert(USER_CONTRACT_BODY_PROFILE.into(), true);
        task.assumptions
            .insert(format!("operator-linked:{}", held.pin().sha256), true);
    }
    let property = if binding.replay.is_some() {
        ObligationProperty::UserContractBodyModes
    } else {
        ObligationProperty::ParameterModeRespected
    };
    for symbol in &binding.functions {
        let subject = ObligationSubject::Function {
            symbol: symbol.clone(),
            translation_unit: translation_unit.clone(),
        };
        let obligation_id =
            task.obligation_id(VerifierCapability::ResourceContracts, property, &subject);
        task.obligations.push(Obligation {
            obligation_id,
            capability: VerifierCapability::ResourceContracts,
            property,
            subject,
            scope: ObligationScope::Functions {
                symbols: BTreeSet::from([symbol.clone()]),
            },
            bounds: TaskBounds::single_path(),
            assumptions: task.assumptions.clone(),
            evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        });
    }
    task.obligations.sort();
    task
}

/// The replay input is fixed before dispatch. A returned path, certificate,
/// assumption list or claimed set of obligations never selects a body.
pub struct AdmittedReplay<'a>(&'a CheckerBinding);

impl<'a> AdmittedReplay<'a> {
    #[must_use]
    pub fn new(binding: &'a CheckerBinding) -> Self {
        Self(binding)
    }

    fn replay(
        &self,
        task: &VerificationTask,
        witness: &UserContractBodyWitness,
    ) -> Result<(), String> {
        let binding = self.0;
        let held = binding
            .replay
            .as_ref()
            .ok_or("no operator-held implementation")?;
        let pin = held.pin();
        if binding.approved.is_none()
            || pin.owner != binding.user_crate
            || pin.module != binding.module
            || sha256_hex(held.declarations().as_bytes()) != binding.module_sha256
            || task != &checker_task(binding)
            || witness.task_digest != task.task_digest()
            || witness.implementation_sha256 != pin.sha256
            || sha256_hex(held.implementation().as_bytes()) != pin.sha256
        {
            return Err(
                "wrong release, task, implementation or declaration for body replay".into(),
            );
        }
        let Some(entry) = binding.functions.first() else {
            return Err("body replay requires a nonempty core inventory".into());
        };
        if !binding.functions.windows(2).all(|pair| pair[0] < pair[1])
            || !witness
                .modes
                .iter()
                .map(|m| &m.function)
                .eq(binding.functions.iter())
        {
            return Err("expected exactly one mode per bound function in symbol order".into());
        }
        let declarations = load_resource_contract_sources(&BTreeMap::from([(
            binding.module.clone(),
            held.declarations().to_owned(),
        )]))?;
        // Reject side contracts and pending/conditional declarations instead
        // of projecting them onto a weaker property.
        let mut plain = ResourceContracts::default();
        plain.set_source_assumptions(declarations.source_assumptions().clone());
        plain.set_declared_revisions(declarations.declared_revisions().clone());
        for (name, contract) in declarations.functions() {
            plain.insert_contract(name, contract.clone());
        }
        if declarations != plain {
            return Err("body replay supports only unconditional resource modes".into());
        }

        let source = held.implementation();
        // Anonymous, self-contained C11. Refuse preprocessing (including
        // digraphs and trigraphs), linkage-changing constructs and macros.
        if source.contains(['#', '\\', '\0'])
            || source.contains("%:")
            || source.contains("??")
            || source.contains("__")
            || source.contains("_Pragma")
            || source
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| matches!(word, "inline" | "static" | "asm"))
        {
            return Err("unsupported preprocessing or linkage in replay source".into());
        }
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let expected = legacy_certificate_expected_context(&unit)
            .map_err(|e| format!("could not establish implementation scope: {e:?}"))?;
        let empty = ResourceContracts::default();
        let UnrestrictedLegacyResult::Safe(cert) =
            analyze_unrestricted_c11(&unit, entry, &empty)
                .map_err(|e| format!("implementation analysis failed: {e:?}"))?
        else {
            return Err("implementation has no complete Safe custody certificate".into());
        };
        check_legacy_safety_certificate_for(&cert, &expected)?;
        if cert.contracts != empty
            || cert.summary.functions.values().any(|row| {
                !row.null_premises.is_empty()
                    || !row.lifetime_effects.is_empty()
                    || !row.rule_obligations.is_empty()
                    || !row.diagnostics.is_empty()
                    || row.cfg.nodes.iter().any(|node| node.successors.len() > 1)
            })
        {
            return Err("implementation requires additional premises or multiple paths".into());
        }
        let abi = declared_abi_census(&cert.preprocessed_source, &declarations);
        for mode in &witness.modes {
            let name = &mode.function;
            let claimed = ResourceFunctionContract::new(mode.parameters.clone(), mode.result);
            let inferred =
                ResourceSummaryRecord::new(name, ContractTrust::InferredValidated, claimed.clone());
            if declarations.contract(name) != Some(&claimed)
                || !cert.summary.functions.contains_key(name)
                || !abi
                    .iter()
                    .any(|r| &r.function == name && r.outcome == AbiOutcome::Agreed)
                || !cert.summaries.contains(&inferred)
            {
                return Err(format!(
                    "unconfirmed ABI, declaration or independently inferred modes for `{name}`"
                ));
            }
        }
        Ok(())
    }
}

impl WitnessChecker for AdmittedReplay<'_> {
    fn capability(&self) -> VerifierCapability {
        VerifierCapability::ResourceContracts
    }

    fn accepts_witness(&self, witness: &SemanticWitness) -> bool {
        matches!(
            witness,
            SemanticWitness::UserContractBody(_) | SemanticWitness::UserContractCheck(_)
        )
    }

    fn check(
        &self,
        task: &VerificationTask,
        witness: &SemanticWitness,
    ) -> Result<BTreeSet<String>, String> {
        match witness {
            // The registry independently caps every v1 echo at Pending.
            SemanticWitness::UserContractCheck(_) => {
                UserContractWitnessChecker.check(task, witness)
            }
            SemanticWitness::UserContractBody(body) => {
                self.replay(task, body)?;
                Ok(task.coverage_for(self.capability()))
            }
            _ => Err("unsupported external contract witness".into()),
        }
    }
}
