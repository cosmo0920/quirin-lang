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

//! Card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL:
//! An inferred same-unit `Owned { nullable: true }` summary records
//! `null_when_param_null` for each borrowed parameter `k` whose `param == NULL`
//! paths all return definitely `NULL` without acquiring or escaping any
//! resource.
//!
//! At a caller whose actual argument `k` is definitely `NULL`, the call binds
//! the destination as definitely `NULL` with no fresh owned allocation created
//! (eliminating the unreachable leak on the `result != NULL` assertion failure
//! arm in `ut_sasl_oauthbearer_oidc_assertion_parse_from_file`).
//!
//! Negative controls ensure real leaks are never suppressed:
//! * calling with a non-null or unknown/may-be-null argument and not freeing
//!   still reports `Unsafe` (`Leak`);
//! * a callee that does NOT return `NULL` when `param == NULL` does not infer
//!   `null_when_param_null`, so calling it with `NULL` without freeing reports
//!   `Leak`;
//! * a callee that allocates before checking `param == NULL` (even if it frees
//!   before returning `NULL`) does not infer `null_when_param_null`;
//! * a callee where only some paths with `param == NULL` return `NULL` does
//!   not infer `null_when_param_null`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/text.rs"]
mod text;
use text::normalize_newlines;

const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const RDKAFKA_MEMORY: &str =
    include_str!("../../../providers/qcore-provider-librdkafka/contracts/librdkafka/memory.qv");
const RDKAFKA_SECTION: &str = "// ## Card W47-CALLEE-CLOSURE-R2: `rd_file_read`";

// Windows LLP64-safe declarations: `size_t` is `__SIZE_TYPE__` (never plain
// `unsigned long`), and libc/librdkafka callees are declared directly without
// hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *malloc(size_t size); \
void free(void *ptr); \
char *rd_file_read(const char *file_path, size_t *size, size_t max_size);\n\
#define NULL ((void *)0)\n";

fn contract_texts() -> BTreeMap<String, String> {
    let rdkafka = normalize_newlines(RDKAFKA_MEMORY);
    let start = rdkafka
        .find(RDKAFKA_SECTION)
        .expect("rd_file_read section present");
    BTreeMap::from([
        ("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY)),
        (
            "librdkafka/w47_file_read.qv".to_owned(),
            format!("module contract;\n{}", &rdkafka[start..]),
        ),
    ])
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&contract_texts())
        .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL test: {reason}"
            );
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary: {other:?}"),
    }
}

fn analyze(body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let row = program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .clone();
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect::<Vec<_>>(),
    );
    row
}

fn has_leak(summary: &LegacyFunctionSummary) -> bool {
    summary
        .diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. }))
}

/// Reproduces `ut_sasl_oauthbearer_oidc_assertion_parse_from_file` calling
/// `rd_kafka_oidc_assertion_read_from_file(NULL)` and asserting `result == NULL`.
/// The assertion failure arm (`result != NULL`) is unreachable in C and must
/// not report a spurious leak.
#[test]
fn oidc_assertion_read_from_file_null_literal_is_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *rd_kafka_oidc_assertion_read_from_file(const char *file_path) {
    if (!file_path)
        return NULL;
    const size_t max_size = 1024 * 1024;
    return rd_file_read(file_path, NULL, max_size);
}

int ut_sasl_oauthbearer_oidc_assertion_parse_from_file(void) {
    char *result = rd_kafka_oidc_assertion_read_from_file(NULL);
    if (!(result == NULL)) {
        return 1;
    }
    return 0;
}";
    let summary = analyze(body, "ut_sasl_oauthbearer_oidc_assertion_parse_from_file");
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "expected Safe for NULL argument, got {:?}",
        summary.diagnostics
    );
}

/// Equivalent `if (file_path == NULL) return NULL;` guard, plus definitely-null
/// local pointer variable and guarded-null parameter actuals.
#[test]
fn explicit_eq_null_guard_and_null_pointer_variable_are_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *read_checked(const char *file_path) {
    if (file_path == NULL) {
        return NULL;
    }
    return rd_file_read(file_path, NULL, 4096);
}

int caller_local_null(void) {
    const char *p = NULL;
    char *result = read_checked(p);
    if (result != NULL) {
        return 1;
    }
    return 0;
}

int caller_guarded_null(const char *p) {
    if (!p) {
        char *result = read_checked(p);
        if (result != NULL) {
            return 1;
        }
    }
    return 0;
}";
    for entry in ["caller_local_null", "caller_guarded_null"] {
        let summary = analyze(body, entry);
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "{entry}: expected Safe, got {:?}",
            summary.diagnostics
        );
    }
}

/// Transitive wrapper forwarding a borrowed parameter to a callee with
/// `null_when_param_null` also infers `null_when_param_null`.
#[test]
fn transitive_wrapper_propagates_conditional_null() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *inner_read(const char *file_path) {
    if (!file_path)
        return NULL;
    return rd_file_read(file_path, NULL, 1024);
}

static char *outer_read(const char *file_path) {
    return inner_read(file_path);
}

int caller_transitive_null(void) {
    char *result = outer_read(NULL);
    if (result != NULL) {
        return 1;
    }
    return 0;
}";
    let summary = analyze(body, "caller_transitive_null");
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "expected Safe for transitive NULL argument, got {:?}",
        summary.diagnostics
    );
}

/// Negative control 1: calling with a non-null or unknown/may-be-null argument
/// and not freeing must STILL report `Unsafe` (`Leak`).
#[test]
fn non_null_or_unknown_argument_without_free_still_leaks() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *rd_kafka_oidc_assertion_read_from_file(const char *file_path) {
    if (!file_path)
        return NULL;
    return rd_file_read(file_path, NULL, 1024);
}

int leak_with_string_literal(void) {
    char *result = rd_kafka_oidc_assertion_read_from_file(\"token.jwt\");
    if (result == NULL) {
        return 1;
    }
    return 0;
}

int leak_with_unknown_param(const char *path) {
    char *result = rd_kafka_oidc_assertion_read_from_file(path);
    if (result == NULL) {
        return 1;
    }
    return 0;
}";
    for entry in ["leak_with_string_literal", "leak_with_unknown_param"] {
        let summary = analyze(body, entry);
        assert_eq!(
            summary.status,
            AnalysisStatus::Unsafe,
            "{entry}: expected Unsafe (Leak), got {:?}",
            summary.diagnostics
        );
        assert!(
            has_leak(&summary),
            "{entry}: expected Leak diagnostic, got {:?}",
            summary.diagnostics
        );
    }
}

/// Negative control 2: callee that does NOT return `NULL` when `param == NULL`
/// must NOT infer `null_when_param_null`, so calling with `NULL` without
/// freeing still reports `Unsafe` (`Leak`).
#[test]
fn callee_not_returning_null_on_null_param_is_not_inferred() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *always_reads(const char *file_path) {
    return rd_file_read(file_path, NULL, 1024);
}

int caller_unfreed(void) {
    char *result = always_reads(NULL);
    if (result != NULL) {
        return 1;
    }
    return 0;
}";
    let summary = analyze(body, "caller_unfreed");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (Leak) when callee does not return NULL on NULL param, got {:?}",
        summary.diagnostics
    );
    assert!(
        has_leak(&summary),
        "expected Leak diagnostic, got {:?}",
        summary.diagnostics
    );
}

/// Negative control 3: callee that allocates before checking `param == NULL`
/// (even when it frees before returning `NULL`) must NOT infer
/// `null_when_param_null`.
#[test]
fn callee_allocating_before_null_check_is_not_inferred() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *alloc_before_check(const char *file_path) {
    char *buf = malloc(16);
    if (!buf) {
        return NULL;
    }
    if (!file_path) {
        free(buf);
        return NULL;
    }
    return buf;
}

int caller_alloc_before_check(void) {
    char *result = alloc_before_check(NULL);
    if (result != NULL) {
        return 1;
    }
    return 0;
}";
    let summary = analyze(body, "caller_alloc_before_check");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (Leak) when callee allocates before checking NULL, got {:?}",
        summary.diagnostics
    );
    assert!(
        has_leak(&summary),
        "expected Leak diagnostic, got {:?}",
        summary.diagnostics
    );
}

/// Negative control 4: callee where only SOME paths with `param == NULL`
/// return `NULL` (e.g., `if (!file_path && flag) return NULL;`) must NOT infer
/// `null_when_param_null`.
#[test]
fn callee_partially_null_on_null_param_is_not_inferred() {
    if !clang_available() {
        return;
    }
    let body = "\
static char *partial_null_guard(const char *file_path, int flag) {
    if (!file_path) {
        if (flag) {
            return NULL;
        }
    }
    return rd_file_read(file_path, NULL, 1024);
}

int caller_partial_null(int flag) {
    char *result = partial_null_guard(NULL, flag);
    if (result != NULL) {
        return 1;
    }
    return 0;
}";
    let summary = analyze(body, "caller_partial_null");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (Leak) when a param==NULL path can return non-null, got {:?}",
        summary.diagnostics
    );
    assert!(
        has_leak(&summary),
        "expected Leak diagnostic, got {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/summary_arg_conditional_null.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "summary_arg_conditional_null",
        "per-case",
        "summary_arg_conditional_null",
        &{
            let sources = contract_texts();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "oidc_assertion_read_from_file_null_literal_is_safe",
                oidc_assertion_read_from_file_null_literal_is_safe as fn(),
            ),
            (
                "explicit_eq_null_guard_and_null_pointer_variable_are_safe",
                explicit_eq_null_guard_and_null_pointer_variable_are_safe as fn(),
            ),
            (
                "transitive_wrapper_propagates_conditional_null",
                transitive_wrapper_propagates_conditional_null as fn(),
            ),
            (
                "non_null_or_unknown_argument_without_free_still_leaks",
                non_null_or_unknown_argument_without_free_still_leaks as fn(),
            ),
            (
                "callee_not_returning_null_on_null_param_is_not_inferred",
                callee_not_returning_null_on_null_param_is_not_inferred as fn(),
            ),
            (
                "callee_allocating_before_null_check_is_not_inferred",
                callee_allocating_before_null_check_is_not_inferred as fn(),
            ),
            (
                "callee_partially_null_on_null_param_is_not_inferred",
                callee_partially_null_on_null_param_is_not_inferred as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/summary_arg_conditional_null.verdicts.lock"
    ));
}
