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
