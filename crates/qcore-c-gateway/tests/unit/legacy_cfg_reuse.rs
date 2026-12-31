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

//! Card UNIT-CFG-BUILD-REUSE. Every hit in a test build is built again and
//! compared, so each test here that reaches a hit also checks it, and so does
//! every other test of this crate that analyses a unit.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::check::{Counts, DROPPED, LAST};
use super::*;
use crate::contract_dependencies::{Recording, UnitRecord, relied, within};
use crate::legacy_c::{build_function_cfg, build_function_cfg_with, tokenize};
use qcore_schemas::contract::{
    DerivedExtent, ResourceApiKind, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::contract_consultation as log;

const SOURCE: &str = "void *malloc(__SIZE_TYPE__ n); void free(void *p);\n\
    int f(char **out) { char *p = malloc(4); if (*out) { free(p); return 1; } *out = p; return 0; }\n";

fn contracts() -> ResourceContracts {
    ResourceContracts::new([
        ("malloc", ResourceApiKind::Acquire),
        ("free", ResourceApiKind::Release),
    ])
}

/// The counts of one scope over `work`.
fn counted(work: impl FnOnce()) -> Counts {
    let scope = Scope::open();
    work();
    drop(scope);
    LAST.with(Cell::get)
}

fn with_dropped<T>(part: Part, work: impl FnOnce() -> T) -> T {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            DROPPED.with(|dropped| dropped.set(None));
        }
    }
    let _restore = Restore;
    DROPPED.with(|dropped| dropped.set(Some(part)));
    work()
}

fn message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_default()
}

#[test]
fn an_equal_build_is_answered_once_per_scope_and_never_outside_one() {
    let (tokens, contracts) = (tokenize(SOURCE), contracts());
    let fresh = build_function_cfg(&tokens, "f", &contracts);
    let counts = counted(|| {
        for _ in 0..3 {
            assert_eq!(build_function_cfg(&tokens, "f", &contracts), fresh);
        }
        // Equal by value, not by address.
        assert_eq!(
            build_function_cfg(&tokens.clone(), "f", &contracts.clone()),
            fresh
        );
        // A refusal is an answer too.
        for _ in 0..2 {
            assert!(build_function_cfg(&tokens, "absent", &contracts).is_err());
        }
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (6, 4, 0));
    let again = counted(|| {
        let _ = build_function_cfg(&tokens, "f", &contracts);
    });
    assert_eq!((again.asked, again.hits), (1, 0));
}

/// One scenario per droppable key part: two builds that differ in that part
/// alone and in their answers. With the whole key the second is built; with
/// the part dropped it is answered by the first, and the check refuses it.
#[test]
fn a_key_without_one_of_its_parts_is_caught_by_the_check() {
    let tokens = tokenize(SOURCE);
    let shorter = tokenize(&SOURCE.replace("free(p); return 1;", "return 1;"));
    let base = contracts();
    let mut releasing = contracts();
    releasing.insert("free", ResourceApiKind::Neutral);
    let derived = tokenize("char *d(char *p); char *f(char *p) { return d(p); }\n");
    let mut deriving = contracts();
    deriving.insert_contract(
        "d",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::Derived {
                parameter: 0,
                extent: DerivedExtent::Exact,
                nullable: false,
                const_dropped: false,
            },
            ..ResourceFunctionContract::default()
        },
    );
    let own = ResourceFunctionContract {
        parameters: vec![ResourceParameterMode::Out { nullable: true }],
        ..ResourceFunctionContract::default()
    };
    let plain = |tokens: &[Token], contracts: &ResourceContracts| {
        build_function_cfg(tokens, "f", contracts)
    };
    type Build<'a> = Box<dyn Fn() -> Built + 'a>;
    let scenarios: Vec<(Part, Build<'_>, Build<'_>)> = vec![
        (
            Part::Tokens,
            Box::new(|| plain(&tokens, &base)),
            Box::new(|| plain(&shorter, &base)),
        ),
        (
            Part::Environment,
            Box::new(|| plain(&tokens, &base)),
            Box::new(|| plain(&tokens, &releasing)),
        ),
        (
            Part::Admissions,
            Box::new(|| plain(&derived, &deriving)),
            Box::new(|| build_function_cfg_with(&derived, "f", &deriving, true, false, None)),
        ),
        (
            Part::Own,
            Box::new(|| plain(&tokens, &base)),
            Box::new(|| build_function_cfg_with(&tokens, "f", &base, false, false, Some(&own))),
        ),
        (
            Part::Slot,
            Box::new(|| plain(&tokens, &base)),
            Box::new(|| keep_or_deliver::with_slot("f", "*out", || plain(&tokens, &base))),
        ),
    ];
    for (part, first, second) in &scenarios {
        assert_ne!(
            first(),
            second(),
            "{part:?} does not matter in its scenario"
        );
        let whole = counted(|| {
            let _ = first();
            let _ = second();
        });
        assert_eq!((whole.asked, whole.hits), (2, 0), "{part:?}");
        let caught = catch_unwind(AssertUnwindSafe(|| {
            with_dropped(*part, || {
                let _scope = Scope::open();
                let _ = first();
                let _ = second();
            })
        }))
        .expect_err("a dropped key part must be caught");
        assert!(
            message(caught.as_ref()).contains("differs from a fresh one"),
            "{part:?}: {}",
            message(caught.as_ref())
        );
    }
}

/// A build that writes into every sink, some of them for a nested function.
fn writer(tokens: &[Token], contracts: &ResourceContracts) -> Built {
    log::note("outside", true);
    let built = within("inner", || {
        log::note("looked-up", false);
        relied("candidate");
        within("nested", || relied("nested-candidate"));
        crate::contract_dependencies::body("inner", tokens, 0);
        crate::contract_dependencies::reading_omitted("test");
        crate::contract_dependencies::lifetime_evidence("inner", BTreeSet::from(["m".into()]));
        assert!(arm_obligations::carry_declaration_premise(
            "inner", "r", "premise"
        ));
        Ok(())
    });
    built.and_then(|()| fresh(tokens, contracts))
}

fn fresh(tokens: &[Token], contracts: &ResourceContracts) -> Built {
    super::super::build_function_cfg_fresh(tokens, "f", contracts, false, false, None)
}

type Notes = (UnitRecord, attribution::Attribution, FrameCarriage);

/// Everything `work` leaves in a unit's sinks.
fn notes(work: impl FnOnce()) -> Notes {
    let recording = Recording::start();
    let outer = arm_obligations::Frame::open();
    let frame = arm_obligations::Frame::open();
    work();
    let (carried, attribution) = frame.close();
    drop(outer);
    (recording.finish(), attribution, carried)
}

#[test]
fn a_hit_writes_what_a_build_would_under_the_functions_running_then() {
    let (tokens, contracts) = (tokenize(SOURCE), contracts());
    let request = Request {
        tokens: &tokens,
        function: "f",
        contracts: &contracts,
        admit_derived_returns: false,
        admit_reallocated_returns: false,
        own: None,
    };
    let run = |ask: &dyn Fn() -> Built| {
        within("first", || ask().unwrap());
        within("second", || within("third", || ask().unwrap()));
        ask().unwrap();
    };
    let plain = notes(|| run(&|| writer(&tokens, &contracts)));
    let mut counts = Counts::default();
    let reused = notes(|| {
        counts = counted(|| run(&|| build(&request, |env| writer(&tokens, env))));
    });
    assert_eq!((counts.asked, counts.hits), (3, 2));
    assert_eq!(plain, reused);
    // The controls: each sink was written, a count once per build, and the
    // second build's enclosing functions were given their candidates.
    let (record, attribution, carried) = &reused;
    assert_eq!(
        record.reading_site_omissions,
        BTreeMap::from([("test".into(), 3)])
    );
    assert!(record.functions["third"].found.contains("outside"));
    assert!(record.lifetime_members.contains_key("inner"));
    assert!(attribution.relied["third"].contains("nested-candidate"));
    assert!(attribution.relied["nested"].contains("nested-candidate"));
    assert!(carried.declarations.contains_key("inner"));
}

#[test]
fn a_build_that_reads_unkeyed_state_or_unwinds_is_not_kept() {
    let (tokens, contracts) = (tokenize(SOURCE), contracts());
    let request = Request {
        tokens: &tokens,
        function: "f",
        contracts: &contracts,
        admit_derived_returns: false,
        admit_reallocated_returns: false,
        own: None,
    };
    let builds = Cell::new(0);
    let counts = counted(|| {
        for _ in 0..2 {
            let _ = build(&request, |env| {
                builds.set(builds.get() + 1);
                unkeyed_read();
                fresh(&tokens, env)
            });
        }
    });
    assert_eq!((builds.get(), counts.hits, counts.unkeyed), (2, 0, 2));
    // An unwinding build leaves the enclosing sinks open, with its writes.
    let (record, _, _) = notes(|| {
        let scope = Scope::open();
        let unwound = catch_unwind(AssertUnwindSafe(|| {
            let _ = build(&request, |_| {
                within("inner", || log::note("before", true));
                panic!("unwind");
            });
        }));
        assert!(unwound.is_err());
        assert!(UNKEYED.with(Cell::get).is_none());
        within("after", || log::note("later", true));
        drop(scope);
    });
    assert!(record.functions["inner"].found.contains("before"));
    assert!(record.functions["after"].found.contains("later"));
}

/// The build that fills a scan-cache slot records the filling's lookups; the
/// next equal one does not, and is the one kept.
#[test]
fn a_build_that_fills_a_scan_cache_slot_is_not_kept() {
    let (tokens, contracts) = (tokenize(SOURCE), contracts());
    let request = Request {
        tokens: &tokens,
        function: "f",
        contracts: &contracts,
        admit_derived_returns: false,
        admit_reallocated_returns: false,
        own: None,
    };
    let _cache = crate::legacy_c::TuScanCacheGuard::open();
    let counts = counted(|| {
        for _ in 0..3 {
            let _ = build(&request, |env| {
                crate::legacy_c::tu_scan_cache_unit_definitions(|| {
                    log::note("filling", true);
                    BTreeSet::new()
                });
                fresh(&tokens, env)
            });
        }
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (3, 1, 1));
}

/// State outside the arguments: a build under another recording state, or
/// while a statement's lowering is under way, is not answered by this one.
#[test]
fn a_hit_needs_the_same_ambient_state() {
    let (tokens, contracts) = (tokenize(SOURCE), contracts());
    let ask = || {
        let _ = build_function_cfg(&tokens, "f", &contracts);
    };
    let counts = counted(|| {
        ask();
        let recording = Recording::start();
        ask();
        crate::contract_dependencies::hypothetical(ask);
        drop(recording);
        let frame = arm_obligations::Frame::open();
        ask();
        drop(frame);
        let facts = || Some(Arc::new(RunMemberFacts::new(Vec::new(), BTreeMap::new())));
        crate::member_run_facts::scoped(facts(), ask);
        crate::member_run_facts::scoped(facts(), ask);
        crate::sync_run_facts::scoped(Some(Arc::default()), ask);
        let (recorded, _) = contracts.with_lookup_recorder();
        let _ = build_function_cfg(&tokens, "f", &recorded);
    });
    assert_eq!((counts.asked, counts.hits), (8, 0));
    let _transparent = crate::return_cast_view::Transparent::enter();
    let counts = counted(|| {
        ask();
        ask();
    });
    assert_eq!((counts.asked, counts.hits), (0, 0));
}

#[test]
fn a_scope_keeps_a_bounded_number_of_builds() {
    let contracts = contracts();
    let streams = (0..VALUES + 2)
        .map(|index| tokenize(&format!("{SOURCE}int g{index}(void) {{ return 0; }}\n")))
        .collect::<Vec<_>>();
    let scope = Scope::open();
    for tokens in &streams {
        let _ = build_function_cfg(tokens, "f", &contracts);
    }
    for index in 0..BUILDS + 3 {
        let _ = build_function_cfg(&streams[0], &format!("absent{index}"), &contracts);
    }
    KEPT.with(|kept| {
        let kept = kept.borrow();
        let kept = kept.as_ref().unwrap();
        assert_eq!(kept.streams.len(), VALUES);
        assert!(kept.environments.len() <= VALUES);
        assert!(kept.source_assumptions.len() <= VALUES);
        assert_eq!(kept.entries.len(), BUILDS);
    });
    drop(scope);
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: adding a summary for an unrelated
/// function that a CFG build never queried hits the restricted cache, and
/// checking mode proves byte-identical CFG and sink parity.
#[test]
fn unrelated_summary_addition_hits_restricted_cfg_cache() {
    let tokens = tokenize(SOURCE);
    let base = contracts();
    let mut with_unrelated = base.clone();
    with_unrelated.insert("other_fn", ResourceApiKind::Release);
    with_unrelated.insert("another_fn", ResourceApiKind::Acquire);
    let fresh_base = build_function_cfg(&tokens, "f", &base);
    let fresh_unrelated = build_function_cfg(&tokens, "f", &with_unrelated);
    assert_eq!(fresh_base, fresh_unrelated);

    let counts = counted(|| {
        assert_eq!(build_function_cfg(&tokens, "f", &base), fresh_base);
        // Adding unrelated function summaries must hit the restricted cache.
        assert_eq!(
            build_function_cfg(&tokens, "f", &with_unrelated),
            fresh_unrelated
        );
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (2, 1, 0));
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: changing a queried callee (hit) OR
/// adding a contract for a previously uncontracted queried callee (miss)
/// invalidates the restricted cache fail-closed.
#[test]
fn queried_callee_change_or_miss_addition_invalidates_cfg_cache() {
    let src = "void *malloc(__SIZE_TYPE__ n); void helper(void *p);\n\
        void g(void) { void *p = malloc(4); helper(p); }\n";
    let tokens = tokenize(src);
    let base = contracts();
    // 1. Adding a contract for `helper` (which `g` queried and missed) must miss.
    let mut with_helper = base.clone();
    with_helper.insert("helper", ResourceApiKind::Release);
    let cfg_without_helper = build_function_cfg(&tokens, "g", &base);
    let cfg_with_helper = build_function_cfg(&tokens, "g", &with_helper);
    assert_ne!(cfg_without_helper, cfg_with_helper);

    let counts = counted(|| {
        assert_eq!(build_function_cfg(&tokens, "g", &base), cfg_without_helper);
        assert_eq!(
            build_function_cfg(&tokens, "g", &with_helper),
            cfg_with_helper
        );
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (2, 0, 0));

    // 2. Changing `free` (which `g` queried and hit) must miss.
    let src_with_free = "void *malloc(__SIZE_TYPE__ n); void free(void *p);\n\
        void g2(void) { void *p = malloc(4); free(p); }\n";
    let tokens_free = tokenize(src_with_free);
    let mut changed_free = base.clone();
    changed_free.insert("free", ResourceApiKind::Neutral);
    let cfg_free_base = build_function_cfg(&tokens_free, "g2", &base);
    let cfg_free_changed = build_function_cfg(&tokens_free, "g2", &changed_free);
    assert_ne!(cfg_free_base, cfg_free_changed);

    let counts = counted(|| {
        assert_eq!(build_function_cfg(&tokens_free, "g2", &base), cfg_free_base);
        assert_eq!(
            build_function_cfg(&tokens_free, "g2", &changed_free),
            cfg_free_changed
        );
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (2, 0, 0));

    // 3. Adding a contract for `g` itself (looked up as own_contract) must miss.
    let mut with_own = base.clone();
    with_own.insert("g", ResourceApiKind::Neutral);
    let counts = counted(|| {
        let _ = build_function_cfg(&tokens, "g", &base);
        let _ = build_function_cfg(&tokens, "g", &with_own);
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (2, 0, 0));
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: a build that performs an unrestricted
/// whole-map read (`contracts.functions()`) falls back fail-closed to whole-
/// environment equality, so adding an unrelated function invalidates it.
#[test]
fn whole_map_read_invalidates_on_any_environment_change() {
    let tokens = tokenize(SOURCE);
    let base = contracts();
    let mut with_unrelated = base.clone();
    with_unrelated.insert("other_fn", ResourceApiKind::Release);

    let req_base = Request {
        tokens: &tokens,
        function: "f",
        contracts: &base,
        admit_derived_returns: false,
        admit_reallocated_returns: false,
        own: None,
    };
    let req_unrelated = Request {
        contracts: &with_unrelated,
        ..req_base
    };

    let whole_reader = |env: &ResourceContracts| {
        let _ = env.functions();
        fresh(&tokens, env)
    };

    let counts = counted(|| {
        let _ = build(&req_base, whole_reader);
        // Same environment hits.
        let _ = build(&req_base, whole_reader);
        // Unrelated addition misses fail-closed because `functions()` was read.
        let _ = build(&req_unrelated, whole_reader);
    });
    assert_eq!((counts.asked, counts.hits, counts.unkeyed), (3, 1, 0));
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: when an outer `LookupRecorder` is
/// attached to the environment, fresh builds forward all recorded lookups to
/// it, and a restricted hit on a clone sharing that recorder succeeds.
#[test]
fn outer_lookup_recorder_receives_forwarded_lookups_and_allows_restricted_hit() {
    let tokens = tokenize(SOURCE);
    let (base, recorder) = contracts().with_lookup_recorder();
    let mut derived = base.clone();
    derived.insert("unrelated_summary", ResourceApiKind::Release);

    let counts = counted(|| {
        let first = build_function_cfg(&tokens, "f", &base);
        let second = build_function_cfg(&tokens, "f", &derived);
        assert_eq!(first, second);
    });
    let log = recorder.snapshot();
    assert!(
        log.found.contains("malloc") && log.found.contains("free") && log.missed.contains("f"),
        "unexpected log: {log:?}"
    );
    assert_eq!(
        (counts.asked, counts.hits, counts.unkeyed),
        (2, 1, 0),
        "whole_map_reads = {:?}",
        log.whole_map_reads
    );
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: end-to-end translation-unit analysis
/// reuses derivation CFG builds during the final-row pass even after later
/// functions add summaries to the unit environment, with checking mode
/// verifying byte-identical CFG and verdict parity on every hit.
#[test]
fn unit_analysis_reuses_derivation_cfg_builds_in_final_rows() {
    let unit = "\
        void *alloc_obj(void);\n\
        void free_obj(void *p);\n\
        void ext_uncontracted(void);\n\
        int worker_a(int n) { void *p = alloc_obj(); free_obj(p); return n; }\n\
        int worker_d(int n) { void *p = alloc_obj(); ext_uncontracted(); free_obj(p); return n + 1; }\n\
        void *make_b(void) { return alloc_obj(); }\n\
        void drop_c(void *p) { free_obj(p); }\n\
        int main_entry(void) { void *p = make_b(); drop_c(p); return worker_a(1); }\n";
    let base = ResourceContracts::new([
        ("alloc_obj", ResourceApiKind::Acquire),
        ("free_obj", ResourceApiKind::Release),
    ]);
    let analysis = crate::legacy_c::analyze_legacy_c_translation_unit(unit, "main_entry", &base)
        .expect("translation unit analysis succeeds");
    assert_eq!(
        analysis.functions["main_entry"].status,
        crate::legacy_c::AnalysisStatus::Safe
    );
    assert_eq!(
        analysis.functions["worker_d"].status,
        crate::legacy_c::AnalysisStatus::Unknown
    );
    // The unit pass opened and closed its own `Scope` and published its counts.
    // `worker_d` derives no summary while `make_b` and `drop_c` add summaries
    // to the unit environment; `worker_d`'s final-row CFG build reuses its
    // derivation build under the evolved environment.
    let counts = LAST.with(Cell::get);
    assert!(
        counts.hits > 0,
        "expected CFG reuse hits across derivation and final rows, got {counts:?}"
    );
}

/// Comparing keys is not one of the analysis's reads.
#[test]
fn comparing_environments_records_no_read() {
    let (recorded, recorder) = contracts().with_lookup_recorder();
    assert!(recorded.same_declarations(&contracts()));
    assert!(recorded.shares_lookup_recorder(&recorded.clone()));
    assert!(!recorded.shares_lookup_recorder(&contracts()));
    let mut other = contracts();
    other.insert("free", ResourceApiKind::Neutral);
    assert!(!recorded.same_declarations(&other));
    assert_eq!(recorder.snapshot(), Default::default());
}

/// How each piece of state that outlives one call is covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// A part of [`Ambient`].
    Key,
    /// Opened and closed with the scope, each slot written once.
    Pass,
    /// Written by a build: set aside behind a [`Layer`] and joined.
    Layer,
    /// Written by a build into a set never rolled back whose identity the key
    /// or the pass fixes.
    Set,
    /// [`Ambient::read`] requires its resting value.
    Idle,
    /// Its readers call [`unkeyed_read`].
    Unkeyed,
    /// Holds answers that are functions of what they are looked up by.
    Memo,
    /// A stream [`Ambient::read`] refuses to run beside.
    Sink,
    /// Fixed for the process.
    Process,
    /// Never read by a build (a counter for file names, another analysis).
    Apart,
    /// Compiled into tests only.
    Test,
}

/// Every `static` of the crates a build runs in, with its class.
const STATE: &[(&str, &str, Class)] = &[
    ("legacy_keep_or_deliver.rs", "VALIDATING", Class::Key),
    ("member_run_facts.rs", "INSTALLED", Class::Key),
    ("sync_run_facts.rs", "INSTALLED", Class::Key),
    ("typed_access_path.rs", "ANALYSED_SOURCE", Class::Key),
    ("legacy_c.rs", "TU_SCAN_CACHE", Class::Pass),
    ("legacy_cfg_reuse.rs", "KEPT", Class::Pass),
    ("legacy_cfg_reuse.rs", "UNKEYED", Class::Pass),
    ("arm_obligations.rs", "FRAMES", Class::Layer),
    ("contract_consultation.rs", "LOG", Class::Layer),
    ("contract_dependencies.rs", "RECORDER", Class::Layer),
    ("contract_dependencies.rs", "STACK", Class::Layer),
    ("contract_dependencies.rs", "ACTIVE", Class::Layer),
    ("lookup_record.rs", "RELIED", Class::Set),
    ("legacy_enum_projection.rs", "ORACLE", Class::Idle),
    ("legacy_handoff_direct.rs", "EDGE", Class::Idle),
    ("legacy_out_slot_rewrite.rs", "READ", Class::Idle),
    ("legacy_transparent_union.rs", "ORACLE", Class::Idle),
    ("legacy_value_connective.rs", "LOWERING", Class::Idle),
    ("return_cast_view.rs", "TRANSPARENT", Class::Idle),
    ("typed_source_budget.rs", "PATHS", Class::Idle),
    ("typed_source_region.rs", "READING", Class::Idle),
    ("value_connective.rs", "EDGE", Class::Idle),
    ("value_connective.rs", "EDGE_ROOT", Class::Idle),
    ("value_connective.rs", "DECIDING", Class::Idle),
    ("legacy_effective_type.rs", "SCOPES", Class::Unkeyed),
    ("legacy_effective_type.rs", "PREMISED", Class::Unkeyed),
    ("legacy_out_slot_global_reach.rs", "OBSERVING", Class::Apart),
    (
        "legacy_review_standing.rs",
        "SECOND_PASS_OBSERVER",
        Class::Apart,
    ),
    // Read by the summary inference that follows a build, never by the build.
    ("legacy_summary.rs", "INFERRING_EXIT_CLASS", Class::Apart),
    ("ffi_layout.rs", "NEXT_TEMP", Class::Apart),
    ("helper_adoption.rs", "DERIVING", Class::Apart),
    ("member_store_retention.rs", "DERIVING", Class::Unkeyed),
    ("neutral_init_summary.rs", "DERIVING", Class::Unkeyed),
    ("null_premise.rs", "FRAMES", Class::Unkeyed),
    ("retained_by.rs", "REVIEWS_ACCEPTED", Class::Unkeyed),
    ("bit_count_paths.rs", "TARGETS", Class::Memo),
    ("c_numeric.rs", "MODELS", Class::Memo),
    ("c_numeric.rs", "TARGET_MODELS", Class::Memo),
    ("contract_loader.rs", "ABI_CACHE", Class::Memo),
    ("contract_loader.rs", "MODULE_READINGS", Class::Memo),
    ("index_extent.rs", "TARGETS", Class::Memo),
    ("legacy_cross_unit.rs", "REPLAYS", Class::Memo),
    // Written once per input and text, before the unit is analysed; a second
    // transport for the same key is refused (`frontend_copy::record`).
    ("legacy_frontend_copy.rs", "ADMISSIONS", Class::Memo),
    ("legacy_literal_premise.rs", "PREMISES_CACHE", Class::Memo),
    // An empty table no code writes.
    ("loop_measure.rs", "EMPTY_EXTERNAL_FRAMES", Class::Process),
    ("loop_measure.rs", "EMPTY_NON_RETAINING", Class::Process),
    ("typed_access_path.rs", "UNIT_ASTS", Class::Memo),
    ("typed_access_path.rs", "UNIT_LAYOUTS", Class::Memo),
    ("typed_c_ast.rs", "FILTERED_DECLARATIONS", Class::Memo),
    ("typed_c_ast.rs", "UNIT_DECLARATIONS", Class::Memo),
    ("access_path_census.rs", "SINK", Class::Sink),
    ("audit_ir_capture.rs", "ACTIVE", Class::Sink),
    ("condition_call_census.rs", "SINK", Class::Sink),
    ("condition_call_census.rs", "SUPPRESSED", Class::Sink),
    ("cross_unit_relational.rs", "STREAM", Class::Sink),
    ("destination_suffix_census.rs", "SINK", Class::Sink),
    ("indirect_census.rs", "SINK", Class::Sink),
    ("indirect_census.rs", "UNIT_SEQ", Class::Sink),
    ("indirect_census.rs", "RECORDS", Class::Sink),
    ("indirect_census.rs", "RETURNS", Class::Sink),
    ("indirect_census.rs", "STATEMENTS", Class::Sink),
    ("indirect_census.rs", "DERIVED", Class::Sink),
    ("indirect_chain_census.rs", "SINK", Class::Sink),
    ("legacy_call_argument_access.rs", "SINK", Class::Sink),
    ("legacy_callee_scope.rs", "SINK", Class::Sink),
    ("legacy_forget_marked_use.rs", "STREAM", Class::Sink),
    ("legacy_leak_witness.rs", "WITNESSES", Class::Sink),
    ("legacy_leak_witness.rs", "INVOCATION", Class::Sink),
    ("legacy_mark_without_unknown.rs", "STREAM", Class::Sink),
    ("legacy_parenthesised_callee.rs", "SINK", Class::Sink),
    ("legacy_return_family.rs", "SINK", Class::Sink),
    ("legacy_route_table.rs", "STREAM", Class::Sink),
    ("provenance_rounds.rs", "SINK", Class::Sink),
    ("provenance_rounds.rs", "SEQ", Class::Sink),
    ("release_premise_census.rs", "SINK", Class::Sink),
    ("release_premise_census.rs", "SEQ", Class::Sink),
    ("release_premise_census.rs", "FUNCTION", Class::Sink),
    ("scalar_form_census.rs", "STREAM", Class::Sink),
    ("sub_object_store_census.rs", "SINK", Class::Sink),
    ("traversal_census.rs", "SINK", Class::Sink),
    ("typed_access_path.rs", "PARITY_SINK", Class::Sink),
    ("typed_access_path.rs", "PARITY_MUTED", Class::Sink),
    ("clang.rs", "RESOLVED", Class::Process),
    ("clang.rs", "VERSION", Class::Process),
    ("clang.rs", "IDENTITY", Class::Process),
    ("constructed_state.rs", "DECLARED", Class::Process),
    ("descriptor_closers.rs", "DECLARED", Class::Process),
    ("gateway_rules.rs", "SWITCHES", Class::Process),
    ("gateway_rules.rs", "REFUSAL_REPORTED", Class::Process),
    ("legacy_transfer.rs", "NO_CHILD", Class::Process),
    ("lib.rs", "CLANG_AVAILABILITY", Class::Process),
    ("lib.rs", "CLANG_WARNING", Class::Process),
    ("list_length_bound.rs", "DECLARED", Class::Process),
    ("member_handoff.rs", "VALIDATED", Class::Process),
    ("reading_site_evidence.rs", "MANIFEST", Class::Process),
    ("type_query_positions.rs", "VALIDATED", Class::Process),
    ("value_identity_builtins.rs", "DECLARED", Class::Process),
    ("view_refinement.rs", "PRELUDE", Class::Process),
    ("audit_ir_store.rs", "NEXT", Class::Apart),
    ("census_progress.rs", "SINK", Class::Apart),
    ("clang_ast_input.rs", "NEXT", Class::Apart),
    ("function_fragment.rs", "NEXT", Class::Apart),
    ("legacy_frontend_copy.rs", "NEXT", Class::Apart),
    ("arm_obligations.rs", "INJECTED", Class::Test),
    ("arm_obligations.rs", "INJECTED_DECLARATIONS", Class::Test),
    ("function_fragment.rs", "NEXT_DIR", Class::Test),
    ("gateway_rules.rs", "OFF", Class::Test),
    ("legacy_cfg_reuse.rs", "LAST", Class::Test),
    ("legacy_cfg_reuse.rs", "DROPPED", Class::Test),
    (
        "legacy_condition_acquisition.rs",
        "CONSULTATIONS",
        Class::Test,
    ),
    ("legacy_stream_line_order.rs", "COUNTED", Class::Test),
    ("registry.rs", "GOOD", Class::Test),
    ("switches.rs", "REGISTRY", Class::Test),
    ("token_route_nesting.rs", "RECURSIVE", Class::Test),
];

fn sources() -> Vec<std::path::PathBuf> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    [
        "qcore-c-gateway",
        "qcore-contract",
        "qcore-core",
        "qcore-schemas",
        "qcore-gateway-rule-api",
        "gateway-rules",
    ]
    .iter()
    .flat_map(|name| crate::test_tracked_files::tracked_files(&crates.join(name)))
    .filter(|path| {
        path.extension().is_some_and(|extension| extension == "rs")
            && path.components().any(|part| part.as_os_str() == "src")
    })
    .collect()
}

#[test]
fn every_static_a_build_could_read_is_classified() {
    let mut found = BTreeSet::new();
    for path in sources() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let line = line.trim_start();
            let Some(rest) = line.strip_prefix("static ").or_else(|| {
                line.strip_prefix("pub")
                    .and_then(|rest| rest.split_once("static "))
                    .filter(|(visibility, _)| {
                        visibility.trim().is_empty() || visibility.trim_end().ends_with(')')
                    })
                    .map(|(_, rest)| rest)
            }) else {
                continue;
            };
            let Some((name, _)) = rest.split_once(':') else {
                continue;
            };
            if !name.is_empty()
                && name
                    .chars()
                    .all(|c| c == '_' || c.is_ascii_uppercase() || c.is_ascii_digit())
            {
                found.insert((file.clone(), name.to_owned()));
            }
        }
    }
    let listed = STATE
        .iter()
        .map(|(file, name, _)| ((*file).to_owned(), (*name).to_owned()))
        .collect::<BTreeSet<_>>();
    assert_eq!(listed.len(), STATE.len(), "a static is listed twice");
    let missing = found.difference(&listed).collect::<Vec<_>>();
    // A class of the key's design with no member would be a dead rule.
    for class in [Class::Key, Class::Layer, Class::Idle, Class::Unkeyed] {
        assert!(STATE.iter().any(|(_, _, of)| *of == class), "{class:?}");
    }
    let stale = listed.difference(&found).collect::<Vec<_>>();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "classify each new static before a CFG build may be reused beside it: missing {missing:?}, \
         stale {stale:?}"
    );
}

/// The two statics that hold lazily filled slots: a new slot must be looked at
/// (does filling it record?) before it is listed here.
#[test]
fn the_lazily_filled_slots_of_a_pass_are_the_known_ones() {
    let fields = |text: &str, name: &str| {
        let start = text.find(&format!("\nstruct {name} {{\n")).expect(name);
        let body = &text[start + 1..];
        body[..body.find("\n}").unwrap()]
            .lines()
            .skip(1)
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter_map(|line| {
                line.trim()
                    .split_once(": ")
                    .map(|(field, _)| field.to_owned())
            })
            .collect::<Vec<_>>()
    };
    let source = include_str!("../../src/typed_access_path.rs").replace("\r\n", "\n");
    assert_eq!(
        fields(&source, "SourceContext"),
        [
            "source",
            "source_sha256",
            "frontend_sha256",
            "frontend_debug",
            "dialect",
            "request",
            // Set once, when the source is entered.
            "certifies",
            // Pure: an index of the unit's Clang AST.
            "ast",
            // `current_lifetime_source` calls `unkeyed_read`.
            "lifetime_source",
        ]
    );
    let legacy = include_str!("../../src/legacy_c.rs").replace("\r\n", "\n");
    // `tu_scan_cache_fill` calls `unkeyed_read`.
    assert_eq!(
        fields(&legacy, "TuScanCache"),
        ["typed_model", "typedef_spelled", "unit_definitions"]
    );
}

/// Every `QCORE_` variable the crate spells is a sink the reuse stops for, or
/// is fixed for the process.
#[test]
fn every_environment_variable_is_a_listed_sink_or_the_process_s() {
    const PROCESS: &[&str] = &[
        "QCORE_CLANG",
        "QCORE_CFG_REUSE_COUNTS",
        "QCORE_DEBUG_RECORD",
        "QCORE_DEBUG_UNIT",
        "QCORE_DETACH_PRODUCTION_INPUT",
        "QCORE_GATEWAY_RULES_OFF",
        "QCORE_PROVENANCE_ROUNDS_CAP",
    ];
    let mut found = BTreeSet::new();
    for path in sources() {
        let text = std::fs::read_to_string(&path).unwrap();
        // qcore-core spells such names only in the C it emits.
        if path
            .components()
            .any(|part| part.as_os_str() == "qcore-core")
        {
            assert!(
                !text.contains("env::var"),
                "{} reads the environment",
                path.display()
            );
            continue;
        }
        for part in text.split("\"QCORE_").skip(1) {
            if let Some((name, _)) = part.split_once('"')
                && !name.is_empty()
                && name.chars().all(|c| c == '_' || c.is_ascii_uppercase())
            {
                found.insert(format!("QCORE_{name}"));
            }
        }
    }
    for name in &found {
        assert!(
            SINK_VARIABLES.contains(&name.as_str()) || PROCESS.contains(&name.as_str()),
            "{name} is neither a listed sink nor a process setting"
        );
    }
    for name in SINK_VARIABLES {
        assert!(found.contains(*name), "{name} is read nowhere");
    }
    for name in crate::census_sink_variables() {
        assert!(SINK_VARIABLES.contains(&name));
    }
}
