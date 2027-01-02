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

//! Card **VERDICT-COUNTED-USER-CLAUSE-EVIDENCE** (contract specification
//! `§C04.7`, `§C06.4`, `§C06.5`, gateway rules `10e`, `13g`, `13i`–`13k`,
//! `13m`):
//!
//! Counted-user clauses (`resource_user_neutral()`, `resource_user_added`,
//! `resource_user_dropped`, `resource_user_exit`, etc.) checked against
//! bodies record NO body evidence covering `ClauseKind::CountedUser`, and
//! fail closed when undecided or refuted:
//!
//! 1. **No evidence tag covers `ClauseKind::CountedUser`**: every tag in
//!    `contract_clause_standing::EVIDENCE` (and unknown tags) returns `false`
//!    for `covers(ev, ClauseKind::CountedUser)`.
//! 2. **Held neutral body (`resource_user_neutral()`)**: W4 may validate the
//!    custody projection (`resource_borrowed`, `resource_return_none`), while
//!    `resource_user_neutral()` stays uncovered in `unit_coverage` (because
//!    neutrality rests on premise `UC-FRAME`), and `"entry"` is never recorded.
//! 3. **Held exit-clause body (`resource_user_exit`)**: `counted_users::check`
//!    records `ClauseVerdict::Held`, while `unit_coverage` leaves the
//!    `ClauseKind::CountedUser` clause uncovered — never falsely promoting an
//!    unverified counted-user declaration to fully validated body evidence.
//! 4. **Undecided counted-user body (opaque call)**: fails closed with
//!    `ClauseVerdict::Undecided` and `AnalysisStatus::Unknown` (for exit
//!    clauses) / `ClauseVerdict::Undecided` (for neutral clauses), with zero
//!    coverage for `ClauseKind::CountedUser` and no false refutation.
//! 5. **Refuted counted-user body**: emits `ClauseVerdict::Refuted` and
//!    `AnalysisStatus::Unsafe`, records `RefutationKind::CountedUserClause` and
//!    `C06.4-own` failure (`BodyOutcome::Failed`, which dominates any W4
//!    custody validation so `unit_coverage` omits the declaration), and holds
//!    call sites in `refuted_contract::settle` so callers fail closed (never
//!    `Safe`).
//!
//! All fixtures are LLP64-safe (`int` scalars, `-> unit`, `ptr<mut, u8>`, no
//! plain `long` / `unsigned long` at contract positions). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::contract_clause_standing::{
    ClauseKind, EVIDENCE, covers, declaration_clauses, unit_coverage,
};
use qcore_c_gateway::contract_dependencies::{BodyOutcome, Recording};
use qcore_c_gateway::legacy_c::counted_users::ClauseVerdict;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_sources};
use qcore_schemas::contract_refutation::RefutationKind;

const COUNTED_USER_CONTRACTS_QV: &str = "\
module contract;

extern fn task_users_inc(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_added(t, users);
    ensures normal resource_return_none();
};

extern fn task_is_ready(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};

extern fn task_check_opaque(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};

extern fn task_acquire_ok(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};

extern fn task_acquire_undecided(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};

extern fn task_acquire_refuted(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let loaded = load_resource_contract_sources(&BTreeMap::from([(
        "verdict_counted_user_clause_evidence.qv".to_owned(),
        COUNTED_USER_CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic counted-user contracts load");
    check_source_assumptions(&loaded).expect("source assumptions reload identically");
    loaded
}

#[test]
fn no_evidence_tag_covers_counted_user_clause() {
    for evidence in EVIDENCE {
        assert!(
            !covers(evidence, ClauseKind::CountedUser),
            "evidence `{evidence}` must never cover ClauseKind::CountedUser"
        );
    }
    for unknown in ["10e", "counted-user", "UC-FRAME", "C06.4", "unknown"] {
        assert!(
            !covers(unknown, ClauseKind::CountedUser),
            "non-evidence tag `{unknown}` must never cover ClauseKind::CountedUser"
        );
    }

    let contracts = load_contracts();
    for (name, expected_label) in [
        ("task_users_inc", "resource_user_added(#0, users)"),
        ("task_is_ready", "resource_user_neutral()"),
        ("task_acquire_ok", "resource_user_exit(#0, 0, 1)"),
    ] {
        let clauses = declaration_clauses(&contracts, name);
        let counted = clauses
            .iter()
            .filter(|clause| clause.kind == ClauseKind::CountedUser)
            .map(|clause| clause.label.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            counted,
            vec![expected_label],
            "expected counted-user clause for `{name}`"
        );
    }
}

#[test]
fn held_neutral_body_covers_custody_only_and_leaves_counted_user_uncovered() {
    let unit = "\
struct task {
    int users;
    int ready;
};

int task_is_ready(struct task *t) {
    return t->ready;
}
";
    let contracts = load_contracts();
    let recording = Recording::start();
    let program = analyze_legacy_c_translation_unit(unit, "task_is_ready", &contracts)
        .expect("neutral body unit analyses");
    let record = recording.finish();

    let summary = &program.functions["task_is_ready"];
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(summary.refutations.is_empty());
    assert!(
        summary.counted_users.iter().any(|rec| {
            rec.clause == "resource_user_neutral()" && rec.verdict == ClauseVerdict::Held
        }),
        "expected Held verdict for resource_user_neutral(), got {:?}",
        summary.counted_users
    );

    assert!(record.examined.contains("task_is_ready"));
    assert!(
        record.failed.get("task_is_ready").is_none(),
        "held neutral body must not record failure: {:?}",
        record.failed
    );
    let evidence = record
        .validated
        .get("task_is_ready")
        .cloned()
        .unwrap_or_default();
    assert!(
        !evidence.contains("entry"),
        "entry evidence must not be recorded on a counted-user declaration: {evidence:?}"
    );

    let coverage = unit_coverage(&record, &contracts);
    if let Some(clauses) = coverage.get("task_is_ready") {
        assert_eq!(
            clauses.get("resource_user_neutral()"),
            Some(&BTreeSet::new()),
            "resource_user_neutral() must remain uncovered in unit_coverage: {clauses:?}"
        );
        // Custody clauses may be covered by W4, never by counted-user evidence.
        assert_eq!(
            clauses.get("resource_borrowed(#0)"),
            Some(&BTreeSet::from(["W4".to_owned()])),
            "custody parameter clause covered by W4: {clauses:?}"
        );
        assert_eq!(
            clauses.get("resource_return_none()"),
            Some(&BTreeSet::from(["W4".to_owned()])),
            "custody result clause covered by W4: {clauses:?}"
        );
    }
}

#[test]
fn held_exit_clause_body_records_no_counted_user_evidence() {
    let unit = "\
struct task {
    int users;
    int ready;
};

void task_users_inc(struct task *t);

int task_acquire_ok(struct task *t) {
    task_users_inc(t);
    return 0;
}
";
    let contracts = load_contracts();
    let recording = Recording::start();
    let program = analyze_legacy_c_translation_unit(unit, "task_acquire_ok", &contracts)
        .expect("held exit-clause unit analyses");
    let record = recording.finish();

    let summary = &program.functions["task_acquire_ok"];
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(summary.refutations.is_empty());
    assert!(
        summary.counted_users.iter().any(|rec| {
            rec.clause == "resource_user_exit(t, 0, added)" && rec.verdict == ClauseVerdict::Held
        }),
        "expected Held verdict for resource_user_exit(t, 0, added), got {:?}",
        summary.counted_users
    );

    assert!(record.examined.contains("task_acquire_ok"));
    assert!(record.failed.get("task_acquire_ok").is_none());
    let evidence = record
        .validated
        .get("task_acquire_ok")
        .cloned()
        .unwrap_or_default();
    assert!(
        !evidence.contains("entry"),
        "entry evidence must not be recorded on a counted-user declaration: {evidence:?}"
    );

    let coverage = unit_coverage(&record, &contracts);
    if let Some(clauses) = coverage.get("task_acquire_ok") {
        assert_eq!(
            clauses.get("resource_user_exit(#0, 0, 1)"),
            Some(&BTreeSet::new()),
            "resource_user_exit must remain uncovered in unit_coverage: {clauses:?}"
        );
    }
}

#[test]
fn undecided_exit_clause_body_fails_closed_and_never_promotes_evidence() {
    let unit = "\
struct task {
    int users;
    int ready;
};

void opaque_unknown_helper(struct task *t);

int task_acquire_undecided(struct task *t) {
    opaque_unknown_helper(t);
    return 0;
}
";
    let contracts = load_contracts();
    let recording = Recording::start();
    let program = analyze_legacy_c_translation_unit(unit, "task_acquire_undecided", &contracts)
        .expect("undecided exit-clause unit analyses");
    let record = recording.finish();

    let summary = &program.functions["task_acquire_undecided"];
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "undecided counted-user exit must fail closed to Unknown, got {:?}",
        summary.diagnostics
    );
    assert!(
        summary.refutations.is_empty(),
        "undecided counted-user exit must not fabricate a refutation: {:?}",
        summary.refutations
    );
    assert!(
        summary.counted_users.iter().any(|rec| {
            rec.clause == "resource_user_exit(t, 0, added)"
                && rec.verdict == ClauseVerdict::Undecided
        }),
        "expected Undecided verdict for resource_user_exit(t, 0, added), got {:?}",
        summary.counted_users
    );

    let coverage = unit_coverage(&record, &contracts);
    if let Some(clauses) = coverage.get("task_acquire_undecided") {
        assert_eq!(
            clauses.get("resource_user_exit(#0, 0, 1)"),
            Some(&BTreeSet::new()),
            "undecided resource_user_exit must never be covered: {clauses:?}"
        );
    }
}

#[test]
fn undecided_neutral_body_records_undecided_verdict_and_no_counted_user_evidence() {
    let unit = "\
struct task {
    int users;
    int ready;
};

void opaque_unknown_helper(struct task *t);

int task_check_opaque(struct task *t) {
    opaque_unknown_helper(t);
    return 0;
}
";
    let contracts = load_contracts();
    let recording = Recording::start();
    let program = analyze_legacy_c_translation_unit(unit, "task_check_opaque", &contracts)
        .expect("undecided neutral unit analyses");
    let record = recording.finish();

    let summary = &program.functions["task_check_opaque"];
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "opaque call in neutral body must not certify Safe"
    );
    assert!(
        summary.counted_users.iter().any(|rec| {
            rec.clause == "resource_user_neutral()" && rec.verdict == ClauseVerdict::Undecided
        }),
        "expected Undecided verdict for resource_user_neutral(), got {:?}",
        summary.counted_users
    );

    let coverage = unit_coverage(&record, &contracts);
    if let Some(clauses) = coverage.get("task_check_opaque") {
        assert_eq!(
            clauses.get("resource_user_neutral()"),
            Some(&BTreeSet::new()),
            "undecided resource_user_neutral() must never be covered: {clauses:?}"
        );
    }
}

#[test]
fn refuted_exit_clause_records_c06_4_failure_omits_coverage_and_holds_callers() {
    let unit = "\
struct task {
    int users;
    int ready;
};

int task_acquire_refuted(struct task *t) {
    return 0;
}

int caller_of_refuted(struct task *t) {
    return task_acquire_refuted(t);
}
";
    let contracts = load_contracts();
    let recording = Recording::start();
    let program = analyze_legacy_c_translation_unit(unit, "caller_of_refuted", &contracts)
        .expect("refuted exit-clause unit analyses");
    let record = recording.finish();

    let refuted = &program.functions["task_acquire_refuted"];
    assert_eq!(
        refuted.status,
        AnalysisStatus::Unsafe,
        "refuted counted-user exit must report Unsafe violation candidate"
    );
    assert!(
        refuted.counted_users.iter().any(|rec| {
            rec.clause == "resource_user_exit(t, 0, added)" && rec.verdict == ClauseVerdict::Refuted
        }),
        "expected Refuted verdict for resource_user_exit(t, 0, added), got {:?}",
        refuted.counted_users
    );
    assert!(
        refuted
            .refutations
            .iter()
            .any(|r| r.kind == RefutationKind::CountedUserClause),
        "expected CountedUserClause refutation, got {:?}",
        refuted.refutations
    );

    // Body failure (`C06.4-own`) dominates any W4 custody validation.
    let failed_reasons = record
        .failed
        .get("task_acquire_refuted")
        .expect("refuted declaration must record body failure");
    assert!(
        failed_reasons.contains("C06.4-own"),
        "expected C06.4-own failure reason, got {failed_reasons:?}"
    );
    assert_eq!(
        record.body_outcomes().get("task_acquire_refuted"),
        Some(&BodyOutcome::Failed),
        "refuted declaration outcome must be Failed"
    );
    let coverage = unit_coverage(&record, &contracts);
    assert!(
        !coverage.contains_key("task_acquire_refuted"),
        "failed declaration must be omitted from unit_coverage: {coverage:?}"
    );

    // Caller must fail closed (call site held by `refuted_contract::settle`).
    let caller = &program.functions["caller_of_refuted"];
    assert_ne!(
        caller.status,
        AnalysisStatus::Safe,
        "caller of a refuted counted-user declaration must fail closed (never Safe)"
    );
}
