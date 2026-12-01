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

//! Card **FB-LEDGER-ROUTE-WIRING** (gateway rule 92, amended): the declared
//! ledger route.
//!
//! Rule 92's readings were a library exercised by tests only. This module is
//! what an audit route calls: a **declaration** (schema
//! [`DECLARATIONS_SCHEMA`]) names each ledger (field, the field's type, the
//! type's maximum, an optional list pairing) and each site (unit, function,
//! the reading it gets, the records route T may read, the getter bodies'
//! units and, only where rule 92's tests prove the enumeration exact, a path
//! budget). [`read_site`] imports the site's function through rule 92's own
//! import and returns a [`SiteOutcome`]: the certified reading, or the exact
//! refusal. [`verdict`] maps it to the published verdict: `Safe` only for a
//! certified reading, `Unknown` for every refusal, never `Pending` or
//! `Unsafe` (`QCore.LedgerRoute`).
//!
//! What `Safe` means is per reading and per function, under the premises the
//! row carries ([`premises`]); what it does not claim is carried too
//! ([`not_claimed`]):
//!
//! * [`Reading::Transitions`]: every write to the declared ledger field on
//!   every path is one of rule 92's four saturating transitions (no write
//!   wraps; each clamp arm is named), paired one-to-one per path with the
//!   declared list operations when a pairing is declared;
//! * [`Reading::ListIteration`]: the same per region path of the function's
//!   one safe list iteration, with at most one transition, only on a path
//!   that leaves the loop (r103);
//! * [`Reading::MemBufProtect`] / [`Reading::MemBufResume`]: the function's
//!   paths give `QCore.MemBufLimitBound`'s protect or resume step row for
//!   row (r88, r102). This certifies the function's step of the
//!   `mem_buf_limit` bound, not the bound: the append's step has no checked
//!   reading (FB-MBL-APPEND-REGION-IMPORT).
//!
//! The reading is never a custody fact: nothing here reads or writes a
//! custody, null or bounds result.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ledger_loop::{check_ledger_iteration, import_ledger_iteration};
use crate::ledger_transition::{
    LedgerPairing, LedgerSpec, check_ledger_transitions, import_ledger_functions,
    import_ledger_functions_budgeted,
};
use crate::legacy_c::C11TranslationUnit;
use crate::typed_source::budget::PathBudget;
use crate::typed_source::{
    SourceExpression as Expr, SourceImportProfile, SourceOperation as Op, SourcePath, SourceResult,
    SourceSummary, SourceValue,
};

/// The property a ledger row publishes.
pub const LEDGER_PROPERTY: &str = "ledger-transition.v1";
/// The route's model version: the reading kinds, their premises and the
/// verdict mapping below.
pub const MODEL_VERSION: &str = "rule92-ledger-route.v1";
/// The declaration file's schema.
pub const DECLARATIONS_SCHEMA: &str = "quirin-ledger-declarations/1";

/// The declared ledger list and the sites rule 92 reads.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LedgerDeclarations {
    pub schema: String,
    pub ledgers: Vec<DeclaredLedger>,
    pub sites: Vec<DeclaredSite>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeclaredLedger {
    pub name: String,
    pub field: String,
    /// The field's C type as Clang spells it.
    pub ledger_type: String,
    /// The type's maximum in the selected ABI, as Clang spells the literal.
    pub maximum: String,
    #[serde(default)]
    pub pairing: Option<DeclaredPairing>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeclaredPairing {
    pub link: String,
    pub unlink: String,
}

/// The reading a site gets.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    Transitions,
    ListIteration,
    MemBufProtect,
    MemBufResume,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeclaredSignature {
    pub result: String,
    pub parameters: Vec<String>,
    /// With a signature, route T admits only these calls.
    pub calls: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeclaredSite {
    pub library: String,
    /// The unit, relative to the checkout.
    pub file: String,
    pub function: String,
    pub reading: Reading,
    /// The ledger's `name`, for the two ledger readings.
    #[serde(default)]
    pub ledger: Option<String>,
    pub records: Vec<String>,
    pub sizeof_types: Vec<String>,
    #[serde(default)]
    pub signature: Option<DeclaredSignature>,
    /// Units (relative to the checkout) holding the getter bodies route T's
    /// ordering reading may prove read-only.
    #[serde(default)]
    pub getter_bodies: Vec<String>,
    /// A path budget above route T's 64 (rule 11l(7)); declared only where
    /// rule 92's tests prove the enumeration exact.
    #[serde(default)]
    pub path_budget: Option<usize>,
}

/// Parse and validate a declaration, total or reject.
pub fn parse_declarations(text: &str) -> Result<LedgerDeclarations, String> {
    let declarations: LedgerDeclarations =
        serde_json::from_str(text).map_err(|error| format!("ledger declarations: {error}"))?;
    if declarations.schema != DECLARATIONS_SCHEMA {
        return Err(format!(
            "ledger declarations: schema `{}` is not `{DECLARATIONS_SCHEMA}`",
            declarations.schema
        ));
    }
    let mut names = std::collections::BTreeSet::new();
    for ledger in &declarations.ledgers {
        if !names.insert(ledger.name.as_str()) {
            return Err(format!(
                "ledger declarations: ledger `{}` is declared twice",
                ledger.name
            ));
        }
    }
    let mut sites = std::collections::BTreeSet::new();
    for site in &declarations.sites {
        let key = format!("{}/{}:{}", site.library, site.file, site.function);
        if !sites.insert(key.clone()) {
            return Err(format!("ledger declarations: site {key} is declared twice"));
        }
        let wants_ledger = matches!(site.reading, Reading::Transitions | Reading::ListIteration);
        match (&site.ledger, wants_ledger) {
            (Some(name), true) if names.contains(name.as_str()) => {}
            (Some(name), true) => {
                return Err(format!(
                    "ledger declarations: site {key} names undeclared ledger `{name}`"
                ));
            }
            (None, true) => {
                return Err(format!("ledger declarations: site {key} names no ledger"));
            }
            (Some(_), false) => {
                return Err(format!(
                    "ledger declarations: site {key}'s reading takes no ledger"
                ));
            }
            (None, false) => {}
        }
        if let Some(paths) = site.path_budget {
            if site.reading == Reading::ListIteration {
                return Err(format!(
                    "ledger declarations: site {key}'s list-iteration import takes no path budget"
                ));
            }
            PathBudget::new(paths)
                .map_err(|error| format!("ledger declarations: site {key}: {error}"))?;
        }
    }
    Ok(declarations)
}

/// Trust boundary 28: faithful Clang extraction.
const TRUST_28: &str = "TB-28-faithful-clang-extraction";

/// The premises a certified reading rests on, stated and not proved (rule
/// 92). Fixed per reading: a declaration cannot drop one.
#[must_use]
pub fn premises(reading: Reading) -> &'static [&'static str] {
    match reading {
        Reading::Transitions => &[
            "P-LEDGER-EXCLUSIVE",
            "P-LEDGER-CALLEES",
            "P-LEDGER-ABI",
            TRUST_28,
        ],
        // Rule 5l's P-ILI-BODY is checked by the region import (the region
        // may not name the cursors) and is carried as checked.
        Reading::ListIteration => &[
            "P-LEDGER-EXCLUSIVE",
            "P-LEDGER-CALLEES",
            "P-LEDGER-ABI",
            "P-ILI-BODY (checked: the region names no cursor)",
            TRUST_28,
        ],
        Reading::MemBufProtect | Reading::MemBufResume => &[
            "P-MBL-ENGINE-THREAD",
            "P-MBL-NO-REENTRY",
            "P-MBL-WRITE-BOUND",
            "P-MBL-OWN-STREAM",
            "P-MBL-PHYSICAL",
            "P-MBL-LIMIT-SET",
            "P-MBL-DESTROY",
            "P-MBL-NO-SHUTDOWN-FLUSH",
            "P-MBL-RATE-GATE-QUIET",
            "P-MBL-FILTER-NONEXPANDING",
            TRUST_28,
        ],
    }
}

/// What a certified reading does not claim, each with the premise or card
/// that would be needed.
#[must_use]
pub fn not_claimed(reading: Reading) -> &'static [&'static str] {
    match reading {
        Reading::Transitions | Reading::ListIteration => &[
            "conservation (ledger = sum of linked charges): not claimed; the underflow clamp's unreachability needs it",
            "overflow clamp unreachable: needs P-LEDGER-PHYSICAL, not assumed",
            "fs_chunks_size's recomputed discharge amounts conserved: P-LEDGER-RECOMPUTED-CHARGE, not discharged",
            "backlog charge from a store-type -1 size: P-LEDGER-STORE-TYPE, not assumed",
            "a clamp arm is named, never a defect",
        ],
        Reading::MemBufProtect | Reading::MemBufResume => &[
            "the mem_buf_limit bound itself: the append's step has no checked reading (FB-MBL-APPEND-REGION-IMPORT)",
            "protect's rate-gate return and the shutdown-flush arm are outside the bound by the premises, never defects",
        ],
    }
}

/// A site's outcome: the certified reading, or the exact refusal.
#[derive(Clone, Debug, PartialEq)]
pub enum SiteOutcome {
    Certified(Value),
    Refused(String),
}

/// The published verdict of an outcome (`QCore.LedgerRoute.verdict`):
/// `Safe` only for a certified reading, `Unknown` for every refusal.
#[must_use]
pub fn verdict(outcome: &SiteOutcome) -> &'static str {
    match outcome {
        SiteOutcome::Certified(_) => "Safe",
        SiteOutcome::Refused(_) => "Unknown",
    }
}

fn first(results: Vec<SourceResult>) -> Result<SourceSummary, String> {
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => Err("route T returned no result".into()),
    }
}

/// Read one declared site from its unit and its getter-body units.
#[must_use]
pub fn read_site(
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    unit: &C11TranslationUnit<'_>,
    bodies: &[&C11TranslationUnit<'_>],
    source_revision: &str,
) -> SiteOutcome {
    match read(declarations, site, unit, bodies, source_revision) {
        Ok(reading) => SiteOutcome::Certified(reading),
        Err(reason) => SiteOutcome::Refused(reason),
    }
}

fn read(
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    unit: &C11TranslationUnit<'_>,
    bodies: &[&C11TranslationUnit<'_>],
    revision: &str,
) -> Result<Value, String> {
    let records = site.records.iter().map(String::as_str).collect::<Vec<_>>();
    let sizeof_types = site
        .sizeof_types
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let parameters = site
        .signature
        .as_ref()
        .map(|signature| {
            signature
                .parameters
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let calls = site
        .signature
        .as_ref()
        .map(|signature| {
            signature
                .calls
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let signatures = site
        .signature
        .as_ref()
        .map(|signature| {
            vec![(
                site.function.as_str(),
                signature.result.as_str(),
                parameters.as_slice(),
            )]
        })
        .unwrap_or_default();
    let profile = SourceImportProfile {
        records: &records,
        sizeof_types: &sizeof_types,
        signature_constraints: &signatures,
        restricted_calls: &calls,
    };
    let functions = [site.function.as_str()];
    let ledger = site.ledger.as_ref().and_then(|name| {
        declarations
            .ledgers
            .iter()
            .find(|ledger| &ledger.name == name)
    });
    let spec = ledger.map(|ledger| LedgerSpec {
        field: &ledger.field,
        ledger_type: &ledger.ledger_type,
        maximum: &ledger.maximum,
        pairing: ledger.pairing.as_ref().map(|pairing| LedgerPairing {
            link: &pairing.link,
            unlink: &pairing.unlink,
        }),
    });
    let summary = || -> Result<SourceSummary, String> {
        first(match site.path_budget {
            Some(paths) => import_ledger_functions_budgeted(
                unit,
                revision,
                &functions,
                &profile,
                bodies,
                PathBudget::new(paths)?,
            )?,
            None => import_ledger_functions(unit, revision, &functions, &profile, bodies)?,
        })
    };
    match site.reading {
        Reading::Transitions => {
            let spec = spec.ok_or("site names no declared ledger")?;
            let summary = summary()?;
            let reading = check_ledger_transitions(&summary, &spec)?;
            Ok(json!({
                "paths": summary.paths().len(),
                "transitions": reading.sites,
            }))
        }
        Reading::ListIteration => {
            let spec = spec.ok_or("site names no declared ledger")?;
            let region = import_ledger_iteration(unit, revision, &site.function, &profile, bodies)?;
            let reading = check_ledger_iteration(&region, &spec)?;
            Ok(json!({
                "region_paths": reading.exits.len(),
                "transitions": reading.sites,
                "exits": reading.exits,
                "outcomes": reading.outcomes,
            }))
        }
        Reading::MemBufProtect => {
            let summary = summary()?;
            let rows = check_protect(&summary)?;
            Ok(json!({
                "paths": summary.paths().len(),
                "model": "QCore.MemBufLimitBound.protect_vectors",
                "rows": rows,
            }))
        }
        Reading::MemBufResume => {
            let summary = summary()?;
            let rows = check_resume(&summary)?;
            Ok(json!({
                "paths": summary.paths().len(),
                "model": "QCore.MemBufLimitBound.resume_vectors",
                "rows": rows,
            }))
        }
    }
}

// ---------------------------------------------------------------------------
// The mem_buf_limit step readings (r88, r102), as rule 92's unit tests read
// them (`ledger_transition::tests::mem_buf_limit`), checked against
// `QCore.MemBufLimitBound`'s tables.

/// One path as the reading sees it, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// The callee or field a guard compares, the literal it compares with
    /// (empty for a truth test), and whether it was taken.
    Guard(String, String, bool),
    /// A field written and what was written (a literal or a callee).
    Write(String, String),
    /// A call.
    Call(String),
    Return,
}

/// What a value names: the callee whose result it is, the field it reads,
/// the parameter, or the literal.
fn resolve(value: &SourceValue, operations: &[Op]) -> String {
    match &value.expression {
        Expr::Symbol { operation } => match operations.get(*operation) {
            Some(Op::Call { function, .. }) => function.clone(),
            Some(Op::Read { place }) => resolve(place, operations),
            _ => format!("op{operation}"),
        },
        Expr::Field { name, .. } => name.clone(),
        Expr::Parameter { index } => format!("param{index}"),
        Expr::Integer { value } => value.clone(),
        Expr::Unary { operator, value } if operator == "-" => {
            format!("-{}", resolve(value, operations))
        }
        Expr::Cast { value, .. } | Expr::Unary { value, .. } => resolve(value, operations),
        Expr::Binary { left, .. } => resolve(left, operations),
        Expr::LocalStorage { local } => format!("local{local}"),
        other => format!("{other:?}"),
    }
}

fn events(path: &SourcePath) -> Vec<Event> {
    let operations = path.operations.as_slice();
    operations
        .iter()
        .filter_map(|operation| match operation {
            Op::Guard { condition, taken } => {
                let literal = match &condition.expression {
                    Expr::Binary { right, .. } => match &right.expression {
                        Expr::Integer { .. } | Expr::Unary { .. } | Expr::Cast { .. } => {
                            resolve(right, operations)
                        }
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                Some(Event::Guard(
                    resolve(condition, operations),
                    literal,
                    *taken,
                ))
            }
            Op::Write { place, value } => Some(Event::Write(
                resolve(place, operations),
                resolve(value, operations),
            )),
            Op::Call { function, .. } => Some(Event::Call(function.clone())),
            Op::ReturnValue { .. } | Op::Return => Some(Event::Return),
            _ => None,
        })
        .collect()
}

fn guard(events: &[Event], subject: &str, literal: &str) -> Option<bool> {
    events.iter().find_map(|event| match event {
        Event::Guard(s, l, taken) if s == subject && l == literal => Some(*taken),
        _ => None,
    })
}

fn writes(events: &[Event], field: &str, value: &str) -> bool {
    events
        .iter()
        .any(|event| matches!(event, Event::Write(f, v) if f == field && v == value))
}

/// `in->storage_type` as `QCore.MemBufLimitBound.Store` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    Mem,
    Memrb,
    Fs,
}

/// (storage overlimit, rate gate fired, store, memory overlimit, pauses).
pub type ProtectRow = (bool, bool, Store, bool, bool);

/// `QCore.MemBufLimitBound.protect_vectors`, row for row.
pub const PROTECT_VECTORS: [ProtectRow; 6] = [
    (true, false, Store::Mem, true, false),
    (false, true, Store::Mem, true, false),
    (false, false, Store::Fs, true, false),
    (false, false, Store::Memrb, true, false),
    (false, false, Store::Mem, true, true),
    (false, false, Store::Mem, false, false),
];

/// `QCore.MemBufLimitBound.protectPausesMem`.
#[must_use]
pub fn protect_pauses_mem(storage_over: bool, rate_gate: bool, store: Store, over: bool) -> bool {
    if storage_over || rate_gate || store == Store::Fs {
        false
    } else {
        over && store != Store::Memrb
    }
}

/// One row per path of `flb_input_chunk_protect`; a test the path does not
/// reach reads as the value `protect_vectors` fills in.
fn protect_rows(summary: &SourceSummary) -> Vec<ProtectRow> {
    summary
        .paths()
        .iter()
        .map(|path| {
            let events = events(path);
            let store = if guard(&events, "type", "0") == Some(true) {
                Store::Fs
            } else if guard(&events, "storage_type", "10") == Some(true) {
                Store::Memrb
            } else {
                Store::Mem
            };
            (
                guard(&events, "flb_input_chunk_is_storage_overlimit", "1") == Some(true),
                guard(&events, "flb_input_rate_gate_protect", "1") == Some(true),
                store,
                guard(&events, "flb_input_chunk_is_mem_overlimit", "1") != Some(false),
                writes(&events, "mem_buf_status", "0"),
            )
        })
        .collect()
}

/// The protect step: the paths' rows (consecutive duplicates merged, as the
/// fixtures read them) are `protect_vectors` row for row, and every row
/// agrees with `protectPausesMem`.
fn check_protect(summary: &SourceSummary) -> Result<Vec<ProtectRow>, String> {
    let mut rows = protect_rows(summary);
    rows.dedup();
    if rows != PROTECT_VECTORS {
        return Err(
            "rule 92: the paths do not give QCore.MemBufLimitBound.protect_vectors row for row"
                .into(),
        );
    }
    if rows.iter().any(|&(storage, rate, store, over, pauses)| {
        pauses != protect_pauses_mem(storage, rate, store, over)
    }) {
        return Err("rule 92: a protect row disagrees with protectPausesMem".into());
    }
    Ok(rows)
}

/// (memory overlimit, is_running, is_ingestion_active, paused, resumes).
pub type ResumeRow = (bool, bool, bool, bool, bool);

/// `QCore.MemBufLimitBound.resume_vectors`.
pub const RESUME_VECTORS: [ResumeRow; 5] = [
    (false, true, true, true, true),
    (true, true, true, true, false),
    (false, false, true, true, false),
    (false, true, false, true, false),
    (false, true, true, false, false),
];

/// `QCore.MemBufLimitBound.resumes`.
#[must_use]
pub fn resumes(over: bool, running: bool, active: bool, paused: bool) -> bool {
    !over && running && active && paused
}

/// The resume step's rows of `flb_input_chunk_set_limits`, read from the
/// memory half of every path (the events before the storage test); the rest
/// of the path must write neither the snapshot nor `mem_buf_status`, and the
/// snapshot is assigned only from the stream's total.
fn resume_rows(summary: &SourceSummary) -> Result<Vec<ResumeRow>, String> {
    let mut rows = Vec::new();
    for path in summary.paths() {
        let whole = events(path);
        let half = whole
            .iter()
            .position(
                |event| matches!(event, Event::Call(name) if name == "flb_input_chunk_is_storage_overlimit"),
            )
            .unwrap_or(whole.len());
        if whole[half..].iter().any(|event| {
            matches!(event, Event::Write(f, _) if f == "mem_buf_status" || f == "mem_chunks_size")
        }) {
            return Err(
                "rule 92: mem_buf_status or mem_chunks_size written after the memory half".into(),
            );
        }
        let events = &whole[..half];
        let snapshot: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Write(f, v) if f == "mem_chunks_size" => Some(v.as_str()),
                _ => None,
            })
            .collect();
        if snapshot != ["flb_input_chunk_total_size"] {
            return Err(format!(
                "rule 92: mem_chunks_size written as {snapshot:?}, not once from flb_input_chunk_total_size"
            ));
        }
        let row = (
            guard(events, "flb_input_chunk_is_mem_overlimit", "0") == Some(false),
            guard(events, "is_running", "1") != Some(false),
            guard(events, "is_ingestion_active", "1") != Some(false),
            guard(events, "mem_buf_status", "0") != Some(false),
            writes(events, "mem_buf_status", "1"),
        );
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows.sort();
    Ok(rows)
}

/// The resume step: the rows are `resume_vectors` (sorted) and every row
/// agrees with `resumes`.
fn check_resume(summary: &SourceSummary) -> Result<Vec<ResumeRow>, String> {
    let rows = resume_rows(summary)?;
    let mut expected = RESUME_VECTORS.to_vec();
    expected.sort();
    if rows != expected {
        return Err(
            "rule 92: the paths do not give QCore.MemBufLimitBound.resume_vectors row for row"
                .into(),
        );
    }
    if rows
        .iter()
        .any(|&(over, running, active, paused, resumed)| {
            resumed != resumes(over, running, active, paused)
        })
    {
        return Err("rule 92: a resume row disagrees with resumes".into());
    }
    Ok(rows)
}

#[cfg(test)]
#[path = "../tests/unit/ledger_route.rs"]
mod tests;
