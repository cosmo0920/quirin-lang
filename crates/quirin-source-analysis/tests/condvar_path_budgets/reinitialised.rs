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

//! Card CONDVAR-REPEATED-INIT: a condvar that is already initialised is not
//! initialised again without an intervening destroy (`QCore.CondvarJoin`,
//! section `Reinitialisation`). An `init` that an earlier `init` or static
//! initialiser (`PTHREAD_COND_INITIALIZER`) of the same condvar may reach with
//! no `destroy` between is refused; re-init after a destroy, after a failed
//! init, or on a fresh object stays admitted.

use qcore_c_gateway::condvar_census::ReadSite;
use qcore_core::condvar_join::reinitialisation_verdict;
use quirin_source_analysis::condvar_join_census::Census;

use super::remaining::{DESTROY, INIT, SECTION, SPAWN, WAIT, signalled};
use super::retention::read;
use super::verdict_name;

const ADMITTED: (bool, &str) = (true, "discharged");
const REFUSED: (bool, &str) = (false, "unresolved");

const HELPERS: &str = "\
static void make(struct box *b) { pthread_cond_init(&b->cond, NULL); }
static void maybe_make(struct box *b) { if (b->done) { make(b); } }
static void kill(struct box *b) { unlink(\"x\"); pthread_cond_destroy(&b->cond); }
static void maybe_kill(struct box *b) { if (b->done) { kill(b); } }
static int checked(struct box *b)
{ int r; r = pthread_cond_init(&b->cond, NULL); if (r != 0) { return -1; } return 0; }
static int passed(struct box *b) { return pthread_cond_init(&b->cond, NULL); }
";

/// Whether each `init` in `function` is one no earlier `init` or static
/// initialiser reaches, and its whole verdict, in source order.
fn inits(census: &Census, function: &str) -> Vec<(bool, &'static str)> {
    let here = |name: &str| name.rsplit("::").next() == Some(function);
    let mut found: Vec<(usize, bool)> = census
        .reading
        .sites
        .iter()
        .filter(|site| {
            matches!(&site.site, ReadSite::Lifecycle(lc) if lc.init) && here(&site.function)
        })
        .map(|site| {
            let earlier = site.initialised_before.as_deref();
            (site.token, reinitialisation_verdict(earlier).admits())
        })
        .collect();
    let verdicts: Vec<_> = census
        .sites
        .iter()
        .filter(|site| site.kind == "init" && here(&site.function))
        .map(|site| verdict_name(&site.verdict))
        .collect();
    assert_eq!(found.len(), verdicts.len());
    let mut combined: Vec<_> = found
        .drain(..)
        .zip(verdicts)
        .map(|((token, fresh), verdict)| (token, fresh, verdict))
        .collect();
    combined.sort_unstable();
    for (_, fresh, verdict) in &combined {
        assert!(*fresh || *verdict != "discharged");
    }
    combined
        .into_iter()
        .map(|(_, fresh, verdict)| (fresh, verdict))
        .collect()
}

fn program(code: &str, body: &str) -> String {
    let mut helpers = String::new();
    let mut text = format!("{code}{body}");
    let list: Vec<&str> = HELPERS.split("\nstatic ").collect();
    for helper in list.iter().rev() {
        let helper = helper.trim_start_matches("static ");
        let name = helper
            .split('(')
            .next()
            .and_then(|head| head.split([' ', '*']).next_back())
            .expect("a helper name");
        let calls = |text: &str| {
            text.match_indices(&format!("{name}("))
                .any(|(at, _)| !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        };
        if calls(&text) {
            helpers = format!("static {helper}\n{helpers}");
            text.push_str(helper);
        }
    }
    signalled(&format!("{helpers}{code}"), SECTION, body)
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

fn assert_inits(expected: &[(bool, &str)], bodies: &[&str]) {
    for body in bodies {
        assert_eq!(inits(&census("", body), "test_case"), expected, "{body}");
    }
}

/// Repeated `init` on straight-line paths, branches, aliases and loops is
/// refused.
#[test]
fn a_repeated_init_is_refused() {
    assert_inits(
        &[ADMITTED, REFUSED],
        &[
            "struct box b; INIT INIT FINISH",
            "struct box b; if (i) { INIT } INIT FINISH",
            "struct box b; pthread_cond_init(&b.cond, NULL), pthread_cond_init(&b.cond, NULL); \
             FINISH",
            "struct box b; i && pthread_cond_init(&b.cond, NULL); INIT FINISH",
            "struct box b; INIT if (i) { DESTROY } INIT FINISH",
            "struct box b; INIT while (i) { DESTROY i = 0; } INIT FINISH",
            "struct box b; INIT i && pthread_cond_destroy(&b.cond); INIT FINISH",
            "struct box b; INIT (void) sizeof(pthread_cond_destroy(&b.cond)); INIT FINISH",
            "struct box b; struct box a; INIT pthread_cond_destroy(&a.cond); INIT FINISH",
            "struct box b; for (i = 0; i < 2; i++) { INIT break; } INIT FINISH",
            "struct box b; for (i = 0; i < 2; i++) { INIT INIT DESTROY }",
        ],
    );
    // Aliases: pointer and local struct refer to the same condvar.
    for body in [
        "struct box b; struct box *p = &b; INIT pthread_cond_init(&p->cond, NULL);",
        "struct box b; struct box *p = &b; pthread_cond_init(&p->cond, NULL); INIT",
    ] {
        let found: Vec<bool> = inits(&census("", body), "test_case")
            .into_iter()
            .map(|(fresh, _)| fresh)
            .collect();
        assert_eq!(found, [true, false], "{body}");
    }
    // Unordered in one expression: C orders neither, so both are refused.
    assert_inits(
        &[REFUSED, REFUSED],
        &["struct box b; i = pthread_cond_init(&b.cond, NULL) + pthread_cond_init(&b.cond, NULL);"],
    );
    // Loops without an intervening destroy.
    assert_inits(
        &[REFUSED],
        &[
            "struct box b; for (i = 0; i < 2; i++) { INIT }",
            "struct box b; while (i < 2) { INIT i++; }",
            "struct box b; do { INIT i++; } while (i < 2);",
            "struct box b; for (i = 0; i < 2; i++) { if (ret) { continue; } INIT }",
            "struct box b; for (i = 0; i < 2; i++) { INIT if (ret) { continue; } DESTROY }",
        ],
    );
    // Static local inside a loop persists across iterations.
    let static_loop = "for (i = 0; i < 2; i++) { static struct box a; \
                       pthread_cond_init(&a.cond, NULL); }";
    assert_eq!(
        inits(&census("", static_loop), "test_case")
            .into_iter()
            .map(|(fresh, _)| fresh)
            .collect::<Vec<_>>(),
        [false]
    );
}

/// Static initialisers (`PTHREAD_COND_INITIALIZER`) count as an earlier `init`,
/// unless a `destroy` comes between.
#[test]
fn an_init_after_a_static_initialiser_is_refused() {
    for body in [
        "struct box b = { .cond = PTHREAD_COND_INITIALIZER }; INIT",
        "struct box b = { PTHREAD_MUTEX_INITIALIZER, PTHREAD_COND_INITIALIZER, 0 }; INIT",
        "static struct box s = { .cond = PTHREAD_COND_INITIALIZER }; \
         pthread_cond_init(&s.cond, NULL);",
    ] {
        let found: Vec<bool> = inits(&census("", body), "test_case")
            .into_iter()
            .map(|(fresh, _)| fresh)
            .collect();
        assert_eq!(found, [false], "{body}");
    }
    // File-scope static initialiser.
    let global = "static struct box g = { .cond = PTHREAD_COND_INITIALIZER };\n";
    let found = census(
        global,
        "struct box *p = &g; pthread_cond_init(&p->cond, NULL);",
    );
    assert_eq!(inits(&found, "test_case")[0].0, false);
    // Destroy after static initialiser allows re-init.
    let destroyed = census(
        global,
        "struct box *p = &g; pthread_cond_destroy(&p->cond); pthread_cond_init(&p->cond, NULL);",
    );
    assert_eq!(inits(&destroyed, "test_case")[0].0, true);
    assert_inits(
        &[ADMITTED],
        &[
            "struct box b = { .cond = PTHREAD_COND_INITIALIZER }; DESTROY INIT",
            "struct box b = { .done = 0 }; INIT FINISH",
            "struct box b = {0}; INIT FINISH",
        ],
    );
}

/// Controls: re-init after a destroy, on mutually exclusive paths, or on a
/// fresh object stays admitted.
#[test]
fn a_reinit_after_destroy_or_on_a_fresh_object_is_admitted() {
    assert_inits(
        &[ADMITTED],
        &[
            "struct box b; INIT FINISH",
            "struct box b; for (i = 0; i < 2; i++) { INIT DESTROY }",
            "struct box b; do { INIT } while (0); FINISH",
            "struct box b; for (i = 0; i < 2; i++) { INIT break; } FINISH",
            "struct box b; for (i = 0; i < 2; i++) { INIT return; }",
            "struct box b; (void) sizeof(pthread_cond_init(&b.cond, NULL)); INIT FINISH",
            // Fresh automatic local on every loop iteration.
            "for (i = 0; i < 2; i++) { struct box a; pthread_cond_init(&a.cond, NULL); }",
            // Fresh heap allocation on every loop iteration.
            "struct box *p; for (i = 0; i < 2; i++) { \
             p = malloc(sizeof(struct box)); pthread_cond_init(&p->cond, NULL); }",
        ],
    );
    assert_inits(
        &[ADMITTED, ADMITTED],
        &[
            "struct box b; INIT DESTROY INIT FINISH",
            "struct box b; if (i) { INIT } else { INIT } FINISH",
            "struct box b; if (i) { INIT return; } INIT FINISH",
            "struct box b; INIT if (i) { DESTROY } else { DESTROY } INIT FINISH",
            "struct box b; INIT if (i) { DESTROY } else { return; } INIT FINISH",
            // Two distinct local objects.
            "struct box a; struct box b; pthread_cond_init(&a.cond, NULL); INIT FINISH",
            // Two distinct fresh allocations.
            "struct box *p; p = malloc(sizeof(struct box)); pthread_cond_init(&p->cond, NULL); \
             p = malloc(sizeof(struct box)); pthread_cond_init(&p->cond, NULL);",
        ],
    );
}

/// Controls: re-init after a failed `init` (nonzero return) stays admitted,
/// while re-init after a successful or untested `init` is refused.
#[test]
fn a_reinit_after_a_failed_init_is_admitted() {
    let call = "pthread_cond_init(&b.cond, NULL)";
    let admitted = |bodies: &[&str]| {
        for body in bodies {
            let body = body.replace("CALL", call);
            let found: Vec<bool> =
                inits(&census("", &format!("struct box b; {body}")), "test_case")
                    .into_iter()
                    .map(|(fresh, _)| fresh)
                    .collect();
            assert!(
                !found.is_empty() && found.iter().all(|fresh| *fresh),
                "{body}: {found:?}"
            );
        }
    };
    admitted(&[
        "if (CALL != 0) { INIT }",
        "if (CALL) { INIT }",
        "if (0 != CALL) { INIT }",
        "if (CALL == 0) { i = 1; } else { INIT }",
        "ret = CALL; if (ret != 0) { INIT }",
        "ret = CALL; if (ret) { INIT }",
        "ret = CALL; if (ret == 0) { return; } INIT",
        "int r = CALL; if (r != 0) { INIT }",
        "if ((ret = CALL) != 0) { INIT }",
        // Retry loops on failure.
        "while (CALL != 0) { i++; }",
        "do { ret = CALL; } while (ret != 0);",
        // Helpers returning status.
        "if (checked(&b) != 0) { INIT }",
        "ret = checked(&b); if (ret == -1) { INIT }",
        "if (passed(&b) != 0) { INIT }",
        "ret = passed(&b); if (ret) { INIT }",
    ]);
    // Negative controls: the earlier init may have succeeded.
    for body in [
        "if (CALL == 0) { INIT }",
        "if (!CALL) { INIT }",
        "if (CALL != 0) { i = 1; } INIT",
        "ret = CALL; if (ret != 0) { i = 1; } INIT",
        "ret = CALL; ret = next(1); if (ret != 0) { INIT }",
        "if (checked(&b) == 0) { INIT }",
        "checked(&b); INIT",
        "passed(&b); INIT",
        "while (CALL != 0) { i++; } INIT",
    ] {
        let body = body.replace("CALL", call);
        let found: Vec<bool> = inits(&census("", &format!("struct box b; {body}")), "test_case")
            .into_iter()
            .map(|(fresh, _)| fresh)
            .collect();
        assert_eq!(found.last(), Some(&false), "{body}: {found:?}");
    }
}

/// Calls, helpers, recursion and spawned threads.
#[test]
fn calls_recursion_and_threads_follow_earlier_inits() {
    // Helper called twice without destroy.
    let twice = census("", "struct box b; make(&b); make(&b);");
    assert_eq!(inits(&twice, "make")[0].0, false);
    // Helper then direct init.
    let after_helper = census("", "struct box b; make(&b); INIT");
    assert_eq!(inits(&after_helper, "test_case")[0].0, false);
    // Direct init then helper.
    let before_helper = census("", "struct box b; INIT make(&b);");
    assert_eq!(inits(&before_helper, "make")[0].0, false);
    // Helper, destroy helper, helper again: admitted!
    let with_destroy = census("", "struct box b; make(&b); kill(&b); make(&b);");
    assert_eq!(inits(&with_destroy, "make")[0].0, true);
    // Maybe-destroy helper does not destroy on every path.
    let maybe_destroy = census("", "struct box b; INIT maybe_kill(&b); INIT");
    assert_eq!(
        inits(&maybe_destroy, "test_case")
            .into_iter()
            .map(|(fresh, _)| fresh)
            .collect::<Vec<_>>(),
        [true, false]
    );
    // Maybe-init helper may initialise.
    let maybe_init = census("", "struct box b; maybe_make(&b); INIT");
    assert_eq!(inits(&maybe_init, "test_case")[0].0, false);
    // Recursion without destroy.
    let rec_bad = "static void rec(struct box *b) \
                   { pthread_cond_init(&b->cond, NULL); if (b->done) { rec(b); } }\n";
    let found = census(rec_bad, "struct box b; rec(&b);");
    assert_eq!(inits(&found, "rec")[0].0, false);
    // Recursion with destroy before the recursive call.
    let rec_ok = "static void rec(struct box *b) \
                  { pthread_cond_init(&b->cond, NULL); pthread_cond_destroy(&b->cond); \
                    if (b->done) { rec(b); } }\n";
    let found = census(rec_ok, "struct box b; rec(&b);");
    assert_eq!(inits(&found, "rec")[0].0, true);
    // Spawned thread initialises after caller already did.
    let worker = "static void w(void *data) { struct box *b = data; make(b); }\n";
    let after_init = census(
        worker,
        "struct box b; INIT mk_utils_worker_spawn(w, &b, &tid);",
    );
    assert_eq!(inits(&after_init, "make")[0].0, false);
    // Spawned thread may initialise concurrently with caller's init.
    let before_init = census(
        worker,
        "struct box b; mk_utils_worker_spawn(w, &b, &tid); INIT",
    );
    assert_eq!(inits(&before_init, "test_case")[0].0, false);
}
