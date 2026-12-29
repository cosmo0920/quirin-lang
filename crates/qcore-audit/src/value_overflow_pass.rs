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

//! Standalone value-overflow refinement audit pass (`ValueRefinementType`) for
//! `quirin-audit value-overflow`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::array_bounds::RefinementVerdict;
use qcore_c_gateway::value_overflow::{
    ValueOverflowReport, analyze_c_units_value_overflow_with_contracts,
};
use qcore_contract::array_bounds_contract::{
    ArrayBoundsContractTable, BOUNDS_PROVIDER_PREFIX, bounds_provider_search,
    load_array_bounds_contracts, load_bounds_providers,
};

use crate::array_bounds_pass::{audited_project, format_ignored, format_providers};
use crate::compile_db::CompileEntry;
use crate::pipeline::PipelineVerdict;

/// Usage string for `quirin-audit value-overflow`.
pub const USAGE: &str = "quirin-audit value-overflow (--source-dir DIR ... | --compile-database FILE) [--bounds-provider NAME_OR_DIR ...] [--contracts FILE.qv ...] [--show-unknown] [--verbose]";

/// Derive the fail-closed four-value `ValueRefinement` verdict from a
/// [`ValueOverflowReport`].
#[must_use]
pub fn value_refinement_verdict(report: &ValueOverflowReport) -> PipelineVerdict {
    let from_counts = if report.unsafe_ops > 0 {
        PipelineVerdict::Unsafe
    } else if report.unknown_ops > 0 {
        PipelineVerdict::Unknown
    } else {
        PipelineVerdict::Safe
    };
    PipelineVerdict::from(report.verdict).join(from_counts)
}

fn collect_c_files_recursive(
    dir: &Path,
    verbose: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("value-overflow: failed to read `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("value-overflow: read_dir error: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_c_files_recursive(&path, verbose, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("c") {
            if verbose {
                eprintln!("[value-overflow] discovered {}", path.display());
            }
            out.push(path);
        }
    }
    Ok(())
}

/// Run the value-overflow refinement pass over `entries`, composing with the
/// shared `quant #bounds` provider table (`ArrayBoundsContractTable`).
pub fn run_for_entries(
    entries: &[CompileEntry],
    contracts: &ArrayBoundsContractTable,
    show_unknown: bool,
    verbose: bool,
) -> Result<ValueOverflowReport, String> {
    let units = crate::compile_db::load_c_units_for_audit(entries, "value-overflow", verbose)?;
    let started = std::time::Instant::now();
    let report = analyze_c_units_value_overflow_with_contracts(&units, contracts);
    let elapsed_ms = started.elapsed().as_millis();
    println!(
        "[value-overflow] complete in {elapsed_ms} ms: verdict={:?} functions={} ops={} Safe={} Unknown={} Unsafe={}",
        report.verdict,
        report.checked_functions,
        report.checked_ops,
        report.safe_ops,
        report.unknown_ops,
        report.unsafe_ops,
    );
    for diag in &report.diagnostics {
        if diag.verdict == RefinementVerdict::Unknown && !show_unknown {
            continue;
        }
        println!(
            "  {:?} {}::{} ({}:{}): {}",
            diag.verdict, diag.unit_path, diag.function, diag.unit_path, diag.line, diag.reason
        );
    }
    Ok(report)
}

/// CLI entry point for `quirin-audit value-overflow`.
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
                eprintln!("value-overflow: failed to read `{}`: {err}", db.display());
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
                eprintln!("value-overflow: {err}");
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
            print!("{}", format_providers("value-overflow", &used));
            print!(
                "{}",
                format_ignored(&search.ignored_defaults(BOUNDS_PROVIDER_PREFIX, &provider_dirs))
            );
            table
        }
        Err(err) => {
            eprintln!("value-overflow: {err}");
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
                    eprintln!("value-overflow: failed to read `{}`: {err}", path.display());
                    return ExitCode::FAILURE;
                }
            }
        }
        match load_array_bounds_contracts(&extra_sources).and_then(|t| table.extend(t)) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("value-overflow: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    match run_for_entries(&entries, &table, show_unknown, verbose) {
        Ok(report) if report.unsafe_ops == 0 => ExitCode::SUCCESS,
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
    use qcore_c_gateway::value_overflow::analyze_c_units_value_overflow;

    #[test]
    fn value_refinement_verdict_is_fail_closed() {
        let safe = analyze_c_units_value_overflow(&[(
            "ok.c".into(),
            "uint8_t f(void) { uint8_t a = 10; uint8_t b = 20; return a + b; }".into(),
        )]);
        assert_eq!(value_refinement_verdict(&safe), PipelineVerdict::Safe);

        let unknown = analyze_c_units_value_overflow(&[(
            "unk.c".into(),
            "int32_t f(int32_t x) { return x + 1; }".into(),
        )]);
        assert_eq!(value_refinement_verdict(&unknown), PipelineVerdict::Unknown);

        let unsaf = analyze_c_units_value_overflow(&[(
            "bad.c".into(),
            "uint8_t f(void) { uint8_t a = 250; uint8_t b = 10; return a + b; }".into(),
        )]);
        assert_eq!(value_refinement_verdict(&unsaf), PipelineVerdict::Unsafe);
    }
}
