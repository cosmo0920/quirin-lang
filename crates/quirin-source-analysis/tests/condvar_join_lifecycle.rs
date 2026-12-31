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

//! W47-FLB-LIB-LIFECYCLE and W47-FLB-LIB-STRICT-PAIRING — the strictly
//! paired start/stop lifecycle over fixtures built from `flb_create`,
//! `do_start`, `flb_stop` and `mk_utils_worker_spawn` in miniature (the
//! stop-path card's library), declared through `requires
//! resource_lifecycle(ctx, start|stop|destroy)`. Negative controls first:
//!
//! * a stop after a failed start is a caller violation (L4) and the release
//!   it reaches never discharges;
//! * a double stop is a caller violation (L3);
//! * start, stop, destroy conforms, L2 is in force and the release is the
//!   census's without the lifecycle;
//! * a failed start then destroy conforms;
//! * a double start is refused (the path reader alone leaves it unresolved:
//!   card FQ-69 marks the second spawn of a live entry);
//! * a stop regardless of the start's result (the fixed test's shape) is
//!   refused on the failed-start path and decided apart on the conforming
//!   paths.

use std::collections::BTreeMap;

use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::{
    LifecycleOperation, lifecycle_obligations, load_resource_contract_sources,
};
use qcore_core::condvar_join::SyncVerdict;
use qcore_core::paired_lifecycle::{BodyJoin, Clause, ClauseStatus};
use quirin_source_analysis::condvar_join_census::{
    Census, ReleaseVerdict, census, census_with_lifecycle, fluent_bit_sync_with_contracts,
};
use quirin_source_analysis::lifecycle_census::{CallCheck, LifecycleCensus};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

const WRAPPER: &str = r#"
struct mk_worker_start { void (*callback)(void *); void *argument; };

static void *mk_utils_worker_entry(void *data)
{
    struct mk_worker_start *info;

    info = data;
    run_start(info);
    return NULL;
}

int mk_utils_worker_spawn(void (*func) (void *), void *arg, pthread_t *tid)
{
    int ret;
    struct mk_worker_start *info;
    pthread_attr_t thread_attr;

    info = malloc(sizeof(*info));
    if (info == NULL) {
        return -1;
    }
    ret = pthread_attr_init(&thread_attr);
    if (ret != 0) {
        free(info);
        return -1;
    }
    ret = pthread_attr_setdetachstate(&thread_attr, PTHREAD_CREATE_JOINABLE);
    if (ret == 0) {
        ret = pthread_create(tid, &thread_attr, mk_utils_worker_entry, info);
    }
    pthread_attr_destroy(&thread_attr);
    if (ret != 0) {
        free(info);
        return -1;
    }
    return 0;
}
"#;

/// `flb_create`/`do_start`/`flb_stop` in miniature; `start_failing` fails after its
/// spawn when `bad` (joining the thread, as `do_start` does), and
/// `stop_once` returns at once unless the engine is started.
const LIBRARY: &str = r#"
struct engine_config { pthread_t worker; int cf_main; };
struct engine { int status; struct engine_config *config; };
typedef struct engine engine_t;

static void engine_worker(void *data)
{
    publish(data);
}

engine_t *create(void)
{
    engine_t *e;
    struct engine_config *config;

    e = flb_calloc(1, sizeof(engine_t));
    if (!e) {
        return NULL;
    }
    config = flb_calloc(1, sizeof(struct engine_config));
    if (!config) {
        flb_free(e);
        return NULL;
    }
    e->config = config;
    e->status = 0;
    return e;
}

int start(engine_t *e, void *arg, int bad)
{
    pthread_t tid;
    int ret;

    ret = mk_utils_worker_spawn(engine_worker, arg, &tid);
    if (ret == -1) {
        return -1;
    }
    e->config->worker = tid;
    e->status = 1;
    return 0;
}

int start_failing(engine_t *e, void *arg, int bad)
{
    pthread_t tid;
    int ret;

    ret = mk_utils_worker_spawn(engine_worker, arg, &tid);
    if (ret == -1) {
        return -1;
    }
    e->config->worker = tid;
    if (bad) {
        pthread_join(tid, NULL);
        e->status = -1;
        return -1;
    }
    e->status = 1;
    return 0;
}

int stop(engine_t *e)
{
    int ret;
    pthread_t tid;

    tid = e->config->worker;
    if (e->status == 0) {
        pthread_join(tid, NULL);
        return 0;
    }
    if (!e->config) {
        return 0;
    }
    ret = pthread_join(tid, NULL);
    if (ret != 0) {
        report();
    }
    return ret;
}

int stop_once(engine_t *e)
{
    int ret;
    pthread_t tid;

    if (e->status != 1) {
        return 0;
    }
    tid = e->config->worker;
    e->status = 0;
    ret = pthread_join(tid, NULL);
    return ret;
}
"#;

const COMMON: &str = r#"
struct box { int done; };

void publish(void *data)
{
    struct box *b = data;

    use(b);
}
"#;

/// The declared lifecycle of the miniature: `start` and `start_failing`,
/// `STOP` (the stop under test) and `flb_destroy`.
fn module(stop: &str) -> String {
    format!(
        "module contract;\n\
         extern fn start(e: ptr<mut, u8>, arg: ptr<mut, u8>, bad: i32) -> i32\n\
         contract {{\n    requires resource_contract_v1;\n    requires resource_lifecycle(e, start);\n    \
         ensures normal resource_borrowed(e);\n    ensures normal resource_borrowed(arg);\n    \
         ensures normal resource_borrowed(bad);\n    ensures normal resource_return_none();\n}};\n\
         extern fn start_failing(e: ptr<mut, u8>, arg: ptr<mut, u8>, bad: i32) -> i32\n\
         contract {{\n    requires resource_contract_v1;\n    requires resource_lifecycle(e, start);\n    \
         ensures normal resource_borrowed(e);\n    ensures normal resource_borrowed(arg);\n    \
         ensures normal resource_borrowed(bad);\n    ensures normal resource_return_none();\n}};\n\
         extern fn {stop}(e: ptr<mut, u8>) -> i32\n\
         contract {{\n    requires resource_contract_v1;\n    requires resource_lifecycle(e, stop);\n    \
         ensures normal resource_borrowed(e);\n    ensures normal resource_return_none();\n}};\n\
         extern fn flb_destroy(e: ptr<mut, u8>) -> unit\n\
         contract {{\n    requires resource_contract_v1;\n    requires resource_lifecycle(e, destroy);\n    \
         ensures normal resource_released(e, nullable);\n    ensures normal resource_return_none();\n}};\n"
    )
}

/// The other functions the programs call, read. Without a body or a role a
/// call may start a thread, and the releases after it stay open (card
/// CONDVAR-THREAD-GAPS).
const CALLED: &str = r#"
void use(void *data) { }
void report(void) { }
void flb_free(void *data) { }
"#;

fn files(test: &str) -> Vec<CensusFile> {
    vec![
        CensusFile {
            path: "lib/monkey/mk_core/mk_utils.c".into(),
            text: WRAPPER.into(),
        },
        CensusFile {
            path: "src/flb_lib.c".into(),
            text: LIBRARY.into(),
        },
        CensusFile {
            path: "tests/runtime/in_tail.c".into(),
            text: format!(
                "{COMMON}\n{test}\nTEST_LIST = {{\n    {{ \"t\", test_case }},\n    {{ NULL, NULL }}\n}};\n"
            ),
        },
        CensusFile {
            path: "src/called.c".into(),
            text: CALLED.into(),
        },
    ]
}

fn run(test: &str, stop: &str) -> Census {
    let declared = lifecycle_obligations(&BTreeMap::from([("m.qv".to_owned(), module(stop))]))
        .expect("the fixture module declares its obligations");
    census_with_lifecycle(
        &files(test),
        &FLUENT_BIT_HOPS,
        &sync(),
        &declared,
        &["create"],
    )
}

fn release<'a>(census: &'a Census, what: &str) -> &'a ReleaseVerdict {
    census
        .releases
        .iter()
        .find(|r| r.reading.root.ends_with("test_case") && r.reading.what == what)
        .unwrap_or_else(|| panic!("no {what} release: {:#?}", census.releases))
}

fn lifecycle(census: &Census) -> &LifecycleCensus {
    census
        .lifecycle
        .as_ref()
        .expect("lifecycle roles were given")
}

fn status(census: &Census, clause: Clause, function: Option<&str>) -> ClauseStatus {
    lifecycle(census)
        .status
        .get(&(clause, function.map(str::to_owned)))
        .cloned()
        .unwrap_or_else(|| panic!("no status for {clause:?}: {:#?}", lifecycle(census).status))
}

fn not_discharged_with(verdict: &SyncVerdict, words: &str) {
    match verdict {
        SyncVerdict::NotDischarged { reason } => assert!(reason.contains(words), "{reason}"),
        other => panic!("expected a refusal naming `{words}`, got {other:?}"),
    }
}

/// Create, the body, then check `stop`'s result and release the fixture.
fn shape(body: &str) -> String {
    format!(
        r#"
void test_case(void)
{{
    int ret;
    engine_t *e;
    struct box b = {{0}};

    e = create();
    if (!e) {{
        return;
    }}
{body}
    unlink("fixture.log");
}}
"#
    )
}

/// Start, then stop only after a successful start and check its result.
const GUARDED: &str = "    ret = start(e, &b, 0);\n    if (ret == 0) {\n        ret = stop(e);\n        \
                       if (ret != 0) {\n            exit(1);\n        }\n    }";

fn refused_with(verdict: &SyncVerdict, words: &str) {
    not_discharged_with(verdict, "strictly paired lifecycle is not kept");
    not_discharged_with(verdict, words);
}

fn call<'a>(census: &'a Census, callee: &str) -> Vec<&'a CallCheck> {
    lifecycle(census)
        .calls
        .iter()
        .filter(|c| c.reading.root.ends_with("test_case") && c.reading.callee == callee)
        .collect()
}

#[test]
fn nc_a_stop_after_a_failed_start_is_a_violation() {
    let census = run(
        &shape(
            "    ret = start_failing(e, &b, 1);\n    ret = stop(e);\n    if (ret != 0) {\n        exit(1);\n    }",
        ),
        "stop",
    );
    let stops = call(&census, "stop");
    assert!(
        stops
            .iter()
            .any(|c| c.violations.iter().any(|v| v.contains("L4"))),
        "{stops:#?}"
    );
    let unlink = release(&census, "`unlink`");
    refused_with(&unlink.verdict, "stop after a failed start");
    let split = unlink.lifecycle_split.as_ref().expect("roles were given");
    assert!(split.refused_paths > 0, "{split:#?}");
    // What the stop's body does there is outside the contract: an
    // observation, not a clause.
    let observed = lifecycle(&census)
        .observations
        .iter()
        .find(|o| o.forbidden_by == Clause::NoStopAfterFailedStart)
        .expect("the body is observed from the forbidden state");
    assert!(observed.every_path_joins(), "{observed:#?}");
}

#[test]
fn nc_a_double_stop_is_a_violation() {
    let body = "    ret = start(e, &b, 0);\n    if (ret == 0) {\n        ret = stop(e);\n        \
                ret = stop(e);\n        if (ret != 0) {\n            exit(1);\n        }\n    }";
    let census = run(&shape(body), "stop");
    let second = call(&census, "stop")
        .into_iter()
        .find(|c| c.violations.iter().any(|v| v.contains("a second stop")))
        .unwrap_or_else(|| panic!("{:#?}", lifecycle(&census).calls));
    assert!(second.states.contains("stopped"), "{second:#?}");
    refused_with(&release(&census, "`unlink`").verdict, "L3");
}

#[test]
fn nc_start_stop_destroy_conforms() {
    let body = format!("{GUARDED}\n    flb_destroy(e);");
    let plain = census(&files(&shape(&body)), &FLUENT_BIT_HOPS, &sync());
    let census = run(&shape(&body), "stop");
    for callee in ["start", "stop", "flb_destroy"] {
        for check in call(&census, callee) {
            assert!(check.violations.is_empty(), "{check:#?}");
            assert!(check.not_established.is_empty(), "{check:#?}");
        }
    }
    assert_eq!(
        status(&census, Clause::StopEndsStarted, Some("stop")),
        ClauseStatus::InForce,
        "{:#?}",
        lifecycle(&census).clauses
    );
    // The lifecycle adds nothing: the release is the census's without it,
    // and the conforming paths alone decide the same.
    let before = release(&plain, "`unlink`");
    let after = release(&census, "`unlink`");
    assert_eq!(before.verdict, after.verdict);
    assert!(after.lifecycle_violations.is_empty());
    let split = after.lifecycle_split.as_ref().expect("roles were given");
    assert_eq!(split.refused_paths, 0);
    assert!(split.conforming_paths > 0);
    assert_eq!(split.conforming_verdict.as_ref(), Some(&after.verdict));
}

#[test]
fn nc_a_failed_start_then_destroy_conforms() {
    // Only the destroy after a start that returned nonzero.
    let census = run(
        &shape(
            "    ret = start_failing(e, &b, 1);\n    if (ret != 0) {\n        flb_destroy(e);\n    }",
        ),
        "stop",
    );
    let destroys = call(&census, "flb_destroy");
    assert!(!destroys.is_empty());
    for check in &destroys {
        assert!(check.violations.is_empty(), "{check:#?}");
        assert!(
            check
                .governed
                .iter()
                .any(|(clause, _)| *clause == Clause::DestroyRequiresNotRunning),
            "{check:#?}"
        );
    }
    assert!(
        release(&census, "`flb_destroy`")
            .lifecycle_violations
            .is_empty()
    );
}

#[test]
fn nc_a_double_start_is_refused() {
    let body = "    ret = start(e, &b, 0);\n    ret = start(e, &b, 0);\n    ret = stop(e);\n    \
                if (ret != 0) {\n        exit(1);\n    }";
    // Without the lifecycle the reader keys the engine thread by its entry, so
    // the second start's thread would collapse into the first and one checked
    // join would look like it ends both. Card FQ-69
    // (W47-CONDVAR-JOIN-RESPAWN-COLLAPSE): the second spawn of the live entry
    // leaves the path unresolved, so the release no longer discharges.
    let plain = census(&files(&shape(body)), &FLUENT_BIT_HOPS, &sync());
    match &release(&plain, "`unlink`").verdict {
        SyncVerdict::Unresolved { reasons } => assert!(
            reasons.iter().any(|r| r.contains("is spawned again")),
            "{reasons:?}"
        ),
        other => panic!("expected the respawn to leave the release unresolved, got {other:?}"),
    }
    // Under the declared lifecycle the second start violates L1.
    let census = run(&shape(body), "stop");
    let unlink = release(&census, "`unlink`");
    refused_with(&unlink.verdict, "L1");
    assert!(
        unlink
            .lifecycle_violations
            .iter()
            .any(|v| v.contains("without a stop")),
        "{unlink:#?}"
    );
    let second = call(&census, "start")
        .into_iter()
        .find(|c| !c.violations.is_empty())
        .expect("the second start is a violating call");
    assert!(second.states.contains("started-ok"), "{second:#?}");
}

#[test]
fn a_stop_regardless_of_the_start_is_refused_there_and_decided_apart_elsewhere() {
    // The fixed test's shape: the stop runs whatever the start returned.
    let unguarded = "    ret = start(e, &b, 0);\n    ret = stop(e);\n    if (ret != 0) {\n        exit(1);\n    }";
    let census = run(&shape(unguarded), "stop");
    let unlink = release(&census, "`unlink`");
    refused_with(&unlink.verdict, "stop after a failed start");
    let split = unlink.lifecycle_split.as_ref().expect("roles were given");
    assert!(split.refused_paths > 0, "{split:#?}");
    assert!(split.conforming_paths > 0, "{split:#?}");
    // On its conforming paths the release decides as a shape that reaches it
    // only after a successful start does.
    let started = "    ret = start(e, &b, 0);\n    if (ret != 0) {\n        exit(1);\n    }\n    \
                   ret = stop(e);\n    if (ret != 0) {\n        exit(1);\n    }";
    let only_started = run(&shape(started), "stop");
    let kept = release(&only_started, "`unlink`");
    assert!(kept.lifecycle_violations.is_empty(), "{kept:#?}");
    assert_eq!(split.conforming_verdict.as_ref(), Some(&kept.verdict));
}

#[test]
fn nc_a_stop_of_a_never_started_context_is_a_violation() {
    let census = run(
        &shape("    ret = stop(e);\n    if (ret != 0) {\n        exit(1);\n    }"),
        "stop",
    );
    let stop = call(&census, "stop");
    assert!(
        stop.iter()
            .any(|c| c.violations.iter().any(|v| v.contains("L5"))),
        "{stop:#?}"
    );
    // The body joins the identifier no start produced: outside the contract.
    let observed = lifecycle(&census)
        .observations
        .iter()
        .find(|o| o.forbidden_by == Clause::NoStopOfUnstarted)
        .expect("observed");
    assert!(
        observed
            .paths
            .iter()
            .all(|p| p.joins.iter().any(|(j, _)| *j == BodyJoin::NotStarted)),
        "{observed:#?}"
    );
}

#[test]
fn nc_a_destroy_before_stop_is_refused() {
    let test = r#"
void test_case(void)
{
    int ret;
    engine_t *e;
    struct box b = {0};

    e = create();
    if (!e) {
        return;
    }
    ret = start(e, &b, 0);
    if (ret == 0) {
        flb_destroy(e);
    }
}
"#;
    let census = run(test, "stop");
    let destroy = release(&census, "`flb_destroy`");
    refused_with(&destroy.verdict, "before its stop");
}

#[test]
fn a_restart_after_a_stop_is_refused() {
    let body = format!("{GUARDED}\n    ret = start(e, &b, 0);");
    let census = run(&shape(&body), "stop");
    assert!(
        call(&census, "start")
            .iter()
            .any(|c| c.violations.iter().any(|v| v.contains("restart"))),
        "{:#?}",
        lifecycle(&census).calls
    );
}

#[test]
fn the_failed_start_clause_is_checked_against_the_start() {
    // `start_failing` joins the thread it spawned before its failure return,
    // but the reader cannot tell the spawn wrapper's own failure from a
    // spawn, so one nonzero return leaves the entry unjoined: held, not in
    // force, never assumed.
    let census = run(&shape(GUARDED), "stop");
    let held = status(
        &census,
        Clause::FailedStartLeavesNoThread,
        Some("start_failing"),
    );
    assert!(matches!(held, ClauseStatus::Held { .. }), "{held:?}");
    let check = lifecycle(&census)
        .clauses
        .iter()
        .find(|c| {
            c.clause == Clause::FailedStartLeavesNoThread
                && c.function.as_deref() == Some("start_failing")
        })
        .expect("L7 is checked for every declared start");
    assert!(
        check.start_paths.iter().any(|p| p.left_unjoined.is_empty()),
        "the join before the failure return is read: {check:#?}"
    );
}

#[test]
fn the_preconditions_are_in_force() {
    let census = run(&shape(GUARDED), "stop");
    for clause in [
        Clause::StartRequiresCreated,
        Clause::NoStopAfterStop,
        Clause::NoStopAfterFailedStart,
        Clause::NoStopOfUnstarted,
        Clause::DestroyRequiresNotRunning,
    ] {
        assert_eq!(status(&census, clause, None), ClauseStatus::InForce);
    }
}

#[test]
fn the_lifecycle_clause_loads_and_a_malformed_one_rejects_the_module() {
    let declared = lifecycle_obligations(&BTreeMap::from([("m.qv".to_owned(), module("stop"))]))
        .expect("the fixture module loads");
    assert_eq!(declared["start"].operation, LifecycleOperation::Start);
    assert_eq!(declared["stop"].operation, LifecycleOperation::Stop);
    assert_eq!(declared["flb_destroy"].parameter, 0);
    assert!(
        load_resource_contract_sources(&BTreeMap::from([("m.qv".to_owned(), module("stop"))]))
            .is_ok()
    );
    for clause in [
        "requires resource_lifecycle(e, restart);",
        "requires resource_lifecycle(e);",
        "requires resource_lifecycle(n, stop);",
        "requires resource_lifecycle(nobody, stop);",
        "requires resource_lifecycle(e, stop); requires resource_lifecycle(e, stop);",
    ] {
        let text = format!(
            "module contract;\nextern fn g(e: ptr<mut, u8>, n: i32) -> i32\ncontract {{\n    \
             requires resource_contract_v1;\n    {clause}\n    ensures normal resource_borrowed(e);\n    \
             ensures normal resource_borrowed(n);\n    ensures normal resource_return_none();\n}};\n"
        );
        let sources = BTreeMap::from([("m.qv".to_owned(), text)]);
        assert!(lifecycle_obligations(&sources).is_err(), "{clause}");
        assert!(
            load_resource_contract_sources(&sources).is_err(),
            "{clause}"
        );
    }
}

#[test]
fn the_production_module_declares_the_three_roles() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/lib_engine_thread.qv"
    ))
    .expect("the production module");
    let declared = lifecycle_obligations(&BTreeMap::from([(
        "fluent_bit/lib_engine_thread.qv".to_owned(),
        text,
    )]))
    .expect("the production module loads");
    assert_eq!(declared.len(), 3);
    assert_eq!(declared["flb_start"].operation, LifecycleOperation::Start);
    assert_eq!(declared["flb_stop"].operation, LifecycleOperation::Stop);
    assert_eq!(
        declared["flb_destroy"].operation,
        LifecycleOperation::Destroy
    );
}

#[test]
fn every_resource_route_refuses_a_declared_lifecycle_call() {
    let text = module("stop");
    let contracts = load_resource_contract_sources(&BTreeMap::from([("m.qv".to_owned(), text)]))
        .expect("resource-v1 loads the module");
    assert!(contracts.contract("stop").is_some());
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "int stop(void *e); void f(void *e) { stop(e); }";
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
        rendered.contains("call to `stop` outside its declared lifecycle obligation"),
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

/// Card SYNC-PREPASS-WALL-TIME (remainder): under any path budget, a body
/// clause is in force and a release or its conforming paths admitted only
/// where the complete reading has it so, and a declared call a cut run may
/// not have followed every path to is undetermined.
#[test]
fn no_path_budget_strengthens_the_lifecycle() {
    let declared = lifecycle_obligations(&BTreeMap::from([("m.qv".to_owned(), module("stop"))]))
        .expect("the fixture module declares its obligations");
    let roles = quirin_source_analysis::lifecycle_census::roles(&declared, &["create"]);
    let stopped = "    ret = start(e, &b, 0);\n    if (ret != 0) {\n        exit(1);\n    }\n    \
                   ret = stop(e);\n    if (ret != 0) {\n        exit(1);\n    }";
    // One arm leaves a second thread running, after the arm that did not has
    // reached the same release: both conform to the engine's lifecycle.
    let second = format!(
        r#"
static void extra_worker(void *data) {{ use(data); }}

static int extra(void *arg)
{{
    pthread_t tid;

    if (arg) {{
        return 0;
    }}
    mk_utils_worker_spawn(extra_worker, arg, &tid);
    return 1;
}}

static void remove_fixture(void)
{{
    unlink("shared.log");
}}
{}"#,
        shape(&format!(
            "{stopped}\n    ret = extra(&b);\n    remove_fixture();"
        ))
    );
    for (test, discharges) in [(shape(stopped), true), (second, false)] {
        no_budget_strengthens(&files(&test), &roles, discharges);
        // A start that returns nonzero once before it begins its thread and
        // once with the thread running: L7 is not in force, and a budget that
        // hides the second return leaves only the first.
        let mut leaving = files(&test);
        let library = &mut leaving[1].text;
        let head = "int start_failing(engine_t *e, void *arg, int bad)\n{\n    pthread_t tid;\n    int ret;\n";
        let joined = "        pthread_join(tid, NULL);\n        e->status = -1;\n";
        assert!(library.contains(head) && library.contains(joined));
        *library = library
            .replacen(joined, "", 1)
            .replacen("    if (ret == -1) {\n        return -1;\n    }\n", "", 2)
            .replacen(
                head,
                &format!("{head}\n    if (!arg) {{\n        return -1;\n    }}\n"),
                1,
            );
        no_budget_strengthens(&leaving, &roles, discharges);
    }
}

fn no_budget_strengthens(
    files: &[CensusFile],
    roles: &qcore_c_gateway::condvar_census::LifecycleRoles,
    discharges: bool,
) {
    let read = |budgets| {
        quirin_source_analysis::condvar_join_census::census_budgeted(
            files,
            &FLUENT_BIT_HOPS,
            &sync(),
            Some(roles),
            budgets,
        )
    };
    let admitted = |census: &Census| -> std::collections::BTreeSet<String> {
        let clauses = lifecycle(census)
            .status
            .iter()
            .filter(|(_, status)| **status == ClauseStatus::InForce)
            .map(|(clause, _)| format!("{clause:?}"));
        let releases = census.releases.iter().flat_map(|r| {
            let name = format!("{} {}", r.reading.line, r.reading.what);
            let conforming = r
                .lifecycle_split
                .as_ref()
                .and_then(|split| split.conforming_verdict.as_ref())
                .is_some_and(SyncVerdict::admits);
            [
                r.verdict.admits().then(|| name.clone()),
                conforming.then(|| format!("{name} conforming")),
            ]
        });
        clauses.chain(releases.flatten()).collect()
    };
    let production = qcore_c_gateway::condvar_census::PathBudgets::default();
    let complete = read(production);
    assert!(complete.reading.cuts.is_empty());
    let complete_admits = admitted(&complete);
    assert!(
        complete_admits
            .iter()
            .any(|name| name.contains("StopEndsStarted")),
        "{complete_admits:?}"
    );
    assert_eq!(
        complete_admits
            .iter()
            .any(|name| name.contains("conforming")),
        discharges,
        "{complete_admits:?}"
    );
    let mut cut = 0;
    for steps in 0..120 {
        for paths in [1, 2, 3, production.paths] {
            let census = read(qcore_c_gateway::condvar_census::PathBudgets {
                root_steps: steps,
                entry_steps: steps,
                paths,
            });
            let extra: Vec<_> = admitted(&census)
                .difference(&complete_admits)
                .cloned()
                .collect();
            assert!(extra.is_empty(), "{steps} steps, {paths} paths: {extra:?}");
            if let Some(root_cut) = census
                .reading
                .cuts
                .iter()
                .find(|c| c.kind == qcore_c_gateway::condvar_census::RunKind::Root)
            {
                cut += 1;
                let cut_lc = lifecycle(&census);
                let complete_lc = lifecycle(&complete);
                assert_eq!(cut_lc.calls.len(), complete_lc.calls.len());
                if root_cut.states_dropped > 0 {
                    // When states were dropped, every call in the root is opened.
                    assert!(cut_lc.calls.iter().all(|c| c.undetermined));
                } else {
                    // Card CONDVAR-PATH-BUDGET-CUT-ROOTS: when only the step
                    // budget was exhausted (no states dropped), pre-cut calls
                    // keep their exact complete reading while post-cut calls
                    // are undetermined.
                    for (got, want) in cut_lc.calls.iter().zip(&complete_lc.calls) {
                        assert!(
                            got.undetermined
                                || (got.reading == want.reading
                                    && got.states == want.states
                                    && got.violations == want.violations
                                    && got.not_established == want.not_established),
                            "{steps} steps, {paths} paths: {got:?} != {want:?}"
                        );
                    }
                }
            }
        }
    }
    assert!(cut > 20, "{cut} cut readings");
}

// ---------------------------------------------------------------------------
// Card W47-LIFECYCLE-PATH-FEASIBILITY: helper null-return pruning into caller
// null guards (fail-closed when unknown, unguarded, or rebound).
// ---------------------------------------------------------------------------

/// `test_tail_ctx_create` in miniature: allocates `struct tail_ctx`, creates
/// `ctx->flb`, and on a setup error destroys `ctx->flb` and returns `NULL`.
const TAIL_HELPER: &str = r#"
struct tail_ctx { engine_t *flb; int flag; };

static struct tail_ctx *test_tail_ctx_create(int fail_setup)
{
    struct tail_ctx *ctx;

    ctx = flb_calloc(1, sizeof(struct tail_ctx));
    if (!ctx) {
        return NULL;
    }
    ctx->flb = create();
    if (!ctx->flb) {
        flb_free(ctx);
        return NULL;
    }
    if (fail_setup) {
        flb_destroy(ctx->flb);
        flb_free(ctx);
        return NULL;
    }
    return ctx;
}
"#;

#[test]
fn w47_lifecycle_path_feasibility_prunes_helper_null_error_paths_on_guard() {
    // Both `if (!ctx) return;` and `if (!TEST_CHECK(ctx != NULL)) return;`
    // prune the helper's NULL-returning error paths (including the path that
    // destroyed `ctx->flb` before returning NULL), leaving only the conforming
    // non-null path at `start`, `stop`, and `flb_destroy`.
    for guard in [
        "if (!ctx) {\n        return;\n    }",
        "if (ctx == NULL) {\n        return;\n    }",
        "if (!TEST_CHECK(ctx != NULL)) {\n        return;\n    }",
    ] {
        let test = format!(
            "{TAIL_HELPER}\n\
             void test_case(void)\n\
             {{\n\
                 int ret;\n\
                 struct box b = {{0}};\n\
                 struct tail_ctx *ctx = test_tail_ctx_create(0);\n\
                 {guard}\n\
                 ret = start(ctx->flb, &b, 0);\n\
                 if (ret != 0) {{\n\
                     flb_destroy(ctx->flb);\n\
                     return;\n\
                 }}\n\
                 ret = stop(ctx->flb);\n\
                 if (ret != 0) {{\n\
                     exit(1);\n\
                 }}\n\
                 flb_destroy(ctx->flb);\n\
             }}\n"
        );
        let census = run(&test, "stop");
        let start_calls = call(&census, "start");
        assert_eq!(start_calls.len(), 1, "{guard}: {start_calls:#?}");
        assert!(
            !start_calls[0].undetermined,
            "infeasible NULL-return error paths must be pruned by `{guard}`: {start_calls:#?}"
        );
        assert_eq!(
            start_calls[0].states.iter().copied().collect::<Vec<_>>(),
            vec!["created"],
            "{guard}: {start_calls:#?}"
        );
        let stop_calls = call(&census, "stop");
        assert_eq!(stop_calls.len(), 1, "{guard}: {stop_calls:#?}");
        assert!(
            !stop_calls[0].undetermined,
            "stop must see only the conforming path after `{guard}`: {stop_calls:#?}"
        );
        let destroy_calls = call(&census, "flb_destroy");
        let caller_destroys: Vec<_> = destroy_calls
            .into_iter()
            .filter(|c| c.reading.caller == "test_case")
            .collect();
        assert_eq!(caller_destroys.len(), 2, "{guard}: {caller_destroys:#?}");
        assert!(
            caller_destroys.iter().all(|c| !c.undetermined),
            "caller destroys must not be undetermined under `{guard}`: {caller_destroys:#?}"
        );
    }
}

#[test]
fn w47_lifecycle_path_feasibility_unknown_return_stays_fail_closed() {
    // Helper returns an unknown pointer (`unknown_ptr`) on the destroy-error
    // path instead of `NULL` -> tagged `ReturnsUnknown` -> caller's null guard
    // keeps both arms (fail-closed), so `start` still sees the undetermined
    // post-destroy history.
    let test = r#"
struct tail_ctx { engine_t *flb; int flag; };

static struct tail_ctx *unknown_tail_ctx_create(struct tail_ctx *unknown_ptr, int fail_setup)
{
    struct tail_ctx *ctx;

    ctx = flb_calloc(1, sizeof(struct tail_ctx));
    if (!ctx) {
        return NULL;
    }
    ctx->flb = create();
    if (!ctx->flb) {
        flb_free(ctx);
        return NULL;
    }
    if (fail_setup) {
        flb_destroy(ctx->flb);
        flb_free(ctx);
        return unknown_ptr;
    }
    return ctx;
}

void test_case(void)
{
    int ret;
    struct box b = {0};
    struct tail_ctx *other;
    struct tail_ctx *ctx = unknown_tail_ctx_create(other, 0);
    if (!ctx) {
        return;
    }
    ret = start(ctx->flb, &b, 0);
    if (ret == 0) {
        stop(ctx->flb);
    }
    flb_destroy(ctx->flb);
}
"#;
    let census = run(test, "stop");
    let start_calls = call(&census, "start");
    assert_eq!(start_calls.len(), 1, "{start_calls:#?}");
    assert!(
        start_calls[0].undetermined,
        "ReturnsUnknown error path must remain on the non-null arm (fail-closed): {start_calls:#?}"
    );
}

#[test]
fn w47_lifecycle_path_feasibility_unguarded_caller_keeps_all_paths() {
    // Caller has NO null guard after `test_tail_ctx_create()` -> both the
    // NULL-return error paths and the conforming path reach `start` (fail-closed).
    let test = format!(
        "{TAIL_HELPER}\n\
         void test_case(void)\n\
         {{\n\
             int ret;\n\
             struct box b = {{0}};\n\
             struct tail_ctx *ctx = test_tail_ctx_create(0);\n\
             ret = start(ctx->flb, &b, 0);\n\
             if (ret == 0) {{\n\
                 stop(ctx->flb);\n\
             }}\n\
             flb_destroy(ctx->flb);\n\
         }}\n"
    );
    let census = run(&test, "stop");
    let start_calls = call(&census, "start");
    assert_eq!(start_calls.len(), 1, "{start_calls:#?}");
    assert!(
        start_calls[0].undetermined,
        "unguarded caller must retain helper error paths (fail-closed): {start_calls:#?}"
    );
}

#[test]
fn w47_lifecycle_path_feasibility_rebound_variable_disables_pruning() {
    // Caller rebinds `ctx` to an unknown pointer before the null guard ->
    // pruning is disabled (fail-closed), so the helper's NULL-return error
    // histories survive past `if (!ctx) return;`.
    let test = format!(
        "{TAIL_HELPER}\n\
         void test_case(void)\n\
         {{\n\
             int ret;\n\
             struct box b = {{0}};\n\
             struct tail_ctx *other;\n\
             struct tail_ctx *ctx = test_tail_ctx_create(0);\n\
             ctx = other;\n\
             if (!ctx) {{\n\
                 return;\n\
             }}\n\
             ret = start(ctx->flb, &b, 0);\n\
             if (ret == 0) {{\n\
                 stop(ctx->flb);\n\
             }}\n\
             flb_destroy(ctx->flb);\n\
         }}\n"
    );
    let census = run(&test, "stop");
    let start_calls = call(&census, "start");
    assert_eq!(start_calls.len(), 1, "{start_calls:#?}");
    assert!(
        start_calls[0].undetermined,
        "rebinding ctx before the guard must disable pruning (fail-closed): {start_calls:#?}"
    );
}
