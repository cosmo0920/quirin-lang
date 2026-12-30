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

use qcore_c_gateway::condvar_census::{
    CutCounts, FLUENT_BIT_PROGRAM_SYNC, SyncTables, ThreadSyncRoles,
};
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
    /// The path runs of the `10q` census a budget cut: evidence of how much of
    /// the program that census read, never an input to a decision.
    pub path_cuts: CutCounts,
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
        path_cuts: condvar_join.map_or_else(CutCounts::default, |census| {
            CutCounts::of(&census.reading.cuts)
        }),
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
        Some(SyncTables::new(roles, &FLUENT_BIT_PROGRAM_SYNC).with_resource_contracts(contracts))
    } else {
        None
    };
    if loop_obligations.is_empty() && sync_tables.is_none() {
        return None;
    }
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
    // Card AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS: each census stage is a
    // progress event (the censuses add their own), so a supervisor watching
    // for progress sees this long phase work.
    crate::route_progress::note(&format!("sync pre-pass: {} file(s) read", files.len()));
    let mut premises = BTreeSet::new();
    let loop_decisions: Vec<(
        String,
        String,
        qcore_c_gateway::sync_run_facts::SiteDecision,
    )> = if !loop_obligations.is_empty() {
        crate::route_progress::note("sync pre-pass: 10p loop-owner census begin");
        let loop_census = loop_owner_census::census(&files, &loop_obligations, &FLUENT_BIT_HOPS);
        crate::route_progress::note("sync pre-pass: 10p loop-owner census end");
        premises.insert("P-INSTANCE".to_owned());
        premises.insert("10p-thread-entry-census".to_owned());
        loop_census
            .site_decisions()
            .into_iter()
            .map(|(f, c, d)| (f.to_owned(), c.to_owned(), d))
            .collect()
    } else {
        Vec::new()
    };
    let mut path_cuts = CutCounts::default();
    let sync_decisions: Vec<(
        String,
        String,
        qcore_c_gateway::sync_run_facts::SiteDecision,
    )> = if let Some(tables) = sync_tables.as_ref() {
        crate::route_progress::note("sync pre-pass: 10q condvar-join census begin");
        let sync_census = condvar_join_census::census(&files, &FLUENT_BIT_HOPS, tables);
        crate::route_progress::note("sync pre-pass: 10q condvar-join census end");
        path_cuts = CutCounts::of(&sync_census.reading.cuts);
        crate::route_progress::note(&format!("sync pre-pass: {path_cuts}"));
        premises.insert("P-SYNC-INSTANCE".to_owned());
        premises.insert("P-JOIN-IDENTITY".to_owned());
        premises.insert("10q-condvar-join-census".to_owned());
        sync_census
            .site_decisions()
            .into_iter()
            .map(|(f, c, d)| (f.to_owned(), c.to_owned(), d))
            .collect()
    } else {
        Vec::new()
    };
    drop(files);
    let loop_owner_sites = loop_decisions.len();
    let thread_sync_sites = sync_decisions.len();
    let loop_refs: Vec<(&str, &str, qcore_c_gateway::sync_run_facts::SiteDecision)> =
        loop_decisions
            .iter()
            .map(|(f, c, d)| (f.as_str(), c.as_str(), *d))
            .collect();
    let sync_refs: Vec<(&str, &str, qcore_c_gateway::sync_run_facts::SiteDecision)> =
        sync_decisions
            .iter()
            .map(|(f, c, d)| (f.as_str(), c.as_str(), *d))
            .collect();
    let facts = Arc::new(RunSyncFacts::from_verdicts(loop_refs, sync_refs, premises));
    Some(SyncPrepass {
        facts,
        loop_owner_sites,
        thread_sync_sites,
        path_cuts,
    })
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
