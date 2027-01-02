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

//! Card **W45-FB-BACKLOG-REFERENCE-VOCABULARY** — LLP64-safe conformance suite
//! verifying fail-closed enforcement for Backlog OB-2 (no chunk closed while a
//! wrapper refers to it; partial fan-out `-3` arm) and OB-3 (at most one
//! wrapper per chunk per queue) under `resource_contract_v1`:
//!
//! 1. **Positive controls (`Safe`):**
//!    * Single wrapper carrying one live chunk into a caller queue (rule 12d
//!      carried publication) certifies `Safe` with certificate recheck.
//!    * Releasing a retaining wrapper before closing its retained chunk
//!      (rule 12t `holder_released`) certifies `Safe` with certificate recheck.
//! 2. **OB-2 partial fan-out & held-chunk close fail-closed (non-`Safe`):**
//!    * Closing a chunk after a wrapper carried it into a caller queue reports
//!      `Unsafe` (`ReleaseAfterEscape`, never `Safe`).
//!    * Closing a chunk while a wrapper still retains it (`resource_retained_by`)
//!      fails closed as `Unknown` (`refuse_release_of_held`, never `Safe`).
//!    * Publishing a retaining wrapper and returning while it still holds the
//!      chunk fails closed as `Unknown` (`report_exit`, never `Safe`).
//! 3. **OB-3 shared multi-wrapper fan-out fail-closed (`Unknown`):**
//!    * Linking the same chunk into a second wrapper and publishing both into
//!      backlog queues fails closed as `Unknown` (never `Safe`).
//! 4. **Per-element identity & return-conditioned loop callee boundary (`Unknown`):**
//!    * Iterating `stream->chunks` (`mk_list_foreach` + `mk_list_entry`) and
//!      closing an untracked element chunk after publishing a wrapper fails
//!      closed as `Unknown` (never `Safe`), because v1 has no per-element
//!      abstract identity or wrapper-to-chunk reference relation.
//!    * Calling an uncontracted return-conditioned fan-out helper inside a
//!      backlog loop fails closed as `Unknown` (never `Safe`).
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `__builtin_offsetof`, `ptr<mut, u8>`, `-> unit`, `resource_released(p, nonnull)`,
//! `resource_return_owned(nullable)`, no plain `long`/`unsigned long` at
//! contract positions, no `typedef enum`, no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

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
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn chunk_open() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn chunk_close(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_borrowed(head);\n\
    ensures normal resource_published(entry, head);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn wrapper_bind_chunk(w: ptr<mut, u8>, ch: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(w);\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_retained_by(ch, w);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__`, `int`, and `__builtin_offsetof`
// match Clang's target model on both LP64 Linux and LLP64 Windows MSVC without
// hosted headers; no plain `long` at contract positions and no `typedef enum`.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ my_size_t;
#define container_of(ptr, type, member) ({                      \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);      \
      (type *)( (char *)__mptr - __builtin_offsetof(type, member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach(curr, head) \
    for (curr = (head)->next; curr != (head); curr = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)

struct cio_chunk {
    int id;
    struct mk_list _head;
};
struct cio_stream {
    struct mk_list chunks;
};
struct backlog_wrapper {
    struct cio_chunk *chunk;
    struct mk_list _head;
};
struct segregated_backlog {
    struct mk_list chunks;
};

void *q_alloc(my_size_t n);
void q_free(void *p);
struct cio_chunk *chunk_open(void);
void chunk_close(struct cio_chunk *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void wrapper_bind_chunk(struct backlog_wrapper *w, struct cio_chunk *ch);
int sb_append_fanout_uncontracted(struct segregated_backlog *q, struct cio_chunk *ch);
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_fb_backlog_reference_vocabulary.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic backlog reference-vocabulary contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent w45_fb_backlog_reference_vocabulary test: {reason}"
            );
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
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("Unknown carries partial summary")
        }
    };
    let result = &summary.functions[entry];
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

#[test]
fn positive_controls_single_wrapper_carry_and_holder_release_before_close_certify_safe() {
    if !clang_available() {
        return;
    }

    // Positive control 1 (rule 12d): one wrapper carries one live chunk into a
    // caller queue and exits cleanly without closing the chunk.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            w->chunk = ch;
            mk_list_add(&w->_head, &q->chunks);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "single wrapper carrying one live chunk into caller queue should certify Safe, got {diags:?}"
    );

    // Positive control 2 (rule 12t): destroying the retaining wrapper ends its
    // retention record before closing the chunk, certifying Safe.
    let (status, diags) = analyze_entry(
        "int subject(void) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            wrapper_bind_chunk(w, ch);
            q_free(w);
            chunk_close(ch);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "destroying wrapper holder before closing retained chunk should certify Safe, got {diags:?}"
    );
}

#[test]
fn ob2_close_after_wrapper_carry_or_while_retained_never_certifies_safe() {
    if !clang_available() {
        return;
    }

    // OB-2 partial fan-out shape: wrapper carries chunk into queue, then the
    // error arm closes the chunk while the wrapper still refers to it.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            w->chunk = ch;
            mk_list_add(&w->_head, &q->chunks);
            chunk_close(ch);
            return -3;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "closing a chunk after a wrapper carried it into a queue must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "closing a carried chunk must report Unsafe (ReleaseAfterEscape), got {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "expected ReleaseAfterEscape on carried chunk close, got {diags:?}"
    );

    // OB-2 rule 12t shape: closing a chunk while a wrapper still retains it
    // fails closed as Unknown (`refuse_release_of_held`), never Safe.
    let (status, diags) = analyze_entry(
        "int subject(void) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            wrapper_bind_chunk(w, ch);
            chunk_close(ch);
            q_free(w);
            return -3;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "closing a chunk while retained by a live wrapper must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "closing a retained chunk must fail closed as Unknown, got {diags:?}"
    );

    // Rule 12t exit guard: publishing a retaining wrapper and returning while
    // it still holds the chunk fails closed as Unknown (`report_exit`).
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            wrapper_bind_chunk(w, ch);
            mk_list_add(&w->_head, &q->chunks);
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "returning while a published wrapper retains a chunk must never certify Safe, got {diags:?}"
    );
}

#[test]
fn ob3_two_wrappers_referencing_same_chunk_fails_closed_unknown() {
    if !clang_available() {
        return;
    }

    // OB-3 / shared fan-out: two distinct wrappers referencing the same chunk
    // published into backlog queues cannot be certified by v1 (which lacks a
    // shared wrapper-to-chunk reference relation) and fails closed as Unknown.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q1, struct segregated_backlog *q2) {
            struct cio_chunk *ch = chunk_open();
            if (ch == (void *)0) {
                return -1;
            }
            struct backlog_wrapper *w1 =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w1 == (void *)0) {
                chunk_close(ch);
                return -1;
            }
            struct backlog_wrapper *w2 =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w2 == (void *)0) {
                q_free(w1);
                chunk_close(ch);
                return -1;
            }
            w1->chunk = ch;
            w2->chunk = ch;
            mk_list_add(&w1->_head, &q1->chunks);
            mk_list_add(&w2->_head, &q2->chunks);
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "publishing a second wrapper referencing an already-carried chunk must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "shared multi-wrapper chunk publication must fail closed as Unknown, got {diags:?}"
    );
}

#[test]
fn per_element_list_close_and_return_conditioned_fanout_fail_closed_unknown() {
    if !clang_available() {
        return;
    }

    // `sb_segregate_chunks` shape: iterating `stream->chunks` with no
    // per-element identity, publishing a wrapper pointing to `ch`, and closing
    // `ch` on an error arm fails closed as Unknown (never Safe).
    let (status, diags) = analyze_entry(
        "int subject(struct cio_stream *stream, struct segregated_backlog *q, int fail_arm) {
            struct mk_list *it;
            struct cio_chunk *ch;
            mk_list_foreach(it, &stream->chunks) {
                ch = mk_list_entry(it, struct cio_chunk, _head);
                struct backlog_wrapper *w =
                    (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
                if (w == (void *)0) {
                    return -1;
                }
                w->chunk = ch;
                mk_list_add(&w->_head, &q->chunks);
                if (fail_arm) {
                    chunk_close(ch);
                    return -3;
                }
            }
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "closing a list-element chunk after wrapper publication must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "list-element chunk close without per-element identity must fail closed as Unknown, got {diags:?}"
    );

    // Return-conditioned fan-out callee inside a list loop: v1 has no
    // return-conditioned reference-relation summary, so the uncontracted
    // callee fails closed as Unknown (never Safe).
    let (status, diags) = analyze_entry(
        "int subject(struct cio_stream *stream, struct segregated_backlog *q) {
            struct mk_list *it;
            struct cio_chunk *ch;
            mk_list_foreach(it, &stream->chunks) {
                ch = mk_list_entry(it, struct cio_chunk, _head);
                int rc = sb_append_fanout_uncontracted(q, ch);
                if (rc == -3) {
                    chunk_close(ch);
                    return -3;
                }
            }
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "return-conditioned fan-out loop without reference summary must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "return-conditioned fan-out loop must fail closed as Unknown, got {diags:?}"
    );
}
