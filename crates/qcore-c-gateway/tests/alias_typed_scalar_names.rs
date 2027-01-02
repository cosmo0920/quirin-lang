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

//! Card `W47-ALIAS-TYPED-SCALAR-NAMES`:
//! scalar-typed names (`int`, `size_t`, `enum`, scalar `typedef`) must never be
//! confused with tracked pointer identities or admitted as pointer roots in
//! dereference or custody positions, while passing typed scalar locals and
//! formals to borrowed scalar parameters alongside live tracked pointers
//! certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Casting a scalar `size_t x` to `void *` and passing it to `q_free`
//!      (`q_free((void *)(__SIZE_TYPE__)x)` or `q_free((void *)x)`) stays
//!      non-`Safe` (`Unknown`).
//!   2. Dereferencing a scalar cast (`*(int *)(__SIZE_TYPE__)x`,
//!      `((struct S *)(__SIZE_TYPE__)x)->a`, `(*(struct S *)(__SIZE_TYPE__)x).a`)
//!      stays non-`Safe` (`Unknown`).
//!   3. Passing a scalar variable directly to a pointer-releasing contract
//!      (both ABI-mismatched pointer-releasing contract and unbound scalar
//!      releasing contract) stays non-`Safe` (`Unknown`).
//! - Positive controls:
//!   4. Passing typed scalar locals and formals (`int`, `__SIZE_TYPE__`,
//!   `typedef unsigned int my_flag_t`, and untagged `enum` constants) to
//!   borrowed scalar contracts (`r_sink_int`, `r_sink_size`, `r_sink_flag`)
//!   alongside `q_alloc()` / `q_free()` certifies `Safe` with certificate
//!   recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `unsigned int`
// typedef beside an untagged `enum`, no plain `long` at contract positions.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned int my_flag_t;
enum {
    FLAG_NONE = 0,
    FLAG_READY = 1
};
struct S {
    int a;
    int b;
};
void *q_alloc(void);
void q_free(void *p);
void q_release_scalar_mismatch(size_t x);
void q_release_scalar_handle(int x);
void r_sink_int(int n);
void r_sink_size(size_t n);
void r_sink_flag(my_flag_t f);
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

extern fn q_release_scalar_mismatch(x: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(x, nonnull);
    ensures normal resource_return_none();
};

extern fn q_release_scalar_handle(x: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(x, nonnull);
    ensures normal resource_return_none();
};

extern fn r_sink_int(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn r_sink_size(n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn r_sink_flag(f: u32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(f);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "alias_typed_scalar_names.qcore".to_owned(),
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
// 1. Negative fail-closed controls: scalar cast passed to `q_free`
// ---------------------------------------------------------------------------

#[test]
fn scalar_cast_to_void_ptr_passed_to_q_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(size_t x) { q_free((void *)(__SIZE_TYPE__)x); }",
        "void subject(size_t x) { q_free((void *)x); }",
        "void subject(int x) { q_free((void *)(__SIZE_TYPE__)x); }",
        "void subject(size_t x) { void *p = q_alloc(); q_free((void *)(__SIZE_TYPE__)x); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "casting scalar `x` to `void *` and passing to `q_free` must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: dereferencing a scalar cast
// ---------------------------------------------------------------------------

#[test]
fn dereferencing_scalar_cast_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(size_t x) { int v = *(int *)(__SIZE_TYPE__)x; r_sink_int(v); }",
        "void subject(size_t x) { int v = ((struct S *)(__SIZE_TYPE__)x)->a; r_sink_int(v); }",
        "void subject(size_t x) { int v = (*(struct S *)(__SIZE_TYPE__)x).a; r_sink_int(v); }",
        "void subject(size_t x) { void *p = q_alloc(); int v = ((struct S *)(__SIZE_TYPE__)x)->a; r_sink_int(v); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "dereferencing a scalar cast must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: scalar variable to pointer-releasing contract
// ---------------------------------------------------------------------------

#[test]
fn scalar_variable_to_releasing_contract_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // C parameter is `size_t` while contract expects `ptr<mut, u8>` with `resource_released`.
        "void subject(size_t x) { q_release_scalar_mismatch(x); }",
        "void subject(void) { size_t x = 42; q_release_scalar_mismatch(x); }",
        // Scalar local/formal passed to a releasing contract without any tracked acquisition.
        "void subject(int x) { q_release_scalar_handle(x); }",
        "void subject(void) { int x = 7; q_release_scalar_handle(x); }",
        "void subject(size_t x) { void *p = q_alloc(); q_release_scalar_mismatch(x); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "passing a scalar variable to a releasing contract must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive controls: typed scalar locals/formals to borrowed scalar contracts
//    alongside `q_alloc()` / `q_free()`
// ---------------------------------------------------------------------------

#[test]
fn typed_scalars_to_borrowed_scalar_contracts_alongside_alloc_free_certify_safe() {
    if !clang_available() {
        return;
    }
    // `run_custody` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        // Scalar formals (`int`, `__SIZE_TYPE__` via `size_t`, scalar typedef `my_flag_t`).
        "void subject(int n, size_t sz, my_flag_t fl) { void *p = q_alloc(); r_sink_int(n); r_sink_size(sz); r_sink_flag(fl); q_free(p); }",
        // Scalar locals initialized from integer and untagged-enum constants.
        "void subject(void) { int n = 3; size_t sz = 64; my_flag_t fl = FLAG_READY; void *p = q_alloc(); r_sink_int(n); r_sink_size(sz); r_sink_flag(fl); q_free(p); }",
        // Direct `__SIZE_TYPE__` formal spelling alongside `q_alloc()` / `q_free()`.
        "void subject(__SIZE_TYPE__ sz) { void *p = q_alloc(); r_sink_size(sz); q_free(p); }",
        // Mixed scalar formal and local alongside typed struct pointer allocation.
        "void subject(int n, my_flag_t fl) { struct S *p = q_alloc(); size_t sz = 16; r_sink_int(n); r_sink_size(sz); r_sink_flag(fl); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "passing typed scalar locals/formals to borrowed scalar contracts alongside q_alloc/q_free must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/alias_typed_scalar_names.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "alias_typed_scalar_names",
        "subject",
        "alias_typed_scalar_names",
        &verdict_lock::canonical_contracts_sha256(&[(
            "alias_typed_scalar_names.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "scalar_cast_to_void_ptr_passed_to_q_free_stays_non_safe",
                scalar_cast_to_void_ptr_passed_to_q_free_stays_non_safe as fn(),
            ),
            (
                "dereferencing_scalar_cast_stays_non_safe",
                dereferencing_scalar_cast_stays_non_safe as fn(),
            ),
            (
                "scalar_variable_to_releasing_contract_stays_non_safe",
                scalar_variable_to_releasing_contract_stays_non_safe as fn(),
            ),
            (
                "typed_scalars_to_borrowed_scalar_contracts_alongside_alloc_free_certify_safe",
                typed_scalars_to_borrowed_scalar_contracts_alongside_alloc_free_certify_safe
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/alias_typed_scalar_names.verdicts.lock"));
}
