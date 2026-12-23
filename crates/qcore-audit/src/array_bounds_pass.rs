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

//! Standalone array-bounds refinement audit pass (`c.array.refinement.v1`) for
//! `quirin-audit array-bounds`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::array_bounds::{
    ArrayBoundsReport, RefinementVerdict, analyze_c_units_array_bounds_with_contracts,
};
use qcore_contract::array_bounds_contract::{
    ArrayBoundsContractTable, load_array_bounds_contracts, load_array_bounds_provider_dir,
    load_default_bounds_providers,
};
use qcore_schemas::contract::ResourceContracts;

use crate::compile_db::CompileEntry;

/// Usage string for `quirin-audit array-bounds`.
pub const USAGE: &str = "quirin-audit array-bounds (--source-dir DIR ... | --compile-database FILE) [--bounds-provider DIR ...] [--contracts FILE.qv ...] [--show-unknown] [--verbose]";

/// Resolve the active [`ArrayBoundsContractTable`] when enabled either by
/// `--array-bounds` (`explicit_flag`) or by `#import std.contract.bounds;` in
/// `contracts`. When `load_defaults` is true, loads external
/// `providers/quirin-bounds-provider-*` directories from disk first.
/// Returns `Ok(None)` when neither trigger is active.
pub fn resolve_array_bounds_contracts(
    contracts: &ResourceContracts,
    explicit_flag: bool,
    load_defaults: bool,
) -> Result<Option<ArrayBoundsContractTable>, String> {
    let loaded = load_array_bounds_contracts(contracts.source_assumptions())?;
    if !explicit_flag && !loaded.enabled_by_import {
        return Ok(None);
    }
    let mut combined = if load_defaults {
        load_default_bounds_providers()?
    } else {
        ArrayBoundsContractTable::default()
    };
    combined.extend(loaded)?;
    Ok(Some(combined))
}

/// Format an [`ArrayBoundsReport`] with full verdict/count summary (always
/// keeping `Unknown` in the denominator) and diagnostic details.
#[must_use]
pub fn format_array_bounds_report(report: &ArrayBoundsReport, show_unknown: bool) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "array-bounds: verdict={:?} functions={} arrays={} accesses={} Safe={} Unknown={} Unsafe={}",
        report.verdict,
        report.checked_functions,
        report.checked_arrays,
        report.checked_accesses,
        report.safe_accesses,
        report.unknown_accesses,
        report.unsafe_accesses,
    );
    for diag in &report.diagnostics {
        if diag.verdict == RefinementVerdict::Unknown && !show_unknown {
            continue;
        }
        let _ = writeln!(
            out,
            "  {:?} {}::{} ({}:{}): {}",
            diag.verdict, diag.unit_path, diag.function, diag.unit_path, diag.line, diag.reason
        );
    }
    out
}

/// Run the array-bounds refinement audit across `entries` using `table`.
pub fn run_for_entries(
    entries: &[CompileEntry],
    table: &ArrayBoundsContractTable,
    show_unknown: bool,
    verbose: bool,
) -> Result<ArrayBoundsReport, String> {
    let started = std::time::Instant::now();
    let mut units = Vec::with_capacity(entries.len());
    for entry in entries {
        let bytes = fs::read(&entry.file).map_err(|err| {
            format!(
                "array-bounds: failed to read `{}`: {err}",
                entry.file.display()
            )
        })?;
        let source = String::from_utf8_lossy(&bytes).into_owned();
        units.push((entry.file.display().to_string(), source));
    }
    let report = analyze_c_units_array_bounds_with_contracts(&units, table);
    if verbose {
        eprintln!(
            "[array-bounds] complete in {} ms: verdict={:?} functions={} arrays={} accesses={} Safe={} Unknown={} Unsafe={}",
            started.elapsed().as_millis(),
            report.verdict,
            report.checked_functions,
            report.checked_arrays,
            report.checked_accesses,
            report.safe_accesses,
            report.unknown_accesses,
            report.unsafe_accesses,
        );
    }
    print!("{}", format_array_bounds_report(&report, show_unknown));
    Ok(report)
}

fn collect_c_files_recursive(
    dir: &Path,
    verbose: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("array-bounds: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("array-bounds: dir entry error: {err}"))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|err| {
            format!(
                "array-bounds: file type error for `{}`: {err}",
                path.display()
            )
        })?;
        if file_type.is_symlink() {
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("c") {
                out.push(path);
            } else if verbose && path.extension().and_then(|e| e.to_str()) == Some("c") {
                eprintln!(
                    "[array-bounds] skipping broken symlink `{}`",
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

/// Standalone `quirin-audit array-bounds` entry point.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut source_dirs: Vec<PathBuf> = Vec::new();
    let mut compile_db: Option<PathBuf> = None;
    let mut provider_dirs: Vec<PathBuf> = Vec::new();
    let mut contract_files: Vec<PathBuf> = Vec::new();
    let mut show_unknown = false;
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
            "--bounds-provider" => {
                let Some(val) = arguments.get(i + 1) else {
                    eprintln!("--bounds-provider requires a directory\nusage: {USAGE}");
                    return ExitCode::FAILURE;
                };
                provider_dirs.push(PathBuf::from(val));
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
            "--show-unknown" => {
                show_unknown = true;
                i += 1;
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

    let mut files: Vec<PathBuf> = Vec::new();
    for dir in &source_dirs {
        if let Err(err) = collect_c_files_recursive(dir, verbose, &mut files) {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    }
    if let Some(db) = &compile_db {
        let db_text = match fs::read_to_string(db) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("array-bounds: failed to read `{}`: {err}", db.display());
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
                eprintln!("array-bounds: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    files.sort();
    files.dedup();

    let mut table = if provider_dirs.is_empty() {
        match load_default_bounds_providers() {
            Ok(t) => t,
            Err(err) => {
                eprintln!("array-bounds: {err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        let mut t = ArrayBoundsContractTable::default();
        for dir in &provider_dirs {
            match load_array_bounds_provider_dir(dir).and_then(|extra| t.extend(extra)) {
                Ok(()) => {}
                Err(err) => {
                    eprintln!("array-bounds: {err}");
                    return ExitCode::FAILURE;
                }
            }
        }
        t
    };
    if !contract_files.is_empty() {
        let mut extra_sources = BTreeMap::new();
        for path in &contract_files {
            match fs::read_to_string(path) {
                Ok(src) => {
                    extra_sources.insert(path.display().to_string(), src);
                }
                Err(err) => {
                    eprintln!("array-bounds: failed to read `{}`: {err}", path.display());
                    return ExitCode::FAILURE;
                }
            }
        }
        match load_array_bounds_contracts(&extra_sources).and_then(|t| table.extend(t)) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("array-bounds: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    let entries: Vec<CompileEntry> = files
        .into_iter()
        .map(|file| CompileEntry {
            directory: PathBuf::new(),
            file,
            command: String::new(),
        })
        .collect();
    match run_for_entries(&entries, &table, show_unknown, verbose) {
        Ok(report) if report.unsafe_accesses == 0 => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
