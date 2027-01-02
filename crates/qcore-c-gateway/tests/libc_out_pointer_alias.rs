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

//! Card `W43-LIBC-OUT-POINTER-ALIAS`:
//! functions like `strtol(s, &endptr, 10)` that write an interior/alias pointer
//! through a pointer-to-pointer out-parameter (`char **endptr`) must stay
//! fail-closed when `endptr` is later passed to `q_free(endptr)` (interior
//! alias must never be freed) or when the call is uncontracted, while passing
//! `NULL` as `endptr` (`my_parse_borrowed(s, 0, 10)` with a borrowed contract)
//! or using `endptr` safely without freeing certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Uncontracted `my_strtol(s, &end, 10)` stays `Unknown` (never `Safe`).
//!   2. Passing `&end` to a contracted out-pointer-alias call
//!      (`my_parse_out_derived(s, &end, 10)` with `resource_out_derived`) and
//!      then calling `q_free(end)` stays non-`Safe`.
//!   3. Passing `&p` (a live `q_alloc()` pointer) to an uncontracted
//!      out-pointer call before `q_free(p)` stays non-`Safe`.
//!   4. Passing `&p` (a live `q_alloc()` pointer) to a contracted
//!      `resource_out_derived` call (overwriting a tracked slot) or passing
//!      `0` to a `nonnull` `resource_out_derived` slot stays non-`Safe`.
//! - Positive controls:
//!   5. Clean borrowed parse (`my_parse_borrowed(s, 0, 10)` with contracted
//!   `Borrowed`) on a live `q_alloc()` buffer followed by `q_free(s)`
//!   certifies `Safe` with certificate recheck.
//!   6. Contracted `resource_out_derived(endptr, nptr, nullable)` with `NULL`
//!   or with `&end` used safely without freeing `end` before `q_free(s)`
//!   certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, `__INT64_TYPE__`, no plain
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

// LLP64-safe C declarations: `__SIZE_TYPE__` and `__INT64_TYPE__`, no plain
// `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
__INT64_TYPE__ my_strtol(const char *s, char **endptr, int base);
void my_uncontracted_out(void **out);
__INT64_TYPE__ my_parse_out_derived(const char *s, char **endptr, int base);
__INT64_TYPE__ my_parse_out_derived_nonnull(const char *s, char **endptr, int base);
__INT64_TYPE__ my_parse_borrowed(const char *s, char **endptr, int base);
void r_sink_i64(__INT64_TYPE__ v);
void r_sink_ptr(const char *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn my_parse_out_derived(s: ptr<const, u8>, endptr: ptr<mut, ptr<mut, u8>>, base: i32) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endptr);
    ensures normal resource_written(endptr);
    ensures normal resource_borrowed(base);
    ensures normal resource_out_derived(endptr, s, nullable);
    ensures normal resource_return_none();
};

extern fn my_parse_out_derived_nonnull(s: ptr<const, u8>, endptr: ptr<mut, ptr<mut, u8>>, base: i32) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endptr);
    ensures normal resource_written(endptr);
    ensures normal resource_borrowed(base);
    ensures normal resource_out_derived(endptr, s, nonnull);
    ensures normal resource_return_none();
};

extern fn my_parse_borrowed(s: ptr<const, u8>, endptr: ptr<mut, ptr<mut, u8>>, base: i32) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endptr);
    ensures normal resource_borrowed(base);
    ensures normal resource_return_none();
};

extern fn r_sink_i64(v: i64) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn r_sink_ptr(p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "libc_out_pointer_alias.qcore".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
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
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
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
// 1. Negative fail-closed controls: uncontracted `my_strtol(s, &end, 10)`
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_strtol_with_endptr_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { char *s = q_alloc(); char *end = 0; __INT64_TYPE__ v = my_strtol(s, &end, 10); r_sink_i64(v); q_free(s); }",
        "void subject(const char *s) { char *end = 0; __INT64_TYPE__ v = my_strtol(s, &end, 10); r_sink_i64(v); }",
        "void subject(void) { char *s = q_alloc(); __INT64_TYPE__ v = my_strtol(s, 0, 10); r_sink_i64(v); q_free(s); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "uncontracted `my_strtol` must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: freeing an out-pointer-alias (`q_free(end)`)
// ---------------------------------------------------------------------------

#[test]
fn out_pointer_alias_freed_via_q_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { char *s = q_alloc(); char *end = 0; __INT64_TYPE__ v = my_parse_out_derived(s, &end, 10); r_sink_i64(v); q_free(end); q_free(s); }",
        "void subject(void) { char *s = q_alloc(); char *end = 0; __INT64_TYPE__ v = my_parse_out_derived(s, &end, 10); r_sink_i64(v); q_free(end); }",
        "void subject(const char *s) { char *end = 0; __INT64_TYPE__ v = my_parse_out_derived(s, &end, 10); r_sink_i64(v); q_free(end); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "freeing an interior/alias pointer written through `endptr` must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: live `q_alloc()` pointer address passed
//    to an uncontracted out-pointer call before `q_free(p)`
// ---------------------------------------------------------------------------

#[test]
fn live_pointer_address_to_uncontracted_out_call_before_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p = q_alloc(); my_uncontracted_out(&p); q_free(p); }",
        "void subject(void) { char *s = q_alloc(); char *p = q_alloc(); __INT64_TYPE__ v = my_strtol(s, &p, 10); r_sink_i64(v); q_free(p); q_free(s); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "passing `&p` of a live `q_alloc()` pointer to an uncontracted out-pointer call before `q_free(p)` must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed controls: contracted `resource_out_derived`
//    overwriting a live tracked slot or violating `nonnull`
// ---------------------------------------------------------------------------

#[test]
fn contracted_out_derived_overwriting_live_slot_or_null_nonnull_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Overwriting a live `q_alloc()` pointer via `resource_out_derived` must refuse.
        "void subject(void) { char *s = q_alloc(); char *p = q_alloc(); __INT64_TYPE__ v = my_parse_out_derived(s, &p, 10); r_sink_i64(v); q_free(p); q_free(s); }",
        // Passing NULL to a `nonnull` `resource_out_derived` slot must refuse.
        "void subject(void) { char *s = q_alloc(); __INT64_TYPE__ v = my_parse_out_derived_nonnull(s, 0, 10); r_sink_i64(v); q_free(s); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "contracted `resource_out_derived` overwriting a live slot or violating `nonnull` must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive controls: clean borrowed parse with NULL `endptr` and safe
//    `resource_out_derived` usage without freeing `endptr`
// ---------------------------------------------------------------------------

#[test]
fn borrowed_parse_and_safe_out_derived_use_certify_safe() {
    if !clang_available() {
        return;
    }
    // `run_custody` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        // Clean borrowed parse with NULL `endptr` on a live `q_alloc()` buffer.
        "void subject(void) { char *s = q_alloc(); __INT64_TYPE__ v = my_parse_borrowed(s, 0, 10); r_sink_i64(v); q_free(s); }",
        // Nullable `resource_out_derived` with NULL `endptr` on a live `q_alloc()` buffer.
        "void subject(void) { char *s = q_alloc(); __INT64_TYPE__ v = my_parse_out_derived(s, 0, 10); r_sink_i64(v); q_free(s); }",
        // `resource_out_derived` binding `&end`, used safely without freeing `end`, then `q_free(s)`.
        "void subject(void) { char *s = q_alloc(); char *end = 0; __INT64_TYPE__ v = my_parse_out_derived(s, &end, 10); r_sink_i64(v); r_sink_ptr(end); q_free(s); }",
        // `resource_out_derived` binding `&end`, never freed, then `q_free(s)`.
        "void subject(void) { char *s = q_alloc(); char *end = 0; __INT64_TYPE__ v = my_parse_out_derived(s, &end, 10); r_sink_i64(v); q_free(s); }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "clean borrowed parse or safe `resource_out_derived` usage without freeing `end` must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/libc_out_pointer_alias.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "libc_out_pointer_alias",
        "subject",
        "libc_out_pointer_alias",
        &verdict_lock::canonical_contracts_sha256(&[(
            "libc_out_pointer_alias.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_strtol_with_endptr_stays_unknown",
                uncontracted_strtol_with_endptr_stays_unknown as fn(),
            ),
            (
                "out_pointer_alias_freed_via_q_free_stays_non_safe",
                out_pointer_alias_freed_via_q_free_stays_non_safe as fn(),
            ),
            (
                "live_pointer_address_to_uncontracted_out_call_before_free_stays_non_safe",
                live_pointer_address_to_uncontracted_out_call_before_free_stays_non_safe as fn(),
            ),
            (
                "contracted_out_derived_overwriting_live_slot_or_null_nonnull_stays_non_safe",
                contracted_out_derived_overwriting_live_slot_or_null_nonnull_stays_non_safe
                    as fn(),
            ),
            (
                "borrowed_parse_and_safe_out_derived_use_certify_safe",
                borrowed_parse_and_safe_out_derived_use_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/libc_out_pointer_alias.verdicts.lock"));
}
