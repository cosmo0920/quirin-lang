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

//! Card RULE35-PILOT: the gateway hosts rule 35's package. Its own decision
//! tables and Lean binding are the package's tests
//! (`crates/gateway-rules/rule-35-literal-decay`); these check the host: the
//! gateway's lexer and Clang JSON reach the package through the capabilities,
//! the registry switch gates both arms, and the parity row keeps the shape
//! rule 35 recorded before the move.

use serde_json::json;

use super::*;
use crate::gateway_rules::test_override::with_rules_off;

fn star_exempt(line: &str) -> Vec<bool> {
    let owned = crate::legacy_c::tokenize(line)
        .into_iter()
        .map(|token| token.text)
        .collect::<Vec<_>>();
    let texts = owned.iter().map(String::as_str).collect::<Vec<_>>();
    texts
        .iter()
        .enumerate()
        .filter(|(_, text)| **text == "*")
        .map(|(index, _)| literal_read(&texts, index))
        .collect()
}

#[test]
fn the_lexers_literal_reaches_the_literal_read_arm() {
    assert_eq!(star_exempt("!*\"fd not found\""), [true]);
    assert_eq!(star_exempt("c = *\"a\" \"b\" + 1"), [true]);
    assert_eq!(star_exempt("*\"a\" == 'a'"), [true]);
    assert_eq!(star_exempt("!*p"), [false]);
    assert_eq!(star_exempt("*(char *)\"a\""), [false, false]);
    assert_eq!(star_exempt("**\"a\""), [false, true]);
    assert_eq!(star_exempt("*\"a\" = 1"), [false]);
    assert_eq!(star_exempt("*\"a\" += 1"), [false]);
    assert_eq!(star_exempt("*\"a\" <<= 1"), [false]);
    assert_eq!(star_exempt("*\"a\"++"), [false]);
    assert_eq!(star_exempt("*\"a\" == 1"), [true]);
    with_rules_off("35", || {
        assert_eq!(star_exempt("!*\"fd not found\""), [false]);
    });
}

#[test]
fn the_clang_cast_reaches_the_decay_arm_and_the_row_keeps_its_shape() {
    let member = json!({"kind": "MemberExpr", "type": {"qualType": "unsigned int[4]"}});
    let decay = json!({"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay",
        "inner": [{"kind": "ParenExpr", "inner": [member.clone()]}]});
    assert!(decay_reads(&decay));
    assert_eq!(
        decay_reading(&decay, None),
        Some(TypedReading::ElementAddress(&member))
    );
    let other = json!({"kind": "ImplicitCastExpr", "castKind": "LValueToRValue",
        "inner": [member.clone()]});
    assert!(!decay_reads(&other));
    let desugared = json!({"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay",
        "inner": [{"kind": "MemberExpr",
            "type": {"qualType": "U32[4]", "desugaredQualType": "volatile unsigned int[4]"}}]});
    assert!(decay_reads(&desugared));
    assert_eq!(
        decay_reading(&desugared, None),
        None,
        "the desugared type decides"
    );

    let witness = rule_35_literal_decay::ArrayMemberDecay
        .witness(&ArmHost::HOST, &desugared)
        .expect("decided");
    assert_eq!(
        witness_row("35", &witness),
        json!({
            "rule": "35",
            "decayed_member": {
                "kind": "MemberExpr",
                "type": "volatile unsigned int[4]",
                "element": "other",
            },
            "admitted": false,
            "refusal": "qualified",
        })
    );
    let untyped = json!({"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay",
        "inner": [{"kind": "DeclRefExpr"}]});
    let witness = rule_35_literal_decay::ArrayMemberDecay
        .witness(&ArmHost::HOST, &untyped)
        .expect("decided");
    assert_eq!(
        witness_row("35", &witness),
        json!({
            "rule": "35",
            "decayed_member": {"kind": "DeclRefExpr", "type": null, "element": "other"},
            "admitted": false,
            "refusal": "not-member",
        })
    );

    with_rules_off("35", || {
        assert!(!decay_reads(&decay));
        assert_eq!(decay_reading(&decay, None), None);
    });
}

/// Card ARM-OBLIGATIONS: a hosted arm's admission with obligations is
/// carried into the open unit frame, and refused with none open.
#[test]
fn an_admission_with_obligations_is_carried_or_refused() {
    use crate::arm_obligations::{Frame, carry_answer};
    use qcore_gateway_rule_api::{Admission, Answer, Obligation};
    let premised = || {
        Answer::Admit(Admission {
            lowering: 1,
            obligations: vec![Obligation::Premise("p".into())],
        })
    };
    assert_eq!(carry_answer("35", Answer::admit(1)), Some(1));
    assert_eq!(carry_answer("35", Answer::<u8>::Refuse), None);
    assert_eq!(carry_answer("35", premised()), None, "no frame: refused");
    let frame = Frame::open();
    assert_eq!(carry_answer("35", premised()), Some(1));
    assert_eq!(frame.close().0.unit.premises.len(), 1);
}

// Card TA-CPCA-READER: rule 38 (`rule-38-descriptor-cells::close_actual::admits`)
// single-source decision-vector check hosted in `qcore-c-gateway` so it reuses
// the shared `decision_vectors` harness without adding serde/serde_json or a
// cross-crate `#[path]` to the rule package.
const CPCA_VECTORS_JSON: &str = include_str!(
    "../../../gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json"
);

fn decode_cpca_statement(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Statement {
    use rule_38_descriptor_cells::close_actual::Statement;
    match s {
        "protocolClose" => Statement::ProtocolClose,
        "other" => Statement::Other,
        other => panic!("vector `{id}`: unknown Statement `{other}`"),
    }
}

fn decode_cpca_callee(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Callee {
    use rule_38_descriptor_cells::close_actual::Callee;
    match s {
        "functionMap" => Callee::FunctionMap,
        "withheld" => Callee::Withheld,
        "uncontracted" => Callee::Uncontracted,
        other => panic!("vector `{id}`: unknown Callee `{other}`"),
    }
}

fn decode_cpca_position(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Position {
    use rule_38_descriptor_cells::close_actual::Position;
    match s {
        "release" => Position::Release,
        "otherCustody" => Position::OtherCustody,
        "borrowed" => Position::Borrowed,
        "beyond" => Position::Beyond,
        other => panic!("vector `{id}`: unknown Position `{other}`"),
    }
}

fn decode_cpca_kind(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Kind {
    use rule_38_descriptor_cells::close_actual::Kind;
    match s {
        "descriptor" => Kind::Descriptor,
        "other" => Kind::Other,
        other => panic!("vector `{id}`: unknown Kind `{other}`"),
    }
}

fn decode_cpca_actual(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Actual {
    use rule_38_descriptor_cells::close_actual::Actual;
    match s {
        "cellRead" => Actual::CellRead,
        "other" => Actual::Other,
        other => panic!("vector `{id}`: unknown Actual `{other}`"),
    }
}

fn decode_cpca_site(
    row: &crate::decision_vectors::VectorRow,
) -> rule_38_descriptor_cells::close_actual::Site {
    rule_38_descriptor_cells::close_actual::Site {
        rule_on: row.bool("rule_on"),
        statement: decode_cpca_statement(row.str("statement"), &row.id),
        callee: decode_cpca_callee(row.str("callee"), &row.id),
        position: decode_cpca_position(row.str("position"), &row.id),
        kind: decode_cpca_kind(row.str("kind"), &row.id),
        actual: decode_cpca_actual(row.str("actual"), &row.id),
    }
}

fn cpca_fields_differing_from_admitted(
    site: rule_38_descriptor_cells::close_actual::Site,
) -> usize {
    let admitted = rule_38_descriptor_cells::close_actual::ADMITTED;
    usize::from(site.rule_on != admitted.rule_on)
        + usize::from(site.statement != admitted.statement)
        + usize::from(site.callee != admitted.callee)
        + usize::from(site.position != admitted.position)
        + usize::from(site.kind != admitted.kind)
        + usize::from(site.actual != admitted.actual)
}

fn decode_cpca_cell(s: &str, id: &str) -> rule_38_descriptor_cells::close_actual::Cell {
    use rule_38_descriptor_cells::close_actual::Cell;
    match s {
        "live" => Cell::Live,
        "joinedLive" => Cell::JoinedLive,
        "maybe" => Cell::Maybe,
        "stale" => Cell::Stale,
        "absent" => Cell::Absent,
        other => panic!("vector `{id}`: unknown Cell `{other}`"),
    }
}

fn decode_cpca_refusal(s: &str, id: &str) -> rule_38_descriptor_cells::Refusal {
    use rule_38_descriptor_cells::Refusal;
    match s {
        "doubleRelease" => Refusal::DoubleRelease,
        "undecided" => Refusal::Undecided,
        other => panic!("vector `{id}`: unknown Refusal `{other}`"),
    }
}

fn decode_cpca_reading(
    row: &crate::decision_vectors::VectorRow,
) -> rule_38_descriptor_cells::close_actual::Reading {
    use rule_38_descriptor_cells::close_actual::Reading;
    let c = row.expected_ctor();
    match c.ctor {
        "stale" => {
            c.expect_arity(0, &row.id);
            Reading::Stale
        }
        "gate" => {
            c.expect_arity(0, &row.id);
            Reading::Gate
        }
        "refused" => {
            c.expect_arity(1, &row.id);
            Reading::Refused(decode_cpca_refusal(c.arg_str(0, &row.id), &row.id))
        }
        other => panic!("vector `{}`: unknown Reading constructor `{other}`", row.id),
    }
}

fn check_cpca_vectors(json_text: &str) {
    use rule_38_descriptor_cells::close_actual::{ADMITTED, admits, reading};

    let vf = crate::decision_vectors::VectorFile::from_json(json_text);
    assert_eq!(vf.module, "cell_protocol_close_actual");
    assert_eq!(vf.lean_module, "QCore.CellProtocolCloseActual");
    assert_eq!(vf.lean_audit, "AuditCellProtocolCloseActual.lean");

    let mut sites = Vec::new();
    let mut harness = vf.harness();
    let admission_results = harness.assert_table(
        "admission",
        |row| {
            let site = decode_cpca_site(row);
            sites.push((row.id.as_str(), site));
            admits(site)
        },
        crate::decision_vectors::VectorRow::expected_bool,
    );
    let reading_results = harness.assert_table(
        "reading",
        |row| {
            let fact = row.bool("fact");
            let cell = decode_cpca_cell(row.str("cell"), &row.id);
            reading(fact, cell)
        },
        decode_cpca_reading,
    );
    harness.finish();

    assert_eq!(
        admission_results.len(),
        10,
        "expected ADMITTED + 9 single departures"
    );
    assert_eq!(sites[0].0, "admitted");
    assert_eq!(sites[0].1, ADMITTED);
    assert!(admission_results[0]);
    for (idx, ((id, site), admitted)) in sites
        .iter()
        .zip(admission_results.iter())
        .enumerate()
        .skip(1)
    {
        assert_eq!(
            cpca_fields_differing_from_admitted(*site),
            1,
            "vector `{id}` (row {idx}) should be a single-field departure from ADMITTED"
        );
        assert!(!*admitted, "departure vector `{id}` must refuse");
    }
    assert_eq!(
        reading_results.len(),
        10,
        "expected 2 fact values * 5 cell states = 10 reading rows"
    );
}

#[test]
fn cell_protocol_close_actual_admission_vectors_hold() {
    check_cpca_vectors(CPCA_VECTORS_JSON);
}

#[test]
#[should_panic(expected = "decision vector mismatch")]
fn cell_protocol_close_actual_vectors_rejects_json_drift() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"expected\": true", "\"expected\": false", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "decision vector mismatch")]
fn cell_protocol_close_actual_reading_vectors_rejects_json_drift() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"doubleRelease\"", "\"undecided\"", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "unknown ctor key")]
fn cell_protocol_close_actual_reading_vectors_rejects_unknown_ctor_key() {
    let mutated = CPCA_VECTORS_JSON.replacen(
        "\"ctor\": \"refused\"",
        "\"ctor\": \"refused\", \"extra\": 1",
        1,
    );
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "expects 1 arg(s), got 0")]
fn cell_protocol_close_actual_reading_vectors_rejects_wrong_ctor_arity() {
    let mutated = CPCA_VECTORS_JSON.replacen(
        "\"args\": [\n              \"doubleRelease\"\n            ]",
        "\"args\": []",
        1,
    );
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "not a valid Lean identifier")]
fn cell_protocol_close_actual_reading_vectors_rejects_non_identifier_ctor() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"doubleRelease\"", "\"123bad\"", 1);
    check_cpca_vectors(&mutated);
}

#[test]
fn decision_vectors_ctor_nested_and_field_accessors_work() {
    let nested_json = r#"{
        "schema_version": 1,
        "module": "synthetic_ctor",
        "lean_module": "QCore.CellProtocolCloseActual",
        "lean_audit": "AuditCellProtocolCloseActual.lean",
        "tables": [
            {
                "name": "nested",
                "lean_fn": "f",
                "call_style": "args",
                "lean_output_type": "Out",
                "output_kind": "ctor",
                "output_ctor_arities": { "wrap": 2 },
                "fields": [
                    {
                        "name": "x",
                        "lean_kind": "ctor",
                        "lean_type": "In",
                        "ctor_arities": { "box": 1 }
                    }
                ],
                "vectors": [
                    {
                        "id": "r1",
                        "input": {
                            "x": { "ctor": "box", "args": [{ "ctor": "inner", "args": [true, -5] }] }
                        },
                        "expected": {
                            "ctor": "wrap",
                            "args": [{ "ctor": "tag", "args": ["leaf"] }, 42]
                        }
                    }
                ]
            }
        ]
    }"#;
    let vf = crate::decision_vectors::VectorFile::from_json(nested_json);
    let mut harness = vf.harness();
    harness.assert_table(
        "nested",
        |row| {
            let x = row.ctor("x");
            x.expect_arity(1, &row.id);
            assert_eq!(x.ctor, "box");
            let inner = x.arg_ctor(0, &row.id);
            inner.expect_arity(2, &row.id);
            assert_eq!(inner.ctor, "inner");
            assert!(inner.arg_bool(0, &row.id));
            assert_eq!(inner.arg_int(1, &row.id), -5);
            ("tag", "leaf", 42_i128)
        },
        |row| {
            let exp = row.expected_ctor();
            exp.expect_arity(2, &row.id);
            assert_eq!(exp.ctor, "wrap");
            let tag = exp.arg_ctor(0, &row.id);
            tag.expect_arity(1, &row.id);
            (tag.ctor, tag.arg_str(0, &row.id), exp.arg_int(1, &row.id))
        },
    );
    harness.finish();
}

#[test]
#[should_panic(expected = "field mismatch")]
fn cell_protocol_close_actual_vectors_rejects_unknown_field() {
    let mutated = CPCA_VECTORS_JSON.replacen(
        "\"statement\": \"protocolClose\"",
        "\"extra\": true, \"statement\": \"protocolClose\"",
        1,
    );
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "field mismatch")]
fn cell_protocol_close_actual_vectors_rejects_missing_field() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"rule_on\": true,\n", "", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "unknownVariant")]
fn cell_protocol_close_actual_vectors_rejects_unknown_enum_variant() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"cellRead\"", "\"unknownVariant\"", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "duplicate vector id")]
fn cell_protocol_close_actual_vectors_rejects_duplicate_id() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"departure_rule_on_false\"", "\"admitted\"", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "unsupported decision-vectors schema_version")]
fn cell_protocol_close_actual_vectors_rejects_bad_schema_version() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"schema_version\": 1", "\"schema_version\": 99", 1);
    check_cpca_vectors(&mutated);
}

#[test]
#[should_panic(expected = "missing or non-bool field")]
fn cell_protocol_close_actual_vectors_rejects_bad_field_type() {
    let mutated = CPCA_VECTORS_JSON.replacen("\"rule_on\": true", "\"rule_on\": \"true\"", 1);
    check_cpca_vectors(&mutated);
}
