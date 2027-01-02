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

//! Card CG11-POINTER-STORE-SUMMARY-MODE (gateway rule 10v W4 summary gate):
//! a callee body containing an admitted pointer store (`p->buf = 0;`) certifies
//! `Safe` on its own, but publishes no plain W4 `Borrowed` summary so its
//! callers keep the fail-closed uncontracted-call refusal (`Unknown`, never
//! `Safe`).
//!
//! Fixtures use `clang_gap::DECLARATIONS` (`typedef __SIZE_TYPE__ size_t;`, no
//! plain `long`, no `typedef enum`) so every TU reads identically on LP64 and
//! LLP64 (Windows CI).

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

/// Struct with one pointer slot (`buf`) and one scalar field (`count`).
const BUF_DECL: &str = "struct Buf { void *buf; int count; };\n";

fn run_fn(source: &str, function: &str) -> G {
    g_function(&format!("{BUF_DECL}{source}"), function)
}

#[test]
fn callee_with_admitted_null_pointer_store_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "void reset_buf(struct Buf *p) { p->buf = 0; }";
    let callee = run_fn(source, "reset_buf");
    assert!(callee.safe(), "{callee:?}");
}

#[test]
fn caller_of_null_pointer_store_helper_on_tracked_struct_keeps_uncontracted_refusal() {
    if !clang_available() {
        return;
    }
    let source = "void reset_buf(struct Buf *p) { p->buf = 0; }\n\
                  void subject(void) { struct Buf *p = q_alloc(); reset_buf(p); q_free(p); }";
    let caller = run_fn(source, "subject");
    assert!(caller.unknown() && !caller.safe(), "{caller:?}");
    assert!(
        caller.refused("call to uncontracted function `reset_buf`"),
        "{caller:?}"
    );
}

#[test]
fn caller_of_null_pointer_store_helper_on_formal_struct_keeps_uncontracted_refusal() {
    if !clang_available() {
        return;
    }
    let source = "void reset_buf(struct Buf *p) { p->buf = 0; }\n\
                  void subject(struct Buf *p) { reset_buf(p); }";
    let caller = run_fn(source, "subject");
    assert!(caller.unknown() && !caller.safe(), "{caller:?}");
    assert!(
        caller.refused("call to uncontracted function `reset_buf`"),
        "{caller:?}"
    );
}

#[test]
fn caller_of_scalar_only_helper_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "void reset_count(struct Buf *p) { p->count = 0; }\n\
                  void subject(void) { struct Buf *p = q_alloc(); reset_count(p); q_free(p); }";
    let callee = run_fn(source, "reset_count");
    assert!(callee.safe(), "{callee:?}");
    let caller = run_fn(source, "subject");
    assert!(caller.safe(), "{caller:?}");
}
