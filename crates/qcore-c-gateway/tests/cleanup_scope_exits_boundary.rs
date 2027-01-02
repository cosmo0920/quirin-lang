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

//! Card **CG21-CLEANUP-SCOPE-EXITS** (gateway rule 11o): LLP64-safe conformance
//! suite for the `__attribute__((cleanup(f)))` scope-exit boundary.
//!
//! 1. **Negative fail-closed cases**: any local declaration carrying
//!    `__attribute__((cleanup(cleanup_ptr)))` (or `__cleanup__`) refuses
//!    fail-closed as `Unknown` with the exact named refusal
//!    (`a \`cleanup\` attribute's call at every exit of its scope is not modelled`),
//!    never `Safe`, across every scope-exit shape: normal fallthrough, early
//!    `return`, `break` out of a loop, `goto`, nested block exit, and
//!    `for`-loop init scope exit.
//! 2. **Positive controls**: equivalent functions without a `cleanup` attribute
//!    calling `q_free(p)` explicitly across the same control-flow shapes certify
//!    `Safe` with full certificate recheck (`clang_gap::g`).
//!
//! LLP64 hygiene: uses `__SIZE_TYPE__` (via `support/clang_gap.rs`), no plain
//! `long` / `unsigned long`, and no `typedef enum`. Every `source` string
//! defines exactly one function (`subject`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

const CLEANUP_REFUSAL: &str =
    "a `cleanup` attribute's call at every exit of its scope is not modelled";

// Forward-declared cleanup callbacks (no extra function definitions in fixtures).
const CLEANUP_DECLS: &str = "\
void cleanup_ptr(void **p);\n\
void cleanup_int(int *x);\n";

fn assert_cleanup_refused(source: &str) {
    let run = g(&format!("{CLEANUP_DECLS}{source}"));
    assert!(
        !run.safe(),
        "cleanup attribute must never certify Safe: {source}\n{run:?}"
    );
    assert!(
        run.unknown(),
        "cleanup attribute must refuse fail-closed as Unknown: {source}\n{run:?}"
    );
    assert!(
        run.refused(CLEANUP_REFUSAL),
        "cleanup attribute must emit named boundary refusal: {source}\n{run:?}"
    );
}

#[test]
fn cleanup_on_normal_fallthrough_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Prefix `__attribute__((cleanup(cleanup_ptr)))` with normal fallthrough.
        "void subject(void) { __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (!p) return; q_observe(p); }",
        // Suffix attribute placement on declarator.
        "void subject(void) { void *p __attribute__((cleanup(cleanup_ptr))) = q_alloc(); \
         if (!p) return; q_observe(p); }",
        // `__cleanup__` spelling with another attribute in the same list.
        "void subject(void) { __attribute__((unused, __cleanup__(cleanup_ptr))) void *p = q_alloc(); \
         if (!p) return; q_observe(p); }",
        // Even if `q_free(p)` is also called explicitly, cleanup would double-free: must refuse.
        "void subject(void) { __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (!p) return; q_free(p); }",
        // Scalar variable carrying `cleanup` must also refuse fail-closed.
        "void subject(void) { __attribute__((cleanup(cleanup_int))) int x = 0; cg_sink(x); }",
    ] {
        assert_cleanup_refused(source);
    }
}

#[test]
fn cleanup_on_early_return_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int flag) { __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (flag) return; q_observe(p); }",
        "int subject(int flag) { __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (!p) return -1; if (flag) return 1; q_observe(p); return 0; }",
    ] {
        assert_cleanup_refused(source);
    }
}

#[test]
fn cleanup_on_loop_break_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Cleanup variable declared inside loop body exited via `break`.
        "void subject(int n) { for (int i = 0; i < n; i++) { \
         __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (i == 0) break; q_observe(p); } }",
        // Cleanup variable declared in `for`-loop init exited via `break`.
        "void subject(int flag) { \
         for (__attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); p != 0; p = 0) { \
         if (flag) break; q_observe(p); } }",
    ] {
        assert_cleanup_refused(source);
    }
}

#[test]
fn cleanup_on_goto_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    {
        let source = "void subject(int flag) { { __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); \
         if (flag) goto done; q_observe(p); } done: cg_sink(flag); }";
        assert_cleanup_refused(source);
    }
}

#[test]
fn cleanup_in_nested_block_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int flag) { if (flag) { \
         __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); q_observe(p); } }",
        "void subject(void) { { { \
         __attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(); q_observe(p); } } }",
    ] {
        assert_cleanup_refused(source);
    }
}

#[test]
fn positive_controls_explicit_manual_release_without_cleanup_remain_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` rechecks the safety certificate on every `Safe` result.
    for source in [
        // Normal fallthrough with explicit `q_free(p)`.
        "void subject(void) { void *p = q_alloc(); if (!p) return; q_observe(p); q_free(p); }",
        // Early return with explicit `q_free(p)` on both arms.
        "int subject(int flag) { void *p = q_alloc(); if (!p) return -1; \
         if (flag) { q_free(p); return 1; } q_observe(p); q_free(p); return 0; }",
        // Loop with `break` and explicit `q_free(p)`.
        "void subject(int n) { for (int i = 0; i < n; i++) { void *p = q_alloc(); \
         if (!p) break; if (i == 0) { q_free(p); break; } q_observe(p); q_free(p); } }",
        // Forward `goto` to manual cleanup label with explicit `q_free(p)`.
        "void subject(int flag) { void *p = q_alloc(); if (!p) return; \
         if (flag) goto out; q_observe(p); out: q_free(p); }",
        // Nested block with explicit `q_free(p)`.
        "void subject(int flag) { if (flag) { void *p = q_alloc(); if (!p) return; \
         q_observe(p); q_free(p); } }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "positive control must certify Safe with rechecked certificate: {source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/cleanup_scope_exits_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "cleanup_scope_exits_boundary",
        "subject",
        "cleanup_scope_exits_boundary",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "cleanup_on_normal_fallthrough_refuses_fail_closed",
                cleanup_on_normal_fallthrough_refuses_fail_closed as fn(),
            ),
            (
                "cleanup_on_early_return_refuses_fail_closed",
                cleanup_on_early_return_refuses_fail_closed as fn(),
            ),
            (
                "cleanup_on_loop_break_refuses_fail_closed",
                cleanup_on_loop_break_refuses_fail_closed as fn(),
            ),
            (
                "cleanup_on_goto_refuses_fail_closed",
                cleanup_on_goto_refuses_fail_closed as fn(),
            ),
            (
                "cleanup_in_nested_block_refuses_fail_closed",
                cleanup_in_nested_block_refuses_fail_closed as fn(),
            ),
            (
                "positive_controls_explicit_manual_release_without_cleanup_remain_safe",
                positive_controls_explicit_manual_release_without_cleanup_remain_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/cleanup_scope_exits_boundary.verdicts.lock"
    ));
}
