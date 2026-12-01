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

//! Card K2-BUILTIN-BIT-COUNTS (rule 94): the builtin table, the guard
//! reading, the decision, and their binding to `QCore.BitCountBuiltins`.

use crate::bit_count_builtins::{
    Admission, BUILTINS, CALL_VECTORS, Cond, DECISION_VECTORS, ENTRY_VECTORS, Guard, PROOF_VECTORS,
    REFUTE_VECTORS, RULE, Reason, Site, SiteFacts, code, decide, decide_entry, discharges,
    entry_code, entry_vector, is_bit_count, matched, neutral_contract, premise_name, proves,
    refutes, unmet_callee, unmet_description, vector_cond, vector_facts,
};
use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

const LEAN: &str = include_str!("../../../../proof/QCore/BitCountBuiltins.lean");
const ENTRY_LEAN: &str = include_str!("../../../../proof/QCore/BitCountEntryPremise.lean");

#[test]
fn the_table_is_the_six_bit_counts_and_lean_s() {
    assert_eq!(RULE, "94");
    let names = BUILTINS
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def builtinNames : List String := [{names}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
    for (name, _) in BUILTINS {
        assert!(is_bit_count(name));
    }
    for other in [
        "__builtin_popcount",
        "__builtin_ffs",
        "__builtin_clrsb",
        "clz",
        "__builtin_expect",
    ] {
        assert!(!is_bit_count(other), "{other}");
    }
}

#[test]
fn the_neutral_contract_borrows_its_one_scalar_and_returns_no_custody() {
    let contract = neutral_contract();
    assert_eq!(contract.parameters, vec![ResourceParameterMode::Borrowed]);
    assert_eq!(contract.result, ResourceReturnMode::None);
    assert!(!contract.has_container_effect());
    assert!(contract.parameter_kinds.is_empty());
    assert!(contract.link_members.is_empty());
}

#[test]
fn the_proof_vectors_hold_and_are_lean_s() {
    for (shape, edge, expected) in PROOF_VECTORS {
        assert_eq!(
            proves(&vector_cond(shape), edge),
            expected,
            "{shape} on {edge}"
        );
    }
    let rows = PROOF_VECTORS
        .iter()
        .map(|(s, e, x)| format!("(\"{s}\", {e}, {x})"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def proofVectors : List (String × Bool × Bool) := [{rows}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn the_refute_vectors_hold_and_are_lean_s() {
    for (shape, edge, expected) in REFUTE_VECTORS {
        assert_eq!(
            refutes(&vector_cond(shape), edge),
            expected,
            "{shape} on {edge}"
        );
    }
    let rows = REFUTE_VECTORS
        .iter()
        .map(|(s, e, x)| format!("(\"{s}\", {e}, {x})"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def refuteVectors : List (String × Bool × Bool) := [{rows}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn a_dead_statement_arm_needs_structured_flow_and_a_live_one_keeps_its_refusal() {
    // A constant-false branch admits even a narrowed operand on structured
    // flow; a label could reach it, so unstructured flow keeps the refusal.
    let mut facts = vector_facts("dead_arm");
    assert_eq!(decide(&facts), Ok(()));
    facts.structured = false;
    assert_eq!(decide(&facts), Err(Reason::Operand));
    // The edge the constant takes is live: the narrowed operand is refused.
    let live = SiteFacts {
        guards: vec![Guard::Branch {
            cond: Cond::Const(true),
            edge: true,
        }],
        ..vector_facts("dead_arm")
    };
    assert_eq!(decide(&live), Err(Reason::Operand));
    // No other condition refutes an edge.
    for cond in [Cond::Read, Cond::Other, Cond::Unequal] {
        for edge in [true, false] {
            assert!(!refutes(&cond, edge));
        }
    }
}

#[test]
fn the_decision_vectors_hold_and_are_lean_s() {
    for (shape, answer) in DECISION_VECTORS {
        assert_eq!(code(decide(&vector_facts(shape))), answer, "{shape}");
    }
    let rows = DECISION_VECTORS
        .iter()
        .map(|(s, a)| format!("(\"{s}\", \"{a}\")"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def decisionVectors : List (String × String) := [{rows}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn a_condition_that_says_nothing_of_x_proves_nothing() {
    for edge in [true, false] {
        assert!(!proves(&Cond::Other, edge));
        assert!(!proves(&Cond::Zero, edge));
        // `x < 0` is not read: always false for an unsigned `x`, and the
        // rule claims nothing about signed ranges.
        let lt = Cond::Compare("<", Box::new(Cond::Read), Box::new(Cond::Zero));
        assert!(!proves(&lt, edge));
    }
    // `x & 1` is no read of `x`; `x - 1` neither.
    assert!(!proves(
        &Cond::Compare("&", Box::new(Cond::Read), Box::new(Cond::Zero)),
        true
    ));
}

#[test]
fn every_refusal_has_its_key_and_no_guard_admits_an_unstable_object() {
    let unstable = SiteFacts {
        named_operand: true,
        stable: false,
        structured: true,
        guards: vec![Guard::Expression {
            cond: vector_cond("x"),
            edge: true,
        }],
    };
    assert_eq!(decide(&unstable), Err(Reason::Unstable));
    assert_eq!(Reason::Unmatched.key(), "bit-count-sites-unmatched");
}

#[test]
fn sites_match_by_line_and_callee_multiset() {
    let site = |line, callee: &str| Site {
        callee: callee.to_owned(),
        line,
        formal: None,
        facts: vector_facts("branch_guard"),
    };
    let tokens = vec![
        (3, "__builtin_clz".to_owned()),
        (3, "__builtin_clz".to_owned()),
    ];
    assert!(matched(
        &tokens,
        &[site(3, "__builtin_clz"), site(3, "__builtin_clz")]
    ));
    assert!(!matched(&tokens, &[site(3, "__builtin_clz")]));
    assert!(!matched(
        &tokens,
        &[site(3, "__builtin_clz"), site(4, "__builtin_clz")]
    ));
    assert!(!matched(&tokens[..1], &[site(3, "__builtin_ctz")]));
}

// ---- Card K2-CALLER-NONZERO-PRECONDITION: the entry premise ----

#[test]
fn the_entry_vectors_hold_and_are_lean_s() {
    for (shape, answer) in ENTRY_VECTORS {
        let (facts, formal, closed) = entry_vector(shape);
        assert_eq!(
            entry_code(decide_entry(&facts, formal, closed)),
            answer,
            "{shape}"
        );
    }
    let rows = ENTRY_VECTORS
        .iter()
        .map(|(s, a)| format!("(\"{s}\", \"{a}\")"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def entryVectors : List (String × String) := [{rows}]");
    assert!(ENTRY_LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn the_call_vectors_hold_and_are_lean_s() {
    for (shape, answer) in CALL_VECTORS {
        let measured = if discharges(&vector_facts(shape)) {
            "discharged"
        } else {
            "undischarged"
        };
        assert_eq!(measured, answer, "{shape}");
    }
    let rows = CALL_VECTORS
        .iter()
        .map(|(s, a)| format!("(\"{s}\", \"{a}\")"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def callVectors : List (String × String) := [{rows}]");
    assert!(ENTRY_LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn a_premise_is_never_taken_where_rule_94_admits_or_refuses_otherwise() {
    // Every rule 94 decision vector reads the same under any formal and
    // closure, except an unguarded stable formal of a closed function.
    for (shape, _) in DECISION_VECTORS {
        let facts = vector_facts(shape);
        for formal in [None, Some(0), Some(3)] {
            for closed in [false, true] {
                let entry = decide_entry(&facts, formal, closed);
                match decide(&facts) {
                    Ok(()) => assert_eq!(entry, Ok(Admission::Admit), "{shape}"),
                    Err(Reason::Unguarded) if closed && formal.is_some() => {
                        assert_eq!(entry, Ok(Admission::Premise(formal.unwrap())), "{shape}");
                    }
                    Err(reason) => assert_eq!(entry, Err(reason), "{shape}"),
                }
            }
        }
    }
}

#[test]
fn an_unmet_premise_spelling_names_the_callee_and_the_premise() {
    assert_eq!(premise_name("f", 1), "bit-count-entry-nonzero:f:1");
    assert_eq!(
        unmet_callee("bit_count_nonzero_0__find_lsb"),
        Some("find_lsb")
    );
    assert_eq!(unmet_callee("bit_count_nonzero_12__a__b"), Some("a__b"));
    assert_eq!(
        unmet_description("bit_count_nonzero_0__f").as_deref(),
        Some(
            "call to `f` outside its entry premise `bit-count-entry-nonzero:f:0` (the actual is \
             not proved nonzero)"
        )
    );
    for other in [
        "bit_count_nonzero___f",
        "bit_count_nonzero_x__f",
        "bit_count_nonzero_0__",
        "loop_owner__f",
        "f",
    ] {
        assert_eq!(unmet_callee(other), None, "{other}");
        assert_eq!(unmet_description(other), None, "{other}");
    }
}
