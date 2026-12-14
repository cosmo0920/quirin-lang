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

//! Card CB-3 (gateway rule 74aa): the summary gate's decision table and its
//! mechanical binding to `QCore.UntrackedMemberStore`.

use super::*;

const CLASSES: [StoreClass; 4] = [
    StoreClass::Scalar,
    StoreClass::NullConstant,
    StoreClass::BoundPointer,
    StoreClass::UntrackedPointer,
];

/// Single-source decision vectors (`tests/vectors/untracked_member_store.vectors.json`),
/// bound to `QCore.Vectors.UntrackedMemberStoreVectors`.
#[test]
fn rule_74aa_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/untracked_member_store.vectors.json"
    ));
    let mut harness = vf.harness();
    let lean_spelling = |class: StoreClass| match class {
        StoreClass::Scalar => "scalar",
        StoreClass::NullConstant => "nullConstant",
        StoreClass::BoundPointer => "boundPointer",
        StoreClass::UntrackedPointer => "untrackedPointer",
    };
    let actuals = harness.assert_table(
        "decision",
        |row| {
            let class = class_of(row.str("class"));
            (lean_spelling(class), decide(class).code())
        },
        |row| (row.str("class"), row.expected_str()),
    );
    let observed = actuals.iter().map(|&(class, _)| class).collect::<Vec<_>>();
    let expected = CLASSES.into_iter().map(lean_spelling).collect::<Vec<_>>();
    assert_eq!(observed, expected);
    harness.finish();
}

fn class_of(spelling: &str) -> StoreClass {
    match spelling {
        "scalar" => StoreClass::Scalar,
        "nullConstant" => StoreClass::NullConstant,
        "boundPointer" => StoreClass::BoundPointer,
        "untrackedPointer" => StoreClass::UntrackedPointer,
        other => panic!("unknown StoreClass `{other}`"),
    }
}

#[test]
fn rule_74aa_withholds_only_an_untracked_pointer() {
    for class in CLASSES {
        assert_eq!(
            decide(class) == SummaryDecision::Withhold,
            class == StoreClass::UntrackedPointer,
            "{class:?}"
        );
    }
}
