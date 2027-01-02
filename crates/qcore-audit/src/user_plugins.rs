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

//! User-defined contracts and checker plugins (card
//! **W45-USER-CONTRACT-PLUGINS**; contract specification §C11.1, language
//! specification §L21.2).
//!
//! A user keeps contract crates outside this repository, laid out like the
//! `quirin-provider-*` crates, and lists them in a load-path manifest that
//! extends a shipped one (`qcore_contract::load_path_manifest`). Their modules
//! are selected, loaded, checked and pinned exactly like shipped modules. This
//! module adds what is particular to them:
//!
//! * **Collisions.** A selected user module that declares a function a
//!   shipped crate also declares is refused, unless the user manifest carries
//!   an explicit override naming the function, the user crate, the shipped
//!   crate and a reason; every applied override is recorded under the
//!   selection's `user_load_path` ([`check_overrides`]). The declared names are
//!   read lexically (`extern fn NAME`), which can only over-report a
//!   collision, never miss one.
//! * **Checker plugins.** A checker bound to a user module runs once per run,
//!   out of process, as a verified package through the verifier host's
//!   registry, and its answer is classified by the plugin firewall
//!   (`qcore_verifier_host::plugin_firewall`) into a four-value verdict
//!   ([`run`]). The request is evidence v2 over a core-derived task: one
//!   obligation per bound function. Operator-held C11 sources enable
//!   independent replay of both parameter and result modes.
//! * **Chains.** A function's published status is the fold of its own
//!   analysis and the verdicts of the checkers attached to every contract it
//!   applies — a callee chain ([`fold_unit`]). A unit's status is joined with
//!   its functions' folded statuses. Without a checker binding nothing here
//!   runs, and every report is byte-identical to one written before the card.
//!
//! Which contracts a function applies is recorded directly by the C gateway's
//! CFG transfer in `LegacyFunctionSummary::applied_contracts` across every
//! contracted lowering route (`ContractCall`, admitted nested calls,
//! `ElementStore`'s inner call, `ElementRelease`, `SubObjectStore`'s inner
//! call, `SelfInitCall`, `TrackedSelfInit`, and `CellProtocolStep` protocol
//! hosts); a call the analysis refused applies no contract, is absent from
//! `applied_contracts`, and already leaves the function `Unknown` (card
//! **W45-PLUGIN-LINK-CFG-PREMISE**). Any bound declaration a row rests on
//! outside transfer (such as a scalar `return f(…);` lowered without a call
//! node, card **OPENSSL-PROVIDER-REMAINING-CALLEES**) is folded after
//! `contract_dependencies` are recorded ([`fold_dependencies`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::legacy_c::{LegacyCError, LegacyFunctionSummary, UnrestrictedLegacyResult};
use qcore_contract::load_path_manifest::{
    BindingConfinement, CheckerBinding, CheckerIdentity, LoadPathExtension, LoadPathManifest,
    ProviderAdmission,
};
use qcore_schemas::taint::TaintMask;
use qcore_schemas::verdict::{ReasonedVerdict, Verdict, VerdictReason};
use qcore_verifier_host::{
    ConfinementBase, ConfinementSelection, CounterexampleChecker, ExecutionPolicy,
    ExecutionPolicyError, PLUGIN_EVIDENCE_VERSION_V2, PLUGIN_PROTOCOL_VERSION, PluginAnswer,
    PluginClaim, ProcessExecutionProfile, ProcessExecutionRecord, ProcessOutcome, ProcessProvider,
    UserContractWitnessChecker, VerificationRequestV2, VerificationTask, VerifierCapability,
    VerifierProvider, VerifierRegistry, WitnessChecker,
};
use serde_json::{Value, json};

use crate::plugin_verdicts::Answer;
use crate::providers::SelectedModule;

use qcore_verification::user_contract_replay::AdmittedReplay;
pub use qcore_verification::user_contract_replay::{SEMANTIC_PROFILE, checker_task};

/// What the `plugin_checks` sidecar section means, carried in it.
pub const MEANING: &str = "checker plugins attached to user contracts (card W45-USER-CONTRACT-PLUGINS, contract spec C11.1): each binding runs once, out of process, as a verified package, on an evidence-v2 task the core derives (one obligation per bound function, parameter_mode_respected for v1 claims or user_contract_body_modes for independent replay on operator-held C11); a plugin's Safe counts only with a certificate the registry issued from a trusted-core witness replay, and without one it is Pending (plugin-claim-uncertified); its Unsafe counts, provisionally, only with a witness a trusted-core counterexample checker validated, and without one it is Pending; a crash, timeout, quota breach, protocol error, mismatch or refuted evidence is Unknown; every function that applies a bound contract publishes the join of its own status and the binding's verdict (Safe < Pending < Unknown < Unsafe), and every unit the join of its functions'; nothing is erased (card W48-PLUGIN-VERDICT-PRESERVATION): each binding keeps the plugin's own answer (its proposal and diagnostics), each linked function its own status (host_status) and each link's answer, and each linked unit its own verdict and reason (host_verdict), so qcore_audit::plugin_verdicts recovers every contributor's verdict and reasons from a published row";

pub use qcore_contract::load_path_manifest::declared_functions;

/// Refuse a selected user module that declares a shipped function without an
/// explicit override, and record the overrides applied (the selection's
/// `user_load_path` record).
///
/// # Errors
///
/// A collision without an override.
pub fn check_overrides(
    manifest: &LoadPathManifest,
    extension: &LoadPathExtension,
    modules: &[SelectedModule],
) -> Result<Value, String> {
    let mut shipped = BTreeMap::<String, Vec<(String, String)>>::new();
    for name in &extension.shipped_crates {
        let Some(krate) = manifest.load_path.crate_named(name) else {
            continue;
        };
        for (module, text) in &krate.modules {
            for function in declared_functions(text) {
                shipped
                    .entry(function)
                    .or_default()
                    .push((name.clone(), module.clone()));
            }
        }
    }
    let mut applied = Vec::new();
    let mut used = BTreeSet::new();
    for module in modules
        .iter()
        .filter(|module| extension.user_crates.contains(&module.crate_name))
    {
        let text = &manifest
            .load_path
            .crate_named(&module.crate_name)
            .ok_or_else(|| format!("user crate `{}` is not on the load path", module.crate_name))?
            .modules[&module.module];
        let mut declared = declared_functions(text);
        // Included settings also carry the loader's exact parsed ABI table.
        if let Some(signatures) = manifest.provider_functions.get(&module.crate_name) {
            declared.extend(
                signatures
                    .iter()
                    .filter(|sig| sig.module == module.module)
                    .map(|sig| sig.function.clone()),
            );
        }
        for function in declared {
            let Some(owners) = shipped.get(&function) else {
                continue;
            };
            for (shipped_crate, shipped_module) in owners {
                let Some((index, record)) =
                    extension.overrides.iter().enumerate().find(|(_, record)| {
                        record.function == function
                            && record.user_crate == module.crate_name
                            && &record.shipped_crate == shipped_crate
                    })
                else {
                    return Err(format!(
                        "user contract `{function}` in `{}:{}` collides with the shipped contract \
                         in `{shipped_crate}:{shipped_module}`: a user contract never replaces a \
                         shipped one silently; rename it, or add an explicit override \
                         {{\"function\": \"{function}\", \"crate\": \"{}\", \"shipped_crate\": \
                         \"{shipped_crate}\", \"reason\": \"…\"}} to the user load path",
                        module.crate_name, module.module, module.crate_name
                    ));
                };
                used.insert(index);
                applied.push(json!({
                    "function": function,
                    "crate": record.user_crate,
                    "module": module.module,
                    "shipped_crate": shipped_crate,
                    "shipped_module": shipped_module,
                    "reason": record.reason,
                }));
            }
        }
    }
    let unused = extension
        .overrides
        .iter()
        .enumerate()
        .filter(|(index, _)| !used.contains(index))
        .map(|(_, record)| {
            json!({
                "function": record.function, "crate": record.user_crate,
                "shipped_crate": record.shipped_crate, "reason": record.reason,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "extends": extension.base,
        "extends_sha256": extension.base_sha256,
        "catalog_sha256": extension.catalog_sha256,
        "admissions": extension.admissions,
        "taint": manifest.taint,
        "user_crates": extension.user_crates,
        "overrides_applied": applied,
        "overrides_unused": unused,
        "checkers": extension.checkers.iter().map(|binding| {
            let mut entry = json!({
                "crate": binding.user_crate, "module": binding.module,
                "functions": binding.functions, "package": binding.package_spelling,
            });
            if let Some(profile) = &binding.execution_profile {
                entry["execution_profile"] = json!(profile);
            }
            entry
        }).collect::<Vec<_>>(),
        "rule": "a selected user module that declares (extern fn NAME, read lexically) a function a shipped crate declares is refused unless an override names the function, the user crate, the shipped crate and a reason; each applied override is listed here",
    }))
}

static USER_CONTRACT_WITNESS_CHECKER: UserContractWitnessChecker = UserContractWitnessChecker;

/// The trusted-core checkers a run may certify with.
///
/// Reviewed third-party bindings always use the built-in checker when
/// witnesses are enabled. An injected implementation cannot bypass body replay.
/// The default validator checks the binding of a user-contract v1 response.
/// It cannot certify a provider's assertion about a C body. A complete,
/// bound assertion stays Pending and mismatched evidence is Unknown.
#[derive(Clone, Copy)]
pub struct PluginCheckers<'a> {
    pub witness: Option<&'a (dyn WitnessChecker + Sync)>,
    pub counterexample: Option<&'a (dyn CounterexampleChecker + Sync)>,
}

impl Default for PluginCheckers<'_> {
    fn default() -> Self {
        Self {
            witness: Some(&USER_CONTRACT_WITNESS_CHECKER),
            counterexample: None,
        }
    }
}

impl PluginCheckers<'_> {
    /// No witness or counterexample checker.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            witness: None,
            counterexample: None,
        }
    }
}

/// One checker's verdict on one bound function's contract.
#[derive(Clone, Debug)]
struct Link {
    plugin: String,
    user_crate: String,
    module: String,
    /// What the plugin itself answered (card W48-PLUGIN-VERDICT-PRESERVATION).
    answer: Answer,
    /// The package's version and digest (null when it does not verify).
    package: Value,
    verdict: ReasonedVerdict,
    taint: TaintMask,
}

/// Every bound function's links, keyed by the function a contract declares.
#[derive(Clone, Debug, Default)]
pub struct PluginLinks {
    links: BTreeMap<String, Vec<Link>>,
}

impl PluginLinks {
    pub(crate) fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// Canonical JSON bytes for passing checker verdicts to isolated
    /// `--function-linker` Stage 1 workers.
    pub(crate) fn to_json_bytes(&self) -> Result<Vec<u8>, String> {
        #[derive(serde::Serialize)]
        struct WireLink<'a> {
            plugin: &'a str,
            user_crate: &'a str,
            module: &'a str,
            answer: &'a Answer,
            package: &'a Value,
            verdict: Verdict,
            reasons: &'a [VerdictReason],
            taint: &'a TaintMask,
        }
        let wire: BTreeMap<&str, Vec<WireLink<'_>>> = self
            .links
            .iter()
            .map(|(callee, links)| {
                (
                    callee.as_str(),
                    links
                        .iter()
                        .map(|link| WireLink {
                            plugin: &link.plugin,
                            user_crate: &link.user_crate,
                            module: &link.module,
                            answer: &link.answer,
                            package: &link.package,
                            verdict: link.verdict.verdict(),
                            reasons: link.verdict.reasons(),
                            taint: &link.taint,
                        })
                        .collect(),
                )
            })
            .collect();
        serde_json::to_vec(&wire).map_err(|error| format!("plugin links encode: {error}"))
    }

    /// Reconstruct [`PluginLinks`] from canonical JSON bytes through
    /// [`ReasonedVerdict`]'s checked constructors (fail-closed on any
    /// malformed verdict/reason pair).
    pub(crate) fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        use qcore_schemas::reason::ReasonCategory;
        use qcore_schemas::verdict::PendingReason;

        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct WireLink {
            plugin: String,
            user_crate: String,
            module: String,
            answer: Answer,
            package: Value,
            verdict: Verdict,
            reasons: Vec<VerdictReason>,
            taint: TaintMask,
        }

        fn rebuild_verdict(
            verdict: Verdict,
            reasons: Vec<VerdictReason>,
        ) -> Result<ReasonedVerdict, String> {
            match verdict {
                Verdict::Safe => {
                    if !reasons.is_empty() {
                        return Err("Safe plugin link cannot carry non-empty reasons".into());
                    }
                    Ok(ReasonedVerdict::safe())
                }
                Verdict::Pending => {
                    if reasons.is_empty() {
                        return Err("Pending plugin link missing reason".into());
                    }
                    let mut folded = ReasonedVerdict::safe();
                    for reason in reasons {
                        let cat: ReasonCategory = reason.code.parse().map_err(|_| {
                            format!("invalid Pending reason category `{}`", reason.code)
                        })?;
                        let pending = PendingReason::from_category(cat).ok_or_else(|| {
                            format!("non-pending reason category `{}`", reason.code)
                        })?;
                        folded = folded.join(ReasonedVerdict::pending(pending, reason.detail));
                    }
                    Ok(folded)
                }
                Verdict::Unknown => {
                    if reasons.is_empty() {
                        return Err("Unknown plugin link missing reason".into());
                    }
                    let mut folded = ReasonedVerdict::safe();
                    for reason in reasons {
                        let cat: ReasonCategory = reason.code.parse().map_err(|_| {
                            format!("invalid Unknown reason category `{}`", reason.code)
                        })?;
                        let part = if let Some(pending) = PendingReason::from_category(cat) {
                            ReasonedVerdict::pending(pending, reason.detail)
                        } else {
                            ReasonedVerdict::unknown(cat, reason.detail).map_err(|_| {
                                format!("invalid Unknown category `{}`", reason.code)
                            })?
                        };
                        folded = folded.join(part);
                    }
                    if folded.verdict() != Verdict::Unknown {
                        return Err("Unknown plugin link did not reconstruct as Unknown".into());
                    }
                    Ok(folded)
                }
                Verdict::Unsafe => {
                    if reasons.is_empty() {
                        return Err("Unsafe plugin link missing violation reason".into());
                    }
                    let mut folded = ReasonedVerdict::safe();
                    for reason in reasons {
                        let part = if let Ok(cat) = reason.code.parse::<ReasonCategory>() {
                            if let Some(pending) = PendingReason::from_category(cat) {
                                ReasonedVerdict::pending(pending, reason.detail)
                            } else {
                                ReasonedVerdict::unknown(cat, reason.detail).map_err(|_| {
                                    format!("invalid Unsafe-joined category `{}`", reason.code)
                                })?
                            }
                        } else {
                            ReasonedVerdict::violation(reason.code, reason.detail)
                        };
                        folded = folded.join(part);
                    }
                    if folded.verdict() != Verdict::Unsafe {
                        return Err("Unsafe plugin link did not reconstruct as Unsafe".into());
                    }
                    Ok(folded)
                }
            }
        }

        let wire: BTreeMap<String, Vec<WireLink>> = serde_json::from_slice(bytes)
            .map_err(|error| format!("plugin links decode: {error}"))?;
        let mut links = BTreeMap::new();
        for (callee, entries) in wire {
            let mut built = Vec::with_capacity(entries.len());
            for entry in entries {
                built.push(Link {
                    plugin: entry.plugin,
                    user_crate: entry.user_crate,
                    module: entry.module,
                    answer: entry.answer,
                    package: entry.package,
                    verdict: rebuild_verdict(entry.verdict, entry.reasons)?,
                    taint: entry.taint,
                });
            }
            links.insert(callee, built);
        }
        Ok(Self { links })
    }

    /// Compact JSON bytes for isolated `--function-linker` Stage 1 workers.
    ///
    /// Stage 1 workers only fold plugin verdicts into the unit gate (which
    /// reads each link's `verdict`, `taint`, and first deciding reason — never
    /// the full `answer.reasons` diagnostic list or `package` metadata).
    /// Stripping those fields shrinks multi-megabyte checker payloads by ~50x
    /// while preserving exact `verdict`, `taint`, and `reasons().first()`.
    pub(crate) fn to_worker_json_bytes(&self) -> Result<Vec<u8>, String> {
        use qcore_schemas::reason::ReasonCategory;
        use qcore_schemas::verdict::PendingReason;

        #[derive(serde::Serialize)]
        struct WireLink<'a> {
            plugin: &'a str,
            user_crate: &'a str,
            module: &'a str,
            answer: Answer,
            package: Value,
            verdict: Verdict,
            reasons: Vec<VerdictReason>,
            taint: &'a TaintMask,
        }

        fn minimal_reasons(verdict: Verdict, reasons: &[VerdictReason]) -> Vec<VerdictReason> {
            if verdict == Verdict::Safe || reasons.is_empty() {
                return Vec::new();
            }
            let first = reasons[0].clone();
            let reason_verdict =
                |reason: &VerdictReason| match reason.code.parse::<ReasonCategory>() {
                    Ok(cat) => {
                        if PendingReason::from_category(cat).is_some() {
                            Verdict::Pending
                        } else {
                            Verdict::Unknown
                        }
                    }
                    Err(_) => Verdict::Unsafe,
                };
            if reason_verdict(&first) == verdict {
                return vec![first];
            }
            let mut out = vec![first];
            if let Some(deciding) = reasons
                .iter()
                .skip(1)
                .find(|r| reason_verdict(r) == verdict)
            {
                out.push(deciding.clone());
            } else {
                // Fallback: keep all reasons so `rebuild_verdict` never fails.
                return reasons.to_vec();
            }
            out
        }

        let wire: BTreeMap<&str, Vec<WireLink<'_>>> = self
            .links
            .iter()
            .map(|(callee, links)| {
                (
                    callee.as_str(),
                    links
                        .iter()
                        .map(|link| WireLink {
                            plugin: &link.plugin,
                            user_crate: &link.user_crate,
                            module: &link.module,
                            answer: Answer {
                                proposed: link.answer.proposed.clone(),
                                claim: link.answer.claim.clone(),
                                code: link.answer.code.clone(),
                                reasons: Vec::new(),
                                taint: link.answer.taint.clone(),
                            },
                            package: Value::Null,
                            verdict: link.verdict.verdict(),
                            reasons: minimal_reasons(
                                link.verdict.verdict(),
                                link.verdict.reasons(),
                            ),
                            taint: &link.taint,
                        })
                        .collect(),
                )
            })
            .collect();
        serde_json::to_vec(&wire).map_err(|error| format!("plugin links worker encode: {error}"))
    }

    /// SHA-256 digest of these checker links for Stage 1 `.qc` cache keying.
    pub(crate) fn digest(&self) -> Result<String, String> {
        Ok(qcore_schemas::sha256_hex(&self.to_json_bytes()?))
    }
}

/// The run's checker results: the links the report folds, and the sidecar
/// section.
pub struct PluginRun {
    pub links: Arc<PluginLinks>,
    pub section: Value,
}

/// The evidence-v2 request for `task` to `plugin`.
#[must_use]
pub fn checker_request(
    plugin: &qcore_verifier_host::PluginId,
    task: &VerificationTask,
) -> VerificationRequestV2 {
    let digest = task.task_digest();
    VerificationRequestV2 {
        protocol_version: PLUGIN_PROTOCOL_VERSION,
        evidence_version: PLUGIN_EVIDENCE_VERSION_V2,
        request_id: format!("{plugin}:{}", &digest[..16]),
        plugin_id: plugin.clone(),
        capability: VerifierCapability::ResourceContracts,
        target: task.target.clone(),
        unit: task.unit.clone(),
        facts: Vec::new(),
        assumptions: task.assumptions.clone(),
        task_digest: digest,
        obligations: task.obligations.clone(),
        source_effect: None,
        counter_effect: None,
        reactor_program: None,
        teardown_source: None,
        call_use_source: None,
        cleanup_replay_source: None,
        composition_source: None,
    }
}

/// A failure before any answer was read: no proposal, no plugin diagnostics.
fn unanswered(claim: PluginClaim) -> PluginAnswer {
    PluginAnswer {
        proposed: None,
        diagnostics: Vec::new(),
        claim,
        taint: TaintMask::empty(),
    }
}

/// A missing approval on either side must never downgrade an admitted
/// binding to the execution path used by trusted operator settings.
fn matches_approval(
    binding: &CheckerBinding,
    admission: Option<&ProviderAdmission>,
    catalog_sha256: &str,
    provider: &ProcessProvider,
) -> bool {
    match (admission, &binding.approved) {
        (None, None) => binding.replay.is_none(),
        (Some(pin), Some(approved)) => {
            pin.publisher.is_some()
                && pin.owner == binding.user_crate
                && pin.version == binding.crate_version
                && pin.modules_sha256.get(&binding.module) == Some(&binding.module_sha256)
                && pin.packages.get(&binding.package_spelling) == Some(approved)
                && approved == &CheckerIdentity::of(provider.manifest())
                && binding
                    .replay
                    .as_ref()
                    .is_none_or(|body| body.catalog_sha256() == catalog_sha256)
        }
        _ => false,
    }
}

/// Convert a binding's optional `execution_profile` and `confinement` into a
/// validated [`ExecutionPolicy`], failing closed on unknown profiles, invalid
/// confinement, or any attempt to downgrade an admitted external release
/// (card W45-PLUGIN-EXECUTION-PROFILE).
fn resolve_binding_policy(
    binding: &CheckerBinding,
    admission: Option<&ProviderAdmission>,
    fallback: &ExecutionPolicy,
) -> Result<ExecutionPolicy, ExecutionPolicyError> {
    let confinement = binding
        .confinement
        .as_ref()
        .map(to_confinement_selection)
        .transpose()?;
    ExecutionPolicy::resolve_for_binding(
        binding.execution_profile.as_deref(),
        confinement,
        fallback,
        admission.is_some(),
    )
}

fn to_confinement_selection(
    conf: &BindingConfinement,
) -> Result<ConfinementSelection, ExecutionPolicyError> {
    let base = match conf.base.as_deref() {
        None => ConfinementBase::None,
        Some(raw) => ConfinementBase::parse(raw)
            .ok_or_else(|| ExecutionPolicyError::UnknownConfinementBase(raw.to_owned()))?,
    };
    Ok(ConfinementSelection {
        base,
        read_execute: conf.read_execute.clone(),
        read_only: conf.read_only.clone(),
        read_write: conf.read_write.clone(),
    })
}

/// Keep checkpoint evidence stable across runs. A requested policy or a
/// failed spawn is insufficient to accept an answer.
fn record_isolation(
    record: Option<&ProcessExecutionRecord>,
    required_profile: ProcessExecutionProfile,
    answer: &mut PluginAnswer,
) -> Value {
    let limits = record.and_then(|r| r.enforced.as_ref());
    let confinement = limits.and_then(|l| l.confinement.as_ref());
    let completed = record
        .is_some_and(|r| r.outcome == ProcessOutcome::Completed && r.profile == required_profile);
    if answer.proposed.is_some() && (!completed || confinement.is_none()) {
        answer.claim = PluginClaim::Failure {
            code: "QP006".into(),
            reason: format!("missing enforcement receipt for `{required_profile}` checker"),
        };
    }
    json!({
        "outcome": record.map(|r| r.outcome),
        "filesystem": confinement.map(|c| &c.filesystem_mechanism),
        "landlock_abi": confinement.map(|c| c.landlock_abi),
        "network": confinement.map(|c| &c.network_mechanism),
        "rlimits": limits.map(|l| &l.rlimits),
    })
}

/// Run every checker binding of a user load path once and classify each
/// answer. `None` when there is no binding.
#[must_use]
pub fn run(
    extension: Option<&LoadPathExtension>,
    checkers: PluginCheckers<'_>,
) -> Option<PluginRun> {
    run_with_policy(extension, checkers, &ExecutionPolicy::default())
}

/// Run every checker binding of a user load path once under `policy` for
/// non-admitted checkers, and mandatory `linux-admitted-v1` isolation for
/// operator-admitted checkers.
///
/// An invalid `policy` or an unavailable confinement mechanism fails closed
/// (`QP006`, `Unknown`) before spawning any checker process.
#[must_use]
pub fn run_with_policy(
    extension: Option<&LoadPathExtension>,
    checkers: PluginCheckers<'_>,
    policy: &ExecutionPolicy,
) -> Option<PluginRun> {
    let extension = extension.filter(|extension| !extension.checkers.is_empty())?;
    let mut links = PluginLinks::default();
    let mut rows = Vec::new();
    let mut counts = BTreeMap::<&'static str, u64>::new();
    for verdict in Verdict::ALL {
        counts.insert(verdict.as_str(), 0);
    }
    for binding in &extension.checkers {
        let task = checker_task(binding);
        let admission = extension.admissions.get(&binding.user_crate);
        let mut row = json!({
            "crate": binding.user_crate,
            "module": binding.module,
            "module_sha256": binding.module_sha256,
            "functions": binding.functions,
            "package": binding.package_spelling,
            "task_digest": task.task_digest(),
        });
        // The package identity a plugin component's provenance names; null
        // for a package that does not verify.
        let mut package = json!({"version": null, "digest": null});
        let (plugin, answer) = match ProcessProvider::from_package(&binding.package) {
            Err(error) => (
                binding.package_spelling.clone(),
                unanswered(PluginClaim::Failure {
                    code: "package".into(),
                    reason: format!("the checker package does not verify: {error}"),
                }),
            ),
            Ok(provider)
                if !matches_approval(binding, admission, &extension.catalog_sha256, &provider) =>
            {
                (
                    binding.package_spelling.clone(),
                    unanswered(PluginClaim::Failure {
                        code: "package".into(),
                        reason: "verified package differs from the approved checker identity"
                            .into(),
                    }),
                )
            }
            Ok(provider) => {
                let configured =
                    resolve_binding_policy(binding, admission, policy).and_then(|resolved| {
                        if let Some(pin) = admission {
                            row["publisher"] = json!(pin.publisher);
                            Ok(provider.with_admitted_isolation())
                        } else {
                            resolved.apply(provider)
                        }
                    });
                match configured {
                    Err(error) => (
                        binding.package_spelling.clone(),
                        unanswered(PluginClaim::Failure {
                            code: "QP006".into(),
                            reason: format!("execution policy refused checker: {error}"),
                        }),
                    ),
                    Ok(provider) => {
                        let provider = Arc::new(provider);
                        let manifest = provider.manifest().clone();
                        row["plugin_id"] = json!(manifest.plugin_id);
                        row["package_digest"] = json!(manifest.package_digest);
                        package = json!({
                            "version": manifest.package_version,
                            "digest": manifest.package_digest,
                        });
                        row["execution_profile"] = json!(provider.execution_profile().to_string());
                        row["limits"] = json!({
                            "timeout_ms": manifest.limits.timeout_ms,
                            "memory_bytes": manifest.limits.memory_bytes,
                            "output_bytes": manifest.limits.output_bytes,
                        });
                        let replay = AdmittedReplay::new(binding);
                        let checker = checkers.witness.map(|existing| -> &dyn WitnessChecker {
                            if binding.approved.is_some() {
                                &replay
                            } else {
                                existing
                            }
                        });
                        let require_confinement =
                            admission.is_some() || provider.execution_profile().confines();
                        let mut registry = if require_confinement {
                            VerifierRegistry::requiring_confinement()
                        } else {
                            VerifierRegistry::default()
                        };
                        let mut answer = match registry.register(provider.clone()) {
                            Ok(()) => registry.verify_plugin_answer(
                                &checker_request(&manifest.plugin_id, &task),
                                &task,
                                checker,
                                checkers
                                    .counterexample
                                    .map(|checker| checker as &dyn CounterexampleChecker),
                            ),
                            Err(error) => unanswered(PluginClaim::Failure {
                                code: "registry".into(),
                                reason: error.to_string(),
                            }),
                        };
                        if require_confinement {
                            let required_profile = if admission.is_some() {
                                ProcessExecutionProfile::LinuxAdmittedV1
                            } else {
                                provider.execution_profile()
                            };
                            row["isolation"] = record_isolation(
                                provider.last_execution().as_ref(),
                                required_profile,
                                &mut answer,
                            );
                        } else if provider.execution_profile()
                            == ProcessExecutionProfile::LinuxRlimitV1
                        {
                            let record = provider.last_execution();
                            let enforced = record.as_ref().and_then(|r| r.enforced.as_ref());
                            let completed = record.as_ref().is_some_and(|r| {
                                r.outcome == ProcessOutcome::Completed
                                    && r.profile == ProcessExecutionProfile::LinuxRlimitV1
                            });
                            if answer.proposed.is_some() && (!completed || enforced.is_none()) {
                                answer.claim = PluginClaim::Failure {
                                    code: "QP006".into(),
                                    reason: "missing enforcement receipt for `linux-rlimit-v1` \
                                             checker"
                                        .into(),
                                };
                            }
                            row["rlimits"] = json!(enforced.map(|l| &l.rlimits));
                        }
                        (manifest.plugin_id.to_string(), answer)
                    }
                }
            }
        };
        if let Some(held) = &binding.replay {
            row["replay"] = json!({
                "source": held.pin(),
                "task": task,
                "scope": "operator-linked implementation, anonymous C11, one path per function, resource modes only",
            });
            if let PluginClaim::CertifiedSafe(certificate) = &answer.claim {
                row["replay"]["witness"] = json!(certificate.witness());
            }
        }
        let verdict = answer.claim.verdict(&plugin);
        let taint = answer.taint.join(&binding.taint);
        let answer = Answer::of_checker(&answer);
        *counts.entry(verdict.verdict().as_str()).or_default() += 1;
        row["claim"] = json!(answer.claim);
        row["code"] = json!(answer.code);
        row["verdict"] = json!(verdict.verdict());
        row["reasons"] = json!(verdict.reasons());
        // Card W48-PLUGIN-VERDICT-PRESERVATION: what the plugin itself said.
        row["answer"] = json!(answer);
        if taint.is_tainted() {
            row["taint"] = json!(taint);
        }
        rows.push(row);
        for function in &binding.functions {
            links.links.entry(function.clone()).or_default().push(Link {
                plugin: plugin.clone(),
                user_crate: binding.user_crate.clone(),
                module: binding.module.clone(),
                answer: answer.clone(),
                package: package.clone(),
                verdict: verdict.clone(),
                taint: taint.clone(),
            });
        }
    }
    let mut section = json!({
        "schema_version": 1,
        "meaning": MEANING,
        "bindings": rows,
        "counts": counts,
    });
    if !extension.admissions.is_empty() {
        // This section is hashed into checkpoint identity. A new approval
        // must invalidate a cached result even for the same plugin answer.
        section["catalog_sha256"] = json!(extension.catalog_sha256);
    }
    Some(PluginRun {
        links: Arc::new(links),
        section,
    })
}

/// The named reason a route that runs no checker binding refuses a user load
/// path carrying one (card CONFIGURED-ROUTE-PLUGIN-BINDINGS).
pub const UNRUN_BINDINGS: &str = "checker-bindings-not-run";

/// Card **CONFIGURED-ROUTE-PLUGIN-BINDINGS**: refuse, before any work, a
/// contract manifest whose load path carries a checker binding, on a route
/// that loads the manifest without running bindings (the pinned corpus
/// route, whose group checkpoints carry no checker links). Loading it would
/// publish a bound user contract's caller from the host's analysis alone,
/// possibly `Safe`, where `current`, `contracts` and the configured route
/// publish the binding's verdict joined in (`Pending` at most for an
/// uncertified claim, rules 10h and 53). A schema-1 manifest, and one naming
/// the shipped load path (which carries no binding), pass.
///
/// # Errors
///
/// The refusal, or any error the manifest loader reports for the manifest
/// or its load path.
pub fn refuse_unrun_bindings(route: &str, manifest: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(manifest)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    let load_path =
        qcore_contract::contract_loader::resource_contract_manifest_load_path(manifest, &text)?;
    let Some(extension) = load_path
        .and_then(|load_path| load_path.extension)
        .filter(|extension| !extension.checkers.is_empty())
    else {
        return Ok(());
    };
    let bound = extension
        .checkers
        .iter()
        .map(|binding| format!("{}:{}", binding.user_crate, binding.module))
        .collect::<Vec<_>>();
    Err(format!(
        "{UNRUN_BINDINGS}: the {route} route runs no checker binding, and the contract manifest \
         {} names a user load path whose checkers bind {}; its contracts would be published \
         without their checkers' verdicts (Unknown, refused). Run the selection on \
         `quirin-audit current`, `contracts` or a configuration, which run the bindings",
        manifest.display(),
        bound.join(", ")
    ))
}

/// The console tally of a [`PluginRun`]'s section.
#[must_use]
pub fn tally(section: &Value) -> String {
    let count = |key: &str| section["counts"][key].as_u64().unwrap_or_default();
    format!(
        "checker plugins: {} binding(s): {} Safe / {} Pending / {} Unknown / {} provisional Unsafe",
        section["bindings"].as_array().map_or(0, Vec::len),
        count("Safe"),
        count("Pending"),
        count("Unknown"),
        count("Unsafe"),
    )
}

/// The contracted callees a function actually applied during CFG transfer
/// (card **W45-PLUGIN-LINK-CFG-PREMISE**).
#[must_use]
pub fn applied_contracts(function: &LegacyFunctionSummary) -> BTreeSet<String> {
    function.applied_contracts.clone()
}

/// One `plugin_links` entry of a function row.
fn link_entry(callee: &str, link: &Link) -> Value {
    json!({
        "callee": callee,
        "plugin": link.plugin,
        "crate": link.user_crate,
        "module": link.module,
        "answer": link.answer,
        "package": link.package,
        "verdict": link.verdict.verdict(),
        "reasons": link.verdict.reasons(),
    })
}

/// Merge a monotonic [`TaintMask`] into a JSON row's `"taint"` field.
/// Untainted rows are left completely untouched.
fn merge_row_taint(row: &mut Value, added: &TaintMask) {
    if !added.is_tainted() {
        return;
    }
    let existing: TaintMask = row
        .get("taint")
        .and_then(|val| serde_json::from_value(val.clone()).ok())
        .unwrap_or_default();
    let merged = existing.join(added);
    if merged.is_tainted() {
        row["taint"] = json!(merged);
    }
}

/// Read a function row's status as a four-value verdict
/// (card `PENDING-UNTYPED-OUTSIDE-REASONEDVERDICT`, §L21.2): `"Pending"` is
/// preserved only when backed by a closed human-resolvable [`PendingReason`]
/// in `reason_code`, `plugin_links`, or a held-call diagnostic; otherwise it
/// fails closed to `Unknown`.
fn function_row_verdict(function_row: &Value) -> Option<Verdict> {
    use qcore_schemas::verdict::PendingReason;

    let status = function_row["status"].as_str()?;
    match status.parse::<Verdict>().ok()? {
        Verdict::Pending => {
            let has_reason = function_row["reason_code"]
                .as_str()
                .and_then(PendingReason::from_code)
                .is_some()
                || function_row["plugin_links"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|link| link["reasons"].as_array().into_iter().flatten())
                    .filter_map(|reason| reason["code"].as_str())
                    .any(|code| PendingReason::from_code(code).is_some())
                || function_row["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|diag| diag["description"].as_str())
                    .any(|desc| {
                        qcore_c_gateway::legacy_c::verdict::held_call_pending_reason(desc).is_some()
                    });
            Some(if has_reason {
                Verdict::Pending
            } else {
                Verdict::Unknown
            })
        }
        other => Some(other),
    }
}

/// Fold the checker links of every bound declaration a just-annotated unit
/// row's functions rest on (`contract_dependencies.declarations`, rule 13f)
/// and [`fold_unit`] did not link: a contracted call the analysis admits
/// without a `ContractCall` node still applies its contract, so its binding's
/// verdict joins the function's status exactly as a linked one does (card
/// **OPENSSL-PROVIDER-REMAINING-CALLEES**). Only raises; a row with nothing
/// new to link is left untouched.
pub(crate) fn fold_dependencies(links: &PluginLinks, row: &mut Value) {
    if links.is_empty() {
        return;
    }
    let Some(unit_verdict) = row["status"]
        .as_str()
        .and_then(|status| Verdict::from_status_with_reason(status, row["reason_code"].as_str()))
    else {
        return;
    };
    let mut joined = unit_verdict;
    let mut unit_taint = TaintMask::empty();
    let mut link_reasons: Vec<(Verdict, VerdictReason)> = Vec::new();
    let mut linked_any = false;
    for function_row in row["functions"].as_array_mut().into_iter().flatten() {
        let Some(own) = function_row_verdict(function_row) else {
            continue;
        };
        let linked = function_row["plugin_links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["callee"].as_str().map(str::to_owned))
            .collect::<BTreeSet<_>>();
        let rested = function_row["contract_dependencies"]["declarations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|callee| !linked.contains(*callee))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        let function_links: Vec<(&String, &Link)> = rested
            .iter()
            .filter_map(|callee| links.links.get(callee).map(|links| (callee, links)))
            .flat_map(|(callee, links)| links.iter().map(move |link| (callee, link)))
            .collect();
        if function_links.is_empty() {
            continue;
        }
        linked_any = true;
        let folded = function_links.iter().fold(own, |verdict, (_, link)| {
            verdict.join(link.verdict.verdict())
        });
        let fn_taint = function_links
            .iter()
            .fold(TaintMask::empty(), |mask, (_, link)| mask.join(&link.taint));
        if function_row.get("host_status").is_none() {
            function_row["host_status"] = json!(own.as_str());
        }
        function_row["status"] = json!(folded.as_str());
        merge_row_taint(function_row, &fn_taint);
        unit_taint = unit_taint.join(&fn_taint);
        let mut entries = function_row["plugin_links"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        entries.extend(
            function_links
                .iter()
                .map(|(callee, link)| link_entry(callee, link)),
        );
        function_row["plugin_links"] = entries.into();
        for (_, link) in &function_links {
            if let Some(reason) = link.verdict.reasons().first() {
                link_reasons.push((link.verdict.verdict(), reason.clone()));
            }
        }
        joined = joined.join(folded);
    }
    if !linked_any {
        return;
    }
    merge_row_taint(row, &unit_taint);
    if row.get("host_verdict").is_none() {
        row["host_verdict"] = json!({
            "status": unit_verdict.as_str(),
            "reason": row["reason"].clone(),
            "reason_code": row["reason_code"].clone(),
        });
    }
    if joined != unit_verdict {
        row["status"] = json!(joined.as_str());
        if let Some((_, reason)) = link_reasons.iter().find(|(verdict, _)| *verdict == joined) {
            row["reason"] = json!(reason.detail);
            row["reason_code"] = crate::report::reason_code_value(reason.code.parse().ok());
        }
    }
}

/// Fold the checker links into one just-recorded unit row: each function's
/// status becomes the join of its own and the links of every contract it
/// applies, and the unit's the join of its own and its functions'. A row
/// with no linked callee is left untouched.
pub(crate) fn fold_unit(
    links: &PluginLinks,
    row: &mut Value,
    result: &Result<UnrestrictedLegacyResult, LegacyCError>,
) {
    if links.is_empty() {
        return;
    }
    let summary = match result {
        Ok(UnrestrictedLegacyResult::Safe(certificate)) => &certificate.summary,
        Ok(UnrestrictedLegacyResult::Unsafe(summary)) => summary,
        Ok(UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }) => summary,
        _ => return,
    };
    let Some(unit_verdict) = row["status"]
        .as_str()
        .and_then(|status| Verdict::from_status_with_reason(status, row["reason_code"].as_str()))
    else {
        return;
    };
    let mut joined = unit_verdict;
    let mut unit_taint = TaintMask::empty();
    // Each link's value with its first reason, in row order.
    let mut link_reasons: Vec<(Verdict, VerdictReason)> = Vec::new();
    let mut linked_any = false;
    for function_row in row["functions"].as_array_mut().into_iter().flatten() {
        let Some(name) = function_row["function"].as_str() else {
            continue;
        };
        let Some(function) = summary.functions.get(name) else {
            continue;
        };
        let applied = applied_contracts(function);
        let function_links: Vec<(&String, &Link)> = applied
            .iter()
            .filter_map(|callee| links.links.get(callee).map(|links| (callee, links)))
            .flat_map(|(callee, links)| links.iter().map(move |link| (callee, link)))
            .collect();
        if function_links.is_empty() {
            continue;
        }
        linked_any = true;
        let own = function.status.verdict();
        let folded = function_links.iter().fold(own, |verdict, (_, link)| {
            verdict.join(link.verdict.verdict())
        });
        let fn_taint = function_links
            .iter()
            .fold(TaintMask::empty(), |mask, (_, link)| mask.join(&link.taint));
        function_row["status"] = json!(folded.as_str());
        merge_row_taint(function_row, &fn_taint);
        unit_taint = unit_taint.join(&fn_taint);
        // Card W48-PLUGIN-VERDICT-PRESERVATION: the function's own status,
        // which the fold overwrites, and each plugin's own answer.
        function_row["host_status"] = json!(own.as_str());
        function_row["plugin_links"] = function_links
            .iter()
            .map(|(callee, link)| link_entry(callee, link))
            .collect::<Vec<_>>()
            .into();
        for (_, link) in &function_links {
            if let Some(reason) = link.verdict.reasons().first() {
                link_reasons.push((link.verdict.verdict(), reason.clone()));
            }
        }
        joined = joined.join(folded);
    }
    if !linked_any {
        return;
    }
    merge_row_taint(row, &unit_taint);
    // Card W48-PLUGIN-VERDICT-PRESERVATION: the unit's own verdict and
    // reason, before any link raised them.
    row["host_verdict"] = json!({
        "status": unit_verdict.as_str(),
        "reason": row["reason"].clone(),
        "reason_code": row["reason_code"].clone(),
    });
    if joined != unit_verdict {
        row["status"] = json!(joined.as_str());
        // The reason is the deciding link's, with the code that link's
        // classification typed — never a lower link's or the host's lower
        // reason, which would name a `Pending` cause on an `Unknown` row.
        if let Some((_, reason)) = link_reasons.iter().find(|(verdict, _)| *verdict == joined) {
            row["reason"] = json!(reason.detail);
            row["reason_code"] = crate::report::reason_code_value(reason.code.parse().ok());
        }
    }
}
