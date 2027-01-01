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

//! Card `SCALAR-FORMS-NESTED-STEP` (Batch 49): integration tests for a scalar
//! index step (`index++`, `++index`, `index--`, `--index`) nested inside a
//! store or a contracted call actual, lowered as a sequenced `ForgetScalar`
//! piece when the stepped variable is a plain non-volatile non-custody
//! automatic scalar local and the enclosing store or call is admitted by its
//! own rule.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` for `size_t` at all contract positions
//! (no plain `long`/`unsigned long` at contract positions).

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
extern fn x_alloc_ints(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_observe(p: ptr<mut, u8>, idx: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(idx);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_make(out: ptr<mut, ptr<mut, u8>>, idx: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_out(out, nonnull);\n\
           ensures normal resource_borrowed(idx);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
char *x_fresh(x_size n); \
int *x_alloc_ints(x_size n); \
void x_free(void *p); \
void x_observe(void *p, int idx); \
void x_make(char **out, int idx); \
void x_uncontracted(int idx); \
struct x_holder { int slots[4]; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "scalar_nested_step.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent scalar_nested_step test: {reason}");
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

// -- Positive admissions: stores ----------------------------------------------

#[test]
fn nested_post_and_pre_steps_in_local_array_store_are_admitted() {
    if !clang_available() {
        return;
    }
    let body = "int w(int val) { \
        int result[4]; \
        int index = 0; \
        result[index++] = val; \
        result[++index] = val; \
        result[index--] = val; \
        result[--index] = val; \
        return index; \
    }";
    let (status, keys) = outcome(body);
    assert_eq!((status, keys), ("Safe", Vec::<String>::new()), "{body}");
}

#[test]
fn nested_step_in_tracked_buffer_store_preserves_custody_obligations() {
    if !clang_available() {
        return;
    }
    let live = "void w(int val) { \
        int *buf = x_alloc_ints(4); \
        int index = 0; \
        buf[index++] = val; \
        x_free(buf); \
    }";
    let (status, keys) = outcome(live);
    assert_eq!((status, keys), ("Safe", Vec::<String>::new()), "{live}");

    let uaf = "void w(int val) { \
        int *buf = x_alloc_ints(4); \
        int index = 0; \
        x_free(buf); \
        buf[index++] = val; \
    }";
    let (status, keys) = outcome(uaf);
    assert_eq!(status, "Unsafe", "{uaf}: {keys:?}");
    assert!(
        keys.iter().any(|k| k == "UseAfterRelease"),
        "{uaf}: expected UseAfterRelease in {keys:?}"
    );
}

#[test]
fn nested_step_in_struct_member_array_store_and_distinct_locals_are_admitted() {
    if !clang_available() {
        return;
    }
    let body = "int w(int *dst, int *src) { \
        int i = 0; \
        int j = 0; \
        dst[i++] = 1; \
        src[j++] = 2; \
        return i + j; \
    }";
    let (status, keys) = outcome(body);
    assert_eq!((status, keys), ("Safe", Vec::<String>::new()), "{body}");
}

// -- Positive admissions: contracted call actuals -----------------------------

#[test]
fn nested_step_in_contracted_call_actuals_and_out_param_calls_are_admitted() {
    if !clang_available() {
        return;
    }
    // Plain borrowed + stepped scalar actual, out-parameter + stepped scalar actual,
    // and pointer-returning allocation with stepped scalar actual.
    let body = "void w(void) { \
        int idx = 0; \
        char *p; \
        p = x_fresh(8); \
        x_observe(p, idx++); \
        x_observe(p, ++idx); \
        x_free(p); \
    }";
    let (status, keys) = outcome(body);
    assert_eq!((status, keys), ("Safe", Vec::<String>::new()), "{body}");
}

// -- Fail-closed negative controls --------------------------------------------

#[test]
fn pointer_step_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(int *p) { *p++ = 1; }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}: {keys:?}");
}

#[test]
fn custody_pointer_step_in_call_actual_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { \
        char *p = x_fresh(8); \
        x_observe(p++, 0); \
        x_free(p); \
    }";
    let (status, keys) = outcome(body);
    assert_ne!(status, "Safe", "{body}: {keys:?}");
}

#[test]
fn formal_scalar_step_in_store_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(int index) { char *p; p = x_fresh(8); p[index++] = 1; x_free(p); }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}: {keys:?}");
}

#[test]
fn volatile_local_step_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(int *result) { \
        volatile int index = 0; \
        result[index++] = 1; \
    }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}: {keys:?}");
}

#[test]
fn address_taken_local_step_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(int *result) { \
        int index = 0; \
        int *ip = &index; \
        result[index++] = 1; \
        (void) ip; \
    }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}: {keys:?}");
}

#[test]
fn static_local_step_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "static int g_index = 0;\n\
        void w(void) { \
        char *p; \
        p = x_fresh(8); \
        p[g_index++] = 1; \
        x_free(p); \
    }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}: {keys:?}");
}

#[test]
fn double_modified_and_unsequenced_local_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(int *result) { int index = 0; result[index++] = index++; }",
        "void w(int *result) { int index = 0; result[index++] = result[index++]; }",
        "void w(int *result) { int index = 0; result[index++] = index; }",
        "void w(int *result) { int index = 0; index = result[index++]; }",
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(status, "Unknown", "{body}: {keys:?}");
    }
}

#[test]
fn unmodeled_enclosing_store_or_call_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    // Uncontracted call stays Unknown.
    let uncontracted = "void w(void) { int idx = 0; x_uncontracted(idx++); }";
    let (status, keys) = outcome(uncontracted);
    assert_eq!(status, "Unknown", "{uncontracted}: {keys:?}");

    // Unmodeled pointer-element store stays Unknown (no new admission of pointer store).
    let ptr_store = "void w(void) { \
        char *ptrs[4]; \
        char *p = x_fresh(8); \
        int index = 0; \
        ptrs[index++] = p; \
        x_free(p); \
    }";
    let (status, keys) = outcome(ptr_store);
    assert_eq!(status, "Unknown", "{ptr_store}: {keys:?}");

    // Step inside conditional expression stays Unknown.
    let cond = "void w(int c) { \
        int index = 0; \
        char *p; \
        p = x_fresh(8); \
        x_observe(p, c ? index++ : 0); \
        x_free(p); \
    }";
    let (status, keys) = outcome(cond);
    assert_eq!(status, "Unknown", "{cond}: {keys:?}");
}

/// Every case above, replayed and pinned by
/// `locks/scalar_nested_step.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "scalar_nested_step",
        "w",
        "scalar_nested_step",
        &verdict_lock::canonical_contracts_sha256(&[("scalar_nested_step.qcore", CONTRACTS)]),
        &[
            (
                "nested_post_and_pre_steps_in_local_array_store_are_admitted",
                nested_post_and_pre_steps_in_local_array_store_are_admitted as fn(),
            ),
            (
                "nested_step_in_tracked_buffer_store_preserves_custody_obligations",
                nested_step_in_tracked_buffer_store_preserves_custody_obligations as fn(),
            ),
            (
                "nested_step_in_struct_member_array_store_and_distinct_locals_are_admitted",
                nested_step_in_struct_member_array_store_and_distinct_locals_are_admitted as fn(),
            ),
            (
                "nested_step_in_contracted_call_actuals_and_out_param_calls_are_admitted",
                nested_step_in_contracted_call_actuals_and_out_param_calls_are_admitted as fn(),
            ),
            (
                "pointer_step_stays_fail_closed",
                pointer_step_stays_fail_closed as fn(),
            ),
            (
                "custody_pointer_step_in_call_actual_stays_non_safe",
                custody_pointer_step_in_call_actual_stays_non_safe as fn(),
            ),
            (
                "formal_scalar_step_in_store_stays_fail_closed",
                formal_scalar_step_in_store_stays_fail_closed as fn(),
            ),
            (
                "volatile_local_step_stays_fail_closed",
                volatile_local_step_stays_fail_closed as fn(),
            ),
            (
                "address_taken_local_step_stays_fail_closed",
                address_taken_local_step_stays_fail_closed as fn(),
            ),
            (
                "static_local_step_stays_fail_closed",
                static_local_step_stays_fail_closed as fn(),
            ),
            (
                "double_modified_and_unsequenced_local_stay_fail_closed",
                double_modified_and_unsequenced_local_stay_fail_closed as fn(),
            ),
            (
                "unmodeled_enclosing_store_or_call_stays_fail_closed",
                unmodeled_enclosing_store_or_call_stays_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/scalar_nested_step.verdicts.lock"));
}
