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

//! Card **R134-3** (rule 115): positive and negative tests for direct
//! `return f(args);` wrappers of `ResourceReturnMode::Reallocated` callees.

use super::*;

use crate::legacy_c::{AnalysisStatus, analyze_legacy_c_translation_unit, tokenize};

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *w_malloc(size_t n);\n\
void *w_realloc(void *ptr, size_t n);\n\
void w_free(void *ptr);\n";

fn realloc_contracts() -> ResourceContracts {
    let mut contracts = ResourceContracts::default();
    contracts.insert_contract(
        "w_malloc".to_owned(),
        ResourceFunctionContract::new(
            vec![ResourceParameterMode::Borrowed],
            ResourceReturnMode::Owned { nullable: true },
        ),
    );
    contracts.insert_contract(
        "w_realloc".to_owned(),
        ResourceFunctionContract::new(
            vec![
                ResourceParameterMode::Owned { nullable: false },
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true,
            },
        ),
    );
    contracts.insert_contract(
        "w_free".to_owned(),
        ResourceFunctionContract::new(
            vec![ResourceParameterMode::Released { nullable: true }],
            ResourceReturnMode::None,
        ),
    );
    contracts
}

fn infer(body: &str, function: &str) -> Option<ResourceFunctionContract> {
    let tokens = tokenize(&format!("{DECLARATIONS}{body}"));
    infer_reallocated_wrapper(&tokens, function, &realloc_contracts())
}

fn unit_status(body: &str, function: &str) -> AnalysisStatus {
    let source = format!("{DECLARATIONS}{body}");
    let report = analyze_legacy_c_translation_unit(&source, function, &realloc_contracts())
        .expect("unit must analyze");
    report
        .functions
        .get(function)
        .expect("target function present")
        .status
}

#[test]
fn flb_json_yyjson_realloc_shape_is_admitted_and_safe() {
    let body = "\
static void *yyjson_realloc_wrap(void *ctx, void *ptr, size_t old_size, size_t size) {\n\
    (void) ctx;\n\
    (void) old_size;\n\
    return w_realloc(ptr, size);\n\
}\n";
    let expected = ResourceFunctionContract::new(
        vec![
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Owned { nullable: false },
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::Reallocated {
            parameter: 1,
            nullable: true,
        },
    );
    assert_eq!(infer(body, "yyjson_realloc_wrap"), Some(expected));
    assert_eq!(
        unit_status(body, "yyjson_realloc_wrap"),
        AnalysisStatus::Safe
    );
}

#[test]
fn guarded_null_early_return_realloc_wrapper_is_admitted() {
    let body = "\
static void *guarded_realloc(void *ptr, size_t size) {\n\
    if (size == 0) {\n\
        return 0;\n\
    }\n\
    return w_realloc(ptr, size);\n\
}\n";
    assert_eq!(
        infer(body, "guarded_realloc").map(|c| c.result),
        Some(ResourceReturnMode::Reallocated {
            parameter: 0,
            nullable: true,
        })
    );
    assert_eq!(unit_status(body, "guarded_realloc"), AnalysisStatus::Safe);
}

#[test]
fn caller_sees_exact_reallocated_obligations_safe_and_leak() {
    let body = "\
static void *yyjson_realloc_wrap(void *ctx, void *ptr, size_t old_size, size_t size) {\n\
    (void) ctx;\n\
    (void) old_size;\n\
    return w_realloc(ptr, size);\n\
}\n\
void caller_safe(void *ctx, size_t n) {\n\
    void *p = w_malloc(16);\n\
    if (!p) { return; }\n\
    void *q = yyjson_realloc_wrap(ctx, p, 16, n);\n\
    if (!q) {\n\
        w_free(p);\n\
        return;\n\
    }\n\
    w_free(q);\n\
}\n\
void caller_leaks_on_null(void *ctx, size_t n) {\n\
    void *p = w_malloc(16);\n\
    if (!p) { return; }\n\
    void *q = yyjson_realloc_wrap(ctx, p, 16, n);\n\
    if (!q) {\n\
        return;\n\
    }\n\
    w_free(q);\n\
}\n";
    assert_eq!(
        unit_status(body, "yyjson_realloc_wrap"),
        AnalysisStatus::Safe
    );
    assert_eq!(unit_status(body, "caller_safe"), AnalysisStatus::Safe);
    assert_eq!(
        unit_status(body, "caller_leaks_on_null"),
        AnalysisStatus::Unsafe
    );
}

#[test]
fn refuses_non_bare_formal_local_argument() {
    let body = "\
static void *local_arg(void *ptr, size_t size) {\n\
    void *copy = ptr;\n\
    return w_realloc(copy, size);\n\
}\n";
    assert_eq!(infer(body, "local_arg"), None);
    assert_eq!(unit_status(body, "local_arg"), AnalysisStatus::Unknown);
}

#[test]
fn refuses_cast_on_replaced_argument() {
    let body = "\
static void *cast_arg(void *ptr, size_t size) {\n\
    return w_realloc((void *) ptr, size);\n\
}\n";
    assert_eq!(infer(body, "cast_arg"), None);
    assert_eq!(unit_status(body, "cast_arg"), AnalysisStatus::Unknown);
}

#[test]
fn refuses_cast_on_return_expression() {
    let body = "\
static char *cast_ret(void *ptr, size_t size) {\n\
    return (char *) w_realloc(ptr, size);\n\
}\n";
    assert_eq!(infer(body, "cast_ret"), None);
    assert_eq!(unit_status(body, "cast_ret"), AnalysisStatus::Unknown);
}

#[test]
fn refuses_preceding_custody_event() {
    let body = "\
static void *preceding_free(void *ptr, void *other, size_t size) {\n\
    w_free(other);\n\
    return w_realloc(ptr, size);\n\
}\n";
    assert_eq!(infer(body, "preceding_free"), None);
    assert_eq!(unit_status(body, "preceding_free"), AnalysisStatus::Unknown);
}

#[test]
fn refuses_reassigned_formal_before_return() {
    let body = "\
static void *reassigned(void *ptr, void *alt, size_t size) {\n\
    ptr = alt;\n\
    return w_realloc(ptr, size);\n\
}\n";
    assert_eq!(infer(body, "reassigned"), None);
    assert_eq!(unit_status(body, "reassigned"), AnalysisStatus::Unknown);
}

#[test]
fn refuses_fresh_allocation_reallocated_and_returned_without_summary() {
    let body = "\
static void *alloc_then_realloc(size_t size) {\n\
    void *p = w_malloc(16);\n\
    if (!p) { return 0; }\n\
    return w_realloc(p, size);\n\
}\n";
    assert_eq!(infer(body, "alloc_then_realloc"), None);
    assert_eq!(
        unit_status(body, "alloc_then_realloc"),
        AnalysisStatus::Unknown
    );
}
