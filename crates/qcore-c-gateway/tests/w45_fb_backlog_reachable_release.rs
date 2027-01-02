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

//! Card **W45-FB-BACKLOG-REACHABLE-RELEASE** — LLP64-safe conformance suite
//! verifying fail-closed enforcement for Backlog OB-6 / OB-7 / OB-10 reachable
//! wrapper release vs v1 `Borrowed`:
//!
//! 1. **Checked plain v1 `Borrowed` specification refusal (`§C06.3`, rule 43):**
//!    a callee that unlinks and frees a wrapper reached through a borrowed
//!    queue formal (`sb_drain_checked`, modeling `sb_destroy_backlog` /
//!    `sb_remove_chunk_from_segregated_backlogs`) contradicts a checked plain
//!    v1 `Borrowed` specification (`requires resource_body_checked;` with
//!    `resource_borrowed(q)` alone). The specification is withdrawn and the
//!    callee fails closed (`Unknown`, never `Safe`), whereas a read-only queue
//!    inspector establishes the same checked `Borrowed` specification (`Safe`).
//! 2. **OB-6 / OB-7 / OB-10 derived `ElementsReleased` caller soundness
//!    (rule 43 & rule 43(4) `FORGET-MARK-BORROWED-USE`):** an undeclared
//!    formal-rooted queue drainer publishes `ElementsReleased` on its queue
//!    formal rather than plain `Borrowed`. A caller that publishes a wrapper
//!    into the queue and calls the drainer fails closed (`Unknown`, with
//!    `forget-marked-use`) on any subsequent borrowed use (`q_use(w)`), unlink,
//!    or release of `w` (OB-6), while a clean exit without touching `w` again
//!    certifies `Safe` (OB-7 / OB-10 positive control).
//! 3. **Unnamed static queue drain summary withholding & nested member release
//!    refusal:** draining wrappers from a static/global queue withholds any
//!    summary so callers observe an uncontracted call (`Unknown`), and freeing
//!    an unlinked nested member reached through a wrapper (`q_free(w->chunk)`)
//!    fails closed (`Unknown`, never `Safe`).
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `__builtin_offsetof`, `ptr<mut, u8>`, `-> unit`, no plain `long`/`unsigned
//! long` at contract positions, no `typedef enum`, no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const BASE_CONTRACTS: &str = "\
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
};\n";

const CHECKED_BORROWED_SPECS: &str = "\
module checked_specs;\n\
extern fn sb_drain_checked(q: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_body_checked;\n\
    ensures normal resource_borrowed(q);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn sb_inspect_checked(q: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_body_checked;\n\
    ensures normal resource_borrowed(q);\n\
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
void *q_alloc(my_size_t n);
void q_free(void *p);
void q_use(void *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void mk_list_del(struct mk_list *entry);
struct chunk_handle {
    int id;
};
struct backlog_wrapper {
    struct chunk_handle *chunk;
    struct mk_list _head;
};
struct backlog_queue {
    struct mk_list chunks;
};
"#;

fn base_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_fb_backlog_reachable_release_base.qv".to_owned(),
        BASE_CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic backlog contracts load")
}

fn checked_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "w45_fb_backlog_reachable_release_base.qv".to_owned(),
            BASE_CONTRACTS.to_owned(),
        ),
        (
            "w45_fb_backlog_reachable_release_checked.qv".to_owned(),
            CHECKED_BORROWED_SPECS.to_owned(),
        ),
    ]))
    .expect("the synthetic checked backlog contracts load")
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
                "skipping Clang-dependent w45_fb_backlog_reachable_release test: {reason}"
            );
            false
        }
    }
}

fn analyze_entry(
    body: &str,
    entry: &str,
    contracts: &ResourceContracts,
) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        entry,
        contracts,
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

fn has_not_established(diagnostics: &[LegacyDiagnosticKind], function: &str) -> bool {
    let prefix = format!("declared specification of `{function}` is not established");
    diagnostics.iter().any(|kind| {
        matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description.starts_with(&prefix))
    })
}

#[test]
fn checked_borrowed_spec_refuses_queue_wrapper_reachable_release() {
    if !clang_available() {
        return;
    }

    let contracts = checked_contracts();

    // Backlog OB-6/OB-7/OB-10 shape (`sb_destroy_backlog` /
    // `sb_remove_chunk_from_segregated_backlogs`): the body unlinks and frees a
    // wrapper reached through `q->chunks`, so a checked plain v1 `Borrowed`
    // specification (`requires resource_body_checked; resource_borrowed(q)`) is
    // NOT established and must fail closed as Unknown (never Safe).
    let (status, diags) = analyze_entry(
        "void sb_drain_checked(struct backlog_queue *q) {
            struct backlog_wrapper *w = mk_list_entry_first(&q->chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w);
        }",
        "sb_drain_checked",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "checked plain v1 Borrowed spec on queue-wrapper drainer must fail closed, got {diags:?}"
    );
    assert!(
        has_not_established(&diags, "sb_drain_checked"),
        "withdrawn checked Borrowed spec must report not-established diagnostic: {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "withdrawn checked Borrowed spec must not fabricate a custody accusation: {diags:?}"
    );

    // Positive control: a read-only queue inspector that releases no reachable
    // wrappers establishes the checked plain v1 `Borrowed` specification.
    let (status, diags) = analyze_entry(
        "void sb_inspect_checked(struct backlog_queue *q) {
            q_use(q);
        }",
        "sb_inspect_checked",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "read-only queue inspector should establish checked Borrowed spec, got {diags:?}"
    );
}

#[test]
fn ob6_wrapper_use_and_release_after_reachable_drain_fails_closed() {
    if !clang_available() {
        return;
    }

    let contracts = base_contracts();

    // OB-6 (use after callee frees reachable wrapper): `sb_drain_one` is
    // undeclared, so W4 derives `ElementsReleased` on formal `q` (never plain
    // `Borrowed`). A caller that publishes `w` into `q->chunks`, calls
    // `sb_drain_one(q)`, and then uses `w` must fail closed as Unknown with
    // `forget-marked-use`.
    let (status, diags) = analyze_entry(
        "static void sb_drain_one(struct backlog_queue *q) {
            struct backlog_wrapper *w = mk_list_entry_first(&q->chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w);
        }
        void subject(struct backlog_queue *q) {
            struct backlog_wrapper *w = (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return;
            }
            mk_list_add(&w->_head, &q->chunks);
            sb_drain_one(q);
            q_use(w);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "OB-6: borrowed use of published wrapper after ElementsReleased drain must fail closed, got {diags:?}"
    );
    assert!(
        !has_uncontracted_call(&diags, "sb_drain_one"),
        "formal-rooted drainer should publish ElementsReleased rather than stay uncontracted: {diags:?}"
    );
    assert!(
        diags.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("forget-marked-use")
        )),
        "OB-6: expected forget-marked-use refusal after ElementsReleased drain, got {diags:?}"
    );

    // OB-6 (subsequent release after reachable drain): releasing `w` after
    // `sb_drain_one(q)` may have freed it must never certify Safe.
    let (status, diags) = analyze_entry(
        "static void sb_drain_one(struct backlog_queue *q) {
            struct backlog_wrapper *w = mk_list_entry_first(&q->chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w);
        }
        void subject(struct backlog_queue *q) {
            struct backlog_wrapper *w = (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return;
            }
            mk_list_add(&w->_head, &q->chunks);
            sb_drain_one(q);
            mk_list_del(&w->_head);
            q_free(w);
        }",
        "subject",
        &contracts,
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "OB-6: unlinking/freeing published wrapper after ElementsReleased drain must never certify Safe, got {diags:?}"
    );

    // OB-7 / OB-10 positive control: publishing `w` into `q->chunks`, draining
    // via the formal-rooted helper, and exiting cleanly without touching `w`
    // again certifies Safe.
    let (status, diags) = analyze_entry(
        "static void sb_drain_one(struct backlog_queue *q) {
            struct backlog_wrapper *w = mk_list_entry_first(&q->chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w);
        }
        void subject(struct backlog_queue *q) {
            struct backlog_wrapper *w = (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return;
            }
            mk_list_add(&w->_head, &q->chunks);
            sb_drain_one(q);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "OB-7/OB-10 positive control (publish + formal-rooted drain + clean exit) should certify Safe, got {diags:?}"
    );
}

#[test]
fn unnamed_static_queue_drain_withholds_summary_and_nested_member_release_fails_closed() {
    if !clang_available() {
        return;
    }

    let contracts = base_contracts();

    // Static / unnamed container root: draining wrappers from a file-scope
    // static queue cannot be named by any formal's `ElementsReleased` clause,
    // so the summary is withheld and callers observe an uncontracted call
    // (`Unknown`, never `Safe`).
    let (status, diags) = analyze_entry(
        "static struct backlog_queue g_backlog;
        static void sb_drain_static(void) {
            struct backlog_wrapper *w = mk_list_entry_first(&g_backlog.chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w);
        }
        void subject(void) {
            struct backlog_wrapper *w = (struct backlog_wrapper *)q_alloc(sizeof(struct backlog_wrapper));
            if (w == (void *)0) {
                return;
            }
            mk_list_add(&w->_head, &g_backlog.chunks);
            sb_drain_static();
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "caller of static-queue drainer with withheld summary must fail closed as Unknown, got {diags:?}"
    );
    assert!(
        has_uncontracted_call(&diags, "sb_drain_static"),
        "static-queue drainer must withhold its summary and appear uncontracted: {diags:?}"
    );

    // Nested member release (`sb_release_output_queue_space` / chunk release
    // shape): freeing an unlinked nested object `w->chunk` reached through a
    // borrowed queue formal fails closed as Unknown (never Safe) without
    // fabricating a custody accusation.
    let (status, diags) = analyze_entry(
        "void subject(struct backlog_queue *q) {
            struct backlog_wrapper *w = mk_list_entry_first(&q->chunks, struct backlog_wrapper, _head);
            mk_list_del(&w->_head);
            q_free(w->chunk);
            q_free(w);
        }",
        "subject",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "releasing nested member `w->chunk` through a borrowed queue formal must fail closed as Unknown, got {diags:?}"
    );
    assert!(
        !has_custody_accusation(&diags),
        "nested member release refusal must not fabricate a custody accusation: {diags:?}"
    );
}
