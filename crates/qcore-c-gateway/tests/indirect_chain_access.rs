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

//! Card W44-INDIRECT-CHAIN-ACCESS — typed record-pointer member chains in
//! statements and conditions.
//!
//! A statement or controlling expression the typed scalar route admits once a
//! chain `R->L1->…->F`, `(*R).L1->…->F` or `S.L1->…->F` (every link exactly
//! `struct POINTEE *`, a scalar final member, at most four selections) is an
//! access is custody-neutral. What it keeps is the obligation of every pointer
//! it reads through: the root is a never-bound name (untracked) or exactly one
//! known live identity (tracked); a link of an untracked owner is untracked; a
//! link of a tracked owner must be the member place an admitted store bound to
//! one live child, or refuses with `UnknownAlias`.
//!
//! Every test asserts the **complete** diagnostic vector of the entry with its
//! status. The fixtures use a generic `c_*` surface: `Safe` here is `Safe`
//! over synthetic trusted test assumptions and promotes nothing.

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
extern fn c_make(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn c_drop(b: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(b, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_take(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn c_release(i: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(i, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
struct c_leaf { int weight; unsigned long total; char *name; void *any; }; \
struct c_item { int count; struct c_leaf *leaf; struct c_leaf inline_leaf; }; \
struct c_box { int flag; struct c_item *item; struct c_box *next; }; \
union c_union { int x; }; \
struct c_odd { union c_union *u; }; \
struct c_box *c_make(int n); \
void c_drop(struct c_box *b); \
struct c_item *c_take(int n); \
void c_release(struct c_item *i);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "indirect_chain_access.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent indirect-chain-access test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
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

/// The status and the complete, sorted, de-duplicated diagnostic vector of `w`.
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
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

// Inline verdict assertions retired after side-by-side parity (card TA-5;
// docs/reports/test-arch-pilot-parity/README.md). Every case's verdict,
// complete diagnostic vector, source digest and contract digest is pinned
// exclusively by `locks/indirect_chain_access.verdicts.lock`.

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let main_sha =
        verdict_lock::canonical_contracts_sha256(&[("indirect_chain_access.qcore", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("indirect_chain_access");

    let main_cases: &[(&str, &str)] = &[
        (
            "chain_store_formal_2hop",
            "void w(struct c_box *b) { b->item->count = 1; }",
        ),
        (
            "chain_store_formal_3hop",
            "void w(struct c_box *b) { b->item->leaf->weight = 2; }",
        ),
        (
            "chain_store_formal_add_assign",
            "void w(struct c_box *b, int n) { b->item->leaf->total += n; }",
        ),
        (
            "chain_store_formal_post_inc_dec",
            "void w(struct c_box *b) { b->item->count++; b->item->leaf->weight--; }",
        ),
        (
            "chain_store_formal_4hop",
            "void w(struct c_box *b) { b->next->next->next->flag = 0; }",
        ),
        (
            "prefix_decrement_chain_bound_untracked",
            "void w(struct c_box *b) { --b->item->leaf->weight; }",
        ),
        (
            "deref_dot_arrow_store_bound_untracked",
            "void w(struct c_box *b) { (*b).item->count = 3; }",
        ),
        (
            "deref_dot_arrow_read_bound_untracked",
            "int w(struct c_box *b) { int y; y = (*b).item->count + 1; return y; }",
        ),
        (
            "chain_read_beside_member",
            "int w(struct c_box *b) { int y; y = b->item->count + b->flag; return y; }",
        ),
        (
            "chain_read_beside_deref",
            "int w(struct c_box *b, int *p) { int y; y = b->item->leaf->weight * *p; return y; }",
        ),
        (
            "chain_read_to_chain_store",
            "void w(struct c_box *b, struct c_box *c) { b->item->count = c->item->count; }",
        ),
        (
            "chain_in_if_condition",
            "int w(struct c_box *b, int *p) { if (b->item->count > *p) { return 1; } return 0; }",
        ),
        (
            "chain_in_while_condition",
            "int w(struct c_box *b, int *p) { int n = 0; while (*p && b->item->leaf->weight) { n = 1; *p = 0; } return n; }",
        ),
        // Card RECORD-VALUE-NULL-MEMBER-DEREF: `s.item` has no nullness proof,
        // so the dereference is refused; the key keeps its locked name.
        (
            "record_object_root_certifies",
            "void w(struct c_box s) { s.item->count = 1; }",
        ),
        (
            "record_object_root_addressed_refuses",
            "void w(struct c_box s, struct c_box **o) { *o = &s; s.item->count = 1; }",
        ),
        (
            "extended_pointer_final_member_refuses",
            "void w(struct c_box *b, char *s) { b->item->leaf->name = s; }",
        ),
        (
            "extended_nested_aggregate_scalar_certifies",
            "void w(struct c_box *b) { b->item->inline_leaf.weight = 1; }",
        ),
        (
            "extended_void_ptr_link_view_certifies",
            "void w(struct c_box *b) { ((struct c_leaf *)b->item->leaf->any)->weight = 1; }",
        ),
        (
            "extended_union_pointee_certifies",
            "void w(struct c_odd *o) { o->u->x = 1; }",
        ),
        (
            "extended_five_selections_certifies",
            "void w(struct c_box *b) { b->next->next->next->next->flag = 0; }",
        ),
        (
            "tracked_root_mixed_path_live_certifies",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; b->item->inline_leaf.weight = 1; \
             c_release(it); b->item = 0; c_drop(b); }",
        ),
        // Rule 124: the plain destructor may release the member still linked.
        (
            "tracked_root_mixed_path_live_still_linked_refuses",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; b->item->inline_leaf.weight = 1; \
             c_release(it); c_drop(b); }",
        ),
        (
            "tracked_root_mixed_path_released_refuses",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; c_release(it); b->item->inline_leaf.weight = 1; \
             c_drop(b); }",
        ),
        (
            "tracked_root_mixed_path_unlinked_refuses",
            "void w(int n) { struct c_box *b; \
             b = c_make(n); if (!b) { return; } \
             b->item->inline_leaf.weight = 1; c_drop(b); }",
        ),
        (
            "tracked_root_stored_live_child_certifies",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; \
             b->item->count = n + 1; \
             if (b->item->count > 2) { b->flag = 1; } \
             c_release(it); b->item = 0; c_drop(b); }",
        ),
        // Rule 124: the plain destructor may release the member still linked.
        (
            "tracked_root_stored_live_child_still_linked_refuses",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; \
             b->item->count = n + 1; \
             if (b->item->count > 2) { b->flag = 1; } \
             c_release(it); c_drop(b); }",
        ),
        (
            "tracked_root_released_child_refuses",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; \
             c_release(it); \
             b->item->count = 1; \
             c_drop(b); }",
        ),
        (
            "tracked_root_unstored_member_refuses",
            "void w(int n) { \
             struct c_box *b; \
             b = c_make(n); if (!b) { return; } \
             b->item->count = 1; \
             c_drop(b); }",
        ),
        (
            "tracked_owner_past_first_link_refuses",
            "void w(int n) { \
             struct c_item *it; struct c_box *b; \
             it = c_take(n); if (!it) { return; } \
             b = c_make(n); if (!b) { c_release(it); return; } \
             b->item = it; \
             b->item->leaf->weight = 1; \
             c_release(it); c_drop(b); }",
        ),
        (
            "released_root_accused",
            "void w(int n) { \
             struct c_box *b; \
             b = c_make(n); if (!b) { return; } \
             c_drop(b); \
             b->item->count = 1; }",
        ),
        (
            "unguarded_nullable_root_refuses",
            "void w(int n) { \
             struct c_box *b; \
             b = c_make(n); \
             b->item->count = 1; \
             if (b) { c_drop(b); } }",
        ),
        (
            "leak_beside_admitted_chain_accused",
            "void w(struct c_box *q, int n) { \
             struct c_box *b; \
             b = c_make(n); if (!b) { return; } \
             q->item->count = n; }",
        ),
    ];

    for (id, body) in main_cases {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (status, keys) = outcome(body);
        session.record(
            *id,
            "w",
            "indirect_chain_access",
            &main_sha,
            &full_source,
            status,
            keys,
        );
    }

    let desc_text = include_str!("fixtures/contracts/descriptor_generic.qv");
    let desc_sha =
        verdict_lock::canonical_contracts_sha256(&[("descriptor_generic.qcore", desc_text)]);
    let desc_contracts = load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qcore".to_owned(),
        desc_text.to_owned(),
    )]))
    .expect("the descriptor fixture loads");
    let desc_decls = "int k_open(const char *path); int k_close(int fd); \
                      struct d_conn { int fd; }; struct d_pool { struct d_conn *conn; };";
    for (id, body) in [
        (
            "descriptor_stored_through_chain_refused",
            "void w(struct d_pool *p) { int fd = k_open(\"p\"); if (fd < 0) return; \
             p->conn->fd = fd; k_close(fd); }",
        ),
        (
            "ordinary_int_stored_through_chain_certifies",
            "void w(struct d_pool *p, int n) { p->conn->fd = n; }",
        ),
    ] {
        let full_source = format!("{desc_decls}\n{body}");
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &full_source,
                ..Default::default()
            },
            "w",
            &desc_contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{full_source}"));
        let status = match &result {
            UnrestrictedLegacyResult::Safe(certificate) => {
                check_legacy_safety_certificate(certificate).expect("the certificate rechecks");
                "Safe"
            }
            UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
            UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
        };
        let mut keys = program(&result).functions["w"]
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::UnknownAlias { variable } => {
                    format!("unknown_alias:{variable}")
                }
                LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
                LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
                LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
                LegacyDiagnosticKind::Unsupported { description } => {
                    format!("unsupported:{description}")
                }
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys.dedup();
        session.record(
            id,
            "w",
            "descriptor_generic",
            &desc_sha,
            &full_source,
            status,
            keys,
        );
    }

    assert_eq!(session.len(), 34);
    session.verify_or_emit(include_str!("locks/indirect_chain_access.verdicts.lock"));
}
