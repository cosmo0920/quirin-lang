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

//! CONF-09 (CONF-OBLIGATION-AUDITS): the E01 inventory audit (E01-F2) and
//! the E02 mutation matrix (E02-F1) for the CMetrics unit-result Boolean-field
//! capability (`qcore.c_boolean_field_contract.v3`).
//!
//! The capability is imported exactly as the configured `cmetrics-counter`
//! profile imports it: the profile's `cmt_counter.allow_reset` Boolean model,
//! the shipped `counter_reset.qv` contract, and the shared source-projection
//! rules. Each test is one or more rows of
//! `docs/reports/conf-09-conf-obligation-audits/matrix.json`; rows the v3
//! tests in `source_effect.rs` already pin are cited there.
//!
//! Every "reject" means the proposal is refused and the obligation stays
//! `Unknown`. Nothing here promotes anything.

use qcore_c_gateway::boolean_source::{
    ChunkSourceResult, ChunkSourceSummary, import_chunk_source_with_profile,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::profile_loader::load_profile_directory;
use qcore_schemas::chunk_summary::{BooleanFieldContractWitness, BooleanFieldResult};
use qcore_schemas::plugin::*;
use qcore_schemas::{SemanticWitness, sha256_hex};
use qcore_verification::source_effect::BooleanFieldSourceTask;
use qcore_verifier_host::{
    ProviderFailure, VerificationOutcome, VerifierProvider, VerifierRegistry, WitnessChecker,
    compose_verification, compose_verification_with_inventory,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

const RULES: &str = include_str!(
    "../../../providers/quirin-provider-shared/contracts/library/source_projection.qv"
);
const CONTRACT: &str =
    include_str!("../../../providers/quirin-provider-cmetrics/contracts/cmetrics/counter_reset.qv");

const RECORD: &str = "struct cmt_counter {int allow_reset; int untouched;};";

/// The configured route's own fixture body (`composed_five_providers.rs`).
const BODY: &str = "if (counter->allow_reset) {return;} counter->allow_reset=1;";

fn source_with(body: &str) -> String {
    format!("{RECORD} void cmt_counter_allow_reset(struct cmt_counter *counter) {{ {body} }}")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent unit-result audit: {reason}");
            false
        }
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn imports_with(source: &str, definitions: Vec<String>) -> Vec<ChunkSourceResult> {
    let profile = load_profile_directory(&root().join("contract/profiles/cmetrics-counter"))
        .expect("the CMetrics analysis profile loads");
    import_chunk_source_with_profile(
        &C11TranslationUnit {
            source,
            definitions,
            ..Default::default()
        },
        &profile.pin_for("cmetrics").expect("pinned").git_commit,
        &profile,
        &["cmetrics"],
        &[],
        RULES,
    )
    .expect("the CMetrics unit source imports")
}

fn imports(source: &str) -> Vec<ChunkSourceResult> {
    imports_with(source, Vec::new())
}

fn summaries(source: &str) -> BTreeMap<String, ChunkSourceSummary> {
    imports(source)
        .into_iter()
        .filter_map(|result| match result {
            ChunkSourceResult::Summary(summary) => Some((summary.function().to_owned(), *summary)),
            ChunkSourceResult::Unknown { .. } => None,
        })
        .collect()
}

fn checked(source: &str) -> ChunkSourceSummary {
    let mut results = imports(source);
    assert_eq!(results.len(), 1, "{source}");
    match results.remove(0) {
        ChunkSourceResult::Summary(summary) => *summary,
        ChunkSourceResult::Unknown { reason, .. } => panic!("expected a summary: {reason}"),
    }
}

fn target(summary: &ChunkSourceSummary) -> TargetProfile {
    TargetProfile {
        library: "cmetrics".into(),
        revision: summary.source_revision().into(),
        profile: qcore_verification::source_effect::semantic_profile_for(summary).into(),
        dialect: "c11".into(),
        platform: std::env::consts::OS.into(),
        backend: "native".into(),
    }
}

fn derive(summary: &ChunkSourceSummary, contract: &str) -> BooleanFieldSourceTask {
    BooleanFieldSourceTask::derive(summary, "cmt_counter.c", contract, target(summary))
        .expect("the unit-result task derives")
}

fn witness_of(replay: &BooleanFieldSourceTask, summary: &ChunkSourceSummary) -> SemanticWitness {
    SemanticWitness::BooleanFieldContract(Box::new(BooleanFieldContractWitness {
        task_digest: replay.task().task_digest(),
        summary: (**summary).clone(),
    }))
}

/// The shipped contract re-stated for a second function of the same model.
fn pair_contract() -> String {
    let second = CONTRACT
        .split_once("extern fn")
        .map(|(_, rest)| format!("extern fn{rest}"))
        .unwrap()
        .replace("cmt_counter_allow_reset(", "cmt_counter_force_reset(");
    format!("{CONTRACT}\n{second}")
}

/// Two functions of one translation unit. Both set the field and both satisfy
/// `field == 1`, through different paths.
fn pair_source() -> String {
    format!(
        "{RECORD} void cmt_counter_allow_reset(struct cmt_counter *counter) {{ {BODY} }} \
         void cmt_counter_force_reset(struct cmt_counter *counter) {{ counter->allow_reset=1; }}"
    )
}

// ---------------------------------------------------------------------------
// Registry plumbing
// ---------------------------------------------------------------------------

const PLUGIN: &str = "qcore.conf09_unit_result";

type Answer = Box<dyn Fn(&VerificationRequestV2) -> VerificationResponseV2 + Send + Sync>;
type LegacyAnswer = Box<dyn Fn(&VerificationRequest) -> VerificationResponse + Send + Sync>;

struct Scripted {
    manifest: PluginManifest,
    answer: Answer,
    legacy: Option<LegacyAnswer>,
}

impl VerifierProvider for Scripted {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }
    fn verify(
        &self,
        request: &VerificationRequest,
    ) -> Result<VerificationResponse, ProviderFailure> {
        match &self.legacy {
            Some(answer) => Ok(answer(request)),
            None => Err(ProviderFailure::Protocol(
                "fixture speaks evidence v2".into(),
            )),
        }
    }
    fn verify_v2(
        &self,
        request: &VerificationRequestV2,
    ) -> Result<VerificationResponseV2, ProviderFailure> {
        Ok((self.answer)(request))
    }
}

fn manifest(target: &TargetProfile, evidence: &[u16]) -> PluginManifest {
    PluginManifest {
        plugin_id: PluginId::new(PLUGIN).unwrap(),
        package_version: "0.1.0".into(),
        protocol_versions: BTreeSet::from([1]),
        evidence_versions: evidence.iter().copied().collect(),
        entrypoint: PluginEntrypoint::BuiltIn,
        package_digest: format!("builtin:{PLUGIN}"),
        targets: vec![SupportedTarget {
            library: target.library.clone(),
            revisions: BTreeSet::from([target.revision.clone()]),
            profiles: BTreeSet::from([target.profile.clone()]),
            dialects: BTreeSet::from([target.dialect.clone()]),
            platforms: BTreeSet::from([target.platform.clone()]),
            backends: BTreeSet::from([target.backend.clone()]),
        }],
        capabilities: BTreeSet::from([VerifierCapability::ResourceContracts]),
        required_foreign_summaries: BTreeSet::new(),
        required_observation_hooks: BTreeSet::new(),
        filesystem_inputs: BTreeSet::new(),
        network_access: false,
        limits: PluginLimits {
            timeout_ms: 1_000,
            memory_bytes: 1 << 20,
            output_bytes: 1 << 16,
            additional: BTreeMap::new(),
        },
        trust_class: PluginTrustClass::ThirdParty,
        certificate_checker: "qcore.boolean_field_contract.v2".into(),
        lean_theorem_family: "QCore.BooleanFieldContract".into(),
    }
}

fn safe_with(
    request: &VerificationRequestV2,
    coverage: BTreeSet<String>,
    witness: SemanticWitness,
) -> VerificationResponseV2 {
    VerificationResponseV2 {
        protocol_version: request.protocol_version,
        request_id: request.request_id.clone(),
        plugin_id: request.plugin_id.clone(),
        verdict: ProposedVerdict::Safe,
        diagnostics: Vec::new(),
        taint: Default::default(),
        evidence: Some(ProposedEvidenceV2 {
            evidence_version: request.evidence_version,
            unit: request.unit.clone(),
            capability: request.capability,
            coverage,
            assumptions_used: request.assumptions.clone(),
            reproducibility: Reproducibility {
                provider_version: "0.1.0".into(),
                package_digest: format!("builtin:{PLUGIN}"),
                deterministic: true,
            },
            witness,
        }),
    }
}

fn honest_response(
    request: &VerificationRequestV2,
    witness: SemanticWitness,
) -> VerificationResponseV2 {
    let coverage = request
        .obligations
        .iter()
        .map(|obligation| obligation.obligation_id.clone())
        .collect();
    safe_with(request, coverage, witness)
}

fn registry_with(target: &TargetProfile, evidence: &[u16], answer: Answer) -> VerifierRegistry {
    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(Scripted {
            manifest: manifest(target, evidence),
            answer,
            legacy: None,
        }))
        .unwrap();
    registry
}

/// Dispatch one replay with the honest witness, then `mutate` the response.
fn dispatch(
    replay: &BooleanFieldSourceTask,
    witness: SemanticWitness,
    mutate: impl Fn(&mut VerificationResponseV2) + Send + Sync + 'static,
) -> VerificationOutcome {
    registry_with(
        &replay.task().target,
        &[1, 2],
        Box::new(move |request| {
            let mut response = honest_response(request, witness.clone());
            mutate(&mut response);
            response
        }),
    )
    .verify_v2(
        &replay.request(PluginId::new(PLUGIN).unwrap()),
        replay.task(),
        Some(replay),
    )
}

fn codes(outcome: &VerificationOutcome) -> Vec<String> {
    outcome
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

fn assert_refused(label: &str, outcome: &VerificationOutcome, code: &str) {
    assert_eq!(outcome.verdict, ProposedVerdict::Unknown, "{label}");
    assert!(outcome.certificate.is_none(), "{label}");
    assert!(
        codes(outcome).iter().any(|actual| actual == code),
        "{label}: expected {code}, got {:?}",
        outcome.diagnostics
    );
}

// ---------------------------------------------------------------------------
// E01-F2: the unit-result obligation inventory
// ---------------------------------------------------------------------------

/// Rows 1.1 – 1.3. The configured fixture imports as one unit-result summary
/// with two prestates and derives exactly one `BooleanFieldContract`
/// obligation scoped to the function, under the v3 profile and the v3
/// assumption set (`field_is_boolean` replaces `busy`/`lock_is_boolean`).
#[test]
fn e01_f2_the_capability_derives_exactly_one_scoped_obligation_per_function() {
    if !clang_available() {
        return;
    }
    let summary = checked(&source_with(BODY));
    assert_eq!(summary.result_kind, BooleanFieldResult::Unit);
    assert_eq!(summary.source_input().schema_version, 3);
    assert!(summary.paths.iter().all(|path| path.return_value == 0));
    let replay = derive(&summary, CONTRACT);
    let task = replay.task();
    assert_eq!(task.semantic_profile, "qcore.c_boolean_field_contract.v3");
    assert_eq!(task.obligations.len(), 1);
    let obligation = &task.obligations[0];
    assert_eq!(
        obligation.property,
        qcore_schemas::obligation::ObligationProperty::BooleanFieldContract
    );
    assert_eq!(
        obligation.scope,
        qcore_schemas::obligation::ObligationScope::Functions {
            symbols: BTreeSet::from(["cmt_counter_allow_reset".to_owned()])
        }
    );
    assert!(task.derivation_incomplete.is_empty());
    assert_eq!(
        task.bounds.path_exploration,
        qcore_schemas::obligation::PathBounds::BoundedPaths { paths: 2 }
    );
    assert_eq!(task.assumptions.get("field_is_boolean"), Some(&true));
    assert!(!task.assumptions.contains_key("busy_is_boolean"));
    assert!(!task.assumptions.contains_key("lock_is_boolean"));
    assert_eq!(replay.evaluate().unwrap().checked_states(), 2);
    assert_eq!(
        replay.check(task, &witness_of(&replay, &summary)).unwrap(),
        task.coverage_for(VerifierCapability::ResourceContracts)
    );
}

/// Rows 1.4 – 1.13. A call in any position of a unit-result body, an indirect
/// call, and a construct outside the grammar each keep the function in the
/// inventory as a residual `Unknown` row; none is a summary whose imported
/// program has erased the call.
#[test]
fn e01_f2_calls_in_every_position_and_indirect_calls_stay_unknown_rows() {
    if !clang_available() {
        return;
    }
    let probe = "int probe(struct cmt_counter *counter);";
    let mut table = Vec::new();
    for (label, prelude, body) in [
        (
            "discarded call statement",
            probe,
            "probe(counter); counter->allow_reset=1;",
        ),
        (
            "if condition",
            probe,
            "if (probe(counter)) {return;} counter->allow_reset=1;",
        ),
        (
            "assignment right-hand side",
            probe,
            "counter->allow_reset = probe(counter);",
        ),
        (
            "declaration initializer",
            probe,
            "int v = probe(counter); counter->allow_reset=1;",
        ),
        (
            "unary operand",
            probe,
            "if (!probe(counter)) {return;} counter->allow_reset=1;",
        ),
        (
            "binary operand",
            probe,
            "if (counter->allow_reset == probe(counter)) {return;} counter->allow_reset=1;",
        ),
        (
            "file-scope function pointer",
            "void (*hook)(struct cmt_counter *);",
            "hook(counter); counter->allow_reset=1;",
        ),
        (
            "record callback field",
            "",
            "counter->callback(counter); counter->allow_reset=1;",
        ),
        (
            "loop",
            "",
            "while (!counter->allow_reset) { counter->allow_reset=1; }",
        ),
        ("non-Boolean write", "", "counter->allow_reset=2;"),
    ] {
        let record = if label == "record callback field" {
            "struct cmt_counter {int allow_reset; int untouched; void (*callback)(struct cmt_counter *);};"
        } else {
            RECORD
        };
        let source = format!(
            "{record} {prelude} void cmt_counter_allow_reset(struct cmt_counter *counter) {{ {body} }}"
        );
        let results = imports(&source);
        assert_eq!(
            results.len(),
            1,
            "{label}: the function stays in the inventory"
        );
        match &results[0] {
            ChunkSourceResult::Unknown {
                function, reason, ..
            } => {
                assert_eq!(function, "cmt_counter_allow_reset", "{label}");
                table.push((label, reason.clone()));
            }
            ChunkSourceResult::Summary(_) => panic!("{label}: an unchecked effect was summarized"),
        }
    }
    // The measured reasons, pinned so the matrix cannot drift from the code.
    assert_eq!(
        table,
        [
            (
                "discarded call statement",
                "helper signature or parameter binding mismatch"
            ),
            ("if condition", "unmodeled expression CallExpr"),
            (
                "assignment right-hand side",
                "unmodeled expression CallExpr"
            ),
            ("declaration initializer", "unmodeled statement DeclStmt"),
            ("unary operand", "unmodeled expression CallExpr"),
            ("binary operand", "unmodeled expression CallExpr"),
            (
                "file-scope function pointer",
                "helper signature or parameter binding mismatch"
            ),
            ("record callback field", "missing helper identity"),
            ("loop", "unmodeled statement WhileStmt"),
            (
                "non-Boolean write",
                "field assignment leaves the Boolean lifecycle domain"
            ),
        ]
        .map(|(label, reason)| (label, reason.to_owned()))
    );
}

/// Rows 1.14 – 1.16. Unreachable code is imported, not erased; unreachable
/// code outside the grammar still refuses the function; and an unsupported
/// sibling function is an `Unknown` row beside the checked one.
#[test]
fn e01_f2_dead_code_and_sibling_functions_are_accounted() {
    if !clang_available() {
        return;
    }
    // Dead write after an unconditional return: the summary still records the
    // reachable write only, and the dead statement is not silently a second
    // contract-satisfying path.
    let dead = checked(&source_with(
        "counter->allow_reset=1; return; counter->allow_reset=0;",
    ));
    assert!(dead.paths.iter().all(|path| path.final_value));
    let replay = derive(&dead, CONTRACT);
    assert!(
        replay
            .check(replay.task(), &witness_of(&replay, &dead))
            .is_ok()
    );

    let probe = "int probe(struct cmt_counter *counter);";
    let unmodeled_dead = format!(
        "{RECORD} {probe} void cmt_counter_allow_reset(struct cmt_counter *counter) \
         {{ counter->allow_reset=1; return; probe(counter); }}"
    );
    assert!(matches!(
        imports(&unmodeled_dead).as_slice(),
        [ChunkSourceResult::Unknown { .. }]
    ));

    let sibling = format!(
        "{RECORD} void cmt_counter_allow_reset(struct cmt_counter *counter) {{ {BODY} }} \
         void cmt_counter_spin(struct cmt_counter *counter) {{ while (counter->allow_reset) {{}} }}"
    );
    let results = imports(&sibling);
    assert_eq!(results.len(), 2, "every raw definition has a row");
    assert!(results.iter().any(|result| matches!(result,
        ChunkSourceResult::Summary(summary) if summary.function() == "cmt_counter_allow_reset")));
    assert!(results.iter().any(|result| matches!(result,
        ChunkSourceResult::Unknown { function, .. } if function == "cmt_counter_spin")));
}

/// Rows 1.17 – 1.18, deletion mutations. Deleting the guard keeps the function
/// checked under a new task that refuses the old witness; deleting every
/// field access drops the function from the checked set into an `Unknown` row.
#[test]
fn e01_f2_deletions_retire_the_task_or_leave_an_unknown_row() {
    if !clang_available() {
        return;
    }
    let base = checked(&source_with(BODY));
    let unguarded = checked(&source_with("counter->allow_reset=1;"));
    let a = derive(&base, CONTRACT);
    let b = derive(&unguarded, CONTRACT);
    assert_ne!(a.task().task_digest(), b.task().task_digest());
    assert_ne!(
        a.task().coverage_for(VerifierCapability::ResourceContracts),
        b.task().coverage_for(VerifierCapability::ResourceContracts)
    );
    assert!(b.check(b.task(), &witness_of(&a, &base)).is_err());
    assert!(a.check(a.task(), &witness_of(&b, &unguarded)).is_err());
    assert!(b.check(b.task(), &witness_of(&b, &unguarded)).is_ok());

    let results = imports(&source_with("return;"));
    assert!(
        matches!(results.as_slice(), [ChunkSourceResult::Unknown { function, .. }]
            if function == "cmt_counter_allow_reset"),
        "{results:?}"
    );
}

/// Rows 1.19 – 1.23. A provider cannot remove an obligation from the
/// requested set: empty, substituted and padded coverage are refused, an
/// `Unknown` answer stays `Unknown`, and the honest set certifies.
#[test]
fn e01_f2_a_provider_cannot_remove_or_substitute_the_obligation() {
    if !clang_available() {
        return;
    }
    let summary = checked(&source_with(BODY));
    let replay = derive(&summary, CONTRACT);
    let required = replay
        .task()
        .coverage_for(VerifierCapability::ResourceContracts);
    let witness = witness_of(&replay, &summary);
    let forged = format!("resource_contracts:{}", &sha256_hex(b"forged")[..24]);
    for (label, coverage) in [
        ("omitted", BTreeSet::new()),
        ("substituted", BTreeSet::from([forged.clone()])),
        (
            "padded",
            required.iter().cloned().chain([forged.clone()]).collect(),
        ),
    ] {
        let witness = witness.clone();
        let outcome = registry_with(
            &replay.task().target,
            &[2],
            Box::new(move |request| safe_with(request, coverage.clone(), witness.clone())),
        )
        .verify_v2(
            &replay.request(PluginId::new(PLUGIN).unwrap()),
            replay.task(),
            Some(&replay),
        );
        assert_refused(label, &outcome, "QP009");
        assert_eq!(
            compose_verification_with_inventory(vec![outcome], &required).verdict,
            ProposedVerdict::Unknown
        );
    }
    let unknown = registry_with(
        &replay.task().target,
        &[2],
        Box::new(|request| VerificationResponseV2 {
            protocol_version: request.protocol_version,
            request_id: request.request_id.clone(),
            plugin_id: request.plugin_id.clone(),
            verdict: ProposedVerdict::Unknown,
            diagnostics: Vec::new(),
            taint: Default::default(),
            evidence: None,
        }),
    )
    .verify_v2(
        &replay.request(PluginId::new(PLUGIN).unwrap()),
        replay.task(),
        Some(&replay),
    );
    assert_eq!(unknown.verdict, ProposedVerdict::Unknown);
    let control = dispatch(&replay, witness, |_| {});
    assert_eq!(
        control.verdict,
        ProposedVerdict::Safe,
        "{:?}",
        control.diagnostics
    );
}

// ---------------------------------------------------------------------------
// E02-F1: the unit-result mutation matrix
// ---------------------------------------------------------------------------

/// Rows 2.1 – 2.6, changed inputs. Source bytes, a preprocessor definition,
/// the contract text, and a sibling definition each retire the task, and each
/// task refuses the other's witness in both directions.
#[test]
fn e02_f1_changed_inputs_retire_the_task_in_both_directions() {
    if !clang_available() {
        return;
    }
    let base_source = source_with(BODY);
    let base = checked(&base_source);
    let a = derive(&base, CONTRACT);
    let changed_bytes = checked(&format!("/* changed */{base_source}"));
    let changed_build = {
        let mut results = imports_with(&base_source, vec!["QCORE_CONF09=1".into()]);
        let ChunkSourceResult::Summary(summary) = results.remove(0) else {
            panic!("summary")
        };
        *summary
    };
    let with_sibling = summaries(&pair_source())
        .remove("cmt_counter_allow_reset")
        .unwrap();
    let mut others = Vec::new();
    for (label, summary, contract) in [
        ("source bytes", changed_bytes, CONTRACT.to_owned()),
        (
            "preprocessor definition",
            changed_build,
            CONTRACT.to_owned(),
        ),
        ("sibling definition", with_sibling, pair_contract()),
        (
            "contract text",
            base.clone(),
            format!("// changed contract identity\n{CONTRACT}"),
        ),
    ] {
        let b = derive(&summary, &contract);
        assert_ne!(a.task().task_digest(), b.task().task_digest(), "{label}");
        assert!(
            a.check(a.task(), &witness_of(&b, &summary)).is_err(),
            "{label}"
        );
        assert!(
            b.check(b.task(), &witness_of(&a, &base)).is_err(),
            "{label}"
        );
        assert!(
            b.check(b.task(), &witness_of(&b, &summary)).is_ok(),
            "{label}"
        );
        others.push(b.task().task_digest());
    }
    // The v3 profile cannot be swapped for v2, and an i32 import cannot be
    // filed under v3.
    let mut v2 = target(&base);
    v2.profile = "qcore.c_boolean_field_contract.v2".into();
    assert!(BooleanFieldSourceTask::derive(&base, "cmt_counter.c", CONTRACT, v2).is_err());
    let int_source = format!(
        "{RECORD} int cmt_counter_allow_reset(struct cmt_counter *counter) {{ return counter->allow_reset; }}"
    );
    let int_results = imports(&int_source);
    let [ChunkSourceResult::Summary(int_summary)] = int_results.as_slice() else {
        panic!("the i32 control must import so the row is not vacuous: {int_results:?}")
    };
    assert_eq!(int_summary.result_kind, BooleanFieldResult::I32);
    let mut v3 = target(int_summary);
    v3.profile = "qcore.c_boolean_field_contract.v3".into();
    assert!(BooleanFieldSourceTask::derive(int_summary, "cmt_counter.c", CONTRACT, v3).is_err());
}

/// Rows 2.7 – 2.11, request and obligation binding. Two checked functions of
/// one translation unit: a foreign obligation vector, a substituted
/// identifier, the other function's coverage, and a substituted source
/// projection are each refused.
#[test]
fn e02_f1_foreign_substituted_and_mismatched_obligations_reject() {
    if !clang_available() {
        return;
    }
    let pair = summaries(&pair_source());
    assert_eq!(pair.len(), 2, "both functions are checked");
    let contract = pair_contract();
    let (allow, force) = (
        &pair["cmt_counter_allow_reset"],
        &pair["cmt_counter_force_reset"],
    );
    let a = derive(allow, &contract);
    let b = derive(force, &contract);
    let plugin = PluginId::new(PLUGIN).unwrap();
    let honest_a = witness_of(&a, allow);
    let registry = {
        let witness = honest_a.clone();
        registry_with(
            &a.task().target,
            &[2],
            Box::new(move |request| honest_response(request, witness.clone())),
        )
    };
    let mut foreign = a.request(plugin.clone());
    foreign.obligations = b.task().obligations.clone();
    assert_refused(
        "foreign vector",
        &registry.verify_v2(&foreign, a.task(), Some(&a)),
        "QP001",
    );
    let mut substituted = a.request(plugin.clone());
    substituted.obligations[0].obligation_id =
        format!("resource_contracts:{}", &sha256_hex(b"forged")[..24]);
    assert_refused(
        "substituted identifier",
        &registry.verify_v2(&substituted, a.task(), Some(&a)),
        "QP001",
    );
    let mut projection = a.request(plugin.clone());
    projection.source_effect = Some(force.source_input());
    assert_refused(
        "substituted source projection",
        &registry.verify_v2(&projection, a.task(), Some(&a)),
        "QP001",
    );
    let other_coverage = b.task().coverage_for(VerifierCapability::ResourceContracts);
    let outcome = registry_with(
        &a.task().target,
        &[2],
        Box::new(move |request| safe_with(request, other_coverage.clone(), honest_a.clone())),
    )
    .verify_v2(&a.request(plugin.clone()), a.task(), Some(&a));
    assert_refused("other function's coverage", &outcome, "QP009");
    // B's honest witness against A's request.
    let outcome = dispatch(&a, witness_of(&b, force), |_| {});
    assert_refused("other function's witness", &outcome, "QP009");
}

/// Rows 2.12 – 2.16, duplicated evidence and semantically wrong paths. One
/// certificate never covers two obligations; another function's well-formed
/// paths spliced into this function's record, or rebound to the donor's
/// digest, are refused; and the same certificate twice at composition does
/// not count twice.
#[test]
fn e02_f1_duplicated_spliced_and_rebound_witnesses_reject() {
    if !clang_available() {
        return;
    }
    let pair = summaries(&pair_source());
    let contract = pair_contract();
    let (allow, force) = (
        &pair["cmt_counter_allow_reset"],
        &pair["cmt_counter_force_reset"],
    );
    assert_ne!(
        allow.paths, force.paths,
        "the donor's paths genuinely differ"
    );
    let a = derive(allow, &contract);
    let b = derive(force, &contract);

    let splice = |digest: String| {
        let mut record = (**allow).clone();
        record.paths = force.paths.clone();
        SemanticWitness::BooleanFieldContract(Box::new(BooleanFieldContractWitness {
            task_digest: digest,
            summary: record,
        }))
    };
    for (label, witness) in [
        ("spliced paths", splice(a.task().task_digest())),
        (
            "spliced and rebound to donor",
            splice(b.task().task_digest()),
        ),
        ("spliced and rebound to invented", splice("c".repeat(64))),
    ] {
        assert!(a.check(a.task(), &witness).is_err(), "{label}");
        assert!(b.check(b.task(), &witness).is_err(), "{label}");
    }
    let outcome = dispatch(&a, splice(a.task().task_digest()), |_| {});
    assert_refused("spliced through the registry", &outcome, "QP009");

    let both = a
        .task()
        .coverage_for(VerifierCapability::ResourceContracts)
        .into_iter()
        .chain(b.task().coverage_for(VerifierCapability::ResourceContracts))
        .collect::<BTreeSet<_>>();
    let claim_both = both.clone();
    let honest_a = witness_of(&a, allow);
    let outcome = registry_with(
        &a.task().target,
        &[2],
        Box::new(move |request| safe_with(request, claim_both.clone(), honest_a.clone())),
    )
    .verify_v2(
        &a.request(PluginId::new(PLUGIN).unwrap()),
        a.task(),
        Some(&a),
    );
    assert_refused("one witness claims both", &outcome, "QP009");

    let certified = dispatch(&a, witness_of(&a, allow), |_| {});
    assert_eq!(certified.verdict, ProposedVerdict::Safe);
    let twice =
        compose_verification_with_inventory(vec![certified.clone(), certified.clone()], &both);
    assert_refused("same certificate twice", &twice, "QP011");
    assert_eq!(
        compose_verification(vec![certified]).verdict,
        ProposedVerdict::Safe,
        "the single certificate is still a certificate of its own obligation"
    );
}

/// Rows 2.17 – 2.40, envelope, version and degenerate mutations.
#[test]
fn e02_f1_envelope_version_and_degenerate_mutations_reject() {
    if !clang_available() {
        return;
    }
    let summary = checked(&source_with(BODY));
    let replay = derive(&summary, CONTRACT);
    let honest = witness_of(&replay, &summary);
    type Row = (&'static str, &'static str, fn(&mut VerificationResponseV2));
    fn record(
        response: &mut VerificationResponseV2,
    ) -> &mut qcore_schemas::chunk_summary::ChunkSourceSummaryRecord {
        let SemanticWitness::BooleanFieldContract(witness) =
            &mut response.evidence.as_mut().unwrap().witness
        else {
            unreachable!()
        };
        &mut witness.summary
    }
    let rows: &[Row] = &[
        ("evidence version 1", "QP009", |r| {
            r.evidence.as_mut().unwrap().evidence_version = 1
        }),
        ("evidence version 3", "QP009", |r| {
            r.evidence.as_mut().unwrap().evidence_version = 3
        }),
        ("nondeterministic", "QP009", |r| {
            r.evidence.as_mut().unwrap().reproducibility.deterministic = false
        }),
        ("assumption added", "QP009", |r| {
            r.evidence
                .as_mut()
                .unwrap()
                .assumptions_used
                .insert("lock_is_boolean".into(), true);
        }),
        ("assumption removed", "QP009", |r| {
            r.evidence
                .as_mut()
                .unwrap()
                .assumptions_used
                .remove("field_is_boolean");
        }),
        ("assumption flipped", "QP009", |r| {
            r.evidence
                .as_mut()
                .unwrap()
                .assumptions_used
                .insert("field_is_boolean".into(), false);
        }),
        ("result kind relabelled i32", "QP009", |r| {
            record(r).result_kind = BooleanFieldResult::I32
        }),
        ("unit path given a scalar result", "QP009", |r| {
            record(r).paths[1].return_value = 1
        }),
        ("final value forged", "QP009", |r| {
            record(r).paths[0].final_value = !record(r).paths[0].final_value
        }),
        ("branch vector oversized", "QP009", |r| {
            record(r).paths[0].branches = vec![true; 200_000]
        }),
        ("write vector oversized", "QP009", |r| {
            record(r).paths[1].writes = vec![true; 200_000]
        }),
        ("frame writes oversized", "QP009", |r| {
            record(r).paths[0].frame_writes = vec![("untouched".into(), 0); 50_000]
        }),
        ("empty function name", "QP009", |r| {
            record(r).function = String::new()
        }),
        ("empty source revision", "QP009", |r| {
            record(r).source_revision = String::new()
        }),
        ("zero-length dependency entry", "QP009", |r| {
            record(r).dependencies.insert(String::new(), String::new());
        }),
        ("profile assumptions cleared", "QP009", |r| {
            record(r).profile_assumptions.clear()
        }),
        ("field model retargeted", "QP009", |r| {
            record(r)
                .profile_assumptions
                .insert("boolean_field_name".into(), "untouched".into());
        }),
        ("zero-length task digest", "QP009", |r| {
            let SemanticWitness::BooleanFieldContract(witness) =
                &mut r.evidence.as_mut().unwrap().witness
            else {
                unreachable!()
            };
            witness.task_digest = String::new();
        }),
        ("coverage flooded", "QP009", |r| {
            let coverage = &mut r.evidence.as_mut().unwrap().coverage;
            for index in 0..5_000 {
                coverage.insert(format!("resource_contracts:{index:024}"));
            }
        }),
        ("unsafe allegation", "QP010", |r| {
            r.verdict = ProposedVerdict::Unsafe
        }),
        ("safe without evidence", "QP008", |r| r.evidence = None),
    ];
    for (label, code, mutation) in rows {
        let outcome = dispatch(&replay, honest.clone(), *mutation);
        assert_refused(label, &outcome, code);
    }
    // The fixed two-path schema: wire records with 0, 1, 3 or 512 paths do not
    // deserialize, and an unknown field is refused.
    let wire = serde_json::to_value(&*summary).unwrap();
    for count in [0usize, 1, 3, 512] {
        let mut value = wire.clone();
        value["paths"] = serde_json::Value::Array(vec![wire["paths"][0].clone(); count]);
        assert!(
            serde_json::from_value::<qcore_schemas::chunk_summary::ChunkSourceSummaryRecord>(value)
                .is_err(),
            "{count} paths"
        );
    }
    let mut unknown_field = wire.clone();
    unknown_field["shadow"] = serde_json::json!(true);
    assert!(
        serde_json::from_value::<qcore_schemas::chunk_summary::ChunkSourceSummaryRecord>(
            unknown_field
        )
        .is_err()
    );
    let control = dispatch(&replay, honest, |_| {});
    assert_eq!(control.verdict, ProposedVerdict::Safe);
}

/// Rows 2.41 – 2.43, legacy protocol v1 is preserved as non-certifying.
#[test]
fn e02_f1_protocol_v1_never_certifies_a_unit_result_task() {
    if !clang_available() {
        return;
    }
    let summary = checked(&source_with(BODY));
    let replay = derive(&summary, CONTRACT);
    let target = replay.task().target.clone();
    let legacy = |verdict: ProposedVerdict| {
        let mut registry = VerifierRegistry::default();
        registry
            .register(Arc::new(Scripted {
                manifest: manifest(&target, &[1]),
                answer: Box::new(|_| unreachable!("v1-only provider")),
                legacy: Some(Box::new(move |request| VerificationResponse {
                    protocol_version: request.protocol_version,
                    request_id: request.request_id.clone(),
                    plugin_id: request.plugin_id.clone(),
                    verdict,
                    diagnostics: Vec::new(),
                    evidence: (verdict == ProposedVerdict::Safe).then(|| ProposedEvidence {
                        evidence_version: request.evidence_version,
                        unit: request.unit.clone(),
                        capability: request.capability,
                        claims: Vec::new(),
                        coverage: BTreeSet::new(),
                        assumptions_used: request.assumptions.clone(),
                        reproducibility: Reproducibility {
                            provider_version: "0.1.0".into(),
                            package_digest: format!("builtin:{PLUGIN}"),
                            deterministic: true,
                        },
                    }),
                })),
            }))
            .unwrap();
        registry.verify(&VerificationRequest {
            protocol_version: 1,
            evidence_version: 1,
            request_id: "conf09-v1".into(),
            plugin_id: PluginId::new(PLUGIN).unwrap(),
            capability: VerifierCapability::ResourceContracts,
            target: target.clone(),
            unit: replay.task().unit.clone(),
            facts: Vec::new(),
            assumptions: replay.task().assumptions.clone(),
        })
    };
    assert_refused("v1 safe", &legacy(ProposedVerdict::Safe), "QP009");
    assert_refused("v1 unsafe", &legacy(ProposedVerdict::Unsafe), "QP010");
    let unknown = legacy(ProposedVerdict::Unknown);
    assert_eq!(unknown.verdict, ProposedVerdict::Unknown);
    assert!(unknown.certificate.is_none());
    // The same task over v2 certifies, so v1 is not preserved by disabling v2.
    let control = dispatch(&replay, witness_of(&replay, &summary), |_| {});
    assert_eq!(control.verdict, ProposedVerdict::Safe);
}

/// Rows 2.44 – 2.46, cached summaries. No import, derivation or firewall state
/// survives a semantically changed input.
#[test]
fn e02_f1_no_import_or_firewall_state_survives_a_changed_input() {
    if !clang_available() {
        return;
    }
    let x = source_with(BODY);
    let y = source_with("counter->allow_reset=1;");
    let order = [checked(&x), checked(&y), checked(&x), checked(&y)];
    assert_eq!(order[0].paths, order[2].paths);
    assert_eq!(order[1].paths, order[3].paths);
    assert_ne!(order[0].paths, order[1].paths);
    let a = derive(&order[0], CONTRACT);
    let changed = derive(&order[0], &format!("// other\n{CONTRACT}"));
    let again = derive(&order[0], CONTRACT);
    assert_eq!(a.task().task_digest(), again.task().task_digest());
    assert_ne!(a.task().task_digest(), changed.task().task_digest());

    let honest = witness_of(&a, &order[0]);
    let retired = witness_of(&changed, &order[0]);
    assert_eq!(
        dispatch(&a, honest.clone(), |_| {}).verdict,
        ProposedVerdict::Safe
    );
    assert_refused(
        "retired task's witness",
        &dispatch(&a, retired, |_| {}),
        "QP009",
    );
    assert_eq!(dispatch(&a, honest, |_| {}).verdict, ProposedVerdict::Safe);
}
