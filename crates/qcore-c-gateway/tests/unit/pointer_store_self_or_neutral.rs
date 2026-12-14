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

//! Card K3-SELF-OR-LITERAL-ERRMSG-STORE (rule 10v amended): the
//! self-or-neutral reading against Clang, and its vectors bound to
//! `QCore.PointerStoreSelfOrNeutral`.

use super::*;
use crate::legacy_c::CCompilerDialect;
use crate::pointer_store::{Decision, OwnerClass, decide};
use crate::typed_access_path::{StatementIndex, enter_source};

const RECORDS: &str = "struct S { char *name; char *end; void *state; char *slots[4]; };\n";

/// The reading vectors shared with
/// `proof/QCore/PointerStoreSelfOrNeutral.lean` (`readingVectors`): a
/// statement in `h` (formals `s`, `t` of `struct S *`, `b` of `char *`,
/// integers `n`, `i`), and the reading: `own-then`, `own-else` or `refused`.
pub(crate) const READING_VECTORS: &[(&str, &str)] = &[
    ("s->name = s->name ? s->name : \"x\"", "own-then"),
    ("s->name = (s)->name ? (s)->name : (\"x\")", "own-then"),
    ("s->name = s->name ? \"x\" : s->name", "own-else"),
    ("s->state = s->state ? s->state : 0", "own-then"),
    (
        "s->slots[i] = s->slots[i] ? s->slots[i] : \"x\"",
        "own-then",
    ),
    ("s->name = t->name ? s->name : \"x\"", "refused"),
    ("s->name = n ? s->name : \"x\"", "refused"),
    ("s->name = s->name ? t->name : \"x\"", "refused"),
    ("s->name = s->name ? s->name : b", "refused"),
    ("s->name = s->name ? s->name : s->end", "refused"),
    ("s->name = s->name ? s->end : \"x\"", "refused"),
    ("s->name = s->name ? s->name : s->name", "refused"),
];

/// The class's decision for each owner (`decisionRows`).
const DECISION_ROWS: &[(OwnerClass, Decision)] = &[
    (OwnerClass::Untracked, Decision::Admit),
    (OwnerClass::Tracked, Decision::OwnedField),
    (OwnerClass::Unresolved, Decision::UnresolvedOwner),
];

fn assignments(node: &Value, out: &mut Vec<Value>) {
    if kind(node) == "BinaryOperator" && node["opcode"].as_str() == Some("=") {
        out.push(node.clone());
    }
    for child in children(node) {
        assignments(child, out);
    }
}

#[test]
fn every_reading_vector_is_clangs_reading() {
    if crate::clang_command().is_err() {
        return;
    }
    let body = READING_VECTORS
        .iter()
        .map(|(spelling, _)| format!("\n {spelling};"))
        .collect::<String>();
    let source =
        format!("{RECORDS} void h(struct S *s, struct S *t, char *b, int n, int i) {{{body}\n }}");
    let _scope = enter_source(&source, CCompilerDialect::C11, None);
    let index = StatementIndex::read("h").expect("typed function");
    let mut found = Vec::new();
    assignments(&index.function, &mut found);
    assert_eq!(found.len(), READING_VECTORS.len());
    for (node, (spelling, expected)) in found.iter().zip(READING_VECTORS) {
        let pair = children(node);
        let destination = crate::typed_place::read_place(&pair[0], &index.fields)
            .unwrap_or_else(|refusal| panic!("{spelling}: {refusal:?}"));
        let got = read(&pair[0], &pair[1], &destination, &index.fields)
            .map_or("refused", |chosen| chosen.arm.code());
        assert_eq!(got, *expected, "{spelling}");
        // The store's classification is the class exactly when read.
        let (reading, _) =
            crate::pointer_store::classify_store(&pair[0], &pair[1], &destination, &index.fields);
        assert_eq!(
            reading.class == ValueClass::SelfOrNeutral,
            *expected != "refused",
            "{spelling}"
        );
    }
}

#[test]
fn the_class_is_neutral_and_decided_by_the_owner() {
    assert!(ValueClass::SelfOrNeutral.neutral());
    for (owner, decision) in DECISION_ROWS {
        assert_eq!(decide(ValueClass::SelfOrNeutral, false, *owner), *decision);
    }
}

/// The mechanical binding of `proof/QCore/PointerStoreSelfOrNeutral.lean`:
/// its reading vectors and decision rows are the Rust ones, row by row.
#[test]
fn self_or_neutral_lean_vectors_match_the_rust_tables() {
    let lean = include_str!("../../../../proof/QCore/PointerStoreSelfOrNeutral.lean");
    let table = lean
        .split("def readingVectors : List (String × Reading) := [")
        .nth(1)
        .expect("readingVectors");
    let table = &table[..table.find("\n]").expect("end of vectors")];
    let rows = table
        .lines()
        .filter(|line| line.trim_start().starts_with("(\""))
        .map(|line| {
            let line = line.trim().trim_end_matches(',');
            let line = &line[2..line.len() - 1];
            let (spelling, reading) = line.rsplit_once("\", ").expect("spelling");
            let reading = match reading.trim() {
                ".ownThen" => "own-then",
                ".ownElse" => "own-else",
                ".refused" => "refused",
                other => panic!("unknown reading {other}"),
            };
            (spelling.replace("\\\"", "\""), reading)
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), READING_VECTORS.len());
    for (row, vector) in rows.iter().zip(READING_VECTORS) {
        assert_eq!(row.0, vector.0);
        assert_eq!(row.1, vector.1, "{}", vector.0);
    }
    let decisions = lean
        .split("def decisionRows : List (OwnerClass × Decision) := [")
        .nth(1)
        .expect("decisionRows");
    let decisions = &decisions[..decisions.find("\n]").expect("end of rows")];
    let rows = decisions
        .lines()
        .filter(|line| line.trim_start().starts_with("(."))
        .map(|line| line.trim().trim_end_matches(',').to_owned())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), DECISION_ROWS.len());
    for (row, (owner, decision)) in rows.iter().zip(DECISION_ROWS) {
        let lean_decision = match decision {
            Decision::Admit => "admit",
            Decision::OwnedField => "ownedField",
            Decision::UnresolvedOwner => "unresolvedOwner",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(row, &format!("(.{}, .{lean_decision})", owner.code()));
    }
}
