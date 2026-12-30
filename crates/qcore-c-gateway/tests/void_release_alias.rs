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

//! Card **MAY-ALIAS-VOID-RELEASE** (gateway rule 5f amended): a record read
//! after a release of a `void *` with no fresh local provenance.
//!
//! Before this card `int w(void *v, struct s *q) { k_free(v); return q->n; }`
//! was `Safe` because `void *` has no declared pointee class. A released
//! `void *` with no fresh local provenance is now treated as an unread record
//! (fail-closed `Unknown`), while a freshly locally acquired `void *` or a
//! non-void typed pointer keeps its existing behavior. `Safe` here is `Safe`
//! over synthetic trusted declarations and promotes nothing.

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
extern fn k_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn k_put(p: ptr<mut, u8>, n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };";

// Windows-safe (`__SIZE_TYPE__` for `usize` per docs/development/windows-types.md).
const CALLEES: &str = "void k_free(void *p); void k_drop(void *p); void k_look(void *p); \
    void *k_new(void); void *k_alloc(__SIZE_TYPE__ n); void k_put(void *p, int n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "void_release_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent void-release-alias test: {reason}");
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

const SPELLINGS: &[(&str, &str, &str)] = &[
    (
        "struct s { int n; struct s *next; }; \
         struct r { int n; }; \
         struct h { struct s *m; struct r *r; void *v; };",
        "struct s",
        "struct h",
    ),
    (
        "typedef struct s { int n; struct s *next; } S; \
         typedef struct r { int n; } R; \
         typedef struct h { S *m; R *r; void *v; } H;",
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

fn aliased<'a>(place: &'a str, released: &'a str) -> impl Fn(&str, &[String]) -> bool + 'a {
    let key = format!("unknown_alias:{place}/{released}");
    move |status, keys| status == "Unknown" && keys.contains(&key)
}

fn safe(status: &str, keys: &[String]) -> bool {
    status == "Safe" && keys.is_empty()
}

/// Headline soundness defect: `int w(void *v, struct s *q) { k_free(v); return q->n; }`
/// and variants (typedefs, qualifiers, `ReleasedIfHeap`, locals without fresh provenance).
#[test]
fn released_void_pointer_without_provenance_refuses_record_read() {
    expect_all(
        &spelled(&[
            "int w(void *v, %s *q) { k_free(v); return q->n; }",
            "int w(void *v, %s *q) {\n  k_free(v);\n  return q->n;\n}",
            "int w(void *v, %s *q) { k_drop(v); return q->n; }",
            "int w(const void *v, %s *q) { k_free((void *)v); return q->n; }",
            "int w(void *const v, %s *q) { k_free(v); return q->n; }",
            "typedef void *vptr; int w(vptr v, %s *q) { k_free(v); return q->n; }",
            "typedef void V; int w(V *v, %s *q) { k_free(v); return q->n; }",
            "int w(void *a, %s *q) { void *v = a; k_free(v); return q->n; }",
            "int w(void *v, %s *q) { k_free(v); return (*q).n; }",
            "int w(void *v, %s *q, int i) { k_free(v); return q[i].n; }",
            "int w(void *v, %s *q) { k_free(v); if (q->next) { return 1; } return 0; }",
            "int w(void *v, %s *q) { k_free(v); return q->next == 0; }",
            "void w(void *v, %s *q) { k_free(v); q->n = 1; }",
            "void w(void *v, %s *q) { k_free(v); k_look(q); }",
            "int w(void *v, %s *q, int c) { if (c) { k_free(v); } return q->n; }",
        ]),
        aliased("q", "v"),
    );
}

/// A local `void *` that lacks fresh local provenance on at least one branch or
/// at least one release site must stay refused (fail-closed).
#[test]
fn mixed_provenance_void_pointer_stays_refused() {
    expect_all(
        &spelled(&[
            "int w(void *param, %s *q, int c) {\n\
               void *v;\n\
               if (c) {\n\
                 v = k_new();\n\
                 if (!v) { return 0; }\n\
               } else {\n\
                 v = param;\n\
               }\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(void *param, %s *q, int c) {\n\
               void *v;\n\
               if (c) {\n\
                 v = k_new();\n\
                 if (!v) { return 0; }\n\
                 k_free(v);\n\
               } else {\n\
                 v = param;\n\
                 k_free(v);\n\
               }\n\
               return q->n;\n\
             }",
        ]),
        aliased("q", "v"),
    );
}

/// File-scope `void *`, `void *` places (`h->v`, `*vp`, `get_void()`), and reads
/// through file-scope or loaded pointers.
#[test]
fn file_scope_and_place_void_releases_refuse_reads() {
    expect_all(
        &spelled(&[
            "void *g; int w(%s *q) { k_free(g); return q->n; }",
            "void *g; int w(%s *q) { if (g != q) { k_free(g); return q->n; } return 0; }",
        ]),
        aliased("q", "g"),
    );
    for (released, key) in [
        ("h->v", "h->v"),
        ("(*h).v", "(*h).v"),
        ("*vp", "*vp"),
        ("vp[0]", "vp[0]"),
        ("get_void()", "get_void()"),
    ] {
        let row = format!(
            "void *get_void(void); int w(%h *h, void **vp, %s *q) {{ k_free({released}); return q->n; }}"
        );
        expect_all(&spelled(&[row.as_str()]), aliased("q", key));
    }
    expect_all(
        &spelled(&[
            "int w(%h *h, %s *q) { if (h->v != q) { k_free(h->v); return q->n; } return 0; }",
        ]),
        aliased("q", "h->v"),
    );
    expect_all(
        &spelled(&["%s *g; int w(void *v) { k_free(v); return g->n; }"]),
        aliased("g", "v"),
    );
    expect_all(
        &spelled(&["int w(void *v, %h *h) { k_free(v); return h->m->n; }"]),
        aliased("h->m", "v"),
    );
    expect_all(
        &["int w(void *v, int *p) { k_free(v); return *p; }".to_owned()],
        aliased("p", "v"),
    );
}

/// A freshly locally acquired `void *` (or definitely null `void *`) keeps its
/// existing `Safe` behavior when it is the sole handle to its allocation.
#[test]
fn freshly_locally_acquired_void_pointer_keeps_safe_behavior() {
    expect_all(
        &spelled(&[
            "int w(%s *q) {\n\
               void *v = k_new();\n\
               if (!v) { return 0; }\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(%s *q) {\n\
               void *v = k_alloc(16);\n\
               if (!v) { return 0; }\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(%s *q) {\n\
               void *v = k_new();\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(%s *q) {\n\
               void *v = 0;\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(%s *q, int n) {\n\
               for (int i = 0; i < n; i++) {\n\
                 void *v = k_new();\n\
                 if (!v) { return 0; }\n\
                 k_free(v);\n\
               }\n\
               return q->n;\n\
             }",
        ]),
        safe,
    );
}

/// A freshly locally acquired `void *` that is aliased or stored into a record
/// before release must NEVER be `Safe`.
#[test]
fn aliased_or_stored_fresh_void_pointer_is_never_safe() {
    expect_all(
        &spelled(&[
            "int w(void) {\n\
               void *v = k_new();\n\
               if (!v) { return 0; }\n\
               %s *q = (%s *)v;\n\
               k_free(v);\n\
               return q->n;\n\
             }",
            "int w(%h *h) {\n\
               void *v = k_new();\n\
               if (!v) { return 0; }\n\
               h->m = (%s *)v;\n\
               k_free(v);\n\
               return h->m->n;\n\
             }",
        ]),
        |status, _| status != "Safe",
    );
}

/// `free(h->buf)` with `char *buf` converts to `void *` at the call. The object
/// is still typed, so it is not an unread record.
#[test]
fn an_implicit_conversion_to_void_releases_no_unread_record() {
    // Card SCALAR-POINTEE-COMBINED: with `char *` members a class of the
    // members' own relates them to `q`, another formal (C11 6.5p7), so what the
    // conversion hides is asked of `int *` members, which relate to no record.
    let units = [
        (
            "struct o { int *a; int *b; struct o *next; int n; };",
            false,
        ),
        (
            "typedef struct o { int *a; int *b; struct o *next; int n; } O;",
            false,
        ),
        (
            "struct o { char *a; char *b; struct o *next; int n; };",
            true,
        ),
        (
            "typedef struct o { char *a; char *b; struct o *next; int n; } O;",
            true,
        ),
    ];
    if !clang_available() {
        return;
    }
    for (record, related) in units {
        let unit = format!(
            "{record}\nint w(struct o *o, struct o *q) {{\nk_free(o->a);\nk_free(o->b);\nreturn q->n;\n}}"
        );
        let (_, mut keys) = outcome(&unit);
        keys.retain(|key| key.starts_with("unknown_alias:"));
        let expected: &[&str] = if related {
            &["unknown_alias:q/o->a", "unknown_alias:q/o->b"]
        } else {
            &[]
        };
        assert_eq!(keys, expected, "{unit}");
    }
    // The member is `void *`: a cast at the call hides nothing.
    expect_all(
        &spelled(&["int w(%h *h, %s *q) { k_free((char *)h->v); return q->n; }"]),
        aliased("q", "h->v"),
    );
}

/// A `void *` in the body does not relate a plain read to a released record:
/// only the release of the `void *` itself is unread.
#[test]
fn a_void_name_relates_no_plain_read_to_a_released_record() {
    expect_all(
        &spelled(&["int w(void *v, %s *q, int *p) { k_look(v); k_free(q); return *p; }"]),
        safe,
    );
    expect_all(
        &spelled(&["int w(void *v, %s *q, int *p) { k_look(q); k_free(v); return *p; }"]),
        aliased("p", "v"),
    );
}

/// Discharges, non-void typed pointers, and reads that do not follow the
/// release keep their existing `Safe` behavior.
#[test]
fn discharges_and_non_void_typed_records_keep_existing_behavior() {
    expect_all(
        &spelled(&[
            // Provenance on the read target discharges a released `void *`
            // (both branches release `v` so W4 derives entry custody for `v`).
            "int w(void *v) {\n\
               int k;\n\
               %s *q = k_new();\n\
               if (!q) { k_free(v); return 0; }\n\
               k_free(v);\n\
               k = q->n;\n\
               k_free(q);\n\
               return k;\n\
             }",
            // Non-void typed records remain unrelated to other record types.
            "int w(struct r *r, %s *q) { k_free(r); return q->n; }",
            "int w(struct r *r, %s *q) { k_free((void *)r); return q->n; }",
            "int w(%h *h, %s *q) { k_free(h->r); return q->n; }",
            // Earlier, operand, and borrow-only reads.
            "int w(void *v, %s *q) { int i = q->n; k_free(v); return i; }",
            "int w(void *v, %s *q) {\n  int i = q->n;\n  k_free(v);\n  return i;\n}",
            "void w(void *v, %s *q) { k_put(v, q->n); }",
            "int w(void *v, %s *q) { k_look(v); return q->n; }",
        ]),
        safe,
    );
    // A returning branch that releases `v` does not precede `q->n` outside it:
    // no `unknown_alias:q/v` is emitted.
    expect_all(
        &spelled(&[
            "int w(void *v, %s *q, int c) { if (c) { k_free(v); return 0; } return q->n; }",
        ]),
        |_, keys| !keys.iter().any(|k| k == "unknown_alias:q/v"),
    );
}

/// Every case above, replayed and pinned by `locks/void_release_alias.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "void_release_alias",
        "w",
        "void_release_alias",
        &verdict_lock::canonical_contracts_sha256(&[("void_release_alias.qv", CONTRACTS)]),
        &[
            (
                "released_void_pointer_without_provenance_refuses_record_read",
                released_void_pointer_without_provenance_refuses_record_read as fn(),
            ),
            (
                "mixed_provenance_void_pointer_stays_refused",
                mixed_provenance_void_pointer_stays_refused as fn(),
            ),
            (
                "file_scope_and_place_void_releases_refuse_reads",
                file_scope_and_place_void_releases_refuse_reads as fn(),
            ),
            (
                "freshly_locally_acquired_void_pointer_keeps_safe_behavior",
                freshly_locally_acquired_void_pointer_keeps_safe_behavior as fn(),
            ),
            (
                "aliased_or_stored_fresh_void_pointer_is_never_safe",
                aliased_or_stored_fresh_void_pointer_is_never_safe as fn(),
            ),
            (
                "an_implicit_conversion_to_void_releases_no_unread_record",
                an_implicit_conversion_to_void_releases_no_unread_record as fn(),
            ),
            (
                "a_void_name_relates_no_plain_read_to_a_released_record",
                a_void_name_relates_no_plain_read_to_a_released_record as fn(),
            ),
            (
                "discharges_and_non_void_typed_records_keep_existing_behavior",
                discharges_and_non_void_typed_records_keep_existing_behavior as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/void_release_alias.verdicts.lock"));
}
