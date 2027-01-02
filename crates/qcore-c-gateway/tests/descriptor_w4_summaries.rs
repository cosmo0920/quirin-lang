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

//! Card `W43-DESCRIPTOR-W4-SUMMARIES`:
//! W4 summary inference remains heap-only and never publishes a pointer-only
//! summary or drops the descriptor kind for an uncontracted local `static`
//! wrapper that returns a descriptor from `k_open`, closes a descriptor via
//! `k_close`, or writes a descriptor into an `int *out_fd` slot. In addition,
//! a tracked descriptor handed to a local `static` helper covered only by an
//! inferred W4 `Borrowed` summary (not in `declared_callees`) is refused
//! fail-closed. Every caller relying on such uncontracted wrappers stays
//! non-Safe (`Unknown` or `Unsafe`, never `Safe`), while direct callers using
//! explicitly contracted `k_open`/`k_close` (and `k_read`) with a `>= 0` /
//! `< 0` sentinel guard certify `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` / `__PTRDIFF_TYPE__`, no plain
//! `long` at contract positions, no `typedef enum`). Contracts are synthetic
//! trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `__PTRDIFF_TYPE__`
// for `ssize_t`, no plain `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;
int k_open(const char *path);
int k_close(int fd);
ssize_t k_read(int fd, void *buffer, size_t size);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn k_open(path: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_owned(sentinel);
    ensures normal resource_return_kind(descriptor);
};

extern fn k_close(fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(fd, valid);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_return_none();
};

extern fn k_read(fd: i32, buffer: ptr<mut, u8>, size: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buffer);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "descriptor_w4_summaries.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic descriptor contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct CustodyRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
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
// 1. Negative fail-closed controls: uncontracted local `static` descriptor
//    result wrappers (`propose_result` declines non-heap returned sites)
// ---------------------------------------------------------------------------

#[test]
fn static_wrapper_returning_guarded_descriptor_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
static int local_open_guarded(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    return fd;
}

int subject(const char *path) {
    int fd = local_open_guarded(path);
    if (fd < 0) {
        return -1;
    }
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "caller of uncontracted local `static` descriptor-returning wrapper must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn static_wrapper_returning_raw_descriptor_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
static int local_open_raw(const char *path) {
    return k_open(path);
}

int subject(const char *path) {
    int fd = local_open_raw(path);
    if (fd >= 0) {
        k_close(fd);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "caller of uncontracted local `static` raw descriptor wrapper must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: uncontracted local `static` descriptor
//    release wrapper (heap-probed formal mismatches `descriptor` release kind)
// ---------------------------------------------------------------------------

#[test]
fn static_wrapper_closing_descriptor_caller_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
static int local_close(int fd) {
    return k_close(fd);
}

int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    local_close(fd);
    return 0;
}",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "caller releasing a descriptor through an uncontracted local `static` wrapper must stay non-Safe: {:?}",
        run.diagnostics
    );
    assert!(
        !run.diagnostics.is_empty(),
        "expected fail-closed diagnostics for uncontracted local `static` close wrapper"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: uncontracted local `static` descriptor
//    out-slot wrapper (`out_mode` declines non-heap out-slot deliveries)
// ---------------------------------------------------------------------------

#[test]
fn static_wrapper_writing_descriptor_to_out_slot_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
static int local_open_out(const char *path, int *out_fd) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    *out_fd = fd;
    return 0;
}

int subject(const char *path) {
    int fd = -1;
    if (local_open_out(path, &fd) != 0) {
        return -1;
    }
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "caller of uncontracted local `static` descriptor out-slot wrapper must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed control: companion rule refusing tracked descriptor
//    passed to a local `static` helper covered only by a W4 `Borrowed` summary
// ---------------------------------------------------------------------------

#[test]
fn tracked_descriptor_passed_to_w4_only_local_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
static int local_check_fd(int fd) {
    return fd >= 0 ? 1 : 0;
}

int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    int ok = local_check_fd(fd);
    k_close(fd);
    return ok;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "tracked descriptor passed to a local `static` helper covered only by a W4 summary must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 5. Negative lifecycle controls: leak and unguarded release stay Unsafe
// ---------------------------------------------------------------------------

#[test]
fn direct_leaked_descriptor_fails_as_unsafe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "leaked descriptor must fail as Unsafe: {:?}",
        run.diagnostics
    );
}

#[test]
fn direct_unguarded_descriptor_close_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    k_close(fd);
    return 0;
}",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "closing a descriptor without a >= 0 / < 0 guard must stay non-Safe: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 6. Positive controls: direct callers with explicitly contracted descriptor
//    APIs and `>= 0` / `< 0` sentinel guards certify Safe
// ---------------------------------------------------------------------------

#[test]
fn direct_contracted_open_close_with_lt_zero_guard_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "direct contracted `k_open`/`k_close` with `< 0` guard must certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn direct_contracted_open_read_close_with_ge_zero_guard_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path, void *buf, size_t len) {
    int fd = k_open(path);
    if (fd >= 0) {
        k_read(fd, buf, len);
        k_close(fd);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "direct contracted `k_open`/`k_read`/`k_close` with `>= 0` guard must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics on Safe direct contracted open/read/close: {:?}",
        run.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/descriptor_w4_summaries.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "descriptor_w4_summaries",
        "subject",
        "descriptor_w4_summaries",
        &verdict_lock::canonical_contracts_sha256(&[(
            "descriptor_w4_summaries.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "static_wrapper_returning_guarded_descriptor_caller_stays_unknown",
                static_wrapper_returning_guarded_descriptor_caller_stays_unknown as fn(),
            ),
            (
                "static_wrapper_returning_raw_descriptor_caller_stays_unknown",
                static_wrapper_returning_raw_descriptor_caller_stays_unknown as fn(),
            ),
            (
                "static_wrapper_closing_descriptor_caller_stays_non_safe",
                static_wrapper_closing_descriptor_caller_stays_non_safe as fn(),
            ),
            (
                "static_wrapper_writing_descriptor_to_out_slot_caller_stays_unknown",
                static_wrapper_writing_descriptor_to_out_slot_caller_stays_unknown as fn(),
            ),
            (
                "tracked_descriptor_passed_to_w4_only_local_helper_stays_unknown",
                tracked_descriptor_passed_to_w4_only_local_helper_stays_unknown as fn(),
            ),
            (
                "direct_leaked_descriptor_fails_as_unsafe",
                direct_leaked_descriptor_fails_as_unsafe as fn(),
            ),
            (
                "direct_unguarded_descriptor_close_stays_non_safe",
                direct_unguarded_descriptor_close_stays_non_safe as fn(),
            ),
            (
                "direct_contracted_open_close_with_lt_zero_guard_certifies_safe",
                direct_contracted_open_close_with_lt_zero_guard_certifies_safe as fn(),
            ),
            (
                "direct_contracted_open_read_close_with_ge_zero_guard_certifies_safe",
                direct_contracted_open_read_close_with_ge_zero_guard_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/descriptor_w4_summaries.verdicts.lock"));
}
