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
    ] {
        assert_eq!(waits(body), [REFUSED], "{body}");
    }
    for body in [
        "waiter(&b); DESTROY",
        "DESTROY INIT waiter(&b);",
        "for (i = 0; i < 2; i++) { INIT waiter(&b); DESTROY }",
        "DESTROY make(&b); mk_utils_worker_spawn(late, &b, &two);",
        // CONDVAR-USE-AFTER-UNSEEN-DESTROY: a destroy that is not read is not
        // counted for a wait.
        "start_something(&b); waiter(&b);",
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
