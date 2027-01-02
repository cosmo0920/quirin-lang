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

//! Card **W43-INDEX-TRAVERSAL-CONDITION-ADDRESS**: read-only pointer
//! equality/inequality comparisons against the address of an addressable
//! non-union struct member (`p != &base->field`, `p == &base->field`,
//! `&base->field != p`, `p != &obj.field`, `p != &a->b->head`) in controlling
//! expressions.
//!
//! Fixtures use `__SIZE_TYPE__` at `usize` contract positions and avoid plain
//! `long` or `typedef enum` for LP64/LLP64 parity.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc_ctx() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_alloc_ctx_nullable() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: no plain `long` at contract positions, no
// `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
struct mk_list { struct mk_list *prev; struct mk_list *next; };\n\
struct flb_ctx { struct mk_list head; int count; };\n\
struct inner_box { struct mk_list head; };\n\
struct outer_box { struct inner_box *b; };\n\
union u_box { int a; char *p; };\n\
struct with_union { union u_box u; int tag; };\n\
struct flb_ctx *x_alloc_ctx(void);\n\
struct flb_ctx *x_alloc_ctx_nullable(void);\n\
void x_free(void *p);\n\
struct flb_ctx *ext_get_ctx(void);\n\
int ext_unknown(int x);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_condition_address.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent condition-address test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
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

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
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
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { .. } => "unsupported".to_owned(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

#[test]
fn positive_member_address_comparisons_are_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(struct flb_ctx *list, struct mk_list *head) { if (head != &list->head) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if (head == &list->head) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if (&list->head != head) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { while (head != &list->head) {} }",
        "void w(struct mk_list *cur) { struct flb_ctx obj; if (&obj.head == cur) {} }",
        "void w(struct outer_box *a, struct mk_list *p) { if (p != &a->b->head) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if ((head) != (&(list->head))) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if (head != &((list)->head)) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if (!(head == &list->head)) {} }",
        "void w(struct flb_ctx *list, int *ip) { if (ip != &list->count) {} }",
        "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx_nullable(); if (!list) { return; } if (head != &list->head) {} x_free(list); }",
        "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx_nullable(); if (list && head != &list->head) {} x_free(list); }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Safe", "{body}: diags={diags:?}");
        assert!(diags.is_empty(), "{body}: diags={diags:?}");
    }
}

#[test]
fn negative_freed_and_unchecked_nullable_bases_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    // Freed `list` must never become Safe.
    let freed = "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx(); x_free(list); if (head != &list->head) {} }";
    let (status, diags) = outcome(freed);
    assert_ne!(status, "Safe", "{freed}: must not be Safe, got {diags:?}");
    assert!(
        diags
            .iter()
            .any(|d| d == "use_after_release" || d == "unknown_alias:list"),
        "{freed}: expected release/alias refusal, got {diags:?}"
    );

    // Unchecked nullable `list` must refuse fail-closed (`Unknown`).
    let nullable = "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx_nullable(); if (head != &list->head) {} x_free(list); }";
    let (status, diags) = outcome(nullable);
    assert_eq!(status, "Unknown", "{nullable}: diags={diags:?}");
    assert!(
        diags.iter().any(|d| d == "unknown_alias:list"),
        "{nullable}: expected unknown_alias:list, got {diags:?}"
    );
}

#[test]
fn negative_union_member_and_disallowed_shapes_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        // Union root (tracked pointer and object)
        "void w(int *ip) { union u_box *u = (union u_box *)x_alloc_ctx(); if (ip != &u->a) { x_free(u); return; } x_free(u); }",
        "void w(int *ip) { union u_box u; if (ip != &u.a) { return; } }",
        // Union member inside struct (tracked pointer)
        "void w(union u_box *up) { struct with_union *s = (struct with_union *)x_alloc_ctx(); if (up != &s->u) { x_free(s); return; } x_free(s); }",
        // Call in condition
        "void w(struct mk_list *head) { if (head != &ext_get_ctx()->head) {} }",
        "void w(struct flb_ctx *list, struct mk_list *head) { if (ext_unknown(1) && head != &list->head) {} }",
        // Condition writes / steps
        "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx(); if (head++ != &list->head) { x_free(list); return; } x_free(list); }",
        "void w(struct mk_list *head) { struct flb_ctx *list = x_alloc_ctx(); if ((head = &list->head) != 0) { x_free(list); return; } x_free(list); }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "{body}: must refuse fail-closed, got {diags:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_condition_address.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_condition_address",
        "w",
        "index_traversal_condition_address",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_condition_address.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "positive_member_address_comparisons_are_admitted",
                positive_member_address_comparisons_are_admitted as fn(),
            ),
            (
                "negative_freed_and_unchecked_nullable_bases_refuse_fail_closed",
                negative_freed_and_unchecked_nullable_bases_refuse_fail_closed as fn(),
            ),
            (
                "negative_union_member_and_disallowed_shapes_refuse_fail_closed",
                negative_union_member_and_disallowed_shapes_refuse_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_condition_address.verdicts.lock"
    ));
}
