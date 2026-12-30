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

//! Card FQ-30 (rule 11ra): `keeps` and `mention_excluded` against the
//! single-source decision vectors
//! `tests/vectors/out_slot_call_global_reach.vectors.json`, which the
//! generated `QCore.Vectors.OutSlotCallGlobalReachVectors` decides with
//! `keepsOne` and `mentionExcluded`; and the body reading over hand-written
//! Clang AST fragments.

use super::*;
use crate::decision_vectors;

fn callee(spelling: &str) -> Callee {
    match spelling {
        "bodiless" => Callee::Bodiless,
        "globalFree" => Callee::GlobalFree,
        "reaching" => Callee::Reaching,
        "indirect" => Callee::Indirect,
        "ambiguous" => Callee::Ambiguous,
        "unread" => Callee::Unread,
        other => panic!("unknown callee class `{other}`"),
    }
}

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
        "../vectors/out_slot_call_global_reach.vectors.json"
    ));
    let mut harness = vf.harness();
    let kept = harness.assert_table(
        "keep",
        |row| keeps(row.bool("actual_reaches"), &[callee(row.str("callee"))]),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(kept.len(), 12);
    let excluded = harness.assert_table(
        "mention",
        |row| mention_excluded(mention(row.str("mention"))),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(excluded.len(), 4);
    let borrow_frame = harness.assert_table(
        "rests_on_borrow_frame",
        |row| rests_on_borrow_frame(row.bool("actual_reaches"), &[callee(row.str("callee"))]),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(borrow_frame.len(), 12);
    harness.finish();
}

#[test]
fn every_named_function_must_be_excluded() {
    assert!(keeps(false, &[]));
    assert!(keeps(false, &[Callee::Bodiless, Callee::GlobalFree]));
    assert!(!keeps(false, &[Callee::Bodiless, Callee::Reaching]));
    assert!(!keeps(true, &[Callee::GlobalFree]));
    assert!(!rests_on_borrow_frame(false, &[]));
    assert!(!rests_on_borrow_frame(false, &[Callee::GlobalFree]));
    assert!(rests_on_borrow_frame(
        false,
        &[Callee::GlobalFree, Callee::Bodiless]
    ));
    assert!(!rests_on_borrow_frame(
        false,
        &[Callee::Bodiless, Callee::Reaching]
    ));
    assert!(!rests_on_borrow_frame(true, &[Callee::Bodiless]));
}

fn global(name: &str, ty: &str) -> serde_json::Value {
    serde_json::json!({
        "kind": "DeclRefExpr",
        "type": {"qualType": ty},
        "referencedDecl": {"id": format!("0x{name}"), "kind": "VarDecl", "name": name}
    })
}

fn body(statements: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "kind": "FunctionDecl",
        "name": "f",
        "inner": [
            {"kind": "ParmVarDecl", "id": "0xk", "name": "k", "type": {"qualType": "int"}},
            {"kind": "CompoundStmt", "inner": statements}
        ]
    })
}

#[test]
fn a_pointer_free_read_is_global_free_and_a_write_is_not() {
    let read = body(vec![serde_json::json!({
        "kind": "ImplicitCastExpr", "castKind": "LValueToRValue",
        "inner": [global("level", "int")]
    })]);
    assert!(read_body(&read).own_free);
    let write = body(vec![serde_json::json!({
        "kind": "BinaryOperator", "opcode": "=",
        "inner": [global("g", "char *"), {"kind": "IntegerLiteral"}]
    })]);
    assert!(!read_body(&write).own_free);
    let pointer_read = body(vec![serde_json::json!({
        "kind": "ImplicitCastExpr", "castKind": "LValueToRValue",
        "inner": [global("g", "char *")]
    })]);
    assert!(!read_body(&pointer_read).own_free);
    let address = body(vec![serde_json::json!({
        "kind": "UnaryOperator", "opcode": "&", "inner": [global("level", "int")]
    })]);
    assert!(!read_body(&address).own_free);
}

#[test]
fn a_static_local_is_not_automatic_and_a_formal_is() {
    let formal = body(vec![serde_json::json!({
        "kind": "BinaryOperator", "opcode": "=",
        "inner": [
            {"kind": "DeclRefExpr", "type": {"qualType": "int"},
             "referencedDecl": {"id": "0xk", "kind": "VarDecl", "name": "k"}},
            {"kind": "IntegerLiteral"}
        ]
    })]);
    assert!(read_body(&formal).own_free);
    let local_static = body(vec![
        serde_json::json!({"kind": "DeclStmt", "inner": [
            {"kind": "VarDecl", "id": "0xs", "name": "s", "storageClass": "static",
             "type": {"qualType": "char *"}}
        ]}),
        serde_json::json!({
            "kind": "BinaryOperator", "opcode": "=",
            "inner": [
                {"kind": "DeclRefExpr", "type": {"qualType": "char *"},
                 "referencedDecl": {"id": "0xs", "kind": "VarDecl", "name": "s"}},
                {"kind": "IntegerLiteral"}
            ]
        }),
    ]);
    assert!(!read_body(&local_static).own_free);
}

#[test]
fn calls_and_designators_are_named_and_an_indirect_call_reaches() {
    let callback = body(vec![serde_json::json!({
        "kind": "CallExpr",
        "inner": [
            {"kind": "ImplicitCastExpr", "inner": [
                {"kind": "DeclRefExpr",
                 "referencedDecl": {"kind": "FunctionDecl", "name": "run"}}
            ]},
            {"kind": "ImplicitCastExpr", "inner": [
                {"kind": "DeclRefExpr",
                 "referencedDecl": {"kind": "FunctionDecl", "name": "cb"}}
            ]}
        ]
    })]);
    let read = read_body(&callback);
    assert!(read.own_free);
    assert_eq!(
        read.names,
        BTreeSet::from(["cb".to_owned(), "run".to_owned()])
    );
    let indirect = body(vec![serde_json::json!({
        "kind": "CallExpr",
        "inner": [
            {"kind": "ImplicitCastExpr", "castKind": "LValueToRValue", "inner": [
                {"kind": "DeclRefExpr", "type": {"qualType": "void (*)(void)"},
                 "referencedDecl": {"id": "0xk", "kind": "VarDecl", "name": "k"}}
            ]}
        ]
    })]);
    assert!(!read_body(&indirect).own_free);
}
