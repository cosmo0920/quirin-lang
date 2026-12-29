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

//! Card **MAY-ALIAS-RELEASED-PLACE** (gateway rule 5f amended): a record read
//! after a release of a pointer that has no plain name.
//!
//! At the base `int w(struct h *h, struct s *q) { k_free(h->m); return q->n; }`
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
extern fn k_drop(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released_if_heap(p, nullable);\n\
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

const CALLEES: &str = "void k_free(void *p); void k_drop(void *p); void k_look(void *p); void *k_new(void); void k_put(void *p, int n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "released_place_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent released-place-alias test: {reason}");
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

/// `Unknown`, for a read of `place` after a release of `released`.
fn aliased<'a>(place: &'a str, released: &'a str) -> impl Fn(&str, &[String]) -> bool + 'a {
    let key = format!("unknown_alias:{place}/{released}");
    move |status, keys| status == "Unknown" && keys.contains(&key)
}

fn safe(status: &str, keys: &[String]) -> bool {
    status == "Safe" && keys.is_empty()
}

/// Every spelling of a released place, before a read of a name of the body.
#[test]
fn a_name_is_read_after_a_release_of_a_place_of_its_record() {
    for (released, key) in [
        ("h->m", "h->m"),
        ("(*h).m", "(*h).m"),
        ("(h->m)", "h->m"),
        ("(void *) h->m", "h->m"),
        ("h->a[0]", "h->a[0]"),
        ("h->a[i]", "h->a[i]"),
        ("*h->pp", "*h->pp"),
        ("h->pp[i]", "h->pp[i]"),
        ("h->i.m", "h->i.m"),
        ("h->up->m", "h->up->m"),
        ("h[i].m", "h[i].m"),
        ("&h->e", "&h->e"),
        ("*pp", "*pp"),
        ("pp[0]", "pp[0]"),
        ("t[i]", "t[i]"),
        ("get()", "get()"),
        ("i ? h->m : *pp", "i?h->m:*pp"),
        ("(%s *) v", "(%s*)v"),
    ] {
        let rows = [
            "return q->n;",
            "if (q->n) { return 1; } return 0;",
            "return q->next == 0;",
        ]
        .map(|read| {
            format!(
                "%s *t[4]; %s *get(void); int w(%h *h, %s **pp, void *v, %s *q, int i) \
                 {{ k_free({released}); {read} }}"
            )
        });
        for (_, s, _) in SPELLINGS {
            let key = key.replace("%s", s);
            let units = spelled(&rows.each_ref().map(String::as_str))
                .into_iter()
                .filter(|unit| unit.contains(&format!("{s} *t[4]")))
                .collect::<Vec<_>>();
            expect_all(&units, aliased("q", &key));
        }
    }
}

/// Every use of the record, and every way the read is reached.
#[test]
fn every_read_of_the_record_keeps_the_obligation() {
    for (place, row) in [
        ("q", "int w(%h *h, %s *q) { k_free(h->m); return (*q).n; }"),
        (
            "q",
            "int w(%h *h, %s *q, int i) { k_free(h->m); return q[i].n; }",
        ),
        (
            "q",
            "int w(%h *h, %s *q) { k_free(h->m); return q->next->n; }",
        ),
        (
            "q",
            "int w(%h *h, %s *q) { k_free(h->m); return q->arr[1]; }",
        ),
        ("q", "void w(%h *h, %s *q) { k_free(h->m); q->n = 1; }"),
        (
            "q",
            "void w(%h *h, %s *q) {\n  k_free(h->m);\n  q->arr[1] = 1;\n}",
        ),
        ("g", "%s *g; void w(%h *h) { k_free(h->m); g->n = 1; }"),
        ("q", "void w(%h *h, %s *q) { k_free(h->m); k_look(q); }"),
        ("q", "void w(%h *h, %s *q) { k_free(h->m); k_look(&q->n); }"),
        (
            "q",
            "int w(%h *h, %s *q, int c) { if (c) { k_free(h->m); } return q->n; }",
        ),
        (
            "q",
            "int w(%h *h, %s *a) { %s *q = a; k_free(h->m); return q->n; }",
        ),
        (
            "q",
            "int w(%h *h) { %s *q = h->m; k_free(h->m); return q->n; }",
        ),
        ("q", "int w(%h h, %s *q) { k_free(h.m); return q->n; }"),
        ("q", "int w(%h *h, %s *q) { k_drop(h->m); return q->n; }"),
        (
            "q",
            "int w(%h *h, %s *q, int c) {\n  int i = 0;\n  again:\n  if (c == i) { return q->n; }\n  k_free(h->m);\n  i = 1;\n  goto again;\n}",
        ),
        ("g", "%s *g; int w(%h *h) { k_free(h->m); return g->n; }"),
        ("h->m", "int w(%h *h) { k_free(h->m); return h->m->n; }"),
        (
            "h->up->m",
            "int w(%h *h) { k_free(h->m); return h->up->m->n; }",
        ),
        // `h->up` may be `h` itself.
        ("h", "int w(%h *h) { k_free(h->up); return h->k; }"),
        // A node may be its own `next`.
        ("s", "void w(%s *s) { k_free(s->next); k_free(s); }"),
        // The place can change between the test and the read.
        (
            "q",
            "int w(%h *h, %s *q) { if (h->m != q) { k_free(h->m); return q->n; } return 0; }",
        ),
        // The operands of one expression are not ordered.
        ("q", "int w(%h *h, %s *q) { return (k_free(h->m), q->n); }"),
        (
            "q",
            "int w(%h *h, %s *q) {\n  int i = 0;\n  while (q->n) {\n    k_free(h->m);\n    i = 1;\n  }\n  return i;\n}",
        ),
    ] {
        let released = if row.contains("%h h,") {
            "h.m"
        } else if row.contains("k_free(h->up)") {
            "h->up"
        } else if row.contains("k_free(s->next)") {
            "s->next"
        } else {
            "h->m"
        };
        expect_all(&spelled(&[row]), aliased(place, released));
    }
}

/// An inequality of one pair of names is kept beside a released place.
#[test]
fn a_released_place_withholds_no_inequality() {
    expect_all(
        &spelled(&[
            "int w(%h *h, %s *p, %s *q) { if (p != q) { k_free(q); k_free(h->m); return p->n; } return 0; }",
        ]),
        |status, keys| {
            aliased("p", "h->m")(status, keys) && !keys.iter().any(|key| key == "unknown_alias:p/q")
        },
    );
}

/// The object this body acquired is not the one the place led to, unless the
/// body stored it there.
#[test]
fn provenance_discharges_a_released_place() {
    expect_all(
        &spelled(&[
            "int w(%h *h) { int k; %s *q = k_new(); if (!q) { return 0; }\n k_free(h->m);\n k = q->n;\n k_free(q); return k; }",
        ]),
        safe,
    );
    expect_all(
        &spelled(&[
            "int w(%h *h) { %s *q = k_new(); if (!q) { return 0; }\n h->m = q;\n k_free(h->m);\n return q->n; }",
            "int w(%h *h, %h *g) { %s *q = k_new(); if (!q) { return 0; }\n h->m = q;\n k_free(g->m);\n return q->n; }",
        ]),
        |status, _| status != "Safe",
    );
}

/// What the relation must not touch.
#[test]
fn an_unrelated_or_earlier_read_keeps_its_answer() {
    expect_all(
        &spelled(&[
            "int w(%h *h, %s *q) { int i = q->n; k_free(h->m); return i; }",
            "int w(%h *h, %s *q) {\n  int i = q->n;\n  k_free(h->m);\n  return i;\n}",
            "void w(%h *h, %s *q) { k_put(h->m, q->n); }",
            "int w(%h *h, struct r *q) { k_free(h->m); return q->n; }",
            "int w(%h *h) { k_free(h->m); return h->k; }",
            "int w(%h *h, %s *q) { k_look(h->m); return q->n; }",
            "int w(%h *h, %s *q) { k_free(h->m); return q == 0; }",
            "int w(%h *h, %s *q, int c) { if (c) { k_free(h->m); return 0; } return q->n; }",
            "void w(%h *h) { if (h->m) { k_free(h->m); } k_free(h); }",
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
        verdict_lock::canonical_contracts_sha256(&[("released_place_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "released_place_alias",
        "w",
        "released_place_alias",
        &contracts_sha,
        &[
            (
                "a_name_is_read_after_a_release_of_a_place_of_its_record",
                a_name_is_read_after_a_release_of_a_place_of_its_record,
            ),
            (
                "every_read_of_the_record_keeps_the_obligation",
                every_read_of_the_record_keeps_the_obligation,
            ),
            (
                "a_released_place_withholds_no_inequality",
                a_released_place_withholds_no_inequality,
            ),
            (
                "provenance_discharges_a_released_place",
                provenance_discharges_a_released_place,
            ),
            (
                "an_unrelated_or_earlier_read_keeps_its_answer",
                an_unrelated_or_earlier_read_keeps_its_answer,
            ),
        ],
    );
    assert_eq!(session.len(), 180);
    session.verify_or_emit(include_str!("locks/released_place_alias.verdicts.lock"));
}
