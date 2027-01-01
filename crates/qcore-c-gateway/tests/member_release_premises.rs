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

//! Card **W45-MEMBER-RELEASE-PREMISES**: widened rule 5k last-use premises
//! for member-clear helpers without base release (`free(b->f); b->f = NULL;`
//! and `if (b->f) { free(b->f); b->f = NULL; }`) and idempotent NULL-guarded
//! member clear inside a loop (`for (...) { if (b->f) { free(b->f); b->f = NULL; } }`),
//! with strict fail-closed negative controls.
//!
//! All fixtures are LLP64-safe: libc callees are declared directly without
//! hosted headers and no plain `long` appears at any contract position.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_nonnull_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_use(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ptr);\n\
    ensures normal resource_return_none();\n\
};\n";

const PRELUDE: &str = "\
void *q_alloc(void);\n\
void q_free(void *ptr);\n\
void q_nonnull_free(void *ptr);\n\
void q_use(void *ptr);\n\
struct Buf { int *data; double *aux; int len; };\n";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "member_release_premises.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W45-MEMBER-RELEASE-PREMISES test: {reason}");
            false
        }
    }
}

fn analyse(entry: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{PRELUDE}{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(cert) => Some(&cert.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let status = summary.map_or(AnalysisStatus::Unknown, |s| s.status);
    let diags: Vec<String> = summary
        .and_then(|s| s.functions.get(entry))
        .map(|f| {
            f.diagnostics
                .iter()
                .map(|d| format!("L{}: {:?}", d.line, d.kind))
                .collect()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(&source, &format!("{status:?}"), diags.clone());
    (status, diags)
}

#[test]
fn positive_member_clear_without_base_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "clear_buf",
        "\
void clear_buf(struct Buf *b) {\n\
    q_free(b->data);\n\
    b->data = 0;\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_guarded_member_clear_without_base_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "clear_buf_guarded",
        "\
void clear_buf_guarded(struct Buf *b) {\n\
    if (b->data) {\n\
        q_free(b->data);\n\
        b->data = 0;\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_guarded_nonnull_member_clear_without_base_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "clear_buf_nonnull_guarded",
        "\
void clear_buf_nonnull_guarded(struct Buf *b) {\n\
    if (b->data != ((void *)0)) {\n\
        q_nonnull_free(b->data);\n\
        b->data = ((void *)0);\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_multiple_cleared_members_without_base_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "clear_both",
        "\
void clear_both(struct Buf *b) {\n\
    if (b->data) {\n\
        q_free(b->data);\n\
        b->data = 0;\n\
    }\n\
    if (b->aux) {\n\
        q_nonnull_free(b->aux);\n\
        b->aux = 0;\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_loop_null_guarded_clear_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "loop_clear",
        "\
void loop_clear(struct Buf *b, int n) {\n\
    int i;\n\
    for (i = 0; i < n; i++) {\n\
        if (b->data) {\n\
            q_free(b->data);\n\
            b->data = 0;\n\
        }\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_loop_null_guarded_nonnull_clear_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "loop_clear_nonnull",
        "\
void loop_clear_nonnull(struct Buf *b, int n) {\n\
    int i;\n\
    for (i = 0; i < n; i++) {\n\
        if (b->data != ((void *)0)) {\n\
            q_nonnull_free(b->data);\n\
            b->data = ((void *)0);\n\
        }\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_while_loop_null_guarded_clear_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "while_clear",
        "\
void while_clear(struct Buf *b, int n) {\n\
    while (n > 0) {\n\
        if (b->data) {\n\
            q_free(b->data);\n\
            b->data = 0;\n\
        }\n\
        n--;\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn negative_dangling_nonnull_member_without_nullify_or_base_release_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_dangling_nonnull",
        "\
void bad_dangling_nonnull(struct Buf *b) {\n\
    if (b->data) {\n\
        q_nonnull_free(b->data);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for dangling member without = NULL or free(b), got Safe ({diags:?})"
    );
}

#[test]
fn negative_dangling_member_helper_caller_is_refused() {
    if !clang_available() {
        return;
    }
    // `bad_clear` leaves `b->data` dangling (no `= 0` and no `q_free(b)`), so
    // calling it on an owned `struct Buf *` must remain refused.
    let (status, diags) = analyse(
        "caller",
        "\
static void bad_clear(struct Buf *b) {\n\
    q_free(b->data);\n\
}\n\
void caller(void) {\n\
    struct Buf *b = q_alloc();\n\
    bad_clear(b);\n\
    q_free(b);\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for caller of dangling member helper, got Safe ({diags:?})"
    );
}

#[test]
fn negative_loop_release_without_nullify_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_loop_no_nullify",
        "\
void bad_loop_no_nullify(struct Buf *b, int n) {\n\
    int i;\n\
    for (i = 0; i < n; i++) {\n\
        if (b->data) {\n\
            q_free(b->data);\n\
        }\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for loop release without = NULL, got Safe ({diags:?})"
    );
}

#[test]
fn negative_loop_release_with_nullify_outside_loop_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_loop_nullify_after",
        "\
void bad_loop_nullify_after(struct Buf *b, int n) {\n\
    int i;\n\
    for (i = 0; i < n; i++) {\n\
        if (b->data) {\n\
            q_free(b->data);\n\
        }\n\
    }\n\
    b->data = 0;\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for nullify outside loop, got Safe ({diags:?})"
    );
}

#[test]
fn negative_loop_release_without_in_loop_guard_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_loop_unguarded",
        "\
void bad_loop_unguarded(struct Buf *b, int n) {\n\
    int i;\n\
    for (i = 0; i < n; i++) {\n\
        q_free(b->data);\n\
        b->data = 0;\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for unguarded loop release, got Safe ({diags:?})"
    );
}

#[test]
fn negative_use_after_release_before_nullify_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_uaf_before_nullify",
        "\
void bad_uaf_before_nullify(struct Buf *b) {\n\
    q_free(b->data);\n\
    q_use(b->data);\n\
    b->data = 0;\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for use-after-release before = NULL, got Safe ({diags:?})"
    );
}

#[test]
fn negative_intervening_call_before_nullify_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_call_before_nullify",
        "\
void bad_call_before_nullify(struct Buf *b) {\n\
    if (b->data) {\n\
        q_nonnull_free(b->data);\n\
        q_use(b);\n\
        b->data = 0;\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for intervening call before = NULL, got Safe ({diags:?})"
    );
}

#[test]
fn negative_double_release_with_nullify_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_double_release",
        "\
void bad_double_release(struct Buf *b) {\n\
    q_free(b->data);\n\
    q_free(b->data);\n\
    b->data = 0;\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal for double release, got Safe ({diags:?})"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_release_premises.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_release_premises",
        "per-case",
        "member_release_premises",
        &verdict_lock::canonical_contracts_sha256(&[("member_release_premises.qv", CONTRACTS)]),
        &[
            (
                "positive_member_clear_without_base_release_is_safe",
                positive_member_clear_without_base_release_is_safe as fn(),
            ),
            (
                "positive_guarded_member_clear_without_base_release_is_safe",
                positive_guarded_member_clear_without_base_release_is_safe as fn(),
            ),
            (
                "positive_guarded_nonnull_member_clear_without_base_release_is_safe",
                positive_guarded_nonnull_member_clear_without_base_release_is_safe as fn(),
            ),
            (
                "positive_multiple_cleared_members_without_base_release_is_safe",
                positive_multiple_cleared_members_without_base_release_is_safe as fn(),
            ),
            (
                "positive_loop_null_guarded_clear_is_safe",
                positive_loop_null_guarded_clear_is_safe as fn(),
            ),
            (
                "positive_loop_null_guarded_nonnull_clear_is_safe",
                positive_loop_null_guarded_nonnull_clear_is_safe as fn(),
            ),
            (
                "positive_while_loop_null_guarded_clear_is_safe",
                positive_while_loop_null_guarded_clear_is_safe as fn(),
            ),
            (
                "negative_dangling_nonnull_member_without_nullify_or_base_release_is_refused",
                negative_dangling_nonnull_member_without_nullify_or_base_release_is_refused
                    as fn(),
            ),
            (
                "negative_dangling_member_helper_caller_is_refused",
                negative_dangling_member_helper_caller_is_refused as fn(),
            ),
            (
                "negative_loop_release_without_nullify_is_refused",
                negative_loop_release_without_nullify_is_refused as fn(),
            ),
            (
                "negative_loop_release_with_nullify_outside_loop_is_refused",
                negative_loop_release_with_nullify_outside_loop_is_refused as fn(),
            ),
            (
                "negative_loop_release_without_in_loop_guard_is_refused",
                negative_loop_release_without_in_loop_guard_is_refused as fn(),
            ),
            (
                "negative_use_after_release_before_nullify_is_refused",
                negative_use_after_release_before_nullify_is_refused as fn(),
            ),
            (
                "negative_intervening_call_before_nullify_is_refused",
                negative_intervening_call_before_nullify_is_refused as fn(),
            ),
            (
                "negative_double_release_with_nullify_is_refused",
                negative_double_release_with_nullify_is_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/member_release_premises.verdicts.lock"));
}
