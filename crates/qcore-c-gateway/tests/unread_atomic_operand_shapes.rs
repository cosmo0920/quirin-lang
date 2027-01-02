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

//! Card CG28-UNREAD-ATOMIC-OPERAND-SHAPES (gateway rule 11t): routed atomics
//! whose operand shape Route G does not read stay refused fail-closed
//! (`Unknown`, never `Safe`):
//!
//! 1. Compound assignment or increment on a named `_Atomic` object
//!    (`_Atomic int counter = 0; counter++;`, `counter += 1;`);
//! 2. `__atomic_test_and_set` (with `unsigned char` flag, `char` flag, or
//!    `char *` pointer);
//! 3. Operand values with side effects
//!    (`__atomic_fetch_add(p, ext_val(), __ATOMIC_RELAXED)`);
//! 4. Generic `ByPointer` `__atomic_load` / `__atomic_store` /
//!    `__atomic_exchange`;
//! 5. Pointer-valued atomics (`__atomic_exchange_n(pp, q, __ATOMIC_ACQ_REL)`).
//!
//! Positive control: `__atomic_fetch_add(p, 1, __ATOMIC_RELAXED)` routes and
//! certifies `Safe` with a rechecked certificate.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! fixed `int` / `char` / `unsigned char` / `void *`, no plain 64-bit `long`,
//! no `typedef enum`, one `subject` function per source).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_atomic_ast_available;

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

fn assert_fail_closed_unknown(source: &str) {
    let run = g(source);
    assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
    assert!(
        run.unknown(),
        "must refuse fail-closed as Unknown: {source}\n{run:?}"
    );
}

#[test]
fn route_g_refuses_named_atomic_rmw_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    for source in [
        "void subject(void) { _Atomic int counter = 0; counter++; }",
        "void subject(void) { _Atomic int counter = 0; counter += 1; }",
        "_Atomic int counter; void subject(void) { counter++; }",
    ] {
        assert_fail_closed_unknown(source);
    }
}

#[test]
fn route_g_refuses_atomic_test_and_set_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Cover `unsigned char` (Clang emits a `BitCast` to `char *`), `char`
    // (no `BitCast`, closed explicitly in `legacy_atomic_route.rs`), and a
    // direct `char *` formal.
    for source in [
        "int subject(void) { unsigned char flag = 0; return __atomic_test_and_set(&flag, __ATOMIC_ACQ_REL); }",
        "int subject(void) { char flag = 0; return __atomic_test_and_set(&flag, __ATOMIC_ACQ_REL); }",
        "void subject(char *p) { __atomic_test_and_set(p, __ATOMIC_ACQ_REL); }",
    ] {
        assert_fail_closed_unknown(source);
    }
}

#[test]
fn route_g_refuses_effectful_atomic_operand_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = "int ext_val(void); int subject(int *p) { return __atomic_fetch_add(p, ext_val(), __ATOMIC_RELAXED); }";
    let run = g(source);
    assert!(!run.safe(), "must never certify Safe: {source}\n{run:?}");
    assert!(
        run.unknown(),
        "must refuse fail-closed as Unknown: {source}\n{run:?}"
    );
    assert!(
        run.refused(
            "atomic `__atomic_fetch_add` has an operand shape the atomic route does not read (CG19)"
        ),
        "expected UnsupportedShape refusal for `{source}`, got: {run:?}"
    );
}

#[test]
fn route_g_refuses_by_pointer_generic_atomics_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let cases = [
        (
            "void subject(int *p) { int out = 0; __atomic_load(p, &out, __ATOMIC_ACQUIRE); }",
            "generic by-pointer atomic `__atomic_load` is not routed to the weak-memory model (CG19)",
        ),
        (
            "void subject(int *p) { int val = 1; __atomic_store(p, &val, __ATOMIC_RELEASE); }",
            "generic by-pointer atomic `__atomic_store` is not routed to the weak-memory model (CG19)",
        ),
        (
            "void subject(int *p) { int val = 1; int old = 0; __atomic_exchange(p, &val, &old, __ATOMIC_ACQ_REL); }",
            "generic by-pointer atomic `__atomic_exchange` is not routed to the weak-memory model (CG19)",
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
fn route_g_refuses_pointer_valued_atomics_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    for source in [
        "void *subject(void **pp, void *q) { return __atomic_exchange_n(pp, q, __ATOMIC_ACQ_REL); }",
        "void subject(void **pp, void *q) { __atomic_exchange_n(pp, q, __ATOMIC_ACQ_REL); }",
    ] {
        assert_fail_closed_unknown(source);
    }
}

#[test]
fn route_g_admits_direct_scalar_fetch_add_positive_control() {
    if !clang_atomic_ast_available() {
        return;
    }
    // `clang_gap::g` rechecks the safety certificate on every `Safe` result.
    let source = "int subject(int *p) { return __atomic_fetch_add(p, 1, __ATOMIC_RELAXED); }";
    let run = g(source);
    assert!(
        run.safe(),
        "direct scalar `__atomic_fetch_add` must certify Safe with certificate recheck: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/unread_atomic_operand_shapes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "unread_atomic_operand_shapes",
        "subject",
        "unread_atomic_operand_shapes",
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
                "route_g_refuses_named_atomic_rmw_fail_closed",
                route_g_refuses_named_atomic_rmw_fail_closed as fn(),
            ),
            (
                "route_g_refuses_atomic_test_and_set_fail_closed",
                route_g_refuses_atomic_test_and_set_fail_closed as fn(),
            ),
            (
                "route_g_refuses_effectful_atomic_operand_fail_closed",
                route_g_refuses_effectful_atomic_operand_fail_closed as fn(),
            ),
            (
                "route_g_refuses_by_pointer_generic_atomics_fail_closed",
                route_g_refuses_by_pointer_generic_atomics_fail_closed as fn(),
            ),
            (
                "route_g_refuses_pointer_valued_atomics_fail_closed",
                route_g_refuses_pointer_valued_atomics_fail_closed as fn(),
            ),
            (
                "route_g_admits_direct_scalar_fetch_add_positive_control",
                route_g_admits_direct_scalar_fetch_add_positive_control as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/unread_atomic_operand_shapes.verdicts.lock"
    ));
}
