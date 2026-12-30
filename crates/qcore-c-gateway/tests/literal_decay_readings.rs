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

//! W48-BU-SINGLE-LEAF-BODIES (gateway rule 35) — controls for a string-literal
//! dereference read as constant data (arm 1) and an array member decayed at a
//! `Borrowed` call actual read as rule 14c's element address (arm 2)
//! (`docs/reports/w48-bu-single-leaf-bodies/README.md`).
//!
//! The libc modules are loaded from their production provider files, byte for
//! byte; `sl_*` are this file's own test assumptions, not a model of any real
//! library. Every fixture goes through the public gateway entry point:
//!
//! * **accepting:** `XXH32_digest_endian`'s scalar-array actual, the same in a
//!   condition and as a statement, a `char` array member and one under a
//!   nested `.` member; `rd_kafka_mock_cluster_io_set_event`'s
//!   `rd_assert(!*"...")` in its glibc expansion, its `if` form and a plain
//!   condition;
//! * **card FQ-82** (`W48-RETURN-CALL-DECAYED-MEMBER`, rule 12i's cast form):
//!   the same actuals at a whole-call return under a result cast, the
//!   follow-up's own `XXH32_digest_endian` shape with a two-level typedef
//!   element, and its controls (a custody position, an uncontracted or
//!   locally defined callee, an owned result, a pointer element and a bound
//!   root under a cast keep the refusal; a leak beside the cast return is
//!   still reported);
//! * **refusing:** a pointer-element, a two-dimensional and a custody-taking
//!   decayed actual, a decayed member of a bound root, a subscripted literal
//!   and a literal store keep the refusal, and a leak beside a literal read is
//!   still reported.
//!
//! The candidates in these fixtures are fixture findings, not claims about any
//! upstream body.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/text.rs"]
mod text;
use text::normalize_newlines;

const LIBC_STDLIB: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv");
const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

const TEST_CONTRACTS: &str = r#"module contract;

extern fn sl_read(p: ptr<const, u8>, n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn sl_take(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};

extern fn sl_keep(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};

extern fn sl_copy(p: ptr<const, u8>, n: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn sl_open(p: ptr<const, u8>, n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(sentinel);
    ensures normal resource_return_kind(descriptor);
};

extern fn sl_copy_take(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_owned(nullable);
};
"#;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *malloc(size_t size); void free(void *ptr); \
extern void __assert_fail (const char *__assertion, const char *__file, \
unsigned int __line, const char *__function) __attribute__ ((__noreturn__)); \
int sl_read(const void *p, int n); \
void sl_take(void *p); int sl_keep(void *p); void *sl_copy(const void *p, int n); \
int sl_open(const void *p, int n); void *sl_copy_take(void *p);\n\
#define NULL ((void *)0)\n";

const INDIRECT: &str = "indirect memory access is outside the resource projection";
const BRANCH: &str = "unmodeled call, aggregate or indirect access in branch condition";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/stdlib.qv".to_owned(), normalize_newlines(LIBC_STDLIB)),
        ("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY)),
        ("sl.qv".to_owned(), TEST_CONTRACTS.to_owned()),
    ]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W48-BU-SINGLE-LEAF-BODIES test: {reason}");
            false
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Safe,
    Unsafe,
    Unknown(Vec<String>),
}

fn analyze(body: &str) -> Outcome {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "f",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(_) => Outcome::Safe,
        UnrestrictedLegacyResult::Unsafe(_) => Outcome::Unsafe,
        UnrestrictedLegacyResult::Unknown { partial, .. } => Outcome::Unknown(
            partial
                .and_then(|summary| summary.functions.get("f").cloned())
                .map(|function| {
                    function
                        .diagnostics
                        .iter()
                        .map(|diagnostic| match &diagnostic.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
    }
}

const ACCEPTING: &[(&str, &str)] = &[
    (
        "XXH32_digest_endian's scalar array member at a borrowed actual",
        "struct st { unsigned v; unsigned mem32[4]; unsigned memsize; };\n\
         int f(const struct st *s) {\n return sl_read(s->mem32, s->memsize);\n}",
    ),
    (
        "the same actual in a condition",
        "struct st { unsigned v; unsigned mem32[4]; unsigned memsize; };\n\
         int f(const struct st *s) {\n if (sl_read(s->mem32, 1)) return 1;\n return 0;\n}",
    ),
    (
        "a char array member in a statement",
        "struct st { char name[16]; int n; };\n\
         int f(struct st *s) {\n int r;\n r = sl_read(s->name, s->n);\n return r;\n}",
    ),
    (
        "an array member under a nested member",
        "struct in { unsigned mem[4]; }; struct st { struct in i; int n; };\n\
         int f(struct st *s) {\n return sl_read(s->i.mem, s->n);\n}",
    ),
    (
        "rd_assert(!*\"...\") in its glibc expansion",
        "void f(int n) {\n ((void) sizeof ((!*\"lit\") ? 1 : 0), __extension__ ({ if (!*\"lit\") ; \
         else __assert_fail (\"!*\\\"lit\\\"\", \"f.c\", 3, __extension__ __PRETTY_FUNCTION__); }));\n}",
    ),
    (
        "rd_kafka_mock_cluster_io_set_event's shape",
        "void f(int *a, int n) {\n int i;\n for (i = 0; i < n; i++) {\n if (a[i] == 3) {\n \
         a[i] |= 1;\n return;\n }\n }\n if (!*\"not found\") ; else __assert_fail(\"x\", \"f.c\", 9, __func__);\n}",
    ),
    (
        "a literal read in a plain condition",
        "int f(int n) {\n if (!*\"lit\") return 1;\n return n;\n}",
    ),
];

#[test]
fn each_accepting_fixture_is_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in ACCEPTING {
        assert_eq!(analyze(body), Outcome::Safe, "{label}");
    }
}

fn refused_with(outcome: &Outcome, description: &str) -> bool {
    matches!(outcome, Outcome::Unknown(leaves) if leaves.iter().any(|leaf| leaf == description))
}

#[test]
fn a_pointer_or_two_dimensional_element_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    let pointers = analyze(
        "struct st { char *names[4]; int n; };\n\
         int f(struct st *s) {\n return sl_read(s->names, s->n);\n}",
    );
    assert!(refused_with(&pointers, INDIRECT), "{pointers:?}");
    let matrix = analyze(
        "struct st { char m[4][4]; int n; };\n\
         int f(struct st *s) {\n return sl_read(s->m, s->n);\n}",
    );
    assert!(refused_with(&matrix, INDIRECT), "{matrix:?}");
}

#[test]
fn a_decayed_member_of_a_bound_root_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        "struct st { char name[16]; int n; };\n\
         int f(void) {\n int r;\n struct st *s = malloc(sizeof *s);\n if (!s) return 0;\n \
         r = sl_read(s->name, 1);\n free(s);\n return r;\n}",
        "struct st { char name[16]; int n; };\n\
         int f(void) {\n int r;\n struct st *s = malloc(sizeof *s);\n if (!s) return 0;\n \
         free(s);\n r = sl_read(s->name, 1);\n return r;\n}",
    ] {
        let outcome = analyze(body);
        assert!(refused_with(&outcome, INDIRECT), "{outcome:?}");
    }
}

#[test]
fn a_decayed_member_at_a_custody_position_is_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "struct st { char name[16]; int n; };\n void f(struct st *s) {\n sl_take(s->name);\n}",
        "struct st { char name[16]; int n; };\n void f(struct st *s) {\n free(s->name);\n}",
    ] {
        let outcome = analyze(body);
        assert_ne!(outcome, Outcome::Safe, "{body}");
    }
}

#[test]
fn a_subscripted_or_stored_literal_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    let subscript = analyze("int f(int n) {\n if (\"lit\"[1] == 'i') return 1;\n return n;\n}");
    assert!(refused_with(&subscript, BRANCH), "{subscript:?}");
    let store = analyze("void f(void) {\n *\"lit\" = 'x';\n}");
    assert_ne!(store, Outcome::Safe, "{store:?}");
}

#[test]
fn a_leak_beside_a_literal_read_is_still_reported() {
    if !clang_available() {
        return;
    }
    let outcome = analyze(
        "int f(void) {\n void *p = malloc(4);\n if (!*\"lit\") return 1;\n free(p);\n return 0;\n}",
    );
    assert_eq!(outcome, Outcome::Unsafe);
}

/// Card FQ-82: a record with a scalar array member spelled through two
/// typedefs (glibc's `uint32_t` is `__uint32_t`, an `unsigned int`), a plain
/// `unsigned` array and a `char` array.
const FQ82_RECORD: &str = "typedef unsigned int sl_u32_base; typedef sl_u32_base sl_u32;\n\
     struct st { sl_u32 v; sl_u32 mem32[4]; sl_u32 memsize; unsigned um[4]; char name[8]; };\n";

fn fq82(body: &str) -> Outcome {
    analyze(&format!("{FQ82_RECORD}{body}"))
}

/// Card FQ-82: rule 12i's cast form reads a decayed scalar array member (and
/// every other actual W44 reads at a `Borrowed` position) at a whole-call
/// return under a result cast, as the uncast return and the statement read
/// it. At the base each cast row was `Unknown` with the gate's refusal.
#[test]
fn fq82_a_decayed_member_under_a_result_cast_is_read() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "a plain scalar array member under an integer cast",
            "unsigned f(const struct st *s) {\n return (unsigned)sl_read(s->um, 1);\n}",
        ),
        (
            "a two-level typedef element under a typedef cast, beside a cast actual",
            "sl_u32 f(const struct st *s) {\n return (sl_u32)sl_read(s->mem32, (int)s->memsize);\n}",
        ),
        (
            "a char array member under two casts, parenthesised",
            "int f(const struct st *s) {\n return ((int)(unsigned)sl_read(s->name, 1));\n}",
        ),
        (
            "rule 14c's spelled element address under a cast",
            "unsigned f(const struct st *s) {\n return (unsigned)sl_read(&s->um[0], 1);\n}",
        ),
    ] {
        assert_eq!(fq82(body), Outcome::Safe, "{label}");
    }
}

/// Card FQ-82: the follow-up's own shape, `XXH32_digest_endian`'s whole-call
/// return of a decayed two-level typedef element to a borrowed-only callee
/// (`XXH32_finalize`'s declaration in `lz4_stream.qv` is borrowed-only), is
/// read without a cast as with one.
#[test]
fn fq82_the_xxh32_digest_endian_shape_is_read_with_and_without_a_cast() {
    if !clang_available() {
        return;
    }
    let uncast = fq82(
        "sl_u32 f(const struct st *s) {\n sl_u32 h32;\n h32 = s->v + 5u;\n \
         return sl_read(s->mem32, (int)s->memsize);\n}",
    );
    assert_eq!(uncast, Outcome::Safe);
    let cast = fq82(
        "sl_u32 f(const struct st *s) {\n sl_u32 h32;\n h32 = s->v + 5u;\n \
         return (sl_u32)sl_read(s->mem32, (int)s->memsize);\n}",
    );
    assert_eq!(cast, Outcome::Safe);
}

/// Card FQ-82: what the cast form does not read keeps the refusal.
#[test]
fn fq82_the_cast_form_keeps_every_other_refusal() {
    if !clang_available() {
        return;
    }
    // A custody-taking position is never read.
    let custody = fq82("unsigned f(struct st *s) {\n return (unsigned)sl_keep(s->name);\n}");
    assert_ne!(custody, Outcome::Safe, "{custody:?}");
    // An uncontracted callee: stays `Unknown`, and since card
    // RETURN-CAST-CALL-UNCONTRACTED-ATTRIBUTION rule 12k attributes the bare
    // call under the result cast to `g`.
    let uncontracted = fq82(
        "int g(const void *p, int n);\n unsigned f(const struct st *s) {\n \
         return (unsigned)g(s->um, 1);\n}",
    );
    assert!(
        refused_with(&uncontracted, "call to uncontracted function `g`"),
        "{uncontracted:?}"
    );
    // A callee defined in the unit (B01's externally-declared premise).
    let local = fq82(
        "static int h(const void *p, int n) { (void)p; return n; }\n \
         unsigned f(const struct st *s) {\n return (unsigned)h(s->um, 1);\n}",
    );
    assert_ne!(local, Outcome::Safe, "{local:?}");
    // An owned result under a non-pointer (integer) cast keeps the refusal
    // (card RETURN-CAST-CALL-OWNED-RESULT-ACTUALS admits owned results only
    // under pointer casts of a declared object-pointer callee).
    // Uses `unsigned long long` so the fixture is LLP64-safe on Windows.
    let owned_int_cast = fq82(
        "unsigned long long f(const struct st *s) {\n \
         return (unsigned long long)sl_copy(s->um, 1);\n}",
    );
    assert_ne!(owned_int_cast, Outcome::Safe, "{owned_int_cast:?}");
    // A pointer element is not rule 35's.
    let pointers = analyze(
        "struct q { char *names[4]; };\n\
         unsigned f(struct q *s) {\n return (unsigned)sl_read(s->names, 1);\n}",
    );
    assert!(refused_with(&pointers, INDIRECT), "{pointers:?}");
    // A decayed member of a root the body binds and releases.
    let bound = fq82(
        "int f(void) {\n struct st *s = malloc(sizeof *s);\n if (!s) return 0;\n free(s);\n \
         return (int)sl_read(s->name, 1);\n}",
    );
    assert_ne!(bound, Outcome::Safe, "{bound:?}");
}

/// Card FQ-82: the admission exposes a leak beside the cast return; it is
/// reported, not hidden.
#[test]
fn fq82_a_leak_beside_a_cast_return_is_reported() {
    if !clang_available() {
        return;
    }
    let outcome = fq82(
        "unsigned f(const struct st *s) {\n void *p = malloc(4);\n \
         if (!p) return 0;\n return (unsigned)sl_read(s->um, 1);\n}",
    );
    assert_eq!(outcome, Outcome::Unsafe);
}

/// Card RETURN-CAST-CALL-OWNED-RESULT-ACTUALS: rule 12i's cast form reads
/// W44's actuals for an `Owned` result when every cast targets a pointer type
/// and the unit's declaration of the callee returns an object pointer, with
/// the exit escaping the produced site.
#[test]
fn return_cast_call_owned_result_under_pointer_cast_is_read() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "a decayed scalar array member under a single pointer cast",
            "char *f(const struct st *s) {\n return (char *)sl_copy(s->um, 1);\n}",
        ),
        (
            "chained pointer casts of an owned result",
            "unsigned char *f(const struct st *s) {\n \
             return (unsigned char *)(char *)sl_copy(s->um, 1);\n}",
        ),
        (
            "a two-level typedef decayed array member under a pointer cast",
            "char *f(const struct st *s) {\n \
             return (char *)sl_copy(s->mem32, (int)s->memsize);\n}",
        ),
    ] {
        assert_eq!(fq82(body), Outcome::Safe, "{label}");
    }
}

/// Card RETURN-CAST-CALL-OWNED-RESULT-ACTUALS: fail-closed controls for an
/// `Owned` result under a cast. Integer casts (even nested inside a pointer
/// cast), a callee whose unit declaration does not return an object pointer,
/// a custody-taking actual, and a freed root all keep the refusal.
#[test]
fn return_cast_call_owned_result_refusal_controls() {
    if !clang_available() {
        return;
    }
    // Integer cast of an owned result (LLP64-safe `unsigned long long`).
    let int_cast = fq82(
        "unsigned long long f(const struct st *s) {\n \
         return (unsigned long long)sl_copy(s->um, 1);\n}",
    );
    assert_ne!(int_cast, Outcome::Safe, "{int_cast:?}");
    // Pointer cast wrapping an integer cast: not every cast targets a pointer.
    let mixed_cast = fq82(
        "char *f(const struct st *s) {\n \
         return (char *)(unsigned long long)sl_copy(s->um, 1);\n}",
    );
    assert_ne!(mixed_cast, Outcome::Safe, "{mixed_cast:?}");
    // Unit declaration returns an integer (descriptor) rather than an object pointer.
    let non_obj_ptr_decl = fq82(
        "char *f(const struct st *s) {\n \
         return (char *)sl_open(s->um, 1);\n}",
    );
    assert_ne!(non_obj_ptr_decl, Outcome::Safe, "{non_obj_ptr_decl:?}");
    // Custody-taking actual position keeps W44's refusal.
    let custody_pos = fq82(
        "char *f(struct st *s) {\n \
         return (char *)sl_copy_take(s->name);\n}",
    );
    assert_ne!(custody_pos, Outcome::Safe, "{custody_pos:?}");
    // Freed root of decayed member keeps the refusal.
    let freed_root = fq82(
        "char *f(void) {\n struct st *s = malloc(sizeof *s);\n if (!s) return NULL;\n \
         free(s);\n return (char *)sl_copy(s->name, 1);\n}",
    );
    assert_ne!(freed_root, Outcome::Safe, "{freed_root:?}");
}

/// Card RETURN-CAST-CALL-OWNED-RESULT-ACTUALS: escaping the produced site of
/// an owned cast-call return must not discharge a prior live allocation; the
/// leak of `p` is still reported as `Unsafe`.
#[test]
fn return_cast_call_owned_result_leak_beside_is_reported() {
    if !clang_available() {
        return;
    }
    let outcome = fq82(
        "char *f(const struct st *s) {\n void *p = malloc(4);\n \
         if (!p) return NULL;\n return (char *)sl_copy(s->um, 1);\n}",
    );
    assert_eq!(outcome, Outcome::Unsafe);
}
