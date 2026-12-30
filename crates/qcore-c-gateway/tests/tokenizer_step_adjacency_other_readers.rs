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

//! Card TOKENIZER-STEP-ADJACENCY-OTHER-READERS: positive (`a - -1` / `a + +1`)
//! and negative (`a--` / `++a`) end-to-end Clang fixtures for the step-window
//! readers outside `classify_simple_base`'s step gate.
//!
//! All fixture declarations are LLP64-safe (`__SIZE_TYPE__`, `int`, no plain
//! `long` at contract positions, no hosted headers).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::layout_extents::{BoundClass, layout_report};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_probe(r: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(r);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use_ptr(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` and `int` only, no plain `long` at contract positions.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
struct x_rec { int count; struct x_rec *next; }; \
struct x_rec *x_record(void); \
void x_record_free(struct x_rec *r); \
int x_probe(struct x_rec *r); \
void x_use_ptr(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "tokenizer_step_adjacency_other_readers.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent tokenizer-step-adjacency test: {reason}");
            false
        }
    }
}

fn status_of(body: &str) -> &'static str {
    let source = format!("{DECLARATIONS}\n{body}");
    let run = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let (status, summary) = match &run {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            ("Safe", Some(&certificate.summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => ("Unknown", partial.as_ref()),
    };
    let diagnostics = summary
        .and_then(|summary| summary.functions.get("w"))
        .map(|row| {
            row.diagnostics
                .iter()
                .map(|diagnostic| format!("{:?}", diagnostic.kind))
                .collect()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(&source, status, diagnostics);
    status
}

#[test]
fn separated_signs_in_conditions_returns_and_opaque_sizeof_are_admitted() {
    if !clang_available() {
        return;
    }
    // Positive: separated `- -` and `+ +` in opaque sizeof assignment,
    // conditions, neutral expressions, ternary return, and connective return.
    assert_eq!(
        status_of(
            "int w(int a, int b) { \
             x_size sz = sizeof(int) - -1; \
             if (a - -1) { b = b + +1; } \
             if (sizeof(int) - -1) { a = a -/**/-1; } \
             return (a - -1) ? (int) sz : ((a - -1) && (b + +1)); }"
        ),
        "Safe"
    );

    // Negative: adjacent `--` in condition / ternary / connective stays refused.
    assert_eq!(
        status_of("int w(int *p) { if (p--) { return 1; } return 0; }"),
        "Unknown"
    );
    assert_eq!(
        status_of("int w(int *p) { return (p--) ? 1 : 0; }"),
        "Unknown"
    );
    assert_eq!(
        status_of("int w(int *p, int b) { return (p--) && b; }"),
        "Unknown"
    );
}

#[test]
fn separated_signs_in_condition_calls_and_record_stores_are_admitted() {
    if !clang_available() {
        return;
    }
    // Positive: condition call `x_probe(r) == a - -1`, scalar member store
    // `r->count = a - -1`, and stepped access `*p++ = a - -1`.
    assert_eq!(
        status_of(
            "void w(int a, int *p) { \
             struct x_rec *r = x_record(); \
             int *q = p; \
             if (x_probe(r) == a - -1) { r->count = a - -1; } \
             if (q) { *q++ = a - -1; } \
             x_record_free(r); }"
        ),
        "Safe"
    );

    // Negative: adjacent `--` in condition call or member store stays refused.
    assert_eq!(
        status_of(
            "void w(int a) { \
             struct x_rec *r = x_record(); \
             if (x_probe(r) == a--) { r->count = 1; } \
             x_record_free(r); }"
        ),
        "Unknown"
    );
    assert_eq!(
        status_of(
            "void w(int *p) { \
             struct x_rec *r = x_record(); \
             r->count = (p-- != 0); \
             x_record_free(r); }"
        ),
        "Unknown"
    );
    assert_eq!(
        status_of(
            "void w(int a, int *p) { \
             if (p) { *p++ = a--; } }"
        ),
        "Unknown"
    );
}

#[test]
fn separated_signs_in_subscripts_and_call_arguments_are_admitted() {
    if !clang_available() {
        return;
    }
    // Positive: subscript index `i - -1` in typed scalar statement and
    // `&arr[i - -1]` call actual.
    assert_eq!(
        status_of(
            "void w(int *arr, int i, int a) { \
             if (arr) { \
                 arr[i - -1] = a - -1; \
                 x_use_ptr(&arr[i - -1]); \
             } }"
        ),
        "Safe"
    );

    // Negative: adjacent `--` in subscript stays refused for call actual.
    assert_eq!(
        status_of(
            "void w(int *arr, int i) { \
             if (arr) { x_use_ptr(&arr[i--]); } }"
        ),
        "Unknown"
    );
}

#[test]
fn separated_signs_in_vla_bound_are_reads_only_and_adjacent_is_effect() {
    if !clang_available() {
        return;
    }
    let separated = layout_report(
        &C11TranslationUnit {
            source: "int subject(int n) { int a[n - -1]; a[0] = 1; return a[0]; }",
            ..Default::default()
        },
        "subject",
        &|_| None,
    )
    .expect("inspect separated VLA bound");
    let [vla_sep] = separated.vlas.as_slice() else {
        panic!("expected one VLA: {separated:?}");
    };
    assert_eq!(vla_sep.bound_class, BoundClass::ReadsOnly);

    let adjacent = layout_report(
        &C11TranslationUnit {
            source: "int subject(int n) { int a[n--]; a[0] = 1; return a[0]; }",
            ..Default::default()
        },
        "subject",
        &|_| None,
    )
    .expect("inspect adjacent VLA bound");
    let [vla_adj] = adjacent.vlas.as_slice() else {
        panic!("expected one VLA: {adjacent:?}");
    };
    assert_eq!(vla_adj.bound_class, BoundClass::Effect);
}

/// Every case above, replayed and pinned by
/// `locks/tokenizer_step_adjacency_other_readers.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "tokenizer_step_adjacency_other_readers",
        "w",
        "tokenizer_step_adjacency_other_readers",
        &verdict_lock::canonical_contracts_sha256(&[(
            "tokenizer_step_adjacency_other_readers.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "separated_signs_in_conditions_returns_and_opaque_sizeof_are_admitted",
                separated_signs_in_conditions_returns_and_opaque_sizeof_are_admitted as fn(),
            ),
            (
                "separated_signs_in_condition_calls_and_record_stores_are_admitted",
                separated_signs_in_condition_calls_and_record_stores_are_admitted as fn(),
            ),
            (
                "separated_signs_in_subscripts_and_call_arguments_are_admitted",
                separated_signs_in_subscripts_and_call_arguments_are_admitted as fn(),
            ),
            (
                "separated_signs_in_vla_bound_are_reads_only_and_adjacent_is_effect",
                separated_signs_in_vla_bound_are_reads_only_and_adjacent_is_effect as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/tokenizer_step_adjacency_other_readers.verdicts.lock"
    ));
}
