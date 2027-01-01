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

//! Card **SCALAR-FORMS-LOCAL-ADDRESS-POINTER**: integration tests for a
//! frame-local pointer initialized from the address of an automatic scalar
//! local (`T *_vp = &_uva; *_vp = _v;` / reading through `*_vp`), plus
//! fail-closed negative controls for every non-local, escaping,
//! custody-carrying, volatile, type-punned, or rebound case.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` and `unsigned long long`
//! (never plain `long`/`unsigned long` at contract positions) so fixtures read
//! identically on LP64 Linux and LLP64 Windows.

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
           ensures normal resource_return_none(); };\n\
extern fn x_sink(v: u64) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_take(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe typedefs: `__SIZE_TYPE__` for `size_t`, `unsigned long long` for
// 64-bit unsigned integer, `unsigned int` for enum.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
typedef unsigned long long x_u64; \
typedef unsigned int x_u32; \
char *x_fresh(x_size n); void x_free(void *p); \
struct x_rec { int count; int *slot; }; \
struct x_pair { int a; int b; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r); \
void x_sink(x_u64 v); void x_take(void *p); \
int g_scalar; int *g_ptr;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "scalar_local_address_pointer.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent scalar-local-address-pointer test: {reason}");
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

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys.as_slice()),
        ("Safe", &[][..]),
        "{label}\n{body}"
    );
}

fn assert_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{label}: got {status} {keys:?}\n{body}");
    assert!(
        !keys.is_empty(),
        "{label}: Unknown must carry a diagnostic\n{body}"
    );
}

fn assert_unsafe(label: &str, body: &str, expected_diag: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unsafe", "{label}: got {status} {keys:?}\n{body}");
    assert!(
        keys.iter().any(|k| k == expected_diag),
        "{label}: expected `{expected_diag}` in {keys:?}\n{body}"
    );
}

// ============================================================================
// Positive admissions
// ============================================================================

#[test]
fn macro_style_write_and_read_through_local_address_pointer_is_safe() {
    assert_safe(
        "rd_kafka_buf_read_* shape: `x_u64 _uva = 0; x_u64 *_vp = &_uva; *_vp = _v;`",
        "x_u64 w(x_u64 _v) { \
         x_u64 _uva = 0; \
         x_u64 *_vp = &_uva; \
         *_vp = _v; \
         return _uva; }",
    );
}

#[test]
fn reading_through_local_address_pointer_in_all_scalar_positions_is_safe() {
    assert_safe(
        "reads through `*_vp` in initializer, assignment, condition, call actual, and return",
        "x_u64 w(x_u64 _v) { \
         x_u64 _uva = 0; \
         x_u64 *_vp = &_uva; \
         *_vp = _v; \
         x_u64 a = *_vp; \
         x_u64 b = 0; \
         b = *_vp + a; \
         if (*_vp > 0) { x_sink(*_vp); } \
         return *_vp + b; }",
    );
}

#[test]
fn compound_assignment_and_step_through_local_address_pointer_is_safe() {
    assert_safe(
        "`*_vp += 1` and `(*_vp)++` lower to the target scalar place",
        "int w(int v) { \
         int _uva = v; \
         int *_vp = &_uva; \
         *_vp += 3; \
         (*_vp)++; \
         return *_vp; }",
    );
}

#[test]
fn const_qualified_local_address_pointers_are_safe() {
    assert_safe(
        "`const int *_vp = &_uva;` (read-only) and `int * const _cp = &_uva;` (mutable target)",
        "int w(int v) { \
         int _uva = v; \
         int * const _cp = &_uva; \
         *_cp = v + 1; \
         const int *_vp = &_uva; \
         return *_vp; }",
    );
}

#[test]
fn local_address_pointer_preserves_live_heap_custody() {
    assert_safe(
        "owned heap pointer survives `T *_vp = &_uva; *_vp = _v;` and is released cleanly",
        "x_u64 w(x_u64 _v) { \
         char *p = x_fresh(16); \
         x_u64 _uva = 0; \
         x_u64 *_vp = &_uva; \
         *_vp = _v; \
         x_free(p); \
         return *_vp; }",
    );
}

#[test]
fn local_address_pointer_in_do_while_block_with_cleanup_goto_is_safe() {
    assert_safe(
        "macro do-while block with `goto err` jumping outside `_vp`'s scope",
        "int w(x_u64 _v, int fail) { \
         char *p = x_fresh(8); \
         x_u64 out = 0; \
         do { \
             x_u64 _uva = 0; \
             x_u64 *_vp = &_uva; \
             if (fail) goto err; \
             *_vp = _v; \
             out = *_vp; \
         } while (0); \
         x_free(p); \
         return (int)out; \
     err: \
         x_free(p); \
         return -1; }",
    );
}

#[test]
fn parameter_scalar_target_is_safe() {
    assert_safe(
        "scalar formal parameter has automatic storage in the same frame",
        "int w(int param) { \
         int *_vp = &param; \
         *_vp = 7; \
         return *_vp; }",
    );
}

#[test]
fn heap_leak_and_use_after_release_are_still_detected() {
    assert_unsafe(
        "leaked heap resource is still Unsafe(Leak)",
        "x_u64 w(x_u64 _v) { \
         char *p = x_fresh(16); \
         x_u64 _uva = 0; \
         x_u64 *_vp = &_uva; \
         *_vp = _v; \
         return *_vp; }",
        "Leak",
    );
    assert_unsafe(
        "use-after-release on RHS `*_vp = r->count;` is still Unsafe(UseAfterRelease)",
        "int w(void) { \
         struct x_rec *r = x_record(); \
         x_record_free(r); \
         int _uva = 0; \
         int *_vp = &_uva; \
         *_vp = r->count; \
         return *_vp; }",
        "UseAfterRelease",
    );
    assert_unsafe(
        "use-after-release on LHS `r->count = *_vp;` is still Unsafe(UseAfterRelease)",
        "void w(void) { \
         struct x_rec *r = x_record(); \
         x_record_free(r); \
         int _uva = 5; \
         int *_vp = &_uva; \
         r->count = *_vp; }",
        "UseAfterRelease",
    );
}

// ============================================================================
// Fail-closed negative controls (MUST stay Unknown)
// ============================================================================

#[test]
fn reassigned_local_address_pointer_stays_unknown() {
    assert_unknown(
        "rebound to another local scalar",
        "int w(void) { \
         int a = 1; int b = 2; \
         int *_vp = &a; \
         _vp = &b; \
         *_vp = 3; \
         return a + b; }",
    );
    assert_unknown(
        "rebound to NULL",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         _vp = 0; \
         return a; }",
    );
    assert_unknown(
        "uninitialized then assigned",
        "int w(void) { \
         int a = 1; \
         int *_vp; \
         _vp = &a; \
         *_vp = 2; \
         return a; }",
    );
}

#[test]
fn pointer_arithmetic_and_subscripting_stay_unknown() {
    assert_unknown(
        "pointer increment `_vp++`",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         _vp++; \
         return a; }",
    );
    assert_unknown(
        "pointer offset deref `*(_vp + 0) = 2;`",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         *(_vp + 0) = 2; \
         return a; }",
    );
    assert_unknown(
        "subscript `_vp[0] = 2;`",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         _vp[0] = 2; \
         return a; }",
    );
}

#[test]
fn escaping_local_address_pointer_stays_unknown() {
    assert_unknown(
        "escape via return",
        "int *w(void) { \
         int a = 1; \
         int *_vp = &a; \
         return _vp; }",
    );
    assert_unknown(
        "escape via custody-taking call actual",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         x_take(_vp); \
         return a; }",
    );
    assert_unknown(
        "escape via store to global pointer",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         g_ptr = _vp; \
         return a; }",
    );
    assert_unknown(
        "escape via store to heap record member",
        "int w(void) { \
         struct x_rec *r = x_record(); \
         int a = 1; \
         int *_vp = &a; \
         r->slot = _vp; \
         x_record_free(r); \
         return a; }",
    );
    assert_unknown(
        "escape via copying into another local pointer",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         int *q = _vp; \
         *q = 2; \
         return a; }",
    );
    assert_unknown(
        "escape via taking address of `_vp` (`&_vp`)",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         int **pp = &_vp; \
         **pp = 2; \
         return a; }",
    );
    assert_unknown(
        "escape via `&(*_vp)`",
        "int w(void) { \
         int a = 1; \
         int *_vp = &a; \
         int *q = &(*_vp); \
         *q = 2; \
         return a; }",
    );
}

#[test]
fn volatile_and_non_local_targets_stay_unknown() {
    assert_unknown(
        "volatile scalar target",
        "int w(void) { \
         volatile int a = 1; \
         volatile int *_vp = &a; \
         *_vp = 2; \
         return (int)a; }",
    );
    assert_unknown(
        "volatile pointer local",
        "int w(void) { \
         int a = 1; \
         int * volatile _vp = &a; \
         *_vp = 2; \
         return a; }",
    );
    assert_unknown(
        "static local scalar target",
        "int w(void) { \
         static int a = 1; \
         int *_vp = &a; \
         *_vp = 2; \
         return a; }",
    );
    assert_unknown(
        "file-scope global scalar target",
        "int w(void) { \
         int *_vp = &g_scalar; \
         *_vp = 2; \
         return g_scalar; }",
    );
    assert_unknown(
        "static pointer local",
        "int w(void) { \
         int a = 1; \
         static int *_vp; \
         _vp = &a; \
         *_vp = 2; \
         return a; }",
    );
}

#[test]
fn custody_carrying_and_non_scalar_targets_stay_unknown() {
    assert_unknown(
        "pointer-to-owned-pointer (`char **_vp = &p;`)",
        "void w(void) { \
         char *p = x_fresh(8); \
         char **_vp = &p; \
         x_free(*_vp); }",
    );
    assert_unknown(
        "aggregate target (`struct x_pair *_vp = &st;`)",
        "int w(void) { \
         struct x_pair st; \
         struct x_pair *_vp = &st; \
         _vp->a = 1; \
         return st.a; }",
    );
    assert_unknown(
        "member address (`int *_vp = &st.a;`)",
        "int w(void) { \
         struct x_pair st; \
         st.a = 0; \
         int *_vp = &st.a; \
         *_vp = 1; \
         return st.a; }",
    );
}

#[test]
fn type_punning_and_const_stripping_casts_stay_unknown() {
    assert_unknown(
        "byte-view cast `char *_vp = (char *)&_uva;`",
        "int w(void) { \
         int _uva = 0; \
         char *_vp = (char *)&_uva; \
         *_vp = 1; \
         return _uva; }",
    );
    assert_unknown(
        "void pointer `void *_vp = &_uva;`",
        "int w(void) { \
         int _uva = 0; \
         void *_vp = &_uva; \
         return _uva; }",
    );
    assert_unknown(
        "const-stripping cast `int *_vp = (int *)&c;`",
        "int w(void) { \
         const int c = 1; \
         int *_vp = (int *)&c; \
         *_vp = 2; \
         return c; }",
    );
}

#[test]
fn goto_bypassing_initialization_and_shadowing_stay_unknown() {
    assert_unknown(
        "goto jumping past `int *_vp = &a;` to a label that dereferences `*_vp`",
        "int w(int c) { \
         int a = 1; \
         if (c) goto skip; \
         int *_vp = &a; \
     skip: \
         *_vp = 2; \
         return a; }",
    );
    assert_unknown(
        "shadowed pointer name in inner block",
        "int w(void) { \
         int a = 1; int b = 2; \
         int *_vp = &a; \
         { int *_vp = &b; *_vp = 3; } \
         *_vp = 4; \
         return a + b; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/scalar_local_address_pointer.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "scalar_local_address_pointer",
        "w",
        "scalar_local_address_pointer",
        &verdict_lock::canonical_contracts_sha256(&[(
            "scalar_local_address_pointer.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "macro_style_write_and_read_through_local_address_pointer_is_safe",
                macro_style_write_and_read_through_local_address_pointer_is_safe as fn(),
            ),
            (
                "reading_through_local_address_pointer_in_all_scalar_positions_is_safe",
                reading_through_local_address_pointer_in_all_scalar_positions_is_safe as fn(),
            ),
            (
                "compound_assignment_and_step_through_local_address_pointer_is_safe",
                compound_assignment_and_step_through_local_address_pointer_is_safe as fn(),
            ),
            (
                "const_qualified_local_address_pointers_are_safe",
                const_qualified_local_address_pointers_are_safe as fn(),
            ),
            (
                "local_address_pointer_preserves_live_heap_custody",
                local_address_pointer_preserves_live_heap_custody as fn(),
            ),
            (
                "local_address_pointer_in_do_while_block_with_cleanup_goto_is_safe",
                local_address_pointer_in_do_while_block_with_cleanup_goto_is_safe as fn(),
            ),
            (
                "parameter_scalar_target_is_safe",
                parameter_scalar_target_is_safe as fn(),
            ),
            (
                "heap_leak_and_use_after_release_are_still_detected",
                heap_leak_and_use_after_release_are_still_detected as fn(),
            ),
            (
                "reassigned_local_address_pointer_stays_unknown",
                reassigned_local_address_pointer_stays_unknown as fn(),
            ),
            (
                "pointer_arithmetic_and_subscripting_stay_unknown",
                pointer_arithmetic_and_subscripting_stay_unknown as fn(),
            ),
            (
                "escaping_local_address_pointer_stays_unknown",
                escaping_local_address_pointer_stays_unknown as fn(),
            ),
            (
                "volatile_and_non_local_targets_stay_unknown",
                volatile_and_non_local_targets_stay_unknown as fn(),
            ),
            (
                "custody_carrying_and_non_scalar_targets_stay_unknown",
                custody_carrying_and_non_scalar_targets_stay_unknown as fn(),
            ),
            (
                "type_punning_and_const_stripping_casts_stay_unknown",
                type_punning_and_const_stripping_casts_stay_unknown as fn(),
            ),
            (
                "goto_bypassing_initialization_and_shadowing_stay_unknown",
                goto_bypassing_initialization_and_shadowing_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/scalar_local_address_pointer.verdicts.lock"
    ));
}
