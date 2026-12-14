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

//! Card R134-4 (gateway rule 116): call-site decision table and mechanical
//! binding to `QCore.NeutralInitSummary`.

use super::*;

fn actual(code: &str) -> ActualClass {
    [
        ActualClass::UntrackedAggregate,
        ActualClass::TrackedOwner,
        ActualClass::FormalPointer,
        ActualClass::Other,
    ]
    .into_iter()
    .find(|class| class.code() == code)
    .expect("actual class")
}

#[test]
fn rule_116_decision_vectors_hold() {
    for &(actual_code, carries, decision) in DECISION_VECTORS {
        assert_eq!(
            decide_call(actual(actual_code), carries).code(),
            decision,
            "{actual_code} {carries}"
        );
    }
}

#[test]
fn rule_116_lean_vectors_match_the_rust_table() {
    let lean = include_str!("../../../../proof/QCore/NeutralInitSummary.lean");
    let table = lean
        .split("def decisionVectors : List (ActualClass × Bool × CallDecision) := [")
        .nth(1)
        .expect("decisionVectors");
    let table = &table[..table.find("\n]").expect("end of vectors")];
    let lean_code = |name: &str| -> String {
        let name = name.trim().trim_start_matches('.');
        let mut code = String::new();
        for character in name.chars() {
            if character.is_ascii_uppercase() {
                code.push('-');
                code.push(character.to_ascii_lowercase());
            } else {
                code.push(character);
            }
        }
        code
    };
    let rows = table
        .lines()
        .filter(|line| line.trim_start().starts_with('('))
        .map(|line| {
            let line = line.trim().trim_end_matches(',');
            let fields = line[1..line.len() - 1]
                .split(',')
                .map(str::trim)
                .collect::<Vec<_>>();
            (
                lean_code(fields[0]),
                fields[1] == "true",
                lean_code(fields[2]),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), DECISION_VECTORS.len());
    for (row, vector) in rows.iter().zip(DECISION_VECTORS) {
        assert_eq!(row.0, vector.0);
        assert_eq!(row.1, vector.1);
        assert_eq!(row.2, vector.2);
    }
}

#[test]
fn rule_116_admits_only_untracked_aggregate_carrying_nothing() {
    for actual_class in [
        ActualClass::UntrackedAggregate,
        ActualClass::TrackedOwner,
        ActualClass::FormalPointer,
        ActualClass::Other,
    ] {
        for carries in [false, true] {
            let admitted = decide_call(actual_class, carries) == CallDecision::Admit;
            assert_eq!(
                admitted,
                actual_class == ActualClass::UntrackedAggregate && !carries,
                "{actual_class:?} {carries}"
            );
        }
    }
}

#[test]
fn rule_116_neutral_constant_classes_are_exact() {
    for admitted in ["null", "string", "function"] {
        assert!(is_neutral_constant(admitted), "{admitted}");
    }
    for refused in [
        "function-pointer-name",
        "self-address",
        "interior-address",
        "same-object-derived",
        "self-or-neutral",
        "formal-pointer",
        "local-pointer",
        "pointer-read",
        "call",
        "arithmetic",
        "other-address",
        "other",
        "retained-formal",
        "owned-out",
        "member-handoff",
    ] {
        assert!(!is_neutral_constant(refused), "{refused}");
    }
}
