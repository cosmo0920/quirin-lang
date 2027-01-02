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

//! Card CG19-ATOMIC-SOURCE-ROUTE (gateway rule 11i): the atomic source route
//! through routes G and T on real Clang ASTs. The BEFORE controls these
//! replace are CG00's `w01_…`/`w09_…` in `clang_gap_phase3.rs` (flipped there
//! with the card's name).

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

const STDATOMIC: &str = "#include <stdatomic.h>\n#include <stdint.h>\n";

fn ga(source: &str) -> G {
    g(&format!("{STDATOMIC}{source}"))
}

fn ta(source: &str) -> String {
    t_refusal(&format!("{STDATOMIC}{source}"))
}

const FENCE: &str = "memory order of atomic `__c11_atomic_thread_fence` is not an integer constant the atomic route evaluates (CG19)";
const CONSUME: &str = "memory_order_consume load `__c11_atomic_load` is not represented by the weak-memory model (CG28)";

/// The corpus shapes of `cmt_atomic_clang.c` (lib/cmetrics), whose only
/// blockers were the uncontracted builtin calls: routed, custody-`Safe`.
#[test]
fn g_routes_the_cmetrics_plain_load_and_store() {
    if !clang_atomic_ast_available() {
        return;
    }
    let load = ga(
        "uint64_t subject(uint64_t *storage) { return __atomic_load_n(storage, __ATOMIC_SEQ_CST); }",
    );
    assert!(load.safe(), "{load:?}");
    let store = ga(
        "void subject(uint64_t *storage, uint64_t new_value) { __atomic_store_n(storage, new_value, __ATOMIC_SEQ_CST); }",
    );
    assert!(store.safe(), "{store:?}");
    // The compare-exchange beside them: refused by name here (CG19), routed
    // since card CG28-WEAK-MEMORY-EVENTS (rule 11t) and custody-`Safe`.
    let cas = ga(
        "int subject(uint64_t *storage, uint64_t old_value, uint64_t new_value) { return __atomic_compare_exchange(storage, &old_value, &new_value, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST); }",
    );
    assert!(cas.safe(), "{cas:?}");
}

/// `<stdatomic.h>`'s generic functions, lowered by Clang to the `__c11_`
/// builtins, and a loaded value's scalar destination.
#[test]
fn g_routes_stdatomic_plain_forms() {
    if !clang_atomic_ast_available() {
        return;
    }
    assert!(ga("int subject(atomic_int *a) { return atomic_load(a); }").safe());
    assert!(ga("void subject(atomic_int *a, int v) { atomic_store(a, v); }").safe());
    assert!(ga("int subject(atomic_int *a) { int x = atomic_load(a); return x; }").safe());
    assert!(
        ga("int subject(int *p) { int x; x = __atomic_load_n(p, __ATOMIC_ACQUIRE); return x; }")
            .safe()
    );
    // Card CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T: standard C11
    // `memory_order_*` enumerators evaluate consistently in Route G.
    let explicit =
        ga("int subject(atomic_int *a) { return atomic_load_explicit(a, memory_order_acquire); }");
    assert!(explicit.safe(), "{explicit:?}");
    // A runtime variable order remains unevaluated and refused fail-closed.
    let runtime_order =
        ga("int subject(atomic_int *a, int ord) { return atomic_load_explicit(a, ord); }");
    assert!(
        runtime_order.refused("memory order of atomic `__c11_atomic_load` is not an integer constant the atomic route evaluates (CG19)"),
        "{runtime_order:?}"
    );
    // A routed access still carries the dereference obligation: a released
    // object's address is not read through.
    let released = ga(
        "void subject(void) { int *p = q_alloc(); q_free(p); __atomic_store_n(p, 1, __ATOMIC_RELAXED); }",
    );
    assert!(!released.safe(), "{released:?}");
}

/// The refusal controls the card names: `atomic_fetch_add`,
/// `atomic_compare_exchange_strong`, `atomic_thread_fence` and a consume
/// load are refused by name, never read as neutral calls. Flipped by card
/// CG28-WEAK-MEMORY-EVENTS (rule 11t): the read-modify-write and the
/// compare-exchange are routed and custody-`Safe`
/// (`tests/atomic_weak_memory_events.rs`); the fence with an enumerator order
/// is now refused for its unevaluated order; the consume load stays refused.
#[test]
fn g_refuses_rmw_cas_fence_and_consume_by_name() {
    if !clang_atomic_ast_available() {
        return;
    }
    for source in [
        "void subject(atomic_int *a) { atomic_fetch_add(a, 1); }",
        "int subject(atomic_int *a) { int old = atomic_fetch_add(a, 1); return old; }",
        "int subject(atomic_int *a) { return atomic_fetch_add(a, 1); }",
        "int subject(atomic_int *a) { int e = 0; return atomic_compare_exchange_strong(a, &e, 1); }",
    ] {
        let run = ga(source);
        assert!(run.safe(), "{source}: {run:?}");
    }
    // Card CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T: standard enumerator
    // fence orders evaluate and route cleanly; runtime variable orders stay
    // refused fail-closed.
    let fence = ga("void subject(void) { atomic_thread_fence(memory_order_seq_cst); }");
    assert!(fence.safe(), "{fence:?}");
    let runtime_fence = ga("void subject(int ord) { atomic_thread_fence(ord); }");
    assert!(
        runtime_fence.unknown() && runtime_fence.refused(FENCE),
        "{runtime_fence:?}"
    );
    let consume =
        ga("int subject(atomic_int *a) { return atomic_load_explicit(a, memory_order_consume); }");
    assert!(consume.unknown() && consume.refused(CONSUME), "{consume:?}");
    let consume_literal =
        ga("int subject(int *p) { return __atomic_load_n(p, __ATOMIC_CONSUME); }");
    assert!(
        consume_literal.refused("memory_order_consume load `__atomic_load_n` is not represented by the weak-memory model (CG28)"),
        "{consume_literal:?}"
    );
    // An order C11 does not allow for the operation.
    let release_load = ga("int subject(int *p) { return __atomic_load_n(p, __ATOMIC_RELEASE); }");
    assert!(
        release_load.refused(
            "memory order of atomic `__atomic_load_n` is not valid for its operation (C11 7.17.7)"
        ),
        "{release_load:?}"
    );
    // A pointer-valued atomic is not custody-neutral data.
    let pointer =
        ga("void *subject(void **slot) { return __atomic_load_n(slot, __ATOMIC_ACQUIRE); }");
    assert!(!pointer.safe(), "{pointer:?}");
}

/// A `volatile` object that is not atomic is not this route's: G's answer is
/// the older route's (CG15 owns volatile), and T keeps its volatile arm.
#[test]
fn volatile_that_is_not_atomic_is_untouched() {
    if !clang_available() {
        return;
    }
    assert!(g("int subject(volatile int *v) { return *v; }").safe());
    assert_eq!(
        t_refusal("int subject(volatile int *p) { return *p; }"),
        "qualified access requires additional synchronization/alias evidence"
    );
    assert_eq!(
        t_refusal("int subject(int * restrict p) { return *p; }"),
        "qualified access requires additional synchronization/alias evidence"
    );
}

/// Route T discriminates `_Atomic` from `volatile` and names every atomic
/// builtin by the route's answer (absorbs
/// CT41-TYPED-SOURCE-QUALIFIER-ARM-STILL-UNDISCRIMINATING).
#[test]
fn t_discriminates_atomic_from_volatile() {
    if !clang_atomic_ast_available() {
        return;
    }
    assert_eq!(
        t_refusal("int subject(_Atomic int *p) { return *p; }"),
        "atomic-qualified type `int (_Atomic(int) *)` is read by the atomic source route, which no typed-source consumer decides (CG19)"
    );
    // `volatile _Atomic` is atomic: the atomic arm, not the volatile one.
    assert!(
        t_refusal("int subject(volatile _Atomic int *p) { return *p; }")
            .starts_with("atomic-qualified type `")
    );
    assert_eq!(
        t_refusal("int subject(int *p) { return __atomic_load_n(p, 5); }"),
        "atomic `__atomic_load_n` is routed to the weak-memory model, which no typed-source consumer decides (CG19)"
    );
    // Card CG28 (rule 11t): a read-modify-write is now routed, and named so.
    assert_eq!(
        ta("int subject(int *p) { return __atomic_fetch_add(p, 1, 5); }"),
        "atomic `__atomic_fetch_add` is routed to the weak-memory model, which no typed-source consumer decides (CG19)"
    );
}

/// `_Atomic` operator forms in G: a simple assignment through a pointer is
/// the plain store's custody effect (BEFORE: `unsupported assignment
/// expression`); a compound assignment or increment is a read-modify-write,
/// refused by the route's name (BEFORE: the older routes' refusals).
#[test]
fn g_routes_qualified_stores_and_names_qualified_rmw() {
    if !clang_available() {
        return;
    }
    assert!(g("void subject(_Atomic int *a) { *a = 2; }").safe());
    // A formal-valued store keeps the older route's own answer: the classifier
    // does not refuse it, so the hook is not asked, and the flow's out-parameter
    // check refuses it (for `int *` the same store is `Safe`). Registered as
    // CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER.
    let run = g("void subject(_Atomic int *a, int v) { *a = v; }");
    assert!(
        run.unknown() && run.refused("store through `*a` without an out-parameter contract"),
        "{run:?}"
    );
    // Card CG28 (rule 11t): the compound assignment and increment through a
    // pointer are routed read-modify-writes (custody-`Safe`); of a named
    // `_Atomic` object, the operand shape is not read.
    let run = g("void subject(_Atomic int *a) { (*a)++; }");
    assert!(run.safe(), "{run:?}");
    let run = g("void subject(_Atomic int *a) { *a += 2; }");
    assert!(run.safe(), "{run:?}");
    let run = g("_Atomic int counter; void subject(void) { counter++; }");
    assert!(
        run.unknown()
            && run.refused(
                "atomic `_Atomic increment or decrement` has an operand shape the atomic route does not read (CG19)"
            ),
        "{run:?}"
    );
    // A store of a value the route does not read as data stays refused.
    let run = g("void subject(_Atomic int *a) { *a = opaque(); }");
    assert!(run.unknown(), "{run:?}");
}

/// Card G1-WM-MIXED-SIZE-ROUTE-CONTROL: executed C-source controls showing
/// that the atomic source route refuses mixed-size and overlapping accesses
/// (union arm, char-pointer / differently-sized pointer cast, and bit-field)
/// as `Unknown` and never produces a represented `MemoryEventKind`.
#[test]
fn g1_mixed_size_union_char_pointer_and_bitfield_controls_refuse() {
    if !clang_atomic_ast_available() {
        return;
    }
    use qcore_c_gateway::atomic_source_route::{AtomicRouteRefusal, atomic_nodes, consume_only};
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
    use qcore_c_gateway::typed_c_ast::translation_unit_ast;

    let parse_atomics = |source: &str| {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let preprocessed = validate_unrestricted_c11(&unit).expect("valid C11 fixture");
        let ast = translation_unit_ast(&preprocessed, &unit).expect("Clang AST");
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert!(
            !results.is_empty(),
            "expected at least one atomic node in fixture: {source}"
        );
        for item in &results {
            assert!(
                matches!(item, Err(AtomicRouteRefusal::MixedSizeOrOverlapping(_))),
                "expected MixedSizeOrOverlapping refusal, got {item:?} for: {source}"
            );
        }
    };

    // 1. Union arm: named union and anonymous typedef union, builtins and
    // qualified `_Atomic` operator forms.
    for source in [
        "union U { _Atomic int a; char b; }; int subject(union U *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
        "union U { _Atomic int a; char b; }; int subject(union U *u) { return __atomic_load_n(&u->b, __ATOMIC_RELAXED); }",
        "union U { _Atomic int a; char b; }; void subject(union U *u) { u->a = 1; }",
        "typedef union { _Atomic int a; char b; } U; int subject(U *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
    ] {
        parse_atomics(source);
        let run = g(source);
        assert!(
            run.unknown(),
            "Route G must refuse union arm: {source}: {run:?}"
        );
    }
    // Qualified `_Atomic` load through a union arm (`u->a`) is refused by the
    // atomic source route (never a represented event) and by Route T.
    parse_atomics("union U { _Atomic int a; char b; }; int subject(union U *u) { return u->a; }");
    assert!(
        !t_refusal("union U { _Atomic int a; char b; }; int subject(union U *u) { return u->a; }")
            .is_empty()
    );
    // Route T refuses both the union parameter and the mixed-size builtin call.
    assert!(
        !t_refusal(
            "union U { _Atomic int a; char b; }; int subject(union U *u) { return __c11_atomic_load(&u->a, 5); }"
        )
        .is_empty()
    );
    // On a non-`_Atomic` `int *` parameter, Route T reaches `typed_source_refusal`
    // directly and surfaces the named mixed-size refusal.
    assert!(
        t_refusal("int subject(int *a) { return __atomic_load_n((char *)a, 0); }")
            .contains("mixed-size and overlapping accesses are outside the weak-memory model")
    );

    // 2. Char pointer / differently-sized pointer cast to an atomic object.
    for source in [
        "int subject(_Atomic int *a) { return __atomic_load_n((char *)a, __ATOMIC_RELAXED); }",
        "void subject(_Atomic int *a) { __atomic_store_n((unsigned char *)a, 1, __ATOMIC_RELEASE); }",
        "int subject(_Atomic int *a) { return __c11_atomic_load((_Atomic char *)a, __ATOMIC_RELAXED); }",
        "void subject(_Atomic int *a) { *(_Atomic char *)a = 1; }",
    ] {
        parse_atomics(source);
        let run = g(source);
        assert!(
            run.unknown(),
            "Route G must refuse char-pointer cast: {source}: {run:?}"
        );
    }
    // Qualified `_Atomic` load through a cast pointer (`*(_Atomic char *)a`) is
    // refused by the atomic source route (never a represented event) and by Route T.
    parse_atomics("int subject(_Atomic int *a) { return *(_Atomic char *)a; }");
    assert!(
        t_refusal("int subject(_Atomic int *a) { return *(_Atomic char *)a; }")
            .starts_with("atomic-qualified type `")
    );
    assert!(
        t_refusal("int subject(_Atomic int *a) { return __atomic_load_n((char *)a, 0); }")
            .starts_with("atomic-qualified type `")
    );
    // Two-step char-pointer alias of an atomic object also stays Unknown in G.
    let aliased_char = g(
        "int subject(_Atomic int *a) { unsigned char *p = (unsigned char *)a; return __atomic_load_n(p, __ATOMIC_RELAXED); }",
    );
    assert!(aliased_char.unknown(), "{aliased_char:?}");

    // 3. Bit-field overlapping an atomic object (union with bit-field arm,
    // union direct bit-field, and cast of bit-field struct to unsigned *).
    for source in [
        "union U { _Atomic int a; struct { unsigned lo : 4; unsigned hi : 4; } bits; }; int subject(union U *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
        "struct S { unsigned lo : 4; unsigned hi : 28; }; unsigned subject(struct S *s) { return __atomic_load_n((unsigned *)s, __ATOMIC_RELAXED); }",
    ] {
        parse_atomics(source);
        let run = g(source);
        assert!(
            run.unknown(),
            "Route G must refuse bit-field overlapping atomic: {source}: {run:?}"
        );
    }
    // Non-atomic bit-field arm of a union holding an `_Atomic` object:
    // produces zero represented atomic events; its store is refused by Route G
    // (union bit-field) and its read is refused by Route T.
    let union_bf_read = "union U { _Atomic int a; unsigned lo : 4; }; unsigned subject(union U *u) { return u->lo; }";
    let union_bf_write =
        "union U { _Atomic int a; unsigned lo : 4; }; void subject(union U *u) { u->lo = 1; }";
    for source in [union_bf_read, union_bf_write] {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let preprocessed = validate_unrestricted_c11(&unit).expect("valid C11 fixture");
        let ast = translation_unit_ast(&preprocessed, &unit).expect("Clang AST");
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert!(
            results.is_empty(),
            "union bit-field access must emit no atomic event: {results:?}"
        );
    }
    assert!(!t_refusal(union_bf_read).is_empty());
    let run = g(union_bf_write);
    assert!(run.unknown(), "{run:?}");

    // A plain (non-atomic) char-pointer read or write of an atomic object is
    // no atomic node: the route emits no represented event for it, since the
    // gateway produces no non-atomic weak-memory events from source.
    for source in [
        "int subject(_Atomic int *a) { return *(char *)a; }",
        "void subject(_Atomic int *a) { ((unsigned char *)a)[1] = 1; }",
    ] {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let preprocessed = validate_unrestricted_c11(&unit).expect("valid C11 fixture");
        let ast = translation_unit_ast(&preprocessed, &unit).expect("Clang AST");
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert!(
            results.is_empty(),
            "plain char-pointer access must emit no atomic event: {results:?}"
        );
    }

    // Positive control: a direct non-bitfield member of a named `struct` is
    // routed to a represented event (no over-refusal of struct members).
    {
        let source = "struct S { _Atomic int a; int b; }; int subject(struct S *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }";
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let preprocessed = validate_unrestricted_c11(&unit).expect("valid C11 fixture");
        let ast = translation_unit_ast(&preprocessed, &unit).expect("Clang AST");
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert_eq!(results.len(), 1);
        let routed = results[0].as_ref().expect("direct struct member routed");
        assert!(routed.event_kind(1, 0).is_some());
    }
}

/// Card G1-WM-TYPEDEF-RECORD-MEMBER-PRECISION: end-to-end Clang AST controls
/// verifying that typedef-named `struct` bases (anonymous struct typedefs,
/// tagged struct typedefs, chained typedefs, `const`-qualified pointers,
/// typedef pointers, nested structs, and qualified `_Atomic` forms) resolve
/// to `struct` and are admitted, while typedef unions, chained typedef unions,
/// nested union/struct combinations, pointer casts, and unresolved bases
/// (without TU context) remain refused as `MixedSizeOrOverlapping`.
#[test]
fn g1_typedef_record_member_precision_controls() {
    if !clang_atomic_ast_available() {
        return;
    }
    use qcore_c_gateway::atomic_source_route::{
        AtomicRouteRefusal, RecordKindIndex, atomic_nodes, atomic_nodes_with, consume_only,
    };
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
    use qcore_c_gateway::typed_c_ast::translation_unit_ast;

    let parse_tu = |source: &str| {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let preprocessed = validate_unrestricted_c11(&unit).expect("valid C11 fixture");
        translation_unit_ast(&preprocessed, &unit).expect("Clang AST")
    };

    // 1. Positive controls: typedef-named struct atomic members are admitted
    // and produce represented `MemoryEventKind`s.
    for source in [
        "typedef struct { _Atomic int a; } S; int subject(S *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }",
        "typedef struct { _Atomic int a; } S; typedef S S2; int subject(const S2 *s) { return __c11_atomic_load(&s->a, __ATOMIC_ACQUIRE); }",
        "typedef struct { _Atomic int a; } S; typedef S *SPtr; void subject(SPtr s) { __c11_atomic_store(&s->a, 1, __ATOMIC_RELEASE); }",
        "struct tag { _Atomic int a; }; typedef struct tag TagS; int subject(TagS *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }",
        "typedef struct SelfS { _Atomic int a; } SelfS; int subject(SelfS *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }",
        "typedef struct { _Atomic int a; } S; int subject(S s) { return __c11_atomic_load(&s.a, __ATOMIC_SEQ_CST); }",
        "typedef struct { _Atomic int a; } S; int subject(S *s) { return s->a; }",
        "typedef struct { _Atomic int a; } S; void subject(S *s) { s->a = 1; }",
        "typedef struct { struct { _Atomic int a; int b; } inner; } OuterS; int subject(OuterS *s) { return __c11_atomic_load(&s->inner.a, __ATOMIC_SEQ_CST); }",
    ] {
        let ast = parse_tu(source);
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert_eq!(
            results.len(),
            1,
            "expected one atomic node in positive control: {source}"
        );
        let routed = results[0]
            .as_ref()
            .unwrap_or_else(|e| panic!("typedef struct member must be admitted: {source}: {e:?}"));
        assert!(
            routed.event(1, routed.shape_values()).is_some(),
            "routed typedef struct member must map to a represented event: {source}"
        );
    }

    // 2. Negative controls: typedef unions, chained typedef unions, nested
    // anonymous union/struct combinations, and mixed-size / pointer casts stay
    // strictly refused as `MixedSizeOrOverlapping`.
    for source in [
        "typedef union { _Atomic int a; char b; } U; int subject(U *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
        "typedef union { _Atomic int a; char b; } U; typedef U U2; int subject(const U2 *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
        "typedef union { _Atomic int a; char b; } U; typedef U *UPtr; void subject(UPtr u) { __c11_atomic_store(&u->a, 1, __ATOMIC_RELEASE); }",
        "typedef union { _Atomic int a; char b; } U; int subject(U *u) { return u->a; }",
        "typedef struct { union { _Atomic int a; char b; }; } SAnonU; int subject(SAnonU *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }",
        "typedef union { struct { _Atomic int a; int b; }; char c; } UAnonS; int subject(UAnonS *u) { return __c11_atomic_load(&u->a, __ATOMIC_SEQ_CST); }",
        "typedef struct { _Atomic int a; } S; int subject(S *s) { return __atomic_load_n((char *)&s->a, __ATOMIC_RELAXED); }",
        "typedef struct { _Atomic int a; } S; int subject(void *p) { return __c11_atomic_load(&((S *)p)->a, __ATOMIC_SEQ_CST); }",
    ] {
        let ast = parse_tu(source);
        let mut results = Vec::new();
        atomic_nodes(&ast, &consume_only, &mut results);
        assert!(
            !results.is_empty(),
            "expected at least one atomic node in negative control: {source}"
        );
        for item in &results {
            assert!(
                matches!(item, Err(AtomicRouteRefusal::MixedSizeOrOverlapping(_))),
                "expected MixedSizeOrOverlapping refusal, got {item:?} for: {source}"
            );
        }
    }

    // 3. Unresolved-base fail-closed control: when `atomic_nodes_with` is
    // given an empty `RecordKindIndex` (no TU declarations), a typedef-named
    // anonymous struct base cannot be distinguished from a union and stays
    // refused as `MixedSizeOrOverlapping`.
    {
        let source = "typedef struct { _Atomic int a; } S; int subject(S *s) { return __c11_atomic_load(&s->a, __ATOMIC_SEQ_CST); }";
        let ast = parse_tu(source);
        let mut results = Vec::new();
        atomic_nodes_with(
            &ast,
            &consume_only,
            &RecordKindIndex::default(),
            &mut results,
        );
        assert_eq!(results.len(), 1);
        assert!(matches!(
            results[0],
            Err(AtomicRouteRefusal::MixedSizeOrOverlapping(_))
        ));
    }

    // 4. Route G parity: typedef union qualified `_Atomic` store is refused
    // with the named mixed-size refusal, while typedef struct is resolved to
    // `struct` (not misclassified as a union arm; it reaches `UnsupportedShape`
    // in `lower_qualified_store`, matching `struct S *s`).
    let union_g = g(
        "typedef union { _Atomic int a; char b; } U; typedef U U2; void subject(U2 *u) { u->a = 1; }",
    );
    assert!(
        union_g.unknown()
            && union_g.unsupported.iter().any(|u| u
                .contains("mixed-size and overlapping accesses are outside the weak-memory model")),
        "{union_g:?}"
    );
    let struct_g = g("typedef struct { _Atomic int a; } S; void subject(S *s) { s->a = 1; }");
    assert!(
        struct_g.unknown()
            && struct_g
                .unsupported
                .iter()
                .any(|u| u.contains("has an operand shape the atomic route does not read"))
            && !struct_g.unsupported.iter().any(|u| u
                .contains("mixed-size and overlapping accesses are outside the weak-memory model")),
        "{struct_g:?}"
    );
}
