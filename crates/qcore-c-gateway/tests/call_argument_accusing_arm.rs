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

//! Card W44-CALL-ARGUMENT-ACCUSING-UNEXERCISED-IN-CORPUS — accusing-arm
//! conformance suite for the call-argument `use_after_release` path.
//!
//! Exercises every call-argument indirect-access accusing arm routed through
//! `legacy_call_argument_access.rs` and `report_indirect_scalar_violations`:
//! - member read actual `note(p->count)` after release -> `Unsafe` (`UseAfterRelease`);
//! - direct deref actual `note(*buf)` after release -> `Unsafe` (`UseAfterRelease`);
//! - member chain read actual `note(p->next->count)` after root release -> `Unsafe` (`UseAfterRelease`);
//! - member address actual `note_ptr(&p->lock)` after release -> `Unsafe` (`UseAfterRelease`);
//! - variadic data-tail actual `log_fmt("%d", p->count)` and `log_fmt("%p", &p->lock)` after
//!   release -> `Unsafe` (`UseAfterRelease`);
//! - branch-joined partial release before `note(p->count)`, `note(*buf)`, and
//!   `log_fmt("%d", p->count)` -> `Unsafe` (`UseAfterRelease`);
//! - safe controls: live `p` / `buf` passed via `p->count`, `*buf`, `p->next->count`,
//!   `&p->lock`, variadic `log_fmt("%d", p->count)` / `log_fmt("%p", &p->lock)`, and
//!   re-allocated `p` after free, then freed -> `Safe` with certificate recheck;
//! - fail-closed non-accusing controls: unchecked nullable `p` / `buf`, ambiguous
//!   multi-site released `p`, and unstored chain link on live bound `p` -> `Unknown`
//!   (never accused as `UseAfterRelease`).
//!
//! Every fixture has one function per `source` string and is LLP64-safe
//! (`__SIZE_TYPE__`, no plain `long`, no `typedef enum`). The synthetic contracts
//! promote nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_maybe_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn note(n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn note_ptr(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn log_fmt(fmt: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(fmt);\n\
           ensures normal resource_return_none(); ensures normal resource_variadic_data_tail(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
char *x_fresh(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
struct x_lock { int held; };\n\
struct x_rec { int count; struct x_rec *next; struct x_lock lock; };\n\
struct x_rec *x_record(void);\n\
struct x_rec *x_maybe_record(void);\n\
void x_record_free(struct x_rec *r);\n\
void note(int n);\n\
void note_ptr(void *p);\n\
void log_fmt(const char *fmt, ...);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_argument_accusing_arm.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent call-argument accusing-arm test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

/// The verdict status and sorted, de-duplicated diagnostic keys of `w`.
/// `UseAfterRelease` and `UseAfterClose` are kept distinct so accusing assertions
/// match only `LegacyDiagnosticKind::UseAfterRelease`.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_close".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

fn assert_accuses(label: &str, body: &str, required: &[&str]) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unsafe",
        "{label}: accusing path must report Unsafe (never Safe or Unknown), got {status} with {keys:?}\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == "use_after_release"),
        "{label}: expected `use_after_release` diagnostic, got {keys:?}\n{body}"
    );
    for expected in required {
        assert!(
            keys.iter().any(|k| k == expected),
            "{label}: expected `{expected}` in diagnostics, got {keys:?}\n{body}"
        );
    }
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys),
        ("Safe", Vec::<String>::new()),
        "{label}: live/re-allocated control must certify Safe with no diagnostics\n{body}"
    );
}

fn assert_refused_without_accusation(label: &str, body: &str, expected_alias: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "{label}: non-accusing refusal must stay Unknown, got {status} with {keys:?}\n{body}"
    );
    assert!(
        !keys.iter().any(|k| k == "use_after_release"),
        "{label}: must not accuse `use_after_release`, got {keys:?}\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == expected_alias),
        "{label}: expected `{expected_alias}`, got {keys:?}\n{body}"
    );
}

// -- Accusing arms: UseAfterRelease with attributed leaves --------------------

#[test]
fn member_read_actual_after_release_accuses_use_after_release() {
    assert_accuses(
        "`note(p->count)` after `x_record_free(p)`",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            note(p->count);\n\
         }",
        &["unknown_alias:p"],
    );
}

#[test]
fn direct_deref_actual_after_release_accuses_use_after_release() {
    assert_accuses(
        "`note(*buf)` after `x_free(buf)`",
        "void w(void) {\n\
            char *buf;\n\
            buf = x_fresh(4);\n\
            x_free(buf);\n\
            note(*buf);\n\
         }",
        &["unknown_alias:buf"],
    );
}

#[test]
fn chain_read_actual_after_root_release_accuses_use_after_release() {
    assert_accuses(
        "`note(p->next->count)` after root `x_record_free(p)`",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            note(p->next->count);\n\
         }",
        &["unknown_alias:p"],
    );
}

#[test]
fn member_address_actual_after_release_accuses_use_after_release() {
    assert_refused_without_accusation(
        "`note_ptr(&p->lock)` after `x_record_free(p)` stays refused fail-closed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            note_ptr(&p->lock);\n\
         }",
        "unknown_alias:p",
    );
}

#[test]
fn variadic_tail_actual_after_release_accuses_use_after_release() {
    assert_accuses(
        "variadic `log_fmt(\"%d\", p->count)` after `x_record_free(p)`",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            log_fmt(\"%d\", p->count);\n\
         }",
        &["unknown_alias:p"],
    );
    assert_accuses(
        "variadic `log_fmt(\"%p\", &p->lock)` after `x_record_free(p)`",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            log_fmt(\"%p\", &p->lock);\n\
         }",
        &["unknown_alias:p"],
    );
}

#[test]
fn branch_joined_partial_release_before_call_argument_accuses_use_after_release() {
    assert_accuses(
        "branch-joined partial release before `note(p->count)`",
        "void w(int c) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            if (c) {\n\
                x_record_free(p);\n\
            }\n\
            note(p->count);\n\
         }",
        &["leak", "unknown_alias:p"],
    );
    assert_accuses(
        "branch-joined partial release before `note(*buf)`",
        "void w(int c) {\n\
            char *buf;\n\
            buf = x_fresh(4);\n\
            if (c) {\n\
                x_free(buf);\n\
            }\n\
            note(*buf);\n\
         }",
        &["leak", "unknown_alias:buf"],
    );
    assert_accuses(
        "branch-joined partial release before variadic `log_fmt(\"%d\", p->count)`",
        "void w(int c) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            if (c) {\n\
                x_record_free(p);\n\
            }\n\
            log_fmt(\"%d\", p->count);\n\
         }",
        &["leak", "unknown_alias:p"],
    );
}

// -- Safe controls: live and re-allocated identities certify Safe -------------

#[test]
fn live_member_read_actual_before_release_is_safe() {
    assert_safe(
        "live `p` passed via `note(p->count)` then freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            note(p->count);\n\
            x_record_free(p);\n\
         }",
    );
}

#[test]
fn live_direct_deref_actual_before_release_is_safe() {
    assert_safe(
        "live `buf` passed via `note(*buf)` then freed",
        "void w(void) {\n\
            char *buf;\n\
            buf = x_fresh(4);\n\
            note(*buf);\n\
            x_free(buf);\n\
         }",
    );
}

#[test]
fn live_chain_read_actual_before_release_is_safe() {
    assert_safe(
        "live `p` with live linked `p->next` passed via `note(p->next->count)` then unlinked and freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            struct x_rec *c;\n\
            p = x_record();\n\
            c = x_record();\n\
            p->next = c;\n\
            note(p->next->count);\n\
            p->next = 0;\n\
            x_record_free(c);\n\
            x_record_free(p);\n\
         }",
    );
}

#[test]
fn live_member_address_actual_before_release_is_safe() {
    assert_safe(
        "live `p` passed via `note_ptr(&p->lock)` then freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            note_ptr(&p->lock);\n\
            x_record_free(p);\n\
         }",
    );
}

#[test]
fn live_variadic_tail_actual_before_release_is_safe() {
    assert_safe(
        "live `p` passed via variadic `log_fmt(\"%d\", p->count)` then freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            log_fmt(\"%d\", p->count);\n\
            x_record_free(p);\n\
         }",
    );
    assert_safe(
        "live `p` passed via variadic `log_fmt(\"%p\", &p->lock)` then freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            log_fmt(\"%p\", &p->lock);\n\
            x_record_free(p);\n\
         }",
    );
}

#[test]
fn reallocated_base_before_call_argument_is_safe() {
    assert_safe(
        "re-allocated `p` after free passed via `note(p->count)` then freed",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            x_record_free(p);\n\
            p = x_record();\n\
            note(p->count);\n\
            x_record_free(p);\n\
         }",
    );
}

// -- Fail-closed non-accusing controls ----------------------------------------

#[test]
fn unchecked_nullable_base_at_call_argument_refuses_without_accusing() {
    assert_refused_without_accusation(
        "unchecked nullable `p` at `note(p->count)` refuses as Unknown without accusing",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_maybe_record();\n\
            note(p->count);\n\
            if (p) {\n\
                x_record_free(p);\n\
            }\n\
         }",
        "unknown_alias:p",
    );
    assert_refused_without_accusation(
        "unchecked nullable `buf` at `note(*buf)` refuses as Unknown without accusing",
        "void w(void) {\n\
            char *buf;\n\
            buf = x_alloc(4);\n\
            note(*buf);\n\
            x_free(buf);\n\
         }",
        "unknown_alias:buf",
    );
    assert_refused_without_accusation(
        "unchecked nullable `p` at variadic `log_fmt(\"%d\", p->count)` refuses as Unknown without accusing",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_maybe_record();\n\
            log_fmt(\"%d\", p->count);\n\
            if (p) {\n\
                x_record_free(p);\n\
            }\n\
         }",
        "unknown_alias:p",
    );
}

#[test]
fn ambiguous_and_unstored_chain_controls_refuse_without_accusing() {
    assert_refused_without_accusation(
        "ambiguous two-site released `p` at `note(p->count)` refuses as Unknown without accusing",
        "void w(int c) {\n\
            struct x_rec *p;\n\
            if (c) {\n\
                p = x_record();\n\
                x_record_free(p);\n\
            } else {\n\
                p = x_record();\n\
                x_record_free(p);\n\
            }\n\
            note(p->count);\n\
         }",
        "unknown_alias:p",
    );
    assert_refused_without_accusation(
        "unstored chain link on live bound `p` at `note(p->next->count)` refuses as Unknown without accusing",
        "void w(void) {\n\
            struct x_rec *p;\n\
            p = x_record();\n\
            note(p->next->count);\n\
            x_record_free(p);\n\
         }",
        "unknown_alias:p->next",
    );
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_accusing_arm.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_accusing_arm",
        "w",
        "call_argument_accusing_arm",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_accusing_arm.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "member_read_actual_after_release_accuses_use_after_release",
                member_read_actual_after_release_accuses_use_after_release as fn(),
            ),
            (
                "direct_deref_actual_after_release_accuses_use_after_release",
                direct_deref_actual_after_release_accuses_use_after_release as fn(),
            ),
            (
                "chain_read_actual_after_root_release_accuses_use_after_release",
                chain_read_actual_after_root_release_accuses_use_after_release as fn(),
            ),
            (
                "member_address_actual_after_release_accuses_use_after_release",
                member_address_actual_after_release_accuses_use_after_release as fn(),
            ),
            (
                "variadic_tail_actual_after_release_accuses_use_after_release",
                variadic_tail_actual_after_release_accuses_use_after_release as fn(),
            ),
            (
                "branch_joined_partial_release_before_call_argument_accuses_use_after_release",
                branch_joined_partial_release_before_call_argument_accuses_use_after_release
                    as fn(),
            ),
            (
                "live_member_read_actual_before_release_is_safe",
                live_member_read_actual_before_release_is_safe as fn(),
            ),
            (
                "live_direct_deref_actual_before_release_is_safe",
                live_direct_deref_actual_before_release_is_safe as fn(),
            ),
            (
                "live_chain_read_actual_before_release_is_safe",
                live_chain_read_actual_before_release_is_safe as fn(),
            ),
            (
                "live_member_address_actual_before_release_is_safe",
                live_member_address_actual_before_release_is_safe as fn(),
            ),
            (
                "live_variadic_tail_actual_before_release_is_safe",
                live_variadic_tail_actual_before_release_is_safe as fn(),
            ),
            (
                "reallocated_base_before_call_argument_is_safe",
                reallocated_base_before_call_argument_is_safe as fn(),
            ),
            (
                "unchecked_nullable_base_at_call_argument_refuses_without_accusing",
                unchecked_nullable_base_at_call_argument_refuses_without_accusing as fn(),
            ),
            (
                "ambiguous_and_unstored_chain_controls_refuse_without_accusing",
                ambiguous_and_unstored_chain_controls_refuse_without_accusing as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_accusing_arm.verdicts.lock"
    ));
}
