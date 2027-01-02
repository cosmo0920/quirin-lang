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

//! Card OUT-SLOT-CALL-WRITE-FRESH-ACTUAL (gateway rules 11r(8)/11r(9)).
//!
//! Standalone conformance suite for passing a local pointer to a body-allocated
//! object as a call actual around a bound sanctioned out-slot `*out`:
//!
//! * **Negative fail-closed controls**: when an out-slot `*out` is already
//!   bound, passing a fresh body-allocated local pointer to an uncontracted
//!   call, to a contracted non-releasing (`Borrowed`) writing call
//!   (`x_memcpy`, `x_memset`, `x_obj_use`), or passing an unclean fresh local
//!   (constructed with a caller pointer or copied) to a release call poisons
//!   the bound out-slot. The analysis stays non-`Safe` (`Unknown`) and
//!   publishes no out-slot summary for the callee.
//! * **Positive controls**: passing a fresh body-allocated object to a
//!   contracted `Borrowed` initializer (`x_memcpy`, `x_memset`) *before*
//!   storing into `*out` leaves `*out` unwritten during the call and certifies
//!   `Safe` with a validatable safety certificate; likewise, a clean fresh
//!   local initialized before `*out = data` and released after `*out = data`
//!   certifies `Safe` under rule 11r(9).
//!
//! All C fixtures are strictly LLP64-safe: `__SIZE_TYPE__` is used at every
//! `usize` contract position, with no plain `long`/`unsigned long` and no
//! `typedef enum`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_memcpy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_memset(d: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_obj_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_obj_new_in(q: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(q);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_obj_use(o: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(o);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_obj_destroy(o: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(o, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void *x_memcpy(void *d, const void *s, __SIZE_TYPE__ n);\n\
void *x_memset(void *d, int c, __SIZE_TYPE__ n);\n\
void x_uncontracted_write(void *p);\n\
struct x_obj { char *p; int n; };\n\
struct x_obj *x_obj_new(void);\n\
struct x_obj *x_obj_new_in(char *q);\n\
void x_obj_use(struct x_obj *o);\n\
void x_obj_destroy(struct x_obj *o);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_call_write_fresh_actual.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent OUT-SLOT-CALL-WRITE-FRESH-ACTUAL test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected program summary, got: {other:?}"),
    }
}

fn diagnostic_keys(summary: &LegacyProgramSummary, function: &str) -> Vec<String> {
    let mut keys = summary.functions[function]
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => {
                format!("unknown_alias:{variable}")
            }
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    keys
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("{label}: expected Safe, got {result:?}");
    };
    check_legacy_safety_certificate(certificate)
        .unwrap_or_else(|error| panic!("{label}: Safe certificate failed recheck: {error:?}"));
    for name in ["r", "w"] {
        let function = &certificate.summary.functions[name];
        assert_eq!(
            format!("{:?}", function.status),
            "Safe",
            "{label}: expected `{name}` Safe, diagnostics={:?}",
            function.diagnostics
        );
        assert!(
            function.diagnostics.is_empty(),
            "{label}: expected no diagnostics for `{name}`, got {:?}",
            function.diagnostics
        );
    }
}

fn assert_fail_closed_no_out_summary(label: &str, body: &str, extra_r_diag: Option<&str>) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: expected non-Safe fail-closed result"
    );
    let prog = summary(&result);
    assert_eq!(
        format!("{:?}", prog.functions["r"].status),
        "Unknown",
        "{label}: expected `r` Unknown"
    );
    assert_eq!(
        format!("{:?}", prog.functions["w"].status),
        "Unknown",
        "{label}: expected `w` Unknown"
    );

    let r_diags = diagnostic_keys(prog, "r");
    assert!(
        r_diags.iter().any(
            |diag| diag == "unsupported:store through `*out` without an out-parameter contract"
        ),
        "{label}: expected `r` to refuse `*out` without publishing an out-slot summary, got {r_diags:?}"
    );
    if let Some(expected_diag) = extra_r_diag {
        assert!(
            r_diags.iter().any(|diag| diag == expected_diag),
            "{label}: expected `r` diagnostic `{expected_diag}`, got {r_diags:?}"
        );
    }

    let w_diags = diagnostic_keys(prog, "w");
    assert!(
        w_diags
            .iter()
            .any(|diag| diag == "unsupported:call to uncontracted function `r` in branch condition"),
        "{label}: expected `w` to observe no published out-slot summary for `r`, got {w_diags:?}"
    );
}

// -- Positive controls: contracted borrowed init before `*out = data;` --------

#[test]
fn borrowed_memcpy_into_fresh_buffer_before_out_store_certifies_safe() {
    assert_safe(
        "contracted borrowed x_memcpy(data, src, 4) before *out = data",
        "static int r(char **out, const char *src) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             x_memcpy(data, src, 4);\n\
             *out = data;\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             const char src[4] = {1, 2, 3, 4};\n\
             if (r(&b, src) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn borrowed_memset_of_fresh_buffer_before_out_store_certifies_safe() {
    assert_safe(
        "contracted borrowed x_memset(data, 0, 8) before *out = data",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             x_memset(data, 0, 8);\n\
             *out = data;\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn clean_fresh_object_used_before_store_and_released_after_certifies_safe() {
    assert_safe(
        "clean fresh object used before *out = data and released after (rule 11r(9))",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             struct x_obj *o = x_obj_new();\n\
             x_obj_use(o);\n\
             *out = data;\n\
             x_obj_destroy(o);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

// -- Negative fail-closed controls: fresh actual passed while `*out` is bound -

#[test]
fn uncontracted_write_call_on_fresh_buffer_after_out_store_stays_non_safe() {
    assert_fail_closed_no_out_summary(
        "uncontracted x_uncontracted_write(data) after *out = data",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             *out = data;\n\
             x_uncontracted_write(data);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        Some("unsupported:call to uncontracted function `x_uncontracted_write`"),
    );
}

#[test]
fn borrowed_memcpy_into_fresh_buffer_after_out_store_poisons_and_stays_non_safe() {
    assert_fail_closed_no_out_summary(
        "contracted borrowed x_memcpy(data, src, 4) after *out = data",
        "static int r(char **out, const char *src) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             *out = data;\n\
             x_memcpy(data, src, 4);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             const char src[4] = {1, 2, 3, 4};\n\
             if (r(&b, src) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        None,
    );
}

#[test]
fn borrowed_memset_of_fresh_buffer_after_out_store_poisons_and_stays_non_safe() {
    assert_fail_closed_no_out_summary(
        "contracted borrowed x_memset(data, 0, 8) after *out = data",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             *out = data;\n\
             x_memset(data, 0, 8);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        None,
    );
}

#[test]
fn non_releasing_call_on_clean_fresh_object_after_out_store_poisons() {
    assert_fail_closed_no_out_summary(
        "contracted borrowed x_obj_use(o) on clean fresh local after *out = data",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             struct x_obj *o = x_obj_new();\n\
             *out = data;\n\
             x_obj_use(o);\n\
             x_obj_destroy(o);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        None,
    );
}

#[test]
fn unclean_fresh_object_constructed_with_caller_pointer_still_poisons() {
    assert_fail_closed_no_out_summary(
        "fresh object from x_obj_new_in(name) released after *out = data",
        "static int r(char **out, char *name) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             struct x_obj *o = x_obj_new_in(name);\n\
             *out = data;\n\
             x_obj_destroy(o);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             char t[4];\n\
             if (r(&b, t) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        None,
    );
}

#[test]
fn copied_fresh_object_released_after_out_store_still_poisons() {
    assert_fail_closed_no_out_summary(
        "copied fresh local q = o released after *out = data",
        "static int r(char **out) {\n\
             char *data = x_alloc(8);\n\
             if (!data) {\n\
                 return -1;\n\
             }\n\
             struct x_obj *o = x_obj_new();\n\
             struct x_obj *q = o;\n\
             *out = data;\n\
             x_obj_destroy(q);\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) {\n\
                 return -1;\n\
             }\n\
             x_free(b);\n\
             return 0;\n\
         }",
        None,
    );
}

/// Every case above, replayed and pinned by
/// `locks/out_slot_call_write_fresh_actual.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_slot_call_write_fresh_actual",
        "w",
        "out_slot_call_write_fresh_actual",
        &verdict_lock::canonical_contracts_sha256(&[(
            "out_slot_call_write_fresh_actual.qv",
            CONTRACTS,
        )]),
        &[
            (
                "borrowed_memcpy_into_fresh_buffer_before_out_store_certifies_safe",
                borrowed_memcpy_into_fresh_buffer_before_out_store_certifies_safe as fn(),
            ),
            (
                "borrowed_memset_of_fresh_buffer_before_out_store_certifies_safe",
                borrowed_memset_of_fresh_buffer_before_out_store_certifies_safe as fn(),
            ),
            (
                "clean_fresh_object_used_before_store_and_released_after_certifies_safe",
                clean_fresh_object_used_before_store_and_released_after_certifies_safe as fn(),
            ),
            (
                "uncontracted_write_call_on_fresh_buffer_after_out_store_stays_non_safe",
                uncontracted_write_call_on_fresh_buffer_after_out_store_stays_non_safe as fn(),
            ),
            (
                "borrowed_memcpy_into_fresh_buffer_after_out_store_poisons_and_stays_non_safe",
                borrowed_memcpy_into_fresh_buffer_after_out_store_poisons_and_stays_non_safe
                    as fn(),
            ),
            (
                "borrowed_memset_of_fresh_buffer_after_out_store_poisons_and_stays_non_safe",
                borrowed_memset_of_fresh_buffer_after_out_store_poisons_and_stays_non_safe
                    as fn(),
            ),
            (
                "non_releasing_call_on_clean_fresh_object_after_out_store_poisons",
                non_releasing_call_on_clean_fresh_object_after_out_store_poisons as fn(),
            ),
            (
                "unclean_fresh_object_constructed_with_caller_pointer_still_poisons",
                unclean_fresh_object_constructed_with_caller_pointer_still_poisons as fn(),
            ),
            (
                "copied_fresh_object_released_after_out_store_still_poisons",
                copied_fresh_object_released_after_out_store_still_poisons as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_slot_call_write_fresh_actual.verdicts.lock"
    ));
}
