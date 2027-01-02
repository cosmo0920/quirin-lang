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

//! Card `CTX-C3-WHOLE-CONTAINER-DESTROY`:
//! fail-closed conformance controls for whole-container destroy loops that
//! release every element in an intrusive list without unlinking before
//! releasing the container itself (the `mk_tls_exit` pattern).
//!
//! Negative fail-closed controls:
//! 1. Iterating a container's linked nodes (`mk_list_foreach_safe` +
//!    `mk_list_entry`) and freeing each element without unlinking (`mk_list_del`)
//!    before freeing the container stays `Unknown` (never `Safe`) for a formal
//!    container, a static-pointer container (`server_context->threads`), a
//!    static-object container (`static_box.items`), and a locally allocated
//!    container.
//! 2. Iterating a container with `mk_list_foreach_safe` and calling only a
//!    `resource_borrowed` unlink (`q_unlink`) before `q_free(e)` stays `Unknown`
//!    (never `Safe`).
//! 3. Iterating a container with plain `mk_list_foreach` (not saving successor)
//!    and freeing each element without unlinking stays `Unknown` (never `Safe`).
//! 4. Walking `&server_context->items` (a `static` pointer to a heap container,
//!    the `mk_tls_exit` root) with `mk_list_foreach_safe` + `mk_list_del` +
//!    `q_free(e)` and freeing `server_context` stays `Unknown` (never `Safe`).
//! 5. Freeing a container with published elements without draining them
//!    (locally allocated container or caller formal container freed whole)
//!    stays non-`Safe`.
//! 6. Freeing a published element directly without unlinking first diagnoses
//!    `ReleaseAfterEscape` (`Unsafe`, never `Safe`).
//! 7. Unlinking a foreign element in `mk_list_foreach_safe` without freeing it
//!    diagnoses a `Leak` (`Unsafe`, never `Safe`).
//!
//! Positive controls:
//! 8. Allocating and freeing a single container object (`q_alloc` + `q_free`)
//!    with no unmodeled element destroy certifies `AnalysisStatus::Safe` and
//!    passes `check_legacy_safety_certificate`.
//! 9. Draining an admitted formal container with `mk_list_foreach_safe` +
//!    `mk_list_entry` + `mk_list_del(&e->_head)` (`resource_unpublished`) +
//!    `q_free(e)` certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//! 10. Publishing a locally allocated element into a formal container,
//!     unlinking it with `mk_list_del`, and freeing it certifies
//!     `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxWholeContainerDestroy`
//! (`proof/AuditCtxWholeContainerDestroy.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, `__builtin_offsetof` instead of `<stddef.h>`, no
//! plain `long` at contract positions, no `typedef enum`, no `#include`).
//! Synthetic trusted test contracts use the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const ALLOC_AND_LIST_CONTRACTS_QV: &str = "\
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

extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn mk_list_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn q_unlink(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_return_none();
};
";

// LLP64-safe prelude: `__SIZE_TYPE__` for `size_t`, `__builtin_offsetof` for
// `offsetof`, no `#include`, no plain `long`/`unsigned long` at contract
// positions, no `typedef enum`.
const HEADERS: &str = r#"
#define container_of(ptr, type, member) ({                              \
    const typeof(((type *)0)->member) *__mptr = (ptr);                  \
    (type *)((char *)__mptr - __builtin_offsetof(type, member)); })
struct mk_list {
    struct mk_list *prev;
    struct mk_list *next;
};
#define mk_list_foreach(curr, head)                                     \
    for (curr = (head)->next; curr != (head); curr = curr->next)
#define mk_list_foreach_safe(curr, n, head)                             \
    for (curr = (head)->next, n = curr->next; curr != (head);           \
         curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)
struct item {
    int tag;
    struct mk_list _head;
};
struct container {
    struct mk_list items;
    int count;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
extern void mk_list_add(struct mk_list *entry, struct mk_list *head);
extern void mk_list_del(struct mk_list *entry);
extern void q_unlink(struct mk_list *entry);
static struct container *server_context;
static struct container static_box;
"#;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C3-WHOLE-CONTAINER-DESTROY test: {reason}");
            false
        }
    }
}

fn load_contracts() -> ResourceContracts {
    let sources: BTreeMap<String, String> = [(
        "test/whole_container_destroy.qv".to_owned(),
        ALLOC_AND_LIST_CONTRACTS_QV.to_owned(),
    )]
    .into_iter()
    .collect();
    load_resource_contract_sources(&sources).expect("test .qv contract module loads")
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_unknown_alias(&self, var: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::UnknownAlias { variable } if variable == var
            )
        })
    }
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{HEADERS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            dialect: CCompilerDialect::Gnu17,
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

/// Negative fail-closed control 1: iterating a container with
/// `mk_list_foreach_safe` + `mk_list_entry` and freeing each element without
/// unlinking (`mk_list_del`) before freeing the container stays `Unknown`
/// (never `Safe`) across formal, static-pointer, static-object, and local
/// container roots.
#[test]
fn whole_container_destroy_without_unlinking_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        // Caller formal container: free every element without unlinking, then free container.
        "void subject(struct container *c) { \
         struct mk_list *it; struct mk_list *tmp; struct item *e; \
         mk_list_foreach_safe(it, tmp, &c->items) { \
             e = mk_list_entry(it, struct item, _head); \
             q_free(e); \
         } \
         q_free(c); }",
        // Static pointer container (the `mk_tls_exit` pattern: `server_context->items`).
        "void subject(void) { \
         struct mk_list *it; struct mk_list *tmp; struct item *e; \
         if (!server_context) { return; } \
         mk_list_foreach_safe(it, tmp, &server_context->items) { \
             e = mk_list_entry(it, struct item, _head); \
             q_free(e); \
         } \
         q_free(server_context); }",
        // Static-object container: free every element without unlinking.
        "void subject(void) { \
         struct mk_list *it; struct mk_list *tmp; struct item *e; \
         mk_list_foreach_safe(it, tmp, &static_box.items) { \
             e = mk_list_entry(it, struct item, _head); \
             q_free(e); \
         } }",
        // Locally allocated container: free every element without unlinking, then free container.
        "void subject(void) { \
         struct mk_list *it; struct mk_list *tmp; struct item *e; \
         struct container *c = q_alloc(64); \
         if (!c) { return; } \
         mk_list_foreach_safe(it, tmp, &c->items) { \
             e = mk_list_entry(it, struct item, _head); \
             q_free(e); \
         } \
         q_free(c); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 2: calling only a `resource_borrowed` unlink
/// (`q_unlink`) without `resource_unpublished` before `q_free(e)` stays
/// `Unknown` (never `Safe`).
#[test]
fn whole_container_destroy_with_borrowed_unlink_only_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct mk_list *it; struct mk_list *tmp; struct item *e; \
                  mk_list_foreach_safe(it, tmp, &c->items) { \
                      e = mk_list_entry(it, struct item, _head); \
                      q_unlink(&e->_head); \
                      q_free(e); \
                  } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    assert!(run.has_unknown_alias("e"), "{source}: {run:?}");
}

/// Negative fail-closed control 3: plain `mk_list_foreach` (not saving the
/// successor) freeing elements without unlinking stays `Unknown` (never `Safe`).
#[test]
fn plain_foreach_destroy_without_unlink_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct mk_list *it; struct item *e; \
                  mk_list_foreach(it, &c->items) { \
                      e = mk_list_entry(it, struct item, _head); \
                      q_free(e); \
                  } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
}

/// Negative fail-closed control 4: walking `&server_context->items` (a static
/// pointer to a heap container) even with `mk_list_del` + `q_free(e)` and then
/// freeing `server_context` stays `Unknown` (never `Safe`), because P-CRR-STATIC
/// refuses pointer-valued globals (`G->F`).
#[test]
fn static_pointer_container_destroy_with_unlink_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(void) { \
                  struct mk_list *it; struct mk_list *tmp; struct item *e; \
                  if (!server_context) { return; } \
                  mk_list_foreach_safe(it, tmp, &server_context->items) { \
                      e = mk_list_entry(it, struct item, _head); \
                      mk_list_del(&e->_head); \
                      q_free(e); \
                  } \
                  q_free(server_context); }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
}

/// Negative fail-closed control 5: freeing a container that has published
/// elements without draining them stays non-`Safe` (both for a locally
/// allocated container and for a caller formal container freed whole under
/// `PUBLICATION-ROOT-RELEASED`).
#[test]
fn freeing_container_with_published_elements_without_draining_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        // Local container allocated, element published into it, container freed without drain.
        "void subject(void) { \
         struct container *c = q_alloc(64); \
         if (!c) { return; } \
         struct item *e = q_alloc(32); \
         if (!e) { q_free(c); return; } \
         mk_list_add(&e->_head, &c->items); \
         q_free(c); }",
        // Caller formal container, element published into it, container freed whole without drain.
        "void subject(struct container *c) { \
         struct item *e = q_alloc(32); \
         if (!e) { return; } \
         mk_list_add(&e->_head, &c->items); \
         q_free(c); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 6: freeing a published element directly without
/// unlinking it first diagnoses `Unsafe` (`ReleaseAfterEscape`), never `Safe`.
#[test]
fn freeing_published_element_without_unlink_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct item *e = q_alloc(32); \
                  if (!e) { return; } \
                  mk_list_add(&e->_head, &c->items); \
                  q_free(e); }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
}

/// Negative fail-closed control 7: unlinking a foreign element in
/// `mk_list_foreach_safe` without freeing it diagnoses a `Leak` (`Unsafe`),
/// never `Safe`.
#[test]
fn foreign_unlink_without_free_stays_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct mk_list *it; struct mk_list *tmp; struct item *e; \
                  mk_list_foreach_safe(it, tmp, &c->items) { \
                      e = mk_list_entry(it, struct item, _head); \
                      mk_list_del(&e->_head); \
                  } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
    assert!(run.has_leak(), "{source}: {run:?}");
}

/// Positive control 1: allocating and freeing a single container object with
/// no unmodeled element destroy certifies `Safe` and its safety certificate
/// rechecks.
#[test]
fn direct_single_container_alloc_and_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(void) { \
                  struct container *c = q_alloc(64); \
                  if (c) { q_free(c); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Positive control 2: draining an admitted formal container via
/// `mk_list_foreach_safe` + `mk_list_entry` + `mk_list_del` + `q_free(e)`
/// certifies `Safe` and its safety certificate rechecks.
#[test]
fn safe_foreach_foreign_unlink_and_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct mk_list *it; struct mk_list *tmp; struct item *e; \
                  mk_list_foreach_safe(it, tmp, &c->items) { \
                      e = mk_list_entry(it, struct item, _head); \
                      mk_list_del(&e->_head); \
                      q_free(e); \
                  } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Positive control 3: publishing a locally allocated element into an admitted
/// formal container, unlinking it with `mk_list_del`, and freeing it certifies
/// `Safe` and its safety certificate rechecks.
#[test]
fn publish_unlink_and_free_element_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(struct container *c) { \
                  struct item *e = q_alloc(32); \
                  if (!e) { return; } \
                  mk_list_add(&e->_head, &c->items); \
                  mk_list_del(&e->_head); \
                  q_free(e); }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/ctx_whole_container_destroy.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_whole_container_destroy",
        "subject",
        "ctx_whole_container_destroy",
        &verdict_lock::canonical_contracts_sha256(&[(
            "test/whole_container_destroy.qv",
            ALLOC_AND_LIST_CONTRACTS_QV,
        )]),
        &[
            (
                "whole_container_destroy_without_unlinking_stays_unknown",
                whole_container_destroy_without_unlinking_stays_unknown as fn(),
            ),
            (
                "whole_container_destroy_with_borrowed_unlink_only_stays_unknown",
                whole_container_destroy_with_borrowed_unlink_only_stays_unknown as fn(),
            ),
            (
                "plain_foreach_destroy_without_unlink_stays_unknown",
                plain_foreach_destroy_without_unlink_stays_unknown as fn(),
            ),
            (
                "static_pointer_container_destroy_with_unlink_stays_unknown",
                static_pointer_container_destroy_with_unlink_stays_unknown as fn(),
            ),
            (
                "freeing_container_with_published_elements_without_draining_stays_non_safe",
                freeing_container_with_published_elements_without_draining_stays_non_safe as fn(),
            ),
            (
                "freeing_published_element_without_unlink_stays_unsafe",
                freeing_published_element_without_unlink_stays_unsafe as fn(),
            ),
            (
                "foreign_unlink_without_free_stays_unsafe_leak",
                foreign_unlink_without_free_stays_unsafe_leak as fn(),
            ),
            (
                "direct_single_container_alloc_and_free_certifies_safe",
                direct_single_container_alloc_and_free_certifies_safe as fn(),
            ),
            (
                "safe_foreach_foreign_unlink_and_free_certifies_safe",
                safe_foreach_foreign_unlink_and_free_certifies_safe as fn(),
            ),
            (
                "publish_unlink_and_free_element_certifies_safe",
                publish_unlink_and_free_element_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/ctx_whole_container_destroy.verdicts.lock"
    ));
}
