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

//! Card **DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE** (gateway rules 10e
//! and 38c amended): a declared counter or protocol cell written through its
//! record converted to another type, or through a union member that shares its
//! storage.
//!
//! At the base `int *u = (int *) t; *u = 5;` and `t->raw = 5` beside the
//! counter in a union were `Safe`.

#[path = "support/decision_vectors.rs"]
mod decision_vectors;
#[path = "support/declared_member.rs"]
mod declared_member;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use declared_member::{CONTRACTS, clang_available, expect, expect_all, outcome};

const VIEW: &str = " seen as ";
const CELL: &str = "(descriptor-cell-undecided)";
const UNION: &str = "writes a union that holds a counter";
const SHARED: &str = "(a union shares its storage)";

/// Bodies that write through, or do not read, a view.
const BODIES: &str = "\
static void x_set(int *u) { *u = 5; } static void x_raw(void *u) { *(int *) u = 5; } \
static void x_drop(void *u) { x_free(u); }";

#[test]
fn a_kept_view_of_a_counter_is_undecided() {
    expect_all(
        &[
            "int *u = (int *) t; *u = 5;",
            "int *u; u = (int *) t; *u = 5;",
            "int *u = (int *) (void *) (t); *u = 5;",
            "*(int *) t = 5;",
            "((int *) t)[0] = 5;",
            "(*(int *) t)++;",
            "((struct x_plain *) t)->off = 5;",
            "struct x_plain *u = (struct x_plain *) t; u->off = 5;",
            "*(struct x_plain *) t = *r;",
            "void *u = t; *(int *) u = 5;",
            "void *u = t; x_fill(u, 0, sizeof(*t));",
        ],
        "Unknown",
        VIEW,
    );
    // Card DECLARED-MEMBER-READING-VIEW: a local `const` pointer conversion
    // that never casts away `const` or escapes stays admitted (`Safe`).
    expect_all(&["const void *u = t; k = *(const int *) u;"], "Safe", "");
    expect_all(
        &[
            "int *u = (int *) (t + 1); u[-2] = 5;",
            "int *u = k ? (int *) t : &r->off; *u = 5;",
            "int *u = (int *) (k ? t : o); *u = 5;",
            "int *u = (k++, (int *) t); *u = 5;",
            "int *u = (int *) &h->in; *u = 5;",
            "int *u = (int *) h->sub; *u = 5;",
            "int *u = (int *) h->task; *u = 5;",
            "char *u = (char *) h; u[8] = 5;",
            "unsigned long long u = (unsigned long long) t; *(int *) u = 5;",
            "struct x_hold *u = (struct x_hold *) t; u->in.other = 5;",
            "k = ((int *) t)[*(int *) t = 5];",
            "k = q->n[(unsigned long long) t];",
            "t->users++; *(int *) t = 0;",
        ],
        "Unknown",
        VIEW,
    );
}

#[test]
fn a_kept_view_of_a_cell_is_undecided() {
    expect_all(
        &[
            "char *u = (char *) p; u[8] = 1;",
            "int *u = (int *) p; u[2] = 1;",
            "void *u = p; ((int *) u)[2] = 1;",
            "((struct x_plain *) p)->off = 5;",
            "int *u = (int *) &c->ch; u[2] = 1;",
            "int *u = (int *) c->cp; u[2] = 1;",
            "int *u = (int *) c; u[2] = 1;",
        ],
        "Unknown",
        VIEW,
    );
}

/// The body the converted pointer is handed to, or returned from.
#[test]
fn a_view_that_leaves_the_expression_is_undecided() {
    expect(
        [
            "int w(struct x_task *t) { x_set((int *) t); return 0; }",
            "int w(struct x_task *t) { x_raw(t); return 0; }",
            "int w(struct x_chan *t) { x_raw(t); return 0; }",
            "void *w(struct x_task *t) { return t; }",
            "static int *x_as(struct x_task *t) { return (int *) t; } \
             int w(struct x_task *t) { t->users++; x_as(t); t->users--; return 0; }",
        ]
        .into_iter()
        .map(|source| format!("{BODIES} {source}")),
        "Unknown",
        VIEW,
    );
}

#[test]
fn a_view_that_is_accounted_for_keeps_its_answer() {
    expect_all(
        &[
            // Discarded, compared, or read where it stands.
            "(void) t;",
            "if ((void *) t == (void *) h) k = 1;",
            "if ((void *) t != 0) k = 1;",
            // The same record, and a record with no declared member.
            "struct x_task *s = (struct x_task *) (void *) t; k = s->other;",
            "struct x_task *s = (struct x_task *) t; k = s->other;",
            "int *u = (int *) r; *u = 5;",
            "void *u = r; if (u != 0) k = 1;",
            "x_read((char *) &h->n);",
            // The callee's declaration settles it.
            "x_read((void *) t);",
            "x_keep((char *) t);",
            "x_free((void *) t);",
        ],
        "Safe",
        "",
    );
    // A read through the view is not decided for another reason, or decided;
    // it is never this one.
    if !clang_available() {
        return;
    }
    for statement in [
        "k = *(int *) t;",
        "k = ((int *) t)[1];",
        "k = ((struct x_plain *) t)->off;",
        "k = ((struct x_hold *) t)->in.other;",
    ] {
        let source = declared_member::body(statement);
        let keys = outcome(&source).1;
        assert!(
            !keys.iter().any(|key| key.contains(VIEW)),
            "{source}: {keys:?}"
        );
    }
}

/// `record` in place of `x_un`, whose counter or guard shares a union.
fn beside(record: &str, statement: &str) -> String {
    format!("{record} int w(struct x_un *u, struct x_un *v, int k) {{ {statement} return 0; }}")
}

const COUNTED: &str =
    "struct x_un { union { int users; int raw; char bytes[4]; struct x_plain in; }; int z; };";
const NAMED: &str = "struct x_un { union { struct x_task t; int raw; } in; int z; };";
const GUARDED: &str = "struct x_un { union { struct x_chan ch; int raw[4]; } in; int z; };";

#[test]
fn a_store_beside_a_declared_union_member_is_undecided() {
    let rows = |record: &'static str, statements: &'static [&'static str]| {
        statements
            .iter()
            .map(move |statement| beside(record, statement))
    };
    expect(
        rows(
            COUNTED,
            &[
                "u->raw = 5;",
                "u->raw++;",
                "u->raw += k;",
                "(*u).raw = 5;",
                "(u)->raw = 5;",
                "u[k].raw = 5;",
                "u->bytes[0] = 5;",
                "u->in.off = 5;",
                "u->in = v->in;",
            ],
        )
        .chain(rows(NAMED, &["u->in.raw = 5;"])),
        "Unknown",
        UNION,
    );
    expect(
        rows(
            COUNTED,
            &["int *a = &u->raw; *a = 5;", "char *a = u->bytes; *a = 5;"],
        ),
        "Unknown",
        "is kept or handed on",
    );
    expect(
        rows(
            COUNTED,
            &[
                "x_fill(&u->raw, 0, sizeof(int));",
                "x_fill(u->bytes, 0, 4);",
            ],
        ),
        "Unknown",
        "a counter may be written through argument 1 of",
    );
    expect(rows(GUARDED, &["u->in.raw[2] = 1;"]), "Unknown", SHARED);
    expect(
        ["v->raw = 1;", "(*v).raw = 1;", "v->raw++;"]
            .into_iter()
            .map(|statement| format!("int w(struct x_port *v) {{ {statement} return 0; }}")),
        "Unknown",
        SHARED,
    );
    // The member of an unnamed member is named through its record.
    expect(
        ["int w(struct x_port *v) { (*v).live = 1; return 0; }".to_owned()],
        "Unknown",
        CELL,
    );
    expect(
        rows(COUNTED, &["k = u->raw;", "k = u->bytes[0];", "u->z = 5;"])
            .chain(rows(NAMED, &["u->z = 5;", "k = u->in.raw;"]))
            .chain(rows(
                "struct x_un { union { int a; int raw; }; int users; };",
                &["u->raw = 5;"],
            )),
        "Safe",
        "",
    );
}

/// `QCore.DeclaredMemberView.sharedStore` over the shared layouts.
#[test]
fn the_shared_union_vectors_hold() {
    if !clang_available() {
        return;
    }
    let vectors = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/declared_member_view.vectors.json"
    ));
    vectors.assert_table(
        "shared",
        |row| {
            let (record, place) = match row.str("store") {
                "besideInStruct" => ("struct x_un { int users; int raw; };", "raw"),
                "besideInUnion" => ("struct x_un { union { int users; int raw; }; };", "raw"),
                "insideUnionPeer" => (
                    "struct x_un { union { int users; struct { int a; int raw; } in; }; };",
                    "in.raw",
                ),
                "peerHoldsIt" => (
                    "struct x_un { union { int raw; struct { int users; } in; }; };",
                    "raw",
                ),
                "afterTheUnion" => (
                    "struct x_un { union { int users; int b; }; int raw; };",
                    "raw",
                ),
                "plainUnion" => ("struct x_un { union { int a; int raw; }; };", "raw"),
                other => panic!("unknown store `{other}`"),
            };
            let source = beside(record, &format!("u->{place} = 5;"));
            match outcome(&source).0 {
                "Safe" => false,
                "Unknown" => true,
                other => panic!("{source}: {other}"),
            }
        },
        decision_vectors::VectorRow::expected_bool,
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("declared_member.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "declared_member_view",
        "w",
        "declared_member",
        &contracts_sha,
        &[
            (
                "a_kept_view_of_a_counter_is_undecided",
                a_kept_view_of_a_counter_is_undecided,
            ),
            (
                "a_kept_view_of_a_cell_is_undecided",
                a_kept_view_of_a_cell_is_undecided,
            ),
            (
                "a_view_that_leaves_the_expression_is_undecided",
                a_view_that_leaves_the_expression_is_undecided,
            ),
            (
                "a_view_that_is_accounted_for_keeps_its_answer",
                a_view_that_is_accounted_for_keeps_its_answer,
            ),
            (
                "a_store_beside_a_declared_union_member_is_undecided",
                a_store_beside_a_declared_union_member_is_undecided,
            ),
        ],
    );
    assert_eq!(session.len(), 77);
    session.verify_or_emit(include_str!("locks/declared_member_view.verdicts.lock"));
}

/// Card **DECLARED-MEMBER-READING-VIEW**: a local `const` pointer conversion
/// that never casts away `const` or escapes, and a converted pointer handed to
/// a strictly read-only body in the unit, stay admitted (`Safe`).
#[test]
fn a_readonly_const_local_or_in_unit_callee_stays_admitted() {
    expect_all(
        &[
            "const void *u = t; k = *(const int *) u;",
            "const void *u; u = t; k = *(const int *) u;",
            "const void *u = t; const struct x_task *s = (const struct x_task *) u; k = s->other;",
            "const void *u = t; x_read(u);",
            "const void *u = t; if (u != 0) k = 1;",
            "const void *u = t; (void) u;",
            "const void *u = p; k = ((const struct x_chan *) u)->other;",
            "const void *u = t; const void *v = u; k = *(const int *) v;",
        ],
        "Safe",
        "",
    );
    expect(
        [
            // Comparator taking `const void *` with its body in the unit (counter).
            "static int x_cmp(const void *a, const void *b) { \
             const struct x_task *ta = (const struct x_task *) a; \
             const struct x_task *tb = (const struct x_task *) b; \
             return ta->other - tb->other; } \
             int w(struct x_task *t, struct x_task *o) { return x_cmp(t, o); }",
            // Comparator taking `const void *` with its body in the unit (cell).
            "static int x_cmp_chan(const void *a) { \
             const struct x_chan *ca = (const struct x_chan *) a; \
             return ca->other; } \
             int w(struct x_chan *p) { return x_cmp_chan(p); }",
            // Chained in-unit read-only helpers.
            "static int x_cmp_inner(const void *a) { return ((const struct x_task *) a)->other; } \
             static int x_cmp_outer(const void *a) { return x_cmp_inner(a); } \
             int w(struct x_task *t) { return x_cmp_outer(t); }",
            // In-unit read-only helper delegating to a modeled `const` callee.
            "static void x_in_read(const void *a) { x_read(a); } \
             int w(struct x_task *t) { x_in_read(t); return 0; }",
            // In-unit helper taking non-const `void *` that only reads through `const`.
            "static int x_peek_raw(void *a) { return *(const int *) a; } \
             int w(struct x_task *t) { return x_peek_raw(t); }",
        ]
        .into_iter()
        .map(str::to_owned),
        "Safe",
        "",
    );
}

/// Card **DECLARED-MEMBER-READING-VIEW** fail-closed controls: casting away
/// `const`, storing into an escaping field, passing to an unmodeled or
/// non-`const` callee, or calling a mutating/casting-away-`const` body MUST
/// stay `Unknown`.
#[test]
fn a_mutating_or_escaping_reading_view_stays_refused() {
    expect_all(
        &[
            "const void *u = t; int *m = (int *) u; *m = 5;",
            "const void *u = t; k = *(int *) u;",
            "const void *u = t; unsigned long long a = (unsigned long long) u; (void) a;",
            "const void *u = t; x_look((void *) u);",
            "const void *u = t; const void **pp = &u; (void) pp;",
            "static const void *u; u = t; k = *(const int *) u;",
            "const void *u; void *bad = (void *) (u = t); (void) bad;",
            "void *u = t; k = *(const int *) u;",
        ],
        "Unknown",
        VIEW,
    );
    expect(
        [
            // Unmodeled external callee taking `const void *`.
            "void x_unmodeled(const void *p); \
             int w(struct x_task *t) { const void *u = t; x_unmodeled(u); return 0; }",
            // Returning a `const` local escapes the view.
            "const void *w(struct x_task *t) { const void *u = t; return u; }",
            // Storing into an opaque struct field escapes.
            "struct x_queue { const void *opaque; }; \
             int w(struct x_queue *q, struct x_task *t) { q->opaque = t; return 0; }",
            "struct x_queue { const void *opaque; }; \
             int w(struct x_queue *q, struct x_task *t) { const void *u = t; q->opaque = u; return 0; }",
            // In-unit comparator that casts away `const` and writes.
            "static int x_bad_cmp(const void *a) { *(int *) a = 5; return 0; } \
             int w(struct x_task *t) { return x_bad_cmp(t); }",
            // In-unit comparator that casts away `const` even just to read.
            "static int x_cast_cmp(const void *a) { return *(int *) a; } \
             int w(struct x_task *t) { return x_cast_cmp(t); }",
            // In-unit comparator calling an unmodeled callee.
            "void x_unmodeled(const void *p); \
             static int x_unm_cmp(const void *a) { x_unmodeled(a); return 0; } \
             int w(struct x_task *t) { return x_unm_cmp(t); }",
            // In-unit comparator stashing the pointer into an escaping struct field.
            "struct x_queue { const void *opaque; }; \
             static void x_stash(struct x_queue *q, const void *a) { q->opaque = a; } \
             int w(struct x_queue *q, struct x_task *t) { x_stash(q, t); return 0; }",
            // Recursive in-unit helper fails closed.
            "static int x_rec(const void *a, int n) { return n > 0 ? x_rec(a, n - 1) : 0; } \
             int w(struct x_task *t) { return x_rec(t, 1); }",
        ]
        .into_iter()
        .map(str::to_owned),
        "Unknown",
        VIEW,
    );
}
