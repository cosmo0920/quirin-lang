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

//! Card **MAY-ALIAS-POINTER-MEMBER-TEST** (gateway rule 5f amended): a pointer
//! member read of one name of the body, after a release of another name of its
//! record.
//!
//! At the base `k_free(q); if (p->next) { return 1; }` and
//! `k_free(q); return p->next == 0;` were `Safe`. `Safe` here is `Safe` over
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
        "pointer_member_test_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent pointer-member-test-alias test: {reason}");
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

/// The record of every case, plain, through a typedef and as a union (last:
/// no union is `Safe` here for a reason of its own). `%s` spells it.
const SPELLINGS: &[(&str, &str)] = &[
    (
        "struct s { int n; struct s *next; int *data; struct s *a[4]; }; struct r { int n; struct r *next; };",
        "struct s",
    ),
    (
        "typedef struct s { int n; struct s *next; int *data; struct s *a[4]; } S; \
         struct r { int n; struct r *next; };",
        "S",
    ),
    (
        "union s { int n; union s *next; int *data; union s *a[4]; }; struct r { int n; struct r *next; };",
        "union s",
    ),
];

fn spelled(rows: &[&str]) -> Vec<String> {
    spelled_as(SPELLINGS, rows)
}

fn structures(rows: &[&str]) -> Vec<String> {
    spelled_as(&SPELLINGS[..2], rows)
}

fn spelled_as(spellings: &[(&str, &str)], rows: &[&str]) -> Vec<String> {
    spellings
        .iter()
        .flat_map(|(declarations, s)| {
            rows.iter()
                .map(move |row| format!("{declarations} {}", row.replace("%s", s)))
        })
        .collect()
}

/// `Unknown`, for a read of `p` after a release of `q`.
fn aliased(status: &str, keys: &[String]) -> bool {
    status == "Unknown" && keys.iter().any(|key| key == "unknown_alias:p/q")
}

fn safe(status: &str, keys: &[String]) -> bool {
    status == "Safe" && keys.is_empty()
}

/// Every test of `reads` in every position a statement makes one.
fn tests_of(reads: &[&str]) -> Vec<String> {
    reads
        .iter()
        .flat_map(|read| {
            [
                "if (READ) { return 1; } return 0;",
                "if (!READ) { return 1; } return 0;",
                "if (READ == 0) { return 1; } return 0;",
                "if (0 != READ) { return 1; } return 0;",
                "if (i && READ) { return 1; } return 0;",
                "while (READ) { return 1; } return 0;",
                "return READ == 0;",
                "return READ != 0;",
                "return !READ;",
                "return READ ? 1 : 0;",
                "int k = READ == 0; return k;",
            ]
            .map(|row| {
                format!(
                    "int w(%s *p, %s *q, int i) {{ k_free(q); {} }}",
                    row.replace("READ", read)
                )
            })
        })
        .collect()
}

/// The two shapes of the follow-up, in every spelling of the access.
#[test]
fn a_pointer_member_is_tested_after_a_release_of_its_record() {
    let rows = tests_of(&[
        "p->next",
        "(*p).next",
        "(p)->next",
        "p[0].next",
        "p[i].next",
        "p->data",
        "p->a[0]",
    ]);
    let rows = rows.iter().map(String::as_str).collect::<Vec<_>>();
    expect_all(&spelled(&rows), aliased);
}

/// One release on some path is enough, and so is one a loop repeats.
#[test]
fn a_release_on_one_path_reaches_the_test() {
    expect_all(
        &spelled(&[
            "int w(%s *p, %s *q, int c) { if (c) { k_free(q); } if (p->next) { return 1; } return 0; }",
            "int w(%s *p, %s *q) {\n  int i = 0;\n  while (p->next) {\n    k_free(q);\n    i = 1;\n  }\n  return i;\n}",
            // The same loops on one line.
            "int w(%s *p, %s *q) { int i = 0; while (p->next) { k_free(q); i = 1; } return i; }",
            "int w(%s *p, %s *q) { int i = 0; again: if (p->next) { return i; } k_free(q); i = 1; goto again; }",
            // The first clause of a `for` is no part of the loop, its body is.
            "int w(%s *p, %s *q) { int i; for (i = 0; i < 2; i = i + 1) { if (p->next) { return 1; } k_free(q); } return 0; }",
            // The arm of a test, the arm of a `switch` and a call made before.
            "int w(%s *p, %s *q) { k_free(q); if (p == q) { return p->next == 0; } return 0; }",
            "int w(%s *p, %s *q) { k_look(p); if (p != q) { k_free(q); } return p->next == 0; }",
            "int w(%s *p, %s *q, int c) { switch (c) { case 1: k_free(q); break; case 2: return p->next == 0; } return 0; }",
            "int w(%s *p, %s *q, int c) { switch (c) { case 1: k_free(q); case 2: return p->next == 0; } return 0; }",
            "int w(%s *p, %s *q, int c) { k_free(q); if (c) { return 0; } c = p->next == 0; k_look(p); return c; }",
            "int w(%s *a, %s *q) { %s *p = a; k_free(q); if (p->next) { return 1; } return 0; }",
            "int w(%s *p, %s *a) { %s *q = a; k_free(q); if (p->next) { return 1; } return 0; }",
            // The two names are one object.
            "int w(%s *p) { %s *q = p; k_free(q); if (p->next) { return 1; } return 0; }",
            // An inequality of one element says nothing of another.
            "int w(%s *p, %s *q, int i) { if (p != q) { k_free(q); if (p[i].next) { return 1; } } return 0; }",
            // A binding drops the inequality.
            "int w(%s *p, %s *q, %s *a) { if (p != q) { p = a; k_free(q); if (p->next) { return 1; } } return 0; }",
        ]),
        aliased,
    );
}

/// The two discharges of the typed rules hold here too.
#[test]
fn each_discharge_keeps_its_answer() {
    expect_all(
        &structures(&[
            "int w(%s *p, %s *q) {\n if (p != q) {\n k_free(q);\n if (p->next) {\n return 1;\n }\n \
             return 0;\n }\n k_free(q);\n return 0;\n}",
            "int w(%s *p, %s *q) {\n if (p == q) {\n k_free(q);\n return 0;\n }\n k_free(q);\n \
             return p->next == 0;\n}",
            "int w(%s *q) {\n int k = 0;\n %s *p = k_new();\n if (!p) {\n k_free(q);\n return 0;\n }\n \
             k_free(q);\n if (p->next) {\n k = 1;\n }\n k_free(p);\n return k;\n}",
            "int w(%s *q) {\n int k;\n %s *p = k_new();\n if (!p) {\n k_free(q);\n return 0;\n }\n \
             k_free(q);\n k = p->next == 0;\n k_free(p);\n return k;\n}",
            // Statements that share a line.
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p->next == 0; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p == q) { return 0; } else { return p->next == 0; } }",
            "int w(%s *p, %s *q) { if (p != q) { k_free(q); return p->n; } k_free(q); return 0; }",
            "int w(void) { %s *p = k_new(); %s *q; int k; if (!p) { return 0; } q = k_new(); if (!q) { k_free(p); return 0; } k_free(q); k = p->n; k_free(p); return k; }",
        ]),
        safe,
    );
}

/// An inequality with one name is kept beside a released file-scope name that
/// it cannot tell apart: only the second pair is refused.
#[test]
fn a_file_scope_peer_withholds_no_inequality() {
    expect_all(
        &spelled(&[
            "%s *g; int w(%s *p, %s *q) {\n if (p != q) {\n k_free(q);\n k_free(g);\n \
             return p->next == 0;\n }\n return 0;\n}",
        ]),
        |status, keys| {
            status == "Unknown"
                && keys.iter().any(|key| key == "unknown_alias:p/g")
                && !keys.iter().any(|key| key == "unknown_alias:p/q")
        },
    );
}

/// What the relation must not touch.
#[test]
fn an_unrelated_or_earlier_test_keeps_its_answer() {
    expect_all(
        &structures(&[
            "int w(%s *p, %s *q) { if (p->next) { k_free(q); return 1; } k_free(q); return 0; }",
            "int w(%s *p, %s *q) { int k = p->next == 0; k_free(q); return k; }",
            "int w(%s *p, %s *q) {\n  int k = p->next == 0;\n  k_free(q);\n  return k;\n}",
            "int w(%s *p, struct r *q) { k_free(q); return p->next == 0; }",
            "int w(struct r *p, %s *q) { k_free(q); if (p->next) { return 1; } return 0; }",
            "int w(%s *p, %s *q) { k_look(q); return p->next == 0; }",
            "int w(%s *p, %s *q) { k_free(q); return p == 0; }",
            "int w(%s *p, %s *q) { k_free(q); return sizeof(p->next) == 8; }",
            "int w(%s *p, %s *q, int c) { if (c) { k_free(q); return 0; } c = p->next == 0; k_free(q); return c; }",
        ]),
        safe,
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("pointer_member_test_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "pointer_member_test_alias",
        "w",
        "pointer_member_test_alias",
        &contracts_sha,
        &[
            (
                "a_pointer_member_is_tested_after_a_release_of_its_record",
                a_pointer_member_is_tested_after_a_release_of_its_record,
            ),
            (
                "a_release_on_one_path_reaches_the_test",
                a_release_on_one_path_reaches_the_test,
            ),
            (
                "each_discharge_keeps_its_answer",
                each_discharge_keeps_its_answer,
            ),
            (
                "a_file_scope_peer_withholds_no_inequality",
                a_file_scope_peer_withholds_no_inequality,
            ),
            (
                "an_unrelated_or_earlier_test_keeps_its_answer",
                an_unrelated_or_earlier_test_keeps_its_answer,
            ),
        ],
    );
    assert_eq!(session.len(), 313);
    session.verify_or_emit(include_str!(
        "locks/pointer_member_test_alias.verdicts.lock"
    ));
}
