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

use std::collections::BTreeSet;

use qcore_c_gateway::contract_dependencies::{Recording, row_dependencies};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceApiKind, ResourceContracts,
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_schemas::contract_consultation::{
    self, ConsultationScope, StateRead, note_null_premise, note_relied, note_state_read,
};
use qcore_schemas::relational_post::{
    ExitClass, RelationOp, RelationalContract, RelationalOrigin, ReturnRelation,
};

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::clang_available;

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
    // `__SIZE_TYPE__` keeps the declaration width identical across LP64 and LLP64.
    let unit = "\
void *q_alloc(void);\n\
void q_free(void *p);\n\
void *q_realloc(void *p, __SIZE_TYPE__ n);\n\
void *subject(__SIZE_TYPE__ n) {\n\
    void *p = q_alloc();\n\
    if (!p) return 0;\n\
    return q_realloc(p, n);\n\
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
    contracts.insert_contract(
        "q_realloc",
        ResourceFunctionContract {
            parameters: vec![
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            result: ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true,
            },
            ..ResourceFunctionContract::default()
        },
    );

    let unrecorded = analyze_legacy_c_translation_unit(unit, "subject", &contracts)
        .expect("the unit analyses");
    let recording = Recording::start();
    let recorded = analyze_legacy_c_translation_unit(unit, "subject", &contracts)
        .expect("the unit analyses");
    let record = recording.finish();

    assert_eq!(unrecorded, recorded);
    // Fail-closed: the refused return keeps `subject` Unknown; `safe_peer` is Safe.
    assert_eq!(recorded.functions["subject"].status, AnalysisStatus::Unknown);
    assert_eq!(recorded.functions["safe_peer"].status, AnalysisStatus::Safe);

    let dependencies = row_dependencies(&record, &recorded, &contracts);
    let subject_deps = &dependencies["subject"];
    assert!(
        subject_deps.declarations.contains("q_alloc"),
        "committed acquisition must remain in dependencies: {subject_deps:?}"
    );
    assert!(
        !subject_deps.declarations.contains("q_realloc"),
        "declined return probe must not pollute dependencies: {subject_deps:?}"
    );
    let subject_log = &record.functions["subject"];
    assert!(
        !subject_log.found.contains("q_realloc"),
        "declined return probe must not remain in consultation log: {subject_log:?}"
    );

    let peer_deps = &dependencies["safe_peer"];
    assert!(peer_deps.declarations.contains("q_alloc"), "{peer_deps:?}");
    assert!(peer_deps.declarations.contains("q_free"), "{peer_deps:?}");
    assert!(!peer_deps.declarations.contains("q_realloc"), "{peer_deps:?}");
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

    let unrecorded = analyze_legacy_c_translation_unit(unit, "subject", &contracts)
        .expect("the unit analyses");
    let recording = Recording::start();
    let recorded = analyze_legacy_c_translation_unit(unit, "subject", &contracts)
        .expect("the unit analyses");
    let record = recording.finish();

    assert_eq!(unrecorded, recorded);
    assert_eq!(recorded.functions["subject"].status, AnalysisStatus::Unknown);

    let subject_log = &record.functions["subject"];
    assert!(
        !subject_log.found.contains("qcore_relational_class__0__step"),
        "declined relational probe must not leave minted class in log: {subject_log:?}"
    );
    assert!(
        !subject_log.found.contains("qcore_relational_class__1__step"),
        "declined relational probe must not leave minted class in log: {subject_log:?}"
    );

    let dependencies = row_dependencies(&record, &recorded, &contracts);
    let subject_deps = &dependencies["subject"];
    assert!(subject_deps.declarations.contains("q_alloc"), "{subject_deps:?}");
    assert!(subject_deps.declarations.contains("q_free"), "{subject_deps:?}");
}

#[test]
fn declined_aggregate_literal_fallback_omits_probed_callee_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    // `consume_agg` takes a custody-consuming formal, so `aggregate_statement`
    // consults `contracts.contract("consume_agg")` and then declines the
    // compound-literal actual (`LiteralUse::CustodyTaking` is refused). The
    // declined probe must not leave `consume_agg` in `subject`'s dependency
    // set, while the committed `q_alloc`/`q_free` calls stay recorded and
    // `subject` remains `Unknown`.
    let unit = "\
struct Box { int v; };\n\
void *q_alloc(void);\n\
void q_free(void *p);\n\
void consume_agg(struct Box b);\n\
void subject(void) {\n\
    void *p = q_alloc();\n\
    if (!p) return;\n\
    q_free(p);\n\
    consume_agg((struct Box){ .v = 1 });\n\
}\n\
void safe_peer(void) {\n\
    void *p = q_alloc();\n\
    if (!p) return;\n\
    q_free(p);\n\
}\n";

    let mut contracts = ResourceContracts::new([
        ("q_free", ResourceApiKind::Release),
        ("consume_agg", ResourceApiKind::Release),
    ]);
    contracts.insert_contract(
        "q_alloc",
        ResourceFunctionContract {
            parameters: vec![],
            result: ResourceReturnMode::Owned { nullable: true },
            ..ResourceFunctionContract::default()
        },
    );

    let recording = Recording::start();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: unit,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("fixture accepted by Clang");
    let record = recording.finish();

    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate).expect("Safe certificate rechecks");
            &certificate.summary
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    };

    // Fail-closed: the refused compound-literal call must remain Unknown.
    assert_eq!(summary.functions["subject"].status, AnalysisStatus::Unknown);
    assert_eq!(summary.functions["safe_peer"].status, AnalysisStatus::Safe);

    let dependencies = row_dependencies(&record, summary, &contracts);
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
        !subject_deps.declarations.contains("consume_agg"),
        "declined aggregate fallback must not pollute dependencies: {subject_deps:?}"
    );
    assert!(
        !record.functions["subject"].found.contains("consume_agg"),
        "declined aggregate fallback must not remain in consultation log: {:?}",
        record.functions["subject"]
    );
}
