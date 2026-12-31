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

//! Linker-like two-stage CLI for `quirin-audit`:
//!
//! 1. `quirin-audit extract --out-dir DIR [--compile-db PATH] [FILE.c...]`
//!    Extracts each translation unit one-by-one into content-addressed binary
//!    `.qc` function fragments (`postcard` container) and compact binary unit
//!    manifests, immediately dropping each TU's Clang AST and preprocessed text
//!    before advancing to the next TU.
//! 2. `quirin-audit link-audit --fragments-dir DIR [--contracts MANIFEST] [--link-map PATH] [--report PATH]`
//!    Reads only the binary manifests to build an SCC call-graph plan, audits
//!    one SCC at a time (loading and immediately dropping only that SCC's `.qc`
//!    fragments), and performs surgical caller-only relinking when a body
//!    refutes its declared contract.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::fragment_link_facts::LinkUnitFacts;
use qcore_c_gateway::fragment_symbol_link::undefined_after_link;
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, extract_prepared_unit, extract_prepared_unit_with_facts,
    extract_source_unit,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, link_audit_with_context, link_context_from_manifests,
    link_context_with_derived_standing,
};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CSourceInput, LegacyFunctionScope,
    prepare_translation_unit, unit_target,
};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

use serde::{Deserialize, Serialize};

use crate::compile_db::{CompileEntry, compile_entries, compiler_options};

pub const EXTRACT_USAGE: &str = "quirin-audit extract --out-dir DIR [--compile-db PATH] [--unit-request PATH] [--contracts MANIFEST] [--jobs N] [--verbose] [FILE.c...]";
pub const LINK_AUDIT_USAGE: &str = "quirin-audit link-audit --fragments-dir DIR [--contracts MANIFEST] [--link-map PATH | --link-resolution PATH] [--report PATH] [--enforce-link-standing] [--list-undefined] [--undefined-out PATH] [--partial-link PATH] [--cross-module-pointers] [--cross-module-pointers-out PATH] [--verbose]";
pub const CLEAR_CACHE_USAGE: &str =
    "quirin-audit clear-cache (--fragments-dir DIR | --output DIR) [--verdicts-only]";

/// Request payload for an isolated single-TU worker process spawned by
/// `quirin-audit current --function-linker` / `prepare --run --jobs N`.
#[derive(Debug, Serialize, Deserialize)]
pub struct UnitExtractRequest {
    pub unit_label: String,
    pub file: PathBuf,
    pub directory: PathBuf,
    pub command: String,
    pub task_digest: String,
    pub contracts_file: Option<PathBuf>,
    /// Serialized [`crate::user_plugins::PluginLinks`] when user-crate checker
    /// bindings are active for this run.
    #[serde(default)]
    pub plugin_links_file: Option<PathBuf>,
    /// Expected SHA-256 of the compact worker `plugin_links_file` bytes when
    /// the coordinator wrote a worker-stripped payload.
    #[serde(default)]
    pub worker_plugin_links_sha256: Option<String>,
    /// Card LINKER-SYNC-CENSUS: serialized
    /// [`qcore_c_gateway::sync_run_facts::RunSyncFacts`] when the `10p`/`10q`
    /// sync pre-pass produced facts for this run.
    #[serde(default)]
    pub sync_facts_file: Option<PathBuf>,
    /// Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): the standard
    /// route's per-unit context; with it the worker extracts under the gate.
    #[serde(default)]
    pub parity: Option<crate::linker_parity::UnitParityContext>,
    /// Card LINKER-RUN-MEMBER-FACTS (rule 12n): postcard-encoded
    /// [`qcore_c_gateway::member_run_facts::RunMemberFacts`] computed once for
    /// the run and shared with isolated workers.
    #[serde(default)]
    pub member_facts_file: Option<PathBuf>,
    /// Content-addressed `.qm` binary file holding compact worker member facts
    /// (with `lifetime_source` stripped and `RunEvidence` precomputed).
    #[serde(default)]
    pub worker_member_facts_qm_file: Option<PathBuf>,
    /// Expected SHA-256 of the `.qm` binary file bytes.
    #[serde(default)]
    pub worker_member_facts_qm_sha256: Option<String>,
}

/// Compact one-line JSON receipt printed by an isolated single-TU worker.
#[derive(Debug, Serialize, Deserialize)]
pub struct UnitExtractReceipt {
    pub manifest_id: String,
    pub function_count: usize,
    pub total_fragment_bytes: u64,
}

pub fn main_extract(args: Vec<String>) -> ExitCode {
    match run_extract(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("quirin-audit extract: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn main_link_audit(args: Vec<String>) -> ExitCode {
    match run_link_audit(&args) {
        Ok(report) => {
            if report.verdict == Verdict::Safe {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("quirin-audit link-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn main_clear_cache(args: Vec<String>) -> ExitCode {
    match run_clear_cache(&args) {
        Ok((dir, summary)) => {
            println!(
                "clear-cache: cleared {} (verdicts={} manifests={} objects={} unit_index={} temp={})",
                dir.display(),
                summary.verdict_files,
                summary.manifest_files,
                summary.object_files,
                summary.unit_index_files,
                summary.temp_files,
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quirin-audit clear-cache: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn run_clear_cache(
    args: &[String],
) -> Result<
    (
        PathBuf,
        qcore_c_gateway::function_fragment::ClearCacheSummary,
    ),
    String,
> {
    let mut fragments_dir: Option<PathBuf> = None;
    let mut output_dir: Option<PathBuf> = None;
    let mut verdicts_only = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--fragments-dir" => {
                i += 1;
                let value = args.get(i).ok_or_else(|| {
                    format!("--fragments-dir requires a path\n{CLEAR_CACHE_USAGE}")
                })?;
                if fragments_dir.replace(PathBuf::from(value)).is_some() {
                    return Err("--fragments-dir is given twice".into());
                }
            }
            "--output" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| format!("--output requires a path\n{CLEAR_CACHE_USAGE}"))?;
                if output_dir.replace(PathBuf::from(value)).is_some() {
                    return Err("--output is given twice".into());
                }
            }
            "--verdicts-only" => {
                verdicts_only = true;
            }
            other => {
                return Err(format!("unknown argument `{other}`\n{CLEAR_CACHE_USAGE}"));
            }
        }
        i += 1;
    }

    let target = match (fragments_dir, output_dir) {
        (Some(dir), None) => dir,
        (None, Some(out)) => out.join("function-fragments"),
        (Some(_), Some(_)) => {
            return Err(format!(
                "specify either --fragments-dir or --output, not both\n{CLEAR_CACHE_USAGE}"
            ));
        }
        (None, None) => {
            return Err(format!(
                "--fragments-dir or --output is required\n{CLEAR_CACHE_USAGE}"
            ));
        }
    };

    if !target.exists() {
        return Err(format!(
            "fragment cache directory does not exist: {}",
            target.display()
        ));
    }

    let store = BinaryFragmentStore::new(&target, MAX_OBJECT_BYTES)?;
    let summary = if verdicts_only {
        store.clear_verdict_cache()?
    } else {
        store.clear_all()?
    };
    Ok((target, summary))
}

pub fn run_extract(args: &[String]) -> Result<(), String> {
    let mut out_dir: Option<PathBuf> = None;
    let mut compile_db: Option<PathBuf> = None;
    let mut unit_request: Option<PathBuf> = None;
    let mut contracts_path: Option<PathBuf> = None;
    let mut jobs: usize = 1;
    let mut verbose = false;
    let mut files: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" => {
                i += 1;
                out_dir = Some(PathBuf::from(
                    args.get(i).ok_or("--out-dir requires a path")?,
                ));
            }
            "--compile-db" => {
                i += 1;
                compile_db = Some(PathBuf::from(
                    args.get(i).ok_or("--compile-db requires a path")?,
                ));
            }
            "--unit-request" => {
                i += 1;
                unit_request = Some(PathBuf::from(
                    args.get(i).ok_or("--unit-request requires a path")?,
                ));
            }
            "--contracts" => {
                i += 1;
                contracts_path = Some(PathBuf::from(
                    args.get(i).ok_or("--contracts requires a path")?,
                ));
            }
            "--jobs" => {
                i += 1;
                let text = args.get(i).ok_or("--jobs requires a positive integer")?;
                jobs = crate::parallel::resolve_jobs(Some(text))?;
            }
            "--verbose" | "-v" => {
                verbose = true;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}`\nusage: {EXTRACT_USAGE}"));
            }
            file => files.push(PathBuf::from(file)),
        }
        i += 1;
    }

    let out_dir = out_dir.ok_or_else(|| format!("missing --out-dir\nusage: {EXTRACT_USAGE}"))?;
    if let Some(req_path) = unit_request {
        return run_isolated_unit_extract(&out_dir, &req_path);
    }
    if compile_db.is_none() && files.is_empty() {
        return Err(format!(
            "provide --compile-db PATH or at least one C source file\nusage: {EXTRACT_USAGE}"
        ));
    }

    let contracts = load_contracts(contracts_path.as_deref())?;
    let store = BinaryFragmentStore::new(&out_dir, MAX_OBJECT_BYTES)?;

    let mut total_units = 0usize;
    let mut total_functions = 0usize;
    let mut total_bytes = 0u64;

    if let Some(db_path) = compile_db {
        let db_text =
            fs::read_to_string(&db_path).map_err(|e| format!("{}: {e}", db_path.display()))?;
        let entries = compile_entries(&db_text)?;
        crate::parallel::run_ordered(
            entries,
            jobs,
            None,
            |entry| -> Result<(String, usize, u64), String> {
                let source = fs::read_to_string(&entry.file)
                    .map_err(|e| format!("{}: {e}", entry.file.display()))?;
                let opts = compiler_options(&entry)?;
                let spelled = entry.file.to_string_lossy().into_owned();
                let task_digest = qcore_schemas::sha256_hex(
                    format!(
                        "{}\0{}\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}",
                        spelled,
                        entry.directory.display(),
                        opts.dialect,
                        opts.include_paths,
                        opts.definitions,
                        opts.preprocessor_options,
                        unit_target(&opts.preprocessor_options),
                    )
                    .as_bytes(),
                );
                let unit = C11TranslationUnit {
                    source: &source,
                    include_paths: opts.include_paths,
                    definitions: opts.definitions,
                    preprocessor_options: opts.preprocessor_options,
                    dialect: opts.dialect,
                    input: CSourceInput::DeclaredFile {
                        spelled: spelled.clone(),
                        directory: entry.directory.clone(),
                    },
                    function_scope: LegacyFunctionScope::MainSourceDefinitions,
                };
                let prepared = prepare_translation_unit(&unit);
                let receipt = extract_prepared_unit(
                    &store,
                    prepared,
                    spelled.clone(),
                    task_digest,
                    &contracts,
                )?;
                drop(source);
                Ok((
                    spelled,
                    receipt.function_count,
                    receipt.total_fragment_bytes,
                ))
            },
            |outcome| {
                let (spelled, fn_count, bytes) = outcome?;
                if verbose {
                    eprintln!(
                        "[extract] {spelled}: {fn_count} function(s), {bytes} binary .qc byte(s)"
                    );
                }
                total_units += 1;
                total_functions += fn_count;
                total_bytes = total_bytes.saturating_add(bytes);
                Ok::<(), String>(())
            },
        )?;
    }

    crate::parallel::run_ordered(
        files,
        jobs,
        None,
        |file| -> Result<(String, usize, u64), String> {
            let source =
                fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let label = file.to_string_lossy().into_owned();
            let receipt = extract_source_unit(
                &store,
                label.clone(),
                label.clone(),
                &source,
                CCompilerDialect::C11,
                &contracts,
            )?;
            drop(source);
            Ok((label, receipt.function_count, receipt.total_fragment_bytes))
        },
        |outcome| {
            let (label, fn_count, bytes) = outcome?;
            if verbose {
                eprintln!("[extract] {label}: {fn_count} function(s), {bytes} binary .qc byte(s)");
            }
            total_units += 1;
            total_functions += fn_count;
            total_bytes = total_bytes.saturating_add(bytes);
            Ok::<(), String>(())
        },
    )?;

    println!(
        "extracted {total_units} unit(s), {total_functions} function fragment(s), {total_bytes} binary .qc byte(s) into {}",
        out_dir.display()
    );
    Ok(())
}

pub fn run_link_audit(args: &[String]) -> Result<LinkAuditReport, String> {
    let mut fragments_dir: Option<PathBuf> = None;
    let mut contracts_path: Option<PathBuf> = None;
    let mut link_map_path: Option<PathBuf> = None;
    let mut link_resolution_path: Option<PathBuf> = None;
    let mut report_path: Option<PathBuf> = None;
    let mut enforce_link_standing_flag = false;
    let mut list_undefined = false;
    let mut undefined_out_path: Option<PathBuf> = None;
    let mut partial_link_path: Option<PathBuf> = None;
    let mut cross_module_pointers = false;
    let mut cross_module_pointers_out_path: Option<PathBuf> = None;
    let mut verbose = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--fragments-dir" => {
                i += 1;
                fragments_dir = Some(PathBuf::from(
                    args.get(i).ok_or("--fragments-dir requires a path")?,
                ));
            }
            "--contracts" => {
                i += 1;
                contracts_path = Some(PathBuf::from(
                    args.get(i).ok_or("--contracts requires a path")?,
                ));
            }
            "--link-map" => {
                i += 1;
                link_map_path = Some(PathBuf::from(
                    args.get(i).ok_or("--link-map requires a path")?,
                ));
            }
            "--link-resolution" => {
                i += 1;
                link_resolution_path = Some(PathBuf::from(
                    args.get(i).ok_or("--link-resolution requires a path")?,
                ));
            }
            "--report" => {
                i += 1;
                report_path = Some(PathBuf::from(
                    args.get(i).ok_or("--report requires a path")?,
                ));
            }
            "--enforce-link-standing" => {
                enforce_link_standing_flag = true;
            }
            "--list-undefined" => {
                list_undefined = true;
            }
            "--undefined-out" => {
                i += 1;
                undefined_out_path = Some(PathBuf::from(
                    args.get(i).ok_or("--undefined-out requires a path")?,
                ));
            }
            "--partial-link" => {
                i += 1;
                partial_link_path = Some(PathBuf::from(
                    args.get(i).ok_or("--partial-link requires a path")?,
                ));
            }
            "--cross-module-pointers" => {
                cross_module_pointers = true;
            }
            "--cross-module-pointers-out" => {
                i += 1;
                cross_module_pointers_out_path = Some(PathBuf::from(
                    args.get(i)
                        .ok_or("--cross-module-pointers-out requires a path")?,
                ));
            }
            "--verbose" | "-v" => {
                verbose = true;
            }
            other => {
                return Err(format!(
                    "unknown argument `{other}`\nusage: {LINK_AUDIT_USAGE}"
                ));
            }
        }
        i += 1;
    }

    if link_map_path.is_some() && link_resolution_path.is_some() {
        return Err(format!(
            "specify either --link-map or --link-resolution, not both\nusage: {LINK_AUDIT_USAGE}"
        ));
    }

    let fragments_dir = fragments_dir
        .ok_or_else(|| format!("missing --fragments-dir\nusage: {LINK_AUDIT_USAGE}"))?;
    let store = BinaryFragmentStore::new(&fragments_dir, MAX_OBJECT_BYTES)?;
    let manifest_ids = store.list_manifests()?;
    if manifest_ids.is_empty() {
        return Err(format!(
            "no binary .qc unit manifests found under {}",
            fragments_dir.display()
        ));
    }

    let mut manifests = Vec::with_capacity(manifest_ids.len());
    for id in &manifest_ids {
        manifests.push(store.read_manifest(id)?);
    }

    let contracts = load_contracts(contracts_path.as_deref())?;
    let (premise, ctx) = if let Some(ref res_path) = link_resolution_path {
        let resolution = crate::cross_unit_links::DerivedResolution::load(res_path)?;
        let (premise, derived_standing) = resolution.derive_for_manifests(&manifests);
        let ctx = link_context_with_derived_standing(&manifests, derived_standing);
        (premise, ctx)
    } else {
        let premise = load_link_premise(link_map_path.as_deref())?;
        let enforce_link_standing = enforce_link_standing_flag || !premise.homes.is_empty();
        let ctx = link_context_from_manifests(&manifests, enforce_link_standing);
        (premise, ctx)
    };
    if verbose {
        eprintln!(
            "[link-audit] loaded {} binary manifest(s) from {}",
            manifests.len(),
            fragments_dir.display()
        );
    }
    let mut report =
        link_audit_with_context(&store, &manifests, &contracts, &premise, &ctx, verbose)?;
    let undefined = undefined_after_link(&manifests, &contracts, &premise, &ctx);
    if verbose {
        eprintln!(
            "[link-audit] {} symbol(s) stay undefined, {} linked; {} use site(s): {} with a named obligation, {} unattributed; open causes: {:?}",
            undefined.undefined.len(),
            undefined.linked.len(),
            undefined.sites.total,
            undefined.sites.with_obligation,
            undefined.sites.unattributed,
            undefined.open_tables,
        );
    }
    report.undefined_symbols = Some(undefined);
    if verbose {
        eprintln!(
            "[link-audit] audited {} function(s) across {} SCC(s) (peak_loaded_fragments={}, total_loads={}, relinked_components={}, relinked_functions={}, refuted={})",
            report.stats.function_count,
            report.stats.component_count,
            report.stats.peak_loaded_fragments,
            report.stats.total_fragment_loads,
            report.stats.relinked_components,
            report.stats.relinked_functions,
            report.refuted_contracts.len(),
        );
        if !report.cross_unit_link_refusals.is_empty() {
            let refusal_count: usize = report.cross_unit_link_refusals.values().map(Vec::len).sum();
            eprintln!(
                "[link-audit] cross-unit link standing refusals: {} refusal(s) across {} caller(s)",
                refusal_count,
                report.cross_unit_link_refusals.len(),
            );
        }
    }

    let report_path = report_path.unwrap_or_else(|| fragments_dir.join("audit-result.json"));
    crate::function_audit::publish_step(&report, &report_path, None, None, verbose)?;

    if list_undefined || undefined_out_path.is_some() {
        let undefined_report = crate::cross_module_link_cli::collect_undefined_symbols(&manifests);
        if list_undefined {
            print!(
                "{}",
                crate::cross_module_link_cli::format_undefined_symbols_summary(&undefined_report)
            );
        }
        if let Some(ref out_path) = undefined_out_path {
            crate::cross_module_link_cli::write_undefined_symbols_report(
                out_path,
                &undefined_report,
            )?;
        }
    }

    if let Some(ref partial_path) = partial_link_path {
        let base_verdicts: BTreeMap<String, Verdict> = report
            .functions
            .iter()
            .map(|(name, fv)| (name.clone(), fv.verdict))
            .collect();
        let partial_obj =
            crate::cross_module_link_cli::partial_link_manifests(&manifests, &base_verdicts);
        crate::cross_module_link_cli::write_partial_link_object(partial_path, &partial_obj)?;
    }

    let ptr_opts = crate::cross_module_link_cli::CrossModulePointerLinkOptions {
        enabled: cross_module_pointers,
        runtime_plugins_present: false,
    };
    if let Some(ptr_report) =
        crate::cross_module_link_cli::run_cross_module_pointer_link(&ptr_opts, &manifests, None)
    {
        let out_path = cross_module_pointers_out_path
            .unwrap_or_else(|| fragments_dir.join("cross-module-pointers.json"));
        crate::cross_module_link_cli::write_cross_module_pointers_report(&out_path, &ptr_report)?;
    }

    Ok(report)
}

fn load_contracts(path: Option<&Path>) -> Result<ResourceContracts, String> {
    let Some(path) = path else {
        return Ok(ResourceContracts::default());
    };
    qcore_contract::contract_loader::load_resource_contract_manifest(path)
}

fn load_link_premise(path: Option<&Path>) -> Result<ExternalLinkPremise, String> {
    let Some(path) = path else {
        return Ok(ExternalLinkPremise::default());
    };
    let map = crate::cross_unit_links::LinkMap::load(path)?;
    let mut homes = BTreeMap::new();
    for symbol in map.requested() {
        if let Some(home) = map.home_for(&symbol) {
            homes.insert(symbol, home.to_owned());
        }
    }
    Ok(ExternalLinkPremise {
        premise: map.premise,
        homes,
    })
}

fn run_isolated_unit_extract(out_dir: &Path, req_path: &Path) -> Result<(), String> {
    let bytes = fs::read(req_path).map_err(|e| format!("{}: {e}", req_path.display()))?;
    let request: UnitExtractRequest =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", req_path.display()))?;
    let contracts = match &request.contracts_file {
        Some(path) => {
            let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            serde_json::from_slice::<ResourceContracts>(&raw)
                .map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => ResourceContracts::default(),
    };
    let plugin_links = match (
        &request.plugin_links_file,
        &request.worker_plugin_links_sha256,
    ) {
        (Some(path), Some(expected_sha256)) => {
            let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if qcore_schemas::sha256_hex(&raw) != *expected_sha256 {
                return Err(format!(
                    "{}: worker plugin_links digest mismatch",
                    path.display()
                ));
            }
            let parsed = crate::user_plugins::PluginLinks::from_json_bytes(&raw)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            drop(raw);
            crate::linker_parity::WorkerPluginLinksInput::Verified(std::sync::Arc::new(parsed))
        }
        (Some(path), None) => {
            let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let parsed = crate::user_plugins::PluginLinks::from_json_bytes(&raw)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            drop(raw);
            crate::linker_parity::WorkerPluginLinksInput::Full(Some(std::sync::Arc::new(parsed)))
        }
        (None, Some(_)) => {
            return Err("worker_plugin_links_sha256 set without plugin_links_file".into());
        }
        (None, None) => crate::linker_parity::WorkerPluginLinksInput::Full(None),
    };
    let member_facts = match (
        &request.worker_member_facts_qm_file,
        &request.worker_member_facts_qm_sha256,
        &request.member_facts_file,
    ) {
        (Some(path), Some(expected_sha256), _) => {
            let bundle = crate::linker_parity::read_worker_member_facts_qm(path, expected_sha256)?;
            crate::linker_parity::WorkerMemberFactsInput::Precomputed {
                facts: std::sync::Arc::new(bundle.facts),
                lifetime_evidence: bundle.lifetime_evidence,
            }
        }
        (Some(_), None, _) => {
            return Err(
                "worker_member_facts_qm_file set without worker_member_facts_qm_sha256".into(),
            );
        }
        (None, Some(_), _) => {
            return Err(
                "worker_member_facts_qm_sha256 set without worker_member_facts_qm_file".into(),
            );
        }
        (None, None, Some(path)) => {
            let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (facts, trailing): (qcore_c_gateway::member_run_facts::RunMemberFacts, &[u8]) =
                postcard::take_from_bytes(&raw)
                    .map_err(|e| format!("{}: member_facts decode: {e}", path.display()))?;
            if !trailing.is_empty() {
                return Err(format!(
                    "{}: member_facts payload has {} trailing byte(s)",
                    path.display(),
                    trailing.len()
                ));
            }
            drop(raw);
            crate::linker_parity::WorkerMemberFactsInput::Full(Some(std::sync::Arc::new(facts)))
        }
        (None, None, None) => crate::linker_parity::WorkerMemberFactsInput::Full(None),
    };
    let sync_facts = match &request.sync_facts_file {
        Some(path) => {
            let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(std::sync::Arc::new(
                serde_json::from_slice::<qcore_c_gateway::sync_run_facts::RunSyncFacts>(&raw)
                    .map_err(|e| format!("{}: {e}", path.display()))?,
            ))
        }
        None => None,
    };
    let entry = CompileEntry {
        directory: request.directory,
        command: request.command,
        file: request.file,
    };
    let source =
        fs::read_to_string(&entry.file).map_err(|e| format!("{}: {e}", entry.file.display()))?;
    let store = BinaryFragmentStore::new(out_dir, MAX_OBJECT_BYTES)?;
    if let Some(parity) = &request.parity {
        // Rule 110: the standard route's own adapter and input transport.
        let opts = crate::compile_db::compiler_options(&entry)?;
        let unit = C11TranslationUnit {
            source: &source,
            include_paths: opts.include_paths,
            definitions: opts.definitions,
            preprocessor_options: opts.preprocessor_options,
            dialect: opts.dialect,
            input: opts.input,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
        };
        let receipt = crate::linker_parity::extract_gated_with_worker_inputs(
            &store,
            &entry,
            &unit,
            request.unit_label,
            request.task_digest,
            &contracts,
            parity,
            plugin_links,
            member_facts,
            sync_facts,
        )?;
        drop(source);
        return print_receipt(&receipt);
    }
    let compat_member_facts = match member_facts {
        crate::linker_parity::WorkerMemberFactsInput::Full(facts) => facts,
        crate::linker_parity::WorkerMemberFactsInput::Precomputed { facts, .. } => Some(facts),
    };
    let facts = compatibility_link_facts(&entry);
    let opts = crate::compile_db::compiler_options_compatibility(&entry)?;
    let spelled = entry.file.to_string_lossy().into_owned();
    let unit = C11TranslationUnit {
        source: &source,
        include_paths: opts.include_paths,
        definitions: opts.definitions,
        preprocessor_options: opts.preprocessor_options,
        dialect: opts.dialect,
        input: CSourceInput::DeclaredFile {
            spelled,
            directory: entry.directory,
        },
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
    };
    let prepared = prepare_translation_unit(&unit);
    let receipt = qcore_c_gateway::member_run_facts::scoped(compat_member_facts, || {
        extract_prepared_unit_with_facts(
            &store,
            prepared,
            request.unit_label,
            request.task_digest,
            &contracts,
            facts,
        )
    })?;
    drop(source);
    print_receipt(&receipt)
}

/// The compatibility adapter drops the options it does not know, so the
/// prepared unit cannot say which target and configuration its command names.
/// They are read from the whole command, and are unknown when that cannot be
/// read or names another target than the default the unit is analysed for.
fn compatibility_link_facts(entry: &CompileEntry) -> LinkUnitFacts {
    match compiler_options(entry) {
        Ok(opts) if unit_target(&opts.preprocessor_options) == unit_target(&[]) => {
            LinkUnitFacts::read(opts.dialect, &opts.definitions, &opts.preprocessor_options)
        }
        _ => LinkUnitFacts::default(),
    }
}

fn print_receipt(
    receipt: &qcore_c_gateway::function_fragment::ExtractionReceipt,
) -> Result<(), String> {
    let summary = UnitExtractReceipt {
        manifest_id: receipt.manifest_id.as_str().to_owned(),
        function_count: receipt.function_count,
        total_fragment_bytes: receipt.total_fragment_bytes,
    };
    println!(
        "{}",
        serde_json::to_string(&summary).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_temp_dir(label: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("qcore-audit-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The compatibility worker analyses for the frontend's default target
    /// whatever the command says, so only that target is stated.
    #[test]
    fn a_compatibility_unit_states_no_target_it_was_not_analysed_for() {
        let facts = |options: &[&str]| {
            let command = format!("clang -std=c17 {} -c a.c", options.join(" "));
            compatibility_link_facts(&CompileEntry {
                directory: std::env::temp_dir(),
                command,
                file: std::env::temp_dir().join("a.c"),
            })
        };
        assert_eq!(facts(&[]).target, unit_target(&[]));
        assert_eq!(facts(&["--an-option-nobody-reads"]).target, None);
        for triple in ["x86_64-pc-linux-gnu", "x86_64-pc-windows-msvc"] {
            let target = facts(&[&format!("--target={triple}")]).target;
            assert!(target.is_none() || target == unit_target(&[]), "{triple}");
        }
    }

    #[test]
    fn clear_cache_clears_all_by_default_and_verdicts_only_with_flag() {
        let root = unique_temp_dir("clear-cache");
        let fragments = root.join("function-fragments");
        for sub in ["verdicts", "manifests", "objects", "unit-index"] {
            fs::create_dir_all(fragments.join(sub)).unwrap();
        }
        fs::write(fragments.join("verdicts/a.qc"), b"v1").unwrap();
        fs::write(fragments.join("verdicts/b.qc"), b"v2").unwrap();
        fs::write(fragments.join("verdicts/keep.txt"), b"keep").unwrap();
        fs::write(fragments.join("manifests/m.qc"), b"m1").unwrap();
        fs::write(fragments.join("objects/o.qc"), b"o1").unwrap();
        fs::write(fragments.join("unit-index/u.qc"), b"u1").unwrap();
        fs::write(fragments.join("run-contracts-1.json"), b"{}").unwrap();
        fs::write(fragments.join("tmp-req-1-0.json"), b"{}").unwrap();
        fs::write(fragments.join("unrelated.json"), b"{}").unwrap();

        let args_verdicts = vec![
            "--output".to_owned(),
            root.to_string_lossy().into_owned(),
            "--verdicts-only".to_owned(),
        ];
        let (target, summary) = run_clear_cache(&args_verdicts).unwrap();
        assert_eq!(target, fragments);
        assert_eq!(summary.verdict_files, 2);
        assert_eq!(summary.manifest_files, 0);
        assert_eq!(summary.object_files, 0);
        assert_eq!(summary.unit_index_files, 0);
        assert_eq!(summary.temp_files, 0);
        assert!(!fragments.join("verdicts/a.qc").exists());
        assert!(!fragments.join("verdicts/b.qc").exists());
        assert!(fragments.join("verdicts/keep.txt").exists());
        assert!(fragments.join("manifests/m.qc").exists());
        assert!(fragments.join("objects/o.qc").exists());
        assert!(fragments.join("unit-index/u.qc").exists());

        let args_all = vec![
            "--fragments-dir".to_owned(),
            fragments.to_string_lossy().into_owned(),
        ];
        let (_, summary_all) = run_clear_cache(&args_all).unwrap();
        assert_eq!(summary_all.verdict_files, 0);
        assert_eq!(summary_all.manifest_files, 1);
        assert_eq!(summary_all.object_files, 1);
        assert_eq!(summary_all.unit_index_files, 1);
        assert_eq!(summary_all.temp_files, 2);
        assert!(!fragments.join("manifests/m.qc").exists());
        assert!(!fragments.join("objects/o.qc").exists());
        assert!(!fragments.join("unit-index/u.qc").exists());
        assert!(!fragments.join("run-contracts-1.json").exists());
        assert!(!fragments.join("tmp-req-1-0.json").exists());
        assert!(fragments.join("unrelated.json").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clear_cache_rejects_missing_conflicting_or_nonexistent_dirs() {
        assert!(run_clear_cache(&[]).is_err());
        assert!(
            run_clear_cache(&[
                "--fragments-dir".into(),
                "/tmp/a".into(),
                "--output".into(),
                "/tmp/b".into()
            ])
            .is_err()
        );
        assert!(
            run_clear_cache(&[
                "--fragments-dir".into(),
                "/nonexistent/path/for/quirin-clear-cache".into()
            ])
            .is_err()
        );
    }
}
