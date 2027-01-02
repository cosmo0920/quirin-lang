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

//! Card **W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS** — LLP64-safe conformance
//! suite verifying rule `10p` loop-owner obligation confinement:
//!
//! * Undeclared loop-owned operations — collector registrations
//!   (`flb_input_set_collector_time`, `flb_input_set_collector_event`,
//!   `flb_input_set_collector_socket`), Monkey event-loop operations
//!   (`mk_event_add`, `mk_event_timeout_create`, `mk_event_del`,
//!   `mk_event_timeout_destroy`), and undeclarable pause/resume wrappers
//!   (`flb_input_chunk_protect`, `flb_input_chunk_set_limits`) — fail closed
//!   as `Unknown` (never `Safe`), even when `RunSyncFacts` marks the pair
//!   discharged and custody is otherwise clean.
//! * Declared `resource_loop_owner` operations fail closed as `Unknown` on the
//!   per-unit route (absent `RunSyncFacts`) and whenever the census records a
//!   cross-thread `Refused`, `Unresolved`, mixed, or mismatched-caller/callee
//!   verdict.
//! * Same-owner positive control: a declared `resource_loop_owner` operation
//!   whose `(caller, callee)` pair is `SiteDecision::Discharged` in
//!   `RunSyncFacts` certifies `Safe` with a recheckable safety certificate.
//! * Direct `qcore_core::loop_owner` kernel check confirming same-owner
//!   discharge vs cross-thread refusal and unfixed-mode / unresolved refusal.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain
//! `long`/`unsigned long` at contract positions, no `typedef enum`, no hosted
//! headers).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision, scoped as scoped_sync_facts};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::loop_owner::{
    Context, Edge, HopKind, Mode, ModeEffect, OwnerVerdict, Owners, ThreadProgram, ThreadRoot,
    derive, owner_verdict,
};

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_free_nonnull(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn flb_input_collector_pause(coll_id: i32, ins: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_loop_owner(ins, mutate);\n\
    ensures normal resource_borrowed(coll_id);\n\
    ensures normal resource_borrowed(ins);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn flb_input_collector_running(coll_id: i32, ins: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_loop_owner(ins, read);\n\
    ensures normal resource_borrowed(coll_id);\n\
    ensures normal resource_borrowed(ins);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `int` match Clang's target
// model on both LP64 Linux and LLP64 Windows MSVC; no plain `long` at
// contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
void *x_alloc(my_size_t n);\n\
void x_free_nonnull(void *p);\n\
int flb_input_collector_pause(int coll_id, void *ins);\n\
int flb_input_collector_running(int coll_id, void *ins);\n\
int flb_input_set_collector_time(int sec, int nsec, void *ins);\n\
int flb_input_set_collector_event(int fd, void *ins);\n\
int flb_input_set_collector_socket(int fd, void *ins);\n\
int mk_event_add(void *loop, int fd, int type, int mask, void *ev);\n\
int mk_event_timeout_create(void *loop, int sec, int nsec, void *ev);\n\
int mk_event_del(void *loop, void *ev);\n\
int mk_event_timeout_destroy(void *loop, void *ev);\n\
int flb_input_chunk_protect(void *ins);\n\
int flb_input_chunk_set_limits(void *ins);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_loop_owner_undeclarable_operations.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic loop-owner contracts load")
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
                "skipping Clang-dependent w47_loop_owner_undeclarable_operations test: {reason}"
            );
            false
        }
    }
}

fn analyze_with_facts(
    body: &str,
    facts: Option<Arc<RunSyncFacts>>,
) -> (&'static str, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = scoped_sync_facts(facts.clone(), || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts(),
        )
    })
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));

    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            scoped_sync_facts(facts, || check_legacy_safety_certificate(certificate))
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let diagnostics = summary
        .and_then(|summary| summary.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.kind.clone())
                .collect()
        })
        .unwrap_or_default();
    (status, diagnostics)
}

fn expect_safe(label: &str, body: &str, facts: Option<Arc<RunSyncFacts>>) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_with_facts(body, facts);
    assert_eq!(
        status, "Safe",
        "{label}: expected Safe, got {status} with diagnostics {diagnostics:?}\n{body}"
    );
}

fn expect_unknown(label: &str, body: &str, facts: Option<Arc<RunSyncFacts>>) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_with_facts(body, facts);
    assert_eq!(
        status, "Unknown",
        "{label}: expected Unknown, got {status} with diagnostics {diagnostics:?}\n{body}"
    );
}

#[test]
fn positive_same_owner_discharged_collector_ops_certify_safe() {
    let discharged = Arc::new(RunSyncFacts::from_verdicts(
        [
            ("w", "flb_input_collector_pause", SiteDecision::Discharged),
            ("w", "flb_input_collector_running", SiteDecision::Discharged),
        ],
        [],
        ["P-INSTANCE".to_owned()],
    ));
    expect_safe(
        "same-owner discharged mutate collector op with clean custody",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_pause(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&discharged)),
    );
    expect_safe(
        "same-owner discharged read collector op with clean custody",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_running(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(discharged),
    );
}

#[test]
fn negative_undeclared_collector_registrations_fail_closed() {
    let all_discharged = Arc::new(RunSyncFacts::from_verdicts(
        [
            (
                "w",
                "flb_input_set_collector_time",
                SiteDecision::Discharged,
            ),
            (
                "w",
                "flb_input_set_collector_event",
                SiteDecision::Discharged,
            ),
            (
                "w",
                "flb_input_set_collector_socket",
                SiteDecision::Discharged,
            ),
        ],
        [],
        [],
    ));
    expect_unknown(
        "undeclared flb_input_set_collector_time fails closed even with sync facts",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_set_collector_time(1, 0, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared flb_input_set_collector_event fails closed",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_set_collector_event(3, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared flb_input_set_collector_socket fails closed",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_set_collector_socket(4, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(all_discharged),
    );
}

#[test]
fn negative_undeclared_monkey_event_ops_and_wrappers_fail_closed() {
    let all_discharged = Arc::new(RunSyncFacts::from_verdicts(
        [
            ("w", "mk_event_add", SiteDecision::Discharged),
            ("w", "mk_event_timeout_create", SiteDecision::Discharged),
            ("w", "mk_event_del", SiteDecision::Discharged),
            ("w", "mk_event_timeout_destroy", SiteDecision::Discharged),
            ("w", "flb_input_chunk_protect", SiteDecision::Discharged),
            ("w", "flb_input_chunk_set_limits", SiteDecision::Discharged),
        ],
        [],
        [],
    ));
    expect_unknown(
        "undeclared mk_event_add fails closed",
        "int w(void) {\n\
             void *loop = x_alloc(32);\n\
             if (!loop) { return -1; }\n\
             void *ev = x_alloc(16);\n\
             if (!ev) { x_free_nonnull(loop); return -1; }\n\
             int rc = mk_event_add(loop, 3, 1, 1, ev);\n\
             x_free_nonnull(ev);\n\
             x_free_nonnull(loop);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared mk_event_timeout_create fails closed",
        "int w(void) {\n\
             void *loop = x_alloc(32);\n\
             if (!loop) { return -1; }\n\
             void *ev = x_alloc(16);\n\
             if (!ev) { x_free_nonnull(loop); return -1; }\n\
             int rc = mk_event_timeout_create(loop, 1, 0, ev);\n\
             x_free_nonnull(ev);\n\
             x_free_nonnull(loop);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared mk_event_del fails closed",
        "int w(void) {\n\
             void *loop = x_alloc(32);\n\
             if (!loop) { return -1; }\n\
             void *ev = x_alloc(16);\n\
             if (!ev) { x_free_nonnull(loop); return -1; }\n\
             int rc = mk_event_del(loop, ev);\n\
             x_free_nonnull(ev);\n\
             x_free_nonnull(loop);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared mk_event_timeout_destroy fails closed",
        "int w(void) {\n\
             void *loop = x_alloc(32);\n\
             if (!loop) { return -1; }\n\
             void *ev = x_alloc(16);\n\
             if (!ev) { x_free_nonnull(loop); return -1; }\n\
             int rc = mk_event_timeout_destroy(loop, ev);\n\
             x_free_nonnull(ev);\n\
             x_free_nonnull(loop);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared pause wrapper flb_input_chunk_protect fails closed",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_chunk_protect(ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&all_discharged)),
    );
    expect_unknown(
        "undeclared resume wrapper flb_input_chunk_set_limits fails closed",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_chunk_set_limits(ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(all_discharged),
    );
}

#[test]
fn negative_absent_refused_unresolved_and_merged_sync_facts_fail_closed() {
    let body = "int w(void) {\n\
                    void *ins = x_alloc(32);\n\
                    if (!ins) { return -1; }\n\
                    int rc = flb_input_collector_pause(1, ins);\n\
                    x_free_nonnull(ins);\n\
                    return rc;\n\
                }";

    // 1. Per-unit route derives no thread (no RunSyncFacts installed).
    expect_unknown("absent RunSyncFacts fails closed", body, None);

    // 2. Cross-thread census refusal.
    let refused = Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Refused)],
        [],
        [],
    ));
    expect_unknown("Refused census verdict fails closed", body, Some(refused));

    // 3. Unresolved hop / yielding coroutine / unfixed mode.
    let unresolved = Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Unresolved)],
        [],
        [],
    ));
    expect_unknown(
        "Unresolved census verdict fails closed",
        body,
        Some(unresolved),
    );

    // 4. Merged facts where one unit discharged and another refused: refusal is absorbing.
    let unit_ok = RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Discharged)],
        [],
        [],
    );
    let unit_bad = RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Refused)],
        [],
        [],
    );
    let merged = Arc::new(RunSyncFacts::merge_all([unit_ok, unit_bad]));
    expect_unknown(
        "merged Discharged+Refused RunSyncFacts fails closed",
        body,
        Some(merged),
    );

    // 5. Discharge for a different caller or different callee does not leak to ("w", pause).
    let wrong_pair = Arc::new(RunSyncFacts::from_verdicts(
        [
            (
                "other_caller",
                "flb_input_collector_pause",
                SiteDecision::Discharged,
            ),
            ("w", "flb_input_collector_running", SiteDecision::Discharged),
        ],
        [],
        [],
    ));
    expect_unknown(
        "discharge of unrelated caller/callee pair fails closed",
        body,
        Some(wrong_pair),
    );
}

#[test]
fn kernel_loop_owner_enforces_same_owner_vs_cross_thread_and_unresolved() {
    // Functions:
    // 0: engine_loop (owner of NonThreaded)
    // 1: worker_loop (owner of Threaded)
    // 2: same_owner_cb (called from engine_loop with NonThreaded mode)
    // 3: cross_thread_caller (called from worker_loop with NonThreaded mode)
    // 4: unfixed_mode_caller (called from engine_loop with Either mode)
    // 5: unresolved_caller (inherits unresolved reason)
    let mut unresolved = BTreeMap::new();
    unresolved.insert(
        5,
        BTreeSet::from(["address taken outside recognised hop".to_owned()]),
    );

    let program = ThreadProgram {
        functions: vec![
            "engine_loop".to_owned(),
            "worker_loop".to_owned(),
            "same_owner_cb".to_owned(),
            "cross_thread_caller".to_owned(),
            "unfixed_mode_caller".to_owned(),
            "unresolved_caller".to_owned(),
        ],
        roots: vec![
            ThreadRoot {
                function: 0,
                context: Context {
                    thread: "T_engine".to_owned(),
                    mode: Mode::NonThreaded,
                },
            },
            ThreadRoot {
                function: 1,
                context: Context {
                    thread: "T_worker".to_owned(),
                    mode: Mode::Threaded,
                },
            },
        ],
        edges: vec![
            Edge {
                caller: 0,
                callee: 2,
                hop: HopKind::CollectorRegistry,
                effect: ModeEffect::Dispatch(Mode::NonThreaded),
            },
            Edge {
                caller: 1,
                callee: 3,
                hop: HopKind::Direct,
                effect: ModeEffect::Dispatch(Mode::NonThreaded),
            },
            Edge {
                caller: 0,
                callee: 4,
                hop: HopKind::Direct,
                effect: ModeEffect::Dispatch(Mode::Either),
            },
            Edge {
                caller: 0,
                callee: 5,
                hop: HopKind::Direct,
                effect: ModeEffect::Dispatch(Mode::NonThreaded),
            },
        ],
        spawns: Vec::new(),
        unresolved,
        coroutine_bodies: Vec::new(),
        yields: BTreeMap::new(),
    };

    let derived = derive(&program);
    let owners = Owners::from_dispatchers(Some(&derived[0]), Some(&derived[1]));
    assert_eq!(owners.non_threaded.as_deref(), Some("T_engine"));
    assert_eq!(owners.threaded.as_deref(), Some("T_worker"));

    assert!(
        matches!(
            owner_verdict(&derived[2], &owners),
            OwnerVerdict::Discharged { .. }
        ),
        "same-owner callback must discharge"
    );
    assert!(
        matches!(
            owner_verdict(&derived[3], &owners),
            OwnerVerdict::NotDischarged { .. }
        ),
        "cross-thread caller must be refused"
    );
    assert!(
        matches!(
            owner_verdict(&derived[4], &owners),
            OwnerVerdict::Unresolved { .. }
        ),
        "unfixed Either mode must stay unresolved"
    );
    assert!(
        matches!(
            owner_verdict(&derived[5], &owners),
            OwnerVerdict::Unresolved { .. }
        ),
        "unresolved caller must stay unresolved"
    );
}
