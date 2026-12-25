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

//! Card V1 (§C04.29): end-to-end integration tests for
//! `resource_event_registered(evl, owner)` and
//! `resource_event_unregistered(evl, owner)` mirroring
//! `QCore.EventLoopConcurrency`.
//!
//! Covers:
//! 1. `mk_event_add` then `mk_event_del` then `free(owner)` -> `Safe`;
//! 2. `mk_event_add` then `free(owner)` without `mk_event_del` -> `Unsafe`
//!    (`UseAfterRelease`);
//! 3. `mk_event_add` then `resource_released_if_heap` destructor without
//!    `mk_event_del` -> `Unsafe` (`UseAfterRelease`);
//! 4. Branching `if (cond) mk_event_add(...)` joined before `free(owner)` ->
//!    `Unknown` (fail-closed `event-loop-registration-unknown`);
//! 5. Wrong-loop `mk_event_del(evl2, owner)` -> `Unknown` (fail-closed
//!    `event-loop-registration-unknown`);
//! 6. Normal `free(owner)` without any event registration -> `Safe`;
//! 7. Heap-allocated event loop (`mk_event_loop_create` / `mk_event_loop_destroy`)
//!    with paired add/del/free -> `Safe`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn item_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn item_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn item_destroy_if_heap(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(p, nullable);
    ensures normal resource_return_none();
};

extern fn mk_event_loop_create(size: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn mk_event_loop_destroy(evl: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(evl, nonnull);
    ensures normal resource_return_none();
};

extern fn mk_event_add(evl: ptr<mut, u8>, fd: i32, type_id: i32, mask: u32, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(type_id);
    ensures normal resource_borrowed(mask);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};

extern fn mk_event_del(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_unregistered(evl, owner);
    ensures normal resource_return_none();
};
";

// Portable C declarations (LLP64/LP64 identical; no hosted headers).
const HEADER: &str = "\
#define NULL ((void *)0)
struct mk_event_loop { int size; };
struct item { int fd; };
struct item *item_create(void);
void item_destroy(struct item *p);
void item_destroy_if_heap(struct item *p);
struct mk_event_loop *mk_event_loop_create(int size);
void mk_event_loop_destroy(struct mk_event_loop *evl);
int mk_event_add(struct mk_event_loop *evl, int fd, int type_id, unsigned int mask, struct item *owner);
int mk_event_del(struct mk_event_loop *evl, struct item *owner);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "event_loop_registration.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("event_loop_registration fixture contracts load")
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    let source = format!("{HEADER}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .expect("fixture compiles");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for test fixture")
        }
    };
    let summary = program
        .functions
        .get("subject")
        .cloned()
        .expect("subject function present");
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    summary
}

#[test]
fn register_then_unregister_then_free_is_safe() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(struct mk_event_loop *evl, int fd) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    mk_event_add(evl, fd, 1, 1U, owner);
    mk_event_del(evl, owner);
    item_destroy(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.is_empty(),
        "expected no diagnostics, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn register_then_free_without_unregister_is_unsafe_uaf() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(struct mk_event_loop *evl, int fd) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    mk_event_add(evl, fd, 1, 1U, owner);
    item_destroy(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn register_then_released_if_heap_without_unregister_is_unsafe_uaf() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(struct mk_event_loop *evl, int fd) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    mk_event_add(evl, fd, 1, 1U, owner);
    item_destroy_if_heap(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn branch_register_joined_before_free_is_unknown() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(struct mk_event_loop *evl, int fd, int cond) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    if (cond) {
        mk_event_add(evl, fd, 1, 1U, owner);
    }
    item_destroy(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("event-loop-registration-unknown")
        )),
        "expected event-loop-registration-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn wrong_loop_unregister_before_free_is_unknown() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(struct mk_event_loop *evl1, struct mk_event_loop *evl2, int fd) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    mk_event_add(evl1, fd, 1, 1U, owner);
    mk_event_del(evl2, owner);
    item_destroy(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("event-loop-registration-unknown")
        )),
        "expected event-loop-registration-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn plain_free_without_registration_is_safe() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(void) {
    struct item *owner = item_create();
    if (!owner) {
        return;
    }
    item_destroy(owner);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.is_empty(),
        "expected no diagnostics, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn heap_loop_register_unregister_free_is_safe() {
    if !clang_gap::clang_available() {
        return;
    }
    let summary = analyze(
        "\
void subject(int fd) {
    struct mk_event_loop *evl = mk_event_loop_create(256);
    if (!evl) {
        return;
    }
    struct item *owner = item_create();
    if (!owner) {
        mk_event_loop_destroy(evl);
        return;
    }
    mk_event_add(evl, fd, 1, 1U, owner);
    mk_event_del(evl, owner);
    item_destroy(owner);
    mk_event_loop_destroy(evl);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.is_empty(),
        "expected no diagnostics, got: {:?}",
        summary.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/event_loop_registration.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("event_loop_registration.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "event_loop_registration",
        "subject",
        "event_loop_registration",
        &contracts_sha,
        &[
            (
                "register_then_unregister_then_free_is_safe",
                register_then_unregister_then_free_is_safe as fn(),
            ),
            (
                "register_then_free_without_unregister_is_unsafe_uaf",
                register_then_free_without_unregister_is_unsafe_uaf as fn(),
            ),
            (
                "register_then_released_if_heap_without_unregister_is_unsafe_uaf",
                register_then_released_if_heap_without_unregister_is_unsafe_uaf as fn(),
            ),
            (
                "branch_register_joined_before_free_is_unknown",
                branch_register_joined_before_free_is_unknown as fn(),
            ),
            (
                "wrong_loop_unregister_before_free_is_unknown",
                wrong_loop_unregister_before_free_is_unknown as fn(),
            ),
            (
                "plain_free_without_registration_is_safe",
                plain_free_without_registration_is_safe as fn(),
            ),
            (
                "heap_loop_register_unregister_free_is_safe",
                heap_loop_register_unregister_free_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/event_loop_registration.verdicts.lock"));
}
