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

//! Card **W47-LOOP-OWNER-UNTYPED-SITES** — LLP64-safe conformance suite
//! verifying fail-closed fallback for untyped field dispatch sites and untyped
//! field registrations in the thread-entry / loop-owner census:
//!
//! * **Untyped dispatch site fallback (`thread_entry_census::read_program_typed`)**:
//!   when Clang's typed reading does not see a field dispatch site (e.g. a file
//!   outside the production build, an unreachable header line, or a unit that
//!   failed Clang parsing), the site keeps the field-keyed reading
//!   (`dispatch_typing["untyped"]`), attributing edges to *every* registrant of
//!   the field and never narrowing away a cross-thread caller (`NotDischarged`
//!   → gateway `Unknown`).
//! * **Empty dispatch record-set fallback (fail-closed hardening)**: a
//!   `TypedFacts::dispatches` entry with an empty record set falls back to
//!   `Typing::Untyped` instead of narrowing away typed registrants.
//! * **Untyped registration vs typed disjoint dispatch**: an untyped
//!   registration (e.g. an unbuilt plugin's `.cb_collect` without a typed store
//!   fact) is keyed `Any` and is still reached by a typed cross-struct dispatch
//!   (refused on `T` → gateway `Unknown`), whereas a registrant whose store is
//!   typed with a strictly disjoint record (`struct flb_input_collector` vs
//!   `struct flbgo_input_plugin`) is excluded from the cross-struct dispatch
//!   and discharges on its single derived owner (`Discharged` → gateway `Safe`).
//! * **Unmatched dispatch site**: a dispatch with `TypedRecord::Unmatched`
//!   (cast, union, or anonymous record) marks every registrant of the field
//!   unresolved (`OwnerVerdict::Unresolved` → gateway `Unknown`).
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
use qcore_c_gateway::thread_entry_census::{
    CensusFile, CensusReading, FLUENT_BIT_HOPS, ReadEffect, ReadHop, ReadMode, read_program_typed,
};
use qcore_c_gateway::typed_dispatch_census::{
    ParameterStore, TypedFacts, TypedRecord, dispatch_key,
};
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
extern fn flb_input_collector_resume(coll_id: i32, ins: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_loop_owner(ins, mutate);\n\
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
int flb_input_collector_resume(int coll_id, void *ins);\n";

const ENGINE_SRC: &str = "\
void engine_loop(void *evl) {\n\
    flb_input_collector_fd(evl);\n\
}\n\
void flb_input_collector_fd(void *coll) {\n\
    coll->cb_collect(coll);\n\
}\n";

const TAIL_SRC: &str = "\
int cb_tail_collect(void *ins) {\n\
    return flb_input_collector_resume(1, ins);\n\
}\n\
void in_tail_init(void *ins) {\n\
    flb_input_set_collector_time(1, cb_tail_collect, ins);\n\
}\n";

const UNIX_SRC: &str = "\
int cb_unix_collect(void *ins) {\n\
    return flb_input_collector_pause(2, ins);\n\
}\n\
struct flb_input_plugin in_unix_plugin = {\n\
    .cb_collect = cb_unix_collect,\n\
};\n";

const PROXY_SRC: &str = "\
void go_proxy_dispatch(void *plugin) {\n\
    plugin->cb_collect(plugin);\n\
}\n";

const TEST_SRC: &str = "\
void test_proxy_entry(void *ins) {\n\
    flb_worker_create(engine_loop, ins);\n\
    go_proxy_dispatch(ins);\n\
}\n\
struct test_list TEST_LIST = {\n\
    { \"proxy_entry\", test_proxy_entry }\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_loop_owner_untyped_sites.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent w47_loop_owner_untyped_sites test: {reason}");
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

fn to_thread_program(reading: &CensusReading) -> ThreadProgram {
    let map_mode = |m: ReadMode| match m {
        ReadMode::NonThreaded => Mode::NonThreaded,
        ReadMode::Threaded => Mode::Threaded,
    };
    let map_effect = |e: ReadEffect| match e {
        ReadEffect::Keep => ModeEffect::Keep,
        ReadEffect::Require(m) => ModeEffect::Require(map_mode(m)),
        ReadEffect::Dispatch(m) => ModeEffect::Dispatch(map_mode(m)),
    };
    let map_hop = |h: ReadHop| match h {
        ReadHop::Direct => HopKind::Direct,
        ReadHop::Vtable => HopKind::Vtable,
        ReadHop::CollectorRegistry => HopKind::CollectorRegistry,
        ReadHop::Coroutine => HopKind::Coroutine,
    };
    ThreadProgram {
        functions: reading.functions.clone(),
        roots: reading
            .roots
            .iter()
            .map(|(fn_id, thread)| ThreadRoot {
                function: *fn_id,
                context: Context {
                    thread: thread.clone(),
                    mode: Mode::Either,
                },
            })
            .collect(),
        edges: reading
            .edges
            .iter()
            .map(|edge| Edge {
                caller: edge.caller,
                callee: edge.callee,
                hop: map_hop(edge.hop),
                effect: map_effect(edge.effect),
            })
            .collect(),
        spawns: reading.spawns.clone(),
        unresolved: reading.unresolved.clone(),
        coroutine_bodies: reading.coroutine_bodies.clone(),
        yields: reading.yields.clone(),
    }
}

fn verdict_to_decision(verdict: &OwnerVerdict) -> SiteDecision {
    match verdict {
        OwnerVerdict::Discharged { .. } => SiteDecision::Discharged,
        OwnerVerdict::NotDischarged { .. } => SiteDecision::Refused,
        OwnerVerdict::Unresolved { .. } => SiteDecision::Unresolved,
    }
}

fn base_files() -> Vec<CensusFile> {
    vec![
        CensusFile {
            path: "src/flb_input.c".to_owned(),
            text: ENGINE_SRC.to_owned(),
        },
        CensusFile {
            path: "plugins/in_tail/tail.c".to_owned(),
            text: TAIL_SRC.to_owned(),
        },
        CensusFile {
            path: "plugins/in_unix_socket/unix_socket.c".to_owned(),
            text: UNIX_SRC.to_owned(),
        },
        CensusFile {
            path: "src/proxy/go/go.c".to_owned(),
            text: PROXY_SRC.to_owned(),
        },
        CensusFile {
            path: "tests/runtime/in_tail.c".to_owned(),
            text: TEST_SRC.to_owned(),
        },
    ]
}

/// Base typed facts where `flb_input_collector_fd` and `collector_create` are
/// typed for `struct flb_input_collector`, while `src/proxy/go/go.c` is
/// omitted (untyped) unless added by the caller.
fn base_typed_facts() -> TypedFacts {
    let mut typed = TypedFacts::default();
    typed.dispatches.insert(
        dispatch_key("src/flb_input.c", 5, "cb_collect"),
        BTreeSet::from([TypedRecord::Record(
            "struct flb_input_collector".to_owned(),
        )]),
    );
    typed.parameter_stores.insert(ParameterStore {
        function: "collector_create".to_owned(),
        record: "struct flb_input_collector".to_owned(),
        field: "cb_collect".to_owned(),
        parameter: "cb".to_owned(),
    });
    typed
}

#[test]
fn untyped_dispatch_site_falls_back_to_field_keyed_and_refuses_cross_thread() {
    let typed = base_typed_facts();
    let reading = read_program_typed(&base_files(), &FLUENT_BIT_HOPS, None, Some(&typed));

    // `src/proxy/go/go.c:2:cb_collect` is absent from TypedFacts -> untyped.
    assert!(
        reading
            .dispatch_typing
            .get("untyped")
            .is_some_and(|sites| sites.contains(&"src/proxy/go/go.c:2:cb_collect".to_owned())),
        "missing dispatch must be recorded as untyped, got {:?}",
        reading.dispatch_typing
    );

    let proxy_id = reading
        .index("go_proxy_dispatch")
        .expect("go_proxy_dispatch indexed");
    let tail_id = reading
        .index("cb_tail_collect")
        .expect("cb_tail_collect indexed");

    // Untyped dispatch keeps the field-keyed reading and reaches even a typed
    // registrant (`cb_tail_collect`), never dropping the cross-thread caller.
    assert!(
        reading.edges.iter().any(|e| {
            e.caller == proxy_id && e.callee == tail_id && e.hop == ReadHop::CollectorRegistry
        }),
        "untyped dispatch must reach cb_tail_collect"
    );

    let program = to_thread_program(&reading);
    let derived = derive(&program);
    let owners = Owners::from_dispatchers(
        reading.engine_dispatcher.map(|id| &derived[id]),
        reading.worker_dispatcher.map(|id| &derived[id]),
    );
    assert_eq!(owners.non_threaded.as_deref(), Some("engine_loop"));

    let tail_verdict = owner_verdict(&derived[tail_id], &owners);
    assert!(
        !matches!(tail_verdict, OwnerVerdict::Discharged { .. }),
        "cross-thread untyped dispatch must prevent discharge, got {tail_verdict:?}"
    );

    let facts = Arc::new(RunSyncFacts::from_verdicts(
        [(
            "w",
            "flb_input_collector_resume",
            verdict_to_decision(&tail_verdict),
        )],
        [],
        ["P-INSTANCE".to_owned()],
    ));
    expect_unknown(
        "untyped cross-thread dispatch refuses loop-owner discharge",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_resume(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(facts),
    );
}

#[test]
fn empty_dispatch_record_set_falls_back_to_untyped_fail_closed() {
    let mut typed = base_typed_facts();
    // Explicitly insert an empty record set for `go.c:2:cb_collect`.
    typed.dispatches.insert(
        dispatch_key("src/proxy/go/go.c", 2, "cb_collect"),
        BTreeSet::new(),
    );

    let reading = read_program_typed(&base_files(), &FLUENT_BIT_HOPS, None, Some(&typed));
    assert!(
        reading
            .dispatch_typing
            .get("untyped")
            .is_some_and(|sites| sites.contains(&"src/proxy/go/go.c:2:cb_collect".to_owned())),
        "empty dispatch record set must fall back to untyped, got {:?}",
        reading.dispatch_typing
    );

    let proxy_id = reading
        .index("go_proxy_dispatch")
        .expect("go_proxy_dispatch indexed");
    let tail_id = reading
        .index("cb_tail_collect")
        .expect("cb_tail_collect indexed");
    assert!(
        reading
            .edges
            .iter()
            .any(|e| e.caller == proxy_id && e.callee == tail_id),
        "empty dispatch record set must not narrow away cb_tail_collect"
    );
}

#[test]
fn typed_disjoint_dispatch_excludes_typed_registrant_but_still_reaches_untyped_registrant() {
    let mut typed = base_typed_facts();
    // Type `go.c:2:cb_collect` as `struct flbgo_input_plugin`, disjoint from
    // `struct flb_input_collector`, while leaving `unix_socket.c`'s `.cb_collect`
    // store untyped (`Keyed::Any`).
    typed.dispatches.insert(
        dispatch_key("src/proxy/go/go.c", 2, "cb_collect"),
        BTreeSet::from([TypedRecord::Record(
            "struct flbgo_input_plugin".to_owned(),
        )]),
    );

    let reading = read_program_typed(&base_files(), &FLUENT_BIT_HOPS, None, Some(&typed));
    assert!(
        reading
            .dispatch_typing
            .get("typed")
            .is_some_and(|sites| sites.contains(&"src/proxy/go/go.c:2:cb_collect".to_owned())),
        "typed proxy dispatch must be recorded as typed, got {:?}",
        reading.dispatch_typing
    );

    let proxy_id = reading
        .index("go_proxy_dispatch")
        .expect("go_proxy_dispatch indexed");
    let tail_id = reading
        .index("cb_tail_collect")
        .expect("cb_tail_collect indexed");
    let unix_id = reading
        .index("cb_unix_collect")
        .expect("cb_unix_collect indexed");

    // Typed disjoint dispatch excludes typed `cb_tail_collect`...
    assert!(
        !reading
            .edges
            .iter()
            .any(|e| e.caller == proxy_id && e.callee == tail_id),
        "disjoint typed dispatch must not reach typed cb_tail_collect"
    );
    // ...but MUST still reach untyped `cb_unix_collect` (sound fallback).
    assert!(
        reading
            .edges
            .iter()
            .any(|e| e.caller == proxy_id && e.callee == unix_id),
        "untyped registrant cb_unix_collect must still be reached by typed cross-struct dispatch"
    );

    let program = to_thread_program(&reading);
    let derived = derive(&program);
    let owners = Owners::from_dispatchers(
        reading.engine_dispatcher.map(|id| &derived[id]),
        reading.worker_dispatcher.map(|id| &derived[id]),
    );
    assert_eq!(owners.non_threaded.as_deref(), Some("engine_loop"));

    // Typed disjoint dispatch leaves `cb_tail_collect` reachable only from
    // `engine_loop` (not `go_proxy_dispatch`), whereas untyped `cb_unix_collect`
    // is reached from cross-thread `go_proxy_dispatch` and never discharges.
    let tail_roots: std::collections::BTreeSet<&str> = derived[tail_id]
        .contexts
        .iter()
        .map(|ctx| ctx.thread.as_str())
        .collect();
    assert!(
        tail_roots.contains("engine_loop") && !tail_roots.contains("go_proxy_dispatch"),
        "typed disjoint dispatch leaves cb_tail_collect on engine_loop only, got {tail_roots:?}"
    );
    let unix_verdict = owner_verdict(&derived[unix_id], &owners);
    assert!(
        !matches!(unix_verdict, OwnerVerdict::Discharged { .. }),
        "untyped cb_unix_collect reached by cross-thread T must not discharge, got {unix_verdict:?}"
    );

    let facts = Arc::new(RunSyncFacts::from_verdicts(
        [
            (
                "w",
                "flb_input_collector_pause",
                verdict_to_decision(&unix_verdict),
            ),
            (
                "w",
                "flb_input_collector_resume",
                SiteDecision::Discharged,
            ),
        ],
        [],
        ["P-INSTANCE".to_owned()],
    ));

    expect_unknown(
        "untyped registrant reached by typed cross-struct dispatch fails closed as Unknown",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_pause(2, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&facts)),
    );

    expect_safe(
        "typed disjoint dispatch discharges same-owner cb_tail_collect as Safe",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_resume(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(facts),
    );
}

#[test]
fn unmatched_dispatch_site_marks_registrants_unresolved_and_blocks_safe() {
    let mut typed = base_typed_facts();
    typed.dispatches.insert(
        dispatch_key("src/proxy/go/go.c", 2, "cb_collect"),
        BTreeSet::from([TypedRecord::Unmatched(
            "an explicit cast on the dispatch's object path".to_owned(),
        )]),
    );

    let reading = read_program_typed(&base_files(), &FLUENT_BIT_HOPS, None, Some(&typed));
    assert!(
        reading
            .dispatch_typing
            .get("unmatched")
            .is_some_and(|sites| sites.contains(&"src/proxy/go/go.c:2:cb_collect".to_owned())),
        "unmatched dispatch must be recorded as unmatched, got {:?}",
        reading.dispatch_typing
    );

    let tail_id = reading
        .index("cb_tail_collect")
        .expect("cb_tail_collect indexed");
    assert!(
        reading
            .unresolved
            .get(&tail_id)
            .is_some_and(|reasons| reasons.iter().any(|r| r.contains("not matched"))),
        "unmatched dispatch must mark cb_tail_collect unresolved, got {:?}",
        reading.unresolved.get(&tail_id)
    );

    let program = to_thread_program(&reading);
    let derived = derive(&program);
    let owners = Owners::from_dispatchers(
        reading.engine_dispatcher.map(|id| &derived[id]),
        reading.worker_dispatcher.map(|id| &derived[id]),
    );
    let tail_verdict = owner_verdict(&derived[tail_id], &owners);
    assert!(
        matches!(tail_verdict, OwnerVerdict::Unresolved { .. }),
        "unmatched dispatch must yield OwnerVerdict::Unresolved, got {tail_verdict:?}"
    );

    let facts = Arc::new(RunSyncFacts::from_verdicts(
        [(
            "w",
            "flb_input_collector_resume",
            verdict_to_decision(&tail_verdict),
        )],
        [],
        ["P-INSTANCE".to_owned()],
    ));
    expect_unknown(
        "unmatched dispatch keeps gateway verdict Unknown",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_resume(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(facts),
    );
}
