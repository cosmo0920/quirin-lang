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

//! Card **CG26-POINTER-VA-ARG** — gateway rule 12c (`VA-LOOP-AND-POINTER-ARG`)
//! and variadic derived-summary withholding:
//!
//! 1. `T *x = va_arg(L, T *)` into an automatic local produces a never-owned
//!    derived binding (`LegacyInstruction::VaArgPointer`), admitted for null
//!    tests and `Borrowed` reads and refused fail-closed for release, return,
//!    and struct-member store.
//! 2. A locally defined variadic function's derived summary does not
//!    synthesize `resource_variadic_borrowed_tail(...)`, so a caller invoking
//!    an undeclared local variadic helper stays fail-closed (non-`Safe`).
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) so every
//! contract position reads identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_observe(p: ptr<const, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows;
// no plain `long` and no `typedef enum`.
const DECLARATIONS: &str = "\
#include <stdarg.h>\n\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void x_observe(const char *p);\n\
struct x_holder { const char *slot; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_va_arg_boundary.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent pointer va_arg boundary test: {reason}");
            false
        }
    }
}

fn analyze_fn(entry: &str, body: &str) -> UnrestrictedLegacyResult {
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

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze_fn("w", body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for `{label}`, got {other:?}\n{body}"),
    }
}

fn assert_not_safe(label: &str, entry: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze_fn(entry, body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe (fail-closed) for `{label}`, got {result:?}\n{body}"
    );
}

// -- Positive: never-owned pointer va_arg tested and read at Borrowed ---------

#[test]
fn pointer_va_arg_tested_and_observed_borrowed_is_safe() {
    assert_safe(
        "const char *s = va_arg(...) tested and passed to Borrowed observer",
        "void w(int n, ...) { va_list ap; va_start(ap, n); \
         const char *s = va_arg(ap, const char *); \
         if (s) { x_observe(s); } \
         va_end(ap); }",
    );
}

#[test]
fn pointer_va_arg_loop_observed_borrowed_is_safe() {
    assert_safe(
        "while ((s = va_arg(...))) observed at Borrowed position",
        "void w(int n, ...) { va_list ap; const char *s; va_start(ap, n); \
         while ((s = va_arg(ap, const char *))) { x_observe(s); } \
         va_end(ap); }",
    );
}

#[test]
fn pointer_va_arg_beside_owned_allocation_is_safe() {
    assert_safe(
        "pointer va_arg alongside balanced owned allocation",
        "void w(__SIZE_TYPE__ n, ...) { va_list ap; void *buf = x_alloc(n); \
         if (!buf) { return; } \
         va_start(ap, n); \
         const char *s = va_arg(ap, const char *); \
         if (s) { x_observe(s); } \
         va_end(ap); \
         x_free(buf); }",
    );
}

// -- Negative fail-closed: release, return, struct store, undeclared caller ---

#[test]
fn releasing_pointer_va_arg_is_not_safe() {
    assert_not_safe(
        "x_free(p) on va_arg pointer",
        "w",
        "void w(int n, ...) { va_list ap; va_start(ap, n); \
         void *p = va_arg(ap, void *); \
         va_end(ap); \
         x_free(p); }",
    );
}

#[test]
fn releasing_pointer_va_arg_after_null_test_is_not_safe() {
    assert_not_safe(
        "if (p) x_free(p) on va_arg pointer",
        "w",
        "void w(int n, ...) { va_list ap; va_start(ap, n); \
         void *p = va_arg(ap, void *); \
         va_end(ap); \
         if (p) { x_free(p); } }",
    );
}

#[test]
fn returning_pointer_va_arg_is_not_safe() {
    assert_not_safe(
        "return p on va_arg pointer",
        "w",
        "void *w(int n, ...) { va_list ap; va_start(ap, n); \
         void *p = va_arg(ap, void *); \
         va_end(ap); \
         return p; }",
    );
}

#[test]
fn storing_pointer_va_arg_into_struct_member_is_not_safe() {
    assert_not_safe(
        "h->slot = p storing va_arg pointer into struct",
        "w",
        "void w(struct x_holder *h, int n, ...) { va_list ap; va_start(ap, n); \
         const char *p = va_arg(ap, const char *); \
         h->slot = p; \
         va_end(ap); }",
    );
}

#[test]
fn caller_of_undeclared_local_variadic_helper_with_owned_arg_is_not_safe() {
    assert_not_safe(
        "caller passing owned pointer to locally defined variadic helper without explicit contract",
        "caller",
        "static void local_var_helper(int n, ...) { va_list ap; va_start(ap, n); \
         const char *s = va_arg(ap, const char *); \
         if (s) { x_observe(s); } \
         va_end(ap); }\n\
         void caller(__SIZE_TYPE__ n) { void *p = x_alloc(n); \
         if (!p) { return; } \
         local_var_helper(1, p); \
         x_free(p); }",
    );
}

#[test]
fn caller_of_undeclared_local_variadic_helper_with_freed_arg_is_not_safe() {
    assert_not_safe(
        "caller passing freed pointer to locally defined variadic helper without explicit contract",
        "caller",
        "static void local_var_helper(int n, ...) { va_list ap; va_start(ap, n); \
         const char *s = va_arg(ap, const char *); \
         if (s) { x_observe(s); } \
         va_end(ap); }\n\
         void caller(__SIZE_TYPE__ n) { void *p = x_alloc(n); \
         if (!p) { return; } \
         x_free(p); \
         local_var_helper(1, p); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/pointer_va_arg_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "pointer_va_arg_boundary",
        "per-case",
        "pointer_va_arg_boundary",
        &verdict_lock::canonical_contracts_sha256(&[("pointer_va_arg_boundary.qcore", CONTRACTS)]),
        &[
            (
                "pointer_va_arg_tested_and_observed_borrowed_is_safe",
                pointer_va_arg_tested_and_observed_borrowed_is_safe as fn(),
            ),
            (
                "pointer_va_arg_loop_observed_borrowed_is_safe",
                pointer_va_arg_loop_observed_borrowed_is_safe as fn(),
            ),
            (
                "pointer_va_arg_beside_owned_allocation_is_safe",
                pointer_va_arg_beside_owned_allocation_is_safe as fn(),
            ),
            (
                "releasing_pointer_va_arg_is_not_safe",
                releasing_pointer_va_arg_is_not_safe as fn(),
            ),
            (
                "releasing_pointer_va_arg_after_null_test_is_not_safe",
                releasing_pointer_va_arg_after_null_test_is_not_safe as fn(),
            ),
            (
                "returning_pointer_va_arg_is_not_safe",
                returning_pointer_va_arg_is_not_safe as fn(),
            ),
            (
                "storing_pointer_va_arg_into_struct_member_is_not_safe",
                storing_pointer_va_arg_into_struct_member_is_not_safe as fn(),
            ),
            (
                "caller_of_undeclared_local_variadic_helper_with_owned_arg_is_not_safe",
                caller_of_undeclared_local_variadic_helper_with_owned_arg_is_not_safe as fn(),
            ),
            (
                "caller_of_undeclared_local_variadic_helper_with_freed_arg_is_not_safe",
                caller_of_undeclared_local_variadic_helper_with_freed_arg_is_not_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/pointer_va_arg_boundary.verdicts.lock"));
}
