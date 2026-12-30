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

//! Core-derived, independently checked no-obligations arguments for genuinely
//! empty verification scopes (`G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT`,
//! `docs/REEVALUATION_SPEC.md` §6).
//!
//! An empty obligation inventory is `Safe` **only** when backed by a
//! core-derived [`NoObligationsArgument`] that is independently re-checked by
//! a trusted-core [`NoObligationsChecker`] against the core's own derivation
//! inputs. A provider-asserted empty scope, a missing argument, a tampered or
//! mismatched argument, an incomplete derivation, or a non-empty obligation
//! inventory claiming no-obligations is refused fail-closed.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    CoreCertificate, EvidenceRejection, PLUGIN_EVIDENCE_VERSION_V2, PluginId, ProposedEvidence,
    ProposedVerdict, Reproducibility, TaskBounds, UnitIdentity, VerificationOutcome,
    VerificationTask, VerifierCapability, sha256_hex,
};

/// Current schema version of [`NoObligationsArgument`].
pub const NO_OBLIGATIONS_ARGUMENT_VERSION: u16 = 1;

/// Core plugin identifier stamped onto a direct core empty-scope certificate.
pub const EMPTY_SCOPE_PLUGIN_ID: &str = "qcore.core.empty_scope";

/// Reproducibility version string stamped onto a direct core empty-scope
/// certificate.
pub const EMPTY_SCOPE_PROVIDER_VERSION: &str = "qcore.no_obligations.v1";

/// Provenance of a no-obligations argument.
///
/// Only [`Self::CoreDerived`] can ever pass the evidence firewall. Any
/// [`Self::ProviderAsserted`] argument is refused fail-closed (`QP016`) before
/// any checker runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoObligationsOrigin {
    /// Derived by trusted core code from the normalized program and task inputs.
    CoreDerived,
    /// Asserted by an untrusted provider; always refused by the firewall.
    ProviderAsserted,
}

/// Core-derived argument explaining why a verification task has an empty
/// obligation inventory for a specific capability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoObligationsArgument {
    pub argument_version: u16,
    pub origin: NoObligationsOrigin,
    pub task_digest: String,
    pub unit: UnitIdentity,
    pub capability: VerifierCapability,
    pub semantic_profile: String,
    pub derivation_complete: bool,
    /// Canonical identifiers of the scope items inspected by the core and
    /// found to generate zero obligations.
    pub inspected_items: BTreeSet<String>,
    /// Human-readable core-derived explanation of why the scope has zero
    /// obligations.
    pub rationale: String,
    /// SHA-256 over the canonical core derivation facts bound to `task`.
    pub inventory_digest: String,
}

#[derive(Serialize)]
struct InventoryDigestPreimage<'a> {
    argument_version: u16,
    task_digest: &'a str,
    unit: &'a UnitIdentity,
    capability: VerifierCapability,
    semantic_profile: &'a str,
    contract_sources: &'a BTreeMap<String, String>,
    bounds: &'a TaskBounds,
    assumptions: &'a BTreeMap<String, bool>,
    inspected_items: &'a BTreeSet<String>,
    rationale: &'a str,
}

impl NoObligationsArgument {
    /// Computes the canonical SHA-256 digest binding this empty-scope argument
    /// to `task`, `capability`, `inspected_items`, and `rationale`.
    #[must_use]
    pub fn compute_inventory_digest(
        task: &VerificationTask,
        capability: VerifierCapability,
        inspected_items: &BTreeSet<String>,
        rationale: &str,
    ) -> String {
        let task_digest = task.task_digest();
        let preimage = InventoryDigestPreimage {
            argument_version: NO_OBLIGATIONS_ARGUMENT_VERSION,
            task_digest: &task_digest,
            unit: &task.unit,
            capability,
            semantic_profile: &task.semantic_profile,
            contract_sources: &task.contract_sources,
            bounds: &task.bounds,
            assumptions: &task.assumptions,
            inspected_items,
            rationale,
        };
        let canonical =
            serde_json::to_vec(&preimage).expect("no-obligations digest preimage is serializable");
        sha256_hex(&canonical)
    }

    /// Constructs a core-derived [`NoObligationsArgument`] for a validated,
    /// complete, genuinely empty `task` and `capability`.
    ///
    /// # Errors
    ///
    /// Refuses invalid tasks, incomplete derivations, non-empty obligation
    /// inventories, or empty rationales.
    pub fn core_derived(
        task: &VerificationTask,
        capability: VerifierCapability,
        inspected_items: BTreeSet<String>,
        rationale: impl Into<String>,
    ) -> Result<Self, String> {
        task.validate().map_err(|error| error.to_string())?;
        if task.is_incomplete_for(capability) {
            return Err(format!(
                "cannot derive a no-obligations argument for `{capability}`: \
                 core derivation is incomplete"
            ));
        }
        if !task.coverage_for(capability).is_empty() {
            return Err(format!(
                "cannot derive a no-obligations argument for `{capability}`: \
                 core derived non-empty obligations"
            ));
        }
        let rationale = rationale.into();
        if rationale.trim().is_empty() {
            return Err("no-obligations argument requires a non-empty rationale".into());
        }
        let task_digest = task.task_digest();
        let inventory_digest =
            Self::compute_inventory_digest(task, capability, &inspected_items, &rationale);
        Ok(Self {
            argument_version: NO_OBLIGATIONS_ARGUMENT_VERSION,
            origin: NoObligationsOrigin::CoreDerived,
            task_digest,
            unit: task.unit.clone(),
            capability,
            semantic_profile: task.semantic_profile.clone(),
            derivation_complete: true,
            inspected_items,
            rationale,
            inventory_digest,
        })
    }
}

/// Trusted-core independent re-checker for a core-derived
/// [`NoObligationsArgument`].
///
/// Implementations live in trusted-core crates only (`qcore-verification`).
/// The firewall never trusts an argument on its own: it enforces origin,
/// version, identity, completeness, emptiness, and digest checks, then calls
/// [`Self::verify_no_obligations`] to independently re-check the empty scope
/// against the core's own derivation inputs.
pub trait NoObligationsChecker {
    /// The capability this checker independently verifies empty scopes for.
    fn capability(&self) -> VerifierCapability;

    /// Independently re-check `argument` against `task` and the core's own
    /// derivation inputs.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic reason if the independent core re-derivation
    /// disagrees with `task` or `argument`, is incomplete, or produces
    /// non-empty obligations.
    fn verify_no_obligations(
        &self,
        task: &VerificationTask,
        argument: &NoObligationsArgument,
    ) -> Result<(), String>;
}

/// Firewall validator for a core-derived [`NoObligationsArgument`].
///
/// Mirrors `QCore.EmptyScopeArgument.checkNoObligations` step-for-step.
pub(crate) fn check_no_obligations_argument(
    task: &VerificationTask,
    capability: VerifierCapability,
    argument: &NoObligationsArgument,
    checker: &dyn NoObligationsChecker,
) -> Result<(), EvidenceRejection> {
    let reject = |code: &'static str, reason: String| EvidenceRejection { code, reason };
    // 1. Origin: provider-asserted empty scopes are always refused fail-closed.
    if argument.origin != NoObligationsOrigin::CoreDerived {
        return Err(reject(
            "QP016",
            "provider-asserted empty scope is refused; a no-obligations argument \
             must be core-derived"
                .into(),
        ));
    }
    // 2. Schema version and rationale presence.
    if argument.argument_version != NO_OBLIGATIONS_ARGUMENT_VERSION
        || argument.rationale.trim().is_empty()
    {
        return Err(reject(
            "QP009",
            "the no-obligations argument has an invalid version or empty rationale".into(),
        ));
    }
    // 3. Exact task, unit, capability, and semantic-profile binding.
    if argument.task_digest != task.task_digest()
        || argument.unit != task.unit
        || argument.capability != capability
        || argument.semantic_profile != task.semantic_profile
    {
        return Err(reject(
            "QP009",
            "the no-obligations argument is bound to a different verification task or capability"
                .into(),
        ));
    }
    // 4. Derivation completeness: an incomplete derivation can never certify empty.
    if !argument.derivation_complete || task.is_incomplete_for(capability) {
        return Err(reject(
            "QP016",
            format!(
                "cannot certify an empty scope for `{capability}`: core derivation is incomplete"
            ),
        ));
    }
    // 5. Core obligation inventory must genuinely be empty.
    if !task.coverage_for(capability).is_empty() {
        return Err(reject(
            "QP009",
            "no-obligations argument refused: the core derived non-empty obligations".into(),
        ));
    }
    // 6. Tamper-evident digest over canonical core derivation facts.
    let expected_digest = NoObligationsArgument::compute_inventory_digest(
        task,
        capability,
        &argument.inspected_items,
        &argument.rationale,
    );
    if argument.inventory_digest != expected_digest {
        return Err(reject(
            "QP009",
            "the no-obligations argument digest does not match the core verification task".into(),
        ));
    }
    // 7. Independent checker capability binding.
    if checker.capability() != capability {
        return Err(reject(
            "QP016",
            format!(
                "no-obligations checker capability `{}` does not match requested capability `{capability}`",
                checker.capability()
            ),
        ));
    }
    // 8. Independent core re-check against core derivation inputs.
    checker
        .verify_no_obligations(task, argument)
        .map_err(|reason| reject("QP009", reason))?;
    Ok(())
}

/// Directly certifies a genuinely empty verification scope using a core-derived
/// [`NoObligationsArgument`] and an independent [`NoObligationsChecker`],
/// without invoking an untrusted provider.
#[must_use]
pub fn certify_empty_scope(
    task: &VerificationTask,
    capability: VerifierCapability,
    argument: &NoObligationsArgument,
    checker: &dyn NoObligationsChecker,
) -> VerificationOutcome {
    if let Err(error) = task.validate() {
        return VerificationOutcome::unknown("QP001", error.to_string());
    }
    if let Err(EvidenceRejection { code, reason }) =
        check_no_obligations_argument(task, capability, argument, checker)
    {
        return VerificationOutcome::unknown(code, reason);
    }
    let plugin_id =
        PluginId::new(EMPTY_SCOPE_PLUGIN_ID).expect("static empty-scope plugin id is valid");
    VerificationOutcome {
        verdict: ProposedVerdict::Safe,
        diagnostics: Vec::new(),
        certificate: Some(CoreCertificate {
            plugin_id,
            capability,
            unit: task.unit.clone(),
            evidence: ProposedEvidence {
                evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
                unit: task.unit.clone(),
                capability,
                claims: Vec::new(),
                coverage: BTreeSet::new(),
                assumptions_used: task.assumptions.clone(),
                reproducibility: Reproducibility {
                    provider_version: EMPTY_SCOPE_PROVIDER_VERSION.to_owned(),
                    package_digest: argument.inventory_digest.clone(),
                    deterministic: true,
                },
            },
            witness: None,
            no_obligations_argument: Some(argument.clone()),
            obligation_bounds: BTreeMap::new(),
            task_digest: Some(task.task_digest()),
            task: Some(task.clone()),
        }),
        composite: None,
    }
}
