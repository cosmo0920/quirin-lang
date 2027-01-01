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

//! Card **FP-PLUG-COUNTED-USER-DIRECT-MEMBER-INC**: eliminates false positive
//! C-14 (`src/http_server/flb_hs.c::flb_hs_buf_acquire`) in rule 10e
//! (`legacy_counted_users.rs`).
//!
//! All synthetic C fixtures use only fixed-width-neutral `int`, `void *`, and
//! `struct` declarations (no `long`, `unsigned long`, `size_t`, or system
//! headers) so they read identically on LP64 Linux and LLP64 Windows.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, ResourceContracts, analyze_legacy_c_translation_unit,
    counted_users::ClauseVerdict,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_WITH_TASK_COUNTER: &str = r#"
module contract;

extern fn flb_task_users_inc(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_added(task, users);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_lock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_unlock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn flb_hs_buf_acquire(buffer: ptr<mut, u8>,
                             require_data: i32,
                             require_raw_data: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buffer);
    ensures normal resource_borrowed(require_data);
    ensures normal resource_borrowed(require_raw_data);
    ensures normal resource_user_exit(buffer, -1, restored);
    ensures normal resource_user_exit(buffer, 0, added);
    ensures normal resource_return_none();
};
"#;

const CONTRACTS_STANDALONE: &str = r#"
module contract;

extern fn pthread_mutex_lock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_unlock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn flb_hs_buf_acquire(buffer: ptr<mut, u8>,
                             require_data: i32,
                             require_raw_data: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buffer);
    ensures normal resource_borrowed(require_data);
    ensures normal resource_borrowed(require_raw_data);
    ensures normal resource_user_exit(buffer, -1, restored);
    ensures normal resource_user_exit(buffer, 0, added);
    ensures normal resource_return_none();
};
"#;

const PRELUDE: &str = r#"
struct flb_task { int users; };
struct flb_tail_file_budget { int users; };
struct flb_hs_buf {
    int lock;
    int users;
    void *data;
    void *raw_data;
};
void flb_task_users_inc(struct flb_task *task);
int pthread_mutex_lock(int *mutex);
int pthread_mutex_unlock(int *mutex);
"#;

fn load_contracts(source: &str) -> ResourceContracts {
    let sources = BTreeMap::from([("flb_hs_test.qv".to_owned(), source.to_owned())]);
    load_resource_contract_sources(&sources).expect("valid counted-user contracts")
}

#[test]
fn flb_hs_buf_acquire_with_task_counter_is_not_unsafe() {
    let source = format!(
        r#"{PRELUDE}
int flb_hs_buf_acquire(struct flb_hs_buf *buffer, int require_data,
                       int require_raw_data)
{{
    if (buffer == 0) {{
        return -1;
    }}

    pthread_mutex_lock(&buffer->lock);

    if ((require_data == 1 && buffer->data == 0) ||
        (require_raw_data == 1 && buffer->raw_data == 0)) {{
        pthread_mutex_unlock(&buffer->lock);
        return -1;
    }}

    buffer->users++;
    pthread_mutex_unlock(&buffer->lock);

    return 0;
}}
"#
    );
    let contracts = load_contracts(CONTRACTS_WITH_TASK_COUNTER);
    let summary = analyze_legacy_c_translation_unit(&source, "flb_hs_buf_acquire", &contracts)
        .expect("analysis runs");
    let func = &summary.functions["flb_hs_buf_acquire"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "flb_hs_buf_acquire must fail closed to Unknown (not false Unsafe and not unproved Safe), got: {:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "flb_hs_buf_acquire must not emit CountedUser Unsafe: {:?}",
        func.diagnostics
    );
    let added = func
        .counted_users
        .iter()
        .find(|r| r.clause == "resource_user_exit(buffer, 0, added)")
        .expect("added exit clause present");
    assert_eq!(added.verdict, ClauseVerdict::Undecided);
    let restored = func
        .counted_users
        .iter()
        .find(|r| r.clause == "resource_user_exit(buffer, -1, restored)")
        .expect("restored exit clause present");
    assert_eq!(restored.verdict, ClauseVerdict::Held);
}

#[test]
fn flb_hs_buf_acquire_without_other_counter_contracts_is_not_unsafe() {
    let source = format!(
        r#"{PRELUDE}
int flb_hs_buf_acquire(struct flb_hs_buf *buffer, int require_data,
                       int require_raw_data)
{{
    if (buffer == 0) {{
        return -1;
    }}

    pthread_mutex_lock(&buffer->lock);

    if ((require_data == 1 && buffer->data == 0) ||
        (require_raw_data == 1 && buffer->raw_data == 0)) {{
        pthread_mutex_unlock(&buffer->lock);
        return -1;
    }}

    buffer->users++;
    pthread_mutex_unlock(&buffer->lock);

    return 0;
}}
"#
    );
    let contracts = load_contracts(CONTRACTS_STANDALONE);
    let summary = analyze_legacy_c_translation_unit(&source, "flb_hs_buf_acquire", &contracts)
        .expect("analysis runs");
    let func = &summary.functions["flb_hs_buf_acquire"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "standalone flb_hs_buf_acquire must fail closed to Unknown, got: {:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "standalone flb_hs_buf_acquire must not emit CountedUser Unsafe: {:?}",
        func.diagnostics
    );
}

#[test]
fn flb_hs_buf_acquire_missing_increment_is_unsafe() {
    let source = format!(
        r#"{PRELUDE}
int flb_hs_buf_acquire(struct flb_hs_buf *buffer, int require_data,
                       int require_raw_data)
{{
    if (buffer == 0) {{
        return -1;
    }}

    pthread_mutex_lock(&buffer->lock);

    if ((require_data == 1 && buffer->data == 0) ||
        (require_raw_data == 1 && buffer->raw_data == 0)) {{
        pthread_mutex_unlock(&buffer->lock);
        return -1;
    }}

    /* Negative control: missing buffer->users++ before returning 0. */
    pthread_mutex_unlock(&buffer->lock);

    return 0;
}}
"#
    );
    let contracts = load_contracts(CONTRACTS_WITH_TASK_COUNTER);
    let summary = analyze_legacy_c_translation_unit(&source, "flb_hs_buf_acquire", &contracts)
        .expect("analysis runs");
    let func = &summary.functions["flb_hs_buf_acquire"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unsafe,
        "missing increment negative control must stay Unsafe, got: {:?}",
        func.diagnostics
    );
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "expected CountedUser refutation diagnostic, got: {:?}",
        func.diagnostics
    );
    let added = func
        .counted_users
        .iter()
        .find(|r| r.clause == "resource_user_exit(buffer, 0, added)")
        .expect("added exit clause present");
    assert_eq!(added.verdict, ClauseVerdict::Refuted);
}

#[test]
fn flb_hs_buf_acquire_partial_missing_increment_is_unsafe() {
    let source = format!(
        r#"{PRELUDE}
int flb_hs_buf_acquire(struct flb_hs_buf *buffer, int require_data,
                       int require_raw_data)
{{
    if (buffer == 0) {{
        return -1;
    }}

    pthread_mutex_lock(&buffer->lock);

    if (require_data == 1) {{
        /* Negative control: this returning-0 branch forgets buffer->users++. */
        pthread_mutex_unlock(&buffer->lock);
        return 0;
    }}

    buffer->users++;
    pthread_mutex_unlock(&buffer->lock);

    return 0;
}}
"#
    );
    let contracts = load_contracts(CONTRACTS_WITH_TASK_COUNTER);
    let summary = analyze_legacy_c_translation_unit(&source, "flb_hs_buf_acquire", &contracts)
        .expect("analysis runs");
    let func = &summary.functions["flb_hs_buf_acquire"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unsafe,
        "partial missing increment negative control must stay Unsafe, got: {:?}",
        func.diagnostics
    );
    let added = func
        .counted_users
        .iter()
        .find(|r| r.clause == "resource_user_exit(buffer, 0, added)")
        .expect("added exit clause present");
    assert_eq!(added.verdict, ClauseVerdict::Refuted);
}

#[test]
fn distinct_non_exit_formal_budget_decrement_stays_safe() {
    let source = format!(
        r#"{PRELUDE}
void flb_tail_file_budget_destroy(struct flb_tail_file_budget *budget)
{{
    budget->users--;
}}
"#
    );
    let contracts = load_contracts(CONTRACTS_WITH_TASK_COUNTER);
    let summary =
        analyze_legacy_c_translation_unit(&source, "flb_tail_file_budget_destroy", &contracts)
            .expect("analysis runs");
    let func = &summary.functions["flb_tail_file_budget_destroy"];
    assert_eq!(
        func.status,
        AnalysisStatus::Safe,
        "non-exit-tracked distinct struct must remain Safe, got: {:?}",
        func.diagnostics
    );
}
