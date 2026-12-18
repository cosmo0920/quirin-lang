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

//! Card `CONF-Q020-Q021-SPLIT`: the source-contract gate's decision table and
//! its mechanical binding to `QCore.SourceContractGate`. Each row's block is
//! parsed from real source, so the binding reads the parser's
//! `function_contract` through `ContractBlock::of`, not a hand-built value.

use qcore_frontend::frontend::{DeclarationKind, parse_source_program};
use qcore_frontend::source_contract_gate::{ContractBlock, UNENFORCED_SOURCE_CONTRACT, refusals};

fn block_of(source: &str) -> ContractBlock {
    let program = parse_source_program(source).expect("the row parses");
    let function = program
        .declarations
        .iter()
        .find(|declaration| declaration.value.kind == DeclarationKind::Function)
        .expect("one source function");
    ContractBlock::of(function.value.function_contract.as_ref())
}

fn source_for(spelling: &str) -> &'static str {
    match spelling {
        "absent" => "fn main() -> i32 { return 0; }",
        "empty" => "fn main() -> i32 contract { } { return 0; }",
        "clauses" => "fn main() -> i32 contract { ensures normal true; } { return 0; }",
        other => panic!("unknown ContractBlock `{other}`"),
    }
}

fn lean_spelling(block: ContractBlock) -> &'static str {
    match block {
        ContractBlock::Absent => "absent",
        ContractBlock::Empty => "empty",
        ContractBlock::Clauses => "clauses",
    }
}

/// Single-source decision vectors (`tests/vectors/source_contract_gate.vectors.json`),
/// bound to `QCore.Vectors.SourceContractGateVectors`.
#[test]
fn source_contract_gate_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/source_contract_gate.vectors.json"
    ));
    let mut harness = vf.harness();
    let actuals = harness.assert_table(
        "admission",
        |row| {
            let block = block_of(source_for(row.str("block")));
            assert_eq!(lean_spelling(block), row.str("block"), "the parser's shape");
            (lean_spelling(block), block.admits())
        },
        |row| (row.str("block"), row.expected_bool()),
    );
    assert_eq!(
        actuals.iter().map(|&(block, _)| block).collect::<Vec<_>>(),
        ["absent", "empty", "clauses"]
    );
    harness.finish();
}

/// The refusals agree with the decision: none exactly when admitted, and
/// every refusal is `Q021`.
#[test]
fn refusals_agree_with_the_decision() {
    for spelling in ["absent", "empty", "clauses"] {
        let source = source_for(spelling);
        let program = parse_source_program(source).unwrap();
        let contract = program.declarations[0].value.function_contract.as_ref();
        let found = refusals(contract);
        assert_eq!(
            found.is_empty(),
            ContractBlock::of(contract).admits(),
            "{spelling}"
        );
        assert!(found.iter().all(|d| d.code == UNENFORCED_SOURCE_CONTRACT));
    }
}
