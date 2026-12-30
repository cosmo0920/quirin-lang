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

//! Card CUSTODY-BREAKAGE-HELPER-ADOPTION: unit tests for the body and
//! call-site decision tables, bound to `QCore.HelperAdoption`.

use super::*;

const ACTUAL_CLASSES: [ActualClass; 4] = [
    ActualClass::TrackedIdentity,
    ActualClass::NullConstant,
    ActualClass::DerivedPointer,
    ActualClass::UnknownOrUntracked,
];

/// Single-source decision vectors (`tests/vectors/helper_adoption.vectors.json`),
/// bound to `QCore.Vectors.HelperAdoptionVectors`.
#[test]
fn helper_adoption_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/helper_adoption.vectors.json"
    ));
    let mut harness = vf.harness();

    harness.assert_table(
        "body_decision",
        |row| {
            decide_body(
                row.bool("has_untracked_store"),
                row.bool("all_stores_unrebound_formal_to_result"),
                row.bool("store_on_all_result_paths"),
                row.bool("null_exit_reachable_from_store"),
                row.bool("result_owned"),
            )
            .code()
        },
        |row| row.expected_str(),
    );

    let lean_spelling = |class: ActualClass| match class {
        ActualClass::TrackedIdentity => "trackedIdentity",
        ActualClass::NullConstant => "nullConstant",
        ActualClass::DerivedPointer => "derivedPointer",
        ActualClass::UnknownOrUntracked => "unknownOrUntracked",
    };
    let actuals = harness.assert_table(
        "call_decision",
        |row| {
            let class = actual_class_of(row.str("class"));
            (lean_spelling(class), decide_actual(class).code())
        },
        |row| (row.str("class"), row.expected_str()),
    );
    let observed = actuals.iter().map(|&(c, _)| c).collect::<Vec<_>>();
    let expected = ACTUAL_CLASSES
        .into_iter()
        .map(lean_spelling)
        .collect::<Vec<_>>();
    assert_eq!(observed, expected);
    harness.finish();
}

fn actual_class_of(spelling: &str) -> ActualClass {
    match spelling {
        "trackedIdentity" => ActualClass::TrackedIdentity,
        "nullConstant" => ActualClass::NullConstant,
        "derivedPointer" => ActualClass::DerivedPointer,
        "unknownOrUntracked" => ActualClass::UnknownOrUntracked,
        other => panic!("unknown ActualClass `{other}`"),
    }
}

#[test]
fn helper_adoption_plain_function_map_withholds_summary() {
    let mut contracts = ResourceContracts::default();
    let contract = ResourceFunctionContract::new(
        [ResourceParameterMode::Borrowed],
        ResourceReturnMode::Owned { nullable: true },
    );
    contracts.insert_helper_adoption(
        "adopt",
        HelperAdoptionContract {
            contract: contract.clone(),
            adoptions: vec![HelperAdoptionMember {
                parameter: 0,
                field: "value".to_owned(),
            }],
        },
    );
    assert!(
        contracts.contract("adopt").is_none(),
        "derived adoption summary must be withheld from the plain function map"
    );
    assert!(
        !contracts.functions().contains_key("adopt"),
        "plain functions map must not expose adopt"
    );
    let stored = contracts
        .helper_adoption("adopt")
        .expect("helper_adoption side table holds adopt");
    assert_eq!(stored.contract, contract);
    assert_eq!(stored.adoptions.len(), 1);
    assert_eq!(stored.adoptions[0].parameter, 0);
    assert_eq!(stored.adoptions[0].field, "value");
}

#[test]
fn derive_custody_summaries_withholds_adopt_from_plain_function_map() {
    if crate::clang_command().is_err() {
        return;
    }
    let source = "\
struct um_value { int type; };
struct um_object { int type; struct um_value *value; };
struct um_object *um_object_create(void);
static struct um_object *adopt(struct um_value *v)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->type = 3;
    obj->value = v;
    return obj;
}
";
    let mut base = ResourceContracts::default();
    base.insert_contract(
        "um_object_create",
        ResourceFunctionContract::new([], ResourceReturnMode::Owned { nullable: true }),
    );
    let tokens = crate::legacy_c::tokenize(source);
    let names = crate::legacy_c::legacy_c_source_functions(source);
    let derivation = crate::legacy_summary::derive_custody_summaries(&tokens, &names, &base);
    assert!(
        derivation.records().iter().all(|r| r.function != "adopt"),
        "adopt must not be in derivation.records()"
    );
    assert!(
        derivation.environment().contract("adopt").is_none(),
        "adopt must not be in the plain function map"
    );
    let adopted = derivation
        .environment()
        .helper_adoption("adopt")
        .expect("adopt should be in helper_adoptions");
    assert_eq!(
        adopted.adoptions,
        vec![HelperAdoptionMember {
            parameter: 0,
            field: "value".to_owned(),
        }]
    );
}
