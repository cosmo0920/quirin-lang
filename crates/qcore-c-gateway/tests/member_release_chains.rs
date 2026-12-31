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

//! Card **W45-MEMBER-RELEASE-CHAINS**: bounded member-chain actuals (`a->b->c`,
//! `a->b.c`, etc.) at `Released { nullable: true }` (and guarded non-null)
//! positions, with every intermediate link's `W44-INDIRECT-CHAIN-ACCESS`
//! obligation and rule 5k's last-use premises on all prefix and leaf places.
//!
//! All fixtures are LLP64-safe: libc callees are declared directly without
//! hosted headers and no plain `long` appears at any contract position.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_released(ptr, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_nonnull_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_released(ptr, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_use(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_borrowed(ptr);\n\
    ensures normal resource_return_none();\n\
};\n";

const PRELUDE: &str = "\
void q_free(void *ptr);\n\
void q_nonnull_free(void *ptr);\n\
void q_use(void *ptr);\n\
struct Leaf { int x; };\n\
struct D { struct Leaf *e; };\n\
struct C { struct D *d; int x; };\n\
struct B { struct C *c; };\n\
struct A { struct B *b; };\n\
struct EmbedB { struct C *c; };\n\
struct EmbedA { struct EmbedB b; };\n\
union UnionB { struct C *c; int tag; };\n\
struct UnionA { union UnionB *u; };\n\
struct VolA { volatile struct B *b; };\n\
struct Deep5 { struct Leaf *f; };\n\
struct Deep4 { struct Deep5 *e; };\n\
struct Deep3 { struct Deep4 *d; };\n\
struct Deep2 { struct Deep3 *c; };\n\
struct Deep1 { struct Deep2 *b; };\n";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([("member_release_chains.qv".to_owned(), CONTRACTS.to_owned())]);
    load_resource_contract_sources(&files).expect("contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W45-MEMBER-RELEASE-CHAINS test: {reason}");
            false
        }
    }
}

fn analyse(entry: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{PRELUDE}{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(cert) => Some(&cert.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let status = summary.map_or(AnalysisStatus::Unknown, |s| s.status);
    let diags: Vec<String> = summary
        .and_then(|s| s.functions.get(entry))
        .map(|f| {
            f.diagnostics
                .iter()
                .map(|d| format!("L{}: {:?}", d.line, d.kind))
                .collect()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(&source, &format!("{status:?}"), diags.clone());
    (status, diags)
}

#[test]
fn positive_chain_cascade_release_inside_if_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_all",
        "\
void destroy_all(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    } else {\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_chain_release_with_nullifying_store_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "reset_leaf",
        "\
void reset_leaf(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        a->b->c = 0;\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_chain_cascade_release_outer_base_free_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_outer",
        "\
void destroy_outer(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
    }\n\
    q_free(a);\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_embedded_struct_chain_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_embed",
        "\
void destroy_embed(struct EmbedA *a) {\n\
    if (a) {\n\
        q_free(a->b.c);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_three_hop_chain_cascade_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_three_hop",
        "\
void destroy_three_hop(struct A *a) {\n\
    if (a && a->b) {\n\
        if (a->b->c) {\n\
            q_free(a->b->c->d);\n\
            q_free(a->b->c);\n\
        }\n\
        q_free(a->b);\n\
    }\n\
    q_free(a);\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_dominating_early_return_guard_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_early_return",
        "\
void destroy_early_return(struct A *a) {\n\
    if (!a || !a->b)\n\
        return;\n\
    q_free(a->b->c);\n\
    a->b->c = 0;\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn positive_guarded_nonnull_chain_release_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "destroy_guarded_nonnull",
        "\
void destroy_guarded_nonnull(struct A *a) {\n\
    if (a && a->b) {\n\
        if (a->b->c)\n\
            q_nonnull_free(a->b->c);\n\
        q_free(a->b);\n\
    }\n\
    q_free(a);\n\
}\n",
    );
    assert_eq!(status, AnalysisStatus::Safe, "diagnostics: {diags:?}");
}

#[test]
fn negative_double_free_chain_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_double_free",
        "\
void bad_double_free(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_use_after_release_leaf_call_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_uaf_call",
        "\
void bad_uaf_call(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        q_use(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_use_after_release_leaf_deref_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_uaf_deref",
        "\
int bad_uaf_deref(struct A *a) {\n\
    int v = 0;\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        v = a->b->c->x;\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
    return v;\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_parent_released_before_child_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_order",
        "\
void bad_order(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b);\n\
        q_free(a->b->c);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_unguarded_intermediate_link_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_unguarded",
        "\
void bad_unguarded(struct A *a) {\n\
    if (a) {\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_disjunctive_guard_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_or_guard",
        "\
void bad_or_guard(struct A *a) {\n\
    if (a || a->b) {\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_union_intermediate_link_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_union",
        "\
void bad_union(struct UnionA *a) {\n\
    if (a && a->u) {\n\
        q_free(a->u->c);\n\
        q_free(a->u);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_nonnull_release_without_leaf_null_check_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_nonnull",
        "\
void bad_nonnull(struct A *a) {\n\
    if (a && a->b) {\n\
        q_nonnull_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_aliasing_copy_of_intermediate_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_alias",
        "\
void bad_alias(struct A *a) {\n\
    if (a && a->b) {\n\
        struct B *alias = a->b;\n\
        q_free(a->b->c);\n\
        q_use(alias);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_dangling_leaf_without_nullify_or_parent_free_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_dangling",
        "\
void bad_dangling(struct A *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_volatile_intermediate_link_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_volatile",
        "\
void bad_volatile(struct VolA *a) {\n\
    if (a && a->b) {\n\
        q_free(a->b->c);\n\
        q_free(a->b);\n\
        q_free(a);\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

#[test]
fn negative_chain_exceeding_depth_limit_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyse(
        "bad_deep_chain",
        "\
void bad_deep_chain(struct Deep1 *a) {\n\
    if (a && a->b && a->b->c && a->b->c->d && a->b->c->d->e) {\n\
        q_free(a->b->c->d->e->f);\n\
        a->b->c->d->e->f = 0;\n\
    }\n\
}\n",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "expected refusal, got Safe ({diags:?})"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_release_chains.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_release_chains",
        "per-case",
        "member_release_chains",
        &verdict_lock::canonical_contracts_sha256(&[("member_release_chains.qv", CONTRACTS)]),
        &[
            (
                "positive_chain_cascade_release_inside_if_is_safe",
                positive_chain_cascade_release_inside_if_is_safe as fn(),
            ),
            (
                "positive_chain_release_with_nullifying_store_is_safe",
                positive_chain_release_with_nullifying_store_is_safe as fn(),
            ),
            (
                "positive_chain_cascade_release_outer_base_free_is_safe",
                positive_chain_cascade_release_outer_base_free_is_safe as fn(),
            ),
            (
                "positive_embedded_struct_chain_release_is_safe",
                positive_embedded_struct_chain_release_is_safe as fn(),
            ),
            (
                "positive_three_hop_chain_cascade_release_is_safe",
                positive_three_hop_chain_cascade_release_is_safe as fn(),
            ),
            (
                "positive_dominating_early_return_guard_is_safe",
                positive_dominating_early_return_guard_is_safe as fn(),
            ),
            (
                "positive_guarded_nonnull_chain_release_is_safe",
                positive_guarded_nonnull_chain_release_is_safe as fn(),
            ),
            (
                "negative_double_free_chain_is_refused",
                negative_double_free_chain_is_refused as fn(),
            ),
            (
                "negative_use_after_release_leaf_call_is_refused",
                negative_use_after_release_leaf_call_is_refused as fn(),
            ),
            (
                "negative_use_after_release_leaf_deref_is_refused",
                negative_use_after_release_leaf_deref_is_refused as fn(),
            ),
            (
                "negative_parent_released_before_child_is_refused",
                negative_parent_released_before_child_is_refused as fn(),
            ),
            (
                "negative_unguarded_intermediate_link_is_refused",
                negative_unguarded_intermediate_link_is_refused as fn(),
            ),
            (
                "negative_disjunctive_guard_is_refused",
                negative_disjunctive_guard_is_refused as fn(),
            ),
            (
                "negative_union_intermediate_link_is_refused",
                negative_union_intermediate_link_is_refused as fn(),
            ),
            (
                "negative_nonnull_release_without_leaf_null_check_is_refused",
                negative_nonnull_release_without_leaf_null_check_is_refused as fn(),
            ),
            (
                "negative_aliasing_copy_of_intermediate_is_refused",
                negative_aliasing_copy_of_intermediate_is_refused as fn(),
            ),
            (
                "negative_dangling_leaf_without_nullify_or_parent_free_is_refused",
                negative_dangling_leaf_without_nullify_or_parent_free_is_refused as fn(),
            ),
            (
                "negative_volatile_intermediate_link_is_refused",
                negative_volatile_intermediate_link_is_refused as fn(),
            ),
            (
                "negative_chain_exceeding_depth_limit_is_refused",
                negative_chain_exceeding_depth_limit_is_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/member_release_chains.verdicts.lock"));
}
