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

// ---------------------------------------------------------------------------
// Card CG10-MEMBER-STORE-RETAINED-BY: unrebound local formal aliases and
// object-pointer-to-object-pointer conversions
// ---------------------------------------------------------------------------

const KEEP_ALIAS: &str = "\
struct Tag { int id; };\n\
void keep_alias(struct S *s, void *q) { void *alias = q; s->p = alias; }\n\
void keep_chain(struct S *s, struct Tag *q) { struct Tag *a = q; void *b = a; s->p = b; }\n\
void keep_cast(struct S *s, struct Tag *q) { s->p = q; }\n";

#[test]
fn local_alias_and_object_pointer_cast_of_formal_are_read_as_retention() {
    if !clang_available() {
        return;
    }
    for body in [
        // Unrebound local alias of a formal stored into a formal's member.
        "void subject(struct S *s, void *q) { void *alias = q; s->p = alias; }",
        "void subject(struct S *s, void *q) { void *alias = q; s->in.p = alias; }",
        // Two-hop unrebound local alias chain.
        "void subject(struct S *s, void *q) { void *a = q; void *b = a; s->p = b; }",
        // Object-pointer-to-object-pointer implicit/explicit BitCast (`struct T *` -> `void *`).
        "struct T { int x; }; void subject(struct S *s, struct T *q) { s->p = q; }",
        "struct T { int x; }; void subject(struct S *s, struct T *q) { s->p = (void *)q; }",
        "struct T { int x; }; void subject(struct S *s, struct T *q) { struct T *a = q; s->p = a; }",
    ] {
        let run = run(body);
        assert!(run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn local_alias_retention_summary_enforces_caller_obligations() {
    if !clang_available() {
        return;
    }
    // Static / null actuals at the caller's own formal path discharge (`Safe`).
    for caller in [
        "void subject(struct S *s) { keep_alias(s, \"tag\"); }",
        "void subject(struct S *s) { keep_alias(s, 0); }",
        "void subject(struct S *s) { keep_chain(s, 0); }",
        "void subject(struct S *s) { keep_cast(s, 0); }",
    ] {
        let source = format!("{KEEP_ALIAS}{caller}");
        let run = run_function(&source, "subject");
        assert!(run.safe(), "{caller}: {run:?}");
    }
    // Caller's own formal retained via local-alias setter outlives the frame.
    let undecided =
        format!("{KEEP_ALIAS}void subject(struct S *s, void *q) {{ keep_alias(s, q); }}");
    let run = run_function(&undecided, "subject");
    assert!(!run.safe() && run.has("retention-undecided"), "{run:?}");

    // Caller releases a tracked object while the holder keeps it.
    let released = format!(
        "{KEEP_ALIAS}void subject(struct S *s) {{ void *q = q_alloc(); if (q == 0) return; keep_alias(s, q); q_free(q); }}"
    );
    let run = run_function(&released, "subject");
    assert!(
        !run.safe() && run.has("retention-released-while-held"),
        "{run:?}"
    );

    // Caller's tracked allocation as holder stays refused (`retention-undecided`).
    let tracked_holder = format!(
        "{KEEP_ALIAS}void subject(void) {{ struct S *s = q_alloc(); if (s == 0) return; keep_alias(s, \"x\"); q_free(s); }}"
    );
    let run = run_function(&tracked_holder, "subject");
    assert!(!run.safe() && run.has("retention-undecided"), "{run:?}");
}

#[test]
fn local_alias_retention_negative_controls_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        // Rebound local alias or address-taken local alias.
        "void subject(struct S *s, void *q) { void *a = q; a = 0; s->p = a; }",
        "void subject(struct S *s, void *q) { void *a = q; void **pa = &a; s->p = a; q_observe(pa); }",
        // Rebound source formal.
        "void subject(struct S *s, void *q) { void *a = q; q = 0; s->p = a; }",
        // Static local variable (not automatic).
        "void subject(struct S *s) { static void *a = 0; s->p = a; }",
        // Local alias of the holder root itself (`s`) is not a distinct formal.
        "void subject(struct S *s) { struct S *a = s; s->p = a; }",
        // Body releases the aliased formal (takes custody).
        "void subject(struct S *s, void *q) { void *a = q; s->p = a; q_free(a); }",
        // Owned local stored without hand-off (used after store).
        "void subject(struct S *s) { void *a = q_alloc(); s->p = a; q_free(a); }",
        // Integer-to-pointer cast into local alias.
        "void subject(struct S *s, __SIZE_TYPE__ n) { void *a = (void *)n; s->p = a; }",
        // Rule 74a: formal stored into tracked result (`pmi->member = member; return pmi;`).
        "struct Pmi { void *member; }; struct Pmi *subject(void *member) { struct Pmi *pmi = q_alloc(); if (pmi == 0) return 0; pmi->member = member; return pmi; }",
        // Rule 71b: object pointer stored into function-pointer member (`cio_set_log_callback`).
        "struct Cio { struct { int (*log_cb)(struct Cio *, int); } options; }; void subject(struct Cio *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }",
    ] {
        let run = run(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}
