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

//! Card **CG05-UNCONTRACTED-INNER-CALLEES** (gateway rule 10y):
//! conformance suite for the uncontracted-inner-callee fail-closed boundary
//! in nested calls (`outer(inner(x))`) across statement and `return`
//! positions, deep nesting, and tracked-pointer arguments.
//!
//! Every fixture uses only LLP64-safe types (`__SIZE_TYPE__` via
//! `clang_gap::DECLARATIONS`, no plain `long` at contract positions, no
//! `typedef enum`) and one isolated translation unit per test case.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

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

/// Negative fail-closed: nested call with an uncontracted inner callee in
/// statement position — both pointer-valued (`q_free(uncontracted_get(p))`)
/// and scalar-valued (`cg_sink(uncontracted_i(x))`) — must refuse as
/// `Unknown`, never `Safe`.
#[test]
fn uncontracted_inner_callee_in_statement_position_is_unknown() {
    if !clang_available() {
        return;
    }
    let ptr_stmt = "\
void *uncontracted_get(void *p);
void subject(void) {
    void *p = q_alloc();
    q_free(uncontracted_get(p));
    q_free(p);
}
";
    let run = g(ptr_stmt);
    assert!(
        run.unknown(),
        "q_free(uncontracted_get(p)) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");

    let scalar_stmt = "\
int uncontracted_i(int x);
void subject(int x) {
    cg_sink(uncontracted_i(x));
}
";
    let run = g(scalar_stmt);
    assert!(
        run.unknown(),
        "cg_sink(uncontracted_i(x)) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");
}

/// Negative fail-closed: nested call with an uncontracted inner callee in
/// `return` position (`return cg_id(uncontracted_i(x));` with a validated
/// local outer `cg_id`, and `return r_borrow_code(uncontracted_get(p));` with
/// a contracted external outer) must refuse as `Unknown`, never `Safe`.
#[test]
fn uncontracted_inner_callee_in_return_position_is_unknown() {
    if !clang_available() {
        return;
    }
    let scalar_ret = "\
int uncontracted_i(int x);
static int cg_id(int v) {
    return v;
}
int subject(int x) {
    return cg_id(uncontracted_i(x));
}
";
    let run = g(scalar_ret);
    assert!(
        run.unknown(),
        "return cg_id(uncontracted_i(x)) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");

    let ptr_ret = "\
void *uncontracted_get(void *p);
int subject(void *p) {
    return r_borrow_code(uncontracted_get(p));
}
";
    let run = g(ptr_ret);
    assert!(
        run.unknown(),
        "return r_borrow_code(uncontracted_get(p)) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");
}

/// Negative fail-closed: deeply nested call (`outer(mid(uncontracted_i(x)))`)
/// where both outer and middle callees have contracts in force and only the
/// innermost callee is uncontracted must refuse as `Unknown`, never `Safe`.
#[test]
fn deeply_nested_innermost_uncontracted_callee_is_unknown() {
    if !clang_available() {
        return;
    }
    let deep_scalar = "\
int uncontracted_i(int x);
static int mid(int v) {
    return v + 1;
}
void subject(int x) {
    cg_sink(mid(uncontracted_i(x)));
}
";
    let run = g(deep_scalar);
    assert!(
        run.unknown(),
        "cg_sink(mid(uncontracted_i(x))) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");

    let deep_ptr = "\
void *uncontracted_get(void *p);
void subject(void) {
    void *p = q_alloc();
    q_free(r_wrap(uncontracted_get(p)));
    q_free(p);
}
";
    let run = g(deep_ptr);
    assert!(
        run.unknown(),
        "q_free(r_wrap(uncontracted_get(p))) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");

    let deep_return = "\
void *uncontracted_get(void *p);
int subject(void *p) {
    return r_release_code(r_wrap(uncontracted_get(p)));
}
";
    let run = g(deep_return);
    assert!(
        run.unknown(),
        "return r_release_code(r_wrap(uncontracted_get(p))) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");
}

/// Negative fail-closed: nested call where an uncontracted inner callee
/// receives a tracked pointer (both as a sole inner call and beside a
/// contracted sibling) must refuse as `Unknown`, never `Safe`.
#[test]
fn uncontracted_inner_callee_receiving_tracked_pointer_is_unknown() {
    if !clang_available() {
        return;
    }
    let sole = "\
int uncontracted_touch(void *p);
void subject(void) {
    void *p = q_alloc();
    cg_sink(uncontracted_touch(p));
    q_free(p);
}
";
    let run = g(sole);
    assert!(
        run.unknown(),
        "cg_sink(uncontracted_touch(p)) with tracked pointer p must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");

    let sibling = "\
int uncontracted_touch(void *p);
void subject(void) {
    void *p = q_alloc();
    cg_sink2(r_borrow_code(p), uncontracted_touch(p));
    q_free(p);
}
";
    let run = g(sibling);
    assert!(
        run.unknown(),
        "cg_sink2(r_borrow_code(p), uncontracted_touch(p)) must refuse fail-closed as Unknown: {run:?}"
    );
    assert!(!run.safe(), "{run:?}");
}

/// Positive control: nested calls where both inner and outer callees have
/// contracts in force (in statement position and in `return` position)
/// compose inside-out and certify `Safe` (rechecked by `clang_gap::g`).
#[test]
fn contracted_nested_calls_certify_safe() {
    if !clang_available() {
        return;
    }
    let stmt_bound = "\
void subject(void) {
    void *p = q_alloc();
    q_free(r_wrap(p));
    q_free(p);
}
";
    let run = g(stmt_bound);
    assert!(
        run.safe(),
        "q_free(r_wrap(p)) with both callees contracted should certify Safe: {run:?}"
    );

    let stmt_release = "\
void subject(void) {
    void *p = q_alloc();
    cg_sink(r_release_code(p));
}
";
    let run = g(stmt_release);
    assert!(
        run.safe(),
        "cg_sink(r_release_code(p)) with both callees contracted should certify Safe: {run:?}"
    );

    let ret_bound = "\
int subject(void *q) {
    return r_release_code(r_wrap(q));
}
";
    let run = g(ret_bound);
    assert!(
        run.safe(),
        "return r_release_code(r_wrap(q)) with both callees contracted should certify Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/uncontracted_inner_callees.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "uncontracted_inner_callees",
        "subject",
        "uncontracted_inner_callees",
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
                "uncontracted_inner_callee_in_statement_position_is_unknown",
                uncontracted_inner_callee_in_statement_position_is_unknown as fn(),
            ),
            (
                "uncontracted_inner_callee_in_return_position_is_unknown",
                uncontracted_inner_callee_in_return_position_is_unknown as fn(),
            ),
            (
                "deeply_nested_innermost_uncontracted_callee_is_unknown",
                deeply_nested_innermost_uncontracted_callee_is_unknown as fn(),
            ),
            (
                "uncontracted_inner_callee_receiving_tracked_pointer_is_unknown",
                uncontracted_inner_callee_receiving_tracked_pointer_is_unknown as fn(),
            ),
            (
                "contracted_nested_calls_certify_safe",
                contracted_nested_calls_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/uncontracted_inner_callees.verdicts.lock"
    ));
}
