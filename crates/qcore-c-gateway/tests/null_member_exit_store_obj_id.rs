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

//! Card `NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY` (gateway rules 14x–14z;
//! Lean companion `QCore.NullMemberExitStoreObjId` beside
//! `QCore.NullMemberScope`):
//!
//! Members set back to `NULL` on an existing object (`s->ptr = 0`, an exit
//! store such as a reset or an unlink) have no checked scoped reading without
//! object-identity discharge. Without discharging custody or object identity:
//!
//! - Negative fail-closed controls:
//!   1. Core decision checks: `stable_standing` withdraws on any failed
//!      (unproved/NULL) exit store, and `persist` forgets non-null facts when
//!      stability is not in force (or when the fact is `Null`).
//!   2. Recording an exit store `s->ptr = 0` against a declared `stable`
//!      member marks the store as a non-discharged `violation` assignment,
//!      withdrawing the declaration.
//!   3. Dereferencing `s->ptr` directly after `s->ptr = 0` without a null
//!      check stays non-`Safe` (`Unsafe`).
//!   4. Dereferencing `s->ptr` after a conditional/potential reset
//!      (`if (flag) s->ptr = 0;`) without a fresh null check stays non-`Safe`
//!      (`Unknown`).
//!   5. Dereferencing `s->ptr` after an intervening call without stability
//!      (and without a fresh null check) stays non-`Safe` (`Unknown`), both
//!      with no declaration and with a scope-only declaration.
//!   6. Custody: resetting `h->ptr = 0` on a struct holding a live owned
//!      allocation without freeing `h->ptr` stays non-`Safe` (never `Safe`).
//!   7. Custody: resetting a local pointer `p = 0` holding a live owned
//!      allocation without freeing `p` stays non-`Safe` (`Unsafe` leak).
//!   8. Custody: dereferencing `s->next->val` after resetting `s->next = 0`
//!      without a null check stays non-`Safe`.
//! - Positive controls:
//!   9. Null-checking `s->ptr` before reading/using it after a conditional
//!   reset or an intervening call certifies `Safe` (null-deref).
//!  10. Freeing `p` before setting `p = 0` (`q_free(p); p = 0;`) certifies
//!      `Safe` with certificate recheck (custody).
//!  11. Null-checking `s->ptr` in a scalar-reading helper alongside tracked
//!      allocation and `q_free(p); p = 0;` certifies `Safe` with certificate
//!      recheck (custody).
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::null_deref::{Nullness, Proof};
use qcore_core::null_member_scope::{persist, stable_standing};

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` instead of `size_t` /
// `unsigned long`, no plain `long` at contract positions, no `typedef enum`.
const NULL_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int val; struct S *ptr; };
void nd_use(void *p);
struct S *nd_make(int k);
";

const CUSTODY_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Holder { int val; void *ptr; };
struct Node { int val; struct Node *next; };
void *q_alloc(void);
void q_free(void *p);
";

const STABLE_BOUNDS_QV: &str = "\
module contract;

extern fn nd_make(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, ptr) where quant #scope [[stable]];
};
";

const SCOPE_ONLY_BOUNDS_QV: &str = "\
module contract;

extern fn scoped(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, ptr, s) where quant #scope [[scope]];
};
";

const RESOURCE_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn load_bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "null_member_exit_store_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("synthetic .qv bounds contracts load"),
        None => BoundsContracts::default(),
    }
}

fn load_resources() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "null_member_exit_store_obj_id.qv".to_owned(),
        RESOURCE_CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic .qv resource contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent null-member-exit-store-obj-id test: {reason}");
            false
        }
    }
}

fn run_null(source: &str, functions: &[&str], clauses: Option<&str>) -> NullUnitReport {
    let text = format!("{NULL_DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let names = functions
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(
        &unit,
        &names,
        &ResourceContracts::default(),
        &load_bounds(clauses),
    )
    .unwrap_or_else(|error| panic!("null fixture rejected: {error}\n{text}"))
}

fn null_row<'a>(unit: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    unit.row(name)
        .unwrap_or_else(|| panic!("missing null row `{name}`"))
}

#[derive(Debug)]
struct CustodyRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{CUSTODY_DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &load_resources(),
        "",
    )
    .unwrap_or_else(|error| panic!("custody fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result must recheck");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    CustodyRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Core decision checks (stable_standing & persist)
// ---------------------------------------------------------------------------

#[test]
fn exit_store_withdraws_stability_and_forgets_non_null_persistence() {
    // A single unproved / NULL exit store withdraws the stable declaration.
    assert_eq!(stable_standing(1, 1), "withdrawn");
    assert_eq!(stable_standing(5, 1), "withdrawn");
    // Without stability in force, a non-null fact is never kept across a call.
    let non_null = Nullness::proved(Proof::Tested(1));
    assert_eq!(persist(&non_null, "S.ptr", false), None);
    // A known-NULL fact is never kept even if stability were claimed.
    assert_eq!(persist(&Nullness::Null, "S.ptr", true), None);
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls (null-deref)
// ---------------------------------------------------------------------------

#[test]
fn exit_store_to_stable_member_is_recorded_as_non_discharged_violation() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "void reset_member(struct S *s) { if (!s) return; s->ptr = 0; }",
        &["reset_member"],
        Some(STABLE_BOUNDS_QV),
    );
    let recorded = unit
        .stable_stores
        .iter()
        .find(|store| store.function == "reset_member" && store.member == "S.ptr")
        .unwrap_or_else(|| panic!("expected stable store record: {:#?}", unit.stable_stores));
    assert_eq!(recorded.kind, "assignment");
    assert!(
        recorded.outcome.starts_with("violation"),
        "expected violation outcome, got {}",
        recorded.outcome
    );
    assert_eq!(stable_standing(1, 1), "withdrawn");
}

#[test]
fn deref_directly_after_exit_store_without_null_check_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "int subject(struct S *s) { if (!s) return 0; s->ptr = 0; return s->ptr->val; }",
        &["subject"],
        None,
    );
    let row = null_row(&unit, "subject");
    assert_ne!(row.verdict, "Safe", "{row:#?}");
}

#[test]
fn deref_after_conditional_reset_without_null_check_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "int subject(struct S *s, int flag) { \
             if (!s || !s->ptr) return 0; \
             if (flag) s->ptr = 0; \
             return s->ptr->val; \
         }",
        &["subject"],
        None,
    );
    let row = null_row(&unit, "subject");
    assert_ne!(row.verdict, "Safe", "{row:#?}");
}

#[test]
fn deref_after_intervening_call_without_stability_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "int subject(struct S *s) { \
             if (!s || !s->ptr) return 0; \
             nd_use(s); \
             return s->ptr->val; \
         }",
        &["subject"],
        None,
    );
    let row = null_row(&unit, "subject");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|check| check.subject == "s->ptr" && check.outcome == "candidate"),
        "{row:#?}"
    );
}

#[test]
fn scope_entry_without_stability_forgets_member_across_call() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "int scoped(struct S *s) { \
             if (!s) return 0; \
             int v = s->ptr->val; \
             nd_use(s); \
             return v + s->ptr->val; \
         }",
        &["scoped"],
        Some(SCOPE_ONLY_BOUNDS_QV),
    );
    let row = null_row(&unit, "scoped");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|check| check.subject == "s->ptr" && check.outcome == "candidate"),
        "{row:#?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls (custody)
// ---------------------------------------------------------------------------

#[test]
fn resetting_struct_member_holding_live_alloc_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "int subject(struct Holder *h) { \
             if (!h) return 0; \
             void *p = q_alloc(); \
             if (!p) return 0; \
             h->ptr = p; \
             h->ptr = 0; \
             return 0; \
         }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "overwriting `h->ptr = 0` without freeing live allocation must stay non-Safe: {run:?}"
    );
}

#[test]
fn resetting_local_pointer_holding_live_alloc_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "int subject(void) { \
             void *p = q_alloc(); \
             if (!p) return 0; \
             p = 0; \
             return 0; \
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(
        run.diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic when resetting `p = 0` without freeing: {run:?}"
    );
}

#[test]
fn deref_after_member_null_reset_in_custody_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "int subject(struct Node *s) { \
             if (!s) return 0; \
             s->next = 0; \
             return s->next->val; \
         }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "dereferencing `s->next->val` after `s->next = 0` must stay non-Safe: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls (null-deref & custody)
// ---------------------------------------------------------------------------

#[test]
fn null_checking_member_before_deref_after_potential_reset_certifies_safe() {
    if !clang_available() {
        return;
    }
    let unit = run_null(
        "int guarded_reset(struct S *s, int flag) { \
             if (!s || !s->ptr) return 0; \
             if (flag) s->ptr = 0; \
             if (!s->ptr) return 0; \
             return s->ptr->val; \
         }\n\
         int guarded_call(struct S *s) { \
             if (!s || !s->ptr) return 0; \
             nd_use(s); \
             if (s->ptr != 0) return s->ptr->val; \
             return 0; \
         }",
        &["guarded_reset", "guarded_call"],
        None,
    );
    assert_eq!(null_row(&unit, "guarded_reset").verdict, "Safe");
    assert_eq!(null_row(&unit, "guarded_call").verdict, "Safe");
}

#[test]
fn freeing_pointer_before_resetting_to_null_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "int subject(void) { \
             void *p = q_alloc(); \
             if (!p) return 0; \
             q_free(p); \
             p = 0; \
             return 0; \
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

#[test]
fn null_checked_member_read_beside_freed_and_reset_pointer_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "int subject(struct Holder *h) { \
             void *p = q_alloc(); \
             int out = 0; \
             if (!p) return 0; \
             if (h) { \
                 if (h->ptr) { \
                     out = h->val; \
                 } \
             } \
             q_free(p); \
             p = 0; \
             return out; \
         }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/null_member_exit_store_obj_id.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_member_exit_store_obj_id",
        "subject",
        "null_member_exit_store_obj_id",
        &verdict_lock::canonical_contracts_sha256(&[(
            "null_member_exit_store_obj_id.qv",
            RESOURCE_CONTRACTS_QV,
        )]),
        &[
            (
                "exit_store_withdraws_stability_and_forgets_non_null_persistence",
                exit_store_withdraws_stability_and_forgets_non_null_persistence as fn(),
            ),
            (
                "exit_store_to_stable_member_is_recorded_as_non_discharged_violation",
                exit_store_to_stable_member_is_recorded_as_non_discharged_violation as fn(),
            ),
            (
                "deref_directly_after_exit_store_without_null_check_stays_non_safe",
                deref_directly_after_exit_store_without_null_check_stays_non_safe as fn(),
            ),
            (
                "deref_after_conditional_reset_without_null_check_stays_non_safe",
                deref_after_conditional_reset_without_null_check_stays_non_safe as fn(),
            ),
            (
                "deref_after_intervening_call_without_stability_stays_non_safe",
                deref_after_intervening_call_without_stability_stays_non_safe as fn(),
            ),
            (
                "scope_entry_without_stability_forgets_member_across_call",
                scope_entry_without_stability_forgets_member_across_call as fn(),
            ),
            (
                "resetting_struct_member_holding_live_alloc_without_free_stays_non_safe",
                resetting_struct_member_holding_live_alloc_without_free_stays_non_safe as fn(),
            ),
            (
                "resetting_local_pointer_holding_live_alloc_without_free_stays_non_safe",
                resetting_local_pointer_holding_live_alloc_without_free_stays_non_safe as fn(),
            ),
            (
                "deref_after_member_null_reset_in_custody_stays_non_safe",
                deref_after_member_null_reset_in_custody_stays_non_safe as fn(),
            ),
            (
                "null_checking_member_before_deref_after_potential_reset_certifies_safe",
                null_checking_member_before_deref_after_potential_reset_certifies_safe as fn(),
            ),
            (
                "freeing_pointer_before_resetting_to_null_certifies_safe",
                freeing_pointer_before_resetting_to_null_certifies_safe as fn(),
            ),
            (
                "null_checked_member_read_beside_freed_and_reset_pointer_certifies_safe",
                null_checked_member_read_beside_freed_and_reset_pointer_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_member_exit_store_obj_id.verdicts.lock"
    ));
}
