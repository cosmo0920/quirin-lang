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

//! Card CG15-STATIC-TABLE-RESIDUALS (gateway rule 11h): conformance boundary
//! between admitted static-duration reads (tagged static scalar tables,
//! `static const int` lookup tables, static const string arrays, and static
//! object addresses passed to borrowed observers without tracked stores) and
//! refused fail-closed static residuals (tracked stores into static pointer
//! arrays, mutating or stepping static pointer buffers, pointer-field reads of
//! untagged anonymous static tables, and volatile static flags deciding
//! resource custody).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! no plain `long`, no `typedef enum`, one `subject` function per source).
//! Contracts are the CG00 fixture assumptions (`support/clang_gap.rs`).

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

#[test]
fn positive_controls_tagged_static_scalar_tables_and_borrowed_addresses_are_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` rechecks the safety certificate on every `Safe` result.
    for source in [
        // Reading a scalar field of a tagged `static const struct entry tbl[]`.
        "struct entry { int key; int val; }; \
         int subject(int i) { \
             static const struct entry tbl[] = { {1, 10}, {2, 20} }; \
             if (tbl[i & 1].key == 1) return tbl[i & 1].val; \
             return 0; \
         }",
        // Reading a `static const int lut[]` lookup table.
        "int subject(int i) { \
             static const int lut[] = { 10, 20, 30, 40 }; \
             return lut[i & 3]; \
         }",
        // Passing `&tbl[i]` to a borrowed/data-tail observer carries no identity.
        "struct entry { int key; int val; }; \
         void subject(int i) { \
             static const struct entry tbl[] = { {1, 10}, {2, 20} }; \
             cg_log(\"%p\", &tbl[i & 1]); \
         }",
        // Passing `&buf[i]` of a static buffer to a borrowed observer carries no identity.
        "void subject(int i) { \
             static const char buf[16] = \"table\"; \
             cg_log(&buf[i & 7]); \
         }",
        // Returning `&tbl[i]` of a tagged static table carries no identity.
        "struct entry { int key; int val; }; \
         const struct entry *subject(int i) { \
             static const struct entry tbl[] = { {1, 10}, {2, 20} }; \
             return &tbl[i & 1]; \
         }",
        // Reading a `static const char *names[]` string array alongside local alloc/free.
        "const char *subject(int op) { \
             static const char *names[] = { \"a\", \"b\" }; \
             void *p = q_alloc(); \
             if (!p) return \"x\"; \
             q_free(p); \
             return names[op & 1]; \
         }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "positive control must certify Safe with rechecked certificate: {source}\n{run:?}"
        );
    }
}

#[test]
fn storing_owned_allocation_into_static_pointer_array_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_ptrs[4]; \
         void subject(void) { void *p = q_alloc(); g_ptrs[0] = p; }",
        "static void *g_ptrs[4]; \
         void subject(void) { void *p = q_alloc(); g_ptrs[0] = p; q_free(p); }",
        "void subject(void) { \
             static void *g_ptrs[4]; \
             void *p = q_alloc(); \
             g_ptrs[0] = p; \
         }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "tracked store into static pointer array must never certify Safe: {source}\n{run:?}"
        );
    }
}

#[test]
fn mutating_or_stepping_static_pointer_buffer_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Mutating a static pointer buffer with a formal pointer.
        "static void *g_buf[4]; \
         void subject(void *p) { g_buf[0] = p; }",
        // Mutating a static struct table pointer field with a formal pointer.
        "struct entry { int key; void *ptr; }; \
         void subject(int i, void *p) { \
             static struct entry tbl[] = { {1, 0}, {2, 0} }; \
             tbl[i & 1].ptr = p; \
         }",
        // Stepping a static pointer buffer and storing through it.
        "static void *g_buf[4]; \
         void subject(void *p) { void **cursor = g_buf; cursor++; *cursor = p; }",
        // Reading a pointer field from an untagged anonymous static table.
        "int subject(int i) { \
             static const struct { const char *name; int val; } map[] = { {\"a\", 1}, {\"b\", 2} }; \
             const char *s = map[i & 1].name; \
             return s != 0; \
         }",
        // Releasing a static buffer address is a custody violation / refusal.
        "void subject(void) { static char buf[16]; q_free(buf); }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "mutating/stepping static buffer or untagged pointer-field read must stay non-Safe: {source}\n{run:?}"
        );
    }
}

#[test]
fn volatile_static_flag_deciding_release_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "static volatile int g_flag; \
         void subject(void) { \
             void *p = q_alloc(); \
             if (g_flag) { q_free(p); return; } \
             q_free(p); \
         }",
        "void subject(void) { \
             static volatile int flag = 0; \
             void *p = q_alloc(); \
             if (flag) { q_free(p); return; } \
             q_free(p); \
         }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "volatile static flag deciding release must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.refused_prefix("custody decision on a volatile read"),
            "volatile static custody decision must report rule 11h refusal: {source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/static_table_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "static_table_residuals",
        "subject",
        "static_table_residuals",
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
                "positive_controls_tagged_static_scalar_tables_and_borrowed_addresses_are_safe",
                positive_controls_tagged_static_scalar_tables_and_borrowed_addresses_are_safe
                    as fn(),
            ),
            (
                "storing_owned_allocation_into_static_pointer_array_is_refused_fail_closed",
                storing_owned_allocation_into_static_pointer_array_is_refused_fail_closed as fn(),
            ),
            (
                "mutating_or_stepping_static_pointer_buffer_is_refused_fail_closed",
                mutating_or_stepping_static_pointer_buffer_is_refused_fail_closed as fn(),
            ),
            (
                "volatile_static_flag_deciding_release_is_refused_fail_closed",
                volatile_static_flag_deciding_release_is_refused_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/static_table_residuals.verdicts.lock"));
}
