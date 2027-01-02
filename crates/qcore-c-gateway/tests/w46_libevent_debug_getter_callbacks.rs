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

//! Card `W46-LIBEVENT-DEBUG-GETTER-CALLBACKS`:
//! Libevent debug/setup getters (`event_get_events`, `event_get_priority`,
//! `event_get_fd`, `event_get_base`, `event_get_callback`,
//! `event_get_callback_arg`) and base count/priority queries
//! (`event_base_get_num_events`, `event_base_get_npriorities`) can invoke
//! configured lock callbacks (`evthread_lock_callbacks.lock` / `.unlock` or an
//! opaque lock callback slot) along their debug-setup or locking path.
//!
//! - Negative fail-closed controls:
//!   1. Without an explicit contract, all eight Libevent getters fail closed
//!      (`Unknown`, `call to uncontracted function`).
//!   2. With callback-effect contracts, an open lock callback configuration
//!      (opaque formal store, or unit-only analysis without run-level facts)
//!      fails closed (`Unknown`, `callback-member-open`).
//!   3. An uncontracted lock or unlock callback candidate fails closed
//!      (`Unknown`, `callback-uncontracted`).
//!   4. A custody-effectful lock or unlock callback candidate (e.g. freeing a
//!      pointer) fails closed (`Unknown`, `callback-effectful`).
//!   5. An opaque lock-callback slot (`event_base.lock_cb`) fails closed
//!      without run-level facts (`callback-member-open`), or when registered
//!      with an uncontracted/effectful lock callback.
//! - Positive controls:
//!   6. Under installed run-level facts (`RunMemberFacts`) proving the closed
//!      lock/unlock callback set is empty (checked configuration binding
//!      excluding lock callbacks), all eight getters certify `Safe`, pass
//!      `check_legacy_safety_certificate`, and still enforce caller custody
//!      obligations (omitting `q_free` is caught as `Unsafe` / `Leak`;
//!      use-after-free is refused).
//!   7. With a closed set of contracted borrowed/no-custody lock and unlock
//!      callbacks (`quiet_lock_cb`, `quiet_unlock_cb`), the getters certify
//!      `Safe`, pass `check_legacy_safety_certificate`, and preserve caller
//!      custody obligations.
//!   8. An opaque lock-callback slot (`event_base.lock_cb`) with a declared
//!      setter and closed neutral registration (or closed empty run) certifies
//!      `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, `.qv` contract extension). Contracts here are
//! synthetic test assumptions, not unconditional library facts.

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::callback_contracts::{
    CandidateClass, Decision, EFFECTFUL, MEMBER_OPEN, UNCONTRACTED, UNDECIDED, classify, decide,
    decide_run,
};
use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_run_facts::{DeclaredStore, RunMemberFacts, declarations_unit, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackActual;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef int (*ev_lock_fn_t)(unsigned int mode, void *lock);
struct evthread_lock_callbacks {
    int lock_api_version;
    unsigned int supported_locktypes;
    ev_lock_fn_t lock;
    ev_lock_fn_t unlock;
};
struct event_base;
struct event;
typedef void (*event_callback_fn)(int fd, short events, void *arg);
void *q_alloc(size_t n);
void q_free(void *p);
int evthread_set_lock_cb(struct event_base *base, ev_lock_fn_t lock_cb);
short event_get_events(const struct event *ev);
int event_get_priority(const struct event *ev);
int event_get_fd(const struct event *ev);
struct event_base *event_get_base(const struct event *ev);
event_callback_fn event_get_callback(const struct event *ev);
void *event_get_callback_arg(const struct event *ev);
int event_base_get_num_events(struct event_base *base, unsigned int type);
int event_base_get_npriorities(struct event_base *base);
int event_base_get_num_events_slot(struct event_base *base, unsigned int type);
int quiet_lock_cb(unsigned int mode, void *lock);
int quiet_unlock_cb(unsigned int mode, void *lock);
int uncontracted_lock_cb(unsigned int mode, void *lock);
int releasing_lock_cb(unsigned int mode, void *lock);
";

const ALLOC_ONLY_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const GETTER_CALLBACK_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn evthread_set_lock_cb(base: ptr<mut, u8>, lock_cb: fnptr) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(lock_cb);
    ensures normal resource_callback_slot_registered(base, event_base.lock_cb, lock_cb);
    ensures normal resource_return_none();
};

extern fn event_get_events(ev: ptr<const, u8>) -> i16
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_get_priority(ev: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_get_fd(ev: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_get_base(ev: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_get_callback(ev: ptr<const, u8>) -> fnptr
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_get_callback_arg(ev: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ev);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(ev, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_base_get_num_events(base: ptr<mut, u8>, kind: u32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(kind);
    ensures normal resource_callback_member_invoked(base, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(base, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_base_get_npriorities(base: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(base);
    ensures normal resource_callback_member_invoked(base, evthread_lock_callbacks.lock, _, _);
    ensures normal resource_callback_member_invoked(base, evthread_lock_callbacks.unlock, _, _);
    ensures normal resource_return_none();
};

extern fn event_base_get_num_events_slot(base: ptr<mut, u8>, kind: u32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(kind);
    ensures normal resource_callback_slot_invoked(base, event_base.lock_cb, _, _);
    ensures normal resource_return_none();
};

extern fn quiet_lock_cb(mode: u32, lock: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mode);
    ensures normal resource_borrowed(lock);
    ensures normal resource_return_none();
};

extern fn quiet_unlock_cb(mode: u32, lock: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mode);
    ensures normal resource_borrowed(lock);
    ensures normal resource_return_none();
};

extern fn releasing_lock_cb(mode: u32, lock: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mode);
    ensures normal resource_released(lock, nonnull);
    ensures normal resource_return_none();
};
";

fn alloc_only_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_libevent_alloc_only.qv".to_owned(),
        ALLOC_ONLY_QV.to_owned(),
    )]))
    .expect("alloc-only contracts load")
}

fn getter_callback_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_libevent_debug_getter_callbacks.qv".to_owned(),
        GETTER_CALLBACK_QV.to_owned(),
    )]))
    .expect("libevent getter callback contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent W46-LIBEVENT-DEBUG-GETTER-CALLBACKS test: {reason}"
            );
            false
        }
    }
}

fn unit_facts(body: &str) -> MemberFacts {
    let source = format!("{BASE_C_DECLS}\n{body}");
    read_unit(
        &source,
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read_unit failed: {error}\n{source}"))
}

fn slot_declared_unit() -> MemberFacts {
    declarations_unit(&[DeclaredStore::Parameter {
        member: "event_base.lock_cb".into(),
        function: "evthread_set_lock_cb".into(),
        index: 1,
    }])
}

fn analyze(
    body: &str,
    entry: &str,
    env: &ResourceContracts,
    run: Option<Arc<RunMemberFacts>>,
) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            entry,
            env,
        )
    })
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

fn unsupported_leaves(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

fn assert_unknown_with(result: &UnrestrictedLegacyResult, entry: &str, expected: &str) {
    let summary = function_summary(result, entry);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected Unknown ({expected}), got {:?}: {:?}",
        summary.status,
        summary.diagnostics
    );
    let leaves = unsupported_leaves(&summary);
    assert!(
        leaves.iter().any(|text| text.contains(expected)),
        "expected unsupported diagnostic containing `{expected}`, got {leaves:?}"
    );
}

#[test]
fn lock_callback_decision_invariants() {
    let env = getter_callback_contracts();
    let actuals = [CallbackActual::Supplied; 2];

    let quiet_lock = classify(env.contract("quiet_lock_cb"), &actuals);
    let quiet_unlock = classify(env.contract("quiet_unlock_cb"), &actuals);
    let missing = classify(env.contract("uncontracted_lock_cb"), &actuals);
    let effectful = classify(env.contract("releasing_lock_cb"), &actuals);

    assert_eq!(quiet_lock, CandidateClass::Identity);
    assert_eq!(quiet_unlock, CandidateClass::Identity);
    assert_eq!(missing, CandidateClass::Missing);
    assert_eq!(effectful, CandidateClass::Effectful);

    // Closed set of neutral lock callbacks decides as Identity.
    assert_eq!(
        decide(
            Ok(&[
                ("quiet_lock_cb".to_owned(), quiet_lock),
                ("quiet_unlock_cb".to_owned(), quiet_unlock),
            ]),
            false
        ),
        Decision::Identity
    );
    // Run-level closed empty set decides as Identity; unit-level empty refuses.
    assert_eq!(decide_run(Ok(&[])), Decision::Identity);
    assert_eq!(decide(Ok(&[]), false), Decision::Refused(UNDECIDED, None));
    // Open set, uncontracted candidate, and effectful candidate all fail closed.
    assert_eq!(decide(Err(()), false), Decision::Refused(UNDECIDED, None));
    assert_eq!(
        decide(
            Ok(&[
                ("quiet_lock_cb".to_owned(), quiet_lock),
                ("uncontracted_lock_cb".to_owned(), missing),
            ]),
            false
        ),
        Decision::Refused(UNCONTRACTED, Some("uncontracted_lock_cb".to_owned()))
    );
    assert_eq!(
        decide(Ok(&[("releasing_lock_cb".to_owned(), effectful)]), false),
        Decision::Refused(EFFECTFUL, Some("releasing_lock_cb".to_owned()))
    );
}

#[test]
fn undeclared_libevent_getters_fail_closed_by_default() {
    if !clang_available() {
        return;
    }
    let env = alloc_only_contracts();
    let bodies = [
        "short test(const struct event *ev) { return event_get_events(ev); }",
        "int test(const struct event *ev) { return event_get_priority(ev); }",
        "int test(const struct event *ev) { return event_get_fd(ev); }",
        "struct event_base *test(const struct event *ev) { return event_get_base(ev); }",
        "event_callback_fn test(const struct event *ev) { return event_get_callback(ev); }",
        "void *test(const struct event *ev) { return event_get_callback_arg(ev); }",
        "int test(struct event_base *b) { return event_base_get_num_events(b, 1u); }",
        "int test(struct event_base *b) { return event_base_get_npriorities(b); }",
    ];
    for body in bodies {
        let result = analyze(body, "test", &env, None);
        assert_unknown_with(&result, "test", "call to uncontracted function");
    }
}

#[test]
fn run_closed_empty_lock_callbacks_certify_all_eight_getters_safe_and_preserve_custody() {
    if !clang_available() {
        return;
    }
    let env = getter_callback_contracts();
    let bodies = [
        "short test(const struct event *ev) { return event_get_events(ev); }",
        "int test(const struct event *ev) { return event_get_priority(ev); }",
        "int test(const struct event *ev) { return event_get_fd(ev); }",
        "struct event_base *test(const struct event *ev) { return event_get_base(ev); }",
        "event_callback_fn test(const struct event *ev) { return event_get_callback(ev); }",
        "void *test(const struct event *ev) { return event_get_callback_arg(ev); }",
        "int test(struct event_base *b) { return event_base_get_num_events(b, 1u); }",
        "int test(struct event_base *b) { return event_base_get_npriorities(b); }",
    ];

    // Checked run-level configuration binding: struct evthread_lock_callbacks is
    // defined and no unit installs any lock or unlock callback.
    let run = Arc::new(RunMemberFacts::new(
        vec![unit_facts("int noop_unit(void) { return 0; }")],
        std::collections::BTreeMap::new(),
    ));

    for body in bodies {
        let result = analyze(body, "test", &env, Some(Arc::clone(&run)));
        let UnrestrictedLegacyResult::Safe(cert) = result else {
            panic!(
                "checked empty lock-callback profile must certify Safe for `{body}`: {result:?}"
            );
        };
        qcore_c_gateway::member_run_facts::scoped(Some(Arc::clone(&run)), || {
            check_legacy_safety_certificate(&cert)
        })
        .expect("checked empty lock-callback certificate independently rechecks");
    }

    // Custody preservation: forgetting `q_free` after a getter is caught as Unsafe (Leak).
    let leak_body = "\
int test(const struct event *ev) {
    void *buf = q_alloc(32);
    int fd = event_get_fd(ev);
    (void)buf;
    return fd;
}";
    let leak = analyze(leak_body, "test", &env, Some(Arc::clone(&run)));
    let leak_summary = function_summary(&leak, "test");
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "omitting q_free after getter must be Unsafe: {:?}",
        leak_summary.diagnostics
    );
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic: {:?}",
        leak_summary.diagnostics
    );

    // Properly releasing `buf` after the getter certifies Safe.
    let ok_body = "\
int test(const struct event *ev) {
    void *buf = q_alloc(32);
    int fd = event_get_fd(ev);
    q_free(buf);
    return fd;
}";
    let ok = analyze(ok_body, "test", &env, Some(Arc::clone(&run)));
    let UnrestrictedLegacyResult::Safe(cert) = ok else {
        panic!("balanced q_alloc/q_free around getter must certify Safe: {ok:?}");
    };
    qcore_c_gateway::member_run_facts::scoped(Some(run), || {
        check_legacy_safety_certificate(&cert)
    })
    .expect("custody-balanced certificate rechecks");
}

#[test]
fn closed_neutral_lock_callbacks_certify_safe_and_negative_controls_fail_closed() {
    if !clang_available() {
        return;
    }
    let env = getter_callback_contracts();

    // Positive control: closed unit installing only contracted neutral lock/unlock callbacks.
    let neutral_body = "\
void configure_locks(struct evthread_lock_callbacks *cbs) {
    cbs->lock = quiet_lock_cb;
    cbs->unlock = quiet_unlock_cb;
}
int test(struct event_base *b, const struct event *ev) {
    void *buf = q_alloc(16);
    int n = event_base_get_num_events(b, 1u);
    int p = event_get_priority(ev);
    q_free(buf);
    return n + p;
}";
    let neutral = analyze(neutral_body, "test", &env, None);
    let UnrestrictedLegacyResult::Safe(cert) = neutral else {
        panic!("closed neutral lock/unlock callbacks must certify Safe: {neutral:?}");
    };
    check_legacy_safety_certificate(&cert).expect("neutral lock-callback certificate rechecks");

    // Negative control 1: unit-only analysis with no lock callback stores refuses (no run facts).
    let unit_empty = analyze(
        "int test(const struct event *ev) { return event_get_priority(ev); }",
        "test",
        &env,
        None,
    );
    assert_unknown_with(&unit_empty, "test", MEMBER_OPEN);

    // Negative control 2: open lock callback configuration (opaque formal stored into lock).
    let open_lock = analyze(
        "\
void configure_open(struct evthread_lock_callbacks *cbs, ev_lock_fn_t f) {
    cbs->lock = f;
    cbs->unlock = quiet_unlock_cb;
}
int test(const struct event *ev) { return event_get_events(ev); }",
        "test",
        &env,
        None,
    );
    assert_unknown_with(&open_lock, "test", MEMBER_OPEN);

    // Negative control 3: uncontracted lock callback candidate refuses.
    let uncontracted_lock = analyze(
        "\
void configure_uncontracted(struct evthread_lock_callbacks *cbs) {
    cbs->lock = uncontracted_lock_cb;
    cbs->unlock = quiet_unlock_cb;
}
int test(const struct event *ev) { return event_get_fd(ev); }",
        "test",
        &env,
        None,
    );
    assert_unknown_with(&uncontracted_lock, "test", UNCONTRACTED);

    // Negative control 4: custody-effectful lock callback candidate refuses.
    let effectful_lock = analyze(
        "\
void configure_effectful(struct evthread_lock_callbacks *cbs) {
    cbs->lock = releasing_lock_cb;
    cbs->unlock = quiet_unlock_cb;
}
int test(struct event_base *b) { return event_base_get_npriorities(b); }",
        "test",
        &env,
        None,
    );
    assert_unknown_with(&effectful_lock, "test", EFFECTFUL);

    // Negative control 5: neutral lock but effectful unlock still refuses.
    let effectful_unlock = analyze(
        "\
void configure_effectful_unlock(struct evthread_lock_callbacks *cbs) {
    cbs->lock = quiet_lock_cb;
    cbs->unlock = releasing_lock_cb;
}
int test(const struct event *ev) { return event_get_priority(ev); }",
        "test",
        &env,
        None,
    );
    assert_unknown_with(&effectful_unlock, "test", EFFECTFUL);
}

#[test]
fn opaque_lock_callback_slot_requires_run_facts_and_neutral_registration() {
    if !clang_available() {
        return;
    }
    let env = getter_callback_contracts();
    let caller = "int test(struct event_base *b) { return event_base_get_num_events_slot(b, 1u); }";

    // Negative control: opaque slot without run facts refuses.
    let no_run = analyze(caller, "test", &env, None);
    assert_unknown_with(&no_run, "test", MEMBER_OPEN);

    // Positive control: opaque slot with run facts and neutral registration certifies Safe.
    let neutral_run = Arc::new(RunMemberFacts::new(
        vec![
            slot_declared_unit(),
            unit_facts(
                "void setup(struct event_base *b) { evthread_set_lock_cb(b, quiet_lock_cb); }",
            ),
        ],
        std::collections::BTreeMap::new(),
    ));
    let safe_slot = analyze(caller, "test", &env, Some(Arc::clone(&neutral_run)));
    let UnrestrictedLegacyResult::Safe(cert) = safe_slot else {
        panic!("opaque slot with neutral lock callback must certify Safe: {safe_slot:?}");
    };
    qcore_c_gateway::member_run_facts::scoped(Some(neutral_run), || {
        check_legacy_safety_certificate(&cert)
    })
    .expect("opaque slot certificate rechecks");

    // Negative control: opaque slot registered with an effectful lock callback refuses.
    let effectful_run = Arc::new(RunMemberFacts::new(
        vec![
            slot_declared_unit(),
            unit_facts(
                "void setup(struct event_base *b) { evthread_set_lock_cb(b, releasing_lock_cb); }",
            ),
        ],
        std::collections::BTreeMap::new(),
    ));
    let refused_slot = analyze(caller, "test", &env, Some(effectful_run));
    assert_unknown_with(&refused_slot, "test", EFFECTFUL);
}
