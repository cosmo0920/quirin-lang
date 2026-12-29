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

//! Card **MAY-ALIAS-TYPEDEF-RECORD** (gateway rule 5f amended): two pointers to
//! one record are related however their types are spelled.
//!
//! At the base `int w(S *p, S *q) { k_free(q); return p->n; }` was `Safe` for
//! `typedef struct s { … } S`, and `Unknown` for `struct s *`. Each spelling
//! below is measured with each access. `Safe` here is `Safe` over synthetic
//! trusted declarations and promotes nothing.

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
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

const CALLEES: &str = "void k_free(void *p); void k_look(void *p); void *k_new(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "typedef_record_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent typedef-record-alias test: {reason}");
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

/// The status and sorted diagnostic keys of `w` in `unit`; reports each case
/// to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn outcome(unit: &str) -> (&'static str, Vec<String>) {
    let source = format!("{CALLEES}\n{unit}");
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
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

/// Every case is measured before the test fails, so a failure lists all.
fn expect_all(units: &[String], accepted: impl Fn(&str, &[String]) -> bool) {
    if !clang_available() {
        return;
    }
    let wrong = units
        .iter()
        .filter_map(|unit| {
            let (status, keys) = outcome(unit);
            (!accepted(status, &keys)).then(|| format!("{unit}: {status} {keys:?}"))
        })
        .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The five accesses of the follow-up.
const READS: &[&str] = &["p->n", "(*p).n", "p[i].n", "p[0].n", "(p + i)->n"];

/// `declarations`, then the declared formals `p` and `q`.
const RELATED: &[(&str, &str, &str)] = &[
    ("struct s { int n; };", "struct s *p", "struct s *q"),
    ("typedef struct s { int n; } S;", "S *p", "S *q"),
    ("typedef struct s { int n; } S;", "const S *p", "S *q"),
    ("typedef struct s { int n; } S;", "S const *p", "S *q"),
    ("typedef struct s { int n; } S;", "volatile S *p", "S *q"),
    (
        "typedef struct s { int n; } S;",
        "S *const p",
        "S *restrict q",
    ),
    ("typedef struct s { int n; } S;", "struct s *p", "S *q"),
    ("typedef struct s { int n; } S;", "S *p", "struct s *q"),
    ("typedef struct { int n; } S;", "S *p", "S *q"),
    ("typedef struct s S; struct s { int n; };", "S *p", "S *q"),
    (
        "typedef struct s { int n; } S; typedef S T;",
        "T *p",
        "T *q",
    ),
    (
        "typedef struct s { int n; } S; typedef S T;",
        "S *p",
        "T *q",
    ),
    ("typedef struct { int n; } S; typedef S T;", "S *p", "T *q"),
    (
        "typedef struct s { int n; } S; typedef struct s R;",
        "S *p",
        "R *q",
    ),
    ("typedef struct s { int n; } S; typedef S *P;", "P p", "P q"),
    (
        "typedef struct s { int n; } S; typedef S *P;",
        "P p",
        "S *q",
    ),
    ("typedef struct s { int n; } S, *P;", "P p", "S *q"),
    ("typedef struct { int n; } S, *P;", "P p", "S *q"),
    ("typedef struct { int n; } *P;", "P p", "const P q"),
    (
        "typedef struct s { int n; } S; typedef const S C;",
        "C *p",
        "S *q",
    ),
    (
        "typedef struct s { int n; } S; typedef struct s S;",
        "S *p",
        "S *q",
    ),
    (
        "typedef struct s { int n; } __attribute__((aligned(8))) S;",
        "S *p",
        "S *q",
    ),
    (
        "typedef struct s { int n; } S __attribute__((aligned(8)));",
        "S *p",
        "S *q",
    ),
    ("struct s { int n; } typedef S;", "S *p", "S *q"),
    ("typedef struct s { int n; } S;", "S p[]", "S *q"),
    (
        "typedef struct s { int n; } S; typedef S A[1];",
        "A p",
        "S *q",
    ),
    (
        "union u { int n; long long m; };",
        "union u *p",
        "union u *q",
    ),
    ("typedef union u { int n; long long m; } U;", "U *p", "U *q"),
    ("typedef union { int n; long long m; } U;", "U *p", "U *q"),
];

fn cells(rows: &[(&str, &str, &str)], body: &dyn Fn(&str) -> String) -> Vec<String> {
    rows.iter()
        .flat_map(|(declarations, p, q)| {
            READS.iter().map(move |read| {
                format!("{declarations} int w({p}, {q}, int i) {{ {} }}", body(read))
            })
        })
        .collect()
}

fn aliased(status: &str, keys: &[String]) -> bool {
    status == "Unknown" && keys.iter().any(|key| key == "unknown_alias:p/q")
}

#[test]
fn a_released_name_of_the_record_refuses_every_spelling() {
    expect_all(
        &cells(RELATED, &|read| format!("k_free(q); return {read};")),
        aliased,
    );
}

const S: &str = "typedef struct s { int n; struct s *next; } S; typedef struct r { int n; } R;";

fn over_s(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|row| format!("{S} {row}")).collect()
}

/// Every access that reads or writes the record, in every statement position.
#[test]
fn every_use_of_the_record_keeps_the_obligation() {
    expect_all(
        &over_s(&[
            "void w(S *p, S *q) { k_free(q); k_look(p); }",
            "void w(S *p, S *q) { k_free(q); k_look(p->next); }",
            "void w(S *p, S *q) { k_free(q); p->n = 1; }",
            "void w(S *p, S *q) { k_free(q); (*p).n = 1; }",
            "void w(S *p, S *q) { k_free(q); p->n++; }",
            // The record of a dereference, as Clang's tree gives it.
            "typedef S T; void w(T *p, S *q) { k_free(q); (*p).n = 1; }",
            "typedef S T; void w(T *p, S *q, int i) { k_free(q); p[i].n = 1; }",
            "typedef S *P; void w(P p, S *q) { k_free(q); (*p).n = 1; }",
            "typedef _Atomic(int) I; void w(S *const p, S *q) { k_free(q); (*p).n = 1; }",
            "typedef union u { int n; char c; } U; void w(U *p, U *q) { k_free(q); (*p).n = 1; }",
            "union u { int n; char c; }; void w(union u *p, union u *q) { k_free(q); (*p).n = 1; }",
            "typedef __typeof__(struct s) Y; void w(Y *p, S *q) { k_free(q); (*p).n = 1; }",
            "int w(S *p, S *q) { k_free(q); if (p->n) { return 1; } return 0; }",
            "int w(S *p, S *q) { int k; k_free(q); k = p->n; return k; }",
            "int w(S *p, S *q) { k_free(q); int k = p->n; return k; }",
            "int w(S *p, S *q) { k_free(q); while (p->n > 0) { return 1; } return 0; }",
            "int w(S *p, S *q) { k_free(q); return p->next->n; }",
            // Locals, one of them and both.
            "int w(S *q) { S *p = q; k_free(q); return p->n; }",
            "int w(S *a) { S *p, *q; p = a; q = a; k_free(q); return p->n; }",
            // A release on one path only.
            "int w(S *p, S *q, int k) { if (k) { k_free(q); } return p->n; }",
        ]),
        aliased,
    );
}

/// A type the reader cannot say the record of is related to every record
/// pointer (`QCore.MayAlias.an_unread_type_relates_to_every_class`).
#[test]
fn a_type_that_is_not_read_is_not_unrelated() {
    expect_all(
        &over_s(&[
            // `typeof` names the record without spelling it.
            "typedef __typeof__(struct s) Y; int w(Y *p, S *q) { k_free(q); return p->n; }",
            "typedef __typeof__(struct s) Y; int w(S *p, Y *q) { k_free(q); return p->n; }",
            // `S` names another record inside the body.
            "int w(void *v, S *q) { typedef struct r S; S *p = v; k_free(q); return p->n; }",
            "int w(S *p, void *v) { typedef struct r S; S *q = v; k_free(q); return p->n; }",
        ]),
        aliased,
    );
}

/// A name with two declarations has the record of each.
#[test]
fn a_shadowed_name_keeps_the_record_of_each_declaration() {
    expect_all(
        &over_s(&[
            "int w(S *p, S *q, int i) { { int p = i; i = p; } k_free(q); return p->n; }",
            "int w(S *p, S *q, R *r) { { R *p = r; k_look(p); } k_free(q); return p->n; }",
            // A local named as the typedef hides it after the declarations.
            "int w(S *p, S *q) { int S = 1; k_free(q); return p->n + S; }",
        ]),
        aliased,
    );
}

/// A view of a `void *` as the record has no class of its own, so the reader
/// refuses it where another name has that record.
#[test]
fn a_view_as_the_typedef_is_refused_as_the_plain_spelling() {
    expect_all(
        &over_s(&[
            "int w(void *v, struct s *q) { int k; k = ((struct s *) v)->n; return k; }",
            "int w(void *v, S *q) { int k; k = ((S *) v)->n; return k; }",
            "int w(void *v, S *q) { int k; k = ((struct s *) v)->n; return k; }",
            "int w(void *v, struct s *q) { int k; k = ((const S *) v)->n; return k; }",
            "int w(void *v, S *q) { k_free(q); if (((S *) v)->n) { return 1; } return 0; }",
            "typedef __typeof__(struct s) Y; \
             int w(void *v, Y *q) { int k; k = ((S *) v)->n; return k; }",
            "int w(void *v, const struct s *q) { int k; k = ((S *) v)->n; return k; }",
            "typedef const struct s C; int w(void *v, C *q) { int k; k = ((S *) v)->n; return k; }",
            "typedef S T; int w(void *v, T *q) { int k; k = ((S *) v)->n; return k; }",
            "union u { int n; char c; }; \
             int w(void *v, union u *q) { int k; k = ((union u *) v)->n; return k; }",
            // `D` has two meanings in the unit.
            "typedef struct s D; int w(void *v, D *q) { typedef struct r D; int k; \
             k = ((S *) v)->n; return k; }",
        ]),
        |status, _| status == "Unknown",
    );
}

/// What the relation must not touch.
#[test]
fn an_unrelated_or_discharged_pair_keeps_its_answer() {
    expect_all(
        &over_s(&[
            // Another record, a scalar, no record at all.
            "int w(S *p, R *q) { k_free(q); return p->n; }",
            "typedef S *PS; typedef R *PR; int w(PS p, PR q) { k_free(q); return p->n; }",
            "typedef int I; int w(S *p, I *q) { k_free(q); return p->n; }",
            "typedef struct { int n; } A; typedef struct { int n; } B; \
             int w(A *p, B *q) { k_free(q); return p->n; }",
            // Note: `int w(S *p, void *q) { k_free(q); return p->n; }` is now
            // refused by card MAY-ALIAS-VOID-RELEASE (tested in `void_release_alias.rs`).
            "int w(S p, S *q) { k_free(q); return p.n; }",
            "int w(void *v, R *q) { int k; k = ((S *) v)->n; return k; }",
            "struct o; int w(void *v, struct o *q) { int k; k = ((S *) v)->n; return k; }",
            // The released name itself is read by another rule; no release.
            "int w(S *p, S *q) { return p->n + q->n; }",
            // A product is no declaration.
            "int w(S *p, int a, int b) { k_look(p); if (a * b) { return 1; } return p->n; }",
            // Card MAY-ALIAS-REPEATED-TYPEDEF-UNREAD: opaque `O` keeps its tag
            // `struct o` and is unrelated to `S` (`struct s`).
            "typedef struct o O; int w(void *v, O *q) { int k; k = ((S *) v)->n; return k; }",
        ]),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

/// The two discharges of the rule apply to a typedef as to its record. The
/// diagnostics that stay are the plain spelling's own.
#[test]
fn a_discharge_of_the_rule_covers_the_typedef() {
    expect_all(
        &["struct s", "S"]
            .iter()
            .flat_map(|ty| {
                [
                    "int w(TY *p, TY *q) { if (p != q) { k_free(q); return p->n; } return 0; }",
                    "int w(TY *p, TY *q) { if (p == q) { return 0; } k_free(q); return p->n; }",
                    "int w(void) { TY *p = k_new(); TY *q; int k; if (!p) { return 0; } \
                     q = k_new(); if (!q) { k_free(p); return 0; } \
                     k_free(q); k = p->n; k_free(p); return k; }",
                ]
                .map(|body| format!("{S} {}", body.replace("TY", ty)))
            })
            .collect::<Vec<_>>(),
        |_, keys| !keys.iter().any(|key| key == "unknown_alias:p/q"),
    );
}

/// The released object was acquired here after `q` was last bound and never
/// copied to `q`, so `q` cannot alias it. Discharged by card
/// `MAY-ALIAS-RELEASED-HERE` for both `struct s` and typedef `S` spellings.
#[test]
fn a_release_of_an_object_acquired_here_is_still_refused() {
    expect_all(
        &["struct s", "S"].map(|ty| {
            format!(
                "{S} int w({ty} *q) {{ {ty} *p = k_new(); int k = 0; \
                 if (!p) {{ return 0; }} k_free(p); k = q->n; return k; }}"
            )
        }),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

/// The same declarations with no release, and with the read first.
#[test]
fn a_related_pair_refuses_nothing_by_itself() {
    expect_all(
        &RELATED
            .iter()
            // A volatile read into a local is outside the projection.
            .filter(|(_, p, _)| !p.starts_with("volatile"))
            .flat_map(|(declarations, p, q)| {
                [
                    format!("{declarations} int w({p}, {q}, int i) {{ return p->n; }}"),
                    format!(
                        "{declarations} int w({p}, {q}, int i) \
                         {{ i = p->n; k_free((void *) q); return i; }}"
                    ),
                ]
            })
            .collect::<Vec<_>>(),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("typedef_record_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "typedef_record_alias",
        "w",
        "typedef_record_alias",
        &contracts_sha,
        &[
            (
                "a_released_name_of_the_record_refuses_every_spelling",
                a_released_name_of_the_record_refuses_every_spelling,
            ),
            (
                "every_use_of_the_record_keeps_the_obligation",
                every_use_of_the_record_keeps_the_obligation,
            ),
            (
                "a_type_that_is_not_read_is_not_unrelated",
                a_type_that_is_not_read_is_not_unrelated,
            ),
            (
                "a_shadowed_name_keeps_the_record_of_each_declaration",
                a_shadowed_name_keeps_the_record_of_each_declaration,
            ),
            (
                "a_view_as_the_typedef_is_refused_as_the_plain_spelling",
                a_view_as_the_typedef_is_refused_as_the_plain_spelling,
            ),
            (
                "an_unrelated_or_discharged_pair_keeps_its_answer",
                an_unrelated_or_discharged_pair_keeps_its_answer,
            ),
            (
                "a_discharge_of_the_rule_covers_the_typedef",
                a_discharge_of_the_rule_covers_the_typedef,
            ),
            (
                "a_release_of_an_object_acquired_here_is_still_refused",
                a_release_of_an_object_acquired_here_is_still_refused,
            ),
            (
                "a_related_pair_refuses_nothing_by_itself",
                a_related_pair_refuses_nothing_by_itself,
            ),
        ],
    );
    assert_eq!(session.len(), 257);
    session.verify_or_emit(include_str!("locks/typedef_record_alias.verdicts.lock"));
}
