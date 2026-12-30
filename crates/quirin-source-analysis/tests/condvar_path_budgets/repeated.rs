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

//! Card CONDVAR-REPEATED-DESTROY: a condvar is used only while it exists
//! (`QCore.CondvarJoin`, section `Existence`). A `pthread_cond_destroy`, wait or
//! signal that an earlier destroy may reach with no `pthread_cond_init` between
//! is not admitted, on any path; one that an init always precedes still is.

use qcore_c_gateway::condvar_census::ReadSite;
use qcore_core::condvar_join::existence_verdict;
use quirin_source_analysis::condvar_join_census::Census;

use super::remaining::{DESTROY, INIT, SECTION, SPAWN, WAIT, signalled};
use super::retention::read;
use super::verdict_name;

const JOINED: &str = "ret = pthread_join(tid, NULL); if (ret != 0) { exit(1); }";
/// Destroys its argument's condvar, and initialises it. The path reader enters
/// a function that releases something.
const HELPERS: &str = "static void kill(struct box *b) \
                       { unlink(\"x\"); pthread_cond_destroy(&b->cond); }\n\
                       static void make(struct box *b) { pthread_cond_init(&b->cond, NULL); }\n";

/// Whether each site of `kind` in `function` is one no earlier destroy
/// reaches, and its whole verdict, in source order.
fn sites(census: &Census, kind: &str, function: &str) -> Vec<(bool, &'static str)> {
    let mut found: Vec<(usize, bool)> = census
        .reading
        .sites
        .iter()
        .filter(|site| {
            let is = match &site.site {
                ReadSite::Wait(_) => "wait",
                ReadSite::Signal(_) => "signal",
                ReadSite::Lifecycle(site) if !site.init => "destroy",
                _ => "",
            };
            is == kind && site.function.rsplit("::").next() == Some(function)
        })
        .map(|site| {
            let earlier = site.destroyed_before.as_deref();
            (site.token, existence_verdict(earlier).admits())
        })
        .collect();
    let verdicts: Vec<_> = census
        .sites
        .iter()
        .filter(|site| site.kind == kind && site.function.rsplit("::").next() == Some(function))
        .map(|site| verdict_name(&site.verdict))
        .collect();
    assert_eq!(found.len(), verdicts.len());
    let mut found: Vec<_> = found
        .drain(..)
        .zip(verdicts)
        .map(|((token, exists), verdict)| (token, exists, verdict))
        .collect();
    found.sort_unstable();
    for (_, exists, verdict) in &found {
        assert!(*exists || *verdict != "discharged");
    }
    found
        .into_iter()
        .map(|(_, exists, verdict)| (exists, verdict))
        .collect()
}

fn census(code: &str, body: &str) -> Census {
    read(&[("/a/one.c", signalled(code, SECTION, body))])
}

/// The destroys of the root, after its signaller signalled for the last time.
fn destroys(code: &str, body: &str) -> Vec<(bool, &'static str)> {
    let body = format!("struct box b; {INIT} {SPAWN} {WAIT} {body}");
    sites(&census(code, &body), "destroy", "test_case")
}

const ADMITTED: (bool, &str) = (true, "discharged");
const REFUSED: (bool, &str) = (false, "unresolved");

/// One row of the `existence_control` table: the root (or a function or thread
/// it starts) uses the condvar `again` after a destroy placed by `shape`, with
/// or without an `init` just before that use. Whether that use is reached.
pub(super) fn existence_control(shape: &str, again: &str, init: bool) -> &'static str {
    let on = |base: &str| {
        let object = format!("{base}cond");
        let wait = format!(
            "pthread_mutex_lock(&{base}mutex); while (!{base}done) {{ \
             pthread_cond_wait(&{object}, &{base}mutex); }} pthread_mutex_unlock(&{base}mutex);"
        );
        let signal = format!(
            "pthread_mutex_lock(&{base}mutex); {base}done = 1; pthread_cond_signal(&{object}); \
             pthread_mutex_unlock(&{base}mutex);"
        );
        let destroy = format!("pthread_cond_destroy(&{object});");
        let init = if init {
            format!("pthread_cond_init(&{object}, NULL);")
        } else {
            String::new()
        };
        let op = match again {
            "destroy" => destroy.clone(),
            "wait" => wait,
            "signal" => signal,
            other => panic!("unknown use {other}"),
        };
        // What a repeated body does: the use, and a destroy after it.
        let whole = if again == "destroy" {
            format!("{init} {op}")
        } else {
            format!("{init} {op} {destroy}")
        };
        (format!("{init} {op}"), whole)
    };
    let (here, here_whole) = on("b.");
    let (there, there_whole) = on("b->");
    let function = |body: &str| format!("static void again(struct box *b) {{ {body} }}\n{HELPERS}");
    let thread = format!(
        "static void again(void *data) {{ struct box *b = data; {there} }}\n{HELPERS}\
         static void reaper(void *data) {{ kill(data); }}\n"
    );
    let (code, body, within) = match shape {
        "once" => (String::new(), here, "test_case"),
        "inOrder" => (String::new(), format!("{DESTROY} {here}"), "test_case"),
        "arms" => (
            String::new(),
            format!("if (i) {{ {DESTROY} }} {here}"),
            "test_case",
        ),
        "loop" => (
            String::new(),
            format!("for (i = 0; i < 2; i++) {{ {here_whole} }}"),
            "test_case",
        ),
        "twoFunctions" => (function(&there), "kill(&b); again(&b);".to_owned(), "again"),
        "calledTwice" => (
            function(&there_whole),
            "again(&b); again(&b);".to_owned(),
            "again",
        ),
        "recursion" => (
            function(&format!("{there_whole} if (b->done) {{ again(b); }}")),
            "again(&b);".to_owned(),
            "again",
        ),
        "laterThread" => (
            thread,
            format!("{DESTROY} mk_utils_worker_spawn(again, &b, &tid);"),
            "again",
        ),
        "earlierThread" => (
            thread,
            format!("mk_utils_worker_spawn(reaper, &b, &tid); {here}"),
            "test_case",
        ),
        other => panic!("unknown shape {other}"),
    };
    let census = census(&code, &format!("struct box b; {INIT} {body}"));
    if shape == "earlierThread" {
        // Its own verdict answers for the uses beside it.
        assert_ne!(sites(&census, "destroy", "kill")[0].1, "discharged");
    }
    let (exists, _) = *sites(&census, again, within).last().expect("the use");
    if exists { "discharged" } else { "unresolved" }
}

fn assert_destroys(expected: &[(bool, &str)], bodies: &[&str]) {
    for body in bodies {
        let body = body
            .replace("DESTROY", DESTROY)
            .replace("INIT", INIT)
            .replace("JOINED", JOINED);
        assert_eq!(destroys(HELPERS, &body), expected, "{body}");
    }
}

/// The failing control of the card, and every other way one function destroys
/// twice. At the base every one of these was admitted at each destroy.
#[test]
fn a_destroy_an_earlier_one_reaches_is_refused() {
    assert_destroys(
        &[REFUSED],
        &[
            "for (i = 0; i < 2; i++) { DESTROY }",
            "while (i < 2) { DESTROY i++; }",
            "do { DESTROY i++; } while (i < 2);",
            "for (i = 0; i < 2; i++) { if (ret) { continue; } DESTROY }",
        ],
    );
    assert_destroys(
        &[ADMITTED, REFUSED],
        &[
            "DESTROY DESTROY",
            "if (ret) { DESTROY } DESTROY",
            "struct box *p = &b; pthread_cond_destroy(&p->cond); DESTROY",
            "struct box *p = &b; DESTROY pthread_cond_destroy(&p->cond);",
            "pthread_cond_destroy(&b.cond), pthread_cond_destroy(&b.cond);",
            "for (i = 0; i < 2; i++) { INIT DESTROY DESTROY }",
            "for (i = 0; i < 2; i++) { DESTROY break; } DESTROY",
            // An init that is not made, not of this object, or not always.
            "DESTROY i = pthread_cond_init(&b.cond, NULL) + pthread_cond_destroy(&b.cond);",
            "struct box *p = &b; DESTROY pthread_cond_init(&p->cond, NULL); p = e.data; \\
             pthread_cond_destroy(&p->cond);",
            "DESTROY i && pthread_cond_init(&b.cond, NULL); DESTROY",
            "DESTROY (void) sizeof(pthread_cond_init(&b.cond, NULL)); DESTROY",
            "DESTROY if (ret) { INIT } DESTROY",
            "DESTROY while (i) { INIT i = 0; } DESTROY",
            "struct box a; DESTROY pthread_cond_init(&a.cond, NULL); DESTROY",
            "struct box *p = &b; DESTROY p = e.data; pthread_cond_init(&p->cond, NULL); DESTROY",
        ],
    );
    // C orders neither.
    assert_destroys(
        &[REFUSED, REFUSED],
        &["i = pthread_cond_destroy(&b.cond) + pthread_cond_destroy(&b.cond);"],
    );
}

/// A destroy after a new `init`, on another path, or of another object.
#[test]
fn a_destroy_no_earlier_one_reaches_is_admitted() {
    assert_destroys(
        &[ADMITTED],
        &[
            "DESTROY",
            "INIT DESTROY",
            "for (i = 0; i < 2; i++) { INIT DESTROY }",
            "for (i = 0; i < 2; i++) { DESTROY INIT }",
            "for (i = 0; i < 2; pthread_cond_init(&b.cond, NULL)) { DESTROY i++; }",
            "while (pthread_cond_init(&b.cond, NULL) == 0) { DESTROY }",
            "do { DESTROY } while (0);",
            "for (i = 0; i < 2; i++) { DESTROY break; }",
            "for (i = 0; i < 2; i++) { DESTROY return; }",
            "for (i = 0; i < 2; i++) { if (ret) { INIT } else { INIT } DESTROY }",
        ],
    );
    assert_destroys(
        &[ADMITTED, ADMITTED],
        &[
            "DESTROY INIT DESTROY",
            "DESTROY ret = pthread_cond_init(&b.cond, NULL); DESTROY",
            "DESTROY if (pthread_cond_init(&b.cond, NULL) != 0) { exit(1); } DESTROY",
            "DESTROY make(&b); DESTROY",
            "if (ret) { DESTROY } else { DESTROY }",
            "if (ret) { DESTROY return; } DESTROY",
            "if (ret) { DESTROY exit(1); } DESTROY",
            "struct box a; pthread_cond_init(&a.cond, NULL); pthread_cond_destroy(&a.cond); DESTROY",
            "struct box *p = &b; pthread_cond_destroy(&p->cond); pthread_cond_init(&p->cond, NULL); \
             pthread_cond_destroy(&p->cond);",
        ],
    );
    // A new object each time, before anybody has it.
    let allocated = "struct box *p; for (i = 0; i < 2; i++) { p = malloc(sizeof(struct box)); \
                     pthread_cond_init(&p->cond, NULL); pthread_cond_destroy(&p->cond); }";
    let found = sites(&census("", allocated), "destroy", "test_case");
    assert_eq!(found, [ADMITTED]);
}

/// The two destroys stand in functions the root calls.
#[test]
fn a_function_that_destroys_again_is_refused() {
    let functions = [
        (
            "kill_too",
            "{ unlink(\"x\"); pthread_cond_destroy(&b->cond); }",
        ),
        ("both", "{ kill(b); kill_too(b); }"),
        ("renew", "{ make(b); kill(b); }"),
        ("maybe", "{ if (b->done) { return; } make(b); }"),
    ];
    let within = |function: &str, body: &str| {
        // A caller nothing calls would count too, so only what runs is there.
        let mut code = HELPERS.to_owned();
        for (name, text) in functions {
            if body.contains(&format!("{name}(")) || (name == "kill_too" && body.contains("both("))
            {
                code.push_str(&format!("static void {name}(struct box *b) {text}\n"));
            }
        }
        let body = format!("struct box b; {INIT} {SPAWN} {WAIT} {JOINED} {body}");
        sites(&census(&code, &body), "destroy", function)
    };
    for body in [
        "kill(&b);",
        "kill(&b); make(&b); kill(&b);",
        "for (i = 0; i < 2; i++) { make(&b); kill(&b); }",
        "renew(&b); renew(&b);",
        "if (ret) { kill(&b); } else { kill(&b); }",
    ] {
        assert_eq!(within("kill", body), [ADMITTED], "{body}");
    }
    for body in [
        "kill(&b); kill(&b);",
        "for (i = 0; i < 2; i++) { kill(&b); }",
        "both(&b); kill(&b);",
        "kill(&b); maybe(&b); kill(&b);",
        "kill(&b); if (ret) { make(&b); } kill(&b);",
        "kill_too(&b); kill(&b);",
    ] {
        assert_eq!(within("kill", body), [REFUSED], "{body}");
    }
    assert_eq!(within("kill", "both(&b);"), [ADMITTED]);
    assert_eq!(within("kill_too", "both(&b);"), [REFUSED]);
    assert_eq!(
        within(
            "test_case",
            "kill(&b); DESTROY".replace("DESTROY", DESTROY).as_str()
        ),
        [REFUSED]
    );
}

/// A destroy by a thread, or by code whose place on the path is not read.
#[test]
fn a_destroy_in_no_known_order_reaches_every_other() {
    let exists = |code: &str, body: &str, function: &str| {
        let body = format!("struct box b; {INIT} {body}")
            .replace("DESTROY", DESTROY)
            .replace("INIT", INIT);
        sites(
            &census(&format!("{HELPERS}{code}"), &body),
            "destroy",
            function,
        )
        .into_iter()
        .map(|(exists, _)| exists)
        .collect::<Vec<_>>()
    };
    let reaper = "static void reaper(void *data) { kill(data); }\n";
    let reap = "mk_utils_worker_spawn(reaper, &b, &tid);";
    assert_eq!(exists(reaper, reap, "kill"), [true]);
    assert_eq!(
        exists(reaper, &format!("{reap} DESTROY"), "test_case"),
        [false]
    );
    assert_eq!(
        exists(reaper, &format!("{reap} INIT DESTROY"), "test_case"),
        [false]
    );
    assert_eq!(exists(reaper, &format!("DESTROY {reap}"), "kill"), [false]);
    assert_eq!(
        exists(reaper, &format!("DESTROY INIT {reap}"), "kill"),
        [true]
    );
    assert_eq!(exists(reaper, &format!("{reap} {reap}"), "kill"), [false]);
    let starter = format!(
        "{reaper}static void begin_reaper(struct box *b) {{ pthread_t t; \
         mk_utils_worker_spawn(reaper, b, &t); }}\n"
    );
    assert_eq!(
        exists(&starter, "begin_reaper(&b); DESTROY", "test_case"),
        [false]
    );

    // A function that leaves a new condvar destroys nothing for its caller.
    let renew = |rest: &str| {
        format!(
            "static void renew(struct engine *e) {{ struct box *p = e->data; \
             pthread_cond_destroy(&p->cond); {rest} }}\n"
        )
    };
    for (rest, expected) in [
        ("pthread_cond_init(&p->cond, NULL);", true),
        ("make(p);", true),
        ("if (e->data) { pthread_cond_init(&p->cond, NULL); }", false),
        ("p = other; pthread_cond_init(&p->cond, NULL);", false),
        ("p = other, pthread_cond_init(&p->cond, NULL);", false),
        ("pthread_cond_init(&p->other, NULL);", false),
        ("", false),
    ] {
        let code = renew(rest);
        for body in [
            "renew(&e); renew(&e);",
            "for (i = 0; i < 2; i++) { renew(&e); }",
        ] {
            assert_eq!(exists(&code, body, "renew"), [expected], "{rest} {body}");
        }
        assert_eq!(
            exists(&code, "renew(&e); DESTROY", "test_case"),
            [expected],
            "{rest}"
        );
    }

    // Called through a pointer, or by nothing that is read.
    let hook = "static void hook(struct box *b) { pthread_cond_destroy(&b->cond); }\n\
                void (*table)(struct box *) = hook;\n";
    assert_eq!(exists(hook, "", "hook"), [false]);
    assert_eq!(exists(hook, "DESTROY", "test_case"), [true]);
    assert_eq!(
        exists(hook, "struct box *p = &b; table(p); DESTROY", "test_case"),
        [false]
    );
    assert_eq!(
        exists(hook, "start_something(); DESTROY", "test_case"),
        [false]
    );
    assert_eq!(
        exists("", "start_something(&b); DESTROY", "test_case"),
        [false]
    );
    assert_eq!(
        exists("", "start_something(&b); INIT DESTROY", "test_case"),
        [true]
    );
    let library = "void close_a(struct box *b) { pthread_cond_destroy(&b->cond); }\n";
    let more = "void close_b(struct box *b) { pthread_cond_destroy(&b->cond); }\n";
    let closed = |code: &str| sites(&census(code, "struct box b;"), "destroy", "close_a")[0].0;
    assert!(closed(library));
    assert!(!closed(&format!("{library}{more}")));
    // Bodies, macros and included code the reader does not follow.
    for (code, body) in [
        (
            "static void jump(struct box *b) { goto out; out: kill(b); }\n",
            "jump(&b); DESTROY",
        ),
        (
            "#define KILL(x) pthread_cond_destroy(&(x)->cond)\n",
            "KILL(&b); DESTROY",
        ),
        ("#define KILL(x) kill(x)\n", "KILL(&b); DESTROY"),
        (
            "#define pthread_cond_init(a, b) 0\n",
            "DESTROY INIT DESTROY",
        ),
        ("#define make(b) 0\n", "DESTROY make(&b); DESTROY"),
        ("", "\n#include \"kill.inc\"\nDESTROY"),
        (
            "static void load(void) {\n#include \"kill.inc\"\n}\n",
            "load(); DESTROY",
        ),
        (
            "static void load(void) {\n#include \"kill.inc\"\n}\n\
          static void more(void) { load(); }\n",
            "more(); DESTROY",
        ),
        (
            "#define KILL_B pthread_cond_destroy(&b.cond)\n",
            "KILL_B; DESTROY",
        ),
        (
            "#define KILL_B() pthread_cond_destroy(&b.cond)\n",
            "KILL_B(); DESTROY",
        ),
        ("#define KILL_B() kill(&b)\n", "KILL_B(); DESTROY"),
    ] {
        assert_eq!(
            exists(code, body, "test_case").last(),
            Some(&false),
            "{code}{body}"
        );
    }
    let twice = "#define TWICE(x) x; x\n";
    assert_eq!(
        exists(twice, "TWICE(pthread_cond_destroy(&b.cond));", "test_case"),
        [false]
    );
}

/// The other uses: a wait or a signal that a destroy reaches.
#[test]
fn a_use_after_a_destroy_is_refused() {
    let waits = |body: &str| {
        let body = format!("struct box b; {INIT} {body}")
            .replace("DESTROY", DESTROY)
            .replace("INIT", INIT);
        sites(&census(HELPERS, &body), "wait", "waiter")
    };
    for body in [
        "DESTROY waiter(&b);",
        "kill(&b); waiter(&b);",
        "if (ret) { DESTROY } waiter(&b);",
        "for (i = 0; i < 2; i++) { waiter(&b); DESTROY }",
        "DESTROY mk_utils_worker_spawn(late, &b, &two);",
        // CONDVAR-USE-AFTER-UNSEEN-DESTROY: an unread call handed `&b` may
        // destroy its condvar.
        "start_something(&b); waiter(&b);",
    ] {
        assert_eq!(waits(body), [REFUSED], "{body}");
    }
    for body in [
        "waiter(&b); DESTROY",
        "DESTROY INIT waiter(&b);",
        "for (i = 0; i < 2; i++) { INIT waiter(&b); DESTROY }",
        "DESTROY make(&b); mk_utils_worker_spawn(late, &b, &two);",
    ] {
        assert_eq!(waits(body), [ADMITTED], "{body}");
    }
    // A thread's destroy is decided there, however the thread is started.
    let starter = format!(
        "{HELPERS}static void reaper(void *data) {{ kill(data); }}\n\
         static void begin_reaper(struct box *b) {{ pthread_t t; \
         mk_utils_worker_spawn(reaper, b, &t); }}\n"
    );
    let found = census(
        &starter,
        &format!("struct box b; {INIT} begin_reaper(&b); waiter(&b);"),
    );
    assert_eq!(sites(&found, "wait", "waiter"), [ADMITTED]);
    assert_eq!(sites(&found, "destroy", "kill")[0].1, "unresolved");
    let signals = |body: &str| {
        sites(
            &census("", &format!("struct box b; {INIT} {body}")),
            "signal",
            "publish",
        )
    };
    assert_eq!(signals(SPAWN), [ADMITTED]);
    assert_eq!(signals(&format!("{DESTROY} {SPAWN}")), [REFUSED]);
    assert_eq!(signals(&format!("{DESTROY} {INIT} {SPAWN}")), [ADMITTED]);
}

/// Card CONDVAR-USE-AFTER-UNSEEN-DESTROY: a wait, signal or broadcast after an
/// unread call that can reach the condvar, or in a function whose callers are
/// not all read when the condvar is not an unescaped local, is refused; an
/// unescaped local condvar whose address was never passed to unread code stays
/// admitted.
#[test]
fn a_use_after_an_unseen_destroy_is_refused() {
    let waits = |code: &str, body: &str| {
        let body = format!("struct box b; {INIT} {body}").replace("INIT", INIT);
        sites(&census(code, &body), "wait", "waiter")
    };
    // Soundness refusal controls (even with no `pthread_cond_destroy` in the
    // read files).
    for (code, body) in [
        ("", "start_something(&b); waiter(&b);"),
        (HELPERS, "start_something(&b); waiter(&b);"),
        ("", "struct box *p = &b; start_something(p); waiter(&b);"),
        ("", "start_something(&b.cond); waiter(&b);"),
        ("", "void *vp = &b; start_something(vp); waiter(&b);"),
        ("", "if (ret) { start_something(&b); } waiter(&b);"),
        (
            "",
            "for (i = 0; i < 2; i++) { waiter(&b); start_something(&b); }",
        ),
        (
            "static void wrap(struct box *p) { start_something(p); }\n",
            "wrap(&b); waiter(&b);",
        ),
        // Escaped local object followed by an unread call with no arguments.
        ("", "e.data = &b; start_something(); waiter(&b);"),
        (
            "",
            "struct box *p = &b; e.data = p; start_something(); waiter(&b);",
        ),
        (
            "static void publish_it(struct engine *o, struct box *p) { o->data = p; }\n",
            "publish_it(&e, &b); start_something(); waiter(&b);",
        ),
        // Re-init after an unread call does not un-escape the object.
        (
            "",
            "start_something(&b); INIT start_something(); waiter(&b);",
        ),
        // Indirect calls, `#include`, and non-inert macros.
        ("void (*table)(struct box *);\n", "table(&b); waiter(&b);"),
        ("void (*cb)(void);\n", "e.data = &b; cb(); waiter(&b);"),
        ("void (*cb)(void);\n", "e.data = &b; (*cb)(); waiter(&b);"),
        ("", "\n#include \"kill.inc\"\nwaiter(&b);"),
        (
            "#define KILL_B pthread_cond_destroy(&b.cond)\n",
            "KILL_B; waiter(&b);",
        ),
    ] {
        assert_eq!(waits(code, body), [REFUSED], "{code}{body}");
    }

    // Signal after an unread call reaching `&b` or an escaped `b`.
    for body in [
        format!("start_something(&b); {SPAWN}"),
        format!("e.data = &b; start_something(); {SPAWN}"),
    ] {
        let found = census("", &format!("struct box b; {INIT} {body}"));
        assert_eq!(sites(&found, "signal", "publish"), [REFUSED], "{body}");
    }

    // Broadcast after an unread call records `destroyed_before`; an unescaped
    // local after an unrelated unread call does not.
    let broadcast_destroyed = |body: &str| {
        let found = census(
            "",
            &format!(
                "struct box b; {INIT} {body} pthread_mutex_lock(&b.mutex); \
                 pthread_cond_broadcast(&b.cond); pthread_mutex_unlock(&b.mutex);"
            ),
        );
        found
            .reading
            .sites
            .iter()
            .find(|site| {
                matches!(&site.site, ReadSite::Signal(s) if s.broadcast)
                    && site.function.rsplit("::").next() == Some("test_case")
            })
            .expect("broadcast site")
            .destroyed_before
            .is_some()
    };
    assert!(broadcast_destroyed("start_something(&b);"));
    assert!(broadcast_destroyed("e.data = &b; start_something();"));
    assert!(!broadcast_destroyed("start_something();"));

    // File-scope / global condvar followed by an unread call.
    let global_init = "static struct box g = { .cond = PTHREAD_COND_INITIALIZER };\n";
    let found = census(global_init, "start_something(); waiter(&g);");
    assert_eq!(sites(&found, "wait", "waiter"), [REFUSED]);

    // Use in a function whose callers are not all read (external non-root or
    // address-taken) on a parameter or global condvar is refused.
    let public_wait = "void public_waiter(struct box *b) { waiter(b); }\n";
    assert_eq!(sites(&census(public_wait, ""), "wait", "waiter"), [REFUSED]);
    let public_global = "static struct box g = { .cond = PTHREAD_COND_INITIALIZER };\n\
                         void public_global_wait(void) {\n\
                             pthread_mutex_lock(&g.mutex);\n\
                             while (!g.done) { pthread_cond_wait(&g.cond, &g.mutex); }\n\
                             pthread_mutex_unlock(&g.mutex);\n\
                         }\n";
    assert_eq!(
        sites(&census(public_global, ""), "wait", "public_global_wait"),
        [REFUSED]
    );
    let hook_wait = "static void hook_waiter(struct box *b) { waiter(b); }\n\
                     void (*table)(struct box *) = hook_waiter;\n";
    assert_eq!(sites(&census(hook_wait, ""), "wait", "waiter"), [REFUSED]);
    let public_sig = "void public_signal(struct box *b) {\n\
                          pthread_mutex_lock(&b->mutex);\n\
                          b->done = 1;\n\
                          pthread_cond_signal(&b->cond);\n\
                          pthread_mutex_unlock(&b->mutex);\n\
                      }\n";
    assert_eq!(
        sites(&census(public_sig, ""), "signal", "public_signal"),
        [REFUSED]
    );

    // Precision controls: unescaped local condvars whose address was never
    // passed to unread code, known roles/allocators/deallocators, recovery via
    // re-init, and local condvars inside functions with unread callers stay
    // admitted.
    for (code, body) in [
        ("", "start_something(); waiter(&b);"),
        (HELPERS, "start_something(); waiter(&b);"),
        ("", "start_something(i); waiter(&b);"),
        (
            "",
            "struct box other; pthread_cond_init(&other.cond, NULL); \
             start_something(&other); waiter(&b);",
        ),
        (
            "static void wrap_unrelated(void) { start_something(); }\n",
            "wrap_unrelated(); waiter(&b);",
        ),
        (
            "static void look(struct box *p) { (void) p; }\n",
            "look(&b); start_something(); waiter(&b);",
        ),
        ("", "struct box *p = &b; start_something(); waiter(p);"),
        ("", "void *buf = malloc(16); free(buf); waiter(&b);"),
        (
            "",
            "struct box *p = malloc(sizeof(struct box)); free(p); waiter(&b);",
        ),
        (
            "",
            "e.data = &b; void *buf = malloc(16); free(buf); waiter(&b);",
        ),
        ("", "e.data = &b; waiter(&b);"),
        ("", "start_something(&b); INIT waiter(&b);"),
        (HELPERS, "start_something(&b); make(&b); waiter(&b);"),
    ] {
        assert_eq!(waits(code, body), [ADMITTED], "{code}{body}");
    }
    let public_local = "void public_local_wait(void) {\n\
                            struct box local;\n\
                            pthread_cond_init(&local.cond, NULL);\n\
                            waiter(&local);\n\
                        }\n";
    assert_eq!(
        sites(&census(public_local, ""), "wait", "waiter"),
        [ADMITTED]
    );
    let public_reinit = "void public_reinit_wait(struct box *b) {\n\
                             pthread_cond_init(&b->cond, NULL);\n\
                             waiter(b);\n\
                         }\n";
    assert_eq!(
        sites(&census(public_reinit, ""), "wait", "waiter"),
        [ADMITTED]
    );
}

/// Card CONDVAR-NEW-OBJECT-THROUGH-OUT-PARAMETER: a callee that allocates and
/// initialises a fresh object and stores it into `*out_param` (or returns it
/// directly) on all success paths clears any earlier destroy on the caller's
/// target pointer after the call succeeds. It stays strictly fail-closed when
/// the callee may store/return an old/existing/global/parameter object, may
/// leave `*out_param` untouched on a branch, or fails to initialise the condvar
/// before storing/returning, or when the caller does not check success.
#[test]
fn a_fresh_object_through_out_parameter_or_return_clears_earlier_destroy() {
    let start_out = r#"
static int start_rt(struct box **out_rt)
{
    struct box *rt = flb_calloc(1, sizeof(struct box));
    if (!rt) {
        return -1;
    }
    if (pthread_cond_init(&rt->cond, NULL) != 0) {
        flb_free(rt);
        return -1;
    }
    if (next(0) > 10) {
        pthread_cond_destroy(&rt->cond);
        flb_free(rt);
        return -1;
    }
    *out_rt = rt;
    return 0;
}
static int start_rt_retvar(struct box **out_rt)
{
    int rc = -1;
    struct box *rt = malloc(sizeof(struct box));
    if (!rt) {
        return rc;
    }
    if (pthread_cond_init(&rt->cond, NULL) != 0) {
        free(rt);
        return rc;
    }
    *out_rt = rt;
    rc = 0;
    return rc;
}
static void start_rt_void(struct box **out_rt)
{
    struct box *rt = calloc(1, sizeof(struct box));
    if (!rt) {
        exit(1);
    }
    if (pthread_cond_init(&rt->cond, NULL) != 0) {
        free(rt);
        exit(1);
    }
    *out_rt = rt;
}
static int start_rt_wrapper(struct box **out_rt)
{
    struct box *rt = NULL;
    if (start_rt(&rt) != 0) {
        return -1;
    }
    *out_rt = rt;
    return 0;
}
static struct box *create_rt(void)
{
    struct box *rt = flb_calloc(1, sizeof(struct box));
    if (!rt) {
        return NULL;
    }
    if (pthread_cond_init(&rt->cond, NULL) != 0) {
        flb_free(rt);
        return NULL;
    }
    if (next(0) > 10) {
        pthread_cond_destroy(&rt->cond);
        flb_free(rt);
        return NULL;
    }
    return rt;
}
static struct box *create_rt_or_exit(void)
{
    struct box *rt = malloc(sizeof(struct box));
    if (!rt) {
        exit(1);
    }
    pthread_cond_init(&rt->cond, NULL);
    return rt;
}
"#;
    let helpers = format!("{HELPERS}{start_out}");
    let waits = |code: &str, body: &str| {
        let body = format!("struct box b; {INIT} {body}");
        sites(&census(code, &body), "wait", "waiter")
    };

    // Positive Discharged controls: out-parameter and direct return on success.
    for body in [
        "struct box *p = &b; kill(p); if (start_rt(&p) != 0) { return; } waiter(p);",
        "struct box *p = &b; kill(p); ret = start_rt(&p); if (ret != 0) { return; } waiter(p);",
        "struct box *p = &b; kill(p); if (start_rt(&p) == 0) { waiter(p); }",
        "struct box *p = &b; kill(p); if (!start_rt(&p)) { waiter(p); }",
        "struct box *p = &b; kill(p); if (start_rt_retvar(&p) != 0) { return; } waiter(p);",
        "struct box *p = &b; kill(p); start_rt_void(&p); waiter(p);",
        "struct box *p = &b; kill(p); if (start_rt_wrapper(&p) != 0) { return; } waiter(p);",
        "struct box *p = NULL; for (i = 0; i < 2; i++) { if (start_rt(&p) != 0) { return; } \
         waiter(p); kill(p); }",
        "struct box *p = &b; kill(p); p = create_rt(); if (!p) { return; } waiter(p);",
        "struct box *p = &b; kill(p); if ((p = create_rt()) != NULL) { waiter(p); }",
        "struct box *p = &b; kill(p); p = create_rt_or_exit(); waiter(p);",
        "struct box *p = NULL; for (i = 0; i < 2; i++) { p = create_rt(); if (!p) { return; } \
         waiter(p); kill(p); }",
    ] {
        assert_eq!(waits(&helpers, body), [ADMITTED], "{body}");
    }

    // Signal after earlier destroy + fresh object via out-parameter.
    let signal_body = format!(
        "struct box b; {INIT} struct box *p = &b; kill(p); \
         if (start_rt(&p) != 0) {{ return; }} \
         mk_utils_worker_spawn(publish, p, &tid);"
    );
    assert_eq!(
        sites(&census(&helpers, &signal_body), "signal", "publish"),
        [ADMITTED]
    );

    // Destroy of a fresh object from out-parameter / direct return in a loop:
    // existence_verdict admits (no earlier destroy reaches the new object).
    let destroy_exists = |code: &str, body: &str| {
        sites(&census(code, body), "destroy", "test_case")
            .into_iter()
            .map(|(exists, _)| exists)
            .collect::<Vec<_>>()
    };
    let destroy_loop = "struct box *p = NULL; \
                        for (i = 0; i < 2; i++) { \
                            if (start_rt(&p) != 0) { return; } \
                            pthread_cond_destroy(&p->cond); \
                        }";
    assert_eq!(destroy_exists(&helpers, destroy_loop), [true]);
    let destroy_ret_loop = "struct box *p = NULL; \
                            for (i = 0; i < 2; i++) { \
                                p = create_rt(); \
                                if (!p) { return; } \
                                pthread_cond_destroy(&p->cond); \
                            }";
    assert_eq!(destroy_exists(&helpers, destroy_ret_loop), [true]);

    // Negative fail-closed Unresolved controls: caller errors or aliasing.
    for body in [
        // Unchecked return value of fallible out-parameter callee.
        "struct box *p = &b; kill(p); start_rt(&p); waiter(p);",
        // Used on error arm (`!= 0`).
        "struct box *p = &b; kill(p); if (start_rt(&p) != 0) { waiter(p); }",
        // Unchecked nullable direct return.
        "struct box *p = &b; kill(p); p = create_rt(); waiter(p);",
        // Used on NULL arm.
        "struct box *p = &b; kill(p); p = create_rt(); if (!p) { waiter(p); }",
        // Another pointer `q` still pointing to the destroyed object is NOT cleared.
        "struct box *p = &b; struct box *q = &b; kill(p); \
         if (start_rt(&p) != 0) { return; } waiter(q);",
        // Target pointer overwritten between call and status check.
        "struct box *p = &b; kill(p); ret = start_rt(&p); p = &b; \
         if (ret != 0) { return; } waiter(p);",
        // Return code overwritten between call and status check.
        "struct box *p = &b; kill(p); ret = start_rt(&p); ret = 0; \
         if (ret != 0) { return; } waiter(p);",
    ] {
        assert_eq!(waits(&helpers, body), [REFUSED], "{body}");
    }

    // Negative fail-closed Unresolved controls: bad callees.
    let bad_callees = [
        // Stores a global object instead of a freshly allocated one.
        (
            "static struct box g;\n\
             static int bad(struct box **out_rt) { *out_rt = &g; return 0; }\n",
            "struct box *p = &b; kill(p); if (bad(&p) != 0) { return; } waiter(p);",
        ),
        // Stores a parameter (existing object).
        (
            "static int bad(struct box *old, struct box **out_rt) { *out_rt = old; return 0; }\n",
            "struct box *p = &b; kill(p); if (bad(&b, &p) != 0) { return; } waiter(p);",
        ),
        // May store either fresh or existing parameter object.
        (
            "static int bad(struct box *old, struct box **out_rt, int flag) {\n\
                 struct box *rt;\n\
                 if (flag) { rt = old; } else { rt = calloc(1, sizeof(struct box)); }\n\
                 if (!rt) { return -1; }\n\
                 pthread_cond_init(&rt->cond, NULL);\n\
                 *out_rt = rt;\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&b, &p, i) != 0) { return; } waiter(p);",
        ),
        // May leave `*out_rt` untouched on a success branch.
        (
            "static int bad(struct box **out_rt, int flag) {\n\
                 if (flag) { return 0; }\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return -1; }\n\
                 pthread_cond_init(&rt->cond, NULL);\n\
                 *out_rt = rt;\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&p, i) != 0) { return; } waiter(p);",
        ),
        // Void callee that only writes `*out_rt` on one branch.
        (
            "static void bad(struct box **out_rt, int flag) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { exit(1); }\n\
                 pthread_cond_init(&rt->cond, NULL);\n\
                 if (flag) { *out_rt = rt; }\n\
             }\n",
            "struct box *p = &b; kill(p); bad(&p, i); waiter(p);",
        ),
        // Allocates a fresh object but fails to initialise the condvar before storing.
        (
            "static int bad(struct box **out_rt) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return -1; }\n\
                 *out_rt = rt;\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&p) != 0) { return; } waiter(p);",
        ),
        // Only initialises the condvar on one branch before storing.
        (
            "static int bad(struct box **out_rt, int flag) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return -1; }\n\
                 if (flag) { pthread_cond_init(&rt->cond, NULL); }\n\
                 *out_rt = rt;\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&p, i) != 0) { return; } waiter(p);",
        ),
        // Stores even when `pthread_cond_init` returned nonzero.
        (
            "static int bad(struct box **out_rt) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return -1; }\n\
                 if (pthread_cond_init(&rt->cond, NULL) != 0) { *out_rt = rt; return 0; }\n\
                 *out_rt = rt;\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&p) != 0) { return; } waiter(p);",
        ),
        // Destroys the condvar after storing into `*out_rt`.
        (
            "static int bad(struct box **out_rt) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return -1; }\n\
                 pthread_cond_init(&rt->cond, NULL);\n\
                 *out_rt = rt;\n\
                 pthread_cond_destroy(&rt->cond);\n\
                 return 0;\n\
             }\n",
            "struct box *p = &b; kill(p); if (bad(&p) != 0) { return; } waiter(p);",
        ),
        // Direct return of an existing parameter object on one branch.
        (
            "static struct box *bad(struct box *old, int flag) {\n\
                 if (flag) { return old; }\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return NULL; }\n\
                 pthread_cond_init(&rt->cond, NULL);\n\
                 return rt;\n\
             }\n",
            "struct box *p = &b; kill(p); p = bad(&b, i); if (!p) { return; } waiter(p);",
        ),
        // Direct return of a global object.
        (
            "static struct box g;\n\
             static struct box *bad(void) { pthread_cond_init(&g.cond, NULL); return &g; }\n",
            "struct box *p = &b; kill(p); p = bad(); if (!p) { return; } waiter(p);",
        ),
        // Direct return of a fresh object without initialising the condvar.
        (
            "static struct box *bad(void) {\n\
                 struct box *rt = calloc(1, sizeof(struct box));\n\
                 if (!rt) { return NULL; }\n\
                 return rt;\n\
             }\n",
            "struct box *p = &b; kill(p); p = bad(); if (!p) { return; } waiter(p);",
        ),
    ];
    for (bad_code, body) in bad_callees {
        let code = format!("{HELPERS}{bad_code}");
        assert_eq!(waits(&code, body), [REFUSED], "{bad_code}{body}");
    }
}

/// Each test root runs in a process of its own.
#[test]
fn one_test_root_destroys_nothing_for_another() {
    let body = format!("struct box b; {INIT} {SPAWN} {WAIT} {JOINED} kill(&b);");
    let one = signalled(HELPERS, SECTION, &body);
    let two = one
        .replace(
            "\nTEST_LIST",
            "\nvoid test_too(void)\n{ struct engine e; struct box b; \
             pthread_cond_init(&b.cond, NULL); e.data = &b; kill(&b); }\nTEST_LIST",
        )
        .replace(
            "{ \"case\", test_case },",
            "{ \"case\", test_case },\n    { \"too\", test_too },",
        );
    assert_ne!(one, two);
    let found = sites(&read(&[("/a/one.c", two)]), "destroy", "kill");
    assert_eq!(found, [ADMITTED]);
}
