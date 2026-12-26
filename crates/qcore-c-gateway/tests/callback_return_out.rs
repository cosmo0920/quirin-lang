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

//! Card U14 / X2 (§C04.19.5 / §C04.30): end-to-end integration tests for
//! `CallbackReturnOut` (`resource_callback_member_invoked` paired with
//! `resource_on_return(op, k, resource_out(out_buf, nullable|nonnull))`),
//! mirroring `QCore.CallbackReturnOut`.
//!
//! Covers:
//! 1. `Safe` success-branch cleanup (`if (rc == 0) { free(out_buf); }`);
//! 2. `Unsafe` leak on success branch (`if (rc == 0) { return 0; }`);
//! 3. `Safe` failure-branch early return (`if (rc != 0) { return -1; } free(out_buf); return 0;`);
//! 4. `Unknown` unguarded return (return code untested, discarded, overwritten,
//!    or tested with an incomparable relation such as `rc <= 0` for `eq 0`);
//! 5. Non-zero / inequality return relations (`ge 0`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn cio_chunk_get_content_copy(
    ch: ptr<mut, u8>,
    out_buf: ptr<mut, ptr<mut, u8>>,
    out_size: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};

extern fn cio_chunk_get_content_copy_ge(
    ch: ptr<mut, u8>,
    out_buf: ptr<mut, ptr<mut, u8>>,
    out_size: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(ge, 0, resource_out(out_buf, nonnull));
};

extern fn free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// Windows LLP64 hygiene: spell `size_t` via Clang's predefined `__SIZE_TYPE__`
// and declare `free` directly instead of including hosted `<stdlib.h>`.
const HEADER: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
struct cio_chunk { int id; };
int cio_chunk_get_content_copy(struct cio_chunk *ch, void **out_buf, size_t *out_size);
int cio_chunk_get_content_copy_ge(struct cio_chunk *ch, void **out_buf, size_t *out_size);
void free(void *p);
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([("chunkio/cio_chunk.qv".to_owned(), CONTRACTS_QV.to_owned())]);
    load_resource_contract_sources(&sources)
        .expect("CallbackReturnOut test contracts must load cleanly")
}

fn analyze(name: &str, body: &str) -> LegacyFunctionSummary {
    let contracts = load_contracts();
    let source = format!("{HEADER}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, name, &contracts)
        .expect("C11 translation unit should parse and analyze");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for `{name}`")
        }
    };
    let summary = program
        .functions
        .get(name)
        .cloned()
        .unwrap_or_else(|| panic!("missing function summary for `{name}`"));
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    summary
}

#[test]
fn safe_success_branch_cleanup() {
    let summary = analyze(
        "success_branch_cleanup",
        r#"
int success_branch_cleanup(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy(ch, &out_buf, &out_size);
    if (rc == 0) {
        free(out_buf);
    }
    return rc;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "expected Safe on success-branch cleanup, got diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unsafe_leak_on_success_branch() {
    let summary = analyze(
        "leak_on_success_branch",
        r#"
int leak_on_success_branch(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy(ch, &out_buf, &out_size);
    if (rc == 0) {
        return 0;
    }
    return -1;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe leak on success branch, got diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn safe_failure_branch_early_return() {
    let summary = analyze(
        "failure_branch_early_return",
        r#"
int failure_branch_early_return(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy(ch, &out_buf, &out_size);
    if (rc != 0) {
        return -1;
    }
    free(out_buf);
    return 0;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "expected Safe on failure-branch early return + success cleanup, got diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unknown_unguarded_return_branch() {
    let summary = analyze(
        "unguarded_return",
        r#"
int unguarded_return(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy(ch, &out_buf, &out_size);
    return rc;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected Unknown on unguarded return, got diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("callback-return-out-result-untested")
        )),
        "expected callback-return-out-result-untested diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unknown_discarded_and_incomparable_return_branches() {
    let discarded = analyze(
        "discarded_return",
        r#"
void discarded_return(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    cio_chunk_get_content_copy(ch, &out_buf, &out_size);
}
"#,
    );
    assert_eq!(
        discarded.status,
        AnalysisStatus::Unknown,
        "expected Unknown on discarded return, got diagnostics: {:?}",
        discarded.diagnostics
    );

    let incomparable = analyze(
        "incomparable_return",
        r#"
int incomparable_return(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy(ch, &out_buf, &out_size);
    if (rc <= 0) {
        return -1;
    }
    return 0;
}
"#,
    );
    assert_eq!(
        incomparable.status,
        AnalysisStatus::Unknown,
        "expected Unknown on incomparable rc <= 0 branch for eq 0, got diagnostics: {:?}",
        incomparable.diagnostics
    );
}

#[test]
fn ge_zero_return_relation_safe_and_leak() {
    let safe = analyze(
        "ge_zero_safe",
        r#"
int ge_zero_safe(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy_ge(ch, &out_buf, &out_size);
    if (rc < 0) {
        return -1;
    }
    free(out_buf);
    return rc;
}
"#,
    );
    assert_eq!(
        safe.status,
        AnalysisStatus::Safe,
        "expected Safe on ge 0 cleanup, got diagnostics: {:?}",
        safe.diagnostics
    );

    let leak = analyze(
        "ge_zero_leak",
        r#"
int ge_zero_leak(struct cio_chunk *ch) {
    void *out_buf = NULL;
    size_t out_size = 0;
    int rc = cio_chunk_get_content_copy_ge(ch, &out_buf, &out_size);
    if (rc >= 0) {
        return rc;
    }
    return -1;
}
"#,
    );
    assert_eq!(
        leak.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe leak on ge 0 success branch, got diagnostics: {:?}",
        leak.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/callback_return_out.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("callback_return_out.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "callback_return_out",
        "test",
        "callback_return_out",
        &contracts_sha,
        &[
            (
                "safe_success_branch_cleanup",
                safe_success_branch_cleanup as fn(),
            ),
            (
                "unsafe_leak_on_success_branch",
                unsafe_leak_on_success_branch as fn(),
            ),
            (
                "safe_failure_branch_early_return",
                safe_failure_branch_early_return as fn(),
            ),
            (
                "unknown_unguarded_return_branch",
                unknown_unguarded_return_branch as fn(),
            ),
            (
                "unknown_discarded_and_incomparable_return_branches",
                unknown_discarded_and_incomparable_return_branches as fn(),
            ),
            (
                "ge_zero_return_relation_safe_and_leak",
                ge_zero_return_relation_safe_and_leak as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!("locks/callback_return_out.verdicts.lock"));
}
