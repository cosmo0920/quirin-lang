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

//! Card NULL-MEMBER-INVARIANT-SCOPE (gateway rules 14x-14z): the controls of
//! stable members (a non-null fact kept across calls and stores, every store
//! to an existing object recorded, an initializer list a fresh object) and
//! of function-scope entries (the body's entry fact, the callers' checks),
//! each on a real Clang AST.
//!
//! The fixture declarations are trusted test assumptions, not library facts.

use std::collections::{BTreeMap, BTreeSet};

#[path = "support/decision_vectors.rs"]
mod decision_vectors;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_core::null_deref::{Nullness, Proof, Source};
use qcore_core::null_member_scope::{
    CopyEvent, CopyLink, copy_fact_for_path, copy_link_after, join_copy_links,
};
use qcore_schemas::contract::ResourceContracts;

const DECLARATIONS: &str = "\
struct S { int a; struct S *next; int arr[4]; };
typedef struct S S_t;
void nd_use(void *p); struct S *nd_make(int k);
void *memset(void *s, int c, unsigned long n);
";

/// The stable member (hosted on `nd_make`) and a scope entry (`scoped`).
const STABLE: &str = "module contract;
extern fn nd_make(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next) where quant #scope [[stable]];
};
extern fn scoped(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next, s) where quant #scope [[scope]];
};
";

/// The scope entry alone (no stable member).
const SCOPE_ONLY: &str = "module contract;
extern fn scoped(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next, s) where quant #scope [[scope]];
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

fn row<'a>(unit: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    unit.row(name).expect("the row")
}

fn subject_checks(row: &NullFunctionRow, subject: &str) -> Vec<(&'static str, Vec<String>)> {
    row.checks
        .iter()
        .filter(|c| c.subject == subject)
        .map(|c| (c.outcome, c.proofs.clone()))
        .collect()
}

const TESTED_THEN_CALL: &str =
    "int subject(struct S *s) { if (!s || !s->next) return 0; nd_use(s); return s->next->a; }";

#[test]
fn a_stable_members_non_null_fact_survives_a_call() {
    if !clang_available() {
        return;
    }
    let unit = report(TESTED_THEN_CALL, &["subject"], Some(STABLE));
    let subject = row(&unit, "subject");
    assert_eq!(subject.verdict, "Safe", "{subject:#?}");
    let checks = subject_checks(subject, "s->next");
    assert!(
        checks
            .iter()
            .any(|(_, proofs)| proofs.contains(&"result:stable:S.next".to_owned())),
        "{checks:?}"
    );
    assert!(
        subject
            .contract_dependencies
            .contains(&"stable:S.next".to_owned())
    );
    assert!(
        subject
            .assumptions
            .iter()
            .any(|a| a.starts_with("stable:S.next"))
    );
}

#[test]
fn without_the_declaration_the_call_forgets_the_fact() {
    if !clang_available() {
        return;
    }
    let unit = report(TESTED_THEN_CALL, &["subject"], None);
    let subject = row(&unit, "subject");
    assert_eq!(subject.verdict, "Unknown", "{subject:#?}");
    assert!(
        subject
            .checks
            .iter()
            .any(|c| c.subject == "s->next" && c.outcome == "candidate")
    );
}

#[test]
fn a_possibly_null_fact_is_never_kept() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "int subject(struct S *s, int k) { if (!s) return 0; if (k && !s->next) nd_use(0); nd_use(s); return s->next->a; }",
        &["subject"],
        Some(STABLE),
    );
    let subject = row(&unit, "subject");
    assert_eq!(subject.verdict, "Unknown", "{subject:#?}");
}

#[test]
fn a_reassigned_base_and_a_memory_base_keep_nothing() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "int reassigned(struct S *s) { if (!s || !s->next) return 0; s = nd_make(1); if (!s) return 0; nd_use(s); return s->next->a; }\n\
         int memory(struct S **pp) { if (!pp || !*pp || !(*pp)->next) return 0; nd_use(pp); return (*pp)->next->a; }",
        &["reassigned", "memory"],
        Some(STABLE),
    );
    assert_eq!(row(&unit, "reassigned").verdict, "Unknown");
    assert_eq!(row(&unit, "memory").verdict, "Unknown");
}

#[test]
fn every_store_to_a_stable_member_is_recorded_by_kind() {
    if !clang_available() {
        return;
    }
    let unit = report(
        "void keep(struct S *s, struct S *t) { s->next = t; }\n\
         void link(struct S *s) { s->a = 0; s->next = s; }\n\
         void fresh(void) { struct S x = { .a = 1 }; nd_use(&x); }\n\
         void copy(struct S *s, struct S *t) { *s = *t; }\n\
         void fill(S_t *s) { memset(s, 0, sizeof *s); }",
        &["keep", "link", "fresh", "copy", "fill"],
        Some(STABLE),
    );
    let stores = unit
        .stable_stores
        .iter()
        .map(|s| (s.function.as_str(), s.kind, s.outcome))
        .collect::<Vec<_>>();
    assert!(
        stores.contains(&("keep", "assignment", "candidate")),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("link", "assignment", "proved")),
        "{stores:?}"
    );
    assert!(
        stores
            .iter()
            .any(|(f, k, _)| *f == "fresh" && *k == "initializer"),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("copy", "whole-object", "candidate")),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("fill", "whole-object", "candidate")),
        "{stores:?}"
    );
    // Rule 14t's member stores are not recorded for a stable member.
    assert!(unit.member_stores.is_empty());
}

#[test]
fn a_scope_entry_is_read_at_entry_and_checked_at_every_call() {
    if !clang_available() {
        return;
    }
    let source = "int scoped(struct S *s) { if (!s) return 0; nd_use(s); return s->next->a; }\n\
                  int good(struct S *s) { if (!s || !s->next) return 0; nd_use(s); return scoped(s); }\n\
                  int bad(struct S *s) { return scoped(s); }";
    let unit = report(source, &["scoped", "good", "bad"], Some(STABLE));
    let scoped = row(&unit, "scoped");
    assert_eq!(scoped.verdict, "Safe", "{scoped:#?}");
    assert!(
        scoped.scope.contains("nonnull_member_scope(S, next, s)"),
        "{}",
        scoped.scope
    );
    assert!(scoped.contract_dependencies.contains(&"scoped".to_owned()));
    let good = row(&unit, "good");
    assert_eq!(good.verdict, "Safe", "{good:#?}");
    assert!(
        good.checks.iter().any(|c| c.kind == "call-precondition"
            && c.subject.starts_with("s->next at `scoped`")
            && matches!(c.outcome, "proved" | "moved")),
        "{good:#?}"
    );
    let bad = row(&unit, "bad");
    assert_eq!(bad.verdict, "Unknown", "{bad:#?}");
    assert!(
        bad.checks
            .iter()
            .any(|c| c.subject.starts_with("s->next at `scoped`") && c.outcome == "candidate"),
        "{bad:#?}"
    );
}

#[test]
fn without_a_stable_member_the_entry_fact_lasts_until_the_first_call() {
    if !clang_available() {
        return;
    }
    let source = "int scoped(struct S *s) { if (!s) return 0; int a = s->next->a; nd_use(s); return a + s->next->a; }";
    let unit = report(source, &["scoped"], Some(SCOPE_ONLY));
    let scoped = row(&unit, "scoped");
    assert_eq!(scoped.verdict, "Unknown", "{scoped:#?}");
    let checks = subject_checks(scoped, "s->next");
    assert!(
        checks.iter().any(|(o, p)| *o == "proved"
            && p.iter()
                .any(|p| p.contains("nonnull_member_scope(S, next, s)"))),
        "{checks:?}"
    );
    assert!(checks.iter().any(|(o, _)| *o == "candidate"), "{checks:?}");
}

#[test]
fn the_new_clauses_are_checked_by_the_loader() {
    let text = |body: &str| {
        format!(
            "module contract;\nextern fn f(s: ptr<mut, u8>, k: i32) -> unit\ncontract {{\n    requires bounds_contract_v1;\n    {body}\n}};\n"
        )
    };
    let load = |body: &str| {
        load_bounds_contract_sources(&BTreeMap::from([("m.qv".to_owned(), text(body))]))
    };
    assert!(load("requires nonnull_member(S, next) where quant #scope [[stable]];").is_ok());
    assert!(load("requires nonnull_member(S, next, s) where quant #scope [[scope]];").is_ok());
    // A parameter is no struct tag; the scope's pointer is a pointer
    // parameter; a stable member is no postcondition.
    assert!(load("requires nonnull_member(s, next) where quant #scope [[stable]];").is_err());
    assert!(load("requires nonnull_member(S, next, k) where quant #scope [[scope]];").is_err());
    assert!(load("requires nonnull_member(S, next, q) where quant #scope [[scope]];").is_err());
    assert!(load("ensures normal nonnull_member(S, next) where quant #scope [[stable]];").is_err());
    assert!(
        load(
            "requires nonnull_member(S, next) where quant #scope [[stable]];\n    requires nonnull_member(S, next) where quant #scope [[stable]];"
        )
        .is_err()
    );
    // The bounds consumer reads the environment without them.
    let loaded = load_bounds_contract_sources(&BTreeMap::from([(
        "m.qv".to_owned(),
        text("requires nonnull_member(S, next) where quant #scope [[stable]];\n    requires nonnull_member(S, next, s) where quant #scope [[scope]];"),
    )]))
    .expect("loads");
    assert!(loaded.for_bounds().functions.is_empty());
    assert_eq!(loaded.null_declarations().count(), 1);
}

/// Card FQ-79 (NULL-MEMBER-COPY-TEST-PATH): the outcome of the caller's
/// `call-precondition` check of `s->next` at `scoped` in `function`.
fn scope_check<'a>(unit: &'a NullUnitReport, function: &str) -> (&'a str, Vec<String>) {
    let row = row(unit, function);
    let check = row
        .checks
        .iter()
        .find(|c| c.kind == "call-precondition" && c.subject.starts_with("s->next at `scoped`"))
        .unwrap_or_else(|| panic!("the scope check of {function}: {row:#?}"));
    (check.outcome, check.proofs.clone())
}

/// Card FQ-79: the Fluent Bit shape (`p = ins->p; if (!p) continue;
/// flb_input_instance_pre_run(ins, config);`): a tested copy of the member
/// decides the path at the scope-entry call, as an assignment and as a
/// declaration, with no stable member.
#[test]
fn a_tested_copy_of_the_member_discharges_the_scope_check() {
    if !clang_available() {
        return;
    }
    let source = "int scoped(struct S *s) { if (!s) return 0; return s->next->a; }\n\
                  int assigned(struct S *s) { struct S *n; if (!s) return 0; n = s->next; if (!n) return 0; return scoped(s); }\n\
                  int declared(struct S *s) { if (!s) return 0; struct S *n = s->next; if (n == 0) return 0; return scoped(s); }\n\
                  int dereferenced(struct S *s) { if (!s) return 0; struct S *n = s->next; if (!n) return 0; int a = n->a; return a + scoped(s); }\n\
                  int looped(struct S **v, int k) { int r = 0; if (!v) return 0; for (int i = 0; i < k; i++) { struct S *s = v[i]; struct S *n; if (!s) continue; n = s->next; if (!n) continue; r += scoped(s); } return r; }";
    let unit = report(
        source,
        &["scoped", "assigned", "declared", "dereferenced", "looped"],
        Some(SCOPE_ONLY),
    );
    for function in ["assigned", "declared", "dereferenced", "looped"] {
        let (outcome, proofs) = scope_check(&unit, function);
        assert_eq!(outcome, "proved", "{function}: {proofs:?}");
        // No stable member: the fact rests on no declaration.
        assert!(
            !proofs.iter().any(|p| p.contains("stable:")),
            "{function}: {proofs:?}"
        );
        assert!(
            !row(&unit, function)
                .contract_dependencies
                .iter()
                .any(|d| d.starts_with("stable:")),
            "{function}"
        );
    }
    for function in ["assigned", "declared"] {
        assert_eq!(row(&unit, function).verdict, "Safe", "{function}");
    }
}

/// Card FQ-79: every event that may break the equality ends the link, and
/// a NULL test of the copy never makes the path NULL (no new violation).
#[test]
fn a_broken_copy_link_leaves_the_path_a_candidate() {
    if !clang_available() {
        return;
    }
    let source = "int scoped(struct S *s) { if (!s) return 0; return s->next->a; }\n\
                  int called(struct S *s) { if (!s) return 0; struct S *n = s->next; nd_use(s); if (!n) return 0; return scoped(s); }\n\
                  int copy_assigned(struct S *s) { if (!s) return 0; struct S *n = s->next; n = nd_make(1); if (!n) return 0; return scoped(s); }\n\
                  int root_assigned(struct S *s, struct S *t) { if (!s) return 0; struct S *n = s->next; s = t; if (!n || !s) return 0; return scoped(s); }\n\
                  int path_assigned(struct S *s, struct S *t) { if (!s) return 0; struct S *n = s->next; s->next = t; if (!n) return 0; return scoped(s); }\n\
                  int self_rooted(struct S *s) { if (!s) return 0; s = s->next; if (!s) return 0; return scoped(s); }\n\
                  int null_arm(struct S *s) { if (!s) return 0; struct S *n = s->next; if (n) return 0; return scoped(s); }\n\
                  int one_arm(struct S *s, int k) { if (!s) return 0; struct S *n = s->next; if (k) n = nd_make(1); if (!n) return 0; return scoped(s); }";
    let functions = [
        "called",
        "copy_assigned",
        "root_assigned",
        "path_assigned",
        "self_rooted",
        "null_arm",
        "one_arm",
    ];
    let mut all = vec!["scoped"];
    all.extend(functions);
    let unit = report(source, &all, Some(SCOPE_ONLY));
    for function in functions {
        let (outcome, proofs) = scope_check(&unit, function);
        assert_eq!(outcome, "candidate", "{function}: {proofs:?}");
        assert_eq!(row(&unit, function).verdict, "Unknown", "{function}");
    }
}

/// Card FQ-79: with `next` stable, the link survives a call as `Kept`: the
/// test after the call decides the path, resting on `stable:S.next`; an
/// assignment of the copy still ends it.
#[test]
fn a_stable_member_keeps_the_copy_link_across_a_call() {
    if !clang_available() {
        return;
    }
    let source = "int scoped(struct S *s) { if (!s) return 0; return s->next->a; }\n\
                  int called(struct S *s) { if (!s) return 0; struct S *n = s->next; nd_use(s); if (!n) return 0; return scoped(s); }\n\
                  int copy_assigned(struct S *s) { if (!s) return 0; struct S *n = s->next; nd_use(s); n = nd_make(1); if (!n) return 0; return scoped(s); }\n\
                  int not_called(struct S *s) { if (!s) return 0; struct S *n = s->next; if (!n) return 0; return scoped(s); }";
    let unit = report(
        source,
        &["scoped", "called", "copy_assigned", "not_called"],
        Some(STABLE),
    );
    let (outcome, proofs) = scope_check(&unit, "called");
    assert_eq!(outcome, "proved", "{proofs:?}");
    assert!(
        proofs.contains(&"result:stable:S.next".to_owned()),
        "{proofs:?}"
    );
    let called = row(&unit, "called");
    assert_eq!(called.verdict, "Safe", "{called:#?}");
    assert!(
        called
            .contract_dependencies
            .contains(&"stable:S.next".to_owned()),
        "{called:#?}"
    );
    let (outcome, proofs) = scope_check(&unit, "copy_assigned");
    assert_eq!(outcome, "candidate", "{proofs:?}");
    // Without a call the link stays exact: no stable proof is added.
    let (outcome, proofs) = scope_check(&unit, "not_called");
    assert_eq!(outcome, "proved", "{proofs:?}");
    assert!(!proofs.iter().any(|p| p.contains("stable:")), "{proofs:?}");
}

/// Card FQ-79: the copy-link decisions of `qcore_core::null_member_scope`
/// against the single-source vectors (`tests/vectors/null_member_copy.vectors.json`),
/// bound to `QCore.Vectors.NullMemberCopyVectors`.
#[test]
fn null_member_copy_decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/null_member_copy.vectors.json"
    ));
    let mut harness = vf.harness();
    let link_of = |spelling: &str| match spelling {
        "exact" => CopyLink::Exact,
        "kept" => CopyLink::Kept("S.next".to_owned()),
        other => panic!("unknown Link `{other}`"),
    };
    let outcome = |link: Option<CopyLink>| match link {
        Some(CopyLink::Exact) => "exact",
        Some(CopyLink::Kept(member)) => {
            assert_eq!(member, "S.next");
            "kept"
        }
        None => "dropped",
    };
    harness.assert_table(
        "after",
        |row| {
            let event = match row.str("event") {
                "copyAssigned" => CopyEvent::CopyAssigned,
                "pathAssigned" => CopyEvent::PathAssigned,
                "rootAssigned" => CopyEvent::RootAssigned,
                "memoryWritten" => CopyEvent::MemoryWritten,
                "scalarStored" => CopyEvent::ScalarStored,
                other => panic!("unknown CopyEvent `{other}`"),
            };
            let stable = row.bool("stable").then_some("S.next");
            outcome(copy_link_after(&link_of(row.str("link")), event, stable))
        },
        |row| row.expected_str(),
    );
    harness.assert_table(
        "join",
        |row| {
            outcome(join_copy_links(
                &link_of(row.str("left")),
                &link_of(row.str("right")),
            ))
        },
        |row| row.expected_str(),
    );
    harness.assert_table(
        "transfer",
        |row| {
            let fact = match row.str("fact") {
                "nonNull" => Nullness::proved(Proof::Tested(1)),
                "null" => Nullness::Null,
                "maybe" => Nullness::Maybe(BTreeSet::from([Source::Formal("p".into())])),
                other => panic!("unknown Fact `{other}`"),
            };
            match copy_fact_for_path(&link_of(row.str("link")), &fact) {
                Some(Nullness::NonNull(proofs)) => {
                    // A kept link's fact rests on the stable member.
                    assert_eq!(
                        row.str("link") == "kept",
                        proofs.contains(&Proof::NonNullResult("stable:S.next".into()))
                    );
                    "carried"
                }
                Some(other) => panic!("a carried fact is non-null: {other:?}"),
                None => "notCarried",
            }
        },
        |row| row.expected_str(),
    );
    harness.finish();
}
