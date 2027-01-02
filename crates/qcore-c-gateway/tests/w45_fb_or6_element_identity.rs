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

//! Card **W45-FB-OR6-ELEMENT-IDENTITY** — LLP64-safe conformance suite
//! verifying fail-closed enforcement for:
//!
//! 1. **Rule 10f & Rule 46 (2) foreign element unlink identity**: a container
//!    element recovered with `mk_list_entry_first` / `container_of` is tracked
//!    after a matching foreign unlink, fails closed on member mismatch, and
//!    fails closed on reads/uses after re-publication into another list.
//! 2. **Rule 46 (3) & Rule 91 member destroyer actual**: a bound formal handed
//!    directly to a member-naming destroyer carries its link obligation
//!    (`Safe`), whereas a member field actual (`queued_task->retry`) or an
//!    uninitialised held object fails closed (`Unknown`).
//! 3. **Rule 43 mutually recursive `ElementsReleased` component refusal**: a
//!    non-recursive draining helper publishes `ElementsReleased` for its formal
//!    container, whereas the mutually recursive OR-6 flush pair
//!    (`flb_output_task_queue_flush_one` / `flb_output_task_singleplex_flush_next`
//!    shape) publishes no `ElementsReleased` summary and both members fail
//!    closed (`Unknown`, never `Safe`).
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `__builtin_offsetof`, no plain `long`/`unsigned long` at contract positions,
//! no `typedef enum`, no hosted headers).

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
extern fn q_use(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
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
extern fn retry_destroy(r: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_unpublished(r, _head);\n\
    ensures normal resource_released(r, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn task_destroy(e: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_unpublished(e, _head);\n\
    ensures normal resource_released(e, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `__builtin_offsetof` match
// Clang's target model on both LP64 Linux and LLP64 Windows MSVC without
// hosted headers; no plain `long` at contract positions, no `typedef enum`.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ my_size_t;
#define container_of(ptr, type, member) ({                      \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);      \
      (type *)( (char *)__mptr - __builtin_offsetof(type, member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)
#define mk_list_entry_first(ptr, type, member) container_of((ptr)->next, type, member)
static void mk_list_init(struct mk_list *list) { list->next = list; list->prev = list; }
void *q_alloc(my_size_t n);
void q_free(void *p);
void q_use(void *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
struct retry_item {
    int attempts;
    struct mk_list _head;
};
struct queued_task {
    struct retry_item *retry;
    struct mk_list _head;
    struct mk_list _rotate;
};
struct task_queue {
    struct mk_list pending;
    struct mk_list in_progress;
};
int retry_destroy(struct retry_item *r);
int task_destroy(struct queued_task *e);
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_fb_or6_element_identity.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic OR-6 contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w45_fb_or6_element_identity test: {reason}");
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

fn has_custody_accusation(diagnostics: &[LegacyDiagnosticKind]) -> bool {
    diagnostics.iter().any(|kind| {
        matches!(
            kind,
            LegacyDiagnosticKind::Leak { .. } | LegacyDiagnosticKind::DoubleRelease { .. }
        )
    })
}

fn has_uncontracted_call(diagnostics: &[LegacyDiagnosticKind], callee: &str) -> bool {
    let wanted = format!("call to uncontracted function `{callee}`");
    diagnostics.iter().any(|kind| {
        matches!(kind, LegacyDiagnosticKind::Unsupported { description } if *description == wanted)
    })
}

#[test]
fn foreign_element_unlink_identity_tracks_and_refuses_published_read() {
    if !clang_available() {
        return;
    }

    // Rule 10f(2) + rule 46(2) positive control: element obtained via
    // `mk_list_entry_first(&queue->pending, struct queued_task, _head)`,
    // unlinked through the matching `_head` member, and freed is Safe.
    let (status, diags) = analyze_entry(
        "void subject(struct task_queue *queue) {
            struct queued_task *qt = mk_list_entry_first(&queue->pending, struct queued_task, _head);
            mk_list_del(&qt->_head);
            q_free(qt);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "matching foreign unlink + free should certify Safe, got {diags:?}"
    );

    // Rule 46(2) member mismatch: element bound through `_rotate` handed to
    // `task_destroy` (declared `resource_unpublished(e, _head)`) fails closed.
    let (status, diags) = analyze_entry(
        "void subject(struct task_queue *queue) {
            struct queued_task *qt = mk_list_entry_first(&queue->pending, struct queued_task, _rotate);
            task_destroy(qt);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "mismatched link member at destroyer must fail closed, got {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "mismatched link member must not fabricate a custody accusation: {diags:?}"
    );

    // OR-6 re-publication + use (`flb_output_task_queue_flush_one` shape):
    // after unlinking `qt` from `pending` and re-publishing it into
    // `in_progress`, using `qt` fails closed as a use through a published object.
    let (status, diags) = analyze_entry(
        "void subject(struct task_queue *queue) {
            struct queued_task *qt = mk_list_entry_first(&queue->pending, struct queued_task, _head);
            mk_list_del(&qt->_head);
            mk_list_add(&qt->_head, &queue->in_progress);
            q_use(qt);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "use of foreign element after re-publication must fail closed, got {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "refused use after re-publication must not fabricate a custody accusation: {diags:?}"
    );
}

#[test]
fn member_destroyer_actual_fails_closed_while_carried_formal_admits() {
    if !clang_available() {
        return;
    }

    // Rule 91 positive control: a bound formal handed directly to a
    // member-naming destroyer carries its link obligation and discharges at a
    // caller that initialises `_head`.
    let (status, diags) = analyze_entry(
        "static int retry_wrapper(struct retry_item *r) {
            retry_destroy(r);
            return 0;
        }
        void subject(void) {
            struct retry_item *r = (struct retry_item *)q_alloc(sizeof(struct retry_item));
            if (r == (void *)0) {
                return;
            }
            mk_list_init(&r->_head);
            retry_wrapper(r);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "carried formal link obligation with initialised caller actual should certify Safe, got {diags:?}"
    );

    // Rule 91 boundary (OR-6 `queued_task->retry` shape): the destroyer actual
    // is a member field of a foreign element, NOT a formal. Rule 91 does not
    // reach it, so the body fails closed as Unknown.
    let (status, diags) = analyze_entry(
        "void subject(struct task_queue *queue) {
            struct queued_task *qt = mk_list_entry_first(&queue->pending, struct queued_task, _head);
            mk_list_del(&qt->_head);
            retry_destroy(qt->retry);
            q_free(qt);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "member destroyer actual (`qt->retry`) must fail closed, got {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "member destroyer actual refusal must not fabricate a custody accusation: {diags:?}"
    );

    // Rule 46(3) control: held object whose `_head` links were not initialised
    // fails closed at `retry_destroy`.
    let (status, diags) = analyze_entry(
        "void subject(void) {
            struct retry_item *r = (struct retry_item *)q_alloc(sizeof(struct retry_item));
            if (r == (void *)0) {
                return;
            }
            retry_destroy(r);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "uninitialised held object at element destroyer must fail closed, got {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "uninitialised held object refusal must not fabricate a custody accusation: {diags:?}"
    );
}

#[test]
fn mutually_recursive_flush_pair_with_elements_released_fails_closed() {
    if !clang_available() {
        return;
    }

    // Rule 43 non-recursive baseline: a single draining helper publishes
    // `ElementsReleased` for its formal `queue`, so a caller that published an
    // element into `queue->in_progress` cannot use it after the helper runs.
    let (status, diags) = analyze_entry(
        "static void single_flush_next(struct task_queue *queue) {
            struct queued_task *ended = mk_list_entry_first(&queue->in_progress, struct queued_task, _head);
            mk_list_del(&ended->_head);
            q_free(ended);
        }
        void subject(struct task_queue *queue) {
            struct queued_task *qt = (struct queued_task *)q_alloc(sizeof(struct queued_task));
            if (qt == (void *)0) {
                return;
            }
            mk_list_add(&qt->_head, &queue->in_progress);
            single_flush_next(queue);
            q_use(qt);
        }",
        "subject",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "caller using published element after non-recursive ElementsReleased callee must fail closed, got {diags:?}"
    );
    assert!(
        !has_uncontracted_call(&diags, "single_flush_next"),
        "non-recursive formal-rooted helper should publish ElementsReleased rather than stay uncontracted: {diags:?}"
    );

    // OR-6 mutually recursive flush pair (`flb_output_task_queue_flush_one` ↔
    // `flb_output_task_singleplex_flush_next` shape): neither row is Safe on
    // its own, neither publishes an `ElementsReleased` summary, and both rows
    // plus any caller fail closed as Unknown.
    let mutual_pair = r#"
        static int flush_next(struct task_queue *queue, int flag);

        static int flush_one(struct task_queue *queue, int flag) {
            struct queued_task *qt = mk_list_entry_first(&queue->pending, struct queued_task, _head);
            mk_list_del(&qt->_head);
            mk_list_add(&qt->_head, &queue->in_progress);
            if (flag != 0) {
                flush_next(queue, 0);
            }
            return 0;
        }

        static int flush_next(struct task_queue *queue, int flag) {
            struct queued_task *ended = mk_list_entry_first(&queue->in_progress, struct queued_task, _head);
            mk_list_del(&ended->_head);
            q_free(ended);
            if (flag != 0) {
                flush_one(queue, 0);
            }
            return 0;
        }

        int subject_flush_one(struct task_queue *queue, int flag) {
            return flush_one(queue, flag);
        }

        int subject_flush_next(struct task_queue *queue, int flag) {
            return flush_next(queue, flag);
        }
    "#;

    let (status_one, diags_one) = analyze_entry(mutual_pair, "flush_one");
    assert_eq!(
        status_one,
        AnalysisStatus::Unknown,
        "mutually recursive flush_one must fail closed as Unknown, got {diags_one:?}"
    );
    assert!(
        has_uncontracted_call(&diags_one, "flush_next"),
        "flush_one must observe flush_next as uncontracted (no ElementsReleased summary published): {diags_one:?}"
    );
    assert!(
        !has_custody_accusation(&diags_one),
        "mutually recursive flush_one must not fabricate a custody accusation: {diags_one:?}"
    );

    let (status_next, diags_next) = analyze_entry(mutual_pair, "flush_next");
    assert_eq!(
        status_next,
        AnalysisStatus::Unknown,
        "mutually recursive flush_next must fail closed as Unknown, got {diags_next:?}"
    );
    assert!(
        has_uncontracted_call(&diags_next, "flush_one"),
        "flush_next must observe flush_one as uncontracted (no ElementsReleased summary published): {diags_next:?}"
    );
    assert!(
        !has_custody_accusation(&diags_next),
        "mutually recursive flush_next must not fabricate a custody accusation: {diags_next:?}"
    );

    // Caller of the mutually recursive pair also sees it as uncontracted and
    // fails closed as Unknown.
    let (status_caller, diags_caller) = analyze_entry(mutual_pair, "subject_flush_next");
    assert_eq!(
        status_caller,
        AnalysisStatus::Unknown,
        "caller of mutually recursive flush_next must fail closed as Unknown, got {diags_caller:?}"
    );
    assert!(
        has_uncontracted_call(&diags_caller, "flush_next"),
        "caller must observe flush_next as uncontracted: {diags_caller:?}"
    );
}
