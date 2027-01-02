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

//! Card `MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED` (Batch 80) conformance tests.
//!
//! Verifies that a row deciding a `resource_callback_member_invoked` clause
//! records every candidate contract in the closed member closure (even when
//! the deciding body never spells those candidates), propagates them
//! transitively through in-unit summaries, records constructor-registered
//! candidates (rule 14e), remains evidence-only (rule 13h), and fails closed
//! whenever any candidate in the closure is withdrawn, changed to an
//! effectful contract, or the member closure is open.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, `typedef unsigned int` beside an
//! untagged `enum` instead of `typedef enum`, `.qv` contract module names,
//! and no hosted `#include`.

use std::collections::BTreeMap;

use qcore_c_gateway::contract_dependencies::{Recording, RowDependencies, row_dependencies};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED test: {reason}"
            );
            false
        }
    }
}

// LLP64-safe C prelude: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64;
// no hosted `#include`, no plain `long`, and no `typedef enum`.
const PRELUDE: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
typedef int (*op_cb_t)(void *rk, void *rkq, void *rko);
struct op { int type; op_cb_t op_cb; };
struct op *c_op_new(size_t n);
struct op *c_op_new_cb(int type, op_cb_t cb);
void c_op_destroy(struct op *rko);
int c_cb_alpha(void *rk, void *rkq, void *rko);
int c_cb_beta(void *rk, void *rkq, void *rko);
op_cb_t c_unknown_cb(void);
";

const BASE_CONTRACTS: &str = "module contract;

extern fn c_op_new(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn c_op_new_cb(type: i32, cb: fnptr) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(type);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_member_registered(result, op.op_cb, cb);
    ensures normal resource_return_owned(nonnull);
};

extern fn c_op_destroy(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_callback_member_invoked(rko, op.op_cb, _, _, rko);
    ensures normal resource_return_none();
};
";

const ALPHA_IDENTITY: &str = "
extern fn c_cb_alpha(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rk);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};
";

const ALPHA_EFFECTFUL: &str = "
extern fn c_cb_alpha(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rk, nonnull);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};
";

const BETA_IDENTITY: &str = "
extern fn c_cb_beta(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rk);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};
";

const BETA_EFFECTFUL: &str = "
extern fn c_cb_beta(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rk, nonnull);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};
";

const CLOSED_MEMBER_SOURCE: &str = "\
void install_alpha(struct op *o) { o->op_cb = c_cb_alpha; }
void install_beta(struct op *o) { o->op_cb = c_cb_beta; }
void caller_destroy(void) {
    struct op *o = c_op_new(sizeof(struct op));
    c_op_destroy(o);
}
";

const OPEN_MEMBER_SOURCE: &str = "\
void install_alpha(struct op *o) { o->op_cb = c_cb_alpha; }
void install_open(struct op *o) { o->op_cb = c_unknown_cb(); }
void caller_destroy(void) {
    struct op *o = c_op_new(sizeof(struct op));
    c_op_destroy(o);
}
";

const SUMMARY_PROPAGATION_SOURCE: &str = "\
void install_alpha(struct op *o) { o->op_cb = c_cb_alpha; }
void install_beta(struct op *o) { o->op_cb = c_cb_beta; }
static void helper_destroy(struct op *o) {
    c_op_destroy(o);
}
void outer_entry(void) {
    struct op *o = c_op_new(sizeof(struct op));
    helper_destroy(o);
}
";

const CONSTRUCTOR_REGISTERED_SOURCE: &str = "\
static const op_cb_t chosen = c_cb_alpha;
void make_and_destroy(void) {
    struct op *o = c_op_new_cb(1, chosen);
    c_op_destroy(o);
}
";

fn load_env(extra_contracts: &str) -> ResourceContracts {
    let full = format!("{BASE_CONTRACTS}{extra_contracts}");
    load_resource_contract_sources(&BTreeMap::from([(
        "member_candidate_dependencies.qv".to_owned(),
        full,
    )]))
    .expect("fixture .qv contracts load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    }
}

fn analyze_recorded(
    source: &str,
    entry: &str,
    environment: &ResourceContracts,
) -> (AnalysisStatus, Vec<String>, RowDependencies) {
    let text = format!("{PRELUDE}\n{source}\n");
    let recording = Recording::start();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        environment,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let record = recording.finish();
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let function = &summary.functions[entry];
    let diagnostics = function
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect();
    let mut dependencies = row_dependencies(&record, summary, environment);
    (
        function.status,
        diagnostics,
        dependencies.remove(entry).expect("entry row dependencies"),
    )
}

/// Positive control: a row deciding a closed member invocation lists every
/// candidate in the member closure (`c_cb_alpha`, `c_cb_beta`), even though
/// `caller_destroy` never spells either candidate.
#[test]
fn closed_member_invocation_records_every_unspelled_candidate() {
    if !clang_available() {
        return;
    }
    let env = load_env(&format!("{ALPHA_IDENTITY}{BETA_IDENTITY}"));
    let (status, diagnostics, deps) =
        analyze_recorded(CLOSED_MEMBER_SOURCE, "caller_destroy", &env);
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    for expected in ["c_op_new", "c_op_destroy", "c_cb_alpha", "c_cb_beta"] {
        assert!(
            deps.declarations.contains(expected),
            "expected `{expected}` in row dependencies: {deps:?}"
        );
    }
}

/// Withdrawal invalidation: removing any single candidate's contract
/// (`c_cb_beta`) from the environment invalidates the member-invocation
/// decision fail-closed (`Unknown`, `callback-uncontracted`) and does not
/// record the refused candidates as relied declarations.
#[test]
fn withdrawing_any_closure_candidate_invalidates_member_decision() {
    if !clang_available() {
        return;
    }
    let env = load_env(ALPHA_IDENTITY);
    let (status, diagnostics, deps) =
        analyze_recorded(CLOSED_MEMBER_SOURCE, "caller_destroy", &env);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.contains("callback-uncontracted")),
        "expected callback-uncontracted diagnostic, got: {diagnostics:?}"
    );
    assert!(
        !deps.declarations.contains("c_cb_beta"),
        "withdrawn candidate must not appear in declarations: {deps:?}"
    );
    assert!(
        !deps.declarations.contains("c_cb_alpha"),
        "refused member invocation must not record relied candidates: {deps:?}"
    );
}

/// Contract-change invalidation: changing any single candidate in the closed
/// member set (`c_cb_beta`) from identity to effectful invalidates the
/// decision fail-closed (`Unknown`, `callback-effectful`).
#[test]
fn effectful_closure_candidate_invalidates_member_decision() {
    if !clang_available() {
        return;
    }
    let env = load_env(&format!("{ALPHA_IDENTITY}{BETA_EFFECTFUL}"));
    let (status, diagnostics, deps) =
        analyze_recorded(CLOSED_MEMBER_SOURCE, "caller_destroy", &env);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.contains("callback-effectful")),
        "expected callback-effectful diagnostic, got: {diagnostics:?}"
    );
    assert!(
        !deps.declarations.contains("c_cb_beta"),
        "refused member invocation must not record effectful candidate: {deps:?}"
    );
}

/// Open member closure fails closed (`Unknown`, `callback-member-open`) and
/// does not record candidates from the open member.
#[test]
fn open_member_closure_fails_closed() {
    if !clang_available() {
        return;
    }
    let env = load_env(&format!("{ALPHA_IDENTITY}{BETA_IDENTITY}"));
    let (status, diagnostics, deps) = analyze_recorded(OPEN_MEMBER_SOURCE, "caller_destroy", &env);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| d.contains("callback-member-open")),
        "expected callback-member-open diagnostic, got: {diagnostics:?}"
    );
    assert!(
        !deps.declarations.contains("c_cb_alpha"),
        "open member closure must not record candidate as relied: {deps:?}"
    );
}

/// Transitive summary propagation: when `outer_entry` calls an in-unit helper
/// `helper_destroy` whose body decides `op.op_cb`, the unspelled candidates
/// propagate into `outer_entry`'s dependency set.
#[test]
fn summary_member_candidates_propagate_to_caller() {
    if !clang_available() {
        return;
    }
    let env = load_env(&format!("{ALPHA_IDENTITY}{BETA_IDENTITY}"));
    let (status, diagnostics, deps) =
        analyze_recorded(SUMMARY_PROPAGATION_SOURCE, "outer_entry", &env);
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    for expected in ["c_op_new", "c_op_destroy", "c_cb_alpha", "c_cb_beta"] {
        assert!(
            deps.declarations.contains(expected),
            "expected `{expected}` propagated to caller dependencies: {deps:?}"
        );
    }
}

/// Constructor-registered member invocation (rule 14e): records the unspelled
/// registered candidate when admissible, and invalidates fail-closed when the
/// candidate's contract is withdrawn or changed to effectful.
#[test]
fn constructor_registered_member_candidate_tracks_and_invalidates_on_withdrawal() {
    if !clang_available() {
        return;
    }
    // Admissible identity candidate -> Safe and listed.
    let env_ok = load_env(ALPHA_IDENTITY);
    let (status, diagnostics, deps) =
        analyze_recorded(CONSTRUCTOR_REGISTERED_SOURCE, "make_and_destroy", &env_ok);
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    for expected in ["c_op_new_cb", "c_op_destroy", "c_cb_alpha"] {
        assert!(
            deps.declarations.contains(expected),
            "expected `{expected}` in constructor-registered dependencies: {deps:?}"
        );
    }

    // Withdrawn candidate contract -> fails closed (Unknown, not listed).
    let env_withdrawn = load_env("");
    let (status_w, diagnostics_w, deps_w) =
        analyze_recorded(CONSTRUCTOR_REGISTERED_SOURCE, "make_and_destroy", &env_withdrawn);
    assert_eq!(status_w, AnalysisStatus::Unknown, "{diagnostics_w:?}");
    assert!(
        diagnostics_w
            .iter()
            .any(|d| d.contains("callback-uncontracted")),
        "expected callback-uncontracted on withdrawal, got: {diagnostics_w:?}"
    );
    assert!(
        !deps_w.declarations.contains("c_cb_alpha"),
        "withdrawn registered candidate must not be listed: {deps_w:?}"
    );

    // Effectful candidate contract -> fails closed (Unknown, not listed).
    let env_eff = load_env(ALPHA_EFFECTFUL);
    let (status_e, diagnostics_e, deps_e) =
        analyze_recorded(CONSTRUCTOR_REGISTERED_SOURCE, "make_and_destroy", &env_eff);
    assert_eq!(status_e, AnalysisStatus::Unknown, "{diagnostics_e:?}");
    assert!(
        diagnostics_e
            .iter()
            .any(|d| d.contains("callback-effectful")),
        "expected callback-effectful on effectful change, got: {diagnostics_e:?}"
    );
    assert!(
        !deps_e.declarations.contains("c_cb_alpha"),
        "effectful registered candidate must not be listed: {deps_e:?}"
    );
}

/// Rule 13h (evidence only): recording candidate dependencies changes neither
/// the verdict nor the diagnostics of the analysis.
#[test]
fn recording_member_candidate_dependencies_is_evidence_only() {
    if !clang_available() {
        return;
    }
    let env = load_env(&format!("{ALPHA_IDENTITY}{BETA_IDENTITY}"));
    let (recorded_status, recorded_diags, _) =
        analyze_recorded(CLOSED_MEMBER_SOURCE, "caller_destroy", &env);

    let text = format!("{PRELUDE}\n{CLOSED_MEMBER_SOURCE}\n");
    let unrecorded = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller_destroy",
        &env,
    )
    .expect("fixture accepted by Clang");
    let summary = summary_of(&unrecorded);
    let function = &summary.functions["caller_destroy"];
    let unrecorded_diags: Vec<String> = function
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(recorded_status, function.status);
    assert_eq!(recorded_diags, unrecorded_diags);
}
