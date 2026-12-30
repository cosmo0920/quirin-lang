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

//! CONDVAR-PATH-UNSEEN-THREADS, CONDVAR-PATH-STALE-CONSTANTS and
//! CONDVAR-ENTRY-NAME-COLLISIONS (card CONDVAR-THREAD-GAPS) — three ways a
//! `pthread_cond_destroy` was approved although a thread may still use the
//! object (`QCore.CondvarJoin`, sections `UnseenStarts`, `Constants` and
//! `EntryNames`).
//!
//! Every test root publishes its box, runs one body, and destroys the box's
//! condvar; only that body, and the code before the root, differ.

use qcore_core::condvar_join::SyncVerdict;

use super::retention::{COMMON, TABLE, destroy, read, worker};

/// `begin` starts the worker; `idle` starts nothing.
const STARTERS: &str = r#"
struct ops { void (*go)(struct box *); };

static void begin(struct box *b)
{
    pthread_t tid;

    mk_utils_worker_spawn(worker, b, &tid);
}

static void idle(struct box *b)
{
    b->done = 0;
}
"#;

const JOIN: &str = "ret = pthread_join(tid, NULL); if (ret != 0) { exit(1); }";

pub(super) fn root(code: &str, body: &str) -> String {
    format!(
        "{COMMON}{}{STARTERS}{code}\nvoid test_case(void)\n{{\n    int i;\n    int ret;\n    \
         pthread_t tid;\n    struct ops o;\n    struct engine e;\n    struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n    \
         e.data = &b;\n    {body}\n    unlink(\"fixture.log\");\n    \
         pthread_cond_destroy(&b.cond);\n}}\n{TABLE}",
        worker("storage")
    )
}

/// The destroy's verdict, by name, with its reasons.
pub(super) fn verdict_in(files: &[(&str, String)]) -> (&'static str, String) {
    let census = read(files);
    let verdict = &destroy(&census).verdict;
    let reasons = match verdict {
        SyncVerdict::Unresolved { reasons } => format!("{reasons:?}"),
        _ => String::new(),
    };
    (super::verdict_name(verdict), reasons)
}

pub(super) fn verdict(code: &str, body: &str) -> &'static str {
    verdict_in(&[("/a/one.c", root(code, body))]).0
}

// ------------------------------------------------------- unseen starts

/// One row of the `start_control` table: a call of each kind, on the releasing
/// path, in a function it calls, or in a thread it joins.
pub(super) fn start_control(call: &str, place: &str) -> &'static str {
    let (code, call) = match call {
        "quiet" => ("", "idle(b);"),
        "starts" => ("", "begin(b);"),
        "field" => ("struct ops *table;\n", "table->go(b);"),
        "pointer" => ("void (*hook)(struct box *) = begin;\n", "hook(b);"),
        "unread" => ("", "start_something(b);"),
        "macro" => ("#define START(x) begin(x)\n", "START(b);"),
        "included" => ("", "\n#include \"start.inc\"\n"),
        "twoBodies" => (
            "#ifdef QUIET\nstatic void launch(struct box *b) { b->done = 0; }\n#else\n\
             static void launch(struct box *b) { begin(b); }\n#endif\n",
            "launch(b);",
        ),
        other => panic!("unknown call {other}"),
    };
    let (function, body) = match place {
        "path" => (
            String::new(),
            // The root's `b` is the box itself.
            format!(
                "{{ struct box *p = e.data; {} }}",
                call.replace("(b)", "(p)")
            ),
        ),
        "callee" => (
            format!("static void hop(struct box *b) {{ {call} }}\n"),
            "hop(&b);".to_owned(),
        ),
        "joinedThread" => (
            format!("static void parent(void *data) {{ struct box *b = data; {call} }}\n"),
            format!("mk_utils_worker_spawn(parent, &b, &tid); {JOIN}"),
        ),
        other => panic!("unknown place {other}"),
    };
    verdict(&format!("{code}{function}"), &body)
}

/// Every way to write a call the reader does not follow leaves the destroy
/// open, and what looks like one but starts nothing does not.
#[test]
fn a_call_the_reader_does_not_follow_leaves_the_destroy_open() {
    let hidden = "void (*go)(struct box *);";
    for (code, body) in [
        ("", "o.go = begin; o.go(&b);".to_owned()),
        ("", format!("{hidden} go = begin; go(&b);")),
        ("", format!("{hidden} go = begin; (*go)(&b);")),
        (
            "",
            "void (*go[1])(struct box *); go[0] = begin; go[0](&b);".to_owned(),
        ),
        ("", "(begin)(&b);".to_owned()),
        // A local hides the read function of its name.
        (
            "",
            "void (*idle)(struct box *) = begin; idle(&b);".to_owned(),
        ),
        (
            "static void run(void (*f)(struct box *), struct box *b) { f(b); }\n",
            "run(begin, &b);".to_owned(),
        ),
        // A field, and a parameter, of a read function's name.
        (
            "struct quiet { void (*idle)(struct box *); };\n",
            "struct quiet q; q.idle = begin; q.idle(&b);".to_owned(),
        ),
        (
            "typedef void (*starter)(struct box *);\n\
             static void run(starter idle, struct box *b) { idle(b); }\n",
            "run(begin, &b);".to_owned(),
        ),
        // In a function the reader enters for its release.
        (
            "static void hop(struct box *b)\n{\n    unlink(\"a\");\n#include \"start.inc\"\n}\n",
            "hop(&b);".to_owned(),
        ),
        ("", "start_something();".to_owned()),
        ("", "if (start_something(&b)) { ret = 1; }".to_owned()),
        ("#define START begin(&b)\n", "START;".to_owned()),
        ("#define launch begin\n", "launch(&b);".to_owned()),
    ] {
        assert_eq!(verdict(code, &body), "unresolved", "{code}{body}");
    }
    for (code, body) in [
        ("#define LIMIT 3\n", "i = LIMIT;"),
        ("#define TWICE(x) ((x) + (x))\n", "ret = TWICE(3);"),
        ("", "i = (int) (3); (void) (ret);"),
        ("", "idle(&b); ret = next(1);"),
        (
            "",
            "pthread_mutex_lock(&b.mutex); pthread_mutex_unlock(&b.mutex);",
        ),
        // Read, and never run: nothing calls it.
        ("static void other(void) { start_something(); }\n", ""),
    ] {
        assert_eq!(verdict(code, body), "discharged", "{code}{body}");
    }
}

/// A release before the call is not affected by it, except where a loop runs
/// it again.
#[test]
fn an_unseen_start_opens_only_the_releases_after_it() {
    let unlink = |body: &str| {
        let census = read(&[("/a/one.c", root("", body))]);
        let line = |r: &&quirin_source_analysis::condvar_join_census::ReleaseVerdict| {
            r.reading.what == "`unlink`"
        };
        let first = census.releases.iter().find(line).expect("an unlink");
        super::verdict_name(&first.verdict)
    };
    assert_eq!(
        unlink("unlink(\"first.log\");\n    start_something(&b);"),
        "discharged"
    );
    assert_eq!(
        unlink("while (b.done) { unlink(\"first.log\");\n    start_something(&b); }"),
        "unresolved"
    );
}

/// The last signal is the last use only by the threads that are seen.
#[test]
fn an_unseen_start_withholds_the_last_signal() {
    let read = |start: &str| {
        let text = format!(
            "{COMMON}struct ops {{ void (*go)(struct box *); }};\n\
             static void publish(void *data)\n{{\n    struct box *b = data;\n\n    \
             pthread_mutex_lock(&b->mutex);\n    b->done = 1;\n    \
             pthread_cond_signal(&b->cond);\n    pthread_mutex_unlock(&b->mutex);\n}}\n\
             static void once(void *data) {{ publish(data); }}\n\
             static void late(void *data) {{ waiter(data); }}\n\
             static void begin(struct box *b)\n{{\n    pthread_t t;\n\n    \
             mk_utils_worker_spawn(late, b, &t);\n}}\n\
             void test_case(void)\n{{\n    pthread_t tid;\n    struct ops o;\n    \
             struct engine e;\n    struct box b;\n\n    pthread_cond_init(&b.cond, NULL);\n    e.data = &b;\n    \
             mk_utils_worker_spawn(once, &b, &tid);\n    {start}\n    \
             pthread_mutex_lock(&b.mutex);\n    while (!b.done) {{\n        \
             pthread_cond_wait(&b.cond, &b.mutex);\n    }}\n    \
             pthread_mutex_unlock(&b.mutex);\n    pthread_cond_destroy(&b.cond);\n}}\n{TABLE}"
        );
        verdict_in(&[("/a/one.c", text)]).0
    };
    assert_eq!(read(""), "discharged");
    assert_eq!(read("start_something(&b);"), "unresolved");
    assert_eq!(read("o.go = begin; o.go(&b);"), "unresolved");
}

// ----------------------------------------------------------- constants

/// One row of the `constant_control` table: `i` is zero, something changes it
/// or does not, and the worker starts where `i` is not zero.
pub(super) fn constant_control(change: &str) -> &'static str {
    let change = match change {
        "kept" => "",
        "stepped" => "i++;",
        "compound" => "i += 1;",
        "addressTaken" => "next(&i);",
        "nested" => "if ((i = next(1)) > 0) { ret = 1; }",
        "loop" => "while (b.done) { if (i == 1) { i = 2; } if (i == 0) { i = 1; } }",
        "shadowed" => "{ int i = 1; if (i) { begin(&b); } }",
        other => panic!("unknown change {other}"),
    };
    verdict("", &format!("i = 0; {change} if (i) {{ begin(&b); }}"))
}

/// Each body starts the worker on an arm that runs, and a reader that keeps a
/// value too long drops that arm.
#[test]
fn a_value_the_local_no_longer_has_drops_no_arm() {
    let code = "static int flag;\n\
                static void set_flag(void) { flag = 1; }\n\
                static void hop(int i, struct box *b)\n\
                {\n    i = 1;\n    { int i; i = 0; }\n    if (i) { begin(b); }\n}\n\
                static int zero(void) { unlink(\"a\"); return 0; }\n\
                static int not_zero(void) { return !zero(); }\n";
    let start = "begin(&b);";
    for body in [
        format!("i = 0; ++i; if (i) {{ {start} }}"),
        format!("i = 0; (i)++; if (i) {{ {start} }}"),
        format!("i = 1; i <<= 1; if (i == 2) {{ {start} }}"),
        format!("i = 1; i %= 1; if (i == 0) {{ {start} }}"),
        format!("int *p = &i; i = 0; *p = 1; if (i) {{ {start} }}"),
        format!("i = 0; ret = i = 1; if (i) {{ {start} }}"),
        format!("i = 0; ret = 1, i = 1; if (i) {{ {start} }}"),
        // The second iteration's value.
        format!("i = 0; while (b.done) {{ if (i == 2) {{ {start} }} i = 2; }}"),
        // A `do` body runs before its condition does.
        format!("i = 0; do {{ {start} }} while (i);"),
        // Another object of the same name, inside and after its scope.
        format!("i = 1; {{ int i; i = 0; }} if (i) {{ {start} }}"),
        "hop(ret, &b);".to_owned(),
        // A file-scope object another function writes.
        format!("flag = 0; set_flag(); if (flag) {{ {start} }}"),
        // The expression's value is not its call's.
        format!("i = zero() + 1; if (i) {{ {start} }}"),
        format!("i = next(zero()); if (i) {{ {start} }}"),
        format!("i = not_zero(); if (i) {{ {start} }}"),
    ] {
        assert_eq!(verdict(code, &body), "notDischarged", "{body}");
    }
    for body in [
        format!("i = 0; ret = 1; if (i) {{ {start} }}"),
        format!("i = zero(); if (i) {{ {start} }}"),
        format!("i = 0; while (b.done) {{ ret = 1; }} if (i) {{ {start} }}"),
        format!("i = 0; i++; i = 0; if (i) {{ {start} }}"),
    ] {
        assert_eq!(verdict(code, &body), "discharged", "{body}");
    }
}

/// A join's result that is negated on its way out is not the join's result.
#[test]
fn a_changed_join_result_checks_nothing() {
    let read = |result: &str| {
        let code = format!(
            "static int finish(pthread_t tid) {{ int r; pthread_t t; \
             mk_utils_worker_spawn(worker, 0, &t); return {result}; }}\n"
        );
        verdict(&code, "ret = finish(tid); if (ret != 0) { exit(1); }")
    };
    assert_eq!(read("pthread_join(t, NULL)"), "discharged");
    assert_eq!(read("pthread_join(t, NULL) == 0"), "notDischarged");
    assert_eq!(read("!pthread_join(t, NULL)"), "notDischarged");
}

// --------------------------------------------------------- entry names

const BOX: &str = "struct box { pthread_mutex_t mutex; pthread_cond_t cond; int done; };\n\
     struct slot { pthread_t tid; };\n";

/// One row of the `entry_control` table: two files each spawn a function that
/// starts a child. The destroying root joins the second file's thread; another
/// root runs the first file's.
pub(super) fn entry_control(one_name: bool, first_joins: bool, second_joins: bool) -> &'static str {
    // The exit of one `parent` answers for the other only where both name their
    // child alike. One that does not join its child on every path joins it on
    // one.
    let family = |name: &str, child: &str, joins: bool| {
        let guard = if joins { "" } else { "if (more) " };
        format!(
            "static void {child}(void *data) {{ struct box *b = data; b->done = 2; }}\n\
             static void {name}(void *data)\n{{\n    int ret;\n    int more;\n    \
             pthread_t tid;\n\n    mk_utils_worker_spawn({child}, data, &tid);\n    \
             {guard}{{ {JOIN} }}\n}}\n"
        )
    };
    let first = format!(
        "{BOX}{}void test_first(void)\n{{\n    pthread_t tid;\n\n    \
         mk_utils_worker_spawn(parent, 0, &tid);\n}}\n\
         TEST_LIST = {{ {{ \"first\", test_first }}, {{ NULL, NULL }} }};\n",
        family("parent", "child_one", first_joins)
    );
    let (name, child) = if one_name {
        ("parent", "child_one")
    } else {
        ("second", "child_two")
    };
    let second = root(
        &family(name, child, second_joins),
        &format!("mk_utils_worker_spawn({name}, &b, &tid); {JOIN}"),
    );
    verdict_in(&[("/a/one.c", first), ("/a/two.c", second)]).0
}

/// A checked join of one file's `worker` does not end the other file's.
#[test]
fn a_join_of_one_function_does_not_end_another_of_its_name() {
    let read = |name: &str| {
        let other = format!(
            "{BOX}static void {name}(void *data) {{ int i = 0; i++; }}\n\
             void start_other(struct slot *s) {{ pthread_t t; \
             mk_utils_worker_spawn({name}, 0, &t); s->tid = t; }}\n\
             void wait_other(struct slot *s) {{ int r; r = pthread_join(s->tid, NULL); \
             if (r != 0) {{ exit(1); }} }}\n"
        );
        let own = root(
            "",
            "mk_utils_worker_spawn(worker, &b, &tid); wait_other(e.data);",
        );
        verdict_in(&[("/a/one.c", own), ("/a/two.c", other)])
    };
    assert_eq!(read("other").0, "notDischarged");
    let (verdict, reasons) = read("worker");
    assert_eq!(verdict, "unresolved");
    assert!(
        reasons.contains("is the name of 2 spawned functions"),
        "{reasons}"
    );
}

/// A called name with two external definitions stands for both.
#[test]
fn a_call_of_a_name_two_files_define_is_not_read_as_the_first() {
    let read = |second: &str| {
        verdict_in(&[
            ("/a/one.c", root("", "launch(&b);")),
            (
                "/a/two.c",
                "void launch(struct box *b) { unlink(\"x\"); }\n".to_owned(),
            ),
            (
                "/a/three.c",
                format!(
                    "{BOX}static void late(void *data) {{ struct box *b = data; b->done = 1; }}\n\
                     void launch(struct box *b) {{ pthread_t t; {second} }}\n"
                ),
            ),
        ])
        .0
    };
    assert_eq!(read("b->done = 0;"), "discharged");
    assert_eq!(read("mk_utils_worker_spawn(late, b, &t);"), "unresolved");
}

// ------------------------------------ thread-free declarations & header inlines

/// Card CONDVAR-THREAD-FREE-DECLARATIONS: reviewed non-spawning, non-callback
/// libc/utility calls (`memset`, `freopen`, …) and provably thread-free header
/// `static inline` helpers do not withhold a thread-free release.
#[test]
fn thread_free_declarations_and_header_inlines_do_not_withhold_releases() {
    let header = r#"
static inline int flb_stream_get_flag_status(int flags, int mask)
{
    return (flags & mask) != 0;
}

static inline int stream_flag_with_memset(int flags, int mask)
{
    char scratch[8];

    memset(scratch, 0, sizeof(scratch));
    return flb_stream_get_flag_status(flags, mask);
}
"#;
    for body in [
        "char buf[16]; memset(buf, 0, sizeof(buf));",
        "freopen(\"/dev/null\", \"w\", 0);",
        "char a[8]; char c[8]; memcpy(a, c, sizeof(a)); memmove(a, c, sizeof(a)); \
         ret = memcmp(a, c, sizeof(a));",
        "char s[32]; __SIZE_TYPE__ n = strlen(s); n += strnlen(s, sizeof(s)); \
         ret = strcmp(s, \"x\") + strncmp(s, \"x\", 1); snprintf(s, sizeof(s), \"%d\", ret);",
        "fopen(\"/dev/null\", \"r\"); fclose(0); fflush(0); fprintf(0, \"%s\", strerror(0));",
        "close(0); read(0, &ret, sizeof(ret)); write(0, &ret, sizeof(ret)); \
         fcntl(0, 0, 0); setsockopt(0, 0, 0, &ret, sizeof(ret)); \
         getsockopt(0, 0, 0, &ret, sizeof(ret));",
        "ret = flb_stream_get_flag_status(b.done, 1);",
        "ret = stream_flag_with_memset(b.done, 1);",
    ] {
        let (got, reasons) = verdict_in(&[
            ("/a/stream.h", header.to_owned()),
            ("/a/one.c", root("", body)),
        ]);
        assert_eq!(got, "discharged", "{body}: {reasons}");
    }
}

/// Card CONDVAR-THREAD-FREE-DECLARATIONS (fail-closed controls): an undeclared
/// function, a callback-taking function (`qsort`, `bsearch`, `atexit`,
/// `signal`), `thrd_create`, and a header `static inline` helper that calls
/// `pthread_create`, `unknown_ext()`, a condvar signal, or an indirect call
/// MUST still block.
#[test]
fn undeclared_callbacks_and_non_thread_free_inlines_still_block() {
    let header = r#"
static inline void inline_spawns_pthread(void *(*entry)(void *), void *arg)
{
    pthread_t t;

    pthread_create(&t, NULL, entry, arg);
}

static inline void inline_calls_unknown(struct box *b)
{
    unknown_ext(b);
}

static inline void inline_calls_bad_inline(struct box *b)
{
    inline_calls_unknown(b);
}

static inline void inline_calls_indirect(struct ops *o, struct box *b)
{
    o->go(b);
}

static inline void inline_signals(struct box *b)
{
    pthread_cond_signal(&b->cond);
}
"#;
    let cmp = "static int cmp(const void *a, const void *b) { return a != b; }\n\
               static void on_exit_cb(void) {}\n\
               static void on_sig(int s) { (void) s; }\n";
    for (code, body) in [
        ("", "unknown_ext();"),
        (cmp, "int xs[2]; qsort(xs, 2, sizeof(xs[0]), cmp);"),
        (
            cmp,
            "int xs[2]; int k = 0; bsearch(&k, xs, 2, sizeof(xs[0]), cmp);",
        ),
        (cmp, "atexit(on_exit_cb);"),
        (cmp, "signal(1, on_sig);"),
        ("", "thrd_create(&tid, worker, &b);"),
        ("", "inline_spawns_pthread(worker, &b);"),
        ("", "inline_calls_unknown(&b);"),
        ("", "inline_calls_bad_inline(&b);"),
        ("", "inline_calls_indirect(&o, &b);"),
        ("", "inline_signals(&b);"),
        // A macro shadowing a thread-free libc name must still block.
        (
            "#define memset(p, v, n) begin(p)\n",
            "memset(&b, 0, sizeof(b));",
        ),
    ] {
        let (got, reasons) = verdict_in(&[
            ("/a/bad.h", header.to_owned()),
            ("/a/one.c", root(code, body)),
        ]);
        assert_eq!(got, "unresolved", "{code}{body}: {reasons}");
    }

    // Two headers defining the same `static inline` name where one is
    // thread-free and the other calls an undeclared function: fail-closed.
    let (got, reasons) = verdict_in(&[
        (
            "/a/good.h",
            "static inline int shared_inline(int x) { return x + 1; }\n".to_owned(),
        ),
        (
            "/a/bad.h",
            "static inline int shared_inline(int x) { unknown_ext(x); return x; }\n".to_owned(),
        ),
        ("/a/one.c", root("", "ret = shared_inline(1);")),
    ]);
    assert_eq!(got, "unresolved", "ambiguous header inline: {reasons}");

    // A header `static inline` shadowing `memset` that calls `unknown_ext`:
    // must not fall back to the libc whitelist.
    let (got, reasons) = verdict_in(&[
        (
            "/a/shadow.h",
            "static inline void *memset(void *p, int v, __SIZE_TYPE__ n) \
             { unknown_ext(p, v, n); return p; }\n"
                .to_owned(),
        ),
        (
            "/a/one.c",
            root("", "char buf[8]; memset(buf, 0, sizeof(buf));"),
        ),
    ]);
    assert_eq!(got, "unresolved", "shadowed memset inline: {reasons}");
}
