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

use std::fs;

use qcore_c_gateway::parallel_race::{
    ParallelAuditReport, ParallelDiagnosticKind, ParallelVerdict, analyze_c_units_parallel,
};
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};
use qcore_schemas::contract::ResourceContracts;

use crate::compile_db::CompileEntry;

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
