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

//! Card `LERI-HELD-FORMAL-LINK-OBLIGATION` (gateway rules 46 & 91):
//! a formal handed to an element destroyer refuses: its links are its caller's.
//!
//! Handing a formal parameter directly to an element destroyer requires carried
//! link evidence at the caller (either `resource_unpublished(p, MEMBER)` for an
//! unconditional destroyer wrapper, or `resource_links_valid(p, MEMBER)` for an
//! exit-class helper that destroys on a failure return only). Missing, killed,
//! or mismatched link obligations must fail closed (`Unknown`), never `Safe`:
//!
//! 1. **Unlinked / self-initialised caller to carried destroyer wrapper (`Safe`)**:
//!    allocating `e`, initialising `mk_list_init(&e->_head)`, and calling a
//!    wrapper that hands `e` to `item_destroy(e)` certifies `Safe` (and
//!    rechecks via `check_legacy_safety_certificate`).
//! 2. **Published (same member) and foreign (same member) callers (`Safe`)**:
//!    a caller that publishes `e` through `_head` or iterates a foreign element
//!    bound through `_head` and hands it to the wrapper certifies `Safe`.
//! 3. **Exit-class enqueue helper with initialised caller (`Safe`)**:
//!    a caller that initialises `mk_list_init(&e->_head)` and tests the return
//!    code of an enqueue helper (destroys on `-1`, stores on `0`) certifies
//!    `Safe`.
//! 4. **Un-unlinked / uninitialised caller (`Unknown`)**:
//!    passing a freshly allocated `e` without `mk_list_init(&e->_head)` to the
//!    destroyer wrapper or exit-class enqueue helper fails closed (`Unknown`).
//! 5. **Mismatched link member (`Unknown`)**:
//!    initialising or publishing or binding `_rotate` when the destroyer
//!    unlinks `_head` fails closed (`Unknown`).
//! 6. **Standalone formal without carried-link evidence (`Unknown`)**:
//!    - handing a formal to a memberless destroyer (`bare_destroy(e)`),
//!    - handing a formal whose body has a declared `resource_released(e, nonnull)`
//!      contract without `resource_unpublished(e, _head)`,
//!    - handing a formal whose carried record is killed by `q_use(e)` before
//!      `item_destroy(e)`, and
//!    - handing a formal with only `requires resource_links_valid(e, _head)` to
//!      `item_destroy(e)`
//!    all fail closed (`Unknown`) with zero false `Leak`/`DoubleRelease`
//!    accusations.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `__builtin_offsetof`, `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`,
//! no `#include <stddef.h>`, no plain `long` at contract positions, no
//! `typedef enum`). Contracts are synthetic trusted test assumptions.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `__builtin_offsetof`
// (no `#include <stddef.h>`), `int` scalars, no plain `long` at contract
// positions, no `typedef enum`.
const BASE_C_DECLS: &str = r#"
typedef __SIZE_TYPE__ size_t;
#define container_of(ptr, type, member) ({                              \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);              \
      (type *)( (char *)__mptr - __builtin_offsetof(type, member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach_safe(curr, n, head) \
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)

static void mk_list_init(struct mk_list *list) {
    list->next = list;
    list->prev = list;
}

static void mk_list_half_init(struct mk_list *list) {
    list->next = list;
}

void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
void *q_alloc(size_t n);
void *q_try_alloc(size_t n);
void q_free(void *p);
void q_use(void *p);

struct item {
    int id;
    struct mk_list _head;
    struct mk_list _rotate;
};

struct holder {
    struct item *r;
    struct mk_list _head;
};

struct queue {
    struct mk_list items;
    struct mk_list rotated;
    struct mk_list pending;
};

int item_destroy(struct item *e);
int bare_destroy(struct item *e);
void plain_release_decl(struct item *e);
int pre_only_release_decl(struct item *e);
"#;

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_try_alloc(n: usize) -> ptr<mut, u8>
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

extern fn q_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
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

extern fn item_destroy(e: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_unpublished(e, _head);
    ensures normal resource_released(e, nonnull);
    ensures normal resource_return_none();
};

extern fn bare_destroy(e: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_unpublished(e);
    ensures normal resource_released(e, nonnull);
    ensures normal resource_return_none();
};

extern fn plain_release_decl(e: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(e, nonnull);
    ensures normal resource_return_none();
};

extern fn pre_only_release_decl(e: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_links_valid(e, _head);
    ensures normal resource_released(e, nonnull);
    ensures normal resource_return_none();
};
";

const DESTROY_WRAPPER: &str = "
static void destroy_wrapper(struct item *e) {
    item_destroy(e);
}
";

const ENQUEUE_OR_DESTROY: &str = "
static int enqueue_or_destroy(struct queue *q, struct item *r) {
    struct holder *h = q_try_alloc(sizeof(struct holder));
    if (!h) {
        if (r) {
            item_destroy(r);
        }
        return -1;
    }
    h->r = r;
    mk_list_add(&h->_head, &q->pending);
    return 0;
}
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "leri_held_formal_link_obligation.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic LERI-HELD-FORMAL-LINK-OBLIGATION contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent LERI-HELD-FORMAL-LINK-OBLIGATION test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        entry,
        &env,
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"))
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

fn accusation_count(summary: &LegacyFunctionSummary) -> usize {
    summary
        .diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d.kind,
                LegacyDiagnosticKind::Leak { .. } | LegacyDiagnosticKind::DoubleRelease { .. }
            )
        })
        .count()
}

fn assert_safe_with_certificate(body: &str, entry: &str) {
    let result = analyze_entry(body, entry);
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(cert)
                .expect("Safe certificate must recheck cleanly");
            assert_eq!(cert.summary.functions[entry].status, AnalysisStatus::Safe);
        }
        other => panic!("expected Safe for `{entry}`, got {other:?}"),
    }
}

fn assert_unknown_fail_closed(body: &str, entry: &str, label: &str) {
    let result = analyze_entry(body, entry);
    let summary = function_summary(&result, entry);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "{label}: expected Unknown, got {:?}\ndiagnostics: {:?}",
        summary.status,
        summary.diagnostics
    );
    assert_eq!(
        accusation_count(&summary),
        0,
        "{label}: fail-closed refusal must not emit false Leak/DoubleRelease accusations: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unlinked_initialised_caller_to_carried_destroyer_wrapper_is_safe() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(void) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_init(&e->_head);
             destroy_wrapper(e);
         }}"
    );
    assert_safe_with_certificate(&body, "subject");
}

#[test]
fn published_and_foreign_same_member_callers_to_carried_destroyer_are_safe() {
    if !clang_available() {
        return;
    }
    let published = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(struct queue *q) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_add(&e->_head, &q->items);
             destroy_wrapper(e);
         }}"
    );
    assert_safe_with_certificate(&published, "subject");

    let foreign = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(struct queue *q) {{
             struct mk_list *c, *n;
             struct item *e;
             mk_list_foreach_safe(c, n, &q->items) {{
                 e = mk_list_entry(c, struct item, _head);
                 destroy_wrapper(e);
             }}
         }}"
    );
    assert_safe_with_certificate(&foreign, "subject");
}

#[test]
fn exit_class_enqueue_helper_with_initialised_caller_is_safe() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "{ENQUEUE_OR_DESTROY}\n\
         void subject(struct queue *q) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_init(&e->_head);
             if (enqueue_or_destroy(q, e) != 0) {{
                 return;
             }}
         }}"
    );
    assert_safe_with_certificate(&body, "subject");
}

#[test]
fn un_unlinked_or_uninitialised_caller_refuses_unknown() {
    if !clang_available() {
        return;
    }
    let uninitialised_wrapper = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(void) {{
             struct item *e = q_alloc(sizeof(struct item));
             destroy_wrapper(e);
         }}"
    );
    assert_unknown_fail_closed(&uninitialised_wrapper, "subject", "uninitialised-wrapper");

    let half_initialised_wrapper = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(void) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_half_init(&e->_head);
             destroy_wrapper(e);
         }}"
    );
    assert_unknown_fail_closed(
        &half_initialised_wrapper,
        "subject",
        "half-initialised-wrapper",
    );

    let uninitialised_enqueue = format!(
        "{ENQUEUE_OR_DESTROY}\n\
         void subject(struct queue *q) {{
             struct item *e = q_alloc(sizeof(struct item));
             if (enqueue_or_destroy(q, e) != 0) {{
                 return;
             }}
         }}"
    );
    assert_unknown_fail_closed(&uninitialised_enqueue, "subject", "uninitialised-enqueue");
}

#[test]
fn mismatched_link_member_caller_refuses_unknown() {
    if !clang_available() {
        return;
    }
    let init_other_member = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(void) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_init(&e->_rotate);
             destroy_wrapper(e);
         }}"
    );
    assert_unknown_fail_closed(&init_other_member, "subject", "init-other-member");

    let published_other_member = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(struct queue *q) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_add(&e->_rotate, &q->rotated);
             destroy_wrapper(e);
         }}"
    );
    assert_unknown_fail_closed(
        &published_other_member,
        "subject",
        "published-other-member",
    );

    let foreign_other_member = format!(
        "{DESTROY_WRAPPER}\n\
         void subject(struct queue *q) {{
             struct mk_list *c, *n;
             struct item *e;
             mk_list_foreach_safe(c, n, &q->rotated) {{
                 e = mk_list_entry(c, struct item, _rotate);
                 destroy_wrapper(e);
             }}
         }}"
    );
    assert_unknown_fail_closed(&foreign_other_member, "subject", "foreign-other-member");

    let enqueue_other_member = format!(
        "{ENQUEUE_OR_DESTROY}\n\
         void subject(struct queue *q) {{
             struct item *e = q_alloc(sizeof(struct item));
             mk_list_init(&e->_rotate);
             if (enqueue_or_destroy(q, e) != 0) {{
                 return;
             }}
         }}"
    );
    assert_unknown_fail_closed(&enqueue_other_member, "subject", "enqueue-other-member");
}

#[test]
fn standalone_formal_without_carried_link_evidence_refuses_unknown() {
    if !clang_available() {
        return;
    }
    // Memberless destroyer: no link member to carry to the caller.
    assert_unknown_fail_closed(
        "void subject(struct item *e) { bare_destroy(e); }",
        "subject",
        "standalone-memberless-destroyer",
    );

    // Declared contract states `resource_released(e, nonnull)` without
    // `resource_unpublished(e, _head)`: no carried link record is seeded.
    assert_unknown_fail_closed(
        "void plain_release_decl(struct item *e) { item_destroy(e); }",
        "plain_release_decl",
        "standalone-declared-without-carried-clause",
    );

    // Formal handed to `q_use(e)` before `item_destroy(e)`: kills the carried
    // `Ready(_head)` record before the destroyer runs.
    assert_unknown_fail_closed(
        "void subject(struct item *e) { q_use(e); item_destroy(e); }",
        "subject",
        "standalone-formal-mutated-before-destroy",
    );

    // Declared `requires resource_links_valid(e, _head)` states no unlink, so
    // releasing `e` through `item_destroy(e)` fails validation.
    assert_unknown_fail_closed(
        "int pre_only_release_decl(struct item *e) { item_destroy(e); return 0; }",
        "pre_only_release_decl",
        "standalone-precondition-only-released-by-destroyer",
    );
}
