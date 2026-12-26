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

//! Card **CLIW1** — opt-in, fail-closed CLI helpers for wiring the cross-module
//! fragment linking pipeline into `quirin-audit link-audit`.
//!
//! Provides four strictly opt-in capabilities:
//! 1. Cross-unit undefined callee symbol listing (`--list-undefined`,
//!    `--undefined-out PATH`).
//! 2. Order-independent `ld -r`-style partial linking (`--partial-link PATH`)
//!    over loaded [`UnitFragmentManifest`]s via
//!    [`qcore_c_gateway::fragment_partial_link`].
//! 3. Opt-in closed-world cross-module pointer place linking
//!    (`--cross-module-pointers`, `--cross-module-pointers-out PATH`) via
//!    [`qcore_c_gateway::cross_module_pointer_link`].
//! 4. Derived link-premise loading (`--link-resolution PATH`) from a
//!    `quirin-link-resolution/1` artifact produced by `quirin-audit prepare
//!    --link`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use qcore_c_gateway::cross_module_pointer_link::{
    PlaceUnitSummaryInput, PointerLinkConfig, PointerPlaceLinkVerdict, link_pointer_places,
};
use qcore_c_gateway::cross_module_use_summary::{
    PlaceUseSummary, PointerUseKind, ThreadContext, UnitPlaceSummaries,
};
use qcore_c_gateway::fragment_partial_link::{
    DefinedFunctionSymbol, FragmentRow, ObligationState, PartialLinkObject, SymbolBinding,
    SymbolVisibility, WaitingObligation,
};
use qcore_c_gateway::function_fragment::{FunctionLinkage, UnitFragmentManifest};
use qcore_c_gateway::function_linker::ExternalLinkPremise;
use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::link_resolution::ARTIFACT_SCHEMA as LINK_RESOLUTION_SCHEMA;

/// Schema version for `--undefined-out` JSON listings.
pub const UNDEFINED_SYMBOLS_SCHEMA: &str = "quirin-undefined-symbols/1";

/// Schema version for `--cross-module-pointers-out` JSON reports.
pub const CROSS_MODULE_POINTERS_SCHEMA: &str = "quirin-cross-module-pointers/1";

// ---------------------------------------------------------------------------
// 1. Undefined cross-unit callee symbol listing
// ---------------------------------------------------------------------------

/// One cross-unit callee symbol referenced by at least one unit manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndefinedSymbolEntry {
    /// Unqualified C callee symbol name.
    pub symbol: String,
    /// Sorted qualified caller names (`<unit>::<function>`).
    pub callers: Vec<String>,
    /// Sorted unit labels defining `symbol` with [`FunctionLinkage::External`].
    pub external_definitions: Vec<String>,
    /// Resolution status: `"resolved"`, `"undefined"`, `"ambiguous"`, or
    /// `"internal_only"`.
    pub status: String,
    /// Unique external home unit when `status == "resolved"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_home_unit: Option<String>,
}

/// Deterministic summary of cross-unit callee symbols across loaded manifests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndefinedSymbolsReport {
    pub schema: String,
    pub unit_count: usize,
    pub function_count: usize,
    pub total_cross_unit_callees: usize,
    pub unresolved_count: usize,
    pub resolved_count: usize,
    pub undefined_symbols: Vec<String>,
    pub resolved_symbols: Vec<String>,
    pub entries: Vec<UndefinedSymbolEntry>,
}

/// Collect a deterministic listing of all cross-unit callee references across
/// `manifests`, classifying each as `"resolved"` (unique `External`
/// definition), `"ambiguous"` (multiple `External` definitions),
/// `"internal_only"` (only `static` definitions exist), or `"undefined"`.
#[must_use]
pub fn collect_undefined_symbols(manifests: &[UnitFragmentManifest]) -> UndefinedSymbolsReport {
    let mut unit_local_defs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut external_defs: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut internal_defs: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut function_count = 0usize;

    for manifest in manifests {
        let unit = manifest.unit_identity.unit_label.as_str();
        let locals = unit_local_defs.entry(unit).or_default();
        for entry in &manifest.functions {
            function_count += 1;
            locals.insert(entry.function.as_str());
            match entry.linkage {
                FunctionLinkage::External => {
                    external_defs
                        .entry(entry.function.as_str())
                        .or_default()
                        .insert(unit.to_owned());
                }
                FunctionLinkage::Internal => {
                    internal_defs
                        .entry(entry.function.as_str())
                        .or_default()
                        .insert(unit.to_owned());
                }
            }
        }
    }

    let mut cross_unit_callers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for manifest in manifests {
        let unit = manifest.unit_identity.unit_label.as_str();
        let locals = unit_local_defs.get(unit);
        for entry in &manifest.functions {
            let caller = format!("{unit}::{}", entry.function);
            for callee in &entry.direct_callees {
                if locals.is_some_and(|set| set.contains(callee.as_str())) {
                    continue;
                }
                cross_unit_callers
                    .entry(callee.clone())
                    .or_default()
                    .insert(caller.clone());
            }
        }
    }

    let mut undefined_symbols = Vec::new();
    let mut resolved_symbols = Vec::new();
    let mut entries = Vec::with_capacity(cross_unit_callers.len());

    for (symbol, callers) in cross_unit_callers {
        let ext_units: Vec<String> = external_defs
            .get(symbol.as_str())
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let has_internal = internal_defs
            .get(symbol.as_str())
            .is_some_and(|set| !set.is_empty());

        let (status, resolved_home_unit) = match ext_units.as_slice() {
            [only_home] => {
                resolved_symbols.push(symbol.clone());
                ("resolved".to_owned(), Some(only_home.clone()))
            }
            [] if has_internal => {
                undefined_symbols.push(symbol.clone());
                ("internal_only".to_owned(), None)
            }
            [] => {
                undefined_symbols.push(symbol.clone());
                ("undefined".to_owned(), None)
            }
            _ => {
                undefined_symbols.push(symbol.clone());
                ("ambiguous".to_owned(), None)
            }
        };

        entries.push(UndefinedSymbolEntry {
            symbol,
            callers: callers.into_iter().collect(),
            external_definitions: ext_units,
            status,
            resolved_home_unit,
        });
    }

    UndefinedSymbolsReport {
        schema: UNDEFINED_SYMBOLS_SCHEMA.to_owned(),
        unit_count: manifests.len(),
        function_count,
        total_cross_unit_callees: entries.len(),
        unresolved_count: undefined_symbols.len(),
        resolved_count: resolved_symbols.len(),
        undefined_symbols,
        resolved_symbols,
        entries,
    }
}

/// Format a deterministic human-readable text summary of an
/// [`UndefinedSymbolsReport`] for `--list-undefined`.
#[must_use]
pub fn format_undefined_symbols_summary(report: &UndefinedSymbolsReport) -> String {
    let mut out = format!(
        "undefined-symbols: units={} functions={} cross_unit_callees={} unresolved={} resolved={}\n",
        report.unit_count,
        report.function_count,
        report.total_cross_unit_callees,
        report.unresolved_count,
        report.resolved_count,
    );
    for entry in &report.entries {
        match &entry.resolved_home_unit {
            Some(home) => {
                out.push_str(&format!(
                    "  [resolved] {} -> {} (callers: {})\n",
                    entry.symbol,
                    home,
                    entry.callers.join(", ")
                ));
            }
            None => {
                out.push_str(&format!(
                    "  [{}] {} (callers: {})\n",
                    entry.status,
                    entry.symbol,
                    entry.callers.join(", ")
                ));
            }
        }
    }
    out
}

/// Write an [`UndefinedSymbolsReport`] as canonical pretty JSON to `path`.
pub fn write_undefined_symbols_report(
    path: &Path,
    report: &UndefinedSymbolsReport,
) -> Result<(), String> {
    write_json_pretty(path, report)
}

// ---------------------------------------------------------------------------
// 2. Partial linking (`ld -r` style) over manifests
// ---------------------------------------------------------------------------

/// Build one [`PartialLinkObject`] for a single translation unit manifest.
///
/// Exported [`DefinedFunctionSymbol`]s always set `discharges_obligation =
/// false` so partial linking resolves symbol identity without ever promoting a
/// waiting obligation to `Safe`.
#[must_use]
pub fn unit_partial_link_object(
    manifest: &UnitFragmentManifest,
    base_verdicts: &BTreeMap<String, Verdict>,
) -> PartialLinkObject {
    let unit_label = manifest.unit_identity.unit_label.as_str();
    let target = manifest.unit_identity.dialect.as_str();

    let local_defs: BTreeSet<&str> = manifest
        .functions
        .iter()
        .map(|entry| entry.function.as_str())
        .collect();

    let mut obj = PartialLinkObject::new();

    for entry in &manifest.functions {
        let qualified_name = format!("{unit_label}::{}", entry.function);
        let binding = match entry.linkage {
            FunctionLinkage::External => SymbolBinding::External,
            FunctionLinkage::Internal => SymbolBinding::Internal,
        };
        let export = manifest.link_exports.get(&entry.function);
        let signature = export
            .and_then(|e| e.defined_signature.as_ref())
            .map(ToString::to_string)
            .unwrap_or_default();
        let layout_sha256 = export
            .map(|e| e.config_id.clone())
            .unwrap_or_else(|| target.to_owned());

        obj.defined.insert(
            entry.function.clone(),
            DefinedFunctionSymbol {
                symbol: entry.function.clone(),
                home_unit: unit_label.to_owned(),
                target: target.to_owned(),
                binding,
                visibility: SymbolVisibility::Default,
                signature,
                layout_sha256,
                summary_digest: entry.fragment_id.as_str().to_owned(),
                discharges_obligation: false,
            },
        );

        let caller_expectations = manifest.caller_expectations.get(&entry.function);
        let cross_unit_callees: BTreeSet<&str> = entry
            .direct_callees
            .iter()
            .map(String::as_str)
            .filter(|callee| !local_defs.contains(callee))
            .collect();

        let mut obligations = Vec::with_capacity(cross_unit_callees.len());
        for callee in cross_unit_callees {
            let expectation =
                caller_expectations.and_then(|list| list.iter().find(|exp| exp.callee == callee));
            let expected_signature = expectation
                .and_then(|e| e.declared_signature.as_ref())
                .map(ToString::to_string)
                .unwrap_or_default();
            let expected_layout_sha256 = expectation
                .map(|e| e.config_id.clone())
                .unwrap_or_else(|| target.to_owned());

            obj.undefined.insert(callee.to_owned());
            obligations.push(WaitingObligation {
                obligation_id: format!("CalleeContract:{qualified_name}->{callee}"),
                symbol: callee.to_owned(),
                expected_target: target.to_owned(),
                expected_signature,
                expected_layout_sha256,
                state: ObligationState::Undefined {
                    symbol: callee.to_owned(),
                },
            });
        }

        let base_verdict = base_verdicts
            .get(&qualified_name)
            .copied()
            .unwrap_or(Verdict::Unknown);

        obj.rows.insert(
            qualified_name.clone(),
            FragmentRow {
                qualified_name,
                base_verdict,
                obligations,
            },
        );
    }

    obj
}

/// Perform an order-independent partial link across all loaded `manifests`
/// using [`PartialLinkObject::merge`].
#[must_use]
pub fn partial_link_manifests(
    manifests: &[UnitFragmentManifest],
    base_verdicts: &BTreeMap<String, Verdict>,
) -> PartialLinkObject {
    let mut merged = PartialLinkObject::new();
    for manifest in manifests {
        let unit_obj = unit_partial_link_object(manifest, base_verdicts);
        merged = PartialLinkObject::merge(&merged, &unit_obj);
    }
    merged
}

/// Write a [`PartialLinkObject`] as canonical pretty JSON to `path`.
pub fn write_partial_link_object(path: &Path, object: &PartialLinkObject) -> Result<(), String> {
    write_json_pretty(path, object)
}

// ---------------------------------------------------------------------------
// 3. Opt-in cross-module pointer place linker
// ---------------------------------------------------------------------------

/// CLI options for the opt-in cross-module pointer place linker.
///
/// Defaults to disabled (`enabled == false`), preserving byte-identical
/// behavior on all existing routes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossModulePointerLinkOptions {
    pub enabled: bool,
    pub runtime_plugins_present: bool,
}

/// JSON report written by `--cross-module-pointers`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossModulePointersReport {
    pub schema: String,
    pub enabled: bool,
    pub runtime_plugins_present: bool,
    pub closed_units: Vec<String>,
    pub place_count: usize,
    pub discharged_count: usize,
    pub unknown_count: usize,
    pub verdicts: BTreeMap<String, PointerPlaceLinkVerdict>,
}

/// Bridge a CMP2 [`PlaceUseSummary`] into a CMP3 [`PlaceUnitSummaryInput`].
#[must_use]
pub fn place_use_summary_to_input(summary: &PlaceUseSummary) -> PlaceUnitSummaryInput {
    match summary {
        PlaceUseSummary::Open { causes } => PlaceUnitSummaryInput::Open {
            causes: causes.iter().map(|c| format!("{c:?}")).collect(),
        },
        PlaceUseSummary::Closed { events, .. } => {
            let mut stores = 0usize;
            let mut reads = 0usize;
            let mut borrows = 0usize;
            let mut releases = 0usize;
            let mut escapes = 0usize;
            let mut unsynchronized_threads = false;
            for event in events {
                match event.kind {
                    PointerUseKind::Store => stores += 1,
                    PointerUseKind::Read => reads += 1,
                    PointerUseKind::Borrow => borrows += 1,
                    PointerUseKind::Release => releases += 1,
                    PointerUseKind::Escape => escapes += 1,
                }
                if matches!(
                    event.guard.thread_context,
                    ThreadContext::UnsynchronizedMultiThread
                ) {
                    unsynchronized_threads = true;
                }
            }
            PlaceUnitSummaryInput::Closed {
                stores,
                reads,
                borrows,
                releases,
                escapes,
                unsynchronized_threads,
            }
        }
    }
}

/// Execute the opt-in cross-module pointer place linker over `manifests` and
/// any supplied per-unit [`UnitPlaceSummaries`].
///
/// Returns `None` immediately when `!options.enabled`.
#[must_use]
pub fn run_cross_module_pointer_link(
    options: &CrossModulePointerLinkOptions,
    manifests: &[UnitFragmentManifest],
    per_unit_summaries: Option<&[UnitPlaceSummaries]>,
) -> Option<CrossModulePointersReport> {
    if !options.enabled {
        return None;
    }

    let closed_units: BTreeSet<String> = manifests
        .iter()
        .map(|m| m.unit_identity.unit_label.clone())
        .collect();

    let mut per_unit: BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>> = BTreeMap::new();
    for unit in &closed_units {
        per_unit.entry(unit.clone()).or_default();
    }

    if let Some(summaries) = per_unit_summaries {
        for unit_summary in summaries {
            let entry = per_unit.entry(unit_summary.unit_label.clone()).or_default();
            for (place_key, summary) in &unit_summary.places {
                entry.insert(place_key.clone(), place_use_summary_to_input(summary));
            }
        }
    }

    let config = PointerLinkConfig {
        enabled: true,
        runtime_plugins_present: options.runtime_plugins_present,
        closed_units: closed_units.clone(),
    };
    let verdicts = link_pointer_places(&config, &per_unit);
    let discharged_count = verdicts.values().filter(|v| v.is_discharged()).count();
    let unknown_count = verdicts.values().filter(|v| v.is_unknown()).count();

    Some(CrossModulePointersReport {
        schema: CROSS_MODULE_POINTERS_SCHEMA.to_owned(),
        enabled: true,
        runtime_plugins_present: options.runtime_plugins_present,
        closed_units: closed_units.into_iter().collect(),
        place_count: verdicts.len(),
        discharged_count,
        unknown_count,
        verdicts,
    })
}

/// Write a [`CrossModulePointersReport`] as canonical pretty JSON to `path`.
pub fn write_cross_module_pointers_report(
    path: &Path,
    report: &CrossModulePointersReport,
) -> Result<(), String> {
    write_json_pretty(path, report)
}

// ---------------------------------------------------------------------------
// 4. Derived link-resolution (`quirin-link-resolution/1`) premise loader
// ---------------------------------------------------------------------------

/// Load and validate a `quirin-link-resolution/1` JSON artifact from `path`
/// and derive an [`ExternalLinkPremise`] containing only `"derived"` symbols.
///
/// Fail-closed: refuses malformed JSON, missing or unknown schema versions,
/// unknown symbol decision values, derived entries lacking a non-empty
/// `home_unit` or carrying a refusal `reason`, and duplicate derived symbols.
pub fn load_link_resolution_premise(path: &Path) -> Result<ExternalLinkPremise, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_link_resolution_premise(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Parse and validate raw `quirin-link-resolution/1` JSON bytes into an
/// [`ExternalLinkPremise`].
pub fn parse_link_resolution_premise(bytes: &[u8]) -> Result<ExternalLinkPremise, String> {
    let root: Value = serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON: {e}"))?;
    let obj = root
        .as_object()
        .ok_or_else(|| "link-resolution artifact must be a JSON object".to_owned())?;

    let schema = obj
        .get("schema")
        .and_then(Value::as_str)
        .ok_or_else(|| "link-resolution artifact missing string field `schema`".to_owned())?;
    if schema != LINK_RESOLUTION_SCHEMA {
        return Err(format!(
            "unsupported link-resolution schema `{schema}` (expected `{LINK_RESOLUTION_SCHEMA}`)"
        ));
    }

    let symbols = obj
        .get("symbols")
        .and_then(Value::as_array)
        .ok_or_else(|| "link-resolution artifact missing array field `symbols`".to_owned())?;

    let mut homes = BTreeMap::new();
    for (idx, item) in symbols.iter().enumerate() {
        let entry = item
            .as_object()
            .ok_or_else(|| format!("link-resolution `symbols[{idx}]` must be a JSON object"))?;
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!("link-resolution `symbols[{idx}]` missing non-empty string `name`")
            })?;
        let decision = entry
            .get("decision")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                format!("link-resolution `symbols[{idx}]` (`{name}`) missing string `decision`")
            })?;

        match decision {
            "derived" => {
                if let Some(reason) = entry.get("reason")
                    && !reason.is_null()
                {
                    return Err(format!(
                        "link-resolution derived symbol `{name}` carries non-null `reason`"
                    ));
                }
                let home_unit = entry
                    .get("home_unit")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        format!(
                            "link-resolution derived symbol `{name}` missing non-empty `home_unit`"
                        )
                    })?;
                if homes
                    .insert(name.to_owned(), home_unit.to_owned())
                    .is_some()
                {
                    return Err(format!(
                        "link-resolution artifact contains duplicate derived symbol `{name}`"
                    ));
                }
            }
            "refused" => {
                // Refused symbols remain fail-closed and are never added to `homes`.
            }
            other => {
                return Err(format!(
                    "link-resolution symbol `{name}` has unknown decision `{other}` (expected `derived` or `refused`)"
                ));
            }
        }
    }

    let artifact_sha256 = qcore_schemas::sha256_hex(bytes);
    let exe_sha = obj
        .get("executable")
        .and_then(Value::as_object)
        .and_then(|exe| exe.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());

    let premise = match exe_sha {
        Some(sha) => format!(
            "derived from {LINK_RESOLUTION_SCHEMA} (artifact sha256 {artifact_sha256}, executable sha256 {sha})"
        ),
        None => {
            format!("derived from {LINK_RESOLUTION_SCHEMA} (artifact sha256 {artifact_sha256})")
        }
    };

    Ok(ExternalLinkPremise { premise, homes })
}

// ---------------------------------------------------------------------------
// Internal I/O helper
// ---------------------------------------------------------------------------

fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())? + "\n";
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_c_gateway::audit_ir_store::ObjectId;
    use qcore_c_gateway::cross_module_use_summary::{OpenCause, PointerUseEvent, UseGuardContext};
    use qcore_c_gateway::function_fragment::{FunctionManifestEntry, UnitIdentity};
    use serde_json::json;

    fn sample_manifest(
        unit: &str,
        functions: Vec<(&str, FunctionLinkage, Vec<&str>)>,
    ) -> UnitFragmentManifest {
        let entries = functions
            .into_iter()
            .enumerate()
            .map(|(idx, (name, linkage, callees))| FunctionManifestEntry {
                source_observations: Vec::new(),
                function: name.to_owned(),
                linkage,
                definition_line: idx + 1,
                direct_callees: callees.into_iter().map(str::to_owned).collect(),
                fragment_id: ObjectId::try_from(qcore_schemas::sha256_hex(
                    format!("{unit}::{name}").as_bytes(),
                ))
                .expect("valid sha256 object id"),
                has_cfg: true,
                symbols: Default::default(),
            })
            .collect();

        UnitFragmentManifest {
            unit_identity: UnitIdentity {
                unit_label: unit.to_owned(),
                source_path: unit.to_owned(),
                raw_source_sha256: qcore_schemas::sha256_hex(unit.as_bytes()),
                preprocessed_sha256: None,
                compile_task_sha256: qcore_schemas::sha256_hex(b"task"),
                dialect: "C11".to_owned(),
            },
            preprocessing_error: None,
            unit_contracts_digest: qcore_schemas::sha256_hex(b"contracts"),
            functions: entries,
            unit_gate: None,
            member_facts: None,
            sync_facts: None,
            link_exports: BTreeMap::new(),
            caller_expectations: BTreeMap::new(),
            link_unit: Default::default(),
            unit_symbols: Default::default(),
        }
    }

    #[test]
    fn collect_undefined_symbols_classifies_resolved_undefined_internal_and_ambiguous() {
        let m_a = sample_manifest(
            "a.c",
            vec![
                (
                    "caller",
                    FunctionLinkage::External,
                    vec!["local_fn", "ext_ok", "missing_fn", "only_static", "dup_ext"],
                ),
                ("local_fn", FunctionLinkage::Internal, vec![]),
            ],
        );
        let m_b = sample_manifest(
            "b.c",
            vec![
                ("ext_ok", FunctionLinkage::External, vec![]),
                ("only_static", FunctionLinkage::Internal, vec![]),
                ("dup_ext", FunctionLinkage::External, vec![]),
            ],
        );
        let m_c = sample_manifest("c.c", vec![("dup_ext", FunctionLinkage::External, vec![])]);

        let report = collect_undefined_symbols(&[m_a, m_b, m_c]);
        assert_eq!(report.schema, UNDEFINED_SYMBOLS_SCHEMA);
        assert_eq!(report.unit_count, 3);
        assert_eq!(report.function_count, 6);
        assert_eq!(report.total_cross_unit_callees, 4);
        assert_eq!(report.resolved_symbols, vec!["ext_ok"]);
        assert_eq!(
            report.undefined_symbols,
            vec!["dup_ext", "missing_fn", "only_static"]
        );

        let by_sym: BTreeMap<&str, &UndefinedSymbolEntry> = report
            .entries
            .iter()
            .map(|e| (e.symbol.as_str(), e))
            .collect();
        assert_eq!(by_sym["ext_ok"].status, "resolved");
        assert_eq!(by_sym["ext_ok"].resolved_home_unit.as_deref(), Some("b.c"));
        assert_eq!(by_sym["missing_fn"].status, "undefined");
        assert_eq!(by_sym["only_static"].status, "internal_only");
        assert_eq!(by_sym["dup_ext"].status, "ambiguous");
    }

    #[test]
    fn partial_link_manifests_is_order_independent_and_never_promotes_waiting_to_safe() {
        let m_a = sample_manifest(
            "a.c",
            vec![(
                "caller",
                FunctionLinkage::External,
                vec!["helper", "missing"],
            )],
        );
        let m_b = sample_manifest("b.c", vec![("helper", FunctionLinkage::External, vec![])]);

        let base_verdicts = BTreeMap::from([
            ("a.c::caller".to_owned(), Verdict::Safe),
            ("b.c::helper".to_owned(), Verdict::Safe),
        ]);

        let merged_ab = partial_link_manifests(&[m_a.clone(), m_b.clone()], &base_verdicts);
        let merged_ba = partial_link_manifests(&[m_b, m_a], &base_verdicts);
        assert_eq!(merged_ab, merged_ba);

        assert!(merged_ab.defined.contains_key("helper"));
        assert!(merged_ab.undefined.contains("missing"));
        assert!(!merged_ab.undefined.contains("helper"));

        // `a.c::caller` has waiting obligations (`helper` is Resolved, not Discharged;
        // `missing` is Undefined), so it MUST NOT be promoted to Safe.
        assert_eq!(merged_ab.partial_verdict("a.c::caller"), Verdict::Unknown);
        assert_eq!(
            merged_ab.finalize_no_undefined().get("a.c::caller"),
            Some(&Verdict::Unknown)
        );
        // `b.c::helper` has no waiting obligations and base_verdict == Safe.
        assert_eq!(merged_ab.partial_verdict("b.c::helper"), Verdict::Safe);
    }

    #[test]
    fn cross_module_pointer_link_disabled_returns_none_and_enabled_links_places() {
        let m_owner = sample_manifest("owner.c", vec![("init", FunctionLinkage::External, vec![])]);
        let m_rel = sample_manifest(
            "rel.c",
            vec![("free_it", FunctionLinkage::External, vec![])],
        );
        let manifests = [m_owner, m_rel];

        // Disabled mode returns None immediately.
        assert!(
            run_cross_module_pointer_link(
                &CrossModulePointerLinkOptions::default(),
                &manifests,
                None,
            )
            .is_none()
        );

        let mut u_owner = UnitPlaceSummaries::new("owner.c", "sha_owner");
        u_owner.record_event(
            "struct ctx::buf",
            PointerUseEvent {
                unit_label: "owner.c".to_owned(),
                function: "init".to_owned(),
                line: 10,
                kind: PointerUseKind::Store,
                guard: UseGuardContext {
                    guard_condition: None,
                    thread_context: ThreadContext::SingleThreaded,
                },
                source_digest: "sha_owner".to_owned(),
            },
        );
        u_owner.mark_open("struct ctx::opaque", OpenCause::PointerCast);

        let mut u_rel = UnitPlaceSummaries::new("rel.c", "sha_rel");
        u_rel.record_event(
            "struct ctx::buf",
            PointerUseEvent {
                unit_label: "rel.c".to_owned(),
                function: "free_it".to_owned(),
                line: 20,
                kind: PointerUseKind::Release,
                guard: UseGuardContext {
                    guard_condition: None,
                    thread_context: ThreadContext::SingleThreaded,
                },
                source_digest: "sha_rel".to_owned(),
            },
        );

        let report = run_cross_module_pointer_link(
            &CrossModulePointerLinkOptions {
                enabled: true,
                runtime_plugins_present: false,
            },
            &manifests,
            Some(&[u_owner, u_rel]),
        )
        .expect("enabled pointer link produces report");

        assert_eq!(report.schema, CROSS_MODULE_POINTERS_SCHEMA);
        assert_eq!(report.place_count, 2);
        assert_eq!(report.discharged_count, 1);
        assert_eq!(report.unknown_count, 1);
        assert!(report.verdicts["struct ctx::buf"].is_discharged());
        assert!(report.verdicts["struct ctx::opaque"].is_unknown());
    }

    #[test]
    fn parse_link_resolution_accepts_valid_v1_and_refuses_malformed_fail_closed() {
        let valid = json!({
            "schema": "quirin-link-resolution/1",
            "executable": {
                "path": "/tmp/fluent-bit",
                "sha256": "deadbeef"
            },
            "symbols": [
                {
                    "name": "flb_helper",
                    "decision": "derived",
                    "home_unit": "src/flb_helper.c",
                    "reason": null
                },
                {
                    "name": "weak_sym",
                    "decision": "refused",
                    "home_unit": null,
                    "reason": "weak-definition"
                }
            ]
        });
        let premise = parse_link_resolution_premise(valid.to_string().as_bytes())
            .expect("valid v1 link-resolution");
        assert_eq!(premise.home_for("flb_helper"), Some("src/flb_helper.c"));
        assert_eq!(premise.home_for("weak_sym"), None);
        assert!(premise.premise.contains("quirin-link-resolution/1"));
        assert!(premise.premise.contains("deadbeef"));

        // Wrong schema version is refused.
        let wrong_schema = json!({
            "schema": "quirin-link-resolution/99",
            "symbols": []
        });
        assert!(parse_link_resolution_premise(wrong_schema.to_string().as_bytes()).is_err());

        // Missing home_unit on a derived symbol is refused.
        let missing_home = json!({
            "schema": "quirin-link-resolution/1",
            "symbols": [
                {"name": "f", "decision": "derived", "home_unit": null, "reason": null}
            ]
        });
        assert!(parse_link_resolution_premise(missing_home.to_string().as_bytes()).is_err());

        // Unknown decision is refused.
        let bad_decision = json!({
            "schema": "quirin-link-resolution/1",
            "symbols": [
                {"name": "f", "decision": "maybe", "home_unit": "a.c"}
            ]
        });
        assert!(parse_link_resolution_premise(bad_decision.to_string().as_bytes()).is_err());

        // Duplicate derived symbol is refused.
        let dup_derived = json!({
            "schema": "quirin-link-resolution/1",
            "symbols": [
                {"name": "f", "decision": "derived", "home_unit": "a.c", "reason": null},
                {"name": "f", "decision": "derived", "home_unit": "b.c", "reason": null}
            ]
        });
        assert!(parse_link_resolution_premise(dup_derived.to_string().as_bytes()).is_err());
    }
}
