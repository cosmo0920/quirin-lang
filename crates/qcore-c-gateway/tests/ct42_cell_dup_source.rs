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

//! Card `CT42-CELL-DUP-SOURCE` conformance tests.
//!
//! Verifies the fail-closed boundary when two names alias or duplicate an open
//! descriptor (`dup` / `fdopen` / integer slot copy) versus single-name
//! contracted descriptor open/close:
//!
//! - Model-level protocol-cell controls (`qcore_core::disjoint_footprint`):
//!   1. Two distinct descriptor handles sharing one open-description protocol
//!      cell (the `dup`/`fdopen` shape) are refused with `SharedProtocolCell`
//!      (`Q664`), never admitted as disjoint.
//!   2. Two independently opened descriptors on distinct protocol cells decide
//!      disjoint.
//! - Gateway C fail-closed negative controls:
//!   3. `dup`-shaped uncontracted call on a live descriptor (`int fd2 = k_dup(fd);`)
//!   stays non-`Safe` (`Unknown`) whether the caller closes `fd`, closes both
//!   `fd` and `fd2`, or leaks `fd2`.
//!   4. `fdopen`-shaped uncontracted call on a live descriptor
//!   (`void *fp = k_fdopen(fd, "r");`) stays non-`Safe` (`Unknown`) whether
//!   the caller closes the stream, closes `fd`, or both.
//!   5. Copying a live descriptor (`int fd2 = fd;`) and closing both `fd` and
//!   `fd2` stays non-`Safe` (`Unsafe` double-release, never `Safe`).
//!   6. Copying a live descriptor (`int fd2 = fd;`) and closing neither stays
//!   non-`Safe` (`Unsafe` leak, never `Safe`).
//!   7. Closing a sentinel-returning descriptor (`k_open`) without a `>= 0`
//!   validity guard stays non-`Safe`.
//! - Gateway C positive controls:
//!   8. Single-name contracted `k_open` / `k_close` with a `>= 0` guard
//!   certifies `Safe` (with certificate recheck).
//!   9. Two independent single-name contracted `k_open` / `k_close` descriptors
//!   with `>= 0` guards certify `Safe` (with certificate recheck).
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__` /
//! `__PTRDIFF_TYPE__` instead of plain `long`, no `typedef enum`, and no
//! hosted `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::disjoint_footprint::{
    FootprintDiagnostic, FootprintEvent, FootprintProgram, check_disjoint_footprint_program,
};
use qcore_schemas::contract::ResourceContracts;

const DESCRIPTOR_CONTRACTS_QV: &str = include_str!("fixtures/contracts/descriptor_generic.qv");

// LLP64-safe C declarations: `__SIZE_TYPE__` / `__PTRDIFF_TYPE__` match
// `usize` / `isize` on both Linux LP64 and Windows LLP64.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;
int k_open(const char *path);
int k_close(int fd);
ssize_t k_read(int fd, unsigned char *buffer, size_t size);
void *k_fopen(const char *path);
int k_fclose(void *stream);
int k_dup(int fd);
void *k_fdopen(int fd, const char *mode);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ct42_cell_dup_source.qv".to_owned(),
        DESCRIPTOR_CONTRACTS_QV.to_owned(),
    )]))
    .expect("ct42_cell_dup_source.qv loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn analyze_subject(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = verdict_lock::analyze_recorded_c11(&unit, "subject", &contracts(), "")
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("Safe result must carry a certificate that rechecks");
    }
    result
}

// ---------------------------------------------------------------------------
// 1. Model-level protocol-cell controls (T09 disjoint_footprint)
// ---------------------------------------------------------------------------

#[test]
fn dup_and_fdopen_shared_open_description_cells_are_refused_as_shared_protocol_cell() {
    // Two distinct descriptor handles sharing one open-description cell (cell 1).
    let program = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::DeclareDescriptorAlias {
                handle: 0,
                descriptor: 3,
                cell: 1,
            },
            FootprintEvent::DeclareDescriptorAlias {
                handle: 1,
                descriptor: 4,
                cell: 1,
            },
            FootprintEvent::AssertDisjoint { left: 0, right: 1 },
        ],
    };
    let diagnostics = check_disjoint_footprint_program(&program)
        .expect_err("two descriptors over one open-description cell must never decide disjoint");
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(d, FootprintDiagnostic::SharedProtocolCell { cell: 1, .. })),
        "expected SharedProtocolCell on cell 1, got {diagnostics:?}"
    );
}

#[test]
fn distinct_single_open_descriptors_decide_disjoint() {
    let program = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::DeclareDescriptorAlias {
                handle: 0,
                descriptor: 3,
                cell: 1,
            },
            FootprintEvent::DeclareDescriptorAlias {
                handle: 1,
                descriptor: 4,
                cell: 2,
            },
            FootprintEvent::AssertDisjoint { left: 0, right: 1 },
        ],
    };
    let certificate = check_disjoint_footprint_program(&program)
        .expect("descriptors over distinct open-description cells decide disjoint");
    assert_eq!(certificate.protocol_cells.len(), 2);
}

// ---------------------------------------------------------------------------
// 2. Gateway C fail-closed negative controls: dup, fdopen, slot copy
// ---------------------------------------------------------------------------

#[test]
fn dup_shaped_call_on_live_descriptor_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // dup(fd) leaking the duplicated descriptor while closing original fd.
    let dup_leak = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tint fd2 = k_dup(fd);\n\
         \t\t(void)fd2;\n\
         \t\tk_close(fd);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(dup_leak, UnrestrictedLegacyResult::Unknown { .. }),
        "dup-shaped uncontracted call leaking duplicate must stay Unknown, got {dup_leak:?}"
    );

    // dup(fd) closing both original and duplicated descriptor: still Unknown
    // because no contracted two-name source form exists.
    let dup_close_both = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tint fd2 = k_dup(fd);\n\
         \t\tif (fd2 >= 0) {\n\
         \t\t\tk_close(fd2);\n\
         \t\t}\n\
         \t\tk_close(fd);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(dup_close_both, UnrestrictedLegacyResult::Unknown { .. }),
        "dup-shaped uncontracted call closing both must stay Unknown, got {dup_close_both:?}"
    );
}

#[test]
fn fdopen_shaped_call_on_live_descriptor_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // fdopen(fd, "r") with only k_close(fd): stays Unknown (never Safe).
    let fdopen_close_fd = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tvoid *fp = k_fdopen(fd, \"r\");\n\
         \t\t(void)fp;\n\
         \t\tk_close(fd);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(fdopen_close_fd, UnrestrictedLegacyResult::Unknown { .. }),
        "fdopen-shaped call closing fd must stay Unknown, got {fdopen_close_fd:?}"
    );

    // fdopen(fd, "r") closing the returned stream with k_fclose(fp) AND k_close(fd):
    // must never certify Safe.
    let fdopen_close_both = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tvoid *fp = k_fdopen(fd, \"r\");\n\
         \t\tif (fp != 0) {\n\
         \t\t\tk_fclose(fp);\n\
         \t\t}\n\
         \t\tk_close(fd);\n\
         \t}\n\
         }",
    );
    assert!(
        !matches!(fdopen_close_both, UnrestrictedLegacyResult::Safe(_)),
        "fdopen-shaped call closing stream and fd must stay non-Safe, got {fdopen_close_both:?}"
    );
}

#[test]
fn copied_descriptor_double_close_and_leak_stay_non_safe() {
    if !clang_available() {
        return;
    }

    // Copying `int fd2 = fd;` and closing both `fd` and `fd2`: double close -> non-Safe.
    let double_close = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tint fd2 = fd;\n\
         \t\tk_close(fd);\n\
         \t\tk_close(fd2);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(double_close, UnrestrictedLegacyResult::Unsafe(_)),
        "closing both fd and copy fd2 = fd must be Unsafe (double close), got {double_close:?}"
    );

    // Copying `int fd2 = fd;` and closing neither: leak -> non-Safe.
    let leak = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tint fd2 = fd;\n\
         \t\t(void)fd2;\n\
         \t}\n\
         }",
    );
    assert!(
        !matches!(leak, UnrestrictedLegacyResult::Safe(_)),
        "copying fd into fd2 without closing must stay non-Safe, got {leak:?}"
    );
}

#[test]
fn unguarded_single_descriptor_close_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // Missing `fd >= 0` guard before `k_close(fd)` (sentinel-returning k_open).
    let unguarded = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tk_close(fd);\n\
         }",
    );
    assert!(
        !matches!(unguarded, UnrestrictedLegacyResult::Safe(_)),
        "closing sentinel-returning k_open without >= 0 guard must stay non-Safe, got {unguarded:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Gateway C positive controls: single-name contracted open/close
// ---------------------------------------------------------------------------

#[test]
fn single_name_contracted_open_close_with_nonnegative_guard_certifies_safe() {
    if !clang_available() {
        return;
    }

    let single = analyze_subject(
        "void subject(const char *path) {\n\
         \tint fd = k_open(path);\n\
         \tif (fd >= 0) {\n\
         \t\tk_close(fd);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(single, UnrestrictedLegacyResult::Safe(_)),
        "single-name k_open/k_close with >= 0 guard must certify Safe, got {single:?}"
    );
}

#[test]
fn two_independent_single_name_descriptors_with_guards_certify_safe() {
    if !clang_available() {
        return;
    }

    let two_independent = analyze_subject(
        "void subject(const char *p1, const char *p2) {\n\
         \tint fd1 = k_open(p1);\n\
         \tif (fd1 >= 0) {\n\
         \t\tint fd2 = k_open(p2);\n\
         \t\tif (fd2 >= 0) {\n\
         \t\t\tk_close(fd2);\n\
         \t\t}\n\
         \t\tk_close(fd1);\n\
         \t}\n\
         }",
    );
    assert!(
        matches!(two_independent, UnrestrictedLegacyResult::Safe(_)),
        "two independent single-name k_open/k_close descriptors must certify Safe, got {two_independent:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/ct42_cell_dup_source.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ct42_cell_dup_source",
        "subject",
        "ct42_cell_dup_source",
        &verdict_lock::canonical_contracts_sha256(&[(
            "ct42_cell_dup_source.qv",
            DESCRIPTOR_CONTRACTS_QV,
        )]),
        &[
            (
                "dup_and_fdopen_shared_open_description_cells_are_refused_as_shared_protocol_cell",
                dup_and_fdopen_shared_open_description_cells_are_refused_as_shared_protocol_cell
                    as fn(),
            ),
            (
                "distinct_single_open_descriptors_decide_disjoint",
                distinct_single_open_descriptors_decide_disjoint as fn(),
            ),
            (
                "dup_shaped_call_on_live_descriptor_stays_non_safe",
                dup_shaped_call_on_live_descriptor_stays_non_safe as fn(),
            ),
            (
                "fdopen_shaped_call_on_live_descriptor_stays_non_safe",
                fdopen_shaped_call_on_live_descriptor_stays_non_safe as fn(),
            ),
            (
                "copied_descriptor_double_close_and_leak_stay_non_safe",
                copied_descriptor_double_close_and_leak_stay_non_safe as fn(),
            ),
            (
                "unguarded_single_descriptor_close_stays_non_safe",
                unguarded_single_descriptor_close_stays_non_safe as fn(),
            ),
            (
                "single_name_contracted_open_close_with_nonnegative_guard_certifies_safe",
                single_name_contracted_open_close_with_nonnegative_guard_certifies_safe as fn(),
            ),
            (
                "two_independent_single_name_descriptors_with_guards_certify_safe",
                two_independent_single_name_descriptors_with_guards_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ct42_cell_dup_source.verdicts.lock"));
}
