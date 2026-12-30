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

//! Card CG14-AGGREGATE-VALUES-AND-INITIALIZERS (rule 11f): the decision
//! tables, their exactly-when characterisations, and their mechanical binding
//! to `QCore.AggregateValue`.

use super::*;

fn class(code: &str) -> TypeClass {
    [
        TypeClass::Scalar,
        TypeClass::Pointer,
        TypeClass::CustodyFree,
        TypeClass::PointerBearing,
        TypeClass::Unread,
    ]
    .into_iter()
    .find(|class| class.code() == code)
    .unwrap_or_else(|| panic!("unknown class {code}"))
}

fn side_of(code: &str) -> Side {
    [Side::Place, Side::Local, Side::Other]
        .into_iter()
        .find(|side| side.code() == code)
        .unwrap_or_else(|| panic!("unknown side {code}"))
}

const LEAVES: [Leaf; 15] = [
    Leaf::Zero,
    Leaf::Scalar,
    Leaf::StringArray,
    Leaf::Null,
    Leaf::StringLiteral,
    Leaf::Function,
    Leaf::CustodyFreeRecord,
    Leaf::PointerBearingRecord,
    Leaf::FormalPointer,
    Leaf::LocalPointer,
    Leaf::PointerRead,
    Leaf::Address,
    Leaf::Call,
    Leaf::CompoundLiteral,
    Leaf::Other,
];

fn leaf(code: &str) -> Leaf {
    LEAVES
        .into_iter()
        .find(|leaf| leaf.code() == code)
        .unwrap_or_else(|| panic!("unknown leaf {code}"))
}

fn use_of(code: &str) -> LiteralUse {
    [
        LiteralUse::Borrowed,
        LiteralUse::CustodyTaking,
        LiteralUse::Elsewhere,
    ]
    .into_iter()
    .find(|use_| use_.code() == code)
    .unwrap_or_else(|| panic!("unknown use {code}"))
}

fn outcome(result: Result<(), Refusal>) -> String {
    result.map_or_else(|refusal| refusal.code(), |()| "admit".to_owned())
}

#[test]
fn the_copy_vectors_hold() {
    for (spelling, class_code, destination, source, decision) in COPY_VECTORS {
        assert_eq!(
            outcome(decide_copy(
                class(class_code),
                side_of(destination),
                side_of(source)
            )),
            *decision,
            "{spelling}"
        );
    }
}

/// A copy is admitted exactly for a custody-free record between two typed
/// sides (`QCore.AggregateValue.copy_admitted_exactly_when`), over every input.
#[test]
fn a_copy_is_admitted_exactly_when_custody_free_between_typed_sides() {
    for class_code in [
        "scalar",
        "pointer",
        "custody-free",
        "pointer-bearing",
        "unread",
    ] {
        for destination in ["place", "frame", "other"] {
            for source in ["place", "frame", "other"] {
                assert_eq!(
                    decide_copy(class(class_code), side_of(destination), side_of(source)).is_ok(),
                    class_code == "custody-free" && destination != "other" && source != "other",
                    "{class_code} {destination} {source}"
                );
            }
        }
    }
}

#[test]
fn the_leaf_vectors_hold_and_cover_every_leaf() {
    assert_eq!(LEAF_VECTORS.len(), LEAVES.len());
    for (code, admitted) in LEAF_VECTORS {
        assert_eq!(leaf(code).admitted(), *admitted, "{code}");
    }
}

#[test]
fn the_literal_vectors_hold() {
    for (identity_free, reads, use_, decision) in LITERAL_VECTORS {
        assert_eq!(
            outcome(decide_literal(*identity_free, *reads, use_of(use_))),
            *decision,
            "{identity_free} {reads} {use_}"
        );
    }
}

/// A literal is admitted exactly at a borrowed formal, identity-free and
/// reading nothing (`QCore.AggregateValue.literal_admitted_exactly_when`).
#[test]
fn a_literal_is_admitted_exactly_when_borrowed_identity_free_and_read_free() {
    for identity_free in [false, true] {
        for reads in [false, true] {
            for use_ in ["borrowed", "custody-taking", "elsewhere"] {
                assert_eq!(
                    decide_literal(identity_free, reads, use_of(use_)).is_ok(),
                    identity_free && !reads && use_ == "borrowed",
                    "{identity_free} {reads} {use_}"
                );
            }
        }
    }
}

/// The mechanical binding of `proof/QCore/AggregateValue.lean`: its three
/// vector tables are the Rust tables, row by row.
#[test]
fn cg14_lean_vectors_match_the_rust_tables() {
    let lean = include_str!("../../../../proof/QCore/AggregateValue.lean");
    let table = |name: &str| -> Vec<Vec<String>> {
        let start = lean
            .find(&format!("def {name}"))
            .unwrap_or_else(|| panic!("{name} in the Lean model"));
        let body = &lean[start..];
        let open = body.find(":= [").expect("a list literal") + 4;
        let close = body[open..].find("\n]").expect("the list's end") + open;
        body[open..close]
            .split("),")
            .map(|row| {
                row.trim()
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .split(',')
                    .map(|field| field.trim().trim_matches('"').to_owned())
                    .filter(|field| !field.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|row| !row.is_empty())
            .collect()
    };
    let copies = table("copyVectors");
    assert_eq!(copies.len(), COPY_VECTORS.len());
    for (row, (_, class_code, destination, source, decision)) in copies.iter().zip(COPY_VECTORS) {
        assert_eq!(
            row,
            &[
                format!(".{}", lean_name(class_code)),
                format!(".{destination}"),
                format!(".{source}"),
                (*decision).to_owned(),
            ],
            "copy row {row:?}"
        );
    }
    let leaves = table("leafVectors");
    assert_eq!(leaves.len(), LEAF_VECTORS.len());
    for (row, (code, admitted)) in leaves.iter().zip(LEAF_VECTORS) {
        assert_eq!(
            row,
            &[format!(".{}", lean_name(code)), admitted.to_string()],
            "leaf row {row:?}"
        );
    }
    let literals = table("literalVectors");
    assert_eq!(literals.len(), LITERAL_VECTORS.len());
    for (row, (identity_free, reads, use_, decision)) in literals.iter().zip(LITERAL_VECTORS) {
        assert_eq!(
            row,
            &[
                identity_free.to_string(),
                reads.to_string(),
                format!(".{}", lean_name(use_)),
                (*decision).to_owned(),
            ],
            "literal row {row:?}"
        );
    }
}

/// A Rust code (`custody-free`) as the Lean constructor (`custodyFree`).
fn lean_name(code: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in code.chars() {
        if c == '-' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn string_literal_lengths_decode_or_decline() {
    assert_eq!(decoded_length("\"abc\""), Some(3));
    assert_eq!(decoded_length("\"a\\nb\""), Some(3));
    assert_eq!(decoded_length("\"\\x41\\0\""), Some(2));
    assert_eq!(decoded_length("\"\""), Some(0));
    assert_eq!(decoded_length("\"\\101\""), None);
    assert_eq!(decoded_length("L\"abc\""), None);
    let extent = |array_bytes, literal_bytes| StringExtent {
        array_bytes,
        literal_bytes,
    };
    assert_eq!(extent(4, Some(3)).terminated(), Some(true));
    assert_eq!(extent(3, Some(3)).terminated(), Some(false));
    assert_eq!(extent(8, None).terminated(), None);
}

/// Collect `AggregateFacts` and parameter types of `probe` from Clang's AST.
fn probe_pointees(source: &str) -> Option<BTreeMap<String, Option<ClangPointee>>> {
    if crate::clang_command().is_err() {
        assert!(
            std::env::var_os("QCORE_CLANG").is_none(),
            "explicit QCORE_CLANG configuration is invalid"
        );
        return None;
    }
    let ast = crate::typed_c_ast::translation_unit_ast(
        source,
        &crate::legacy_c::C11TranslationUnit::default(),
    )
    .unwrap_or_else(|error| panic!("Clang rejected fixture: {error}\n{source}"));
    let mut facts = AggregateFacts::default();
    AggregateFacts::collect(&ast, &mut facts);
    let probe = children(&ast)
        .iter()
        .find(|node| kind(node) == "FunctionDecl" && node["name"].as_str() == Some("probe"))
        .expect("missing function `probe`");
    let mut out = BTreeMap::new();
    for child in children(probe) {
        if kind(child) == "ParmVarDecl"
            && let Some(name) = child["name"].as_str()
        {
            out.insert(name.to_owned(), facts.pointed_record(&child["type"]));
        }
    }
    Some(out)
}

/// Card **MAY-ALIAS-REPEATED-TYPEDEF-UNREAD**: repeated forward typedefs of
/// one record resolve to that record (equal to `struct TAG *` and distinct
/// from other records), not `Unread`.
#[test]
fn repeated_forward_typedef_resolves_to_its_record() {
    let Some(pointees) = probe_pointees(
        "\
typedef struct s S;
typedef struct s S;
struct s { int n; };
typedef struct s S3;
typedef struct s S3;
typedef struct s S3;
typedef S AliasS;
typedef union u U;
typedef union u U;
union u { int n; };
struct t { int m; };
void probe(S *p, struct s *q, S3 *r, AliasS *a, U *u, union u *u2, struct t *t) {}
",
    ) else {
        return;
    };
    let s = pointees["p"].clone().expect("S * is a record pointer");
    assert!(matches!(s, ClangPointee::Record(_)), "S * was {s:?}");
    assert_eq!(pointees["q"].as_ref(), Some(&s));
    assert_eq!(pointees["r"].as_ref(), Some(&s));
    assert_eq!(pointees["a"].as_ref(), Some(&s));
    let u = pointees["u"].clone().expect("U * is a record pointer");
    assert!(matches!(u, ClangPointee::Record(_)), "U * was {u:?}");
    assert_eq!(pointees["u2"].as_ref(), Some(&u));
    let t = pointees["t"]
        .clone()
        .expect("struct t * is a record pointer");
    assert!(matches!(t, ClangPointee::Record(_)), "struct t * was {t:?}");
    assert_ne!(s, t);
    assert_ne!(s, u);
    assert_ne!(u, t);
}

/// Card **MAY-ALIAS-REPEATED-TYPEDEF-UNREAD**: opaque struct/union typedefs
/// retain their tag so equal tags resolve to one record and different tags
/// resolve to two distinct records.
#[test]
fn opaque_typedefs_keep_their_tags_and_distinguish_different_tags() {
    let Some(pointees) = probe_pointees(
        "\
typedef struct a A;
typedef struct a A2;
typedef struct a AR;
typedef struct a AR;
typedef A A3;
typedef const struct a CA;
typedef struct b B;
typedef union ua UA;
typedef union ub UB;
struct defined { int n; };
void probe(A *a, A2 *a2, AR *ar, A3 *a3, CA *ca, struct a *sa, B *b, struct b *sb,
           UA *ua, union ua *uua, UB *ub, struct defined *d) {}
",
    ) else {
        return;
    };
    let expected_a = ClangPointee::Record("struct a".to_owned());
    let expected_b = ClangPointee::Record("struct b".to_owned());
    let expected_ua = ClangPointee::Record("union ua".to_owned());
    let expected_ub = ClangPointee::Record("union ub".to_owned());

    for name in ["a", "a2", "ar", "a3", "ca", "sa"] {
        assert_eq!(pointees[name].as_ref(), Some(&expected_a), "{name}");
    }
    for name in ["b", "sb"] {
        assert_eq!(pointees[name].as_ref(), Some(&expected_b), "{name}");
    }
    for name in ["ua", "uua"] {
        assert_eq!(pointees[name].as_ref(), Some(&expected_ua), "{name}");
    }
    assert_eq!(pointees["ub"].as_ref(), Some(&expected_ub));

    let defined = pointees["d"].clone().expect("struct defined *");
    assert!(matches!(defined, ClangPointee::Record(_)));
    assert_ne!(expected_a, expected_b);
    assert_ne!(expected_a, defined);
    assert_ne!(expected_a, expected_ua);
    assert_ne!(expected_ua, expected_ub);
}

/// Card **MAY-ALIAS-REPEATED-TYPEDEF-UNREAD**: fail-closed controls stay
/// `Unread` (or `None` for `void *`).
#[test]
fn disagreeing_or_untyped_typedefs_stay_fail_closed() {
    let Some(pointees) = probe_pointees(
        "\
struct complete_s { int n; };
typedef struct a Disagree;
typedef struct a DisagreeScalar;
typedef struct dup Dup;
typedef struct { int n; } Anon1;
typedef struct { int n; } Anon2;
typedef __typeof__(struct a) TypeofA;
void shadow_records(void) {
    typedef struct b Disagree;
    typedef int DisagreeScalar;
    struct dup { int x; };
    (void)sizeof(Disagree *);
    (void)sizeof(DisagreeScalar *);
    (void)sizeof(struct dup);
}
void second_dup(void) {
    struct dup { int y; };
    (void)sizeof(struct dup);
}
void probe(Disagree *d, DisagreeScalar *ds, Dup *dup, TypeofA *ta,
           _Atomic(struct complete_s) *at, void *v, Anon1 *an1, Anon2 *an2) {}
",
    ) else {
        return;
    };
    assert_eq!(pointees["d"], Some(ClangPointee::Unread));
    assert_eq!(pointees["ds"], Some(ClangPointee::Unread));
    assert_eq!(pointees["dup"], Some(ClangPointee::Unread));
    // Clang desugars `typedef __typeof__(struct a) TypeofA;` to `struct a`;
    // an undesugared `typeof(...)` spelling stays `Unread`.
    assert_eq!(
        pointees["ta"],
        Some(ClangPointee::Record("struct a".to_owned()))
    );
    assert_eq!(
        AggregateFacts::default().record_spelled("typeof(x)"),
        Some(ClangPointee::Unread)
    );
    assert_eq!(pointees["at"], Some(ClangPointee::Unread));
    assert_eq!(pointees["v"], None);
    let an1 = pointees["an1"].clone().expect("Anon1 *");
    let an2 = pointees["an2"].clone().expect("Anon2 *");
    assert!(matches!(an1, ClangPointee::Record(_)));
    assert!(matches!(an2, ClangPointee::Record(_)));
    assert_ne!(an1, an2);
}

/// Collect the LHS of each `=` assignment in `probe` and evaluate
/// `AggregateFacts::store_reaches` for both a `users` counter predicate and an
/// `x_chan` protocol-tag predicate.
fn probe_store_reaches(source: &str) -> Option<Vec<(bool, bool)>> {
    if crate::clang_command().is_err() {
        assert!(
            std::env::var_os("QCORE_CLANG").is_none(),
            "explicit QCORE_CLANG configuration is invalid"
        );
        return None;
    }
    let ast = crate::typed_c_ast::translation_unit_ast(
        source,
        &crate::legacy_c::C11TranslationUnit::default(),
    )
    .unwrap_or_else(|error| panic!("Clang rejected fixture: {error}\n{source}"));
    let mut facts = AggregateFacts::default();
    AggregateFacts::collect(&ast, &mut facts);
    let probe = children(&ast)
        .iter()
        .find(|node| kind(node) == "FunctionDecl" && node["name"].as_str() == Some("probe"))
        .expect("missing function `probe`");
    let mut out = Vec::new();
    fn walk(node: &Value, facts: &AggregateFacts, out: &mut Vec<(bool, bool)>) {
        if kind(node) == "BinaryOperator"
            && node["opcode"].as_str() == Some("=")
            && let Some(lhs) = children(node).first()
        {
            let reaches_counter = facts.store_reaches(lhs, &|_, name, ty| {
                name == "users"
                    && ty["desugaredQualType"]
                        .as_str()
                        .or_else(|| ty["qualType"].as_str())
                        .is_none_or(|t| !t.contains(['*', '[', '(']))
            });
            let reaches_chan = facts.store_reaches(lhs, &|tag, _, _| tag == Some("x_chan"));
            out.push((reaches_counter, reaches_chan));
        }
        for child in children(node) {
            walk(child, facts, out);
        }
    }
    walk(probe, &facts, &mut out);
    Some(out)
}

/// Card **DECLARED-MEMBER-STORE-UNNAMED-RECORD**: `store_reaches` resolves
/// inline unnamed record members through their `FieldDecl` so stores of
/// unnamed records without declared counters/protocols return `false`, while
/// unnamed records containing declared counters/protocols still return `true`.
#[test]
fn store_reaches_resolves_unnamed_member_records() {
    let Some(results) = probe_store_reaches(
        "\
struct x_task { int users; int other; };
struct x_chan { int n[2]; int on; };
struct holder {
    struct { int x; int y; } plain;
    struct { int v; } a, b;
    union {
        struct { int err; int count; } offset_commit;
        int raw;
    } rko_u;
    struct { int x; } arr[2];
    struct { int users; } has_counter;
    struct { struct { int users; } inner; } nested_counter;
    struct { struct x_task t; } embedded_task;
    struct { struct x_chan ch; } embedded_chan;
    union { int users; int other; } union_counter;
    struct { int users; } arr_counter[2];
    struct { int users; } *ptr;
    struct { int x; } *p2, after_ptr;
    struct { int users; } *p3, after_ptr_bad;
    struct { struct { struct x_chan ch; } inner; } nested_chan;
};
void probe(struct holder *dst, struct holder *src) {
    dst->plain = src->plain;
    dst->b = src->a;
    (dst->plain) = src->plain;
    dst->rko_u.offset_commit = src->rko_u.offset_commit;
    dst->rko_u = src->rko_u;
    dst->arr[0] = src->arr[1];
    dst->has_counter = src->has_counter;
    dst->nested_counter = src->nested_counter;
    dst->embedded_task = src->embedded_task;
    dst->embedded_chan = src->embedded_chan;
    dst->union_counter = src->union_counter;
    dst->arr_counter[0] = src->arr_counter[1];
    dst->ptr = src->ptr;
    *dst->ptr = *src->ptr;
    dst->after_ptr = src->after_ptr;
    dst->after_ptr_bad = src->after_ptr_bad;
    dst->nested_chan.inner = src->nested_chan.inner;
}
",
    ) else {
        return;
    };
    let expected = vec![
        (false, false), // dst->plain
        (false, false), // dst->b (multi-declarator)
        (false, false), // (dst->plain)
        (false, false), // dst->rko_u.offset_commit
        (false, false), // dst->rko_u
        (false, false), // dst->arr[0]
        (true, false),  // dst->has_counter
        (true, false),  // dst->nested_counter
        (true, false),  // dst->embedded_task
        (false, true),  // dst->embedded_chan
        (true, false),  // dst->union_counter
        (true, false),  // dst->arr_counter[0]
        (false, false), // dst->ptr (pointer store, not record)
        (true, false),  // *dst->ptr (resolved inline unnamed pointer: holds users, not x_chan)
        (false, false), // dst->after_ptr (value after pointer declarator)
        (true, false),  // dst->after_ptr_bad
        (false, true),  // dst->nested_chan.inner
    ];
    assert_eq!(results, expected);
}

/// Collect the argument of each `sink(...)` call in `probe` (before the
/// implicit conversion to `void *`) and evaluate `pointee_reaches_node` for
/// both a `users` counter predicate and an `x_chan` protocol-tag predicate.
fn probe_pointee_reaches(source: &str) -> Option<Vec<(bool, bool)>> {
    if crate::clang_command().is_err() {
        assert!(
            std::env::var_os("QCORE_CLANG").is_none(),
            "explicit QCORE_CLANG configuration is invalid"
        );
        return None;
    }
    let ast = crate::typed_c_ast::translation_unit_ast(
        source,
        &crate::legacy_c::C11TranslationUnit::default(),
    )
    .unwrap_or_else(|error| panic!("Clang rejected fixture: {error}\n{source}"));
    let mut facts = AggregateFacts::default();
    AggregateFacts::collect(&ast, &mut facts);
    let probe = children(&ast)
        .iter()
        .find(|node| kind(node) == "FunctionDecl" && node["name"].as_str() == Some("probe"))
        .expect("missing function `probe`");
    let mut out = Vec::new();
    fn walk(node: &Value, facts: &AggregateFacts, out: &mut Vec<(bool, bool)>) {
        if kind(node) == "CallExpr"
            && let Some(arg) = children(node).get(1)
        {
            // Strip the outer implicit BitCast to `void *` so we inspect the
            // pointer expression handed to `sink`.
            let inner =
                if kind(arg) == "ImplicitCastExpr" && arg["castKind"].as_str() == Some("BitCast") {
                    children(arg).last().unwrap_or(arg)
                } else {
                    arg
                };
            let reaches_counter = facts.pointee_reaches(inner, &|_, name, ty| {
                name == "users"
                    && ty["desugaredQualType"]
                        .as_str()
                        .or_else(|| ty["qualType"].as_str())
                        .is_none_or(|t| !t.contains(['*', '[', '(']))
            });
            let reaches_chan = facts.pointee_reaches(inner, &|tag, _, _| tag == Some("x_chan"));
            out.push((reaches_counter, reaches_chan));
        }
        for child in children(node) {
            walk(child, facts, out);
        }
    }
    walk(probe, &facts, &mut out);
    Some(out)
}

/// Card **DECLARED-MEMBER-UNREAD-POINTEE**: `pointee_reaches_node` resolves
/// complete unnamed records from Clang's printed place or the member's own
/// `FieldDecl`, and stays fail-closed (`true`) for opaque (undefined-in-unit)
/// records and colliding macro-expanded unnamed records without a member decl.
#[test]
fn pointee_reaches_resolves_unnamed_and_fails_closed_on_opaque_and_ambiguous() {
    let Some(results) = probe_pointee_reaches(
        "\
#define TWO_LOCAL struct { int a; } *loc_a = 0; struct { int users; } *loc_b = 0;
#define TWO_FIELDS struct { int a; } *mf_a; struct { int users; } *mf_b;
void sink(void *p);
struct x_task { int users; int other; };
struct x_chan { int n[2]; int on; };
struct cfl_arena;
typedef struct stack_st OPENSSL_STACK;
struct holder {
    struct { int fd; int events; } *handlers;
    struct { int users; } *bad_handlers;
    struct { struct x_chan ch; } *chan_handlers;
    struct { int err; } plain_val;
    union { int a; int b; } *plain_union;
    union { int users; int raw; } *bad_union;
    TWO_FIELDS
};
void probe(struct holder *h, struct cfl_arena *arena, OPENSSL_STACK *st,
           struct { int p; } *param_clean, struct { int users; } *param_bad) {
    struct { int d; } loc_clean;
    struct { int users; } loc_bad;
    TWO_LOCAL
    sink(h->handlers);
    sink(&h->handlers[0]);
    sink(h->bad_handlers);
    sink(h->chan_handlers);
    sink(&h->plain_val);
    sink(h->plain_union);
    sink(h->bad_union);
    sink(param_clean);
    sink(param_bad);
    sink(&loc_clean);
    sink(&loc_bad);
    sink(h->mf_a);
    sink(h->mf_b);
    sink(loc_a);
    sink(loc_b);
    sink(arena);
    sink(st);
}
",
    ) else {
        return;
    };
    let expected = vec![
        (false, false), // h->handlers (clean unnamed struct pointer)
        (false, false), // &h->handlers[0] (clean unnamed struct element address)
        (true, false),  // h->bad_handlers (unnamed struct holding users)
        (false, true),  // h->chan_handlers (unnamed struct holding x_chan)
        (false, false), // &h->plain_val (clean unnamed struct member)
        (false, false), // h->plain_union (clean unnamed union pointer)
        (true, false),  // h->bad_union (unnamed union holding users)
        (false, false), // param_clean (clean unnamed struct param)
        (true, false),  // param_bad (unnamed struct param holding users)
        (false, false), // &loc_clean (clean local unnamed struct)
        (true, false),  // &loc_bad (local unnamed struct holding users)
        (false, false), // h->mf_a (colliding macro place, resolved via FieldDecl)
        (true, false),  // h->mf_b (colliding macro place, resolved via FieldDecl)
        (true, true),   // loc_a (colliding macro place, no FieldDecl -> fail-closed)
        (true, true),   // loc_b (colliding macro place, no FieldDecl -> fail-closed)
        (true, true),   // arena (opaque forward-declared struct -> fail-closed)
        (true, true),   // st (opaque typedef struct -> fail-closed)
    ];
    assert_eq!(results, expected);
}
