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

//! Card **FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT** (gateway rule 110): the
//! function-linker route (`quirin-audit current --function-linker`) publishes
//! no verdict better than the standard per-unit route's.
//!
//! The linker's Stage 1 worker analyses each unit once, through the standard
//! route's own per-unit projection
//! ([`crate::projection::project_prepared_unit_observed`]): the certificate
//! context recheck, the enumeration gate, the build-exclusion reason, the
//! withheld-`Pending` gate and the dependency-binding fold all apply. Card
//! **LINKER-SYNC-CENSUS** wires the `10p`/`10q` sync pre-pass
//! ([`crate::sync_prepass`]) into the route: when the pre-pass produces
//! [`qcore_c_gateway::sync_run_facts::RunSyncFacts`], its SHA-256 digest joins
//! [`gate_digest`] so cached `.qc` manifests are never reused across differing
//! sync facts, Stage 1 workers verify the digest and install the facts via
//! [`qcore_c_gateway::sync_run_facts::scoped`] (failing closed to a refused
//! gate when absent or mismatched), and Stage 2 installs the same facts in
//! [`qcore_c_gateway::function_linker::LinkContext`]. When the pre-pass does
//! not run or a site is not discharged, every such call keeps its per-unit
//! refusal. The published row becomes the unit's [`UnitGate`]: every function's typed
//! verdict is joined with its row status (an unprojected function is
//! `Unknown`) and the unit's linked verdict with the row's. The run folds the
//! linker cannot compute per unit fail closed: a `Safe` or `Pending` function
//! resting on a member-invoking or result-state declaration is `Unknown`
//! (the run's member facts are not read, rule 12n), and the lifetime fold runs
//! with no run evidence, so it demotes every row with a lifetime root.
//!
//! The route side ([`unit_precondition`], [`refuse_unsupported_opt_ins`])
//! carries what the standard route checks before analysing a unit: the
//! library's unresolved evidence, the Monkey copy's mismatch and the pinned
//! source bytes; and it refuses the opt-in selections the linker does not
//! publish rather than omitting them silently. Orchestration only: no
//! modelled function computes anything new, so no Lean definition changes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use qcore_c_gateway::ClangIdentity;
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, ExtractionReceipt, UnitGate, UnitGateRecord, extract_prepared_unit_gated,
    typed_results_from,
};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::compile_db::{CompileEntry, EffectiveInput, compile_task_identity};
use crate::projection::{AuditCounts, PreparedAuditCertificateContext};
use crate::report::AuditReport;

/// The gate's version, part of every task digest: a manifest extracted
/// without this gate (or under another version) is never reused.
///
/// Bumped from `"rule-110/1"` to `"rule-110/2"` to invalidate v14 /
/// `"rule-110/1"` cached gates for schema v15 run-facts and
/// `LinkContext`/link-standing-aware manifests.
pub const GATE_VERSION: &str = "rule-110/2";

/// The standard route's per-unit context, handed to an isolated worker.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitParityContext {
    pub library: String,
    /// The unit's repository path, as the standard route's row names it.
    pub file: String,
    pub revision: String,
    /// The run's captured compiler identity; a worker whose own capture
    /// differs gates every function `Unknown`.
    pub compiler: Value,
    pub dependencies: BTreeMap<String, String>,
    pub source_profile_sha256: String,
    /// SHA-256 of the run's user-crate checker verdicts (`PluginLinks`), when
    /// any checker binding is active; included in [`gate_digest`] so `.qc`
    /// manifests are never reused across different checker verdicts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_links_sha256: Option<String>,
    /// Card LINKER-RUN-MEMBER-FACTS (rule 12n): SHA-256 of the run's
    /// `RunMemberFacts` pre-pass payload, when active; included in
    /// [`gate_digest`] so `.qc` manifests are never reused across different
    /// member facts or between absent and present facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_facts_sha256: Option<String>,
    /// Card LINKER-SYNC-CENSUS: SHA-256 of the run's `10p`/`10q` census facts
    /// ([`qcore_c_gateway::sync_run_facts::RunSyncFacts`]), when the sync
    /// pre-pass produced facts; included in [`gate_digest`] so `.qc` manifests
    /// are never reused across differing sync facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_facts_sha256: Option<String>,
}

/// The opt-in selections whose rows only the standard route publishes.
const STANDARD_ONLY_SELECTIONS: [&str; 5] = [
    crate::projection::BOUNDS_SELECTION,
    crate::projection::NULL_SELECTION,
    crate::projection::LOOP_MEASURE_SELECTION,
    crate::outer_selection::PROJECTION,
    crate::ledger_selection::LEDGER_SELECTION,
];

/// Refuse a function-linker run that asks for a property the route does not
/// publish, rather than omitting it.
pub fn refuse_unsupported_opt_ins() -> Result<(), String> {
    let set = STANDARD_ONLY_SELECTIONS
        .iter()
        .filter(|name| std::env::var_os(name).is_some())
        .copied()
        .collect::<Vec<_>>();
    if !set.is_empty() {
        return Err(format!(
            "--function-linker publishes no property selection; {} {} set (rule 110): run without --function-linker",
            set.join(", "),
            if set.len() == 1 { "is" } else { "are" }
        ));
    }
    Ok(())
}

/// What the standard route refuses before it analyses a configured unit: the
/// group's unresolved evidence, then the pinned source bytes.
pub fn unit_precondition(
    checkout: &Path,
    revision: &str,
    expected_source: &Path,
    entry: &CompileEntry,
    unresolved: Option<&str>,
) -> Option<String> {
    let canonical = match expected_source.canonicalize() {
        Ok(path) => path,
        Err(error) => return Some(error.to_string()),
    };
    let bytes = match std::fs::read(&entry.file) {
        Ok(bytes) => bytes,
        Err(error) => return Some(error.to_string()),
    };
    if let Err(refusal) = crate::verify_pinned_bytes(checkout, revision, &canonical, &bytes) {
        return Some(refusal.reason().to_owned());
    }
    if std::str::from_utf8(&bytes).is_err() {
        return Some("source is not UTF-8".into());
    }
    unresolved.map(str::to_owned)
}

/// One label per task: a repeated label gets `#1`, `#2`, ... in order.
#[must_use]
pub fn distinct_labels(labels: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeMap::<String, usize>::new();
    labels
        .into_iter()
        .map(|label| {
            let count = seen.entry(label.clone()).or_default();
            let out = if *count == 0 {
                label
            } else {
                format!("{label}#{count}")
            };
            *count += 1;
            out
        })
        .collect()
}

/// The digest of the inputs the gate reads beyond the unit's own task.
#[must_use]
pub fn gate_digest(context: &UnitParityContext) -> String {
    gate_digest_with_link_standing(context, None)
}

/// Like [`gate_digest`], also folding an optional
/// `derived_link_standing_digest` when `Some` so manifests extracted under
/// different derived link-standing inputs never reuse each other's cached
/// gate.
#[must_use]
pub fn gate_digest_with_link_standing(
    context: &UnitParityContext,
    derived_link_standing_digest: Option<&str>,
) -> String {
    let mut payload = format!(
        "{GATE_VERSION}\0{}\0{}\0{}\0{}\0{:?}\0{}\0{}",
        context.library,
        context.file,
        context.revision,
        context.source_profile_sha256,
        context.dependencies,
        context.plugin_links_sha256.as_deref().unwrap_or(""),
        context.sync_facts_sha256.as_deref().unwrap_or(""),
    );
    if let Some(member_facts_sha256) = &context.member_facts_sha256 {
        payload.push('\0');
        payload.push_str(member_facts_sha256);
    }
    if let Some(link_standing_digest) = derived_link_standing_digest {
        payload.push('\0');
        payload.push_str(link_standing_digest);
    }
    qcore_schemas::sha256_hex(payload.as_bytes())
}

/// Binary `.qm` magic bytes for compact pre-pass member-facts files.
const QM_MAGIC: [u8; 2] = *b"QM";
/// Binary `.qm` format version (big-endian `u16`).
/// Version 2 encodes `lifetime_evidence` as JSON bytes inside the postcard
/// frame so `#[serde(skip_serializing_if)]` fields in `RunEvidence` round-trip
/// cleanly through non-self-describing `postcard`.
const QM_FORMAT_VERSION: u16 = 2;
/// Guard bytes that text-mode transfers corrupt (matches `.qc`/`.qo`).
const QM_GUARD: [u8; 4] = *b"\r\n\x1a\n";
/// Header length: magic(2) + version(2) + guard(4).
const QM_HEADER_LEN: usize = 8;

mod lifetime_evidence_serde {
    use std::fmt;

    use qcore_c_gateway::loop_lifetime_summary::RunEvidence;
    use serde::de::{Error as DeError, SeqAccess, Visitor};
    use serde::ser::Error as SerError;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        evidence: &Option<RunEvidence>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            evidence.serialize(serializer)
        } else {
            // `RunEvidence` contains `#[serde(skip_serializing_if)]` fields
            // that non-self-describing binary formats (`postcard`) cannot
            // deserialize positionally; encode as canonical JSON bytes inside
            // the `.qm` binary frame.
            match evidence {
                None => serializer.serialize_bytes(&[]),
                Some(ev) => {
                    let json = serde_json::to_vec(ev).map_err(S::Error::custom)?;
                    serializer.serialize_bytes(&json)
                }
            }
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<RunEvidence>, D::Error> {
        if deserializer.is_human_readable() {
            Option::<RunEvidence>::deserialize(deserializer)
        } else {
            struct BytesVisitor;
            impl<'de> Visitor<'de> for BytesVisitor {
                type Value = Option<RunEvidence>;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("JSON-encoded Option<RunEvidence> byte buffer")
                }

                fn visit_borrowed_bytes<E: DeError>(self, v: &'de [u8]) -> Result<Self::Value, E> {
                    if v.is_empty() {
                        Ok(None)
                    } else {
                        serde_json::from_slice(v).map(Some).map_err(E::custom)
                    }
                }

                fn visit_bytes<E: DeError>(self, v: &[u8]) -> Result<Self::Value, E> {
                    if v.is_empty() {
                        Ok(None)
                    } else {
                        serde_json::from_slice(v).map(Some).map_err(E::custom)
                    }
                }

                fn visit_byte_buf<E: DeError>(self, v: Vec<u8>) -> Result<Self::Value, E> {
                    if v.is_empty() {
                        Ok(None)
                    } else {
                        serde_json::from_slice(&v).map(Some).map_err(E::custom)
                    }
                }

                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                    let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                    while let Some(byte) = seq.next_element::<u8>()? {
                        out.push(byte);
                    }
                    if out.is_empty() {
                        Ok(None)
                    } else {
                        serde_json::from_slice(&out)
                            .map(Some)
                            .map_err(DeError::custom)
                    }
                }
            }

            deserializer.deserialize_bytes(BytesVisitor)
        }
    }
}

/// Compact pre-pass member-facts bundle stored on disk as a content-addressed
/// `.qm` binary file for isolated Stage 1 workers.
///
/// Strips per-unit `lifetime_source` (>95% of serialized `RunMemberFacts` size)
/// and carries the coordinator's precomputed
/// [`qcore_c_gateway::loop_lifetime_summary::RunEvidence`] so workers never
/// hold raw `lifetime_source` in memory.
#[derive(Debug, Serialize, Deserialize)]
pub struct WorkerMemberFacts {
    pub facts: qcore_c_gateway::member_run_facts::RunMemberFacts,
    #[serde(with = "lifetime_evidence_serde")]
    pub lifetime_evidence: Option<qcore_c_gateway::loop_lifetime_summary::RunEvidence>,
}

/// Write a compact `.qm` binary file under `<fragments_dir>/member-facts/<sha256>.qm`
/// and return `(path, sha256)`.
pub fn write_worker_member_facts_qm(
    fragments_dir: &Path,
    facts: &qcore_c_gateway::member_run_facts::RunMemberFacts,
    contracts: &ResourceContracts,
) -> Result<(std::path::PathBuf, String), String> {
    let lifetime_evidence = crate::loop_lifetime_fold::is_active(contracts)
        .then(|| qcore_c_gateway::loop_lifetime_summary::run_evidence(facts, contracts));
    let bundle = WorkerMemberFacts {
        facts: facts.without_lifetime_source(),
        lifetime_evidence,
    };
    let mut frame = Vec::with_capacity(QM_HEADER_LEN);
    frame.extend_from_slice(&QM_MAGIC);
    frame.extend_from_slice(&QM_FORMAT_VERSION.to_be_bytes());
    frame.extend_from_slice(&QM_GUARD);
    let frame =
        postcard::to_extend(&bundle, frame).map_err(|e| format!("worker .qm encode: {e}"))?;
    drop(bundle);
    let digest = qcore_schemas::sha256_hex(&frame);
    let dir = fragments_dir.join("member-facts");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let destination = dir.join(format!("{digest}.qm"));
    if !destination.exists() {
        let tmp = dir.join(format!("tmp-{}-{digest}.qm", std::process::id()));
        std::fs::write(&tmp, &frame).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if let Err(error) = std::fs::rename(&tmp, &destination) {
            let _ = std::fs::remove_file(&tmp);
            if !destination.exists() {
                return Err(format!("{}: {error}", destination.display()));
            }
        }
    }
    Ok((destination, digest))
}

/// Read and fail-closed-verify a `.qm` binary member-facts file against its
/// expected SHA-256 digest.
pub fn read_worker_member_facts_qm(
    path: &Path,
    expected_sha256: &str,
) -> Result<WorkerMemberFacts, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if qcore_schemas::sha256_hex(&bytes) != expected_sha256 {
        return Err("worker .qm member-facts digest mismatch".into());
    }
    if bytes.len() < QM_HEADER_LEN {
        return Err("worker .qm member-facts file is truncated".into());
    }
    if bytes[0..2] != QM_MAGIC {
        return Err("worker .qm magic mismatch".into());
    }
    let version = u16::from_be_bytes([bytes[2], bytes[3]]);
    if version != QM_FORMAT_VERSION {
        return Err(format!("unsupported worker .qm format version: {version}"));
    }
    if bytes[4..8] != QM_GUARD {
        return Err("worker .qm guard mismatch (corrupted transfer)".into());
    }
    let (bundle, trailing): (WorkerMemberFacts, &[u8]) =
        postcard::take_from_bytes(&bytes[QM_HEADER_LEN..])
            .map_err(|e| format!("{}: worker .qm decode: {e}", path.display()))?;
    if !trailing.is_empty() {
        return Err(format!(
            "{}: worker .qm payload has {} trailing byte(s)",
            path.display(),
            trailing.len()
        ));
    }
    Ok(bundle)
}

/// How Stage 1 receives the run's member facts: either the full in-process
/// `RunMemberFacts` (whose `facts_sha256` is verified against `context`), or a
/// compact `.qm` worker bundle already verified by raw-byte SHA-256.
pub enum WorkerMemberFactsInput {
    Full(Option<std::sync::Arc<qcore_c_gateway::member_run_facts::RunMemberFacts>>),
    Precomputed {
        facts: std::sync::Arc<qcore_c_gateway::member_run_facts::RunMemberFacts>,
        lifetime_evidence: Option<qcore_c_gateway::loop_lifetime_summary::RunEvidence>,
    },
}

/// How Stage 1 receives user-crate checker links: either the full in-process
/// `PluginLinks` (whose `digest()` is verified against `context`), or a compact
/// worker copy already verified by raw-byte SHA-256.
pub enum WorkerPluginLinksInput {
    Full(Option<std::sync::Arc<crate::user_plugins::PluginLinks>>),
    Verified(std::sync::Arc<crate::user_plugins::PluginLinks>),
}

/// Stage 1 under the gate: analyse the unit through the standard projection
/// once (joining any user-crate checker verdicts in `plugin_links` and
/// installing `member_facts` and verified `10p`/`10q` `sync_facts` when
/// computed for the run), then extract its fragments floored by the published row.
#[allow(clippy::too_many_arguments)]
pub fn extract_gated(
    store: &BinaryFragmentStore,
    entry: &CompileEntry,
    unit: &C11TranslationUnit<'_>,
    unit_label: String,
    task_digest: String,
    contracts: &ResourceContracts,
    context: &UnitParityContext,
    plugin_links: Option<std::sync::Arc<crate::user_plugins::PluginLinks>>,
    member_facts: Option<std::sync::Arc<qcore_c_gateway::member_run_facts::RunMemberFacts>>,
    sync_facts: Option<std::sync::Arc<qcore_c_gateway::sync_run_facts::RunSyncFacts>>,
) -> Result<ExtractionReceipt, String> {
    extract_gated_with_worker_inputs(
        store,
        entry,
        unit,
        unit_label,
        task_digest,
        contracts,
        context,
        WorkerPluginLinksInput::Full(plugin_links),
        WorkerMemberFactsInput::Full(member_facts),
        sync_facts,
    )
}

/// Stage 1 under the gate for isolated workers using compact `.qm` member-facts
/// and compact worker plugin-links payloads.
#[allow(clippy::too_many_arguments)]
pub fn extract_gated_with_worker_inputs(
    store: &BinaryFragmentStore,
    entry: &CompileEntry,
    unit: &C11TranslationUnit<'_>,
    unit_label: String,
    task_digest: String,
    contracts: &ResourceContracts,
    context: &UnitParityContext,
    plugin_links: WorkerPluginLinksInput,
    member_facts: WorkerMemberFactsInput,
    sync_facts: Option<std::sync::Arc<qcore_c_gateway::sync_run_facts::RunSyncFacts>>,
) -> Result<ExtractionReceipt, String> {
    let prepared = prepare_translation_unit(unit);
    let mut typed = BTreeMap::new();
    let gate = (|| -> Result<UnitGate, String> {
        let compiler = ClangIdentity::capture()?;
        if serde_json::to_value(&compiler).map_err(|error| error.to_string())? != context.compiler {
            return Err("the worker's compiler identity differs from the run's".into());
        }
        let verified_plugin_links = match (&context.plugin_links_sha256, plugin_links) {
            (Some(expected_digest), WorkerPluginLinksInput::Full(links)) => {
                let links = links.ok_or("missing user-crate checker links in isolated worker")?;
                if links.digest()? != *expected_digest {
                    return Err(
                        "user-crate checker links digest mismatch in isolated worker".into(),
                    );
                }
                Some(links)
            }
            (Some(_), WorkerPluginLinksInput::Verified(links)) => Some(links),
            (None, WorkerPluginLinksInput::Full(links)) => links,
            (None, WorkerPluginLinksInput::Verified(_)) => {
                return Err(
                    "unexpected user-crate checker links without digest in isolated worker".into(),
                );
            }
        };
        let (active_member_facts, precomputed_lifetime) =
            match (&context.member_facts_sha256, member_facts) {
                (Some(expected_digest), WorkerMemberFactsInput::Full(facts)) => {
                    let facts = facts.ok_or("missing run member facts in isolated worker")?;
                    if crate::member_prepass::facts_sha256(&facts)? != *expected_digest {
                        return Err("run member facts digest mismatch in isolated worker".into());
                    }
                    (Some(facts), None)
                }
                (
                    Some(_),
                    WorkerMemberFactsInput::Precomputed {
                        facts,
                        lifetime_evidence,
                    },
                ) => (Some(facts), Some(lifetime_evidence)),
                (None, WorkerMemberFactsInput::Full(facts)) => (facts, None),
                (None, WorkerMemberFactsInput::Precomputed { .. }) => {
                    return Err(
                        "unexpected run member facts without digest in isolated worker".into(),
                    );
                }
            };
        match (&context.sync_facts_sha256, &sync_facts) {
            (Some(expected_digest), Some(facts)) => {
                if facts.digest()? != *expected_digest {
                    return Err("sync pre-pass facts digest mismatch in isolated worker".into());
                }
            }
            (Some(_), None) => {
                return Err("missing sync pre-pass facts in isolated worker".into());
            }
            (None, Some(_)) => {
                return Err(
                    "unexpected sync pre-pass facts without digest in isolated worker".into(),
                );
            }
            (None, None) => {}
        }
        let validation = prepared.validation_error().map(ToString::to_string);
        let identity = compile_task_identity(
            entry,
            unit,
            match prepared.preprocessed_source() {
                Ok(source) => EffectiveInput::Accepted(source),
                Err(_) => EffectiveInput::Rejected(
                    validation
                        .as_deref()
                        .unwrap_or("preprocessing rejected the unit"),
                ),
            },
            &compiler,
            context.dependencies.clone(),
        )?;
        let mut report = AuditReport::new(&context.revision);
        if let Some(links) = verified_plugin_links {
            report.set_plugin_links(links);
        }
        let mut counts = AuditCounts::default();
        let mut out = String::new();
        qcore_c_gateway::with_audit_unit_lifetimes(|| {
            qcore_c_gateway::member_run_facts::scoped(active_member_facts.clone(), || {
                qcore_c_gateway::sync_run_facts::scoped(sync_facts, || {
                    crate::projection::project_prepared_unit_observed(
                        &context.library,
                        &context.file,
                        &prepared,
                        contracts,
                        &[],
                        None,
                        PreparedAuditCertificateContext {
                            compile_task_identity: &identity,
                            source_profile_sha256: &context.source_profile_sha256,
                        },
                        &mut report,
                        &mut counts,
                        &mut out,
                        &mut |result| {
                            typed = typed_results_from(result, &unit_label, contracts, &prepared)
                        },
                    )
                })
            })
        })?;
        let row = report
            .last_unit_mut()
            .ok_or("the standard projection published no row")?;
        Ok(gate_from_row_with_facts_and_evidence(
            row,
            contracts,
            active_member_facts.as_deref(),
            precomputed_lifetime.as_ref().map(|opt| opt.as_ref()),
        ))
    })()
    .unwrap_or_else(|reason| refused_gate(&reason));
    // All of `member_facts`, `plugin_links`, `sync_facts`, `report`, `out`,
    // and Clang reuse caches have now been dropped before fragment extraction.
    crate::parallel::reclaim_allocator_pages();
    extract_prepared_unit_gated(
        store,
        prepared,
        unit_label,
        task_digest,
        contracts,
        typed,
        Some(gate),
    )
}

/// Every function `Unknown` (none listed), the unit `Unknown` with `reason`.
#[must_use]
pub fn refused_gate(reason: &str) -> UnitGate {
    UnitGate {
        unit: Some(UnitGateRecord {
            verdict: Verdict::Unknown,
            reason: Some(format!("{reason} (rule 110)")),
        }),
        functions: BTreeMap::new(),
    }
}

const RUN_FOLD_REASON: &str = "rests on a member-invoking or result-state declaration whose run facts the function-linker route does not read (callback-member-open; rule 110)";

const OPEN_MEMBER_FOLD_REASON: &str = "rests on a member-invoking declaration whose invoked member is open in the run's member facts (callback-member-open; rule 12n/110)";

/// Read the published row as the unit's gate, after the fail-closed run folds
/// (with no run member facts installed).
#[cfg(test)]
pub(crate) fn gate_from_row(row: &mut Value, contracts: &ResourceContracts) -> UnitGate {
    gate_from_row_with_member_facts(row, contracts, None)
}

/// Card **LINKER-RUN-MEMBER-FACTS** (rules 12n & 110): read the published row
/// as the unit's gate, folding against `member_facts` when present.
///
/// * When `member_facts` is `None`, every `Safe`/`Pending` function relying on
///   a member-invoking or result-state declaration is demoted to `Unknown`
///   (`callback-member-open`), and the loop-lifetime fold runs with no run
///   evidence.
/// * When `member_facts` is `Some(facts)`, a `Safe`/`Pending` function relying
///   on a member-invoking declaration stays un-demoted if and only if every
///   invoked member of that declaration is closed in `facts`; any open or
///   missing member demotes it fail-closed to `Unknown`. Result-state
///   (`constructed_declarations`) still demote fail-closed because per-unit
///   `UnitFacts.state` is not carried by `RunMemberFacts`. The loop-lifetime
///   fold runs with `Some(facts)`.
#[cfg(test)]
pub(crate) fn gate_from_row_with_member_facts(
    row: &mut Value,
    contracts: &ResourceContracts,
    member_facts: Option<&qcore_c_gateway::member_run_facts::RunMemberFacts>,
) -> UnitGate {
    gate_from_row_with_facts_and_evidence(row, contracts, member_facts, None)
}

fn gate_from_row_with_facts_and_evidence(
    row: &mut Value,
    contracts: &ResourceContracts,
    member_facts: Option<&qcore_c_gateway::member_run_facts::RunMemberFacts>,
    precomputed_lifetime: Option<Option<&qcore_c_gateway::loop_lifetime_summary::RunEvidence>>,
) -> UnitGate {
    let member_decls = crate::callback_member_fold::member_declarations(contracts);
    let constructed_decls: BTreeSet<String> =
        crate::callback_member_fold::constructed_declarations(contracts)
            .into_keys()
            .collect();
    let run_closures = member_facts.map(|facts| {
        crate::callback_member_fold::FoldEnvironment::of(contracts).run_closures(facts)
    });
    let mut demoted = false;
    let mut demote_reason: Option<&'static str> = None;
    for function in row["functions"].as_array_mut().into_iter().flatten() {
        if !matches!(function["status"].as_str(), Some("Safe" | "Pending")) {
            continue;
        }
        let decls: Vec<&str> = function["contract_dependencies"]["declarations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let relies_on_constructed = decls.iter().any(|name| constructed_decls.contains(*name));
        let member_demote = decls.iter().find_map(|name| {
            let members = member_decls.get(*name)?;
            match &run_closures {
                None => Some(RUN_FOLD_REASON),
                Some(closures) => {
                    let any_open = members
                        .iter()
                        .any(|member| closures.get(member).is_none_or(Result::is_err));
                    any_open.then_some(OPEN_MEMBER_FOLD_REASON)
                }
            }
        });
        let reason = if relies_on_constructed {
            Some(RUN_FOLD_REASON)
        } else {
            member_demote
        };
        if let Some(reason) = reason {
            function["status"] = json!("Unknown");
            if let Some(diagnostics) = function["diagnostics"].as_array_mut() {
                diagnostics.push(json!({"line": 0, "description": reason}));
            }
            demoted = true;
            demote_reason.get_or_insert(reason);
        }
    }
    let mut counts = BTreeMap::new();
    match precomputed_lifetime {
        Some(evidence) => {
            if crate::loop_lifetime_fold::is_active(contracts) {
                crate::loop_lifetime_fold::fold_evidence(
                    std::slice::from_mut(row),
                    evidence,
                    &mut counts,
                );
            }
        }
        None => {
            crate::loop_lifetime_fold::fold(
                std::slice::from_mut(row),
                contracts,
                member_facts,
                &mut counts,
            );
        }
    }
    if demoted && matches!(row["status"].as_str(), Some("Safe" | "Pending")) {
        row["status"] = json!("Unknown");
    }
    let status = row["status"].as_str().unwrap_or("");
    let reason = row["reason"].as_str().map(str::to_owned);
    let unit = match status.parse::<Verdict>() {
        Ok(Verdict::Safe) => None,
        Ok(verdict) => Some(UnitGateRecord {
            verdict,
            reason: reason
                .or_else(|| demoted.then(|| demote_reason.unwrap_or(RUN_FOLD_REASON).to_owned())),
        }),
        // `gateway_failure`, `data_only` or anything else: never a verdict.
        Err(_) => Some(UnitGateRecord {
            verdict: Verdict::Unknown,
            reason: Some(match reason {
                Some(reason) => format!("{status}: {reason}"),
                None => format!("{status} (no function verdict published)"),
            }),
        }),
    };
    let functions = row["functions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|function| {
            let name = function["function"].as_str()?.to_owned();
            let verdict = function["status"]
                .as_str()
                .and_then(|status| status.parse::<Verdict>().ok())
                .unwrap_or(Verdict::Unknown);
            let mut explanation: Vec<(usize, String)> = function["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|diagnostic| {
                    (
                        diagnostic["line"].as_u64().unwrap_or(0) as usize,
                        diagnostic["description"]
                            .as_str()
                            .unwrap_or("standard per-unit diagnostic")
                            .to_owned(),
                    )
                })
                .collect();
            for link in function["plugin_links"].as_array().into_iter().flatten() {
                let link_verdict = link["verdict"].as_str().unwrap_or("Unknown");
                if link_verdict == "Safe" {
                    continue;
                }
                let callee = link["callee"].as_str().unwrap_or("<callee>");
                let plugin = link["plugin"].as_str().unwrap_or("<plugin>");
                let detail = link["reasons"]
                    .as_array()
                    .and_then(|reasons| reasons.first())
                    .and_then(|reason| reason["detail"].as_str())
                    .unwrap_or("checker verdict joined");
                explanation.push((
                    0,
                    format!("checker {plugin} ({callee}): {link_verdict}: {detail}"),
                ));
            }
            Some((name, (verdict, explanation)))
        })
        .collect();
    UnitGate { unit, functions }
}

// Card FQ-63: shared with `subcommand_plugins`'s vector binding (a second
// `#[path]` module of the same file is `clippy::duplicate_mod`).
#[cfg(test)]
#[path = "../../qcore-c-gateway/tests/support/decision_vectors.rs"]
pub(crate) mod decision_vectors;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_status_floors_its_unit_and_functions() {
        let mut row = json!({
            "status": "Unknown", "reason": "enumeration completeness refused",
            "functions": [
                {"function": "f", "status": "Safe", "diagnostics": []},
                {"function": "g", "status": "Unknown",
                 "diagnostics": [{"line": 3, "description": "call to uncontracted function"}]}
            ]
        });
        let gate = gate_from_row(&mut row, &ResourceContracts::default());
        let unit = gate.unit.expect("an Unknown row floors its unit");
        assert_eq!(unit.verdict, Verdict::Unknown);
        assert_eq!(gate.functions["f"].0, Verdict::Safe);
        assert_eq!(gate.functions["g"].0, Verdict::Unknown);
        assert_eq!(gate.functions["g"].1[0].0, 3);
    }

    #[test]
    fn gate_from_row_preserves_joined_checker_verdict_and_diagnostics() {
        let mut row = json!({
            "status": "Pending",
            "reason": "checker requires human review",
            "functions": [
                {
                    "function": "caller",
                    "status": "Pending",
                    "host_status": "Safe",
                    "diagnostics": [],
                    "plugin_links": [
                        {
                            "callee": "sqlite3_open",
                            "plugin": "quirin-provider-sqlite",
                            "verdict": "Pending",
                            "reasons": [{"code": "external_checker_review", "detail": "body assertion requires review"}]
                        },
                        {
                            "callee": "sqlite3_close",
                            "plugin": "quirin-provider-sqlite",
                            "verdict": "Safe",
                            "reasons": []
                        }
                    ]
                }
            ]
        });
        let gate = gate_from_row(&mut row, &ResourceContracts::default());
        assert_eq!(
            gate.unit.expect("Pending unit floor").verdict,
            Verdict::Pending
        );
        let (verdict, diagnostics) = &gate.functions["caller"];
        assert_eq!(*verdict, Verdict::Pending);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].1.contains("quirin-provider-sqlite"));
        assert!(diagnostics[0].1.contains("sqlite3_open"));
    }

    #[test]
    fn a_safe_row_sets_no_unit_floor_and_a_failure_is_unknown() {
        let mut safe = json!({"status": "Safe", "functions": []});
        assert!(
            gate_from_row(&mut safe, &ResourceContracts::default())
                .unit
                .is_none()
        );
        for status in ["gateway_failure", "data_only"] {
            let mut row = json!({"status": status, "functions": []});
            let gate = gate_from_row(&mut row, &ResourceContracts::default());
            assert_eq!(gate.unit.expect("floored").verdict, Verdict::Unknown);
        }
    }

    #[test]
    fn a_repeated_label_is_numbered_in_order() {
        let labels = distinct_labels(["a".to_owned(), "b".to_owned(), "a".to_owned()]);
        assert_eq!(labels, ["a", "b", "a#1"]);
    }

    #[test]
    fn a_refused_gate_lists_no_function() {
        let gate = refused_gate("compiler differs");
        assert!(gate.functions.is_empty());
        assert_eq!(gate.unit.expect("floored").verdict, Verdict::Unknown);
    }

    #[test]
    fn gate_version_is_rule_110_2_and_link_standing_digest_changes_gate_digest() {
        assert_eq!(GATE_VERSION, "rule-110/2");

        let context = UnitParityContext {
            library: "fluent-bit".to_owned(),
            file: "src/flb_chunk.c".to_owned(),
            revision: "deadbeef".to_owned(),
            compiler: json!({"id": "clang"}),
            dependencies: BTreeMap::new(),
            source_profile_sha256: "0000".to_owned(),
            plugin_links_sha256: None,
            member_facts_sha256: None,
            sync_facts_sha256: None,
        };

        let digest_none = gate_digest(&context);
        assert_eq!(digest_none, gate_digest_with_link_standing(&context, None));

        let digest_a = gate_digest_with_link_standing(&context, Some("link-standing-a"));
        let digest_b = gate_digest_with_link_standing(&context, Some("link-standing-b"));

        assert_ne!(digest_none, digest_a);
        assert_ne!(digest_none, digest_b);
        assert_ne!(digest_a, digest_b);

        let mut with_member_a = context.clone();
        with_member_a.member_facts_sha256 = Some("member-facts-a".to_owned());
        let mut with_member_b = context;
        with_member_b.member_facts_sha256 = Some("member-facts-b".to_owned());
        assert_ne!(digest_none, gate_digest(&with_member_a));
        assert_ne!(gate_digest(&with_member_a), gate_digest(&with_member_b));
    }

    #[test]
    fn gate_from_row_with_closed_and_open_member_facts() {
        use qcore_c_gateway::callback_member_closure::MemberFacts;
        use qcore_c_gateway::member_run_facts::RunMemberFacts;

        let contracts = sensitive_contracts();
        let make_row = || {
            json!({
                "status": "Safe",
                "functions": [{
                    "function": "caller",
                    "status": "Safe",
                    "diagnostics": [],
                    "contract_dependencies": { "declarations": ["cb_member_dispatch"] }
                }]
            })
        };

        // Absent RunMemberFacts stays fail-closed Unknown.
        let mut absent_row = make_row();
        let absent_gate = gate_from_row_with_member_facts(&mut absent_row, &contracts, None);
        assert_eq!(absent_gate.functions["caller"].0, Verdict::Unknown);
        assert_eq!(
            absent_gate.unit.expect("unit demoted").verdict,
            Verdict::Unknown
        );

        // Closed RunMemberFacts (no unread units, no opaque stores) preserves Safe.
        let closed = RunMemberFacts::new(vec![MemberFacts::default()], BTreeMap::new());
        let mut closed_row = make_row();
        let closed_gate =
            gate_from_row_with_member_facts(&mut closed_row, &contracts, Some(&closed));
        assert_eq!(closed_gate.functions["caller"].0, Verdict::Safe);
        assert!(closed_gate.unit.is_none());

        // Open RunMemberFacts (an unread unit opens every member) demotes to Unknown.
        let open = RunMemberFacts::new(
            vec![MemberFacts::default()],
            BTreeMap::from([(
                "extra/unread.c".to_owned(),
                "preprocessing failed".to_owned(),
            )]),
        );
        let mut open_row = make_row();
        let open_gate = gate_from_row_with_member_facts(&mut open_row, &contracts, Some(&open));
        assert_eq!(open_gate.functions["caller"].0, Verdict::Unknown);
        assert_eq!(
            open_gate.unit.expect("unit demoted").verdict,
            Verdict::Unknown
        );
    }

    #[test]
    fn sync_facts_sha256_changes_gate_digest() {
        let base = UnitParityContext {
            library: "fluent-bit".to_owned(),
            file: "src/flb_chunk.c".to_owned(),
            revision: "deadbeef".to_owned(),
            compiler: json!({"id": "clang"}),
            dependencies: BTreeMap::new(),
            source_profile_sha256: "0000".to_owned(),
            plugin_links_sha256: None,
            member_facts_sha256: None,
            sync_facts_sha256: None,
        };
        let mut with_a = base.clone();
        with_a.sync_facts_sha256 = Some("sync-facts-a".to_owned());
        let mut with_b = base.clone();
        with_b.sync_facts_sha256 = Some("sync-facts-b".to_owned());

        let d_none = gate_digest(&base);
        let d_a = gate_digest(&with_a);
        let d_b = gate_digest(&with_b);

        assert_ne!(d_none, d_a);
        assert_ne!(d_none, d_b);
        assert_ne!(d_a, d_b);
    }

    fn parse_verdict_label(label: &str) -> Verdict {
        match label {
            "safe" => Verdict::Safe,
            "pending" => Verdict::Pending,
            "unknown" => Verdict::Unknown,
            "provisionalUnsafe" => Verdict::Unsafe,
            other => panic!("unknown Verdict label `{other}`"),
        }
    }

    fn verdict_to_label(verdict: Verdict) -> &'static str {
        match verdict {
            Verdict::Safe => "safe",
            Verdict::Pending => "pending",
            Verdict::Unknown => "unknown",
            Verdict::Unsafe => "provisionalUnsafe",
        }
    }

    fn verdict_to_row_str(label: &str) -> &'static str {
        match label {
            "safe" => "Safe",
            "pending" => "Pending",
            "unknown" => "Unknown",
            "provisionalUnsafe" => "Unsafe",
            other => panic!("unknown Verdict label `{other}`"),
        }
    }

    fn sensitive_contracts() -> ResourceContracts {
        let source = "\
module contract;
extern fn cb_member_dispatch(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_callback_member_invoked(obj, obj_s.cb, obj);
    ensures normal resource_return_none();
};
";
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
            "glp2_sensitive.qv".to_owned(),
            source.to_owned(),
        )]))
        .expect("sensitive contract fixture loads")
    }

    /// Single-source decision-vector binding for `QCore.FunctionLinkerParity`
    /// (gateway rule 110, `tests/vectors/function_linker_parity.vectors.json`).
    #[test]
    fn function_linker_parity_decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/function_linker_parity.vectors.json"
        ));
        let contracts = sensitive_contracts();
        let mut harness = vf.harness();

        // Table 1: run_fold (`gate_from_row` run-fold demotion)
        harness.assert_table(
            "run_fold",
            |row| {
                let status = verdict_to_row_str(row.str("status"));
                let relies = row.bool("relies_on_sensitive");
                let decls = if relies {
                    json!(["cb_member_dispatch"])
                } else {
                    json!([])
                };
                let mut unit_row = json!({
                    "status": status,
                    "functions": [{
                        "function": "f",
                        "status": status,
                        "diagnostics": [],
                        "contract_dependencies": { "declarations": decls }
                    }]
                });
                let gate = gate_from_row(&mut unit_row, &contracts);
                verdict_to_label(gate.functions["f"].0)
            },
            |row| row.expected_str(),
        );

        // Table 2: unit_floor (`gate_from_row` unit-level floor)
        harness.assert_table(
            "unit_floor",
            |row| {
                let status_ctor = row.ctor("status");
                let any_demoted = row.bool("any_demoted");
                let status_str = match status_ctor.ctor {
                    "verdict" => {
                        status_ctor.expect_arity(1, &row.id);
                        verdict_to_row_str(status_ctor.arg_str(0, &row.id))
                    }
                    "gatewayFailure" => "gateway_failure",
                    "dataOnly" => "data_only",
                    "otherUnrecognized" => "unrecognized_status",
                    other => panic!("unknown RowStatus `{other}`"),
                };
                let functions = if any_demoted {
                    json!([{
                        "function": "f",
                        "status": "Safe",
                        "diagnostics": [],
                        "contract_dependencies": { "declarations": ["cb_member_dispatch"] }
                    }])
                } else {
                    json!([])
                };
                let mut unit_row = json!({
                    "status": status_str,
                    "functions": functions
                });
                let gate = gate_from_row(&mut unit_row, &contracts);
                let effective = gate.unit.map_or(Verdict::Safe, |record| record.verdict);
                verdict_to_label(effective)
            },
            |row| row.expected_str(),
        );

        // Table 3: floored_verdict (`apply_gate` / `Verdict::join`)
        harness.assert_table(
            "floored_verdict",
            |row| {
                let typed = parse_verdict_label(row.str("typed"));
                let floor_ctor = row.ctor("floor");
                let mut unit_row = match floor_ctor.ctor {
                    "listed" => {
                        floor_ctor.expect_arity(1, &row.id);
                        let row_status = verdict_to_row_str(floor_ctor.arg_str(0, &row.id));
                        json!({
                            "status": row_status,
                            "functions": [{
                                "function": "f",
                                "status": row_status,
                                "diagnostics": []
                            }]
                        })
                    }
                    "unprojected" => {
                        floor_ctor.expect_arity(0, &row.id);
                        json!({
                            "status": "Safe",
                            "functions": []
                        })
                    }
                    other => panic!("unknown RowFloor `{other}`"),
                };
                let gate = gate_from_row(&mut unit_row, &ResourceContracts::default());
                let floor = gate
                    .functions
                    .get("f")
                    .map_or(Verdict::Unknown, |(verdict, _)| *verdict);
                verdict_to_label(typed.join(floor))
            },
            |row| row.expected_str(),
        );

        // Table 4: derived_relink (`LINKER-LINK-STANDING` selective promotion)
        harness.assert_table(
            "derived_relink",
            |row| {
                let stage1 = parse_verdict_label(row.str("stage1"));
                let non_ob = parse_verdict_label(row.str("non_ob_verdict"));
                let relinked = parse_verdict_label(row.str("relinked"));
                let has_waiting = row.bool("has_waiting");
                let all_discharged = row.bool("all_waiting_discharged");
                let derived_verified = row.bool("derived_verified");
                let result = if derived_verified && has_waiting && non_ob == Verdict::Safe {
                    let states = if all_discharged {
                        vec![
                            qcore_c_gateway::fragment_partial_link::ObligationState::Discharged {
                                symbol: "helper".into(),
                                home_unit: "h.c".into(),
                                summary_digest: String::new(),
                            },
                        ]
                    } else {
                        vec![
                            qcore_c_gateway::fragment_partial_link::ObligationState::Refused {
                                symbol: "helper".into(),
                                reason: "standing-refused".into(),
                            },
                        ]
                    };
                    qcore_c_gateway::fragment_partial_link::linked_row_verdict(
                        non_ob, relinked, &states, false,
                    )
                } else {
                    relinked.join(stage1)
                };
                verdict_to_label(result)
            },
            |row| row.expected_str(),
        );

        harness.finish();
    }

    #[test]
    fn worker_member_facts_qm_round_trip_fail_closed_and_clear_cache() {
        use qcore_c_gateway::callback_member_closure::MemberFacts;
        use qcore_c_gateway::loop_lifetime_source::SourceFacts;
        use qcore_c_gateway::member_run_facts::RunMemberFacts;

        let dir = std::env::temp_dir().join(format!(
            "qcore-qm-roundtrip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let mut unit = MemberFacts::default();
        unit.lifetime_source = Some(SourceFacts::default());
        unit.internal.insert("helper_fn".into());
        let facts =
            RunMemberFacts::new(vec![unit], BTreeMap::from([("u.cpp".into(), "cpp".into())]));
        let contracts = ResourceContracts::default();

        let (qm_path, digest) = write_worker_member_facts_qm(&dir, &facts, &contracts).unwrap();
        assert!(qm_path.exists());
        assert_eq!(qm_path.extension().and_then(|e| e.to_str()), Some("qm"));

        let decoded = read_worker_member_facts_qm(&qm_path, &digest).unwrap();
        assert_eq!(decoded.facts.units.len(), 1);
        assert!(decoded.facts.units[0].lifetime_source.is_none());
        assert!(decoded.facts.units[0].internal.contains("helper_fn"));
        assert_eq!(
            decoded.facts.unread.get("u.cpp").map(String::as_str),
            Some("cpp")
        );

        // Fail-closed on digest mismatch.
        let wrong_digest = "0".repeat(64);
        assert!(read_worker_member_facts_qm(&qm_path, &wrong_digest).is_err());

        // Fail-closed on bad magic / truncated / trailing bytes.
        let bad_magic = dir.join("bad-magic.qm");
        std::fs::write(&bad_magic, b"XX\x00\x01\r\n\x1a\n").unwrap();
        let bad_digest = qcore_schemas::sha256_hex(b"XX\x00\x01\r\n\x1a\n");
        assert!(read_worker_member_facts_qm(&bad_magic, &bad_digest).is_err());

        let mut trailing = std::fs::read(&qm_path).unwrap();
        trailing.push(0x42);
        let trailing_path = dir.join("trailing.qm");
        std::fs::write(&trailing_path, &trailing).unwrap();
        let trailing_digest = qcore_schemas::sha256_hex(&trailing);
        assert!(read_worker_member_facts_qm(&trailing_path, &trailing_digest).is_err());

        // Verify round-trip with non-empty `RunEvidence` (which contains
        // `#[serde(skip_serializing_if)]` fields that plain postcard rejects).
        let populated_evidence = qcore_c_gateway::loop_lifetime_summary::RunEvidence {
            protocols: vec![qcore_c_gateway::loop_lifetime_summary::ProtocolEvidence {
                host: "flb_engine_start".into(),
                protocol: qcore_schemas::loop_lifetime::RegisteredProtocol {
                    binder: "cfg".into(),
                    record: "flb_config".into(),
                    interior: vec!["evl".into()],
                    holder: vec!["evl".into()],
                },
                standing: qcore_c_gateway::loop_lifetime_summary::Standing::Validated,
                guard: None,
            }],
            summaries: BTreeMap::from([(
                "unit-a".into(),
                BTreeMap::from([(
                    "fn_a".into(),
                    qcore_c_gateway::loop_lifetime_summary::Summary::default(),
                )]),
            )]),
            callers: BTreeMap::new(),
            refused: BTreeSet::from(["unit-a:fn_b".into()]),
        };
        let bundle = WorkerMemberFacts {
            facts: facts.without_lifetime_source(),
            lifetime_evidence: Some(populated_evidence.clone()),
        };
        let mut frame = Vec::with_capacity(QM_HEADER_LEN);
        frame.extend_from_slice(&QM_MAGIC);
        frame.extend_from_slice(&QM_FORMAT_VERSION.to_be_bytes());
        frame.extend_from_slice(&QM_GUARD);
        let frame = postcard::to_extend(&bundle, frame).unwrap();
        let populated_path = dir.join("populated.qm");
        std::fs::write(&populated_path, &frame).unwrap();
        let populated_digest = qcore_schemas::sha256_hex(&frame);
        let decoded_populated =
            read_worker_member_facts_qm(&populated_path, &populated_digest).unwrap();
        assert_eq!(
            decoded_populated.lifetime_evidence.as_ref(),
            Some(&populated_evidence)
        );

        // `clear_all` (invoked by `quirin-audit clear-cache`) removes `member-facts/*.qm`.
        let store =
            BinaryFragmentStore::new(&dir, qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES)
                .unwrap();
        let summary = store.clear_all().unwrap();
        assert!(summary.temp_files >= 1);
        assert!(!qm_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
