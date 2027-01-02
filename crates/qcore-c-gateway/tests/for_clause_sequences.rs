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

//! Card **CG02-FOR-CLAUSE-SEQUENCES**: LLP64-safe conformance suite for
//! top-level comma sequences in `for`-loop `init` and `increment` clauses.
//!
//! 1. **Positive cases** (`Safe` with full certificate recheck via
//!    `clang_gap::g`):
//!    - `for (i = 0, j = n; i < j; i++, j--)`
//!    - `for (int i = 0, j = 0; i < n; i++, j += 2)` (declaration-headed comma
//!      init list preserving the type specifier onto `j = 0`)
//!    - `for (i = 0; i < n; i++, p++)` over a live pointer copy `p` while the
//!      owner `buf` is released
//! 2. **Negative fail-closed cases** (non-`Safe`):
//!    - `for (i = 0; i < n; i++, uncontracted())`
//!    - `for (i = 0; i < n; i++, fd++)` (descriptor increment)
//!    - `for (i = 0; i < n; i++, v++)` (`volatile int v`)
//!    - stepping the sole tracked allocation in a comma increment
//!    - `cleanup` attribute on a declaration-headed comma `for` init
//!
//! LLP64 hygiene: uses `__SIZE_TYPE__` (via `support/clang_gap.rs`), no plain
//! `long` / `unsigned long`, and no `typedef enum`. Every `source` string
//! defines exactly one function (`subject`).

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::{clang_available, g};

const EXTRA_DECLS: &str = "\
void uncontracted(void);\n\
void cleanup_ptr(void **p);\n";

fn gf(source: &str) -> clang_gap::G {
    g(&format!("{EXTRA_DECLS}{source}"))
}

#[test]
fn positive_expr_comma_init_and_inc_is_safe() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "int subject(int n) {\n\
             int i;\n\
             int j;\n\
             int sum = 0;\n\
             for (i = 0, j = n; i < j; i++, j--) {\n\
                 sum = sum + i;\n\
             }\n\
             return sum;\n\
         }",
    );
    assert!(run.safe(), "expected Safe for comma init/inc: {run:?}");
}

#[test]
fn positive_decl_comma_init_and_compound_inc_is_safe() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "int subject(int n) {\n\
             int acc = 0;\n\
             for (int i = 0, j = 0; i < n; i++, j += 2) {\n\
                 acc = acc + j;\n\
             }\n\
             return acc;\n\
         }",
    );
    assert!(
        run.safe(),
        "expected Safe for declaration-headed comma init and compound inc: {run:?}"
    );
}

#[test]
fn positive_pointer_copy_step_in_comma_inc_is_safe() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(int n) {\n\
             char *buf = q_alloc();\n\
             if (!buf) return;\n\
             char *p = buf;\n\
             int i;\n\
             for (i = 0; i < n; i++, p++) {\n\
                 cg_sink(i);\n\
             }\n\
             q_free(buf);\n\
         }",
    );
    assert!(
        run.safe(),
        "expected Safe for live pointer copy step in comma inc: {run:?}"
    );
}

#[test]
fn negative_uncontracted_call_in_comma_inc_refuses() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(int n) {\n\
             int i;\n\
             for (i = 0; i < n; i++, uncontracted()) {\n\
                 cg_sink(i);\n\
             }\n\
         }",
    );
    assert!(
        !run.safe(),
        "uncontracted call in comma increment must not certify Safe: {run:?}"
    );
}

#[test]
fn negative_descriptor_increment_in_comma_inc_refuses() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(int n) {\n\
             int fd = k_open(\"path\");\n\
             if (fd < 0) return;\n\
             int i;\n\
             for (i = 0; i < n; i++, fd++) {\n\
                 cg_sink(i);\n\
             }\n\
             k_close(fd);\n\
         }",
    );
    assert!(
        !run.safe(),
        "descriptor increment in comma increment must not certify Safe: {run:?}"
    );
}

#[test]
fn negative_volatile_counter_in_comma_inc_refuses() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(int n) {\n\
             volatile int v = 0;\n\
             int i;\n\
             for (i = 0; i < n; i++, v++) {\n\
                 cg_sink(i);\n\
             }\n\
         }",
    );
    assert!(
        !run.safe(),
        "volatile counter in comma increment must not certify Safe: {run:?}"
    );
}

#[test]
fn negative_sole_tracked_allocation_step_in_comma_inc_refuses() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(int n) {\n\
             char *p = q_alloc();\n\
             if (!p) return;\n\
             int i;\n\
             for (i = 0; i < n; i++, p++) {\n\
                 cg_sink(i);\n\
             }\n\
             q_free(p);\n\
         }",
    );
    assert!(
        !run.safe(),
        "stepping sole tracked allocation in comma increment must not certify Safe: {run:?}"
    );
}

#[test]
fn negative_cleanup_attribute_in_comma_for_init_refuses() {
    if !clang_available() {
        return;
    }
    let run = gf(
        "void subject(void) {\n\
             for (__attribute__((cleanup(cleanup_ptr))) void *p = q_alloc(), *q = 0; p != 0; p = q) {\n\
                 q_observe(p);\n\
             }\n\
         }",
    );
    assert!(
        !run.safe(),
        "cleanup attribute in comma for-init must not certify Safe: {run:?}"
    );
}
