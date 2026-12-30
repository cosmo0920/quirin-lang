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

//! SYNC-PREPASS-WALL-TIME (remainder) — a reading a path budget cut admits
//! only what the complete reading admits (`QCore.CondvarJoin`,
//! `a_cut_reading_admits_only_what_the_complete_reading_admits`).
//!
//! Two test roots reach one `pthread_cond_destroy`: `test_joined` joined its
//! thread and checked the result, `test_unjoined` leaves its thread running on
//! one arm. The complete reading refuses the destroy. Each budget hides the
//! arm that refuses it from the second root's run, so a reading that only
//! marked the states it kept would settle the site on the first root's join.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::condvar_census::{
    PATH_BUDGET_EXCEEDED, PathBudgets, ROOT_BUDGET_EXHAUSTED, RunKind,
};
use qcore_c_gateway::sync_run_facts::RunSyncFacts;
use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::condvar_join::SyncVerdict;
use quirin_source_analysis::condvar_join_census::{
    Census, SiteVerdict, census_budgeted, fluent_bit_sync_with_contracts,
};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

#[path = "../../qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[path = "condvar_path_budgets/initialised.rs"]
mod initialised;
#[path = "condvar_path_budgets/reinitialised.rs"]
mod reinitialised;
#[path = "condvar_path_budgets/remaining.rs"]
mod remaining;
#[path = "condvar_path_budgets/repeated.rs"]
mod repeated;
#[path = "condvar_path_budgets/retention.rs"]
mod retention;
#[path = "condvar_path_budgets/threads.rs"]
mod threads;
#[path = "condvar_path_budgets/unkeyed.rs"]
mod unkeyed;

/// Steps the joined root's run needs and the unjoined one's does not fit in.
const FEW_STEPS: usize = 24;

const COMMON: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
};
struct engine { void *data; };

static void engine_worker(void *data)
{
    struct box *b = data;

    pthread_mutex_lock(&b->mutex);
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}

static void waiter(struct box *b)
{
    pthread_mutex_lock(&b->mutex);
    while (!b->done) {
        pthread_cond_wait(&b->cond, &b->mutex);
    }
    pthread_mutex_unlock(&b->mutex);
}

static int pick(int which)
{
    if (which) {
        return 0;
    }
    unlink("stale.log");
    return 1;
}

static void finish(struct box *b)
{
    unlink("fixture.log");
    pthread_cond_destroy(&b->cond);
}
"#;

const JOINED: &str = r#"
void test_joined(void)
{
    int ret;
    pthread_t tid;
    struct engine e;
    struct box b;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(engine_worker, &b, &tid);
    ret = pthread_join(tid, NULL);
    if (ret != 0) {
        exit(1);
    }
    finish(&b);
}
"#;

/// The unjoined root: `filler` statements, then the release on the arm where
/// `pick` returned 1 (the state a full set of one drops), through `release`.
fn unjoined(filler: usize, release: &str) -> String {
    format!(
        "\nvoid test_unjoined(void)\n{{\n    int ret;\n    pthread_t tid;\n    struct engine e;\n    \
         struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n    e.data = &b;\n    mk_utils_worker_spawn(engine_worker, &b, &tid);\n{}    \
         ret = pick(0);\n    if (ret == 1) {{\n        {release}(&b);\n    }}\n}}\n",
        "    tick();\n".repeat(filler)
    )
}

/// `finish` under nine frames, one more than the path reader enters.
fn nested() -> String {
    let mut text = String::from("static void deep0(struct box *b) { finish(b); }\n");
    for depth in 1..9 {
        text.push_str(&format!(
            "static void deep{depth}(struct box *b) {{ deep{}(b); }}\n",
            depth - 1
        ));
    }
    text
}

/// The program with the given roots, and its budgets, for one limit.
fn control(joined: bool, unjoined_root: bool, limit: &str) -> Census {
    let mut budgets = PathBudgets::default();
    let (mut filler, mut release) = (0, "finish");
    match limit {
        "none" => {}
        "steps" => {
            budgets.root_steps = FEW_STEPS;
            filler = FEW_STEPS;
        }
        "states" => budgets.paths = 1,
        "nesting" => release = "deep8",
        other => panic!("unknown limit {other}"),
    }
    program(
        joined,
        unjoined_root.then(|| unjoined(filler, release)),
        budgets,
    )
}

fn program(joined: bool, unjoined_root: Option<String>, budgets: PathBudgets) -> Census {
    let mut text = format!("{COMMON}\n{}", nested());
    let mut table = String::new();
    if joined {
        text.push_str(JOINED);
        table.push_str("    { \"joined\", test_joined },\n");
    }
    if let Some(root) = unjoined_root {
        text.push_str(&root);
        table.push_str("    { \"unjoined\", test_unjoined },\n");
    }
    text.push_str(&format!(
        "\nTEST_LIST = {{\n{table}    {{ NULL, NULL }}\n}};\n"
    ));
    let stdlib = load_resource_contract_sources(&BTreeMap::from([(
        "libc/stdlib.qv".to_owned(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
        ))
        .to_owned(),
    )]))
    .expect("libc/stdlib.qv loads");
    let sync = fluent_bit_sync_with_contracts(
        "libc/pthread_sync.qv",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
        )),
        Some(&stdlib),
    )
    .expect("the six thread-sync roles are declared");
    let files = [CensusFile {
        path: "tests/runtime/in_tail.c".into(),
        text,
    }];
    census_budgeted(&files, &FLUENT_BIT_HOPS, &sync, None, budgets)
}

fn destroy(census: &Census) -> &SiteVerdict {
    census
        .sites
        .iter()
        .find(|site| site.kind == "destroy")
        .expect("the destroy is a C4 site")
}

fn admitted_pairs(census: &Census) -> BTreeSet<(String, String)> {
    RunSyncFacts::from_verdicts([], census.site_decisions(), [])
        .thread_sync_pairs()
        .clone()
}

fn verdict_name(verdict: &SyncVerdict) -> &'static str {
    match verdict {
        SyncVerdict::Discharged => "discharged",
        SyncVerdict::Unresolved { .. } => "unresolved",
        SyncVerdict::NotDischarged { .. } => "notDischarged",
        SyncVerdict::Refused(_) => "refused",
    }
}

/// The shared `decision-vectors/1` rows (`QCore.CondvarJoin.controlVerdict`),
/// each read from the fixture; the run facts admit the destroy exactly where
/// the row discharges it.
#[test]
fn decision_vectors_hold() {
    let vectors = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/condvar_path_budgets.vectors.json"
    ));
    let mut harness = vectors.harness();
    harness.assert_table(
        "control_verdict",
        |row| {
            let census = control(row.bool("joined"), row.bool("unjoined"), row.str("limit"));
            let site = destroy(&census);
            let pair = (site.function.clone(), site.callee.clone());
            assert_eq!(
                admitted_pairs(&census).contains(&pair),
                site.verdict == SyncVerdict::Discharged,
            );
            verdict_name(&site.verdict).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "retention_control",
        |row| {
            let (naming, worker) = (row.str("naming"), row.str("worker"));
            retention::control(naming, worker, row.bool("joined")).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "start_control",
        |row| threads::start_control(row.str("call"), row.str("place")).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "constant_control",
        |row| threads::constant_control(row.str("change")).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "entry_control",
        |row| {
            threads::entry_control(
                row.bool("one_name"),
                row.bool("first_joins"),
                row.bool("second_joins"),
            )
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "conditional_control",
        |row| remaining::conditional_control(row.str("position")).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "value_control",
        |row| remaining::value_control(row.str("declared"), row.nat("value")).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "last_use_control",
        |row| {
            let (set, waiter) = (row.bool("set_elsewhere"), row.bool("other_waiter"));
            remaining::last_use_control(row.str("starts"), set, waiter).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "existence_control",
        |row| {
            repeated::existence_control(row.str("shape"), row.str("again"), row.bool("init"))
                .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "initialisation_control",
        |row| initialised::initialisation_control(row.str("origin"), row.str("placed")).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    harness.finish();
}

/// Every cut is named with the run it cut, and a run nothing cut is not.
#[test]
fn a_cut_run_is_reported() {
    assert!(control(true, true, "none").reading.cuts.is_empty());
    assert!(control(true, false, "steps").reading.cuts.is_empty());
    for (limit, reason) in [
        ("steps", ROOT_BUDGET_EXHAUSTED),
        ("states", PATH_BUDGET_EXCEEDED),
    ] {
        let census = control(true, true, limit);
        let [cut] = census.reading.cuts.as_slice() else {
            panic!("one cut run under {limit}: {:?}", census.reading.cuts);
        };
        assert_eq!(cut.kind, RunKind::Root);
        assert!(cut.name.ends_with("test_unjoined"), "{cut:?}");
        assert_eq!(cut.steps_exhausted, limit == "steps");
        assert_eq!(cut.states_dropped > 0, limit == "states");
        // The releases the run never reached have rows, and say why.
        for what in ["`unlink`", "`pthread_cond_destroy`", "scope end of `b`"] {
            let row = census
                .releases
                .iter()
                .find(|r| r.reading.root.ends_with("test_unjoined") && r.reading.what == what)
                .unwrap_or_else(|| panic!("no {what} row under {limit}"));
            assert!(row.reading.unresolved.contains(reason), "{row:?}");
            assert!(!row.verdict.admits(), "{row:?}");
        }
    }
}

/// Over every small budget: no pair and no release is admitted that the
/// complete reading does not admit, and no release of the complete reading
/// has no row.
#[test]
fn no_budget_adds_an_admission_or_loses_a_release() {
    let key = |census: &Census| -> BTreeSet<(String, usize, String, bool)> {
        census
            .releases
            .iter()
            .map(|r| {
                (
                    r.reading.root.clone(),
                    r.reading.line,
                    r.reading.what.clone(),
                    r.verdict.admits(),
                )
            })
            .collect()
    };
    let root = || Some(unjoined(3, "finish"));
    let complete = program(true, root(), PathBudgets::default());
    assert!(complete.reading.cuts.is_empty());
    let (pairs, releases) = (admitted_pairs(&complete), key(&complete));
    let mut cut = 0;
    for root_steps in 0..40 {
        for paths in 1..4 {
            let census = program(
                true,
                root(),
                PathBudgets {
                    root_steps,
                    paths,
                    ..PathBudgets::default()
                },
            );
            cut += usize::from(!census.reading.cuts.is_empty());
            assert!(admitted_pairs(&census).is_subset(&pairs));
            let rows = key(&census);
            for (root, line, what, admitted) in &releases {
                let row = |answer| rows.contains(&(root.clone(), *line, what.clone(), answer));
                assert!(row(true) || row(false), "{root}:{line} {what} has no row");
                assert!(*admitted || !row(true), "{root}:{line} {what} is admitted");
            }
        }
    }
    assert!(cut > 20, "{cut} cut readings");
}

/// A spawned entry whose cut run kept only a joined exit is not read as
/// joining its child: the arm that returns without a join was dropped, and
/// the state kept in its place ended the process.
#[test]
fn a_cut_entry_run_is_unresolved_at_its_exit() {
    let test = r#"
static void child(void *data) { data = 0; }
static int early(void *data) { return data != 0; }

static void parent(void *data)
{
    int ret;
    pthread_t tid;

    mk_utils_worker_spawn(child, data, &tid);
    if (early(data)) {
        ret = pthread_join(tid, NULL);
        if (ret != 0) {
            exit(1);
        }
        return;
    }
    ret = pick(0);
    if (ret == 0) {
        exit(1);
    }
}

void test_unjoined(void)
{
    int ret;
    pthread_t tid;

    mk_utils_worker_spawn(parent, 0, &tid);
    ret = pthread_join(tid, NULL);
}
"#;
    let exit = |paths| {
        let budgets = PathBudgets {
            paths,
            ..PathBudgets::default()
        };
        let census = program(false, Some(test.into()), budgets);
        let cut = census
            .reading
            .cuts
            .iter()
            .any(|cut| cut.kind == RunKind::Entry);
        (census.reading.entry_exits["parent"].clone(), cut)
    };
    let (complete, cut) = exit(PathBudgets::default().paths);
    assert!(!cut && complete.unresolved.is_empty(), "{complete:?}");
    assert_eq!(complete.live["child"].len(), 2, "{complete:?}");
    let (kept, cut) = exit(1);
    assert!(cut);
    assert_eq!(kept.live["child"].len(), 1, "{kept:?}");
    assert!(kept.unresolved.contains(PATH_BUDGET_EXCEEDED), "{kept:?}");
}

/// Card CONDVAR-PATH-BUDGET-CUT-ROOTS: a multi-branch diamond fixture with
/// dead local bindings and repeated helper calls would explode to 2^10 states
/// (exceeding a tight step budget) without dead-local `Env` pruning and callee
/// memoization. With state deduplication, it stays well within budget and
/// discharges cleanly.
#[test]
fn diamond_dedup_stays_within_step_budget_and_discharges() {
    let mut branches = String::new();
    for k in 0..10 {
        branches.push_str(&format!(
            "    int d{k};\n    if (flag) {{ d{k} = 0; }} else {{ d{k} = 1; }}\n"
        ));
    }
    let test = format!(
        r#"
static void helper_unlink(void)
{{
    unlink("helper.log");
}}

void test_unjoined(void)
{{
    int ret;
    int flag;
    pthread_t tid;
    struct engine e;
    struct box b;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(engine_worker, &b, &tid);
{branches}
    ret = pthread_join(tid, NULL);
    if (ret != 0) {{
        exit(1);
    }}
    helper_unlink();
    helper_unlink();
    finish(&b);
}}
"#
    );
    let budgets = PathBudgets {
        root_steps: 200,
        ..PathBudgets::default()
    };
    let census = program(false, Some(test), budgets);
    assert!(
        census.reading.cuts.is_empty(),
        "diamond fixture should stay within 200 steps after dedup: {:?}",
        census.reading.cuts
    );
    let site = destroy(&census);
    assert_eq!(site.verdict, SyncVerdict::Discharged, "{site:?}");
    let unlink = census
        .releases
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("unlink release row");
    assert_eq!(unlink.verdict, SyncVerdict::Discharged, "{unlink:?}");
}

/// Card CONDVAR-PATH-BUDGET-CUT-ROOTS: when only the step budget is exhausted
/// (no states dropped), a release *before* the cut stays `Discharged`, while a
/// release *after* the cut stays `Unresolved` fail-closed. When states *are*
/// dropped (`paths = 1`), the cut opens fail-closed.
#[test]
fn pre_cut_release_stays_discharged_while_post_cut_stays_unresolved() {
    let filler = "    tick();\n".repeat(40);
    let test = format!(
        r#"
void test_unjoined(void)
{{
    int ret;
    pthread_t tid;
    struct engine e;
    struct box b;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(engine_worker, &b, &tid);
    ret = pthread_join(tid, NULL);
    if (ret != 0) {{
        exit(1);
    }}
    unlink("before_cut.log");
{filler}
    unlink("after_cut.log");
    pthread_cond_destroy(&b.cond);
}}
"#
    );
    let budgets = PathBudgets {
        root_steps: 25,
        ..PathBudgets::default()
    };
    let census = program(false, Some(test), budgets);
    let [cut] = census.reading.cuts.as_slice() else {
        panic!("expected one step-cut root: {:?}", census.reading.cuts);
    };
    assert!(cut.steps_exhausted);
    assert_eq!(cut.states_dropped, 0);

    let mut unlinks: Vec<_> = census
        .releases
        .iter()
        .filter(|r| r.reading.what == "`unlink`")
        .collect();
    unlinks.sort_by_key(|r| r.reading.line);
    assert_eq!(unlinks.len(), 2, "{unlinks:?}");
    let (pre_cut, post_cut) = (unlinks[0], unlinks[1]);
    assert_eq!(
        pre_cut.verdict,
        SyncVerdict::Discharged,
        "pre-cut release with no dropped states must not be spuriously opened: {pre_cut:?}"
    );
    assert!(
        matches!(post_cut.verdict, SyncVerdict::Unresolved { .. }),
        "post-cut release must stay unresolved: {post_cut:?}"
    );
    assert!(
        post_cut.reading.unresolved.contains(ROOT_BUDGET_EXHAUSTED),
        "{post_cut:?}"
    );
    let site = destroy(&census);
    assert!(
        matches!(site.verdict, SyncVerdict::Unresolved { .. }),
        "post-cut destroy must stay unresolved: {site:?}"
    );
}

/// Card CONDVAR-PATH-BUDGET-CUT-ROOTS: state deduplication never merges an
/// unjoined thread state with a joined state; a genuine violation in one
/// diamond arm stays `NotDischarged`.
#[test]
fn state_merging_never_drops_unjoined_violation() {
    let mut branches = String::new();
    for k in 0..8 {
        branches.push_str(&format!(
            "    int d{k};\n    if (flag) {{ d{k} = 0; }} else {{ d{k} = 1; }}\n"
        ));
    }
    let test = format!(
        r#"
void test_unjoined(void)
{{
    int ret;
    int flag;
    pthread_t tid;
    struct engine e;
    struct box b;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(engine_worker, &b, &tid);
{branches}
    if (flag) {{
        ret = pthread_join(tid, NULL);
        if (ret != 0) {{
            exit(1);
        }}
    }}
    finish(&b);
}}
"#
    );
    let budgets = PathBudgets {
        root_steps: 200,
        ..PathBudgets::default()
    };
    let census = program(false, Some(test), budgets);
    assert!(
        census.reading.cuts.is_empty(),
        "violation fixture should stay within budget: {:?}",
        census.reading.cuts
    );
    let site = destroy(&census);
    assert!(
        matches!(site.verdict, SyncVerdict::NotDischarged { .. }),
        "unjoined arm must never be dropped by merging: {site:?}"
    );
    assert!(
        !admitted_pairs(&census).contains(&(site.function.clone(), site.callee.clone())),
        "violating destroy must not be admitted"
    );
}
