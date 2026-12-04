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
    let (loop_owner, condvar_join) = with_heartbeat(files.len(), || {
        let started = std::time::Instant::now();
        let loop_owner = (!loop_obligations.is_empty())
            .then(|| loop_owner_census::census(&files, &loop_obligations, &FLUENT_BIT_HOPS));
        timings.loop_owner = started.elapsed().as_secs_f64();
        crate::route_progress::note(&format!(
            "sync pre-pass: loop-owner census in {:.1}s",
            timings.loop_owner
        ));
        let started = std::time::Instant::now();
        let condvar_join = sync_tables
            .as_ref()
            .map(|tables| condvar_join_census::census(&files, &FLUENT_BIT_HOPS, tables));
        timings.condvar_join = started.elapsed().as_secs_f64();
        (loop_owner, condvar_join)
    });
    Some((
        Censuses {
            files: files.len(),
            loop_owner,
            condvar_join,
        },
        timings,
    ))
}

/// How often the pre-pass reports that it is still running.
const HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(60);

/// Card SYNC-PREPASS-WALL-TIME (AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS):
/// with route progress on, announce the censuses' begin and end and write a
/// progress line every [`HEARTBEAT`] while they run, so a CPU-bound pre-pass
/// shows progress (an audit slot's stall deadline counts the writes). With
/// progress off nothing is written and nothing else changes.
fn with_heartbeat<T>(files: usize, work: impl FnOnce() -> T) -> T {
    if !crate::route_progress::enabled() {
        return work();
    }
    crate::route_progress::note(&format!("sync pre-pass: begin, {files} file(s)"));
    let started = std::time::Instant::now();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let result = std::thread::scope(|scope| {
        scope.spawn(move || {
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(HEARTBEAT)
            {
                crate::route_progress::note(&format!(
                    "sync pre-pass: running, {:.0}s",
                    started.elapsed().as_secs_f64()
                ));
            }
        });
        let result = work();
        drop(stop);
        result
    });
    crate::route_progress::note(&format!(
        "sync pre-pass: end in {:.1}s",
        started.elapsed().as_secs_f64()
    ));
    result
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

    /// Card SYNC-PREPASS-WALL-TIME: the engine of a miniature in_tail test
    /// binary (the shapes of quirin-source-analysis's condvar/join fixtures).
    const IDENTITY_LIBRARY: &str = r#"
struct engine { pthread_t worker; void *data; };

static void engine_worker(void *data)
{
    publish(data);
}

int start(struct engine *e, void *arg)
{
    pthread_t tid;
    int ret;

    ret = mk_utils_worker_spawn(engine_worker, arg, &tid);
    if (ret == -1) {
        return -1;
    }
    e->worker = tid;
    return 0;
}

int stop(struct engine *e)
{
    int ret;
    pthread_t tid;

    tid = e->worker;
    ret = pthread_join(tid, NULL);
    return ret;
}
"#;

    /// The test file: a discharged wait and destroy (`test_ok`), a wait with
    /// no predicate loop and no lock (`test_bare`, refused) and a function
    /// with one of each (`test_mixed`), so the run facts hold discharged,
    /// refused and mixed pairs. `start` returns two states that differ only
    /// in `ret`, so `stop` is entered twice from one global state: the callee
    /// memo answers the second entry.
    const IDENTITY_TESTS: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
    int result;
};

void publish(void *data)
{
    struct box *b = data;

    pthread_mutex_lock(&b->mutex);
    b->result = 42;
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}

void test_ok(void)
{
    int ret;
    struct engine e;
    struct box b = {0};

    pthread_mutex_init(&b.mutex, NULL);
    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    ret = start(&e, &b);
    pthread_mutex_lock(&b.mutex);
    while (!b.done) {
        pthread_cond_wait(&b.cond, &b.mutex);
    }
    use(b.result);
    pthread_mutex_unlock(&b.mutex);
    ret = stop(&e);
    if (ret != 0) {
        exit(1);
    }
    pthread_cond_destroy(&b.cond);
    pthread_mutex_destroy(&b.mutex);
}

void test_bare(void)
{
    struct engine e;
    struct box b = {0};

    e.data = &b;
    start(&e, &b);
    pthread_cond_wait(&b.cond, &b.mutex);
    stop(&e);
}

void test_mixed(void)
{
    int ret;
    struct engine e;
    struct box b = {0};

    e.data = &b;
    ret = start(&e, &b);
    pthread_mutex_lock(&b.mutex);
    while (!b.done) {
        pthread_cond_wait(&b.cond, &b.mutex);
    }
    pthread_mutex_unlock(&b.mutex);
    pthread_cond_wait(&b.cond, &b.mutex);
    ret = stop(&e);
}

TEST_LIST = {
    { "ok", test_ok },
    { "bare", test_bare },
    { "mixed", test_mixed },
    { NULL, NULL }
};
"#;

    fn identity_fixture() -> (Vec<CompileEntry>, ResourceContracts, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "sync-prepass-identity-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("tests/runtime")).unwrap();
        fs::write(root.join("src/flb_lib.c"), IDENTITY_LIBRARY).unwrap();
        fs::write(root.join("tests/runtime/in_tail.c"), IDENTITY_TESTS).unwrap();
        let entries = ["src/flb_lib.c", "tests/runtime/in_tail.c"]
            .into_iter()
            .map(|file| CompileEntry {
                directory: root.clone(),
                command: format!("cc -c {file}"),
                file: PathBuf::from(file),
            })
            .collect();
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &std::collections::BTreeMap::from([(
                "libc/pthread_sync.qv".to_owned(),
                include_str!(
                    "../../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
                )
                .to_owned(),
            )]),
        )
        .unwrap();
        (entries, contracts, root)
    }

    /// Card SYNC-PREPASS-WALL-TIME: the C5 callee memo leaves every 10q site
    /// decision and the run facts byte-identical, over discharged, refused
    /// and mixed pairs, and the fixture exercises the memo.
    #[test]
    fn the_callee_memo_leaves_every_site_decision_and_fact_unchanged() {
        let (entries, contracts, root) = identity_fixture();
        let hits = qcore_c_gateway::condvar_census::run_memo_hits();
        let memoized = run_detailed(&entries, &contracts).expect("the pre-pass runs");
        assert!(
            qcore_c_gateway::condvar_census::run_memo_hits() > hits,
            "the fixture must exercise the callee memo"
        );
        let plain = qcore_c_gateway::condvar_census::without_run_memo(|| {
            run_detailed(&entries, &contracts).expect("the pre-pass runs")
        });
        let _ = fs::remove_dir_all(&root);
        assert_eq!(memoized.thread_sync_sites, plain.thread_sync_sites);
        assert_eq!(memoized.loop_owner_sites, plain.loop_owner_sites);
        assert_eq!(memoized.prepass.facts, plain.prepass.facts);
        // The pinned facts: discharged, refused and mixed pairs.
        let facts = &memoized.prepass.facts;
        let pairs = facts
            .thread_sync_pairs()
            .iter()
            .map(|(caller, callee)| format!("{caller} {callee}"))
            .collect::<Vec<_>>();
        // `test_mixed` has a discharged and a refused wait: not admitted;
        // `test_bare`'s refused wait: not admitted; `test_ok`'s destroy is
        // decided after the join the C5 reader found on every path.
        assert_eq!(
            pairs,
            [
                "publish pthread_cond_signal",
                "test_ok b",
                "test_ok pthread_cond_destroy",
                "test_ok pthread_cond_init",
                "test_ok pthread_cond_wait",
            ]
        );
        let decisions = memoized
            .thread_sync_sites
            .iter()
            .map(|site| {
                site.rsplit_once("tests/runtime/")
                    .map_or(site.as_str(), |(_, s)| s)
            })
            .collect::<Vec<_>>();
        assert!(decisions.contains(
            &"in_tail.c:40 test_ok -> pthread_cond_destroy destroy Some(\"box.cond\") Discharged"
        ));
        assert!(decisions.contains(
            &"in_tail.c:51 test_bare -> pthread_cond_wait wait Some(\"box.cond\") \
              Refused(WaitOutsidePredicateLoop)"
        ));
        assert!(decisions.contains(
            &"in_tail.c:65 test_mixed -> pthread_cond_wait wait Some(\"box.cond\") Discharged"
        ));
        assert!(decisions.contains(
            &"in_tail.c:68 test_mixed -> pthread_cond_wait wait Some(\"box.cond\") \
              Refused(WaitOutsidePredicateLoop)"
        ));
        assert!(facts.loop_owner_pairs().is_empty());
    }
}
