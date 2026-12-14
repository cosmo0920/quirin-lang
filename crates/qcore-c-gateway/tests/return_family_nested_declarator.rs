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

//! Card **TYPE-GROUP-NESTED-DECLARATOR** (gateway rule 74ua): family S of
//! W45-RETURN-EXPRESSION-FAMILIES before a `return` whose cast holds a nested
//! abstract declarator, `_Atomic ( T )`, a `typeof` specifier or an
//! attribute, end to end through the real gateway.
//!
//! `cast_semantics::type_group_open` now reads such a group as a type, so
//! family S's readers walk through it (`tests/unit/cast_semantics_nested_declarator.rs`
//! pins that at unit level). End to end no verdict moves: every row here is
//! the same at the base `7990ad584` and at the tip. A nested group's own
//! words are roots of the expression (rule 74r's `cast_type_word` reads no
//! nested group), and a word followed by `(` (`_Atomic`, `__typeof__`,
//! `__attribute__`, `T ( * )`) or a `)` followed by `(` is read as a call,
//! so each row keeps the return refusal. The controls keep their verdicts.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qv`; `Safe` here is `Safe` over
//! those synthetic trusted test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// `__SIZE_TYPE__` at contract positions for LP64/LLP64 parity.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
typedef long *T; \
typedef T (*A)[4]; \
struct s { long f; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
    )]))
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
            eprintln!("skipping Clang-dependent return-family test: {reason}");
            false
        }
    }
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// Card TYPE-GROUP-NESTED-DECLARATOR: the analysis helper every case of this suite goes through; it
/// reports each case to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let measured = outcome_unrecorded(body);
    verdict_lock::record_running_case(
        &format!("{DECLARATIONS}\n{body}"),
        measured.0,
        measured.1.clone(),
    );
    measured
}

fn outcome_unrecorded(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

const REFUSAL: &str =
    "unsupported:unmodeled call, aggregate or indirect access in return expression";

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

/// A `return` through a cast whose type name holds a nested declarator, an
/// `_Atomic ( T )`, a `typeof` or an attribute, with a null untracked or an
/// unbound formal root: `Unknown` with the return refusal at the base and
/// at the tip.
#[test]
fn a_nested_declarator_cast_keeps_the_return_refusal() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "pointer to an array of pointers",
            "long *w(void) { const long *p = 0; return **(long * (*)[4])p; }",
        ),
        (
            "value read through a pointer to an array",
            "long w(void) { const long *p = 0; return (long)**(long * (*)[4])p; }",
        ),
        (
            "qualified pointer to an array",
            "long *w(void) { const long *p = 0; return **(long * (* const)[4])p; }",
        ),
        (
            "unbound formal through a pointer to an array",
            "long *w(const long *p) { return **(long * (*)[4])p; }",
        ),
        (
            "subscript through a pointer to an array",
            "long *w(void) { const long *p = 0; return ((long * (*)[4])p)[0][0]; }",
        ),
        (
            "typedef element of a pointer to an array",
            "long *w(void) { const long *p = 0; return **(T * (*)[4])p; }",
        ),
        (
            "member through a pointer to an array",
            "long w(void) { const long *p = 0; return ((struct s * (*)[4])p)[0][0]->f; }",
        ),
        (
            "parenthesised pointer declarator",
            "long w(void) { const long *p = 0; return *(const long (*))p; }",
        ),
        (
            "function pointer",
            "long w(void) { const long *p = 0; return (long)(long (*)(void))p; }",
        ),
        (
            "atomic specifier",
            "long w(void) { const long *p = 0; return *(_Atomic(long) *)p; }",
        ),
        (
            "typeof specifier",
            "long w(void) { const long *p = 0; return *(__typeof__(p))p; }",
        ),
        (
            "attribute after a pointer",
            "long w(void) { const long *p = 0; return *(long * __attribute__((aligned(8))))p; }",
        ),
        (
            "conditional arm",
            "long w(void) { const long *p = 0; return (1 ? (long * (*)[4])p : 0) != 0; }",
        ),
        (
            "arithmetic through the cast",
            "long *w(void) { const long *p = 0; return ((long * (*)[4])p + 1)[0][0]; }",
        ),
        (
            "reversed subscript through the cast",
            "long *w(void) { const long *p = 0; return 0[(long * (*)[4])p][0]; }",
        ),
    ] {
        expect(label, body, "Unknown", &[REFUSAL]);
    }
}

/// The controls: a pointer cast read through a null untracked root makes it
/// a base (`unknown_alias`), an unbound formal discharges it, a tracked root
/// keeps its verdict, and a typedef spelling of the same pointer-to-array
/// type keeps the return refusal.
#[test]
fn the_base_readings_are_kept() {
    if !clang_available() {
        return;
    }
    expect(
        "null untracked root through a pointer cast",
        "long w(void) { const long *p = 0; return *(const long *)p; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "null untracked root through two dereferences",
        "long w(void) { const long *p = 0; return (long)**(long **)p; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "unbound formal",
        "long w(const long *p) { return *(long *)p; }",
        "Safe",
        &[],
    );
    expect(
        "tracked non-null root",
        "long w(void) { long *p = k_alloc(8); if (!p) return 0; return *(long *)p; }",
        "Unsafe",
        &["leak"],
    );
    expect(
        "typedef pointer to an array",
        "long *w(void) { const long *p = 0; return **(A)p; }",
        "Unknown",
        &[REFUSAL],
    );
}

/// Card TYPE-GROUP-NESTED-DECLARATOR: every case above, replayed through
/// `outcome` and pinned by `locks/return_family_nested_declarator.verdicts.lock`
/// (verdict, complete diagnostic vector, source and contract digests). The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "descriptor_generic.qv",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )]);
    let session = verdict_lock::replay_suite(
        "return_family_nested_declarator",
        "w",
        "descriptor_generic",
        &contracts_sha,
        &[
            (
                "a_nested_declarator_cast_keeps_the_return_refusal",
                a_nested_declarator_cast_keeps_the_return_refusal as fn(),
            ),
            (
                "the_base_readings_are_kept",
                the_base_readings_are_kept as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_family_nested_declarator.verdicts.lock"
    ));
}
