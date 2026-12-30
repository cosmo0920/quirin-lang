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

//! Card **R12H-PLAIN-NAME-VIEW-AT-ACTUAL** (gateway rule 12h amended):
//! a punned, unclassified-pointee, or `volatile`/`_Atomic` view (or chain of
//! views composing to one) of a plain object name at a call actual is refused
//! fail-closed, agreeing with rule 10k's FL-05 table, while valid byte, typed,
//! and qualifier views stay admitted.
//!
//! Contract positions use `__SIZE_TYPE__` (`docs/development/windows-types.md`,
//! LLP64-safe).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const void *s); \
void d_consume(void *p); \
void uncontracted_fn(const void *p); \
typedef union { char b[40]; long long a; } mtx_t; \
typedef struct other { int x; } other_t; \
typedef struct { int x; } anon_t; \
typedef unsigned char byte_t; \
typedef byte_t octet_t; \
typedef other_t other2_t; \
typedef struct undefined undefined_t; \
typedef union named_u { int a; char b; } named_u_t; \
typedef enum { ENUM_A } enum_t; \
typedef char *str_t; \
typedef volatile int vint_t; \
typedef _Atomic int aint_t; \
typedef volatile struct other vother_t; \
typedef struct t { mtx_t lock; int cnt; char *name; void *data; struct t *next; char buf[16]; volatile char *vname; } t_t;";

const DESCRIPTOR: &str = include_str!("fixtures/contracts/descriptor_generic.qv");
const DERIVED: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("descriptor_generic.qv".to_owned(), DESCRIPTOR.to_owned()),
        ("derived_result_generic.qv".to_owned(), DERIVED.to_owned()),
    ]))
    .expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent R12H-PLAIN-NAME-VIEW-AT-ACTUAL test: {reason}");
            false
        }
    }
}

fn run(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            Some(&certificate.summary)
        }
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let function = summary
        .and_then(|summary| summary.functions.get("w"))
        .unwrap_or_else(|| panic!("`w` projected: {result:?}"));
    let verdict = match function.status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    };
    let descriptions = function
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(&source, verdict, descriptions.clone());
    (verdict, descriptions)
}

/// Negative controls: plain-name views at a call actual that rule 10k's FL-05
/// table refuses must be refused fail-closed (`Unknown`, never `Safe`).
const NEGATIVE_REFUSED: &[(&str, &str)] = &[
    (
        "plain_name_punned_view_scalar",
        "int w(struct t *t) {\n d_len((int *)t);\n return 0;\n}",
    ),
    (
        "plain_name_punned_view_other_struct",
        "int w(struct t *t) {\n d_len((struct other *)t);\n return 0;\n}",
    ),
    (
        "plain_name_union_pointee",
        "int w(void *data) {\n d_len((mtx_t *)data);\n return 0;\n}",
    ),
    (
        "plain_name_anonymous_record_pointee",
        "int w(void *data) {\n d_len((anon_t *)data);\n return 0;\n}",
    ),
    (
        "plain_name_pointer_pointee",
        "int w(void *data) {\n d_len((char **)data);\n return 0;\n}",
    ),
    (
        "plain_name_volatile_dropped",
        "int w(volatile char *v) {\n d_len((const char *)v);\n return 0;\n}",
    ),
    (
        "plain_name_volatile_added",
        "int w(char *s) {\n d_len((volatile char *)s);\n return 0;\n}",
    ),
    (
        "plain_name_chain_composed_punned",
        "int w(struct t *t) {\n d_len((int *)(void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_chain_union_pointee",
        "int w(struct t *t) {\n d_len((mtx_t *)(void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_chain_anonymous_record_pointee",
        "int w(struct t *t) {\n d_len((anon_t *)(void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_returned_call_punned",
        "__SIZE_TYPE__ w(struct t *t) {\n return d_len((int *)t);\n}",
    ),
    (
        "plain_name_returned_call_union_pointee",
        "__SIZE_TYPE__ w(void *data) {\n return d_len((mtx_t *)data);\n}",
    ),
    (
        "plain_name_punned_at_custody_position",
        "int w(struct t *t) {\n d_consume((int *)t);\n return 0;\n}",
    ),
    (
        "plain_name_use_after_consume_via_punned_view",
        "int w(struct t *t) {\n d_consume((void *)t);\n d_len((int *)t);\n return 0;\n}",
    ),
    (
        "plain_name_uncontracted_refused",
        "int w(char *s) {\n uncontracted_fn((const char *)s);\n return 0;\n}",
    ),
];

/// Positive controls: valid FL-05 plain-name views (byte, typed to scalar or
/// tagged struct, qualifier, and chains composing to a valid view) stay `Safe`.
const POSITIVE_ADMITTED: &[(&str, &str)] = &[
    (
        "plain_name_qualifier",
        "int w(char *s) {\n d_len((const char *)s);\n return 0;\n}",
    ),
    (
        "plain_name_byte_view_void",
        "int w(struct t *t) {\n d_len((const void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_byte_view_char",
        "int w(struct t *t) {\n d_len((const char *)t);\n return 0;\n}",
    ),
    (
        "plain_name_byte_view_trailing_const",
        "int w(struct t *t) {\n d_len((char * const)t);\n return 0;\n}",
    ),
    (
        "plain_name_typed_view_tagged_struct",
        "int w(void *data) {\n d_len((struct other *)data);\n return 0;\n}",
    ),
    (
        "plain_name_typed_view_scalar",
        "int w(void *data) {\n d_len((int *)data);\n return 0;\n}",
    ),
    (
        "plain_name_chain_byte_view",
        "int w(struct t *t) {\n d_len((char *)(void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_chain_byte_view_three_deep",
        "int w(struct t *t) {\n d_len((const char *)(char *)(void *)t);\n return 0;\n}",
    ),
    (
        "plain_name_returned_call_byte_view",
        "__SIZE_TYPE__ w(struct t *t) {\n return d_len((const void *)t);\n}",
    ),
    (
        "plain_name_returned_call_qualifier",
        "__SIZE_TYPE__ w(char *s) {\n return d_len((const char *)s);\n}",
    ),
];

#[test]
fn refused_plain_name_views_at_call_actual_are_not_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in NEGATIVE_REFUSED {
        let (verdict, descriptions) = run(body);
        assert_ne!(
            verdict, "Safe",
            "{label} must fail closed, got {verdict}: {descriptions:?}"
        );
    }
}

#[test]
fn valid_plain_name_views_at_call_actual_stay_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in POSITIVE_ADMITTED {
        let (verdict, descriptions) = run(body);
        assert_eq!(
            verdict, "Safe",
            "{label} should stay Safe, got {verdict}: {descriptions:?}"
        );
    }
}

/// Card R12H-TYPEDEF-POINTEE: a typedef names no more than its type, so a view
/// the table refuses when it is written out stays refused through the name.
const TYPEDEF_REFUSED: &[(&str, &str)] = &[
    (
        "typedef_punned_struct",
        "int w(struct t *t) {\n d_len((other_t *)t);\n return 0;\n}",
    ),
    (
        "typedef_punned_operand",
        "int w(other_t *o) {\n d_len((struct t *)o);\n return 0;\n}",
    ),
    (
        "typedef_chain_composed_punned",
        "int w(struct t *t) {\n d_len((other_t *)(void *)t);\n return 0;\n}",
    ),
    (
        "typedef_named_union",
        "int w(void *data) {\n d_len((named_u_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_untagged_enum",
        "int w(void *data) {\n d_len((enum_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_pointer",
        "int w(void *data) {\n d_len((str_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_hides_volatile_result",
        "int w(void *data) {\n d_len((const void *)(vint_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_hides_volatile_operand",
        "int w(vint_t *v) {\n d_len((const char *)v);\n return 0;\n}",
    ),
    (
        "typedef_hides_volatile_struct_operand",
        "int w(vother_t *v) {\n d_len((const char *)v);\n return 0;\n}",
    ),
    (
        "typedef_hides_atomic_operand",
        "int w(aint_t *v) {\n d_len((const char *)v);\n return 0;\n}",
    ),
    (
        "typedef_redeclared_in_the_body_as_a_union",
        "int w(void *data) {\n typedef union { int a; char b; } other_t;\n \
         d_len((other_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_use_after_release",
        "int w(struct t *t) {\n k_free((void *)t);\n d_len((const byte_t *)t);\n return 0;\n}",
    ),
    (
        "typedef_released_and_used_as_the_name",
        "int w(void *t) {\n k_free((other_t *)t);\n d_len((other_t *)t);\n return 0;\n}",
    ),
    (
        "typedef_released_twice",
        "int w(void *t) {\n k_free((other_t *)t);\n k_free(t);\n return 0;\n}",
    ),
    (
        "typedef_returned_use_after_release",
        "__SIZE_TYPE__ w(void *t) {\n k_free(t);\n return d_len((const other_t *)t);\n}",
    ),
    (
        "typedef_returned_call_punned",
        "__SIZE_TYPE__ w(struct t *t) {\n return d_len((other_t *)t);\n}",
    ),
];

/// Card R12H-TYPEDEF-POINTEE: the views the table admits when they are written
/// out, spelled through a typedef.
const TYPEDEF_ADMITTED: &[(&str, &str)] = &[
    (
        "typedef_byte",
        "int w(char *s) {\n d_len((byte_t *)s);\n return 0;\n}",
    ),
    (
        "typedef_of_a_typedef",
        "int w(char *s) {\n d_len((const octet_t *)s);\n return 0;\n}",
    ),
    (
        "typedef_struct",
        "int w(void *data) {\n d_len((other_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_struct_two_deep",
        "int w(void *data) {\n d_len((const other2_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_struct_not_defined_here",
        "int w(void *data) {\n d_len((undefined_t *)data);\n return 0;\n}",
    ),
    (
        "typedef_drops_const",
        "int w(const other_t *o) {\n d_len((other_t *)o);\n return 0;\n}",
    ),
    (
        "two_typedefs_of_one_struct",
        "int w(const other2_t *o) {\n d_len((const other_t *)o);\n return 0;\n}",
    ),
    (
        "typedef_name_to_tag",
        "int w(other_t *o) {\n d_len((struct other *)o);\n return 0;\n}",
    ),
    (
        "typedef_chain",
        "int w(struct other *o) {\n d_len((other_t *)(void *)o);\n return 0;\n}",
    ),
    (
        "typedef_returned_call",
        "__SIZE_TYPE__ w(void *data) {\n return d_len((const other_t *)data);\n}",
    ),
];

#[test]
fn typedef_views_refused_when_written_out_are_not_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in TYPEDEF_REFUSED {
        let (verdict, descriptions) = run(body);
        assert_ne!(verdict, "Safe", "{label}: {descriptions:?}");
    }
}

#[test]
fn typedef_views_admitted_when_written_out_are_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in TYPEDEF_ADMITTED {
        let (verdict, descriptions) = run(body);
        assert_eq!(verdict, "Safe", "{label}: {descriptions:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/r12h_plain_name_view_at_actual.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "r12h_plain_name_view_at_actual",
        "w",
        "descriptor_generic+derived_result_generic",
        &verdict_lock::canonical_contracts_sha256(&[
            ("descriptor_generic.qv", DESCRIPTOR),
            ("derived_result_generic.qv", DERIVED),
        ]),
        &[
            (
                "refused_plain_name_views_at_call_actual_are_not_safe",
                refused_plain_name_views_at_call_actual_are_not_safe as fn(),
            ),
            (
                "valid_plain_name_views_at_call_actual_stay_safe",
                valid_plain_name_views_at_call_actual_stay_safe as fn(),
            ),
            (
                "typedef_views_refused_when_written_out_are_not_safe",
                typedef_views_refused_when_written_out_are_not_safe as fn(),
            ),
            (
                "typedef_views_admitted_when_written_out_are_safe",
                typedef_views_admitted_when_written_out_are_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/r12h_plain_name_view_at_actual.verdicts.lock"
    ));
}
