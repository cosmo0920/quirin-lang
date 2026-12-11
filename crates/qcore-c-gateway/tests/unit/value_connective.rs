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

//! Unit tests of card CG06's value-region reading (gateway rule 10z) and the
//! mechanical binding to `proof/QCore/ValueConnectives.lean`.

use super::*;
use crate::decision_vectors;

const LEAN: &str = include_str!("../../../../proof/QCore/ValueConnectives.lean");
const VECTORS_JSON: &str = include_str!("../vectors/value_connectives.vectors.json");

fn block(start: &str) -> String {
    let body = LEAN.split(start).nth(1).expect(start);
    body[..body.find("\n]").unwrap()].to_owned()
}

#[test]
fn cg06_admission_table() {
    let vf = decision_vectors::VectorFile::from_json(VECTORS_JSON);
    let results = vf.assert_table(
        "admission",
        |row| {
            admit(
                row.bool("siblings_effect_free"),
                row.bool("decision_effect_free"),
                row.bool("siblings_inert"),
                row.opt_bool("omitted_middle_reads_only"),
            )
            .is_ok()
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(results.len(), 8);
    // Each premise's own refusal.
    assert_eq!(
        admit(true, true, true, Some(false)),
        Err(Refusal::OmittedMiddleEffect)
    );
    assert_eq!(admit(false, true, true, None), Err(Refusal::SiblingEffect));
    assert_eq!(
        admit(true, false, false, None),
        Err(Refusal::UnorderedDecision)
    );
}

/// Card CG06-VALUE-CONNECTIVE-RESIDUALS (rule 11m): `admit_composed` on its
/// single-source vectors (`vectors/value_connectives.vectors.json`, generated
/// to `QCore.Vectors.ValueConnectivesVectors.composedVectors`).
#[test]
fn cg06_composed_admission_table_and_lean_vectors() {
    use crate::connective_footprints::Composed;
    let vf = decision_vectors::VectorFile::from_json(VECTORS_JSON);
    let results = vf.assert_table(
        "composed",
        |row| {
            let composed = row.opt_bool("composed");
            let compose = move || {
                if composed == Some(true) {
                    Ok(())
                } else {
                    Err(Composed::NonCallSibling)
                }
            };
            admit_composed(
                row.bool("siblings_effect_free"),
                row.bool("decision_effect_free"),
                row.bool("siblings_inert"),
                row.opt_bool("omitted_middle_reads_only"),
                composed.is_some().then_some(&compose as &dyn Fn() -> _),
            )
            .is_ok()
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(results.len(), 10);
    // A refusal the composition did not discharge names both.
    assert_eq!(
        admit_composed(
            false,
            true,
            true,
            None,
            Some(&|| Err(Composed::NonCallSibling))
        ),
        Err(Refusal::Composition(
            Box::new(Refusal::SiblingEffect),
            Composed::NonCallSibling
        ))
    );
}

/// The mechanical binding: `transparent` = `TRANSPARENT`, and the expected
/// inventory of tables in `vectors/value_connectives.vectors.json`.
#[test]
fn cg06_lean_vectors_match() {
    let positions = block("def transparent : List String := [")
        .lines()
        .filter_map(|line| line.split('"').nth(1))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(positions, TRANSPARENT.to_vec());

    let vf = decision_vectors::VectorFile::from_json(VECTORS_JSON);
    let table_names: Vec<&str> = vf.tables.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        table_names,
        vec![
            "merge",
            "admission",
            "composed",
            "footprint",
            "region",
            "exclusive",
            "control",
        ]
    );
}

#[test]
#[should_panic(expected = "expected_count mismatch")]
fn decision_vectors_rejects_expected_count_mismatch() {
    let bad = r#"{
        "schema_version": 1,
        "module": "sample",
        "lean_module": "QCore.ValueConnectives",
        "lean_audit": "AuditValueConnectives.lean",
        "tables": [{
            "name": "t",
            "call_style": "data",
            "expected_count": 2,
            "lean_output_type": "Bool",
            "output_kind": "bool",
            "fields": [{"name": "s", "lean_kind": "string", "lean_type": "String"}],
            "vectors": [{"id": "v1", "input": {"s": "x"}, "expected": true}]
        }]
    }"#;
    let _ = decision_vectors::VectorFile::from_json(bad);
}

#[test]
#[should_panic(expected = "non-option_bool")]
fn decision_vectors_rejects_invalid_option_bool() {
    let bad = r#"{
        "schema_version": 1,
        "module": "sample",
        "lean_module": "QCore.ValueConnectives",
        "lean_audit": "AuditValueConnectives.lean",
        "tables": [{
            "name": "t",
            "call_style": "data",
            "lean_output_type": "Bool",
            "output_kind": "bool",
            "fields": [{"name": "m", "lean_kind": "option_bool", "lean_type": "Option Bool"}],
            "vectors": [{"id": "v1", "input": {"m": "not_a_bool"}, "expected": true}]
        }]
    }"#;
    let vf = decision_vectors::VectorFile::from_json(bad);
    let _ = vf.table("t").vectors[0].opt_bool("m");
}

#[test]
fn cg06_effect_and_inert_readings() {
    use serde_json::json;
    let read = |id: &str| {
        json!({"kind": "ImplicitCastExpr", "castKind": "LValueToRValue", "type": {"qualType": "int"},
               "inner": [{"kind": "DeclRefExpr", "referencedDecl": {"kind": "VarDecl", "id": id, "name": "v"}}]})
    };
    let call = json!({"kind": "CallExpr", "inner": []});
    let store =
        json!({"kind": "BinaryOperator", "opcode": "=", "inner": [read("0x1"), read("0x2")]});
    let unevaluated = json!({"kind": "UnaryExprOrTypeTraitExpr", "inner": [call.clone()]});
    assert!(effect_free(&read("0x1")));
    assert!(!effect_free(&call));
    assert!(!effect_free(&store));
    assert!(effect_free(&unevaluated));
    let unaliased = |id: &str| id == "0x1";
    assert!(inert(&read("0x1"), &unaliased));
    assert!(!inert(&read("0x2"), &unaliased));
    assert!(inert(
        &json!({"kind": "DeclRefExpr", "referencedDecl": {"kind": "VarDecl", "id": "0x9"}}),
        &unaliased
    ));
    let member = json!({"kind": "ImplicitCastExpr", "castKind": "LValueToRValue",
        "inner": [{"kind": "MemberExpr", "isArrow": true, "inner": [read("0x1")]}]});
    assert!(!inert(&member, &unaliased), "a read through a pointer");
}
