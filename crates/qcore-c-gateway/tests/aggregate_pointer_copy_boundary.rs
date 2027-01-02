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

//! Card **CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES** (gateway rule 11f):
//! LLP64-safe conformance suite for the soundness boundary between:
//!
//! 1. **Negative fail-closed cases**: whole-record copies of records with
//!    direct or nested pointer members (`*dst = *src`, `a = b`, nested struct
//!    or union members) and braced initializers storing any identity-carrying
//!    leaf (local owned pointer, formal pointer, address-of local, pointer
//!    read, or call result) -> never `Safe`.
//! 2. **Positive controls**: whole-record copies of pure scalar-only structs
//!    (`*dst = *src`, `dst->inner = src->inner`, `a = *src`, `*dst = a`,
//!    `struct ScalarPair a = *src`) and scalar-only / zero-fill braced
//!    initializers (`{ 1, 2 }`, `{ 0 }`) -> `Safe` with certificate recheck.
//!
//! LLP64 hygiene: uses `__SIZE_TYPE__` (via `clang_gap::DECLARATIONS`), no
//! plain `long` / `unsigned long`, and no `typedef enum`. Every `source`
//! string defines exactly one function (`subject`).

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

// Fixed-width / LLP64-safe record definitions (no plain `long`, no `typedef enum`).
const RECORDS: &str = "\
struct ScalarPair { int x; int y; };\n\
struct ScalarOuter { int tag; struct ScalarPair inner; char bytes[4]; };\n\
struct PtrHolder { int a; void *p; };\n\
struct NestedPtrHolder { int tag; struct PtrHolder inner; };\n\
union PtrUnion { int i; void *p; };\n";

fn run_subject(source: &str) -> G {
    g(&format!("{RECORDS}{source}"))
}

// ---------------------------------------------------------------------------
// Negative fail-closed: pointer-bearing whole-record copies
// ---------------------------------------------------------------------------

#[test]
fn whole_copy_of_struct_with_pointer_member_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Direct pointer-bearing struct copy through pointers (`*dst = *src`).
        "void subject(struct PtrHolder *dst, struct PtrHolder *src) { *dst = *src; }",
        // Local-to-local whole copy of pointer-bearing struct (`a = b`).
        "void subject(void) { struct PtrHolder a = { 0 }; struct PtrHolder b = { 0 }; a = b; }",
        // Local declaration initialized by whole copy of pointer-bearing struct.
        "int subject(struct PtrHolder *src) { struct PtrHolder a = *src; return a.a; }",
        // Union with pointer member copied whole.
        "void subject(union PtrUnion *dst, union PtrUnion *src) { *dst = *src; }",
        // Double-release hazard through copied pointer-bearing struct must never certify.
        "void subject(void) { struct PtrHolder *src = q_alloc(); src->p = q_alloc(); struct PtrHolder copy = *src; q_free(src->p); q_free(copy.p); q_free(src); }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "pointer-bearing copy must refuse fail-closed: {source}: {run:?}"
        );
    }
}

#[test]
fn whole_copy_of_nested_struct_with_pointer_member_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Outer struct embedding a pointer-bearing inner struct (`*dst = *src`).
        "void subject(struct NestedPtrHolder *dst, struct NestedPtrHolder *src) { *dst = *src; }",
        // Member-to-member copy of the pointer-bearing nested struct.
        "void subject(struct NestedPtrHolder *dst, struct NestedPtrHolder *src) { dst->inner = src->inner; }",
        // Local-to-local copy of nested pointer-bearing struct (`a = b`).
        "void subject(void) { struct NestedPtrHolder a = { 0 }; struct NestedPtrHolder b = { 0 }; a = b; }",
        // Local declaration copy of nested pointer-bearing struct.
        "int subject(struct NestedPtrHolder *src) { struct NestedPtrHolder a = *src; return a.tag; }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "nested pointer-bearing copy must refuse fail-closed: {source}: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed: braced initializers with identity-carrying leaves
// ---------------------------------------------------------------------------

#[test]
fn braced_initializer_with_identity_carrying_leaf_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        // Local owned pointer stored into braced initializer.
        "void subject(void) { void *q = q_alloc(); struct PtrHolder s = { .a = 1, .p = q }; q_free(s.p); }",
        // Formal pointer stored into braced initializer.
        "void subject(void *q) { struct PtrHolder s = { .a = 1, .p = q }; q_observe(&s); }",
        // Address of a local variable stored into braced initializer.
        "void subject(void) { int local_val = 7; struct PtrHolder s = { .a = 1, .p = &local_val }; q_observe(&s); }",
        // Call result (allocator) stored into braced initializer.
        "void subject(void) { struct PtrHolder s = { .a = 1, .p = q_alloc() }; q_observe(&s); }",
        // Uncontracted call result stored into scalar member of braced initializer.
        "void subject(void) { struct ScalarPair s = { opaque(), 2 }; q_observe(&s); }",
        // Nested braced initializer storing a formal pointer.
        "void subject(void *q) { struct NestedPtrHolder o = { .tag = 1, .inner = { .a = 2, .p = q } }; q_observe(&o); }",
        // Pointer read from a parameter struct stored into braced initializer.
        "void subject(struct PtrHolder *src) { struct PtrHolder s = { .a = 1, .p = src->p }; q_observe(&s); }",
    ] {
        let run = run_subject(source);
        assert!(
            !run.safe(),
            "identity-carrying braced initializer must refuse fail-closed: {source}: {run:?}"
        );
        assert!(
            run.refused(INITIALIZER),
            "expected braced-initializer refusal: {source}: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: pure scalar-only copies and zero/scalar initializers
// ---------------------------------------------------------------------------

#[test]
fn pure_scalar_struct_copies_certify_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` calls `check_legacy_safety_certificate` on every Safe result.
    for source in [
        // Whole copy through pointers (`*dst = *src`).
        "void subject(struct ScalarPair *dst, struct ScalarPair *src) { *dst = *src; }",
        // Nested pure scalar struct whole copy (`*dst = *src`).
        "void subject(struct ScalarOuter *dst, struct ScalarOuter *src) { *dst = *src; }",
        // Nested pure scalar member copy (`dst->inner = src->inner`).
        "void subject(struct ScalarOuter *dst, struct ScalarOuter *src) { dst->inner = src->inner; }",
        // Local declaration initialized from pure scalar struct copy (`a = *src`).
        "int subject(struct ScalarPair *src) { struct ScalarPair a = *src; return a.x; }",
        // Local-from-pointer copy (`a = *src`) and pointer-from-local copy (`*dst = a`).
        "int subject(struct ScalarPair *dst, struct ScalarPair *src) { struct ScalarPair a = { 0 }; a = *src; *dst = a; return a.y; }",
    ] {
        let run = run_subject(source);
        assert!(
            run.safe(),
            "pure scalar struct copy should certify Safe: {source}: {run:?}"
        );
    }
}

#[test]
fn scalar_only_and_zero_braced_initializers_certify_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` calls `check_legacy_safety_certificate` on every Safe result.
    for source in [
        "int subject(void) { struct ScalarPair s = { 1, 2 }; return s.x; }",
        "int subject(void) { struct ScalarPair s = { 0 }; return s.y; }",
        "int subject(void) { struct ScalarOuter o = { 1, { 2, 3 }, { 0 } }; return o.tag; }",
        "void subject(void) { struct PtrHolder s = { 0 }; q_observe(&s); }",
        "void subject(void) { struct NestedPtrHolder o = { 0 }; q_observe(&o); }",
    ] {
        let run = run_subject(source);
        assert!(
            run.safe(),
            "scalar-only / zero braced initializer should certify Safe: {source}: {run:?}"
        );
    }
}
