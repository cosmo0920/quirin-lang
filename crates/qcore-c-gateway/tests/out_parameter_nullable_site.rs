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

//! Card `OUT-PARAMETER-NULLABLE-SITE`:
//! an out-parameter slot holding a possibly-null fresh site yields no summary
//! (fail-closed refusal).
//!
//! Negative fail-closed controls verify:
//! 1. A local `static` helper storing an unchecked nullable allocation
//!    (`q_alloc_nullable()`) via a local into `*out` publishes no out-slot
//!    summary (`Unknown`), and its caller stays non-`Safe` (`Unknown`).
//! 2. A local `static` helper storing `q_alloc_nullable()` directly into `*out`
//!    publishes no out-slot summary (`Unknown`), and its caller stays non-`Safe`.
//! 3. The `rd_kafka_consumer_group_metadata_write` shape (returning `0` after
//!    storing an unchecked nullable allocation into `*out`) publishes no
//!    `Out(nonnull)` or `Out(nullable)` summary, and a caller that null-tests
//!    the slot still stays non-`Safe`.
//! 4. A helper with one non-null exit (`q_alloc()`) and one unchecked nullable
//!    exit (`q_alloc_nullable()`) publishes no summary, and its caller stays
//!    non-`Safe`.
//! 5. A relational return-code helper whose success class stores an unchecked
//!    nullable allocation into `*out` publishes no summary, and its caller
//!    stays non-`Safe`.
//!
//! Positive controls verify:
//! 6. A local `static` helper null-checking `q_alloc_nullable()` before storing
//!    into `*out` and returning status (unwritten on `-1`, fresh on `0`)
//!    certifies `Safe` alongside a status-checking caller.
//! 7. A local `static` helper null-checking `q_alloc_nullable()`, storing `0`
//!    into `*out` on the failure path and the non-null site on the success
//!    path, certifies `Safe` (`Out(nullable)`) alongside its caller.
//! 8. A local `static` helper storing a non-null allocation `q_alloc()` into
//!    `*out` (via a local or directly) certifies `Safe` alongside a releasing
//!    caller, and a caller that drops the delivered site is reported `Unsafe`
//!    with a `Leak` diagnostic.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
char *q_alloc(__SIZE_TYPE__ n);\n\
char *q_alloc_nullable(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
";

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn q_alloc_nullable(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_parameter_nullable_site.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic out-parameter nullable-site .qv contracts must load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-parameter nullable-site test: {reason}");
            false
        }
    }
}

fn program_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected program summary projection, got: {other:?}"),
    }
}

fn analyze_fixture(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result must carry a certificate that rechecks");
    }
    result
}

fn function_summary<'a>(
    summary: &'a LegacyProgramSummary,
    name: &str,
) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("expected function `{name}` in program summary"))
}

fn has_unsupported_containing(function: &LegacyFunctionSummary, needle: &str) -> bool {
    function.diagnostics.iter().any(|diagnostic| {
        matches!(
            &diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { description } if description.contains(needle)
        )
    })
}

fn has_leak(function: &LegacyFunctionSummary) -> bool {
    function
        .diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic.kind, LegacyDiagnosticKind::Leak { .. }))
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn unchecked_nullable_local_store_publishes_no_summary_and_caller_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static void fill_unchecked(char **out) {
    char *p = q_alloc_nullable(16);
    *out = p;
}
int w(void) {
    char *b;
    fill_unchecked(&b);
    q_free(b);
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "unchecked nullable out-slot store must never certify Safe: {result:?}"
    );
    let summary = program_summary(&result);
    let helper = function_summary(summary, "fill_unchecked");
    assert_eq!(
        helper.status,
        AnalysisStatus::Unknown,
        "helper storing unchecked nullable allocation must stay Unknown: {helper:?}"
    );
    assert!(
        has_unsupported_containing(helper, "without an out-parameter contract"),
        "expected unsanctioned out-slot refusal on helper: {helper:?}"
    );
    let caller = function_summary(summary, "w");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of unchecked nullable out-slot helper must stay non-Safe: {caller:?}"
    );
}

#[test]
fn unchecked_nullable_direct_store_publishes_no_summary_and_caller_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static void fill_direct(char **out) {
    *out = q_alloc_nullable(16);
}
int w(void) {
    char *b;
    fill_direct(&b);
    q_free(b);
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "direct unchecked nullable out-slot store must never certify Safe: {result:?}"
    );
    let summary = program_summary(&result);
    let helper = function_summary(summary, "fill_direct");
    assert_eq!(
        helper.status,
        AnalysisStatus::Unknown,
        "helper directly storing unchecked nullable result must stay Unknown: {helper:?}"
    );
    assert!(
        has_unsupported_containing(helper, "without an out-parameter contract"),
        "expected unsanctioned out-slot refusal on helper: {helper:?}"
    );
    let caller = function_summary(summary, "w");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of direct unchecked nullable helper must stay non-Safe: {caller:?}"
    );
}

#[test]
fn single_exit_unchecked_nullable_store_refused_even_when_caller_null_checks() {
    if !clang_available() {
        return;
    }
    // Mirrors the `rd_kafka_consumer_group_metadata_write` shape recorded by
    // OUT-PARAMETER-BODY-SUMMARY: one exit storing an unchecked nullable
    // allocation into `*out` and returning 0.
    let body = "\
static int write_unchecked(char **out) {
    char *p = q_alloc_nullable(32);
    *out = p;
    return 0;
}
int w(void) {
    char *b = 0;
    if (write_unchecked(&b) != 0) {
        return -1;
    }
    if (b) {
        q_free(b);
    }
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "single-exit unchecked nullable out-slot store must stay non-Safe: {result:?}"
    );
    let summary = program_summary(&result);
    let helper = function_summary(summary, "write_unchecked");
    assert_eq!(
        helper.status,
        AnalysisStatus::Unknown,
        "helper must publish no summary when exit holds possibly-null site: {helper:?}"
    );
    let caller = function_summary(summary, "w");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller must stay Unknown even with defensive null test: {caller:?}"
    );
}

#[test]
fn mixed_nonnull_and_unchecked_nullable_exits_stay_refused() {
    if !clang_available() {
        return;
    }
    let body = "\
static int fill_mixed(char **out, int flag) {
    if (flag) {
        char *a = q_alloc(16);
        *out = a;
        return 0;
    }
    char *b = q_alloc_nullable(16);
    *out = b;
    return 0;
}
int w(int flag) {
    char *p;
    if (fill_mixed(&p, flag) != 0) {
        return -1;
    }
    q_free(p);
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "mixed non-null and unchecked nullable exits must stay non-Safe: {result:?}"
    );
    let summary = program_summary(&result);
    let helper = function_summary(summary, "fill_mixed");
    assert_eq!(helper.status, AnalysisStatus::Unknown, "{helper:?}");
    let caller = function_summary(summary, "w");
    assert_eq!(caller.status, AnalysisStatus::Unknown, "{caller:?}");
}

#[test]
fn relational_success_class_with_unchecked_nullable_site_stays_refused() {
    if !clang_available() {
        return;
    }
    let body = "\
static int fill_rel_unchecked(char **out, int fail) {
    if (fail) {
        return -1;
    }
    char *p = q_alloc_nullable(16);
    *out = p;
    return 0;
}
int w(int fail) {
    char *b;
    if (fill_rel_unchecked(&b, fail) != 0) {
        return -1;
    }
    q_free(b);
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "relational success class storing unchecked nullable site must stay non-Safe: {result:?}"
    );
    let summary = program_summary(&result);
    let helper = function_summary(summary, "fill_rel_unchecked");
    assert_eq!(helper.status, AnalysisStatus::Unknown, "{helper:?}");
    let caller = function_summary(summary, "w");
    assert_eq!(caller.status, AnalysisStatus::Unknown, "{caller:?}");
}

// -- Positive controls --------------------------------------------------------

#[test]
fn null_checked_nullable_allocation_with_status_return_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static int fill_checked(char **out) {
    char *p = q_alloc_nullable(16);
    if (!p) {
        return -1;
    }
    *out = p;
    return 0;
}
int w(void) {
    char *b;
    if (fill_checked(&b) != 0) {
        return -1;
    }
    q_free(b);
    return 0;
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "null-checked nullable allocation with status return must certify Safe: {result:?}"
    );
    let summary = program_summary(&result);
    assert_eq!(
        function_summary(summary, "fill_checked").status,
        AnalysisStatus::Safe
    );
    assert_eq!(function_summary(summary, "w").status, AnalysisStatus::Safe);
}

#[test]
fn null_checked_nullable_allocation_with_null_const_on_failure_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static int fill_checked_null(char **out) {
    char *p = q_alloc_nullable(16);
    if (!p) {
        *out = 0;
        return -1;
    }
    *out = p;
    return 0;
}
void w(void) {
    char *b;
    fill_checked_null(&b);
    q_free(b);
}
";
    let result = analyze_fixture(body, "w");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "null-checked allocation with determinate null-const failure exit must certify Safe: {result:?}"
    );
    let summary = program_summary(&result);
    assert_eq!(
        function_summary(summary, "fill_checked_null").status,
        AnalysisStatus::Safe
    );
    assert_eq!(function_summary(summary, "w").status, AnalysisStatus::Safe);
}

#[test]
fn nonnull_allocation_out_slot_certifies_safe_and_detects_caller_leak() {
    if !clang_available() {
        return;
    }
    let safe_local = "\
static void fill_nonnull(char **out) {
    char *p = q_alloc(16);
    *out = p;
}
void w(void) {
    char *b;
    fill_nonnull(&b);
    q_free(b);
}
";
    let result_local = analyze_fixture(safe_local, "w");
    assert!(
        matches!(result_local, UnrestrictedLegacyResult::Safe(_)),
        "non-null local allocation stored into *out must certify Safe: {result_local:?}"
    );

    let safe_direct = "\
static void fill_nonnull_direct(char **out) {
    *out = q_alloc(16);
}
void w(void) {
    char *b;
    fill_nonnull_direct(&b);
    q_free(b);
}
";
    let result_direct = analyze_fixture(safe_direct, "w");
    assert!(
        matches!(result_direct, UnrestrictedLegacyResult::Safe(_)),
        "non-null direct allocation stored into *out must certify Safe: {result_direct:?}"
    );

    let leaking_caller = "\
static void fill_nonnull(char **out) {
    char *p = q_alloc(16);
    *out = p;
}
void w(void) {
    char *b;
    fill_nonnull(&b);
}
";
    let result_leak = analyze_fixture(leaking_caller, "w");
    let summary = program_summary(&result_leak);
    assert_eq!(
        function_summary(summary, "fill_nonnull").status,
        AnalysisStatus::Safe
    );
    let caller = function_summary(summary, "w");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unsafe,
        "caller dropping non-null out-slot delivery must be Unsafe: {caller:?}"
    );
    assert!(
        has_leak(caller),
        "expected Leak diagnostic on caller dropping delivered site: {caller:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/out_parameter_nullable_site.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_parameter_nullable_site",
        "per-case",
        "out_parameter_nullable_site",
        &verdict_lock::canonical_contracts_sha256(&[("out_parameter_nullable_site.qv", CONTRACTS)]),
        &[
            (
                "unchecked_nullable_local_store_publishes_no_summary_and_caller_stays_non_safe",
                unchecked_nullable_local_store_publishes_no_summary_and_caller_stays_non_safe
                    as fn(),
            ),
            (
                "unchecked_nullable_direct_store_publishes_no_summary_and_caller_stays_non_safe",
                unchecked_nullable_direct_store_publishes_no_summary_and_caller_stays_non_safe
                    as fn(),
            ),
            (
                "single_exit_unchecked_nullable_store_refused_even_when_caller_null_checks",
                single_exit_unchecked_nullable_store_refused_even_when_caller_null_checks as fn(),
            ),
            (
                "mixed_nonnull_and_unchecked_nullable_exits_stay_refused",
                mixed_nonnull_and_unchecked_nullable_exits_stay_refused as fn(),
            ),
            (
                "relational_success_class_with_unchecked_nullable_site_stays_refused",
                relational_success_class_with_unchecked_nullable_site_stays_refused as fn(),
            ),
            (
                "null_checked_nullable_allocation_with_status_return_certifies_safe",
                null_checked_nullable_allocation_with_status_return_certifies_safe as fn(),
            ),
            (
                "null_checked_nullable_allocation_with_null_const_on_failure_certifies_safe",
                null_checked_nullable_allocation_with_null_const_on_failure_certifies_safe
                    as fn(),
            ),
            (
                "nonnull_allocation_out_slot_certifies_safe_and_detects_caller_leak",
                nonnull_allocation_out_slot_certifies_safe_and_detects_caller_leak as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_parameter_nullable_site.verdicts.lock"
    ));
}
