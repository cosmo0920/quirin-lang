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

//! Card **SCALAR-FORMS-ADDRESS-DEREF-PLACE**: C11 6.5.3.2p3 `*(&X)` read as
//! the named object `X` with `X`'s own class, never as a pointer dereference.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, `int`, `unsigned int`,
//! `long long`; no hosted headers, no plain `long` at contract positions).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, no plain `long` at
// contract positions, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
typedef int x_i32; \
typedef unsigned int x_u32; \
char *x_fresh(x_size n); \
void x_free(void *p); \
struct x_rec { int count; struct x_rec *next; }; \
struct x_rec *x_record(void); \
void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "address_deref_place.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent address-deref-place test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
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

fn outcome(body: &str) -> (&'static str, Vec<String>) {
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
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys),
        ("Safe", Vec::<String>::new()),
        "{label}\n{body}"
    );
}

fn expect_not_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_ne!(
        status, "Safe",
        "{label} must stay refused / non-Safe (got keys={keys:?})\n{body}"
    );
}

fn expect_status(label: &str, body: &str, expected: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        status, expected,
        "{label} expected {expected} (got {status}, keys={keys:?})\n{body}"
    );
}

// -- Positive controls: C11 6.5.3.2p3 `*(&X)` as named scalar object `X` -----

#[test]
fn deref_address_of_scalar_local_is_admitted() {
    expect_safe(
        "rd_kafka_buf_read_arraycnt pattern: `*(&TopicsCnt) = (x_i32)_uva - 1;`",
        "int w(x_u32 _uva) { x_i32 TopicsCnt = 0; *(&TopicsCnt) = (x_i32)_uva - 1; \
         return TopicsCnt; }",
    );
}

#[test]
fn parenthesised_deref_address_of_scalar_local_is_admitted() {
    expect_safe(
        "`(*(&cnt)) = val;` and `*(&(cnt)) = val;`",
        "int w(int val) { int cnt = 0; (*(&cnt)) = val; *(&(cnt)) = val + 1; return cnt; }",
    );
}

#[test]
fn unparenthesised_star_amp_scalar_local_is_admitted() {
    expect_safe(
        "`*&cnt = val;`",
        "int w(int val) { int cnt = 0; *&cnt = val; return cnt; }",
    );
}

#[test]
fn nested_deref_address_of_scalar_local_is_admitted() {
    expect_safe(
        "`*(&(*(&cnt))) = val;`",
        "int w(int val) { int cnt = 0; *(&(*(&cnt))) = val; return cnt; }",
    );
}

#[test]
fn qualifier_only_cast_on_address_deref_is_admitted() {
    expect_safe(
        "qualifier-only pointer conversion `*(int * restrict)(&cnt) = val;` and `*(const int *)(&cnt)`",
        "int w(int val) { int cnt = 0; *(int * restrict)(&cnt) = val; \
         int out = *(const int *)(&cnt); return out; }",
    );
}

#[test]
fn address_deref_in_step_compound_and_sizeof_assignment_is_admitted() {
    expect_safe(
        "rule 41 forms: `(*(&cnt))++;`, `*(&cnt) += 2;`, and `*(&cnt) = (int) sizeof(cnt);`",
        "int w(void) { int cnt = 0; (*(&cnt))++; *(&cnt) += 2; \
         *(&cnt) = (int) sizeof(cnt); return cnt; }",
    );
}

#[test]
fn address_deref_preserves_rhs_pointer_obligations() {
    expect_safe(
        "`*(&cnt) = r->count;` with live record `r`",
        "int w(void) { int cnt = 0; struct x_rec *r = x_record(); \
         *(&cnt) = r->count; x_record_free(r); return cnt; }",
    );
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(
        "int w(void) { int cnt = 0; struct x_rec *r = x_record(); \
         x_record_free(r); *(&cnt) = r->count; return cnt; }",
    );
    assert_eq!(status, "Unsafe", "RHS use-after-release must still fire");
    assert!(
        keys.iter().any(|k| k == "UseAfterRelease"),
        "expected UseAfterRelease in {keys:?}"
    );
}

// -- Negative controls: fail-closed refusals ---------------------------------

#[test]
fn pointer_arithmetic_inside_deref_is_refused() {
    expect_status(
        "`*(&x + 1) = 42;` (pointer arithmetic inside `*`) must be refused",
        "int w(void) { int x = 0; *(&x + 1) = 42; return x; }",
        "Unknown",
    );
    expect_status(
        "`*(&x + 0) = 42;` (pointer arithmetic inside `*`, even +0) must be refused",
        "int w(void) { int x = 0; *(&x + 0) = 42; return x; }",
        "Unknown",
    );
}

#[test]
fn type_punning_cast_between_star_and_amp_is_refused() {
    expect_status(
        "`*(int *)(&u) = 42;` (unsigned int -> int punning) must be refused",
        "int w(void) { unsigned int u = 0; *(int *)(&u) = 42; return (int) u; }",
        "Unknown",
    );
    expect_status(
        "`*(int *)(&big) = 42;` (long long -> int punning) must be refused",
        "int w(void) { long long big = 0; *(int *)(&big) = 42; return (int) big; }",
        "Unknown",
    );
    expect_status(
        "`*(char *)(&x) = 1;` (byte-view cast) must be refused",
        "int w(void) { int x = 0; *(char *)(&x) = 1; return x; }",
        "Unknown",
    );
}

#[test]
fn volatile_and_const_stripping_casts_are_refused() {
    expect_status(
        "`*(volatile int *)(&x) = 1;` (adding volatile) must be refused",
        "int w(void) { int x = 0; *(volatile int *)(&x) = 1; return x; }",
        "Unknown",
    );
    expect_status(
        "`*(int *)(&v) = 1;` (stripping volatile) must be refused",
        "int w(void) { volatile int v = 0; *(int *)(&v) = 1; return v; }",
        "Unknown",
    );
    expect_status(
        "`*(&v) = 1;` (volatile object keeps its Volatile class) must be refused",
        "int w(void) { volatile int v = 0; *(&v) = 1; return v; }",
        "Unknown",
    );
    expect_status(
        "`*(int *)(&c) = 1;` (casting away const) must be refused",
        "int w(void) { const int c = 0; *(int *)(&c) = 1; return c; }",
        "Unknown",
    );
}

#[test]
fn static_global_and_shadowed_objects_keep_their_class_refusal() {
    expect_status(
        "`*(&s) = 1;` on static local must stay refused",
        "int w(void) { static int s = 0; *(&s) = 1; return s; }",
        "Unknown",
    );
    expect_status(
        "`*(&g) = 1;` on file-scope global must stay refused",
        "int g = 0; int w(void) { *(&g) = 1; return g; }",
        "Unknown",
    );
    expect_status(
        "`*(&k) = 1;` on shadowed name must stay refused",
        "int w(void) { int k = 0; *(&k) = 1; { char *k = 0; (void) k; } return k; }",
        "Unknown",
    );
}

#[test]
fn pointer_object_through_address_deref_is_never_a_scalar_store() {
    expect_not_safe(
        "`*(&ptr) = x_fresh(8);` must NOT be treated as a custody-free scalar store",
        "void w(void) { char *ptr = 0; *(&ptr) = x_fresh(8); x_free(ptr); }",
    );
    expect_not_safe(
        "`*(&ptr) = 0;` on an owned pointer must NOT hide custody/leak",
        "void w(void) { char *ptr = x_fresh(8); *(&ptr) = 0; }",
    );
}

#[test]
fn bare_pointer_dereference_is_not_rewritten() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(
        "void w(void) { int *p = (int *) x_fresh(sizeof(int)); \
         x_free(p); *(p) = 42; }",
    );
    assert_eq!(
        status, "Unsafe",
        "`*(p) = 42;` after release must remain a real pointer dereference (keys={keys:?})"
    );
    assert!(
        keys.iter().any(|k| k == "UseAfterRelease"),
        "expected UseAfterRelease in {keys:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/address_deref_place.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "address_deref_place",
        "w",
        "address_deref_place",
        &verdict_lock::canonical_contracts_sha256(&[("address_deref_place.qv", CONTRACTS)]),
        &[
            (
                "deref_address_of_scalar_local_is_admitted",
                deref_address_of_scalar_local_is_admitted as fn(),
            ),
            (
                "parenthesised_deref_address_of_scalar_local_is_admitted",
                parenthesised_deref_address_of_scalar_local_is_admitted as fn(),
            ),
            (
                "unparenthesised_star_amp_scalar_local_is_admitted",
                unparenthesised_star_amp_scalar_local_is_admitted as fn(),
            ),
            (
                "nested_deref_address_of_scalar_local_is_admitted",
                nested_deref_address_of_scalar_local_is_admitted as fn(),
            ),
            (
                "qualifier_only_cast_on_address_deref_is_admitted",
                qualifier_only_cast_on_address_deref_is_admitted as fn(),
            ),
            (
                "address_deref_in_step_compound_and_sizeof_assignment_is_admitted",
                address_deref_in_step_compound_and_sizeof_assignment_is_admitted as fn(),
            ),
            (
                "address_deref_preserves_rhs_pointer_obligations",
                address_deref_preserves_rhs_pointer_obligations as fn(),
            ),
            (
                "pointer_arithmetic_inside_deref_is_refused",
                pointer_arithmetic_inside_deref_is_refused as fn(),
            ),
            (
                "type_punning_cast_between_star_and_amp_is_refused",
                type_punning_cast_between_star_and_amp_is_refused as fn(),
            ),
            (
                "volatile_and_const_stripping_casts_are_refused",
                volatile_and_const_stripping_casts_are_refused as fn(),
            ),
            (
                "static_global_and_shadowed_objects_keep_their_class_refusal",
                static_global_and_shadowed_objects_keep_their_class_refusal as fn(),
            ),
            (
                "pointer_object_through_address_deref_is_never_a_scalar_store",
                pointer_object_through_address_deref_is_never_a_scalar_store as fn(),
            ),
            (
                "bare_pointer_dereference_is_not_rewritten",
                bare_pointer_dereference_is_not_rewritten as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/address_deref_place.verdicts.lock"));
}
