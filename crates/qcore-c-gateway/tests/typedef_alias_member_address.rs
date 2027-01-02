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

//! Card FQ-21 (follow-up K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS, gateway rule
//! 61b): rule W44 reads a member address `&B->F` and a scalar member read
//! `B->F` through a base declared `A * B` with a struct alias the shared
//! reader answers `Opaque` for, where another event binds the base
//! (`docs/reports/fq-21-k1-typedef-root-bound-member-address/`).
//!
//! The bodies are card K1's unit probes (`docs/reports/archive/wave-48/
//! k1-call-actual-access/probes/probes9.txt`) over the generic fixture
//! contracts (`d_len`, `d_copy` with `Borrowed` positions, `k_alloc` owned,
//! `k_free` a nullable release, `d_consume` a consuming position). Every
//! accepted case is paired with its keyword spelling (`struct t *`), which the
//! base already decided; the rule's claim is that the two agree.

use std::collections::BTreeMap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DESCRIPTOR: &str = include_str!("fixtures/contracts/descriptor_generic.qv");
const DERIVED: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

/// `t_t` defines its struct (the shared reader answers `Opaque`); `fwd_t` is a
/// forward alias beside its defining one; `u_t` is a union alias; `n_t` a
/// struct the shared record reader refuses (a nested definition), so it is not
/// complete for rule 61's table.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const void *s); \
void *d_copy(void *dst, const void *src, __SIZE_TYPE__ n); \
void d_consume(void *p); \
int ext2(int); \
typedef struct t { long n; char *name; } t_t; \
typedef struct f fwd_t; typedef struct f { long n; } fwd_t; \
typedef union u { long n; char *name; } u_t; \
typedef struct nest { long n; struct { long a; } in; } n_t;\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("descriptor_generic.qv".to_owned(), DESCRIPTOR.to_owned()),
        ("derived_result_generic.qv".to_owned(), DERIVED.to_owned()),
    ]))
    .unwrap_or_else(|error| panic!("fixture contracts rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    descriptions: Vec<String>,
}

fn run(source: &str) -> Run {
    run_in(DECLARATIONS, source)
}

fn run_in(declarations: &str, source: &str) -> Run {
    let text = format!("{declarations}\n{source}\n");
    let contracts = contracts();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "w",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("w"))
        .unwrap_or_else(|| panic!("`w` projected: {outcome:?}"));
    Run {
        status: result.status,
        descriptions: result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// The alias spelling and its keyword spelling of one body: `T` stands for
/// the base's type.
fn spellings(body: &str) -> (String, String) {
    (body.replace('T', "t_t"), body.replace('T', "struct t"))
}

/// K1's probes where another event binds the base: `Unknown` through the
/// alias spelling before the rule, `Safe` through the keyword spelling.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "formal_address_then_release",
        "long w(T *t) { d_len(&t->n); k_free(t); return 0; }",
    ),
    (
        "formal_parenthesised_address_then_release",
        "long w(T *t) { d_len(&(t)->n); k_free(t); return 0; }",
    ),
    (
        "owned_local_address",
        "long w(void) { T *t = k_alloc(sizeof *t); if (!t) return 0; \
           d_len(&(t)->n); k_free(t); return 0; }",
    ),
];

/// Bodies whose alias spelling answers exactly what the keyword spelling
/// answers, verdict and diagnostics: the per-base flow obligation (W43's
/// typed read) decides a use after release (`Unknown` for a formal, the
/// validated `Unsafe` for an owned local, both spellings) and a base
/// reassigned from a live formal (`Safe`, both spellings); a scalar member
/// read is already decided before the rule (`Safe`), and the rule does not
/// read it.
const AGREEING: &[(&str, &str)] = &[
    (
        "released_before_the_address",
        "long w(T *t) { k_free(t); d_len(&(t)->n); return 0; }",
    ),
    (
        "owned_local_released_before_the_address",
        "long w(void) { T *t = k_alloc(sizeof *t); if (!t) return 0; \
           k_free(t); d_len(&(t)->n); return 0; }",
    ),
    (
        "reassigned_from_another_formal",
        "long w(T *t, T *u) { t = u; d_len(&(t)->n); return 0; }",
    ),
    (
        "owned_local_scalar_read",
        "long w(char *buf) { T *t = k_alloc(sizeof *t); if (!t) return 0; \
           d_copy(buf, buf, t->n); k_free(t); return 0; }",
    ),
    (
        "formal_scalar_read_then_release",
        "long w(T *t, char *buf) { d_copy(buf, buf, t->n); k_free(t); return 0; }",
    ),
];

/// Every shape the rule leaves refused, through an alias spelling. Each is
/// never `Safe`.
const REFUSED: &[(&str, &str)] = &[
    (
        "union_alias",
        "long w(u_t *t) { d_len(&t->n); k_free(t); return 0; }",
    ),
    // Deliberate pin update, card W44-CALL-ARGUMENT-UNTYPED-ACTUAL: a scalar
    // member of a record with an unreadable sibling is addressable, so
    // `&t->n` alone is `Safe`; the same address after the release is not.
    (
        "incomplete_alias",
        "long w(n_t *t) { k_free(t); d_len(&t->n); return 0; }",
    ),
    (
        "pointer_member_address",
        "long w(t_t *t) { d_len(&t->name); k_free(t); return 0; }",
    ),
    (
        "base_redeclared_in_an_inner_scope",
        "long w(t_t *t) { { t_t *t = 0; (void)t; } d_len(&t->n); k_free(t); return 0; }",
    ),
    (
        "consuming_position",
        "long w(t_t *t) { d_consume(&t->n); k_free(t); return 0; }",
    ),
    (
        "uncontracted_callee",
        "long w(t_t *t) { ext2((int)t->n); k_free(t); return 0; }",
    ),
];

/// A forward alias beside its defining one: rule 61's table agrees.
const FORWARD: &str = "long w(void) { fwd_t *t = k_alloc(sizeof *t); if (!t) return 0; \
     d_len(&t->n); k_free(t); return 0; }";

#[test]
fn an_alias_spelled_base_another_event_binds_reads_as_its_keyword_spelling() {
    if !clang_available() {
        return;
    }
    for (label, body) in ACCEPTED {
        let (alias, keyword) = spellings(body);
        let keyword = run(&keyword);
        assert_eq!(
            keyword.status,
            AnalysisStatus::Safe,
            "{label} keyword: {keyword:?}"
        );
        let alias = run(&alias);
        assert_eq!(
            alias.status,
            AnalysisStatus::Safe,
            "{label} alias: {alias:?}"
        );
    }
    let forward = run(FORWARD);
    assert_eq!(forward.status, AnalysisStatus::Safe, "{forward:?}");
}

#[test]
fn every_other_alias_spelling_keeps_its_refusal() {
    if !clang_available() {
        return;
    }
    for (label, body) in REFUSED {
        let run = run(body);
        assert_ne!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
    }
}

#[test]
fn the_flow_obligation_decides_as_for_the_keyword_spelling() {
    if !clang_available() {
        return;
    }
    for (label, body) in AGREEING {
        let (alias, keyword) = spellings(body);
        let keyword = run(&keyword);
        let alias = run(&alias);
        assert_eq!(
            alias.status, keyword.status,
            "{label}: {alias:?} {keyword:?}"
        );
        assert_eq!(
            alias.descriptions, keyword.descriptions,
            "{label}: {alias:?} {keyword:?}"
        );
    }
}

/// `tests/k1_call_actual_access.rs`'s declarations, byte for byte, for the
/// rows migrated from that unlocked suite.
const K1_DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const void *s); \
void *d_copy(void *dst, const void *src, __SIZE_TYPE__ n); \
void d_consume(void *p); \
typedef union { char b[40]; long a; } mtx_t; \
typedef struct t { mtx_t lock; long n; char *name; struct t *next; long a[4]; } t_t;";

/// The rows of `tests/k1_call_actual_access.rs` (an unlocked legacy suite)
/// that pinned this follow-up's residual and that rule 61b moves; migrated
/// here, under this lock, rather than edited in place.
const MIGRATED: &[(&str, &str)] = &[
    (
        "released_after_the_address",
        "long w(t_t *t) {\n d_len(&(t)->n);\n k_free(t);\n return 0;\n}",
    ),
    (
        "released_before_the_address",
        "long w(t_t *t) {\n k_free(t);\n d_len(&(t)->n);\n return 0;\n}",
    ),
    (
        "owned_local",
        "long w(void) {\n t_t *t = k_alloc(sizeof *t);\n if (!t)\n  return 0;\n d_len(&(t)->n);\n k_free(t);\n return 0;\n}",
    ),
    (
        "owned_local_released_first",
        "long w(void) {\n t_t *t = k_alloc(sizeof *t);\n if (!t)\n  return 0;\n k_free(t);\n d_len(&(t)->n);\n return 0;\n}",
    ),
    (
        "whole_address_elsewhere",
        "void g(t_t **p);\nlong w(t_t *t) {\n g(&(t));\n d_len(&(t)->n);\n return 0;\n}",
    ),
    (
        "incremented",
        "long w(t_t *t) {\n (t)++;\n d_len(&(t)->n);\n return 0;\n}",
    ),
    (
        "released_root_in_a_condition",
        "long w(t_t *t) {\n k_free(t);\n if (d_len(&(t)->n))\n  return 1;\n return 0;\n}",
    ),
];

/// Integration fix FQ6 (the FL-05 cast boundary, as for rule 61a's controls
/// in `tests/typedef_alias_actual.rs`): a cast over a member address through
/// an alias-spelled base another event binds. Hook H-U (rule 12h (3)) lowers
/// such a statement with no member-address alias table, so a cast rule 10k's
/// FL-05 amendment refuses (a `union` pointee, a `punned-view`) is never read
/// back into `&B->F` through the alias. Measured before the fix as well: every
/// body here, both spellings, kept the gate's refusal; the byte view and the
/// keyword spellings are pinned as measured. `T` stands for the base's type.
const CAST_CONTROLS: &[(&str, &str)] = &[
    (
        "union_pointee",
        "long w(T *t) { d_len((mtx_t *)&t->n); k_free(t); return 0; }",
    ),
    (
        "punned_view",
        "long w(T *t) { d_len((int *)&t->n); k_free(t); return 0; }",
    ),
    (
        "owned_local_union_pointee",
        "long w(void) { T *t = k_alloc(sizeof *t); if (!t) return 0; \
           d_len((mtx_t *)&t->n); k_free(t); return 0; }",
    ),
    (
        "owned_local_punned_view",
        "long w(void) { T *t = k_alloc(sizeof *t); if (!t) return 0; \
           d_len((int *)&t->n); k_free(t); return 0; }",
    ),
    (
        "byte_view",
        "long w(T *t) { d_len((void *)&t->n); k_free(t); return 0; }",
    ),
];

#[test]
fn a_cast_the_typed_actual_refuses_is_never_read_through_the_alias() {
    if !clang_available() {
        return;
    }
    for (label, body) in &CAST_CONTROLS[..4] {
        let (alias, _) = spellings(body);
        let run = run_in(K1_DECLARATIONS, &alias);
        assert_ne!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
        assert!(
            run.descriptions
                .iter()
                .any(|text| text == "indirect memory access is outside the resource projection"),
            "{label}: {run:?}"
        );
    }
}

/// Every case's verdict, complete diagnostic vector, source digest and
/// contract digest, pinned by `locks/typedef_alias_member_address.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("descriptor_generic.qv", DESCRIPTOR),
        ("derived_result_generic.qv", DERIVED),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("typedef_alias_member_address");
    let mut cases = Vec::new();
    for (label, body) in ACCEPTED {
        let (alias, keyword) = spellings(body);
        cases.push((DECLARATIONS, format!("accepted_{label}"), alias));
        cases.push((DECLARATIONS, format!("control_keyword_{label}"), keyword));
    }
    for (label, body) in AGREEING {
        let (alias, keyword) = spellings(body);
        cases.push((DECLARATIONS, format!("agreeing_{label}"), alias));
        cases.push((DECLARATIONS, format!("agreeing_keyword_{label}"), keyword));
    }
    for (label, body) in REFUSED {
        cases.push((DECLARATIONS, format!("refused_{label}"), (*body).to_owned()));
    }
    cases.push((
        DECLARATIONS,
        "accepted_forward_and_defining_alias".to_owned(),
        FORWARD.to_owned(),
    ));
    for (label, body) in MIGRATED {
        cases.push((
            K1_DECLARATIONS,
            format!("migrated_k1_{label}"),
            (*body).to_owned(),
        ));
    }
    for (label, body) in CAST_CONTROLS {
        let (alias, keyword) = spellings(body);
        cases.push((K1_DECLARATIONS, format!("cast_alias_{label}"), alias));
        cases.push((K1_DECLARATIONS, format!("cast_keyword_{label}"), keyword));
    }
    for (declarations, id, source) in &cases {
        let measured = run_in(declarations, source);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id.as_str(),
            "w",
            "descriptor_generic+derived_result_generic",
            &contracts_sha,
            &format!("{declarations}\n{source}\n"),
            verdict,
            measured.descriptions,
        );
    }
    assert_eq!(session.len(), 40);
    session.verify_or_emit(include_str!(
        "locks/typedef_alias_member_address.verdicts.lock"
    ));
}
