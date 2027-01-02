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

//! Card CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY:
//! for integer descriptors where `fd >= 0` is live (including descriptor `0`,
//! stdin) and `fd < 0` (`-1`) is the absent/error sentinel:
//!
//! - Negative fail-closed controls:
//!   1. `int fd = open_fd(); if (fd > 0) { close_fd(fd); }` leaks `fd == 0` on
//!      the false branch and must NOT certify `Safe` (`Unsafe` / `leak`).
//!   2. `int fd = open_fd(); if (fd <= 0) return; close_fd(fd);` leaks `fd == 0`
//!      on the early-return branch and must NOT certify `Safe` (`Unsafe` / `leak`).
//!   3. `int fd = open_fd(); close_fd(fd);` (untested `< 0`) stays non-`Safe`
//!      (`Unknown`).
//!   4. Double-closing a valid `fd` is `Unsafe` (`DoubleRelease`).
//!   5. Null-shaped tests (`if (!fd) return;`, `if (fd == 0) return;`) refine
//!      nothing and stay non-`Safe`.
//!   6. Per-end cell protocols under POSIX `live_set([0, MAX])` refuse `> 0`
//!      dead edges with `descriptor-cell-zero-undecided`, whereas an explicit
//!      declared `live_set([1, MAX]) absent_set(0)` decides the `> 0` dead edge.
//! - Positive controls:
//!   7. `int fd = open_fd(); if (fd >= 0) { close_fd(fd); }` certifies `Safe`
//!   with certificate recheck.
//!   8. `int fd = open_fd(); if (fd < 0) return; close_fd(fd);` certifies `Safe`
//!   with certificate recheck.
//!   9. Equivalent exact sentinel splits (`fd != -1`, `fd == -1`, `fd > -1`,
//!   `fd <= -1`, `!(fd >= 0)`) certify `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
int open_fd(void);
int close_fd(int fd);
void free_holder(void *p);
struct posix_cell { int ch[2]; };
struct declared_cell { int ch[2]; };
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn open_fd() -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(sentinel);
    ensures normal resource_return_kind(descriptor);
};

extern fn close_fd(fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(fd, valid);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_return_none();
};

extern fn free_holder(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn cell_policy_host(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_none();
    quant cell #p: posix_cell.ch[0] |-> #fresh(descriptor) when #p.ch[0] > 0 live_set([0, MAX]);
    quant cell #p: posix_cell.ch[1] |-> #fresh(descriptor) when #p.ch[1] > 0 live_set([0, MAX]);
    quant cell #d: declared_cell.ch[0] |-> #fresh(descriptor) when #d.ch[0] > 0 live_set([1, MAX]) absent_set(0);
    quant cell #d: declared_cell.ch[1] |-> #fresh(descriptor) when #d.ch[1] > 0 live_set([1, MAX]) absent_set(0);
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "cell_descriptor_zero_policy.qv".to_owned(),
        CONTRACTS_TEXT.to_owned(),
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
            eprintln!(
                "skipping Clang-dependent CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY test: {reason}"
            );
            false
        }
    }
}

fn summary_of(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected projection summary, got: {other:?}"),
    }
}

fn analyze(entry: &str, body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn diagnostics_of(result: &UnrestrictedLegacyResult, entry: &str) -> Vec<LegacyDiagnosticKind> {
    summary_of(result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect()
}

// -- Negative fail-closed controls -------------------------------------------

/// `if (fd > 0) { close_fd(fd); }` leaves `fd == 0` unhandled/leaked on the
/// false branch and must NOT certify `Safe`.
#[test]
fn gt_zero_guard_leaks_descriptor_zero_and_never_certifies_safe() {
    if !clang_available() {
        return;
    }
    let result = analyze(
        "f",
        "void f(void) { int fd = open_fd(); if (fd > 0) { close_fd(fd); } }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "if (fd > 0) leaks descriptor 0 and must not certify Safe: {result:?}"
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "expected Unsafe leak verdict for if (fd > 0), got: {result:?}"
    );
    let diags = diagnostics_of(&result, "f");
    assert!(
        diags
            .iter()
            .any(|k| matches!(k, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for descriptor 0, got: {diags:?}"
    );
}

/// `if (fd <= 0) return; close_fd(fd);` returns without closing `fd == 0` and
/// must NOT certify `Safe`.
#[test]
fn le_zero_early_return_leaks_descriptor_zero_and_never_certifies_safe() {
    if !clang_available() {
        return;
    }
    let result = analyze(
        "f",
        "void f(void) { int fd = open_fd(); if (fd <= 0) return; close_fd(fd); }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "if (fd <= 0) return leaks descriptor 0 and must not certify Safe: {result:?}"
    );
    let diags = diagnostics_of(&result, "f");
    assert!(
        diags
            .iter()
            .any(|k| matches!(k, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for descriptor 0, got: {diags:?}"
    );
}

/// Untested `int fd = open_fd(); close_fd(fd);` does not check for `< 0`
/// sentinel failure and stays non-`Safe`.
#[test]
fn untested_close_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let result = analyze("f", "void f(void) { int fd = open_fd(); close_fd(fd); }");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "untested close_fd(fd) must not certify Safe: {result:?}"
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "expected Unknown verdict for untested close_fd(fd), got: {result:?}"
    );
}

/// Double-closing a valid descriptor is `Unsafe` (`DoubleRelease`).
#[test]
fn double_close_is_unsafe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void f(void) { int fd = open_fd(); if (fd >= 0) { close_fd(fd); close_fd(fd); } }",
        "void f(void) { int fd = open_fd(); if (fd < 0) return; close_fd(fd); close_fd(fd); }",
    ] {
        let result = analyze("f", body);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
            "expected Unsafe verdict for double close, got: {result:?}\n{body}"
        );
        let diags = diagnostics_of(&result, "f");
        assert!(
            diags
                .iter()
                .any(|k| matches!(k, LegacyDiagnosticKind::DoubleRelease { .. })),
            "expected DoubleRelease diagnostic, got: {diags:?}\n{body}"
        );
    }
}

/// Null-shaped tests (`!fd`, `fd == 0`) do not refine a descriptor because `0`
/// is a valid descriptor; they must stay non-`Safe`.
#[test]
fn null_shaped_descriptor_tests_never_certify_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void f(void) { int fd = open_fd(); if (!fd) return; close_fd(fd); }",
        "void f(void) { int fd = open_fd(); if (fd == 0) return; close_fd(fd); }",
    ] {
        let result = analyze("f", body);
        assert!(
            !matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "null-shaped descriptor guard must not certify Safe: {result:?}\n{body}"
        );
    }
}

/// Cell protocol zero-policy contrast: under POSIX's `live_set([0, MAX])`,
/// testing `> 0` before releasing the holder refuses with
/// `descriptor-cell-zero-undecided`; under an explicit declared
/// `live_set([1, MAX]) absent_set(0)`, the `> 0` dead edge is decided.
#[test]
fn posix_cell_live_set_refuses_gt_zero_dead_edge_on_descriptor_zero() {
    if !clang_available() {
        return;
    }
    let posix_result = analyze(
        "d",
        "int d(struct posix_cell *ins) {\n\
         if (ins->ch[0] > 0) { close_fd(ins->ch[0]); }\n\
         if (ins->ch[1] > 0) { close_fd(ins->ch[1]); }\n\
         free_holder(ins);\n\
         return 0;\n\
         }",
    );
    assert!(
        !matches!(posix_result, UnrestrictedLegacyResult::Safe(_)),
        "POSIX [0, MAX] cell with > 0 guard must not certify Safe: {posix_result:?}"
    );
    let posix_diags = diagnostics_of(&posix_result, "d");
    assert!(
        posix_diags.iter().any(|k| matches!(
            k,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("descriptor-cell-zero-undecided")
        )),
        "expected descriptor-cell-zero-undecided under POSIX [0, MAX], got: {posix_diags:?}"
    );

    let declared_result = analyze(
        "d",
        "int d(struct declared_cell *ins) {\n\
         if (ins->ch[0] > 0) { close_fd(ins->ch[0]); }\n\
         if (ins->ch[1] > 0) { close_fd(ins->ch[1]); }\n\
         free_holder(ins);\n\
         return 0;\n\
         }",
    );
    let declared_diags = diagnostics_of(&declared_result, "d");
    assert!(
        !declared_diags.iter().any(|k| matches!(
            k,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("descriptor-cell-zero-undecided")
        )),
        "explicit [1, MAX] policy should not emit descriptor-cell-zero-undecided: {declared_diags:?}"
    );
}

// -- Positive controls -------------------------------------------------------

/// `if (fd >= 0) { close_fd(fd); }` and `if (fd < 0) return; close_fd(fd);`
/// (and equivalent exact sentinel splits) certify `Safe` with certificate
/// recheck.
#[test]
fn exact_descriptor_guards_certify_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void f(void) { int fd = open_fd(); if (fd >= 0) { close_fd(fd); } }",
        "void f(void) { int fd = open_fd(); if (fd < 0) return; close_fd(fd); }",
        "void f(void) { int fd = open_fd(); if (fd != -1) { close_fd(fd); } }",
        "void f(void) { int fd = open_fd(); if (fd == -1) return; close_fd(fd); }",
        "void f(void) { int fd = open_fd(); if (fd > -1) { close_fd(fd); } }",
        "void f(void) { int fd = open_fd(); if (fd <= -1) return; close_fd(fd); }",
        "void f(void) { int fd = open_fd(); if (!(fd >= 0)) return; close_fd(fd); }",
    ] {
        let result = analyze("f", body);
        match result {
            UnrestrictedLegacyResult::Safe(certificate) => {
                check_legacy_safety_certificate(&certificate)
                    .expect("Safe certificate must recheck");
            }
            other => panic!("expected Safe verdict, got: {other:?}\n{body}"),
        }
    }
}

/// Every case above, replayed and pinned by
/// `locks/cell_descriptor_zero_policy.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "cell_descriptor_zero_policy",
        "per-case",
        "cell_descriptor_zero_policy",
        &verdict_lock::canonical_contracts_sha256(&[(
            "cell_descriptor_zero_policy.qv",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "gt_zero_guard_leaks_descriptor_zero_and_never_certifies_safe",
                gt_zero_guard_leaks_descriptor_zero_and_never_certifies_safe as fn(),
            ),
            (
                "le_zero_early_return_leaks_descriptor_zero_and_never_certifies_safe",
                le_zero_early_return_leaks_descriptor_zero_and_never_certifies_safe as fn(),
            ),
            (
                "untested_close_stays_non_safe",
                untested_close_stays_non_safe as fn(),
            ),
            ("double_close_is_unsafe", double_close_is_unsafe as fn()),
            (
                "null_shaped_descriptor_tests_never_certify_safe",
                null_shaped_descriptor_tests_never_certify_safe as fn(),
            ),
            (
                "posix_cell_live_set_refuses_gt_zero_dead_edge_on_descriptor_zero",
                posix_cell_live_set_refuses_gt_zero_dead_edge_on_descriptor_zero as fn(),
            ),
            (
                "exact_descriptor_guards_certify_safe",
                exact_descriptor_guards_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/cell_descriptor_zero_policy.verdicts.lock"
    ));
}
