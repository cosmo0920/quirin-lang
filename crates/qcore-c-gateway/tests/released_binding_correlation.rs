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

//! End-to-end regression tests for binding-status correlation across
//! conditional release + `ptr = NULL` + guarded release (`key_matches && ptr`
//! and plain `if (ptr)`), motivated by Fluent Bit's `flb_input_set_property`.

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

/// Case 1a: Fluent Bit `flb_input_set_property` shape — conditionally free
/// `tmp`, assign `tmp = 0`, then borrow and free under `key_matches && tmp`
/// (with a fallback release when another branch runs). Must be `Safe` with no
/// `DoubleRelease`.
#[test]
fn cleared_after_release_under_logical_and_guard_is_not_double_release() {
    if !clang_available() {
        return;
    }
    let src = r#"
        static int key_matches(int k) { return k == 1 ? 0 : -1; }
        static int is_empty(void *p) { return p == 0; }
        int subject(int k) {
            void *tmp = q_alloc();
            if (tmp) {
                if (is_empty(tmp)) {
                    q_free(tmp);
                    tmp = 0;
                }
            }
            if (key_matches(k) == 0 && tmp) {
                q_observe(tmp);
                q_free(tmp);
                return 0;
            }
            if (tmp) {
                q_free(tmp);
            }
            return 0;
        }
    "#;
    let run = g(src);
    assert!(run.safe(), "expected Safe, got: {run:?}");
    assert!(!run.has("DoubleRelease"), "{run:?}");
}

/// Case 1b: Plain `if (tmp)` guard after conditional `q_free(tmp); tmp = 0;`.
#[test]
fn cleared_after_release_under_plain_null_guard_is_not_double_release() {
    if !clang_available() {
        return;
    }
    let src = r#"
        int subject(int cond) {
            void *tmp = q_alloc();
            if (tmp) {
                if (cond) {
                    q_free(tmp);
                    tmp = 0;
                }
            }
            if (tmp) {
                q_free(tmp);
            }
            return 0;
        }
    "#;
    let run = g(src);
    assert!(run.safe(), "expected Safe, got: {run:?}");
    assert!(!run.has("DoubleRelease"), "{run:?}");
}

/// Case 2: Paired negative — omitting `tmp = 0` after `q_free(tmp)` leaves
/// `tmp` non-null on the released path, so `key_matches && tmp` reaches the
/// second `q_free(tmp)` and must still report `DoubleRelease`.
#[test]
fn omitting_null_clear_after_release_still_reports_double_release() {
    if !clang_available() {
        return;
    }
    let src = r#"
        static int key_matches(int k) { return k == 1 ? 0 : -1; }
        int subject(int k, int cond) {
            void *tmp = q_alloc();
            if (tmp) {
                if (cond) {
                    q_free(tmp);
                }
            }
            if (key_matches(k) == 0 && tmp) {
                q_free(tmp);
                return 0;
            }
            if (tmp) {
                q_free(tmp);
            }
            return 0;
        }
    "#;
    let run = g(src);
    assert!(
        run.unsafe_() && run.has("DoubleRelease"),
        "expected Unsafe DoubleRelease, got: {run:?}"
    );
}

/// Case 3: Alias soundness — clearing `tmp = 0` must not hide `RELEASED` from
/// an un-cleared alias `alias` tested in `if (alias)`.
#[test]
fn uncleared_alias_still_reports_double_release() {
    if !clang_available() {
        return;
    }
    let src = r#"
        int subject(int cond) {
            void *tmp = q_alloc();
            void *alias = tmp;
            if (tmp) {
                if (cond) {
                    q_free(tmp);
                    tmp = 0;
                }
            }
            if (alias) {
                q_free(alias);
            }
            return 0;
        }
    "#;
    let run = g(src);
    assert!(
        run.unsafe_() && run.has("DoubleRelease"),
        "expected Unsafe DoubleRelease on uncleared alias, got: {run:?}"
    );
}

/// Case 4: Partial clear — `tmp = 0` only happens on a sub-branch of the
/// release, so on the `!cond2` path `tmp` is still non-null and released.
#[test]
fn partial_clear_after_release_still_reports_double_release() {
    if !clang_available() {
        return;
    }
    let src = r#"
        int subject(int cond, int cond2) {
            void *tmp = q_alloc();
            if (tmp) {
                if (cond) {
                    q_free(tmp);
                    if (cond2) {
                        tmp = 0;
                    }
                }
            }
            if (tmp) {
                q_free(tmp);
            }
            return 0;
        }
    "#;
    let run = g(src);
    assert!(
        run.unsafe_() && run.has("DoubleRelease"),
        "expected Unsafe DoubleRelease on partial clear, got: {run:?}"
    );
}
