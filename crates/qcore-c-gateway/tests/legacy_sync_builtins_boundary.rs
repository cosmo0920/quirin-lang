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

//! Card CG28-LEGACY-SYNC-BUILTINS (gateway rule 11t): GCC's legacy `__sync_*`
//! builtins carry full-barrier (or acquire-only for `__sync_lock_test_and_set`)
//! semantics rather than C11 memory orders. Both Route G and Route T refuse
//! them fail-closed — unsized `__sync_synchronize` by name (`LegacySync`) and
//! Clang's sized `__sync_*_{1,2,4,8}` spellings as unlisted (`Unlisted`) —
//! never certifying `Safe` or admitting them as ordinary calls. Standard C11
//! `__atomic_fetch_add` / `__atomic_load_n` with valid C11 memory orders remain
//! routed and custody-`Safe` in Route G with a rechecked certificate.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! fixed-width `int` / `long long` / `unsigned short` / `unsigned char` with
//! no plain `long`, no `typedef enum`, one `subject` function per source).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{clang_atomic_ast_available, t_refusal};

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
fn route_g_refuses_legacy_sync_builtins_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // `int` is 4 bytes on both LP64 Linux and LLP64 Windows, so Clang lowers
    // polymorphic `__sync_*` calls on `int *` to the `_4` sized spelling.
    let cases = [
        (
            "int subject(int *p) { return __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_add_and_fetch(p, 1); }",
            "unlisted atomic form `__sync_add_and_fetch_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_val_compare_and_swap(p, 0, 1); }",
            "unlisted atomic form `__sync_val_compare_and_swap_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_bool_compare_and_swap(p, 0, 1); }",
            "unlisted atomic form `__sync_bool_compare_and_swap_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_lock_test_and_set(p, 1); }",
            "unlisted atomic form `__sync_lock_test_and_set_4` (CG19)",
        ),
        (
            "void subject(void) { __sync_synchronize(); }",
            "legacy `__sync_synchronize` is a GCC full barrier with no C11 memory order and is not routed to the weak-memory model (CG28)",
        ),
    ];

    for (source, expected_refusal) in cases {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown(),
            "must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
        assert!(
            run.refused(expected_refusal),
            "expected refusal `{expected_refusal}` for `{source}`, got: {run:?}"
        );
    }
}

#[test]
fn route_g_refuses_sized_legacy_sync_width_variants_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // `unsigned char` (1), `unsigned short` (2), `int` (4), and `long long` (8)
    // have identical byte widths on LP64 and LLP64 alike.
    let cases = [
        (
            "unsigned char subject(unsigned char *p) { return __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_1` (CG19)",
        ),
        (
            "unsigned short subject(unsigned short *p) { return __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_2` (CG19)",
        ),
        (
            "long long subject(long long *p) { return __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_8` (CG19)",
        ),
        (
            "void subject(int *p) { __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_4` (CG19)",
        ),
    ];

    for (source, expected_refusal) in cases {
        let run = g(source);
        assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
        assert!(
            run.unknown() && run.refused(expected_refusal),
            "expected refusal `{expected_refusal}` for `{source}`, got: {run:?}"
        );
    }
}

#[test]
fn route_t_refuses_legacy_sync_builtins_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let cases = [
        (
            "int subject(int *p) { return __sync_fetch_and_add(p, 1); }",
            "unlisted atomic form `__sync_fetch_and_add_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_add_and_fetch(p, 1); }",
            "unlisted atomic form `__sync_add_and_fetch_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_val_compare_and_swap(p, 0, 1); }",
            "unlisted atomic form `__sync_val_compare_and_swap_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_bool_compare_and_swap(p, 0, 1); }",
            "unlisted atomic form `__sync_bool_compare_and_swap_4` (CG19)",
        ),
        (
            "int subject(int *p) { return __sync_lock_test_and_set(p, 1); }",
            "unlisted atomic form `__sync_lock_test_and_set_4` (CG19)",
        ),
        (
            "void subject(void) { __sync_synchronize(); }",
            "legacy `__sync_synchronize` is a GCC full barrier with no C11 memory order and is not routed to the weak-memory model (CG28)",
        ),
    ];

    for (source, expected_refusal) in cases {
        assert_eq!(t_refusal(source), expected_refusal, "source: {source}");
    }
}

#[test]
fn positive_control_c11_atomic_fetch_add_relaxed_certifies_safe() {
    if !clang_atomic_ast_available() {
        return;
    }
    // `clang_gap::g` rechecks the safety certificate on every `Safe` result.
    let run = g("int subject(int *p) { return __atomic_fetch_add(p, 1, __ATOMIC_RELAXED); }");
    assert!(
        run.safe(),
        "positive control `__atomic_fetch_add` must certify Safe with rechecked certificate: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/legacy_sync_builtins_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "legacy_sync_builtins_boundary",
        "subject",
        "legacy_sync_builtins_boundary",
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
                "route_g_refuses_legacy_sync_builtins_fail_closed",
                route_g_refuses_legacy_sync_builtins_fail_closed as fn(),
            ),
            (
                "route_g_refuses_sized_legacy_sync_width_variants_fail_closed",
                route_g_refuses_sized_legacy_sync_width_variants_fail_closed as fn(),
            ),
            (
                "route_t_refuses_legacy_sync_builtins_fail_closed",
                route_t_refuses_legacy_sync_builtins_fail_closed as fn(),
            ),
            (
                "positive_control_c11_atomic_fetch_add_relaxed_certifies_safe",
                positive_control_c11_atomic_fetch_add_relaxed_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/legacy_sync_builtins_boundary.verdicts.lock"
    ));
}
