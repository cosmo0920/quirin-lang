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

//! Unit tests of the CG02 elaborator (gateway rule 10s): the evaluation
//! graph, the order model, the value forms, the named refusals, and the
//! mechanical binding to `proof/QCore/ElaborationCore.lean`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::*;
use crate::legacy_c::C11TranslationUnit;
use crate::test_support::clang_available;

/// A route-free context: every scalar and pointer is read, every path is
/// admitted with no facts, and aliasing is read from the function's AST.
struct Plain {
    automatic: BTreeSet<String>,
    taken: BTreeSet<String>,
}

impl Plain {
    fn new(function: &Value) -> Self {
        fn walk(node: &Value, automatic: &mut BTreeSet<String>, taken: &mut BTreeSet<String>) {
            match kind(node) {
                "ParmVarDecl" | "VarDecl" if node["storageClass"].as_str().is_none() => {
                    automatic.insert(node["id"].as_str().unwrap().to_owned());
                }
                "UnaryOperator" if node["opcode"].as_str() == Some("&") => {
                    let operand = strip_parens(&children(node)[0]);
                    if let Some(id) = operand["referencedDecl"]["id"].as_str() {
                        taken.insert(id.to_owned());
                    }
                }
                _ => {}
            }
            for child in children(node) {
                walk(child, automatic, taken);
            }
        }
        let mut plain = Plain {
            automatic: BTreeSet::new(),
            taken: BTreeSet::new(),
        };
        walk(function, &mut plain.automatic, &mut plain.taken);
        plain
    }
}

impl Context for Plain {
    type Facts = ();
    fn scalar(&self, node: &Value) -> bool {
        crate::typed_access_path::is_scalar(node)
    }
    fn pointer(&self, node: &Value) -> bool {
        crate::typed_access_path::is_pointer(node)
    }
    fn place(&self, _node: &Value, _store: bool) -> Result<(), Refusal> {
        Ok(())
    }
    fn unaliased(&self, decl: &str) -> bool {
        self.automatic.contains(decl) && !self.taken.contains(decl)
    }
}

fn function(source: &str) -> Value {
    crate::typed_c_ast::function_ast(
        source,
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "subject",
    )
    .unwrap_or_else(|error| panic!("Clang rejected the fixture: {error}\n{source}"))
}

/// The subject of a fixture: its first body statement that holds a value form
/// or a call (a `return`'s value for a return).
fn subject(function: &Value) -> Value {
    fn interesting(node: &Value) -> bool {
        value_form(node).is_some()
            || kind(node) == "CallExpr"
            || matches!(
                kind(node),
                "ConditionalOperator"
                    | "BinaryConditionalOperator"
                    | "StmtExpr"
                    | "GenericSelectionExpr"
            )
            || (kind(node) == "BinaryOperator"
                && matches!(node["opcode"].as_str(), Some("&&" | "||")))
            || children(node).iter().any(interesting)
    }
    let body = children(function)
        .iter()
        .find(|node| kind(node) == "CompoundStmt")
        .expect("a body");
    for statement in children(body) {
        if interesting(statement) {
            return if kind(statement) == "ReturnStmt" {
                children(statement)[0].clone()
            } else {
                statement.clone()
            };
        }
    }
    panic!("no subject statement");
}

fn run(source: &str) -> Result<Elaboration<()>, Refusal> {
    let function = function(source);
    let node = subject(&function);
    elaborate(&node, &Plain::new(&function))
}

fn object(name: &str) -> impl Fn(&Event) -> bool + '_ {
    move |event| match event {
        Event::Read(Place::Object { name: n, .. })
        | Event::Write {
            place: Place::Object { name: n, .. },
            ..
        } => n == name,
        _ => false,
    }
}

#[test]
fn cg02_unsequenced_same_place_pairs_are_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int i) { i = i++; return i; }",
        "int subject(int i, int *a) { a[i] = i++; return i; }",
        "int f(int, int); int subject(int x) { return f(x++, x); }",
        "int subject(int x) { x += x++; return x; }",
        "int subject(int i) { int j = i++ + i; return j; }",
        "int subject(int i) { int j = i + (i = 2); return j; }",
    ] {
        match run(source) {
            Err(Refusal::UnsequencedConflict(place)) => assert_eq!(place, place.trim(), "{source}"),
            other => panic!("{source}: {other:?}"),
        }
    }
}

/// Two paths are never proved disjoint here: an unordered pair on distinct
/// fields refuses without claiming undefined behaviour.
#[test]
fn cg02_path_pairs_are_not_disjoint_and_not_called_undefined() {
    if !clang_available() {
        return;
    }
    let source =
        "struct P { int lo; int hi; }; int subject(struct P *p) { p->lo = p->hi = 0; return 0; }";
    match run(source) {
        Err(Refusal::NotDisjoint(one, other)) => {
            assert_ne!(one, other);
            assert!(
                !Refusal::NotDisjoint(one, other)
                    .reason()
                    .contains("undefined")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn cg02_unordered_calls_are_refused_for_cg05() {
    if !clang_available() {
        return;
    }
    for source in [
        "int f(int); int g(int); int subject(int a) { return f(a) + g(a); }",
        "int f(int); int subject(int *a) { return f(1) + *a; }",
        "int f(int); int subject(int a, int k) { int x = f(a) + k++; return x; }",
    ] {
        assert!(
            matches!(run(source), Err(Refusal::UnorderedCall(_))),
            "{source}: {:?}",
            run(source)
        );
    }
    assert_eq!(
        run("int f(int); int g(int); int subject(int a) { return f(g(a)); }").unwrap_err(),
        refused("nested call")
    );
}

#[test]
fn cg02_disjoint_and_read_only_groups_are_admitted() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int i) { int j = 0; j = i++; return j; }",
        "int subject(int a) { int x; int y; x = (y = a); return x; }",
        "int subject(int i) { int j = 0; j = (i++, i); return j; }",
        "int subject(int i, int k) { int j = i++ + k++; return j; }",
        "int subject(int i, int k) { int j = 0; j = i + i; return j + k; }",
        "struct S { int a; }; int subject(struct S *s, int i) { s->a = i++; return i; }",
        "int f(int); int subject(int x) { return f(x++); }",
    ] {
        assert!(run(source).is_ok(), "{source}: {:?}", run(source));
    }
    // A path through a pointer may reach an object whose address is taken.
    let taken = "struct S { int a; }; int subject(struct S *s, int i) { int *q = &i; \
                 s->a = i++; return *q; }";
    assert!(
        matches!(run(taken), Err(Refusal::NotDisjoint(_, _))),
        "{:?}",
        run(taken)
    );
}

#[test]
fn cg02_pre_and_post_values_are_kept_apart() {
    if !clang_available() {
        return;
    }
    for (source, old) in [
        ("int subject(int i) { int j = 0; j = i++; return j; }", true),
        ("int subject(int i) { int j = 0; j = i--; return j; }", true),
        (
            "int subject(int i) { int j = 0; j = ++i; return j; }",
            false,
        ),
        (
            "int subject(int i) { int j = 0; j = --i; return j; }",
            false,
        ),
    ] {
        let function = function(source);
        let node = subject(&function);
        let [_, value] = children(&node) else {
            panic!("an assignment")
        };
        let elaborated = elaborate(value, &Plain::new(&function)).unwrap();
        let Operand::Value { source: value, .. } = elaborated.result else {
            panic!("a value")
        };
        match (old, value) {
            (true, ValueSource::Old(place)) | (false, ValueSource::New(place)) => {
                assert_eq!(place.spelling(), "i");
            }
            other => panic!("{source}: {other:?}"),
        }
        // One read then one write of `i`, the write after the read.
        let events = &elaborated.graph.events;
        let read = events
            .iter()
            .position(|e| matches!(e, Event::Read(_)))
            .unwrap();
        let write = events
            .iter()
            .position(|e| matches!(e, Event::Write { .. }))
            .unwrap();
        assert!(elaborated.graph.sequenced(read, write));
        assert_eq!(events.len(), 2);
    }
}

#[test]
fn cg02_compound_assignment_evaluates_its_place_once() {
    if !clang_available() {
        return;
    }
    let source = "struct S { int a; int arr[4]; }; \
                  int subject(struct S *s, int k) { s->arr[k] += k; return 0; }";
    let elaborated = run(source).unwrap();
    let events = &elaborated.graph.events;
    let path = |event: &Event| {
        matches!(
            event,
            Event::Read(Place::Path { .. })
                | Event::Write {
                    place: Place::Path { .. },
                    ..
                }
        )
    };
    // The address reads `s` and `k` once, the place is read once and written once,
    // and the right operand reads `k`.
    assert_eq!(events.iter().filter(|e| path(e)).count(), 2, "{events:?}");
    assert_eq!(events.iter().filter(|e| object("s")(e)).count(), 1);
    assert_eq!(events.iter().filter(|e| object("k")(e)).count(), 2);
    let write = events
        .iter()
        .position(|e| matches!(e, Event::Write { .. }))
        .unwrap();
    assert_eq!(write, events.len() - 1);
    for before in 0..write {
        assert!(
            elaborated.graph.sequenced(before, write)
                || !matches!(events[before], Event::Read(Place::Path { .. })),
            "{events:?}"
        );
    }
    // The place read and the right operand's read are unsequenced, and commute.
    assert!(!unordered_pairs(&elaborated.graph).is_empty());
    assert_eq!(elaborated.assumptions, vec![Assumption::NoNumericClaim]);
    assert!(
        elaborated
            .obligations
            .iter()
            .any(|o| matches!(o, Obligation::Access(Place::Path { .. })))
    );
}

#[test]
fn cg02_comma_orders_every_left_event_first() {
    if !clang_available() {
        return;
    }
    let source = "int g(int); int subject(int i, int k) { int j = (g(i++), k++, i); return j; }";
    let elaborated = run(source).unwrap();
    let graph = &elaborated.graph;
    let call = calls(graph)[0].0;
    let k_write = graph
        .events
        .iter()
        .position(
            |e| matches!(e, Event::Write { place: Place::Object { name, .. }, .. } if name == "k"),
        )
        .unwrap();
    // Every event of `g(i++)`, the increment included, precedes `k++`, which
    // precedes the final read of `i` and the declaration's write.
    for earlier in 0..=call {
        assert!(graph.sequenced(earlier, k_write), "{graph:?}");
    }
    let j_write = graph.events.len() - 1;
    assert!(graph.sequenced(call, j_write));
    // The value is the last operand's.
    assert!(matches!(elaborated.result, Operand::Void));
    // A literal right operand still orders the left one before a consumer.
    let literal = run("int g(int); int subject(int i) { int j = (g(i), 1); return j; }").unwrap();
    let write = literal.graph.events.len() - 1;
    assert!(literal.graph.sequenced(0, write));
}

#[test]
fn cg02_unlisted_and_out_of_scope_forms_are_refused_by_name() {
    if !clang_available() {
        return;
    }
    // Card CG06 (rule 10z) flipped the three value-connective rows that stood
    // here (`value &&`, `value ||`, `conditional`, each refused by name as
    // CG06's): they are elaborated as branch regions, pinned by
    // `cg06_region_vectors_match_the_elaborator`.
    for (source, form) in [
        (
            "int subject(int *p) { p++; int x = 0; x = *p++; return x; }",
            "pointer arithmetic",
        ),
        (
            "int subject(void (*f)(int), int a) { int x = 0; x = (f(a), a); return x; }",
            "indirect call",
        ),
        (
            "int subject(volatile int v) { int x = 0; x = v++; return x; }",
            "volatile access",
        ),
        // Card CG07 (rule 11g) flipped the `generic selection` and
        // `statement expression` rows that stood here: the selected
        // association and a straight-line block are elaborated, pinned by
        // `cg07_selection_and_block_elaboration`; a block with a control
        // statement keeps a refusal by name.
        (
            "int subject(int a) { int x = 0; x = ({ if (a) a++; a; }); return x; }",
            "statement expression control",
        ),
        (
            "struct P { int a; }; int subject(int a) { int x = 0; x = (struct P){ a++ }.a; return x; }",
            "compound literal",
        ),
    ] {
        assert_eq!(run(source).unwrap_err(), refused(form), "{source}");
        assert!(matches!(disposition(form), Some(Disposition::Refused(_))));
    }
    // A pointer-valued store is elaborated with its class; route G refuses it.
    let pointer = run("int subject(int *p, int *q) { int *r; r = (p = q); return 0; }").unwrap();
    assert!(
        pointer
            .graph
            .events
            .iter()
            .any(|e| matches!(e, Event::Write { pointer: true, .. }))
    );
}

#[test]
fn cg02_route_t_names_each_value_form() {
    use crate::typed_source::{SourceImportProfile, SourceResult, import_source_functions};
    if !clang_available() {
        return;
    }
    for (source, form) in [
        (
            "int subject(int a) { int x; int y; x = (y = a); return x; }",
            "assignment value",
        ),
        (
            "int subject(int a) { int j = a++; return j; }",
            "post increment",
        ),
        (
            "int subject(int a) { int j = --a; return j; }",
            "pre decrement",
        ),
        ("int subject(int a, int b) { return (a, b); }", "comma"),
        (
            "int subject(int a) { int x = 1; return x += a; }",
            "compound assignment value",
        ),
    ] {
        let results = import_source_functions(
            &C11TranslationUnit {
                source,
                ..Default::default()
            },
            "cg02",
            &["subject"],
            &SourceImportProfile {
                records: &[],
                sizeof_types: &["int"],
                signature_constraints: &[],
                restricted_calls: &[],
            },
        )
        .unwrap();
        match results.into_iter().next() {
            Some(SourceResult::Unknown { reason, .. }) => {
                assert_eq!(reason, t_refusal(form), "{source}")
            }
            other => panic!("{source}: {other:?}"),
        }
    }
}

/// The mechanical binding of `proof/QCore/ElaborationCore.lean`.
#[test]
fn cg02_lean_vectors_match_the_rust_tables() {
    let lean = include_str!("../../../../proof/QCore/ElaborationCore.lean");
    let block = |start: &str| {
        let body = lean.split(start).nth(1).expect(start);
        body[..body.find("\n]").unwrap()].to_owned()
    };
    // formTable = FORM_TABLE.
    let rows = block("def formTable : List (String × Disposition) := [")
        .lines()
        .filter(|line| line.trim_start().starts_with('('))
        .map(|line| {
            let (form, rest) = line.split('"').nth(1).map(|form| (form, line)).unwrap();
            let disposition = if rest.contains(".admitted") {
                Disposition::Admitted
            } else if rest.contains(".sequenced") {
                Disposition::Sequenced
            } else if rest.contains(".branching") {
                Disposition::Branching
            } else {
                let card = rest.split('"').nth(3).unwrap();
                Disposition::Refused(
                    FORM_TABLE
                        .iter()
                        .find_map(|(_, d)| match d {
                            Disposition::Refused(c) if *c == card => Some(*c),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("unknown card {card}")),
                )
            };
            (form.to_owned(), disposition)
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), FORM_TABLE.len());
    for ((form, disposition), (rust_form, rust_disposition)) in rows.iter().zip(FORM_TABLE) {
        assert_eq!((form.as_str(), *disposition), (rust_form, rust_disposition));
    }
    // commuteVectors against `commutes` on objects numbered by declaration.
    let event = |text: &str| -> Event {
        let text = text.trim().trim_start_matches('(').trim();
        if text == ".call" {
            return Event::Call { callee: "f".into() };
        }
        let (kind, number) = text.trim_start_matches('.').split_once(' ').unwrap();
        let place = Place::Object {
            decl: number.to_owned(),
            name: format!("v{number}"),
        };
        match kind {
            "read" => Event::Read(place),
            "write" => Event::Write {
                place,
                pointer: false,
            },
            other => panic!("unknown Lean event {other}"),
        }
    };
    let mut count = 0;
    for line in block("def commuteVectors : List (Ev × Ev × Bool) := [").lines() {
        let line = line.trim().trim_end_matches(',');
        if !line.starts_with('(') {
            continue;
        }
        let fields = line.trim_end_matches(')').split(", ").collect::<Vec<_>>();
        let expected = fields[2] == "true";
        let decided =
            commutes(&event(fields[0]), &event(fields[1]), &|_| true) == Commutation::Commutes;
        assert_eq!(decided, expected, "{line}");
        count += 1;
    }
    assert_eq!(count, 10);
    // orderVectors: each C source through Clang and `elaborate`.
    if !clang_available() {
        return;
    }
    let vectors = block("def orderVectors : List (String × Expr × Bool) := [");
    let mut count = 0;
    for row in vectors.split("\n  (\"").skip(1) {
        let (source, rest) = row.split_once('"').unwrap();
        let expected = rest
            .trim_end()
            .trim_end_matches(',')
            .trim_end_matches(')')
            .ends_with("true");
        assert_eq!(run(source).is_ok(), expected, "{source}: {:?}", run(source));
        count += 1;
    }
    assert_eq!(count, 10);
}

/// Card CG06 (rule 10z): the single-source `region`, `exclusive` and `control`
/// tables (`vectors/value_connectives.vectors.json`, generated to
/// `QCore.Vectors.ValueConnectivesVectors`) checked against `elaborate` and
/// `commutes`.
#[test]
fn cg06_region_vectors_match_the_elaborator() {
    use crate::decision_vectors;

    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/value_connectives.vectors.json"
    ));

    // control: Branch and Merge commute with every event kind.
    let place = Place::Object {
        decl: "0".into(),
        name: "v0".into(),
    };
    let event = |name: &str| match name {
        "branch" => Event::Branch,
        "merge" => Event::Merge,
        "read" => Event::Read(place.clone()),
        "write" => Event::Write {
            place: place.clone(),
            pointer: false,
        },
        "call" => Event::Call { callee: "f".into() },
        other => panic!("unknown Lean event {other}"),
    };
    let control_results = vf.assert_table(
        "control",
        |row| {
            let lhs = row.str("lhs");
            let rhs = row.str("rhs");
            let forward = commutes(&event(lhs), &event(rhs), &|_| true) == Commutation::Commutes;
            let reverse = commutes(&event(rhs), &event(lhs), &|_| true) == Commutation::Commutes;
            assert_eq!(
                forward, reverse,
                "asymmetric control commutation: {lhs} / {rhs}"
            );
            forward
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(control_results.len(), 4);
    if !clang_available() {
        return;
    }

    // region: the one region's form and its event counts.
    let region_results = vf.assert_table(
        "region",
        |row| {
            let source = row.str("source");
            let form = row.str("form");
            let cond_expected = usize::try_from(row.nat("condition_events")).unwrap();
            let arm0_expected = usize::try_from(row.nat("true_arm_events")).unwrap();
            let elaborated = run(source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
            let [region] = elaborated.branches.as_slice() else {
                panic!("{source}: {:?}", elaborated.branches);
            };
            assert_eq!(region.form, form, "{source}");
            assert_eq!(
                [region.condition.len(), region.arms[0].len()],
                [cond_expected, arm0_expected],
                "{source}"
            );
            // The branch follows the deciding operand, each arm follows the
            // branch, and the merge follows both arms.
            let graph = &elaborated.graph;
            assert!(
                region
                    .condition
                    .iter()
                    .all(|&e| graph.sequenced(e, region.branch))
            );
            for arm in &region.arms {
                assert!(arm.iter().all(|&e| graph.sequenced(region.branch, e)));
                assert!(arm.iter().all(|&e| graph.sequenced(e, region.merge)));
            }
            for &a in &region.arms[0] {
                for &b in &region.arms[1] {
                    assert!(graph.excluded(a, b), "{source}");
                }
            }
            assert!(matches!(elaborated.result, Operand::Value { .. }));
            u64::try_from(region.arms[1].len()).unwrap()
        },
        decision_vectors::VectorRow::expected_nat,
    );
    assert_eq!(region_results.len(), 5);

    // exclusive: the order check's admission.
    let exclusive_results = vf.assert_table(
        "exclusive",
        |row| run(row.str("source")).is_ok(),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(exclusive_results.len(), 4);
}

/// Card CG06 (rule 10z): the GNU omitted middle operand is evaluated once:
/// its events precede the branch and no arm repeats them.
#[test]
fn cg06_omitted_middle_evaluates_once() {
    if !clang_available() {
        return;
    }
    let elaborated =
        run("int f(void); int subject(int a) { int x = 0; x = a ?: f(); return x; }").unwrap();
    let [region] = elaborated.branches.as_slice() else {
        panic!("{:?}", elaborated.branches);
    };
    assert_eq!(region.form, "omitted-middle conditional");
    let reads_of_a = elaborated
        .graph
        .events
        .iter()
        .filter(|event| object("a")(event))
        .count();
    assert_eq!(reads_of_a, 1, "{:?}", elaborated.graph.events);
    assert!(region.arms[0].is_empty());
    assert!(
        region.arms[1]
            .iter()
            .any(|&e| matches!(elaborated.graph.events[e], Event::Call { .. }))
    );
}

/// Card CG08-CASTS-AND-TYPE-QUERIES (rule 11b): the representation rows and
/// the type-query operand classes, through the route-free context (which
/// proves no pointer untracked).
#[test]
fn cg08_casts_and_type_queries_are_elaborated_by_their_rows() {
    if !clang_available() {
        return;
    }
    // Admitted: the call is the only event besides its operands' reads.
    for source in [
        "void f(const char *p, int n); void subject(void) { f(((void *)0), 1); }",
        "void f(_Bool b); void subject(void *p) { f(p); }",
        "void f(void *p); void subject(unsigned long v) { f((void *)v); }",
        "void f(int b); void subject(double d) { f((_Bool)d); }",
        "void f(unsigned long n); void subject(int *p) { f(sizeof(*p)); }",
        "int g(void); void f(unsigned long n); void subject(void) { f(sizeof(g())); }",
        "void f(unsigned long n); void subject(int n) { f(sizeof(int[n])); }",
    ] {
        let elaborated = run(source).unwrap_or_else(|refusal| panic!("{source}: {refusal:?}"));
        let events = &elaborated.graph.events;
        let calls = events
            .iter()
            .filter(|event| matches!(event, Event::Call { .. }))
            .count();
        assert_eq!(calls, 1, "{source}: {events:?}");
        assert!(
            events
                .iter()
                .all(|event| matches!(event, Event::Call { .. } | Event::Read(_))),
            "{source}: {events:?}"
        );
    }
    // A pointer the context does not prove untracked escapes as an integer.
    match run("void f(unsigned long n); void subject(void *p) { f((unsigned long)p); }") {
        Err(Refusal::PointerEscape(name)) => assert_eq!(name, "p"),
        other => panic!("{other:?}"),
    }
    // An evaluated operand with a store refuses.
    assert_eq!(
        run("void f(unsigned long n); void subject(int n) { f(sizeof(char[n++])); }").err(),
        Some(refused("type query operand"))
    );
}

/// Card CG07-GENERIC-AND-STATEMENT-EXPRESSIONS (rule 11g): only Clang's
/// selected association is elaborated; a straight-line statement expression
/// is its inner full expressions in order, each inner object's lifetime from
/// its declaration to after the value, and the whole before its value's use.
#[test]
fn cg07_selection_and_block_elaboration() {
    if !clang_available() {
        return;
    }
    // The selected association's increment, and nothing of the controlling
    // expression's or the unselected association's.
    let selected = run(
        "int subject(int a, int b) { int x = 0; x = _Generic(b++, int: a++, default: b--); return x; }",
    )
    .unwrap();
    assert!(selected.graph.events.iter().any(object("a")));
    assert!(
        !selected.graph.events.iter().any(object("b")),
        "{selected:?}"
    );
    let selected = run(
        "int subject(int a, long b) { int x = 0; x = _Generic(b, int: a++, default: 7); return x; }",
    )
    .unwrap();
    assert!(
        !selected.graph.events.iter().any(object("a")),
        "{selected:?}"
    );
    // A block: `t`'s lifetime starts, `t` is written, read into the value,
    // then its lifetime ends, all before the write of `x`.
    let block =
        run("int subject(int a) { int x = 0; x = ({ int t = a; t + 1; }); return x; }").unwrap();
    let events = &block.graph.events;
    let position = |wanted: &dyn Fn(&Event) -> bool| events.iter().position(wanted).unwrap();
    let named =
        |place: &Place, wanted: &str| matches!(place, Place::Object { name, .. } if name == wanted);
    let start = position(&|e| matches!(e, Event::LifetimeStart(p) if named(p, "t")));
    let end = position(&|e| matches!(e, Event::LifetimeEnd(p) if named(p, "t")));
    let store = position(&|e| matches!(e, Event::Write { place, .. } if named(place, "x")));
    assert!(block.graph.sequenced(start, end));
    assert!(block.graph.sequenced(end, store), "{block:?}");
    // Inner full expressions are sequenced: `a++; a++;` inside a block is no
    // unsequenced pair.
    assert!(run("int subject(int a) { int x = 0; x = ({ a++; a++; a; }); return x; }").is_ok());
    // The block is unsequenced with a sibling operand: a write inside it
    // against a read of the same object outside is refused.
    assert!(matches!(
        run("int subject(int a) { int x = 0; x = a + ({ a = 2; 1; }); return x; }"),
        Err(Refusal::UnsequencedConflict(_))
    ));
    // A pointer value where the block takes an inner address: refused (the
    // elaborator reads no `&` or array decay at all today; `InnerEscape`
    // stands behind them).
    for source in [
        "int *subject(void) { int *p = 0; p = ({ int t = 1; &t; }); return p; }",
        "int *subject(void) { int *p = 0; p = ({ int a[2]; a; }); return p; }",
        "int *subject(void) { int *p = 0; p = ({ int t = 1; int *q = &t; q; }); return p; }",
    ] {
        assert!(run(source).is_err(), "{source}");
    }
    assert_eq!(
        run("int subject(int a) { int x = 0; x = ({ while (a) a--; a; }); return x; }").err(),
        Some(refused("statement expression control"))
    );
}

/// `proof/QCore/StatementExpressions.lean`'s `lifetimeVectors` against
/// `commutes`: a lifetime event touches its own object only.
#[test]
fn cg07_lifetime_vectors_match_commutes() {
    let lean = include_str!("../../../../proof/QCore/StatementExpressions.lean");
    let body = lean
        .split("def lifetimeVectors : List (LEv × LEv × Bool) := [")
        .nth(1)
        .unwrap();
    let body = &body[..body.find("\n]").unwrap()];
    let place = |n: &str| Place::Object {
        decl: n.to_owned(),
        name: format!("o{n}"),
    };
    let event = |text: &str| -> Event {
        let text = text.trim().trim_start_matches('(').trim();
        let (head, arg) = text.split_once(' ').unwrap();
        let p = place(arg.trim().trim_end_matches(')'));
        match head {
            ".start" => Event::LifetimeStart(p),
            ".stop" => Event::LifetimeEnd(p),
            ".read" => Event::Read(p),
            ".write" => Event::Write {
                place: p,
                pointer: false,
            },
            other => panic!("unknown {other}"),
        }
    };
    let mut rows = 0;
    for line in body.lines().map(str::trim).filter(|l| l.starts_with('(')) {
        let fields = line
            .trim_end_matches(',')
            .trim_end_matches(')')
            .split(", ")
            .collect::<Vec<_>>();
        let (a, b) = (event(fields[0]), event(fields[1]));
        let expected = fields[2].trim() == "true";
        let decided = commutes(&a, &b, &|_| true) == Commutation::Commutes;
        assert_eq!(decided, expected, "{line}");
        rows += 1;
    }
    assert!(rows >= 6);
}

/// Card `ELABORATION-PATH-REVERSED-SUBSCRIPT`: `select_subscript_side` over the
/// decision vectors shared with `QCore.ElaborationPathReversedSubscript`.
#[test]
fn reversed_subscript_decision_vectors_hold() {
    let vectors = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/elaboration.vectors.json"
    ));
    let mut harness = vectors.harness();
    let operand = |name: &str| match name {
        "pointer" => SubscriptOperand::Pointer,
        "integer" => SubscriptOperand::Integer,
        "other" => SubscriptOperand::Other,
        other => panic!("unknown operand {other}"),
    };
    let rows = harness.assert_table(
        "subscript_side",
        |row| select_subscript_side(operand(row.str("lhs")), operand(row.str("rhs"))),
        |row| match row.expected_str() {
            "lhs" => Some(SubscriptSide::Lhs),
            "rhs" => Some(SubscriptSide::Rhs),
            "refused" => None,
            other => panic!("unknown side {other}"),
        },
    );
    assert_eq!(rows.len(), 9);
    harness.finish();
}

/// Card `ELABORATION-PATH-REVERSED-SUBSCRIPT`: `path_place` resolves reversed
/// subscripts `n[p]`, `0[p]`, `n[a]`, `n[q[0]]`, typedef pointers, `enum`
/// indices, and pointer-to-array bases to the exact same `Place` as their
/// normal `base[index]` spellings, and refuses malformed/untyped/ambiguous
/// subscripts fail-closed.
#[test]
fn reversed_subscript_path_place_and_elaboration_track_pointer_base() {
    if !clang_available() {
        return;
    }
    fn first_subscript(node: &Value) -> Option<&Value> {
        if kind(node) == "ArraySubscriptExpr" {
            return Some(node);
        }
        for child in children(node) {
            if let Some(found) = first_subscript(child) {
                return Some(found);
            }
        }
        None
    }

    // Normal `p[n]` vs reversed `n[p]` and `0[p]`: identical `p[]` with indirect = true.
    let f_norm = function("int subject(int *p, int n) { return (0, p[n]); }");
    let f_rev = function("int subject(int *p, int n) { return (0, n[p]); }");
    let f_lit = function("int subject(int *p) { return (0, 0[p]); }");
    let p_norm = path_place(first_subscript(&f_norm).unwrap()).expect("normal p[n]");
    let p_rev = path_place(first_subscript(&f_rev).unwrap()).expect("reversed n[p]");
    let p_lit = path_place(first_subscript(&f_lit).unwrap()).expect("reversed 0[p]");
    assert_eq!(p_norm.spelling(), "p[]");
    assert_eq!(p_rev.spelling(), "p[]");
    assert_eq!(p_lit.spelling(), "p[]");
    assert!(matches!(p_rev, Place::Path { indirect: true, .. }));
    assert!(matches!(p_lit, Place::Path { indirect: true, .. }));

    // Normal `a[n]` vs reversed `n[a]`: identical `a[]` with indirect = false.
    let f_arr_norm = function("int subject(int n) { int a[4] = {0}; return (0, a[n]); }");
    let f_arr_rev = function("int subject(int n) { int a[4] = {0}; return (0, n[a]); }");
    let a_norm = path_place(first_subscript(&f_arr_norm).unwrap()).expect("normal a[n]");
    let a_rev = path_place(first_subscript(&f_arr_rev).unwrap()).expect("reversed n[a]");
    assert_eq!(a_norm.spelling(), "a[]");
    assert_eq!(a_rev.spelling(), "a[]");
    assert!(matches!(
        a_rev,
        Place::Path {
            indirect: false,
            ..
        }
    ));

    // Nested `n[q[0]]` vs `q[0][n]`: identical `q[][]` with indirect = true.
    let f_nest_norm = function("int subject(int **q, int n) { return (0, q[0][n]); }");
    let f_nest_rev = function("int subject(int **q, int n) { return (0, n[q[0]]); }");
    let q_norm = path_place(first_subscript(&f_nest_norm).unwrap()).expect("normal q[0][n]");
    let q_rev = path_place(first_subscript(&f_nest_rev).unwrap()).expect("reversed n[q[0]]");
    assert_eq!(q_norm.spelling(), "q[][]");
    assert_eq!(q_rev.spelling(), "q[][]");
    assert!(matches!(q_rev, Place::Path { indirect: true, .. }));

    // Typedef pointer, enum index, and pointer-to-array (`int (*ap)[4]`).
    let f_td = function(
        "typedef int *intptr; enum E { E0 = 0 }; int subject(intptr r, enum E e) { return (0, e[r]); }",
    );
    let p_td = path_place(first_subscript(&f_td).unwrap()).expect("typedef + enum");
    assert_eq!(p_td.spelling(), "r[]");
    assert!(matches!(p_td, Place::Path { indirect: true, .. }));

    let f_ap = function("int subject(int (*ap)[4], int n) { return (0, n[ap][0]); }");
    let p_ap = path_place(first_subscript(&f_ap).unwrap()).expect("pointer to array");
    assert_eq!(p_ap.spelling(), "ap[][]");
    assert!(matches!(p_ap, Place::Path { indirect: true, .. }));

    // Elaboration of `(0, n[p])` and `x += n[p]` under `Plain` context: the
    // read event and access obligation must name `p[]`, never `n[]`.
    for source in [
        "int subject(int *p, int n) { return (0, n[p]); }",
        "int subject(int *p, int n) { int x = 0; x += n[p]; return x; }",
    ] {
        let elab = run(source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        let has_p_read = elab.graph.events.iter().any(|event| {
            matches!(
                event,
                Event::Read(Place::Path {
                    spelling,
                    indirect: true,
                    ..
                }) if spelling == "p[]"
            )
        });
        let has_n_path = elab.graph.events.iter().any(|event| {
            matches!(
                event,
                Event::Read(Place::Path { spelling, .. }) if spelling == "n[]"
            )
        });
        assert!(
            has_p_read,
            "{source}: missing p[] read in {:?}",
            elab.graph.events
        );
        assert!(
            !has_n_path,
            "{source}: erroneously rooted at n[] in {:?}",
            elab.graph.events
        );
    }

    // `address_reads` on `a[n[p]]` inside an elaborated comma expression:
    // the address read of `n[p]` must resolve to `p[]`, never `n[]`.
    let addr_elab =
        run("int subject(int *p, int n) { int a[4] = {0}; return (0, a[n[p]]); }").unwrap();
    let addr_has_p = addr_elab.address_reads.iter().any(|&id| {
        matches!(
            &addr_elab.graph.events[id],
            Event::Read(Place::Path {
                spelling,
                indirect: true,
                ..
            }) if spelling == "p[]"
        )
    });
    let addr_has_n_path = addr_elab.address_reads.iter().any(|&id| {
        matches!(
            &addr_elab.graph.events[id],
            Event::Read(Place::Path { spelling, .. }) if spelling == "n[]"
        )
    });
    assert!(
        addr_has_p,
        "address_reads must track p[] in {:?}",
        addr_elab.graph.events
    );
    assert!(
        !addr_has_n_path,
        "address_reads must not root n[p] at n[] in {:?}",
        addr_elab.graph.events
    );

    // Malformed / untyped / ambiguous synthetic `ArraySubscriptExpr` nodes
    // must be refused fail-closed.
    let decl = |name: &str, id: &str, ty: Option<&str>| {
        let mut inner = serde_json::json!({
            "kind": "DeclRefExpr",
            "referencedDecl": {"kind": "ParmVarDecl", "name": name, "id": id}
        });
        if let Some(ty) = ty {
            inner["type"] = serde_json::json!({"qualType": ty});
        }
        let mut cast = serde_json::json!({
            "kind": "ImplicitCastExpr",
            "castKind": "LValueToRValue",
            "inner": [inner]
        });
        if let Some(ty) = ty {
            cast["type"] = serde_json::json!({"qualType": ty});
        }
        cast
    };
    for bad in [
        // Missing type on both children.
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("p", "0x1", None), decl("n", "0x2", None)]
        }),
        // Missing type on LHS only.
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("n", "0x2", None), decl("p", "0x1", Some("int *"))]
        }),
        // Both pointers.
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("p", "0x1", Some("int *")), decl("q", "0x2", Some("int *"))]
        }),
        // Both integers.
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("m", "0x1", Some("int")), decl("n", "0x2", Some("int"))]
        }),
        // Floating-point index.
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("f", "0x1", Some("double")), decl("p", "0x2", Some("int *"))]
        }),
        // Wrong arity (single child).
        serde_json::json!({
            "kind": "ArraySubscriptExpr",
            "inner": [decl("p", "0x1", Some("int *"))]
        }),
    ] {
        assert!(
            matches!(path_place(&bad), Err(Refusal::Place(_))),
            "expected fail-closed refusal for {bad}"
        );
    }
}

#[test]
fn cg22_designator_actual_and_builtin_are_distinguished_from_indirect_calls() {
    if !clang_available() {
        return;
    }
    // Function designator passed as an actual (`FunctionToPointerDecay` outside
    // a direct `CallExpr` callee) is refused under its own CG22 label.
    let designator = run(
        "void helper(void *p); int register_cb(void (*cb)(void *)); \
         int subject(void) { int x = 0; x = register_cb(helper); return x; }",
    )
    .unwrap_err();
    assert_eq!(designator, Refusal::FunctionDesignator);
    assert_eq!(designator.reason(), "function designator value (CG22)");

    // Unmodeled compiler builtin (`BuiltinFnToFnPtr`) is refused under CG21's
    // builtin boundary rather than as an indirect call.
    let builtin = run("int subject(unsigned int a) { int x = 0; x = __builtin_clz(a); return x; }")
        .unwrap_err();
    assert_eq!(builtin, Refusal::BuiltinCall("__builtin_clz".to_owned()));
    assert_eq!(builtin.reason(), "builtin call `__builtin_clz` (CG21)");

    // Genuine indirect calls (`fp(a)`, `(*fp)(a)`, `s->cb(a)`) keep `"indirect call (CG22)"`.
    for source in [
        "int subject(void (*fp)(int), int a) { int x = 0; x = (fp(a), a); return x; }",
        "int subject(void (*fp)(int), int a) { int x = 0; x = ((*fp)(a), a); return x; }",
        "struct S { void (*cb)(int); }; \
         int subject(struct S *s, int a) { int x = 0; x = (s->cb(a), a); return x; }",
    ] {
        let indirect = run(source).unwrap_err();
        assert_eq!(indirect, refused("indirect call"), "{source}");
        assert_eq!(indirect.reason(), "indirect call (CG22)", "{source}");
        assert_ne!(designator.reason(), indirect.reason());
        assert_ne!(builtin.reason(), indirect.reason());
    }
    assert_ne!(designator.reason(), builtin.reason());

    // Direct call continues to elaborate normally.
    let direct =
        run("int helper(int a); int subject(int a) { int x = 0; x = helper(a); return x; }")
            .expect("direct call elaborates");
    assert!(
        direct
            .graph
            .events
            .iter()
            .any(|event| matches!(event, Event::Call { callee } if callee == "helper"))
    );
}
