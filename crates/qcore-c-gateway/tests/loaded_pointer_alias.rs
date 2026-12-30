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

//! Card **MAY-ALIAS-LOADED-POINTER** (gateway rule 5f amended): a record read
//! through a pointer that has no name, after a release of a name of its record.
//!
//! At the base `int w(struct h *h, struct s *q) { k_free(q); return h->m->n; }`
//! was `Safe`, for either spelling of the records. `Safe` here is `Safe` over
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
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn k_put(p: ptr<mut, u8>, n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };";

const CALLEES: &str =
    "void k_free(void *p); void k_look(void *p); void *k_new(void); void k_put(void *p, int n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "loaded_pointer_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent loaded-pointer-alias test: {reason}");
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

/// `Unknown`, for a read after a release of `q`.
fn aliased(status: &str, keys: &[String]) -> bool {
    status == "Unknown"
        && keys
            .iter()
            .any(|key| key.starts_with("unknown_alias:") && key.ends_with("/q"))
}

fn read_of(place: &str) -> impl Fn(&str, &[String]) -> bool {
    let key = format!("unknown_alias:{place}/q");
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

/// The accesses of the follow-up, through a pointer `h` leads to.
#[test]
fn a_loaded_pointer_is_read_after_a_release_of_its_record() {
    let rows = positions(
        &[
            "h->m->n",
            "(*h->m).n",
            "(h->m)->n",
            "h->m[i].n",
            "h->m[0].n",
            "(h->m + i)->n",
            "h->m->arr[i]",
            "h->m->next->n",
            "h->a[0]->n",
            "h->a[i]->n",
            "h->pp[i]->n",
            "(*h->pp)->n",
            "h->i.m->n",
            "h->up->m->n",
            "h[i].m->n",
        ],
        "%h *h, %s *q, int i",
        "k_free(q);",
    );
    expect_all(&spelled(&refs(&rows)), aliased);
}

/// A write, an argument and a release on one path.
#[test]
fn every_use_of_a_loaded_record_keeps_the_obligation() {
    expect_all(
        &spelled(&[
            "void w(%h *h, %s *q) { k_free(q); h->m->n = 1; }",
            "void w(%h *h, %s *q) { k_free(q); h->m->n++; }",
            "void w(%h *h, %s *q) { k_free(q); h->m->next = 0; }",
            "void w(%h *h, %s *q) { k_free(q); k_look(h->m); }",
            "void w(%h *h, %s *q) { k_free(q); k_look(&h->m->arr[1]); }",
            "void w(%h *h, %s *q) { k_free(q); k_look(h->m->arr); }",
            "void w(%h *h, %s *q) { k_free(q); k_look(&h->m->n); }",
            "int w(%h *h, %s *q, int k) { if (k) { k_free(q); } return h->m->n; }",
            "int w(%h h, %s *q) { k_free(q); return h.m->n; }",
            "%h g; int w(%s *q) { k_free(q); return g.m->n; }",
            "%h *g; int w(%s *q) { k_free(q); return g->m->n; }",
            "%s *t[4]; int w(%s *q, int i) { k_free(q); return t[i]->n; }",
            // `h->m` can change between the test and the read.
            "int w(%h *h, %s *q) { if (h->m != q) { k_free(q); return h->m->n; } return 0; }",
            // The pointer of the released object itself.
            "int w(%s *q) { k_free(q); return q->next->n; }",
        ]),
        aliased,
    );
}

/// A pointer that is computed: an element of an array, a call's result, a view.
#[test]
fn a_computed_pointer_is_a_loaded_one() {
    expect_all(
        &spelled(&[
            "int w(%s **pp, %s *q) { k_free(q); return (*pp)->n; }",
            "int w(%s **pp, %s *q) { k_free(q); return pp[0]->n; }",
            "int w(%s **pp, %s *q) { k_free(q); k_look(*pp); return 0; }",
            "int w(%s *q) { %s *a[2]; k_free(q); return a[0]->n; }",
            "%s *get(void); int w(%s *q) { k_free(q); return get()->n; }",
            "int w(void *v, %s *q) { k_free(q); return ((%s *) v)->n; }",
            "int w(void *v, %s *q) { k_free(q); return ((%h *) v)->m->n; }",
            "int w(%h *h, void *q) { k_free(q); return h->m->n; }",
        ]),
        aliased,
    );
    // The object an address lies in.
    expect_all(
        &spelled(&["int w(%h *h, %h *q) { k_free(q); return (&h->up->e)->n; }"]),
        read_of("h->up"),
    );
}

/// The name a pointer is loaded through is read too.
#[test]
fn the_name_that_loads_the_pointer_is_read() {
    expect_all(
        &spelled(&[
            "int w(%h *h, %h *q) { k_free(q); return h->m->n; }",
            "int w(%h *h, %h *q, int i) { k_free(q); return h[i].m->n; }",
            "int w(%h *h, %h *q, int i) { if (h != q) { k_free(q); return h[i].m->n; } return 0; }",
        ]),
        read_of("h"),
    );
    // The two names are not one object.
    expect_all(
        &spelled(&[
            "int w(%h *h, %h *q) { if (h != q) { k_free(q); return h->m->n; } return 0; }",
            "int w(%h *h, %h *q) { if (h != q) { k_free(q); return h[0].m->n; } return 0; }",
        ]),
        |_, keys| !keys.iter().any(|key| key == "unknown_alias:h/q"),
    );
    // Nor when each was acquired here. The nodes of one line are not told apart.
    expect_all(
        &spelled(&[
            "int w(void) { int k; %h *h = k_new(); %h *q; if (!h) { return 0; } \
             q = k_new(); if (!q) { k_free(h); return 0; } \
             k_free(q);\n k = h->m->n;\n k_free(h); return k; }",
        ]),
        |_, keys| !keys.iter().any(|key| key == "unknown_alias:h/q"),
    );
}

/// Operands of one expression are not ordered; statements are.
#[test]
fn a_loaded_read_in_the_expression_of_the_release_is_refused() {
    expect_all(
        &spelled(&[
            "int w(%h *h, %s *q) { return (k_free(q), h->m->n); }",
            // The order of the text is not the order of one expression.
            "void w(%h *h, %s *q) { h->m->n ? k_free(q) : k_look(q); }",
            "int w(%h *h, %s *q) {\n  int i = 0;\n  while (h->m->n) {\n    k_free(q);\n    i = 1;\n  }\n  return i;\n}",
        ]),
        aliased,
    );
}

/// A release in a block that only `return` leaves is no release before a read
/// outside it (`QCore.MayAlias.a_block_that_ends_in_return_is_left_by_return`).
#[test]
fn a_release_in_a_returning_block_precedes_only_that_block() {
    expect_all(
        &spelled(&[
            // A block that a jump leaves, or that holds the read, precedes it.
            "int w(%h *h, %s *q, int c) { if (c) { k_free(q); return h->m->n; } return 0; }",
            "int w(%h *h, %s *q, int c) { while (c) { if (c == 2) { k_free(q); break; return 0; } \
             c = c - 1; } return h->m->n; }",
            "int w(%h *h, %s *q, int c) { if (c) { k_free(q); goto out; return 0; } \
             out: return h->m->n; }",
            "int w(%h *h, %s *q, int c) { if (c) { k_free(q); } return h->m->n; }",
        ]),
        aliased,
    );
    expect_all(
        &spelled(&[
            // The first release is in a block that only `return` leaves.
            "int w(%h *h, %s *q, int c) { if (c) { k_free(q); return 0; } \
             c = h->m->n; k_free(q); return c; }",
        ]),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

/// What the relation must not touch.
#[test]
fn an_unrelated_or_earlier_loaded_read_keeps_its_answer() {
    expect_all(
        &spelled(&[
            "int w(%h *h, %s *q) { int i = h->m->n; k_free(q); return i; }",
            "int w(%h *h, %s *q) {\n  int i = h->m->n;\n  k_free(q);\n  return i;\n}",
            // An operand of the release itself.
            "void w(%h *h, %s *q) { k_put(q, h->m->n); }",
            "int w(%h *h, struct r *q) { k_free(q); return h->m->n; }",
            "int w(%h *h, %s *q) { k_free(q); return h->k; }",
            "int w(%h *h, %s *q) { k_free(q); return h->e.n; }",
            "int w(%h *h, %s *q) { k_free(q); return h->up->k; }",
            "int w(%h *h, %s *q) { k_free(q); return h->m == 0; }",
            "int w(%h *h, %s *q) { k_free(q); return sizeof(h->m->n) == 4; }",
            "int w(%h *h, struct r *r) { k_free((void *)r); return h->m->n; }",
            "int w(%h *h, %s *q) { k_look(q); return h->m->n; }",
        ]),
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("loaded_pointer_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "loaded_pointer_alias",
        "w",
        "loaded_pointer_alias",
        &contracts_sha,
        &[
            (
                "a_loaded_pointer_is_read_after_a_release_of_its_record",
                a_loaded_pointer_is_read_after_a_release_of_its_record,
            ),
            (
                "every_use_of_a_loaded_record_keeps_the_obligation",
                every_use_of_a_loaded_record_keeps_the_obligation,
            ),
            (
                "a_computed_pointer_is_a_loaded_one",
                a_computed_pointer_is_a_loaded_one,
            ),
            (
                "the_name_that_loads_the_pointer_is_read",
                the_name_that_loads_the_pointer_is_read,
            ),
            (
                "a_loaded_read_in_the_expression_of_the_release_is_refused",
                a_loaded_read_in_the_expression_of_the_release_is_refused,
            ),
            (
                "a_release_in_a_returning_block_precedes_only_that_block",
                a_release_in_a_returning_block_precedes_only_that_block,
            ),
            (
                "an_unrelated_or_earlier_loaded_read_keeps_its_answer",
                an_unrelated_or_earlier_loaded_read_keeps_its_answer,
            ),
        ],
    );
    assert_eq!(session.len(), 306);
    session.verify_or_emit(include_str!("locks/loaded_pointer_alias.verdicts.lock"));
}
