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

//! Card **W45-ILI-PREMISES** — LLP64-safe conformance suite verifying gateway
//! constraint 5l's intrusive-list iteration premises (`P-ILI-BODY`,
//! `P-ILI-UNTRACKED`, `P-ILI-BRACED`, typed head chain, non-formal cursors),
//! rule 4 frame protection (`plain` vs `safe`), and fail-closed refusal of
//! element-read and header leaves:
//!
//! 1. **Valid intrusive-list iterations (`Safe` under stated premises)**:
//!    - Plain `mk_list_foreach` reading elements via `mk_list_entry` (`Safe`).
//!    - Safe `mk_list_foreach_safe` unlinking the current element (`Safe`).
//!    - First-element read `mk_list_entry_first` over a typed head (`Safe`).
//!    - Callback-idiom `container_of` over an unwritten, never-bound formal (`Safe`).
//! 2. **Refused header leaves (`Unknown`, never `Safe`)**:
//!    - `P-ILI-BRACED` violated: unbraced loop body.
//!    - `P-ILI-BODY` violated: body writes the cursor (plain and parenthesised).
//!    - `P-ILI-UNTRACKED` violated: lexical guard declines a function that links
//!      a tracked object (`&x->_head`) into the iterated head.
//!    - Untyped head chain (`void *` head).
//!    - Formal parameter used as cursor.
//! 3. **Rule 4 frame protection (`Unknown`, never `Safe`)**:
//!    - Plain iteration unlinking its current element (`PLAIN_REFUSAL`).
//!    - Safe iteration unlinking its saved successor (`SAFE_REFUSAL`).
//! 4. **Refused element-read leaves (`Unknown`, never `Safe`)**:
//!    - `container_of` over a cursor whose iteration was declined.
//!    - `container_of` over an arbitrary non-cursor local pointer.
//!    - `container_of` over a written formal parameter.
//!    - Malformed `container_of` with mismatched member in `__builtin_offsetof`.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`,
//! `__builtin_offsetof`, `int`, no plain `long`/`unsigned long` at contract
//! positions, no `typedef enum`, no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const PLAIN_REFUSAL: &str = "the current element of an intrusive-list iteration that does not \
                             save its successor is unlinked or released";
const SAFE_REFUSAL: &str =
    "the saved successor of an intrusive-list iteration is unlinked or released";
const BRACED_REFUSAL: &str = "braced initializer, expression, or declaration is not modeled";

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_use(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_unlink(entry: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_link(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_borrowed(head);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `__builtin_offsetof` match
// Clang's target model on both LP64 Linux and LLP64 Windows MSVC without
// hosted headers; no plain `long` at contract positions and no `typedef enum`.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ my_size_t;
#define container_of(ptr, type, member) ({                               \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);               \
      (type *)( (char *)__mptr - __builtin_offsetof(type, member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach(curr, head) \
    for (curr = (head)->next; curr != (head); curr = curr->next)
#define mk_list_foreach_safe(curr, n, head) \
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)
#define mk_list_entry_first(ptr, type, member) container_of((ptr)->next, type, member)
struct item {
    int size;
    struct mk_list _head;
    struct mk_list _alt;
};
struct queue {
    struct mk_list items;
    int count;
};
struct untyped_holder {
    void *raw_head;
};
void *q_alloc(my_size_t n);
void q_free(void *p);
void q_use(void *p);
void q_unlink(struct mk_list *entry);
void q_link(struct mk_list *entry, struct mk_list *head);
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_ili_premises.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic W45-ILI-PREMISES contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w45_ili_premises test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            &certificate.summary
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial
            .as_ref()
            .expect("an Unknown result carries a partial summary"),
    };
    let result = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function summary for `{entry}`"));
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

fn has_unsupported(diagnostics: &[LegacyDiagnosticKind], wanted: &str) -> bool {
    diagnostics.iter().any(|kind| {
        matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == wanted)
    })
}

// ---- 1. Valid intrusive-list iterations (Safe under stated premises) ------

#[test]
fn plain_iteration_with_satisfied_premises_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(
        "int subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         struct item *e;\n\
         int total = 0;\n\
         mk_list_foreach(it, &q->items) {\n\
             e = mk_list_entry(it, struct item, _head);\n\
             total += e->size;\n\
             q_use(e);\n\
         }\n\
         return total;\n\
         }",
        "subject",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn safe_iteration_unlinking_current_element_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         struct mk_list *tmp;\n\
         struct item *e;\n\
         mk_list_foreach_safe(it, tmp, &q->items) {\n\
             e = mk_list_entry(it, struct item, _head);\n\
             q_unlink(&e->_head);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn first_element_and_unwritten_formal_element_reads_are_safe() {
    if !clang_available() {
        return;
    }
    let (status_first, diag_first) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct item *e;\n\
         e = mk_list_entry_first(&q->items, struct item, _head);\n\
         q_use(e);\n\
         }",
        "subject",
    );
    assert_eq!(status_first, AnalysisStatus::Safe, "{diag_first:?}");

    let (status_formal, diag_formal) = analyze_entry(
        "void subject(struct mk_list *arg) {\n\
         struct item *e;\n\
         e = mk_list_entry(arg, struct item, _head);\n\
         q_use(e);\n\
         }",
        "subject",
    );
    assert_eq!(status_formal, AnalysisStatus::Safe, "{diag_formal:?}");
}

// ---- 2. Refused header leaves (premises violated -> Unknown) --------------

#[test]
fn unbraced_body_violates_p_ili_braced_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         mk_list_foreach(it, &q->items) q_use(it);\n\
         }",
        "subject",
    );
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
}

#[test]
fn cursor_write_in_body_violates_p_ili_body_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status_plain, diag_plain) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         mk_list_foreach(it, &q->items) {\n\
             it = it->next;\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_plain, AnalysisStatus::Unknown, "{diag_plain:?}");

    let (status_paren, diag_paren) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         mk_list_foreach(it, &q->items) {\n\
             (it) = it->next;\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_paren, AnalysisStatus::Unknown, "{diag_paren:?}");
}

#[test]
fn linking_tracked_object_into_iterated_head_violates_p_ili_untracked() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct item *x = (struct item *)q_alloc(sizeof(struct item));\n\
         struct mk_list *it;\n\
         struct item *e;\n\
         if (!x) { return; }\n\
         q_link(&x->_head, &q->items);\n\
         mk_list_foreach(it, &q->items) {\n\
             e = mk_list_entry(it, struct item, _head);\n\
             q_use(e);\n\
         }\n\
         q_free(x);\n\
         }",
        "subject",
    );
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(has_unsupported(&diagnostics, BRACED_REFUSAL), "{diagnostics:?}");
}

#[test]
fn untyped_head_and_formal_cursor_headers_stay_unknown() {
    if !clang_available() {
        return;
    }
    let (status_formal, diag_formal) = analyze_entry(
        "void subject(struct queue *q, struct mk_list *it) {\n\
         mk_list_foreach(it, &q->items) {\n\
             q_use(q);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_formal, AnalysisStatus::Unknown, "{diag_formal:?}");

    let (status_untyped, diag_untyped) = analyze_entry(
        "void subject(struct untyped_holder *h) {\n\
         struct mk_list *it;\n\
         for (it = ((struct mk_list *)h->raw_head)->next; \
              it != ((struct mk_list *)h->raw_head); \
              it = it->next) {\n\
             q_use(h);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_untyped, AnalysisStatus::Unknown, "{diag_untyped:?}");
}

// ---- 3. Rule 4 frame protection (plain vs safe) ---------------------------

#[test]
fn rule4_refuses_plain_unlink_current_and_safe_unlink_successor() {
    if !clang_available() {
        return;
    }
    let (status_plain, diag_plain) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         struct item *e;\n\
         mk_list_foreach(it, &q->items) {\n\
             e = mk_list_entry(it, struct item, _head);\n\
             q_unlink(&e->_head);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_plain, AnalysisStatus::Unknown, "{diag_plain:?}");
    assert!(has_unsupported(&diag_plain, PLAIN_REFUSAL), "{diag_plain:?}");

    let (status_safe, diag_safe) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         struct mk_list *tmp;\n\
         struct item *next_e;\n\
         mk_list_foreach_safe(it, tmp, &q->items) {\n\
             next_e = mk_list_entry(tmp, struct item, _head);\n\
             q_unlink(&next_e->_head);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status_safe, AnalysisStatus::Unknown, "{diag_safe:?}");
    assert!(has_unsupported(&diag_safe, SAFE_REFUSAL), "{diag_safe:?}");
}

// ---- 4. Refused element-read leaves (Unknown, never Safe) -----------------

#[test]
fn element_read_over_non_cursor_local_or_written_formal_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status_local, diag_local) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *p = q->items.next;\n\
         struct item *e;\n\
         e = mk_list_entry(p, struct item, _head);\n\
         q_use(e);\n\
         }",
        "subject",
    );
    assert_eq!(status_local, AnalysisStatus::Unknown, "{diag_local:?}");
    assert!(has_unsupported(&diag_local, BRACED_REFUSAL), "{diag_local:?}");

    let (status_written, diag_written) = analyze_entry(
        "void subject(struct mk_list *arg, struct mk_list *alt) {\n\
         struct item *e;\n\
         arg = alt;\n\
         e = mk_list_entry(arg, struct item, _head);\n\
         q_use(e);\n\
         }",
        "subject",
    );
    assert_eq!(status_written, AnalysisStatus::Unknown, "{diag_written:?}");
    assert!(has_unsupported(&diag_written, BRACED_REFUSAL), "{diag_written:?}");
}

#[test]
fn malformed_container_of_member_mismatch_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(
        "void subject(struct queue *q) {\n\
         struct mk_list *it;\n\
         struct item *e;\n\
         mk_list_foreach(it, &q->items) {\n\
             e = ({ const typeof(((struct item *)0)->_head) *__mptr = (it); \
                    (struct item *)((char *)__mptr - __builtin_offsetof(struct item, _alt)); });\n\
             q_use(e);\n\
         }\n\
         }",
        "subject",
    );
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert!(has_unsupported(&diagnostics, BRACED_REFUSAL), "{diagnostics:?}");
}
