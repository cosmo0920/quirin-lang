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

//! Card **W45-FB-BACKLOG-PUBLICATION-BLOCKED** — LLP64-safe conformance suite
//! verifying fail-closed enforcement for backlog OB-1 (rule 10d intrusive-list
//! publication and indirect-access refusal):
//!
//! 1. **Single-queue publication (`Safe`)**: allocating a backlog wrapper and
//!    linking it once into a caller-supplied queue certifies `Safe`, and
//!    explicitly unlinking before re-publishing into a second queue likewise
//!    certifies `Safe`.
//! 2. **Double-publication into two queues (non-`Safe`)**: linking an already-
//!    published wrapper into a second queue (via `&w->_head` or plain `w`)
//!    fails closed (`Unknown`, never `Safe`).
//! 3. **Release after publication (`Unsafe`)**: releasing a published wrapper
//!    without unlinking reports `ReleaseAfterEscape` (`Unsafe`).
//! 4. **Unmodeled indirect-access byte counter (`Unknown`)**: reading or
//!    updating the two-hop byte counter `backlog->ins->fs_backlog_chunks_size`
//!    (`sb_append_chunk_to_segregated_backlog` shape) fails closed (`Unknown`,
//!    never `Safe`) while rule 10d still withdraws any false leak on the
//!    published wrapper.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted headers).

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
    ensures normal resource_released(p, nullable);\n\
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
extern fn mk_list_del(entry: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_unpublished(entry);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_publish_plain(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_borrowed(head);\n\
    ensures normal resource_published(entry, head);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `int` match Clang's target
// model on both LP64 Linux and LLP64 Windows MSVC without hosted headers;
// no plain `long` at contract positions and no `typedef enum`.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ my_size_t;
struct mk_list { struct mk_list *prev, *next; };
struct backlog_wrapper {
    int size;
    struct mk_list _head;
};
struct input_instance {
    my_size_t fs_backlog_chunks_size;
    my_size_t fs_backlog_chunks_limit;
};
struct segregated_backlog {
    struct input_instance *ins;
    struct mk_list chunks;
};
void *q_alloc(my_size_t n);
void q_free(void *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
void q_publish_plain(void *entry, struct mk_list *head);
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_fb_backlog_publication_blocked.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic backlog publication contracts load")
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
                "skipping Clang-dependent w45_fb_backlog_publication_blocked test: {reason}"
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
fn single_queue_publication_certifies_safe() {
    if !clang_available() {
        return;
    }

    // Positive control: owned wrapper published once into a caller formal's queue.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *backlog) {
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &backlog->chunks);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "single-queue publication of an owned wrapper should certify Safe, got {diags:?}"
    );

    // Positive control: explicit unlink before migrating the wrapper to a second queue.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q1, struct segregated_backlog *q2) {
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &q1->chunks);
            mk_list_del(&w->_head);
            mk_list_add(&w->_head, &q2->chunks);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "publish + unlink + re-publish into a second queue should certify Safe, got {diags:?}"
    );
}

#[test]
fn double_publication_into_two_queues_fails_closed() {
    if !clang_available() {
        return;
    }

    // Double-publication via intrusive member `&w->_head` into two distinct queues.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q1, struct segregated_backlog *q2) {
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &q1->chunks);
            mk_list_add(&w->_head, &q2->chunks);
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "double-publication via `&w->_head` into two queues must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "double-publication via `&w->_head` must fail closed as Unknown, got {diags:?}"
    );

    // Double-publication via plain pointer `w` into two queues (reaches
    // `legacy_container_publication::apply_with` directly).
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *q1, struct segregated_backlog *q2) {
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            q_publish_plain(w, &q1->chunks);
            q_publish_plain(w, &q2->chunks);
            return 0;
        }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "double-publication via plain `w` into two queues must never certify Safe, got {diags:?}"
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "double-publication via plain `w` must fail closed as Unknown, got {diags:?}"
    );

    // Publication into a local (non-caller) queue fails closed as Unknown.
    let (status, diags) = analyze_entry(
        "int subject(void) {
            struct mk_list local_q;
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &local_q);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "publication into a local queue must fail closed as Unknown, got {diags:?}"
    );
}

#[test]
fn release_after_publication_reports_unsafe() {
    if !clang_available() {
        return;
    }

    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *backlog) {
            struct backlog_wrapper *w =
                (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &backlog->chunks);
            q_free(w);
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "releasing a published wrapper without unlinking must report Unsafe, got {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "expected ReleaseAfterEscape diagnostic, got {diags:?}"
    );
}

#[test]
fn indirect_byte_counter_access_fails_closed_unknown() {
    if !clang_available() {
        return;
    }

    // `sb_append_chunk_to_segregated_backlog` shape: rule 10d models the
    // `mk_list_add` publication (no false leak), while the two-hop byte
    // counter read/update `backlog->ins->fs_backlog_chunks_size` fails closed
    // as `Unknown`.
    let (status, diags) = analyze_entry(
        "int subject(struct segregated_backlog *backlog, my_size_t chunk_size) {
            struct backlog_wrapper *w;
            if (backlog->ins->fs_backlog_chunks_size + chunk_size >
                backlog->ins->fs_backlog_chunks_limit) {
                return -1;
            }
            w = (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return -1;
            }
            mk_list_add(&w->_head, &backlog->chunks);
            backlog->ins->fs_backlog_chunks_size += chunk_size;
            return 0;
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "two-hop indirect byte counter access must fail closed as Unknown, got {diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "rule 10d must withdraw any false leak on the published wrapper, got {diags:?}"
    );
}
