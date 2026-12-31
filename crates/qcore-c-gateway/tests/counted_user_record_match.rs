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

//! Card **W47-COUNTED-USER-MEMBER-NAME-MATCH**: record-type-keyed counter
//! matching in rule 10e (`legacy_counted_users.rs`).
//!
//! All synthetic fixtures use only fixed-width-neutral `int`, `void *`, and
//! `struct` declarations (no `long`, `unsigned long`, or system headers) so
//! they read identically on LP64 Linux and LLP64 Windows.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
module contract;

extern fn flb_task_users_inc(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_added(task, users);
    ensures normal resource_return_none();
};

extern fn flb_task_users_release_check(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_release_check(task, users);
    ensures normal resource_return_none();
};

extern fn budget_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
"#;

const PRELUDE: &str = r#"
struct flb_task { int users; };
struct flb_tail_file_budget { int users; };
void flb_task_users_inc(struct flb_task *task);
void flb_task_users_release_check(struct flb_task *task);
void budget_free(void *p);
"#;

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([("task_users_test.qv".to_owned(), CONTRACTS.to_owned())]);
    load_resource_contract_sources(&sources).expect("valid counted-user contracts")
}

#[test]
fn matching_record_type_unchecked_drop_is_unsafe() {
    let source = format!(
        r#"{PRELUDE}
void drop_task_unchecked(struct flb_task *task) {{
    task->users--;
}}
"#
    );
    let summary =
        analyze_legacy_c_translation_unit(&source, "drop_task_unchecked", &load_contracts())
            .expect("analysis runs");
    let func = &summary.functions["drop_task_unchecked"];
    assert_eq!(func.status, AnalysisStatus::Unsafe);
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "expected CountedUser violation, got: {:?}",
        func.diagnostics
    );
}

#[test]
fn matching_record_type_checked_release_is_safe() {
    let source = format!(
        r#"{PRELUDE}
void drop_task_checked(struct flb_task *task) {{
    flb_task_users_inc(task);
    task->users--;
    flb_task_users_release_check(task);
}}
"#
    );
    let summary =
        analyze_legacy_c_translation_unit(&source, "drop_task_checked", &load_contracts())
            .expect("analysis runs");
    let func = &summary.functions["drop_task_checked"];
    assert_eq!(func.status, AnalysisStatus::Safe);
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "unexpected CountedUser diagnostic: {:?}",
        func.diagnostics
    );
}

#[test]
fn distinct_record_type_budget_users_decrement_is_not_unsafe() {
    let source = format!(
        r#"{PRELUDE}
void flb_tail_file_budget_destroy(struct flb_tail_file_budget *budget) {{
    budget->users--;
}}
"#
    );
    let summary = analyze_legacy_c_translation_unit(
        &source,
        "flb_tail_file_budget_destroy",
        &load_contracts(),
    )
    .expect("analysis runs");
    let func = &summary.functions["flb_tail_file_budget_destroy"];
    assert_ne!(
        func.status,
        AnalysisStatus::Unsafe,
        "distinct struct `flb_tail_file_budget` must not be spuriously accused as Unsafe: {:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "distinct struct must not emit CountedUser diagnostic: {:?}",
        func.diagnostics
    );
    assert!(
        func.counted_users.is_empty(),
        "distinct struct should have no counted_users clauses, got: {:?}",
        func.counted_users
    );
}

#[test]
fn unresolved_void_pointer_base_fails_closed_unknown_not_unsafe() {
    let source = format!(
        r#"{PRELUDE}
void drop_opaque_base(void *p) {{
    ((struct flb_task *)p)->users--;
}}
"#
    );
    let summary = analyze_legacy_c_translation_unit(&source, "drop_opaque_base", &load_contracts())
        .expect("analysis runs");
    let func = &summary.functions["drop_opaque_base"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "unresolved void * base must fail closed to Unknown, got: {:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "unresolved void * base must not spuriously emit CountedUser Unsafe: {:?}",
        func.diagnostics
    );
}

#[test]
fn unresolved_counter_declaration_record_type_fails_closed_unknown_not_unsafe() {
    // No C prototype for `flb_task_users_inc` in this translation unit: the
    // counter `users`'s declared record type is unresolved, so writing
    // `budget->users--` must fail closed (`Unknown`), never `Safe` and never
    // a spurious `Unsafe` `counted_user` accusation.
    let source = r#"
struct flb_tail_file_budget { int users; };
void flb_tail_file_budget_destroy(struct flb_tail_file_budget *budget) {
    budget->users--;
}
"#;
    let summary = analyze_legacy_c_translation_unit(
        source,
        "flb_tail_file_budget_destroy",
        &load_contracts(),
    )
    .expect("analysis runs");
    let func = &summary.functions["flb_tail_file_budget_destroy"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "unresolved counter record type must fail closed to Unknown, got: {:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "unresolved counter record type must not emit CountedUser Unsafe: {:?}",
        func.diagnostics
    );
}

#[test]
fn distinct_record_type_helper_stays_neutral_for_task_caller() {
    let source = format!(
        r#"{PRELUDE}
static void budget_step(struct flb_tail_file_budget *budget) {{
    budget->users--;
}}

void balanced_task_with_budget(struct flb_task *task, struct flb_tail_file_budget *budget) {{
    task->users++;
    budget_step(budget);
    task->users--;
}}
"#
    );
    let summary =
        analyze_legacy_c_translation_unit(&source, "balanced_task_with_budget", &load_contracts())
            .expect("analysis runs");
    let func = &summary.functions["balanced_task_with_budget"];
    assert_eq!(
        func.status,
        AnalysisStatus::Safe,
        "helper writing distinct struct's `users` field must stay neutral: {:?}",
        func.diagnostics
    );
}

#[test]
fn typedef_alias_to_matching_record_type_is_matched() {
    let source = format!(
        r#"{PRELUDE}
typedef struct flb_task flb_task_t;
void drop_task_typedef(flb_task_t *task) {{
    task->users--;
}}
"#
    );
    let summary =
        analyze_legacy_c_translation_unit(&source, "drop_task_typedef", &load_contracts())
            .expect("analysis runs");
    let func = &summary.functions["drop_task_typedef"];
    assert_eq!(func.status, AnalysisStatus::Unsafe);
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "typedef alias to declared record type must still accuse unchecked drop: {:?}",
        func.diagnostics
    );
}
