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

//! Card **RETAINING-CALL-DESCRIPTOR-BORROW**: the W43 descriptor guard
//! (`classify_simple_descriptors`) resolves a retaining call's minted name
//! (`qcore_retained__<declared>`) to `<declared>` when `<declared>` is
//! declared, has a retaining contract in force, and every tracked descriptor
//! argument sits at a declared `Borrowed` parameter position.
//!
//! Positive cases: a tracked descriptor passed to a borrowed `i32` position of
//! a retaining declaration (both synthetic and Monkey's `mk_event_add`) is
//! admitted by the guard; closing after reset is `Safe` (rechecked certificate),
//! while use-after-close and leak are caught as `Unsafe`.
//!
//! Negative cases (fail-closed): a tracked descriptor passed to a `Consumed` or
//! `Released` descriptor position of a retaining declaration, or to an
//! undeclared helper, keeps the refusal (`Unknown`, never `Safe`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn rc_open(path: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(path);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn rc_close(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor);\n\
           ensures normal resource_return_none(); };\n\
extern fn rc_reset(state: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(state);\n\
           ensures normal resource_holder_reset(state);\n\
           ensures normal resource_return_none(); };\n\
extern fn rc_ret_borrow_fd(state: ptr<mut, u8>, fd: i32, data: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(state);\n\
           ensures normal resource_borrowed(fd);\n\
           ensures normal resource_borrowed(data);\n\
           ensures normal resource_retained_by(data, state);\n\
           ensures normal resource_return_none(); };\n\
extern fn rc_ret_consume_fd(state: ptr<mut, u8>, fd: i32, data: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(state);\n\
           ensures normal resource_consumed(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor);\n\
           ensures normal resource_borrowed(data);\n\
           ensures normal resource_retained_by(data, state);\n\
           ensures normal resource_return_none(); };\n\
extern fn rc_ret_release_fd(state: ptr<mut, u8>, fd: i32, data: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(state);\n\
           ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor);\n\
           ensures normal resource_borrowed(data);\n\
           ensures normal resource_retained_by(data, state);\n\
           ensures normal resource_return_none(); };\n\
";

// LLP64-safe prelude: no plain `long`, no hosted headers.
const PRELUDE: &str = "\
struct rc_state { const char *p; };
int rc_open(const char *path);
int rc_close(int fd);
void rc_reset(struct rc_state *state);
int rc_ret_borrow_fd(struct rc_state *state, int fd, const char *data);
int rc_ret_consume_fd(struct rc_state *state, int fd, const char *data);
int rc_ret_release_fd(struct rc_state *state, int fd, const char *data);
struct mk_event_loop;
struct mk_event { int fd; int type; unsigned int mask; unsigned char status; void *data; int priority; };
struct mk_event_loop *mk_event_loop_create(int size);
void mk_event_loop_destroy(struct mk_event_loop *loop);
int mk_event_add(struct mk_event_loop *loop, int fd, int type, unsigned int mask, void *data);
int mk_event_del(struct mk_event_loop *loop, void *event);
struct holder { struct mk_event_loop *evl; struct mk_event event; };
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "retaining_call_descriptor_borrow.qv".to_owned(),
            CONTRACTS.to_owned(),
        ),
        (
            "monkey/event_loop.qv".to_owned(),
            include_str!(
                "../../../providers/qcore-provider-libevent/contracts/monkey/event_loop.qv"
            )
            .to_owned(),
        ),
    ]))
    .expect("the contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent RETAINING-CALL-DESCRIPTOR-BORROW test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn analyze(body: &str) -> (&'static str, Vec<LegacyDiagnosticKind>) {
    let source = format!("{PRELUDE}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let diagnostics = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(
        &source,
        status,
        diagnostics.iter().map(|kind| format!("{kind:?}")).collect(),
    );
    (status, diagnostics)
}

#[test]
fn tracked_descriptor_borrowed_by_retaining_declaration_is_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "int w(void) { struct rc_state s; int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         rc_ret_borrow_fd(&s, fd, \"tag\"); rc_reset(&s); rc_close(fd); return 0; }",
    );
    assert_eq!(status, "Safe", "unexpected diagnostics: {diagnostics:?}");
    assert!(diagnostics.is_empty());
}

#[test]
fn tracked_descriptor_borrowed_by_mk_event_add_passes_descriptor_guard() {
    if !clang_available() {
        return;
    }
    let (_status, diagnostics) = analyze(
        "int w(struct mk_event_loop *evl, struct mk_event *ev) { int fd = rc_open(\"x\"); \
         if (fd < 0) return -1; mk_event_add(evl, fd, 0, 1, ev); mk_event_del(evl, ev); \
         rc_close(fd); return 0; }",
    );
    // Before RETAINING-CALL-DESCRIPTOR-BORROW, `mk_event_add` was refused by
    // the W43 descriptor guard under its minted name `qcore_retained__mk_event_add`.
    // Now it passes the descriptor guard cleanly (no undeclared/descriptor refusal).
    assert!(
        !diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("undeclared")
                    || description.contains("qcore_retained__")
                    || description.contains("descriptor")
        )),
        "mk_event_add must not be refused by the W43 descriptor guard: {diagnostics:?}"
    );
}

#[test]
fn tracked_descriptor_use_after_close_at_retaining_borrow_is_unsafe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "int w(void) { struct rc_state s; int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         rc_close(fd); rc_ret_borrow_fd(&s, fd, \"tag\"); rc_reset(&s); return 0; }",
    );
    assert_eq!(status, "Unsafe", "unexpected diagnostics: {diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::UseAfterClose { .. }
                | LegacyDiagnosticKind::UseAfterRelease { .. }
        )),
        "expected UseAfterClose/UseAfterRelease, got {diagnostics:?}"
    );
}

#[test]
fn tracked_descriptor_leaked_after_retaining_borrow_is_unsafe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "int w(void) { struct rc_state s; int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         rc_ret_borrow_fd(&s, fd, \"tag\"); rc_reset(&s); return 0; }",
    );
    assert_eq!(status, "Unsafe", "unexpected diagnostics: {diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak, got {diagnostics:?}"
    );
}

#[test]
fn tracked_descriptor_at_consuming_position_of_retaining_call_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "int w(void) { struct rc_state s; int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         rc_ret_consume_fd(&s, fd, \"tag\"); rc_reset(&s); return 0; }",
    );
    assert_eq!(status, "Unknown", "unexpected diagnostics: {diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("tracked descriptor `fd` passed to `rc_ret_consume_fd`")
        )),
        "expected W43 descriptor guard refusal, got {diagnostics:?}"
    );
}

#[test]
fn tracked_descriptor_at_released_position_of_retaining_call_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "int w(void) { struct rc_state s; int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         rc_ret_release_fd(&s, fd, \"tag\"); rc_reset(&s); return 0; }",
    );
    assert_eq!(status, "Unknown", "unexpected diagnostics: {diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("tracked descriptor `fd` passed to `rc_ret_release_fd`")
        )),
        "expected W43 descriptor guard refusal, got {diagnostics:?}"
    );
}

#[test]
fn tracked_descriptor_passed_to_undeclared_callee_still_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(
        "static int local_helper(int fd) { return fd; }\n\
         int w(void) { int fd = rc_open(\"x\"); if (fd < 0) return -1; \
         local_helper(fd); rc_close(fd); return 0; }",
    );
    assert_eq!(status, "Unknown", "unexpected diagnostics: {diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("tracked descriptor `fd` passed to `local_helper`")
        )),
        "expected W43 descriptor guard refusal, got {diagnostics:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/retaining_call_descriptor_borrow.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "retaining_call_descriptor_borrow",
        "w",
        "retaining_call_descriptor_borrow+event_loop",
        &verdict_lock::canonical_contracts_sha256(&[
            ("retaining_call_descriptor_borrow.qv", CONTRACTS),
            (
                "monkey/event_loop.qv",
                include_str!(
                    "../../../providers/qcore-provider-libevent/contracts/monkey/event_loop.qv"
                ),
            ),
        ]),
        &[
            (
                "tracked_descriptor_borrowed_by_retaining_declaration_is_safe",
                tracked_descriptor_borrowed_by_retaining_declaration_is_safe as fn(),
            ),
            (
                "tracked_descriptor_borrowed_by_mk_event_add_passes_descriptor_guard",
                tracked_descriptor_borrowed_by_mk_event_add_passes_descriptor_guard as fn(),
            ),
            (
                "tracked_descriptor_use_after_close_at_retaining_borrow_is_unsafe",
                tracked_descriptor_use_after_close_at_retaining_borrow_is_unsafe as fn(),
            ),
            (
                "tracked_descriptor_leaked_after_retaining_borrow_is_unsafe",
                tracked_descriptor_leaked_after_retaining_borrow_is_unsafe as fn(),
            ),
            (
                "tracked_descriptor_at_consuming_position_of_retaining_call_refuses_fail_closed",
                tracked_descriptor_at_consuming_position_of_retaining_call_refuses_fail_closed
                    as fn(),
            ),
            (
                "tracked_descriptor_at_released_position_of_retaining_call_refuses_fail_closed",
                tracked_descriptor_at_released_position_of_retaining_call_refuses_fail_closed
                    as fn(),
            ),
            (
                "tracked_descriptor_passed_to_undeclared_callee_still_refuses_fail_closed",
                tracked_descriptor_passed_to_undeclared_callee_still_refuses_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/retaining_call_descriptor_borrow.verdicts.lock"
    ));
}
