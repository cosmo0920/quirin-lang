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
    ParallelAuditReport, ParallelDiagnosticKind, ParallelVerdict, analyze_c_units_parallel,
};
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};
use qcore_schemas::contract::ResourceContracts;

use crate::compile_db::CompileEntry;

/// Usage string for `quirin-audit parallel-races`.
pub const USAGE: &str = "quirin-audit parallel-races (--source-dir DIR | --compile-database FILE) [--contracts FILE.qv ...] [--verbose]";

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
    combined.extend(loaded)?;
    Ok(Some(combined))
}

/// Run the parallel-race audit across `entries` using `table` and print a
/// concise report to stdout/stderr.
pub fn run_for_entries(
    entries: &[CompileEntry],
    table: &ParallelContractTable,
    verbose: bool,
) -> Result<ParallelAuditReport, String> {
    let started = std::time::Instant::now();
    let mut units = Vec::with_capacity(entries.len());
    for entry in entries {
        let source = fs::read_to_string(&entry.file).map_err(|err| {
            format!(
                "parallel-races: failed to read `{}`: {err}",
                entry.file.display()
            )
        })?;
        units.push((entry.file.display().to_string(), source));
    }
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
    println!(
        "parallel-races: verdict={:?} workers={} checked_functions={} diagnostics={}",
        report.verdict,
        report.worker_entries.len(),
        report.checked_functions,
        report.diagnostics.len(),
    );
    for diag in &report.diagnostics {
        let detail = match &diag.kind {
            ParallelDiagnosticKind::UnguardedAccess {
                field,
                required_lock,
                kind,
            } => format!("unguarded {kind:?} of `{field}` (requires lock `{required_lock}`)"),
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
            ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                signal_name,
                callee,
                call_chain,
            } => format!(
                "signal handler for `{signal_name}` reaches async-signal-unsafe `{callee}` via {} (re-entrant lock deadlock hazard)",
                call_chain.join(" -> ")
            ),
            ParallelDiagnosticKind::Unmodeled { reason } => reason.clone(),
        };
        println!(
            "  {:?} {}::{} ({}:{}): {}",
            diag.verdict, diag.unit_path, diag.function, diag.unit_path, diag.line, detail
        );
    }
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

fn collect_c_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("parallel-races: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("parallel-races: dir entry error: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_c_files_recursive(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("c") {
            out.push(path);
        }
    }
    Ok(())
}

/// Standalone `quirin-audit parallel-races` entry point.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut source_dir: Option<PathBuf> = None;
    let mut compile_db: Option<PathBuf> = None;
    let mut contract_files: Vec<PathBuf> = Vec::new();
    let mut verbose = false;
    let mut i = 0usize;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--source-dir" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--source-dir requires a directory\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                source_dir = Some(PathBuf::from(val));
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
            "--contracts" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--contracts requires a .qv file\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                contract_files.push(PathBuf::from(val));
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
    if source_dir.is_none() && compile_db.is_none() {
        eprintln!("expected --source-dir DIR or --compile-database FILE\nusage: {USAGE}");
        return ExitCode::FAILURE;
    }

    let mut table = match builtin_parallel_contracts() {
        Ok(t) => t,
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

    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(dir) = &source_dir
        && let Err(err) = collect_c_files_recursive(dir, &mut files)
    {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    if let Some(db) = &compile_db {
        let db_text = match fs::read_to_string(db) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("parallel-races: failed to read `{}`: {err}", db.display());
                return ExitCode::FAILURE;
            }
        };
        match crate::compile_db::compile_entries(&db_text) {
            Ok(entries) => {
                for entry in entries {
                    files.push(entry.file);
                }
            }
            Err(err) => {
                eprintln!("parallel-races: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    files.sort();
    files.dedup();

    let entries: Vec<CompileEntry> = files
        .into_iter()
        .map(|file| CompileEntry {
            directory: PathBuf::new(),
            file,
            command: String::new(),
        })
        .collect();
    match run_for_entries(&entries, &table, verbose) {
        Ok(report) if unsafe_count(&report) == 0 => ExitCode::SUCCESS,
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
}
