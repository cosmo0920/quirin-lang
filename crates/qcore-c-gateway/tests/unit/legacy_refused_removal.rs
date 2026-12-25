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

use super::*;
use qcore_contract::contract_loader::load_resource_contract_sources;

/// Single-source decision-vector binding for `QCore.RefusedRemoval`
/// (gateway rule 5l (7)).
#[test]
fn may_have_detached_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/refused_removal.vectors.json"
    ));
    let mut harness = vf.harness();
    harness.assert_table(
        "may_have_detached",
        |row| may_have_detached(row.opt_bool("owner"), row.opt_bool("item")),
        |row| row.expected_bool(),
    );
    harness.finish();
}

#[test]
fn a_refused_text_names_the_removals_it_evaluates() {
    let contracts = load_resource_contract_sources(
        &[(
            "z_detach.qcore".to_owned(),
            include_str!("../fixtures/contracts/z_detach.qv").to_owned(),
        )]
        .into_iter()
        .collect(),
    )
    .unwrap();
    let named = |text: &str| {
        named_removals(&text.split_whitespace().collect::<Vec<_>>(), &contracts)
            .into_iter()
            .map(|removal| (removal.owner, removal.item))
            .collect::<Vec<_>>()
    };
    let place = |name: &str| Some(name.to_owned());
    assert_eq!(
        named("o - > h = z_detach ( a , b )"),
        [(place("a"), place("b"))]
    );
    // Nested, and twice in one text.
    assert_eq!(
        named("f ( z_detach ( a , b ) , z_detach ( c , d ) )"),
        [(place("a"), place("b")), (place("c"), place("d"))]
    );
    // An actual that spells no place is kept as one that may be anything.
    assert_eq!(
        named("o - > h = z_detach ( a , g ( b ) )"),
        [(place("a"), None)]
    );
    // Not evaluated, a null item, and another callee.
    assert_eq!(named("x = sizeof ( z_detach ( a , b ) )"), []);
    assert_eq!(named("x = sizeof z_detach ( a , b )"), []);
    assert_eq!(named("o - > h = z_detach ( a , 0 )"), []);
    assert_eq!(named("o - > h = z_other ( a , b )"), []);
    // The operand's end is where reading resumes.
    assert_eq!(
        named("x = sizeof ( int ) + z_detach ( a , b )"),
        [(place("a"), place("b"))]
    );
}
