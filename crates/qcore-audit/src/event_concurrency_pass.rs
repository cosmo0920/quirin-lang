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

//! Standalone audit pass for the unified **libevent**, **mk_core (`mk_event`)**,
//! and **libco (`flb_coro`)** concurrency refinement type
//! (`EventConcurrencyRefinementType`), wired as `quirin-audit event-concurrency`
//! and as pipeline stage `--stage event-concurrency`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::array_bounds::RefinementVerdict;
use qcore_c_gateway::event_concurrency::{
    EventConcurrencyReport, analyze_c_units_event_concurrency_with_contracts,
};
use qcore_contract::event_concurrency_contract::EventConcurrencyContractTable;

use crate::compile_db::CompileEntry;
use crate::pipeline::PipelineVerdict;

/// Usage string for `quirin-audit event-concurrency`.
pub const USAGE: &str = "quirin-audit event-concurrency (--source-dir DIR ... | --compile-database FILE) [--contracts FILE.qv ...] [--show-unknown] [--verbose]";

/// Derive the fail-closed four-value `EventConcurrency` verdict from an
/// [`EventConcurrencyReport`].
#[must_use]
pub fn event_concurrency_verdict(report: &EventConcurrencyReport) -> PipelineVerdict {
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
    let entries = fs::read_dir(dir).map_err(|err| {
        format!(
            "event-concurrency: failed to read `{}`: {err}",
            dir.display()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("event-concurrency: read_dir error: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_c_files_recursive(&path, verbose, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("c") {
            if verbose {
                eprintln!("[event-concurrency] discovered {}", path.display());
            }
            out.push(path);
        }
    }
    Ok(())
}

/// Run the event-concurrency refinement pass over `entries`.
pub fn run_for_entries(
    entries: &[CompileEntry],
    contracts: &EventConcurrencyContractTable,
    show_unknown: bool,
    verbose: bool,
) -> Result<EventConcurrencyReport, String> {
    let units = crate::compile_db::load_c_units_for_audit(entries, "event-concurrency", verbose)?;
    let started = std::time::Instant::now();
    let report = analyze_c_units_event_concurrency_with_contracts(&units, contracts);
    let elapsed_ms = started.elapsed().as_millis();
    println!(
        "[event-concurrency] complete in {elapsed_ms} ms: verdict={:?} functions={} ops={} Safe={} Unknown={} Unsafe={}",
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
            "  {:?} [{}] {}::{} ({}:{}): {}",
            diag.verdict,
            diag.violation,
            diag.unit_path,
            diag.function,
            diag.unit_path,
            diag.line,
            diag.reason
        );
    }
    Ok(report)
}

/// CLI entry point for `quirin-audit event-concurrency`.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let mut source_dirs: Vec<PathBuf> = Vec::new();
    let mut compile_db: Option<PathBuf> = None;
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
        eprintln!("expected --source-dir or --compile-database\nusage: {USAGE}");
        return ExitCode::FAILURE;
    }

    let mut entries: Vec<CompileEntry> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(db) = &compile_db {
        let db_text = match fs::read_to_string(db) {
            Ok(text) => text,
            Err(err) => {
                eprintln!(
                    "event-concurrency: failed to read `{}`: {err}",
                    db.display()
                );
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
                eprintln!("event-concurrency: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    let mut files = Vec::new();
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

    let mut contracts = EventConcurrencyContractTable::standard_models();
    for path in &contract_files {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(err) => {
                eprintln!(
                    "event-concurrency: failed to read `{}`: {err}",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        };
        contracts.load_qv_source(&text);
    }

    match run_for_entries(&entries, &contracts, show_unknown, verbose) {
        Ok(report) => {
            if report.unsafe_ops > 0 {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => {
            eprintln!("event-concurrency: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_c_gateway::event_concurrency::analyze_c_units_event_concurrency;

    #[test]
    fn event_concurrency_verdict_maps_safe_unknown_unsafe() {
        let safe = analyze_c_units_event_concurrency(&[(
            "ok.c".to_owned(),
            "void ok(struct o *x) { void *l = mk_event_loop_create(16); mk_event_add(l, 1, 1, 1, &x->e); mk_event_del(l, &x->e); free(x); mk_event_loop_destroy(l); }".to_owned(),
        )]);
        assert_eq!(event_concurrency_verdict(&safe), PipelineVerdict::Safe);

        let unknown = analyze_c_units_event_concurrency(&[(
            "u.c".to_owned(),
            "void u(struct p *x) { void *c = co_create(4096, f, 0); co_switch(c); int v = x->v; }"
                .to_owned(),
        )]);
        assert_eq!(
            event_concurrency_verdict(&unknown),
            PipelineVerdict::Unknown
        );

        let unsaf = analyze_c_units_event_concurrency(&[(
            "bad.c".to_owned(),
            "void bad(struct o *x) { void *l = mk_event_loop_create(16); mk_event_add(l, 1, 1, 1, &x->e); free(x); }".to_owned(),
        )]);
        assert_eq!(event_concurrency_verdict(&unsaf), PipelineVerdict::Unsafe);
    }
}
