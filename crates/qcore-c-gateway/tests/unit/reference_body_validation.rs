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

//! Single-source decision-vector binding for `QCore.ReferenceBodyValidation`
//! (card GLP-3, gateway rule 13c): runs every row of
//! `tests/vectors/reference_body_validation.vectors.json` through the real
//! [`super::validated`] check.

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::reference_count::ReferenceOperation;

use super::validated;
use crate::decision_vectors;

const FORWARD_CONTRACTS_QV: &str = "\
module contract;

extern fn fwd_keep(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_none();
};

extern fn fwd_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn fwd_drop_null(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p, nullable);
    ensures normal resource_return_none();
};
";

fn forward_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "glp3_ref_body_test.qv".to_owned(),
        FORWARD_CONTRACTS_QV.to_owned(),
    )]))
    .expect("test reference contracts load")
}

fn parse_operation(name: &str) -> ReferenceOperation {
    match name {
        "kept" => ReferenceOperation::Kept,
        "dropped" => ReferenceOperation::Dropped,
        other => panic!("unknown Operation `{other}`"),
    }
}

#[test]
fn reference_body_validation_vectors_hold() {
    let contracts = forward_contracts();
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/reference_body_validation.vectors.json"
    ));
    let mut harness = vf.harness();

    let ret_rows = harness.assert_table(
        "return_admitted",
        |row| {
            let op = parse_operation(row.str("op"));
            let alias = row.bool("alias");
            let ret_tokens: &[&str] = match row.str("shape") {
                "empty" => &["return", ";"],
                "formal" => &["return", "p", ";"],
                "other" => &["return", "other", ";"],
                other => panic!("unknown ReturnShape `{other}`"),
            };
            let mut body = vec!["{", "p", "->", "n", "++", ";"];
            body.extend_from_slice(ret_tokens);
            body.push("}");
            validated(&body, "p", op, false, alias, &contracts)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(ret_rows.len(), 12);

    let body_rows = harness.assert_table(
        "body_validated",
        |row| {
            let has_name = row.bool("has_name");
            let has_goto = row.bool("has_goto");
            let op = parse_operation(row.str("op"));
            let nullable = row.bool("nullable");
            let null_guarded = row.bool("null_guarded");
            let alias = row.bool("alias");
            let returns = row.str_list("returns");
            let mentions = row.str_list("mentions");

            let mut body: Vec<&str> = vec!["{"];
            let mut consumed_guard_null_test = false;
            let mut consumed_guard_empty_ret = false;
            if null_guarded {
                body.extend_from_slice(&["if", "(", "!", "p", ")", "return", ";"]);
                consumed_guard_null_test = true;
                consumed_guard_empty_ret = true;
            }
            if has_goto {
                body.extend_from_slice(&["goto", "out", ";", "out", ":"]);
            }
            for mention in &mentions {
                match *mention {
                    "memberAccess" => body.extend_from_slice(&["p", "->", "n", "++", ";"]),
                    "returnFormal" => {
                        if !returns.contains(&"formal") {
                            body.extend_from_slice(&["return", "p", ";"]);
                        }
                    }
                    "nullTest" => {
                        if consumed_guard_null_test {
                            consumed_guard_null_test = false;
                        } else {
                            body.extend_from_slice(&["if", "(", "!", "p", ")", "{", "}"]);
                        }
                    }
                    "callActual" => body.extend_from_slice(&["helper", "(", "p", ")", ";"]),
                    "forwardNonNullable" => {
                        let callee = match op {
                            ReferenceOperation::Kept | ReferenceOperation::Acquired => "fwd_keep",
                            ReferenceOperation::Dropped => "fwd_drop",
                        };
                        body.extend_from_slice(&[callee, "(", "p", ")", ";"]);
                    }
                    "forwardNullable" => {
                        body.extend_from_slice(&["fwd_drop_null", "(", "p", ")", ";"]);
                    }
                    "assigned" => body.extend_from_slice(&["p", "=", "other", ";"]),
                    "stored" => body.extend_from_slice(&["holder", "->", "f", "=", "p", ";"]),
                    "addressTaken" => body.extend_from_slice(&["take", "(", "&", "p", ")", ";"]),
                    "other" => body.extend_from_slice(&["x", "=", "p", "+", "1", ";"]),
                    other => panic!("unknown Mention `{other}`"),
                }
            }
            for ret in &returns {
                match *ret {
                    "empty" => {
                        if consumed_guard_empty_ret {
                            consumed_guard_empty_ret = false;
                        } else {
                            body.extend_from_slice(&["return", ";"]);
                        }
                    }
                    "formal" => body.extend_from_slice(&["return", "p", ";"]),
                    "other" => body.extend_from_slice(&["return", "other", ";"]),
                    other => panic!("unknown ReturnShape `{other}`"),
                }
            }
            body.push("}");

            let name = if has_name { "p" } else { "" };
            validated(&body, name, op, nullable, alias, &contracts)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(body_rows.len(), 20);

    harness.finish();
}
