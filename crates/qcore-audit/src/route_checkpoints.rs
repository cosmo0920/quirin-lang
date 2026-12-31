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

//! Card **W45-CHECKPOINT-CONTRACTS-AND-CONFIGURED-ROUTES**: per-unit `.qo`
//! checkpoint sealing, resume and composition for the no-build `contracts`
//! route (`quirin-audit contracts --checkpoint-dir DIR [--resume]`) and the
//! configured route (`quirin-audit CONFIG.json --checkpoint-dir DIR [--resume]`).
//!
//! Each route uses its own [`Layout`] on the shared `.qo` binary container so
//! `current`, `pinned`, `contracts` and `configured` checkpoints can never be
//! confused with one another. Workers seal each completed unit atomically and
//! drop its report fragment before the next unit runs, keeping working-set
//! memory bounded to `--jobs` units rather than the whole corpus. On
//! `--resume`, a unit is reused only after its file verifies cleanly and its
//! full run and unit identity match; any change in configuration, flags,
//! contracts, environment, source or included headers fails closed by
//! recomputing the unit. Composition reads one sealed `.qo` at a time in route
//! order and publishes staged outputs atomically, reproducing the whole run's
//! report and sidecars byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use qcore_schemas::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::checkpoint::{
    AnalyzerIdentity, BinaryValue, CategoryCount, CheckpointReader, CompilerIdentity,
    ContractSetIdentity, CountsRecord, EnvironmentValue, Layout, LockDigest, PreparationFacts,
    assemble_as, content_sha256_as, encode, json_sha256,
};
use crate::checkpoint_run::{
    CheckpointOptions, RUN_RECORD, Staging, analyzer_identity, audit_environment, status_kib,
    validate_environment, write_atomically,
};
use crate::projection::AuditCounts;
use crate::report::{AuditReport, FragmentParts};

/// Schema version of `quirin-audit contracts` unit checkpoints.
pub const NO_BUILD_SCHEMA_VERSION: u32 = 1;
/// Sections of a `quirin-audit contracts` unit checkpoint, in file order.
pub const NO_BUILD_SECTIONS: [&str; 3] = ["contracts-identity", "contracts-unit", "provenance"];
/// Container layout for `quirin-audit contracts` unit checkpoints.
pub const NO_BUILD_LAYOUT: Layout = Layout {
    schema_version: NO_BUILD_SCHEMA_VERSION,
    sections: &NO_BUILD_SECTIONS,
};

/// Schema version of `quirin-audit CONFIG.json` unit checkpoints.
pub const CONFIGURED_SCHEMA_VERSION: u32 = 1;
/// Sections of a `quirin-audit CONFIG.json` unit checkpoint, in file order.
pub const CONFIGURED_SECTIONS: [&str; 3] = ["configured-identity", "configured-unit", "provenance"];
/// Container layout for `quirin-audit CONFIG.json` unit checkpoints.
pub const CONFIGURED_LAYOUT: Layout = Layout {
    schema_version: CONFIGURED_SCHEMA_VERSION,
    sections: &CONFIGURED_SECTIONS,
};

/// Side-output environment variables that a reused checkpoint cannot reproduce.
const REFUSED_SIDE_OUTPUTS: [(&str, &str); 3] = [
    (
        "QCORE_TYPED_PATH_PARITY",
        "a parity stream written while units are analysed, which a reused checkpoint would not write",
    ),
    (
        "QCORE_AUDIT_IR_DIR",
        "per-unit IR artifacts written while units are analysed, which a reused checkpoint would not write",
    ),
    (
        "QCORE_UNIT_TIMING",
        "per-unit timing records written while units are analysed, which a reused checkpoint would not write",
    ),
];

/// Refuse process-global modes that route checkpoints cannot faithfully reproduce.
pub(crate) fn validate_route_environment(allow_bounds: bool) -> Result<(), String> {
    validate_environment()?;
    if !allow_bounds && std::env::var_os(crate::projection::BOUNDS_SELECTION).is_some() {
        return Err(format!(
            "checkpoints refuse the bounds selection ({}) on this route: run without --checkpoint-dir",
            crate::projection::BOUNDS_SELECTION
        ));
    }
    for (variable, why) in REFUSED_SIDE_OUTPUTS {
        if std::env::var_os(variable).is_some() {
            return Err(format!("checkpoints refuse {variable}: {why}"));
        }
    }
    Ok(())
}

/// Stable, filesystem-safe `<label>` for one unit's `.qo` file.
pub(crate) fn unit_checkpoint_label(library: &str, file: &str, extra_key: &str) -> String {
    let mut prefix: String = library
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if prefix.is_empty() {
        prefix.push_str("unit");
    }
    let key = sha256_hex(format!("{library}\0{file}\0{extra_key}").as_bytes());
    format!("{prefix}-{}", &key[..16])
}

/// Warn about `.qo` files in `directory` that are not part of the current run's plan.
pub(crate) fn warn_stale_files(directory: &Path, expected_names: &BTreeSet<String>) {
    if let Ok(entries) = fs::read_dir(directory) {
        let mut stale = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".qo") && !expected_names.contains(name))
            .collect::<Vec<_>>();
        stale.sort();
        for name in stale {
            eprintln!("checkpoint {name}: not in this run's plan; left untouched");
        }
    }
}

/// Measurements of the run that sealed one unit checkpoint; excluded from
/// content digests and never an input to any verdict.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnitProvenance {
    pub wall_time_ms: u64,
    pub process_peak_rss_kib: Option<u64>,
    pub plain_preprocessing_elapsed_us: u64,
    pub syntax_validation_elapsed_us: u64,
    pub line_marked_preprocessing_elapsed_us: u64,
}

/// Serialized [`FragmentParts`] stored inside a unit checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoredFragment {
    pub rows: Vec<BinaryValue>,
    pub diagnostic_counts: Vec<CategoryCount>,
    pub bounds: Vec<BinaryValue>,
    pub bounds_evidence: Vec<BinaryValue>,
    pub null: Vec<BinaryValue>,
    pub null_evidence: Vec<BinaryValue>,
    pub callback_members: Vec<BinaryValue>,
}

impl StoredFragment {
    pub(crate) fn from_report(report: AuditReport) -> Result<Self, String> {
        let parts = report.into_fragment_parts_with_plugins()?;
        let values = |items: &[Value]| -> Result<Vec<BinaryValue>, String> {
            items.iter().map(BinaryValue::from_json).collect()
        };
        let callback_members = parts
            .callback_members
            .iter()
            .map(|facts| {
                BinaryValue::from_json(
                    &serde_json::to_value(facts).map_err(|error| error.to_string())?,
                )
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self {
            rows: values(&parts.units)?,
            diagnostic_counts: parts
                .diagnostic_counts
                .into_iter()
                .map(|(category, count)| CategoryCount {
                    category,
                    count: count as u64,
                })
                .collect(),
            bounds: values(&parts.bounds)?,
            bounds_evidence: values(&parts.bounds_evidence)?,
            null: values(&parts.null)?,
            null_evidence: values(&parts.null_evidence)?,
            callback_members,
        })
    }

    pub(crate) fn into_report(self, revision: &str) -> Result<AuditReport, String> {
        let jsons = |items: &[BinaryValue]| -> Result<Vec<Value>, String> {
            items.iter().map(BinaryValue::to_json).collect()
        };
        let mut diagnostic_counts = BTreeMap::new();
        for entry in &self.diagnostic_counts {
            let count = usize::try_from(entry.count).map_err(|error| error.to_string())?;
            if diagnostic_counts
                .insert(entry.category.clone(), count)
                .is_some()
            {
                return Err(format!(
                    "checkpoint repeats diagnostic category `{}`",
                    entry.category
                ));
            }
        }
        let callback_members = self
            .callback_members
            .iter()
            .map(|value| {
                serde_json::from_value::<crate::callback_member_fold::UnitFacts>(value.to_json()?)
                    .map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(AuditReport::from_fragment_parts(
            revision,
            FragmentParts {
                units: jsons(&self.rows)?,
                diagnostic_counts,
                bounds: jsons(&self.bounds)?,
                bounds_evidence: jsons(&self.bounds_evidence)?,
                null: jsons(&self.null)?,
                null_evidence: jsons(&self.null_evidence)?,
                callback_members,
            },
        ))
    }

    pub(crate) fn refutations(
        &self,
    ) -> Result<qcore_schemas::contract_refutation::RefutationTable, String> {
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(BinaryValue::to_json)
            .collect::<Result<_, _>>()?;
        Ok(crate::refuted_contracts::table_from_rows(rows.iter()))
    }

    pub(crate) fn bounds_refutations(&self) -> Result<BTreeSet<String>, String> {
        if self.bounds_evidence.is_empty() {
            return Ok(BTreeSet::new());
        }
        let evidence: Vec<Value> = self
            .bounds_evidence
            .iter()
            .map(BinaryValue::to_json)
            .collect::<Result<_, _>>()?;
        Ok(crate::bounds_evidence::refutation_table(&evidence))
    }
}

pub(crate) fn counts_to_record(counts: &AuditCounts) -> CountsRecord {
    let count = |value: usize| value as u64;
    CountsRecord {
        units: count(counts.units),
        data_only_units: count(counts.data_only_units),
        source_functions: count(counts.source_functions),
        projected_functions: count(counts.projected_functions),
        safe_units: count(counts.safe_units),
        pending_units: count(counts.pending_units),
        unsafe_units: count(counts.unsafe_units),
        unknown_units: count(counts.unknown_units),
        gateway_failures: count(counts.gateway_failures),
        absent_from_raw_scan_definitions: count(counts.absent_from_raw_scan_definitions),
        unanalyzable_definitions: count(counts.unanalyzable_definitions),
        enumeration_refused_units: count(counts.enumeration_refused_units),
        withheld_safe_units: count(counts.withheld_safe_units),
        prepared_units: count(counts.prepared_units),
        preparation_clang_invocations: count(counts.preparation_clang_invocations),
    }
}

pub(crate) fn record_to_counts(
    record: &CountsRecord,
    provenance: &UnitProvenance,
) -> Result<AuditCounts, String> {
    let count = |value: u64| usize::try_from(value).map_err(|error| error.to_string());
    Ok(AuditCounts {
        units: count(record.units)?,
        data_only_units: count(record.data_only_units)?,
        source_functions: count(record.source_functions)?,
        projected_functions: count(record.projected_functions)?,
        safe_units: count(record.safe_units)?,
        unsafe_units: count(record.unsafe_units)?,
        unknown_units: count(record.unknown_units)?,
        pending_units: count(record.pending_units)?,
        gateway_failures: count(record.gateway_failures)?,
        absent_from_raw_scan_definitions: count(record.absent_from_raw_scan_definitions)?,
        unanalyzable_definitions: count(record.unanalyzable_definitions)?,
        enumeration_refused_units: count(record.enumeration_refused_units)?,
        withheld_safe_units: count(record.withheld_safe_units)?,
        prepared_units: count(record.prepared_units)?,
        preparation_clang_invocations: count(record.preparation_clang_invocations)?,
        plain_preprocessing_elapsed_us: provenance.plain_preprocessing_elapsed_us,
        syntax_validation_elapsed_us: provenance.syntax_validation_elapsed_us,
        line_marked_preprocessing_elapsed_us: provenance.line_marked_preprocessing_elapsed_us,
    })
}

pub(crate) fn write_run_record(
    path: &Path,
    route: &str,
    jobs: usize,
    records: &[Value],
) -> Result<(), String> {
    let record = json!({
        "schema_version": 1,
        "route": route,
        "scope": "provenance of one checkpointed run: which units were reused or recomputed and why, with measured wall time and peak memory; not an input to any verdict",
        "jobs": jobs,
        "process_peak_rss_kib": status_kib("VmHWM:"),
        "groups": records,
    });
    let mut bytes = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

// ===========================================================================
// Route 1: `quirin-audit contracts` (no-build)
// ===========================================================================

/// Run-wide inputs every `contracts` unit checkpoint shares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractsRunIdentity {
    pub route: String,
    pub analyzer: AnalyzerIdentity,
    pub source_root: String,
    pub source_profile_sha256: String,
    pub contracts: ContractSetIdentity,
    pub compiler: CompilerIdentity,
    pub environment: Vec<EnvironmentValue>,
    pub member_facts_sha256: Option<String>,
    pub sync_facts_sha256: Option<String>,
    pub bounds_environment_sha256: Option<String>,
    pub bounds_refuted_table_sha256: Option<String>,
}

/// One `contracts` unit's inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractsUnitFingerprint {
    pub library: String,
    pub file: String,
    pub path: String,
    pub compile_record_sha256: String,
    pub raw_source_sha256: Option<String>,
    pub preprocessed_sha256: Option<String>,
    pub preparation: PreparationFacts,
}

/// Full identity section of a `contracts` unit checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractsCheckpointIdentity {
    pub run: ContractsRunIdentity,
    pub unit: ContractsUnitFingerprint,
}

/// Stored payload of one `contracts` unit checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractsUnitSection {
    pub output: String,
    pub fragment: StoredFragment,
    pub counts: CountsRecord,
    pub reason: Option<String>,
    pub file: BinaryValue,
}

fn contracts_run_disagreement(
    left: &ContractsRunIdentity,
    right: &ContractsRunIdentity,
) -> Option<&'static str> {
    if left.route != right.route {
        Some("route differs")
    } else if left.analyzer != right.analyzer {
        Some("analyzer build differs")
    } else if left.source_root != right.source_root
        || left.source_profile_sha256 != right.source_profile_sha256
    {
        Some("configuration differs")
    } else if left.contracts != right.contracts {
        Some("contract set differs")
    } else if left.compiler != right.compiler {
        Some("compiler differs")
    } else if left.environment != right.environment {
        Some("environment differs")
    } else if left.member_facts_sha256 != right.member_facts_sha256 {
        Some("member facts differ")
    } else if left.sync_facts_sha256 != right.sync_facts_sha256 {
        Some("sync facts differ")
    } else if left.bounds_environment_sha256.is_some() != right.bounds_environment_sha256.is_some()
    {
        Some("bounds selection differs")
    } else if left.bounds_refuted_table_sha256 != right.bounds_refuted_table_sha256 {
        Some("bounds refutation table differs")
    } else if left.bounds_environment_sha256 != right.bounds_environment_sha256 {
        Some("bounds environment differs")
    } else {
        None
    }
}

pub(crate) fn contracts_run_identity(
    audit: &crate::no_build::NoBuildAudit,
    contract_input: &crate::providers::ContractInput,
) -> Result<ContractsRunIdentity, String> {
    let revision_template = crate::checkpoint::exact_json(
        &serde_json::to_value(crate::contract_revision::template(
            audit.contracts(),
            audit.pins(),
        ))
        .map_err(|error| error.to_string())?,
    )?;
    let dependency = |name: &str| {
        audit
            .dependencies()
            .get(name)
            .cloned()
            .ok_or_else(|| format!("the audit has no `{name}` dependency digest"))
    };
    let locks = audit
        .pins()
        .lock_digests()
        .into_iter()
        .map(|(path, sha256)| LockDigest { path, sha256 })
        .collect();
    let contracts = ContractSetIdentity {
        manifest_sha256: dependency("resource_contract_manifest")?,
        sources_sha256: dependency("resource_contract_sources")?,
        provider_selection_sha256: contract_input
            .provider_record()
            .map(json_sha256)
            .transpose()?,
        evidence_sha256: audit
            .sidecar()
            .get("evidence_record")
            .map(json_sha256)
            .transpose()?,
        locks,
        pin_evaluation_sha256: sha256_hex(revision_template.as_bytes()),
        plugin_checks_sha256: audit
            .sidecar()
            .get("plugin_checks")
            .map(json_sha256)
            .transpose()?,
        refuted_table_sha256: qcore_schemas::contract_refutation::table_digest(
            audit.refuted_table(),
        ),
    };
    let member_facts_sha256 = audit
        .member_prepass()
        .map(|prepass| crate::member_prepass::facts_sha256(&prepass.facts))
        .transpose()?;
    let sync_facts_sha256 = audit
        .sync_prepass()
        .map(|prepass| encode("sync-facts", prepass.facts.as_ref()).map(|bytes| sha256_hex(&bytes)))
        .transpose()?;
    let (bounds_environment_sha256, bounds_refuted_table_sha256) =
        if std::env::var_os(crate::projection::BOUNDS_SELECTION).is_some() {
            let env = crate::bounds_selection::environment();
            let env_digest = json_sha256(&json!({
                "environment": env.digest(),
                "record": crate::bounds_selection::installed_record(),
            }))?;
            let refuted_digest = json_sha256(&json!(env.refuted.iter().collect::<Vec<_>>()))?;
            (Some(env_digest), Some(refuted_digest))
        } else {
            (None, None)
        };
    Ok(ContractsRunIdentity {
        route: "contracts".into(),
        analyzer: analyzer_identity()?,
        source_root: audit.root().display().to_string(),
        source_profile_sha256: audit.profile_sha256().to_owned(),
        contracts,
        compiler: CompilerIdentity {
            program: audit.compiler().program().to_owned(),
            version: audit.compiler().version().to_owned(),
            target: audit.compiler().target().to_owned(),
        },
        environment: audit_environment(&[])?,
        member_facts_sha256,
        sync_facts_sha256,
        bounds_environment_sha256,
        bounds_refuted_table_sha256,
    })
}

/// Seal one `contracts` unit checkpoint atomically and return its content digest.
pub(crate) fn seal_contracts_unit(
    path: &Path,
    identity: &ContractsCheckpointIdentity,
    unit: &ContractsUnitSection,
    provenance: &UnitProvenance,
) -> Result<String, String> {
    let sections = vec![
        (
            "contracts-identity",
            encode("contracts-identity", identity)?,
        ),
        ("contracts-unit", encode("contracts-unit", unit)?),
        ("provenance", encode("provenance", provenance)?),
    ];
    let bytes = assemble_as(NO_BUILD_LAYOUT, sections)?;
    write_atomically(path, &bytes)?;
    let reader = CheckpointReader::open_as(path, NO_BUILD_LAYOUT)?;
    content_sha256_as(NO_BUILD_LAYOUT, reader.manifest())
}

/// Check whether `path` is a valid `contracts` checkpoint matching `expected`.
/// Returns `Ok(content_sha256)` on match, or `Err(reason)` explaining why the
/// unit must be recomputed.
pub(crate) fn try_reuse_contracts_unit(
    path: &Path,
    expected: &ContractsCheckpointIdentity,
) -> Result<String, String> {
    if !path.exists() {
        return Err("no checkpoint".into());
    }
    let mut reader = CheckpointReader::open_as(path, NO_BUILD_LAYOUT)
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    let stored = reader
        .section::<ContractsCheckpointIdentity>("contracts-identity")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    if let Some(why) = contracts_run_disagreement(&stored.run, &expected.run) {
        return Err(why.into());
    }
    if stored.unit != expected.unit {
        return Err("unit inputs differ".into());
    }
    // Verify the remaining sections decode cleanly before trusting reuse.
    let _ = reader
        .section::<ContractsUnitSection>("contracts-unit")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    let _ = reader
        .section::<UnitProvenance>("provenance")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    content_sha256_as(NO_BUILD_LAYOUT, reader.manifest())
}

/// Read the sealed unit section and provenance from a verified `contracts` checkpoint.
pub(crate) fn read_contracts_unit(
    path: &Path,
) -> Result<(ContractsUnitSection, UnitProvenance), String> {
    let mut reader = CheckpointReader::open_as(path, NO_BUILD_LAYOUT)?;
    let unit = reader.section::<ContractsUnitSection>("contracts-unit")?;
    let provenance = reader.section::<UnitProvenance>("provenance")?;
    Ok((unit, provenance))
}

/// Run the no-build `contracts` route with per-unit `.qo` checkpoints, resume
/// and staged atomic publication.
pub(crate) fn run_contracts_checkpointed(
    mut audit: crate::no_build::NoBuildAudit,
    units: &[crate::no_build::Unit],
    contract_input: &crate::providers::ContractInput,
    jobs: usize,
    report: Option<&Path>,
    options: &CheckpointOptions,
) -> Result<bool, String> {
    validate_route_environment(true)?;
    fs::create_dir_all(&options.directory)
        .map_err(|error| format!("{}: {error}", options.directory.display()))?;
    let labels: Vec<String> = units
        .iter()
        .map(|unit| unit_checkpoint_label(&unit.library, &unit.file, ""))
        .collect();
    let expected_names: BTreeSet<String> =
        labels.iter().map(|label| format!("{label}.qo")).collect();
    warn_stale_files(&options.directory, &expected_names);

    let dispatch = crate::parallel::heaviest_first(
        &units
            .iter()
            .map(|unit| fs::metadata(&unit.path).map_or(0, |metadata| metadata.len()))
            .collect::<Vec<_>>(),
    );

    struct ContractsPhaseResult {
        paths: Vec<PathBuf>,
        records: Vec<Value>,
        refutations: qcore_schemas::contract_refutation::RefutationTable,
        bounds_refutations: BTreeSet<String>,
    }

    let run_phase = |audit: &mut crate::no_build::NoBuildAudit,
                     table: &qcore_schemas::contract_refutation::RefutationTable|
     -> Result<ContractsPhaseResult, String> {
        audit.set_refuted_table(table);
        let run_id = contracts_run_identity(audit, contract_input)?;
        let indexed: Vec<(usize, &crate::no_build::Unit, &str)> = units
            .iter()
            .enumerate()
            .map(|(index, unit)| (index, unit, labels[index].as_str()))
            .collect();
        let mut paths = Vec::with_capacity(units.len());
        let mut records = Vec::with_capacity(units.len());
        let mut refutations = qcore_schemas::contract_refutation::RefutationTable::new();
        let mut bounds_refutations = BTreeSet::new();
        crate::parallel::run_ordered(
            indexed,
            jobs,
            Some(dispatch.clone()),
            |(_, unit, label)| -> Result<
                (
                    PathBuf,
                    Value,
                    qcore_schemas::contract_refutation::RefutationTable,
                    BTreeSet<String>,
                ),
                String,
            > {
                let started = Instant::now();
                let path = options.directory.join(format!("{label}.qo"));
                let prepared = audit.prepare_unit(unit)?;
                let identity = ContractsCheckpointIdentity {
                    run: run_id.clone(),
                    unit: prepared.fingerprint.clone(),
                };
                if options.resume {
                    match try_reuse_contracts_unit(&path, &identity) {
                        Ok(content) => {
                            let (stored, _) = read_contracts_unit(&path)?;
                            let unit_refutations = stored.fragment.refutations()?;
                            let unit_bounds_refutations = stored.fragment.bounds_refutations()?;
                            let wall_time_ms = started.elapsed().as_millis() as u64;
                            let record = json!({
                                "group": label,
                                "decision": "reused",
                                "reason": "identity equal",
                                "wall_time_ms": wall_time_ms,
                                "content_sha256": content,
                            });
                            return Ok((path, record, unit_refutations, unit_bounds_refutations));
                        }
                        Err(reason) => {
                            let outcome = audit.evaluate_prepared(unit, prepared);
                            let products = outcome.result?;
                            let (stored, provenance) =
                                products.into_checkpoint_section(outcome.output, started)?;
                            let unit_refutations = stored.fragment.refutations()?;
                            let unit_bounds_refutations = stored.fragment.bounds_refutations()?;
                            let content =
                                seal_contracts_unit(&path, &identity, &stored, &provenance)?;
                            let record = json!({
                                "group": label,
                                "decision": "recomputed",
                                "reason": reason,
                                "wall_time_ms": provenance.wall_time_ms,
                                "content_sha256": content,
                            });
                            return Ok((path, record, unit_refutations, unit_bounds_refutations));
                        }
                    }
                }
                let outcome = audit.evaluate_prepared(unit, prepared);
                let products = outcome.result?;
                let (stored, provenance) =
                    products.into_checkpoint_section(outcome.output, started)?;
                let unit_refutations = stored.fragment.refutations()?;
                let unit_bounds_refutations = stored.fragment.bounds_refutations()?;
                let content = seal_contracts_unit(&path, &identity, &stored, &provenance)?;
                let record = json!({
                    "group": label,
                    "decision": "recomputed",
                    "reason": "resume not requested",
                    "wall_time_ms": provenance.wall_time_ms,
                    "content_sha256": content,
                });
                Ok((path, record, unit_refutations, unit_bounds_refutations))
            },
            |outcome| {
                let (path, record, unit_refutations, unit_bounds_refutations) = outcome?;
                eprintln!(
                    "checkpoint {}: {} ({})",
                    record["group"].as_str().unwrap_or_default(),
                    record["decision"].as_str().unwrap_or_default(),
                    record["reason"].as_str().unwrap_or_default(),
                );
                refutations.extend(unit_refutations);
                bounds_refutations.extend(unit_bounds_refutations);
                paths.push(path);
                records.push(record);
                Ok::<(), String>(())
            },
        )?;
        Ok(ContractsPhaseResult {
            paths,
            records,
            refutations,
            bounds_refutations,
        })
    };

    // Two-phase refutation withdrawal (custody + bounds), mirroring the whole run.
    let empty = qcore_schemas::contract_refutation::RefutationTable::new();
    let (paths, records, applied) = {
        crate::bounds_selection::apply_refutation_table(&BTreeSet::new());
        let phase1 = run_phase(&mut audit, &empty)?;
        if phase1.refutations.is_empty() && phase1.bounds_refutations.is_empty() {
            (phase1.paths, phase1.records, empty)
        } else {
            crate::bounds_selection::apply_refutation_table(&phase1.bounds_refutations);
            let phase2 = run_phase(&mut audit, &phase1.refutations)?;
            crate::refuted_contracts::settled(&phase1.refutations, &phase2.refutations)?;
            crate::refuted_contracts::bounds_settled(
                &phase1.bounds_refutations,
                &phase2.bounds_refutations,
            )?;
            (phase2.paths, phase2.records, phase1.refutations)
        }
    };
    audit.set_refuted_table(&applied);

    // Compose in unit order, reading one sealed `.qo` at a time.
    let mut counts_per_library = BTreeMap::<&str, usize>::new();
    for unit in units {
        *counts_per_library.entry(unit.library.as_str()).or_default() += 1;
    }
    let mut printed: Option<String> = None;
    for (unit, path) in units.iter().zip(paths.iter()) {
        let (stored, provenance) = read_contracts_unit(path)?;
        if printed.as_deref() != Some(unit.library.as_str()) {
            println!(
                "{}: {} selected unit(s)",
                unit.library,
                counts_per_library[unit.library.as_str()]
            );
            printed = Some(unit.library.clone());
        }
        print!("{}", stored.output);
        let fragment = stored.fragment.into_report("none")?;
        let counts = record_to_counts(&stored.counts, &provenance)?;
        let file = stored.file.to_json()?;
        audit.absorb_restored(fragment, counts, stored.reason, file)?;
    }

    // Stage outputs beside their final paths and publish atomically.
    let run_record_target = options.directory.join(RUN_RECORD);
    let mut staging = Staging::default();
    let staged_report = staging.file(report)?;
    let staged_run_record = staging
        .file(Some(&run_record_target))?
        .ok_or("the run record has a path")?;
    let counts = audit.finish(staged_report.as_deref())?;
    write_run_record(&staged_run_record, "contracts", jobs, &records)?;
    staging.finish().publish()?;
    crate::contract_dependencies::clear_premises_cache();
    Ok(counts.gateway_failures != 0)
}

// ===========================================================================
// Route 2: `quirin-audit CONFIG.json` (configured route)
// ===========================================================================

/// Run-wide inputs every `configured` unit checkpoint shares (within a slice).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfiguredRunIdentity {
    pub route: String,
    pub analyzer: AnalyzerIdentity,
    pub mode: String,
    pub checkout: String,
    pub source_revision: String,
    pub source_revision_policy: String,
    pub source_profile_sha256: String,
    pub compile_database_sha256: String,
    pub compile_target_prefix: Option<String>,
    pub task_dependencies_sha256: String,
    pub contracts: ContractSetIdentity,
    pub compiler: CompilerIdentity,
    pub environment: Vec<EnvironmentValue>,
}

/// One `configured` unit's inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfiguredUnitFingerprint {
    pub library: String,
    pub file: String,
    pub compile_record_sha256: String,
    pub raw_source_sha256: String,
    pub preprocessed_sha256: Option<String>,
    pub preparation: PreparationFacts,
}

/// Full identity section of a `configured` unit checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfiguredCheckpointIdentity {
    pub run: ConfiguredRunIdentity,
    pub unit: ConfiguredUnitFingerprint,
}

/// Stored payload of one `configured` unit checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfiguredUnitSection {
    pub output: String,
    pub file: String,
    pub source_sha256: String,
    pub compile_task: BinaryValue,
    pub fragment: StoredFragment,
    pub counts: CountsRecord,
}

fn configured_run_disagreement(
    left: &ConfiguredRunIdentity,
    right: &ConfiguredRunIdentity,
) -> Option<&'static str> {
    if left.route != right.route {
        Some("route differs")
    } else if left.analyzer != right.analyzer {
        Some("analyzer build differs")
    } else if left.contracts != right.contracts {
        Some("contract set differs")
    } else if left.mode != right.mode
        || left.checkout != right.checkout
        || left.source_profile_sha256 != right.source_profile_sha256
        || left.compile_database_sha256 != right.compile_database_sha256
        || left.compile_target_prefix != right.compile_target_prefix
        || left.task_dependencies_sha256 != right.task_dependencies_sha256
    {
        Some("configuration differs")
    } else if left.source_revision != right.source_revision
        || left.source_revision_policy != right.source_revision_policy
    {
        Some("source revision differs")
    } else if left.compiler != right.compiler {
        Some("compiler differs")
    } else if left.environment != right.environment {
        Some("environment differs")
    } else {
        None
    }
}

/// Seal one `configured` unit checkpoint atomically and return its content digest.
pub(crate) fn seal_configured_unit(
    path: &Path,
    identity: &ConfiguredCheckpointIdentity,
    unit: &ConfiguredUnitSection,
    provenance: &UnitProvenance,
) -> Result<String, String> {
    let sections = vec![
        (
            "configured-identity",
            encode("configured-identity", identity)?,
        ),
        ("configured-unit", encode("configured-unit", unit)?),
        ("provenance", encode("provenance", provenance)?),
    ];
    let bytes = assemble_as(CONFIGURED_LAYOUT, sections)?;
    write_atomically(path, &bytes)?;
    let reader = CheckpointReader::open_as(path, CONFIGURED_LAYOUT)?;
    content_sha256_as(CONFIGURED_LAYOUT, reader.manifest())
}

/// Check whether `path` is a valid `configured` checkpoint matching `expected`.
pub(crate) fn try_reuse_configured_unit(
    path: &Path,
    expected: &ConfiguredCheckpointIdentity,
) -> Result<String, String> {
    if !path.exists() {
        return Err("no checkpoint".into());
    }
    let mut reader = CheckpointReader::open_as(path, CONFIGURED_LAYOUT)
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    let stored = reader
        .section::<ConfiguredCheckpointIdentity>("configured-identity")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    if let Some(why) = configured_run_disagreement(&stored.run, &expected.run) {
        return Err(why.into());
    }
    if stored.unit != expected.unit {
        return Err("unit inputs differ".into());
    }
    let _ = reader
        .section::<ConfiguredUnitSection>("configured-unit")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    let _ = reader
        .section::<UnitProvenance>("provenance")
        .map_err(|error| format!("checkpoint refused: {error}"))?;
    content_sha256_as(CONFIGURED_LAYOUT, reader.manifest())
}

/// Read the sealed unit section and provenance from a verified `configured` checkpoint.
pub(crate) fn read_configured_unit(
    path: &Path,
) -> Result<(ConfiguredUnitSection, UnitProvenance), String> {
    let mut reader = CheckpointReader::open_as(path, CONFIGURED_LAYOUT)?;
    let unit = reader.section::<ConfiguredUnitSection>("configured-unit")?;
    let provenance = reader.section::<UnitProvenance>("provenance")?;
    Ok((unit, provenance))
}
