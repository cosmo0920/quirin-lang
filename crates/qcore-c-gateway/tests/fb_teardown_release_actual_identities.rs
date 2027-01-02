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

//! Card `FB-TEARDOWN-RELEASE-ACTUAL-IDENTITIES`:
//! Declared Fluent Bit teardown destroyers (`resource_released(p, nonnull)` and
//! element destroyers `resource_unpublished(p, _head)` + `resource_released(p, nonnull)`)
//! certify `Safe` only when the released actual is bound to a settled local,
//! a matching published object, or an admitted safe-iteration list entry; they
//! fail closed (`Unknown`, never `Safe`) when the released actual is an unbound
//! caller formal, an un-unlinked or link-mismatched list entry, an unbound
//! member read (e.g. `h->task`), or a nullable local handed to a non-null
//! destroyer.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `__builtin_offsetof`
//! for `offsetof`, `int` scalars, `-> unit`, `ptr<mut, u8>`,
//! `resource_released(p, nonnull)`, no plain `long` at contract positions,
//! no `typedef enum`, no hosted headers). Contracts are synthetic trusted test
//! assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `__builtin_offsetof`
// for `offsetof`, `int` scalars, no plain `long` at contract positions, no
// `typedef enum`, no hosted `#include <stddef.h>`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
#define offsetof(type, member) __builtin_offsetof(type, member)
#define container_of(ptr, type, member) ({                      \\
      const typeof( ((type *)0)->member ) *__mptr = (ptr);      \\
      (type *)( (char *)__mptr - offsetof(type, member) );})

struct mk_list {
    struct mk_list *prev;
    struct mk_list *next;
};

#define mk_list_foreach_safe(curr, n, head) \\
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)

typedef struct item {
    int id;
    struct mk_list _head;
    struct mk_list _rotate_head;
} item_t;

typedef struct ctx {
    struct mk_list items;
    struct mk_list rotated;
} ctx_t;

typedef struct holder {
    item_t *task;
} holder_t;

void *q_alloc(size_t n);
void q_free(void *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
void item_destroy(item_t *p);
void elem_destroy(item_t *p);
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

extern fn item_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn elem_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_unpublished(p, _head);
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fb_teardown_release_actual_identities.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic teardown destroyer contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent teardown release actual identities test: {reason}");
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
fn bound_local_plain_destroyer_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_bound_local(void) {
    item_t *p = (item_t *)q_alloc(sizeof(item_t));
    if (!p) {
        return;
    }
    item_destroy(p);
}
";
    let result = analyze_entry(body, "teardown_bound_local");
    let cert = match &result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("bound local handed to declared destroyer must certify Safe, got {other:?}"),
    };
    check_legacy_safety_certificate(cert).expect("certificate rechecks");
    assert_eq!(
        cert.summary.functions["teardown_bound_local"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn published_local_matching_member_element_destroyer_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_published_local(ctx_t *ctx) {
    item_t *p = (item_t *)q_alloc(sizeof(item_t));
    if (!p) {
        return;
    }
    mk_list_add(&p->_head, &ctx->items);
    elem_destroy(p);
}
";
    let result = analyze_entry(body, "teardown_published_local");
    let cert = match &result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!(
            "published local with matching link member handed to element destroyer must certify Safe, got {other:?}"
        ),
    };
    check_legacy_safety_certificate(cert).expect("certificate rechecks");
    assert_eq!(
        cert.summary.functions["teardown_published_local"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn safe_iterated_matching_list_entry_element_destroyer_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_admitted_list_entry(struct ctx *ctx) {
    struct mk_list *head;
    struct mk_list *tmp;
    struct item *e;

    mk_list_foreach_safe(head, tmp, &ctx->items) {
        e = mk_list_entry(head, struct item, _head);
        elem_destroy(e);
    }
}
";
    let result = analyze_entry(body, "teardown_admitted_list_entry");
    let cert = match &result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!(
            "admitted safe-iteration list entry with matching link member must certify Safe, got {other:?}"
        ),
    };
    check_legacy_safety_certificate(cert).expect("certificate rechecks");
    assert_eq!(
        cert.summary.functions["teardown_admitted_list_entry"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn unbound_caller_formal_plain_destroyer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_unbound_formal(item_t *p, item_t *alt, int pick) {
    if (pick) {
        p = alt;
    }
    item_destroy(p);
}
";
    let result = analyze_entry(body, "teardown_unbound_formal");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "unbound caller formal handed to declared destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_unbound_formal");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn unbound_caller_formal_element_destroyer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_unbound_formal_elem(item_t *p, item_t *alt, int pick) {
    if (pick) {
        p = alt;
    }
    elem_destroy(p);
}
";
    let result = analyze_entry(body, "teardown_unbound_formal_elem");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "unbound caller formal handed to declared element destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_unbound_formal_elem");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn un_unlinked_list_entry_plain_destroyer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_un_unlinked_entry(ctx_t *ctx) {
    struct mk_list *head;
    struct mk_list *tmp;
    item_t *e;

    mk_list_foreach_safe(head, tmp, &ctx->items) {
        e = mk_list_entry(head, item_t, _head);
        item_destroy(e);
    }
}
";
    let result = analyze_entry(body, "teardown_un_unlinked_entry");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "un-unlinked list entry handed to plain destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_un_unlinked_entry");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn mismatched_link_member_list_entry_element_destroyer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_mismatched_member_entry(ctx_t *ctx) {
    struct mk_list *head;
    struct mk_list *tmp;
    item_t *e;

    mk_list_foreach_safe(head, tmp, &ctx->rotated) {
        e = mk_list_entry(head, item_t, _rotate_head);
        elem_destroy(e);
    }
}
";
    let result = analyze_entry(body, "teardown_mismatched_member_entry");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "list entry linked through _rotate_head handed to _head element destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_mismatched_member_entry");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn unbound_member_read_direct_actual_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_member_read_direct(holder_t *h) {
    item_destroy(h->task);
}
";
    let result = analyze_entry(body, "teardown_member_read_direct");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "unbound member-read actual h->task handed to declared destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_member_read_direct");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn unbound_member_read_via_local_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_member_read_local(holder_t *h) {
    item_t *t = h->task;
    item_destroy(t);
}
";
    let result = analyze_entry(body, "teardown_member_read_local");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "unbound member read copied into local handed to declared destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_member_read_local");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn nullable_local_nonnull_destroyer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void teardown_nullable_local(void) {
    item_t *p = (item_t *)q_alloc(sizeof(item_t));
    item_destroy(p);
}
";
    let result = analyze_entry(body, "teardown_nullable_local");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "nullable local handed to non-null declared destroyer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "teardown_nullable_local");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}
