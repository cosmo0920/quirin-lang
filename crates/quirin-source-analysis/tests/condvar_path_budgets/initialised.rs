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

//! Card CONDVAR-NEVER-INITIALISED: a condvar is used only once it was
//! initialised (`QCore.CondvarJoin`, section `Initialisation`). A
//! `pthread_cond_destroy`, wait or signal that an object with no condvar in it
//! may reach is not admitted; one that an `init`, or a static initialiser, comes
//! before on every path still is.

use std::collections::BTreeSet;

use qcore_c_gateway::condvar_census::ReadSite;
use qcore_core::condvar_join::initialisation_verdict;
use quirin_source_analysis::condvar_join_census::Census;

use super::remaining::{DESTROY, INIT, SECTION, SPAWN, WAIT, signalled};
use super::retention::read;
use super::verdict_name;

const ADMITTED: (bool, &str) = (true, "discharged");
const REFUSED: (bool, &str) = (false, "unresolved");

/// Whether each use of `kind` in `function` is of a condvar that was
/// initialised, and its whole verdict, in source order.
fn sites(census: &Census, kind: &str, function: &str) -> Vec<(bool, &'static str)> {
    let here = |name: &str| name.rsplit("::").next() == Some(function);
    let initialised = census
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
            is == kind && here(&site.function)
        })
        .map(|site| initialisation_verdict(site.uninitialised.as_deref()).admits());
    let verdicts = census
        .sites
        .iter()
        .filter(|site| site.kind == kind && here(&site.function))
        .map(|site| verdict_name(&site.verdict));
    let found: Vec<_> = initialised.zip(verdicts).collect();
    for (initialised, verdict) in &found {
        assert!(*initialised || *verdict != "discharged");
    }
    found
}

/// Functions that make a box and its condvar, or do not.
const HELPERS: &str = "\
static void make(struct box *b) { pthread_cond_init(&b->cond, NULL); }
static void maybe(struct box *b) { if (b->done) { return; } make(b); }
static int checked(struct box *b)
{ int r; r = pthread_cond_init(&b->cond, NULL); if (r != 0) { return -1; } return 0; }
static int direct(struct box *b)
{ if (pthread_cond_init(&b->cond, NULL)) { return -1; } return 0; }
static int passed(struct box *b) { return pthread_cond_init(&b->cond, NULL); }
static void other(struct box *b) { struct box *p = b; p = p->next; pthread_cond_init(&p->cond, NULL); }
static struct box *bare(void) { struct box *p = malloc(sizeof(struct box)); return p; }
static struct box *fresh(void)
{ struct box *p = bare(); if (!p) { return NULL; } make(p); return p; }
static struct box *direct_new(void) { return calloc(1, sizeof(struct box)); }
static struct box *late_new(struct engine *e)
{ struct box *p = malloc(sizeof(*p)); e->data = p; make(p); return p; }
static void out(struct box **slot, int raw)
{ struct box *p = malloc(sizeof(struct box)); if (!raw) { make(p); } *slot = p; }
static void out_ready(struct box **slot)
{ struct box *p = malloc(sizeof(struct box)); if (p == NULL) { return; } make(p); *slot = p; }
static void *raw_new(int size) { void *v = malloc(size); return v; }
static void keep(struct engine *e, struct box *b) { e->data = b; }
static void drop(struct engine *e)
{ struct box *p = malloc(sizeof(struct box)); e->data = p; p = NULL; }
static int look(struct box *b) { return b != NULL && b->done; }
static void kill(struct box *b) { unlink(\"x\"); pthread_cond_destroy(&b->cond); }
";

/// The fixtures' program, with a `next` in the box and only the helpers the
/// body reaches: one nothing calls would add its own objects.
fn program(code: &str, body: &str) -> String {
    let mut helpers = String::new();
    let mut text = format!("{code}{body}");
    let list: Vec<&str> = HELPERS.split("\nstatic ").collect();
    for helper in list.iter().rev() {
        let helper = helper.trim_start_matches("static ");
        let name = helper
            .split('(')
            .next()
            .and_then(|head| head.split([' ', '*']).next_back());
        let name = name.expect("a name");
        let calls = |text: &str| {
            text.match_indices(&format!("{name}("))
                .any(|(at, _)| !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        };
        if calls(&text) {
            helpers = format!("static {helper}\n{helpers}");
            text.push_str(helper);
        }
    }
    signalled(&format!("{helpers}{code}"), SECTION, body).replace(
        "    int done;\n",
        "    int done;\n    int started;\n    struct box *next;\n",
    )
}

fn census(code: &str, body: &str) -> Census {
    let body = body
        .replace("INITIALIZER", "@")
        .replace("DESTROY", DESTROY)
        .replace("INIT", INIT)
        .replace('@', "INITIALIZER")
        .replace("FINISH", &format!("{SPAWN} {WAIT} {DESTROY}"));
    read(&[("/a/one.c", program(code, &body))])
}

/// The last destroy in the root.
fn last(code: &str, body: &str) -> (bool, &'static str) {
    let found = census(code, body);
    *sites(&found, "destroy", "test_case")
        .last()
        .expect("a destroy")
}

/// Every last destroy is of a condvar that may not be there, and not admitted.
fn assert_refused(code: &str, bodies: &[&str]) {
    for body in bodies {
        let (initialised, verdict) = last(code, body);
        assert!(!initialised && verdict != "discharged", "{code}\n{body}");
    }
}

fn assert_admitted(bodies: &[&str]) {
    for body in bodies {
        assert_eq!(last("", body), ADMITTED, "{body}");
    }
}

/// Whether the one use of `p`'s condvar in `body` is of an initialised one.
fn made(code: &str, body: &str) -> bool {
    last(
        code,
        &format!("struct box *p; {body} pthread_cond_destroy(&p->cond);"),
    )
    .0
}

fn assert_made(expected: bool, code: &str, bodies: &[&str]) {
    for body in bodies {
        assert_eq!(made(code, body), expected, "{code}\n{body}");
    }
}

/// One row of the `initialisation_control` table: a box of `origin`, with an
/// `init` placed by `placed`, is destroyed, waited on and signalled. Whether
/// each use is of a condvar that was made.
pub(super) fn initialisation_control(origin: &str, placed: &str) -> &'static str {
    let object = match origin {
        "declared" => "struct box b; p = &b;",
        "initialiser" => "struct box b = { .cond = PTHREAD_COND_INITIALIZER }; p = &b;",
        "allocated" => "p = malloc(sizeof(struct box)); if (!p) { return; }",
        "foundMade" => "struct box b; INIT e.data = &b; p = e.data;",
        "foundRaw" => "struct box b; e.data = &b; p = e.data;",
        other => panic!("unknown origin {other}"),
    };
    let call = "pthread_cond_init(&p->cond, NULL)";
    let (before, after) = match placed {
        "absent" => (String::new(), String::new()),
        "before" => (format!("{call};"), String::new()),
        "oneArm" => (format!("if (i) {{ {call}; }}"), String::new()),
        "bothArms" => (
            format!("if (i) {{ {call}; }} else {{ {call}; }}"),
            String::new(),
        ),
        "mayNotRun" => (
            format!("for (i = 0; i < ret; i++) {{ {call}; }}"),
            String::new(),
        ),
        "failureReturns" => (format!("if ({call} != 0) {{ return; }}"), String::new()),
        "failureGoesOn" => (format!("if ({call} != 0) {{ i = 1; }}"), String::new()),
        "inHelper" => ("make(p);".to_owned(), String::new()),
        "otherObject" => (
            "struct box c; pthread_cond_init(&c.cond, NULL);".to_owned(),
            String::new(),
        ),
        "after" => (String::new(), format!("{call};")),
        other => panic!("unknown place {other}"),
    };
    let mut verdicts = BTreeSet::new();
    for (kind, text) in [
        ("destroy", "pthread_cond_destroy(&p->cond);"),
        (
            "wait",
            "pthread_mutex_lock(&p->mutex); while (!p->done) { \
             pthread_cond_wait(&p->cond, &p->mutex); } pthread_mutex_unlock(&p->mutex);",
        ),
        (
            "signal",
            "pthread_mutex_lock(&p->mutex); p->done = 1; pthread_cond_signal(&p->cond); \
             pthread_mutex_unlock(&p->mutex);",
        ),
    ] {
        let found = census(
            "",
            &format!("struct box *p; {object} {before} {text} {after}"),
        );
        verdicts.insert(sites(&found, kind, "test_case").last().expect("the use").0);
    }
    match verdicts.into_iter().collect::<Vec<_>>()[..] {
        [true] => "discharged",
        [false] => "unresolved",
        _ => panic!("the uses differ: {origin} {placed}"),
    }
}

/// The failing control of the card, and the ways an `init` is not made. At the
/// base every one of these was admitted.
#[test]
fn a_declared_condvar_no_init_made_is_refused() {
    assert_refused(
        "",
        &[
            "struct box b; FINISH",
            "struct box b = {0}; FINISH",
            "struct box b = { .result = 1 }; FINISH",
            "struct box b; memset(&b, 0, sizeof(b)); FINISH",
            "struct box b; if (i) { INIT } FINISH",
            "struct box b; for (i = 0; i < ret; i++) { INIT } FINISH",
            "struct box b; while (i) { INIT break; } FINISH",
            "struct box b; i && pthread_cond_init(&b.cond, NULL); FINISH",
            "struct box b; (void) sizeof(pthread_cond_init(&b.cond, NULL)); FINISH",
            "struct box b; struct box a; pthread_cond_init(&a.cond, NULL); FINISH",
            "struct box b; maybe(&b); FINISH",
            "struct box b; i ? make(&b) : (void) 0; FINISH",
            "struct box b; other(&b); FINISH",
            "struct box b; start_something(&b); FINISH",
            "struct box b; pthread_cond_init(&b.next->cond, NULL); FINISH",
            "struct box b; struct box *p = e.data; pthread_cond_init(&p->cond, NULL); FINISH",
            "struct box b; struct box *p = &b; p = e.data; pthread_cond_init(&p->cond, NULL); \
             FINISH",
            "struct box b; INIT memset(&b, 0, sizeof(b)); FINISH",
            "struct box b; INIT memset(&b.cond, 0, sizeof(b.cond)); FINISH",
            "struct box b; struct box *p = &b; INIT memcpy(p, e.data, sizeof(*p)); FINISH",
            // The copy of a condvar is none.
            "struct box a; pthread_cond_init(&a.cond, NULL); struct box b = a; FINISH",
            "struct box a; struct box b; pthread_cond_init(&a.cond, NULL); INIT b = a; FINISH",
        ],
    );
    // The `init` comes too late.
    let late = "struct box b; FINISH INIT";
    assert_eq!(last("", late), REFUSED);
    let each = "for (i = 0; i < 2; i++) { struct box a; if (i == 0) \
                { pthread_cond_init(&a.cond, NULL); } pthread_cond_destroy(&a.cond); }";
    assert!(!last("", each).0);
    assert_refused(
        "#define pthread_cond_init(a, b) 0\n",
        &["struct box b; INIT FINISH"],
    );
}

#[test]
fn a_condvar_every_path_initialises_is_admitted() {
    assert_admitted(&[
        "struct box b; INIT FINISH",
        "struct box b = {0}; INIT FINISH",
        "struct box b; (void) pthread_cond_init(&b.cond, NULL); FINISH",
        "struct box b; if (i) { INIT } else { INIT } FINISH",
        "struct box b; if (i) { return; } INIT FINISH",
        "struct box b; struct box *p = &b; pthread_cond_init(&p->cond, NULL); FINISH",
        "struct box b; do { INIT } while (0); FINISH",
        "struct box b; make(&b); FINISH",
        "struct box b; if (look(&b)) { return; } make(&b); FINISH",
        "struct box b; struct box a; INIT FINISH",
        "struct box a; struct box b; e.data = &a; INIT FINISH",
    ]);
    // The zeroing itself hands the box to a call that is not read.
    let zeroed = "struct box b; memset(&b, 0, sizeof(b)); INIT FINISH";
    assert!(last("", zeroed).0);
    let once = "struct box a; struct box b; INIT do { DESTROY b = a; } while (0);";
    assert!(last("", once).0);
    assert!(!last("", &once.replace("(0)", "(i)")).0);
    let each = "for (i = 0; i < 2; i++) { struct box a; pthread_cond_init(&a.cond, NULL); \
                pthread_cond_destroy(&a.cond); }";
    assert!(last("", each).0);
}

/// `= PTHREAD_COND_INITIALIZER`, where it is this condvar's value.
#[test]
fn a_static_initialiser_makes_only_the_condvar_it_names() {
    let made = |code: &str, declaration: &str| last(code, &format!("{declaration} FINISH")).0;
    let good = [
        "struct box b = { .cond = PTHREAD_COND_INITIALIZER };",
        "struct box b = { .mutex = PTHREAD_MUTEX_INITIALIZER, \
         .cond = PTHREAD_COND_INITIALIZER, .done = 0 };",
        "struct box b = { PTHREAD_MUTEX_INITIALIZER, PTHREAD_COND_INITIALIZER, 0 };",
        "struct box a, b = { .cond = PTHREAD_COND_INITIALIZER };",
    ];
    for declaration in good {
        assert!(made("", declaration), "{declaration}");
    }
    let anew = "struct box a; for (i = 0; i < 2; i++) { \
                struct box b = { .cond = PTHREAD_COND_INITIALIZER }; DESTROY b = a; }";
    assert!(last("", anew).0);
    // The whole decision is as before: the token itself is a kept refusal.
    assert_eq!(last("", &format!("{} FINISH", good[0])), ADMITTED);
    for declaration in [
        "struct box b = { .done = PTHREAD_COND_INITIALIZER };",
        "struct box b = { .cond = PTHREAD_COND_INITIALIZER, .cond = {0} };",
        "struct box b = { .next = &(struct box) { .cond = PTHREAD_COND_INITIALIZER } };",
        "struct box b = { 0, .done = 0, PTHREAD_COND_INITIALIZER };",
        "struct box b = { PTHREAD_COND_INITIALIZER, 0 };",
        "struct box b = BOX_INITIALIZER;",
        "struct box b = { .cond = COND };",
        "struct box a = { .cond = PTHREAD_COND_INITIALIZER }; struct box b;",
        "struct box a = { .cond = PTHREAD_COND_INITIALIZER }, b;",
        "struct box b; b = (struct box) { .cond = PTHREAD_COND_INITIALIZER };",
    ] {
        assert!(!made("", declaration), "{declaration}");
    }
    let hidden = "#define PTHREAD_COND_INITIALIZER {0}\n";
    assert!(!made(hidden, good[0]));
    let twice = "#define BOTH 0, 0\n";
    assert!(!made(
        twice,
        "struct box b = { BOTH, PTHREAD_COND_INITIALIZER };"
    ));
    // The order of a struct two files define in two ways is not known.
    let two = "#ifdef OLD\nstruct box { pthread_cond_t cond; pthread_mutex_t mutex; };\n#endif\n";
    assert!(!made(two, good[2]));
    assert!(made(two, good[1]));
    let other = "struct box { pthread_cond_t cond; pthread_mutex_t mutex; int done; };\n";
    let body = format!("{} {DESTROY}", good[2]);
    let first = [
        ("/a/one.c", program("", &body)),
        ("/a/two.c", other.to_owned()),
    ];
    let mut second = first.clone();
    second.reverse();
    for files in [first, second] {
        assert!(!sites(&read(&files), "destroy", "test_case")[0].0);
    }
}

/// Objects with static storage, which start as zeros.
#[test]
fn a_static_object_needs_an_initialiser_too() {
    let ready = "static struct box g = { .cond = PTHREAD_COND_INITIALIZER };\n";
    let zero = "static struct box g;\n";
    assert_made(true, ready, &["p = &g;"]);
    assert_made(
        true,
        "",
        &["static struct box s = { .cond = PTHREAD_COND_INITIALIZER }; p = &s;"],
    );
    assert_made(false, zero, &["p = &g;", "p = &g; e.data = p; p = e.data;"]);
    assert_made(false, "", &["static struct box s; p = &s;"]);
    assert_made(
        false,
        "",
        &["static struct box s; if (i) { make(&s); } p = &s;"],
    );
    assert_made(true, zero, &["p = &g; make(p);"]);
    // The box is only found through memory.
    let table = "static struct box *where = &g;\n";
    assert_made(true, &format!("{ready}{table}"), &["p = where;"]);
    assert_made(
        false,
        &format!("{zero}{table}"),
        &["struct box b; INIT p = where;"],
    );
    assert_made(
        false,
        "static struct box g[2];\n",
        &["struct box b; INIT p = g;", "p = &g[1];"],
    );
    // Two of one name, one of them a local.
    assert_made(false, ready, &["struct box g; p = &g;"]);
    let kill = census(
        &format!("{ready}static void end(void) {{ kill(&g); }}\n"),
        "end(); struct box b; DESTROY",
    );
    assert!(sites(&kill, "destroy", "kill")[0].0);
    let kill = census(
        &format!("{zero}static void end(void) {{ kill(&g); }}\n"),
        "end(); struct box b; DESTROY",
    );
    assert!(!sites(&kill, "destroy", "kill")[0].0);
}

/// Allocation, and what a pointer may stand for after it.
#[test]
fn an_allocated_condvar_needs_an_init() {
    assert_made(
        false,
        "",
        &[
            "p = malloc(sizeof(struct box));",
            "p = calloc(1, sizeof(struct box));",
            "p = (struct box *) malloc(sizeof(struct box));",
            "p = i ? malloc(sizeof(struct box)) : NULL;",
            "p = malloc(sizeof(struct box)); if (!p) { return; }",
            "p = malloc(sizeof(struct box)); memset(p, 0, sizeof(struct box));",
            "p = malloc(sizeof(struct box)); if (i) { make(p); }",
            "p = malloc(sizeof(struct box)); make(p); p = malloc(sizeof(struct box));",
            "void *v = malloc(sizeof(struct box)); p = v;",
            "void *v = malloc(64); p = v;",
            "p = malloc(sizeof(struct box)); e.data = p; p = NULL; p = e.data;",
            "e.data = malloc(sizeof(struct box)); p = e.data;",
            "p = bare();",
            "p = direct_new();",
            "out(&p, i);",
            "p = calloc(2, sizeof(struct box)); make(p); p++;",
            "struct box b; INIT keep(&e, malloc(sizeof(struct box))); p = e.data;",
            "struct box b; INIT p = bare(); keep(&e, p); p = e.data;",
            "struct box b; INIT drop(&e); p = e.data;",
            "struct box *q = malloc(sizeof(struct box)); make(q); p = &q[1];",
            "struct box *q = calloc(2, sizeof(struct box)); make(q); p = q + 1;",
            "struct box b; INIT p = (struct box[]) { { .done = 1 } };",
            // One of two objects, by the path.
            "struct box a; struct box b; INIT p = &b; if (i) { p = &a; }",
            "struct box a; struct box b; INIT p = &b; i && (p = &a);",
            "struct box a; struct box b; INIT p = &a; i && (p = &b);",
            "struct box a; struct box b; INIT for (p = &b; i; i--) { p = &a; }",
            "struct box b; INIT p = raw_new(sizeof(struct box));",
            "struct box a; struct box b; INIT p = &b; *p = a;",
            "struct box a; struct box b; INIT p = &b; b = a;",
        ],
    );
    assert_made(
        true,
        "",
        &[
            "p = malloc(sizeof(struct box)); pthread_cond_init(&p->cond, NULL);",
            "p = malloc(sizeof(struct box)); if (p == NULL) { return; } make(p);",
            "if ((p = malloc(sizeof(struct box))) == NULL) { return; } make(p);",
            "p = malloc(sizeof(struct box)); if (p) { make(p); } else { return; }",
            "void *v = malloc(sizeof(struct box)); p = v; make(p);",
            "p = malloc(sizeof(struct box)); struct box *q = p; make(q); p = q;",
            "p = fresh();",
            "p = bare(); make(p);",
            "p = direct_new(); if (NULL == p) { exit(1); } make(p);",
            "p = late_new(&e);",
            "out_ready(&p);",
            "p = fresh(); keep(&e, p); p = e.data;",
            "for (i = 0; i < 2; i++) { p = malloc(sizeof(struct box)); make(p); }",
            // So is a null pointer, stored or not.
            "struct box *q = malloc(sizeof(struct box)); e.data = q; if (q == NULL) { return; } \
             make(q); p = e.data;",
            // One that is freed again is nobody's.
            "struct box *q = malloc(sizeof(struct box)); e.data = q; if (i) { free(q); return; } \
             make(q); p = e.data;",
            "struct box *q = malloc(sizeof(struct box)); if (i) { free(q); return; } \
             make(q); e.data = q; p = e.data;",
        ],
    );
}

/// An `init` that may have failed, where the program tests it.
#[test]
fn a_failed_init_makes_nothing() {
    let call = "pthread_cond_init(&b.cond, NULL)";
    let assert_after = |expected: bool, bodies: &[&str]| {
        for body in bodies {
            let body = body.replace("CALL", call);
            let found = last("", &format!("struct box b; {body} DESTROY")).0;
            assert_eq!(found, expected, "{body}");
        }
    };
    assert_after(
        true,
        &[
            "CALL;",
            "if (CALL != 0) { return; }",
            "if (CALL) { exit(1); }",
            "if (0 != CALL) { return; }",
            "if (!CALL) { i = 1; } else { return; }",
            "ret = CALL; if (ret != 0) { return; }",
            "ret = CALL; if (ret) { return; }",
            "ret = CALL; if (!(ret == 0)) { return; }",
            "int r = CALL; if (r != 0) { return; }",
            "if ((ret = CALL) != 0) { return; }",
            "if (i || CALL != 0) { return; }",
            "TEST_CHECK(CALL == 0);",
            "ret = CALL; TEST_CHECK(ret == 0);",
            "while (CALL != 0) { i++; }",
            "ret = checked(&b); if (ret == -1) { return; }",
            "if (checked(&b) != 0) { return; }",
            "if (checked(&b) < 0) { return; }",
            "if (direct(&b) != 0) { return; }",
            "if (passed(&b) != 0) { return; }",
            "ret = passed(&b); if (ret) { return; }",
        ],
    );
    assert_after(
        false,
        &[
            "if (CALL == 0) { return; }",
            "if (CALL != 0) { i = 1; }",
            "ret = CALL; if (ret != 0) { i = 1; }",
            "ret = CALL; if (ret == 0) { return; }",
            "ret = CALL; if (ret == -1) { return; }",
            "if (CALL < 0) { return; }",
            "if (i && CALL != 0) { return; }",
            "ret = CALL; ret = next(1); if (ret != 0) { return; } INIT if (CALL) { i = 1; }",
            "ret = 0; if (i) { ret = CALL; } if (ret != 0) { return; }",
            "e.data = CALL ? &b : NULL;",
            "checked(&b);",
            "ret = checked(&b); ret = next(1); if (ret != 0) { return; }",
            "if (checked(&b) == 0) { return; }",
            "if (checked(&b) != -2) { i = 1; }",
            "passed(&b);",
        ],
    );
    // Stricter than the model: a failed second `init` withdraws the first.
    assert_eq!(
        initialisation_control("initialiser", "failureGoesOn"),
        "unresolved"
    );
    // On the arm where it failed.
    let arm = |test: &str| {
        last(
            "",
            &format!("struct box b; {test} {{ DESTROY }}").replace("CALL", call),
        )
        .0
    };
    for test in [
        "if (CALL != 0)",
        "ret = CALL; if (ret != 0)",
        "ret = passed(&b); if (ret)",
    ] {
        assert!(!arm(test), "{test}");
    }
    for test in [
        "if (CALL == 0)",
        "ret = CALL; if (!ret)",
        "if (passed(&b) == 0)",
    ] {
        assert!(arm(test), "{test}");
    }
}

/// Objects whose making, or whose `init`, is in code that is not read.
#[test]
fn an_object_from_code_that_is_not_read_is_refused() {
    let known = "struct box b; INIT";
    for body in [
        "p = make_box();",
        "p = realloc(e.data, 8);",
        "make_box_in(&p);",
        "p = o->make();",
        "if ((p = make_box()) == NULL) { return; }",
        "p = i ? make_box() : NULL;",
        "struct holder h; p = &h.inner;",
        "struct holder *h = e.data; p = &h->list[i];",
        "box_t t; p = &t;",
        "box_t *t = e.data; p = t;",
        "struct box c; table(&c); make(&c); p = e.data;",
        "struct box c; each(c.next, waiter, &c); make(&c); p = e.data;",
    ] {
        let code = "void (*table)(struct box *);\n";
        assert!(!made(code, &format!("{known} {body}")), "{body}");
    }
    for body in [
        "p = make_box(); if (p == NULL) { return; } make(p);",
        "p = e.data;",
        "p = box_entry(e.data, struct box, next);",
        "p = b.next;",
    ] {
        assert!(made("", &format!("{known} {body}")), "{body}");
    }
    let hidden = "#define pthread_cond_init(a, b) 0\n";
    let by_macro = "struct box *q = e.data; pthread_cond_init(&q->cond, NULL); p = e.data;";
    assert!(made("", by_macro) && !made(hidden, by_macro));
    // The stored object is only made afterwards.
    let early = "struct box *p; struct box a; e.data = &a; p = e.data; \
                 pthread_cond_destroy(&p->cond); make(&a);";
    assert!(!last("", early).0);
    // Nothing that is read initialises the field.
    assert!(!made("", "p = e.data;"));
    // A caller that is not read.
    let closed = |code: &str| {
        sites(
            &census(code, "struct box b; INIT DESTROY"),
            "destroy",
            "close_a",
        )[0]
        .0
    };
    assert!(!closed(
        "void close_a(struct box *b) { pthread_cond_destroy(&b->cond); }\n"
    ));
    assert!(closed(
        "void close_a(struct box *b) { make(b); pthread_cond_destroy(&b->cond); }\n"
    ));
    let moved =
        "static void close_a(struct box *b) { step(&b); pthread_cond_destroy(&b->cond); }\n";
    let handed = census(moved, "struct box b; INIT close_a(make_box());");
    assert!(!sites(&handed, "destroy", "close_a")[0].0);
    let called = "static void close_a(struct box *b) { pthread_cond_destroy(&b->cond); }\n";
    let found = |body: &str| sites(&census(called, body), "destroy", "close_a")[0].0;
    assert!(found("struct box b; INIT close_a(&b);"));
    assert!(!found("struct box b; close_a(&b);"));
    assert!(found(
        "struct box a; e.data = &a; struct box b; INIT close_a(&b);"
    ));
    let copied = "static void close_a(struct box b) { pthread_cond_destroy(&b.cond); }\n";
    for body in [
        "struct box b; INIT close_a(b);",
        "struct box b; INIT struct box *p = &b; close_a(*p);",
    ] {
        let found = sites(&census(copied, body), "destroy", "close_a")[0].0;
        assert!(!found, "{body}");
    }
    assert!(!found(
        "struct box b; struct box a; INIT close_a(&b); close_a(&a);"
    ));
    // Bodies that are not read (backward `goto`, `switch`, `#include`, macro).
    for code in [
        "static void begin_box(struct box *b) { out: if (0) { goto out; } make(b); }\n",
        "static void begin_box(struct box *b) { switch (0) { default: make(b); } }\n",
        "static void begin_box(struct box *b) {\n#include \"make.inc\"\n}\n",
        "#define begin_box(b) make(b)\n",
    ] {
        assert!(
            !last(code, "struct box b; begin_box(&b); DESTROY").0,
            "{code}"
        );
    }
    let back = "static void jump(struct box *b) { make(b); out: if (0) { goto out; } pthread_cond_destroy(&b->cond); }\n";
    let over = "static void jump(struct box *b) { struct box a; goto out; out: *b = a; \
                pthread_cond_destroy(&b->cond); }\n";
    for (code, body) in [
        (back, "struct box b; jump(&b);"),
        (over, "struct box b; INIT jump(&b);"),
    ] {
        assert!(
            !sites(&census(code, body), "destroy", "jump")[0].0,
            "{code}"
        );
    }
}

const VIEW: &str = "struct view { pthread_cond_t *cond; pthread_mutex_t *mutex; int done; };\n\
     static void see(struct view *v) { pthread_mutex_lock(v->mutex); \
     while (!v->done) { pthread_cond_wait(v->cond, v->mutex); } \
     pthread_mutex_unlock(v->mutex); }\n";

/// Waits and signals, and threads.
#[test]
fn a_wait_or_a_signal_needs_an_init_too() {
    let of = |kind: &str, function: &str, body: &str| sites(&census("", body), kind, function)[0];
    for body in [
        "struct box b; waiter(&b);",
        "struct box b; mk_utils_worker_spawn(late, &b, &two); INIT",
        "struct box b; e.data = &b; waiter(e.data);",
    ] {
        assert_eq!(of("wait", "waiter", body), REFUSED, "{body}");
    }
    for body in [
        "struct box b; INIT waiter(&b);",
        "struct box b; INIT mk_utils_worker_spawn(late, &b, &two);",
        "struct box b; e.data = &b; INIT waiter(e.data);",
    ] {
        assert_eq!(of("wait", "waiter", body), ADMITTED, "{body}");
    }
    // One another thread meets, though the function that made it never ends.
    let watch = "static void watch(void *data) { struct engine *o = data; waiter(o->data); }\n";
    for (rest, expected) in [
        ("struct box a; e.data = &a; for (;;) { i++; }", REFUSED),
        (
            "struct box a; pthread_cond_init(&a.cond, NULL); e.data = &a; for (;;) { i++; }",
            ADMITTED,
        ),
    ] {
        let body = format!("struct box b; INIT mk_utils_worker_spawn(watch, &e, &two); {rest}");
        let found = census(watch, &body);
        assert_eq!(sites(&found, "wait", "waiter"), [expected], "{rest}");
    }
    // A pointer to a condvar is followed nowhere, however it is spelled (card
    // CONDVAR-CENSUS-PARENTHESISED-PLACES).
    for actuals in [
        "v->cond, v->mutex",
        "(v->cond), (v->mutex)",
        "(v)->cond, (v)->mutex",
        "(*v).cond, (*v).mutex",
    ] {
        let view = VIEW.replace("v->cond, v->mutex", actuals);
        let found = census(
            &view,
            "struct view v; pthread_cond_init(v.cond, NULL); see(&v);",
        );
        assert_eq!(sites(&found, "wait", "see"), [REFUSED], "{actuals}");
    }
    assert_eq!(
        of("signal", "publish", &format!("struct box b; {SPAWN}")),
        REFUSED
    );
    assert_eq!(
        of("signal", "publish", &format!("struct box b; INIT {SPAWN}")),
        ADMITTED
    );
}

/// Card CONDVAR-RAW-OBJECT-FROM-UNSEEN-CODE: what unread code stores in an
/// aggregate, field, void pointer, or global may be an object nothing
/// initialised, so a use through a pointer loaded from it is refused until an
/// `init`.
#[test]
fn an_object_unread_code_stores_is_not_seen_yet() {
    assert_made(
        false,
        "",
        &[
            "struct box b; INIT start_something(&e); p = e.data;",
            "struct box b; INIT struct engine *ep = &e; start_something(ep); p = e.data;",
            "struct box b; INIT start_something(&e.data); p = e.data;",
            "struct box b; INIT void *v = &b; start_something(&v); p = v;",
        ],
    );
    // Transitive unread call through a read helper.
    assert_made(
        false,
        "static void wrap(struct engine *o) { start_something(o); }\n",
        &["struct box b; INIT wrap(&e); p = e.data;"],
    );
    // Unread call with no arguments reaching a global aggregate or void pointer.
    assert_made(
        false,
        "static struct engine g_eng;\n",
        &["struct box b; INIT start_something(); p = g_eng.data;"],
    );
    assert_made(
        false,
        "static void *g_ptr;\n",
        &["struct box b; INIT start_something(); p = g_ptr;"],
    );
    // Indirect calls through a function pointer or struct field.
    assert_made(
        false,
        "void (*fn)(struct engine *);\n",
        &[
            "struct box b; INIT fn(&e); p = e.data;",
            "struct box b; INIT (*fn)(&e); p = e.data;",
        ],
    );
    assert_made(
        false,
        "struct ops { void (*start)(struct engine *); };\n",
        &["struct box b; INIT struct ops *o = e.data; o->start(&e); p = e.data;"],
    );
    // Wait through `e.data` after an unread call is also refused.
    let found = census(
        "",
        "struct box b; INIT start_something(&e); waiter(e.data);",
    );
    assert_eq!(sites(&found, "wait", "waiter"), [REFUSED]);

    // Precision and recovery controls:
    // 1. A read callee that does not overwrite `e.data` stays admitted.
    assert_made(
        true,
        "static void look_engine(struct engine *o) { (void) o; }\n",
        &["struct box b; INIT e.data = &b; look_engine(&e); p = e.data;"],
    );
    // 2. A subsequent `pthread_cond_init(&p->cond, NULL)` recovers admission.
    // 3. A known-ready local object or untaken local `void *` stays admitted.
    assert_made(
        true,
        "",
        &[
            "struct box b; INIT start_something(&e); p = e.data; pthread_cond_init(&p->cond, NULL);",
            "struct box b; INIT start_something(&e); p = &b;",
            "struct box b; INIT void *v = &b; start_something(&e); p = v;",
        ],
    );
}

/// Card CONDVAR-REPEATED-INIT: a second `init` of a condvar that is already
/// initialised is refused (`unresolved`), while the first stays `discharged`.
#[test]
fn a_second_init_is_refused() {
    let found = census("", "struct box b; INIT INIT FINISH");
    let inits: Vec<_> = found
        .sites
        .iter()
        .filter(|site| site.kind == "init")
        .map(|site| verdict_name(&site.verdict))
        .collect();
    assert_eq!(inits, ["discharged", "unresolved"]);
}

/// Card CONDVAR-INIT-LOST-PRECISION (1): a pointer-typed condvar field
/// (`thread->cond`) pointing to a local `pthread_cond_t` variable that is
/// initialised on every path is admitted; an uninitialised or unassigned
/// pointer stays refused.
#[test]
fn a_pointer_to_a_local_condvar_is_followed() {
    for actuals in [
        "v->cond, v->mutex",
        "(v->cond), (v->mutex)",
        "(v)->cond, (v)->mutex",
        "(*v).cond, (*v).mutex",
    ] {
        let view = VIEW.replace("v->cond, v->mutex", actuals);
        let found = census(
            &view,
            "pthread_cond_t c; pthread_cond_init(&c, NULL); struct view v; v.cond = &c; see(&v);",
        );
        assert_eq!(sites(&found, "wait", "see"), [ADMITTED], "{actuals}");
    }
    for body in [
        "pthread_cond_t c = PTHREAD_COND_INITIALIZER; struct view v; v.cond = &c; see(&v);",
        "pthread_cond_t c; struct view v; v.cond = &c; pthread_cond_init(&c, NULL); see(&v);",
        "pthread_cond_t c; pthread_cond_init(&c, NULL); struct view v = { .cond = &c }; see(&v);",
        "pthread_cond_t c; if (pthread_cond_init(&c, NULL) != 0) { return; } \
         struct view v; v.cond = &c; see(&v);",
    ] {
        let found = census(VIEW, body);
        assert_eq!(sites(&found, "wait", "see"), [ADMITTED], "{body}");
    }
    // Fail-closed controls: uninitialised local condvar, one-arm init, one-arm
    // assignment, overwrite after init, failed init, unassigned pointer.
    for body in [
        "pthread_cond_t c; struct view v; v.cond = &c; see(&v);",
        "pthread_cond_t c; if (i) { pthread_cond_init(&c, NULL); } \
         struct view v; v.cond = &c; see(&v);",
        "pthread_cond_t c; pthread_cond_init(&c, NULL); \
         struct view v; if (i) { v.cond = &c; } see(&v);",
        "pthread_cond_t c; pthread_cond_init(&c, NULL); \
         struct view v; v.cond = &c; memset(&c, 0, sizeof(c)); see(&v);",
        "pthread_cond_t c; if (pthread_cond_init(&c, NULL) != 0) { i = 1; } \
         struct view v; v.cond = &c; see(&v);",
        "pthread_cond_t c; pthread_cond_init(&c, NULL); \
         struct view v; v.cond = &c; struct view u; see(&u);",
        "struct view v; pthread_cond_init(v.cond, NULL); see(&v);",
    ] {
        let found = census(VIEW, body);
        assert_eq!(sites(&found, "wait", "see"), [REFUSED], "{body}");
    }
}

/// Card CONDVAR-INIT-LOST-PRECISION (2): bodies with forward-only `goto` to
/// labels in enclosing blocks are read; conditional skips, backward `goto`s,
/// and overwrites stay refused.
#[test]
fn a_forward_goto_body_is_read() {
    let begin = "static void begin_box(struct box *b) { goto out; out: make(b); }\n";
    assert!(last(begin, "struct box b; begin_box(&b); DESTROY").0);
    let jump = "static void jump(struct box *b) { make(b); goto out; out: pthread_cond_destroy(&b->cond); }\n";
    assert!(sites(&census(jump, "struct box b; jump(&b);"), "destroy", "jump")[0].0);
    // Downstream-worker style: a function with a cleanup `goto` that declares a
    // local `struct box` and initialises it before publishing does not poison
    // other waits.
    let cleanup = "static void with_cleanup(void) { struct box b; \
                   if (checked(&b) != 0) { goto out; } e.data = &b; out: return; }\n";
    let found = census(
        cleanup,
        "with_cleanup(); struct box a; pthread_cond_init(&a.cond, NULL); e.data = &a; waiter(e.data);",
    );
    assert_eq!(sites(&found, "wait", "waiter"), [ADMITTED]);

    // Fail-closed controls: conditional skip, unconditional skip, backward goto,
    // goto over static initialiser, goto into overwrite.
    let skip_cond = "static void skip(struct box *b, int f) { if (f) { goto out; } make(b); \
                     out: pthread_cond_destroy(&b->cond); }\n";
    assert!(
        !sites(
            &census(skip_cond, "struct box b; skip(&b, i);"),
            "destroy",
            "skip"
        )[0]
        .0
    );
    let skip_all = "static void skip(struct box *b) { goto out; make(b); \
                    out: pthread_cond_destroy(&b->cond); }\n";
    assert!(
        !sites(
            &census(skip_all, "struct box b; skip(&b);"),
            "destroy",
            "skip"
        )[0]
        .0
    );
    let over_static = "static void over_s(void) { goto out; \
                       struct box b = { .cond = PTHREAD_COND_INITIALIZER }; \
                       out: pthread_cond_destroy(&b.cond); }\n";
    assert!(!sites(&census(over_static, "over_s();"), "destroy", "over_s")[0].0);
    let raw_escape = "static void bad_cleanup(void) { struct box b; \
                      if (i) { e.data = &b; goto out; } make(&b); out: return; }\n";
    let found = census(
        raw_escape,
        "bad_cleanup(); struct box a; pthread_cond_init(&a.cond, NULL); e.data = &a; waiter(e.data);",
    );
    assert_eq!(sites(&found, "wait", "waiter"), [REFUSED]);
}

/// Card CONDVAR-INIT-LOST-PRECISION (3): read allocator and deallocator
/// wrappers (`mk_mem_alloc` / `mk_mem_free` style) are followed; an
/// uninitialised object from one stays refused.
#[test]
fn a_read_allocator_wrapper_is_followed() {
    // Use `__SIZE_TYPE__` so the fixture reads identically on Linux LP64 and Windows LLP64.
    let wrappers = "\
static void *my_alloc(__SIZE_TYPE__ size) { void *aux = malloc(size); if (!aux) { return NULL; } return aux; }
static void *my_alloc_z(__SIZE_TYPE__ size) { void *buf = calloc(1, size); if (!buf) { return NULL; } return buf; }
static void my_free(void *ptr) { if (ptr) { free(ptr); } }
static void maybe_free(void *ptr, int f) { if (f) { free(ptr); } }
static void list_only(void) { struct box *tmp = my_alloc(sizeof(struct box)); if (!tmp) { return; } memset(tmp, 0, sizeof(*tmp)); my_free(tmp); }
";
    assert_made(
        true,
        wrappers,
        &[
            "p = my_alloc(sizeof(struct box)); if (!p) { return; } make(p);",
            "p = my_alloc_z(sizeof(struct box)); if (!p) { return; } make(p);",
            "struct box *q = my_alloc(sizeof(struct box)); e.data = q; \
             if (i) { my_free(q); return; } make(q); p = e.data;",
            "list_only(); struct box b; INIT e.data = &b; p = e.data;",
        ],
    );
    // Fail-closed controls: no init, zeroed without init, unconsumed direct
    // store, conditional free wrapper.
    assert_made(
        false,
        wrappers,
        &[
            "p = my_alloc(sizeof(struct box)); if (!p) { return; }",
            "p = my_alloc_z(sizeof(struct box)); if (!p) { return; }",
            "struct box b; INIT e.data = my_alloc(sizeof(struct box)); p = e.data;",
            "struct box *q = my_alloc(sizeof(struct box)); e.data = q; \
             if (i) { maybe_free(q, ret); return; } make(q); p = e.data;",
        ],
    );
}

/// Card CONDVAR-INIT-LOST-PRECISION (4): correlated init and use flags (both
/// local and cross-function struct fields) are followed; uninitialised or
/// mis-ordered flags stay refused.
#[test]
fn correlated_init_and_use_flags_are_followed() {
    // Local flag and intra-procedural struct field flag.
    for body in [
        "struct box b; int ok = 0; if (i) { INIT ok = 1; } if (ok) { DESTROY }",
        "struct box b; b.done = 0; if (i) { INIT b.done = 1; } if (b.done) { DESTROY }",
    ] {
        assert!(last("", body).0, "{body}");
    }
    for body in [
        "struct box b; int ok; if (i) { INIT ok = 1; } if (ok) { DESTROY }",
        "struct box b; int ok = 0; if (i) { ok = 1; } if (ok) { DESTROY }",
        "struct box b; int ok = 0; if (i) { INIT ok = 1; } if (!ok) { DESTROY }",
        "struct box b; int ok = 0; if (i) { ok = 1; INIT } if (ok) { DESTROY }",
        "struct box b; b.done = 0; if (i) { b.done = 1; } if (b.done) { DESTROY }",
        "struct box b; b.done = 0; if (i) { INIT b.done = 1; } if (!b.done) { DESTROY }",
    ] {
        assert!(!last("", body).0, "{body}");
    }

    // Cross-function struct field flag (`cb_kube_init` / `cb_kube_exit` pattern).
    let cb_exit = "\
static void cb_init(struct box *p, int enabled) { \
    if (enabled) { pthread_cond_init(&p->cond, NULL); p->started = 1; } \
}
static void cb_exit(struct box *p) { \
    if (p->started) { pthread_mutex_lock(&p->mutex); p->done = 1; pthread_cond_signal(&p->cond); pthread_mutex_unlock(&p->mutex); } \
}
";
    let ok = census(
        cb_exit,
        "struct box *p = calloc(1, sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&ok, "signal", "cb_exit"), [ADMITTED]);

    // Fail-closed controls for cross-function guard flags:
    // 1. Flag set before init.
    let before_init = cb_exit.replace(
        "pthread_cond_init(&p->cond, NULL); p->started = 1;",
        "p->started = 1; pthread_cond_init(&p->cond, NULL);",
    );
    let bad1 = census(
        &before_init,
        "struct box *p = calloc(1, sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&bad1, "signal", "cb_exit"), [REFUSED]);

    // 2. Flag set without init.
    let no_init = cb_exit.replace("pthread_cond_init(&p->cond, NULL); ", "");
    let bad2 = census(
        &no_init,
        "struct box *p = calloc(1, sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&bad2, "signal", "cb_exit"), [REFUSED]);

    // 3. Allocated with `malloc` (flag indeterminate, not zeroed).
    let bad3 = census(
        cb_exit,
        "struct box *p = malloc(sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&bad3, "signal", "cb_exit"), [REFUSED]);

    // 4. Signal on the negated `!p->started` arm.
    let wrong_arm = cb_exit.replace("if (p->started)", "if (!p->started)");
    let bad4 = census(
        &wrong_arm,
        "struct box *p = calloc(1, sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&bad4, "signal", "cb_exit"), [REFUSED]);

    // 5. Address of flag taken (`&p->started`).
    let bad5 = census(
        &format!("{cb_exit}static void poke(int *x) {{ *x = 1; }}\n"),
        "struct box *p = calloc(1, sizeof(struct box)); if (!p) { return; } \
         cb_init(p, i); poke(&p->started); e.data = p; cb_exit(e.data);",
    );
    assert_eq!(sites(&bad5, "signal", "cb_exit"), [REFUSED]);
}
