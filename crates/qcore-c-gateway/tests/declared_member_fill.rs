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

//! Card **DECLARED-MEMBER-FILLED-BY-CALLEE** (gateway rules 10e and 38c
//! amended): a declared counter or protocol cell written by a callee that is
//! handed the record as untyped memory.
//!
//! At the base `memset(t, 0, sizeof(*t))` was `Safe` under a contract that only
//! borrows `t`. The callees here have made-up names: nothing is known of them
//! but their declarations.

#[path = "support/decision_vectors.rs"]
mod decision_vectors;
#[path = "support/declared_member.rs"]
mod declared_member;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use declared_member::{CONTRACTS, clang_available, expect, expect_all, outcome};

const COUNTER: &str = "a counter may be written through argument 1 of";
const CELL: &str = "(descriptor-cell-undecided)";

#[test]
fn a_callee_that_fills_a_counter_is_undecided() {
    expect_all(
        &[
            "x_fill(&t->users, 0, sizeof(int));",
            "x_fill((char *) &t->users, 0, sizeof(int));",
            "x_fill(t, 0, sizeof(*t));",
            "x_fill((void *) t, 0, sizeof(*t));",
            "x_fill((char *) t, 0, sizeof(*t));",
            "x_fill((struct x_plain *) t, 0, sizeof(*t));",
            "x_fill((t), 0, sizeof(*t));",
            "x_fill(&t[k], 0, sizeof(*t));",
            "x_fill(t + 1, 0, sizeof(*t));",
            "x_fill((char *) t + 4, 0, 4);",
            "x_fill(k ? t : o, 0, sizeof(*t));",
            "x_fill((k++, t), 0, sizeof(*t));",
            "x_copy(t, o, sizeof(*t));",
            "x_fill(h, 0, sizeof(*h));",
            "x_fill(&h->in, 0, sizeof(h->in));",
            "x_fill(h->task, 0, sizeof(*h->task));",
            "x_fill(h->sub, 0, sizeof(h->sub));",
            "x_fill(&h->sub[1], 0, sizeof(h->sub[1]));",
            "x_look(t);",
            "x_look(&h->in);",
            "x_init(t);",
            "if (x_fill(t, 0, sizeof(*t))) k = 1;",
            "t->users++; x_fill(t, 0, sizeof(*t));",
            "{ struct x_task s; x_peek(&s); x_fill(&s, 0, sizeof(s)); k = s.other; }",
        ],
        "Unknown",
        COUNTER,
    );
}

#[test]
fn a_callee_that_fills_a_cell_is_undecided() {
    expect_all(
        &[
            "x_fill(p, 0, sizeof(*p));",
            "x_copy(p, q, sizeof(*p));",
            "x_fill(p->n, 0, sizeof(p->n));",
            "x_fill(&p->n[1], 0, sizeof(int));",
            "x_fill(&p->on, 0, sizeof(int));",
            "x_fill(c, 0, sizeof(*c));",
            "x_fill(&c->ch, 0, sizeof(c->ch));",
            "x_fill(c->cp, 0, sizeof(*c->cp));",
            "x_look(p);",
        ],
        "Unknown",
        CELL,
    );
}

#[test]
fn a_call_that_is_accounted_for_keeps_its_answer() {
    expect_all(
        &[
            // The callee knows the record, reads it only, ends it, or states
            // what it does to the count.
            "x_peek(t);",
            "x_peek(&h->in);",
            "x_read(t);",
            "x_read(&t->users);",
            "x_read((void *) &t->users);",
            "x_read(k ? &t->users : &t->other);",
            "x_read(p->n);",
            "x_read(&p->n[1]);",
            "x_read(&c->ch.on);",
            "x_read(p);",
            "x_keep(t);",
            "x_free(t);",
            "x_free(p);",
            "struct x_task s; x_copy(&s, t, sizeof(s)); k = s.other;",
            // Another member, and a record with no declared member.
            "x_fill(&t->other, 0, sizeof(int));",
            "x_fill(&p->other, 0, sizeof(int));",
            "x_fill(&h->n, 0, sizeof(int));",
            "x_fill(r, 0, sizeof(*r));",
        ],
        "Safe",
        "",
    );
}

/// `x_chan` stands for either record: `before` runs up to the fill of `t`.
fn born(record: &str, before: &str) -> String {
    format!(
        "int w(struct {record} *o, int k) {{ {} x_free(t); return 0; }}",
        before.replace("REC", record)
    )
}

/// Whole-record initialisation of an object that was just allocated.
#[test]
fn a_newborn_object_may_be_filled() {
    for record in ["x_task", "x_chan"] {
        expect(
            [
                "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; x_fill(t, 0, sizeof(*t));",
                "struct REC *t = x_sized(sizeof(*t)); if (!t) return 1; x_fill(t, 0, sizeof(*t));",
                "struct REC *t = (struct REC *) x_new(sizeof(*t)); if (t == 0) { k = 1; return 1; } x_fill(t, 0, sizeof(*t));",
                "struct REC *t; k = 1; t = x_new(sizeof(*t)); if (t) { x_fill(t, 0, sizeof(*t)); }",
                "struct REC *t; if ((t = x_new(sizeof(*t))) != 0) x_fill(t, 0, sizeof(*t));",
                "struct REC *t; if (!(t = x_new(sizeof(*t)))) return 1; x_fill(t, 0, sizeof(*t));",
                "struct REC *t = x_new(sizeof(*t)); if (k && !t) return 1; if (!t) return 1; x_fill(t, 0, sizeof(*t));",
            ]
            .into_iter()
            .map(|before| born(record, before)),
            "Safe",
            "",
        );
        expect(
            ["struct REC s; x_fill(&s, 0, sizeof(s)); k = s.other;"]
                .into_iter()
                .map(|text| {
                    format!(
                        "int w(int k) {{ {} return k; }}",
                        text.replace("REC", record)
                    )
                }),
            "Safe",
            "",
        );
    }
    // A count copied into a new record is nobody's; a cell copied into one is
    // a second name of its descriptor.
    let copied = "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; x_copy(t, o, sizeof(*t));";
    expect([born("x_task", copied)], "Safe", "");
    expect([born("x_chan", copied)], "Unknown", CELL);
}

/// Anything between the birth and the fill that could let the name mean, or
/// share, another object.
#[test]
fn an_object_that_may_be_known_elsewhere_is_not_newborn() {
    for (record, says) in [("x_task", COUNTER), ("x_chan", CELL)] {
        let wrong = [
            // The result of a function C does not declare to be new memory.
            "struct REC *t = x_some(sizeof(*t)); if (!t) return 1; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_again(o, sizeof(*t)); if (!t) return 1; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; t = o; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; struct REC *a = t; x_fill(t, 0, sizeof(*t)); k = a->other;",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; x_read(t); x_fill(t, 0, sizeof(*t));",
            "struct REC *t = o; if (k) t = x_new(sizeof(*t)); x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); struct REC **a = &t; *a = o; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; again: x_fill(t, 0, sizeof(*t)); if (k--) goto again;",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; while (k--) { x_fill(t, 0, sizeof(*t)); t->other = 1; }",
            "struct REC *t; struct REC **a = &t; t = x_new(sizeof(*t)); if (!t) return 1; *a = o; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; x_fill(t, (x_keep(t), 0), sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; again: k--; x_fill(t, 0, sizeof(*t)); if (k) goto again;",
            "static struct REC *t; t = x_new(sizeof(*t)); if (!t) return 1; x_fill(t, 0, sizeof(*t));",
            "struct REC *t = x_new(sizeof(*t)); if (!t) return 1; if (t != o && x_fill(t, 0, sizeof(*t))) k = 1;",
        ];
        if !clang_available() {
            return;
        }
        for before in &wrong[..wrong.len() - 1] {
            let source = born(record, before);
            let (status, keys) = outcome(&source);
            assert_eq!(status, "Unknown", "{source}");
            assert!(
                keys.iter().any(|key| key.contains(says)),
                "{source}: {keys:?}"
            );
        }
        // A comparison with another pointer changes nothing.
        let source = born(record, wrong[wrong.len() - 1]);
        assert!(
            !outcome(&source).1.iter().any(|key| key.contains(says)),
            "{source}"
        );
    }
}

/// The caller of a body that fills the record.
#[test]
fn a_body_that_fills_the_record_has_no_neutral_summary() {
    expect(
        [
            "static void x_do(struct x_task *t) { x_fill(t, 0, sizeof(*t)); } \
             int w(struct x_task *t) { t->users++; x_do(t); t->users--; return 0; }"
                .to_owned(),
        ],
        "Unknown",
        "in `x_do`, a counter may be written through",
    );
}

/// `QCore.DeclaredMemberFill.isNewborn` over the shared bodies.
#[test]
fn the_shared_birth_vectors_hold() {
    if !clang_available() {
        return;
    }
    let vectors = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/declared_member_fill.vectors.json"
    ));
    vectors.assert_table(
        "birth",
        |row| {
            let make = "x_new(sizeof(*t))";
            let before = match row.str("body") {
                "formal" => "struct REC *t = o;".to_owned(),
                "allocated" => format!("struct REC *t = {make};"),
                "tested" => format!("struct REC *t = {make}; if (!t) return 1;"),
                "testedInside" => format!("struct REC *t = {make}; if (t)"),
                "assigned" => format!("struct REC *t; k = 1; t = {make}; if (!t) return 1;"),
                "declared" => "struct REC t[1];".to_owned(),
                "aliased" => format!("struct REC *a; struct REC *t = {make}; a = t;"),
                "handedOn" => format!("struct REC *t = {make}; if (!t) return 1; x_read(t);"),
                "rebound" => format!("struct REC *t = {make}; t = o;"),
                "allocatedOnOnePath" => format!("struct REC *t = o; if (k) t = {make};"),
                "reallocated" => "struct REC *t = x_again(o, sizeof(*t));".to_owned(),
                "labelled" => format!("struct REC *t = {make}; if (k) goto fill; fill:"),
                "looped" => format!("struct REC *t = {make}; while (k--)"),
                other => panic!("unknown body `{other}`"),
            };
            let source = format!(
                "int w(struct x_task *o, int k) {{ {} x_fill(t, 0, sizeof(*t)); return 0; }}",
                before.replace("REC", "x_task")
            );
            !outcome(&source).1.iter().any(|key| key.contains(COUNTER))
        },
        decision_vectors::VectorRow::expected_bool,
    );
}

/// C11 6.7p3: librdkafka declares `rd_kafka_Node_t` in two headers. Every
/// declaration of the name counts, whichever is in scope.
#[test]
fn a_typedef_declared_twice_is_read_through_every_declaration() {
    let twice = |record: &str| format!("typedef {record} x_twice; typedef {record} x_twice;");
    let filled = "int w(x_twice *r) { x_fill(r, 0, sizeof(*r)); return 0; }";
    expect(
        [format!("{} {filled}", twice("struct x_plain"))],
        "Safe",
        "",
    );
    expect(
        [
            format!("{} {filled}", twice("struct x_task")),
            format!("{} {filled}", twice("struct x_hold")),
            // Another scope gives the name another type.
            "typedef struct x_plain x_twice; int w(struct x_task *t) { \
             typedef struct x_task x_twice; x_twice *u = t; \
             x_fill(u, 0, sizeof(*u)); return 0; }"
                .to_owned(),
        ],
        "Unknown",
        "a counter may be written through argument 1 of x_fill",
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
        "declared_member_fill",
        "w",
        "declared_member",
        &contracts_sha,
        &[
            (
                "a_callee_that_fills_a_counter_is_undecided",
                a_callee_that_fills_a_counter_is_undecided,
            ),
            (
                "a_callee_that_fills_a_cell_is_undecided",
                a_callee_that_fills_a_cell_is_undecided,
            ),
            (
                "a_call_that_is_accounted_for_keeps_its_answer",
                a_call_that_is_accounted_for_keeps_its_answer,
            ),
            (
                "a_newborn_object_may_be_filled",
                a_newborn_object_may_be_filled,
            ),
            (
                "an_object_that_may_be_known_elsewhere_is_not_newborn",
                an_object_that_may_be_known_elsewhere_is_not_newborn,
            ),
            (
                "a_body_that_fills_the_record_has_no_neutral_summary",
                a_body_that_fills_the_record_has_no_neutral_summary,
            ),
            (
                "a_typedef_declared_twice_is_read_through_every_declaration",
                a_typedef_declared_twice_is_read_through_every_declaration,
            ),
        ],
    );
    assert_eq!(session.len(), 102);
    session.verify_or_emit(include_str!("locks/declared_member_fill.verdicts.lock"));
}

/// Card **DECLARED-MEMBER-FILL-EXTENT**: filling or copying into another member
/// of a record holding a declared counter or cell must be refused unless the
/// byte count is proved `<= sizeof(member)`.
#[test]
fn fill_extent_past_another_member_is_undecided() {
    expect_all(
        &[
            "x_fill(&t->other, 0, sizeof(*t));",
            "x_copy(&t->other, o, sizeof(*t));",
            "x_fill(&t->other, 0, k);",
            "x_fill(&t->other, 0, 100);",
            "x_fill(&t->other, 0, sizeof(t->other) + 1);",
            "x_fill(&t->other + 1, 0, sizeof(int));",
            "x_fill((char *) &t->other, 0, sizeof(*t));",
            "x_fill(&h->n, 0, sizeof(*h));",
            "x_fill(&h->in.other, 0, sizeof(*h));",
            "x_look(&t->other);",
        ],
        "Unknown",
        COUNTER,
    );
    expect_all(
        &[
            "x_fill(&p->other, 0, sizeof(*p));",
            "x_copy(&p->other, q, sizeof(*p));",
            "x_fill(&p->other, 0, k);",
            "x_fill(&c->other, 0, sizeof(*c));",
        ],
        "Unknown",
        CELL,
    );
    expect_all(
        &[
            "x_fill(&t->other, 0, sizeof(t->other));",
            "x_copy(&t->other, &o->other, sizeof(t->other));",
            "x_fill(&p->other, 0, sizeof(p->other));",
            "x_fill(&h->n, 0, sizeof(h->n));",
            "x_fill(&h->in.other, 0, sizeof(h->in.other));",
            "x_read(&t->other);",
        ],
        "Safe",
        "",
    );
}

/// Card **DECLARED-MEMBER-FILL-EXTENT**: regression test with `memset`,
/// `memcpy`, and `memmove` declarations (using `__SIZE_TYPE__` for LP64/LLP64
/// parity across Linux and Windows).
#[test]
fn memset_memcpy_memmove_extent_on_other_member() {
    use std::collections::BTreeMap;

    use qcore_c_gateway::legacy_c::{
        C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
        check_legacy_safety_certificate,
    };
    use qcore_contract::contract_loader::load_resource_contract_sources;

    if !clang_available() {
        return;
    }

    // Use `__SIZE_TYPE__` (not `unsigned long`) so `size_t` matches `usize` on both LP64 and LLP64.
    const DECLS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *memset(void *s, int c, size_t n); \
void *memcpy(void *d, const void *s, size_t n); \
void *memmove(void *d, const void *s, size_t n); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c);";

    const MEM_CONTRACTS: &str = "\
module contract;\n\
extern fn memset(s: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(s, nonnull); };\n\
extern fn memcpy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn memmove(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "mem_extent.qv".to_owned(),
        MEM_CONTRACTS.to_owned(),
    )]))
    .expect("mem extent contracts load");

    let run = |stmt: &str| {
        let source = format!(
            "{DECLS}\nint w(struct x_task *t, struct x_task *o, struct x_chan *p, size_t k) {{ {stmt} return 0; }}"
        );
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts,
        )
        .unwrap_or_else(|e| panic!("fixture rejected by Clang: {e:?}\n{source}"));
        match &result {
            UnrestrictedLegacyResult::Safe(cert) => {
                check_legacy_safety_certificate(cert).expect("Safe certificate rechecks");
                "Safe"
            }
            UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
            UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
        }
    };

    for refused in [
        "memset(&t->other, 0, sizeof(*t));",
        "memcpy(&t->other, o, sizeof(*t));",
        "memmove(&t->other, o, sizeof(*t));",
        "memset(&t->other, 0, k);",
        "memset(&p->other, 0, sizeof(*p));",
    ] {
        assert_eq!(run(refused), "Unknown", "must refuse: {refused}");
    }

    for safe in [
        "memset(&t->other, 0, sizeof(t->other));",
        "memcpy(&t->other, &o->other, sizeof(t->other));",
        "memmove(&t->other, &o->other, sizeof(t->other));",
        "memset(&p->other, 0, sizeof(p->other));",
    ] {
        assert_eq!(run(safe), "Safe", "must remain Safe: {safe}");
    }
}
