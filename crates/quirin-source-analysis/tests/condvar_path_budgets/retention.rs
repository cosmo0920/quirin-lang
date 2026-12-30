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

//! CONDVAR-RETAINER-PATHS and CONDVAR-PATH-LOOP-ITERATIONS — a live thread
//! blocks a release unless the program derives that it cannot use the storage
//! (`QCore.CondvarJoin`, sections `Retention` and `Loops`), whatever the file
//! is called.

use std::collections::BTreeMap;

use qcore_c_gateway::sync_run_facts::RunSyncFacts;
use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::condvar_join::SyncVerdict;
use quirin_source_analysis::condvar_join_census::{
    Census, SiteVerdict, census, fluent_bit_sync_with_contracts,
};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

/// The former table's own file, and spellings and files it did not match.
const NAMES: [(&str, &str); 4] = [
    ("relative", "tests/runtime/in_tail.c"),
    ("absolute", "/checkout/tests/runtime/in_tail.c"),
    ("windows", "C:\\checkout\\tests\\runtime\\in_tail.c"),
    ("unlisted", "tests/internal/other.c"),
];

pub(super) const COMMON: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
};
struct engine { void *data; };

static void waiter(struct box *b)
{
    pthread_mutex_lock(&b->mutex);
    while (!b->done) {
        pthread_cond_wait(&b->cond, &b->mutex);
    }
    pthread_mutex_unlock(&b->mutex);
}

static int next(int value)
{
    return value + 1;
}
"#;

/// Each worker's code: one that publishes through its argument, one that
/// touches nothing but its locals, and one per reason a thread counts.
pub(super) fn worker(kind: &str) -> &'static str {
    match kind {
        "storage" => {
            r#"
static void worker(void *data)
{
    struct box *b = data;

    pthread_mutex_lock(&b->mutex);
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}
"#
        }
        "confined" => {
            r#"
static void worker(void *data)
{
    int i = 0, last;
    struct box own, *mine = &own;

    (void) data;
    while (i < 100) {
        i = next(i);
    }
    last = i;
    mine->done = last;
}
"#
        }
        "unread" => {
            "\nstatic void worker(void *data)\n{\n    (void) data;\n    refresh_everything();\n}\n"
        }
        "global" => {
            "\nstruct box *current;\nstatic void worker(void *data)\n{\n    (void) data;\n    \
             current->done = 1;\n}\n"
        }
        other => panic!("unknown worker {other}"),
    }
}

pub(super) const TABLE: &str =
    "\nTEST_LIST = {\n    { \"case\", test_case },\n    { NULL, NULL }\n};\n";

fn test_case(join: bool) -> String {
    let join = if join {
        "    ret = pthread_join(tid, NULL);\n    if (ret != 0) {\n        exit(1);\n    }\n"
    } else {
        ""
    };
    format!(
        "\nvoid test_case(void)\n{{\n    int ret;\n    pthread_t tid;\n    struct engine e;\n    \
         struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n    e.data = &b;\n    mk_utils_worker_spawn(worker, &b, &tid);\n{join}    \
         unlink(\"fixture.log\");\n    pthread_cond_destroy(&b.cond);\n}}\n"
    )
}

pub(super) fn read(files: &[(&str, String)]) -> Census {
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
    let files: Vec<CensusFile> = files
        .iter()
        .map(|(path, text)| CensusFile {
            path: (*path).into(),
            text: text.clone(),
        })
        .collect();
    census(&files, &FLUENT_BIT_HOPS, &sync)
}

fn program(path: &str, worker: &str, test: &str) -> Census {
    read(&[(path, format!("{COMMON}{worker}{test}{TABLE}"))])
}

pub(super) fn destroy(census: &Census) -> &SiteVerdict {
    let found: Vec<_> = census
        .sites
        .iter()
        .filter(|site| site.kind == "destroy")
        .collect();
    let [site] = found.as_slice() else {
        panic!("one destroy: {found:#?}");
    };
    let admitted = RunSyncFacts::from_verdicts([], census.site_decisions(), [])
        .thread_sync_pairs()
        .contains(&(site.function.clone(), site.callee.clone()));
    assert_eq!(admitted, site.verdict.admits(), "{site:#?}");
    site
}

fn release<'a>(census: &'a Census, what: &str) -> &'a SyncVerdict {
    &census
        .releases
        .iter()
        .find(|r| r.reading.what == what)
        .unwrap_or_else(|| panic!("no {what}: {:#?}", census.releases))
        .verdict
}

/// One row of the `retention_control` table.
pub(super) fn control(naming: &str, thread: &str, joined: bool) -> &'static str {
    let (_, path) = NAMES
        .into_iter()
        .find(|(name, _)| *name == naming)
        .expect("a naming");
    let census = program(path, worker(thread), &test_case(joined));
    let verdict = &destroy(&census).verdict;
    assert_eq!(
        release(&census, "`unlink`").admits(),
        verdict.admits(),
        "the fixture file is decided like the condvar"
    );
    super::verdict_name(verdict)
}

/// Every way out of the confined shape counts the thread; each differs from
/// the admitted control by the one construct named.
#[test]
fn a_thread_that_is_not_confined_counts() {
    let confined = worker("confined");
    let path = NAMES[3].1;
    let test = test_case(false);
    assert!(destroy(&program(path, confined, &test)).verdict.admits());
    let edit = |from: &str, to: &str| {
        assert!(confined.contains(from), "{from}");
        confined.replacen(from, to, 1)
    };
    let cases: Vec<(&str, String, String)> = vec![
        (
            "argument",
            edit("(void) data;", "mine = data;"),
            test.clone(),
        ),
        (
            "argument in an initialiser",
            edit("last;", "last = (int) data;"),
            test.clone(),
        ),
        (
            "static local",
            edit("    int i = 0, last;", "    static int i, last;"),
            test.clone(),
        ),
        (
            "undeclared constant",
            edit("i < 100", "i < LIMIT"),
            test.clone(),
        ),
        (
            "function address",
            edit("last = i;", "last = (int) next;"),
            test.clone(),
        ),
        (
            "scope ended",
            edit("last = i;", "{ int seen = 0; seen++; } last = seen;"),
            test.clone(),
        ),
        (
            "field call",
            edit("last = i;", "mine->hook(i);"),
            test.clone(),
        ),
        // Card CONDVAR-CENSUS-PARENTHESISED-PLACES: the same call.
        (
            "grouped field call",
            edit("last = i;", "(mine->hook)(i);"),
            test.clone(),
        ),
        (
            "field call of a grouped base",
            edit("last = i;", "((*mine).hook)(i);"),
            test.clone(),
        ),
        (
            "goto",
            edit("last = i;", "goto out; out: last = i;"),
            test.clone(),
        ),
        (
            "directive",
            edit("    last = i;", "#include \"tail.inc\"\n    last = i;"),
            test.clone(),
        ),
        (
            "macro",
            format!("#define next(x) save_box(x)\n{confined}"),
            test.clone(),
        ),
        (
            "untagged types",
            edit(
                "    (void) data;",
                "    struct { int a; }; struct { int b; }; struct { int d; }; int c = 0; (void) data;",
            ),
            test.clone(),
        ),
        (
            "macro in a field's place",
            format!("#define done hook(shared)\n{confined}"),
            test.clone(),
        ),
        (
            "spliced macro",
            format!("#  define \\\n  last (*shared)\n{confined}"),
            test.clone(),
        ),
        (
            "callee uses a file-scope object",
            format!(
                "struct box *shared;\nstatic int peek(int v) {{ return shared->done + v; }}\n{}",
                edit("next(i)", "peek(i)")
            ),
            test.clone(),
        ),
        (
            "entry hidden by a parameter",
            confined.to_owned(),
            test.replace("test_case(void)", "test_case(void (*worker)(void *))"),
        ),
        (
            "entry chosen by an expression",
            confined.to_owned(),
            test.replace("spawn(worker,", "spawn(worker + 0,"),
        ),
        ("entry with no body", String::new(), test.clone()),
    ];
    for (name, code, test) in cases {
        let census = program(path, &code, &test);
        let verdict = &destroy(&census).verdict;
        assert!(
            matches!(verdict, SyncVerdict::NotDischarged { .. }),
            "{name}: {verdict:?}, {:?}",
            census.excluded
        );
    }
}

/// Two files define the entry's name: the thread is left out only where both
/// bodies are confined, since it is keyed by the name.
#[test]
fn every_definition_of_the_entry_is_read() {
    let read = |other: &str| {
        let census = read(&[
            (
                "/a/one.c",
                format!("{COMMON}{}{}{TABLE}", worker("confined"), test_case(false)),
            ),
            ("/a/two.c", format!("struct box {{ int done; }};\n{other}")),
        ]);
        destroy(&census).verdict.admits()
    };
    assert!(read(
        worker("confined").replace("next(i)", "i + 1").as_str()
    ));
    assert!(!read(worker("unread")));
}

/// A whole-engine release counts every live thread, a confined one too.
#[test]
fn a_whole_engine_release_counts_a_confined_thread() {
    let test = test_case(false).replace("unlink(\"fixture.log\")", "flb_destroy(&e)");
    let census = program(NAMES[1].1, worker("confined"), &test);
    assert_eq!(
        super::verdict_name(release(&census, "`flb_destroy`")),
        "notDischarged"
    );
    assert!(destroy(&census).verdict.admits());
}

/// The descendants of a joined thread count under the same rule.
#[test]
fn a_descendant_counts_unless_it_is_confined() {
    let parent = |child: &str| {
        format!(
            "{}\nstatic void worker(void *data)\n{{\n    pthread_t t;\n\n    \
             pthread_create(&t, NULL, child, data);\n}}\n",
            worker(child).replace("void worker(", "void child(")
        )
    };
    let read = |code: &str| {
        let census = program(NAMES[1].1, code, &test_case(true));
        super::verdict_name(&destroy(&census).verdict)
    };
    assert_eq!(read(&parent("confined")), "discharged");
    assert_eq!(read(&parent("storage")), "notDischarged");
    // `begin` starts the child; its address is taken, so the worker may run
    // it through the pointer although no derived context says so. The call
    // itself may start any thread (card CONDVAR-THREAD-GAPS), so whether this
    // child is confined does not matter.
    let hidden = |child: &str| {
        format!(
            "{}\nstatic void begin(void *data)\n{{\n    pthread_t t;\n\n    \
             pthread_create(&t, NULL, child, data);\n}}\nvoid (*hook)(void *) = begin;\n\
             static void worker(void *data)\n{{\n    hook(data);\n}}\n",
            worker(child).replace("void worker(", "void child(")
        )
    };
    assert_eq!(read(&hidden("confined")), "unresolved");
    assert_eq!(read(&hidden("storage")), "unresolved");
}

/// Two roots share one destroy; the second publishes its box under another
/// name, on another thread, or not at all. The first one's checked join does
/// not settle the site for it.
#[test]
fn a_root_the_reader_records_nothing_for_leaves_the_site_open() {
    let finish = "\nstatic void finish(struct box *b)\n{\n    unlink(\"fixture.log\");\n    \
                  pthread_cond_destroy(&b->cond);\n}\n";
    let joined = test_case(true)
        .replace("    unlink(\"fixture.log\");\n", "")
        .replace("pthread_cond_destroy(&b.cond)", "finish(&b)");
    let program = |other: &str, row: &str| {
        let census = read(&[(
            NAMES[1].1,
            format!(
                "{COMMON}{}{finish}{joined}{other}\nTEST_LIST = {{\n    {{ \"case\", test_case }},\n\
                 {row}    {{ NULL, NULL }}\n}};\n",
                worker("storage")
            ),
        )]);
        super::verdict_name(&destroy(&census).verdict)
    };
    let row = "    { \"other\", test_other },\n";
    let other = |publish: &str| {
        format!(
            "\nvoid test_other(void)\n{{\n    pthread_t tid;\n    struct engine e;\n    \
             struct box c;\n\n{publish}    mk_utils_worker_spawn(worker, &c, &tid);\n    \
             finish(&c);\n}}\n"
        )
    };
    assert_eq!(program("", ""), "discharged");
    assert_eq!(program(&other("    e.data = &c;\n"), row), "unresolved");
    assert_eq!(program(&other(""), row), "unresolved");
    let on_a_thread = "\nstatic void late(void *data)\n{\n    finish(data);\n}\n\
                       void test_other(void)\n{\n    pthread_t tid;\n\n    \
                       mk_utils_worker_spawn(late, 0, &tid);\n}\n";
    assert_eq!(program(on_a_thread, row), "unresolved");
    // The destroying function's address is taken: anything may call it.
    let hook = "\nvoid (*hook)(struct box *) = finish;\n";
    assert_eq!(program(hook, ""), "unresolved");
}

/// CONDVAR-PATH-LOOP-ITERATIONS: a loop that starts or joins a thread leaves
/// the releases in and after it unresolved; one that does neither is read as
/// before.
#[test]
fn a_loop_that_changes_the_threads_leaves_its_releases_open() {
    let unlink = |body: &str| {
        let test = format!(
            "\nvoid test_case(void)\n{{\n    int i;\n    int ret;\n    pthread_t tid;\n    \
             struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n{body}\n}}\n"
        );
        let helper = "\nstatic void begin(struct box *b)\n{\n    pthread_t tid;\n\n    \
                      mk_utils_worker_spawn(worker, b, &tid);\n}\n";
        let census = program(NAMES[1].1, &format!("{}{helper}", worker("storage")), &test);
        super::verdict_name(release(&census, "`unlink`"))
    };
    let spawn = "mk_utils_worker_spawn(worker, &b, &tid);";
    let join = "ret = pthread_join(tid, NULL); if (ret != 0) { exit(1); }";
    let u = "unlink(\"fixture.log\");";
    for (body, expected) in [
        // The release of the second iteration sees the first one's thread.
        (
            format!("for (i = 0; i < 2; i++) {{ {u} {spawn} }}"),
            "unresolved",
        ),
        (format!("while (more()) {{ {u} begin(&b); }}"), "unresolved"),
        (
            format!("do {{ {u} {spawn} }} while (more());"),
            "unresolved",
        ),
        // The condition runs again after the iteration: it saw a live thread.
        (
            format!("while (unlink(\"fixture.log\")) {{ {spawn} }}"),
            "notDischarged",
        ),
        // Several threads started, one recorded; the loop joins once.
        (
            format!("{spawn} for (i = 0; i < 2; i++) {{ {join} }} {u}"),
            "notDischarged",
        ),
        // One iteration, or none that starts or joins.
        (format!("do {{ {u} {spawn} }} while (0);"), "discharged"),
        (
            format!("for (i = 0; i < 2; i++) {{ {u} }} {spawn}"),
            "discharged",
        ),
        (
            format!("{spawn} {join} for (i = 0; i < 2; i++) {{ {u} }}"),
            "discharged",
        ),
    ] {
        assert_eq!(unlink(&body), expected, "{body}");
    }
}

/// The single-signal derivation counts every signal: one through a pointer
/// that has no key may be of this condvar, so it withholds the derivation
/// that no signal follows the predicate.
#[test]
fn a_signal_of_an_unread_condvar_withholds_the_last_signal() {
    let code = |second: &str| {
        format!(
            "\nstatic void publish(void *data)\n{{\n    struct box *b = data;\n\n    \
             pthread_mutex_lock(&b->mutex);\n    b->done = 1;\n    \
             pthread_cond_signal(&b->cond);\n    pthread_mutex_unlock(&b->mutex);\n}}\n\
             static void worker(void *data)\n{{\n    publish(data);\n}}\n\
             static void again(void *data)\n{{\n    pthread_cond_t *c = data;\n\n    {second}\n}}\n"
        )
    };
    let test = "\nvoid test_case(void)\n{\n    pthread_t tid;\n    struct engine e;\n    \
                struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n    e.data = &b;\n    mk_utils_worker_spawn(worker, &b, &tid);\n    \
                mk_utils_worker_spawn(again, &b.cond, &tid);\n    pthread_mutex_lock(&b.mutex);\n    \
                while (!b.done) {\n        pthread_cond_wait(&b.cond, &b.mutex);\n    }\n    \
                pthread_mutex_unlock(&b.mutex);\n    pthread_cond_destroy(&b.cond);\n}\n";
    let read = |second: &str| {
        let census = program(NAMES[1].1, &code(second), test);
        super::verdict_name(&destroy(&census).verdict)
    };
    assert_eq!(read("c = data;"), "discharged");
    assert_eq!(read("pthread_cond_signal(c);"), "notDischarged");
}
