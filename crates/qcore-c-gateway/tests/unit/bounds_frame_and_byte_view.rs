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

//! Single-source decision-vector binding for `QCore.BoundsFrameAndByteView`
//! (card GLP-3, gateway rule 14g): runs every row of
//! `tests/vectors/bounds_frame_and_byte_view.vectors.json` through the real
//! [`super::body_evidence::frame_confirmed`] and
//! [`super::Analysis::byte_view_of_quant_object`].

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_core::index_extent::{Count, IndexFact};
use qcore_core::index_extent_frames::FrameMode;
use qcore_core::index_quant::QuantSet;
use serde_json::{Value, json};

use super::body_evidence::frame_confirmed;
use super::quant_checks::{QuantObject, byte_types};
use super::{Analysis, BoundsTarget, Target, TuIndex, Unit2};
use crate::decision_vectors;

const FRAME_CONTRACTS_QV: &str = "\
module contract;
extern fn callee_reads(p: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_reads(p);
};
extern fn callee_writes(p: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_writes(p);
};
extern fn callee_moves(p: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_moves(p);
};
extern fn callee_derived(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_reads(p);
    ensures normal bounds_return_derived(p, 0, 1, bytes);
};
extern fn callee_unclosed(p: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal bounds_preserves_extents();
};
extern fn subject_plain(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_reads(p);
};
extern fn subject_rel(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_reads(p);
    ensures normal bounds_return_derived(p, 0, 1, bytes);
};
";

fn load_test_contracts() -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "glp3_frame_test.qv".to_owned(),
        FRAME_CONTRACTS_QV.to_owned(),
    )]))
    .expect("test bounds contracts load")
}

fn param_ref() -> Value {
    json!({
        "kind": "DeclRefExpr",
        "type": { "qualType": "char *" },
        "referencedDecl": { "id": "p_id", "name": "p" }
    })
}

fn int_lit(val: &str) -> Value {
    json!({
        "kind": "IntegerLiteral",
        "type": { "qualType": "int" },
        "value": val
    })
}

fn call_callee(name: &str) -> Value {
    json!({
        "kind": "CallExpr",
        "type": { "qualType": "int" },
        "inner": [
            {
                "kind": "ImplicitCastExpr",
                "castKind": "FunctionToPointerDecay",
                "type": { "qualType": "int (*)(char *)" },
                "inner": [
                    {
                        "kind": "DeclRefExpr",
                        "type": { "qualType": "int (char *)" },
                        "referencedDecl": { "id": format!("fn_{name}"), "kind": "FunctionDecl", "name": name }
                    }
                ]
            },
            param_ref()
        ]
    })
}

fn stmt_for_use(use_kind: &str) -> Value {
    match use_kind {
        "readThrough" => json!({
            "kind": "UnaryOperator",
            "opcode": "*",
            "type": { "qualType": "char" },
            "inner": [param_ref()]
        }),
        "writeThrough" => json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "type": { "qualType": "char" },
            "inner": [
                {
                    "kind": "UnaryOperator",
                    "opcode": "*",
                    "type": { "qualType": "char" },
                    "inner": [param_ref()]
                },
                int_lit("0")
            ]
        }),
        "compare" => json!({
            "kind": "BinaryOperator",
            "opcode": "!=",
            "type": { "qualType": "int" },
            "inner": [param_ref(), int_lit("0")]
        }),
        "callReads" => call_callee("callee_reads"),
        "callWrites" => call_callee("callee_writes"),
        "callMoves" => call_callee("callee_moves"),
        "callDerivedBase" => call_callee("callee_derived"),
        "callUnclosedOrHeld" => call_callee("callee_unclosed"),
        "returnParam" => json!({
            "kind": "ReturnStmt",
            "inner": [param_ref()]
        }),
        "copyOrValue" => json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "type": { "qualType": "char *" },
            "inner": [
                {
                    "kind": "DeclRefExpr",
                    "type": { "qualType": "char *" },
                    "referencedDecl": { "id": "q_id", "name": "q" }
                },
                param_ref()
            ]
        }),
        "writeTarget" => json!({
            "kind": "UnaryOperator",
            "opcode": "++",
            "type": { "qualType": "char *" },
            "inner": [param_ref()]
        }),
        "addressOf" => json!({
            "kind": "UnaryOperator",
            "opcode": "&",
            "type": { "qualType": "char **" },
            "inner": [param_ref()]
        }),
        "inlineAsm" => json!({
            "kind": "GCCAsmStmt",
            "inner": []
        }),
        other => panic!("unknown FrameUse `{other}`"),
    }
}

fn parse_mode(name: &str) -> FrameMode {
    match name {
        "reads" => FrameMode::Reads,
        "writes" => FrameMode::Writes,
        "moves" => FrameMode::Moves,
        other => panic!("unknown Mode `{other}`"),
    }
}

fn pointer_type_for(elem: &str) -> &'static str {
    match elem {
        "char" => "char *",
        "signedChar" => "signed char *",
        "unsignedChar" => "uint8_t *",
        "widerOrOther" => "int *",
        other => panic!("unknown ElementType `{other}`"),
    }
}

#[test]
fn bounds_frame_and_byte_view_vectors_hold() {
    let contracts = load_test_contracts();
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/bounds_frame_and_byte_view.vectors.json"
    ));
    let mut harness = vf.harness();

    let frame_rows = harness.assert_table(
        "frame_use_admitted",
        |row| {
            let mode = parse_mode(row.str("mode"));
            let has_relation = row.bool("has_relation");
            let use_kind = row.str("use_kind");

            let contract = contracts
                .contract(if has_relation {
                    "subject_rel"
                } else {
                    "subject_plain"
                })
                .expect("subject contract exists");
            let function = json!({
                "kind": "FunctionDecl",
                "name": "subject",
                "inner": [
                    {
                        "kind": "ParmVarDecl",
                        "id": "p_id",
                        "name": "p",
                        "type": { "qualType": "char *" }
                    },
                    {
                        "kind": "CompoundStmt",
                        "inner": [stmt_for_use(use_kind)]
                    }
                ]
            });
            frame_confirmed(&function, contract, &contracts, "p", mode)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(frame_rows.len(), 21);

    let mut unit = TuIndex {
        functions: BTreeMap::new(),
        globals: BTreeMap::new(),
        enums: BTreeMap::new(),
        prototypes: BTreeMap::new(),
        typedefs: BTreeMap::from([("uint8_t".to_owned(), "unsigned char".to_owned())]),
    };
    unit.typedefs
        .insert("u8_alias".to_owned(), "unsigned char".to_owned());
    let target_cfg = BoundsTarget {
        sizes: BTreeMap::new(),
        char_unsigned: false,
        ptrdiff_max: i64::MAX as u128,
        identity: String::new(),
    };
    let analysis = Analysis {
        unit: &unit,
        target: &target_cfg,
        contracts: &contracts,
        preprocessed: "",
        tracked: BTreeSet::new(),
        params: BTreeMap::new(),
        globals_declared: BTreeMap::new(),
        records: Vec::new(),
        judgements: Vec::new(),
        reasons: Vec::new(),
        assumptions: BTreeSet::new(),
        switch_entries: Vec::new(),
        loop_depth: 0,
        call_reach: false,
        conditional: 0,
        own: None,
        refuted: false,
        quant: BTreeMap::from([(
            "quant_obj".to_owned(),
            QuantObject {
                parameter: "map".to_owned(),
                set: QuantSet::Constant(vec![(0, 15)]),
                origin: 0,
                text: "quant".to_owned(),
            },
        )]),
    };
    // Direct sanity check on `byte_types`.
    assert!(byte_types("char", "unsigned char"));
    assert!(!byte_types("int", "char"));

    let byte_rows = harness.assert_table(
        "byte_view_admitted",
        |row| {
            let is_quant = row.bool("is_quant");
            let dst_ty = pointer_type_for(row.str("dst"));
            let src_ty = pointer_type_for(row.str("src"));
            let node = json!({ "kind": "CStyleCastExpr", "type": { "qualType": dst_ty } });
            let inner = json!({ "kind": "DeclRefExpr", "type": { "qualType": src_ty } });
            let target = Target::Known {
                object: if is_quant {
                    "quant_obj".to_owned()
                } else {
                    "local_array".to_owned()
                },
                count: Count::Const(16),
                unit: Unit2::Bytes,
                offset: IndexFact::Const(0),
                element: "char".to_owned(),
                held: BTreeSet::new(),
                source_object: !is_quant,
                distinct: false,
            };
            analysis.byte_view_of_quant_object(&node, &inner, &target)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(byte_rows.len(), 12);

    harness.finish();
}
