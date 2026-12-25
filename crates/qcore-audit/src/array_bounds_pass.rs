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
    ArrayBoundsContractTable, BOUNDS_PROVIDER_PREFIX, bounds_provider_search,
    load_array_bounds_contracts, load_bounds_providers,
};
use qcore_contract::audited_project::AuditedProject;
use qcore_contract::provider_location::{IgnoredLocation, LocatedProvider};
use qcore_schemas::contract::ResourceContracts;

use crate::compile_db::CompileEntry;
use crate::pipeline::PipelineVerdict;

/// Usage string for `quirin-audit array-bounds`.
pub const USAGE: &str = "quirin-audit array-bounds (--source-dir DIR ... | --compile-database FILE) [--bounds-provider NAME_OR_DIR ...] [--contracts FILE.qv ...] [--show-unknown] [--verbose]";

/// Fail-closed four-value refinement verdict derived from an [`ArrayBoundsReport`].
#[must_use]
fn derive_refinement_verdict(report: &ArrayBoundsReport) -> PipelineVerdict {
    let from_counts = if report.unsafe_accesses > 0 {
        PipelineVerdict::Unsafe
    } else if report.unknown_accesses > 0 {
        PipelineVerdict::Unknown
    } else {
        PipelineVerdict::Safe
    };
    PipelineVerdict::from(report.verdict).join(from_counts)
}

/// Derive the `ArrayRefinement` four-value verdict from an [`ArrayBoundsReport`].
///
/// Fail-closed (`Safe < Pending < Unknown < Unsafe`):
/// - `Unsafe` when `unsafe_accesses > 0` or `report.verdict == RefinementVerdict::Unsafe`
/// - `Unknown` when `unknown_accesses > 0` or `report.verdict == RefinementVerdict::Unknown`
/// - `Safe` only when `unsafe_accesses == 0 && unknown_accesses == 0` and
///   `report.verdict == RefinementVerdict::Safe`.
#[must_use]
pub fn array_refinement_verdict(report: &ArrayBoundsReport) -> PipelineVerdict {
    derive_refinement_verdict(report)
}

/// Derive the `IndexRefinement` four-value verdict from an [`ArrayBoundsReport`].
///
/// Fail-closed (`Safe < Pending < Unknown < Unsafe`):
/// - `Unsafe` when `unsafe_accesses > 0` or `report.verdict == RefinementVerdict::Unsafe`
/// - `Unknown` when `unknown_accesses > 0` or `report.verdict == RefinementVerdict::Unknown`
/// - `Safe` only when `unsafe_accesses == 0 && unknown_accesses == 0` and
///   `report.verdict == RefinementVerdict::Safe`.
#[must_use]
pub fn index_refinement_verdict(report: &ArrayBoundsReport) -> PipelineVerdict {
    derive_refinement_verdict(report)
}

/// Resolve the active [`ArrayBoundsContractTable`] when enabled either by
/// `--array-bounds` (`explicit_flag`) or by `#import std.contract.bounds;` in
/// `contracts`, over the providers `named` selects or, with none named, the
/// default ones that `audited` does not supply ([`load_bounds_providers`]);
/// prints the providers used and those ignored.
/// Returns `Ok(None)` when neither trigger is active.
pub fn resolve_array_bounds_contracts(
    contracts: &ResourceContracts,
    explicit_flag: bool,
    named: &[PathBuf],
    audited: AuditedProject,
) -> Result<Option<ArrayBoundsContractTable>, String> {
    let loaded = load_array_bounds_contracts(contracts.source_assumptions())?;
    if !explicit_flag && !loaded.enabled_by_import {
        return Ok(None);
    }
    let search = bounds_provider_search(audited);
    let (mut combined, used) = load_bounds_providers(named, &search)?;
    print!("{}", format_providers("array-bounds", &used));
    print!(
        "{}",
        format_ignored(&search.ignored_defaults(BOUNDS_PROVIDER_PREFIX, named))
    );
    combined.extend(loaded)?;
    Ok(Some(combined))
}

/// One line for each contract provider the pass `pass` loaded, or one saying
/// that there is none.
#[must_use]
pub fn format_providers(pass: &str, used: &[LocatedProvider]) -> String {
    if used.is_empty() {
        return format!(
            "{pass}: no contract provider loaded; what needs a provider's contract is Unknown (a crate in Cargo's registry cache is used only when named)\n"
        );
    }
    used.iter()
        .map(|provider| format!("{pass}: provider {provider}\n"))
        .collect()
}

/// One line for each default provider directory the array-bounds pass ignored.
#[must_use]
pub fn format_ignored(ignored: &[IgnoredLocation]) -> String {
    ignored
        .iter()
        .map(|location| {
            format!(
                "array-bounds: ignored `{}`: {}; what needs a contract from there is Unknown (to trust one, name it: --bounds-provider NAME_OR_DIR, or `providers` in a pipeline stage)\n",
                location.path.display(),
                location.why.reason()
            )
        })
        .collect()
}

/// The project that `entries` and `source_dirs` belong to.
#[must_use]
pub fn audited_project(entries: &[CompileEntry], source_dirs: &[PathBuf]) -> AuditedProject {
    AuditedProject::of_sources(
        entries
            .iter()
            .map(|entry| entry.file.as_path())
            .chain(source_dirs.iter().map(PathBuf::as_path)),
        entries.iter().map(|entry| entry.directory.as_path()),
    )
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
    let units = crate::compile_db::load_c_units_for_audit(entries, "array-bounds", verbose)?;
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
                    eprintln!(
                        "--bounds-provider requires a provider name or directory\nusage: {USAGE}"
                    );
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

    let mut entries: Vec<CompileEntry> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(db) = &compile_db {
        let db_text = match fs::read_to_string(db) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("array-bounds: failed to read `{}`: {err}", db.display());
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
                eprintln!("array-bounds: {err}");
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

    let search = bounds_provider_search(audited_project(&entries, &source_dirs));
    let mut table = match load_bounds_providers(&provider_dirs, &search) {
        Ok((table, used)) => {
            print!("{}", format_providers("array-bounds", &used));
            print!(
                "{}",
                format_ignored(&search.ignored_defaults(BOUNDS_PROVIDER_PREFIX, &provider_dirs))
            );
            table
        }
        Err(err) => {
            eprintln!("array-bounds: {err}");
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

    match run_for_entries(&entries, &table, show_unknown, verbose) {
        Ok(report) if report.unsafe_accesses == 0 => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
