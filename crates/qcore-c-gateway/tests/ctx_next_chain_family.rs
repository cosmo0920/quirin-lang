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

//! Card `CTX-C4-NEXT-CHAIN-FAMILY`:
//! fail-closed conformance controls for singly linked `_next` chain traversal,
//! head insert, whole-chain free, and member release.
//!
//! Negative fail-closed controls:
//! 1. Singly linked head insert through a double-pointer head
//!    (`node->next = *head; *head = node;`), missing-link head store
//!    (`*head = node;`), and static/global head insert with an owned `node`
//!    all stay non-`Safe`.
//! 2. Singly linked head insert into an untracked struct head
//!    (`ctx_head->_next = thctx->contexts; thctx->contexts = ctx_head;`),
//!    missing-link overwrite on a locally owned container (`thctx->contexts =
//!    n1; thctx->contexts = n2;`), and freeing a locally owned container under
//!    `P-B08-SHALLOW` while a child node is still live all stay non-`Safe`.
//! 3. Whole-chain free loops (`while (cur) { next = cur->next; q_free(cur);
//!    cur = next; }`, `for`-loop form, `contexts_free` with inner
//!    `q_free(cur->ssl)`, and whole-chain free starting from an owned head)
//!    all stay non-`Safe`.
//! 4. Singly linked `_next` traversal (`context_get_head` shape) and member
//!    release through an unmodeled chain node (`context_unset` shape) stay
//!    non-`Safe`.
//!
//! Positive controls:
//! 5. Direct owned `struct node *n = q_alloc(...); if (n) q_free(n);` and
//!    direct owned node with scalar/null-next initialization (`n->fd = fd;
//!    n->next = 0; q_free(n);`) certify `AnalysisStatus::Safe` and pass
//!    `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxNextChainFamily`
//! (`proof/AuditCtxNextChainFamily.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const ALLOC_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain
// `long`/`unsigned long` at contract positions, no `typedef enum`, no `#include`.
const HEADERS: &str = "\
struct node {
    int fd;
    void *ssl;
    struct node *next;
};
struct tls_context_head {
    int fd;
    void *ssl;
    struct tls_context_head *_next;
};
struct thread_ctx {
    struct tls_context_head *contexts;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
static struct node *static_head;
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C4-NEXT-CHAIN-FAMILY test: {reason}");
            false
        }
    }
}

fn load_contracts(entries: &[(&str, &str)]) -> ResourceContracts {
    let sources: BTreeMap<String, String> = entries
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    load_resource_contract_sources(&sources).expect("test .qv contract modules load")
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {}

fn run_subject(source: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{HEADERS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe certificate must recheck");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

/// Negative fail-closed control 1: singly linked head insert (`node->next =
/// *head; *head = node;`), missing-link store (`*head = node;`), and
/// static/global head insert with an owned `node` all stay non-`Safe`.
#[test]
fn singly_linked_head_insert_with_owned_node_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(struct node **head) { \
         struct node *n = q_alloc(sizeof(struct node)); \
         if (!n) return; \
         n->next = *head; \
         *head = n; \
         }",
        "void subject(struct node **head) { \
         struct node *n = q_alloc(sizeof(struct node)); \
         if (!n) return; \
         *head = n; \
         }",
        "void subject(void) { \
         struct node *n = q_alloc(sizeof(struct node)); \
         if (!n) return; \
         n->next = static_head; \
         static_head = n; \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 2: `context_new`-style `_next` head insert into
/// `thctx->contexts` stays non-`Safe` for untracked `thctx`, for locally owned
/// `thctx` with `_next` link read, and for missing-link overwrite / shallow
/// container release (which leaks the displaced or still-live child).
#[test]
fn thread_ctx_next_chain_head_insert_and_overwrite_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(struct thread_ctx *thctx) { \
         struct tls_context_head *ctx_head = q_alloc(sizeof(struct tls_context_head)); \
         if (!ctx_head) return; \
         ctx_head->_next = thctx->contexts; \
         thctx->contexts = ctx_head; \
         }",
        "void subject(void) { \
         struct thread_ctx *thctx = q_alloc(sizeof(struct thread_ctx)); \
         if (!thctx) return; \
         struct tls_context_head *ctx_head = q_alloc(sizeof(struct tls_context_head)); \
         if (!ctx_head) { q_free(thctx); return; } \
         ctx_head->_next = thctx->contexts; \
         thctx->contexts = ctx_head; \
         q_free(ctx_head); \
         q_free(thctx); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }

    // Missing-link overwrite on a locally owned container leaks the displaced
    // first node (`Unsafe`, never `Safe`).
    let overwrite = "void subject(void) { \
         struct thread_ctx *thctx = q_alloc(sizeof(struct thread_ctx)); \
         if (!thctx) return; \
         struct tls_context_head *n1 = q_alloc(sizeof(struct tls_context_head)); \
         if (!n1) { q_free(thctx); return; } \
         thctx->contexts = n1; \
         struct tls_context_head *n2 = q_alloc(sizeof(struct tls_context_head)); \
         if (!n2) { q_free(n1); q_free(thctx); return; } \
         thctx->contexts = n2; \
         q_free(n2); \
         q_free(thctx); \
         }";
    let run = run_subject(overwrite, &contracts);
    assert_ne!(run.status, AnalysisStatus::Safe, "{overwrite}: {run:?}");
    assert!(!run.diagnostics.is_empty(), "{overwrite}: {run:?}");

    // Freeing a locally owned container under P-B08-SHALLOW without freeing
    // its linked child node leaks the child (`Unsafe`, never `Safe`).
    let shallow_free = "void subject(void) { \
         struct thread_ctx *thctx = q_alloc(sizeof(struct thread_ctx)); \
         if (!thctx) return; \
         struct tls_context_head *n1 = q_alloc(sizeof(struct tls_context_head)); \
         if (!n1) { q_free(thctx); return; } \
         thctx->contexts = n1; \
         q_free(thctx); \
         }";
    let run = run_subject(shallow_free, &contracts);
    assert_ne!(run.status, AnalysisStatus::Safe, "{shallow_free}: {run:?}");
    assert!(!run.diagnostics.is_empty(), "{shallow_free}: {run:?}");
}

/// Negative fail-closed control 3: singly linked whole-chain free loops
/// (`while (cur) { next = cur->next; q_free(cur); cur = next; }`, `for` form,
/// `contexts_free` with inner `q_free(cur->ssl)`, and freeing from an owned
/// head) stay non-`Safe`.
#[test]
fn whole_chain_free_loops_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(struct node *head) { \
         struct node *cur = head; \
         while (cur) { \
             struct node *next = cur->next; \
             q_free(cur); \
             cur = next; \
         } \
         }",
        "void subject(struct node *head) { \
         struct node *cur; \
         struct node *next; \
         for (cur = head; cur != 0; cur = next) { \
             next = cur->next; \
             q_free(cur); \
         } \
         }",
        "void subject(struct tls_context_head *head) { \
         struct tls_context_head *cur = head; \
         while (cur) { \
             struct tls_context_head *next = cur->_next; \
             if (cur->ssl) { q_free(cur->ssl); } \
             q_free(cur); \
             cur = next; \
         } \
         }",
        "void subject(void) { \
         struct node *head = q_alloc(sizeof(struct node)); \
         struct node *cur = head; \
         while (cur) { \
             struct node *next = cur->next; \
             q_free(cur); \
             cur = next; \
         } \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 4: singly linked `_next` traversal
/// (`context_get_head` shape) and member release through an unmodeled chain
/// node (`context_unset` shape) stay non-`Safe`.
#[test]
fn next_chain_traversal_and_member_release_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(struct thread_ctx *thctx, int fd) { \
         struct tls_context_head *cur = thctx->contexts; \
         while (cur) { \
             if (cur->fd == fd && cur->ssl) { q_free(cur->ssl); cur->ssl = 0; return; } \
             cur = cur->_next; \
         } \
         }",
        "void subject(struct tls_context_head *ctx_head) { \
         if (ctx_head && ctx_head->ssl) { \
             q_free(ctx_head->ssl); \
             ctx_head->ssl = 0; \
             ctx_head->fd = -1; \
         } \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Positive control: direct owned `struct node *n = q_alloc(...); if (n)
/// q_free(n);` and direct owned node with scalar/null-next initialization
/// certify `AnalysisStatus::Safe` and pass `check_legacy_safety_certificate`.
#[test]
fn direct_owned_node_alloc_and_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(void) { \
         struct node *n = q_alloc(sizeof(struct node)); \
         if (n) { q_free(n); } \
         }",
        "void subject(int fd) { \
         struct node *n = q_alloc(sizeof(struct node)); \
         if (!n) return; \
         n->fd = fd; \
         n->next = 0; \
         q_free(n); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{source}: {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/ctx_next_chain_family.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_next_chain_family",
        "subject",
        "ctx_next_chain_family",
        &verdict_lock::canonical_contracts_sha256(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]),
        &[
            (
                "singly_linked_head_insert_with_owned_node_stays_non_safe",
                singly_linked_head_insert_with_owned_node_stays_non_safe as fn(),
            ),
            (
                "thread_ctx_next_chain_head_insert_and_overwrite_stay_non_safe",
                thread_ctx_next_chain_head_insert_and_overwrite_stay_non_safe as fn(),
            ),
            (
                "whole_chain_free_loops_stay_non_safe",
                whole_chain_free_loops_stay_non_safe as fn(),
            ),
            (
                "next_chain_traversal_and_member_release_stay_non_safe",
                next_chain_traversal_and_member_release_stay_non_safe as fn(),
            ),
            (
                "direct_owned_node_alloc_and_free_certifies_safe",
                direct_owned_node_alloc_and_free_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_next_chain_family.verdicts.lock"));
}
