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

//! Manifest-driven audit pipeline (`quirin-audit pipeline`) chaining normal
//! contract verification (`current`), parallel-race auditing (`parallel-races`),
//! and array-bounds refinement (`array-bounds`) with fail-closed four-value
//! verdict composition (`Safe < Pending < Unknown < Unsafe`, spec §L21.2).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use qcore_c_gateway::array_bounds::RefinementVerdict;
use qcore_c_gateway::parallel_race::{ParallelVerdict, UnsafeSeverity};
use qcore_contract::array_bounds_contract::{
    BOUNDS_PROVIDER_PREFIX, bounds_provider_search, load_array_bounds_contracts,
    load_bounds_providers,
};
use qcore_contract::parallel_contract::{
    builtin_parallel_contracts, builtin_parallel_providers, load_parallel_contracts,
    load_parallel_providers_from, parallel_provider_search, refuse_two_parallel_meanings,
};
use qcore_contract::provider_location::{IgnoredLocation, LocatedProvider};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::array_bounds_pass::{audited_project, format_ignored, format_providers};
use crate::compile_db::{CompileEntry, compile_entries};

/// Usage string for `quirin-audit --pipeline` / `quirin-audit pipeline`.
pub const USAGE: &str = "quirin-audit --pipeline <MANIFEST.toml|MANIFEST.json> [--stage contracts|contract-union|parallel-races|array-bounds|value-overflow|event-concurrency]... [--show-unknown] [--output REPORT.json] [--verbose]
       quirin-audit pipeline <MANIFEST.toml|MANIFEST.json> [--stage contracts|contract-union|parallel-races|array-bounds|value-overflow|event-concurrency]... [--show-unknown] [--output REPORT.json] [--verbose]";

/// Supported pipeline manifest schema identifier.
pub const SCHEMA_V1: &str = "quirin-audit-pipeline-v1";

/// Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`, §L21.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PipelineVerdict {
    Safe,
    Pending,
    Unknown,
    Unsafe,
}

impl PipelineVerdict {
    /// Fail-closed lattice join (`Safe < Pending < Unknown < Unsafe`).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unsafe, _) | (_, Self::Unsafe) => Self::Unsafe,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Pending, _) | (_, Self::Pending) => Self::Pending,
            (Self::Safe, Self::Safe) => Self::Safe,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::Pending => "Pending",
            Self::Unknown => "Unknown",
            Self::Unsafe => "Unsafe",
        }
    }
}

impl From<ParallelVerdict> for PipelineVerdict {
    fn from(v: ParallelVerdict) -> Self {
        match v {
            ParallelVerdict::Safe => Self::Safe,
            ParallelVerdict::Unknown => Self::Unknown,
            ParallelVerdict::Unsafe => Self::Unsafe,
        }
    }
}

impl From<RefinementVerdict> for PipelineVerdict {
    fn from(v: RefinementVerdict) -> Self {
        match v {
            RefinementVerdict::Safe => Self::Safe,
            RefinementVerdict::Unknown => Self::Unknown,
            RefinementVerdict::Unsafe => Self::Unsafe,
        }
    }
}

const fn default_true() -> bool {
    true
}

/// Top-level pipeline manifest (TOML or JSON).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineManifest {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_database: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_dirs: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<PathBuf>,
    #[serde(default)]
    pub fail_fast: bool,
    pub stages: PipelineStages,
}

/// Ordered stages of a pipeline manifest.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineStages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contracts: Option<ContractsStageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_union: Option<ContractUnionStageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_races: Option<ParallelRacesStageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array_bounds: Option<ArrayBoundsStageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_overflow: Option<ValueOverflowStageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_concurrency: Option<EventConcurrencyStageConfig>,
}

/// Configuration for the fail-closed contract-union composition stage (`contract-union`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractUnionStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contract_files: Vec<PathBuf>,
}

/// Configuration for Stage 1: normal contract audit (`quirin-audit current`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractsStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

/// Configuration for Stage 2: parallel-races & async-signal-safety audit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParallelRacesStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_database: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_dirs: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fail_on_severity: Option<String>,
    #[serde(default = "default_true")]
    pub use_default_providers: bool,
}

/// Configuration for Stage 3: array-bounds refinement audit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArrayBoundsStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_database: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_dirs: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub show_unknown: bool,
    #[serde(default = "default_true")]
    pub use_default_providers: bool,
}

/// Configuration for Stage 4: value-overflow refinement audit
/// (`ValueRefinementType`), sharing `quirin-bounds-provider-*` with
/// `array-bounds`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueOverflowStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_database: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_dirs: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub show_unknown: bool,
    #[serde(default = "default_true")]
    pub use_default_providers: bool,
}

/// Configuration for Stage 5: unified event-loop & coroutine concurrency
/// refinement audit (`EventConcurrencyRefinementType`: `libevent`, `mk_core`,
/// `libco`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventConcurrencyStageConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_database: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_dirs: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub show_unknown: bool,
}

fn default_safe_verdict() -> PipelineVerdict {
    PipelineVerdict::Safe
}

/// Named verdict element contributed by a pipeline stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum VerdictElementKind {
    Contracts,
    ArrayRefinement,
    IndexRefinement,
    ValueRefinement,
    LibeventConcurrency,
    EventConcurrency,
}

/// Explicit per-element four-value verdicts composed into [`PipelineReport::verdict`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictElements {
    pub contracts: PipelineVerdict,
    pub array_refinement: PipelineVerdict,
    pub index_refinement: PipelineVerdict,
    #[serde(default = "default_safe_verdict")]
    pub value_refinement: PipelineVerdict,
    pub libevent_concurrency: PipelineVerdict,
    #[serde(default = "default_safe_verdict")]
    pub event_concurrency: PipelineVerdict,
}

impl VerdictElements {
    /// Fail-closed lattice composition across all verdict elements
    /// (`Safe < Pending < Unknown < Unsafe`, §L21.2).
    #[must_use]
    pub const fn composed(&self) -> PipelineVerdict {
        self.contracts
            .join(self.array_refinement)
            .join(self.index_refinement)
            .join(self.value_refinement)
            .join(self.libevent_concurrency)
            .join(self.event_concurrency)
    }
}

/// Outcome of a single executed pipeline stage.
#[derive(Clone, Debug, Serialize)]
pub struct StageOutcome {
    pub stage: String,
    pub verdict: PipelineVerdict,
    pub blocking: bool,
    pub elapsed_ms: u128,
    pub summary: String,
    pub metrics: Value,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub verdict_elements: BTreeMap<VerdictElementKind, PipelineVerdict>,
}

/// Complete composed pipeline report.
#[derive(Clone, Debug, Serialize)]
pub struct PipelineReport {
    pub schema: String,
    pub name: String,
    pub manifest: String,
    pub verdict: PipelineVerdict,
    pub verdict_elements: VerdictElements,
    pub blocking: bool,
    pub elapsed_ms: u128,
    pub stages: Vec<StageOutcome>,
}

/// Serialize a [`PipelineManifest`] as pretty TOML.
pub fn format_manifest_toml(manifest: &PipelineManifest) -> Result<String, String> {
    toml::to_string_pretty(manifest)
        .map_err(|err| format!("pipeline: failed to serialize manifest as TOML: {err}"))
}

/// Load a [`PipelineManifest`] from a `.toml` or `.json` file.
pub fn load_manifest(path: &Path) -> Result<PipelineManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("pipeline: failed to read `{}`: {err}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let manifest: PipelineManifest = match ext.as_deref() {
        Some("json") => serde_json::from_str(&raw)
            .map_err(|err| format!("pipeline: invalid JSON in `{}`: {err}", path.display()))?,
        Some("toml") => toml::from_str(&raw)
            .map_err(|err| format!("pipeline: invalid TOML in `{}`: {err}", path.display()))?,
        _ => serde_json::from_str(&raw)
            .or_else(|_| toml::from_str(&raw))
            .map_err(|err| {
                format!(
                    "pipeline: failed to parse `{}` as JSON or TOML: {err}",
                    path.display()
                )
            })?,
    };
    if manifest.schema != SCHEMA_V1 {
        return Err(format!(
            "pipeline: unsupported schema `{}` in `{}` (expected `{SCHEMA_V1}`)",
            manifest.schema,
            path.display()
        ));
    }
    Ok(manifest)
}

fn anchor_path(base_dir: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

/// `spec` as a path under `base_dir` when there is one, else as given. `refuse`
/// rejects a name that is both a directory there and a known provider.
fn anchor_provider_spec(
    base_dir: &Path,
    spec: &str,
    refuse: impl Fn(&str, &Path) -> Result<(), String>,
) -> Result<String, String> {
    let candidate = Path::new(spec);
    if candidate.is_absolute() {
        return Ok(spec.to_owned());
    }
    let anchored = base_dir.join(candidate);
    if anchored.exists() {
        refuse(spec, &anchored)?;
        return Ok(anchored.display().to_string());
    }
    Ok(spec.to_owned())
}

fn provider_rows(used: &[LocatedProvider]) -> Vec<Value> {
    used.iter().map(LocatedProvider::to_json).collect()
}

fn collect_c_files_recursive(
    dir: &Path,
    verbose: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("pipeline: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("pipeline: dir entry error: {err}"))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|err| format!("pipeline: file type error for `{}`: {err}", path.display()))?;
        if file_type.is_symlink() {
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("c") {
                out.push(path);
            } else if verbose && path.extension().and_then(|e| e.to_str()) == Some("c") {
                eprintln!("[pipeline] skipping broken symlink `{}`", path.display());
            }
            continue;
        }
        if file_type.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
                continue;
            }
            collect_c_files_recursive(&path, verbose, out)?;
        } else if file_type.is_file() && path.extension().and_then(|e| e.to_str()) == Some("c") {
            out.push(path);
        }
    }
    Ok(())
}

fn resolve_c_entries(
    base_dir: &Path,
    stage_db: Option<&Path>,
    shared_db: Option<&Path>,
    stage_dirs: &[PathBuf],
    shared_dirs: &[PathBuf],
    stage_name: &str,
    verbose: bool,
) -> Result<Vec<CompileEntry>, String> {
    let db = stage_db.or(shared_db);
    let dirs = if stage_dirs.is_empty() {
        shared_dirs
    } else {
        stage_dirs
    };
    if db.is_none() && dirs.is_empty() {
        return Err(format!(
            "pipeline stage `{stage_name}` requires `compile_database` or `source_dirs` (either in the stage or at top level)"
        ));
    }

    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();

    if let Some(db_path) = db {
        let anchored = anchor_path(base_dir, db_path);
        let db_text = fs::read_to_string(&anchored).map_err(|err| {
            format!(
                "pipeline stage `{stage_name}`: failed to read compile database `{}`: {err}",
                anchored.display()
            )
        })?;
        let loaded = compile_entries(&db_text)?;
        for entry in loaded {
            if entry.file.extension().and_then(|e| e.to_str()) == Some("c")
                && seen.insert(entry.file.clone())
            {
                entries.push(entry);
            }
        }
    }

    for dir in dirs {
        let anchored = anchor_path(base_dir, dir);
        let mut files = Vec::new();
        collect_c_files_recursive(&anchored, verbose, &mut files)?;
        files.sort();
        for file in files {
            if seen.insert(file.clone()) {
                entries.push(CompileEntry {
                    directory: anchored.clone(),
                    file,
                    command: String::new(),
                });
            }
        }
    }

    if entries.is_empty() {
        return Err(format!(
            "pipeline stage `{stage_name}` found no `.c` translation units to audit"
        ));
    }
    Ok(entries)
}

/// `(required, supplemental)` units of [`partition_selected_entries`].
type SelectedEntries = (Vec<CompileEntry>, Vec<CompileEntry>);

/// When the `contracts` stage carries `--selection <FILE>` and `--checkout <DIR>`,
/// partition `entries` into `(required, supplemental)` so:
/// - `required` holds the selected units (strict/fail-closed in both
///   `parallel-races` and `array-bounds`), and
/// - `supplemental` holds existing unselected `.c` units from `compile_commands.json`
///   (used for cross-TU callback resolution in `parallel-races`, where non-platform
///   subproject units such as `lib/monkey/plugins/dirlisting/dirlisting.c` on Windows
///   are skipped rather than aborting the audit).
fn partition_selected_entries(
    base_dir: &Path,
    manifest: &PipelineManifest,
    entries: &[CompileEntry],
) -> Result<Option<SelectedEntries>, String> {
    let Some(contracts) = manifest.stages.contracts.as_ref() else {
        return Ok(None);
    };
    let mut selection_arg: Option<&str> = None;
    let mut checkout_arg: Option<&str> = None;
    let mut i = 0;
    while i < contracts.args.len() {
        match contracts.args[i].as_str() {
            "--selection" if i + 1 < contracts.args.len() => {
                selection_arg = Some(contracts.args[i + 1].as_str());
                i += 2;
            }
            "--checkout" if i + 1 < contracts.args.len() => {
                checkout_arg = Some(contracts.args[i + 1].as_str());
                i += 2;
            }
            _ => i += 1,
        }
    }
    let (Some(selection_path), Some(checkout_path)) = (selection_arg, checkout_arg) else {
        return Ok(None);
    };
    let selection = crate::unit_selection::UnitSelection::load(&anchor_path(
        base_dir,
        Path::new(selection_path),
    ))?;
    let normalize = |raw: &str| -> String {
        let slashed = raw.replace('\\', "/");
        let trimmed = slashed.strip_prefix("//?/").unwrap_or(&slashed);
        if cfg!(windows) {
            trimmed.to_ascii_lowercase()
        } else {
            trimmed.to_owned()
        }
    };
    let mut selected_rel = BTreeSet::new();
    for group in &selection.groups {
        for file in &group.files {
            selected_rel.insert(normalize(file));
        }
    }
    let checkout_anchored = anchor_path(base_dir, Path::new(checkout_path));
    let mut checkout_prefix = normalize(&checkout_anchored.to_string_lossy());
    if !checkout_prefix.ends_with('/') {
        checkout_prefix.push('/');
    }

    let mut required = Vec::new();
    let mut supplemental = Vec::new();
    for entry in entries {
        let entry_norm = normalize(&entry.file.to_string_lossy());
        let is_selected = entry_norm
            .strip_prefix(&checkout_prefix)
            .is_some_and(|rel| selected_rel.contains(rel));
        if is_selected {
            required.push(entry.clone());
        } else if entry.file.exists() {
            supplemental.push(entry.clone());
        }
    }
    Ok(Some((required, supplemental)))
}

fn run_contracts_stage(
    base_dir: &Path,
    cfg: &ContractsStageConfig,
    verbose: bool,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let mut cli_args = Vec::new();
    if let Some(config_path) = &cfg.config {
        let anchored = anchor_path(base_dir, config_path);
        cli_args.push("--config".to_owned());
        cli_args.push(anchored.display().to_string());
    }
    cli_args.extend(cfg.args.iter().cloned());
    if verbose && !cli_args.iter().any(|a| a == "--verbose") {
        cli_args.push("--verbose".to_owned());
    }
    if cli_args.is_empty() {
        return Err(
            "pipeline stage `contracts` requires `config` or `args` for `quirin-audit current`"
                .to_owned(),
        );
    }

    let code = crate::current_cli::main(cli_args);
    let elapsed_ms = started.elapsed().as_millis();
    let passed = code == ExitCode::SUCCESS;
    let verdict = if passed {
        PipelineVerdict::Safe
    } else {
        PipelineVerdict::Unsafe
    };
    Ok(StageOutcome {
        stage: "contracts".to_owned(),
        verdict,
        blocking: !passed,
        elapsed_ms,
        summary: format!(
            "contracts: verdict={} exit={} ({elapsed_ms} ms)",
            verdict.as_str(),
            if passed { "ok" } else { "failed" }
        ),
        metrics: json!({
            "exit_ok": passed,
        }),
        verdict_elements: BTreeMap::from([(VerdictElementKind::Contracts, verdict)]),
    })
}

fn run_contract_union_stage(
    base_dir: &Path,
    cfg: &ContractUnionStageConfig,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let mut sources = BTreeMap::new();
    for path in &cfg.contract_files {
        let anchored = anchor_path(base_dir, path);
        let text = fs::read_to_string(&anchored).map_err(|err| {
            format!(
                "pipeline stage `contract-union`: failed to read contract `{}`: {err}",
                anchored.display()
            )
        })?;
        sources.insert(anchored.display().to_string(), text);
    }

    match crate::contract_union_pass::union_contract_sources(&sources) {
        Ok((_merged, report)) => {
            let elapsed_ms = started.elapsed().as_millis();
            let verdict = report.verdict;
            let unioned_count = report.unioned_functions.len();
            let conflicts_count = report.conflicts.len();
            Ok(StageOutcome {
                stage: "contract-union".to_owned(),
                verdict,
                blocking: false,
                elapsed_ms,
                summary: format!(
                    "contract-union: verdict={} total_functions={} unioned_functions={} conflicts={} ({elapsed_ms} ms)",
                    verdict.as_str(),
                    report.total_functions,
                    unioned_count,
                    conflicts_count,
                ),
                metrics: json!({
                    "total_functions": report.total_functions,
                    "unioned_functions": unioned_count,
                    "unioned_function_names": report.unioned_functions,
                    "conflicts": conflicts_count,
                }),
                verdict_elements: BTreeMap::from([(VerdictElementKind::Contracts, verdict)]),
            })
        }
        Err(err) => {
            let elapsed_ms = started.elapsed().as_millis();
            let verdict = PipelineVerdict::Unknown;
            Ok(StageOutcome {
                stage: "contract-union".to_owned(),
                verdict,
                blocking: false,
                elapsed_ms,
                summary: format!(
                    "contract-union: verdict={} conflict={err} ({elapsed_ms} ms)",
                    verdict.as_str(),
                ),
                metrics: json!({
                    "total_functions": 0,
                    "unioned_functions": 0,
                    "conflicts": 1,
                    "conflict_error": err,
                }),
                verdict_elements: BTreeMap::from([(VerdictElementKind::Contracts, verdict)]),
            })
        }
    }
}

fn run_parallel_races_stage(
    base_dir: &Path,
    manifest: &PipelineManifest,
    cfg: &ParallelRacesStageConfig,
    verbose: bool,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let threshold = match &cfg.fail_on_severity {
        Some(raw) => UnsafeSeverity::parse_cli(raw)?,
        None => UnsafeSeverity::Low,
    };
    let entries = resolve_c_entries(
        base_dir,
        cfg.compile_database.as_deref(),
        manifest.compile_database.as_deref(),
        &cfg.source_dirs,
        &manifest.source_dirs,
        "parallel-races",
        verbose,
    )?;

    let (mut table, used) = if !cfg.providers.is_empty() {
        let search = parallel_provider_search();
        let anchored = cfg
            .providers
            .iter()
            .map(|p| {
                anchor_provider_spec(base_dir, p, |name, directory| {
                    refuse_two_parallel_meanings(&search, name, directory)
                })
            })
            .collect::<Result<Vec<String>, String>>()?;
        load_parallel_providers_from(&anchored, &search)?
    } else if cfg.use_default_providers {
        (builtin_parallel_contracts()?, builtin_parallel_providers())
    } else {
        Default::default()
    };
    print!("{}", format_providers("parallel-races", &used));

    if !cfg.contracts.is_empty() {
        let mut extra_sources = BTreeMap::new();
        for path in &cfg.contracts {
            let anchored = anchor_path(base_dir, path);
            let text = fs::read_to_string(&anchored).map_err(|err| {
                format!(
                    "pipeline stage `parallel-races`: failed to read contract `{}`: {err}",
                    anchored.display()
                )
            })?;
            extra_sources.insert(anchored.display().to_string(), text);
        }
        let extra = load_parallel_contracts(&extra_sources)?;
        table.extend(extra)?;
    }

    let partitioned = partition_selected_entries(base_dir, manifest, &entries)?;
    let report = match partitioned {
        Some((required, supplemental)) => {
            crate::parallel_race_pass::run_for_entries_with_supplemental(
                &required,
                &supplemental,
                &table,
                verbose,
            )?
        }
        None => crate::parallel_race_pass::run_for_entries(&entries, &table, verbose)?,
    };
    let elapsed_ms = started.elapsed().as_millis();
    let counts = report.severity_breakdown();
    let blocking_unsafe = crate::parallel_race_pass::blocking_unsafe_count(&report, threshold);
    let libevent_concurrency = crate::parallel_race_pass::libevent_concurrency_verdict(&report);
    let verdict = libevent_concurrency;

    Ok(StageOutcome {
        stage: "parallel-races".to_owned(),
        verdict,
        blocking: blocking_unsafe > 0,
        elapsed_ms,
        summary: format!(
            "parallel-races: verdict={} workers={} checked_functions={} unsafe={} (blocking={}) unknown={} ({elapsed_ms} ms)",
            verdict.as_str(),
            report.worker_entries.len(),
            report.checked_functions,
            counts.total_unsafe,
            blocking_unsafe,
            counts.unknown,
        ),
        metrics: json!({
            "workers": report.worker_entries.len(),
            "checked_functions": report.checked_functions,
            "diagnostics": report.diagnostics.len(),
            "unsafe": counts.total_unsafe,
            "blocking_unsafe": blocking_unsafe,
            "fail_on_severity": threshold.as_str(),
            "critical": counts.critical,
            "high": counts.high,
            "medium": counts.medium,
            "low": counts.low,
            "unclassified": counts.unclassified,
            "unknown": counts.unknown,
            "providers": provider_rows(&used),
        }),
        verdict_elements: BTreeMap::from([(
            VerdictElementKind::LibeventConcurrency,
            libevent_concurrency,
        )]),
    })
}

fn run_value_overflow_stage(
    base_dir: &Path,
    manifest: &PipelineManifest,
    cfg: &ValueOverflowStageConfig,
    verbose: bool,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let entries = resolve_c_entries(
        base_dir,
        cfg.compile_database.as_deref(),
        manifest.compile_database.as_deref(),
        &cfg.source_dirs,
        &manifest.source_dirs,
        "value-overflow",
        verbose,
    )?;

    let search = bounds_provider_search(audited_project(&entries, &[]));
    let mut ignored = Vec::new();
    let (mut table, used) = if !cfg.providers.is_empty() {
        let anchored = cfg
            .providers
            .iter()
            .map(|spec| {
                anchor_provider_spec(base_dir, spec, |name, directory| {
                    search.refuse_two_meanings(BOUNDS_PROVIDER_PREFIX, name.as_ref(), directory)
                })
                .map(PathBuf::from)
            })
            .collect::<Result<Vec<PathBuf>, String>>()?;
        load_bounds_providers(&anchored, &search)?
    } else if cfg.use_default_providers {
        ignored = search.ignored_defaults(BOUNDS_PROVIDER_PREFIX, &[]);
        load_bounds_providers(&[], &search)?
    } else {
        Default::default()
    };
    print!("{}", format_providers("value-overflow", &used));
    print!("{}", format_ignored(&ignored));

    if !cfg.contracts.is_empty() {
        let mut extra_sources = BTreeMap::new();
        for path in &cfg.contracts {
            let anchored = anchor_path(base_dir, path);
            let text = fs::read_to_string(&anchored).map_err(|err| {
                format!(
                    "pipeline stage `value-overflow`: failed to read contract `{}`: {err}",
                    anchored.display()
                )
            })?;
            extra_sources.insert(anchored.display().to_string(), text);
        }
        let extra = load_array_bounds_contracts(&extra_sources)?;
        table.extend(extra)?;
    }

    let selected_entries = partition_selected_entries(base_dir, manifest, &entries)?
        .map(|(required, _supplemental)| required);
    let report = crate::value_overflow_pass::run_for_entries(
        selected_entries.as_deref().unwrap_or(&entries),
        &table,
        cfg.show_unknown,
        verbose,
    )?;
    let elapsed_ms = started.elapsed().as_millis();
    let value_refinement = crate::value_overflow_pass::value_refinement_verdict(&report);
    let mut metrics = json!({
        "checked_functions": report.checked_functions,
        "checked_ops": report.checked_ops,
        "safe": report.safe_ops,
        "unknown": report.unknown_ops,
        "unsafe": report.unsafe_ops,
        "providers": provider_rows(&used),
    });
    if !ignored.is_empty() {
        metrics["ignored_providers"] = ignored.iter().map(IgnoredLocation::to_json).collect();
    }

    Ok(StageOutcome {
        stage: "value-overflow".to_owned(),
        verdict: value_refinement,
        blocking: report.unsafe_ops > 0,
        elapsed_ms,
        summary: format!(
            "value-overflow: verdict={} functions={} ops={} Safe={} Unknown={} Unsafe={} ({elapsed_ms} ms)",
            value_refinement.as_str(),
            report.checked_functions,
            report.checked_ops,
            report.safe_ops,
            report.unknown_ops,
            report.unsafe_ops,
        ),
        metrics,
        verdict_elements: BTreeMap::from([(VerdictElementKind::ValueRefinement, value_refinement)]),
    })
}

fn run_event_concurrency_stage(
    base_dir: &Path,
    manifest: &PipelineManifest,
    cfg: &EventConcurrencyStageConfig,
    verbose: bool,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let entries = resolve_c_entries(
        base_dir,
        cfg.compile_database.as_deref(),
        manifest.compile_database.as_deref(),
        &cfg.source_dirs,
        &manifest.source_dirs,
        "event-concurrency",
        verbose,
    )?;

    let mut table =
        qcore_contract::event_concurrency_contract::EventConcurrencyContractTable::standard_models(
        );
    for path in &cfg.contracts {
        let anchored = anchor_path(base_dir, path);
        let text = fs::read_to_string(&anchored).map_err(|err| {
            format!(
                "pipeline stage `event-concurrency`: failed to read contract `{}`: {err}",
                anchored.display()
            )
        })?;
        table.load_qv_source(&text);
    }

    let selected_entries = partition_selected_entries(base_dir, manifest, &entries)?
        .map(|(required, _supplemental)| required);
    let report = crate::event_concurrency_pass::run_for_entries(
        selected_entries.as_deref().unwrap_or(&entries),
        &table,
        cfg.show_unknown,
        verbose,
    )?;
    let elapsed_ms = started.elapsed().as_millis();
    let event_concurrency = crate::event_concurrency_pass::event_concurrency_verdict(&report);
    let metrics = json!({
        "checked_functions": report.checked_functions,
        "checked_ops": report.checked_ops,
        "safe": report.safe_ops,
        "unknown": report.unknown_ops,
        "unsafe": report.unsafe_ops,
    });

    Ok(StageOutcome {
        stage: "event-concurrency".to_owned(),
        verdict: event_concurrency,
        blocking: report.unsafe_ops > 0,
        elapsed_ms,
        summary: format!(
            "event-concurrency: verdict={} functions={} ops={} Safe={} Unknown={} Unsafe={} ({elapsed_ms} ms)",
            event_concurrency.as_str(),
            report.checked_functions,
            report.checked_ops,
            report.safe_ops,
            report.unknown_ops,
            report.unsafe_ops,
        ),
        metrics,
        verdict_elements: BTreeMap::from([(
            VerdictElementKind::EventConcurrency,
            event_concurrency,
        )]),
    })
}

fn run_array_bounds_stage(
    base_dir: &Path,
    manifest: &PipelineManifest,
    cfg: &ArrayBoundsStageConfig,
    verbose: bool,
) -> Result<StageOutcome, String> {
    let started = Instant::now();
    let entries = resolve_c_entries(
        base_dir,
        cfg.compile_database.as_deref(),
        manifest.compile_database.as_deref(),
        &cfg.source_dirs,
        &manifest.source_dirs,
        "array-bounds",
        verbose,
    )?;

    let search = bounds_provider_search(audited_project(&entries, &[]));
    let mut ignored = Vec::new();
    let (mut table, used) = if !cfg.providers.is_empty() {
        let anchored = cfg
            .providers
            .iter()
            .map(|spec| {
                anchor_provider_spec(base_dir, spec, |name, directory| {
                    search.refuse_two_meanings(BOUNDS_PROVIDER_PREFIX, name.as_ref(), directory)
                })
                .map(PathBuf::from)
            })
            .collect::<Result<Vec<PathBuf>, String>>()?;
        load_bounds_providers(&anchored, &search)?
    } else if cfg.use_default_providers {
        ignored = search.ignored_defaults(BOUNDS_PROVIDER_PREFIX, &[]);
        load_bounds_providers(&[], &search)?
    } else {
        Default::default()
    };
    print!("{}", format_providers("array-bounds", &used));
    print!("{}", format_ignored(&ignored));

    if !cfg.contracts.is_empty() {
        let mut extra_sources = BTreeMap::new();
        for path in &cfg.contracts {
            let anchored = anchor_path(base_dir, path);
            let text = fs::read_to_string(&anchored).map_err(|err| {
                format!(
                    "pipeline stage `array-bounds`: failed to read contract `{}`: {err}",
                    anchored.display()
                )
            })?;
            extra_sources.insert(anchored.display().to_string(), text);
        }
        let extra = load_array_bounds_contracts(&extra_sources)?;
        table.extend(extra)?;
    }

    let selected_entries = partition_selected_entries(base_dir, manifest, &entries)?
        .map(|(required, _supplemental)| required);
    let report = crate::array_bounds_pass::run_for_entries(
        selected_entries.as_deref().unwrap_or(&entries),
        &table,
        cfg.show_unknown,
        verbose,
    )?;
    let elapsed_ms = started.elapsed().as_millis();
    let array_refinement = crate::array_bounds_pass::array_refinement_verdict(&report);
    let index_refinement = crate::array_bounds_pass::index_refinement_verdict(&report);
    let verdict = array_refinement.join(index_refinement);
    let mut metrics = json!({
        "checked_functions": report.checked_functions,
        "checked_arrays": report.checked_arrays,
        "checked_accesses": report.checked_accesses,
        "safe": report.safe_accesses,
        "unknown": report.unknown_accesses,
        "unsafe": report.unsafe_accesses,
        "providers": provider_rows(&used),
    });
    if !ignored.is_empty() {
        metrics["ignored_providers"] = ignored.iter().map(IgnoredLocation::to_json).collect();
    }

    Ok(StageOutcome {
        stage: "array-bounds".to_owned(),
        verdict,
        blocking: report.unsafe_accesses > 0,
        elapsed_ms,
        summary: format!(
            "array-bounds: verdict={} functions={} arrays={} accesses={} Safe={} Unknown={} Unsafe={} ({elapsed_ms} ms)",
            verdict.as_str(),
            report.checked_functions,
            report.checked_arrays,
            report.checked_accesses,
            report.safe_accesses,
            report.unknown_accesses,
            report.unsafe_accesses,
        ),
        metrics,
        verdict_elements: BTreeMap::from([
            (VerdictElementKind::ArrayRefinement, array_refinement),
            (VerdictElementKind::IndexRefinement, index_refinement),
        ]),
    })
}

/// Execute a loaded pipeline manifest and return its composed [`PipelineReport`].
pub fn run_pipeline(
    manifest_path: &Path,
    manifest: &PipelineManifest,
    stage_filter: &BTreeSet<String>,
    verbose: bool,
) -> Result<PipelineReport, String> {
    let started = Instant::now();
    let base_dir = manifest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let want = |name: &str| stage_filter.is_empty() || stage_filter.contains(name);

    let contracts_requested = want("contracts")
        && manifest
            .stages
            .contracts
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);
    let contract_union_requested = want("contract-union")
        && manifest
            .stages
            .contract_union
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);
    let parallel_races_requested = want("parallel-races")
        && manifest
            .stages
            .parallel_races
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);
    let array_bounds_requested = want("array-bounds")
        && manifest
            .stages
            .array_bounds
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);
    let value_overflow_requested = want("value-overflow")
        && manifest
            .stages
            .value_overflow
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);
    let event_concurrency_requested = want("event-concurrency")
        && manifest
            .stages
            .event_concurrency
            .as_ref()
            .is_some_and(|cfg| cfg.enabled);

    // Fail-closed initialization: every requested stage starts as `Unknown`
    // until it executes and discharges its obligations; unrequested stages stay
    // at the lattice identity (`Safe`) so they do not alter the join.
    let mut verdict_elements = VerdictElements {
        contracts: if contracts_requested || contract_union_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
        array_refinement: if array_bounds_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
        index_refinement: if array_bounds_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
        value_refinement: if value_overflow_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
        libevent_concurrency: if parallel_races_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
        event_concurrency: if event_concurrency_requested {
            PipelineVerdict::Unknown
        } else {
            PipelineVerdict::Safe
        },
    };

    let mut outcomes = Vec::new();
    let mut any_blocking = false;

    // Stage 1: Normal contract audit (`contracts`).
    if contracts_requested && let Some(cfg) = &manifest.stages.contracts {
        let outcome = run_contracts_stage(base_dir, cfg, verbose)?;
        verdict_elements.contracts = outcome
            .verdict_elements
            .get(&VerdictElementKind::Contracts)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown)
            .join(outcome.verdict);
        any_blocking |= outcome.blocking;
        let stop = manifest.fail_fast && outcome.blocking;
        outcomes.push(outcome);
        if stop {
            return Ok(build_report(
                manifest_path,
                manifest,
                verdict_elements,
                any_blocking,
                started.elapsed().as_millis(),
                outcomes,
            ));
        }
    }

    // Stage 1b: Fail-closed contract-union composition (`contract-union`).
    if contract_union_requested && let Some(cfg) = &manifest.stages.contract_union {
        let outcome = run_contract_union_stage(base_dir, cfg)?;
        let stage_verdict = outcome
            .verdict_elements
            .get(&VerdictElementKind::Contracts)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown)
            .join(outcome.verdict);
        verdict_elements.contracts = if contracts_requested {
            verdict_elements.contracts.join(stage_verdict)
        } else {
            stage_verdict
        };
        any_blocking |= outcome.blocking;
        outcomes.push(outcome);
    }

    // Stage 2: Parallel-races & async-signal-safety audit (`parallel-races`).
    if parallel_races_requested && let Some(cfg) = &manifest.stages.parallel_races {
        let outcome = run_parallel_races_stage(base_dir, manifest, cfg, verbose)?;
        verdict_elements.libevent_concurrency = outcome
            .verdict_elements
            .get(&VerdictElementKind::LibeventConcurrency)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown)
            .join(outcome.verdict);
        any_blocking |= outcome.blocking;
        let stop = manifest.fail_fast && outcome.blocking;
        outcomes.push(outcome);
        if stop {
            return Ok(build_report(
                manifest_path,
                manifest,
                verdict_elements,
                any_blocking,
                started.elapsed().as_millis(),
                outcomes,
            ));
        }
    }

    // Stage 3: Array-bounds refinement audit (`array-bounds`).
    if array_bounds_requested && let Some(cfg) = &manifest.stages.array_bounds {
        let outcome = run_array_bounds_stage(base_dir, manifest, cfg, verbose)?;
        verdict_elements.array_refinement = outcome
            .verdict_elements
            .get(&VerdictElementKind::ArrayRefinement)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown);
        verdict_elements.index_refinement = outcome
            .verdict_elements
            .get(&VerdictElementKind::IndexRefinement)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown);
        any_blocking |= outcome.blocking;
        outcomes.push(outcome);
    }

    // Stage 4: Value-overflow refinement audit (`value-overflow`).
    if value_overflow_requested && let Some(cfg) = &manifest.stages.value_overflow {
        let outcome = run_value_overflow_stage(base_dir, manifest, cfg, verbose)?;
        verdict_elements.value_refinement = outcome
            .verdict_elements
            .get(&VerdictElementKind::ValueRefinement)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown);
        any_blocking |= outcome.blocking;
        outcomes.push(outcome);
    }

    // Stage 5: Event-loop & coroutine concurrency refinement (`event-concurrency`).
    if event_concurrency_requested && let Some(cfg) = &manifest.stages.event_concurrency {
        let outcome = run_event_concurrency_stage(base_dir, manifest, cfg, verbose)?;
        verdict_elements.event_concurrency = outcome
            .verdict_elements
            .get(&VerdictElementKind::EventConcurrency)
            .copied()
            .unwrap_or(PipelineVerdict::Unknown);
        any_blocking |= outcome.blocking;
        outcomes.push(outcome);
    }

    // Fail-closed: refusing to emit `Safe` when zero stages ran.
    if outcomes.is_empty() {
        return Err(
            "pipeline: no enabled stages matched (enable at least one stage in the manifest)"
                .to_owned(),
        );
    }

    Ok(build_report(
        manifest_path,
        manifest,
        verdict_elements,
        any_blocking,
        started.elapsed().as_millis(),
        outcomes,
    ))
}

fn build_report(
    manifest_path: &Path,
    manifest: &PipelineManifest,
    verdict_elements: VerdictElements,
    blocking: bool,
    elapsed_ms: u128,
    stages: Vec<StageOutcome>,
) -> PipelineReport {
    let name = manifest.name.clone().unwrap_or_else(|| {
        manifest_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("pipeline")
            .to_owned()
    });
    let verdict = verdict_elements.composed();
    PipelineReport {
        schema: SCHEMA_V1.to_owned(),
        name,
        manifest: manifest_path.display().to_string(),
        verdict,
        verdict_elements,
        blocking,
        elapsed_ms,
        stages,
    }
}

/// Format a concise multi-stage pipeline summary.
#[must_use]
pub fn format_pipeline_summary(report: &PipelineReport) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "pipeline `{}`: verdict={} blocking={} stages={} elapsed={} ms",
        report.name,
        report.verdict.as_str(),
        report.blocking,
        report.stages.len(),
        report.elapsed_ms,
    );
    let _ = writeln!(
        out,
        "  elements: contracts={} array_refinement={} index_refinement={} value_refinement={} libevent_concurrency={} event_concurrency={}",
        report.verdict_elements.contracts.as_str(),
        report.verdict_elements.array_refinement.as_str(),
        report.verdict_elements.index_refinement.as_str(),
        report.verdict_elements.value_refinement.as_str(),
        report.verdict_elements.libevent_concurrency.as_str(),
        report.verdict_elements.event_concurrency.as_str(),
    );
    for stage in &report.stages {
        let _ = writeln!(
            out,
            "  - {} [verdict={} blocking={}] {}",
            stage.stage,
            stage.verdict.as_str(),
            stage.blocking,
            stage.summary,
        );
    }
    out
}

/// Standalone `quirin-audit pipeline` CLI entry point.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut manifest_path: Option<PathBuf> = None;
    let mut stage_filter: BTreeSet<String> = BTreeSet::new();
    let mut output_override: Option<PathBuf> = None;
    let mut show_unknown_override = false;
    let mut verbose = false;

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--stage" => {
                let Some(name) = arguments.get(i + 1) else {
                    eprintln!("pipeline: --stage requires a stage name");
                    eprintln!("usage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                if !matches!(
                    name.as_str(),
                    "contracts"
                        | "contract-union"
                        | "parallel-races"
                        | "array-bounds"
                        | "value-overflow"
                        | "event-concurrency"
                ) {
                    eprintln!(
                        "pipeline: unknown stage `{name}` (expected `contracts`, `contract-union`, `parallel-races`, `array-bounds`, `value-overflow`, or `event-concurrency`)"
                    );
                    return ExitCode::FAILURE;
                }
                stage_filter.insert(name.clone());
                i += 2;
            }
            "--output" => {
                let Some(path) = arguments.get(i + 1) else {
                    eprintln!("pipeline: --output requires a file path");
                    eprintln!("usage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                output_override = Some(PathBuf::from(path));
                i += 2;
            }
            "--show-unknown" => {
                show_unknown_override = true;
                i += 1;
            }
            "--verbose" => {
                verbose = true;
                i += 1;
            }
            "--help" | "-h" => {
                println!("usage: {USAGE}");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pipeline: unknown option `{other}`");
                eprintln!("usage: {USAGE}");
                return ExitCode::FAILURE;
            }
            other => {
                if manifest_path.is_some() {
                    eprintln!("pipeline: unexpected extra argument `{other}`");
                    eprintln!("usage: {USAGE}");
                    return ExitCode::FAILURE;
                }
                manifest_path = Some(PathBuf::from(other));
                i += 1;
            }
        }
    }

    let Some(manifest_path) = manifest_path else {
        eprintln!("pipeline: missing manifest path");
        eprintln!("usage: {USAGE}");
        return ExitCode::FAILURE;
    };

    let mut manifest = match load_manifest(&manifest_path) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    if show_unknown_override && let Some(ref mut bounds) = manifest.stages.array_bounds {
        bounds.show_unknown = true;
    }
    if show_unknown_override && let Some(ref mut overflow) = manifest.stages.value_overflow {
        overflow.show_unknown = true;
    }
    if show_unknown_override && let Some(ref mut ev_conc) = manifest.stages.event_concurrency {
        ev_conc.show_unknown = true;
    }

    let report = match run_pipeline(&manifest_path, &manifest, &stage_filter, verbose) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    print!("{}", format_pipeline_summary(&report));

    let base_dir = manifest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let output_path =
        output_override.or_else(|| manifest.output.as_deref().map(|p| anchor_path(base_dir, p)));
    if let Some(out_path) = output_path {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            eprintln!(
                "pipeline: failed to create output dir `{}`: {err}",
                parent.display()
            );
            return ExitCode::FAILURE;
        }
        match serde_json::to_string_pretty(&report) {
            Ok(json_text) => {
                if let Err(err) = fs::write(&out_path, format!("{json_text}\n")) {
                    eprintln!(
                        "pipeline: failed to write report `{}`: {err}",
                        out_path.display()
                    );
                    return ExitCode::FAILURE;
                }
            }
            Err(err) => {
                eprintln!("pipeline: failed to serialize report: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    if report.blocking {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qcore_pipeline_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn verdict_join_follows_four_value_lattice() {
        assert_eq!(
            PipelineVerdict::Safe.join(PipelineVerdict::Safe),
            PipelineVerdict::Safe
        );
        assert_eq!(
            PipelineVerdict::Safe.join(PipelineVerdict::Pending),
            PipelineVerdict::Pending
        );
        assert_eq!(
            PipelineVerdict::Pending.join(PipelineVerdict::Unknown),
            PipelineVerdict::Unknown
        );
        assert_eq!(
            PipelineVerdict::Unknown.join(PipelineVerdict::Unsafe),
            PipelineVerdict::Unsafe
        );
        assert_eq!(
            PipelineVerdict::Unsafe.join(PipelineVerdict::Safe),
            PipelineVerdict::Unsafe
        );
    }

    #[test]
    fn rejects_unknown_schema_and_unknown_fields_fail_closed() {
        let dir = temp_dir("bad_schema");
        let bad_schema = dir.join("bad.toml");
        fs::write(
            &bad_schema,
            r#"
schema = "quirin-audit-pipeline-v99"
[stages]
"#,
        )
        .unwrap();
        assert!(load_manifest(&bad_schema).is_err());

        let bad_field = dir.join("typo.json");
        fs::write(
            &bad_field,
            r#"{"schema":"quirin-audit-pipeline-v1","unknown_key":1,"stages":{}}"#,
        )
        .unwrap();
        assert!(load_manifest(&bad_field).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runs_toml_pipeline_with_parallel_races_and_array_bounds_and_writes_json_report() {
        let dir = temp_dir("ok_run");
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        fs::write(
            src_dir.join("clean.c"),
            r#"
void bounded_fill(void) {
    int arr[8];
    for (int i = 0; i < 8; i++) {
        arr[i] = i;
    }
}
"#,
        )
        .unwrap();

        let manifest_path = dir.join("pipeline.toml");
        fs::write(
            &manifest_path,
            r#"
schema = "quirin-audit-pipeline-v1"
name = "unit-safe-pipeline"
source_dirs = ["src"]
output = "out/report.json"

[stages.parallel_races]
enabled = true
use_default_providers = false

[stages.array_bounds]
enabled = true
use_default_providers = false
"#,
        )
        .unwrap();

        let code = main(vec![manifest_path.display().to_string()]);
        assert_eq!(code, ExitCode::SUCCESS);

        let report_raw = fs::read_to_string(dir.join("out/report.json")).unwrap();
        let report_json: Value = serde_json::from_str(&report_raw).unwrap();
        assert_eq!(report_json["schema"], SCHEMA_V1);
        assert_eq!(report_json["verdict"], "Safe");
        assert_eq!(report_json["blocking"], false);
        assert_eq!(report_json["stages"].as_array().unwrap().len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsafe_array_bounds_composes_unsafe_and_blocks_pipeline() {
        let dir = temp_dir("unsafe_run");
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        fs::write(
            src_dir.join("oob.c"),
            r#"
void oob(void) {
    char buf[4];
    buf[4] = '\0';
}
"#,
        )
        .unwrap();

        let manifest_path = dir.join("pipeline.json");
        fs::write(
            &manifest_path,
            r#"{
  "schema": "quirin-audit-pipeline-v1",
  "name": "unit-unsafe-pipeline",
  "source_dirs": ["src"],
  "stages": {
    "parallel_races": { "enabled": true, "use_default_providers": false },
    "array_bounds": { "enabled": true, "use_default_providers": false }
  }
}"#,
        )
        .unwrap();

        let manifest = load_manifest(&manifest_path).unwrap();
        let report = run_pipeline(&manifest_path, &manifest, &BTreeSet::new(), false).unwrap();
        assert_eq!(report.verdict, PipelineVerdict::Unsafe);
        assert!(report.blocking);
        assert_eq!(report.stages.len(), 2);
        assert_eq!(report.stages[0].verdict, PipelineVerdict::Safe);
        assert_eq!(report.stages[1].verdict, PipelineVerdict::Unsafe);

        // Stage filtering: running only parallel-races produces only 1 stage.
        let only_parallel = BTreeSet::from(["parallel-races".to_owned()]);
        let filtered = run_pipeline(&manifest_path, &manifest, &only_parallel, false).unwrap();
        assert_eq!(filtered.stages.len(), 1);
        assert_eq!(filtered.verdict, PipelineVerdict::Safe);
        assert_eq!(filtered.verdict_elements.composed(), filtered.verdict);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verdict_elements_compose_monotonically_across_all_four_value_combinations() {
        let all = [
            PipelineVerdict::Safe,
            PipelineVerdict::Pending,
            PipelineVerdict::Unknown,
            PipelineVerdict::Unsafe,
        ];
        for &c in &all {
            for &a in &all {
                for &i in &all {
                    for &l in &all {
                        let elements = VerdictElements {
                            contracts: c,
                            array_refinement: a,
                            index_refinement: i,
                            value_refinement: PipelineVerdict::Safe,
                            libevent_concurrency: l,
                            event_concurrency: PipelineVerdict::Safe,
                        };
                        let expected = c.max(a).max(i).max(l);
                        let composed = elements.composed();
                        assert_eq!(composed, expected);

                        // Monotonicity: raising any single element never lowers `composed()`.
                        for &higher in &all {
                            if higher >= c {
                                let raised = VerdictElements {
                                    contracts: higher,
                                    ..elements
                                };
                                assert!(raised.composed() >= composed);
                            }
                            if higher >= a {
                                let raised = VerdictElements {
                                    array_refinement: higher,
                                    ..elements
                                };
                                assert!(raised.composed() >= composed);
                            }
                            if higher >= i {
                                let raised = VerdictElements {
                                    index_refinement: higher,
                                    ..elements
                                };
                                assert!(raised.composed() >= composed);
                            }
                            if higher >= l {
                                let raised = VerdictElements {
                                    libevent_concurrency: higher,
                                    ..elements
                                };
                                assert!(raised.composed() >= composed);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn any_single_non_safe_element_prevents_safe_composition() {
        let non_safe = [
            PipelineVerdict::Pending,
            PipelineVerdict::Unknown,
            PipelineVerdict::Unsafe,
        ];
        for &v in &non_safe {
            let cases = [
                VerdictElements {
                    contracts: v,
                    array_refinement: PipelineVerdict::Safe,
                    index_refinement: PipelineVerdict::Safe,
                    value_refinement: PipelineVerdict::Safe,
                    libevent_concurrency: PipelineVerdict::Safe,
                    event_concurrency: PipelineVerdict::Safe,
                },
                VerdictElements {
                    contracts: PipelineVerdict::Safe,
                    array_refinement: v,
                    index_refinement: PipelineVerdict::Safe,
                    value_refinement: PipelineVerdict::Safe,
                    libevent_concurrency: PipelineVerdict::Safe,
                    event_concurrency: PipelineVerdict::Safe,
                },
                VerdictElements {
                    contracts: PipelineVerdict::Safe,
                    array_refinement: PipelineVerdict::Safe,
                    index_refinement: v,
                    value_refinement: PipelineVerdict::Safe,
                    libevent_concurrency: PipelineVerdict::Safe,
                    event_concurrency: PipelineVerdict::Safe,
                },
                VerdictElements {
                    contracts: PipelineVerdict::Safe,
                    array_refinement: PipelineVerdict::Safe,
                    index_refinement: PipelineVerdict::Safe,
                    value_refinement: v,
                    libevent_concurrency: PipelineVerdict::Safe,
                    event_concurrency: PipelineVerdict::Safe,
                },
                VerdictElements {
                    contracts: PipelineVerdict::Safe,
                    array_refinement: PipelineVerdict::Safe,
                    index_refinement: PipelineVerdict::Safe,
                    value_refinement: PipelineVerdict::Safe,
                    libevent_concurrency: v,
                    event_concurrency: PipelineVerdict::Safe,
                },
                VerdictElements {
                    contracts: PipelineVerdict::Safe,
                    array_refinement: PipelineVerdict::Safe,
                    index_refinement: PipelineVerdict::Safe,
                    value_refinement: PipelineVerdict::Safe,
                    libevent_concurrency: PipelineVerdict::Safe,
                    event_concurrency: v,
                },
            ];
            for elements in cases {
                assert_ne!(elements.composed(), PipelineVerdict::Safe);
                assert_eq!(elements.composed(), v);
            }
        }
    }

    #[test]
    fn element_verdict_derivation_is_fail_closed_for_bounds_and_parallel_reports() {
        use qcore_c_gateway::array_bounds::ArrayBoundsReport;
        use qcore_c_gateway::parallel_race::{
            ParallelAuditReport, ParallelDiagnostic, ParallelDiagnosticKind,
        };

        let safe_bounds = ArrayBoundsReport {
            verdict: RefinementVerdict::Safe,
            checked_functions: 1,
            checked_arrays: 1,
            checked_accesses: 2,
            safe_accesses: 2,
            unknown_accesses: 0,
            unsafe_accesses: 0,
            diagnostics: Vec::new(),
            function_verdicts: BTreeMap::new(),
        };
        assert_eq!(
            crate::array_bounds_pass::array_refinement_verdict(&safe_bounds),
            PipelineVerdict::Safe
        );
        assert_eq!(
            crate::array_bounds_pass::index_refinement_verdict(&safe_bounds),
            PipelineVerdict::Safe
        );

        let unknown_bounds = ArrayBoundsReport {
            verdict: RefinementVerdict::Unknown,
            unknown_accesses: 1,
            ..safe_bounds.clone()
        };
        assert_eq!(
            crate::array_bounds_pass::array_refinement_verdict(&unknown_bounds),
            PipelineVerdict::Unknown
        );
        assert_eq!(
            crate::array_bounds_pass::index_refinement_verdict(&unknown_bounds),
            PipelineVerdict::Unknown
        );

        let unsafe_bounds = ArrayBoundsReport {
            verdict: RefinementVerdict::Unsafe,
            unknown_accesses: 1,
            unsafe_accesses: 1,
            ..safe_bounds
        };
        assert_eq!(
            crate::array_bounds_pass::array_refinement_verdict(&unsafe_bounds),
            PipelineVerdict::Unsafe
        );
        assert_eq!(
            crate::array_bounds_pass::index_refinement_verdict(&unsafe_bounds),
            PipelineVerdict::Unsafe
        );

        let safe_parallel = ParallelAuditReport {
            verdict: ParallelVerdict::Safe,
            worker_entries: BTreeSet::new(),
            checked_functions: 1,
            diagnostics: Vec::new(),
        };
        assert_eq!(
            crate::parallel_race_pass::libevent_concurrency_verdict(&safe_parallel),
            PipelineVerdict::Safe
        );

        let unknown_parallel = ParallelAuditReport {
            verdict: ParallelVerdict::Unknown,
            worker_entries: BTreeSet::new(),
            checked_functions: 1,
            diagnostics: vec![ParallelDiagnostic {
                function: "worker".into(),
                unit_path: "worker.c".into(),
                line: 10,
                verdict: ParallelVerdict::Unknown,
                severity: None,
                kind: ParallelDiagnosticKind::Unmodeled {
                    reason: "unmodeled callback".into(),
                },
            }],
        };
        assert_eq!(
            crate::parallel_race_pass::libevent_concurrency_verdict(&unknown_parallel),
            PipelineVerdict::Unknown
        );

        let unsafe_parallel = ParallelAuditReport {
            verdict: ParallelVerdict::Unsafe,
            worker_entries: BTreeSet::new(),
            checked_functions: 1,
            diagnostics: vec![ParallelDiagnostic {
                function: "worker".into(),
                unit_path: "worker.c".into(),
                line: 12,
                verdict: ParallelVerdict::Unsafe,
                severity: Some(UnsafeSeverity::High),
                kind: ParallelDiagnosticKind::FreeBeforeJoin {
                    target: "ctx".into(),
                },
            }],
        };
        assert_eq!(
            crate::parallel_race_pass::libevent_concurrency_verdict(&unsafe_parallel),
            PipelineVerdict::Unsafe
        );
    }

    #[test]
    fn pipeline_report_serializes_verdict_elements_and_preserves_existing_fields() {
        let dir = temp_dir("serialize_elements");
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        fs::write(
            src_dir.join("unknown_idx.c"),
            r#"
int read_at(int idx) {
    int arr[4] = {0, 1, 2, 3};
    return arr[idx];
}
"#,
        )
        .unwrap();

        let manifest_path = dir.join("pipeline.json");
        fs::write(
            &manifest_path,
            r#"{
  "schema": "quirin-audit-pipeline-v1",
  "name": "unit-unknown-elements",
  "source_dirs": ["src"],
  "stages": {
    "parallel_races": { "enabled": true, "use_default_providers": false },
    "array_bounds": { "enabled": true, "use_default_providers": false }
  }
}"#,
        )
        .unwrap();

        let manifest = load_manifest(&manifest_path).unwrap();
        let report = run_pipeline(&manifest_path, &manifest, &BTreeSet::new(), false).unwrap();

        assert_eq!(report.verdict, PipelineVerdict::Unknown);
        assert_eq!(report.verdict_elements.composed(), report.verdict);
        assert_eq!(report.verdict_elements.contracts, PipelineVerdict::Safe);
        assert_eq!(
            report.verdict_elements.libevent_concurrency,
            PipelineVerdict::Safe
        );
        assert_eq!(
            report.verdict_elements.array_refinement,
            PipelineVerdict::Unknown
        );
        assert_eq!(
            report.verdict_elements.index_refinement,
            PipelineVerdict::Unknown
        );
        assert!(!report.blocking);

        let json_val: Value = serde_json::to_value(&report).unwrap();
        // Existing top-level fields preserved.
        assert_eq!(json_val["schema"], SCHEMA_V1);
        assert_eq!(json_val["name"], "unit-unknown-elements");
        assert!(json_val["manifest"].is_string());
        assert_eq!(json_val["verdict"], "Unknown");
        assert_eq!(json_val["blocking"], false);
        assert!(json_val["elapsed_ms"].is_u64());
        // New structured verdict_elements serialized cleanly.
        assert_eq!(json_val["verdict_elements"]["contracts"], "Safe");
        assert_eq!(json_val["verdict_elements"]["array_refinement"], "Unknown");
        assert_eq!(json_val["verdict_elements"]["index_refinement"], "Unknown");
        assert_eq!(json_val["verdict_elements"]["libevent_concurrency"], "Safe");
        // Stage-level verdict_elements serialized cleanly alongside existing fields.
        let stages = json_val["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0]["stage"], "parallel-races");
        assert_eq!(stages[0]["verdict"], "Safe");
        assert_eq!(stages[0]["verdict_elements"]["LibeventConcurrency"], "Safe");
        assert_eq!(stages[1]["stage"], "array-bounds");
        assert_eq!(stages[1]["verdict"], "Unknown");
        assert_eq!(stages[1]["verdict_elements"]["ArrayRefinement"], "Unknown");
        assert_eq!(stages[1]["verdict_elements"]["IndexRefinement"], "Unknown");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn contract_union_stage_composes_safe_for_compatible_multi_file_custody() {
        let dir = temp_dir("contract_union_safe");
        let contracts_dir = dir.join("contracts");
        fs::create_dir_all(&contracts_dir).unwrap();
        fs::write(
            contracts_dir.join("base.qv"),
            r#"module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap();
        fs::write(
            contracts_dir.join("events.qv"),
            r#"module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap();

        let manifest_path = dir.join("pipeline.toml");
        fs::write(
            &manifest_path,
            r#"
schema = "quirin-audit-pipeline-v1"
name = "unit-contract-union-safe"

[stages.contract_union]
enabled = true
contract_files = ["contracts/base.qv", "contracts/events.qv"]
"#,
        )
        .unwrap();

        let manifest = load_manifest(&manifest_path).unwrap();
        let report = run_pipeline(&manifest_path, &manifest, &BTreeSet::new(), false).unwrap();

        assert_eq!(report.verdict, PipelineVerdict::Safe);
        assert_eq!(report.verdict_elements.contracts, PipelineVerdict::Safe);
        assert_eq!(report.verdict_elements.composed(), PipelineVerdict::Safe);
        assert!(!report.blocking);
        assert_eq!(report.stages.len(), 1);
        assert_eq!(report.stages[0].stage, "contract-union");
        assert_eq!(report.stages[0].verdict, PipelineVerdict::Safe);
        assert!(!report.stages[0].blocking);
        assert_eq!(report.stages[0].metrics["total_functions"], 1);
        assert_eq!(report.stages[0].metrics["unioned_functions"], 1);
        assert_eq!(report.stages[0].metrics["conflicts"], 0);
        assert_eq!(
            report.stages[0]
                .verdict_elements
                .get(&VerdictElementKind::Contracts),
            Some(&PipelineVerdict::Safe)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn contract_union_stage_composes_unknown_fail_closed_on_conflict() {
        let dir = temp_dir("contract_union_conflict");
        let contracts_dir = dir.join("contracts");
        fs::create_dir_all(&contracts_dir).unwrap();
        fs::write(
            contracts_dir.join("base.qv"),
            r#"module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap();
        fs::write(
            contracts_dir.join("conflict.qv"),
            r#"module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_released(owner, nonnull);
    ensures normal resource_return_none();
};
"#,
        )
        .unwrap();

        let manifest_path = dir.join("pipeline.toml");
        fs::write(
            &manifest_path,
            r#"
schema = "quirin-audit-pipeline-v1"
name = "unit-contract-union-conflict"

[stages.contract_union]
contract_files = ["contracts/base.qv", "contracts/conflict.qv"]
"#,
        )
        .unwrap();

        let manifest = load_manifest(&manifest_path).unwrap();
        let report = run_pipeline(&manifest_path, &manifest, &BTreeSet::new(), false).unwrap();

        assert_eq!(report.verdict, PipelineVerdict::Unknown);
        assert_eq!(report.verdict_elements.contracts, PipelineVerdict::Unknown);
        assert_eq!(report.verdict_elements.composed(), PipelineVerdict::Unknown);
        assert!(!report.blocking);
        assert_eq!(report.stages.len(), 1);
        assert_eq!(report.stages[0].stage, "contract-union");
        assert_eq!(report.stages[0].verdict, PipelineVerdict::Unknown);
        assert!(!report.stages[0].blocking);
        assert_eq!(report.stages[0].metrics["conflicts"], 1);
        assert_eq!(
            report.stages[0]
                .verdict_elements
                .get(&VerdictElementKind::Contracts),
            Some(&PipelineVerdict::Unknown)
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
