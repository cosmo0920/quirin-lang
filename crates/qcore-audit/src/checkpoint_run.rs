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

//! Per-configuration `quirin-audit current` checkpoints.
//!
//! Every planned compile configuration becomes one complete `.qo`. A worker
//! seals its file before the ordered consumer publishes console output, so a
//! slow earlier unit does not prevent later completed units surviving an
//! interruption. Composition checks the complete plan before publication and
//! folds the one-unit files in route order. A resumed unit is reused only after
//! its run identity and freshly prepared unit fingerprint match.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyFunctionScope, prepare_translation_unit,
};
use qcore_schemas::sha256_hex;
use serde_json::{Value, json};

use crate::checkpoint::{
    AnalyzerIdentity, BinaryValue, CategoryCount, CertificateOutcome, CertificateRecord,
    CertificatesSection, Checkpoint, CheckpointReader, CompilerIdentity, ContractSetIdentity,
    ContractsSection, CountsRecord, EnvironmentValue, GlobalSection, GroupIdentity, HeldCallRecord,
    HeldFunction, HeldRetentionRecord, IdentitySection, LockDigest, ModuleDigest,
    PendingMarkerRecord, PlanSection, PlannedGroup, PreparationFacts, PrepassCheckpoint,
    PrepassIdentitySection, PrepassProvenanceSection, ProvenanceSection, ResultSection, RowMembers,
    RowStepSection, RunIdentity, UnitFingerprint, UnitKey, exact_json, json_sha256, split_row,
};
use crate::compile_db::{CompileEntry, EffectiveInput, compile_task_identity, compiler_options};
use crate::current::CurrentAudit;
use crate::current_route::{ConfiguredTask, CurrentRoute, TaskInput, evaluate_task, task_dispatch};
use crate::held_retentions::HeldRetentions;
use crate::parallel::run_ordered;
use crate::pending_review::HeldCalls;
use crate::projection::AuditCounts;
use crate::report::UnitRefusal;

/// The report's revision key, as [`CurrentAudit::finish`] writes it.
pub(crate) const REVISION_KEY: &str = "fluent_bit_revision";
/// How often a group's resident set size is sampled.
const RSS_SAMPLE_INTERVAL: Duration = Duration::from_millis(10);
/// The run record written beside the checkpoints (provenance only).
pub const RUN_RECORD: &str = "checkpoint-run.json";
/// Card **CHECKPOINT-RESUME-REPAYS-PREPASSES**: the pre-pass checkpoint
/// sealed beside the unit `.qo` files. Uses `.qop` (not `.qo`) so `*.qo`
/// unit verification/composition and stale-unit scans never match it.
pub const PREPASS_CHECKPOINT: &str = "prepass.qop";

/// Provenance of the pre-pass checkpoint step, recorded in `checkpoint-run.json`.
#[derive(Clone, Debug)]
pub(crate) struct PrepassRecord {
    pub decision: &'static str,
    pub reason: String,
    pub member_wall_time_ms: u64,
    pub sync_wall_time_ms: u64,
    pub content_sha256: String,
}

/// Where checkpoints go, and whether matching ones are reused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckpointOptions {
    pub directory: PathBuf,
    pub resume: bool,
}

/// The route's plan, as `run_current_route` built it.
#[derive(Clone)]
pub(crate) struct RoutePlan<'a> {
    pub preamble: Vec<String>,
    pub headers: Vec<String>,
    /// Per group, the group-wide refusal its units inherit.
    pub unresolved: Vec<Option<&'a str>>,
    pub tasks: Vec<ConfiguredTask<'a>>,
}

/// One group of the route plan, or one expanded checkpoint unit.
struct Group<'a> {
    label: String,
    header: String,
    unresolved: Option<String>,
    tasks: Vec<ConfiguredTask<'a>>,
}

/// One phase of a checkpointed run: whether any unit hit a gateway failure,
/// the composed rows' custody and bounds refutations, and the phase's
/// composed outputs, staged and not yet published.
pub(crate) struct PhaseOutcome {
    pub failed: bool,
    pub refutations: qcore_schemas::contract_refutation::RefutationTable,
    pub bounds_refutations: BTreeSet<String>,
    pub staged: Staged,
}

/// Refuse process-global modes that checkpoints cannot faithfully reproduce.
pub(crate) fn validate_environment() -> Result<(), String> {
    let census = qcore_c_gateway::active_census_sinks();
    if !census.is_empty() {
        return Err(format!(
            "checkpoints refuse a census run: census streams {census:?} are process-global and \
             record in analysis order, so a group's checkpoint could not stand for its share of them"
        ));
    }
    // Card CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS (rule 14j): a `.qo`
    // checkpoint carries no bounds rows, body evidence or bounds environment,
    // and its identity names neither the bounds environment nor its
    // refutation table, so a reused or composed run would omit the rows the
    // selection asks for. Refused, never silently partial.
    // Card NULL-SAFETY-PROPERTY: likewise for the null selection.
    if std::env::var_os(crate::projection::NULL_SELECTION).is_some() {
        return Err(format!(
            "checkpoints refuse the null selection ({}): a checkpoint carries no null rows and \
             its identity names no null environment, so a reused or composed run would omit the \
             requested rows; run without --checkpoints",
            crate::projection::NULL_SELECTION
        ));
    }
    // Card OUTER-CONTRACT (rule 31): likewise for the runtime projection.
    if crate::outer_selection::selected() {
        return Err(format!(
            "checkpoints refuse the runtime projection ({}): a checkpoint carries no outer \
             environment or reach and its identity names neither, so a reused or composed run \
             would omit the requested projection; run without --checkpoints",
            crate::outer_selection::PROJECTION
        ));
    }
    // Card W45-FB-ENGINE-PROGRESS-MEASURE (rule 44): likewise for the
    // loop-measure fact.
    if std::env::var_os(crate::projection::LOOP_MEASURE_SELECTION).is_some() {
        return Err(format!(
            "checkpoints refuse the loop-measure selection ({}): a checkpoint carries no \
             loop-measure rows and its identity names none, so a reused or composed run would \
             omit the requested rows; run without --checkpoints",
            crate::projection::LOOP_MEASURE_SELECTION
        ));
    }
    Ok(())
}

/// Card **CHECKPOINT-RESUME-REPAYS-PREPASSES**: load checkpointed member-facts
/// (12n) and sync (10p/10q) pre-pass products when `--resume` is active and
/// every input digest matches `prepass.qop`, or fail closed by running both
/// pre-passes fresh and sealing a new `prepass.qop`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_or_compute_prepasses(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    root: &Path,
    database_sha256: &str,
    monkey_database_sha256: Option<&str>,
    prepass_entries: &[CompileEntry],
    scope: &crate::member_prepass::Scope,
    scope_file_path: &Path,
    options: &CheckpointOptions,
    verbose: bool,
) -> Result<
    (
        Option<crate::member_prepass::Prepass>,
        Option<crate::sync_prepass::SyncPrepass>,
        PrepassRecord,
    ),
    String,
> {
    fs::create_dir_all(&options.directory)
        .map_err(|error| format!("{}: {error}", options.directory.display()))?;
    let identity = prepass_identity(
        route,
        audit,
        root,
        database_sha256,
        monkey_database_sha256,
        prepass_entries,
        scope,
        scope_file_path,
        options,
    )?;
    let path = options.directory.join(PREPASS_CHECKPOINT);
    let reason = if options.resume {
        match try_reuse_prepass(&path, &identity) {
            Ok((member_prepass, sync_prepass, content)) => {
                eprintln!("prepass checkpoint: reused (prepass identity equal)");
                return Ok((
                    member_prepass,
                    sync_prepass,
                    PrepassRecord {
                        decision: "reused",
                        reason: "prepass identity equal".to_owned(),
                        member_wall_time_ms: 0,
                        sync_wall_time_ms: 0,
                        content_sha256: content,
                    },
                ));
            }
            Err(reason) => reason,
        }
    } else {
        "resume not requested".to_owned()
    };

    let member_started = Instant::now();
    if verbose {
        eprintln!(
            "[current-audit] member facts pre-pass: {} unit(s), {} worker(s)",
            prepass_entries.len(),
            route.jobs
        );
    }
    let prepass_phase = crate::route_progress::Phase::begin(
        "member facts pre-pass",
        prepass_entries.len(),
        route.jobs,
    );
    let member_prepass = crate::member_prepass::run(
        prepass_entries,
        audit.contracts(),
        scope,
        Some(root),
        route.jobs,
    );
    prepass_phase.end(if member_prepass.is_some() {
        "read"
    } else {
        "not run"
    });
    let member_wall_time_ms = member_started.elapsed().as_millis() as u64;
    if verbose {
        eprintln!("[current-audit] member facts pre-pass complete in {member_wall_time_ms} ms");
    }

    let sync_started = Instant::now();
    if verbose {
        eprintln!(
            "[current-audit] sync pre-pass: {} unit(s)",
            prepass_entries.len()
        );
    }
    let sync_phase =
        crate::route_progress::Phase::begin("sync pre-pass", prepass_entries.len(), route.jobs);
    let sync_prepass = crate::sync_prepass::run_for_entries(prepass_entries, audit.contracts());
    sync_phase.end(if sync_prepass.is_some() {
        "read"
    } else {
        "not run"
    });
    let sync_wall_time_ms = sync_started.elapsed().as_millis() as u64;
    if verbose {
        eprintln!("[current-audit] sync pre-pass complete in {sync_wall_time_ms} ms");
        if let Some(prepass) = &sync_prepass {
            eprintln!("[current-audit] sync pre-pass: {}", prepass.path_cuts);
        }
    }

    let provenance = PrepassProvenanceSection {
        member_wall_time_ms,
        sync_wall_time_ms,
        jobs: route.jobs as u64,
    };
    let (bytes, content) = PrepassCheckpoint::seal_from(
        &identity,
        member_prepass.as_ref(),
        sync_prepass.as_ref(),
        &provenance,
    )?;
    write_atomically(&path, &bytes)?;
    eprintln!("prepass checkpoint: computed ({reason})");
    Ok((
        member_prepass,
        sync_prepass,
        PrepassRecord {
            decision: "computed",
            reason,
            member_wall_time_ms,
            sync_wall_time_ms,
            content_sha256: content,
        },
    ))
}

fn try_reuse_prepass(
    path: &Path,
    expected: &PrepassIdentitySection,
) -> Result<
    (
        Option<crate::member_prepass::Prepass>,
        Option<crate::sync_prepass::SyncPrepass>,
        String,
    ),
    String,
> {
    if !path.exists() {
        return Err("no prepass checkpoint".into());
    }
    let (stored, content) = PrepassCheckpoint::open_and_verify(path)
        .map_err(|error| format!("prepass checkpoint refused: {error}"))?;
    if let Some(field) = prepass_identity_difference(&stored.identity, expected) {
        return Err(format!("{field} differs"));
    }
    let member = stored
        .member_prepass
        .prepass
        .map(|stored| {
            let section = stored
                .section
                .to_json()
                .map_err(|error| format!("prepass checkpoint refused: {error}"))?;
            Ok::<_, String>(crate::member_prepass::Prepass {
                facts: Arc::new(stored.facts),
                section,
            })
        })
        .transpose()?;
    let sync = stored
        .sync_prepass
        .prepass
        .map(|stored| crate::sync_prepass::SyncPrepass {
            facts: Arc::new(stored.facts),
            loop_owner_sites: stored.loop_owner_sites as usize,
            thread_sync_sites: stored.thread_sync_sites as usize,
            path_cuts: qcore_c_gateway::condvar_census::CutCounts {
                roots: stored.cut_roots as usize,
                entries: stored.cut_entries as usize,
                lifecycle_bodies: stored.cut_lifecycle_bodies as usize,
            },
        });
    Ok((member, sync, content))
}

fn prepass_identity_difference(
    recorded: &PrepassIdentitySection,
    now: &PrepassIdentitySection,
) -> Option<&'static str> {
    if recorded.route != now.route {
        Some("route")
    } else if recorded.analyzer != now.analyzer {
        Some("analyzer build")
    } else if recorded.mode != now.mode {
        Some("evidence mode")
    } else if recorded.checkout != now.checkout {
        Some("checkout")
    } else if recorded.source_revision != now.source_revision {
        Some("source revision")
    } else if recorded.worktree_state_sha256 != now.worktree_state_sha256 {
        Some("worktree state")
    } else if recorded.source_profile_sha256 != now.source_profile_sha256 {
        Some("source profile")
    } else if recorded.member_scope_sha256 != now.member_scope_sha256 {
        Some("member scope")
    } else if recorded.database_sha256 != now.database_sha256 {
        Some("compile database")
    } else if recorded.monkey_database_sha256 != now.monkey_database_sha256 {
        Some("monkey database")
    } else if recorded.monkey_linked != now.monkey_linked {
        Some("monkey linked mode")
    } else if recorded.prepass_entries_sha256 != now.prepass_entries_sha256 {
        Some("prepass entries")
    } else if recorded.scope_external_sha256 != now.scope_external_sha256 {
        Some("scope external evidence")
    } else if recorded.contracts != now.contracts {
        Some("contract set")
    } else if recorded.compiler != now.compiler {
        Some("compiler")
    } else if recorded.environment != now.environment {
        Some("environment")
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn prepass_identity(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    root: &Path,
    database_sha256: &str,
    monkey_database_sha256: Option<&str>,
    prepass_entries: &[CompileEntry],
    scope: &crate::member_prepass::Scope,
    scope_file_path: &Path,
    options: &CheckpointOptions,
) -> Result<PrepassIdentitySection, String> {
    let revision_template = exact_json(
        &serde_json::to_value(crate::contract_revision::template(
            audit.contracts(),
            audit.pins(),
        ))
        .map_err(|error| error.to_string())?,
    )?;
    let member_scope_sha256 = if scope_file_path.exists() {
        Some(sha256_hex(&fs::read(scope_file_path).map_err(|error| {
            format!("{}: {error}", scope_file_path.display())
        })?))
    } else {
        None
    };
    let worktree_state_sha256 = worktree_state_sha256(root, route, options)?;
    let prepass_entries_sha256 = prepass_entries_sha256(prepass_entries)?;
    let scope_external_sha256 =
        crate::member_prepass::scope_external_sha256(prepass_entries, scope)?;
    Ok(PrepassIdentitySection {
        route: "current".into(),
        analyzer: analyzer_identity()?,
        mode: if route.mode.is_contracts_only() {
            "contracts-only"
        } else {
            "configured"
        }
        .into(),
        checkout: audit.checkout().display().to_string(),
        source_revision: audit.revision().to_owned(),
        worktree_state_sha256,
        source_profile_sha256: audit.source_profile_sha256().to_owned(),
        member_scope_sha256,
        database_sha256: database_sha256.to_owned(),
        monkey_database_sha256: monkey_database_sha256.map(str::to_owned),
        monkey_linked: route.monkey_linked,
        prepass_entries_sha256,
        scope_external_sha256,
        contracts: contract_set_identity(route, audit, &revision_template)?,
        compiler: CompilerIdentity {
            program: audit.compiler().program().to_owned(),
            version: audit.compiler().version().to_owned(),
            target: audit.compiler().target().to_owned(),
        },
        environment: audit_environment(&["QCORE_MEMBER_PREPASS_SECTION"])?,
    })
}

fn prepass_entries_sha256(entries: &[CompileEntry]) -> Result<String, String> {
    let mut records = Vec::with_capacity(entries.len());
    for entry in entries {
        let path = if entry.file.is_absolute() {
            entry.file.clone()
        } else {
            entry.directory.join(&entry.file)
        };
        let file_digest = fs::read(&path).ok().map(|bytes| sha256_hex(&bytes));
        records.push(json!([
            entry.file.to_string_lossy(),
            entry.directory.to_string_lossy(),
            entry.command,
            file_digest,
        ]));
    }
    json_sha256(&Value::Array(records))
}

fn normalize_path_for_prefix(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    abs.canonicalize().unwrap_or(abs)
}

fn worktree_state_sha256(
    root: &Path,
    route: &CurrentRoute<'_>,
    options: &CheckpointOptions,
) -> Result<String, String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output()
        .map_err(|error| format!("git status in {}: {error}", root.display()))?;
    if !output.status.success() {
        return Err(format!(
            "git status in {} failed: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    // Untracked output directories/files written by the audit itself must not
    // spuriously invalidate pre-pass reuse when placed inside the checkout.
    let mut ignored_dirs = vec![normalize_path_for_prefix(&options.directory)];
    if let Some(dir) = route.binding_directory {
        ignored_dirs.push(normalize_path_for_prefix(dir));
    }
    let mut ignored_files = Vec::new();
    if let Some(report) = route.diagnostic_report {
        let base = normalize_path_for_prefix(report);
        for ext in [
            "contracts.json",
            "chunk-contracts.json",
            "source-effects.json",
        ] {
            ignored_files.push(base.with_extension(ext));
        }
        ignored_files.push(base);
    }
    if let Some(report) = route.monkey_source_report {
        ignored_files.push(normalize_path_for_prefix(report));
    }
    for env_var in [
        crate::projection::BOUNDS_SELECTION,
        "QCORE_MEMBER_PREPASS_SECTION",
    ] {
        if let Some(path) = std::env::var_os(env_var) {
            ignored_files.push(normalize_path_for_prefix(Path::new(&path)));
        }
    }

    let raw = &output.stdout;
    let mut parts = raw.split(|&byte| byte == 0);
    let mut records = Vec::new();
    while let Some(entry) = parts.next() {
        if entry.is_empty() {
            continue;
        }
        if entry.len() < 4 {
            return Err("unexpected git status --porcelain=v1 -z entry".into());
        }
        let status = String::from_utf8_lossy(&entry[..2]).into_owned();
        let rel = String::from_utf8_lossy(&entry[3..]).into_owned();
        // Renames/copies emit a second NUL-terminated path for the original name.
        let orig = if entry[0] == b'R' || entry[0] == b'C' || entry[1] == b'R' || entry[1] == b'C' {
            parts
                .next()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        } else {
            None
        };
        let full = root.join(&rel);
        if status == "??" {
            let norm = full.canonicalize().unwrap_or_else(|_| full.clone());
            if ignored_dirs.iter().any(|dir| norm.starts_with(dir)) || ignored_files.contains(&norm)
            {
                continue;
            }
        }
        let content_digest = match fs::symlink_metadata(&full) {
            Ok(meta) if meta.file_type().is_symlink() => fs::read_link(&full)
                .ok()
                .map(|target| format!("symlink:{}", target.to_string_lossy())),
            Ok(meta) if meta.is_file() => fs::read(&full).ok().map(|bytes| sha256_hex(&bytes)),
            Ok(meta) if meta.is_dir() => Some("dir".to_owned()),
            _ => None,
        };
        records.push(json!([status, rel, orig, content_digest]));
    }
    json_sha256(&Value::Array(records))
}

/// Run units independently, then compose into staged outputs
/// ([`Staged::publish`] moves them into place).
pub(crate) fn run(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    plan: RoutePlan<'_>,
    options: &CheckpointOptions,
    prepass_record: Option<&PrepassRecord>,
) -> Result<PhaseOutcome, String> {
    validate_environment()?;
    let groups = split_units(
        audit,
        split_groups(plan.headers, plan.unresolved, plan.tasks)?,
    )?;
    fs::create_dir_all(&options.directory)
        .map_err(|error| format!("{}: {error}", options.directory.display()))?;
    let revision_template = exact_json(
        &serde_json::to_value(crate::contract_revision::template(
            audit.contracts(),
            audit.pins(),
        ))
        .map_err(|error| error.to_string())?,
    )?;
    // Card MEMBER-PREPASS-OTHER-ROUTES: the run's member facts, digested once
    // for every unit's identity.
    let member_facts_sha256 = audit
        .member_prepass()
        .map(|prepass| crate::member_prepass::facts_sha256(&prepass.facts))
        .transpose()?;
    let run_identity = run_identity(
        route,
        audit,
        &revision_template,
        member_facts_sha256.clone(),
    )?;
    let global = global_section(
        route,
        audit,
        plan.preamble,
        revision_template,
        member_facts_sha256,
    )?;
    let planned = planned_groups(audit, &groups)?;
    warn_stale(&options.directory, &groups);
    let mut paths = Vec::with_capacity(groups.len());
    let mut records = Vec::with_capacity(groups.len());
    let dispatch = task_dispatch(
        &groups
            .iter()
            .flat_map(|group| group.tasks.iter().cloned())
            .collect::<Vec<_>>(),
    );
    run_ordered(
        groups.into_iter().enumerate().collect(),
        route.jobs,
        Some(dispatch),
        |(index, group)| {
            let path = options.directory.join(format!("{}.qo", group.label));
            let plan_section = PlanSection {
                group: index as u64,
                groups: planned.clone(),
            };
            let started = Instant::now();
            let sampler = RssSampler::start();
            let decision = if options.resume {
                reuse_decision(&path, &run_identity, &group, audit, 1)
            } else {
                Err("resume not requested".to_owned())
            };
            let (decision, reason, content) = match decision {
                Ok(()) => (
                    "reused",
                    "identity equal".to_owned(),
                    reuse(&path, &plan_section, &global)?,
                ),
                Err(reason) => {
                    let mut checkpoint = compute_group(
                        route,
                        audit,
                        group,
                        &run_identity,
                        plan_section,
                        &global,
                        started,
                    )?;
                    let content = checkpoint.content_sha256()?;
                    let peak = sampler.finish();
                    checkpoint.provenance.sampled_peak_rss_kib = peak;
                    checkpoint.provenance.process_peak_rss_kib = status_kib("VmHWM:");
                    checkpoint.provenance.wall_time_ms = started.elapsed().as_millis() as u64;
                    write_atomically(&path, &checkpoint.to_bytes()?)?;
                    eprintln!("checkpoint ready: {}", path.display());
                    let result = checkpoint.result;
                    return Ok::<_, String>((
                        path,
                        result,
                        json!({
                            "group": checkpoint.identity.group.label, "decision": "recomputed",
                            "reason": reason, "wall_time_ms": checkpoint.provenance.wall_time_ms,
                            "sampled_peak_rss_kib": peak, "content_sha256": content,
                        }),
                    ));
                }
            };
            let mut reader = CheckpointReader::open(&path)?;
            let result = reader.section::<ResultSection>("result")?;
            eprintln!("checkpoint ready: {}", path.display());
            let peak = sampler.finish();
            Ok((
                path,
                result,
                json!({
                    "group": group.label, "decision": decision, "reason": reason,
                    "wall_time_ms": started.elapsed().as_millis() as u64,
                    "sampled_peak_rss_kib": peak, "content_sha256": content,
                }),
            ))
        },
        |outcome: Result<(PathBuf, ResultSection, Value), String>| {
            let (path, result, record) = outcome?;
            if !result.header.is_empty() {
                println!("{}", result.header);
            }
            for output in &result.outputs {
                print!("{output}");
            }
            eprintln!(
                "checkpoint {}: {} ({})",
                record["group"].as_str().unwrap_or_default(),
                record["decision"].as_str().unwrap_or_default(),
                record["reason"].as_str().unwrap_or_default()
            );
            paths.push(path);
            records.push(record);
            Ok::<(), String>(())
        },
    )?;
    if crate::checkout_head(audit.checkout())? != audit.revision() {
        return Err("checkout HEAD changed during audit; rerun with stable inputs".into());
    }
    eprintln!("checkpoint linking {} file(s)", paths.len());
    // Card FQ-40 (`CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`): every output is
    // composed beside its published path and moved into place only when the
    // route accepts this phase as its last, so a failing later phase leaves
    // no earlier phase's report behind.
    let bounds = std::env::var_os(crate::projection::BOUNDS_SELECTION).map(PathBuf::from);
    let run_record = options.directory.join(RUN_RECORD);
    let mut staging = Staging::default();
    let report = staging.file(route.diagnostic_report)?;
    let monkey_source_report = staging.file(route.monkey_source_report)?;
    let binding_directory = staging.directory(route.binding_directory)?;
    let bounds = staging.file(bounds.as_deref())?;
    let run_record = staging
        .file(Some(&run_record))?
        .ok_or("the run record has a path")?;
    let summary = crate::compose::compose_to(
        &paths,
        &crate::compose::ComposeOutputs {
            report: report.as_deref(),
            monkey_source_report: monkey_source_report.as_deref(),
            binding_directory: binding_directory.as_deref(),
        },
        bounds.as_deref(),
        crate::compose::Console::TotalsOnly,
    )?;
    let record = json!({
        "schema_version": 1,
        "scope": "provenance of one checkpointed run: which groups were reused or recomputed and why, with measured wall time and sampled peak memory; not an input to any verdict",
        "jobs": route.jobs,
        "verdict": summary.verdict,
        "process_peak_rss_kib": status_kib("VmHWM:"),
        "prepass": prepass_record.map(|record| json!({
            "decision": record.decision,
            "reason": record.reason,
            "member_wall_time_ms": record.member_wall_time_ms,
            "sync_wall_time_ms": record.sync_wall_time_ms,
            "content_sha256": record.content_sha256,
        })),
        "groups": records,
    });
    let mut bytes = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    fs::write(&run_record, bytes).map_err(|error| format!("{}: {error}", run_record.display()))?;
    // Card W45-REFUTED-CONTRACT-WITHDRAWAL & FL-02: the composed rows'
    // refutations (custody and bounds), from which the route decides whether a
    // second phase is due.
    Ok(PhaseOutcome {
        failed: summary.gateway_failures != 0,
        refutations: summary.refutations,
        bounds_refutations: summary.bounds_refutations,
        staged: staging.finish(),
    })
}

/// Card W45-REFUTED-CONTRACT-WITHDRAWAL & FL-02, publication by card FQ-40
/// (`CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`): phase one under the empty
/// tables; when it refutes nothing it is the run and is published, otherwise
/// its staged outputs are discarded unpublished and phase two runs under its
/// tables and is published. `phase(None)` runs phase one and
/// `phase(Some(..))` phase two under the tables given. A phase that errs
/// publishes nothing, and phase one's outputs are never published when a
/// second phase is due, so an error leaves no report at any published path.
/// `Ok(true)` when the published phase hit a gateway failure.
pub(crate) fn two_phases(
    mut phase: impl FnMut(
        Option<(
            &qcore_schemas::contract_refutation::RefutationTable,
            &BTreeSet<String>,
        )>,
    ) -> Result<PhaseOutcome, String>,
) -> Result<bool, String> {
    let first = phase(None)?;
    if first.refutations.is_empty() && first.bounds_refutations.is_empty() {
        first.staged.publish()?;
        return Ok(first.failed);
    }
    let PhaseOutcome {
        refutations,
        bounds_refutations,
        staged,
        ..
    } = first;
    // Phase one's composition is not the run: removed, never published.
    drop(staged);
    let second = phase(Some((&refutations, &bounds_refutations)))?;
    // Card FQ-47 (rule 10g), composed with FQ-40 by integration FQ11: phase
    // two's rows may refute no declaration outside the table it applied;
    // otherwise the run is refused and its staging dropped unpublished.
    crate::refuted_contracts::settled(&refutations, &second.refutations)?;
    // Card BOUNDS-REFUTED-TABLE-FIXPOINT-UNCHECKED (rule 14h): phase two's
    // rows may refute no bounds declaration outside the bounds table it
    // applied; otherwise the run is refused and its staging dropped
    // unpublished.
    crate::refuted_contracts::bounds_settled(&bounds_refutations, &second.bounds_refutations)?;
    second.staged.publish()?;
    Ok(second.failed)
}

/// The suffix of a staging directory beside a published output.
const STAGING_SUFFIX: &str = "checkpoint-staging";

/// Card FQ-40: builds a phase's staged outputs. Each published output `P`
/// (a file, or a directory the composer writes into) is given a fresh
/// staging directory `.<name>.checkpoint-staging` beside it, on the same file
/// system, so publication is a rename. A file output is staged as
/// `<staging>/<name>`, so its sidecars (`with_extension`) land in the same
/// staging directory and move beside `P`.
#[derive(Default)]
pub(crate) struct Staging {
    moves: Vec<Move>,
}

/// One staging directory and where its entries are published.
struct Move {
    staging: PathBuf,
    target: PathBuf,
    /// The entry moved last, so it appears only after its sidecars.
    primary: Option<std::ffi::OsString>,
}

impl Staging {
    /// Stage the file output `path`; `None` stays `None`.
    pub(crate) fn file(&mut self, path: Option<&Path>) -> Result<Option<PathBuf>, String> {
        let Some(path) = path else { return Ok(None) };
        let (name, parent) = name_and_parent(path)?;
        let staging = self.fresh(&parent, &name)?;
        let staged = staging.join(&name);
        self.moves.push(Move {
            staging,
            target: parent,
            primary: Some(name),
        });
        Ok(Some(staged))
    }

    /// Stage the directory output `path`; `None` stays `None`.
    pub(crate) fn directory(&mut self, path: Option<&Path>) -> Result<Option<PathBuf>, String> {
        let Some(path) = path else { return Ok(None) };
        let (name, parent) = name_and_parent(path)?;
        let staging = self.fresh(&parent, &name)?;
        self.moves.push(Move {
            staging: staging.clone(),
            target: path.to_path_buf(),
            primary: None,
        });
        Ok(Some(staging))
    }

    /// A new, empty staging directory for `name` in `parent`; one left by an
    /// interrupted run is removed first.
    fn fresh(&self, parent: &Path, name: &std::ffi::OsStr) -> Result<PathBuf, String> {
        let mut staged_name = std::ffi::OsString::from(".");
        staged_name.push(name);
        staged_name.push(".");
        staged_name.push(STAGING_SUFFIX);
        let staging = parent.join(staged_name);
        if self
            .moves
            .iter()
            .any(|existing| existing.staging == staging)
        {
            return Err(format!(
                "{}: two outputs of one run share a staging directory",
                staging.display()
            ));
        }
        remove_staging(&staging)?;
        fs::create_dir_all(&staging).map_err(|error| format!("{}: {error}", staging.display()))?;
        Ok(staging)
    }

    /// The staged outputs, removed unless published.
    pub(crate) fn finish(mut self) -> Staged {
        Staged {
            moves: std::mem::take(&mut self.moves),
            published: false,
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        for entry in &self.moves {
            let _ = fs::remove_dir_all(&entry.staging);
        }
    }
}

/// A phase's composed outputs, held in their staging directories. Dropped
/// unpublished, they are removed and nothing reaches a published path.
pub(crate) struct Staged {
    moves: Vec<Move>,
    published: bool,
}

impl Staged {
    /// Move every staged output into place, then remove the staging
    /// directories. Outputs move in the reverse of their staging order (the
    /// route stages the report first, so it moves last) and each output's
    /// sidecars before the output itself.
    pub(crate) fn publish(mut self) -> Result<(), String> {
        for entry in self.moves.iter().rev() {
            fs::create_dir_all(&entry.target)
                .map_err(|error| format!("{}: {error}", entry.target.display()))?;
            let mut names = fs::read_dir(&entry.staging)
                .and_then(|entries| {
                    entries
                        .map(|entry| entry.map(|entry| entry.file_name()))
                        .collect::<Result<Vec<_>, _>>()
                })
                .map_err(|error| format!("{}: {error}", entry.staging.display()))?;
            names.sort();
            if let Some(primary) = &entry.primary {
                names.sort_by_key(|name| name == primary);
            }
            for name in names {
                let from = entry.staging.join(&name);
                let to = entry.target.join(&name);
                fs::rename(&from, &to)
                    .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))?;
            }
        }
        self.published = true;
        for entry in &self.moves {
            let _ = fs::remove_dir(&entry.staging);
        }
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.published {
            for entry in &self.moves {
                let _ = fs::remove_dir_all(&entry.staging);
            }
        }
    }
}

/// `path`'s final component and its directory (`.` for a bare name).
fn name_and_parent(path: &Path) -> Result<(std::ffi::OsString, PathBuf), String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{}: an output path names no file", path.display()))?
        .to_owned();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    Ok((name, parent))
}

/// Remove a staging directory left by an interrupted run, if any.
fn remove_staging(staging: &Path) -> Result<(), String> {
    match fs::symlink_metadata(staging) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(staging),
        Ok(_) => fs::remove_file(staging),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
    .map_err(|error| format!("{}: {error}", staging.display()))
}

/// Split route tasks into library groups; every label must be a plain,
/// distinct file name.
fn split_groups<'a>(
    headers: Vec<String>,
    unresolved: Vec<Option<&'a str>>,
    tasks: Vec<ConfiguredTask<'a>>,
) -> Result<Vec<Group<'a>>, String> {
    let mut groups = headers
        .into_iter()
        .zip(unresolved)
        .map(|(header, unresolved)| Group {
            label: String::new(),
            header,
            unresolved: unresolved.map(str::to_owned),
            tasks: Vec::new(),
        })
        .collect::<Vec<_>>();
    for task in tasks {
        let group = groups
            .get_mut(task.group)
            .ok_or("a task names a group the plan does not have")?;
        group.label = task.library.to_owned();
        group.tasks.push(task);
    }
    let mut seen = BTreeSet::new();
    for group in &groups {
        let label = &group.label;
        if group.tasks.is_empty() {
            return Err(format!(
                "group `{}` selects no unit; a checkpoint holds one or more units",
                group.header
            ));
        }
        let plain = !label.is_empty()
            && !label.starts_with('.')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
        if !plain {
            return Err(format!(
                "group label `{label}` is not a plain file name ([A-Za-z0-9._-], not starting with `.`); it names its checkpoint"
            ));
        }
        if !seen.insert(label.clone()) {
            return Err(format!("two groups are labelled `{label}`"));
        }
    }
    Ok(groups)
}

/// Turn each planned compile configuration into one independently durable file.
/// The full unit key distinguishes multiple compile records of one C source.
fn split_units<'a>(audit: &CurrentAudit, groups: Vec<Group<'a>>) -> Result<Vec<Group<'a>>, String> {
    let mut units = Vec::new();
    for group in groups {
        for (index, task) in group.tasks.into_iter().enumerate() {
            let key = unit_key(audit, &task)?;
            let digest =
                json_sha256(&serde_json::to_value(&key).map_err(|error| error.to_string())?)?;
            units.push(Group {
                label: format!("{}-{digest}", group.label),
                header: if index == 0 {
                    group.header.clone()
                } else {
                    String::new()
                },
                unresolved: group.unresolved.clone(),
                tasks: vec![task],
            });
        }
    }
    Ok(units)
}

/// Each checkpoint unit, keyed; duplicates are refused because the composed
/// report could not be a partition of the run.
fn planned_groups(audit: &CurrentAudit, groups: &[Group<'_>]) -> Result<Vec<PlannedGroup>, String> {
    let mut owner = BTreeMap::<UnitKey, &str>::new();
    let mut planned = Vec::new();
    for group in groups {
        let mut units = Vec::new();
        for task in &group.tasks {
            let key = unit_key(audit, task)?;
            if let Some(other) = owner.insert(key.clone(), &group.label) {
                return Err(format!(
                    "unit {} is selected by groups `{other}` and `{}`; checkpointed composition needs disjoint groups",
                    key.expected_source, group.label
                ));
            }
            units.push(key);
        }
        planned.push(PlannedGroup {
            label: group.label.clone(),
            header: group.header.clone(),
            units,
        });
    }
    Ok(planned)
}

fn unit_key(audit: &CurrentAudit, task: &ConfiguredTask<'_>) -> Result<UnitKey, String> {
    let (expected_source, record) = match (&task.expected_source, task.input) {
        (_, TaskInput::Absent(file)) => (
            audit.checkout().join(file).display().to_string(),
            json!(["absent", file]),
        ),
        (_, TaskInput::NotLinked(file, reason)) => (
            audit.checkout().join(file).display().to_string(),
            json!(["not-linked", file, reason]),
        ),
        (Ok(expected), TaskInput::Configured(entry)) => (
            expected.display().to_string(),
            json!(["configured", entry.file, entry.directory, entry.command]),
        ),
        (Err(error), TaskInput::Configured(entry)) => (
            String::new(),
            json!([
                "unplaced",
                error,
                entry.file,
                entry.directory,
                entry.command
            ]),
        ),
    };
    Ok(UnitKey {
        expected_source,
        record_sha256: json_sha256(&record)?,
    })
}

fn warn_stale(directory: &Path, groups: &[Group<'_>]) {
    let labels = groups
        .iter()
        .map(|group| format!("{}.qo", group.label))
        .collect::<BTreeSet<_>>();
    if let Ok(entries) = fs::read_dir(directory) {
        let mut stale = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".qo") && !labels.contains(name))
            .collect::<Vec<_>>();
        stale.sort();
        for name in stale {
            eprintln!(
                "checkpoint {name}: not in this run's plan; left untouched (composing it with this run's checkpoints refuses)"
            );
        }
    }
}

fn analyzer_identity() -> Result<AnalyzerIdentity, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let binary = fs::read(&executable).map_err(|error| {
        format!(
            "could not read the analyzer {}: {error}",
            executable.display()
        )
    })?;
    Ok(AnalyzerIdentity {
        package: env!("CARGO_PKG_NAME").into(),
        version: env!("CARGO_PKG_VERSION").into(),
        build_profile: if cfg!(debug_assertions) {
            "dev"
        } else {
            "release"
        }
        .into(),
        build_commit: option_env!("QCORE_AUDIT_BUILD_COMMIT").map(str::to_owned),
        binary_sha256: sha256_hex(&binary),
    })
}

fn audit_environment(extra_exclude: &[&str]) -> Result<Vec<EnvironmentValue>, String> {
    let mut environment = Vec::new();
    for (name, value) in std::env::vars_os() {
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("QCORE_")
            || name == crate::parallel::JOBS_VARIABLE
            || name == crate::projection::BOUNDS_SELECTION
            || extra_exclude.contains(&name)
        {
            continue;
        }
        let value = value.into_string().map_err(|_| {
            format!("environment variable {name} is not UTF-8; checkpoints need it exactly")
        })?;
        environment.push(EnvironmentValue {
            name: name.to_owned(),
            value,
        });
    }
    environment.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(environment)
}

fn contract_set_identity(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    revision_template: &str,
) -> Result<ContractSetIdentity, String> {
    let dependency = |name: &str| {
        audit
            .dependencies()
            .get(name)
            .cloned()
            .ok_or_else(|| format!("the audit has no `{name}` dependency digest"))
    };
    Ok(ContractSetIdentity {
        manifest_sha256: dependency("resource_contract_manifest")?,
        sources_sha256: dependency("resource_contract_sources")?,
        provider_selection_sha256: route
            .contracts
            .provider_record()
            .map(json_sha256)
            .transpose()?,
        evidence_sha256: audit.report_evidence().map(json_sha256).transpose()?,
        locks: lock_digests(audit),
        pin_evaluation_sha256: sha256_hex(revision_template.as_bytes()),
        plugin_checks_sha256: audit
            .assumptions()
            .get("plugin_checks")
            .map(json_sha256)
            .transpose()?,
        refuted_table_sha256: qcore_schemas::contract_refutation::table_digest(
            audit.refuted_table(),
        ),
    })
}

/// The analyzer build, configuration, contract set and environment shared
/// by every unit.
fn run_identity(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    revision_template: &str,
    member_facts_sha256: Option<String>,
) -> Result<RunIdentity, String> {
    let environment = audit_environment(&[])?;
    let (bounds_environment_sha256, bounds_refuted_table_sha256) =
        if std::env::var_os(crate::projection::BOUNDS_SELECTION).is_some() {
            let env = crate::bounds_selection::environment();
            let env_digest = json_sha256(&json!({
                "environment": env.digest(),
                "record": crate::bounds_selection::installed_record(),
            }))?;
            let refuted_digest = json_sha256(&json!(env.refuted.iter().collect::<Vec<_>>()))?;
            (Some(env_digest), Some(refuted_digest))
        } else {
            (None, None)
        };
    Ok(RunIdentity {
        route: "current".into(),
        analyzer: analyzer_identity()?,
        mode: if route.mode.is_contracts_only() {
            "contracts-only"
        } else {
            "configured"
        }
        .into(),
        checkout: audit.checkout().display().to_string(),
        source_revision: audit.revision().to_owned(),
        source_profile_sha256: audit.source_profile_sha256().to_owned(),
        contracts: contract_set_identity(route, audit, revision_template)?,
        compiler: CompilerIdentity {
            program: audit.compiler().program().to_owned(),
            version: audit.compiler().version().to_owned(),
            target: audit.compiler().target().to_owned(),
        },
        environment,
        member_facts_sha256,
        bounds_environment_sha256,
        bounds_refuted_table_sha256,
    })
}

/// Every contract lock the pin evaluation read, with its digest.
fn lock_digests(audit: &CurrentAudit) -> Vec<LockDigest> {
    audit
        .pins()
        .lock_digests()
        .into_iter()
        .map(|(path, sha256)| LockDigest { path, sha256 })
        .collect()
}

fn global_section(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    preamble: Vec<String>,
    revision_template_json: String,
    member_facts_sha256: Option<String>,
) -> Result<GlobalSection, String> {
    let markers = crate::pending_review::markers(audit.contracts());
    // Card MEMBER-PREPASS-OTHER-ROUTES: what the run's fold reads beyond the
    // units' own facts, so the composer folds as the run does.
    let environment = crate::callback_member_fold::FoldEnvironment::of(audit.contracts());
    let member_fold = (!environment.is_empty())
        .then(|| {
            let run = audit.member_prepass().map(|prepass| {
                json!({
                    "facts_sha256": member_facts_sha256,
                    "closures": crate::callback_member_fold::closures_value(
                        &environment.run_closures(&prepass.facts),
                    ),
                    "section": prepass.section,
                })
            });
            BinaryValue::from_json(&json!({
                "environment": environment,
                "run": run,
            }))
        })
        .transpose()?;
    // Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`, schema 6): when bounds are
    // selected, carry the installed selection record and declaration metadata
    // so standalone composition reproduces `ROWS.contracts.json` and
    // `body_evidence` byte for byte.
    let bounds_selection = if std::env::var_os(crate::projection::BOUNDS_SELECTION).is_some() {
        let env = crate::bounds_selection::environment();
        let specs = crate::bounds_evidence::specs_of(&env);
        Some(BinaryValue::from_json(&json!({
            "record": crate::bounds_selection::installed_record(),
            "declarations": specs,
        }))?)
    } else {
        None
    };
    // Card CHECKPOINT-COMPOSITION-OMITS-PRODUCTS (schema 8): carry the run's
    // component provenance and S3 lifetime-protocol evidence so composed runs
    // write `.components.json` and `callback_members.lifetime_protocols`
    // byte-identically to a fresh run.
    let component_provenance = BinaryValue::from_json(
        &serde_json::to_value(crate::report_components::provenance(BTreeMap::from([(
            crate::report_components::RESOURCE_CONTRACTS_BUNDLE.to_owned(),
            crate::report_components::contracts_digest(audit.contracts())?,
        )])))
        .map_err(|error| error.to_string())?,
    )?;
    let lifetime_fold = crate::loop_lifetime_fold::is_active(audit.contracts())
        .then(|| {
            let evidence = audit.member_prepass().map(|prepass| {
                qcore_c_gateway::loop_lifetime_summary::run_evidence(
                    &prepass.facts,
                    audit.contracts(),
                )
            });
            BinaryValue::from_json(&json!({ "evidence": evidence }))
        })
        .transpose()?;
    Ok(GlobalSection {
        console_preamble: preamble,
        source_revision: audit.revision().to_owned(),
        revision_key: REVISION_KEY.into(),
        report_evidence: audit
            .report_evidence()
            .map(BinaryValue::from_json)
            .transpose()?,
        assumptions: BinaryValue::from_json(audit.assumptions())?,
        pending_declarations: markers.declarations as u64,
        pending_markers: markers
            .markers
            .into_iter()
            .map(|marker| PendingMarkerRecord {
                function: marker.function,
                scope: marker.scope,
                clause: marker.clause,
                reason: marker.reason,
                owner: marker.owner,
                category: marker.category,
                module: marker.module,
                module_sha256: marker.module_sha256,
            })
            .collect(),
        revision_template: BinaryValue::from_json(
            &serde_json::from_str(&revision_template_json).map_err(|error| error.to_string())?,
        )?,
        historical_reference_revision: route.historical_reference_revision.to_owned(),
        member_fold,
        bounds_selection,
        component_provenance,
        lifetime_fold,
    })
}

/// `Ok` when the checkpoint at `path` may be reused; otherwise the reason it
/// may not.
fn reuse_decision(
    path: &Path,
    run: &RunIdentity,
    group: &Group<'_>,
    audit: &CurrentAudit,
    jobs: usize,
) -> Result<(), String> {
    if !path.exists() {
        return Err("no checkpoint".into());
    }
    let mut reader =
        CheckpointReader::open(path).map_err(|error| format!("checkpoint refused: {error}"))?;
    reader
        .verify()
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    let stored = reader
        .section::<IdentitySection>("identity")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    drop(reader);
    if let Some(field) = run_difference(&stored.run, run) {
        return Err(format!("{field} differs"));
    }
    if stored.group.label != group.label {
        return Err("group label differs".into());
    }
    if stored.group.unresolved.as_deref() != group.unresolved.as_deref() {
        return Err("group-wide refusal differs".into());
    }
    if stored.group.units.len() != group.tasks.len() {
        return Err(format!(
            "unit count differs ({} recorded, {} now)",
            stored.group.units.len(),
            group.tasks.len()
        ));
    }
    let mut current = Vec::with_capacity(group.tasks.len());
    let tasks = group.tasks.iter().collect::<Vec<_>>();
    run_ordered(
        tasks,
        jobs,
        None,
        |task| fingerprint_task(audit, task),
        |fingerprint| {
            current.push(fingerprint);
            Ok::<(), String>(())
        },
    )?;
    for (index, (recorded, now)) in stored.group.units.iter().zip(current).enumerate() {
        let now = now.map_err(|error| format!("unit {index}: {error}"))?;
        if *recorded != now {
            let what = if recorded.file != now.file {
                "unit file"
            } else if recorded.configuration_sha256 != now.configuration_sha256 {
                "compile configuration"
            } else {
                "preparation"
            };
            return Err(format!("unit {index} ({}): {what} differs", now.file));
        }
    }
    Ok(())
}

/// The first run-identity field that differs, named for the report.
fn run_difference(recorded: &RunIdentity, now: &RunIdentity) -> Option<&'static str> {
    if recorded.route != now.route {
        Some("route")
    } else if recorded.analyzer != now.analyzer {
        Some("analyzer build")
    } else if recorded.mode != now.mode {
        Some("evidence mode")
    } else if recorded.checkout != now.checkout {
        Some("checkout")
    } else if recorded.source_revision != now.source_revision {
        Some("source revision")
    } else if recorded.source_profile_sha256 != now.source_profile_sha256 {
        Some("source profile")
    } else if recorded.contracts != now.contracts {
        Some("contract set")
    } else if recorded.compiler != now.compiler {
        Some("compiler")
    } else if recorded.environment != now.environment {
        Some("environment")
    } else if recorded.member_facts_sha256 != now.member_facts_sha256 {
        Some("member facts")
    } else if recorded.bounds_environment_sha256.is_some()
        != now.bounds_environment_sha256.is_some()
    {
        Some("bounds selection")
    } else if recorded.bounds_refuted_table_sha256 != now.bounds_refuted_table_sha256 {
        Some("bounds refutation table")
    } else if recorded.bounds_environment_sha256 != now.bounds_environment_sha256 {
        Some("bounds environment")
    } else {
        None
    }
}

/// A unit's fingerprint without its analysis: the compile configuration and
/// preparation facts [`CurrentAudit::evaluate_entry`] and
/// [`CurrentAudit::evaluate_absent`] record, computed the same way.
fn fingerprint_task(
    audit: &CurrentAudit,
    task: &ConfiguredTask<'_>,
) -> Result<UnitFingerprint, String> {
    let checkout = audit.checkout();
    let revision = audit.revision();
    let unrecorded = match task.input {
        TaskInput::Absent(relative) => Some((relative, None)),
        TaskInput::NotLinked(relative, reason) => Some((relative, Some(reason))),
        TaskInput::Configured(_) => None,
    };
    match (&task.expected_source, task.input) {
        (_, TaskInput::Absent(_) | TaskInput::NotLinked(..)) => {
            let (relative, not_linked) = unrecorded.ok_or("unrecorded task")?;
            let path = checkout.join(relative);
            let bytes = fs::read(&path);
            let (refusal, _) =
                CurrentAudit::unrecorded_refusal(checkout, revision, relative, not_linked, &bytes);
            let mut configuration = json!({
                "source_revision": revision, "file": Value::Null, "expected_source": path,
                "directory": Value::Null, "command": Value::Null, "compile_record": Value::Null,
                "raw_source_sha256": bytes.as_ref().ok().map(|bytes| sha256_hex(bytes)),
                "compiler": audit.compiler(), "dependencies": audit.dependencies(),
                "unresolved": refusal.reason(),
            });
            configuration["inventory_sha256"] = json!(json_sha256(&configuration)?);
            Ok(UnitFingerprint {
                file: (*relative).to_owned(),
                configuration_sha256: json_sha256(&configuration)?,
                preparation: PreparationFacts::NotPrepared,
            })
        }
        (Err(error), TaskInput::Configured(_)) => Err(error.clone()),
        (Ok(expected_source), TaskInput::Configured(entry)) => {
            let expected_source = expected_source
                .canonicalize()
                .map_err(|error| error.to_string())?;
            let relative = expected_source
                .strip_prefix(checkout)
                .map_err(|_| "source outside current checkout")?;
            let file = crate::repository_path(relative);
            let bytes =
                fs::read(&entry.file).map_err(|error| UnitRefusal::environment(error.to_string()));
            let mut configuration = json!({
                "source_revision": revision, "file": entry.file, "expected_source": expected_source,
                "directory": entry.directory, "command": entry.command,
                "raw_source_sha256": bytes.as_ref().ok().map(|bytes| sha256_hex(bytes)),
                "compiler": audit.compiler(), "dependencies": audit.dependencies(),
            });
            let source = bytes
                .as_ref()
                .ok()
                .and_then(|bytes| std::str::from_utf8(bytes).ok());
            let prepared = (|| -> Result<C11TranslationUnit<'_>, UnitRefusal> {
                let bytes = bytes.as_ref().map_err(Clone::clone)?;
                crate::verify_pinned_bytes(checkout, revision, &expected_source, bytes)?;
                let source =
                    source.ok_or_else(|| UnitRefusal::classified("source is not UTF-8"))?;
                if let Some(reason) = task.unresolved {
                    return Err(UnitRefusal::classified(reason));
                }
                let options = compiler_options(entry)?;
                Ok(C11TranslationUnit {
                    source,
                    include_paths: options.include_paths,
                    definitions: options.definitions,
                    preprocessor_options: options.preprocessor_options,
                    dialect: options.dialect,
                    function_scope: LegacyFunctionScope::MainSourceDefinitions,
                    input: options.input,
                })
            })();
            let preparation = match prepared {
                Ok(unit) => {
                    let prepared = prepare_translation_unit(&unit);
                    let preparation_error = prepared.validation_error().map(ToString::to_string);
                    let identity = compile_task_identity(
                        entry,
                        &unit,
                        match prepared.preprocessed_source() {
                            Ok(source) => EffectiveInput::Accepted(source),
                            Err(_) => EffectiveInput::Rejected(
                                preparation_error
                                    .as_deref()
                                    .expect("rejected preparation has an error"),
                            ),
                        },
                        audit.compiler(),
                        audit.dependencies().clone(),
                    )?;
                    configuration["compile_task_identity"] =
                        serde_json::to_value(&identity).map_err(|error| error.to_string())?;
                    PreparationFacts::of(&prepared)
                }
                Err(refusal) => {
                    configuration["unresolved"] = json!(refusal.reason());
                    PreparationFacts::NotPrepared
                }
            };
            configuration["inventory_sha256"] = json!(json_sha256(&configuration)?);
            Ok(UnitFingerprint {
                file,
                configuration_sha256: json_sha256(&configuration)?,
                preparation,
            })
        }
    }
}

/// Reuse the checkpoint at `path`. If the plan, global inputs or header
/// position changed, re-seal those sections with the current values while
/// retaining the analysis steps and provenance. Returns the content digest.
fn reuse(path: &Path, plan: &PlanSection, global: &GlobalSection) -> Result<String, String> {
    let mut reader = CheckpointReader::open(path)?;
    let stored_plan = reader.section::<PlanSection>("plan")?;
    let stored_global = reader.section::<GlobalSection>("global")?;
    let mut result = reader.section::<ResultSection>("result")?;
    let position = usize::try_from(plan.group).map_err(|_| "plan position overflows usize")?;
    let header = &plan
        .groups
        .get(position)
        .ok_or("plan position is outside the plan")?
        .header;
    let header_changed = result.header != *header;
    if stored_plan == *plan && stored_global == *global && !header_changed {
        return reader.content_sha256();
    }
    result.header.clone_from(header);
    let mut sections = Vec::new();
    for name in crate::checkpoint::SECTIONS {
        let bytes = match name {
            "plan" => postcard::to_stdvec(plan).map_err(|error| error.to_string())?,
            "global" => postcard::to_stdvec(global).map_err(|error| error.to_string())?,
            "result" if header_changed => {
                postcard::to_stdvec(&result).map_err(|error| error.to_string())?
            }
            other => reader.raw(other)?,
        };
        sections.push((name, bytes));
    }
    drop(reader);
    let bytes = crate::checkpoint::assemble(sections)?;
    write_atomically(path, &bytes)?;
    CheckpointReader::open(path)?.content_sha256()
}

/// Analyse one unit and build its complete checkpoint; publication is ordered later.
fn compute_group(
    route: &CurrentRoute<'_>,
    audit: &CurrentAudit,
    group: Group<'_>,
    run: &RunIdentity,
    plan: PlanSection,
    global: &GlobalSection,
    started: Instant,
) -> Result<Checkpoint, String> {
    let Group {
        label,
        header,
        unresolved,
        tasks,
    } = group;
    let mut builder = GroupBuilder::default();
    let dispatch = task_dispatch(&tasks);
    run_ordered(
        tasks,
        route.jobs,
        Some(dispatch),
        |task| evaluate_task(audit, &task),
        |outcome| {
            let products = outcome.result?;
            builder.absorb(outcome.output, products)
        },
    )?;
    let GroupBuilder {
        units,
        preparation,
        lowering,
        verdicts,
        certificates,
        held,
        held_retentions,
        facts,
        callback_members,
        bounds_rows,
        bounds_evidence,
        unit_verdicts,
        diagnostic_counts,
        counts,
        sources,
        outputs,
    } = builder;
    let contracts = audit.contracts();
    let markers = crate::pending_review::markers(contracts);
    let AuditCounts {
        units: unit_count,
        data_only_units,
        source_functions,
        projected_functions,
        safe_units,
        pending_units,
        unsafe_units,
        unknown_units,
        gateway_failures,
        absent_from_raw_scan_definitions,
        unanalyzable_definitions,
        enumeration_refused_units,
        withheld_safe_units,
        prepared_units,
        preparation_clang_invocations,
        plain_preprocessing_elapsed_us,
        syntax_validation_elapsed_us,
        line_marked_preprocessing_elapsed_us,
    } = counts;
    let count = |value: usize| value as u64;
    Ok(Checkpoint {
        identity: IdentitySection {
            run: run.clone(),
            group: GroupIdentity {
                label: label.clone(),
                unresolved,
                units,
            },
        },
        plan,
        global: global.clone(),
        preparation: RowStepSection { units: preparation },
        lowering: RowStepSection { units: lowering },
        verdicts: RowStepSection { units: verdicts },
        certificates: CertificatesSection {
            units: certificates,
        },
        contracts: ContractsSection {
            manifest_sha256: run.contracts.manifest_sha256.clone(),
            sources_sha256: run.contracts.sources_sha256.clone(),
            modules: contracts
                .source_assumptions()
                .iter()
                .map(|(module, text)| ModuleDigest {
                    module: module.clone(),
                    sha256: sha256_hex(text.as_bytes()),
                })
                .collect(),
            provider_selection: route
                .contracts
                .provider_record()
                .map(BinaryValue::from_json)
                .transpose()?,
            evidence_mode: run.mode.clone(),
            locks: run.contracts.locks.clone(),
            pending_declarations: markers.declarations as u64,
            pending_markers: markers.markers.len() as u64,
            held_calls: held
                .call_sites
                .iter()
                .map(|(callee, sites)| {
                    held_record(
                        callee,
                        *sites,
                        held.functions.get(callee).into_iter().flatten(),
                    )
                })
                .collect(),
            analysed_functions: facts.analysed.iter().cloned().collect(),
            pin_held_calls: facts
                .held
                .iter()
                .map(|(callee, (sites, rows))| held_record(callee, *sites, rows))
                .collect(),
            callback_members,
            bounds_rows,
            bounds_evidence,
            held_retentions: held_retentions
                .call_sites
                .iter()
                .map(|(key, sites)| {
                    held_retention_record(
                        key,
                        *sites,
                        held_retentions.functions.get(key).into_iter().flatten(),
                    )
                })
                .collect(),
        },
        result: ResultSection {
            header,
            outputs,
            counts: CountsRecord {
                units: count(unit_count),
                data_only_units: count(data_only_units),
                source_functions: count(source_functions),
                projected_functions: count(projected_functions),
                safe_units: count(safe_units),
                pending_units: count(pending_units),
                unsafe_units: count(unsafe_units),
                unknown_units: count(unknown_units),
                gateway_failures: count(gateway_failures),
                absent_from_raw_scan_definitions: count(absent_from_raw_scan_definitions),
                unanalyzable_definitions: count(unanalyzable_definitions),
                enumeration_refused_units: count(enumeration_refused_units),
                withheld_safe_units: count(withheld_safe_units),
                prepared_units: count(prepared_units),
                preparation_clang_invocations: count(preparation_clang_invocations),
            },
            diagnostic_counts: diagnostic_counts
                .into_iter()
                .map(|(category, count)| CategoryCount {
                    category,
                    count: count as u64,
                })
                .collect(),
            sources: sources.into_iter().collect(),
            verdict: qcore_schemas::verdict::Verdict::fold(unit_verdicts),
        },
        provenance: ProvenanceSection {
            wall_time_ms: started.elapsed().as_millis() as u64,
            sampled_peak_rss_kib: None,
            process_peak_rss_kib: None,
            rss_sample_interval_ms: RSS_SAMPLE_INTERVAL.as_millis() as u64,
            jobs: route.jobs as u64,
            plain_preprocessing_elapsed_us,
            syntax_validation_elapsed_us,
            line_marked_preprocessing_elapsed_us,
        },
    })
}

/// A group's step sections, accumulated unit by unit in unit order. Each
/// unit's report row is split into its step members as soon as it is
/// consumed, so only the members' text is retained.
#[derive(Default)]
struct GroupBuilder {
    units: Vec<UnitFingerprint>,
    preparation: Vec<RowMembers>,
    lowering: Vec<RowMembers>,
    verdicts: Vec<RowMembers>,
    certificates: Vec<CertificateRecord>,
    held: HeldCalls,
    held_retentions: HeldRetentions,
    facts: crate::contract_revision::ReportFacts,
    /// Card MEMBER-PREPASS-OTHER-ROUTES: the member and state facts the
    /// units recorded, in unit order.
    callback_members: Vec<BinaryValue>,
    /// Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`): the unit's bounds rows
    /// and body evidence, in unit order.
    bounds_rows: Vec<BinaryValue>,
    bounds_evidence: Vec<BinaryValue>,
    diagnostic_counts: BTreeMap<String, usize>,
    counts: AuditCounts,
    sources: BTreeSet<String>,
    outputs: Vec<String>,
    /// Each unit's verdict, in unit order; the group's is their fold.
    unit_verdicts: Vec<qcore_schemas::verdict::Verdict>,
}

/// One callee's held calls as a checkpoint records them.
fn held_record<'a>(
    callee: &str,
    sites: usize,
    rows: impl IntoIterator<Item = &'a (String, String, String)>,
) -> HeldCallRecord {
    HeldCallRecord {
        callee: callee.to_owned(),
        call_sites: sites as u64,
        functions: rows
            .into_iter()
            .map(|(library, file, function)| HeldFunction {
                library: library.clone(),
                file: file.clone(),
                function: function.clone(),
            })
            .collect(),
    }
}

/// One distinct held retention as a checkpoint records it.
fn held_retention_record<'a>(
    (callee, retained, holder): &(String, String, String),
    sites: usize,
    rows: impl IntoIterator<Item = &'a (String, String, String)>,
) -> HeldRetentionRecord {
    HeldRetentionRecord {
        callee: callee.clone(),
        retained: retained.clone(),
        holder: holder.clone(),
        call_sites: sites as u64,
        functions: rows
            .into_iter()
            .map(|(library, file, function)| HeldFunction {
                library: library.clone(),
                file: file.clone(),
                function: function.clone(),
            })
            .collect(),
    }
}

impl GroupBuilder {
    fn absorb(
        &mut self,
        output: String,
        products: crate::current::EntryProducts,
    ) -> Result<(), String> {
        let (source, fragment, counts, preparation) = products.into_parts();
        let [row] = fragment.unit_rows() else {
            return Err(format!(
                "a configuration recorded {} report rows; a checkpoint unit is exactly one",
                fragment.unit_rows().len()
            ));
        };
        let file = row["file"]
            .as_str()
            .ok_or("a unit row has no `file`")?
            .to_owned();
        let configuration = row
            .get("compile_configuration")
            .ok_or("a unit row has no `compile_configuration`")?;
        self.units.push(UnitFingerprint {
            file: file.clone(),
            configuration_sha256: json_sha256(configuration)?,
            preparation,
        });
        let [preparation, lowering, verdicts] = split_row(row)?;
        self.preparation.push(preparation);
        self.lowering.push(lowering);
        self.verdicts.push(verdicts);
        let status = row["status"].as_str().unwrap_or_default();
        let reason = row["reason"].as_str();
        let refused =
            reason.filter(|reason| reason.starts_with("certificate context binding refused"));
        self.certificates.push(CertificateRecord {
            file,
            outcome: if status == "Safe" {
                CertificateOutcome::PublishedSafe
            } else if refused.is_some() {
                CertificateOutcome::BindingRefused
            } else {
                CertificateOutcome::NotPublished
            },
            compile_task_identity_json_sha256: configuration
                .get("compile_task_identity")
                .map(json_sha256)
                .transpose()?,
            reason: refused.map(str::to_owned),
        });
        self.held.absorb(HeldCalls::from_rows(fragment.unit_rows()));
        self.held_retentions
            .absorb(HeldRetentions::from_rows(fragment.unit_rows()));
        self.facts
            .absorb(crate::contract_revision::ReportFacts::of_rows(
                fragment.unit_rows(),
            ));
        for unit in fragment.callback_member_facts() {
            self.callback_members.push(BinaryValue::from_json(
                &serde_json::to_value(unit).map_err(|error| error.to_string())?,
            )?);
        }
        for row in fragment.bounds_rows() {
            self.bounds_rows.push(BinaryValue::from_json(row)?);
        }
        for evidence in fragment.bounds_evidence() {
            self.bounds_evidence.push(BinaryValue::from_json(evidence)?);
        }
        for (category, count) in fragment.diagnostic_count_map() {
            *self.diagnostic_counts.entry(category.clone()).or_default() += count;
        }
        self.counts.absorb(counts);
        if let Some(source) = source {
            self.sources.insert(source.display().to_string());
        }
        self.outputs.push(output);
        self.unit_verdicts
            .push(crate::checkpoint::unit_verdict(status));
        Ok(())
    }
}

/// Flush a complete sibling temporary file before atomic publication.
/// On Unix, the parent directory is synced after rename. Completed units
/// survive process interruption on every supported host; host-crash durability
/// depends on the filesystem and is only requested through directory sync on Unix.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static NEXT_TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_else(|| std::borrow::Cow::Borrowed("checkpoint"));
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temporary = parent.join(format!("{stem}.{pid}.{seq}.qo.partial"));
    let written = (|| -> Result<(), String> {
        let mut file = fs::File::create(&temporary)
            .map_err(|error| format!("{}: {error}", temporary.display()))?;
        file.write_all(bytes)
            .map_err(|error| format!("{}: {error}", temporary.display()))?;
        file.sync_all()
            .map_err(|error| format!("{}: {error}", temporary.display()))?;
        drop(file);
        fs::rename(&temporary, path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(())
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    #[cfg(unix)]
    {
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    Ok(())
}

/// One `/proc/self/status` field in KiB (`VmRSS:`, `VmHWM:`); `None` where the
/// platform has no such file.
pub(crate) fn status_kib(field: &str) -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|line| line.starts_with(field))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// Samples the process's resident set size while a group runs. A sampler
/// never resets the kernel's high-water mark, so an outer `/usr/bin/time`
/// still measures the whole process.
struct RssSampler {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Option<u64>>>,
}

impl RssSampler {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("qo-rss-sampler".into())
            .spawn(move || {
                let mut peak = status_kib("VmRSS:");
                while !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(RSS_SAMPLE_INTERVAL);
                    peak = peak.max(status_kib("VmRSS:"));
                }
                peak
            })
            .ok();
        Self { stop, handle }
    }

    fn finish(mut self) -> Option<u64> {
        self.stop.store(true, Ordering::Relaxed);
        self.handle.take()?.join().ok().flatten()
    }
}

impl Drop for RssSampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PhaseOutcome, Staging, run_difference, two_phases};
    use crate::checkpoint::tests::{CHECKPOINT_VECTORS, bounds_identity};
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A fresh, empty directory for one test.
    fn scratch(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "qcore-checkpoint-staging-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// The entries of `directory`, sorted.
    fn entries(directory: &Path) -> Vec<String> {
        let mut names = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    /// A phase as `checkpoint_run::run` ends one: compose the report and its
    /// sidecar, and a binding file, into the staging, then return `refutes`
    /// as the bounds table, or fail after composing when `fails`.
    fn phase(
        out: &Path,
        text: &str,
        refutes: &[&str],
        fails: bool,
    ) -> Result<PhaseOutcome, String> {
        let mut staging = Staging::default();
        let report = staging.file(Some(&out.join("report.json")))?.unwrap();
        let binding = staging.directory(Some(&out.join("binding")))?.unwrap();
        fs::write(&report, text).unwrap();
        fs::write(report.with_extension("contracts.json"), text).unwrap();
        fs::write(binding.join("monkey_binding_result.json"), text).unwrap();
        if fails {
            return Err(format!("{text}: checkout HEAD changed during audit"));
        }
        Ok(PhaseOutcome {
            failed: false,
            refutations: qcore_schemas::contract_refutation::RefutationTable::new(),
            bounds_refutations: refutes.iter().map(|name| (*name).to_owned()).collect(),
            staged: staging.finish(),
        })
    }

    /// Card FQ-40 (`CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`): phase one refutes
    /// a declaration and phase two then errs. The run fails and no report,
    /// sidecar or binding file exists at any published path: phase one's
    /// composition, in which callers of the refuted declaration are not held,
    /// is never published, and the staging directories are removed.
    #[test]
    fn a_failing_second_phase_publishes_no_report() {
        let out = scratch("second-fails");
        let mut calls = Vec::new();
        let result = two_phases(|tables| {
            calls.push(tables.map(|(_, bounds)| bounds.clone()));
            match tables {
                None => phase(&out, "phase one", &["pick"], false),
                Some(_) => phase(&out, "phase two", &[], true),
            }
        });
        assert_eq!(
            result.unwrap_err(),
            "phase two: checkout HEAD changed during audit"
        );
        assert_eq!(
            calls,
            vec![None, Some(BTreeSet::from(["pick".to_owned()]))],
            "phase two ran under phase one's table"
        );
        assert!(!out.join("report.json").exists());
        assert!(!out.join("report.contracts.json").exists());
        assert!(!out.join("binding").exists());
        assert_eq!(entries(&out), Vec::<String>::new(), "no staging remains");
        fs::remove_dir_all(&out).unwrap();
    }

    /// Card FQ-47 composed with FQ-40 (integration FQ11): phase one refutes
    /// the contract of `f`; phase two, under that table, completes but its
    /// rows refute `g`, outside the table it applied. The run is refused by
    /// `refuted_contracts::settled` before publication, so no report, sidecar
    /// or binding file exists at any published path and no staging remains.
    #[test]
    fn an_unsettled_second_phase_publishes_no_report() {
        let out = scratch("second-unsettled");
        let refuting = |text: &str, names: &[&str]| -> Result<PhaseOutcome, String> {
            let mut outcome = phase(&out, text, &[], false)?;
            outcome.refutations = names
                .iter()
                .map(|name| ((*name).to_owned(), Vec::new()))
                .collect();
            Ok(outcome)
        };
        let mut applied = Vec::new();
        let result = two_phases(|tables| {
            applied.push(tables.map(|(table, _)| table.keys().cloned().collect::<Vec<_>>()));
            match tables {
                None => refuting("phase one", &["f"]),
                Some(_) => refuting("phase two", &["f", "g"]),
            }
        });
        let error = result.unwrap_err();
        assert!(
            error.contains("outside the table it applied (g)"),
            "{error}"
        );
        assert_eq!(applied, vec![None, Some(vec!["f".to_owned()])]);
        assert!(!out.join("report.json").exists());
        assert!(!out.join("report.contracts.json").exists());
        assert!(!out.join("binding").exists());
        assert_eq!(entries(&out), Vec::<String>::new(), "no staging remains");
        fs::remove_dir_all(&out).unwrap();
    }

    /// Card BOUNDS-REFUTED-TABLE-FIXPOINT-UNCHECKED (rule 14h): phase one
    /// refutes the bounds declaration of `f`; phase two, under that bounds
    /// table, completes but its rows refute `g`, outside the bounds table it
    /// applied. The run is refused by `refuted_contracts::bounds_settled`
    /// before publication, so no report, sidecar or binding file exists at
    /// any published path and no staging remains.
    #[test]
    fn an_unsettled_bounds_second_phase_publishes_no_report() {
        let out = scratch("second-bounds-unsettled");
        let mut applied = Vec::new();
        let result = two_phases(|tables| {
            applied.push(tables.map(|(_, bounds)| bounds.clone()));
            match tables {
                None => phase(&out, "phase one", &["f"], false),
                Some(_) => phase(&out, "phase two", &["f", "g"], false),
            }
        });
        let error = result.unwrap_err();
        assert!(
            error.contains("outside the bounds table it applied (g)"),
            "{error}"
        );
        assert_eq!(applied, vec![None, Some(BTreeSet::from(["f".to_owned()]))]);
        assert!(!out.join("report.json").exists());
        assert!(!out.join("report.contracts.json").exists());
        assert!(!out.join("binding").exists());
        assert_eq!(entries(&out), Vec::<String>::new(), "no staging remains");
        fs::remove_dir_all(&out).unwrap();
    }

    /// Positive control: when phase two succeeds its composition, and only
    /// its, is published, sidecars beside the report.
    #[test]
    fn a_succeeding_second_phase_publishes_its_own_report() {
        let out = scratch("second-succeeds");
        let failed = two_phases(|tables| match tables {
            None => phase(&out, "phase one", &["pick"], false),
            Some(_) => phase(&out, "phase two", &[], false),
        })
        .unwrap();
        assert!(!failed);
        assert_eq!(
            fs::read_to_string(out.join("report.json")).unwrap(),
            "phase two"
        );
        assert_eq!(
            fs::read_to_string(out.join("report.contracts.json")).unwrap(),
            "phase two"
        );
        assert_eq!(
            fs::read_to_string(out.join("binding/monkey_binding_result.json")).unwrap(),
            "phase two"
        );
        assert_eq!(
            entries(&out),
            vec!["binding", "report.contracts.json", "report.json"]
        );
        fs::remove_dir_all(&out).unwrap();
    }

    /// A phase one that refutes nothing is the run: published, and no second
    /// phase runs. A phase one that errs publishes nothing.
    #[test]
    fn a_single_phase_publishes_and_a_failing_one_does_not() {
        let out = scratch("single");
        let mut runs = 0;
        two_phases(|tables| {
            runs += 1;
            assert!(tables.is_none());
            phase(&out, "phase one", &[], false)
        })
        .unwrap();
        assert_eq!(runs, 1);
        assert_eq!(
            fs::read_to_string(out.join("report.json")).unwrap(),
            "phase one"
        );
        fs::remove_dir_all(&out).unwrap();

        let out = scratch("first-fails");
        assert!(two_phases(|_| phase(&out, "phase one", &[], true)).is_err());
        assert_eq!(entries(&out), Vec::<String>::new());
        fs::remove_dir_all(&out).unwrap();
    }

    /// A staging directory left by an interrupted run is replaced, not
    /// published, and a later publication overwrites an earlier report.
    #[test]
    fn a_leftover_staging_directory_is_replaced() {
        let out = scratch("leftover");
        let leftover = out.join(".report.json.checkpoint-staging");
        fs::create_dir_all(&leftover).unwrap();
        fs::write(leftover.join("stale.json"), "stale").unwrap();
        fs::write(out.join("report.json"), "earlier run").unwrap();
        two_phases(|_| phase(&out, "phase one", &[], false)).unwrap();
        assert_eq!(
            fs::read_to_string(out.join("report.json")).unwrap(),
            "phase one"
        );
        assert!(!out.join("stale.json").exists());
        assert!(!leftover.exists());
        fs::remove_dir_all(&out).unwrap();
    }

    /// Card FL-02 (rule 14j): a cached checkpoint is reused exactly when the
    /// bounds side of its identity equals the run's, and otherwise names the
    /// first bounds difference, as `QCore.BoundsTransport.boundsIdentityMismatch`
    /// decides (`checkpoint_vectors_hold`, `checkpoint_vectors_count`).
    #[test]
    fn checkpoint_vectors_match_lean() {
        assert_eq!(CHECKPOINT_VECTORS.len(), 7, "checkpoint_vectors_count");
        for (recorded, current, expected) in CHECKPOINT_VECTORS {
            assert_eq!(
                run_difference(&bounds_identity(recorded), &bounds_identity(current)),
                expected,
                "{recorded:?} vs {current:?}"
            );
        }
    }

    #[test]
    fn atomic_checkpoint_writes_replace_cleanly_and_clean_up_on_error() {
        let out = scratch("atomic-write");
        let path = out.join("unit.qo");
        let first = crate::checkpoint::tests::sample().to_bytes().unwrap();
        super::write_atomically(&path, &first).unwrap();
        assert_eq!(fs::read(&path).unwrap(), first);
        assert_eq!(entries(&out), vec!["unit.qo"]);

        let mut second_cp = crate::checkpoint::tests::sample();
        second_cp.provenance.wall_time_ms = 42;
        let second = second_cp.to_bytes().unwrap();
        super::write_atomically(&path, &second).unwrap();
        assert_eq!(fs::read(&path).unwrap(), second);
        assert_eq!(entries(&out), vec!["unit.qo"]);

        // If rename fails (target is a directory), the `.qo.partial` temp file is cleaned up.
        let dir_target = out.join("dir_target.qo");
        fs::create_dir(&dir_target).unwrap();
        assert!(super::write_atomically(&dir_target, &second).is_err());
        assert_eq!(entries(&out), vec!["dir_target.qo", "unit.qo"]);
        fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn contract_set_and_quant_variant_changes_invalidate_checkpoint_keys() {
        let base = crate::checkpoint::tests::sample().identity.run;
        assert_eq!(run_difference(&base, &base), None);

        let mut manifest_changed = base.clone();
        manifest_changed.contracts.manifest_sha256 = "f".repeat(64);
        assert_eq!(
            run_difference(&base, &manifest_changed),
            Some("contract set")
        );

        let mut sources_changed = base.clone();
        sources_changed.contracts.sources_sha256 = "e".repeat(64);
        assert_eq!(
            run_difference(&base, &sources_changed),
            Some("contract set")
        );

        let mut refuted_changed = base.clone();
        refuted_changed.contracts.refuted_table_sha256 = "d".repeat(64);
        assert_eq!(
            run_difference(&base, &refuted_changed),
            Some("contract set")
        );

        let mut locks_changed = base.clone();
        locks_changed.contracts.locks[0].sha256 = "9".repeat(64);
        assert_eq!(run_difference(&base, &locks_changed), Some("contract set"));

        let mut pin_changed = base.clone();
        pin_changed.contracts.pin_evaluation_sha256 = "8".repeat(64);
        assert_eq!(run_difference(&base, &pin_changed), Some("contract set"));
    }
}
