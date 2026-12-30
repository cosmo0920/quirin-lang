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

//! Card **MAY-ALIAS-RELEASED-IN-CALLEE** (gateway rule 5f amended): a record
//! read after a call to a same-TU callee whose body (transitively) releases a
//! member or non-fresh place of that record type.
//!
//! Before this card `static void d(struct h *p) { k_free(p->m); }` followed by
//! `int w(struct h *h, struct s *q) { d(h); return q->n; }` was `Safe` because
//! the summary of `d` stated nothing of the record type of `p->m`. A call to
//! `d` is now treated as a release of a place of each record type `d` releases
//! through its formals (including transitively across same-TU helpers), so
//! `q->n` is refused fail-closed as `Unknown` unless fresh provenance is
//! proved, while reads of unrelated record types, fresh local allocations, and
//! reads before the call stay `Safe`. `Safe` here is `Safe` over synthetic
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
extern fn k_drop(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released_if_heap(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn k_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };";

// Windows-safe (`__SIZE_TYPE__` for `usize` per docs/development/windows-types.md).
const CALLEES: &str = "void k_free(void *p); void k_drop(void *p); \
    void *k_new(void); void *k_alloc(__SIZE_TYPE__ n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "released_in_callee_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent released-in-callee-alias test: {reason}");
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
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

#[test]
fn member_effect_callee_release_refuses_matching_record_read() {
    if !clang_available() {
        return;
    }
    // Exact card witness: `d` keeps `p` and releases `p->m` (member-effect summary).
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );
}

#[test]
fn destructor_callee_release_refuses_member_record_read() {
    if !clang_available() {
        return;
    }
    // `d` releases `p->m` AND `p` (ordinary custody summary releasing `p`).
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); k_free(p); }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );
}

#[test]
fn transitive_same_tu_helper_chain_refuses_matching_record_read() {
    if !clang_available() {
        return;
    }
    // Two-hop member-effect chain: `d2` calls `d1` which releases `p->m`.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d1(struct h *p) { k_free(p->m); }\n\
         static void d2(struct h *p) { d1(p); }\n\
         int w(struct h *h, struct s *q) {\n\
             d2(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d2()"),
        "expected unknown_alias:q/d2(), got {keys:?}"
    );

    // Helper calling a formal-releasing helper on a member: `d` calls `drop_s(p->m)`.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void drop_s(struct s *x) { k_free(x); }\n\
         static void d(struct h *p) { drop_s(p->m); }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );

    // Transitive through embedded struct address `&o->in`.
    let (status, keys) = outcome(
        "struct leaf { int v; };\n\
         struct inner { struct leaf *l; };\n\
         struct outer { struct inner in; };\n\
         static void d1(struct inner *in) { k_free(in->l); }\n\
         static void d2(struct outer *o) { d1(&o->in); }\n\
         int w(struct outer *o, struct leaf *q) {\n\
             d2(o);\n\
             return q->v;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d2()"),
        "expected unknown_alias:q/d2(), got {keys:?}"
    );
}

#[test]
fn callee_void_member_and_typedef_spelling_refuse_matching_reads() {
    if !clang_available() {
        return;
    }
    // Callee releases a `void *` member -> treated as unread record, refuses any record read.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { void *v; };\n\
         static void d(struct h *p) { k_free(p->v); }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );

    // Callee releases via typedef spelling while caller uses struct tag spelling.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         typedef struct s s_t;\n\
         struct h { s_t *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );

    // Callee releases same-type member `p->next`; `h != q` does NOT discharge `h->next != q`.
    let (status, keys) = outcome(
        "struct node { struct node *next; int n; };\n\
         static void d(struct node *p) { k_free(p->next); }\n\
         int w(struct node *h, struct node *q) {\n\
             if (h != q) {\n\
                 d(h);\n\
                 return q->n;\n\
             }\n\
             return 0;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:q/d()"),
        "expected unknown_alias:q/d(), got {keys:?}"
    );

    // File-scope read after callee member release is also refused.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static struct s *g;\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h) {\n\
             d(h);\n\
             return g->n;\n\
         }",
    );
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter().any(|k| k == "unknown_alias:g/d()"),
        "expected unknown_alias:g/d(), got {keys:?}"
    );
}

#[test]
fn unrelated_record_fresh_allocation_and_ordered_reads_stay_safe() {
    if !clang_available() {
        return;
    }
    // Unrelated record type stays Safe.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct other { int x; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h, struct other *r) {\n\
             d(h);\n\
             return r->x;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Fresh local allocation stays Safe (provenance discharges released place).
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h) {\n\
             struct s *q = (struct s *)k_alloc(sizeof(struct s));\n\
             if (!q) { return 0; }\n\
             d(h);\n\
             int n = q->n;\n\
             k_free(q);\n\
             return n;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Read before `d(h)` stays Safe.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h, struct s *q) {\n\
             int n = q->n;\n\
             d(h);\n\
             return n;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Read on a branch that does not call `d(h)` stays Safe.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) { k_free(p->m); }\n\
         int w(struct h *h, struct s *q, int c) {\n\
             if (c) {\n\
                 d(h);\n\
                 return 0;\n\
             }\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Callee releasing only its own formal still allows `h != h2` discharge in caller.
    let (status, keys) = outcome(
        "struct h { int x; };\n\
         static void drop_h(struct h *p) { k_free(p); }\n\
         int w(struct h *h2) {\n\
             struct h *h = (struct h *)k_new();\n\
             if (!h) { return 0; }\n\
             if (h != h2) {\n\
                 drop_h(h);\n\
                 return h2->x;\n\
             }\n\
             k_free(h);\n\
             return 0;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Destructor releasing `p->m` (`struct s *`) and `p` (`struct h *`) still allows
    // `h != h2` discharge for `h2->x` (`struct h *`).
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; int x; };\n\
         static void d(struct h *p) { k_free(p->m); k_free(p); }\n\
         int w(struct h *h2) {\n\
             struct h *h = (struct h *)k_new();\n\
             if (!h) { return 0; }\n\
             if (h != h2) {\n\
                 d(h);\n\
                 return h2->x;\n\
             }\n\
             k_free(h);\n\
             return 0;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");

    // Callee that only allocates and frees a fresh local temporary does not taint caller.
    let (status, keys) = outcome(
        "struct s { int n; };\n\
         struct h { struct s *m; };\n\
         static void d(struct h *p) {\n\
             struct s *tmp = (struct s *)k_new();\n\
             if (tmp) { k_free(tmp); }\n\
             (void)p;\n\
         }\n\
         int w(struct h *h, struct s *q) {\n\
             d(h);\n\
             return q->n;\n\
         }",
    );
    assert_eq!(status, "Safe", "keys={keys:?}");
}

/// The callee body `body` under `d(h)`, then the caller's record read.
fn read_after(body: &str) -> (&'static str, Vec<String>) {
    outcome(&format!(
        "struct s {{ int n; }};\n\
         struct h {{ struct s *m; char *text; int c; }};\n\
         static void d(struct h *p) {{ {body} }}\n\
         int w(struct h *h, struct s *q) {{\n\
             d(h);\n\
             return q->n;\n\
         }}"
    ))
}

#[test]
fn a_fresh_local_assigned_after_its_declaration_does_not_taint_the_caller() {
    if !clang_available() {
        return;
    }
    // The object is the one `struct s *tmp = k_new();` would hold.
    for body in [
        "struct s *tmp; tmp = (struct s *)k_new(); if (tmp) { k_free(tmp); } (void)p;",
        "struct s *tmp; tmp = k_new(); if (!tmp) { return; } p->c = 1; k_free(tmp);",
    ] {
        let (status, keys) = read_after(body);
        assert_eq!(status, "Safe", "{body}: keys={keys:?}");
    }
    // Cards MAY-ALIAS-SCALAR-POINTEE and SCALAR-POINTEE-COMBINED: this one was
    // `Safe` while a string related to no record. A character pointer may point
    // to any object (C11 6.5p7), and `q` is no member of the record `d`
    // releases a member of.
    let (status, keys) = read_after("k_free(p->text);");
    assert_eq!(
        (status, keys),
        ("Unknown", vec!["unknown_alias:q/d()".to_owned()])
    );
    // Any other value the local may hold keeps the release.
    for body in [
        "struct s *tmp; tmp = k_new(); if (p->c) { tmp = p->m; } k_free(tmp);",
        "struct s *tmp; tmp = p->m; if (p->c) { tmp = k_new(); } k_free(tmp);",
        "struct s *tmp = p->m; if (p->c) { tmp = k_new(); } k_free(tmp);",
        "static struct s *tmp; if (p->c) { tmp = k_new(); } k_free(tmp);",
        "struct s *tmp; struct s **at = &tmp; tmp = k_new(); *at = p->m; k_free(tmp);",
        // A cast of a record to a string is still the record.
        "k_free((char *)p->m);",
    ] {
        let (status, keys) = read_after(body);
        assert_ne!(status, "Safe", "{body}");
        assert!(
            keys.iter().any(|key| key == "unknown_alias:q/d()"),
            "{body}: keys={keys:?}"
        );
    }
}

/// Every case above, replayed and pinned by `locks/released_in_callee_alias.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "released_in_callee_alias",
        "w",
        "released_in_callee_alias",
        &verdict_lock::canonical_contracts_sha256(&[("released_in_callee_alias.qv", CONTRACTS)]),
        &[
            (
                "member_effect_callee_release_refuses_matching_record_read",
                member_effect_callee_release_refuses_matching_record_read as fn(),
            ),
            (
                "destructor_callee_release_refuses_member_record_read",
                destructor_callee_release_refuses_member_record_read as fn(),
            ),
            (
                "transitive_same_tu_helper_chain_refuses_matching_record_read",
                transitive_same_tu_helper_chain_refuses_matching_record_read as fn(),
            ),
            (
                "callee_void_member_and_typedef_spelling_refuse_matching_reads",
                callee_void_member_and_typedef_spelling_refuse_matching_reads as fn(),
            ),
            (
                "unrelated_record_fresh_allocation_and_ordered_reads_stay_safe",
                unrelated_record_fresh_allocation_and_ordered_reads_stay_safe as fn(),
            ),
            (
                "a_fresh_local_assigned_after_its_declaration_does_not_taint_the_caller",
                a_fresh_local_assigned_after_its_declaration_does_not_taint_the_caller as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/released_in_callee_alias.verdicts.lock"));
}
