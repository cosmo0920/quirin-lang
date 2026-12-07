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

//! Integration tests for entry-state-conditioned `resource_user_exit` clauses
//! (`when(MEMBER == VALUE)`) and unchecked-drop obligation transfer
//! (`dropped_unchecked`), mirroring Fluent Bit's `flb_output_task_flush` and
//! `flb_output_task_singleplex_enqueue` dispatch state machine.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn load(contract_text: &str) -> Result<ResourceContracts, String> {
    let sources = BTreeMap::from([("test.qv".to_owned(), contract_text.to_owned())]);
    load_resource_contract_sources(&sources)
}

const BASE_CONTRACTS: &str = r#"
module contract;

extern fn task_inc(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_added(t, users);
    ensures normal resource_return_none();
};

extern fn task_dec(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_dropped(t, users);
    ensures normal resource_return_none();
};

extern fn task_release_check(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_release_check(t, users);
    ensures normal resource_return_none();
};

extern fn route_get(t: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};

extern fn dispatch_send(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

const C_PRELUDE: &str = r#"
struct route { int dispatch_state; };
struct task { int users; };
void task_inc(struct task *t);
void task_dec(struct task *t);
void task_release_check(struct task *t);
struct route *route_get(struct task *t);
int dispatch_send(struct task *t);
"#;

#[test]
fn guarded_flush_with_dropped_unchecked_holds_and_has_no_unsafe() {
    let contracts = load(&format!(
        r#"{BASE_CONTRACTS}
extern fn flush_like(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, -1, restored, when(dispatch_state == 0));
    ensures normal resource_user_exit(t, 0, added, when(dispatch_state == 0));
    ensures normal resource_user_exit(t, -1, dropped_unchecked, when(dispatch_state == 1));
    ensures normal resource_user_exit(t, 0, restored, when(dispatch_state == 1));
    ensures normal resource_return_none();
}};
"#
    ))
    .expect("valid guarded contracts");

    let c_source = format!(
        r#"{C_PRELUDE}
int flush_like(struct task *t) {{
    struct route *r = route_get(t);
    if (r->dispatch_state == 0) {{
        task_inc(t);
    }} else if (r->dispatch_state != 1) {{
        return -1;
    }}
    if (dispatch_send(t) == -1) {{
        task_dec(t);
        return -1;
    }}
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&c_source, "flush_like", &contracts)
        .expect("analysis succeeds");
    let summary = report
        .functions
        .get("flush_like")
        .expect("flush_like summary");
    assert_ne!(
        summary.status,
        AnalysisStatus::Unsafe,
        "flush_like must not be Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "unexpected CountedUser diagnostic: {:?}",
        summary.diagnostics
    );
}

#[test]
fn guarded_flush_mismatch_still_refutes_as_unsafe() {
    let contracts = load(&format!(
        r#"{BASE_CONTRACTS}
extern fn bad_flush(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, -1, restored, when(dispatch_state == 0));
    ensures normal resource_user_exit(t, 0, added, when(dispatch_state == 0));
    ensures normal resource_user_exit(t, -1, dropped_unchecked, when(dispatch_state == 1));
    ensures normal resource_user_exit(t, 0, restored, when(dispatch_state == 1));
    ensures normal resource_return_none();
}};
"#
    ))
    .expect("valid guarded contracts");

    // Bug: forgets to call `task_dec(t)` on dispatch failure when dispatch_state == 0.
    let c_source = format!(
        r#"{C_PRELUDE}
int bad_flush(struct task *t) {{
    struct route *r = route_get(t);
    if (r->dispatch_state == 0) {{
        task_inc(t);
    }} else if (r->dispatch_state != 1) {{
        return -1;
    }}
    if (dispatch_send(t) == -1) {{
        return -1;
    }}
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&c_source, "bad_flush", &contracts)
        .expect("analysis succeeds");
    let summary = report
        .functions
        .get("bad_flush")
        .expect("bad_flush summary");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "bad_flush must refute: {:?}",
        summary.diagnostics
    );
}

#[test]
fn caller_of_dropped_unchecked_must_run_release_check() {
    let contracts = load(&format!(
        r#"{BASE_CONTRACTS}
extern fn drop_unchecked_fn(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, -1, dropped_unchecked);
    ensures normal resource_user_exit(t, 0, restored);
    ensures normal resource_return_none();
}};
extern fn good_caller(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, -1, dropped);
    ensures normal resource_user_exit(t, 0, restored);
    ensures normal resource_return_none();
}};
"#
    ))
    .expect("valid dropped_unchecked contract");

    let c_source = format!(
        r#"{C_PRELUDE}
int drop_unchecked_fn(struct task *t);
int bad_caller(struct task *t) {{
    int ret = drop_unchecked_fn(t);
    if (ret == -1) {{
        return -1;
    }}
    return 0;
}}
int good_caller(struct task *t) {{
    int ret = drop_unchecked_fn(t);
    if (ret == -1) {{
        task_release_check(t);
        return -1;
    }}
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&c_source, "bad_caller", &contracts)
        .expect("analysis succeeds");
    let bad = report
        .functions
        .get("bad_caller")
        .expect("bad_caller summary");
    assert_eq!(
        bad.status,
        AnalysisStatus::Unsafe,
        "bad_caller must report C3 violation: {:?}",
        bad.diagnostics
    );
    assert!(
        bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::CountedUser { description }
                if description.contains("dropped without a release check")
        )),
        "expected C3 pending diagnostic on bad_caller: {:?}",
        bad.diagnostics
    );
    let good = report
        .functions
        .get("good_caller")
        .expect("good_caller summary");
    assert_ne!(
        good.status,
        AnalysisStatus::Unsafe,
        "good_caller ran release_check and must not be Unsafe: {:?}",
        good.diagnostics
    );
}

#[test]
fn loader_rejects_mixed_guarded_and_unguarded_or_mismatched_members() {
    let mixed = load(&format!(
        r#"{BASE_CONTRACTS}
extern fn f(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_user_exit(t, 0, restored, when(dispatch_state == 1));
    ensures normal resource_return_none();
}};
"#
    ));
    assert!(mixed.is_err(), "mixing guarded and unguarded must reject");

    let mismatched_member = load(&format!(
        r#"{BASE_CONTRACTS}
extern fn f(t: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added, when(dispatch_state == 0));
    ensures normal resource_user_exit(t, 0, restored, when(other_state == 1));
    ensures normal resource_return_none();
}};
"#
    ));
    assert!(
        mismatched_member.is_err(),
        "guarding two different members for one (param, returned) must reject"
    );
}
