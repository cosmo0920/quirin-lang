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

//! Card **CG03-RECURSIVE-COMPONENT-ADMISSIONS** (gateway rule 10u):
//! conformance suite for the recursive-component boundary in operand and
//! condition call instantiation.
//!
//! Every fixture uses only LLP64-safe types (`__SIZE_TYPE__` via
//! `clang_gap::DECLARATIONS`, no plain `long`, no `typedef enum`) and one
//! isolated translation unit per test case.

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

/// Negative fail-closed: a self-recursive helper called in a branch condition
/// (`if (rec_helper(p, n - 1) != 0)`) lies in its own recursive component and
/// must not be admitted on a provisional summary.
#[test]
fn self_recursive_helper_in_condition_is_refused() {
    if !clang_available() {
        return;
    }
    let source = "\
int rec_helper(void *p, int n) {
    if (n <= 0) {
        return p != 0;
    }
    if (rec_helper(p, n - 1) != 0) {
        return 1;
    }
    return 0;
}
";
    let run = g_function(source, "rec_helper");
    assert!(!run.safe(), "self-recursive condition call must not be Safe: {run:?}");
}

/// Negative fail-closed: a mutually-recursive helper called in a branch
/// condition (`if (ping(p, n) != 0)`) shares the caller's recursive component
/// and must not be admitted on a provisional summary.
#[test]
fn mutually_recursive_helper_in_condition_is_refused() {
    if !clang_available() {
        return;
    }
    let source = "\
static int ping(void *p, int n);
int subject(void *p, int n) {
    if (n <= 0) {
        return p != 0;
    }
    if (ping(p, n) != 0) {
        return 1;
    }
    return 0;
}
static int ping(void *p, int n) {
    if (n <= 0) {
        return p != 0;
    }
    return subject(p, n - 1);
}
";
    let run = g(source);
    assert!(!run.safe(), "mutually-recursive condition call must not be Safe: {run:?}");
}

/// Negative fail-closed: a recursive helper that leaks a heap allocation
/// must remain non-`Safe` when called in a condition.
#[test]
fn recursive_helper_leaking_allocation_is_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static int rec_leak(int n) {
    void *p = q_alloc();
    if (n <= 0) {
        return 1;
    }
    if (rec_leak(n - 1)) {
        return 1;
    }
    q_free(p);
    return 0;
}
int subject(int n) {
    if (rec_leak(n)) {
        return 1;
    }
    return 0;
}
";
    let run = g(source);
    assert!(
        !run.safe(),
        "recursive helper leaking an allocation must not be Safe: {run:?}"
    );
}

/// Positive control: a non-recursive validated local helper called in a
/// condition (`if (leaf_helper(n))`) is admitted as `Safe`, and `clang_gap::g`
/// rechecks the emitted safety certificate.
#[test]
fn non_recursive_validated_local_helper_in_condition_is_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static int leaf_helper(int n) {
    return n > 0;
}
int subject(int n) {
    if (leaf_helper(n)) {
        return 1;
    }
    return 0;
}
";
    let run = g(source);
    assert!(
        run.safe(),
        "non-recursive validated local helper in condition should be Safe: {run:?}"
    );
}
