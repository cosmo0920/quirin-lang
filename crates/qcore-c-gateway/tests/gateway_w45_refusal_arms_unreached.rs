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

//! Card **GATEWAY-W45-REFUSAL-ARMS-UNREACHED**: LLP64-safe integration tests
//! driving the previously undriven wave-45 gateway refusal arms across:
//!
//! * Rule 10e (`crates/qcore-c-gateway/src/legacy_counted_users.rs`):
//!   unattributed counted-user operation (effect and exit calls), exit no
//!   clause covers (undecided and nonzero), position does not apply (loop
//!   calling a counted-user operation), recursive call (`derive_body` cycle),
//!   verified through itself (`verify_declared` cycle), `PATH_BOUND` (> 512
//!   paths), direct counter write (non-step assignment), `switch`, and jump /
//!   label (`goto` / label).
//! * Rule 10d (`crates/qcore-c-gateway/src/legacy_container_publication.rs`
//!   and borrowed-identity container-effect guards):
//!   "projection cannot name" (`Entry::Unnamed`), local container refusal with
//!   a non-null entry, and container-effect guards on borrowed-identity routes
//!   (`legacy_member_handoff.rs` and `legacy_borrowed_path_local.rs`).
//! * Rule 5l (`crates/qcore-c-gateway/src/legacy_checked_spec.rs`):
//!   `Withdrawal::Unreadable` when retained declaring texts cannot be
//!   classified.
//!
//! Every synthetic C declaration uses `__SIZE_TYPE__` (never plain `long` at a
//! contract position) and no `typedef enum`, so the fixtures read identically
//! under LP64 Linux and LLP64 Windows.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::counted_users::ClauseVerdict;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const COUNTED_AND_CONTAINER_CONTRACTS: &str = r#"module contract;

extern fn p_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nonnull);
};

extern fn p_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn p_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn p_list_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn u_ref(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_added(t, refs);
    ensures normal resource_return_none();
};

extern fn u_unref(t: ptr<mut, u8>, check: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(check, 0);
    ensures normal resource_borrowed(t);
    ensures normal resource_borrowed(check);
    ensures normal resource_user_dropped(t, refs);
    ensures normal resource_return_none();
};

extern fn u_flush(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, -1, restored);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};

extern fn u_self_op(t: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_added(t, refs);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: uses `__SIZE_TYPE__`, no plain `long` at contract positions.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ q_size_t;
struct p_list { struct p_list *prev, *next; };
struct p_entry { int tag; struct p_list _head; };
struct p_queue { struct p_list items; struct p_entry *item; };
struct u_task { int refs; struct u_task *next; };

void *p_alloc(q_size_t size);
void p_free(void *p);
void p_list_add(struct p_list *entry, struct p_list *head);
void p_list_del(struct p_list *entry);
void u_ref(struct u_task *t);
void u_unref(struct u_task *t, int check);
int u_flush(struct u_task *t);
void u_self_op(struct u_task *t);
"#;

fn load_contracts(extra: &[(&str, &str)]) -> ResourceContracts {
    let mut sources = BTreeMap::from([(
        "w45_refusals.qcore".to_owned(),
        COUNTED_AND_CONTAINER_CONTRACTS.to_owned(),
    )]);
    for (name, text) in extra {
        sources.insert((*name).to_owned(), (*text).to_owned());
    }
    load_resource_contract_sources(&sources).expect("fixture contracts load")
}

fn analyse_legacy(source: &str, entry: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let full = format!("{PRELUDE}\n{source}");
    analyze_legacy_c_translation_unit(&full, entry, contracts)
        .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{full}"))
}

fn diag_texts(summary: &LegacyProgramSummary, function: &str) -> Vec<String> {
    summary.functions[function]
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn clause_reasons(summary: &LegacyProgramSummary, function: &str) -> Vec<(ClauseVerdict, String)> {
    summary.functions[function]
        .counted_users
        .iter()
        .map(|record| (record.verdict, record.reason.clone()))
        .collect()
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            false
        }
    }
}

fn analyse_c11(source: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let full = format!("{PRELUDE}\n{source}");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &full,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        "subject",
        contracts,
    )
    .unwrap_or_else(|error| panic!("valid C11 fixture rejected: {error:?}\n{full}"));
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.expect("unit produced partial summary")
        }
    }
}

// ============================================================================
// Part 1: Rule 10e (`legacy_counted_users.rs`) undriven refusal arms
// ============================================================================

#[test]
fn rule_10e_unattributed_exit_call_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    let summary = analyse_legacy(
        "int subject(struct u_task *t) {
            u_ref(t);
            int r = u_flush(t->next);
            u_unref(t, 0);
            return r;
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons.iter().any(|(v, r)| {
            *v == ClauseVerdict::Undecided
                && r.contains("an unattributed counted-user operation by `u_flush`")
        }),
        "expected unattributed exit-call refusal, got clauses={reasons:?} diags={:?}",
        diag_texts(&summary, "subject")
    );
}

#[test]
fn rule_10e_uncovered_exit_undecided_and_nonzero_fail_closed() {
    let contracts = load_contracts(&[(
        "subject_exit.qcore",
        r#"module contract;
extern fn subject_undecided(t: ptr<mut, u8>, c: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_borrowed(c);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};
extern fn subject_nonzero(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_user_exit(t, 0, added);
    ensures normal resource_return_none();
};
"#,
    )]);

    // Undecided count reaching an uncovered exit (`return 1`).
    let summary_undecided = analyse_legacy(
        "int subject_undecided(struct u_task *t, int c) {
            u_ref(t);
            if (c) {
                return 0;
            }
            u_ref(t->next);
            return 1;
        }",
        "subject_undecided",
        &contracts,
    );
    assert_eq!(
        summary_undecided.functions["subject_undecided"].status,
        AnalysisStatus::Unknown,
        "{:?}",
        diag_texts(&summary_undecided, "subject_undecided")
    );
    assert!(
        diag_texts(&summary_undecided, "subject_undecided")
            .iter()
            .any(|d| d.contains("an exit no clause covers, for `t`")),
        "expected uncovered-exit undecided diagnostic, got {:?}",
        diag_texts(&summary_undecided, "subject_undecided")
    );

    // Known nonzero count (+1) reaching an uncovered exit (`return 1`).
    let summary_nonzero = analyse_legacy(
        "int subject_nonzero(struct u_task *t) {
            u_ref(t);
            return 1;
        }",
        "subject_nonzero",
        &contracts,
    );
    assert_eq!(
        summary_nonzero.functions["subject_nonzero"].status,
        AnalysisStatus::Unsafe,
        "{:?}",
        diag_texts(&summary_nonzero, "subject_nonzero")
    );
    let reasons = clause_reasons(&summary_nonzero, "subject_nonzero");
    assert!(
        reasons.iter().any(|(v, r)| {
            *v == ClauseVerdict::Refuted
                && r.contains("an exit no clause covers has added 1 users of `t`")
        }),
        "expected uncovered-exit refutation, got {reasons:?}"
    );
}

#[test]
fn rule_10e_position_does_not_apply_inside_loop_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    // Inside a loop body, `neutral_loop` queries `unit.call_effect("u_ref", ...)`,
    // which hits "`u_ref` declares counted-user clauses this position does not apply"
    // and refuses the loop fail-closed.
    let summary = analyse_legacy(
        "void subject(struct u_task *t, int n) {
            int i = 0;
            u_ref(t);
            while (i < n) {
                u_ref(t);
                i = i + 1;
            }
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("a loop")),
        "expected loop refusal via non-applying counted-user call, got {reasons:?}"
    );
}

#[test]
fn rule_10e_recursive_call_in_derived_helper_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    let summary = analyse_legacy(
        "static void rec_b(struct u_task *t);
        static void rec_a(struct u_task *t) {
            rec_b(t);
        }
        static void rec_b(struct u_task *t) {
            rec_a(t);
        }
        void subject(struct u_task *t) {
            u_ref(t);
            rec_a(t);
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("recursive call to `rec_a`")),
        "expected recursive-call refusal, got {reasons:?}"
    );
}

#[test]
fn rule_10e_verified_through_itself_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    // `u_self_op` declares `resource_user_added(t, refs)` and defines a body
    // calling `u_self_op(t)`, triggering `verify_declared`'s self-cycle refusal.
    let summary = analyse_legacy(
        "void u_self_op(struct u_task *t) {
            u_self_op(t);
        }
        void subject(struct u_task *t) {
            u_self_op(t);
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons.iter().any(|(v, r)| {
            *v == ClauseVerdict::Undecided && r.contains("is verified through itself")
        }),
        "expected verified-through-itself refusal, got {reasons:?}"
    );
}

#[test]
fn rule_10e_path_bound_exceeded_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    // 10 sequential independent branches produce 2^10 = 1024 > PATH_BOUND (512) paths.
    let summary = analyse_legacy(
        "void subject(struct u_task *t, int c) {
            int x = 0;
            u_ref(t);
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            if (c) { x = 1; } else { x = 2; }
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("more than 512 paths")),
        "expected PATH_BOUND refusal, got {reasons:?}"
    );
}

#[test]
fn rule_10e_direct_counter_write_refuses_fail_closed() {
    let contracts = load_contracts(&[]);
    let summary = analyse_legacy(
        "void subject(struct u_task *t) {
            u_ref(t);
            t->refs = 0;
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    let reasons = clause_reasons(&summary, "subject");
    assert!(
        reasons
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("a direct counter write")),
        "expected direct counter write refusal, got {reasons:?}"
    );
}

#[test]
fn rule_10e_switch_and_jump_label_refuse_fail_closed() {
    let contracts = load_contracts(&[]);

    // `switch` statement refusal.
    let summary_switch = analyse_legacy(
        "void subject(struct u_task *t, int k) {
            u_ref(t);
            switch (k) {
            case 0:
                break;
            default:
                break;
            }
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        summary_switch.functions["subject"].status,
        AnalysisStatus::Unknown,
        "{:?}",
        diag_texts(&summary_switch, "subject")
    );
    assert!(
        clause_reasons(&summary_switch, "subject")
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("a `switch`")),
        "expected switch refusal, got {:?}",
        clause_reasons(&summary_switch, "subject")
    );

    // `goto` / label refusal.
    let summary_goto = analyse_legacy(
        "void subject(struct u_task *t, int k) {
            u_ref(t);
            if (k) {
                goto out;
            }
        out:
            u_unref(t, 0);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        summary_goto.functions["subject"].status,
        AnalysisStatus::Unknown,
        "{:?}",
        diag_texts(&summary_goto, "subject")
    );
    assert!(
        clause_reasons(&summary_goto, "subject")
            .iter()
            .any(|(v, r)| *v == ClauseVerdict::Undecided && r.contains("a jump or label")),
        "expected jump/label refusal, got {:?}",
        clause_reasons(&summary_goto, "subject")
    );
}

// ============================================================================
// Part 2: Rule 10d (`legacy_container_publication.rs` & borrowed-identity guards)
// ============================================================================

#[test]
fn rule_10d_projection_cannot_name_refuses_and_withdraws_tracked() {
    let contracts = load_contracts(&[]);
    // Passing `0` (not an identifier or `&base->field`) hits `Entry::Unnamed`
    // ("publication by `p_list_add` of an object the projection cannot name"),
    // withdrawing all tracked objects so no false leak is accused.
    let summary = analyse_legacy(
        "void subject(struct p_queue *q) {
            struct p_entry *e = p_alloc(16);
            p_list_add(0, &q->items);
        }",
        "subject",
        &contracts,
    );
    let func = &summary.functions["subject"];
    assert_eq!(func.status, AnalysisStatus::Unknown, "{:?}", diag_texts(&summary, "subject"));
    assert!(
        diag_texts(&summary, "subject")
            .iter()
            .any(|d| d.contains("an object the projection cannot name")),
        "expected projection-cannot-name refusal, got {:?}",
        diag_texts(&summary, "subject")
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "refused unnamed publication must withdraw tracked objects without accusing a leak: {:?}",
        func.diagnostics
    );
}

#[test]
fn rule_10d_borrowed_identity_guards_reject_container_effect_callees() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[]);

    // 1. Member-handoff route (`legacy_member_handoff.rs`): storing a live
    //    object into a formal's member and then calling a container-effect
    //    callee (`p_list_del`) on it must NOT classify `p_list_del` as a pure
    //    borrowed call.
    let summary_handoff = analyse_c11(
        "void subject(struct p_queue *q) {
            struct p_entry *e = p_alloc(16);
            q->item = e;
            p_list_del(&e->_head);
        }",
        &contracts,
    );
    assert_ne!(
        summary_handoff.functions["subject"].status,
        AnalysisStatus::Safe,
        "container-effect callee after member store must not be admitted as pure borrowed: {:?}",
        diag_texts(&summary_handoff, "subject")
    );

    // 2. Borrowed-path-local route (`legacy_borrowed_path_local.rs`): a local
    //    loaded from a formal (`struct p_entry *cur = q->item`) passed to a
    //    container-effect callee (`p_list_add` into a local container) must
    //    not be admitted as a pure borrowed-path local.
    let summary_bpl = analyse_c11(
        "void subject(struct p_queue *q) {
            struct p_queue local;
            struct p_entry *cur = q->item;
            p_list_add(&cur->_head, &local.items);
        }",
        &contracts,
    );
    assert_ne!(
        summary_bpl.functions["subject"].status,
        AnalysisStatus::Safe,
        "container-effect callee on borrowed-path local must not be admitted as Safe: {:?}",
        diag_texts(&summary_bpl, "subject")
    );
}

// ============================================================================
// Part 3: Rule 5l (`legacy_checked_spec.rs` `Withdrawal::Unreadable`)
// ============================================================================

#[test]
fn rule_5l_checked_spec_unreadable_withdraws_all_fail_closed() {
    let mut contracts = load_contracts(&[(
        "checked_spec.qv",
        r#"module contract;
extern fn w_make(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nonnull);
};
"#,
    )]);
    // Corrupt the retained source assumptions so `declared_checked_specifications`
    // / `declared_abi` returns `Err(...)`, driving unreadable-source withdrawal.
    contracts.set_source_assumptions(BTreeMap::from([(
        "corrupt.qv".to_owned(),
        "module contract; extern fn broken( {{{ not valid syntax".to_owned(),
    )]));

    let summary = analyse_legacy(
        "void *w_make(q_size_t size) {
            return p_alloc(size);
        }
        void subject(void) {
            void *p = w_make(16);
            p_free(p);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        summary.functions["w_make"].status,
        AnalysisStatus::Unknown,
        "{:?}",
        diag_texts(&summary, "w_make")
    );
    assert!(
        diag_texts(&summary, "w_make").iter().any(|d| {
            d.contains("its declaring texts could not be classified")
                || d.contains("abi-unreadable-declared-sources")
        }),
        "expected unreadable-source withdrawal diagnostic on w_make, got {:?}",
        diag_texts(&summary, "w_make")
    );
    assert_eq!(
        summary.functions["subject"].status,
        AnalysisStatus::Unknown,
        "caller of unreadable withdrawn contracts must fail closed: {:?}",
        diag_texts(&summary, "subject")
    );
}
