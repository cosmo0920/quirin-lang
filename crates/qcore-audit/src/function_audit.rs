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

//! Final `function-audit` step of the linker-like pipeline.
//!
//! Extracted from `current_route` and `link_audit` so both routes share one
//! deterministic publication step:
//! 1. Under `--verbose`, logs the `function-audit` phase and every audited
//!    function leaf (`Safe`, `Pending`, `Unknown`, `Unsafe`) to `stderr`.
//! 2. Streams the complete [`LinkAuditReport`] JSON (including per-unit
//!    function leaves and `verdict_buckets`) to disk via `BufWriter<File>`,
//!    plus an optional `.contracts.json` sidecar.
//! 3. Prints the concise `function-audit:` summary, per-unit verdict counts,
//!    and any `Unsafe` function diagnostics to `stdout`.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use qcore_c_gateway::function_linker::LinkAuditReport;
use qcore_schemas::verdict::Verdict;

/// Optional contract metadata written to `<report>.contracts.json`.
pub struct ContractsSidecarInput<'a> {
    pub contracts_manifest_sha256: String,
    pub provider_selection: Option<&'a serde_json::Value>,
    pub library_provider_selection: Option<serde_json::Value>,
    pub plugin_checks: Option<&'a serde_json::Value>,
}

/// Execute the final `function-audit` step: emit verbose per-function logs,
/// stream the full JSON report (and optional `.contracts.json` sidecar), and
/// print the summary and per-unit/unsafe breakdown to `stdout`.
pub fn publish_step(
    report: &LinkAuditReport,
    report_path: &Path,
    reused_manifests: Option<usize>,
    contracts_sidecar: Option<ContractsSidecarInput<'_>>,
    verbose: bool,
) -> Result<(), String> {
    let started = Instant::now();
    if verbose {
        eprintln!(
            "[function-audit] starting final step: {} audited function(s) across {} unit(s) [Safe={} Pending={} Unknown={} Unsafe={}]",
            report.stats.function_count,
            report.stats.unit_count,
            report.stats.safe_functions,
            report.stats.pending_functions,
            report.stats.unknown_functions,
            report.stats.unsafe_functions,
        );
        for unit in &report.units {
            eprintln!(
                "[function-audit] unit {}: verdict={:?} [Safe={} Pending={} Unknown={} Unsafe={}]",
                unit.unit_label,
                unit.verdict,
                unit.safe_count,
                unit.pending_count,
                unit.unknown_count,
                unit.unsafe_count,
            );
            for (fn_name, leaf) in &unit.functions {
                if leaf.verdict == Verdict::Safe {
                    eprintln!("[function-audit]   Safe {}::{fn_name}", unit.unit_label);
                } else {
                    let detail = primary_diagnostic(leaf.verdict, &leaf.diagnostics)
                        .map(|d| format!(" (line {}: {})", d.line, d.message))
                        .unwrap_or_default();
                    eprintln!(
                        "[function-audit]   {:?} {}::{fn_name}{detail}",
                        leaf.verdict, unit.unit_label
                    );
                }
            }
        }
    }

    if let Some(parent) = report_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    // Stream complete audit report directly to disk without materializing a full JSON buffer in RAM.
    let file =
        File::create(report_path).map_err(|error| format!("{}: {error}", report_path.display()))?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, report)
        .map_err(|error| format!("{}: {error}", report_path.display()))?;
    writer
        .write_all(b"\n")
        .and_then(|()| writer.flush())
        .map_err(|error| format!("{}: {error}", report_path.display()))?;

    let mut sidecar_path_logged = None;
    let mut plugin_checks_tally: Option<String> = None;
    if let Some(sidecar) = contracts_sidecar {
        let sidecar_path = report_path.with_extension("contracts.json");
        let mut sidecar_value = serde_json::json!({
            "schema_version": 1,
            "mode": "function-audit",
            "contracts_manifest_sha256": sidecar.contracts_manifest_sha256,
            "provider_selection": sidecar.provider_selection,
            "refuted_contracts": &report.refuted_contracts,
            "reused_manifests": reused_manifests.unwrap_or(0),
            "stats": &report.stats,
            "symbol_dependencies": &report.symbol_dependencies,
        });
        if let Some(library_selection) = sidecar.library_provider_selection {
            sidecar_value["library_provider_selection"] = library_selection;
        }
        if let Some(plugin_checks) = sidecar.plugin_checks {
            sidecar_value["plugin_checks"] = plugin_checks.clone();
            plugin_checks_tally = Some(crate::user_plugins::tally(plugin_checks));
        }
        let sidecar_file = File::create(&sidecar_path)
            .map_err(|error| format!("{}: {error}", sidecar_path.display()))?;
        let mut sidecar_writer = BufWriter::new(sidecar_file);
        serde_json::to_writer_pretty(&mut sidecar_writer, &sidecar_value)
            .map_err(|error| format!("{}: {error}", sidecar_path.display()))?;
        sidecar_writer
            .write_all(b"\n")
            .and_then(|()| sidecar_writer.flush())
            .map_err(|error| format!("{}: {error}", sidecar_path.display()))?;
        sidecar_path_logged = Some(sidecar_path);
    }

    if verbose {
        match &sidecar_path_logged {
            Some(sidecar) => eprintln!(
                "[function-audit] complete in {} ms: report={} sidecar={}",
                started.elapsed().as_millis(),
                report_path.display(),
                sidecar.display(),
            ),
            None => eprintln!(
                "[function-audit] complete in {} ms: report={}",
                started.elapsed().as_millis(),
                report_path.display(),
            ),
        }
    }

    if let Some(reused) = reused_manifests {
        println!(
            "function-audit: verdict={:?} units={} ({reused} reused) functions={} [Safe={} Pending={} Unknown={} Unsafe={}] components={} ({} cached) peak_loaded_fragments={} relinked_functions={} report={}",
            report.verdict,
            report.stats.unit_count,
            report.stats.function_count,
            report.stats.safe_functions,
            report.stats.pending_functions,
            report.stats.unknown_functions,
            report.stats.unsafe_functions,
            report.stats.component_count,
            report.stats.cached_components,
            report.stats.peak_loaded_fragments,
            report.stats.relinked_functions,
            report_path.display(),
        );
    } else {
        println!(
            "function-audit: verdict={:?} units={} functions={} [Safe={} Pending={} Unknown={} Unsafe={}] components={} ({} cached) peak_loaded_fragments={} relinked_functions={} report={}",
            report.verdict,
            report.stats.unit_count,
            report.stats.function_count,
            report.stats.safe_functions,
            report.stats.pending_functions,
            report.stats.unknown_functions,
            report.stats.unsafe_functions,
            report.stats.component_count,
            report.stats.cached_components,
            report.stats.peak_loaded_fragments,
            report.stats.relinked_functions,
            report_path.display(),
        );
    }
    if let Some(tally) = plugin_checks_tally {
        println!("{tally}");
    }
    for unit in &report.units {
        println!(
            "  unit {}: verdict={:?} [Safe={} Pending={} Unknown={} Unsafe={}]",
            unit.unit_label,
            unit.verdict,
            unit.safe_count,
            unit.pending_count,
            unit.unknown_count,
            unit.unsafe_count,
        );
    }
    for unit in &report.units {
        for (function, leaf) in &unit.functions {
            for row in &leaf.source_observations {
                println!(
                    "    source review Unknown {:?} {}::{function} ({}: {})",
                    row.kind, unit.unit_label, row.site, row.message
                );
            }
        }
    }
    if !report.verdict_buckets.unsafe_functions.is_empty() {
        println!(
            "  unsafe functions ({}):",
            report.verdict_buckets.unsafe_functions.len()
        );
        for qname in &report.verdict_buckets.unsafe_functions {
            if let Some(entry) = report.functions.get(qname) {
                let first_diag = primary_diagnostic(entry.verdict, &entry.diagnostics)
                    .map(|d| format!("line {}: {}", d.line, d.message))
                    .unwrap_or_else(|| "no diagnostic".into());
                println!("    Unsafe {qname} ({first_diag})");
            }
        }
    }
    Ok(())
}

/// Pick the diagnostic that explains `verdict`: for `Unsafe`, prefer a
/// violation diagnostic (Leak / DoubleRelease / UseAfterFree / etc.) over an
/// earlier `Unsupported` line.
fn primary_diagnostic(
    verdict: Verdict,
    diagnostics: &[qcore_c_gateway::function_linker::LinkedDiagnostic],
) -> Option<&qcore_c_gateway::function_linker::LinkedDiagnostic> {
    if verdict == Verdict::Unsafe
        && let Some(violation) = diagnostics.iter().find(|d| {
            !d.message.starts_with("Unsupported ") && !d.message.starts_with("UnknownAlias ")
        })
    {
        return Some(violation);
    }
    diagnostics.first()
}
