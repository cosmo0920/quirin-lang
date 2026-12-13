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

//! Card **FL-05** (`W44-CALL-ARGUMENT-UNTYPED-ACTUAL`, amending gateway rule
//! 10k), end to end through the real gateway:
//!
//! 1. Unevaluated `sizeof` operands (`sizeof(*v)`, `sizeof(*errstack->errs) * errstack->cnt`)
//!    in typed call actuals at `Borrowed` / variadic data-tail positions.
//! 2. Explicit identity-preserving pointer casts (`ByteView`, `TypedView`,
//!    `Qualifier`; never `PunnedView`; non-volatile, non-atomic) in typed call
//!    actuals at `Borrowed` / variadic data-tail positions.
//!
//! All contract positions use `__SIZE_TYPE__` (never plain `long` / `unsigned
//! long`) for LLP64 Windows compatibility (`docs/development/windows-types.md`).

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
__SIZE_TYPE__ d_len(const void *s); \
void *d_copy(void *dst, const void *src, __SIZE_TYPE__ n); \
void d_consume(void *p); \
void uncontracted_fn(const void *p); \
void uncontracted_size(__SIZE_TYPE__ n); \
typedef union { char b[40]; long long a; } mtx_t; \
typedef struct other { int x; } other_t; \
typedef struct t { mtx_t lock; int cnt; char *name; void *data; struct t *next; char buf[16]; volatile char *vname; } t_t;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qv".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qv".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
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
            eprintln!("skipping Clang-dependent FL-05 test: {reason}");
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

/// Card FL-05: the analysis helper every case of this suite goes through; it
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

fn assert_safe(label: &str, body: &str) {
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys.as_slice()),
        ("Safe", &[][..]),
        "{label}\n{body}"
    );
}

fn assert_not_safe(label: &str, body: &str) {
    let (status, keys) = outcome(body);
    assert_ne!(
        status, "Safe",
        "{label} unexpectedly Safe (keys={keys:?})\n{body}"
    );
}

#[test]
fn unevaluated_sizeof_actuals_are_admitted() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "bare sizeof(*v) in statement",
            "int w(t_t *t, void *dst, const void *src) {\n d_copy(dst, src, sizeof(*t));\n return 0;\n}",
        ),
        (
            "sizeof(*p->f) * p->cnt (rd_kafka_mock_error_stack_next shape)",
            "int w(t_t *t, void *dst, const void *src) {\n d_copy(dst, src, sizeof(*t->next) * (__SIZE_TYPE__)t->cnt);\n return 0;\n}",
        ),
        (
            "sizeof(p->cnt) in statement",
            "int w(t_t *t, void *dst, const void *src) {\n d_copy(dst, src, sizeof(t->cnt));\n return 0;\n}",
        ),
        // Discriminating rows: each is Unknown at base 56f0bf31b (the actual
        // reaches the typed reader, which had no unevaluated-operand arm).
        (
            "sizeof(*p->f) * p->cnt beside a member actual, statement",
            "int w(t_t *t, const void *src) {\n d_copy(t->data, src, sizeof(*t->next) * t->cnt);\n return 0;\n}",
        ),
        (
            "sizeof(*p->f) * p->cnt beside a member actual, condition",
            "int w(t_t *t, void *dst) {\n if (d_copy(dst, t->data, sizeof(*t->next) * t->cnt))\n  return 1;\n return 0;\n}",
        ),
        (
            "sizeof(*p->f) * p->cnt, return comparison",
            "int w(t_t *t, void *dst, const void *src) {\n return d_copy(dst, src, sizeof(*t->next) * t->cnt) != 0;\n}",
        ),
        (
            "sizeof(*v) in condition",
            "int w(t_t *t, void *dst, const void *src) {\n if (d_copy(dst, src, sizeof(*t)) != 0)\n  return 1;\n return 0;\n}",
        ),
    ] {
        assert_safe(label, body);
    }
}

#[test]
fn unevaluated_sizeof_negative_controls_refuse() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "evaluated VLA sizeof operand with side effect refuses",
            "int w(int n, void *dst, const void *src) {\n t_t *t = k_alloc(sizeof(t_t));\n if (!t) return 0;\n d_copy(dst, src, sizeof(int[(k_free(t), n)]));\n d_len(t);\n return 0;\n}",
        ),
        (
            "evaluated VLA expression sizeof(*vla_ptr) refuses",
            "int w(int n, int (*p)[n], void *dst, const void *src) {\n d_copy(dst, src, sizeof(*p));\n return 0;\n}",
        ),
        (
            "released root in evaluated sibling of sizeof(*v) is not Safe",
            "int w(void *dst, const void *src) {\n t_t *t = k_alloc(sizeof(t_t));\n if (!t) return 0;\n k_free(t);\n d_copy(dst, src, sizeof(*t->next) * (__SIZE_TYPE__)t->cnt);\n return 0;\n}",
        ),
        (
            "uncontracted callee with sizeof(*v) refuses",
            "int w(t_t *t) {\n uncontracted_size(sizeof(*t));\n return 0;\n}",
        ),
    ] {
        assert_not_safe(label, body);
    }
}

#[test]
fn identity_preserving_pointer_casts_in_typed_actuals_are_admitted() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "statement, typedef base, byte-view cast of pointer member",
            "int w(t_t *t) {\n d_len((unsigned char *)t->name);\n return 0;\n}",
        ),
        (
            "statement, typedef base, qualifier cast of pointer member",
            "int w(t_t *t) {\n d_len((const char *)t->name);\n return 0;\n}",
        ),
        (
            "statement, typedef base, typed-view cast of void* member to tagged struct",
            "int w(t_t *t) {\n d_len((struct other *)t->data);\n return 0;\n}",
        ),
        (
            "statement, typedef base, byte-view cast of member address",
            "int w(t_t *t) {\n d_len((const void *)&t->lock);\n return 0;\n}",
        ),
        (
            "statement, typedef base, cast of parenthesised member address",
            "int w(t_t *t) {\n d_len((const void *)(&(t)->lock));\n return 0;\n}",
        ),
        (
            "statement, typedef base, cast of decayed scalar array member",
            "int w(t_t *t) {\n d_len((const unsigned char *)t->buf);\n return 0;\n}",
        ),
        (
            "statement, typedef base, cast of interior offset",
            "int w(t_t *t) {\n d_len((const unsigned char *)(t->name + 1));\n return 0;\n}",
        ),
        (
            "condition, typedef base, byte-view cast of pointer member",
            "int w(t_t *t) {\n if (d_len((const unsigned char *)t->name) > 0)\n  return 1;\n return 0;\n}",
        ),
        (
            "tracked root borrowed behind a cast, then released",
            "int w(void) {\n char *p = k_alloc(8);\n if (!p) return 0;\n d_len((const unsigned char *)p);\n k_free(p);\n return 0;\n}",
        ),
        // Discriminating rows: Unknown at base 56f0bf31b.
        (
            "return comparison, qualifier cast of pointer member",
            "int w(t_t *t) {\n return d_len((const char *)t->name) > 0;\n}",
        ),
        (
            "return arithmetic, qualifier cast of pointer member",
            "int w(t_t *t) {\n return (int)d_len((const char *)t->name) + 1;\n}",
        ),
        (
            "a chain through void * composing to a typed view",
            "int w(t_t *t) {\n d_len((struct other *)(void *)t->data);\n return 0;\n}",
        ),
        (
            "nested identity-preserving casts",
            "int w(t_t *t) {\n d_len((const void *)(const unsigned char *)t->name);\n return 0;\n}",
        ),
    ] {
        assert_safe(label, body);
    }
}

#[test]
fn pointer_cast_negative_controls_refuse() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "custody-taking position refuses cast actual",
            "int w(t_t *t) {\n d_consume((void *)t->name);\n return 0;\n}",
        ),
        (
            "volatile cast result refuses",
            "int w(t_t *t) {\n d_len((const volatile char *)t->name);\n return 0;\n}",
        ),
        (
            "atomic cast result refuses",
            "int w(t_t *t) {\n d_len((const _Atomic char *)t->name);\n return 0;\n}",
        ),
        (
            "union-pointer cast refuses (rule 10w boundary)",
            "int w(t_t *t) {\n d_len((mtx_t *)t->data);\n return 0;\n}",
        ),
        (
            "punned-view cast between unrelated object pointers refuses",
            "int w(t_t *t) {\n d_len((int *)t->next);\n return 0;\n}",
        ),
        (
            "integer-to-pointer cast refuses",
            "int w(t_t *t) {\n d_len((const void *)(__SIZE_TYPE__)t->cnt);\n return 0;\n}",
        ),
        (
            "released base behind a cast is not Safe",
            "int w(void) {\n t_t *t = k_alloc(sizeof(t_t));\n if (!t) return 0;\n k_free(t);\n d_len((const unsigned char *)t->name);\n return 0;\n}",
        ),
        (
            "two non-punned links composing to a punned view refuse",
            "int w(t_t *t) {\n d_len((struct other *)(void *)t->next);\n return 0;\n}",
        ),
        (
            "a cast dropping volatile from its operand refuses",
            "int w(t_t *t) {\n d_len((const char *)t->vname);\n return 0;\n}",
        ),
        (
            "a refused inner link refuses the chain",
            "int w(t_t *t) {\n d_len((const void *)(int *)t->next);\n return 0;\n}",
        ),
        (
            "uncontracted callee with cast actual refuses",
            "int w(t_t *t) {\n uncontracted_fn((const unsigned char *)t->name);\n return 0;\n}",
        ),
        (
            "released tracked root read behind a cast is not Safe",
            "int w(void) {\n char *p = k_alloc(8);\n if (!p) return 0;\n k_free(p);\n d_len((const unsigned char *)p);\n return 0;\n}",
        ),
        (
            "tracked root consumed behind a cast then released is not Safe",
            "int w(void) {\n char *p = k_alloc(8);\n if (!p) return 0;\n d_consume((void *)p);\n k_free(p);\n return 0;\n}",
        ),
        (
            "tracked root borrowed behind a cast and never released is not Safe",
            "int w(void) {\n char *p = k_alloc(8);\n if (!p) return 0;\n d_len((const void *)p);\n return 0;\n}",
        ),
        (
            "released member read behind a cast is not Safe",
            "int w(t_t *t) {\n k_free(t->name);\n d_len((const char *)t->name);\n return 0;\n}",
        ),
        (
            "member of a released tracked root behind a cast in a return comparison is not Safe",
            "int w(void) {\n t_t *p = k_alloc(sizeof(t_t));\n if (!p) return 0;\n k_free((void *)p);\n return d_len((const char *)p->name) > 0;\n}",
        ),
        (
            "released member behind a cast in a release position stays refused",
            "int w(t_t *t) {\n k_free((void *)t->name);\n return 0;\n}",
        ),
        (
            "released tracked root in a cast inside a return expression is not Safe",
            "int w(void) {\n char *p = k_alloc(8);\n if (!p) return 0;\n k_free(p);\n return 1 + (int)d_len((const char *)p);\n}",
        ),
    ] {
        assert_not_safe(label, body);
    }
}

/// Card FL-05: every case above, replayed through `outcome` and pinned by
/// `locks/fl_05_typed_actual_cast_sizeof.verdicts.lock` (verdict, complete diagnostic vector, source
/// and contract digests). The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        (
            "descriptor_generic.qv",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        ),
        (
            "derived_result_generic.qv",
            include_str!("fixtures/contracts/derived_result_generic.qv"),
        ),
    ]);
    let session = verdict_lock::replay_suite(
        "fl_05_typed_actual_cast_sizeof",
        "w",
        "descriptor_generic+derived_result_generic",
        &contracts_sha,
        &[
            (
                "unevaluated_sizeof_actuals_are_admitted",
                unevaluated_sizeof_actuals_are_admitted as fn(),
            ),
            (
                "unevaluated_sizeof_negative_controls_refuse",
                unevaluated_sizeof_negative_controls_refuse as fn(),
            ),
            (
                "identity_preserving_pointer_casts_in_typed_actuals_are_admitted",
                identity_preserving_pointer_casts_in_typed_actuals_are_admitted as fn(),
            ),
            (
                "pointer_cast_negative_controls_refuse",
                pointer_cast_negative_controls_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fl_05_typed_actual_cast_sizeof.verdicts.lock"
    ));
}
