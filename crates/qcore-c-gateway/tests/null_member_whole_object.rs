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

//! Card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES, gateway rule 14t amended):
//! rule 14t's store check records the whole-object writes it can attribute
//! (a struct assignment of a `struct TAG` lvalue, a `memset`/`memcpy`/...
//! whose destination, casts stripped, is typed `struct TAG *`) as examined
//! stores that are never proved, as rule 14x does for a stable member; a
//! fill or copy through an untyped pointer is sized, and decides nothing.
//! Each control runs on a real Clang AST. The fixture declarations are
//! trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_schemas::contract::ResourceContracts;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const DECLARATIONS: &str = "\
struct S { int a; struct S *next; char name[8]; };
typedef struct S S_t;
struct Other { int b; };
void nd_use(void *p); struct S *nd_get(int k);
void *memset(void *s, int c, __SIZE_TYPE__ n);
void *memcpy(void *d, const void *s, __SIZE_TYPE__ n);
";

/// Rule 14t's declared member, hosted on `nd_get`.
const MEMBER: &str = "module contract;
extern fn nd_get(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next);
};
";

fn bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "nd_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("the fixture bounds contracts load"),
        None => BoundsContracts::default(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn report(source: &str, functions: &[&str], clauses: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = functions
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(
        &unit,
        &functions,
        &ResourceContracts::default(),
        &bounds(clauses),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn stores(unit: &NullUnitReport) -> Vec<(&str, &'static str, &'static str)> {
    unit.member_stores
        .iter()
        .map(|s| (s.function.as_str(), s.kind, s.outcome))
        .collect()
}

/// Positive: a struct copy, a typed fill and a typed copy through a typedef
/// and a cast are each a whole-object store of the declared member, never
/// proved; the record carries `kind` and the walk's source.
#[test]
fn attributable_whole_object_writes_are_examined_and_never_proved() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "void copy(struct S *s, struct S *t) { if (!t || !t->next) return; *s = *t; }\n\
         void fill(S_t *s) { memset(s, 0, sizeof *s); }\n\
         void cast(void *p, struct S *t) { memcpy((struct S *)p, t, sizeof *t); }\n\
         void local(struct S *t) { struct S x; x = *t; nd_use(&x); }",
        &["copy", "fill", "cast", "local"],
        Some(MEMBER),
    );
    let stores = stores(&unit);
    for function in ["copy", "fill", "cast", "local"] {
        assert!(
            stores.contains(&(function, "whole-object", "candidate")),
            "{function}: {stores:?}"
        );
    }
    let record = unit
        .member_stores
        .iter()
        .find(|s| s.function == "fill")
        .expect("the fill's store");
    assert_eq!(record.member, "S.next");
    assert!(
        record.sources.iter().any(|s| s.contains("whole-object")),
        "{record:?}"
    );
    let json = serde_json::to_value(record).expect("serialises");
    assert_eq!(json["kind"], "whole-object");
    // Sized writes need an untyped destination: every one here is typed.
    assert!(unit.untyped_whole_object_writes.is_empty());
}

/// Negative: a member store, an initializer list, a fill of another record,
/// a fill of a member sub-object and a pointer copy are no whole-object
/// store, and an assignment's record keeps its bytes (no `kind`).
#[test]
fn other_writes_are_not_whole_object_stores() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "void link(struct S *s) { s->next = s; }\n\
         void other(struct Other *o) { memset(o, 0, sizeof *o); }\n\
         void name(struct S *s) { memset(s->name, 0, sizeof s->name); }\n\
         void member_address(struct S *s) { memset(&s->a, 0, sizeof s->a); }\n\
         void pointer(struct S **pp, struct S *t) { *pp = t; }",
        &["link", "other", "name", "member_address", "pointer"],
        Some(MEMBER),
    );
    let stores = stores(&unit);
    assert_eq!(stores, vec![("link", "assignment", "proved")], "{stores:?}");
    let json = serde_json::to_value(&unit.member_stores[0]).expect("serialises");
    assert!(json.get("kind").is_none(), "{json}");
    // `s->name` and `&s->a` are sub-objects; `struct Other *` is typed.
    assert!(
        unit.untyped_whole_object_writes.is_empty(),
        "{:?}",
        unit.untyped_whole_object_writes
    );
}

/// Without the declaration nothing is recorded, and nothing is sized.
#[test]
fn without_a_declaration_nothing_is_recorded() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "void copy(struct S *s, struct S *t) { *s = *t; }\n\
         void raw(void *p) { memset(p, 0, 16); }",
        &["copy", "raw"],
        None,
    );
    assert!(unit.member_stores.is_empty());
    assert!(unit.untyped_whole_object_writes.is_empty());
}

/// Sizing: a fill or copy through `void *` or a character pointer (casts
/// stripped) in a unit completing `struct S` is recorded; it adds no store
/// and changes no row.
#[test]
fn untyped_writes_are_sized_and_decide_nothing() {
    if !clang_available() {
        return;
    }
    let source = "void raw(void *p) { memset(p, 0, 16); }\n\
                  void bytes(unsigned char *b, const void *src) { memcpy(b, src, 4); }\n\
                  int read(struct S *s) { if (!s) return 0; return s->next->a; }";
    let functions = ["raw", "bytes", "read"];
    let unit = report(source, &functions, Some(MEMBER));
    let mut sized = unit
        .untyped_whole_object_writes
        .iter()
        .map(|w| {
            (
                w.function.as_str(),
                w.callee.as_str(),
                w.destination.as_str(),
            )
        })
        .collect::<Vec<_>>();
    sized.sort_unstable();
    assert_eq!(
        sized,
        vec![
            ("bytes", "memcpy", "unsigned char *"),
            ("raw", "memset", "void *")
        ]
    );
    assert!(unit.member_stores.is_empty(), "{:?}", unit.member_stores);
    // The rows are those of a unit without the sizing: `read` still reads
    // the declared member non-null under its listed assumption.
    let read = unit.row("read").expect("the row");
    assert!(
        read.contract_dependencies
            .contains(&"member:S.next".to_owned()),
        "{read:#?}"
    );
}

/// Rule 14x reads the cast chain the same way: a fill through `void *` cast
/// to `struct S *` is a stable member's whole-object store too.
#[test]
fn a_cast_destination_is_attributed_for_a_stable_member() {
    if !clang_available() {
        return;
    }
    const STABLE: &str = "module contract;
extern fn nd_get(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next) where quant #scope [[stable]];
};
";
    let unit = report(
        "void cast(void *p) { memset((struct S *)p, 0, sizeof(struct S)); }\n\
         void raw(void *p) { memset(p, 0, sizeof(struct S)); }",
        &["cast", "raw"],
        Some(STABLE),
    );
    let stores = unit
        .stable_stores
        .iter()
        .map(|s| (s.function.as_str(), s.kind, s.outcome))
        .collect::<Vec<_>>();
    assert_eq!(stores, vec![("cast", "whole-object", "candidate")]);
    // The uncast fill is sized, not attributed.
    let sized = unit
        .untyped_whole_object_writes
        .iter()
        .map(|w| w.function.as_str())
        .collect::<Vec<_>>();
    assert_eq!(sized, vec!["raw"]);
}

/// The lock's fixtures: (case, contracts, source). Each defined function's
/// null row is a case, with its unit's whole-object, member and sized
/// records as its diagnostics.
const LOCKED: &[(&str, &str, &str)] = &[
    (
        "member_whole_object",
        "member",
        "void copy(struct S *s, struct S *t) { if (!t || !t->next) return; *s = *t; }\n\
         void fill(S_t *s) { memset(s, 0, sizeof *s); }\n\
         int read(struct S *s) { if (!s) return 0; return s->next->a; }",
    ),
    (
        "member_untyped",
        "member",
        "void raw(void *p) { memset(p, 0, 16); }\n\
         int read(struct S *s) { if (!s) return 0; return s->next->a; }",
    ),
    (
        "stable_cast",
        "stable",
        "void cast(void *p) { memset((struct S *)p, 0, sizeof(struct S)); }\n\
         int read(struct S *s) { if (!s || !s->next) return 0; nd_use(s); return s->next->a; }",
    ),
];

const STABLE_LOCK: &str = "module contract;
extern fn nd_get(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next) where quant #scope [[stable]];
};
";

/// The suite's null rows and store records, against the lock.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("null_member_whole_object");
    let mut count = 0;
    for (case, contracts, source) in LOCKED {
        let clauses = if *contracts == "member" {
            MEMBER
        } else {
            STABLE_LOCK
        };
        let sha = verdict_lock::canonical_contracts_sha256(&[("nd_bounds.qv", clauses)]);
        let functions = ["copy", "fill", "raw", "cast", "read"]
            .into_iter()
            .filter(|f| source.contains(&format!(" {f}(")))
            .collect::<Vec<_>>();
        let unit = report(source, &functions, Some(clauses));
        let mut records = unit
            .member_stores
            .iter()
            .map(|s| {
                format!(
                    "member:{}:{}:{}@{}",
                    s.member, s.kind, s.outcome, s.function
                )
            })
            .chain(unit.stable_stores.iter().map(|s| {
                format!(
                    "stable:{}:{}:{}@{}",
                    s.member, s.kind, s.outcome, s.function
                )
            }))
            .chain(
                unit.untyped_whole_object_writes
                    .iter()
                    .map(|w| format!("untyped:{}:{}@{}", w.callee, w.destination, w.function)),
            )
            .collect::<Vec<_>>();
        records.sort();
        for function in functions {
            let row = unit.row(function).expect("the row");
            let mut diagnostics = records.clone();
            diagnostics.extend(row.reasons.iter().cloned());
            diagnostics.extend(
                row.contract_dependencies
                    .iter()
                    .map(|d| format!("dependency:{d}")),
            );
            session.record(
                format!("{case}:{function}"),
                function,
                *contracts,
                &sha,
                &format!("{DECLARATIONS}\n{source}\n"),
                row.verdict,
                diagnostics,
            );
            count += 1;
        }
    }
    assert_eq!(session.len(), count);
    session.verify_or_emit(include_str!("locks/null_member_whole_object.verdicts.lock"));
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: positive controls for rule 14t.
/// A struct assignment or fill/copy of a record holding `struct S` by value
/// (directly, transitively, through typedefs, arrays, unions, inline
/// anonymous records, typedef'd anonymous records, or local structs) is
/// attributed as a `whole-object` `candidate` store of `S.next`.
#[test]
fn enclosing_record_whole_object_writes_are_attributed_for_declared_members() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "struct Direct { struct S inner; };\n\
         struct Mid { S_t items[2]; };\n\
         typedef struct Mid Mid_t;\n\
         struct Deep { Mid_t grid[2][2]; };\n\
         union WrapU { struct S s; int tag; };\n\
         struct WithAnon { struct { struct S s; } sub; };\n\
         typedef struct { struct S s; } AnonWrap;\n\
         void direct_copy(struct Direct *a, struct Direct *b) { *a = *b; }\n\
         void direct_fill(struct Direct *a) { memset(a, 0, sizeof *a); }\n\
         void deep_copy(struct Deep *a, struct Deep *b) { *a = *b; }\n\
         void deep_fill(struct Deep *a) { memset(a, 0, sizeof *a); }\n\
         void cast_outer(void *p, struct Direct *b) { memcpy((struct Direct *)p, b, sizeof *b); }\n\
         void union_fill(union WrapU *u) { memset(u, 0, sizeof *u); }\n\
         void union_copy(union WrapU *a, union WrapU *b) { *a = *b; }\n\
         void anon_fill(struct WithAnon *w) { memset(w, 0, sizeof *w); }\n\
         void anon_typedef_copy(AnonWrap *a, AnonWrap *b) { *a = *b; }\n\
         void local_outer(struct S *t) { struct Local { struct S inner; } x, y; x.inner = *t; y = x; nd_use(&y); }",
        &[
            "direct_copy",
            "direct_fill",
            "deep_copy",
            "deep_fill",
            "cast_outer",
            "union_fill",
            "union_copy",
            "anon_fill",
            "anon_typedef_copy",
            "local_outer",
        ],
        Some(MEMBER),
    );
    let stores = stores(&unit);
    for function in [
        "direct_copy",
        "direct_fill",
        "deep_copy",
        "deep_fill",
        "cast_outer",
        "union_fill",
        "union_copy",
        "anon_fill",
        "anon_typedef_copy",
        "local_outer",
    ] {
        assert!(
            stores.contains(&(function, "whole-object", "candidate")),
            "{function}: {stores:?}"
        );
    }
    assert!(
        unit.member_stores.iter().all(|s| s.member == "S.next"),
        "{:?}",
        unit.member_stores
    );
    assert!(
        unit.untyped_whole_object_writes.is_empty(),
        "{:?}",
        unit.untyped_whole_object_writes
    );
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: positive controls for rule 14x.
/// Enclosing record writes attribute `whole-object` stores to enclosed stable
/// members too.
#[test]
fn enclosing_record_whole_object_writes_are_attributed_for_stable_members() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "struct Direct { struct S inner; };\n\
         struct Deep { struct Direct arr[3]; };\n\
         void direct_copy(struct Direct *a, struct Direct *b) { *a = *b; }\n\
         void direct_fill(struct Direct *a) { memset(a, 0, sizeof *a); }\n\
         void deep_cast(void *p, struct Deep *b) { memcpy((struct Deep *)p, b, sizeof *b); }",
        &["direct_copy", "direct_fill", "deep_cast"],
        Some(STABLE_LOCK),
    );
    let stores = unit
        .stable_stores
        .iter()
        .map(|s| (s.function.as_str(), s.member.as_str(), s.kind, s.outcome))
        .collect::<Vec<_>>();
    for function in ["direct_copy", "direct_fill", "deep_cast"] {
        assert!(
            stores.contains(&(function, "S.next", "whole-object", "candidate")),
            "{function}: {stores:?}"
        );
    }
    assert!(
        unit.untyped_whole_object_writes.is_empty(),
        "{:?}",
        unit.untyped_whole_object_writes
    );
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: a single write of an enclosing
/// record holding multiple member-declared records attributes every one of
/// them (none overwrites another at the same AST site).
#[test]
fn enclosing_record_with_multiple_declared_members_attributes_each() {
    if !clang_available() {
        return;
    }
    const TWO_MEMBERS: &str = "module contract;
extern fn nd_get(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next);
    requires nonnull_member(S2, peer);
};
";
    let unit = report(
        "struct S2 { struct S2 *peer; };\n\
         struct Both { struct S a; struct S2 b; };\n\
         void copy_both(struct Both *x, struct Both *y) { *x = *y; }\n\
         void fill_both(struct Both *x) { memset(x, 0, sizeof *x); }",
        &["copy_both", "fill_both"],
        Some(TWO_MEMBERS),
    );
    let pairs = unit
        .member_stores
        .iter()
        .map(|s| (s.function.as_str(), s.member.as_str(), s.kind, s.outcome))
        .collect::<Vec<_>>();
    for function in ["copy_both", "fill_both"] {
        for member in ["S.next", "S2.peer"] {
            assert!(
                pairs.contains(&(function, member, "whole-object", "candidate")),
                "{function}/{member}: {pairs:?}"
            );
        }
    }
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: negative controls. A record
/// holding only pointers to `struct S` (or arrays of pointers, function
/// pointers, a pointer to an anonymous struct, or unrelated complete records)
/// is neither attributed nor sized.
#[test]
fn pointer_fields_and_unrelated_enclosing_records_are_not_attributed() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "struct PtrOnly { struct S *p; struct S *arr[2]; struct S (*pa)[2]; void (*cb)(struct S); };\n\
         struct AnonPtr { struct { struct S s; } *ptr; };\n\
         struct UnrelatedOuter { struct Other o[2]; int x; };\n\
         void ptr_copy(struct PtrOnly *a, struct PtrOnly *b) { *a = *b; }\n\
         void ptr_fill(struct PtrOnly *a) { memset(a, 0, sizeof *a); }\n\
         void anon_ptr_fill(struct AnonPtr *a) { memset(a, 0, sizeof *a); }\n\
         void unrelated_copy(struct UnrelatedOuter *a, struct UnrelatedOuter *b) { *a = *b; }\n\
         void unrelated_fill(struct UnrelatedOuter *a) { memset(a, 0, sizeof *a); }",
        &[
            "ptr_copy",
            "ptr_fill",
            "anon_ptr_fill",
            "unrelated_copy",
            "unrelated_fill",
        ],
        Some(MEMBER),
    );
    assert!(unit.member_stores.is_empty(), "{:?}", unit.member_stores);
    assert!(
        unit.untyped_whole_object_writes.is_empty(),
        "{:?}",
        unit.untyped_whole_object_writes
    );
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: fail-closed sizing. A fill of an
/// incomplete (forward-declared) record whose layout cannot be read in this
/// unit is sized in `untyped_whole_object_writes` rather than silently
/// dropped as disjoint.
#[test]
fn incomplete_record_fill_is_sized_fail_closed() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "struct Opaque;\n\
         void fill_opaque(struct Opaque *op) { memset(op, 0, 16); }\n\
         void fill_cast_opaque(void *p) { memset((struct Opaque *)p, 0, 16); }",
        &["fill_opaque", "fill_cast_opaque"],
        Some(MEMBER),
    );
    assert!(unit.member_stores.is_empty(), "{:?}", unit.member_stores);
    let mut sized = unit
        .untyped_whole_object_writes
        .iter()
        .map(|w| (w.function.as_str(), w.callee.as_str()))
        .collect::<Vec<_>>();
    sized.sort_unstable();
    assert_eq!(
        sized,
        vec![("fill_cast_opaque", "memset"), ("fill_opaque", "memset")]
    );
}
