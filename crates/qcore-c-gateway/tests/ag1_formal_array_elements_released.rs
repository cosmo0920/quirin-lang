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

//! Card **AG1-FORMAL-ARRAY-ELEMENTS-RELEASED**, end to end through the real
//! Clang gateway:
//! `for (i = 0; i < cnt; i++) X_destroy(arr[i]);` (optionally NULL-guarded)
//! over an unrebound formal pointer array `T **arr` with a contracted
//! one-argument heap releaser (`ReturnMode::None`) is admitted fail-closed,
//! while double-release, outer-loop re-entry, constant indices, UAF null tests,
//! inverted null guards, uncontracted callees, non-releasers, owned-return
//! releasers, rebinding/releasing `arr`, local allocation leaks, tracked local
//! array bugs, and plain summary leakage to callers stay refused or caught.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Windows LLP64 notice: use `__SIZE_TYPE__` at contract positions (never plain
// `long` / `unsigned long`).
const CONTRACTS: &str = "\
module contract;\n\
extern fn x_item_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_item_destroy(item: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(item, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_item_destroy_nullable(item: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(item, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_item_borrow(item: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(item);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_item_replace(item: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_released(item, nullable);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_calloc(count: usize, size: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(count);\n\
           ensures normal resource_borrowed(size);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(ptr: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(ptr, nullable);\n\
           ensures normal resource_return_none(); };";

// Windows LLP64 notice: spell `size_t` via `__SIZE_TYPE__`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
struct x_item_s { int id; };\n\
typedef struct x_item_s x_item_t;\n\
x_item_t *x_item_new(void);\n\
void x_item_destroy(x_item_t *item);\n\
void x_item_destroy_nullable(x_item_t *item);\n\
void x_item_borrow(x_item_t *item);\n\
x_item_t *x_item_replace(x_item_t *item);\n\
void y_uncontracted_destroy(x_item_t *item);\n\
void *x_calloc(size_t count, size_t size);\n\
void x_free(void *ptr);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ag1_formal_array_elements_released.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent AG1-FORMAL-ARRAY-ELEMENTS-RELEASED test: {reason}");
            false
        }
    }
}

fn first_function_name(body: &str) -> &str {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("void ")
            && let Some(name) = rest.split('(').next()
        {
            return name.trim();
        }
    }
    panic!("no `void <name>(` function found in test body");
}

fn analyze(_name: &str, body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let entry = first_function_name(body);
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, entry, &contracts()).expect("gateway runs");
    for (name, function) in &program(&result).functions {
        verdict_lock::record_running_case(
            &format!("// function: {name}\n{source}"),
            &format!("{:?}", function.status),
            function
                .diagnostics
                .iter()
                .map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                    other => format!("{other:?}"),
                })
                .collect(),
        );
    }
    result
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: None,
            reason,
            ..
        } => panic!("expected partial summary, got Unknown without partial: {reason}"),
    }
}

fn function_status(result: &UnrestrictedLegacyResult, function: &str) -> AnalysisStatus {
    program(result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("function `{function}` missing from program summary"))
        .status
}

#[test]
fn positive_controls_admit_formal_array_destroy_loops_and_check_certificate() {
    if !clang_available() {
        return;
    }
    let body = r#"
void x_item_destroy_array_nonnull(x_item_t **items, size_t cnt) {
    size_t i;
    for (i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
}

void x_item_destroy_array_nullable(x_item_t **items, size_t cnt) {
    size_t i;
    for (i = 0; i < cnt; i++)
        x_item_destroy_nullable(items[i]);
}

void x_item_destroy_array_guarded_if(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++) {
        if (items[i])
            x_item_destroy(items[i]);
    }
}

void x_item_destroy_array_guarded_continue(x_item_t **items, size_t cnt) {
    if (!items)
        return;
    for (size_t i = 0; i < cnt; i++) {
        if (!items[i])
            continue;
        x_item_destroy(items[i]);
    }
}

void x_item_destroy_array_signed_index(x_item_t **items, int cnt) {
    int i;
    for (i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
}

void x_item_destroy_array_with_clean_local(x_item_t **items, size_t cnt) {
    x_item_t *tmp = x_item_new();
    x_item_destroy_nullable(tmp);
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
}
"#;
    let result = analyze("ag1_positive.c", body);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("expected Safe unit, got: {result:?}");
    };
    for name in [
        "x_item_destroy_array_nonnull",
        "x_item_destroy_array_nullable",
        "x_item_destroy_array_guarded_if",
        "x_item_destroy_array_guarded_continue",
        "x_item_destroy_array_signed_index",
        "x_item_destroy_array_with_clean_local",
    ] {
        assert_eq!(
            function_status(&result, name),
            AnalysisStatus::Safe,
            "{name} must be Safe"
        );
    }
    check_legacy_safety_certificate(certificate).expect("certificate re-checks cleanly");
}

#[test]
fn negative_controls_refuse_double_release_and_bad_loop_shapes() {
    if !clang_available() {
        return;
    }
    let body = r#"
void double_release_same_loop(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++) {
        x_item_destroy(items[i]);
        x_item_destroy(items[i]);
    }
}

void double_release_two_loops(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
}

void double_release_outer_loop(x_item_t **items, size_t cnt) {
    for (int k = 0; k < 2; k++) {
        for (size_t i = 0; i < cnt; i++)
            x_item_destroy(items[i]);
    }
}

void constant_index_in_loop(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[0]);
}

void uaf_null_test_after_release(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++) {
        x_item_destroy(items[i]);
        if (items[i]) {
            (void)0;
        }
    }
}

void inverted_null_guard(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++) {
        if (!items[i])
            x_item_destroy(items[i]);
    }
}
"#;
    let result = analyze("ag1_negative_loops.c", body);
    for name in [
        "double_release_same_loop",
        "double_release_two_loops",
        "double_release_outer_loop",
        "constant_index_in_loop",
        "uaf_null_test_after_release",
        "inverted_null_guard",
    ] {
        assert_ne!(
            function_status(&result, name),
            AnalysisStatus::Safe,
            "{name} must not be Safe"
        );
    }
}

#[test]
fn negative_controls_refuse_bad_callees_rebound_formal_and_base_release() {
    if !clang_available() {
        return;
    }
    let body = r#"
void uncontracted_callee(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        y_uncontracted_destroy(items[i]);
}

void borrowed_non_releaser(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        x_item_borrow(items[i]);
}

void releaser_with_owned_return(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        x_item_replace(items[i]);
}

void releases_array_itself_in_loop(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++) {
        x_item_destroy(items[i]);
        x_free(items);
    }
}

void rebinds_formal_array(x_item_t **items, size_t cnt) {
    items = (x_item_t **)x_calloc(cnt, sizeof(x_item_t *));
    if (!items)
        return;
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
    x_free(items);
}
"#;
    let result = analyze("ag1_negative_callees.c", body);
    for name in [
        "uncontracted_callee",
        "releaser_with_owned_return",
        "releases_array_itself_in_loop",
        "rebinds_formal_array",
    ] {
        assert_ne!(
            function_status(&result, name),
            AnalysisStatus::Safe,
            "{name} must not be Safe"
        );
    }
    // `borrowed_non_releaser` is a Borrowed call (admitted by W44, never by
    // formal_array_element_releases).
    let borrowed = program(&result)
        .functions
        .get("borrowed_non_releaser")
        .expect("borrowed_non_releaser present");
    assert!(
        borrowed
            .cfg
            .formal_array_element_releases
            .release_nodes
            .is_empty(),
        "borrowed_non_releaser must not be admitted as an element release"
    );
}

#[test]
fn soundness_controls_catch_local_leak_and_withhold_caller_summary() {
    if !clang_available() {
        return;
    }
    let body = r#"
void leaks_local_beside_array_release(x_item_t **items, size_t cnt) {
    x_item_t *leaked = x_item_new();
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
    (void)leaked;
}

void helper_destroy_array(x_item_t **items, size_t cnt) {
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy(items[i]);
}

void caller_must_not_double_release_via_borrowed_summary(size_t cnt) {
    x_item_t **arr = (x_item_t **)x_calloc(cnt, sizeof(x_item_t *));
    if (!arr)
        return;
    for (size_t i = 0; i < cnt; i++)
        arr[i] = x_item_new();
    helper_destroy_array(arr, cnt);
    for (size_t i = 0; i < cnt; i++)
        x_item_destroy_nullable(arr[i]);
    x_free(arr);
}
"#;
    let result = analyze("ag1_soundness.c", body);
    assert_eq!(
        function_status(&result, "leaks_local_beside_array_release"),
        AnalysisStatus::Unsafe,
        "local allocation leak must remain Unsafe"
    );
    let leak_summary = program(&result)
        .functions
        .get("leaks_local_beside_array_release")
        .expect("leak summary present");
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        leak_summary.diagnostics
    );
    assert_eq!(
        function_status(&result, "helper_destroy_array"),
        AnalysisStatus::Safe,
        "helper itself is Safe"
    );
    assert_ne!(
        function_status(
            &result,
            "caller_must_not_double_release_via_borrowed_summary"
        ),
        AnalysisStatus::Safe,
        "caller calling helper_destroy_array must not be certified Safe via a plain Borrowed summary"
    );
}

/// Every case above, replayed and pinned by
/// `locks/ag1_formal_array_elements_released.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ag1_formal_array_elements_released",
        "subject",
        "ag1_formal_array_elements_released",
        &verdict_lock::canonical_contracts_sha256(&[(
            "ag1_formal_array_elements_released.qv",
            CONTRACTS,
        )]),
        &[
            (
                "positive_controls_admit_formal_array_destroy_loops_and_check_certificate",
                positive_controls_admit_formal_array_destroy_loops_and_check_certificate as fn(),
            ),
            (
                "negative_controls_refuse_double_release_and_bad_loop_shapes",
                negative_controls_refuse_double_release_and_bad_loop_shapes as fn(),
            ),
            (
                "negative_controls_refuse_bad_callees_rebound_formal_and_base_release",
                negative_controls_refuse_bad_callees_rebound_formal_and_base_release as fn(),
            ),
            (
                "soundness_controls_catch_local_leak_and_withhold_caller_summary",
                soundness_controls_catch_local_leak_and_withhold_caller_summary as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/ag1_formal_array_elements_released.verdicts.lock"
    ));
}
