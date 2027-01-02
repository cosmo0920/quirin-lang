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

//! Card W43-INDIRECT-ACCUSING-UNEXERCISED-IN-CORPUS — accusing-arm conformance
//! suite for `report_indirect_scalar_violations`.
//!
//! Exercises every accusing and non-accusing branch of
//! `report_indirect_scalar_violations` in `legacy_transfer.rs`:
//! - direct scalar read (`*p`, `p[0]`) and store (`*p = 0`, `p[0] = 0`) after free;
//! - member read (`v = r->count`, `return r->count`) and store (`r->count = 1`, `r->count += 1`) after free;
//! - member chain read and store (`r->next->count`) after root free;
//! - derived-pointer read and store (`x_chr` / `x_chr_mut`) after base free;
//! - branch-joined partial release (`if (c) { free(p); } return p->count;`);
//! - loop-carried release (released on an earlier iteration, accessed on a later one);
//! - pointer step after free (`q = p + 1`);
//! - negative non-accusing controls: live access before free, re-allocated pointer
//!   after free, unguarded nullable base, and ambiguous multi-site base.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, `unsigned long long`, no plain
//! `long`, no `typedef enum`). The synthetic `x_*` contracts promote nothing.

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
extern fn x_chr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_interior(s, nullable); };\n\
extern fn x_chr_mut(s: ptr<mut, u8>, c: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_interior(s, nullable); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, `unsigned long long`
// for 64-bit scalar fields, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
char *x_fresh(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
char *x_chr(const char *s, int c);\n\
char *x_chr_mut(char *s, int c);\n\
struct x_rec { int count; unsigned long long total; struct x_rec *next; };\n\
struct x_rec *x_record(void);\n\
void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "indirect_scalar_accusing_arm.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent indirect-scalar accusing-arm test: {reason}");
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

// -- Direct scalar reads and stores after free --------------------------------

#[test]
fn direct_read_after_free_accuses_use_after_release() {
    assert_accuses(
        "direct dereference read `*p` after `x_free(p)`",
        "int w(void) {\n\
            char *p;\n\
            int v;\n\
            p = x_fresh(4);\n\
            x_free(p);\n\
            v = *p;\n\
            return v;\n\
         }",
        &["unknown_alias:p"],
    );
    assert_accuses(
        "direct subscript read `p[0]` after `x_free(p)`",
        "int w(void) {\n\
            char *p;\n\
            int v;\n\
            p = x_fresh(4);\n\
            x_free(p);\n\
            v = p[0];\n\
            return v;\n\
         }",
        &["unknown_alias:p"],
    );
}

#[test]
fn direct_store_after_free_accuses_use_after_release() {
    assert_accuses(
        "direct dereference store `*p = 0` after `x_free(p)`",
        "void w(void) {\n\
            char *p;\n\
            p = x_fresh(4);\n\
            x_free(p);\n\
            *p = 0;\n\
         }",
        &["unknown_alias:p"],
    );
    assert_accuses(
        "direct subscript store `p[0] = 0` after `x_free(p)`",
        "void w(void) {\n\
            char *p;\n\
            p = x_fresh(4);\n\
            x_free(p);\n\
            p[0] = 0;\n\
         }",
        &["unknown_alias:p"],
    );
}

// -- Member reads, stores, and member chains after free -----------------------

#[test]
fn member_read_after_free_accuses_use_after_release() {
    assert_accuses(
        "member read `v = r->count` after `x_record_free(r)`",
        "int w(void) {\n\
            struct x_rec *r;\n\
            int v;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            v = r->count;\n\
            return v;\n\
         }",
        &["unknown_alias:r"],
    );
    assert_accuses(
        "return-position member read `return r->count` after `x_record_free(r)`",
        "int w(void) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            return r->count;\n\
         }",
        &["unknown_alias:r"],
    );
}

#[test]
fn member_store_after_free_accuses_use_after_release() {
    assert_accuses(
        "compound member store `r->count += 1` after `x_record_free(r)`",
        "void w(void) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            r->count += 1;\n\
         }",
        &["unknown_alias:r"],
    );
    assert_accuses(
        "increment member update `r->count++` after `x_record_free(r)`",
        "void w(void) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            r->count++;\n\
         }",
        &["unknown_alias:r"],
    );
}

#[test]
fn member_chain_read_and_store_after_root_free_accuses_use_after_release() {
    assert_accuses(
        "member chain read `v = r->next->count` after root `x_record_free(r)`",
        "int w(void) {\n\
            struct x_rec *r;\n\
            int v;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            v = r->next->count;\n\
            return v;\n\
         }",
        &["unknown_alias:r"],
    );
    assert_accuses(
        "member chain store `r->next->count = 1` after root `x_record_free(r)`",
        "void w(void) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            r->next->count = 1;\n\
         }",
        &["unknown_alias:r"],
    );
}

// -- Derived-pointer read and store after base free ---------------------------

#[test]
fn derived_pointer_read_and_store_after_base_free_accuses_use_after_release() {
    assert_accuses(
        "derived-pointer read `v = *p` after base `x_free(b)`",
        "int w(void) {\n\
            char *b;\n\
            char *p;\n\
            int v;\n\
            v = 0;\n\
            b = x_fresh(8);\n\
            p = x_chr(b, 58);\n\
            if (p) {\n\
                x_free(b);\n\
                v = *p;\n\
            } else {\n\
                x_free(b);\n\
            }\n\
            return v;\n\
         }",
        &["unknown_alias:p"],
    );
    assert_accuses(
        "mutable derived-pointer store `*p = 0` after base `x_free(b)`",
        "void w(void) {\n\
            char *b;\n\
            char *p;\n\
            b = x_fresh(8);\n\
            p = x_chr_mut(b, 58);\n\
            if (p) {\n\
                x_free(b);\n\
                *p = 0;\n\
            } else {\n\
                x_free(b);\n\
            }\n\
         }",
        &["unknown_alias:p"],
    );
}

// -- Branch-joined partial release --------------------------------------------

#[test]
fn branch_joined_partial_release_accuses_use_after_release() {
    assert_accuses(
        "branch-joined partial release before `return r->count`",
        "int w(int c) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            if (c) {\n\
                x_record_free(r);\n\
            }\n\
            return r->count;\n\
         }",
        &["leak", "unknown_alias:r"],
    );
    assert_accuses(
        "branch-joined partial release before scalar read `v = *p`",
        "int w(int c) {\n\
            char *p;\n\
            int v;\n\
            p = x_fresh(4);\n\
            if (c) {\n\
                x_free(p);\n\
            }\n\
            v = *p;\n\
            return v;\n\
         }",
        &["leak", "unknown_alias:p"],
    );
    assert_accuses(
        "branch-joined partial release before compound member store `r->count += 1`",
        "void w(int c) {\n\
            struct x_rec *r;\n\
            r = x_record();\n\
            if (c) {\n\
                x_record_free(r);\n\
            }\n\
            r->count += 1;\n\
         }",
        &["leak", "unknown_alias:r"],
    );
}

// -- Loop-carried release -----------------------------------------------------

#[test]
fn loop_carried_release_accuses_use_after_release() {
    assert_accuses(
        "loop-carried release before member read `r->count` on subsequent iteration",
        "int w(int n) {\n\
            struct x_rec *r;\n\
            int i;\n\
            int sum;\n\
            r = x_record();\n\
            sum = 0;\n\
            for (i = 0; i < n; i++) {\n\
                if (i > 0) {\n\
                    sum = sum + r->count;\n\
                } else {\n\
                    x_record_free(r);\n\
                }\n\
            }\n\
            return sum;\n\
         }",
        &["unknown_alias:r"],
    );
    assert_accuses(
        "loop-carried release before scalar store `p[0] = 0` on subsequent iteration",
        "void w(int n) {\n\
            char *p;\n\
            int i;\n\
            p = x_fresh(4);\n\
            for (i = 0; i < n; i++) {\n\
                if (i > 0) {\n\
                    p[0] = 0;\n\
                } else {\n\
                    x_free(p);\n\
                }\n\
            }\n\
         }",
        &["unknown_alias:p"],
    );
}

// -- Pointer step after free --------------------------------------------------

#[test]
fn pointer_step_after_free_accuses_use_after_release() {
    assert_accuses(
        "pointer arithmetic step `q = p + 1` after `x_free(p)`",
        "void w(void) {\n\
            char *p;\n\
            char *q;\n\
            p = x_fresh(8);\n\
            x_free(p);\n\
            q = p + 1;\n\
         }",
        &["unknown_alias:p"],
    );
}

// -- Negative non-accusing controls -------------------------------------------

#[test]
fn live_access_before_free_is_safe_without_accusation() {
    assert_safe(
        "scalar store and read on a live allocation before `x_free(p)`",
        "int w(void) {\n\
            char *p;\n\
            int v;\n\
            p = x_fresh(4);\n\
            p[0] = 1;\n\
            v = *p;\n\
            x_free(p);\n\
            return v;\n\
         }",
    );
    assert_safe(
        "member store and read on a live record before `x_record_free(r)`",
        "int w(void) {\n\
            struct x_rec *r;\n\
            int v;\n\
            r = x_record();\n\
            r->count = 7;\n\
            v = r->count;\n\
            x_record_free(r);\n\
            return v;\n\
         }",
    );
    assert_safe(
        "derived pointer access while base allocation is still live",
        "int w(void) {\n\
            char *b;\n\
            char *p;\n\
            int v;\n\
            v = 0;\n\
            b = x_fresh(8);\n\
            p = x_chr_mut(b, 58);\n\
            if (p) {\n\
                *p = 0;\n\
                v = *p;\n\
            }\n\
            x_free(b);\n\
            return v;\n\
         }",
    );
}

#[test]
fn reallocated_pointer_after_free_is_safe_without_accusation() {
    assert_safe(
        "re-allocated scalar buffer after free must not false-positive",
        "int w(void) {\n\
            char *p;\n\
            int v;\n\
            p = x_fresh(4);\n\
            x_free(p);\n\
            p = x_fresh(4);\n\
            p[0] = 1;\n\
            v = *p;\n\
            x_free(p);\n\
            return v;\n\
         }",
    );
    assert_safe(
        "re-allocated record after free must not false-positive",
        "int w(void) {\n\
            struct x_rec *r;\n\
            int v;\n\
            r = x_record();\n\
            x_record_free(r);\n\
            r = x_record();\n\
            r->count = 2;\n\
            v = r->count;\n\
            x_record_free(r);\n\
            return v;\n\
         }",
    );
}

#[test]
fn ambiguous_and_unguarded_bases_refuse_without_accusing() {
    assert_refused_without_accusation(
        "unguarded nullable base refuses without accusing",
        "void w(void) {\n\
            char *p;\n\
            p = x_alloc(4);\n\
            p[0] = 0;\n\
            x_free(p);\n\
         }",
        "unknown_alias:p",
    );
    assert_refused_without_accusation(
        "ambiguous two-site base (`targets.len() == 2`) refuses without accusing",
        "int w(int c) {\n\
            char *p;\n\
            int v;\n\
            if (c) {\n\
                p = x_fresh(4);\n\
                x_free(p);\n\
            } else {\n\
                p = x_fresh(4);\n\
                x_free(p);\n\
            }\n\
            v = *p;\n\
            return v;\n\
         }",
        "unknown_alias:p",
    );
}

/// Every case above, replayed and pinned by
/// `locks/indirect_scalar_accusing_arm.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "indirect_scalar_accusing_arm",
        "w",
        "indirect_scalar_accusing_arm",
        &verdict_lock::canonical_contracts_sha256(&[(
            "indirect_scalar_accusing_arm.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "direct_read_after_free_accuses_use_after_release",
                direct_read_after_free_accuses_use_after_release as fn(),
            ),
            (
                "direct_store_after_free_accuses_use_after_release",
                direct_store_after_free_accuses_use_after_release as fn(),
            ),
            (
                "member_read_after_free_accuses_use_after_release",
                member_read_after_free_accuses_use_after_release as fn(),
            ),
            (
                "member_store_after_free_accuses_use_after_release",
                member_store_after_free_accuses_use_after_release as fn(),
            ),
            (
                "member_chain_read_and_store_after_root_free_accuses_use_after_release",
                member_chain_read_and_store_after_root_free_accuses_use_after_release as fn(),
            ),
            (
                "derived_pointer_read_and_store_after_base_free_accuses_use_after_release",
                derived_pointer_read_and_store_after_base_free_accuses_use_after_release as fn(),
            ),
            (
                "branch_joined_partial_release_accuses_use_after_release",
                branch_joined_partial_release_accuses_use_after_release as fn(),
            ),
            (
                "loop_carried_release_accuses_use_after_release",
                loop_carried_release_accuses_use_after_release as fn(),
            ),
            (
                "pointer_step_after_free_accuses_use_after_release",
                pointer_step_after_free_accuses_use_after_release as fn(),
            ),
            (
                "live_access_before_free_is_safe_without_accusation",
                live_access_before_free_is_safe_without_accusation as fn(),
            ),
            (
                "reallocated_pointer_after_free_is_safe_without_accusation",
                reallocated_pointer_after_free_is_safe_without_accusation as fn(),
            ),
            (
                "ambiguous_and_unguarded_bases_refuse_without_accusing",
                ambiguous_and_unguarded_bases_refuse_without_accusing as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/indirect_scalar_accusing_arm.verdicts.lock"
    ));
}
