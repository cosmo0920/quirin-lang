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

//! Card `FB-RETURN-LINKED-ELEMENT`:
//! No `resource_contract_v1` result mode states a returned owned object that is
//! already linked into a container reachable from a formal (as in
//! `flb_sched_timer_create`, which allocates a timer, links it into
//! `sched->timers` via `mk_list_add(&timer->_head, &sched->timers)`, and
//! returns `timer`).
//!
//! This conformance suite verifies fail-closed enforcement and positive
//! controls across the container-publication and summary-derivation boundary:
//!
//! 1. **Returning a published linked element (`Unknown`, no owned summary)**:
//!    allocating `timer`, linking `&timer->_head` into `&sched->timers`, and
//!    returning `timer` fails closed (`AnalysisStatus::Unknown`) with an
//!    `Unsupported` refusal (`refuse_escape_of_published`) and never infers
//!    `resource_return_owned`.
//! 2. **Caller of undeclared linked-element creator (`Unknown`, never `Safe`)**:
//!    a caller receiving the returned timer and freeing it stays `Unknown`.
//! 3. **Returning a partially-published element (`Unknown`, never `Safe`)**:
//!    publishing `timer` on only one branch before `return timer;` fails closed
//!    (`AnalysisStatus::Unknown`) via `published_may` and never certifies
//!    `Safe` or infers `resource_return_owned`.
//! 4. **Freeing a published linked element without unlinking (`Unsafe`)**:
//!    calling `q_free(timer)` while `timer` is still linked into
//!    `&sched->timers` is caught as `AnalysisStatus::Unsafe`
//!    (`LegacyDiagnosticKind::ReleaseAfterEscape`).
//! 5. **Publish, unlink, then free (`Safe`)**:
//!    unlinking via `q_list_del(&timer->_head)` restores direct custody before
//!    `q_free(timer)`, certifying `AnalysisStatus::Safe` (certificate rechecks).
//! 6. **Publish, unlink, then return (`Safe` + inferred `resource_return_owned`)**:
//!    unlinking before `return timer;` certifies `AnalysisStatus::Safe` and
//!    infers `resource_return_owned(nullable)` so a caller that frees the
//!    returned timer certifies `Safe` while a caller that leaks it is `Unsafe`.
//! 7. **Positive control — unlinked owned element return (`Safe` / `Unsafe`)**:
//!    returning a newly allocated unlinked timer certifies `Safe` and infers
//!    `resource_return_owned(nullable)`; a caller freeing it certifies `Safe`
//!    and a caller leaking it is caught as `Unsafe`.
//! 8. **Declared `resource_return_owned` against a linked-return body (`Unknown`)**:
//!    even when an explicit declaration claims `resource_return_owned(nullable)`
//!    for a creator that links and returns the element, checking its own body
//!    fails closed (`AnalysisStatus::Unknown`, never `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `__builtin_offsetof`, `-> unit`, `ptr<mut, u8>`,
//! `resource_released(p, nonnull)`, `resource_return_owned(nullable)`, no plain
//! `long` at contract positions, no `typedef enum`). Contracts are synthetic
//! trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars,
// and `__builtin_offsetof` for intrusive list layout; no plain `long` at
// contract positions and no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;

struct q_list {
    struct q_list *prev;
    struct q_list *next;
};

struct sched_ctx {
    struct q_list timers;
    int active;
};

struct timer_entry {
    int id;
    struct q_list _head;
};

#define q_container_of(ptr, type, member) ({ \\
    const typeof(((type *)0)->member) *__mptr = (ptr); \\
    (type *)((char *)__mptr - __builtin_offsetof(type, member)); })

void *q_alloc(size_t n);
void q_free(void *p);
void q_list_add(struct q_list *entry, struct q_list *head);
void q_list_del(struct q_list *entry);
";

const CONTRACTS_QV: &str = "\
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
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn q_list_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};
";

fn contracts_with(extra_qv: &str) -> ResourceContracts {
    let source = if extra_qv.is_empty() {
        CONTRACTS_QV.to_owned()
    } else {
        format!("{CONTRACTS_QV}\n{extra_qv}")
    };
    load_resource_contract_sources(&BTreeMap::from([(
        "fb_return_linked_element.qv".to_owned(),
        source,
    )]))
    .expect("synthetic fb_return_linked_element contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent fb_return_linked_element test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str, extra_qv: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts_with(extra_qv);
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

#[test]
fn returning_published_linked_element_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
struct timer_entry *timer_create_linked(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    q_list_add(&timer->_head, &sched->timers);
    return timer;
}
";
    let result = analyze_entry(body, "timer_create_linked", "");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "returning an element already linked into a formal-reachable container must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "timer_create_linked");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert!(
        summary.diagnostics.iter().any(|diag| matches!(
            &diag.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("container") || description.contains("publication")
        )),
        "expected Unsupported container-publication refusal diagnostic, got {:?}",
        summary.diagnostics
    );
}

#[test]
fn caller_of_undeclared_linked_creator_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
struct timer_entry *timer_create_linked(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    q_list_add(&timer->_head, &sched->timers);
    return timer;
}

int caller_of_linked_creator(struct sched_ctx *sched) {
    struct timer_entry *t = timer_create_linked(sched);
    if (!t) {
        return -1;
    }
    q_free(t);
    return 0;
}
";
    let result = analyze_entry(body, "caller_of_linked_creator", "");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "caller of linked-element creator must fail closed to Unknown (never Safe), got {result:?}"
    );
    let summary = function_summary(&result, "caller_of_linked_creator");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn returning_partially_published_element_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
struct timer_entry *timer_create_maybe_linked(struct sched_ctx *sched, int link_it) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    if (link_it) {
        q_list_add(&timer->_head, &sched->timers);
    }
    return timer;
}
";
    let result = analyze_entry(body, "timer_create_maybe_linked", "");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "returning an element published on only some paths must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "timer_create_maybe_linked");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn freeing_published_linked_element_without_unlink_is_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
int timer_publish_then_free_without_unlink(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return -1;
    }
    q_list_add(&timer->_head, &sched->timers);
    q_free(timer);
    return 0;
}
";
    let result = analyze_entry(body, "timer_publish_then_free_without_unlink", "");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "freeing a published linked element without unlinking must be Unsafe, got {result:?}"
    );
    let summary = function_summary(&result, "timer_publish_then_free_without_unlink");
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "expected ReleaseAfterEscape diagnostic, got {:?}",
        summary.diagnostics
    );
}

#[test]
fn publish_then_unlink_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int timer_publish_unlink_free(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return -1;
    }
    q_list_add(&timer->_head, &sched->timers);
    q_list_del(&timer->_head);
    q_free(timer);
    return 0;
}
";
    let result = analyze_entry(body, "timer_publish_unlink_free", "");
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["timer_publish_unlink_free"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!("expected Safe for publish -> unlink -> free, got {other:?}"),
    }
}

#[test]
fn publish_then_unlink_then_return_certifies_safe_and_infers_owned() {
    if !clang_available() {
        return;
    }
    let safe_body = "\
struct timer_entry *timer_publish_unlink_return(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    q_list_add(&timer->_head, &sched->timers);
    q_list_del(&timer->_head);
    return timer;
}

int caller_frees_unlinked_return(struct sched_ctx *sched) {
    struct timer_entry *t = timer_publish_unlink_return(sched);
    if (!t) {
        return -1;
    }
    q_free(t);
    return 0;
}
";
    let leak_body = "\
struct timer_entry *timer_publish_unlink_return(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    q_list_add(&timer->_head, &sched->timers);
    q_list_del(&timer->_head);
    return timer;
}

int caller_leaks_unlinked_return(struct sched_ctx *sched) {
    struct timer_entry *t = timer_publish_unlink_return(sched);
    if (!t) {
        return -1;
    }
    return 0;
}
";
    let safe_result = analyze_entry(safe_body, "caller_frees_unlinked_return", "");
    match &safe_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["caller_frees_unlinked_return"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!(
            "expected Safe when caller frees publish->unlink->return result, got {other:?}"
        ),
    }

    let leak_result = analyze_entry(leak_body, "caller_leaks_unlinked_return", "");
    assert!(
        matches!(leak_result, UnrestrictedLegacyResult::Unsafe(_)),
        "expected Unsafe when caller leaks publish->unlink->return result, got {leak_result:?}"
    );
    let leak_summary = function_summary(&leak_result, "caller_leaks_unlinked_return");
    assert_eq!(leak_summary.status, AnalysisStatus::Unsafe);
}

#[test]
fn unlinked_owned_element_return_positive_control() {
    if !clang_available() {
        return;
    }
    let safe_body = "\
struct timer_entry *timer_create_unlinked(void) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    return timer;
}

int caller_frees_unlinked(void) {
    struct timer_entry *t = timer_create_unlinked();
    if (!t) {
        return -1;
    }
    q_free(t);
    return 0;
}
";
    let leak_body = "\
struct timer_entry *timer_create_unlinked(void) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    return timer;
}

int caller_leaks_unlinked(void) {
    struct timer_entry *t = timer_create_unlinked();
    if (!t) {
        return -1;
    }
    return 0;
}
";
    let safe_result = analyze_entry(safe_body, "caller_frees_unlinked", "");
    match &safe_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["caller_frees_unlinked"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!("expected Safe for unlinked owned return + free, got {other:?}"),
    }

    let leak_result = analyze_entry(leak_body, "caller_leaks_unlinked", "");
    assert!(
        matches!(leak_result, UnrestrictedLegacyResult::Unsafe(_)),
        "expected Unsafe for leaked unlinked owned return, got {leak_result:?}"
    );
    let leak_summary = function_summary(&leak_result, "caller_leaks_unlinked");
    assert_eq!(leak_summary.status, AnalysisStatus::Unsafe);
}

#[test]
fn declared_return_owned_never_certifies_linked_return_body_safe() {
    if !clang_available() {
        return;
    }
    let extra_qv = "\
extern fn timer_create_linked(sched: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(sched);
    ensures normal resource_return_owned(nullable);
};
";
    let body = "\
struct timer_entry *timer_create_linked(struct sched_ctx *sched) {
    struct timer_entry *timer = q_alloc(sizeof(struct timer_entry));
    if (!timer) {
        return (struct timer_entry *)0;
    }
    q_list_add(&timer->_head, &sched->timers);
    return timer;
}
";
    let result = analyze_entry(body, "timer_create_linked", extra_qv);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "declaring resource_return_owned must never certify a linked-return body Safe, got {result:?}"
    );
    let summary = function_summary(&result, "timer_create_linked");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}
