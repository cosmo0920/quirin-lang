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

//! Card **W47-LOOP-OWNER-FIELD-KEYED-V-AND-F** — LLP64-safe conformance suite
//! verifying fail-closed over-approximation for field-keyed V/V* vtable
//! dispatch and unconfigured threaded-flag (hop F) branching in the
//! thread-entry / loop-owner census:
//!
//! * **Field-keyed V/V* over-approximation (`thread_entry_census::read_program`
//!   + `qcore_core::loop_owner`)**: when two plugins (`in_tail` and `in_other`)
//!   both register `cb_pause`, a vtable dispatch `ins->p->cb_pause(ins)` inside
//!   `flb_input_plugin_pause` attributes edges to *every* registrant of
//!   `cb_pause` (never narrowing away a cross-thread caller).
//! * **Unconfigured threaded-flag F refusal**: a test root `T` calling
//!   `flb_input_pause` without configuration flow starts in `Mode::Either`,
//!   forks into the `Require(NonThreaded)` branch (`if (!flb_input_is_threaded(ins))`),
//!   and reaches every `cb_pause` registrant on `(T, NonThreaded)`, producing
//!   `OwnerVerdict::NotDischarged` (`SiteDecision::Refused`) and keeping the
//!   gateway verdict `Unknown` (never `Safe`).
//! * **Unfixed `Mode::Either` refusal**: a site reached directly in
//!   `Mode::Either` without a fixed mode never discharges (`OwnerVerdict::Unresolved`
//!   or `OwnerVerdict::NotDischarged`) and fails closed as `Unknown`.
//! * **Same-owner positive control**: a declared `resource_loop_owner`
//!   operation whose derived contexts all run on the single derived owner of
//!   their fixed mode discharges (`OwnerVerdict::Discharged`), and with
//!   `RunSyncFacts` installed via `scoped_sync_facts` (wrapping both
//!   `analyze_unrestricted_c11` and `check_legacy_safety_certificate`)
//!   certifies `Safe`.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain
//! `long`/`unsigned long` at contract positions, no `typedef enum`, no hosted
//! headers).

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision, scoped as scoped_sync_facts};
use qcore_c_gateway::thread_entry_census::{
    CensusFile, FLUENT_BIT_HOPS, ReadEffect, ReadHop, ReadMode, read_program,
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

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_loop_owner_field_keyed_v_and_f.qv".to_owned(),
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
                "skipping Clang-dependent w47_loop_owner_field_keyed_v_and_f test: {reason}"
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

/// Convert a `CensusReading` into a `ThreadProgram` using the standard hop and
/// mode mapping so `qcore_core::loop_owner::derive` can decide every site.
fn to_thread_program(
    reading: &qcore_c_gateway::thread_entry_census::CensusReading,
) -> ThreadProgram {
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

#[test]
fn census_field_keyed_vtable_and_unconfigured_f_over_approximate_and_refuse() {
    // Mini closed program mirroring Fluent Bit's in_tail + in_other plugins
    // and a threaded test calling flb_input_pause without configuration flow.
    let engine_src = "\
        void engine_loop(void *evl) {\n\
            flb_input_collector_fd(evl);\n\
        }\n\
        void flb_input_collector_fd(void *coll) {\n\
            coll->cb_collect(coll);\n\
        }\n\
        void flb_input_plugin_pause(void *ins) {\n\
            ins->p->cb_pause(ins);\n\
        }\n\
        void flb_input_pause(void *ins) {\n\
            if (flb_input_is_threaded(ins)) {\n\
                enqueue_pause(ins);\n\
            } else {\n\
                flb_input_plugin_pause(ins);\n\
            }\n\
        }\n\
        void enqueue_pause(void *ins) { (void)ins; }\n\
    ";
    let tail_src = "\
        int cb_tail_collect(void *ins) {\n\
            return flb_input_collector_pause(1, ins);\n\
        }\n\
        void cb_tail_pause(void *ins) {\n\
            flb_input_collector_pause(1, ins);\n\
        }\n\
        struct flb_input_plugin in_tail_plugin = {\n\
            .cb_pause = cb_tail_pause,\n\
        };\n\
        void in_tail_init(void *ins) {\n\
            flb_input_set_collector_time(1, cb_tail_collect, ins);\n\
        }\n\
    ";
    let other_src = "\
        void cb_other_pause(void *ins) {\n\
            flb_input_collector_pause(2, ins);\n\
        }\n\
        struct flb_input_plugin in_other_plugin = {\n\
            .cb_pause = cb_other_pause,\n\
        };\n\
    ";
    let test_src = "\
        void test_tail_threaded_pause(void *ins) {\n\
            flb_worker_create(engine_loop, ins);\n\
            flb_input_pause(ins);\n\
        }\n\
        struct test_list TEST_LIST = {\n\
            { \"tail_threaded\", test_tail_threaded_pause }\n\
        };\n\
    ";

    let reading = read_program(
        &[
            CensusFile {
                path: "src/flb_input.c".to_owned(),
                text: engine_src.to_owned(),
            },
            CensusFile {
                path: "plugins/in_tail/tail.c".to_owned(),
                text: tail_src.to_owned(),
            },
            CensusFile {
                path: "plugins/in_other/other.c".to_owned(),
                text: other_src.to_owned(),
            },
            CensusFile {
                path: "tests/runtime/in_tail.c".to_owned(),
                text: test_src.to_owned(),
            },
        ],
        &FLUENT_BIT_HOPS,
    );

    let plugin_pause_id = reading
        .index("flb_input_plugin_pause")
        .expect("flb_input_plugin_pause indexed");
    let tail_pause_id = reading
        .index("cb_tail_pause")
        .expect("cb_tail_pause indexed");
    let other_pause_id = reading
        .index("cb_other_pause")
        .expect("cb_other_pause indexed");
    let tail_collect_id = reading
        .index("cb_tail_collect")
        .expect("cb_tail_collect indexed");

    // Field-keyed V dispatch attributes flb_input_plugin_pause to BOTH
    // cb_tail_pause and cb_other_pause.
    assert!(
        reading.edges.iter().any(|e| {
            e.caller == plugin_pause_id && e.callee == tail_pause_id && e.hop == ReadHop::Vtable
        }),
        "field-keyed V must attribute cb_tail_pause"
    );
    assert!(
        reading.edges.iter().any(|e| {
            e.caller == plugin_pause_id && e.callee == other_pause_id && e.hop == ReadHop::Vtable
        }),
        "field-keyed V must attribute cb_other_pause (sound over-approximation)"
    );

    // Derive contexts and check owner verdicts.
    let program = to_thread_program(&reading);
    let derived = derive(&program);
    let owners = Owners::from_dispatchers(
        reading.engine_dispatcher.map(|id| &derived[id]),
        reading.worker_dispatcher.map(|id| &derived[id]),
    );
    assert_eq!(owners.non_threaded.as_deref(), Some("engine_loop"));

    // Both cb_tail_pause and cb_other_pause are reached on test thread `T` in
    // NonThreaded mode (unconfigured F fork + field-keyed V), so both MUST
    // be refused (`NotDischarged`), never narrowed away.
    let tail_pause_verdict = owner_verdict(&derived[tail_pause_id], &owners);
    assert!(
        matches!(
            tail_pause_verdict,
            OwnerVerdict::NotDischarged { ref context, .. }
                if context.thread == "T" && context.mode == Mode::NonThreaded
        ),
        "cb_tail_pause must be refused on (T, NonThreaded), got {tail_pause_verdict:?}"
    );

    let other_pause_verdict = owner_verdict(&derived[other_pause_id], &owners);
    assert!(
        matches!(
            other_pause_verdict,
            OwnerVerdict::NotDischarged { ref context, .. }
                if context.thread == "T" && context.mode == Mode::NonThreaded
        ),
        "cb_other_pause must be refused on (T, NonThreaded), got {other_pause_verdict:?}"
    );

    // Meanwhile, cb_tail_collect is dispatched solely by flb_input_collector_fd
    // on engine_loop in NonThreaded mode -> Discharged (same-owner positive control).
    let tail_collect_verdict = owner_verdict(&derived[tail_collect_id], &owners);
    assert!(
        matches!(tail_collect_verdict, OwnerVerdict::Discharged { .. }),
        "cb_tail_collect runs only on engine_loop and must discharge, got {tail_collect_verdict:?}"
    );

    // Feed the census decisions into RunSyncFacts and verify gateway enforcement.
    let facts = Arc::new(RunSyncFacts::from_verdicts(
        [
            (
                "w",
                "flb_input_collector_pause",
                verdict_to_decision(&other_pause_verdict),
            ),
            (
                "w",
                "flb_input_collector_resume",
                verdict_to_decision(&tail_collect_verdict),
            ),
        ],
        [],
        ["P-INSTANCE".to_owned()],
    ));

    // Refused via field-keyed V + unconfigured F -> Unknown (never Safe).
    expect_unknown(
        "field-keyed V + unconfigured F refusal blocks loop-owner discharge",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_pause(2, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(Arc::clone(&facts)),
    );

    // Same-owner positive control -> Safe with recheckable certificate.
    expect_safe(
        "same-owner engine_loop collector site certifies Safe",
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
fn unfixed_either_mode_refuses_and_blocks_gateway_discharge() {
    // Direct kernel check: a function running on the engine owner thread
    // `engine_loop` with an unfixed threaded flag (`Mode::Either`) must stay
    // `Unresolved` (never `Discharged`), and the gateway must fail closed.
    let program = ThreadProgram {
        functions: vec!["engine_loop".to_owned(), "worker_loop".to_owned()],
        roots: vec![
            ThreadRoot {
                function: 0,
                context: Context {
                    thread: "engine_loop".to_owned(),
                    mode: Mode::Either,
                },
            },
            ThreadRoot {
                function: 1,
                context: Context {
                    thread: "worker_loop".to_owned(),
                    mode: Mode::Threaded,
                },
            },
        ],
        ..Default::default()
    };
    let derived = derive(&program);
    let owners = Owners {
        non_threaded: Some("engine_loop".to_owned()),
        threaded: Some("worker_loop".to_owned()),
    };
    let verdict = owner_verdict(&derived[0], &owners);
    assert!(
        matches!(verdict, OwnerVerdict::Unresolved { .. }),
        "Mode::Either on engine_loop must stay Unresolved, got {verdict:?}"
    );

    let facts = Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", verdict_to_decision(&verdict))],
        [],
        [],
    ));
    expect_unknown(
        "unfixed Mode::Either stays Unresolved and fails closed as Unknown",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_pause(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        Some(facts),
    );
    // Absent RunSyncFacts also fails closed as Unknown.
    expect_unknown(
        "absent RunSyncFacts fails closed as Unknown",
        "int w(void) {\n\
             void *ins = x_alloc(32);\n\
             if (!ins) { return -1; }\n\
             int rc = flb_input_collector_pause(1, ins);\n\
             x_free_nonnull(ins);\n\
             return rc;\n\
         }",
        None,
    );
}
