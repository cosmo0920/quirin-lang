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

//! Card K3-SELF-OR-LITERAL-ERRMSG-STORE (rule 10v amended): the return
//! comma reading against Clang, and its vectors bound to
//! `QCore.PointerStoreSelfOrNeutral` (`commaVectors`).

use super::*;
use crate::legacy_c::CCompilerDialect;
use crate::typed_access_path::{StatementIndex, enter_source};

const RECORDS: &str = "struct S { char *name; int n; };\nint f(void);\n";

/// A return value spelling in `int h(struct S *s, int n)` and whether
/// [`store_and_constant`] reads it.
pub(crate) const COMMA_VECTORS: &[(&str, bool)] = &[
    ("(s->name = s->name ? s->name : \"x\"), 0", true),
    ("(s->name = 0), 0", true),
    ("(s->name = \"x\"), -1", true),
    ("((s->name = \"x\")), (0)", true),
    ("(s->name = \"x\"), n", false),
    ("(s->n = 1), 0", false),
    ("(s->name = \"x\"), (s->name = \"y\"), 0", false),
    ("(s->name += 1), 0", false),
    ("(f()), 0", false),
];

fn returns(node: &Value, out: &mut Vec<Value>) {
    if kind(node) == "ReturnStmt" {
        out.push(children(node)[0].clone());
    }
    for child in children(node) {
        returns(child, out);
    }
}

fn returned_values(source: &str, function: &str) -> Vec<Value> {
    let _scope = enter_source(source, CCompilerDialect::C11, None);
    let index = StatementIndex::read(function).expect("typed function");
    let mut found = Vec::new();
    returns(&index.function, &mut found);
    found
}

#[test]
fn every_comma_vector_is_clangs_reading() {
    if crate::clang_command().is_err() {
        return;
    }
    let body = COMMA_VECTORS
        .iter()
        .map(|(spelling, _)| format!("\n return {spelling};"))
        .collect::<String>();
    let found = returned_values(
        &format!("{RECORDS} int h(struct S *s, int n) {{{body}\n }}"),
        "h",
    );
    assert_eq!(found.len(), COMMA_VECTORS.len());
    for (value, (spelling, expected)) in found.iter().zip(COMMA_VECTORS) {
        assert_eq!(store_and_constant(value).is_some(), *expected, "{spelling}");
    }
}

/// nanopb's `bool` functions: C converts the whole comma to `_Bool`.
#[test]
fn the_integral_conversion_of_the_whole_return_is_read() {
    if crate::clang_command().is_err() {
        return;
    }
    let found = returned_values(
        &format!(
            "{RECORDS} _Bool h(struct S *s) {{ return (s->name = s->name ? s->name : \"x\"), 0; }}"
        ),
        "h",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(kind(&found[0]), "ImplicitCastExpr");
    assert!(store_and_constant(&found[0]).is_some());
}

/// The mechanical binding of `proof/QCore/PointerStoreSelfOrNeutral.lean`:
/// its comma vectors are the Rust ones, row by row.
#[test]
fn comma_lean_vectors_match_the_rust_table() {
    let lean = include_str!("../../../../proof/QCore/PointerStoreSelfOrNeutral.lean");
    let table = lean
        .split("def commaVectors : List (String × Bool) := [")
        .nth(1)
        .expect("commaVectors");
    let table = &table[..table.find("\n]").expect("end of vectors")];
    let rows = table
        .lines()
        .filter(|line| line.trim_start().starts_with("(\""))
        .map(|line| {
            let line = line.trim().trim_end_matches(',');
            let line = &line[2..line.len() - 1];
            let (spelling, read) = line.rsplit_once("\", ").expect("spelling");
            (spelling.replace("\\\"", "\""), read.trim() == "true")
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), COMMA_VECTORS.len());
    for (row, vector) in rows.iter().zip(COMMA_VECTORS) {
        assert_eq!(row.0, vector.0);
        assert_eq!(row.1, vector.1, "{}", vector.0);
    }
}
