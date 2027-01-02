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

//! Card `CTX-C2-STATIC-HEAP-ROOT`:
//! fail-closed conformance controls for rule 10f container root reachability
//! on `&G->F` (static pointer to heap-allocated root struct) without
//! `P-CRR-STATIC-HEAP`.
//!
//! Negative fail-closed controls:
//! 1. Publishing an owned allocation into `&g_ptr->list` where
//!    `static struct holder *g_ptr;` stays `AnalysisStatus::Unknown` (never
//!    `Safe`, zero false leak accusations).
//! 2. Publishing an owned allocation into other static-pointer container
//!    spellings (`&ext_ptr->list`, plain `g_list_ptr`, `&g_outer.ptr->list`,
//!    and a local alias `struct holder *local = g_ptr; &local->list`) stays
//!    `AnalysisStatus::Unknown` (never `Safe`).
//! 3. Publishing into `&g_ptr->list` followed by `q_free(e)` still refuses
//!    fail-closed (never `Safe`).
//! 4. Publishing into a rebound formal (`h = other; &h->list`) or an
//!    automatic local container (`struct holder local; &local.list`) stays
//!    `AnalysisStatus::Unknown` (never `Safe`).
//!
//! Positive controls:
//! 5. Publishing an owned allocation into an unrebound formal `&h->list` (or
//!    a derived local `struct holder *d = h; &d->list`) certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//! 6. Publishing an owned allocation into a static object `&g_obj.list`,
//!    `&g_static_list`, or a function-local `static struct holder` certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//! 7. Publishing into `&g_obj.list` or `&h->list`, unlinking with
//!    `mk_list_del(&e->_head)`, and freeing with `q_free(e)` certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxStaticHeapRoot`
//! (`proof/AuditCtxStaticHeapRoot.lean`).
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

const ALLOC_AND_LIST_QV: &str = "\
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
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain
// `long`/`unsigned long` at contract positions, no `typedef enum`, no `#include`.
const HEADERS: &str = "\
struct mk_list {
    struct mk_list *prev;
    struct mk_list *next;
};
struct item {
    int id;
    struct mk_list _head;
};
struct holder {
    struct mk_list list;
};
struct outer {
    struct holder *ptr;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
extern void mk_list_add(struct mk_list *entry, struct mk_list *head);
extern void mk_list_del(struct mk_list *entry);
static struct holder *g_ptr;
extern struct holder *ext_ptr;
static struct mk_list *g_list_ptr;
static struct holder g_obj;
static struct mk_list g_static_list;
static struct outer g_outer;
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C2-STATIC-HEAP-ROOT test: {reason}");
            false
        }
    }
}

fn load_contracts() -> ResourceContracts {
    let sources: BTreeMap<String, String> = [(
        "test/ctx_static_heap_root.qv".to_owned(),
        ALLOC_AND_LIST_QV.to_owned(),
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
    fn leak_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }
}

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

/// Negative fail-closed control 1: publishing an owned allocation into
/// `&g_ptr->list` where `static struct holder *g_ptr;` stays `Unknown`
/// (never `Safe`, no false leak accusation).
#[test]
fn publish_into_static_pointer_heap_root_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(void) { \
                  struct item *e = q_alloc(16); \
                  if (!e) return; \
                  mk_list_add(&e->_head, &g_ptr->list); \
                  }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    assert_eq!(run.leak_count(), 0, "{source}: {run:?}");
}

/// Negative fail-closed control 2: other static-pointer container spellings
/// (`&ext_ptr->list`, plain `g_list_ptr`, `&g_outer.ptr->list`, and a local
/// copied from `g_ptr`) stay `Unknown` (never `Safe`).
#[test]
fn publish_into_other_static_pointer_forms_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &ext_ptr->list); \
         }",
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, g_list_ptr); \
         }",
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &g_outer.ptr->list); \
         }",
        "void subject(void) { \
         struct holder *local = g_ptr; \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &local->list); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
        assert_eq!(run.leak_count(), 0, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 3: publishing into `&g_ptr->list` followed by
/// `q_free(e)` stays non-`Safe` (`Unknown`).
#[test]
fn publish_into_static_pointer_heap_root_then_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source = "void subject(void) { \
                  struct item *e = q_alloc(16); \
                  if (!e) return; \
                  mk_list_add(&e->_head, &g_ptr->list); \
                  q_free(e); \
                  }";
    let run = run_subject(source, &contracts);
    assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Negative fail-closed control 4: publishing into a rebound formal or an
/// automatic local struct stays `Unknown` (never `Safe`).
#[test]
fn publish_into_rebound_formal_or_local_struct_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        "void subject(struct holder *h, struct holder *other) { \
         h = other; \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &h->list); \
         }",
        "void subject(void) { \
         struct holder local; \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &local.list); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
        assert_eq!(run.leak_count(), 0, "{source}: {run:?}");
    }
}

/// Positive control 1: publishing an owned allocation into an unrebound formal
/// `&h->list` (or a derived local initialized from `h`) certifies `Safe` and
/// its safety certificate rechecks.
#[test]
fn publish_into_unrebound_formal_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        "void subject(struct holder *h) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &h->list); \
         }",
        "void subject(struct holder *h) { \
         struct holder *d = h; \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &d->list); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Positive control 2: publishing an owned allocation into a static object
/// `&g_obj.list`, `&g_static_list`, or a function-local `static struct holder`
/// certifies `Safe` and its safety certificate rechecks.
#[test]
fn publish_into_static_object_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &g_obj.list); \
         }",
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &g_static_list); \
         }",
        "void subject(void) { \
         static struct holder local_static; \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &local_static.list); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Positive control 3: publishing into `&g_obj.list` or `&h->list`, unlinking
/// with `mk_list_del(&e->_head)`, and freeing with `q_free(e)` certifies
/// `Safe` and its safety certificate rechecks.
#[test]
fn publish_then_unlink_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    for source in [
        "void subject(void) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &g_obj.list); \
         mk_list_del(&e->_head); \
         q_free(e); \
         }",
        "void subject(struct holder *h) { \
         struct item *e = q_alloc(16); \
         if (!e) return; \
         mk_list_add(&e->_head, &h->list); \
         mk_list_del(&e->_head); \
         q_free(e); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/ctx_static_heap_root.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_static_heap_root",
        "subject",
        "ctx_static_heap_root",
        &verdict_lock::canonical_contracts_sha256(&[(
            "test/ctx_static_heap_root.qv",
            ALLOC_AND_LIST_QV,
        )]),
        &[
            (
                "publish_into_static_pointer_heap_root_stays_unknown",
                publish_into_static_pointer_heap_root_stays_unknown as fn(),
            ),
            (
                "publish_into_other_static_pointer_forms_stays_unknown",
                publish_into_other_static_pointer_forms_stays_unknown as fn(),
            ),
            (
                "publish_into_static_pointer_heap_root_then_free_stays_non_safe",
                publish_into_static_pointer_heap_root_then_free_stays_non_safe as fn(),
            ),
            (
                "publish_into_rebound_formal_or_local_struct_stays_unknown",
                publish_into_rebound_formal_or_local_struct_stays_unknown as fn(),
            ),
            (
                "publish_into_unrebound_formal_certifies_safe",
                publish_into_unrebound_formal_certifies_safe as fn(),
            ),
            (
                "publish_into_static_object_certifies_safe",
                publish_into_static_object_certifies_safe as fn(),
            ),
            (
                "publish_then_unlink_then_free_certifies_safe",
                publish_then_unlink_then_free_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_static_heap_root.verdicts.lock"));
}
