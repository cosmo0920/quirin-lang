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

//! Single-source decision-vector binding for `QCore.CallbackBodyValidation`
//! (card GLP-3, gateway rule 13y): runs every row of
//! `tests/vectors/callback_body_validation.vectors.json` through the real
//! [`super::invocation_validates`] and [`super::registration_validates`].

use qcore_schemas::callback::CallbackActual;

use super::{invocation_validates, registration_validates};
use crate::decision_vectors;

#[test]
fn callback_body_validation_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/callback_body_validation.vectors.json"
    ));
    let mut harness = vf.harness();

    let actual_rows = harness.assert_table(
        "actual_admitted",
        |row| {
            let params = vec!["cb".to_owned(), "a".to_owned()];
            let (body, actual): (Vec<&str>, CallbackActual) = match row.str("fit") {
                "paramMatch" => (
                    vec!["{", "cb", "(", "a", ")", ";", "}"],
                    CallbackActual::Parameter { index: 1 },
                ),
                "paramRebound" => (
                    vec!["{", "a", "=", "0", ";", "cb", "(", "a", ")", ";", "}"],
                    CallbackActual::Parameter { index: 1 },
                ),
                "paramMismatch" => (
                    vec!["{", "cb", "(", "b", ")", ";", "}"],
                    CallbackActual::Parameter { index: 1 },
                ),
                "suppliedClean" => (
                    vec!["{", "cb", "(", "x", ")", ";", "}"],
                    CallbackActual::Supplied,
                ),
                "suppliedNamesCb" => (
                    vec!["{", "cb", "(", "cb", ")", ";", "}"],
                    CallbackActual::Supplied,
                ),
                "element" => (
                    vec!["{", "cb", "(", "a", ")", ";", "}"],
                    CallbackActual::Element,
                ),
                other => panic!("unknown ActualFit `{other}`"),
            };
            invocation_validates(&body, &params, 0, &[actual])
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(actual_rows.len(), 6);

    let inv_rows = harness.assert_table(
        "invocation_validated",
        |row| {
            let has_name = row.bool("has_name");
            let cb_rebound = row.bool("cb_rebound");
            let null_default = row.bool("null_default");
            let mentions = row.str_list("mentions");

            let params = vec![if has_name { "cb" } else { "" }.to_owned(), "a".to_owned()];
            let actuals = [CallbackActual::Parameter { index: 1 }];

            let mut body: Vec<&str> = vec!["{"];
            if cb_rebound {
                body.extend_from_slice(&["cb", "=", "other", ";"]);
            }
            for mention in &mentions {
                match *mention {
                    "directCallMatch" => body.extend_from_slice(&["cb", "(", "a", ")", ";"]),
                    "derefCallMatch" => {
                        body.extend_from_slice(&["(", "*", "cb", ")", "(", "a", ")", ";"]);
                    }
                    "wrongArity" => body.extend_from_slice(&["cb", "(", "a", ",", "x", ")", ";"]),
                    "badActual" => body.extend_from_slice(&["cb", "(", "other", ")", ";"]),
                    "handOn" => body.extend_from_slice(&["g", "(", "cb", ")", ";"]),
                    "stored" => body.extend_from_slice(&["h", "->", "f", "=", "cb", ";"]),
                    "other" => body.extend_from_slice(&["if", "(", "cb", ")", "{", "}"]),
                    other => panic!("unknown InvocationMention `{other}`"),
                }
            }
            body.push("}");

            !null_default && invocation_validates(&body, &params, 0, &actuals)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(inv_rows.len(), 11);

    let reg_rows = harness.assert_table(
        "registration_validated",
        |row| {
            let has_cb = row.bool("has_cb_name");
            let has_holder = row.bool("has_holder_name");
            let cb_rebound = row.bool("cb_rebound");
            let holder_rebound = row.bool("holder_rebound");
            let mentions = row.str_list("mentions");

            let params = vec![
                if has_cb { "cb" } else { "" }.to_owned(),
                if has_holder { "h" } else { "" }.to_owned(),
            ];

            let mut body: Vec<&str> = vec!["{"];
            if cb_rebound {
                body.extend_from_slice(&["cb", "=", "other", ";"]);
            }
            if holder_rebound {
                body.extend_from_slice(&["h", "=", "other", ";"]);
            }
            for mention in &mentions {
                match *mention {
                    "holderMemberStore" => {
                        body.extend_from_slice(&["h", "->", "fn", "=", "cb", ";"]);
                    }
                    "otherStore" => {
                        body.extend_from_slice(&["other", "->", "fn", "=", "cb", ";"]);
                    }
                    "directCall" => body.extend_from_slice(&["cb", "(", ")", ";"]),
                    "handOn" => body.extend_from_slice(&["g", "(", "cb", ")", ";"]),
                    "other" => body.extend_from_slice(&["if", "(", "cb", ")", "{", "}"]),
                    other => panic!("unknown RegistrationMention `{other}`"),
                }
            }
            body.push("}");

            registration_validates(&body, &params, 0, 1)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(reg_rows.len(), 10);

    harness.finish();
}
