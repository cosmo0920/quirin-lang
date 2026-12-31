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

//! Card **GAPO-DECLINED-PROBE-CONSULTATIONS** (gateway rules 13f and 15x):
//! a declined classification probe's contract lookups are discarded by its
//! consultation scope and do not pollute the enclosing row's
//! `contract_dependencies`, while committed decisions' lookups stay recorded
//! and no `Unknown` flips to `Safe`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeSet;

use qcore_c_gateway::contract_dependencies::{Recording, row_dependencies};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyProgramSummary, ResourceApiKind, ResourceContracts,
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
    analyze_legacy_c_translation_unit,
};
use qcore_schemas::contract_consultation::{
    self, ConsultationScope, StateRead, note_null_premise, note_relied, note_state_read,
};
use qcore_schemas::relational_post::{
    ExitClass, RelationOp, RelationalContract, RelationalOrigin, ReturnRelation,
};

fn analyze(unit: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let summary =
        analyze_legacy_c_translation_unit(unit, "subject", contracts).expect("the unit analyses");
    let row = &summary.functions["subject"];
    verdict_lock::record_running_case(
        unit,
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect::<Vec<_>>(),
    );
    summary
}

#[test]
fn nested_consultation_scopes_commit_and_rollback() {
    let contracts = ResourceContracts::new([
        ("committed_outer", ResourceApiKind::Release),
        ("committed_inner", ResourceApiKind::Neutral),
        ("declined_inner", ResourceApiKind::Neutral),
        ("declined_outer", ResourceApiKind::Neutral),
        ("declined_outer_inner", ResourceApiKind::Neutral),
    ]);

    // When no consultation log is open, entering and rolling back or committing
    // a scope is a clean no-op.
    assert!(!contract_consultation::is_open());
    {
        let scope = ConsultationScope::enter();
        assert!(contracts.contract("declined_outer").is_some());
        scope.rollback();
    }
    assert!(!contract_consultation::is_open());

    let enclosing = contract_consultation::open();
    let preserved_read = StateRead {
        declaration: "ctor_state".to_owned(),
        member: Some("ctx.cb".to_owned()),
        decided: None,
    };

    {
        let outer = ConsultationScope::enter();
        assert!(contracts.contract("committed_outer").is_some());
        note_null_premise("null-deref:subject:1:p");

        // Inner scope commits -> merged into outer.
        {
            let inner_commit = ConsultationScope::enter();
            assert!(contracts.contract("committed_inner").is_some());
            note_relied("relied_committed");
            inner_commit.commit();
        }

        // Inner scope drops without commit -> only inner consultations are
        // discarded; outer and committed_inner remain, and rule 14e state_reads
        // survive rollback.
        {
            let _inner_drop = ConsultationScope::enter();
            assert!(contracts.contract("declined_inner").is_some());
            assert!(contracts.contract("declined_missing").is_none());
            note_null_premise("null-deref:subject:2:q");
            note_relied("relied_declined");
            note_state_read(&preserved_read);
        }

        outer.commit();
    }

    // Outer scope rolls back after an inner scope committed -> both outer and
    // its committed inner are discarded.
    {
        let outer_rollback = ConsultationScope::enter();
        assert!(contracts.contract("declined_outer").is_some());
        {
            let inner_commit = ConsultationScope::enter();
            assert!(contracts.contract("declined_outer_inner").is_some());
            inner_commit.commit();
        }
        outer_rollback.rollback();
    }

    let logged = contract_consultation::close(enclosing);
    assert_eq!(
        logged.found,
        BTreeSet::from(["committed_outer".to_owned(), "committed_inner".to_owned()]),
        "{logged:?}"
    );
    assert!(logged.missed.is_empty(), "{logged:?}");
    assert_eq!(
        logged.null_premises,
        BTreeSet::from(["null-deref:subject:1:p".to_owned()]),
        "{logged:?}"
    );
    assert_eq!(
        logged.relied,
        BTreeSet::from(["relied_committed".to_owned()]),
        "{logged:?}"
    );
    assert_eq!(
        logged.state_reads,
        BTreeSet::from([preserved_read]),
        "{logged:?}"
    );
}

#[test]
fn declined_return_probe_omits_probed_callee_and_keeps_committed_dependencies() {
    // `return ({ if (step(p) == 0) { } 0; });` enters the `statement_expression_return`
    // ReturnFallback probe (rule 11g) via `unless_a_hidden_place`, which
    // consults the minted relational class `qcore_relational_class__0__step`
    // and then declines when `step(p)` refuses `p` at the `Out` slot. Before
    // `GAPO-DECLINED-PROBE-CONSULTATIONS`, both `legacy_statement_expression.rs`
    // (which only restored `next_site`/`element_lowerings`/`cursor`) and
    // `unless_a_hidden_place` (which returned early on `None` without restoring
    // `before`) left the minted class in `subject`'s consultation log.
    let unit = "\
void *q_alloc(void);\n\
void q_free(void *p);\n\
int step(void **p);\n\
int subject(void **p) {\n\
    void *q = q_alloc();\n\
    if (!q) return 0;\n\
    q_free(q);\n\
    return ({ if (step(p) == 0) { } 0; });\n\
}\n\
void safe_peer(void) {\n\
    void *p = q_alloc();\n\
    if (!p) return;\n\
    q_free(p);\n\
}\n";

    let mut contracts = ResourceContracts::new([("q_free", ResourceApiKind::Release)]);
    contracts.insert_contract(
        "q_alloc",
        ResourceFunctionContract {
            parameters: vec![],
            result: ResourceReturnMode::Owned { nullable: true },
            ..ResourceFunctionContract::default()
        },
    );
    contracts.insert_relational(
        "step",
        RelationalContract {
            origin: RelationalOrigin::Declared,
            withdrawn: None,
            classes: vec![
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Eq, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Out { nullable: false }],
                        ResourceReturnMode::None,
                    ),
                },
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Ne, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Borrowed],
                        ResourceReturnMode::None,
                    ),
                },
            ],
        },
    );

    let unrecorded = analyze(unit, &contracts);
    let recording = Recording::start();
    let recorded = analyze(unit, &contracts);
    let record = recording.finish();

    assert_eq!(unrecorded, recorded);
    // Fail-closed: the refused return keeps `subject` Unknown; `safe_peer` is Safe.
    assert_eq!(
        recorded.functions["subject"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(recorded.functions["safe_peer"].status, AnalysisStatus::Safe);

    let dependencies = row_dependencies(&record, &recorded, &contracts);
    let subject_deps = &dependencies["subject"];
    assert!(
        subject_deps.declarations.contains("q_alloc"),
        "committed acquisition must remain in dependencies: {subject_deps:?}"
    );
    assert!(
        subject_deps.declarations.contains("q_free"),
        "committed release must remain in dependencies: {subject_deps:?}"
    );
    let subject_log = &record.functions["subject"];
    assert!(
        !subject_log
            .found
            .contains("qcore_relational_class__0__step"),
        "declined return probe must not leave minted class in consultation log: {subject_log:?}"
    );
    assert!(
        !subject_log
            .found
            .contains("qcore_relational_class__1__step"),
        "declined return probe must not leave minted class in consultation log: {subject_log:?}"
    );

    let peer_deps = &dependencies["safe_peer"];
    assert!(peer_deps.declarations.contains("q_alloc"), "{peer_deps:?}");
    assert!(peer_deps.declarations.contains("q_free"), "{peer_deps:?}");
}

#[test]
fn declined_relational_condition_probe_omits_minted_class_and_keeps_committed_dependencies() {
    let unit = "\
void *q_alloc(void);\n\
void q_free(void *p);\n\
int step(void **p);\n\
void subject(void **p) {\n\
    void *q = q_alloc();\n\
    if (!q) return;\n\
    q_free(q);\n\
    if (step(p) == 0) { }\n\
}\n";

    let mut contracts = ResourceContracts::new([("q_free", ResourceApiKind::Release)]);
    contracts.insert_contract(
        "q_alloc",
        ResourceFunctionContract {
            parameters: vec![],
            result: ResourceReturnMode::Owned { nullable: true },
            ..ResourceFunctionContract::default()
        },
    );
    contracts.insert_relational(
        "step",
        RelationalContract {
            origin: RelationalOrigin::Declared,
            withdrawn: None,
            classes: vec![
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Eq, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Out { nullable: false }],
                        ResourceReturnMode::None,
                    ),
                },
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Ne, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Borrowed],
                        ResourceReturnMode::None,
                    ),
                },
            ],
        },
    );

    let unrecorded = analyze(unit, &contracts);
    let recording = Recording::start();
    let recorded = analyze(unit, &contracts);
    let record = recording.finish();

    assert_eq!(unrecorded, recorded);
    assert_eq!(
        recorded.functions["subject"].status,
        AnalysisStatus::Unknown
    );

    let subject_log = &record.functions["subject"];
    assert!(
        !subject_log
            .found
            .contains("qcore_relational_class__0__step"),
        "declined relational probe must not leave minted class in log: {subject_log:?}"
    );
    assert!(
        !subject_log
            .found
            .contains("qcore_relational_class__1__step"),
        "declined relational probe must not leave minted class in log: {subject_log:?}"
    );

    let dependencies = row_dependencies(&record, &recorded, &contracts);
    let subject_deps = &dependencies["subject"];
    assert!(
        subject_deps.declarations.contains("q_alloc"),
        "{subject_deps:?}"
    );
    assert!(
        subject_deps.declarations.contains("q_free"),
        "{subject_deps:?}"
    );
}

#[test]
fn declined_statement_expression_fallback_omits_probed_minted_class_and_stays_unknown() {
    // `int x = ({ if (step(p) == 0) { } 0; });` exercises the
    // `statement_expression_statement` StatementFallback probe (rule 11g) via
    // `unless_a_hidden_place`. On decline, the minted relational class lookup
    // must be rolled back from `subject`'s consultation log while committed
    // `q_alloc`/`q_free` dependencies stay and `subject` remains `Unknown`.
    let unit = "\
void *q_alloc(void);\n\
void q_free(void *p);\n\
int step(void **p);\n\
void subject(void **p) {\n\
    void *q = q_alloc();\n\
    if (!q) return;\n\
    q_free(q);\n\
    int x = ({ if (step(p) == 0) { } 0; });\n\
    (void)x;\n\
}\n\
void safe_peer(void) {\n\
    void *p = q_alloc();\n\
    if (!p) return;\n\
    q_free(p);\n\
}\n";

    let mut contracts = ResourceContracts::new([("q_free", ResourceApiKind::Release)]);
    contracts.insert_contract(
        "q_alloc",
        ResourceFunctionContract {
            parameters: vec![],
            result: ResourceReturnMode::Owned { nullable: true },
            ..ResourceFunctionContract::default()
        },
    );
    contracts.insert_relational(
        "step",
        RelationalContract {
            origin: RelationalOrigin::Declared,
            withdrawn: None,
            classes: vec![
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Eq, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Out { nullable: false }],
                        ResourceReturnMode::None,
                    ),
                },
                ExitClass {
                    relation: ReturnRelation::new(RelationOp::Ne, 0),
                    contract: ResourceFunctionContract::new(
                        [ResourceParameterMode::Borrowed],
                        ResourceReturnMode::None,
                    ),
                },
            ],
        },
    );

    let unrecorded = analyze(unit, &contracts);
    let recording = Recording::start();
    let recorded = analyze(unit, &contracts);
    let record = recording.finish();

    assert_eq!(unrecorded, recorded);
    assert_eq!(
        recorded.functions["subject"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(recorded.functions["safe_peer"].status, AnalysisStatus::Safe);

    let dependencies = row_dependencies(&record, &recorded, &contracts);
    let subject_deps = &dependencies["subject"];
    assert!(
        subject_deps.declarations.contains("q_alloc"),
        "{subject_deps:?}"
    );
    assert!(
        subject_deps.declarations.contains("q_free"),
        "{subject_deps:?}"
    );
    assert!(
        !record.functions["subject"]
            .found
            .contains("qcore_relational_class__0__step"),
        "declined statement-expression fallback must not leave minted class in log: {:?}",
        record.functions["subject"]
    );
    assert!(
        !record.functions["subject"]
            .found
            .contains("qcore_relational_class__1__step"),
        "declined statement-expression fallback must not leave minted class in log: {:?}",
        record.functions["subject"]
    );
}

/// Every case above, replayed and pinned by
/// `locks/declined_probe_consultations.verdicts.lock`. Each test builds its contracts in Rust, so the
/// lock names them rather than hashing a contract text.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("declined_probe_consultations","subject","built-per-test",&verdict_lock::canonical_contracts_sha256(&[("built-per-test", "")]),&[("nested_consultation_scopes_commit_and_rollback", nested_consultation_scopes_commit_and_rollback as fn()),("declined_return_probe_omits_probed_callee_and_keeps_committed_dependencies", declined_return_probe_omits_probed_callee_and_keeps_committed_dependencies as fn()),("declined_relational_condition_probe_omits_minted_class_and_keeps_committed_dependencies", declined_relational_condition_probe_omits_minted_class_and_keeps_committed_dependencies as fn()),("declined_statement_expression_fallback_omits_probed_minted_class_and_stays_unknown", declined_statement_expression_fallback_omits_probed_minted_class_and_stays_unknown as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/declined_probe_consultations.verdicts.lock"
    ));
}
