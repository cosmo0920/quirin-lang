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

//! Card **DECLARED-ASSUMPTION-BODY-CHECK-RESIDUALS**: fail-closed standing
//! classification across validated, unreached/external (`DeclaredAssumption`),
//! and failing/withdrawn declarations after the declared-entry check (rules
//! 13m, 13n).
//!
//! Fixtures use LLP64-safe spellings (`typedef __SIZE_TYPE__ size_t;`, `int`,
//! explicit libc declarations) so they read identically on Linux LP64 and
//! Windows LLP64.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::contract_clause_standing::unit_coverage;
use qcore_c_gateway::contract_dependencies::{
    BodyOutcome, Recording, UnitRecord, row_dependencies,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionScope, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/text.rs"]
mod text;
use text::normalize_newlines;

const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent DECLARED-ASSUMPTION-BODY-CHECK-RESIDUALS test: {reason}"
            );
            false
        }
    }
}

// LLP64-safe prelude: `__SIZE_TYPE__` instead of plain `unsigned long`, and
// explicit libc declarations instead of hosted `<stdlib.h>`.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *malloc(size_t size);\n\
void free(void *ptr);\n\
void sink_nonnull(void *ptr);\n\
void ext_release(void *ptr);\n\
void opaque(void *ptr);\n\
void *keep;\n";

const SINK_AND_EXT: &str = "\
extern fn sink_nonnull(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn ext_release(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

const W_RELEASE_NULLABLE: &str = "\
extern fn w(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

const W_RELEASE_NONNULL: &str = "\
extern fn w(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

const W_RELEASE_USERS: &str = "\
extern fn w(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_user_neutral();\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts(declared: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY)),
        (
            "fixture/residuals.qv".to_owned(),
            format!("module contract;\n{SINK_AND_EXT}{declared}"),
        ),
    ]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

struct Run {
    summary: LegacyProgramSummary,
    record: UnitRecord,
}

fn run(tag: &str, header: &str, main: &str, contracts: &ResourceContracts, record: bool) -> Run {
    let directory = std::env::temp_dir().join(format!(
        "qcore-dabcr-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&directory).expect("create temporary fixture directory");
    std::fs::write(directory.join("w.h"), format!("{PRELUDE}{header}\n")).expect("write header");
    let source = format!("#include \"w.h\"\n{main}\n");
    let unit = C11TranslationUnit {
        source: &source,
        include_paths: vec![directory.to_string_lossy().into_owned()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    let recording = record.then(Recording::start);
    let result = analyze_unrestricted_c11(&unit, "user", contracts)
        .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{source}"));
    let record = recording.map(Recording::finish).unwrap_or_default();
    std::fs::remove_dir_all(&directory).expect("cleanup temporary fixture directory");
    let summary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected an analysable unit: {other:?}"),
    };
    Run { summary, record }
}

const USER_CALLS_W: &str =
    "int user(void) { void *p = malloc(4); if (!p) return 0; w(p); return 1; }";
const USER_CALLS_EXT: &str =
    "int user(void) { void *p = malloc(4); if (!p) return 0; ext_release(p); return 1; }";

#[test]
fn validated_declarations_receive_positive_evidence() {
    if !clang_available() {
        return;
    }
    // 13m validation: nullable release wrapper whose W4 summary refines it.
    let nullable = contracts(W_RELEASE_NULLABLE);
    let header_nullable = "static inline void w(void *p) { free(p); }";
    let run_13m = run("val-13m", header_nullable, USER_CALLS_W, &nullable, true);
    assert_eq!(
        run_13m.record.body_outcomes().get("w"),
        Some(&BodyOutcome::Validated),
        "{:?}",
        run_13m.record
    );
    assert_eq!(
        run_13m.record.validated.get("w"),
        Some(&BTreeSet::from(["13m".to_owned()]))
    );
    assert!(!run_13m.record.failed.contains_key("w"));

    // W4 validation: non-null release wrapper matching its declaration directly.
    let nonnull = contracts(W_RELEASE_NONNULL);
    let header_nonnull = "static inline void w(void *p) { sink_nonnull(p); }";
    let run_w4 = run("val-w4", header_nonnull, USER_CALLS_W, &nonnull, true);
    assert_eq!(
        run_w4.record.body_outcomes().get("w"),
        Some(&BodyOutcome::Validated),
        "{:?}",
        run_w4.record
    );
    assert_eq!(
        run_w4.record.validated.get("w"),
        Some(&BTreeSet::from(["W4".to_owned()]))
    );
    assert!(!run_w4.record.failed.contains_key("w"));
}

#[test]
fn unreached_external_and_unmodelled_header_declarations_remain_declared_assumptions() {
    if !clang_available() {
        return;
    }
    // Class (2): external declaration with no body in the unit.
    let ext_contracts = contracts("");
    let run_ext = run("ext", "", USER_CALLS_EXT, &ext_contracts, true);
    assert_eq!(
        run_ext.summary.functions["user"].status,
        AnalysisStatus::Safe,
        "{:?}",
        run_ext.summary
    );
    let deps = row_dependencies(&run_ext.record, &run_ext.summary, &ext_contracts);
    assert!(
        deps["user"].declarations.contains("ext_release"),
        "{:?}",
        deps["user"]
    );
    // No body examined -> absent from body_outcomes() -> DeclaredAssumption at run level.
    assert!(
        !run_ext.record.examined.contains("ext_release"),
        "{:?}",
        run_ext.record
    );
    assert_eq!(
        run_ext.record.body_outcomes().get("ext_release"),
        None,
        "{:?}",
        run_ext.record
    );
    assert!(!run_ext.record.validated.contains_key("ext_release"));

    // Class (3): header body in scope with no W4 summary (calls opaque helper).
    let nonnull = contracts(W_RELEASE_NONNULL);
    let header_opaque = "static inline void w(void *p) { opaque(p); free(p); }";
    let run_opaque = run("hdr-opaque", header_opaque, USER_CALLS_W, &nonnull, true);
    assert!(
        run_opaque.record.examined.contains("w"),
        "{:?}",
        run_opaque.record
    );
    assert_ne!(
        run_opaque.record.body_outcomes().get("w"),
        Some(&BodyOutcome::Validated),
        "{:?}",
        run_opaque.record
    );
    assert!(!run_opaque.record.validated.contains_key("w"));
}

#[test]
fn failing_and_withdrawn_declarations_stay_failed_and_never_promote() {
    if !clang_available() {
        return;
    }
    // Failing declared-entry check: nullable formal passed to non-null sink.
    let nullable = contracts(W_RELEASE_NULLABLE);
    let header_fail = "static inline void w(void *p) { sink_nonnull(p); }";
    let run_fail = run("fail-entry", header_fail, USER_CALLS_W, &nullable, true);
    assert_eq!(
        run_fail.record.body_outcomes().get("w"),
        Some(&BodyOutcome::Failed),
        "{:?}",
        run_fail.record
    );
    assert!(
        run_fail
            .record
            .failed
            .get("w")
            .is_some_and(|why| why.contains("conflict")),
        "{:?}",
        run_fail.record
    );
    assert!(!run_fail.record.validated.contains_key("w"));

    // Mode-withdrawn declaration: body merely ignores formal (derived Borrowed)
    // instead of releasing it (declared Released), triggering ModeGate withdrawal.
    let nonnull = contracts(W_RELEASE_NONNULL);
    let header_keep = "static inline void w(void *p) { if (p) { return; } }";
    let run_withdrawn = run("withdrawn-mode", header_keep, USER_CALLS_W, &nonnull, true);
    assert_eq!(
        run_withdrawn.record.body_outcomes().get("w"),
        Some(&BodyOutcome::Failed),
        "{:?}",
        run_withdrawn.record
    );
    assert!(
        run_withdrawn.record.withdrawn.contains_key("w"),
        "{:?}",
        run_withdrawn.record
    );
    assert!(!run_withdrawn.record.validated.contains_key("w"));
}

#[test]
fn uncovered_counted_user_clause_is_not_fully_covered_by_w4_or_13m() {
    if !clang_available() {
        return;
    }
    // Class (4): counted-user clause beside custody projection. W4 may validate
    // the custody projection, but the counted-user clause remains uncovered.
    let users = contracts(W_RELEASE_USERS);
    let header = "static inline void w(void *p) { sink_nonnull(p); }";
    let run_users = run("users-clause", header, USER_CALLS_W, &users, true);
    assert!(
        !run_users
            .record
            .validated
            .get("w")
            .is_some_and(|by| by.contains("13m")),
        "{:?}",
        run_users.record
    );
    let coverage = unit_coverage(&run_users.record, &users);
    if let Some(clauses) = coverage.get("w") {
        let user_clause = clauses
            .iter()
            .find(|(label, _)| label.contains("resource_user_neutral"))
            .expect("counted-user clause present");
        assert!(
            user_clause.1.is_empty(),
            "counted-user clause must remain uncovered: {clauses:?}"
        );
    }
}

#[test]
fn recording_residual_evidence_changes_no_verdict() {
    if !clang_available() {
        return;
    }
    let nullable = contracts(W_RELEASE_NULLABLE);
    let header_fail = "static inline void w(void *p) { sink_nonnull(p); }";
    let without = run("ev-only-off", header_fail, USER_CALLS_W, &nullable, false);
    let with = run("ev-only-on", header_fail, USER_CALLS_W, &nullable, true);
    assert_eq!(without.summary, with.summary);
}
