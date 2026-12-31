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

//! Card CG10-MEMBER-STORE-RETAINED-BY (gateway rule 70): a formal's pointer
//! stored into a member of another formal's object is a retention,
//! `retained_by(q, F.m…)`, and the body's summary states it.
//!
//! * the body: `s->p = q` (`F`, `q` formals never rebound, the member in
//!   `*F`, `F` untracked) is admitted and the body takes no custody of `q`;
//! * the summary: the body's validated contract (every formal `Borrowed`, a
//!   `None` result) with the path retention and every overwritten path,
//!   withheld from the function map and decided at each call by rule 12t;
//! * the callers: one that hands a static or null value at a path holder of
//!   its own formal discharges; one that keeps the record to its exit, that
//!   releases the retained object while held, or whose holder is not its own
//!   formal's path stays non-`Safe`.
//!
//! Every `Safe` here is `Safe` over the synthetic `q_*` fixture contracts and
//! promotes nothing.

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

const S: &str = "struct I { void *p; int x; };\n\
struct S { int a; unsigned bf : 3; void *p; struct I in; void (*cb)(void); struct S *self; \
void *slots[4]; };\nstruct C { struct C *next; struct C *prev; int n; };\nvoid f(void);\n";

const IND: &str = "indirect memory access is outside the resource projection";

fn run(source: &str) -> G {
    g(&format!("{S}{source}"))
}

fn run_function(source: &str, function: &str) -> G {
    g_function(&format!("{S}{source}"), function)
}

// ---------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------

#[test]
fn a_formals_pointer_into_a_member_of_a_formals_object_is_read_as_retention() {
    if !clang_available() {
        return;
    }
    for body in [
        // Q36's example C, the shape rule 10v refused for want of an owner.
        "void subject(struct S *s, void *q) { s->p = q; }",
        "void subject(struct S *s, void *q) { s->in.p = q; }",
        // cJSON's `suffix_object`: each formal held by the other's member.
        "void subject(struct C *prev, struct C *item) { prev->next = item; item->prev = prev; }",
        // `rd_kafka_buf_set_maker`: beside a function pointer and a scalar.
        "void subject(struct S *s, void *q, void (*cb)(void)) { s->p = q; s->cb = cb; s->a = 1; }",
    ] {
        let run = run(body);
        assert!(run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn a_store_outside_the_premises_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        // The retained formal is rebound or its address taken.
        "void subject(struct S *s, void *q) { q = s->p; s->p = q; }",
        "void subject(struct S *s, void *q) { void **a = &q; s->p = q; q_observe(a); }",
        // The holder's root is rebound.
        "void subject(struct S *s, struct S *t, void *q) { s = t; s->p = q; }",
        // The member is read through a second pointer, or is an element.
        "void subject(struct S *s, void *q) { s->self->p = q; }",
        "void subject(struct S *s, void *q, int i) { s->slots[i] = q; }",
        // A local's pointer (here an owned allocation: a custody move). Card
        // MEMBER-EFFECT-STORES (rule 38k) re-pins this deliberately: the bare
        // move `void *q = q_alloc(); s->p = q;` is now its hand-off
        // (`tests/member_effect_stores.rs`); used after the move it is refused.
        "void subject(struct S *s) { void *q = q_alloc(); s->p = q; q_free(q); }",
    ] {
        let run = run(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
    // The owner is the body's own tracked allocation: the member may own.
    let run = run(
        "void subject(void *q) { struct S *s = q_alloc(); if (s == 0) return; s->p = q; q_free(s); }",
    );
    assert!(!run.safe() && run.refused(IND), "{run:?}");
}

#[test]
fn a_body_that_takes_custody_of_the_retained_formal_is_not_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(struct S *s, void *q) { s->p = q; q_free(q); }",
        "void subject(struct S *s, void *q) { q_free(q); s->p = q; }",
    ] {
        let run = run(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}

// ---------------------------------------------------------------------------
// The summary and its callers
// ---------------------------------------------------------------------------

const KEEP: &str = "void keep(struct S *s, void *q) { s->p = q; }\n";
// The lexical parameter reader of the W4 summary reads a typedef-named
// function pointer formal (a declarator `void (*cb)(void)` publishes no summary).
const SET: &str = "typedef void (*cb_t)(void);\nvoid set_cb(struct S *s, void *q, cb_t cb) { s->p = q; s->cb = cb; }\n";

#[test]
fn a_caller_that_hands_a_static_or_null_value_to_its_own_formals_path_discharges() {
    if !clang_available() {
        return;
    }
    for caller in [
        "void subject(struct S *s) { keep(s, \"x\"); }",
        "void subject(struct S *s) { keep(s, 0); }",
        // The function-pointer subclass: a function designator adds no
        // retention, only the overwritten path.
        "void subject(struct S *s) { set_cb(s, 0, f); }",
        // A member path below the caller's formal (rule 12t's path holder).
        "void subject(struct S *s) { keep(s->self, 0); }",
    ] {
        let source = format!("{KEEP}{SET}{caller}");
        let run = run_function(&source, "subject");
        assert!(run.safe(), "{caller}: {run:?}");
    }
}

#[test]
fn a_caller_that_cannot_discharge_stays_not_safe() {
    if !clang_available() {
        return;
    }
    // Its own formal retained by its own formal's path: the record outlives
    // its frame (no retention is forwarded into its own summary).
    let source = format!("{KEEP}void subject(struct S *s, void *q) {{ keep(s, q); }}");
    let run = run_function(&source, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(run.has("retention-undecided"), "{run:?}");
    // A tracked object released while the holder keeps it.
    let source = format!(
        "{KEEP}void subject(struct S *s) {{ void *q = q_alloc(); if (q == 0) return; keep(s, q); q_free(q); }}"
    );
    let run = run_function(&source, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(run.has("retention-released-while-held"), "{run:?}");
    // A holder that is not the caller's own formal's path: the overwritten
    // member may be the caller's owning field, whatever value was stored.
    for caller in [
        "void subject(void) { struct S *s = q_alloc(); if (s == 0) return; keep(s, \"x\"); q_free(s); }",
        "void subject(void) { struct S *s = q_alloc(); if (s == 0) return; set_cb(s, 0, f); q_free(s); }",
        // The formal is rebound: its path is not the caller's slot.
        "void subject(struct S *s, struct S *t) { s = t; keep(s, 0); }",
    ] {
        let source = format!("{KEEP}{SET}{caller}");
        let run = run_function(&source, "subject");
        assert!(!run.safe(), "{caller}: {run:?}");
        assert!(run.has("retention-undecided"), "{caller}: {run:?}");
    }
}

#[test]
fn a_body_whose_stores_are_all_rule_10v_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    // Rule 10v's gate is unchanged for a body with no rule-70 store when the
    // caller passes a formal pointer (not `&local` of an automatic aggregate).
    let source = "void init(struct S *s) { s->p = 0; s->a = 0; }\n\
                  void subject(struct S *s) { init(s); }";
    let run = run_function(source, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(
        run.refused("call to uncontracted function `init`"),
        "{run:?}"
    );
}

// ---------------------------------------------------------------------------
// Unrebound local formal aliases and object-pointer casts (rule 70 extended)
// ---------------------------------------------------------------------------

const KEEP_ALIAS: &str =
    "void keep_alias(struct S *s, void *q) { void *alias = q; s->p = alias; }\n";
const KEEP_CAST: &str = "void keep_cast(struct S *s, struct I *q) { s->p = (void *) q; }\n";
const KEEP_ALIAS_CAST: &str = "void keep_alias_cast(struct S *s, struct I *q) { struct I *alias = q; s->p = (void *) alias; }\n";

#[test]
fn unrebound_local_alias_and_object_pointer_casts_are_read_as_retention() {
    if !clang_available() {
        return;
    }
    for body in [
        // Unrebound local alias of a formal (`W43-INDEX-TRAVERSAL-FORMAL-COPY`).
        "void subject(struct S *s, void *q) { void *alias = q; s->p = alias; }",
        // Transitive unrebound local alias chain.
        "void subject(struct S *s, void *q) { void *a = q; void *b = a; s->p = b; }",
        // Explicit object-pointer casts of a formal (`struct I *` -> `void *`, `void *` -> `struct C *`).
        "void subject(struct S *s, struct I *q) { s->p = (void *) q; }",
        "void subject(struct C *c, void *q) { c->next = (struct C *) q; }",
        // Implicit object-pointer conversion (`struct I *` -> `void *`).
        "void subject(struct S *s, struct I *q) { s->p = q; }",
        // Object-pointer cast of an unrebound local alias of a formal.
        "void subject(struct S *s, struct I *q) { struct I *alias = q; s->p = (void *) alias; }",
        "void subject(struct C *c, void *q) { void *alias = q; c->next = (struct C *) alias; }",
    ] {
        let run = run(body);
        assert!(run.safe(), "{body}: {run:?}");
    }
}

/// A copy is left unbound only when it is the local's one write: a null on
/// another path must not be forgotten, and the plain read stays admitted.
#[test]
fn a_retained_copy_never_forgets_a_null() {
    if !clang_available() {
        return;
    }
    for body in [
        "int subject(struct S *s, struct C *q, int f) { struct C *p = 0; if (f) p = q; \
         s->p = q; return p->n; }",
        "int subject(struct S *s, struct C *q, int f) { struct C *a = q; struct C *p = 0; \
         if (f) p = a; s->p = a; return p->n; }",
        "int subject(struct S *s, struct C *q, int f) { struct C *p = q; if (f) p = 0; \
         s->p = q; return p->n; }",
    ] {
        let run = run(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
    let read =
        run("int subject(struct S *s, struct C *q) { struct C *p = q; s->p = p; return p->n; }");
    assert!(read.safe(), "{read:?}");
}

#[test]
fn local_alias_and_cast_retention_summaries_discharge_and_refuse_releasing_callers() {
    if !clang_available() {
        return;
    }
    // Callers handing a static or null value to their own formal's path discharge.
    for caller in [
        "void subject(struct S *s) { keep_alias(s, \"x\"); }",
        "void subject(struct S *s) { keep_alias(s, 0); }",
        "void subject(struct S *s) { keep_cast(s, 0); }",
        "void subject(struct S *s) { keep_alias_cast(s, 0); }",
    ] {
        let source = format!("{KEEP_ALIAS}{KEEP_CAST}{KEEP_ALIAS_CAST}{caller}");
        let run = run_function(&source, "subject");
        assert!(run.safe(), "{caller}: {run:?}");
    }
    // Releasing-caller counterexample: a tracked object released while the
    // holder retains it through the alias or cast summary must be refused.
    for caller in [
        "void subject(struct S *s) { void *q = q_alloc(); if (q == 0) return; keep_alias(s, q); q_free(q); }",
        "void subject(struct S *s) { struct I *q = q_alloc(); if (q == 0) return; keep_cast(s, q); q_free(q); }",
        "void subject(struct S *s) { struct I *q = q_alloc(); if (q == 0) return; keep_alias_cast(s, q); q_free(q); }",
    ] {
        let source = format!("{KEEP_ALIAS}{KEEP_CAST}{KEEP_ALIAS_CAST}{caller}");
        let run = run_function(&source, "subject");
        assert!(!run.safe(), "{caller}: {run:?}");
        assert!(
            run.has("retention-released-while-held"),
            "{caller}: {run:?}"
        );
    }
}

#[test]
fn rebound_alias_non_formal_local_and_integer_casts_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        // Rebound local alias (overwritten before store).
        "void subject(struct S *s, void *q, void *r) { void *alias = q; alias = r; s->p = alias; }",
        "void subject(struct S *s, void *q) { void *alias = q; alias = 0; s->p = alias; }",
        // Uninitialized local assigned later (not an unrebound initializer alias).
        "void subject(struct S *s, void *q) { void *alias; alias = q; s->p = alias; }",
        // Address-taken local alias.
        "void subject(struct S *s, void *q) { void *alias = q; void **a = &alias; s->p = alias; q_observe(a); }",
        // Underlying formal rebound after alias initialization.
        "void subject(struct S *s, void *q, void *r) { void *alias = q; q = r; s->p = alias; }",
        // Local holding body's own allocation, used after store.
        "void subject(struct S *s) { void *alias = q_alloc(); s->p = (void *) alias; q_free(alias); }",
        // Body takes custody of the retained formal or its alias.
        "void subject(struct S *s, void *q) { void *alias = q; s->p = alias; q_free(q); }",
        "void subject(struct S *s, void *q) { void *alias = q; s->p = alias; q_free(alias); }",
        // Pointer-to-integer-to-pointer cast (LLP64-safe `__SIZE_TYPE__`).
        "void subject(struct S *s, void *q) { s->p = (void *)(__SIZE_TYPE__) q; }",
        "void subject(struct S *s, __SIZE_TYPE__ n) { s->p = (void *) n; }",
        // Cast of a function pointer to `void *` is not an object-pointer cast.
        "void subject(struct S *s, void (*cb)(void)) { s->p = (void *) cb; }",
        // Cast of the destination's own root formal.
        "void subject(struct S *s) { struct S *alias = s; s->p = (void *) alias; }",
    ] {
        let run = run(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Card R134-4 (rule 116): neutral struct initialiser summaries
// ---------------------------------------------------------------------------

// Reduced from `src/flb_json.c:110-139` (`flb_json_yyjson_init_alc`):
// `__SIZE_TYPE__` keeps the fixture LLP64-clean on Windows.
const ALC_INIT: &str = "\
typedef __SIZE_TYPE__ q_size_t;\n\
struct Alc {\n\
    void *(*malloc_fn)(void *ctx, q_size_t size);\n\
    void *(*realloc_fn)(void *ctx, void *ptr, q_size_t old_size, q_size_t size);\n\
    void (*free_fn)(void *ctx, void *ptr);\n\
    void *ctx;\n\
    const char *tag;\n\
};\n\
static void *alc_malloc(void *ctx, q_size_t size) { (void)ctx; (void)size; return q_alloc(); }\n\
static void *alc_realloc(void *ctx, void *ptr, q_size_t old_size, q_size_t size) { (void)ctx; (void)old_size; (void)size; return ptr; }\n\
static void alc_free(void *ctx, void *ptr) { (void)ctx; q_free(ptr); }\n\
static void init_alc(struct Alc *allocator) {\n\
    allocator->malloc_fn = alc_malloc;\n\
    allocator->realloc_fn = alc_realloc;\n\
    allocator->free_fn = alc_free;\n\
    allocator->ctx = 0;\n\
    allocator->tag = \"flb\";\n\
}\n";

#[test]
fn rule_116_neutral_struct_init_admits_untracked_local_aggregate_callers() {
    if !clang_available() {
        return;
    }
    for caller in [
        // Reduced from `flb_json_tree_read` / `render_*_document_yyjson`:
        // `&allocator` of a local stack struct, then borrowed by another call.
        "void subject(void) { struct Alc allocator; init_alc(&allocator); q_observe(&allocator); }",
        // Caller also owns an unrelated heap resource and frees it cleanly.
        "void subject(void) { struct Alc allocator; void *p = q_alloc(); init_alc(&allocator); q_free(p); }",
    ] {
        let source = format!("{ALC_INIT}{caller}");
        let run = run_function(&source, "subject");
        assert!(run.safe(), "{caller}: {run:?}");
    }
    // Nested member neutral store + scalar store + frame-local record store.
    let nested = "\
void init_nested(struct S *s) { struct I tmp; tmp.p = 0; s->p = 0; s->in.p = 0; s->cb = f; s->a = 1; }\n\
void subject(void) { struct S local; init_nested(&local); q_observe(&local); }";
    let run = run_function(nested, "subject");
    assert!(run.safe(), "{run:?}");
}

#[test]
fn rule_116_neutral_struct_init_refuses_tracked_owners_formals_globals_and_custody_locals() {
    if !clang_available() {
        return;
    }
    // Caller passes a tracked owner (`q_alloc()`): must stay refused.
    let tracked = format!(
        "{ALC_INIT}void subject(void) {{ struct Alc *a = q_alloc(); if (a == 0) return; init_alc(a); q_free(a); }}"
    );
    let run = run_function(&tracked, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(
        run.refused("call to uncontracted function `init_alc`"),
        "{run:?}"
    );

    // Caller passes a formal pointer: must stay refused.
    let formal = format!("{ALC_INIT}void subject(struct Alc *a) {{ init_alc(a); }}");
    let run = run_function(&formal, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(
        run.refused("call to uncontracted function `init_alc`"),
        "{run:?}"
    );

    // Caller passes `&global` (file-scope object): must stay refused.
    let global = format!("{ALC_INIT}struct Alc g_alc;\nvoid subject(void) {{ init_alc(&g_alc); }}");
    let run = run_function(&global, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(
        run.refused("call to uncontracted function `init_alc`"),
        "{run:?}"
    );

    // Caller passes `&static_local` (static storage duration): must stay refused.
    let static_local =
        format!("{ALC_INIT}void subject(void) {{ static struct Alc a; init_alc(&a); }}");
    let run = run_function(&static_local, "subject");
    assert!(!run.safe(), "{run:?}");
    assert!(
        run.refused("call to uncontracted function `init_alc`"),
        "{run:?}"
    );

    // Caller passes `&local` whose member already holds tracked custody: must stay refused.
    let member_custody = "\
void init_s(struct S *s) { s->p = 0; }\n\
void subject(void) { struct S local; local.p = q_alloc(); init_s(&local); q_free(local.p); }";
    let run = run_function(member_custody, "subject");
    assert!(!run.safe(), "{run:?}");

    // Callee writes a non-constant neutral (`self-address` / `interior-address`):
    // rule 116 withholds the summary, so even `&local` stays refused.
    for non_const_callee in [
        "void init_self(struct S *s) { s->self = s; }\nvoid subject(void) { struct S local; init_self(&local); }",
        "void init_rebound(struct S *s, struct S *t) { s = t; s->p = 0; }\nvoid subject(void) { struct S a; struct S b; init_rebound(&a, &b); }",
        "void init_release(struct S *s, void *x) { s->p = 0; q_free(x); }\nvoid subject(void) { struct S local; void *p = q_alloc(); init_release(&local, p); }",
    ] {
        let run = run_function(non_const_callee, "subject");
        assert!(!run.safe(), "{non_const_callee}: {run:?}");
    }
}
