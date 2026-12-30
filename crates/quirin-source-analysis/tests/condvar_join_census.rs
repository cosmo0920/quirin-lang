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

//! W47-CONDVAR-JOIN-PUBLICATION — the condvar/join census over fixtures built
//! from the bound shapes of `docs/reports/w47-tail-pause-bindings/bindings.json`
//! (B41–B58), negative controls first, then the production contract module:
//! its clauses load, a malformed clause rejects the module, and the per-unit
//! resource route refuses every declared call.
//!
//! The fixture is a miniature of the in_tail runtime test binary: `start`
//! spawns the engine worker through `mk_utils_worker_spawn` and stores its
//! identifier in `e->worker`, the worker runs the test's callback `publish`
//! (defined in the test file, so the worker retains the test's storage), and
//! `stop` joins it. Each test is one NC case.

use std::collections::BTreeMap;

use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::{
    ThreadSyncOperation, load_resource_contract_sources, thread_sync_obligations,
};
use qcore_core::condvar_join::{KeptRefusal, SyncVerdict};
use quirin_source_analysis::condvar_join_census::{
    Census, ReleaseVerdict, SiteVerdict, census, fluent_bit_sync, fluent_bit_sync_with_contracts,
};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

const CONTRACTS: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv");

/// The engine: a checked join on every path (the NC2 control's stop).
const LIBRARY: &str = r#"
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

int stop_r2(struct engine *e, int status)
{
    int ret;
    pthread_t tid;

    tid = e->worker;
    if (status == 0) {
        pthread_join(tid, NULL);
        return 0;
    }
    ret = pthread_join(tid, NULL);
    return ret;
}
"#;

/// The test file's shared part: the storage and the publishing callback.
const COMMON: &str = r#"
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
"#;

const NC2: &str = r#"
void test_nc2(void)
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
"#;

/// The other functions the programs call, read. Without a body or a role a
/// call may start a thread, and the releases after it stay open (card
/// CONDVAR-THREAD-GAPS).
const CALLED: &str = r#"
int pthread_mutex_init(pthread_mutex_t *mutex, void *attr) { return 0; }
void use(int value) { }
int setup(void *data) { return 0; }
void run(void *data) { }
"#;

fn program(tests: &[&str], table: &str, extra: &[(&str, &str)]) -> Census {
    let mut files = vec![
        CensusFile {
            path: "src/flb_lib.c".into(),
            text: LIBRARY.into(),
        },
        CensusFile {
            path: "tests/runtime/in_tail.c".into(),
            text: format!(
                "{COMMON}\n{}\nTEST_LIST = {{\n{table}\n    {{ NULL, NULL }}\n}};\n",
                tests.join("\n")
            ),
        },
        CensusFile {
            path: "src/called.c".into(),
            text: CALLED.into(),
        },
    ];
    for (path, text) in extra {
        files.push(CensusFile {
            path: (*path).into(),
            text: (*text).into(),
        });
    }
    census(&files, &FLUENT_BIT_HOPS, &sync())
}

fn sites<'a>(census: &'a Census, function: &str, kind: &str) -> Vec<&'a SiteVerdict> {
    let found = census
        .sites
        .iter()
        .filter(|s| s.function.ends_with(function) && s.kind == kind)
        .collect::<Vec<_>>();
    assert!(
        !found.is_empty(),
        "no {kind} site in {function}: {:#?}",
        census.sites
    );
    found
}

fn releases<'a>(census: &'a Census, root: &str) -> Vec<&'a ReleaseVerdict> {
    let found = census
        .releases
        .iter()
        .filter(|r| r.reading.root.ends_with(root))
        .collect::<Vec<_>>();
    assert!(
        !found.is_empty(),
        "no release under {root}: {:#?}",
        census.releases
    );
    found
}

fn not_discharged_with(verdict: &SyncVerdict, words: &str) {
    match verdict {
        SyncVerdict::NotDischarged { reason } => {
            assert!(reason.contains(words), "{reason}");
        }
        other => panic!("expected a refusal naming `{words}`, got {other:?}"),
    }
}

#[test]
fn nc4_publication_is_not_a_join() {
    // E publishes `done`; T observes it and releases before any join.
    let test = r#"
void test_nc4(void)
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
    pthread_mutex_unlock(&b.mutex);
    pthread_cond_destroy(&b.cond);
    ret = stop(&e);
}
"#;
    let census = program(&[test], r#"    { "nc4", test_nc4 },"#, &[]);
    let found = releases(&census, "test_nc4");
    let destroy = found
        .iter()
        .find(|r| r.reading.what == "`pthread_cond_destroy`")
        .expect("the destroy is a release");
    not_discharged_with(&destroy.verdict, "publication is not a join");
    // The condvar's own C4 quiescence is a different obligation: the only
    // signaller signals once per thread (derived) and the waiter observed the
    // predicate under the mutex, so no signal follows and no waiter blocks.
    // That admits the `destroy` as a condvar operation; it grants nothing to
    // the storage the worker may still touch, which C5 refuses above.
    let lifecycle = sites(&census, "test_nc4", "destroy");
    assert!(
        lifecycle.iter().all(|s| s.verdict.admits()),
        "{lifecycle:#?}"
    );
}

#[test]
fn nc5_a_timeout_is_not_cancellation() {
    let test = r#"
void test_nc5(void)
{
    int ret;
    struct engine e;
    struct box b = {0};
    struct timespec deadline;

    pthread_mutex_init(&b.mutex, NULL);
    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    ret = start(&e, &b);
    pthread_mutex_lock(&b.mutex);
    while (!b.done) {
        ret = pthread_cond_timedwait(&b.cond, &b.mutex, &deadline);
        if (ret != 0) {
            break;
        }
    }
    pthread_mutex_unlock(&b.mutex);
    if (ret != 0) {
        pthread_cond_destroy(&b.cond);
        return;
    }
    ret = stop(&e);
    if (ret != 0) {
        exit(1);
    }
}
"#;
    let census = program(&[test], r#"    { "nc5", test_nc5 },"#, &[]);
    let found = releases(&census, "test_nc5");
    let destroy = found
        .iter()
        .find(|r| r.reading.what == "`pthread_cond_destroy`")
        .expect("the destroy is a release");
    not_discharged_with(&destroy.verdict, "timeout is not cancellation");
    // The timed wait itself, in its predicate loop, is admitted.
    assert!(sites(&census, "test_nc5", "wait")[0].verdict.admits());
}

#[test]
fn nc9_fixture_removal_before_the_join_is_rejected() {
    let test = r#"
static void teardown(struct engine *e)
{
    unlink("fixture.log");
    stop(e);
}

void test_nc9(void)
{
    int ret;
    struct engine e;

    ret = start(&e, 0);
    teardown(&e);
}
"#;
    let census = program(&[test], r#"    { "nc9", test_nc9 },"#, &[]);
    let found = releases(&census, "test_nc9");
    let unlink = found
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("the unlink is a release");
    not_discharged_with(&unlink.verdict, "released before any join");
}

#[test]
fn an_unchecked_join_branch_cannot_discharge_r2() {
    // `flb_stop`'s shape: one branch joins and returns 0 without checking.
    let test = r#"
void test_r2(void)
{
    int ret;
    struct engine e;

    ret = start(&e, 0);
    ret = stop_r2(&e, ret);
    if (ret != 0) {
        exit(1);
    }
    unlink("fixture.log");
}
"#;
    let census = program(&[test], r#"    { "r2", test_r2 },"#, &[]);
    let unlink = releases(&census, "test_r2")
        .into_iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("the unlink is a release");
    not_discharged_with(&unlink.verdict, "is not checked");
}

/// Card FQ-69 (W47-CONDVAR-JOIN-RESPAWN-COLLAPSE): the reader keys a thread
/// by its spawn entry, so a test that starts the engine twice would collapse
/// two engine threads into one. `between` runs after the first start.
fn respawn_unlink(name: &str, between: &str) -> SyncVerdict {
    let test = format!(
        "\nvoid test_{name}(void)\n{{\n    int ret;\n    struct engine e;\n\n    \
         ret = start(&e, 0);\n{between}    ret = start(&e, 0);\n    ret = stop(&e);\n    \
         if (ret != 0) {{\n        exit(1);\n    }}\n    unlink(\"fixture.log\");\n}}\n"
    );
    let table = format!("    {{ \"{name}\", test_{name} }},");
    let census = program(&[&test], &table, &[]);
    releases(&census, &format!("test_{name}"))
        .into_iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("the unlink is a release")
        .verdict
        .clone()
}

fn unresolved_by_respawn(verdict: &SyncVerdict) {
    match verdict {
        SyncVerdict::Unresolved { reasons } => assert!(
            reasons
                .iter()
                .any(|r| r.contains("`engine_worker` is spawned again")),
            "{reasons:?}"
        ),
        other => panic!("expected the respawn to leave the release unresolved, got {other:?}"),
    }
}

#[test]
fn nc_a_second_spawn_of_a_live_entry_is_unresolved() {
    // Two starts, one checked stop: one engine thread is never joined. Read
    // by entry, the checked join would look like it ended both.
    unresolved_by_respawn(&respawn_unlink("twice", ""));
}

#[test]
fn nc_a_respawn_after_an_unchecked_join_is_unresolved() {
    // The first stop's result is dropped, so its thread may still run when
    // the entry is spawned again.
    unresolved_by_respawn(&respawn_unlink("unchecked", "    stop(&e);\n"));
}

#[test]
fn a_respawn_after_a_checked_join_still_discharges() {
    // The first thread ended by a checked join: the second spawn is fresh.
    let between = "    ret = stop(&e);\n    if (ret != 0) {\n        exit(1);\n    }\n";
    assert_eq!(respawn_unlink("checked", between), SyncVerdict::Discharged);
}

#[test]
fn nc8_a_wait_without_its_predicate_loop_makes_no_result_claim() {
    let test = r#"
void test_nc8(void)
{
    int ret;
    struct engine e;
    struct box b = {0};

    pthread_mutex_init(&b.mutex, NULL);
    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    ret = start(&e, &b);
    pthread_mutex_lock(&b.mutex);
    pthread_cond_wait(&b.cond, &b.mutex);
    use(b.result);
    pthread_mutex_unlock(&b.mutex);
    ret = stop(&e);
    if (ret != 0) {
        exit(1);
    }
}
"#;
    // NC2 in the same program supplies the condvar's predicate.
    let census = program(
        &[NC2, test],
        r#"    { "nc2", test_nc2 },
    { "nc8", test_nc8 },"#,
        &[],
    );
    assert_eq!(
        sites(&census, "test_nc8", "wait")[0].verdict,
        SyncVerdict::Refused(KeptRefusal::WaitOutsidePredicateLoop)
    );
    let read = sites(&census, "test_nc8", "read");
    assert!(read.iter().all(|s| !s.verdict.admits()), "{read:#?}");
}

#[test]
fn nc2_the_await_join_path_is_admitted_and_the_public_signal_is_not() {
    let census = program(&[NC2], r#"    { "nc2", test_nc2 },"#, &[]);
    // `publish` has external linkage, so code that is not read may call it on
    // a condvar it destroyed (card CONDVAR-USE-AFTER-UNSEEN-DESTROY).
    let signal = &sites(&census, "publish", "signal")[0].verdict;
    assert!(
        matches!(signal, SyncVerdict::Unresolved { reasons }
            if reasons.iter().all(|why| why.contains("destroyed already, by an unread caller"))),
        "{:#?}",
        census.sites
    );
    assert!(sites(&census, "test_nc2", "wait")[0].verdict.admits());
    assert!(sites(&census, "test_nc2", "init")[0].verdict.admits());
    for read in sites(&census, "test_nc2", "read") {
        assert!(read.verdict.admits(), "{read:#?}");
    }
    assert_eq!(
        census.results.get("box.cond").cloned().unwrap_or_default(),
        ["box.result".to_owned()].into_iter().collect()
    );
    for release in releases(&census, "test_nc2") {
        assert!(release.verdict.admits(), "{release:#?}");
    }
    for destroy in sites(&census, "test_nc2", "destroy") {
        assert!(destroy.verdict.admits(), "{destroy:#?}");
    }
}

#[test]
fn a_result_written_after_the_predicate_is_not_a_publication() {
    let late = COMMON.replace(
        "    b->result = 42;\n    b->done = 1;\n",
        "    b->done = 1;\n    b->result = 42;\n",
    );
    let mut census_files = vec![
        CensusFile {
            path: "src/flb_lib.c".into(),
            text: LIBRARY.into(),
        },
        CensusFile {
            path: "tests/runtime/in_tail.c".into(),
            text: format!(
                "{late}\n{NC2}\nTEST_LIST = {{ {{ \"nc2\", test_nc2 }}, {{ NULL, NULL }} }};\n"
            ),
        },
    ];
    let census = census(
        &std::mem::take(&mut census_files),
        &FLUENT_BIT_HOPS,
        &sync(),
    );
    // `done` is written first, so `result` is not a published result at all:
    // the section writes it after the predicate.
    let signal = sites(&census, "publish", "signal");
    assert!(
        !signal[0].verdict.admits() || !census.results.contains_key("box.cond"),
        "{signal:#?}"
    );
}

#[test]
fn kept_refusals_refuse() {
    let extra = r#"
struct other { pthread_mutex_t a; pthread_mutex_t b; pthread_cond_t cond; int ready; };
static pthread_cond_t global_cond = PTHREAD_COND_INITIALIZER;

void broadcast_all(struct box *b)
{
    pthread_mutex_lock(&b->mutex);
    b->done = 1;
    pthread_cond_broadcast(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}

void signal_unlocked(struct box *b)
{
    b->done = 1;
    pthread_cond_signal(&b->cond);
}

void two_mutexes(struct other *o)
{
    pthread_mutex_lock(&o->a);
    while (!o->ready) {
        pthread_cond_wait(&o->cond, &o->a);
    }
    pthread_mutex_unlock(&o->a);
    pthread_mutex_lock(&o->b);
    while (!o->ready) {
        pthread_cond_wait(&o->cond, &o->b);
    }
    pthread_mutex_unlock(&o->b);
}

void c11_and_rwlock(cnd_t *c, mtx_t *m, pthread_rwlock_t *rw, pthread_mutex_t *mu)
{
    cnd_wait(c, m);
    pthread_rwlock_rdlock(rw);
    pthread_mutex_trylock(mu);
}
"#;
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[("src/extra.c", extra)],
    );
    assert_eq!(
        sites(&census, "broadcast_all", "broadcast")[0].verdict,
        SyncVerdict::Refused(KeptRefusal::Broadcast)
    );
    assert_eq!(
        sites(&census, "signal_unlocked", "signal")[0].verdict,
        SyncVerdict::Refused(KeptRefusal::SignalWithoutMutex)
    );
    for wait in sites(&census, "two_mutexes", "wait") {
        assert_eq!(
            wait.verdict,
            SyncVerdict::Refused(KeptRefusal::CondvarWithTwoMutexes)
        );
    }
    let refused = census
        .sites
        .iter()
        .filter(|s| s.kind == "refused")
        .map(|s| s.verdict.clone())
        .collect::<Vec<_>>();
    for kind in [
        KeptRefusal::C11Condvar,
        KeptRefusal::Rwlock,
        KeptRefusal::TryOrTimedLock,
        KeptRefusal::StaticInitializer,
    ] {
        assert!(
            refused.contains(&SyncVerdict::Refused(kind)),
            "{kind:?}: {refused:?}"
        );
    }
}

/// The worker status handshake (B52–B54): one signal per worker lifetime.
const HANDSHAKE: &str = r#"
struct instance { pthread_mutex_t init_mutex; pthread_cond_t init_condition; int init_status; };

static void set_status(struct instance *thi, int status)
{
    pthread_mutex_lock(&thi->init_mutex);
    thi->init_status = status;
    pthread_cond_signal(&thi->init_condition);
    pthread_mutex_unlock(&thi->init_mutex);
}

static int get_status(struct instance *thi)
{
    int status;

    pthread_mutex_lock(&thi->init_mutex);
    while (thi->init_status == 0) {
        pthread_cond_wait(&thi->init_condition, &thi->init_mutex);
    }
    pthread_mutex_unlock(&thi->init_mutex);
    pthread_cond_destroy(&thi->init_condition);
    pthread_cond_init(&thi->init_condition, NULL);
    status = thi->init_status;
    return status;
}

static struct instance *create(void)
{
    struct instance *thi;

    thi = flb_calloc(1, sizeof(struct instance));
    if (!thi) {
        return NULL;
    }
    thi->init_status = 0;
    pthread_mutex_init(&thi->init_mutex, NULL);
    pthread_cond_init(&thi->init_condition, NULL);
    return thi;
}

static void worker(void *data)
{
    int ret;
    struct instance *thi = data;

    ret = setup(thi);
    if (ret == -1) {
        set_status(thi, 2);
        return;
    }
    set_status(thi, 1);
    run(thi);
}

int instance_init(void)
{
    pthread_t tid;
    struct instance *thi;

    thi = create();
    if (!thi) {
        return -1;
    }
    mk_utils_worker_spawn(worker, thi, &tid);
    return get_status(thi);
}
"#;

#[test]
fn the_worker_status_handshake_is_admitted_under_the_derived_single_signal() {
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[("src/instance.c", HANDSHAKE)],
    );
    for kind in ["wait", "destroy", "init", "read"] {
        for site in sites(&census, "get_status", kind) {
            assert!(site.verdict.admits(), "{kind}: {site:#?}");
        }
    }
    assert!(sites(&census, "set_status", "signal")[0].verdict.admits());
    assert!(sites(&census, "create", "init")[0].verdict.admits());
}

/// A function that is not read and is given the instance may signal or wait on
/// its condvar from a thread of its own, or destroy it before the caller waits
/// (card CONDVAR-USE-AFTER-UNSEEN-DESTROY).
#[test]
fn nc_an_unread_call_withholds_the_handshakes_destroy() {
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[(
            "src/instance.c",
            &HANDSHAKE.replace("run(thi)", "run_unread(thi)"),
        )],
    );
    for site in sites(&census, "get_status", "destroy") {
        assert!(
            matches!(&site.verdict, SyncVerdict::Unresolved { reasons }
                if reasons.iter().any(|why| why.contains("`run_unread`, which is not read"))),
            "{site:#?}"
        );
    }
    let wait = &sites(&census, "get_status", "wait")[0];
    assert!(
        matches!(&wait.verdict, SyncVerdict::Unresolved { reasons }
            if reasons.iter().any(|why| why.contains("destroyed already"))),
        "{wait:#?}"
    );
}

#[test]
fn a_second_signal_on_a_path_withholds_the_reinit() {
    let twice = HANDSHAKE.replace(
        "        set_status(thi, 2);\n        return;\n",
        "        set_status(thi, 2);\n",
    );
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[("src/instance.c", &twice)],
    );
    // The wait itself stays admitted; the re-initialisation after the unlock
    // and the unlocked read are not.
    assert!(sites(&census, "get_status", "wait")[0].verdict.admits());
    for kind in ["destroy", "read"] {
        for site in sites(&census, "get_status", kind) {
            assert!(!site.verdict.admits(), "{kind}: {site:#?}");
        }
    }
}

/// Card CONDVAR-CENSUS-PARENTHESISED-PLACES: a place in redundant parentheses
/// has its plain spelling's sites and verdicts. Before the card the read of
/// `(thi)->init_status` had no site, so its refusal was lost, and every
/// condvar operation with a grouped actual was unresolved.
#[test]
fn a_place_in_parentheses_has_the_plain_verdicts() {
    let twice = HANDSHAKE.replace(
        "        set_status(thi, 2);\n        return;\n",
        "        set_status(thi, 2);\n",
    );
    let verdicts = |code: &str, test: &str| {
        let census = program(
            &[test],
            r#"    { "nc2", test_nc2 },"#,
            &[("src/instance.c", code)],
        );
        let sites: Vec<_> = census
            .sites
            .iter()
            .map(|site| format!("{} {} {:?}", site.function, site.kind, site.verdict))
            .collect();
        let releases: Vec<_> = census
            .releases
            .iter()
            .map(|release| format!("{release:?}"))
            .collect();
        (sites, releases)
    };
    for code in [HANDSHAKE, twice.as_str()] {
        let plain = verdicts(code, NC2);
        assert!(plain.0.len() > 8, "{plain:#?}");
        for spelled in [
            code.replace("thi->", "(thi)->"),
            code.replace("thi->", "((thi))->"),
            code.replace("thi->init_status", "(thi->init_status)"),
            code.replace("&thi->init_condition", "(&(thi)->init_condition)"),
        ] {
            assert_ne!(spelled, code);
            assert_eq!(verdicts(&spelled, NC2), plain, "{spelled}");
        }
        for (from, to) in [("b.done", "(b.done)"), ("&b.cond", "&(b.cond)")] {
            assert_eq!(verdicts(code, &NC2.replace(from, to)), plain, "{to}");
        }
    }
    // A conditional group after a rewritten place keeps its range.
    let grouped = |place: &str| {
        verdicts(
            &HANDSHAKE.replace(
                "    thi->init_status = status;",
                &format!("    {place} = status;\n#ifdef EXTRA\n    {place} = 2;\n#endif"),
            ),
            NC2,
        )
    };
    assert_eq!(grouped("(thi)->init_status"), grouped("thi->init_status"));
}

#[test]
fn an_unreadable_body_leaves_its_sites_unresolved() {
    let goto = r#"
struct gate { pthread_mutex_t m; pthread_cond_t c; int ok; };
void jumpy(struct gate *g)
{
    pthread_mutex_lock(&g->m);
again:
    while (!g->ok) {
        pthread_cond_wait(&g->c, &g->m);
    }
    goto again;
}
"#;
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[("src/goto.c", goto)],
    );
    for site in sites(&census, "jumpy", "wait") {
        assert!(
            matches!(site.verdict, SyncVerdict::Unresolved { .. }),
            "{site:#?}"
        );
    }
}

#[test]
fn the_production_module_declares_six_obligations() {
    let declared = thread_sync_obligations(&BTreeMap::from([(
        "libc/pthread_sync.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the production module loads");
    assert_eq!(declared.len(), 6);
    assert_eq!(
        declared["pthread_cond_wait"].operation,
        ThreadSyncOperation::CondWait
    );
    assert_eq!(declared["pthread_cond_wait"].mutex, Some(1));
    assert_eq!(
        declared["pthread_cond_timedwait"].operation,
        ThreadSyncOperation::CondTimedWait
    );
    assert_eq!(
        declared["pthread_join"].operation,
        ThreadSyncOperation::Join
    );
    assert!(!declared.contains_key("pthread_create"));
    assert!(!declared.contains_key("pthread_cond_broadcast"));
}

#[test]
fn a_malformed_or_duplicate_obligation_rejects_the_module() {
    for clause in [
        "requires resource_thread_sync(cond, cond_wait);",
        "requires resource_thread_sync(cond, mutex, cond_signal);",
        "requires resource_thread_sync(cond, cond_broadcast);",
        "requires resource_thread_sync(cond, cond, cond_wait);",
        "requires resource_thread_sync(n, join);",
        "requires resource_thread_sync(cond, cond_init); requires resource_thread_sync(cond, cond_init);",
        "requires resource_thread_sync(nobody, cond_signal);",
        "requires resource_thread_sync(n, cond_signal);",
    ] {
        let module = format!(
            "module contract;\nextern fn g(cond: ptr<mut, u8>, mutex: ptr<mut, u8>, n: i32) -> i32\n\
             contract {{\n    requires resource_contract_v1;\n    {clause}\n    ensures normal \
             resource_borrowed(cond);\n    ensures normal resource_borrowed(mutex);\n    ensures \
             normal resource_borrowed(n);\n    ensures normal resource_return_none();\n}};\n"
        );
        let sources = BTreeMap::from([("m.qv".to_owned(), module)]);
        assert!(thread_sync_obligations(&sources).is_err(), "{clause}");
        assert!(
            load_resource_contract_sources(&sources).is_err(),
            "{clause}"
        );
    }
}

#[test]
fn every_resource_route_refuses_a_declared_call() {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "libc/pthread_sync.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("resource-v1 loads the module");
    assert!(contracts.contract("pthread_cond_signal").is_some());
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "typedef union { char s[48]; } pthread_cond_t; \
        int pthread_cond_signal(pthread_cond_t *cond); \
        void f(pthread_cond_t *c) { pthread_cond_signal(c); }";
    let result = qcore_c_gateway::legacy_c::analyze_unrestricted_c11(
        &qcore_c_gateway::legacy_c::C11TranslationUnit {
            source,
            ..Default::default()
        },
        "f",
        &contracts,
    )
    .expect("clang accepts the fixture");
    let rendered = format!("{result:?}");
    assert!(
        rendered.contains(
            "call to `pthread_cond_signal` outside its declared thread-synchronization obligation"
        ),
        "{rendered}"
    );
    assert!(!matches!(
        result,
        qcore_c_gateway::legacy_c::UnrestrictedLegacyResult::Safe(_)
    ));
}

/// Card RUST-SIDE-CONTRACT-MIGRATION & RSCM-NO-RETURN-OUTSIDE-CUSTODY: the
/// census tables with the thread-sync roles read from `libc/pthread_sync.qv`
/// and `resource_no_return()` exits read from `libc/stdlib.qv`.
fn sync() -> qcore_c_gateway::condvar_census::SyncTables {
    let stdlib = load_resource_contract_sources(&BTreeMap::from([(
        "libc/stdlib.qv".to_owned(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
        ))
        .to_owned(),
    )]))
    .expect("libc/stdlib.qv loads");
    fluent_bit_sync_with_contracts(
        "libc/pthread_sync.qv",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
        )),
        Some(&stdlib),
    )
    .expect("the six thread-sync roles are declared")
}

/// Card RUST-SIDE-CONTRACT-MIGRATION: a module declaring only some of the
/// roles binds none, and one that does not load binds none: the census gets
/// no tables (fail-closed).
#[test]
fn a_module_without_every_role_gives_no_tables() {
    let join_only = CONTRACTS
        .split("extern fn ")
        .filter(|part| part.starts_with("pthread_join"))
        .map(|part| format!("module contract;\nextern fn {part}"))
        .next()
        .expect("the module declares pthread_join");
    let refusal = fluent_bit_sync("join-only.qv", &join_only).unwrap_err();
    assert!(
        refusal.starts_with("thread-sync-role-undeclared"),
        "{refusal}"
    );
    assert!(fluent_bit_sync("broken.qv", "module contract; extern fn").is_err());
}

/// Card STD-MODULES-C11-THRD-JOIN: when both `libc/pthread_sync.qv` and
/// `libc/threads.qv` are loaded, the census binds both `pthread_join` and C11
/// `thrd_join` as join spellings, recognizes a checked `thrd_join` before a
/// release, and keeps an unjoined release non-Safe.
#[test]
fn c11_thrd_join_binds_in_the_thread_join_census() {
    let declared = thread_sync_obligations(&BTreeMap::from([
        ("libc/pthread_sync.qv".to_owned(), CONTRACTS.to_owned()),
        (
            "libc/threads.qv".to_owned(),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../providers/quirin-provider-libc/contracts/libc/threads.qv"
            ))
            .to_owned(),
        ),
    ]))
    .expect("pthread_sync.qv and threads.qv load together");
    let roles = qcore_c_gateway::condvar_census::ThreadSyncRoles::from_declared(&declared)
        .expect("both POSIX and C11 joins bind");
    assert_eq!(
        roles.joins,
        vec!["pthread_join".to_owned(), "thrd_join".to_owned()]
    );
    let tables = qcore_c_gateway::condvar_census::SyncTables::new(
        roles,
        &qcore_c_gateway::condvar_census::FLUENT_BIT_PROGRAM_SYNC,
    );

    let joined_source = r#"
struct ctx { thrd_t tid; };
void *worker(void *arg) { return arg; }
void test_c11_joined(void) {
    struct ctx *c = flb_calloc(1, sizeof(*c));
    int rc;
    int res = 0;
    pthread_create(&c->tid, NULL, worker, c);
    rc = thrd_join(c->tid, &res);
    if (rc == 0) {
        flb_destroy(c);
    }
}
TEST_LIST = {
    { "c11_joined", test_c11_joined },
    { 0 }
};
"#;
    let joined_files = [CensusFile {
        path: "tests/c11_joined.c".to_owned(),
        text: joined_source.to_owned(),
    }];
    let joined = census(&joined_files, &FLUENT_BIT_HOPS, &tables);
    assert!(
        joined
            .reading
            .thread_sites
            .iter()
            .any(|site| site.call == "join" && site.function == "test_c11_joined"),
        "thrd_join must be recorded as a join site: {:#?}",
        joined.reading.thread_sites
    );
    assert_eq!(joined.releases.len(), 1, "{:#?}", joined.releases);
    assert_eq!(
        joined.releases[0].verdict,
        SyncVerdict::Discharged,
        "release after checked thrd_join must be Discharged: {:#?}",
        joined.releases[0]
    );

    let unjoined_source = r#"
struct ctx { thrd_t tid; };
void *worker(void *arg) { return arg; }
void test_c11_unjoined(void) {
    struct ctx *c = flb_calloc(1, sizeof(*c));
    int rc;
    int res = 0;
    pthread_create(&c->tid, NULL, worker, c);
    rc = thrd_join(c->tid, &res);
    if (rc != 0) {
        flb_destroy(c);
    }
}
TEST_LIST = {
    { "c11_unjoined", test_c11_unjoined },
    { 0 }
};
"#;
    let unjoined_files = [CensusFile {
        path: "tests/c11_unjoined.c".to_owned(),
        text: unjoined_source.to_owned(),
    }];
    let unjoined = census(&unjoined_files, &FLUENT_BIT_HOPS, &tables);
    assert_eq!(unjoined.releases.len(), 1, "{:#?}", unjoined.releases);
    assert_ne!(
        unjoined.releases[0].verdict,
        SyncVerdict::Discharged,
        "release on failed thrd_join branch must not be Discharged: {:#?}",
        unjoined.releases[0]
    );
}

/// Card RSCM-NO-RETURN-OUTSIDE-CUSTODY: custom `resource_no_return()`
/// declarations terminate failure paths in `condvar_census`, while
/// non-noreturn and `resource_non_local_exit()` declarations do not
/// (fail-closed).
#[test]
fn custom_resource_no_return_terminates_condvar_path_and_non_noreturn_does_not() {
    let pthread_sync = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
    ));
    let custom_contracts = load_resource_contract_sources(&BTreeMap::from([(
        "custom.qv".to_owned(),
        "module contract;\n\
         extern fn custom_fatal() -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_return_none();\n\
             ensures normal resource_no_return();\n\
         };\n\
         extern fn custom_log() -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_return_none();\n\
         };\n\
         extern fn custom_non_local() -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_return_none();\n\
             ensures normal resource_non_local_exit();\n\
         };\n"
            .to_owned(),
    )]))
    .expect("custom contracts load");

    let run_with_callee = |callee: &str, with_contracts: bool| -> SyncVerdict {
        let tables = fluent_bit_sync_with_contracts(
            "libc/pthread_sync.qv",
            pthread_sync,
            with_contracts.then_some(&custom_contracts),
        )
        .expect("thread-sync roles bind");
        let text = format!(
            r#"
struct box {{
    pthread_mutex_t lock;
    pthread_cond_t cond;
    int done;
}};

static void worker(void *data)
{{
    struct box *b = data;
    pthread_mutex_lock(&b->lock);
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->lock);
}}

void test_case(void)
{{
    int ret;
    pthread_t tid;
    struct box b;
    pthread_cond_init(&b.cond, NULL);
    mk_utils_worker_spawn(worker, &b, &tid);
    ret = pthread_join(tid, NULL);
    if (ret != 0) {{
        {callee}();
    }}
    unlink("fixture.log");
    pthread_cond_destroy(&b.cond);
}}

TEST_LIST = {{
    {{ "case", test_case }},
    {{ NULL, NULL }}
}};
"#
        );
        let result = census(
            &[CensusFile {
                path: "tests/runtime/in_tail.c".into(),
                text,
            }],
            &FLUENT_BIT_HOPS,
            &tables,
        );
        result
            .releases
            .iter()
            .find(|r| r.reading.what == "`unlink`")
            .expect("unlink release")
            .verdict
            .clone()
    };

    // Positive: custom `resource_no_return()` terminates the failed-join arm.
    assert_eq!(
        run_with_callee("custom_fatal", true),
        SyncVerdict::Discharged
    );
    // Negative (fail-closed): without contracts, `custom_fatal` does not terminate.
    assert_ne!(
        run_with_callee("custom_fatal", false),
        SyncVerdict::Discharged
    );
    // Negative (fail-closed): declared without `resource_no_return()`.
    assert_ne!(run_with_callee("custom_log", true), SyncVerdict::Discharged);
    // Negative (fail-closed): `resource_non_local_exit()` is not a process exit.
    assert_ne!(
        run_with_callee("custom_non_local", true),
        SyncVerdict::Discharged
    );
    // Negative (fail-closed): `exit` is no longer hardcoded when `libc/stdlib.qv`
    // is absent from contracts.
    assert_ne!(run_with_callee("exit", false), SyncVerdict::Discharged);
}

/// Card LIBC-PTHREAD-TRYLOCK-CUSTODY (C04.10, constraint 27, rule 10q as
/// amended): the custody-only `pthread_mutex_trylock` declaration in
/// `libc/pthread_mutex.qv` carries no `resource_thread_sync` obligation and
/// makes no lock-state claim; the condvar census continues to refuse
/// `pthread_mutex_trylock` as `TryOrTimedLock` and does not treat it as
/// acquiring the mutex for a subsequent `pthread_cond_signal`.
#[test]
fn pthread_mutex_trylock_custody_declaration_keeps_census_try_or_timed_lock_refusal() {
    const PTHREAD_MUTEX: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../providers/quirin-provider-libc/contracts/libc/pthread_mutex.qv"
    ));
    let sources = BTreeMap::from([
        ("libc/pthread_mutex.qv".to_owned(), PTHREAD_MUTEX.to_owned()),
        ("libc/pthread_sync.qv".to_owned(), CONTRACTS.to_owned()),
    ]);
    let contracts = load_resource_contract_sources(&sources).expect("both libc modules load");
    assert!(
        contracts.contract("pthread_mutex_trylock").is_some(),
        "custody-only declaration is present"
    );
    let obligations = thread_sync_obligations(&sources).expect("obligations load");
    assert!(
        !obligations.contains_key("pthread_mutex_trylock"),
        "custody-only declaration carries no resource_thread_sync obligation"
    );

    let extra = r#"
struct box { pthread_mutex_t mutex; pthread_cond_t cond; int done; };

void signal_after_trylock(struct box *b)
{
    if (pthread_mutex_trylock(&b->mutex) == 0) {
        b->done = 1;
        pthread_cond_signal(&b->cond);
        pthread_mutex_unlock(&b->mutex);
    }
}
"#;
    let census = program(
        &[NC2],
        r#"    { "nc2", test_nc2 },"#,
        &[("src/trylock_signal.c", extra)],
    );
    let refused_trylock = census
        .sites
        .iter()
        .filter(|s| s.function == "signal_after_trylock" && s.kind == "refused")
        .map(|s| s.verdict.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        refused_trylock,
        vec![SyncVerdict::Refused(KeptRefusal::TryOrTimedLock)],
        "trylock must remain refused as TryOrTimedLock in the census"
    );
    assert_eq!(
        sites(&census, "signal_after_trylock", "signal")[0].verdict,
        SyncVerdict::Refused(KeptRefusal::SignalWithoutMutex),
        "trylock must not be treated as holding the mutex for cond_signal"
    );
}

/// Card W47-LIFECYCLE-CENSUS-RELEASES-AFTER-DESTROY: releases reached after a
/// first context's `stop` + `flb_destroy` and a second `create` + `start` are
/// recorded in the lifecycle census's release denominator (matching the plain
/// census denominator) and soundly evaluated:
/// - second context properly stopped and destroyed -> `Discharged`;
/// - second context still running (not stopped/destroyed) -> `NotDischarged`;
/// - first context violated a lifecycle precondition before the second `create`
///   -> refusal preserved (never erased by the second `create`);
/// - step-budget cut after the first destroy -> releases still recorded in the
///   denominator as `Unresolved` (fail-closed).
#[test]
fn lifecycle_census_records_and_decides_releases_after_destroy_and_recreate() {
    use qcore_c_gateway::condvar_census::{PathBudgets, RunKind};
    use qcore_contract::contract_loader::lifecycle_obligations;
    use quirin_source_analysis::condvar_join_census::{census_budgeted, census_with_lifecycle};

    let lifecycle_module = r#"
module contract;

extern fn start(ctx: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_lifecycle(ctx, start);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(arg);
    ensures normal resource_return_none();
};

extern fn stop(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_lifecycle(ctx, stop);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_return_none();
};

extern fn flb_destroy(ctx: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_lifecycle(ctx, destroy);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_return_none();
};
"#;
    let declared = lifecycle_obligations(&BTreeMap::from([(
        "m.qv".to_owned(),
        lifecycle_module.to_owned(),
    )]))
    .expect("fixture lifecycle module loads");
    let roles = quirin_source_analysis::lifecycle_census::roles(&declared, &["create"]);

    let stdlib = load_resource_contract_sources(&BTreeMap::from([(
        "libc/stdlib.qv".to_owned(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
        ))
        .to_owned(),
    )]))
    .expect("libc/stdlib.qv loads");
    let tables = fluent_bit_sync_with_contracts("libc/pthread_sync.qv", CONTRACTS, Some(&stdlib))
        .expect("thread-sync roles bind");

    // Fixture uses only fixed-width/pointer types (LLP64-safe on Windows).
    let engine_lib = r#"
struct engine { pthread_t worker; void *data; int status; };
typedef struct engine engine_t;

static void engine_worker(void *data)
{
    publish(data);
}

engine_t *create(void)
{
    engine_t *e;
    e = flb_calloc(1, sizeof(engine_t));
    if (!e) {
        return NULL;
    }
    e->status = 0;
    return e;
}

int start(engine_t *e, void *arg)
{
    pthread_t tid;
    int ret;

    ret = mk_utils_worker_spawn(engine_worker, arg, &tid);
    if (ret == -1) {
        return -1;
    }
    e->worker = tid;
    e->status = 1;
    return 0;
}

int stop(engine_t *e)
{
    int ret;
    pthread_t tid;

    tid = e->worker;
    ret = pthread_join(tid, NULL);
    return ret;
}
"#;

    let build_files = |test_body: &str| -> Vec<CensusFile> {
        vec![
            CensusFile {
                path: "src/flb_lib.c".into(),
                text: engine_lib.into(),
            },
            CensusFile {
                path: "tests/runtime/in_tail.c".into(),
                text: format!(
                    "{COMMON}\n{test_body}\nTEST_LIST = {{\n    {{ \"recreate\", test_recreate }},\n    {{ NULL, NULL }}\n}};\n"
                ),
            },
            CensusFile {
                path: "src/called.c".into(),
                text: CALLED.into(),
            },
        ]
    };

    // Case 1: first create -> start -> checked stop -> destroy ->
    //         second create -> start -> checked stop -> destroy -> unlink.
    let second_destroyed = r#"
void test_recreate(void)
{
    int ret;
    engine_t *e;
    struct box b;

    e = create();
    if (!e) {
        exit(1);
    }
    ret = start(e, &b);
    if (ret != 0) {
        exit(1);
    }
    ret = stop(e);
    if (ret != 0) {
        exit(1);
    }
    flb_destroy(e);

    e = create();
    if (!e) {
        exit(1);
    }
    ret = start(e, &b);
    if (ret != 0) {
        exit(1);
    }
    ret = stop(e);
    if (ret != 0) {
        exit(1);
    }
    flb_destroy(e);
    unlink("after_second_destroy.log");
}
"#;
    let files_ok = build_files(second_destroyed);
    let plain_ok = census(&files_ok, &FLUENT_BIT_HOPS, &tables);
    let life_ok =
        census_with_lifecycle(&files_ok, &FLUENT_BIT_HOPS, &tables, &declared, &["create"]);
    assert_eq!(
        life_ok.releases.len(),
        plain_ok.releases.len(),
        "lifecycle release denominator must match plain census"
    );
    let unlink_ok = life_ok
        .releases
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("unlink release after second destroy must be recorded");
    assert_eq!(
        unlink_ok.verdict,
        SyncVerdict::Discharged,
        "release after first destroy + second create + second checked stop/destroy must be Discharged: {unlink_ok:#?}"
    );
    assert!(
        unlink_ok.lifecycle_violations.is_empty(),
        "conforming recreate must have no lifecycle violations: {:#?}",
        unlink_ok.lifecycle_violations
    );
    assert_eq!(
        unlink_ok
            .lifecycle_split
            .as_ref()
            .and_then(|s| s.conforming_verdict.as_ref()),
        Some(&SyncVerdict::Discharged),
        "conforming split verdict must be Discharged"
    );

    // Case 2: first create -> start -> checked stop -> destroy ->
    //         second create -> start (NO second stop/destroy) -> unlink.
    let second_still_running = r#"
void test_recreate(void)
{
    int ret;
    engine_t *e;
    struct box b;

    e = create();
    if (!e) {
        exit(1);
    }
    ret = start(e, &b);
    if (ret != 0) {
        exit(1);
    }
    ret = stop(e);
    if (ret != 0) {
        exit(1);
    }
    flb_destroy(e);

    e = create();
    if (!e) {
        exit(1);
    }
    ret = start(e, &b);
    if (ret != 0) {
        exit(1);
    }
    unlink("while_second_running.log");
}
"#;
    let files_running = build_files(second_still_running);
    let plain_running = census(&files_running, &FLUENT_BIT_HOPS, &tables);
    let life_running = census_with_lifecycle(
        &files_running,
        &FLUENT_BIT_HOPS,
        &tables,
        &declared,
        &["create"],
    );
    assert_eq!(
        life_running.releases.len(),
        plain_running.releases.len(),
        "lifecycle release denominator must match plain census when second context is running"
    );
    let unlink_running = life_running
        .releases
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("unlink release while second context is running must be recorded");
    assert!(
        matches!(unlink_running.verdict, SyncVerdict::NotDischarged { .. }),
        "release while second context is still running must be NotDischarged (fail-closed): {unlink_running:#?}"
    );
    assert_ne!(
        unlink_running
            .lifecycle_split
            .as_ref()
            .and_then(|s| s.conforming_verdict.as_ref()),
        Some(&SyncVerdict::Discharged),
        "conforming split must not discharge while second context is running"
    );

    // Case 3: first context violates L4 (stop after failed start), then
    //         second create -> start -> checked stop -> destroy -> unlink.
    //         The second `create` must NOT erase the first context's refusal.
    let first_violated = r#"
void test_recreate(void)
{
    int ret;
    engine_t *e;
    struct box b;

    e = create();
    if (!e) {
        exit(1);
    }
    ret = start(e, &b);
    if (ret != 0) {
        stop(e);
        flb_destroy(e);
        e = create();
        if (!e) {
            exit(1);
        }
        ret = start(e, &b);
        if (ret != 0) {
            exit(1);
        }
        ret = stop(e);
        if (ret != 0) {
            exit(1);
        }
        flb_destroy(e);
        unlink("after_violated_first.log");
        return;
    }
    ret = stop(e);
    if (ret != 0) {
        exit(1);
    }
    flb_destroy(e);
}
"#;
    let files_violated = build_files(first_violated);
    let life_violated = census_with_lifecycle(
        &files_violated,
        &FLUENT_BIT_HOPS,
        &tables,
        &declared,
        &["create"],
    );
    let unlink_violated = life_violated
        .releases
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("unlink release after violated first context must be recorded");
    assert!(
        !unlink_violated.lifecycle_violations.is_empty(),
        "second create must not erase the first context's L4 lifecycle violation: {unlink_violated:#?}"
    );
    assert!(
        matches!(
            unlink_violated.verdict,
            SyncVerdict::NotDischarged { ref reason }
                if reason.contains("L4 no-stop-after-failed-start")
        ),
        "release after violated first context must remain NotDischarged with L4 reason: {unlink_violated:#?}"
    );
    assert_eq!(
        unlink_violated
            .lifecycle_split
            .as_ref()
            .map(|s| (s.conforming_paths, s.refused_paths)),
        Some((0, 1)),
        "violated path must be counted as refused, not conforming"
    );

    // Case 4: step-budget cut after the first destroy still records all
    //         reachable releases in the lifecycle denominator as Unresolved.
    let cut_budgets = PathBudgets {
        root_steps: 20,
        ..PathBudgets::default()
    };
    let life_cut = census_budgeted(
        &files_ok,
        &FLUENT_BIT_HOPS,
        &tables,
        Some(&roles),
        cut_budgets,
    );
    assert!(
        life_cut
            .reading
            .cuts
            .iter()
            .any(|c| c.kind == RunKind::Root && c.steps_exhausted),
        "small root_steps budget must cut the root"
    );
    assert_eq!(
        life_cut.releases.len(),
        plain_ok.releases.len(),
        "cut lifecycle root must still record every release in its denominator"
    );
    let unlink_cut = life_cut
        .releases
        .iter()
        .find(|r| r.reading.what == "`unlink`")
        .expect("unlink release must still be recorded when step budget cuts the root");
    assert!(
        matches!(unlink_cut.verdict, SyncVerdict::Unresolved { .. }),
        "cut root's release must be Unresolved (fail-closed): {unlink_cut:#?}"
    );
}
