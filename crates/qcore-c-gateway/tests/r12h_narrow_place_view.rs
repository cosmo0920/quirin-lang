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

//! Card **R12H-NARROW** (gateway rule 12h (3), round 3's place-view table
//! narrowed to rule 10k's FL-05 table;
//! `docs/reports/r12h-narrow-place-view/`): hook H-U removes a cast of a
//! member-chain place at a call actual only where the typed call-actual
//! reader would peel it, so the keyword spelling `struct t *t` and the alias
//! spelling `t_t *t` of FL-05's cast controls agree.
//!
//! The declarations and fixture contracts are FL-05's
//! (`fl_05_typed_actual_cast_sizeof.rs`), with one anonymous record typedef;
//! contract positions use `__SIZE_TYPE__` (`docs/development/windows-types.md`).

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
typedef struct t { mtx_t lock; int cnt; char *name; void *data; struct t *next; char buf[16]; volatile char *vname; } t_t;";

const DESCRIPTOR: &str = include_str!("fixtures/contracts/descriptor_generic.qv");
const DERIVED: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

const GATE: &str = "indirect memory access is outside the resource projection";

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
            eprintln!("skipping Clang-dependent R12H-NARROW control: {reason}");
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
        .collect();
    (verdict, descriptions)
}

/// Casts FL-05's table refuses, through the keyword spelling of the base:
/// before the card H-U removed each and W44 admitted the uncast actual
/// (`Safe`); now each keeps the gate's refusal, as the alias spelling did.
const NARROWED: &[(&str, &str)] = &[
    (
        "keyword_base_union_pointee",
        "int w(struct t *t) {\n d_len((mtx_t *)t->data);\n return 0;\n}",
    ),
    (
        "keyword_base_punned_view",
        "int w(struct t *t) {\n d_len((int *)t->next);\n return 0;\n}",
    ),
    (
        "keyword_base_anonymous_record_pointee",
        "int w(struct t *t) {\n d_len((anon_t *)t->data);\n return 0;\n}",
    ),
    (
        "keyword_base_pointer_pointee",
        "int w(struct t *t) {\n d_len((char **)t->data);\n return 0;\n}",
    ),
    (
        "keyword_base_volatile_dropped",
        "int w(struct t *t) {\n d_len((const char *)t->vname);\n return 0;\n}",
    ),
    (
        "keyword_base_punned_view_through_a_chain",
        "int w(struct t *t) {\n d_len((int *)t->next->next);\n return 0;\n}",
    ),
    (
        "alias_base_union_pointee",
        "int w(t_t *t) {\n d_len((mtx_t *)t->data);\n return 0;\n}",
    ),
    (
        "alias_base_punned_view",
        "int w(t_t *t) {\n d_len((int *)t->next);\n return 0;\n}",
    ),
];

/// Casts both tables remove, through either spelling: still `Safe` (the
/// positive controls of the narrowing), and the refusals no table changes.
const KEPT: &[(&str, &str)] = &[
    (
        "keyword_base_qualifier",
        "int w(struct t *t) {\n d_len((const char *)t->name);\n return 0;\n}",
    ),
    (
        "keyword_base_byte_view",
        "int w(struct t *t) {\n d_len((const void *)t->next);\n return 0;\n}",
    ),
    (
        "keyword_base_typed_view_tagged_struct",
        "int w(struct t *t) {\n d_len((struct other *)t->data);\n return 0;\n}",
    ),
    (
        "keyword_base_typed_view_scalar",
        "int w(struct t *t) {\n d_len((int *)t->data);\n return 0;\n}",
    ),
    (
        "alias_base_qualifier",
        "int w(t_t *t) {\n d_len((const char *)t->name);\n return 0;\n}",
    ),
    (
        "keyword_base_custody_position_refused",
        "int w(struct t *t) {\n d_consume((void *)t->name);\n return 0;\n}",
    ),
    (
        "keyword_base_uncontracted_refused",
        "int w(struct t *t) {\n uncontracted_fn((const char *)t->name);\n return 0;\n}",
    ),
];

#[test]
fn a_cast_fl_05_refuses_is_kept_through_either_spelling() {
    if !clang_available() {
        return;
    }
    for (label, body) in NARROWED {
        let (verdict, descriptions) = run(body);
        assert_eq!(verdict, "Unknown", "{label}: {descriptions:?}");
        assert!(
            descriptions.iter().any(|text| text == GATE),
            "{label}: {descriptions:?}"
        );
    }
}

#[test]
fn a_cast_both_tables_remove_is_still_admitted() {
    if !clang_available() {
        return;
    }
    for (label, body) in &KEPT[..5] {
        let (verdict, descriptions) = run(body);
        assert_eq!(verdict, "Safe", "{label}: {descriptions:?}");
    }
    for (label, body) in &KEPT[5..] {
        let (verdict, descriptions) = run(body);
        assert_ne!(verdict, "Safe", "{label}: {descriptions:?}");
    }
}

/// Every case's verdict, complete diagnostic vector, source digest and
/// contract digest, pinned by `locks/r12h_narrow_place_view.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("descriptor_generic.qv", DESCRIPTOR),
        ("derived_result_generic.qv", DERIVED),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("r12h_narrow_place_view");
    for (id, body) in NARROWED.iter().chain(KEPT) {
        let (verdict, descriptions) = run(body);
        session.record(
            *id,
            "w",
            "descriptor_generic+derived_result_generic",
            &contracts_sha,
            &format!("{DECLARATIONS}\n{body}\n"),
            verdict,
            descriptions,
        );
    }
    assert_eq!(session.len(), 15);
    session.verify_or_emit(include_str!("locks/r12h_narrow_place_view.verdicts.lock"));
}
