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

//! Card **CONDVAR-UNKEYED-OBJECTS** (gateway rule 10q, `QCore.CondvarJoin`
//! section `UnkeyedObjects`):
//!
//! 1. **Soundness**: a wait whose condvar or mutex has no field key is not
//!    silently dropped from `Pairing`. An unkeyed condvar withholds pairing
//!    for every condvar; a keyed condvar with an unkeyed mutex withholds
//!    pairing for that condvar; a wait wrapper whose caller pairs a condvar
//!    with a second mutex refuses it (`CondvarWithTwoMutexes`).
//! 2. **Precision**: a signal or wait through a wrapper's parameter is counted
//!    under the field keys its callers pass when the caller set is complete
//!    (nonempty, no non-call reference/address-taken use, no unread caller,
//!    no recursion), leaving the wrapper's own site unread and failing closed
//!    otherwise.

use qcore_core::condvar_join::{KeptRefusal, SyncVerdict};
use quirin_source_analysis::condvar_join_census::{Census, SiteVerdict};

use super::retention::{destroy, read};
use super::verdict_name;

const BASE_HEADER: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_mutex_t second_mutex;
    pthread_cond_t cond;
    int done;
    int value;
};
struct other {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int flag;
};
struct engine { void *data; };

static void publish(void *data)
{
    struct box *b = data;

    pthread_mutex_lock(&b->mutex);
    b->value = 42;
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}

static void worker(void *data)
{
    publish(data);
}
"#;

const BASE_TEST: &str = r#"
void test_case(void)
{
    pthread_t tid;
    struct engine e;
    struct box b;
    int seen;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(worker, &b, &tid);
    pthread_mutex_lock(&b.mutex);
    while (!b.done) {
        pthread_cond_wait(&b.cond, &b.mutex);
    }
    pthread_mutex_unlock(&b.mutex);
    seen = b.value;
    (void) seen;
    pthread_cond_destroy(&b.cond);
}
"#;

fn run_program(extra: &str) -> Census {
    let source = format!("{BASE_HEADER}\n{extra}\n{BASE_TEST}");
    read(&[("/repo/src/unkeyed_fixture.c", source)])
}

fn site_for<'a>(census: &'a Census, kind: &str, object: &str) -> &'a SiteVerdict {
    census
        .sites
        .iter()
        .find(|s| s.kind == kind && s.object.as_deref() == Some(object))
        .unwrap_or_else(|| panic!("no `{kind}` site for `{object}` in {:#?}", census.sites))
}

#[test]
fn baseline_without_extra_wrappers_discharges_wait_signal_and_destroy() {
    let census = run_program("");
    assert_eq!(
        verdict_name(&site_for(&census, "wait", "box.cond").verdict),
        "discharged"
    );
    assert_eq!(
        verdict_name(&site_for(&census, "signal", "box.cond").verdict),
        "discharged"
    );
    assert_eq!(verdict_name(&destroy(&census).verdict), "discharged");
}

#[test]
fn unkeyed_wait_with_second_mutex_withholds_pairing_fail_closed() {
    // Soundness control 1: unkeyed condvar wait (no callers -> unresolved).
    let unkeyed_cv = run_program(
        r#"
static void sneaky_wait(pthread_cond_t *c, struct box *b)
{
    pthread_cond_wait(c, &b->second_mutex);
}
"#,
    );
    assert_eq!(unkeyed_cv.pairing.mutex("box.cond"), None);
    assert_eq!(
        verdict_name(&site_for(&unkeyed_cv, "wait", "box.cond").verdict),
        "unresolved"
    );
    assert_eq!(
        verdict_name(&site_for(&unkeyed_cv, "signal", "box.cond").verdict),
        "unresolved"
    );
    assert_ne!(verdict_name(&destroy(&unkeyed_cv).verdict), "discharged");

    // Soundness control 2: keyed condvar with unkeyed mutex pointer.
    let unkeyed_mu = run_program(
        r#"
static void sneaky_mutex_wait(struct box *b, pthread_mutex_t *m)
{
    pthread_cond_wait(&b->cond, m);
}
"#,
    );
    assert_eq!(unkeyed_mu.pairing.mutex("box.cond"), None);
    assert_eq!(
        verdict_name(&site_for(&unkeyed_mu, "wait", "box.cond").verdict),
        "unresolved"
    );
    assert_eq!(
        verdict_name(&site_for(&unkeyed_mu, "signal", "box.cond").verdict),
        "unresolved"
    );
    assert_ne!(verdict_name(&destroy(&unkeyed_mu).verdict), "discharged");
}

#[test]
fn wait_wrapper_caller_keying_detects_second_mutex_and_separates_other_condvars() {
    // Soundness: wrapper whose caller passes `(&b->cond, &b->second_mutex)`
    // triggers CondvarWithTwoMutexes refusal on `box.cond`.
    let conflict = run_program(
        r#"
static void wrap_wait(pthread_cond_t *c, pthread_mutex_t *m)
{
    pthread_cond_wait(c, m);
}
static void bad_caller(struct box *b)
{
    wrap_wait(&b->cond, &b->second_mutex);
}
"#,
    );
    assert!(conflict.pairing.conflict("box.cond"));
    assert_eq!(
        site_for(&conflict, "wait", "box.cond").verdict,
        SyncVerdict::Refused(KeptRefusal::CondvarWithTwoMutexes)
    );
    assert_eq!(
        site_for(&conflict, "signal", "box.cond").verdict,
        SyncVerdict::Refused(KeptRefusal::CondvarWithTwoMutexes)
    );

    // Precision: wrapper called only with `(&o->cond, &o->mutex)` leaves
    // `box.cond` cleanly paired and discharged, while its own wait site stays
    // unresolved.
    let unrelated = run_program(
        r#"
static void wrap_wait(pthread_cond_t *c, pthread_mutex_t *m)
{
    pthread_cond_wait(c, m);
}
static void other_caller(struct other *o)
{
    wrap_wait(&o->cond, &o->mutex);
}
"#,
    );
    assert_eq!(
        unrelated.pairing.mutex("box.cond").map(String::as_str),
        Some("box.mutex")
    );
    assert_eq!(
        unrelated.pairing.mutex("other.cond").map(String::as_str),
        Some("other.mutex")
    );
    assert_eq!(
        verdict_name(&site_for(&unrelated, "wait", "box.cond").verdict),
        "discharged"
    );
    assert_eq!(
        verdict_name(&site_for(&unrelated, "signal", "box.cond").verdict),
        "discharged"
    );
    assert_eq!(verdict_name(&destroy(&unrelated).verdict), "discharged");
    // The wrapper's own wait site stays unread/unresolved.
    let wrapper_site = unrelated
        .sites
        .iter()
        .find(|s| s.kind == "wait" && s.function.ends_with("wrap_wait"))
        .expect("wrapper wait site");
    assert_eq!(verdict_name(&wrapper_site.verdict), "unresolved");

    // Negative control: wait wrapper whose address is taken fails closed.
    let addr_taken = run_program(
        r#"
static void wrap_wait(pthread_cond_t *c, pthread_mutex_t *m)
{
    pthread_cond_wait(c, m);
}
static void other_caller(struct other *o)
{
    void (*fp)(pthread_cond_t *, pthread_mutex_t *) = wrap_wait;
    (void) fp;
    wrap_wait(&o->cond, &o->mutex);
}
"#,
    );
    assert_eq!(addr_taken.pairing.mutex("box.cond"), None);
    assert_eq!(
        verdict_name(&site_for(&addr_taken, "wait", "box.cond").verdict),
        "unresolved"
    );
}

#[test]
fn signal_wrapper_caller_keying_restores_precision_and_fails_closed_otherwise() {
    // Positive 1: single-hop signal wrapper called only with `&o->cond` does
    // not withhold `box.cond`'s single-signal derivation.
    let single_hop = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
static void other_caller(struct other *o)
{
    wrap_signal(&o->cond);
}
"#,
    );
    assert_eq!(verdict_name(&destroy(&single_hop).verdict), "discharged");
    let wrapper_sig = single_hop
        .sites
        .iter()
        .find(|s| s.kind == "signal" && s.function.ends_with("wrap_signal"))
        .expect("wrapper signal site");
    assert_eq!(verdict_name(&wrapper_sig.verdict), "unresolved");

    // Positive 2: multi-hop signal wrapper (`outer -> inner -> signal`).
    let multi_hop = run_program(
        r#"
static void inner_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
static void outer_signal(pthread_cond_t *c)
{
    inner_signal(c);
}
static void other_caller(struct other *o)
{
    outer_signal(&o->cond);
}
"#,
    );
    assert_eq!(verdict_name(&destroy(&multi_hop).verdict), "discharged");

    // Negative 1: signal wrapper called with `&b->cond` IS counted under
    // `box.cond`, withholding single-signal derivation.
    let same_cond = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
static void box_caller(struct box *b)
{
    wrap_signal(&b->cond);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&same_cond).verdict), "discharged");

    // Negative 2: signal wrapper with 0 callers fails closed.
    let no_callers = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&no_callers).verdict), "discharged");

    // Negative 3: signal wrapper whose address is taken fails closed.
    let addr_taken = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
static void other_caller(struct other *o)
{
    void (*fp)(pthread_cond_t *) = wrap_signal;
    (void) fp;
    wrap_signal(&o->cond);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&addr_taken).verdict), "discharged");

    // Negative 4: signal wrapper with one unkeyed caller fails closed.
    let one_unkeyed = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c)
{
    pthread_cond_signal(c);
}
static void other_caller(struct other *o, pthread_cond_t *raw)
{
    wrap_signal(&o->cond);
    wrap_signal(raw);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&one_unkeyed).verdict), "discharged");

    // Negative 5: recursive signal wrapper fails closed.
    let recursive = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c, int n)
{
    if (n > 0) {
        wrap_signal(c, n - 1);
    }
    pthread_cond_signal(c);
}
static void other_caller(struct other *o)
{
    wrap_signal(&o->cond, 1);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&recursive).verdict), "discharged");

    // Negative 6: reassigned parameter in signal wrapper fails closed.
    let reassigned = run_program(
        r#"
static void wrap_signal(pthread_cond_t *c, pthread_cond_t *alt)
{
    c = alt;
    pthread_cond_signal(c);
}
static void other_caller(struct other *o)
{
    wrap_signal(&o->cond, &o->cond);
}
"#,
    );
    assert_ne!(verdict_name(&destroy(&reassigned).verdict), "discharged");
}
