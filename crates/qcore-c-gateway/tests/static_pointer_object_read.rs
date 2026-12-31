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

//! Card STATIC-POINTER-OBJECT-READ (gateway rule 54 extension): a whole read of
//! a static-duration pointer object (file-scope `static`, `extern`, or
//! tentative definition, and function-local `static`/`extern`, non-volatile,
//! non-atomic) copied into an automatic local is a custody-free value under the
//! same per-function conditions as thread-local objects. All fixtures use
//! LLP64-safe spellings (no plain `long`, no hosted headers).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

/// [`clang_gap::g`], its verdict recorded for the lock.
fn g(source: &str) -> G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        source,
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

/// Refused, never accused: `Unknown` with no leak, double release or
/// use-after-release candidate.
fn refused(run: &G) -> bool {
    run.unknown() && !run.has("Leak") && !run.has("DoubleRelease") && !run.has("UseAfterRelease")
}

#[test]
fn file_scope_static_pointer_object_copy_is_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Assignment into an automatic local.
        "struct s; static struct s *g_ctx; \
         struct s *subject(void) { struct s *c; c = g_ctx; return c; }",
        // Initializer form.
        "struct s; static struct s *g_ctx; \
         struct s *subject(void) { struct s *c = g_ctx; return c; }",
        // Typedef record pointer.
        "typedef struct s s_t; static s_t *g_ctx; \
         s_t *subject(void) { s_t *c; c = g_ctx; return c; }",
        // Null test and copy between automatic locals.
        "static void *g_ctx = 0; void *subject(void) { void *c; void *d; c = g_ctx; \
         if (c == 0) return 0; d = c; return d; }",
        // Unrelated static scalar in the same function does not withhold.
        "static int g_flag; static void *g_ctx; \
         void *subject(void) { if (!g_flag) return 0; void *c = g_ctx; return c; }",
    ] {
        let run = g(source);
        assert!(run.safe(), "{source}: {run:?}");
    }
}

#[test]
fn non_static_file_scope_and_extern_pointer_objects_are_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // File-scope tentative definition (external linkage, static duration).
        "struct s; struct s *g_ctx; \
         struct s *subject(void) { struct s *c; c = g_ctx; return c; }",
        // File-scope extern declaration.
        "struct s; extern struct s *g_ctx; \
         struct s *subject(void) { struct s *c = g_ctx; return c; }",
        // Extern declaration followed by definition.
        "extern void *g_ctx; void *g_ctx; \
         void *subject(void) { void *c; c = g_ctx; return c; }",
    ] {
        let run = g(source);
        assert!(run.safe(), "{source}: {run:?}");
    }
}

#[test]
fn function_local_static_pointer_object_copy_is_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void *subject(void) { static void *g_ctx; void *c; c = g_ctx; return c; }",
        "void *subject(void) { static void *g_ctx = 0; void *c = g_ctx; return c; }",
        "void *subject(void) { extern void *g_ctx; void *c = g_ctx; return c; }",
    ] {
        let run = g(source);
        assert!(run.safe(), "{source}: {run:?}");
    }
}

#[test]
fn write_to_static_object_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_ctx; void *subject(void) { void *c; c = g_ctx; g_ctx = 0; return c; }",
        "static void *g_ctx; void *subject(void *p) { void *c; c = g_ctx; g_ctx = p; return c; }",
        "static char *g_ctx; char *subject(void) { char *c; c = g_ctx; g_ctx++; return c; }",
        "void *subject(void) { static void *g_ctx; void *c; c = g_ctx; g_ctx = 0; return c; }",
        // Two static objects flowing into the same local where one is written.
        "static void *g_a; static void *g_b; \
         void *subject(int cond) { void *c; if (cond) c = g_a; else c = g_b; g_b = 0; return c; }",
    ] {
        let run = g(source);
        assert!(refused(&run), "{source}: {run:?}");
    }
}

#[test]
fn address_of_static_object_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_ctx; void *subject(void) { void **a = &g_ctx; void *c; \
         c = g_ctx; (void)a; return c; }",
        "void *subject(void) { static void *g_ctx; void **a = &g_ctx; void *c; \
         c = g_ctx; (void)a; return c; }",
    ] {
        let run = g(source);
        assert!(refused(&run), "{source}: {run:?}");
    }
}

#[test]
fn member_access_dereference_and_array_are_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "struct r { void *p; }; static struct r g_rec; \
         void *subject(void) { void *c; c = g_rec.p; return c; }",
        "struct r { void *p; }; static struct r *g_rec; \
         void *subject(void) { void *c; c = g_rec->p; return c; }",
        "static char g_buf[16]; char *subject(void) { char *c; c = g_buf; return c; }",
        "struct r { int x; }; static struct r *g_ctx; \
         struct r *subject(void) { struct r *c; c = g_ctx; c->x = 1; return c; }",
    ] {
        let run = g(source);
        assert!(!run.safe(), "{source}: {run:?}");
        assert!(!run.unsafe_(), "{source}: {run:?}");
    }
}

#[test]
fn formal_destination_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_ctx; void *subject(void *p) { p = g_ctx; return p; }",
        "void *g_ctx; void *subject(void *p) { p = g_ctx; return p; }",
        "void *subject(void *p) { static void *g_ctx; p = g_ctx; return p; }",
    ] {
        let run = g(source);
        assert!(refused(&run), "{source}: {run:?}");
        assert!(run.has("UnknownAlias"), "{source}: {run:?}");
    }
}

#[test]
fn volatile_and_atomic_static_pointer_objects_are_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *volatile g_v; void *subject(void) { void *c; c = g_v; return c; }",
        "static _Atomic(void *) g_a; void *subject(void) { void *c; c = g_a; return c; }",
    ] {
        let run = g(source);
        assert!(refused(&run), "{source}: {run:?}");
    }
}

#[test]
fn release_or_custody_use_of_copy_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void *g_ctx; void subject(void) { void *c; c = g_ctx; q_free(c); }",
        "static void *g_ctx; void *subject(void) { void *c; c = g_ctx; q_free(c); return c; }",
        "static void *g_ctx; void subject(void) { q_free(g_ctx); }",
        "static void *g_ctx; void subject(void) { void *c; c = g_ctx; q_transfer(c); }",
        "static void *g_ctx; void *subject(void) { void *c; c = g_ctx; q_observe(c); return c; }",
    ] {
        let run = g(source);
        assert!(refused(&run), "{source}: {run:?}");
    }
    // A caller that releases the getter's returned value still answers for it.
    let source = "static void *g_ctx; \
                  void *get(void) { void *c; c = g_ctx; return c; } \
                  void subject(void) { void *p = get(); q_free(p); }";
    let getter = g_function(source, "get");
    assert!(getter.safe(), "{getter:?}");
    let caller = g_function(source, "subject");
    assert!(refused(&caller), "{caller:?}");
}

#[test]
fn shadowed_static_name_is_refused() {
    if !clang_available() {
        return;
    }
    let source = "static void *g_ctx; void *subject(void) { void *c; \
                  { void *g_ctx = q_alloc(); q_free(g_ctx); } c = g_ctx; return c; }";
    let run = g(source);
    assert!(!run.safe(), "{run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/static_pointer_object_read.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "static_pointer_object_read",
        "subject",
        "static_pointer_object_read",
        &{
            let sources = contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "file_scope_static_pointer_object_copy_is_safe",
                file_scope_static_pointer_object_copy_is_safe as fn(),
            ),
            (
                "non_static_file_scope_and_extern_pointer_objects_are_safe",
                non_static_file_scope_and_extern_pointer_objects_are_safe as fn(),
            ),
            (
                "function_local_static_pointer_object_copy_is_safe",
                function_local_static_pointer_object_copy_is_safe as fn(),
            ),
            (
                "write_to_static_object_is_refused",
                write_to_static_object_is_refused as fn(),
            ),
            (
                "address_of_static_object_is_refused",
                address_of_static_object_is_refused as fn(),
            ),
            (
                "member_access_dereference_and_array_are_refused",
                member_access_dereference_and_array_are_refused as fn(),
            ),
            (
                "formal_destination_is_refused",
                formal_destination_is_refused as fn(),
            ),
            (
                "volatile_and_atomic_static_pointer_objects_are_refused",
                volatile_and_atomic_static_pointer_objects_are_refused as fn(),
            ),
            (
                "release_or_custody_use_of_copy_is_refused",
                release_or_custody_use_of_copy_is_refused as fn(),
            ),
            (
                "shadowed_static_name_is_refused",
                shadowed_static_name_is_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/static_pointer_object_read.verdicts.lock"
    ));
}
