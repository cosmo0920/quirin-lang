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

//! Card **MAY-ALIAS-FILE-SCOPE-NAME** (gateway rule 5f amended): a record read
//! through a file-scope name after a release of another name of its record, and
//! the reverse.
//!
//! At the base `struct s *g; int w(struct s *q) { k_free(q); return g->n; }` was
//! `Safe`, for either spelling of the record. `Safe` here is `Safe` over
//! synthetic trusted declarations and promotes nothing.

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
        "file_scope_record_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent file-scope-record-alias test: {reason}");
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

/// The records of every case, plain and through typedefs. `%s` and `%h` in a
/// case spell them.
const SPELLINGS: &[(&str, &str, &str)] = &[
    (
        "struct s { int n; struct s *next; int arr[4]; }; \
         struct h { struct s *m; struct s *a[4]; struct s **pp; struct h *up; int k; \
         struct s e; struct { struct s *m; } i; }; struct r { int n; };",
        "struct s",
        "struct h",
    ),
    (
        "typedef struct s { int n; struct s *next; int arr[4]; } S; \
         typedef struct h { S *m; S *a[4]; S **pp; struct h *up; int k; S e; \
         struct { S *m; } i; } H; struct r { int n; };",
        "S",
        "H",
    ),
];

fn spelled(rows: &[&str]) -> Vec<String> {
    SPELLINGS
        .iter()
        .flat_map(|(declarations, s, h)| {
            rows.iter()
                .map(move |row| format!("{declarations} {}", row.replace("%s", s).replace("%h", h)))
        })
        .collect()
}

/// `Unknown`, for a read of `place` after a release of `peer`.
fn aliased(place: &str, peer: &str) -> impl Fn(&str, &[String]) -> bool {
    let key = format!("unknown_alias:{place}/{peer}");
    move |status, keys| status == "Unknown" && keys.contains(&key)
}

/// Every expression of `reads` in every position a statement reads it from.
fn positions(reads: &[&str], formals: &str, before: &str) -> Vec<String> {
    reads
        .iter()
        .flat_map(|read| {
            [
                format!("int w({formals}) {{ {before} return READ; }}"),
                format!("int w({formals}) {{ {before} if (READ) {{ return 1; }} return 0; }}"),
                format!("int w({formals}) {{ int k; {before} k = READ; return k; }}"),
                format!("int w({formals}) {{ {before} int k = READ; return k; }}"),
                format!("int w({formals}) {{ {before} while (READ > 0) {{ return 1; }} return 0; }}"),
                format!("int w({formals}) {{ {before} return i ? READ : 0; }}"),
                format!(
                    "int w({formals}) {{ {before} switch (READ) {{ case 1: return 1; }} return 0; }}"
                ),
            ]
            .map(|row| row.replace("READ", read))
        })
        .collect()
}

fn refs(rows: &[String]) -> Vec<&str> {
    rows.iter().map(String::as_str).collect()
}

/// The accesses of the follow-up, through a file-scope `g`.
#[test]
fn a_file_scope_name_is_read_after_a_release_of_its_record() {
    let rows = positions(
        &[
            "g->n",
            "(*g).n",
            "g[i].n",
            "g[0].n",
            "(g + i)->n",
            "g->arr[i]",
        ],
        "%s *q, int i",
        "k_free(q);",
    )
    .iter()
    .map(|row| format!("%s *g; {row}"))
    .collect::<Vec<_>>();
    expect_all(&spelled(&refs(&rows)), aliased("g", "q"));
}

/// A write, an argument, an `extern` or `static` name and a release on one path.
#[test]
fn every_use_of_a_file_scope_record_keeps_the_obligation() {
    expect_all(
        &spelled(&[
            "%s *g; void w(%s *q) { k_free(q); g->n = 1; }",
            "%s *g; void w(%s *q) { k_free(q); (*g).n = 1; }",
            "%s *g; void w(%s *q) { k_free(q); g->n++; }",
            "%s *g; void w(%s *q) { k_free(q); k_look(g); }",
            "%s *g; void w(%s *q) { k_free(q); k_look(&g->arr[1]); }",
            "%s *g; void w(%s *q) { k_free(q); k_look(g->arr); }",
            "%s *g; void w(%s *q) { k_free(q); k_look(&g->n); }",
            "extern %s *g; int w(%s *q) { k_free(q); return g->n; }",
            "static %s *g; int w(%s *q) { k_free(q); return g->n; }",
            "%s *g; int w(%s *q, int k) { if (k) { k_free(q); } return g->n; }",
            "%s *g; int w(%s *q) { if (g != q) { k_free(q); return g->n; } return 0; }",
            // Two file-scope names, and one name that is both.
            "%s *g, *q; int w(void) { k_free(q); return g->n; }",
        ]),
        aliased("g", "q"),
    );
}

/// A release through a file-scope name reaches the names of the body.
#[test]
fn a_release_through_a_file_scope_name_refuses_a_read_of_the_body() {
    expect_all(
        &spelled(&[
            "%s *g; int w(%s *p) { k_free(g); return p->n; }",
            "%s *g; void w(%s *p) { k_free(g); k_look(p); }",
            // A callee can change `g` after the test.
            "%s *g; int w(%s *p) { if (p != g) { k_look(p); k_free(g); return p->n; } return 0; }",
            // The same, where a `g` of the body gives the test two names it reads.
            "%s *g; int w(%s *p, %s *r) { { %s *g = r; k_look(g); } \
             if (p != g) { k_look(p); k_free(g); return p->n; } return 0; }",
        ]),
        aliased("p", "g"),
    );
    expect_all(
        &spelled(&["%s *g; int w(%s *q) { { %s *g = q; k_free(g); } return g->n; }"]),
        aliased("g", "g"),
    );
}

/// Where the read stands among the releases, on one line and over several.
#[test]
fn a_read_that_may_follow_the_release_is_refused() {
    expect_all(
        &spelled(&[
            "%s *g; int w(%s *q) { return (k_free(q), g->n); }",
            // The order of the text is not the order of one expression.
            "%s *g; void w(%s *q) { g->n ? k_free(q) : k_look(q); }",
            "%s *g; void w(%s *q) { k_free(q); (void) g->n; }",
            "%s *g; void w(%s *q) {\n  k_free(q);\n  (void) g->n;\n}",
            "%s *g; int w(%s *q) {\n  int i = 0;\n  while (g->n) {\n    k_free(q);\n    i = 1;\n  }\n  return i;\n}",
            "%s *g; int w(%s *q) { int i = 0; do { i = g->n; k_free(q); } while (i); return i; }",
            "%s *g; int w(%s *q) { for (int i = 0; i < 3; i = g->n) { k_free(q); } return 0; }",
            "%s *g; int w(%s *q) { int k = 0; again: if (g->n) { k = 1; } k_free(q); \
             if (k) { goto again; } return k; }",
        ]),
        aliased("g", "q"),
    );
}

/// What the relation must not touch.
#[test]
fn an_unrelated_or_earlier_file_scope_read_keeps_its_answer() {
    expect_all(
        &spelled(&[
            "%s *g; int w(%s *q) { int i = g->n; k_free(q); return i; }",
            "%s *g; int w(%s *q) {\n  int i = g->n;\n  k_free(q);\n  return i;\n}",
            "%s *g; int w(%s *q) { int i; i = g->n; k_free(q); return i; }",
            "struct r *g; int w(%s *q) { k_free(q); return g->n; }",
            "%s g; int w(%s *q) { k_free(q); return g.n; }",
            "int g; int w(%s *q) { k_free(q); return g; }",
            "%s *g; int w(%s *q) { k_free(q); return sizeof(*g) == 4; }",
            "%s *g; int w(struct r *r) { k_free((void *)r); return g->n; }",
            "%s *g; int w(%s *q, int g) { k_free(q); return g; }",
            "%s *g; int w(%s *q) { k_look(q); return g->n; }",
        ]),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

/// A file-scope name of a type that is not read is related to every record.
#[test]
fn a_file_scope_type_that_is_not_read_is_not_unrelated() {
    expect_all(
        &spelled(&[
            "__typeof__(%s) *g; int w(%s *q) { k_free(q); return g->n; }",
            "%s *g; int w(void *q) { k_free(q); return g->n; }",
        ]),
        aliased("g", "q"),
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("file_scope_record_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "file_scope_record_alias",
        "w",
        "file_scope_record_alias",
        &contracts_sha,
        &[
            (
                "a_file_scope_name_is_read_after_a_release_of_its_record",
                a_file_scope_name_is_read_after_a_release_of_its_record,
            ),
            (
                "every_use_of_a_file_scope_record_keeps_the_obligation",
                every_use_of_a_file_scope_record_keeps_the_obligation,
            ),
            (
                "a_release_through_a_file_scope_name_refuses_a_read_of_the_body",
                a_release_through_a_file_scope_name_refuses_a_read_of_the_body,
            ),
            (
                "a_read_that_may_follow_the_release_is_refused",
                a_read_that_may_follow_the_release_is_refused,
            ),
            (
                "an_unrelated_or_earlier_file_scope_read_keeps_its_answer",
                an_unrelated_or_earlier_file_scope_read_keeps_its_answer,
            ),
            (
                "a_file_scope_type_that_is_not_read_is_not_unrelated",
                a_file_scope_type_that_is_not_read_is_not_unrelated,
            ),
        ],
    );
    assert_eq!(session.len(), 158);
    session.verify_or_emit(include_str!("locks/file_scope_record_alias.verdicts.lock"));
}
