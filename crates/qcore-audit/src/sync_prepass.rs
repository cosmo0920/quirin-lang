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

//! Run-wide pre-pass for gateway rules **10p** (`resource_loop_owner`) and
//! **10q** (`resource_thread_sync`), mirroring [`crate::member_prepass`] (12n).
//!
//! Before per-unit custody analysis runs, when the loaded contract environment
//! declares any `resource_loop_owner` or `resource_thread_sync` obligation,
//! this pre-pass reads every C unit in the compile database, runs the
//! whole-program thread-entry (`loop_owner_census`) and condvar/join
//! (`condvar_join_census`) censuses, and builds a fail-closed
//! [`RunSyncFacts`] installed via [`qcore_c_gateway::sync_run_facts::scoped`].
//!
//! Fail-closed: if no `10p`/`10q` obligation is declared, if any entry's
//! source file cannot be read as UTF-8, or if role derivation fails, this
//! pre-pass returns `None`, leaving every per-unit `10p`/`10q` refusal intact.

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;

use qcore_c_gateway::condvar_census::{FLUENT_BIT_PROGRAM_SYNC, SyncTables, ThreadSyncRoles};
use qcore_c_gateway::sync_run_facts::RunSyncFacts;
use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::{
    LOOP_OWNER_CLAUSE, THREAD_SYNC_CLAUSE, declared_loop_owner_obligations,
    declared_thread_sync_obligations,
};
use qcore_schemas::contract::ResourceContracts;
use quirin_source_analysis::condvar_join_census;
use quirin_source_analysis::loop_owner_census::{self, FLUENT_BIT_HOPS};

use crate::compile_db::CompileEntry;

/// Result of running the whole-program `10p` and `10q` censuses before unit
/// analysis.
#[derive(Clone, Debug)]
pub struct SyncPrepass {
    pub facts: Arc<RunSyncFacts>,
    pub loop_owner_sites: usize,
    pub thread_sync_sites: usize,
}

/// Build a [`SyncPrepass`] from completed `10p` and `10q` censuses.
#[must_use]
pub fn from_censuses(
    loop_owner: Option<&loop_owner_census::Census>,
    condvar_join: Option<&condvar_join_census::Census>,
) -> SyncPrepass {
    let loop_decisions = loop_owner
        .map(loop_owner_census::Census::site_decisions)
        .unwrap_or_default();
    let sync_decisions = condvar_join
        .map(condvar_join_census::Census::site_decisions)
        .unwrap_or_default();
    let mut premises = BTreeSet::new();
    if loop_owner.is_some() {
        premises.insert("P-INSTANCE".to_owned());
        premises.insert("10p-thread-entry-census".to_owned());
    }
    if condvar_join.is_some() {
        premises.insert("P-SYNC-INSTANCE".to_owned());
        premises.insert("P-JOIN-IDENTITY".to_owned());
        premises.insert("10q-condvar-join-census".to_owned());
    }
    let loop_owner_sites = loop_decisions.len();
    let thread_sync_sites = sync_decisions.len();
    let facts = Arc::new(RunSyncFacts::from_verdicts(
        loop_decisions,
        sync_decisions,
        premises,
    ));
    SyncPrepass {
        facts,
        loop_owner_sites,
        thread_sync_sites,
    }
}

/// Run the whole-program `10p`/`10q` census pre-pass over `entries` when
/// `contracts` declares any `resource_loop_owner` or `resource_thread_sync`
/// obligation. Returns `None` (fail-closed) if neither is declared or if any
/// input source file cannot be read.
#[must_use]
pub fn run_for_entries(
    entries: &[CompileEntry],
    contracts: &ResourceContracts,
) -> Option<SyncPrepass> {
    let (censuses, _) = censuses_for_entries(entries, contracts)?;
    Some(from_censuses(
        censuses.loop_owner.as_ref(),
        censuses.condvar_join.as_ref(),
    ))
}

/// Wall-clock seconds of the pre-pass's phases (card SYNC-PREPASS-WALL-TIME;
/// measurement only, never part of a report).
#[derive(Clone, Copy, Debug, Default)]
pub struct PhaseSeconds {
    pub read: f64,
    pub loop_owner: f64,
    pub condvar_join: f64,
    pub facts: f64,
}

/// [`run_for_entries`] with every census site's decision and the phase times
/// (card SYNC-PREPASS-WALL-TIME's probe and identity check).
#[derive(Clone, Debug)]
pub struct SyncPrepassDetail {
    pub prepass: SyncPrepass,
    pub files: usize,
    /// Every `10p` site, census order: `file:line function -> callee
    /// operation verdict`.
    pub loop_owner_sites: Vec<String>,
    /// Every `10q` C4 site, census order, in the same form with its kind and
    /// object.
    pub thread_sync_sites: Vec<String>,
    pub timings: PhaseSeconds,
}

/// [`run_for_entries`], also returning every site decision and phase time.
#[must_use]
pub fn run_detailed(
    entries: &[CompileEntry],
    contracts: &ResourceContracts,
) -> Option<SyncPrepassDetail> {
    let (censuses, mut timings) = censuses_for_entries(entries, contracts)?;
    let started = std::time::Instant::now();
    let prepass = from_censuses(censuses.loop_owner.as_ref(), censuses.condvar_join.as_ref());
    timings.facts = started.elapsed().as_secs_f64();
    let loop_owner_sites = censuses
        .loop_owner
        .iter()
        .flat_map(|census| &census.sites)
        .map(|site| {
            format!(
                "{}:{} {} -> {} {:?} {:?}",
                site.file, site.line, site.function, site.callee, site.operation, site.verdict
            )
        })
        .collect();
    let thread_sync_sites = censuses
        .condvar_join
        .iter()
        .flat_map(|census| &census.sites)
        .map(|site| {
            format!(
                "{}:{} {} -> {} {} {:?} {:?}",
                site.file,
                site.line,
                site.function,
                site.callee,
                site.kind,
                site.object,
                site.verdict
            )
        })
        .collect();
    Some(SyncPrepassDetail {
        prepass,
        files: censuses.files,
        loop_owner_sites,
        thread_sync_sites,
        timings,
    })
}

struct Censuses {
    files: usize,
    loop_owner: Option<loop_owner_census::Census>,
    condvar_join: Option<condvar_join_census::Census>,
}

fn censuses_for_entries(
    entries: &[CompileEntry],
    contracts: &ResourceContracts,
) -> Option<(Censuses, PhaseSeconds)> {
    if entries.is_empty() {
        return None;
    }
    let has_loop_owner = contracts
        .source_assumptions()
        .values()
        .any(|source| source.contains(LOOP_OWNER_CLAUSE));
    let has_thread_sync = contracts
        .source_assumptions()
        .values()
        .any(|source| source.contains(THREAD_SYNC_CLAUSE));
    if !has_loop_owner && !has_thread_sync {
        return None;
    }
    let loop_obligations = if has_loop_owner {
        declared_loop_owner_obligations(contracts).ok()?
    } else {
        Default::default()
    };
    let sync_tables = if has_thread_sync {
        let declared = declared_thread_sync_obligations(contracts).ok()?;
        let roles = ThreadSyncRoles::from_declared(&declared).ok()?;
        Some(SyncTables::new(roles, &FLUENT_BIT_PROGRAM_SYNC))
    } else {
        None
    };
    if loop_obligations.is_empty() && sync_tables.is_none() {
        return None;
    }
    let mut timings = PhaseSeconds::default();
    let started = std::time::Instant::now();
    // Fail closed if any compile-database source file is unreadable: a partial
    // file set could omit a non-owner caller or conflicting sync site.
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for entry in entries {
        let path = if entry.file.is_absolute() {
            entry.file.clone()
        } else {
            entry.directory.join(&entry.file)
        };
        let key = path.to_string_lossy().into_owned();
        if !seen.insert(key.clone()) {
            continue;
        }
        let text = fs::read_to_string(&path).ok()?;
        files.push(CensusFile { path: key, text });
    }
    timings.read = started.elapsed().as_secs_f64();
    let started = std::time::Instant::now();
    let loop_owner = (!loop_obligations.is_empty())
        .then(|| loop_owner_census::census(&files, &loop_obligations, &FLUENT_BIT_HOPS));
    timings.loop_owner = started.elapsed().as_secs_f64();
    let started = std::time::Instant::now();
    let condvar_join = sync_tables
        .as_ref()
        .map(|tables| condvar_join_census::census(&files, &FLUENT_BIT_HOPS, tables));
    timings.condvar_join = started.elapsed().as_secs_f64();
    Some((
        Censuses {
            files: files.len(),
            loop_owner,
            condvar_join,
        },
        timings,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn empty_contracts_skip_prepass() {
        let entry = CompileEntry {
            directory: PathBuf::from("."),
            command: "cc -c a.c".into(),
            file: PathBuf::from("a.c"),
        };
        assert!(run_for_entries(&[entry], &ResourceContracts::default()).is_none());
    }

    #[test]
    fn unreadable_source_fails_closed_to_none() {
        let module = r#"
module contract;
extern fn flb_input_collector_pause(id: i32, ins: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_loop_owner(ins, mutate);
    ensures normal resource_borrowed(id);
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &std::collections::BTreeMap::from([("loop_owner.qv".into(), module.into())]),
        )
        .unwrap();
        let entry = CompileEntry {
            directory: PathBuf::from("."),
            command: "cc -c missing.c".into(),
            file: PathBuf::from("nonexistent-sync-prepass-fixture.c"),
        };
        assert!(run_for_entries(&[entry], &contracts).is_none());
    }
}
