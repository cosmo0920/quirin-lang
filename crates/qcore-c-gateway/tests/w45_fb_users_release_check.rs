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

//! Conformance suite for card **W45-FB-USERS-RELEASE-CHECK**:
//!
//! `flb_task_users_release` and `flb_task_users_dec(task, FLB_TRUE)` stay
//! uncontracted because a release check may destroy a borrowed formal:
//!
//! * `flb_task_users_dec(task, 0)` (`FLB_FALSE`) satisfies the declared
//!   `requires resource_literal_argument(release_check, 0);` premise, applies
//!   `resource_borrowed(task)` + `resource_user_dropped(task, users)`, and
//!   certifies balanced callers `Safe`.
//! * `flb_task_users_dec(task, 1)` (`FLB_TRUE`) and non-literal arguments fall
//!   outside the declared literal-argument premise and fail closed to
//!   `Unknown` (never `Safe`), with diagnostic
//!   `call to \`flb_task_users_dec\` outside its declared literal-argument premise`.
//! * `flb_task_users_release(task)` stays uncontracted and fails closed to
//!   `Unknown` (never `Safe`).
//! * Dropping below entry count via `flb_task_users_dec(task, 0)` without a
//!   prior increment refutes the implicit exit obligation (`Unsafe`, never
//!   `Safe`).
//! * Even under a hypothetical `resource_user_release_check(task, users)`
//!   clause, any subsequent counted-user operation on `task` turns the count
//!   undecided (`Unknown`, never `Safe`).
//!
//! LLP64-safe: uses `int` and `struct` pointers (no plain `long` at contract
//! positions, no `typedef enum`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyFunctionSummary, ResourceContracts,
    analyze_legacy_c_translation_unit,
    counted_users::{ClauseRecord, ClauseVerdict},
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn load(contract_text: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "w45_fb_users_release_check.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("valid resource_contract_v1 contracts")
}

fn verdicts(summary: &LegacyFunctionSummary) -> Vec<(String, ClauseVerdict)> {
    summary
        .counted_users
        .iter()
        .map(|record| (record.clause.clone(), record.verdict))
        .collect()
}

fn clause_record<'a>(summary: &'a LegacyFunctionSummary, clause: &str) -> &'a ClauseRecord {
    summary
        .counted_users
        .iter()
        .find(|record| record.clause == clause)
        .unwrap_or_else(|| {
            panic!(
                "missing counted-user clause `{clause}` in {:?}",
                summary.counted_users
            )
        })
}

fn unsupported_descriptions(summary: &LegacyFunctionSummary) -> Vec<&str> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diag| match &diag.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.as_str()),
            _ => None,
        })
        .collect()
}

// Mirrors `providers/quirin-provider-fluent-bit/contracts/fluent_bit/task_users.qv`:
// `flb_task_users_dec` is restricted to `release_check == 0` (`FLB_FALSE`),
// and `flb_task_users_release` is deliberately undeclared.
const TASK_USERS_CONTRACTS: &str = r#"
module contract;

extern fn flb_task_users_inc(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_added(task, users);
    ensures normal resource_return_none();
};

extern fn flb_task_users_dec(task: ptr<mut, u8>, release_check: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(release_check, 0);
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(release_check);
    ensures normal resource_user_dropped(task, users);
    ensures normal resource_return_none();
};

extern fn flb_task_touch(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_neutral();
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: no plain `long` at contract positions, no `typedef enum`.
const C_PRELUDE: &str = r#"
struct flb_task {
    int users;
    int id;
};

void flb_task_users_release(struct flb_task *task);
void flb_task_touch(struct flb_task *task);

static inline void flb_task_users_inc(struct flb_task *task)
{
    task->users++;
}

static inline void flb_task_users_dec(struct flb_task *task, int release_check)
{
    task->users--;
    if (release_check == 1) {
        flb_task_users_release(task);
    }
}
"#;

#[test]
fn flb_task_users_dec_literal_zero_is_safe_and_borrowed() {
    let contracts = load(TASK_USERS_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
int caller_dec_zero(struct flb_task *task)
{{
    flb_task_users_inc(task);
    flb_task_touch(task);
    flb_task_users_dec(task, 0);
    flb_task_touch(task);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_dec_zero", &contracts)
        .expect("analysis succeeds");

    let dec = report
        .functions
        .get("flb_task_users_dec")
        .expect("flb_task_users_dec summary");
    // `flb_task_users_dec`'s own body still reaches uncontracted
    // `flb_task_users_release` on its `release != 0` arm so its own resource
    // row stays `Unknown`, while its literal-0 counted-user clause holds and
    // `caller_dec_zero` (which passes literal `0`) certifies `Safe`.
    assert_eq!(
        dec.status,
        AnalysisStatus::Unknown,
        "flb_task_users_dec's own body reaches uncontracted flb_task_users_release: {:?}",
        dec.diagnostics
    );
    assert!(
        verdicts(dec).contains(&(
            "resource_user_dropped(task, users)".to_owned(),
            ClauseVerdict::Held
        )),
        "expected resource_user_dropped(task, users) to hold: {:?}",
        verdicts(dec)
    );

    let caller = report
        .functions
        .get("caller_dec_zero")
        .expect("caller_dec_zero summary");
    assert_eq!(
        caller.status,
        AnalysisStatus::Safe,
        "flb_task_users_dec(task, 0) rolling back a prior inc must certify Safe: {:?}",
        caller.diagnostics
    );
    assert!(
        caller.diagnostics.is_empty(),
        "expected no diagnostics on balanced literal-0 caller: {:?}",
        caller.diagnostics
    );
    assert!(
        verdicts(caller)
            .iter()
            .all(|(_, verdict)| *verdict == ClauseVerdict::Held),
        "all counted-user clauses must hold on literal-0 caller: {:?}",
        verdicts(caller)
    );
}

#[test]
fn flb_task_users_dec_literal_one_flb_true_refused_outside_literal_premise() {
    let contracts = load(TASK_USERS_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
int caller_dec_true(struct flb_task *task)
{{
    flb_task_users_inc(task);
    flb_task_users_dec(task, 1);
    flb_task_touch(task);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_dec_true", &contracts)
        .expect("analysis succeeds");
    let caller = report
        .functions
        .get("caller_dec_true")
        .expect("caller_dec_true summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "flb_task_users_dec(task, 1) (FLB_TRUE) may destroy borrowed task and must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
    let descriptions = unsupported_descriptions(caller);
    assert!(
        descriptions.iter().any(|desc| {
            desc.contains("flb_task_users_dec")
                && desc.contains("outside its declared literal-argument premise")
        }),
        "expected literal-argument premise refusal diagnostic for flb_task_users_dec(task, 1): {descriptions:?}"
    );
    let implicit = clause_record(
        caller,
        "implicit: every uncovered exit restores the users of `task`",
    );
    assert_eq!(
        implicit.verdict,
        ClauseVerdict::Undecided,
        "counted-user implicit clause must be Undecided under FLB_TRUE call: {implicit:?}"
    );
}

#[test]
fn flb_task_users_dec_nonliteral_argument_refused_outside_literal_premise() {
    let contracts = load(TASK_USERS_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
int caller_dec_var(struct flb_task *task, int release_check)
{{
    flb_task_users_inc(task);
    flb_task_users_dec(task, release_check);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_dec_var", &contracts)
        .expect("analysis succeeds");
    let caller = report
        .functions
        .get("caller_dec_var")
        .expect("caller_dec_var summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "flb_task_users_dec(task, release_check) with non-literal flag must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
    let descriptions = unsupported_descriptions(caller);
    assert!(
        descriptions.iter().any(|desc| {
            desc.contains("flb_task_users_dec")
                && desc.contains("outside its declared literal-argument premise")
        }),
        "expected literal-argument premise refusal diagnostic for non-literal argument: {descriptions:?}"
    );
}

#[test]
fn flb_task_users_release_uncontracted_fails_closed_unknown() {
    let contracts = load(TASK_USERS_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
int caller_release(struct flb_task *task)
{{
    flb_task_users_inc(task);
    flb_task_users_dec(task, 0);
    flb_task_users_release(task);
    flb_task_touch(task);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_release", &contracts)
        .expect("analysis succeeds");
    let caller = report
        .functions
        .get("caller_release")
        .expect("caller_release summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "uncontracted flb_task_users_release(task) may destroy borrowed task and must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
    let descriptions = unsupported_descriptions(caller);
    assert!(
        descriptions
            .iter()
            .any(|desc| desc.contains("flb_task_users_release")),
        "expected Unsupported diagnostic naming flb_task_users_release: {descriptions:?}"
    );
    let implicit = clause_record(
        caller,
        "implicit: every uncovered exit restores the users of `task`",
    );
    assert_eq!(
        implicit.verdict,
        ClauseVerdict::Undecided,
        "counted-user implicit clause must be Undecided across uncontracted flb_task_users_release: {implicit:?}"
    );
}

#[test]
fn flb_task_users_dec_literal_zero_without_prior_inc_refutes_unchecked_drop() {
    let contracts = load(TASK_USERS_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
int caller_unchecked_drop(struct flb_task *task)
{{
    flb_task_users_dec(task, 0);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_unchecked_drop", &contracts)
        .expect("analysis succeeds");
    let caller = report
        .functions
        .get("caller_unchecked_drop")
        .expect("caller_unchecked_drop summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unsafe,
        "dropping below entry count via flb_task_users_dec(task, 0) without a release check must refute as Unsafe: {:?}",
        caller.diagnostics
    );
    let implicit = clause_record(
        caller,
        "implicit: every uncovered exit restores the users of `task`",
    );
    assert_eq!(
        implicit.verdict,
        ClauseVerdict::Refuted,
        "unchecked drop below entry count must refute the implicit exit clause: {implicit:?}"
    );
    assert!(
        caller
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CountedUser { .. })),
        "expected CountedUser violation diagnostic: {:?}",
        caller.diagnostics
    );
}

#[test]
fn post_release_check_counted_user_operation_is_undecided() {
    let contracts = load(&format!(
        r#"{TASK_USERS_CONTRACTS}
extern fn hypothetical_release_check(task: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_user_release_check(task, users);
    ensures normal resource_return_none();
}};
"#
    ));
    let source = format!(
        r#"{C_PRELUDE}
void hypothetical_release_check(struct flb_task *task);

int caller_use_after_check(struct flb_task *task)
{{
    flb_task_users_dec(task, 0);
    hypothetical_release_check(task);
    flb_task_users_inc(task);
    return 0;
}}
"#
    );
    let report = analyze_legacy_c_translation_unit(&source, "caller_use_after_check", &contracts)
        .expect("analysis succeeds");
    let caller = report
        .functions
        .get("caller_use_after_check")
        .expect("caller_use_after_check summary");

    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "counted-user operation after a release check that may have destroyed task must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
    let implicit = clause_record(
        caller,
        "implicit: every uncovered exit restores the users of `task`",
    );
    assert_eq!(
        implicit.verdict,
        ClauseVerdict::Undecided,
        "post-check counted-user operation must undecide the clause: {implicit:?}"
    );
    assert!(
        implicit.reason.contains("may have destroyed"),
        "expected post-check destruction reason: {implicit:?}"
    );
}
