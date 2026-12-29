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

//! Parallel-race audit pass (`c.parallel.race.v1`) for `quirin-audit`.
//!
//! Activated when either:
//! 1. The user passes `--parallel-races` on `quirin-audit current` or
//!    `quirin-audit prepare --run`, OR
//! 2. Any loaded contract module carries `#import std.contract.parallel;`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::parallel_race::{
    ParallelAuditReport, ParallelDiagnosticKind, ParallelVerdict, UnsafeSeverity,
    analyze_c_units_parallel,
};
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, builtin_parallel_providers,
    load_parallel_contracts, load_parallel_providers_from, parallel_provider_search,
};
use qcore_schemas::contract::ResourceContracts;

use crate::array_bounds_pass::format_providers;
use crate::compile_db::CompileEntry;
use crate::pipeline::PipelineVerdict;

/// Usage string for `quirin-audit parallel-races`.
pub const USAGE: &str = "quirin-audit parallel-races (--source-dir DIR ... | --compile-database FILE) [--parallel-provider NAME_OR_DIR ...] [--contracts FILE.qv ...] [--fail-on-severity low|medium|high|critical] [--verbose]";

/// Derive the `LibeventConcurrency` four-value verdict from a [`ParallelAuditReport`].
///
/// Fail-closed (`Safe < Pending < Unknown < Unsafe`): preserves `report.verdict`
/// independently of any CI severity threshold and joins against diagnostic counts
/// so `Unsafe` or `Unknown` findings can never be lowered to `Safe`.
#[must_use]
pub fn libevent_concurrency_verdict(report: &ParallelAuditReport) -> PipelineVerdict {
    let counts = report.severity_breakdown();
    let from_counts = if counts.total_unsafe > 0 {
        PipelineVerdict::Unsafe
    } else if counts.unknown > 0 {
        PipelineVerdict::Unknown
    } else {
        PipelineVerdict::Safe
    };
    PipelineVerdict::from(report.verdict).join(from_counts)
}

/// Resolve the active [`ParallelContractTable`] when enabled either by
/// `--parallel-races` (`explicit_flag`) or by `#import std.contract.parallel;`
/// in `contracts`. Returns `Ok(None)` when neither trigger is active.
pub fn resolve_parallel_contracts(
    contracts: &ResourceContracts,
    explicit_flag: bool,
) -> Result<Option<ParallelContractTable>, String> {
    let loaded = load_parallel_contracts(contracts.source_assumptions())?;
    if !explicit_flag && !loaded.enabled_by_import {
        return Ok(None);
    }
    let mut combined = builtin_parallel_contracts()?;
    print!(
        "{}",
        format_providers("parallel-races", &builtin_parallel_providers())
    );
    combined.extend(loaded)?;
    Ok(Some(combined))
}

/// Format a [`ParallelAuditReport`] with severity breakdown and per-diagnostic
/// details. Preserves `verdict` independently of any CI severity threshold.
#[must_use]
pub fn format_parallel_report(report: &ParallelAuditReport) -> String {
    use std::fmt::Write;
    let counts = report.severity_breakdown();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "parallel-races: verdict={:?} workers={} checked_functions={} diagnostics={}",
        report.verdict,
        report.worker_entries.len(),
        report.checked_functions,
        report.diagnostics.len(),
    );
    let _ = writeln!(out, "  Unsafe:       {}", counts.total_unsafe);
    let _ = writeln!(out, "    Critical:   {}", counts.critical);
    let _ = writeln!(out, "    High:       {}", counts.high);
    let _ = writeln!(out, "    Medium:     {}", counts.medium);
    let _ = writeln!(out, "    Low:        {}", counts.low);
    if counts.unclassified > 0 {
        let _ = writeln!(out, "    Unclassified: {}", counts.unclassified);
    }
    let _ = writeln!(out, "  Unknown:      {}", counts.unknown);

    for diag in &report.diagnostics {
        match &diag.kind {
            ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                signal_name,
                callee,
                call_chain,
                terminal_crash_path,
            } => {
                let sev = diag.severity.map_or("Unclassified", UnsafeSeverity::as_str);
                let is_fatal_crash = *terminal_crash_path
                    && qcore_c_gateway::parallel_race::is_fatal_crash_signal(signal_name);
                let context_tag = if is_fatal_crash {
                    "fatal_signal"
                } else {
                    "operational_signal"
                };
                let risk = if is_fatal_crash {
                    "re-entrant lock deadlock during crash reporting"
                } else {
                    "re-entrant lock deadlock hazard"
                };
                let _ = writeln!(
                    out,
                    "  {:?} [{sev}] [{context_tag}] {}:{}",
                    diag.verdict, diag.unit_path, diag.line
                );
                let _ = writeln!(out, "    signal: {signal_name}");
                let _ = writeln!(out, "    callee: {callee}");
                let _ = writeln!(out, "    via: {}", call_chain.join(" -> "));
                let _ = writeln!(out, "    risk: {risk}");
            }
            ParallelDiagnosticKind::Unmodeled { reason } => {
                let _ = writeln!(
                    out,
                    "  {:?} {}::{} ({}:{}): {}",
                    diag.verdict, diag.unit_path, diag.function, diag.unit_path, diag.line, reason
                );
            }
            other => {
                let detail = match other {
                    ParallelDiagnosticKind::UnguardedAccess {
                        field,
                        required_lock,
                        kind,
                    } => {
                        format!("unguarded {kind:?} of `{field}` (requires lock `{required_lock}`)")
                    }
                    ParallelDiagnosticKind::ImmutableWrite { field } => {
                        format!("write to immutable field `{field}` on concurrent path")
                    }
                    ParallelDiagnosticKind::ConfinedMasterAccess { field, kind } => {
                        format!("master {kind:?} of thread-confined field `{field}` before join")
                    }
                    ParallelDiagnosticKind::FreeBeforeJoin { target } => {
                        format!("release of `{target}` before checked worker join")
                    }
                    ParallelDiagnosticKind::UnsynchronizedRace {
                        field,
                        other_function,
                        other_line,
                    } => format!(
                        "unsynchronized concurrent access to `{field}` (conflicts with {other_function}:{other_line})"
                    ),
                    ParallelDiagnosticKind::ConditionalSingleThreadRace {
                        field,
                        other_function,
                        other_line,
                        single_threaded_function,
                    } => format!(
                        "conditional single-thread race on `{field}` (conflicts with {other_function}:{other_line}; requires single-threaded execution of `{single_threaded_function}`)"
                    ),
                    ParallelDiagnosticKind::DetachedThreadUnsynchronizedWrite {
                        field,
                        spawner,
                    } => format!(
                        "detached thread performs unsynchronized write to `{field}` (spawned by {spawner})"
                    ),
                    ParallelDiagnosticKind::GlobalMutexReinit { mutex } => format!(
                        "non-main re-initialization of file-scope mutex `{mutex}` via `pthread_mutex_init`"
                    ),
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall { .. }
                    | ParallelDiagnosticKind::Unmodeled { .. } => unreachable!(),
                };
                let sev = diag.severity.map_or("Unclassified", UnsafeSeverity::as_str);
                let _ = writeln!(
                    out,
                    "  {:?} [{sev}] {}::{} ({}:{}): {}",
                    diag.verdict, diag.unit_path, diag.function, diag.unit_path, diag.line, detail
                );
            }
        }
    }
    out
}

/// Run the parallel-race audit across `entries` using `table` and print a
/// severity-aware report to stdout/stderr.
pub fn run_for_entries(
    entries: &[CompileEntry],
    table: &ParallelContractTable,
    verbose: bool,
) -> Result<ParallelAuditReport, String> {
    run_for_entries_with_supplemental(entries, &[], table, verbose)
}

/// Like [`run_for_entries`], keeping `required` (selected) units strict while
/// skipping `supplemental` (unselected) units that fail preprocessing.
pub fn run_for_entries_with_supplemental(
    required: &[CompileEntry],
    supplemental: &[CompileEntry],
    table: &ParallelContractTable,
    verbose: bool,
) -> Result<ParallelAuditReport, String> {
    let started = std::time::Instant::now();
    let units = crate::compile_db::load_c_units_for_audit_with_supplemental(
        required,
        supplemental,
        "parallel-races",
        verbose,
    )?;
    let report = analyze_c_units_parallel(&units, table);
    if verbose {
        eprintln!(
            "[parallel-races] complete in {} ms: verdict={:?} workers={} checked_functions={} diagnostics={}",
            started.elapsed().as_millis(),
            report.verdict,
            report.worker_entries.len(),
            report.checked_functions,
            report.diagnostics.len(),
        );
    }
    print!("{}", format_parallel_report(&report));
    Ok(report)
}

/// Number of `Unsafe` findings in a [`ParallelAuditReport`].
#[must_use]
pub fn unsafe_count(report: &ParallelAuditReport) -> usize {
    report
        .diagnostics
        .iter()
        .filter(|d| d.verdict == ParallelVerdict::Unsafe)
        .count()
}

/// Number of `Unsafe` findings that block CI at `threshold`.
/// Unclassified `Unsafe` findings always block.
#[must_use]
pub fn blocking_unsafe_count(report: &ParallelAuditReport, threshold: UnsafeSeverity) -> usize {
    report.blocking_unsafe_count(threshold)
}

fn collect_c_files_recursive(
    dir: &Path,
    verbose: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("parallel-races: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("parallel-races: dir entry error: {err}"))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|err| {
            format!(
                "parallel-races: file type error for `{}`: {err}",
                path.display()
            )
        })?;
        if file_type.is_symlink() {
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("c") {
                out.push(path);
            } else if verbose && path.extension().and_then(|e| e.to_str()) == Some("c") {
                eprintln!(
                    "[parallel-races] skipping broken symlink `{}`",
                    path.display()
                );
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

/// Standalone `quirin-audit parallel-races` entry point.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut source_dirs: Vec<PathBuf> = Vec::new();
    let mut compile_db: Option<PathBuf> = None;
    let mut parallel_providers: Vec<String> = Vec::new();
    let mut contract_files: Vec<PathBuf> = Vec::new();
    let mut fail_on_severity: Option<UnsafeSeverity> = None;
    let mut verbose = false;
    let mut i = 0usize;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--source-dir" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--source-dir requires a directory\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                source_dirs.push(PathBuf::from(val));
                i += 2;
            }
            "--compile-database" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--compile-database requires a file\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                compile_db = Some(PathBuf::from(val));
                i += 2;
            }
            "--parallel-provider" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!(
                        "--parallel-provider requires a provider name or crate directory\nusage: {USAGE}"
                    );
                    return ExitCode::FAILURE;
                };
                parallel_providers.push(val.clone());
                i += 2;
            }
            "--contracts" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--contracts requires a .qv file\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                contract_files.push(PathBuf::from(val));
                i += 2;
            }
            "--fail-on-severity" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!(
                        "--fail-on-severity requires a level (low|medium|high|critical)\nusage: {USAGE}"
                    );
                    return ExitCode::FAILURE;
                };
                if fail_on_severity.is_some() {
                    eprintln!("--fail-on-severity is given twice\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                }
                match UnsafeSeverity::parse_cli(val) {
                    Ok(level) => fail_on_severity = Some(level),
                    Err(err) => {
                        eprintln!("parallel-races: {err}\nusage: {USAGE}");
                        return ExitCode::FAILURE;
                    }
                }
                i += 2;
            }
            "--verbose" | "-v" => {
                verbose = true;
                i += 1;
            }
            other => {
                eprintln!("unknown argument `{other}`\nusage: {USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    if source_dirs.is_empty() && compile_db.is_none() {
        eprintln!("expected --source-dir DIR or --compile-database FILE\nusage: {USAGE}");
        return ExitCode::FAILURE;
    }

    let loaded = if parallel_providers.is_empty() {
        builtin_parallel_contracts().map(|table| (table, builtin_parallel_providers()))
    } else {
        load_parallel_providers_from(&parallel_providers, &parallel_provider_search())
    };
    let mut table = match loaded {
        Ok((table, used)) => {
            print!("{}", format_providers("parallel-races", &used));
            table
        }
        Err(err) => {
            eprintln!("parallel-races: {err}");
            return ExitCode::FAILURE;
        }
    };
    if !contract_files.is_empty() {
        let mut extra_sources = BTreeMap::new();
        for path in &contract_files {
            match fs::read_to_string(path) {
                Ok(src) => {
                    extra_sources.insert(path.display().to_string(), src);
                }
                Err(err) => {
                    eprintln!("parallel-races: failed to read `{}`: {err}", path.display());
                    return ExitCode::FAILURE;
                }
            }
        }
        match load_parallel_contracts(&extra_sources).and_then(|t| table.extend(t)) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("parallel-races: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    let mut entries: Vec<CompileEntry> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(db) = &compile_db {
        let db_text = match fs::read_to_string(db) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("parallel-races: failed to read `{}`: {err}", db.display());
                return ExitCode::FAILURE;
            }
        };
        match crate::compile_db::compile_entries(&db_text) {
            Ok(db_entries) => {
                for entry in db_entries {
                    if entry.file.extension().and_then(|e| e.to_str()) == Some("c")
                        && seen.insert(entry.file.clone())
                    {
                        entries.push(entry);
                    }
                }
            }
            Err(err) => {
                eprintln!("parallel-races: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in &source_dirs {
        if let Err(err) = collect_c_files_recursive(dir, verbose, &mut files) {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    }
    files.sort();
    for file in files {
        if seen.insert(file.clone()) {
            entries.push(CompileEntry {
                directory: PathBuf::new(),
                file,
                command: String::new(),
            });
        }
    }
    let threshold = fail_on_severity.unwrap_or(UnsafeSeverity::Low);
    match run_for_entries(&entries, &table, verbose) {
        Ok(report) if blocking_unsafe_count(&report, threshold) == 0 => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn resolves_when_explicit_flag_is_set_or_when_module_is_imported() {
        let empty = ResourceContracts::default();
        assert!(resolve_parallel_contracts(&empty, false).unwrap().is_none());
        let explicit = resolve_parallel_contracts(&empty, true)
            .unwrap()
            .expect("--parallel-races must activate builtin parallel contracts");
        assert_eq!(explicit.spawn_of("pthread_create"), Some((2, 3, Some(0))));
        assert_eq!(
            explicit.spawn_of("flb_worker_create"),
            Some((0, 1, Some(2)))
        );

        let imported_src = r#"
module contract;
#import std.contract.parallel;

extern fn my_worker(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
};
"#;
        let table = load_parallel_contracts(&BTreeMap::from([(
            "my_worker.qv".to_owned(),
            imported_src.to_owned(),
        )]))
        .unwrap();
        assert!(table.enabled_by_import);
    }

    #[test]
    fn severity_thresholds_and_report_formatting_preserve_verdict_and_block_unclassified() {
        use qcore_c_gateway::parallel_race::ParallelDiagnostic;
        use std::collections::BTreeSet;

        let medium_only = ParallelAuditReport {
            verdict: ParallelVerdict::Unsafe,
            worker_entries: BTreeSet::new(),
            checked_functions: 1,
            diagnostics: vec![ParallelDiagnostic {
                function: "flb_signal_handler".into(),
                unit_path: "fluent-bit.c".into(),
                line: 681,
                verdict: ParallelVerdict::Unsafe,
                severity: Some(UnsafeSeverity::Medium),
                kind: ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                    signal_name: "SIGSEGV".into(),
                    callee: "localtime".into(),
                    call_chain: vec![
                        "flb_signal_handler".into(),
                        "flb_signal_handler_status_line".into(),
                    ],
                    terminal_crash_path: true,
                },
            }],
        };

        // Default threshold (Low) blocks all Unsafe.
        assert_eq!(blocking_unsafe_count(&medium_only, UnsafeSeverity::Low), 1);
        assert_eq!(
            blocking_unsafe_count(&medium_only, UnsafeSeverity::Medium),
            1
        );
        // High threshold does not block Medium, while verdict stays Unsafe.
        assert_eq!(blocking_unsafe_count(&medium_only, UnsafeSeverity::High), 0);
        assert_eq!(
            blocking_unsafe_count(&medium_only, UnsafeSeverity::Critical),
            0
        );
        assert_eq!(medium_only.verdict, ParallelVerdict::Unsafe);

        let formatted = format_parallel_report(&medium_only);
        assert!(formatted.contains("verdict=Unsafe"));
        assert!(formatted.contains("Unsafe [Medium] [fatal_signal] fluent-bit.c:681"));
        assert!(formatted.contains("signal: SIGSEGV"));
        assert!(formatted.contains("callee: localtime"));
        assert!(formatted.contains("via: flb_signal_handler -> flb_signal_handler_status_line"));
        assert!(formatted.contains("risk: re-entrant lock deadlock during crash reporting"));
        assert!(formatted.contains("Medium:     1"));
        assert!(formatted.contains("High:       0"));

        // Unclassified Unsafe (severity == None) ALWAYS blocks, even at Critical.
        let unclassified = ParallelAuditReport {
            verdict: ParallelVerdict::Unsafe,
            worker_entries: BTreeSet::new(),
            checked_functions: 1,
            diagnostics: vec![ParallelDiagnostic {
                function: "flb_input_thread_instance_init".into(),
                unit_path: "flb_input_thread.c".into(),
                line: 672,
                verdict: ParallelVerdict::Unsafe,
                severity: None,
                kind: ParallelDiagnosticKind::FreeBeforeJoin {
                    target: "thi".into(),
                },
            }],
        };
        assert_eq!(
            blocking_unsafe_count(&unclassified, UnsafeSeverity::Critical),
            1
        );
        assert_eq!(
            blocking_unsafe_count(&unclassified, UnsafeSeverity::High),
            1
        );
    }
}
