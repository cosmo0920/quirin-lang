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

//! CONF-09 (CONF-OBLIGATION-AUDITS): the E01 inventory audit and the E02
//! mutation matrix for the two capabilities E01-F3, E01-F4 and E02-F2 name:
//! chunk lifecycle (`qcore.chunk_lifecycle.v1`, `ChunkLifecycleReplay`) and
//! observation hooks (`qcore.observation_hooks.v1`,
//! `ContractObservationReplay`).
//!
//! Each test is one or more rows of
//! `docs/reports/conf-09-conf-obligation-audits/matrix.json`. Rows that the
//! unit tests of `obligation_derivation.rs` and `witness_replay.rs`, or
//! `compiler/tests/w3_evidence_v2.rs`, already pin are cited there instead of
//! duplicated here.
//!
//! Every "reject" below means the proposal is refused and the obligation stays
//! `Unknown`. Nothing here promotes anything.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_frontend::frontend::{DeclarationKind, SourceBlock, parse_source_program};
use qcore_schemas::obligation::{
    ChunkEntityRef, Obligation, ObligationProperty, ObligationScope, ObligationSubject,
    VerificationTask,
};
use qcore_schemas::plugin::*;
use qcore_schemas::witness::{
    BoundOperation, ChunkBackendRecord, ChunkLifecycleWitness, ChunkOperationRecord,
    ChunkResidencyRecord, ContractObservationRecord, ContractObservationWitness, NativeRunBinding,
    ObservedRun, SemanticWitness,
};
use qcore_verification::obligation_derivation::{
    DerivationInputs, DerivedTask, OperationTemplate, derive_task,
};
use qcore_verification::witness_replay::{
    ChunkLifecycleReplay, ContractObservationReplay, TASK_NOT_DERIVED_WITH_INVENTORY,
};
use qcore_verifier_host::{
    ProviderFailure, VerificationOutcome, VerifierProvider, VerifierRegistry, WitnessChecker,
    compose_verification_with_inventory,
};

// ---------------------------------------------------------------------------
// Shared fixtures
// ---------------------------------------------------------------------------

const TU: &str = "unit.qc";

fn target() -> TargetProfile {
    TargetProfile {
        library: "chunkio".into(),
        revision: "source".into(),
        profile: "default".into(),
        dialect: "qcore".into(),
        platform: std::env::consts::OS.into(),
        backend: "native".into(),
    }
}

fn derive_with(
    source: &str,
    capability: VerifierCapability,
    hooks: &[&str],
    verifier: Option<&str>,
    contracts: Option<BTreeMap<String, String>>,
) -> DerivedTask {
    let program = parse_source_program(source).expect("fixture parses");
    derive_task(
        &DerivationInputs {
            translation_unit: TU,
            program: &program,
            target: target(),
            contract_sources: contracts
                .unwrap_or_else(|| BTreeMap::from([(TU.to_owned(), source.to_owned())])),
            required_observation_hooks: hooks.iter().map(|hook| (*hook).to_owned()).collect(),
            assumptions: BTreeMap::new(),
            verifier: verifier.map(str::to_owned),
        },
        capability,
    )
}

fn lifecycle(source: &str) -> DerivedTask {
    derive_with(source, VerifierCapability::ChunkLifecycle, &[], None, None)
}

fn observation(source: &str, hooks: &[&str]) -> DerivedTask {
    derive_with(
        source,
        VerifierCapability::ObservationHooks,
        hooks,
        Some(PLUGIN),
        None,
    )
}

const PLUGIN: &str = "qcore.conf09_audit";

/// The ordinary single-path teardown, extended with a transaction so that every
/// obligation property of the capability is derived.
const LIFECYCLE: &str = "\
fn run() -> unit {
    let ctx = cio_ctx_create();
    let st = cio_stream_create(ctx);
    let ch = cio_chunk_open(ctx, st);
    cio_chunk_tx_begin(ch);
    cio_chunk_tx_commit(ch);
    cio_chunk_close(ch);
    cio_stream_destroy(st);
    cio_ctx_destroy(ctx);
    return;
}
";

/// The honest schedule: the core's own order, with the provider supplying the
/// parameters the core deliberately leaves open (backend, residency, delete).
fn honest_schedule(derived: &DerivedTask) -> ChunkLifecycleWitness {
    let inventory = derived.replay.lifecycle.as_ref().expect("inventory");
    let schedule = inventory
        .sites
        .iter()
        .map(|site| BoundOperation {
            operation: match site.template {
                OperationTemplate::CreateContext { context } => {
                    ChunkOperationRecord::CreateContext { context }
                }
                OperationTemplate::CreateStream { context, stream } => {
                    ChunkOperationRecord::CreateStream { context, stream }
                }
                OperationTemplate::OpenChunk {
                    context,
                    stream,
                    chunk,
                } => ChunkOperationRecord::OpenChunk {
                    context,
                    stream,
                    chunk,
                    backend: ChunkBackendRecord::Memory,
                    residency: ChunkResidencyRecord::Up,
                },
                OperationTemplate::SetResidencyUp { chunk } => ChunkOperationRecord::SetResidency {
                    chunk,
                    residency: ChunkResidencyRecord::Up,
                },
                OperationTemplate::SetResidencyDown { chunk } => {
                    ChunkOperationRecord::SetResidency {
                        chunk,
                        residency: ChunkResidencyRecord::Down,
                    }
                }
                OperationTemplate::Lock { chunk } => ChunkOperationRecord::Lock { chunk },
                OperationTemplate::Unlock { chunk } => ChunkOperationRecord::Unlock { chunk },
                OperationTemplate::BeginTransaction { chunk } => {
                    ChunkOperationRecord::BeginTransaction { chunk }
                }
                OperationTemplate::CommitTransaction { chunk } => {
                    ChunkOperationRecord::CommitTransaction { chunk }
                }
                OperationTemplate::RollbackTransaction { chunk } => {
                    ChunkOperationRecord::RollbackTransaction { chunk }
                }
                OperationTemplate::CloseChunk { chunk } => ChunkOperationRecord::CloseChunk {
                    chunk,
                    delete: false,
                },
                OperationTemplate::DestroyStream { stream } => {
                    ChunkOperationRecord::DestroyStream { stream }
                }
                OperationTemplate::DestroyContext { context } => {
                    ChunkOperationRecord::DestroyContext { context }
                }
            },
            site: site.site.clone(),
        })
        .collect();
    ChunkLifecycleWitness {
        task_digest: derived.task.task_digest(),
        schedule,
    }
}

fn replay_lifecycle(
    derived: &DerivedTask,
    task: &VerificationTask,
    witness: ChunkLifecycleWitness,
) -> Result<BTreeSet<String>, String> {
    ChunkLifecycleReplay::new(derived.replay.lifecycle.as_ref().expect("inventory"))
        .check(task, &SemanticWitness::ChunkLifecycle(witness))
}

/// The derived task with its derivation-incomplete markers removed. Production
/// never builds this: the chunk-lifecycle derivation always carries an
/// unconditional marker, so the registry refuses every request with `QP016`
/// before the provider is called. The probe exists so that the firewall layers
/// underneath that marker can be shown to refuse on their own, and so that the
/// positive control below cannot be vacuous.
fn marker_lifted(derived: &DerivedTask) -> VerificationTask {
    let mut task = derived.task.clone();
    task.derivation_incomplete.clear();
    task
}

/// Replays against a copy of `derived`'s inventory re-bound to `task`'s
/// obligations. This strips the CONF-09 task/inventory binding on purpose, so
/// that the layer underneath it (per-obligation discharge) is exercised on its
/// own, and so that the binding rows can show what it refuses.
fn replay_rebound(
    derived: &DerivedTask,
    task: &VerificationTask,
    witness: ChunkLifecycleWitness,
) -> Result<BTreeSet<String>, String> {
    let mut inventory = derived.replay.lifecycle.clone().expect("inventory");
    inventory.obligations = task
        .obligations_for(VerifierCapability::ChunkLifecycle)
        .into_iter()
        .cloned()
        .collect();
    ChunkLifecycleReplay::new(&inventory).check(task, &SemanticWitness::ChunkLifecycle(witness))
}

fn observe_rebound(
    derived: &DerivedTask,
    task: &VerificationTask,
    runs: Vec<ObservedRun>,
) -> Result<BTreeSet<String>, String> {
    let mut inventory = derived.replay.observation.clone().expect("inventory");
    inventory.obligations = task
        .obligations_for(VerifierCapability::ObservationHooks)
        .into_iter()
        .cloned()
        .collect();
    ContractObservationReplay::new(&inventory).check(
        task,
        &SemanticWitness::ContractObservation(ContractObservationWitness {
            task_digest: task.task_digest(),
            runs,
        }),
    )
}

fn observed_run(hook: &str, values: &[(&str, i128)]) -> ObservedRun {
    ObservedRun {
        run_id: format!("run-{hook}"),
        binding: NativeRunBinding {
            emitted_source_digest: "a".repeat(64),
            compiler_invocation: "cc -O0".into(),
            executable_digest: "b".repeat(64),
            exit_status: 0,
            seed_or_input: "0".into(),
            profile: "default".into(),
            instrumentation_version: "1".into(),
        },
        observations: vec![ContractObservationRecord {
            function: hook.into(),
            hook: hook.into(),
            values: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value))
                .collect(),
        }],
    }
}

fn observe(
    derived: &DerivedTask,
    task: &VerificationTask,
    runs: Vec<ObservedRun>,
) -> Result<BTreeSet<String>, String> {
    ContractObservationReplay::new(derived.replay.observation.as_ref().expect("inventory")).check(
        task,
        &SemanticWitness::ContractObservation(ContractObservationWitness {
            task_digest: task.task_digest(),
            runs,
        }),
    )
}

/// Two observation hooks with independent predicates.
const TWO_HOOKS: &str = "\
extern fn resize() -> unit contract { requires size > 0; ensures normal live == 1; };
extern fn flush() -> unit contract { requires pending >= 0; ensures normal pending == 0; };
";

fn good_runs() -> Vec<ObservedRun> {
    vec![
        observed_run("resize", &[("size", 4), ("live", 1)]),
        observed_run("flush", &[("pending", 0)]),
    ]
}

// ---------------------------------------------------------------------------
// Registry plumbing for the firewall rows
// ---------------------------------------------------------------------------

type Answer = Box<dyn Fn(&VerificationRequestV2) -> VerificationResponseV2 + Send + Sync>;

struct Scripted {
    manifest: PluginManifest,
    answer: Answer,
}

impl VerifierProvider for Scripted {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }
    fn verify(&self, _: &VerificationRequest) -> Result<VerificationResponse, ProviderFailure> {
        Err(ProviderFailure::Protocol(
            "fixture speaks evidence v2".into(),
        ))
    }
    fn verify_v2(
        &self,
        request: &VerificationRequestV2,
    ) -> Result<VerificationResponseV2, ProviderFailure> {
        Ok((self.answer)(request))
    }
}

fn manifest(capability: VerifierCapability, hooks: &[&str]) -> PluginManifest {
    let target = target();
    PluginManifest {
        plugin_id: PluginId::new(PLUGIN).unwrap(),
        package_version: "0.1.0".into(),
        protocol_versions: BTreeSet::from([1]),
        evidence_versions: BTreeSet::from([2]),
        entrypoint: PluginEntrypoint::BuiltIn,
        package_digest: format!("builtin:{PLUGIN}"),
        targets: vec![SupportedTarget {
            library: target.library,
            revisions: BTreeSet::from([target.revision]),
            profiles: BTreeSet::from([target.profile]),
            dialects: BTreeSet::from([target.dialect]),
            platforms: BTreeSet::from([target.platform]),
            backends: BTreeSet::from([target.backend]),
        }],
        capabilities: BTreeSet::from([capability]),
        required_foreign_summaries: BTreeSet::new(),
        required_observation_hooks: hooks.iter().map(|hook| (*hook).to_owned()).collect(),
        filesystem_inputs: BTreeSet::new(),
        network_access: false,
        limits: PluginLimits {
            timeout_ms: 1_000,
            memory_bytes: 1 << 20,
            output_bytes: 1 << 16,
            additional: BTreeMap::new(),
        },
        trust_class: PluginTrustClass::ThirdParty,
        certificate_checker: "qcore.conf09.v1".into(),
        lean_theorem_family: "QCore.Conf09".into(),
    }
}

fn request(task: &VerificationTask, capability: VerifierCapability) -> VerificationRequestV2 {
    VerificationRequestV2 {
        source_effect: None,
        counter_effect: None,
        reactor_program: None,
        teardown_source: None,
        call_use_source: None,
        cleanup_replay_source: None,
        composition_source: None,
        protocol_version: 1,
        evidence_version: 2,
        request_id: format!("{PLUGIN}:{capability}:{}", &task.task_digest()[..16]),
        plugin_id: PluginId::new(PLUGIN).unwrap(),
        capability,
        target: task.target.clone(),
        unit: task.unit.clone(),
        facts: Vec::new(),
        assumptions: task.assumptions.clone(),
        task_digest: task.task_digest(),
        obligations: task
            .obligations_for(capability)
            .into_iter()
            .cloned()
            .collect(),
    }
}

fn safe(request: &VerificationRequestV2, witness: SemanticWitness) -> VerificationResponseV2 {
    VerificationResponseV2 {
        protocol_version: request.protocol_version,
        request_id: request.request_id.clone(),
        plugin_id: request.plugin_id.clone(),
        verdict: ProposedVerdict::Safe,
        diagnostics: Vec::new(),
        taint: Default::default(),
        evidence: Some(ProposedEvidenceV2 {
            evidence_version: 2,
            unit: request.unit.clone(),
            capability: request.capability,
            coverage: request
                .obligations
                .iter()
                .map(|obligation| obligation.obligation_id.clone())
                .collect(),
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

fn registry(capability: VerifierCapability, hooks: &[&str], answer: Answer) -> VerifierRegistry {
    let mut registry = VerifierRegistry::default();
    registry
        .register(Arc::new(Scripted {
            manifest: manifest(capability, hooks),
            answer,
        }))
        .unwrap();
    registry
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
// E01-F3: chunk-lifecycle obligation inventory
// ---------------------------------------------------------------------------

/// The inventory rule read out of `derive_chunk_lifecycle`: every statement of
/// every function body is either one lifecycle site or a derivation marker
/// naming that function. A statement can never vanish from both.
fn account_statements(source: &str) -> (usize, usize, usize) {
    let program = parse_source_program(source).expect("fixture parses");
    let derived = lifecycle(source);
    let inventory = derived.replay.lifecycle.as_ref().unwrap();
    let mut statements = 0;
    let mut sited = 0;
    let mut marked = 0;
    fn walk(block: &SourceBlock, out: &mut Vec<(usize, usize)>) {
        for statement in &block.statements {
            out.push((statement.span.start, statement.span.end));
        }
    }
    for declaration in &program.declarations {
        if declaration.value.kind != DeclarationKind::Function {
            continue;
        }
        let Some(body) = &declaration.value.body else {
            continue;
        };
        let name = &declaration.value.name;
        let specific = derived
            .task
            .derivation_incomplete
            .iter()
            .filter(|gap| gap.reason.contains(&format!("`{name}`")))
            .count();
        let mut spans = Vec::new();
        walk(body, &mut spans);
        for (start, end) in spans {
            if source[start..end].trim() == "return;" {
                continue;
            }
            statements += 1;
            let here = inventory
                .sites
                .iter()
                .filter(|site| {
                    site.function == *name
                        && site.site.span_start as usize >= start
                        && site.site.span_end as usize <= end
                })
                .count();
            assert!(here <= 1, "one statement yields at most one site: {source}");
            if here == 1 {
                sited += 1;
            } else {
                assert!(
                    specific > 0,
                    "statement `{}` of `{name}` has neither a site nor a marker",
                    &source[start..end]
                );
                marked += 1;
            }
        }
    }
    // Every site is inside some statement: the inventory never invents one.
    assert_eq!(sited, inventory.sites.len(), "{source}");
    (statements, sited, marked)
}

/// Rows 3.1 – 3.3. The supported unit is accounted site by site, and its
/// obligation set is exactly one per created entity, one per transacted chunk,
/// and one program-completeness obligation: the hand-enumerated inventory.
#[test]
fn e01_f3_every_statement_is_a_site_or_a_named_gap_and_obligations_match_entities() {
    let (statements, sited, marked) = account_statements(LIFECYCLE);
    assert_eq!((statements, sited, marked), (8, 8, 0));

    let derived = lifecycle(LIFECYCLE);
    let mut inventory = derived
        .task
        .obligations_for(VerifierCapability::ChunkLifecycle)
        .into_iter()
        .map(|obligation| (obligation.property, obligation.subject.canonical()))
        .collect::<Vec<_>>();
    inventory.sort();
    let mut expected = vec![
        (
            ObligationProperty::ContextDischarged,
            ObligationSubject::ChunkEntity {
                entity: ChunkEntityRef::Context { id: 0 },
            }
            .canonical(),
        ),
        (
            ObligationProperty::StreamDischarged,
            ObligationSubject::ChunkEntity {
                entity: ChunkEntityRef::Stream { id: 0 },
            }
            .canonical(),
        ),
        (
            ObligationProperty::ChunkDischarged,
            ObligationSubject::ChunkEntity {
                entity: ChunkEntityRef::Chunk { id: 0 },
            }
            .canonical(),
        ),
        (
            ObligationProperty::TransactionSettled,
            ObligationSubject::ChunkEntity {
                entity: ChunkEntityRef::Chunk { id: 0 },
            }
            .canonical(),
        ),
        (
            ObligationProperty::LifecycleProgramComplete,
            ObligationSubject::Unit.canonical(),
        ),
    ];
    expected.sort();
    assert_eq!(inventory, expected);
    // Scope names the analysed function, never the whole unit, when sites exist.
    for obligation in derived
        .task
        .obligations_for(VerifierCapability::ChunkLifecycle)
    {
        assert_eq!(
            obligation.scope,
            ObligationScope::Functions {
                symbols: BTreeSet::from(["run".to_owned()])
            }
        );
    }
    // The unconditional importer-boundary marker is present on the supported
    // unit too, so this capability cannot reach `Safe` (E01-F3 premise).
    assert!(derived.task.derivation_incomplete.iter().any(|gap| {
        gap.reason
            .contains("source lifecycle effect/ABI import is unavailable")
    }));
}

/// Rows 3.4 – 3.17. Positions and shapes a lifecycle call can take. In each, a
/// statement the importer cannot classify is a named gap, never a dropped
/// statement, and no unsupported statement contributes a site.
#[test]
fn e01_f3_unsupported_positions_are_named_gaps_never_dropped_statements() {
    let prefix = "let ctx = cio_ctx_create();";
    for (label, statement) in [
        ("nested call argument", "wrapper(cio_ctx_destroy(ctx));"),
        ("returned call", "return cio_ctx_destroy(ctx);"),
        ("unknown callee", "helper(ctx);"),
        ("arity mismatch", "cio_ctx_destroy(ctx, ctx);"),
        ("expression argument", "cio_ctx_destroy(ctx + ctx);"),
        ("unbound constructor", "cio_ctx_create();"),
        ("wrong entity kind", "cio_chunk_close(ctx);"),
        ("undeclared entity", "cio_stream_destroy(nothing);"),
        ("shadowed identity", "let ctx = cio_ctx_create();"),
        ("plain assignment", "ctx = other;"),
        ("literal binding", "let n = 1;"),
        ("if block", "if (ready) { cio_ctx_destroy(ctx); }"),
        ("while block", "while ready { cio_ctx_destroy(ctx); }"),
        (
            "trailing operation after return",
            "return; cio_ctx_destroy(ctx);",
        ),
    ] {
        let source = format!("fn run() -> unit {{ {prefix} {statement} return; }}");
        let Ok(_) = parse_source_program(&source) else {
            panic!("{label}: fixture must parse so the row is not vacuous");
        };
        let (statements, sited, marked) = account_statements(&source);
        assert_eq!(sited, 1, "{label}: only the supported prefix is a site");
        assert!(marked >= 1 || statements == 1, "{label}");
        let derived = lifecycle(&source);
        assert!(
            derived
                .task
                .derivation_incomplete
                .iter()
                .any(|gap| gap.reason.contains("`run`")),
            "{label}: the gap names the function"
        );
    }
}

/// Rows 3.18 – 3.19. Lifecycle sites in a second function, or reached through
/// a helper call, never merge into one order; a function without sites still
/// has its statements accounted.
#[test]
fn e01_f3_helper_reached_and_cross_function_sites_stay_named_gaps() {
    let through_helper = "\
fn close(ctx: i32) -> unit {
    cio_ctx_destroy(ctx);
    return;
}
fn run() -> unit {
    let ctx = cio_ctx_create();
    close(ctx);
    return;
}
";
    let (statements, sited, marked) = account_statements(through_helper);
    assert_eq!((statements, sited, marked), (3, 1, 2));
    let derived = lifecycle(through_helper);
    let reasons = derived
        .task
        .derivation_incomplete
        .iter()
        .map(|gap| gap.reason.clone())
        .collect::<Vec<_>>();
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("unknown call effect `close`")),
        "{reasons:?}"
    );

    let split = "\
fn open() -> unit {
    let ctx = cio_ctx_create();
    return;
}
fn shut() -> unit {
    let other = cio_ctx_create();
    cio_ctx_destroy(other);
    return;
}
";
    let (statements, sited, _) = account_statements(split);
    assert_eq!((statements, sited), (3, 3));
    let derived = lifecycle(split);
    assert!(
        derived
            .task
            .derivation_incomplete
            .iter()
            .any(|gap| gap.reason.contains("appear in 2 functions"))
    );
    // Each function's entities are numbered from its own scan, and every one
    // of them is in the obligation set: none is lost to the merge refusal.
    assert_eq!(
        derived
            .task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .iter()
            .filter(|obligation| obligation.property == ObligationProperty::ContextDischarged)
            .count(),
        2
    );
}

/// Rows 3.20 – 3.22, deletion mutations. Deleting a teardown site keeps every
/// entity obligation (they come from creation sites) and changes the task;
/// deleting every lifecycle call leaves an empty inventory, which can never be
/// certified.
#[test]
fn e01_f3_deletions_change_the_task_and_an_emptied_inventory_cannot_certify() {
    let base = lifecycle(LIFECYCLE);
    let deleted = lifecycle(&LIFECYCLE.replace("    cio_chunk_close(ch);\n", ""));
    assert_ne!(base.task.task_digest(), deleted.task.task_digest());
    assert_eq!(
        base.task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .len(),
        deleted
            .task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .len(),
        "a deleted teardown never deletes the entity's obligation"
    );
    // The old honest schedule names a site the new inventory does not have.
    let stale = honest_schedule(&base);
    assert!(replay_lifecycle(&deleted, &marker_lifted(&deleted), stale).is_err());
    // The new unit's own schedule certifies its own task: in the trusted model
    // `cio_ctx_destroy` cascades through the open chunk, so this deletion is
    // not a leak. The deletion is visible as a new task, not as a refusal.
    assert!(
        replay_lifecycle(
            &deleted,
            &marker_lifted(&deleted),
            honest_schedule(&deleted),
        )
        .is_ok()
    );
    // Deleting the context teardown instead leaves everything live.
    let no_teardown = lifecycle(&LIFECYCLE.replace("    cio_ctx_destroy(ctx);\n", ""));
    let error = replay_lifecycle(
        &no_teardown,
        &marker_lifted(&no_teardown),
        honest_schedule(&no_teardown),
    )
    .unwrap_err();
    assert!(error.contains("chunk lifecycle model rejected"), "{error}");

    let empty = lifecycle("fn run() -> unit {\n    return;\n}\n");
    assert!(
        empty
            .task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .is_empty()
    );
    let witness = ChunkLifecycleWitness {
        task_digest: empty.task.task_digest(),
        schedule: Vec::new(),
    };
    let error = replay_lifecycle(&empty, &marker_lifted(&empty), witness).unwrap_err();
    assert!(
        error.contains("derived no chunk-lifecycle obligations"),
        "{error}"
    );
    let lifted = marker_lifted(&empty);
    let outcome = registry(
        VerifierCapability::ChunkLifecycle,
        &[],
        Box::new(|request| {
            safe(
                request,
                SemanticWitness::ChunkLifecycle(ChunkLifecycleWitness {
                    task_digest: request.task_digest.clone(),
                    schedule: Vec::new(),
                }),
            )
        }),
    )
    .verify_v2(
        &request(&lifted, VerifierCapability::ChunkLifecycle),
        &lifted,
        Some(&ChunkLifecycleReplay::new(
            empty.replay.lifecycle.as_ref().unwrap(),
        )),
    );
    assert_refused("empty inventory", &outcome, "QP016");
}

// ---------------------------------------------------------------------------
// E02-F2: chunk-lifecycle mutation matrix
// ---------------------------------------------------------------------------

fn lifecycle_dispatch(
    derived: &DerivedTask,
    task: &VerificationTask,
    witness: impl Fn(&VerificationRequestV2) -> SemanticWitness + Send + Sync + 'static,
    mutate: impl Fn(&mut VerificationResponseV2) + Send + Sync + 'static,
) -> VerificationOutcome {
    let checker = ChunkLifecycleReplay::new(derived.replay.lifecycle.as_ref().unwrap());
    registry(
        VerifierCapability::ChunkLifecycle,
        &[],
        Box::new(move |request| {
            let mut response = safe(request, witness(request));
            mutate(&mut response);
            response
        }),
    )
    .verify_v2(
        &request(task, VerifierCapability::ChunkLifecycle),
        task,
        Some(&checker),
    )
}

/// Row 4.1. The unconditional marker refuses the honest witness through the
/// real registry, and the provider is never asked.
#[test]
fn e02_f2_the_lifecycle_capability_never_reaches_safe_through_the_registry() {
    let derived = lifecycle(LIFECYCLE);
    let honest = honest_schedule(&derived);
    let asked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = asked.clone();
    let checker = ChunkLifecycleReplay::new(derived.replay.lifecycle.as_ref().unwrap());
    let outcome = registry(
        VerifierCapability::ChunkLifecycle,
        &[],
        Box::new(move |request| {
            seen.store(true, std::sync::atomic::Ordering::SeqCst);
            safe(request, SemanticWitness::ChunkLifecycle(honest.clone()))
        }),
    )
    .verify_v2(
        &request(&derived.task, VerifierCapability::ChunkLifecycle),
        &derived.task,
        Some(&checker),
    );
    assert_refused("unconditional marker", &outcome, "QP016");
    assert!(!asked.load(std::sync::atomic::Ordering::SeqCst));
}

/// Rows 4.2 – 4.20. Under the marker-lifted probe, the honest schedule
/// certifies (so the layers are not vacuous) and every envelope, binding and
/// schedule mutation is refused by a layer of its own.
#[test]
fn e02_f2_marker_lifted_probe_refuses_every_envelope_and_schedule_mutation() {
    let derived = lifecycle(LIFECYCLE);
    let task = marker_lifted(&derived);
    let honest = {
        let mut witness = honest_schedule(&derived);
        witness.task_digest = task.task_digest();
        witness
    };
    let control = {
        let honest = honest.clone();
        lifecycle_dispatch(
            &derived,
            &task,
            move |_| SemanticWitness::ChunkLifecycle(honest.clone()),
            |_| {},
        )
    };
    assert_eq!(
        control.verdict,
        ProposedVerdict::Safe,
        "{:?}",
        control.diagnostics
    );
    assert_eq!(
        control.certificate.as_ref().unwrap().evidence().coverage,
        task.coverage_for(VerifierCapability::ChunkLifecycle)
    );

    type Mutation = (&'static str, &'static str, fn(&mut VerificationResponseV2));
    fn schedule(response: &mut VerificationResponseV2) -> &mut ChunkLifecycleWitness {
        let SemanticWitness::ChunkLifecycle(witness) =
            &mut response.evidence.as_mut().unwrap().witness
        else {
            unreachable!()
        };
        witness
    }
    let rows: &[Mutation] = &[
        ("coverage emptied", "QP009", |r| {
            r.evidence.as_mut().unwrap().coverage.clear()
        }),
        ("coverage padded", "QP009", |r| {
            r.evidence
                .as_mut()
                .unwrap()
                .coverage
                .insert("chunk_lifecycle:invented".into());
        }),
        ("one obligation dropped from coverage", "QP009", |r| {
            let coverage = &mut r.evidence.as_mut().unwrap().coverage;
            let first = coverage.iter().next().unwrap().clone();
            coverage.remove(&first);
        }),
        ("assumptions relabelled", "QP009", |r| {
            r.evidence
                .as_mut()
                .unwrap()
                .assumptions_used
                .insert("lifecycle_trusted".into(), true);
        }),
        ("evidence version 3", "QP009", |r| {
            r.evidence.as_mut().unwrap().evidence_version = 3
        }),
        ("nondeterministic", "QP009", |r| {
            r.evidence.as_mut().unwrap().reproducibility.deterministic = false
        }),
        ("witness bound to another task", "QP009", |r| {
            schedule(r).task_digest = "d".repeat(64)
        }),
        ("site omitted", "QP009", |r| {
            schedule(r).schedule.remove(5);
        }),
        ("site duplicated", "QP009", |r| {
            let copy = schedule(r).schedule[5].clone();
            schedule(r).schedule.push(copy);
        }),
        ("phantom site", "QP009", |r| {
            let mut copy = schedule(r).schedule[5].clone();
            copy.site.span_start += 4096;
            copy.site.span_end += 4096;
            schedule(r).schedule.push(copy);
        }),
        ("site re-filed under another unit", "QP009", |r| {
            for bound in &mut schedule(r).schedule {
                bound.site.file = "other.qc".into();
            }
        }),
        ("commit relabelled as rollback", "QP009", |r| {
            schedule(r).schedule[4].operation =
                ChunkOperationRecord::RollbackTransaction { chunk: 0 };
        }),
        ("chunk retargeted", "QP009", |r| {
            schedule(r).schedule[5].operation = ChunkOperationRecord::CloseChunk {
                chunk: 9,
                delete: false,
            };
        }),
        ("order swapped", "QP009", |r| {
            schedule(r).schedule.swap(3, 4)
        }),
        ("schedule emptied", "QP009", |r| {
            schedule(r).schedule.clear()
        }),
        ("wrong witness kind", "QP009", |r| {
            let digest = schedule(r).task_digest.clone();
            r.evidence.as_mut().unwrap().witness =
                SemanticWitness::ContractObservation(ContractObservationWitness {
                    task_digest: digest,
                    runs: Vec::new(),
                });
        }),
        ("unsafe allegation", "QP010", |r| {
            r.verdict = ProposedVerdict::Unsafe
        }),
        ("safe without evidence", "QP008", |r| r.evidence = None),
    ];
    for (label, code, mutation) in rows {
        let honest = honest.clone();
        let outcome = lifecycle_dispatch(
            &derived,
            &task,
            move |_| SemanticWitness::ChunkLifecycle(honest.clone()),
            *mutation,
        );
        assert_refused(label, &outcome, code);
        // The obligation is never dropped from the core's inventory.
        assert_eq!(
            compose_verification_with_inventory(
                vec![outcome],
                &task.coverage_for(VerifierCapability::ChunkLifecycle)
            )
            .verdict,
            ProposedVerdict::Unknown,
            "{label}"
        );
    }
}

/// Rows 4.21 – 4.24, per-obligation attribution. `ChunkLifecycleReplay`
/// decides each obligation against the replayed final state; it does not return
/// the whole task's coverage. Each row isolates one obligation.
#[test]
fn e02_f2_each_obligation_is_attributed_to_its_own_entity_state() {
    let derived = lifecycle(LIFECYCLE);
    let task = marker_lifted(&derived);
    let honest = honest_schedule(&derived);

    // An obligation about an entity the replay never created is undischarged.
    for entity in [
        ChunkEntityRef::Context { id: 7 },
        ChunkEntityRef::Stream { id: 7 },
        ChunkEntityRef::Chunk { id: 7 },
    ] {
        let property = match entity {
            ChunkEntityRef::Context { .. } => ObligationProperty::ContextDischarged,
            ChunkEntityRef::Stream { .. } => ObligationProperty::StreamDischarged,
            ChunkEntityRef::Chunk { .. } => ObligationProperty::ChunkDischarged,
        };
        let mut forged = task.clone();
        let template = forged.obligations[0].clone();
        let subject = ObligationSubject::ChunkEntity { entity };
        forged.obligations.push(Obligation {
            obligation_id: forged.obligation_id(
                VerifierCapability::ChunkLifecycle,
                property,
                &subject,
            ),
            property,
            subject,
            ..template
        });
        forged.obligations.sort();
        // The CONF-09 binding refuses the forged task outright ...
        let error = replay_lifecycle(&derived, &forged, honest.clone()).unwrap_err();
        assert_eq!(error, TASK_NOT_DERIVED_WITH_INVENTORY);
        // ... and underneath it the obligation is decided on its own entity.
        let error = replay_rebound(&derived, &forged, honest.clone()).unwrap_err();
        assert!(error.contains("is not discharged"), "{error}");
    }

    // A property paired with the wrong subject kind is never discharged.
    for (property, subject) in [
        (
            ObligationProperty::ContextDischarged,
            ObligationSubject::ChunkEntity {
                entity: ChunkEntityRef::Chunk { id: 0 },
            },
        ),
        (
            ObligationProperty::ObservationCoverageComplete,
            ObligationSubject::Unit,
        ),
        (
            ObligationProperty::ChunkDischarged,
            ObligationSubject::Function {
                symbol: "run".into(),
                translation_unit: TU.into(),
            },
        ),
    ] {
        let mut forged = task.clone();
        let template = forged.obligations[0].clone();
        forged.obligations.push(Obligation {
            obligation_id: forged.obligation_id(
                VerifierCapability::ChunkLifecycle,
                property,
                &subject,
            ),
            property,
            subject,
            ..template
        });
        forged.obligations.sort();
        assert!(replay_lifecycle(&derived, &forged, honest.clone()).is_err());
        let error = replay_rebound(&derived, &forged, honest.clone()).unwrap_err();
        assert!(error.contains("is not discharged"), "{error}");
    }

    // An open transaction is refused: the obligation set includes
    // `TransactionSettled`, and the trusted model rejects the schedule.
    let open_tx = lifecycle(&LIFECYCLE.replace("    cio_chunk_tx_commit(ch);\n", ""));
    assert!(
        open_tx
            .task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .iter()
            .any(|obligation| obligation.property == ObligationProperty::TransactionSettled)
    );
    assert!(
        replay_lifecycle(
            &open_tx,
            &marker_lifted(&open_tx),
            honest_schedule(&open_tx)
        )
        .is_err()
    );

    // The honest acceptance covers exactly the task's lifecycle obligations.
    assert_eq!(
        replay_lifecycle(&derived, &task, honest).unwrap(),
        task.coverage_for(VerifierCapability::ChunkLifecycle)
    );
}

/// Rows 4.25 – 4.27, task/inventory binding (repaired by CONF-09). A checker
/// built over one unit's inventory must refuse a task the core derived for a
/// different unit, even when the two obligation shapes are identical.
/// `broken` begins a second transaction instead of committing, so its own
/// schedule is refused by the trusted model; `LIFECYCLE` commits. Both derive
/// the same five obligation shapes.
#[test]
fn e02_f2_a_checker_refuses_a_task_derived_for_another_unit() {
    let closes = lifecycle(LIFECYCLE);
    let broken_source = LIFECYCLE.replace("cio_chunk_tx_commit(ch);", "cio_chunk_tx_begin(ch);");
    let leaks = lifecycle(&broken_source);
    assert!(
        replay_lifecycle(&leaks, &marker_lifted(&leaks), honest_schedule(&leaks)).is_err(),
        "the other unit's own schedule is refused, so certifying its task is unsound"
    );
    let shape = |derived: &DerivedTask| {
        derived
            .task
            .obligations_for(VerifierCapability::ChunkLifecycle)
            .iter()
            .map(|obligation| (obligation.property, obligation.subject.canonical()))
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(shape(&closes), shape(&leaks), "the row is not vacuous");
    let leak_task = marker_lifted(&leaks);
    let mut witness = honest_schedule(&closes);
    witness.task_digest = leak_task.task_digest();
    // Before CONF-09 the checker did not bind its task: with the binding
    // stripped, the other unit's task is certified from this unit's replay.
    assert!(
        replay_rebound(&closes, &leak_task, witness.clone()).is_ok(),
        "the accepted mutation the binding repairs"
    );
    let error = replay_lifecycle(&closes, &leak_task, witness.clone()).unwrap_err();
    assert_eq!(error, TASK_NOT_DERIVED_WITH_INVENTORY);
    // The same refusal through the real registry.
    let outcome = lifecycle_dispatch(
        &closes,
        &leak_task,
        move |_| SemanticWitness::ChunkLifecycle(witness.clone()),
        |_| {},
    );
    assert_refused("mispaired task", &outcome, "QP009");

    // A task re-filed under another translation unit is refused as well.
    let mut moved = marker_lifted(&closes);
    moved.unit.translation_unit = "other.qc".into();
    assert!(replay_lifecycle(&closes, &moved, honest_schedule(&closes)).is_err());
    // And the original pairing still certifies: separation, not refusal.
    assert!(replay_lifecycle(&closes, &marker_lifted(&closes), honest_schedule(&closes)).is_ok());
}

/// Rows 4.28 – 4.29, cached summaries. No derivation or replay cache exists on
/// this route; these pins make one that ignored a semantic change fail.
#[test]
fn e02_f2_no_derivation_or_replay_state_survives_a_changed_unit() {
    let one = LIFECYCLE;
    let two = LIFECYCLE.replace("cio_chunk_tx_commit", "cio_chunk_tx_rollback");
    let first = [
        lifecycle(one),
        lifecycle(&two),
        lifecycle(one),
        lifecycle(&two),
    ];
    assert_eq!(first[0], first[2]);
    assert_eq!(first[1], first[3]);
    assert_ne!(first[0].task.task_digest(), first[1].task.task_digest());

    // One checker, three calls: admit, refuse a stale witness, admit again.
    let task = marker_lifted(&first[0]);
    let checker = ChunkLifecycleReplay::new(first[0].replay.lifecycle.as_ref().unwrap());
    let honest = SemanticWitness::ChunkLifecycle(honest_schedule(&first[0]));
    let stale = SemanticWitness::ChunkLifecycle(honest_schedule(&first[1]));
    assert!(checker.check(&task, &honest).is_ok());
    assert!(checker.check(&task, &stale).is_err());
    assert!(checker.check(&task, &honest).is_ok());
}

// ---------------------------------------------------------------------------
// E01-F4: observation-hook obligation inventory
// ---------------------------------------------------------------------------

/// Rows 5.1 – 5.3. The denominator is the manifest's required-hook set: each
/// required hook resolved to exactly one `extern fn` contract derives one
/// `ObservationChecked`, plus one provider-keyed `ObservationCoverageComplete`.
/// A declared contract that no hook requires derives nothing.
#[test]
fn e01_f4_each_required_hook_derives_one_obligation_and_one_coverage_claim() {
    let derived = observation(TWO_HOOKS, &["resize", "flush"]);
    assert!(
        !derived
            .task
            .is_incomplete_for(VerifierCapability::ObservationHooks)
    );
    let checked = derived
        .task
        .obligations_for(VerifierCapability::ObservationHooks)
        .into_iter()
        .filter_map(|obligation| match &obligation.subject {
            ObligationSubject::ObservedContract { function, .. } => {
                assert_eq!(obligation.property, ObligationProperty::ObservationChecked);
                Some(function.clone())
            }
            ObligationSubject::Unit => {
                assert_eq!(
                    obligation.property,
                    ObligationProperty::ObservationCoverageComplete
                );
                None
            }
            other => panic!("unexpected subject {other:?}"),
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(
        checked,
        BTreeSet::from(["flush".to_owned(), "resize".to_owned()])
    );
    assert_eq!(derived.task.obligations.len(), 3);

    let one = observation(TWO_HOOKS, &["resize"]);
    assert_eq!(
        one.task.obligations.len(),
        2,
        "unrequired contracts derive nothing"
    );
    assert_eq!(
        one.replay
            .observation
            .as_ref()
            .unwrap()
            .required_hooks
            .keys()
            .collect::<Vec<_>>(),
        ["resize"]
    );
}

/// Rows 5.4 – 5.8. A required hook that does not resolve to exactly one
/// `extern fn` contract is a named gap, never a dropped hook.
#[test]
fn e01_f4_unresolved_required_hooks_are_named_gaps() {
    for (label, source, hook, reason) in [
        (
            "no contract at all",
            TWO_HOOKS,
            "absent",
            "has no `extern fn` contract",
        ),
        (
            "extern fn without a contract",
            "extern fn resize() -> unit;",
            "resize",
            "has no `extern fn` contract",
        ),
        (
            "defined fn with the hook's name",
            "fn resize() -> unit { return; }",
            "resize",
            "has no `extern fn` contract",
        ),
    ] {
        let derived = observation(source, &[hook]);
        assert!(
            derived
                .task
                .derivation_incomplete
                .iter()
                .any(|gap| gap.reason.contains(reason)),
            "{label}: {:?}",
            derived.task.derivation_incomplete
        );
        assert!(
            derived
                .replay
                .observation
                .as_ref()
                .unwrap()
                .required_hooks
                .is_empty(),
            "{label}"
        );
    }

    // An unparseable trusted contract module is a named gap.
    let derived = derive_with(
        TWO_HOOKS,
        VerifierCapability::ObservationHooks,
        &["resize"],
        Some(PLUGIN),
        Some(BTreeMap::from([
            (TU.to_owned(), TWO_HOOKS.to_owned()),
            ("broken.qc".to_owned(), "extern fn (".to_owned()),
        ])),
    );
    assert!(
        derived
            .task
            .derivation_incomplete
            .iter()
            .any(|gap| gap.reason.contains("`broken.qc` does not parse"))
    );

    // The same contract in two modules is ambiguous, not last-write-wins.
    let derived = derive_with(
        TWO_HOOKS,
        VerifierCapability::ObservationHooks,
        &["resize"],
        Some(PLUGIN),
        Some(BTreeMap::from([
            (TU.to_owned(), TWO_HOOKS.to_owned()),
            ("copy.qc".to_owned(), TWO_HOOKS.to_owned()),
        ])),
    );
    assert!(derived.task.derivation_incomplete.iter().any(|gap| {
        gap.reason
            .contains("ambiguous observation contract `resize`")
    }));
}

/// Rows 5.9 – 5.11. The coverage claim is keyed by the provider and by the
/// resolved hook set; an empty required set derives nothing and can never be
/// certified; deleting a contract retires the task.
#[test]
fn e01_f4_coverage_identity_empty_denominators_and_deletions() {
    let one = observation(TWO_HOOKS, &["resize", "flush"]);
    let other_provider = derive_with(
        TWO_HOOKS,
        VerifierCapability::ObservationHooks,
        &["resize", "flush"],
        Some("qcore.other_provider"),
        None,
    );
    let fewer = observation(TWO_HOOKS, &["resize"]);
    let coverage_id = |derived: &DerivedTask| {
        derived
            .task
            .obligations
            .iter()
            .find(|obligation| {
                obligation.property == ObligationProperty::ObservationCoverageComplete
            })
            .unwrap()
            .obligation_id
            .clone()
    };
    let ids = BTreeSet::from([
        coverage_id(&one),
        coverage_id(&other_provider),
        coverage_id(&fewer),
    ]);
    assert_eq!(ids.len(), 3, "the coverage claim names its own denominator");

    let empty = observation(TWO_HOOKS, &[]);
    assert!(empty.task.obligations.is_empty());
    assert!(observe(&empty, &empty.task, good_runs()).is_err());
    let outcome = registry(
        VerifierCapability::ObservationHooks,
        &[],
        Box::new(|request| {
            safe(
                request,
                SemanticWitness::ContractObservation(ContractObservationWitness {
                    task_digest: request.task_digest.clone(),
                    runs: good_runs(),
                }),
            )
        }),
    )
    .verify_v2(
        &request(&empty.task, VerifierCapability::ObservationHooks),
        &empty.task,
        Some(&ContractObservationReplay::new(
            empty.replay.observation.as_ref().unwrap(),
        )),
    );
    assert_refused("empty denominator", &outcome, "QP016");

    let removed = observation(
        &TWO_HOOKS.replace(
            "extern fn flush() -> unit contract { requires pending >= 0; ensures normal pending == 0; };",
            "",
        ),
        &["resize", "flush"],
    );
    assert!(
        removed
            .task
            .is_incomplete_for(VerifierCapability::ObservationHooks)
    );
    assert_ne!(one.task.task_digest(), removed.task.task_digest());
}

// ---------------------------------------------------------------------------
// E02-F2: observation-hook mutation matrix
// ---------------------------------------------------------------------------

/// Rows 6.1 – 6.7, per-obligation attribution. A witness that satisfies one
/// hook never covers another, and no partial coverage is ever returned.
#[test]
fn e02_f2_observation_obligations_are_attributed_hook_by_hook() {
    let derived = observation(TWO_HOOKS, &["resize", "flush"]);
    let task = &derived.task;
    assert_eq!(
        observe(&derived, task, good_runs()).unwrap(),
        task.coverage_for(VerifierCapability::ObservationHooks)
    );
    for (label, runs) in [
        (
            "only resize observed",
            vec![observed_run("resize", &[("size", 4), ("live", 1)])],
        ),
        (
            "only flush observed",
            vec![observed_run("flush", &[("pending", 0)])],
        ),
        (
            "flush observed under resize's name",
            vec![
                observed_run("resize", &[("size", 4), ("live", 1)]),
                observed_run("resize", &[("pending", 0)]),
            ],
        ),
        (
            "flush postcondition false",
            vec![
                observed_run("resize", &[("size", 4), ("live", 1)]),
                observed_run("flush", &[("pending", 3)]),
            ],
        ),
        (
            "flush precondition dodged",
            vec![
                observed_run("resize", &[("size", 4), ("live", 1)]),
                observed_run("flush", &[("pending", -1)]),
            ],
        ),
    ] {
        assert!(observe(&derived, task, runs).is_err(), "{label}");
    }
    // A violating run alongside a satisfying one is still a violation.
    let mut runs = good_runs();
    runs.push(observed_run("flush", &[("pending", 2)]));
    assert!(observe(&derived, task, runs).is_err());
}

/// Rows 6.8 – 6.12, task/inventory binding for observation replay. A checker
/// refuses a task whose obligations name a hook its inventory never required,
/// a task pinned to different contract text, and a task re-filed for another
/// provider's coverage claim.
#[test]
fn e02_f2_observation_checker_refuses_tasks_of_another_denominator() {
    let narrow = observation(TWO_HOOKS, &["resize"]);
    let wide = observation(TWO_HOOKS, &["resize", "flush"]);
    // Inventory requires {resize}; the task requires {resize, flush}.
    assert!(observe(&narrow, &wide.task, good_runs()).is_err());
    // Inventory requires {resize, flush}; the task requires {resize}: the
    // inventory's own denominator is still demanded in full, and the task's
    // coverage claim (keyed by {resize}) is not the inventory's.
    assert!(
        observe(
            &wide,
            &narrow.task,
            vec![observed_run("resize", &[("size", 4), ("live", 1)])]
        )
        .is_err()
    );
    let other_provider = derive_with(
        TWO_HOOKS,
        VerifierCapability::ObservationHooks,
        &["resize", "flush"],
        Some("qcore.other_provider"),
        None,
    );
    // The coverage claim of another provider over the same hooks: refused by
    // the CONF-09 binding, which is the only layer that separates them.
    assert_eq!(
        observe(&wide, &other_provider.task, good_runs()).unwrap_err(),
        TASK_NOT_DERIVED_WITH_INVENTORY
    );
    assert!(observe_rebound(&wide, &other_provider.task, good_runs()).is_ok());
    // The derived task re-filed under another translation unit: the per-hook
    // identifiers no longer recompute from the presented task.
    let mut moved = wide.task.clone();
    moved.unit.translation_unit = "other.qc".into();
    assert_eq!(
        observe(&wide, &moved, good_runs()).unwrap_err(),
        TASK_NOT_DERIVED_WITH_INVENTORY
    );
    let edited = observation(
        &TWO_HOOKS.replace("ensures normal live == 1", "ensures normal live >= 0"),
        &["resize", "flush"],
    );
    assert!(observe(&wide, &edited.task, good_runs()).is_err());
    assert!(observe(&edited, &wide.task, good_runs()).is_err());
}

/// Rows 6.13 – 6.23, through the real registry. Envelope and run mutations of
/// an honest two-hook proposal are each refused, and composition over the
/// core's inventory stays `Unknown`.
#[test]
fn e02_f2_observation_registry_refuses_every_envelope_and_run_mutation() {
    let derived = observation(TWO_HOOKS, &["resize", "flush"]);
    let dispatch = |mutate: fn(&mut VerificationResponseV2)| {
        let checker = ContractObservationReplay::new(derived.replay.observation.as_ref().unwrap());
        registry(
            VerifierCapability::ObservationHooks,
            &["resize", "flush"],
            Box::new(move |request| {
                let mut response = safe(
                    request,
                    SemanticWitness::ContractObservation(ContractObservationWitness {
                        task_digest: request.task_digest.clone(),
                        runs: good_runs(),
                    }),
                );
                mutate(&mut response);
                response
            }),
        )
        .verify_v2(
            &request(&derived.task, VerifierCapability::ObservationHooks),
            &derived.task,
            Some(&checker),
        )
    };
    let control = dispatch(|_| {});
    assert_eq!(
        control.verdict,
        ProposedVerdict::Safe,
        "{:?}",
        control.diagnostics
    );
    assert!(
        control
            .certificate
            .as_ref()
            .unwrap()
            .task()
            .unwrap()
            .bounds
            .observed_runs_only,
        "a certificate on this route is never a static source claim"
    );

    fn runs(response: &mut VerificationResponseV2) -> &mut Vec<ObservedRun> {
        let SemanticWitness::ContractObservation(witness) =
            &mut response.evidence.as_mut().unwrap().witness
        else {
            unreachable!()
        };
        &mut witness.runs
    }
    type Row = (&'static str, &'static str, fn(&mut VerificationResponseV2));
    let rows: &[Row] = &[
        ("coverage missing the per-hook obligation", "QP009", |r| {
            let coverage = &mut r.evidence.as_mut().unwrap().coverage;
            let first = coverage.iter().next().unwrap().clone();
            coverage.remove(&first);
        }),
        (
            "coverage padded with another provider's claim",
            "QP009",
            |r| {
                r.evidence
                    .as_mut()
                    .unwrap()
                    .coverage
                    .insert("observation_hooks:000000000000000000000000".into());
            },
        ),
        (
            "observations_trusted dropped from assumptions_used",
            "QP009",
            |r| {
                r.evidence
                    .as_mut()
                    .unwrap()
                    .assumptions_used
                    .remove("observations_trusted");
            },
        ),
        ("one hook's run removed", "QP009", |r| {
            runs(r).pop();
        }),
        ("run profile relabelled", "QP009", |r| {
            runs(r)[1].binding.profile = "other".into()
        }),
        ("run identity unbound", "QP009", |r| {
            runs(r)[0].binding.emitted_source_digest = String::new()
        }),
        (
            "observation retargeted to an unrequired hook",
            "QP009",
            |r| runs(r)[1].observations[0].hook = "other".into(),
        ),
        ("function and hook disagree", "QP009", |r| {
            runs(r)[0].observations[0].function = "flush".into()
        }),
        ("witness bound to another task", "QP009", |r| {
            let SemanticWitness::ContractObservation(witness) =
                &mut r.evidence.as_mut().unwrap().witness
            else {
                unreachable!()
            };
            witness.task_digest = "e".repeat(64);
        }),
        ("chunk witness for an observation task", "QP009", |r| {
            r.evidence.as_mut().unwrap().witness =
                SemanticWitness::ChunkLifecycle(ChunkLifecycleWitness {
                    task_digest: r
                        .evidence
                        .as_ref()
                        .unwrap()
                        .witness
                        .task_digest()
                        .to_owned(),
                    schedule: Vec::new(),
                })
        }),
    ];
    for (label, code, mutation) in rows {
        let outcome = dispatch(*mutation);
        assert_refused(label, &outcome, code);
        assert_eq!(
            compose_verification_with_inventory(
                vec![outcome],
                &derived
                    .task
                    .coverage_for(VerifierCapability::ObservationHooks)
            )
            .verdict,
            ProposedVerdict::Unknown,
            "{label}"
        );
    }
}

/// Rows 6.24 – 6.25, cached summaries. Derivation and replay are pure.
#[test]
fn e02_f2_no_observation_state_survives_a_changed_contract() {
    let a = TWO_HOOKS;
    let b = TWO_HOOKS.replace("ensures normal pending == 0", "ensures normal pending <= 1");
    let derived = [
        observation(a, &["resize", "flush"]),
        observation(&b, &["resize", "flush"]),
        observation(a, &["resize", "flush"]),
    ];
    assert_eq!(derived[0], derived[2]);
    assert_ne!(derived[0].task.task_digest(), derived[1].task.task_digest());
    // A run that satisfies only the weaker `b` contract.
    let lenient = vec![
        observed_run("resize", &[("size", 4), ("live", 1)]),
        observed_run("flush", &[("pending", 1)]),
    ];
    assert!(observe(&derived[1], &derived[1].task, lenient.clone()).is_ok());
    assert!(observe(&derived[0], &derived[0].task, lenient.clone()).is_err());
    assert!(observe(&derived[1], &derived[1].task, lenient).is_ok());
}
