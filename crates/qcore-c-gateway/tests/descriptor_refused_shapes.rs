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

//! Card `W43-DESCRIPTOR-REFUSED-SHAPES`:
//! unmodeled descriptor and handle callee shapes — array out-slot descriptor
//! creation (`pipe`-shaped `int fds[2]`), command-dependent `fcntl`-shaped
//! calls outside a declared literal-argument premise (`F_DUPFD`, `F_GETFL`, or
//! a non-literal variable command), uncontracted descriptor wrappers,
//! status-conditioned out-list callees without a kinded contract, in-place
//! lifecycle callees (`glob`/`globfree`-shaped), and pointer-sentinel callees
//! (`mmap`/`munmap`-shaped) — must stay refused fail-closed (`Unknown`, never
//! `Safe`). Leaked or unguarded single descriptors must fail as `Unsafe` (never
//! `Safe`), while explicitly contracted single-descriptor open/close pairs with
//! a `>= 0` / `< 0` sentinel guard certify `Safe`.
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
struct k_addrinfo { int ai_flags; struct k_addrinfo *ai_next; };
struct k_glob_t { size_t gl_pathc; char **gl_pathv; };
int k_open(const char *path);
int k_close(int fd);
ssize_t k_read(int fd, void *buffer, size_t size);
int k_fcntl(int fd, int cmd, ...);
int k_pipe(int fds[2]);
int k_open_wrapper(const char *path);
int k_getaddrinfo(const char *node, struct k_addrinfo **res);
void k_freeaddrinfo(struct k_addrinfo *res);
int k_glob(const char *pattern, struct k_glob_t *pglob);
void k_globfree(struct k_glob_t *pglob);
void *k_mmap(void *addr, size_t length, int fd);
int k_munmap(void *addr, size_t length);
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

extern fn k_fcntl(fd: i32, cmd: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(cmd, 2);
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(cmd);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "descriptor_refused_shapes.qv".to_owned(),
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
// 1. Negative fail-closed controls: array out-slot descriptor creation (`pipe`)
// ---------------------------------------------------------------------------

#[test]
fn pipe_array_out_slot_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(void) {
    int fds[2];
    if (k_pipe(fds) != 0) {
        return -1;
    }
    k_close(fds[0]);
    k_close(fds[1]);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "array out-slot descriptor creation (`pipe`-shaped) must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: command-dependent `fcntl`-shaped calls
// ---------------------------------------------------------------------------

#[test]
fn fcntl_dupfd_creator_command_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Command 0 (`F_DUPFD`-shaped creator) is outside the declared `cmd == 2`
    // (`F_SETFD`) literal-argument premise and must fail closed as Unknown.
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    int dup_fd = k_fcntl(fd, 0, 0);
    if (dup_fd >= 0) {
        k_close(dup_fd);
    }
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "command-dependent `fcntl` at F_DUPFD (0) must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn fcntl_other_literal_command_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Command 3 (`F_GETFL`-shaped) is outside the declared `cmd == 2` premise.
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    int flags = k_fcntl(fd, 3);
    k_close(fd);
    return flags;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "command-dependent `fcntl` at F_GETFL (3) must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn fcntl_non_literal_variable_command_stays_unknown() {
    if !clang_available() {
        return;
    }
    // A runtime variable command cannot satisfy `resource_literal_argument(cmd, 2)`.
    let run = run_custody(
        "\
int subject(const char *path, int cmd) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    int rc = k_fcntl(fd, cmd, 1);
    k_close(fd);
    return rc;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "command-dependent `fcntl` with non-literal variable command must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: uncontracted wrapper & refused shapes
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_descriptor_wrapper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open_wrapper(path);
    if (fd >= 0) {
        k_close(fd);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted descriptor wrapper must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn uncontracted_status_conditioned_out_list_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *node) {
    struct k_addrinfo *res = (struct k_addrinfo *)0;
    if (k_getaddrinfo(node, &res) == 0) {
        k_freeaddrinfo(res);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted status-conditioned out-list callee must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn uncontracted_in_place_lifecycle_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *pattern) {
    struct k_glob_t g;
    if (k_glob(pattern, &g) == 0) {
        k_globfree(&g);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted in-place lifecycle callee (`glob`-shaped) must stay Unknown: {:?}",
        run.diagnostics
    );
}

#[test]
fn uncontracted_pointer_sentinel_mmap_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path, size_t len) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    void *map = k_mmap((void *)0, len, fd);
    if (map != (void *)-1) {
        k_munmap(map, len);
    }
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted pointer-sentinel callee (`mmap`-shaped) must stay Unknown: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 4. Negative controls: leaked descriptor and unguarded sentinel release
// ---------------------------------------------------------------------------

#[test]
fn leaked_descriptor_is_unsafe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd >= 0) {
        return 0;
    }
    return -1;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "leaked single descriptor must be Unsafe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics
            .iter()
            .any(|diag| matches!(diag, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for unclosed descriptor: {:?}",
        run.diagnostics
    );
}

#[test]
fn unguarded_descriptor_close_is_unsafe() {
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
    assert!(
        run.status != AnalysisStatus::Safe,
        "closing a sentinel-returning descriptor without a validity guard must stay non-Safe: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 5. Positive controls: contracted single-descriptor open/guard/close pairs
// ---------------------------------------------------------------------------

#[test]
fn contracted_single_descriptor_with_ge_zero_guard_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd >= 0) {
        k_close(fd);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "contracted single-descriptor open/close with `fd >= 0` guard must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics on Safe single-descriptor open/close: {:?}",
        run.diagnostics
    );
}

#[test]
fn contracted_single_descriptor_with_borrow_and_lt_zero_exit_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
int subject(const char *path, void *buf, size_t len) {
    int fd = k_open(path);
    if (fd < 0) {
        return -1;
    }
    k_read(fd, buf, len);
    k_close(fd);
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "contracted single-descriptor open/read/close with `fd < 0` guard must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics on Safe single-descriptor open/read/close: {:?}",
        run.diagnostics
    );
}

#[test]
fn fcntl_at_declared_f_setfd_literal_premise_certifies_safe() {
    if !clang_available() {
        return;
    }
    // Command 2 (`F_SETFD`) satisfies `requires resource_literal_argument(cmd, 2)`.
    let run = run_custody(
        "\
int subject(const char *path) {
    int fd = k_open(path);
    if (fd >= 0) {
        k_fcntl(fd, 2, 1);
        k_close(fd);
    }
    return 0;
}",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "contracted `k_fcntl` at declared literal command 2 (`F_SETFD`) must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics on Safe `k_fcntl(..., 2, 1)`: {:?}",
        run.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/descriptor_refused_shapes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "descriptor_refused_shapes",
        "subject",
        "descriptor_refused_shapes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "descriptor_refused_shapes.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "pipe_array_out_slot_stays_unknown",
                pipe_array_out_slot_stays_unknown as fn(),
            ),
            (
                "fcntl_dupfd_creator_command_stays_unknown",
                fcntl_dupfd_creator_command_stays_unknown as fn(),
            ),
            (
                "fcntl_other_literal_command_stays_unknown",
                fcntl_other_literal_command_stays_unknown as fn(),
            ),
            (
                "fcntl_non_literal_variable_command_stays_unknown",
                fcntl_non_literal_variable_command_stays_unknown as fn(),
            ),
            (
                "uncontracted_descriptor_wrapper_stays_unknown",
                uncontracted_descriptor_wrapper_stays_unknown as fn(),
            ),
            (
                "uncontracted_status_conditioned_out_list_stays_unknown",
                uncontracted_status_conditioned_out_list_stays_unknown as fn(),
            ),
            (
                "uncontracted_in_place_lifecycle_stays_unknown",
                uncontracted_in_place_lifecycle_stays_unknown as fn(),
            ),
            (
                "uncontracted_pointer_sentinel_mmap_stays_unknown",
                uncontracted_pointer_sentinel_mmap_stays_unknown as fn(),
            ),
            (
                "leaked_descriptor_is_unsafe",
                leaked_descriptor_is_unsafe as fn(),
            ),
            (
                "unguarded_descriptor_close_is_unsafe",
                unguarded_descriptor_close_is_unsafe as fn(),
            ),
            (
                "contracted_single_descriptor_with_ge_zero_guard_certifies_safe",
                contracted_single_descriptor_with_ge_zero_guard_certifies_safe as fn(),
            ),
            (
                "contracted_single_descriptor_with_borrow_and_lt_zero_exit_certifies_safe",
                contracted_single_descriptor_with_borrow_and_lt_zero_exit_certifies_safe as fn(),
            ),
            (
                "fcntl_at_declared_f_setfd_literal_premise_certifies_safe",
                fcntl_at_declared_f_setfd_literal_premise_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/descriptor_refused_shapes.verdicts.lock"
    ));
}
