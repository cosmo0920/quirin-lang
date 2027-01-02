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

//! Card W43-DESCRIPTOR-ACCUSING-ARMS-UNEXERCISED-IN-CORPUS — accusing-arm
//! conformance suite for `report_kind_violations`.
//!
//! Exercises both accusing arms of `report_kind_violations` in
//! `crates/qcore-c-gateway/src/legacy_transfer.rs` across descriptors, streams,
//! and heap pointers with attributed leaves, plus safe and fail-closed
//! negative controls:
//! - `KindMismatchedRelease` (published as `invalid_release`): heap pointer
//!   freed by `stream_close`, stream handle freed by `heap_free`, copied-alias
//!   mismatched release, and cross-branch kind mismatches;
//! - `UseAfterClose` (published as `use_after_release`): reading/borrowing a
//!   descriptor after `fd_close`, flushing/borrowing a stream after
//!   `stream_close`, aliased descriptor use after close, and branch-joined
//!   close-then-use for both descriptors and streams;
//! - Safe controls: matching open/use/close for descriptors, streams, and heap
//!   pointers (individually and combined);
//! - Fail-closed negative controls: unchecked sentinel descriptor (`fd >= 0`
//!   omitted) and ambiguous multi-kind cross-branch release stay non-`Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, `__PTRDIFF_TYPE__`, no plain
//! `long`, no `typedef enum`). The synthetic `fd_*`/`stream_*`/`heap_*`
//! contracts promote nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, ResourceKind, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn fd_open(path: ptr<const, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(path);\n\
    ensures normal resource_return_owned(sentinel);\n\
    ensures normal resource_return_kind(descriptor);\n\
};\n\
extern fn fd_close(fd: i32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(fd, valid);\n\
    ensures normal resource_kind(fd, descriptor);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn fd_read(fd: i32, buf: ptr<mut, u8>, len: usize) -> isize\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(fd);\n\
    ensures normal resource_borrowed(buf);\n\
    ensures normal resource_borrowed(len);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn stream_open(path: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(path);\n\
    ensures normal resource_return_owned(nullable);\n\
    ensures normal resource_return_kind(stream);\n\
};\n\
extern fn stream_close(fp: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(fp, nonnull);\n\
    ensures normal resource_kind(fp, stream);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn stream_flush(fp: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(fp);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn heap_alloc(size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn heap_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, `__PTRDIFF_TYPE__` for
// `ssize_t`, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
int fd_open(const char *path);\n\
int fd_close(int fd);\n\
__PTRDIFF_TYPE__ fd_read(int fd, void *buf, __SIZE_TYPE__ len);\n\
void *stream_open(const char *path);\n\
int stream_close(void *fp);\n\
int stream_flush(void *fp);\n\
void *heap_alloc(__SIZE_TYPE__ size);\n\
void heap_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_accusing_arms.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic descriptor accusing-arms contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent descriptor accusing-arms test: {reason}");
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

fn outcome(body: &str) -> (&'static str, Vec<LegacyDiagnostic>) {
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
    let diagnostics = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .clone();
    (status, diagnostics)
}

fn assert_kind_mismatched_release(
    label: &str,
    body: &str,
    expected_acquired: ResourceKind,
    expected_released: ResourceKind,
) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = outcome(body);
    assert_eq!(
        status, "Unsafe",
        "{label}: kind-mismatched release must report Unsafe, got {status} with {diagnostics:?}\n{body}"
    );
    let matched = diagnostics.iter().find_map(|d| match d.kind {
        LegacyDiagnosticKind::KindMismatchedRelease {
            acquisition_line,
            acquired,
            released,
        } if acquired == expected_acquired && released == expected_released => {
            Some((d.line, acquisition_line))
        }
        _ => None,
    });
    let (diag_line, acq_line) = matched.unwrap_or_else(|| {
        panic!(
            "{label}: expected KindMismatchedRelease({expected_acquired:?} <- {expected_released:?}), \
             got {diagnostics:?}\n{body}"
        )
    });
    assert!(
        acq_line > 0 && diag_line > acq_line,
        "{label}: attributed leaf must point from release line ({diag_line}) back to acquisition line ({acq_line})\n{body}"
    );
}

fn assert_use_after_close(label: &str, body: &str, expected_kind: ResourceKind) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = outcome(body);
    assert_eq!(
        status, "Unsafe",
        "{label}: use-after-close must report Unsafe, got {status} with {diagnostics:?}\n{body}"
    );
    let matched = diagnostics.iter().find_map(|d| match d.kind {
        LegacyDiagnosticKind::UseAfterClose {
            acquisition_line,
            kind,
        } if kind == expected_kind => Some((d.line, acquisition_line)),
        _ => None,
    });
    let (diag_line, acq_line) = matched.unwrap_or_else(|| {
        panic!("{label}: expected UseAfterClose({expected_kind:?}), got {diagnostics:?}\n{body}")
    });
    assert!(
        acq_line > 0 && diag_line > acq_line,
        "{label}: attributed leaf must point from use line ({diag_line}) back to acquisition line ({acq_line})\n{body}"
    );
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = outcome(body);
    assert_eq!(
        (status, diagnostics),
        ("Safe", Vec::new()),
        "{label}: matching control must certify Safe with no diagnostics\n{body}"
    );
}

// -- KindMismatchedRelease accusing arm ---------------------------------------

#[test]
fn heap_pointer_freed_by_stream_close_accuses_kind_mismatch() {
    assert_kind_mismatched_release(
        "heap pointer released by stream_close",
        "void w(void) {\n\
            void *buf = heap_alloc(64);\n\
            if (!buf) {\n\
                return;\n\
            }\n\
            stream_close(buf);\n\
         }",
        ResourceKind::Heap,
        ResourceKind::Stream,
    );
}

#[test]
fn stream_handle_freed_by_heap_free_accuses_kind_mismatch() {
    assert_kind_mismatched_release(
        "stream handle released by heap_free",
        "void w(void) {\n\
            void *fp = stream_open(\"audit.log\");\n\
            if (!fp) {\n\
                return;\n\
            }\n\
            heap_free(fp);\n\
         }",
        ResourceKind::Stream,
        ResourceKind::Heap,
    );
}

#[test]
fn cross_branch_kind_mismatch_on_else_release_accuses_kind_mismatch() {
    assert_kind_mismatched_release(
        "cross-branch heap released by stream_close on else branch",
        "void w(int use_heap_free) {\n\
            void *buf = heap_alloc(128);\n\
            if (!buf) {\n\
                return;\n\
            }\n\
            if (use_heap_free) {\n\
                heap_free(buf);\n\
            } else {\n\
                stream_close(buf);\n\
            }\n\
         }",
        ResourceKind::Heap,
        ResourceKind::Stream,
    );
}

#[test]
fn cross_branch_conditional_stream_freed_by_heap_free_accuses_kind_mismatch() {
    assert_kind_mismatched_release(
        "branch-acquired stream joined with null then released by heap_free",
        "void w(int open_log) {\n\
            void *fp = 0;\n\
            if (open_log) {\n\
                fp = stream_open(\"branch.log\");\n\
            }\n\
            if (fp) {\n\
                heap_free(fp);\n\
            }\n\
         }",
        ResourceKind::Stream,
        ResourceKind::Heap,
    );
}

#[test]
fn copied_alias_mismatched_release_accuses_kind_mismatch() {
    assert_kind_mismatched_release(
        "copied stream alias released by heap_free",
        "void w(void) {\n\
            void *fp = stream_open(\"alias.log\");\n\
            void *alias;\n\
            if (!fp) {\n\
                return;\n\
            }\n\
            alias = fp;\n\
            heap_free(alias);\n\
         }",
        ResourceKind::Stream,
        ResourceKind::Heap,
    );
}

// -- UseAfterClose accusing arm -----------------------------------------------

#[test]
fn descriptor_read_after_close_accuses_use_after_close() {
    assert_use_after_close(
        "descriptor borrowed by fd_read after fd_close",
        "void w(char *buf) {\n\
            int fd = fd_open(\"data.bin\");\n\
            if (fd < 0) {\n\
                return;\n\
            }\n\
            fd_close(fd);\n\
            fd_read(fd, buf, 16);\n\
         }",
        ResourceKind::Descriptor,
    );
}

#[test]
fn stream_flush_after_close_accuses_use_after_close() {
    assert_use_after_close(
        "stream borrowed by stream_flush after stream_close",
        "void w(void) {\n\
            void *fp = stream_open(\"out.log\");\n\
            if (!fp) {\n\
                return;\n\
            }\n\
            stream_close(fp);\n\
            stream_flush(fp);\n\
         }",
        ResourceKind::Stream,
    );
}

#[test]
fn branch_joined_descriptor_close_then_use_accuses_use_after_close() {
    assert_use_after_close(
        "branch-joined partial fd_close followed by fd_read",
        "void w(int early_close, char *buf) {\n\
            int fd = fd_open(\"pipe.dat\");\n\
            if (fd < 0) {\n\
                return;\n\
            }\n\
            if (early_close) {\n\
                fd_close(fd);\n\
            }\n\
            fd_read(fd, buf, 32);\n\
            if (!early_close) {\n\
                fd_close(fd);\n\
            }\n\
         }",
        ResourceKind::Descriptor,
    );
}

#[test]
fn branch_joined_stream_close_then_flush_accuses_use_after_close() {
    assert_use_after_close(
        "branch-joined partial stream_close followed by stream_flush",
        "void w(int early_close) {\n\
            void *fp = stream_open(\"trace.log\");\n\
            if (!fp) {\n\
                return;\n\
            }\n\
            if (early_close) {\n\
                stream_close(fp);\n\
            }\n\
            stream_flush(fp);\n\
            if (!early_close) {\n\
                stream_close(fp);\n\
            }\n\
         }",
        ResourceKind::Stream,
    );
}

#[test]
fn aliased_descriptor_use_after_close_accuses_use_after_close() {
    assert_use_after_close(
        "descriptor closed through alias then read through original",
        "void w(char *buf) {\n\
            int fd = fd_open(\"dup.dat\");\n\
            int alias;\n\
            if (fd < 0) {\n\
                return;\n\
            }\n\
            alias = fd;\n\
            fd_close(alias);\n\
            fd_read(fd, buf, 8);\n\
         }",
        ResourceKind::Descriptor,
    );
}

// -- Safe controls ------------------------------------------------------------

#[test]
fn matching_descriptor_open_use_close_certifies_safe() {
    assert_safe(
        "matching descriptor open/read/close",
        "void w(char *buf) {\n\
            int fd = fd_open(\"ok.dat\");\n\
            if (fd < 0) {\n\
                return;\n\
            }\n\
            fd_read(fd, buf, 64);\n\
            fd_close(fd);\n\
         }",
    );
}

#[test]
fn matching_stream_open_flush_close_certifies_safe() {
    assert_safe(
        "matching stream open/flush/close",
        "void w(void) {\n\
            void *fp = stream_open(\"ok.log\");\n\
            if (!fp) {\n\
                return;\n\
            }\n\
            stream_flush(fp);\n\
            stream_close(fp);\n\
         }",
    );
}

#[test]
fn matching_heap_alloc_and_free_certifies_safe() {
    assert_safe(
        "matching heap alloc/free",
        "void w(void) {\n\
            void *p = heap_alloc(64);\n\
            if (!p) {\n\
                return;\n\
            }\n\
            heap_free(p);\n\
         }",
    );
}

#[test]
fn matching_descriptor_stream_and_heap_together_certifies_safe() {
    assert_safe(
        "matching descriptor, stream, and heap buffer in one function",
        "void w(void) {\n\
            int fd = fd_open(\"in.dat\");\n\
            void *fp;\n\
            void *buf;\n\
            if (fd < 0) {\n\
                return;\n\
            }\n\
            fp = stream_open(\"out.log\");\n\
            if (!fp) {\n\
                fd_close(fd);\n\
                return;\n\
            }\n\
            buf = heap_alloc(256);\n\
            if (!buf) {\n\
                stream_close(fp);\n\
                fd_close(fd);\n\
                return;\n\
            }\n\
            fd_read(fd, buf, 256);\n\
            stream_flush(fp);\n\
            heap_free(buf);\n\
            stream_close(fp);\n\
            fd_close(fd);\n\
         }",
    );
}

// -- Fail-closed negative controls --------------------------------------------

#[test]
fn unchecked_sentinel_descriptor_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "void w(char *buf) {\n\
        int fd = fd_open(\"raw.dat\");\n\
        fd_read(fd, buf, 16);\n\
        fd_close(fd);\n\
     }";
    let (status, diagnostics) = outcome(body);
    assert_ne!(
        status, "Safe",
        "unchecked sentinel descriptor must stay fail-closed (non-Safe), got Safe\n{body}"
    );
    assert!(
        !diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::KindMismatchedRelease { .. }
                | LegacyDiagnosticKind::UseAfterClose { .. }
        )),
        "unchecked sentinel descriptor must refuse rather than falsely accuse kind/use-after-close: {diagnostics:?}\n{body}"
    );
}

#[test]
fn ambiguous_cross_branch_distinct_kinds_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(int choose_heap) {\n\
        void *p;\n\
        if (choose_heap) {\n\
            p = heap_alloc(32);\n\
            if (!p) {\n\
                return;\n\
            }\n\
        } else {\n\
            p = stream_open(\"mixed.log\");\n\
            if (!p) {\n\
                return;\n\
            }\n\
        }\n\
        heap_free(p);\n\
     }";
    let (status, diagnostics) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "ambiguous multi-target cross-branch release must fail-closed as Unknown, got {status} with {diagnostics:?}\n{body}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(&d.kind, LegacyDiagnosticKind::UnknownAlias { variable } if variable == "p")),
        "expected UnknownAlias for ambiguous `p`, got {diagnostics:?}\n{body}"
    );
    assert!(
        !diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::KindMismatchedRelease { .. })),
        "multi-target ambiguous release must refuse rather than accuse KindMismatchedRelease: {diagnostics:?}\n{body}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/descriptor_accusing_arms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "descriptor_accusing_arms",
        "w",
        "descriptor_accusing_arms",
        &verdict_lock::canonical_contracts_sha256(&[("descriptor_accusing_arms.qcore", CONTRACTS)]),
        &[
            (
                "heap_pointer_freed_by_stream_close_accuses_kind_mismatch",
                heap_pointer_freed_by_stream_close_accuses_kind_mismatch as fn(),
            ),
            (
                "stream_handle_freed_by_heap_free_accuses_kind_mismatch",
                stream_handle_freed_by_heap_free_accuses_kind_mismatch as fn(),
            ),
            (
                "cross_branch_kind_mismatch_on_else_release_accuses_kind_mismatch",
                cross_branch_kind_mismatch_on_else_release_accuses_kind_mismatch as fn(),
            ),
            (
                "cross_branch_conditional_stream_freed_by_heap_free_accuses_kind_mismatch",
                cross_branch_conditional_stream_freed_by_heap_free_accuses_kind_mismatch as fn(),
            ),
            (
                "copied_alias_mismatched_release_accuses_kind_mismatch",
                copied_alias_mismatched_release_accuses_kind_mismatch as fn(),
            ),
            (
                "descriptor_read_after_close_accuses_use_after_close",
                descriptor_read_after_close_accuses_use_after_close as fn(),
            ),
            (
                "stream_flush_after_close_accuses_use_after_close",
                stream_flush_after_close_accuses_use_after_close as fn(),
            ),
            (
                "branch_joined_descriptor_close_then_use_accuses_use_after_close",
                branch_joined_descriptor_close_then_use_accuses_use_after_close as fn(),
            ),
            (
                "branch_joined_stream_close_then_flush_accuses_use_after_close",
                branch_joined_stream_close_then_flush_accuses_use_after_close as fn(),
            ),
            (
                "aliased_descriptor_use_after_close_accuses_use_after_close",
                aliased_descriptor_use_after_close_accuses_use_after_close as fn(),
            ),
            (
                "matching_descriptor_open_use_close_certifies_safe",
                matching_descriptor_open_use_close_certifies_safe as fn(),
            ),
            (
                "matching_stream_open_flush_close_certifies_safe",
                matching_stream_open_flush_close_certifies_safe as fn(),
            ),
            (
                "matching_heap_alloc_and_free_certifies_safe",
                matching_heap_alloc_and_free_certifies_safe as fn(),
            ),
            (
                "matching_descriptor_stream_and_heap_together_certifies_safe",
                matching_descriptor_stream_and_heap_together_certifies_safe as fn(),
            ),
            (
                "unchecked_sentinel_descriptor_stays_non_safe",
                unchecked_sentinel_descriptor_stays_non_safe as fn(),
            ),
            (
                "ambiguous_cross_branch_distinct_kinds_refuses_fail_closed",
                ambiguous_cross_branch_distinct_kinds_refuses_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/descriptor_accusing_arms.verdicts.lock"));
}
