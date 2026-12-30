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

//! Card OUT-SLOT-DIRECT-GLOBAL-STORE: `keeps` against the single-source
//! decision vectors `tests/vectors/out_slot_direct_global_store.vectors.json`
//! (decided in Lean by `QCore.Vectors.OutSlotDirectGlobalStoreVectors`), and
//! `DirectGlobalFrame::collect` over hand-written Clang AST fragments.

use super::*;
use crate::decision_vectors;

fn mention(spelling: &str) -> Mention {
    match spelling {
        "automatic" => Mention::Automatic,
        "pointerFreeStaticRead" => Mention::PointerFreeStaticRead,
        "staticOther" => Mention::StaticOther,
        "indirectCall" => Mention::IndirectCall,
        other => panic!("unknown mention `{other}`"),
    }
}

#[test]
fn decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/out_slot_direct_global_store.vectors.json"
    ));
    let mut harness = vf.harness();
    let kept = harness.assert_table(
        "keep",
        |row| keeps(row.bool("ast_read"), &[mention(row.str("mention"))]),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(kept.len(), 8);
    harness.finish();
}

#[test]
fn every_mention_must_be_excluded_and_ast_read() {
    assert!(keeps(true, &[]));
    assert!(keeps(
        true,
        &[Mention::Automatic, Mention::PointerFreeStaticRead]
    ));
    assert!(!keeps(true, &[Mention::Automatic, Mention::StaticOther]));
    assert!(!keeps(false, &[Mention::Automatic]));
}

fn decl_ref(id: &str, name: &str, ty: &str, line: usize) -> serde_json::Value {
    serde_json::json!({
        "kind": "DeclRefExpr",
        "loc": {"line": line},
        "type": {"qualType": ty},
        "referencedDecl": {"id": id, "kind": "VarDecl", "name": name}
    })
}

fn function_ast(statements: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "kind": "FunctionDecl",
        "name": "r",
        "inner": [
            {"kind": "ParmVarDecl", "id": "0xbuf", "name": "buf", "type": {"qualType": "char **"}},
            {"kind": "CompoundStmt", "inner": statements}
        ]
    })
}

fn line_of(node: &serde_json::Value) -> Option<usize> {
    node["loc"]["line"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
}

#[test]
fn file_scope_write_poisons_its_statement_line_only() {
    let ast = function_ast(vec![
        serde_json::json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "loc": {"line": 5},
            "inner": [decl_ref("0xg", "g", "char *", 5), {"kind": "IntegerLiteral"}]
        }),
        serde_json::json!({
            "kind": "ImplicitCastExpr",
            "castKind": "LValueToRValue",
            "loc": {"line": 6},
            "inner": [decl_ref("0xlevel", "level", "int", 6)]
        }),
    ]);
    let cfg_lines = BTreeSet::from([4, 5, 6]);
    let frame = DirectGlobalFrame::collect(&ast, &line_of, &cfg_lines);
    assert!(!frame.writes(4));
    assert!(frame.writes(5));
    assert!(!frame.writes(6));
}

#[test]
fn static_and_extern_locals_poison_while_automatic_locals_keep() {
    let ast = function_ast(vec![
        serde_json::json!({
            "kind": "DeclStmt",
            "loc": {"line": 2},
            "inner": [
                {"kind": "VarDecl", "id": "0xauto", "name": "a", "type": {"qualType": "int"}},
                {"kind": "VarDecl", "id": "0xstat", "name": "s", "storageClass": "static",
                 "type": {"qualType": "int"}},
                {"kind": "VarDecl", "id": "0xext", "name": "e", "storageClass": "extern",
                 "type": {"qualType": "char *"}}
            ]
        }),
        serde_json::json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "loc": {"line": 3},
            "inner": [decl_ref("0xauto", "a", "int", 3), {"kind": "IntegerLiteral"}]
        }),
        serde_json::json!({
            "kind": "UnaryOperator",
            "opcode": "++",
            "loc": {"line": 4},
            "inner": [decl_ref("0xstat", "s", "int", 4)]
        }),
        serde_json::json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "loc": {"line": 5},
            "inner": [decl_ref("0xext", "e", "char *", 5), {"kind": "IntegerLiteral"}]
        }),
    ]);
    let cfg_lines = BTreeSet::from([2, 3, 4, 5]);
    let frame = DirectGlobalFrame::collect(&ast, &line_of, &cfg_lines);
    assert!(!frame.writes(3));
    assert!(frame.writes(4));
    assert!(frame.writes(5));
}

#[test]
fn unlocated_or_uncovered_static_mention_fails_closed() {
    let ast = function_ast(vec![serde_json::json!({
        "kind": "BinaryOperator",
        "opcode": "=",
        "loc": {"line": 9},
        "inner": [decl_ref("0xg", "g", "char *", 9), {"kind": "IntegerLiteral"}]
    })]);
    // CFG does not include line 9: must fail closed and poison every line.
    let cfg_lines = BTreeSet::from([4, 5, 6]);
    let frame = DirectGlobalFrame::collect(&ast, &line_of, &cfg_lines);
    assert!(frame.writes(4));
    assert!(frame.writes(0));
}
