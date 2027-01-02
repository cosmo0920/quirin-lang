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

//! Card CG15-STATIC-REGISTRY-CONTRACT (gateway rule 11h): a tracked identity
//! stored into static storage is refused fail-closed (`Unknown`), never `Safe`
//! and never discharged, because no contract vocabulary states a static
//! registry with a release protocol.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! no plain `long`, no `typedef enum`, one `subject` function per source).
//! Contracts are the CG00 fixture assumptions (`support/clang_gap.rs`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{G, clang_available};

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

#[test]
fn file_scope_static_store_of_tracked_allocation_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_slot; void subject(void) { void *p = q_alloc(); g_slot = p; }",
        "static void *g_slot; void subject(void) { g_slot = q_alloc(); }",
        "static void *g_slot; void subject(void) { void *p = q_alloc(); g_slot = p; q_free(p); }",
    ] {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown(),
            "must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
        assert!(
            !run.has("Leak"),
            "must not report a false per-call leak: {source}\n{run:?}"
        );
        assert!(
            run.refused_prefix("publication of a tracked resource into the static-storage object"),
            "must name static-storage publication refusal: {source}\n{run:?}"
        );
    }
}

#[test]
fn extern_global_store_of_tracked_allocation_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "extern void *g_pub; void subject(void) { void *p = q_alloc(); g_pub = p; }",
        "void *g_pub; void subject(void) { void *p = q_alloc(); g_pub = p; }",
        "void subject(void) { extern void *g_pub; void *p = q_alloc(); g_pub = p; }",
    ] {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown(),
            "must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
        assert!(
            !run.has("Leak"),
            "must not report a false per-call leak: {source}\n{run:?}"
        );
        assert!(
            run.refused_prefix("publication of a tracked resource into the static-storage object"),
            "must name static-storage publication refusal: {source}\n{run:?}"
        );
    }
}

#[test]
fn function_local_static_store_of_tracked_allocation_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { static void *cached; void *p = q_alloc(); cached = p; }",
        "void subject(void) { static void *cached; cached = q_alloc(); }",
        "void subject(void) { static void *cached; if (!cached) cached = q_alloc(); }",
    ] {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown(),
            "must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
        assert!(
            !run.has("Leak"),
            "must not report a false per-call leak: {source}\n{run:?}"
        );
        assert!(
            run.refused_prefix("publication of a tracked resource into the static-storage object"),
            "must name static-storage publication refusal: {source}\n{run:?}"
        );
    }
}

#[test]
fn static_struct_member_store_of_tracked_allocation_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "struct reg { void *slot; }; static struct reg g_reg; \
         void subject(void) { void *p = q_alloc(); g_reg.slot = p; }",
        "struct reg { void *slot; }; static struct reg g_reg; \
         void subject(void) { void *p = q_alloc(); g_reg.slot = p; q_free(p); }",
    ] {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown(),
            "must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
        assert!(
            !run.has("Leak"),
            "must not report a false per-call leak: {source}\n{run:?}"
        );
        assert!(
            run.refused_prefix("publication of a tracked resource into the static-storage object"),
            "must name static-storage publication refusal: {source}\n{run:?}"
        );
    }
}

#[test]
fn positive_controls_without_static_tracked_publication_remain_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` rechecks the safety certificate on every `Safe` result.
    for source in [
        // Local alloc + free without any static store.
        "void subject(void) { void *p = q_alloc(); if (!p) return; q_free(p); }",
        // Clearing a static slot to NULL while freeing the local allocation.
        "static void *g_slot; void subject(void) { void *p = q_alloc(); if (!p) return; \
         g_slot = 0; q_free(p); }",
        // Reading a static string/scalar table (no tracked identity stored).
        "const char *subject(int op) { static const char *names[] = {\"a\", \"b\"}; \
         if (op < 0 || op >= 2) return \"x\"; return names[op]; }",
        // Updating and reading a function-local static scalar.
        "int subject(void) { static int count; count++; return count; }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "positive control must certify Safe with rechecked certificate: {source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/static_registry_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "static_registry_boundary",
        "subject",
        "static_registry_boundary",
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
                "file_scope_static_store_of_tracked_allocation_is_refused",
                file_scope_static_store_of_tracked_allocation_is_refused as fn(),
            ),
            (
                "extern_global_store_of_tracked_allocation_is_refused",
                extern_global_store_of_tracked_allocation_is_refused as fn(),
            ),
            (
                "function_local_static_store_of_tracked_allocation_is_refused",
                function_local_static_store_of_tracked_allocation_is_refused as fn(),
            ),
            (
                "static_struct_member_store_of_tracked_allocation_is_refused",
                static_struct_member_store_of_tracked_allocation_is_refused as fn(),
            ),
            (
                "positive_controls_without_static_tracked_publication_remain_safe",
                positive_controls_without_static_tracked_publication_remain_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/static_registry_boundary.verdicts.lock"));
}
