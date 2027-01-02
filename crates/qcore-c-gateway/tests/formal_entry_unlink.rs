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

//! Card **W45-FORMAL-ENTRY-UNLINK**: rule 10d refuses `mk_list_del` of a
//! formal's own object whose container is unnamed (U1).
//!
//! Card W45-CONTAINER-ROOT-REACH admits a foreign unlink only for an element
//! reached through a container the body names and may modify (U1). A
//! destructor that unlinks and releases the object its caller passed
//! (`mk_list_del(&obj->_head); x_free(obj);`) names no container, so rule 10d
//! refuses it fail-closed (`Unknown`, never `Safe`) and withholds any summary.
//! Synthesizing a plain `Released` summary would falsely accuse a caller that
//! published `obj` as `ReleaseAfterEscape` even though the callee unlinked it
//! first.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` (never plain `long` or
//! `unsigned long` at contract positions) and `__builtin_offsetof` (no hosted
//! headers) for LLP64 (Windows MSVC) parity. Each fixture defines one function
//! per `source` string.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// __SIZE_TYPE__ is used at usize contract positions, and __builtin_offsetof
// replaces <stddef.h>, for LLP64 (Windows) parity.
const PRELUDE: &str = r#"
#define offsetof(type, member) __builtin_offsetof(type, member)
#define container_of(ptr, type, member) ({                      \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);      \
      (type *)( (char *)__mptr - offsetof(type,member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach_safe(curr, n, head) \
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)
#define mk_list_entry_first(ptr, type, member) container_of((ptr)->next, type, member)
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
void *x_alloc(__SIZE_TYPE__ n);
void x_free(void *p);
void formal_unlink_destroy(void *obj);
void plain_released_destroy(void *obj);
struct item { int tag; void *payload; struct mk_list _head; };
struct queue { struct mk_list items; struct mk_list done; int total; };
"#;

// `formal_unlink_destroy` intentionally has no contract (modeling a formal-entry
// unlink destructor whose summary rule 10d withholds); `plain_released_destroy`
// has a plain `Released` contract to demonstrate the `ReleaseAfterEscape`
// conflict when a publishing caller invokes it.
const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n); ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable); ensures normal resource_return_none(); };\n\
extern fn plain_released_destroy(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull); ensures normal resource_return_none(); };\n\
extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(entry); ensures normal resource_borrowed(head); ensures normal resource_published(entry, head); ensures normal resource_return_none(); };\n\
extern fn mk_list_del(entry: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(entry); ensures normal resource_unpublished(entry); ensures normal resource_return_none(); };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "formal_entry_unlink.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic formal-entry-unlink contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent formal-entry-unlink test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.expect("partial summary present on Unknown")
        }
    };
    let result = &summary.functions["subject"];
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

fn has_unsupported(diagnostics: &[LegacyDiagnosticKind], needle: &str) -> bool {
    diagnostics.iter().any(|kind| {
        matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { description } if description.contains(needle)
        )
    })
}

// ---- Negative fail-closed controls (unnamed container / formal entry) ------

#[test]
fn destructor_unlinking_formal_embedded_head_and_freeing_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) =
        analyze("void subject(struct item *obj) { mk_list_del(&obj->_head); x_free(obj); }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert!(
        has_unsupported(
            &diagnostics,
            "unlink by `mk_list_del` of `obj`, which this function has not published"
        ),
        "{diagnostics:?}"
    );
}

#[test]
fn formal_entry_unlink_alone_without_free_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) =
        analyze("void subject(struct item *obj) { mk_list_del(&obj->_head); }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        has_unsupported(
            &diagnostics,
            "unlink by `mk_list_del` of `obj`, which this function has not published"
        ),
        "{diagnostics:?}"
    );
}

#[test]
fn formal_entry_unlink_through_local_alias_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct item *obj) { struct item *p = obj; mk_list_del(&p->_head); x_free(p); }",
    );
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert!(
        has_unsupported(
            &diagnostics,
            "unlink by `mk_list_del` of `p`, which this function has not published"
        ),
        "{diagnostics:?}"
    );
}

#[test]
fn formal_entry_unlink_via_container_of_formal_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct mk_list *node) { struct item *e = mk_list_entry(node, struct item, _head); mk_list_del(&e->_head); x_free(e); }",
    );
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert!(
        has_unsupported(
            &diagnostics,
            "unlink by `mk_list_del` of `e`, which this function has not published"
        ),
        "{diagnostics:?}"
    );
}

#[test]
fn unlink_from_local_container_without_outliving_root_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(void) { struct mk_list *it, *tmp; struct item *e; struct queue local;
         mk_list_foreach_safe(it, tmp, &local.items) { e = mk_list_entry(it, struct item, _head);
         mk_list_del(&e->_head); x_free(e); } }",
    );
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        has_unsupported(
            &diagnostics,
            "unlink by `mk_list_del` of `e`, which this function has not published"
        ),
        "{diagnostics:?}"
    );
}

#[test]
fn caller_publishing_obj_then_calling_uncontracted_formal_unlink_destructor_is_non_safe() {
    if !clang_available() {
        return;
    }
    // Because rule 10d withholds the summary of a formal-entry unlink
    // destructor, the caller sees an uncontracted call -> fail-closed Unknown
    // (never Safe, and never a false ReleaseAfterEscape).
    let (status, diagnostics) = analyze(
        "void subject(struct queue *q) { struct item *obj = x_alloc(sizeof(struct item));
         mk_list_add(&obj->_head, &q->items); formal_unlink_destroy(obj); }",
    );
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(
        !diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "withheld summary must not falsely accuse ReleaseAfterEscape: {diagnostics:?}"
    );
}

#[test]
fn plain_released_summary_would_accuse_publishing_caller_as_release_after_escape() {
    if !clang_available() {
        return;
    }
    // Demonstrates the soundness reason rule 10d refuses to synthesize a plain
    // `Released` summary for a formal-entry unlink destructor: a caller that
    // published `obj` into `&q->items` and then called a plain-`Released`
    // destructor is accused of `ReleaseAfterEscape`.
    let (status, diagnostics) = analyze(
        "void subject(struct queue *q) { struct item *obj = x_alloc(sizeof(struct item));
         mk_list_add(&obj->_head, &q->items); plain_released_destroy(obj); }",
    );
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "expected ReleaseAfterEscape on plain-Released callee after publish: {diagnostics:?}"
    );
}

// ---- Positive controls (named admitted container / self-published) ---------

#[test]
fn foreign_unlink_through_named_queue_formal_then_free_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct queue *q) { struct mk_list *it, *tmp; struct item *e;
         mk_list_foreach_safe(it, tmp, &q->items) { e = mk_list_entry(it, struct item, _head);
         mk_list_del(&e->_head); x_free(e); } }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn foreign_unlink_through_named_list_formal_then_free_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct mk_list *list) { struct mk_list *it, *tmp; struct item *e;
         mk_list_foreach_safe(it, tmp, list) { e = mk_list_entry(it, struct item, _head);
         mk_list_del(&e->_head); x_free(e); } }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn foreign_unlink_first_element_through_named_queue_formal_then_free_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct queue *q) { struct item *e;
         e = mk_list_entry_first(&q->items, struct item, _head);
         mk_list_del(&e->_head); x_free(e); }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn self_published_element_unlinked_and_freed_in_same_body_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "void subject(struct queue *q) { struct item *e = x_alloc(sizeof(struct item));
         mk_list_add(&e->_head, &q->items); mk_list_del(&e->_head); x_free(e); }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

/// Every case above, replayed and pinned by
/// `locks/formal_entry_unlink.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "formal_entry_unlink",
        "subject",
        "formal_entry_unlink",
        &verdict_lock::canonical_contracts_sha256(&[("formal_entry_unlink.qcore", CONTRACTS)]),
        &[
            (
                "destructor_unlinking_formal_embedded_head_and_freeing_is_refused_fail_closed",
                destructor_unlinking_formal_embedded_head_and_freeing_is_refused_fail_closed
                    as fn(),
            ),
            (
                "formal_entry_unlink_alone_without_free_is_refused_fail_closed",
                formal_entry_unlink_alone_without_free_is_refused_fail_closed as fn(),
            ),
            (
                "formal_entry_unlink_through_local_alias_is_refused_fail_closed",
                formal_entry_unlink_through_local_alias_is_refused_fail_closed as fn(),
            ),
            (
                "formal_entry_unlink_via_container_of_formal_is_refused_fail_closed",
                formal_entry_unlink_via_container_of_formal_is_refused_fail_closed as fn(),
            ),
            (
                "unlink_from_local_container_without_outliving_root_is_refused_fail_closed",
                unlink_from_local_container_without_outliving_root_is_refused_fail_closed as fn(),
            ),
            (
                "caller_publishing_obj_then_calling_uncontracted_formal_unlink_destructor_is_non_safe",
                caller_publishing_obj_then_calling_uncontracted_formal_unlink_destructor_is_non_safe
                    as fn(),
            ),
            (
                "plain_released_summary_would_accuse_publishing_caller_as_release_after_escape",
                plain_released_summary_would_accuse_publishing_caller_as_release_after_escape
                    as fn(),
            ),
            (
                "foreign_unlink_through_named_queue_formal_then_free_is_safe",
                foreign_unlink_through_named_queue_formal_then_free_is_safe as fn(),
            ),
            (
                "foreign_unlink_through_named_list_formal_then_free_is_safe",
                foreign_unlink_through_named_list_formal_then_free_is_safe as fn(),
            ),
            (
                "foreign_unlink_first_element_through_named_queue_formal_then_free_is_safe",
                foreign_unlink_first_element_through_named_queue_formal_then_free_is_safe as fn(),
            ),
            (
                "self_published_element_unlinked_and_freed_in_same_body_is_safe",
                self_published_element_unlinked_and_freed_in_same_body_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/formal_entry_unlink.verdicts.lock"));
}
