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

//! Card CONDVAR-REMAINING-GAPS: a call an expression may not make, a value the
//! variable's type does not hold, and a use of the condvar after the last
//! signal (`QCore.CondvarJoin`, sections `ConditionalCalls`, `HeldValues` and
//! `LastUse`). Each body that starts a worker on an arm that runs, or destroys
//! while another thread may still use the condvar, must not discharge.

use qcore_core::condvar_join::SyncVerdict;

use super::retention::{COMMON, TABLE, read};
use super::threads::{verdict, verdict_in};

const JOIN: &str = "pthread_join(tid, NULL)";
const START: &str = "begin(&b);";

fn assert_each(expected: &str, code: &str, bodies: &[&str]) {
    for body in bodies {
        let body = body.replace("JOIN", JOIN).replace("START", START);
        assert_eq!(verdict(code, &body), expected, "{code}{body}");
    }
}

/// `body` after the worker's spawn.
fn joined(code: &str, body: &str) -> &'static str {
    let body = body.replace("JOIN", JOIN);
    verdict(
        code,
        &format!("pthread_create(&tid, NULL, worker, &b); {body}"),
    )
}

// ---------------------------------------------------- calls not made

/// One row of the `conditional_control` table: where the join stands.
pub(super) fn conditional_control(position: &str) -> &'static str {
    let (code, body) = match position {
        "alone" => ("", "JOIN;"),
        "leftOfGuard" => ("", "if (JOIN != 0 && i) { exit(1); }"),
        "afterComma" => ("", "i && ret, JOIN;"),
        "argument" => ("", "next(i && ret, JOIN);"),
        "rightOfAnd" => ("", "i && JOIN;"),
        "rightOfOr" => ("", "i || JOIN;"),
        "thenArm" => ("", "i ? JOIN : 0;"),
        "elseArm" => ("", "i ? 0 : JOIN;"),
        "commaInArm" => ("", "i ? ret, JOIN : 0;"),
        "unevaluated" => ("", "(void) sizeof(JOIN);"),
        "macroArgument" => ("#define DROP(x) 0\n", "DROP(JOIN);"),
        "macroGuard" => ("#define LAZY 0 &&\n", "LAZY JOIN;"),
        "statementExpression" => ("", "({ if (i) JOIN; 0; });"),
        other => panic!("unknown position {other}"),
    };
    joined(code, body)
}

#[test]
fn a_join_the_expression_may_not_make_joins_nothing() {
    for body in [
        "i ?: JOIN;",
        "i and JOIN;",
        "i && ret ? JOIN : 0;",
        "i && (ret = 0, JOIN);",
        "(void) (i && next(JOIN));",
        "if (i && JOIN != 0) { exit(1); }",
        "while (i && JOIN == 0) { i = 0; }",
        "for (i && JOIN; i; i++) { ret = 1; }",
        "TEST_CHECK(i && JOIN == 0);",
        "__builtin_expect(i && JOIN, 0);",
        "__typeof__(JOIN) z;",
        // The join is of another thread.
        "i && (tid = two); JOIN;",
    ] {
        assert_eq!(joined("", body), "notDischarged", "{body}");
    }
    for body in [
        "(void) JOIN;",
        "(i && ret), JOIN;",
        "JOIN || i;",
        "for (JOIN; i; i++) { ret = 1; }",
        "TEST_CHECK(JOIN == 0);",
        "i ? ret : ret, JOIN;",
        "int z[] = { i && ret, JOIN };",
    ] {
        assert_eq!(joined("", body), "discharged", "{body}");
    }
    assert_eq!(
        joined("#define AND(x) (x) &&\n", "AND(i) JOIN;"),
        "notDischarged"
    );
    assert_eq!(
        joined("#define NOTHING (void)\n", "NOTHING JOIN;"),
        "discharged"
    );
    // A macro of that name is not that function.
    assert_eq!(
        joined("#define pthread_join(a, b) 0\n", "JOIN;"),
        "unresolved"
    );
}

/// The same operators around a call that joins, one that ends the process, and
/// in a thread somebody joins.
#[test]
fn a_call_the_expression_may_not_make_ends_nothing() {
    let slot = "struct slot { pthread_t tid; };\n\
                static int wait_slot(struct slot *s) { int r; r = pthread_join(s->tid, NULL); \
                if (r != 0) { exit(1); } return 0; }\n";
    let through = |call: &str| {
        verdict(
            slot,
            &format!("struct slot s; pthread_create(&s.tid, NULL, worker, &b); {call}"),
        )
    };
    assert_eq!(through("wait_slot(&s);"), "discharged");
    assert_eq!(through("i && wait_slot(&s);"), "notDischarged");
    assert_eq!(through("ret = i && wait_slot(&s);"), "notDischarged");

    let parent = |join: &str| {
        verdict(
            &format!(
                "static void parent(void *data) {{ int i; pthread_t t; \
                 pthread_create(&t, NULL, worker, data); {join} }}\n"
            ),
            "mk_utils_worker_spawn(parent, &b, &tid); ret = pthread_join(tid, NULL); \
             if (ret != 0) { exit(1); }",
        )
    };
    assert_eq!(parent("pthread_join(t, NULL);"), "discharged");
    assert_eq!(parent("i && pthread_join(t, NULL);"), "unresolved");

    assert_each("discharged", "", &["if (ret) { START exit(1); }"]);
    assert_each(
        "notDischarged",
        "",
        &[
            "if (ret) { START i && (exit(1), 0); }",
            "if (ret) { START i || (exit(1), 0); }",
            "if (ret) { START i ? exit(1) : (void) 0; }",
            "if (ret) { START sizeof(exit(1)); }",
        ],
    );
    let ended = ["if (ret) { START exit(1); }"];
    assert_each("notDischarged", "#define exit(x) (void) (x)\n", &ended);
}

// ------------------------------------------------------ values not held

/// One row of the `value_control` table: the start stands on the arm that a
/// reader remembering `value` drops.
pub(super) fn value_control(declared: &str, value: u64) -> &'static str {
    let ty = match declared {
        "char" => "char",
        "short" => "short",
        "unsignedShort" => "unsigned short",
        "int" => "int",
        "unsigned" => "unsigned",
        "bool" => "_Bool",
        "other" => "tiny",
        other => panic!("unknown type {other}"),
    };
    verdict(
        "typedef char tiny;\n",
        &format!("{ty} x; x = {value}; if (x == {value}) {{ ret = 1; }} else {{ {START} }}"),
    )
}

#[test]
fn a_value_the_type_changes_drops_no_arm() {
    let code = "typedef char tiny;\nenum small { A, B };\n\
                static char small(void) { unlink(\"a\"); return 256; }\n\
                static tiny small_too(void) { unlink(\"a\"); return 256; }\n\
                static char passed(void) { int r; unlink(\"a\"); r = 256; return r; }\n\
                static _Bool two(void) { unlink(\"a\"); return 2; }\n\
                static int octal(void) { unlink(\"a\"); return 010; }\n\
                static int zero(void) { unlink(\"a\"); return 0; }\n\
                static char no(void) { unlink(\"a\"); return 0; }\n\
                static void hop(char c, struct box *b) { c = 256; if (!c) { begin(b); } }\n";
    assert_each(
        "notDischarged",
        code,
        &[
            "char c; c = 256; if (!c) { START }",
            "char c, d; d = 256; if (!d) { START }",
            "signed char c; c = 200; if (c == 200) { ret = 1; } else { START }",
            "unsigned char c; c = -1; if (c == -1) { ret = 1; } else { START }",
            "short int s; s = 65536; if (!s) { START }",
            "bool c; c = 2; if (c == 1) { START }",
            "enum small s; s = 256; if (s == 256) { ret = 1; } else { START }",
            "float g; g = 16777217; if (g == 16777216) { START }",
            "unsigned u; u = -1; if (u == 4294967295) { START }",
            "i = 4294967296; if (!i) { START }",
            "hop(ret, &b);",
            // The result type of a call.
            "i = small(); if (!i) { START }",
            "i = small_too(); if (!i) { START }",
            "i = passed(); if (!i) { START }",
            "i = two(); if (i == 1) { START }",
            // The literal's base.
            "i = 010; if (i == 8) { START }",
            "i = 8; if (i == 010) { START }",
            "i = -010; if (i == -8) { START }",
            "i = octal(); if (i == 8) { START }",
            // This literal is an `unsigned int`, which -1 converts to.
            "i = -1; if (i == 037777777777) { START }",
            // `!i` is what is compared.
            "i = 2; if (!i == 1) { ret = 1; } else { START }",
            "i = 2; if (!i != 1) { START }",
            "i = 0; if (!i == 2) { ret = 1; } else { START }",
        ],
    );
    assert_each(
        "discharged",
        code,
        &[
            "char c; c = 0; if (c) { START }",
            "bool c; c = 1; if (!c) { START }",
            "tiny c; c = 1; if (!c) { START }",
            "unsigned u; u = 0; if (u) { START }",
            "int *p; p = 0; if (p) { START }",
            "int *p, k; k = 7; if (k != 7) { START }",
            "i = -1; if (i != -1) { START }",
            "i = 010; if (i != 8) { START }",
            "i = 0; if (i == 010) { START }",
            "i = 1; if (!(i == 1)) { START }",
            "i = zero(); if (i) { START }",
            "char c; c = no(); if (c) { START }",
        ],
    );
}

/// An error number cut to zero is not a successful join.
#[test]
fn a_join_result_the_type_cuts_checks_nothing() {
    let code = "typedef char tiny;\n\
                static char cut(struct box *b) { pthread_t t; \
                pthread_create(&t, NULL, worker, b); return pthread_join(t, NULL); }\n\
                static int kept(struct box *b) { pthread_t t; \
                pthread_create(&t, NULL, worker, b); return pthread_join(t, NULL); }\n";
    for (ty, expected) in [
        ("char", "notDischarged"),
        ("short", "notDischarged"),
        ("tiny", "notDischarged"),
        ("int", "discharged"),
        ("unsigned", "discharged"),
        ("_Bool", "discharged"),
    ] {
        let body = format!(
            "{ty} c; mk_utils_worker_spawn(worker, &b, &tid); c = JOIN; if (c != 0) {{ exit(1); }}"
        );
        assert_each(expected, code, &[&body]);
    }
    assert_each(
        "notDischarged",
        code,
        &["ret = cut(&b); if (ret != 0) { exit(1); }"],
    );
    assert_each(
        "discharged",
        code,
        &["ret = kept(&b); if (ret != 0) { exit(1); }"],
    );
}

// ---------------------------------------------------- the last signal

pub(super) const SECTION: &str = "pthread_mutex_lock(&b->mutex); b->result = 3; b->done = 1; \
                       pthread_cond_signal(&b->cond); pthread_mutex_unlock(&b->mutex);";
pub(super) const SPAWN: &str = "mk_utils_worker_spawn(once, &b, &tid);";
/// The box is stored, so that its joins are read too.
pub(super) const WAIT: &str = "e.data = &b; pthread_mutex_lock(&b.mutex); while (!b.done) { \
                    pthread_cond_wait(&b.cond, &b.mutex); } pthread_mutex_unlock(&b.mutex);";
pub(super) const DESTROY: &str = "pthread_cond_destroy(&b.cond);";
pub(super) const INIT: &str = "pthread_cond_init(&b.cond, NULL);";

/// A signaller `once` with `section` for its body, and a root that runs
/// `body`.
pub(super) fn signalled(code: &str, section: &str, body: &str) -> String {
    let common = COMMON.replace(
        "    int done;\n",
        "    int done;\n    int result;\n    pthread_mutex_t other;\n",
    );
    format!(
        "{common}static void publish(void *data)\n{{\n    struct box *b = data;\n\n    {section}\n}}\n\
         static void once(void *data) {{ publish(data); }}\n\
         static void late(void *data) {{ waiter(data); }}\n\
         static void begin(struct box *b)\n{{\n    pthread_t t;\n\n    \
         mk_utils_worker_spawn(once, b, &t);\n}}\n\
         static void use(int v) {{ v = 0; }}\n{code}\n\
         void test_case(void)\n{{\n    int i;\n    int ret;\n    pthread_t tid;\n    \
         pthread_t two;\n    struct engine e;\n    {body}\n}}\n{TABLE}"
    )
}

fn last(code: &str, section: &str, body: &str) -> &'static str {
    verdict_in(&[("/a/one.c", signalled(code, section, body))]).0
}

/// One row of the `last_use_control` table: how the signaller is started,
/// whether the root sets the predicate itself, and whether another thread
/// waits.
pub(super) fn last_use_control(starts: &str, set: bool, waiter: bool) -> &'static str {
    let starts = match starts {
        "once" => SPAWN.to_owned(),
        "twice" => format!("{SPAWN} mk_utils_worker_spawn(once, &b, &two);"),
        "loop" => format!("for (i = 0; i < 2; i++) {{ {SPAWN} }}"),
        "calledTwice" => "begin(&b); begin(&b);".to_owned(),
        "arms" => format!("if (ret) {{ {SPAWN} }} else {{ {SPAWN} }}"),
        other => panic!("unknown start {other}"),
    };
    let set = if set { "b.done = 1;" } else { "b.done = 0;" };
    let waiter = if waiter {
        "mk_utils_worker_spawn(late, &b, &two);"
    } else {
        ""
    };
    last(
        "",
        SECTION,
        &format!("struct box b; {INIT} {set} {starts} {waiter} {WAIT} {DESTROY}"),
    )
}

/// Each of these leaves a signal or a wait after the observed predicate.
#[test]
fn a_use_after_the_last_signal_is_not_excluded() {
    let refused = |code: &str, section: &str, before: &str, after: &str| {
        let body = format!("struct box b; {INIT} {before} {WAIT} {after} {DESTROY}");
        assert_eq!(last(code, section, &body), "notDischarged", "{code}{body}");
    };
    // More than one start.
    let more = "static void more(struct box *b) { begin(b); begin(b); }";
    let boss = "static void boss(void *data) { begin(data); }";
    let hook = "static void go(void (*f)(void *), struct box *b) { pthread_t t; \
                mk_utils_worker_spawn(f, b, &t); }";
    let two = |entry: &str| format!("{SPAWN} mk_utils_worker_spawn({entry}, &b, &two);");
    refused(more, SECTION, "more(&b);", "");
    refused("", SECTION, "for (i = 0; i < 2; i++) { begin(&b); }", "");
    refused(
        boss,
        SECTION,
        "mk_utils_worker_spawn(boss, &b, &tid); mk_utils_worker_spawn(boss, &b, &two);",
        "",
    );
    refused("", SECTION, &two("publish"), "");
    refused(hook, SECTION, &format!("{SPAWN} go(once, &b);"), "");
    // Other uses.
    refused(hook, SECTION, &format!("{SPAWN} go(late, &b);"), "");
    refused("", SECTION, &two("late"), "pthread_join(two, NULL);");
    refused(
        "static void raw(pthread_cond_t *c, pthread_mutex_t *m) { pthread_cond_wait(c, m); }\n\
         static void unkeyed(void *data) { struct box *b = data; raw(&b->cond, &b->mutex); }",
        SECTION,
        &two("unkeyed"),
        "",
    );
    refused(
        "static void again(void *data) { struct box *b = data; \
         pthread_cond_init(&b->cond, NULL); }",
        SECTION,
        &two("again"),
        "",
    );
    refused("", &format!("{SECTION} waiter(b);"), SPAWN, "");
    // A predicate that says nothing of the signal.
    let setter = "static void setter(void *data) { struct box *b = data; \
                  pthread_mutex_lock(&b->mutex); b->done = 1; pthread_mutex_unlock(&b->mutex); }";
    refused(setter, SECTION, &two("setter"), "");
    for set in [
        "b.done++;",
        "b.done = 2;",
        "struct box *p = &b; p->done = 1;",
        "struct box *p = &b; p[0].done = 1;",
        "int *p = &b.done; *p = 1;",
    ] {
        refused("", SECTION, &format!("{set} {SPAWN}"), "");
    }
    refused(
        "struct box model;",
        SECTION,
        &format!("b = model; {SPAWN}"),
        "",
    );
    for section in [
        "pthread_mutex_lock(&b->mutex); b->done = 1; pthread_mutex_unlock(&b->mutex); \
         pthread_cond_signal(&b->cond);",
        "pthread_mutex_lock(&b->mutex); b->done = 1; pthread_mutex_unlock(&b->mutex); \
         pthread_mutex_lock(&b->mutex); b->done = 1; pthread_cond_signal(&b->cond); \
         pthread_mutex_unlock(&b->mutex);",
        // A lock that is not taken, and one that is given back.
        "data && pthread_mutex_lock(&b->mutex); b->done = 1; pthread_cond_signal(&b->cond); \
         pthread_mutex_unlock(&b->mutex);",
        "pthread_mutex_lock(&b->mutex); data && pthread_mutex_unlock(&b->mutex); b->done = 1; \
         pthread_cond_signal(&b->cond); pthread_mutex_unlock(&b->mutex);",
    ] {
        refused("", section, SPAWN, "");
    }
    let body = |body: &str| last("", SECTION, body);
    assert_eq!(
        body(&format!(
            "struct box b = {{ .done = 1 }}; {INIT} {SPAWN} {WAIT} {DESTROY}"
        )),
        "notDischarged"
    );
    // Observed under a mutex the signaller does not hold.
    let observed = |mutex: &str| {
        body(&format!(
            "struct box b; {INIT} {SPAWN} e.data = &b; pthread_mutex_lock(&b.{mutex}); if (b.done) {{ {DESTROY} }} \
             pthread_mutex_unlock(&b.{mutex});"
        ))
    };
    assert_eq!(observed("other"), "notDischarged");
    assert_eq!(observed("mutex"), "discharged");
    // With no join to fall back on, the reasons say which use may follow.
    let reasons = |starts: &str| {
        let body =
            format!("struct box b; {INIT} {starts} {WAIT} {DESTROY}").replace("e.data = &b; ", "");
        let (verdict, reasons) = verdict_in(&[("/a/one.c", signalled("", SECTION, &body))]);
        assert_eq!(verdict, "unresolved");
        reasons
    };
    let waits = reasons(&two("late"));
    assert!(waits.contains("another thread may still use"), "{waits}");
    let starts = reasons("begin(&b); begin(&b);");
    assert!(starts.contains("more than once"), "{starts}");
}

#[test]
fn a_last_signal_that_is_the_last_use_still_admits() {
    for before in [
        format!("struct box b; {INIT} {SPAWN} {WAIT}"),
        format!("struct box b = {{0}}; {INIT} b.done = 0; begin(&b); {WAIT}"),
        // Both threads joined: the join decides.
        format!(
            "struct box b; {INIT} {SPAWN} mk_utils_worker_spawn(late, &b, &two); {WAIT} \
             ret = pthread_join(tid, NULL); if (ret != 0) {{ exit(1); }} \
             ret = pthread_join(two, NULL); if (ret != 0) {{ exit(1); }}"
        ),
    ] {
        let body = format!("{before} {DESTROY}");
        assert_eq!(last("", SECTION, &body), "discharged", "{body}");
    }
}

/// An address that leaves in a cast or a choice ends the time before
/// publication.
#[test]
fn an_address_passed_in_an_expression_is_published() {
    let fresh = |body: &str| {
        last(
            "",
            SECTION,
            &format!("struct box b; {INIT} {body} {DESTROY}"),
        )
    };
    assert_eq!(fresh(""), "discharged");
    for body in [
        "mk_utils_worker_spawn(once, (void *) &b, &tid);",
        "mk_utils_worker_spawn(once, i ? &b : 0, &tid);",
        "mk_utils_worker_spawn(once, (struct box *) (&b), &tid);",
        "begin((struct box *) &b);",
        "begin(1 ? &b : 0);",
    ] {
        assert_ne!(fresh(body), "discharged", "{body}");
    }
}

/// A result read outside the mutex is final only where its one publisher runs
/// once and no thread is unseen.
#[test]
fn a_result_a_second_thread_may_write_is_not_final() {
    let result = |starts: &str| {
        let body = format!("struct box b; {INIT} {starts} {WAIT} use(b.result); {DESTROY}");
        let census = read(&[("/a/one.c", signalled("", SECTION, &body))]);
        let mut reads = census.sites.iter().filter(|site| site.kind == "read");
        let found = reads.next().expect("the read").verdict.clone();
        assert!(reads.next().is_none());
        found
    };
    assert!(result(SPAWN).admits());
    assert!(matches!(
        result(&format!("{SPAWN} mk_utils_worker_spawn(once, &b, &two);")),
        SyncVerdict::NotDischarged { .. }
    ));
    assert!(matches!(
        result(&format!("{SPAWN} start_something(&b);")),
        SyncVerdict::Unresolved { .. }
    ));
}
