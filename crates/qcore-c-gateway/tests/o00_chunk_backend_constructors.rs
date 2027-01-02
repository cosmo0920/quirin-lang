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

//! Card `O00-CHUNK-BACKEND-CONSTRUCTORS` (Batch 88):
//! verifies fail-closed enforcement and custody conformance for
//! `cio_chunk_open`'s multi-backend constructor dispatch (`cio_file_open` /
//! `cio_memfs_open`), published-result discipline (`resource_result_published`,
//! gateway rule 126), opaque `void *` member refusal, shared multi-constructor
//! local join refusal (O00 R15), and error-path cleanup:
//!
//! * **Undeclared backend constructors:** calling an uncontracted
//!   `cio_file_open` or `cio_memfs_open` keeps `cio_chunk_open` fail-closed
//!   `Unknown`.
//! * **Declared backends + balanced error-path cleanup:** per-branch dispatch
//!   across declared `cio_file_open_plain` / `cio_memfs_open` (and single-arm
//!   `cio_file_open` with `resource_result_published`) releasing `ch` via
//!   `cio_mem_free(ch)` (`resource_released(p, nonnull)`) on every `NULL` arm
//!   certifies `Safe` (and independently rechecks its certificate).
//! * **Published-result misuse, shared multi-constructor local, and `void *`
//!   member store:** reading `ch->backend` after `NULL`, closing `ch` after
//!   `NULL`, joining two distinct constructors into one shared `backend` local
//!   (R15), or storing an owned backend into a `void *` member all fail closed
//!   to `Unknown`.
//! * **Missing error-path cleanup:** omitting `cio_mem_free(ch)` on a `!backend`
//!   error arm for either declared backend is reported `Unsafe` (`Leak`).
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::published_result::UNDECIDED;
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
struct cio_ctx { int n; };
struct cio_stream { int type; };
struct cio_backend { int fd; };
struct cio_chunk { int n; struct cio_backend *backend; };
struct cio_chunk_void { int n; void *backend; };
void *cio_mem_alloc(size_t size);
void cio_mem_free(void *p);
struct cio_backend *cio_file_open(struct cio_ctx *ctx, struct cio_stream *st,
                                  struct cio_chunk *ch, int flags, size_t size,
                                  int *err);
struct cio_backend *cio_file_open_plain(struct cio_ctx *ctx, struct cio_stream *st,
                                        struct cio_chunk *ch, int flags, size_t size,
                                        int *err);
struct cio_backend *cio_memfs_open(struct cio_ctx *ctx, struct cio_stream *st,
                                   struct cio_chunk *ch, int flags, size_t size);
void *cio_file_open_void(struct cio_ctx *ctx, struct cio_stream *st,
                         struct cio_chunk_void *ch, int flags, size_t size,
                         int *err);
void cio_file_close(struct cio_chunk *ch);
void cio_memfs_close(struct cio_chunk *ch);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn cio_mem_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn cio_mem_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn cio_file_open(ctx: ptr<mut, u8>, st: ptr<mut, u8>, ch: ptr<mut, u8>,
                        flags: i32, size: usize, err: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(st);
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(err);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_result_published(ch, cio_chunk.backend, cio_file_close, cio_memfs_close);
};

extern fn cio_file_open_plain(ctx: ptr<mut, u8>, st: ptr<mut, u8>, ch: ptr<mut, u8>,
                              flags: i32, size: usize, err: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(st);
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(err);
    ensures normal resource_return_owned(nullable);
};

extern fn cio_memfs_open(ctx: ptr<mut, u8>, st: ptr<mut, u8>, ch: ptr<mut, u8>,
                         flags: i32, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(st);
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn cio_file_open_void(ctx: ptr<mut, u8>, st: ptr<mut, u8>, ch: ptr<mut, u8>,
                             flags: i32, size: usize, err: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(st);
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(err);
    ensures normal resource_return_owned(nullable);
};

extern fn cio_file_close(ch: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_return_none();
};

extern fn cio_memfs_close(ch: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chunkio/o00_chunk_backend_constructors_test.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent O00-CHUNK-BACKEND-CONSTRUCTORS test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

#[test]
fn undeclared_backend_constructors_fail_closed_to_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
struct cio_backend *cio_file_open_undeclared(struct cio_ctx *ctx, struct cio_stream *st,
                                             struct cio_chunk *ch, int flags, size_t size,
                                             int *err);
struct cio_backend *cio_memfs_open_undeclared(struct cio_ctx *ctx, struct cio_stream *st,
                                              struct cio_chunk *ch, int flags, size_t size);

struct cio_chunk *cio_chunk_open_undeclared_file(struct cio_ctx *ctx, struct cio_stream *st,
                                                 int store_type, int flags, size_t size,
                                                 int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b_file = NULL;
    struct cio_backend *b_memfs = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b_file = cio_file_open_undeclared(ctx, st, ch, flags, size, err);
        if (!b_file) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_file;
        return ch;
    }
    else if (store_type == 2) {
        b_memfs = cio_memfs_open(ctx, st, ch, flags, size);
        if (!b_memfs) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_memfs;
        return ch;
    }

    cio_mem_free(ch);
    return NULL;
}

struct cio_chunk *cio_chunk_open_undeclared_memfs(struct cio_ctx *ctx, struct cio_stream *st,
                                                  int store_type, int flags, size_t size,
                                                  int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b_file = NULL;
    struct cio_backend *b_memfs = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b_file = cio_file_open_plain(ctx, st, ch, flags, size, err);
        if (!b_file) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_file;
        return ch;
    }
    else if (store_type == 2) {
        b_memfs = cio_memfs_open_undeclared(ctx, st, ch, flags, size);
        if (!b_memfs) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_memfs;
        return ch;
    }

    cio_mem_free(ch);
    return NULL;
}
"#;
    let file_summary = analyze(body, "cio_chunk_open_undeclared_file", &loaded);
    assert_eq!(
        file_summary.status,
        AnalysisStatus::Unknown,
        "undeclared cio_file_open backend must fail closed to Unknown: {:?}",
        file_summary.diagnostics
    );

    let memfs_summary = analyze(body, "cio_chunk_open_undeclared_memfs", &loaded);
    assert_eq!(
        memfs_summary.status,
        AnalysisStatus::Unknown,
        "undeclared cio_memfs_open backend must fail closed to Unknown: {:?}",
        memfs_summary.diagnostics
    );
}

#[test]
fn declared_backends_with_balanced_cleanup_certify_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
struct cio_chunk *cio_chunk_open_dispatched_safe(struct cio_ctx *ctx, struct cio_stream *st,
                                                 int store_type, int flags, size_t size,
                                                 int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b_file = NULL;
    struct cio_backend *b_memfs = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b_file = cio_file_open_plain(ctx, st, ch, flags, size, err);
        if (!b_file) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_file;
        return ch;
    }
    else if (store_type == 2) {
        b_memfs = cio_memfs_open(ctx, st, ch, flags, size);
        if (!b_memfs) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_memfs;
        return ch;
    }

    cio_mem_free(ch);
    return NULL;
}

struct cio_chunk *cio_chunk_open_published_file_safe(struct cio_ctx *ctx, struct cio_stream *st,
                                                     int store_type, int flags, size_t size,
                                                     int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b = cio_file_open(ctx, st, ch, flags, size, err);
    }
    if (!b) {
        cio_mem_free(ch);
        return NULL;
    }
    ch->backend = b;
    return ch;
}
"#;
    let dispatched = analyze(body, "cio_chunk_open_dispatched_safe", &loaded);
    assert_eq!(
        dispatched.status,
        AnalysisStatus::Safe,
        "declared multi-backend dispatch with balanced error-path cleanup must certify Safe: {:?}",
        dispatched.diagnostics
    );

    let published = analyze(body, "cio_chunk_open_published_file_safe", &loaded);
    assert_eq!(
        published.status,
        AnalysisStatus::Safe,
        "declared published-result cio_file_open with flat release on NULL must certify Safe: {:?}",
        published.diagnostics
    );
}

#[test]
fn published_result_misuse_shared_local_and_void_member_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
struct cio_chunk *cio_chunk_open_reads_backend_after_null(struct cio_ctx *ctx,
                                                          struct cio_stream *st,
                                                          int flags, size_t size, int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;
    b = cio_file_open(ctx, st, ch, flags, size, err);
    if (!b) {
        struct cio_backend *stale = ch->backend;
        int fd = stale->fd;
        cio_mem_free(ch);
        return fd ? NULL : NULL;
    }
    ch->backend = b;
    return ch;
}

struct cio_chunk *cio_chunk_open_closes_after_null(struct cio_ctx *ctx,
                                                   struct cio_stream *st,
                                                   int flags, size_t size, int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;
    b = cio_file_open(ctx, st, ch, flags, size, err);
    if (!b) {
        cio_file_close(ch);
        cio_mem_free(ch);
        return NULL;
    }
    ch->backend = b;
    return ch;
}

struct cio_chunk *cio_chunk_open_shared_backend_local(struct cio_ctx *ctx, struct cio_stream *st,
                                                      int store_type, int flags, size_t size,
                                                      int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *backend = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;
    if (store_type == 1) {
        backend = cio_file_open_plain(ctx, st, ch, flags, size, err);
    }
    else if (store_type == 2) {
        backend = cio_memfs_open(ctx, st, ch, flags, size);
    }
    if (!backend) {
        cio_mem_free(ch);
        return NULL;
    }
    ch->backend = backend;
    return ch;
}

struct cio_chunk_void *cio_chunk_open_void_backend_member(struct cio_ctx *ctx,
                                                          struct cio_stream *st,
                                                          int flags, size_t size, int *err)
{
    struct cio_chunk_void *ch;
    void *b = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk_void));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;
    b = cio_file_open_void(ctx, st, ch, flags, size, err);
    if (!b) {
        cio_mem_free(ch);
        return NULL;
    }
    ch->backend = b;
    return ch;
}
"#;
    let reads_after_null = analyze(body, "cio_chunk_open_reads_backend_after_null", &loaded);
    assert_eq!(
        reads_after_null.status,
        AnalysisStatus::Unknown,
        "reading ch->backend after NULL must stay Unknown: {:?}",
        reads_after_null.diagnostics
    );
    assert!(
        reads_after_null.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description } if description.contains(UNDECIDED)
        )),
        "expected {UNDECIDED} diagnostic on post-NULL member read, got: {:?}",
        reads_after_null.diagnostics
    );

    let closes_after_null = analyze(body, "cio_chunk_open_closes_after_null", &loaded);
    assert_eq!(
        closes_after_null.status,
        AnalysisStatus::Unknown,
        "calling cio_file_close after NULL must stay Unknown: {:?}",
        closes_after_null.diagnostics
    );
    assert!(
        closes_after_null.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description } if description.contains(UNDECIDED)
        )),
        "expected {UNDECIDED} diagnostic on post-NULL closer call, got: {:?}",
        closes_after_null.diagnostics
    );

    let shared_local = analyze(body, "cio_chunk_open_shared_backend_local", &loaded);
    assert_eq!(
        shared_local.status,
        AnalysisStatus::Unknown,
        "two constructors assigning one shared backend local (R15) must fail closed to Unknown: {:?}",
        shared_local.diagnostics
    );

    let void_member = analyze(body, "cio_chunk_open_void_backend_member", &loaded);
    assert_eq!(
        void_member.status,
        AnalysisStatus::Unknown,
        "storing owned backend into void *ch->backend must fail closed to Unknown: {:?}",
        void_member.diagnostics
    );
}

#[test]
fn declared_backends_missing_error_path_cleanup_reports_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
struct cio_chunk *cio_chunk_open_file_error_leak(struct cio_ctx *ctx, struct cio_stream *st,
                                                 int store_type, int flags, size_t size,
                                                 int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b_file = NULL;
    struct cio_backend *b_memfs = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b_file = cio_file_open_plain(ctx, st, ch, flags, size, err);
        if (!b_file) {
            return NULL;
        }
        ch->backend = b_file;
        return ch;
    }
    else if (store_type == 2) {
        b_memfs = cio_memfs_open(ctx, st, ch, flags, size);
        if (!b_memfs) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_memfs;
        return ch;
    }

    cio_mem_free(ch);
    return NULL;
}

struct cio_chunk *cio_chunk_open_memfs_error_leak(struct cio_ctx *ctx, struct cio_stream *st,
                                                  int store_type, int flags, size_t size,
                                                  int *err)
{
    struct cio_chunk *ch;
    struct cio_backend *b_file = NULL;
    struct cio_backend *b_memfs = NULL;
    ch = cio_mem_alloc(sizeof(struct cio_chunk));
    if (!ch) {
        return NULL;
    }
    ch->backend = NULL;

    if (store_type == 1) {
        b_file = cio_file_open_plain(ctx, st, ch, flags, size, err);
        if (!b_file) {
            cio_mem_free(ch);
            return NULL;
        }
        ch->backend = b_file;
        return ch;
    }
    else if (store_type == 2) {
        b_memfs = cio_memfs_open(ctx, st, ch, flags, size);
        if (!b_memfs) {
            return NULL;
        }
        ch->backend = b_memfs;
        return ch;
    }

    cio_mem_free(ch);
    return NULL;
}
"#;
    let file_leak = analyze(body, "cio_chunk_open_file_error_leak", &loaded);
    assert_eq!(
        file_leak.status,
        AnalysisStatus::Unsafe,
        "missing cio_mem_free(ch) on cio_file_open error arm must report Unsafe leak: {:?}",
        file_leak.diagnostics
    );
    assert!(
        file_leak
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on cio_chunk_open_file_error_leak, got: {:?}",
        file_leak.diagnostics
    );

    let memfs_leak = analyze(body, "cio_chunk_open_memfs_error_leak", &loaded);
    assert_eq!(
        memfs_leak.status,
        AnalysisStatus::Unsafe,
        "missing cio_mem_free(ch) on cio_memfs_open error arm must report Unsafe leak: {:?}",
        memfs_leak.diagnostics
    );
    assert!(
        memfs_leak
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on cio_chunk_open_memfs_error_leak, got: {:?}",
        memfs_leak.diagnostics
    );
}
