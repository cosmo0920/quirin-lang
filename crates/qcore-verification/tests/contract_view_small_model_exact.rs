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

//! Card `CONTRACT-VIEW-SMALL-MODEL-UNPROVED`: conformance suite for exact
//! decision agreement of `qcore_contract::contract_views::entails` on positive
//! and negative view-entailment controls, load-bearing fresh-value bounds,
//! cone-of-influence behavior, and fail-closed scope boundaries.
//!
//! Pure Rust test over `i128` ghost assignments with no host-width-dependent C
//! fixtures, so it is byte-identical under LP64 and LLP64.

use qcore_contract::contract_views::entails;

#[test]
fn allocator_view_entailment_positive_and_negative_controls() {
    let malloc_premises = [
        "result_null == 0 or result_null == 1",
        "size != 0 or result_null == 1",
        "backend_calls == (size != 0)",
        "size == 0 or forwarded_size == size",
        "size == 0 or result_is_backend == 1",
        "live_after == (result_null == 0)",
    ];
    let owned_nullable =
        "(result_null == 1 and live_after == 0) or (result_null == 0 and live_after == 1 and result_is_backend == 1)";

    let positive = entails(&malloc_premises, owned_nullable)
        .expect("allocator entailment must stay within the equality fragment");
    assert!(positive.holds);
    assert!(positive.dropped_premises.is_empty());
    assert!(positive.counterexample.is_none());
    assert!(positive.assignments > 0);

    // Negative control: replacing the custody link with `live_after == 1`
    // breaks the null arm and must be refuted with a concrete counterexample.
    let mutated_malloc_premises = [
        "result_null == 0 or result_null == 1",
        "size != 0 or result_null == 1",
        "backend_calls == (size != 0)",
        "size == 0 or forwarded_size == size",
        "size == 0 or result_is_backend == 1",
        "live_after == 1",
    ];
    let negative = entails(&mutated_malloc_premises, owned_nullable)
        .expect("mutated allocator check must evaluate cleanly");
    assert!(!negative.holds);
    assert!(negative.dropped_premises.is_empty());
    let ce = negative
        .counterexample
        .expect("refuted entailment must report a counterexample");
    assert_eq!(ce.get("result_null"), Some(&1));
    assert_eq!(ce.get("live_after"), Some(&1));

    // `flb_free` positive and negative controls.
    let free_goal = "live_after == 0 and forwarded_input == 1";
    let free_ok = entails(
        &[
            "backend_calls == 1",
            "forwarded_input == 1",
            "live_after == 0",
        ],
        free_goal,
    )
    .expect("free positive control");
    assert!(free_ok.holds);
    assert!(free_ok.counterexample.is_none());

    let free_bad = entails(
        &[
            "backend_calls == 1",
            "forwarded_input == 1",
            "live_after == 1",
        ],
        free_goal,
    )
    .expect("free negative control");
    assert!(!free_bad.holds);
    let free_ce = free_bad
        .counterexample
        .expect("refuted free entailment must report a counterexample");
    assert_eq!(free_ce.get("live_after"), Some(&1));
}

#[test]
fn fresh_value_count_matches_largest_comparison_component() {
    // Load-bearing 2-variable control (mirrors Lean `fresh_value_count_is_load_bearing`):
    // requires at least 2 distinct fresh values outside {0, 1}.
    let two_var_premises = ["x != 0", "x != 1", "y != 0", "y != 1", "x != y"];
    let two_var = entails(&two_var_premises, "x == y").expect("2-variable disequality must decide");
    assert!(!two_var.holds);
    let ce2 = two_var
        .counterexample
        .expect("2-variable disequality must produce a counterexample");
    let x = ce2["x"];
    let y = ce2["y"];
    assert!(x != 0 && x != 1);
    assert!(y != 0 && y != 1);
    assert_ne!(x, y);

    // 3-variable clique control: requires at least 3 distinct fresh values outside {0, 1}.
    let three_var_premises = [
        "a != 0", "a != 1", "b != 0", "b != 1", "c != 0", "c != 1", "a != b", "b != c", "a != c",
    ];
    let three_var =
        entails(&three_var_premises, "a == b").expect("3-variable clique must decide");
    assert!(!three_var.holds);
    let ce3 = three_var
        .counterexample
        .expect("3-variable clique must produce a counterexample");
    let (a, b, c) = (ce3["a"], ce3["b"], ce3["c"]);
    assert!(a != 0 && a != 1 && b != 0 && b != 1 && c != 0 && c != 1);
    assert!(a != b && b != c && a != c);

    // Equality transitivity holds; disequality is not transitive.
    assert!(
        entails(&["a == b", "b == c", "c == 42"], "a == 42")
            .expect("equality transitivity")
            .holds
    );
    assert!(
        entails(&["a == b", "b != c"], "a != c")
            .expect("mixed equality/disequality")
            .holds
    );
    let nontrans = entails(&["a != b", "b != c"], "a != c").expect("disequality non-transitivity");
    assert!(!nontrans.holds);
    let ce_nt = nontrans
        .counterexample
        .expect("disequality non-transitivity counterexample");
    assert_eq!(ce_nt["a"], ce_nt["c"]);
    assert_ne!(ce_nt["a"], ce_nt["b"]);
}

#[test]
fn non_name_subterms_and_negative_literals_decide_exactly() {
    assert!(
        entails(&["x == (y == 0)", "y == 5"], "x == 0")
            .expect("comparison subterm false")
            .holds
    );
    assert!(
        entails(&["x == (y == 0)", "y == 0"], "x == 1")
            .expect("comparison subterm true")
            .holds
    );
    assert!(
        entails(&["x == -7"], "x != 0 and x != 1")
            .expect("negative literal nonzero")
            .holds
    );

    // A fresh value above all literals refutes `x == 2` even when `x != -7, 0, 1`.
    let fresh_refute = entails(&["x != -7", "x != 0", "x != 1"], "x == 2")
        .expect("negative literal fresh-value control");
    assert!(!fresh_refute.holds);
    let ce = fresh_refute
        .counterexample
        .expect("fresh-value refutation counterexample");
    let x = ce["x"];
    assert!(x != -7 && x != 0 && x != 1 && x != 2);
}

#[test]
fn cone_of_influence_is_exact_for_sat_unrelated_and_fail_closed_for_unsat_unrelated() {
    // Satisfiable unrelated premise `y == 1` is pruned without changing the answer.
    let sat_pos = entails(&["x == 1", "y == 1"], "x != 0").expect("sat unrelated positive");
    assert!(sat_pos.holds);

    let sat_neg = entails(&["x != 0", "y == 1"], "x == 1").expect("sat unrelated negative");
    assert!(!sat_neg.holds);
    let ce = sat_neg
        .counterexample
        .expect("sat unrelated counterexample");
    assert!(ce.contains_key("x"));
    assert!(
        !ce.contains_key("y"),
        "unrelated variable `y` should be outside the cone of influence"
    );

    // Mirrors Lean `unsatisfiable_disjoint_premise_fails_closed`:
    // an unsatisfiable premise on a disjoint variable is pruned, so the
    // decision procedure fails closed (`holds == false`) instead of accepting
    // vacuously.
    let unsat_disjoint = entails(&["y == 0 and y == 1"], "x == 0").expect("unsat disjoint premise");
    assert!(!unsat_disjoint.holds);
    assert!(unsat_disjoint.counterexample.is_some());

    // Ground premises (`own.is_empty()`) remain in the cone of influence.
    let ground_unsat = entails(&["0 == 1"], "x == 0").expect("ground unsat premise");
    assert!(ground_unsat.holds);
}

#[test]
fn out_of_fragment_and_budget_limits_fail_closed() {
    // Premises outside the fragment are dropped soundly and reported visibly.
    let dropped_only = entails(&["x > 0"], "x != 0").expect("out-of-fragment premise dropped");
    assert!(!dropped_only.holds);
    assert_eq!(dropped_only.dropped_premises, vec!["x > 0".to_owned()]);

    let dropped_with_witness = entails(&["x > 0", "old(x) == 1", "x == 2"], "x != 0")
        .expect("in-fragment premise still discharges goal");
    assert!(dropped_with_witness.holds);
    assert_eq!(
        dropped_with_witness.dropped_premises,
        vec!["x > 0".to_owned(), "old(x) == 1".to_owned()]
    );

    // Goals outside the fragment are refused (`Err`).
    for goal in [
        "x > 0",
        "x < 10",
        "x + y == 0",
        "old(x) == 1",
        "-x == 0",
        "and == 1",
    ] {
        assert!(
            entails(&[], goal).is_err(),
            "out-of-fragment goal `{goal}` must be refused fail-closed"
        );
    }

    // Domain overflow (`i128::MAX` cannot allocate a fresh value above `top`) fails closed.
    let overflow_goal = format!("x == {}", i128::MAX);
    assert!(
        entails(&[], &overflow_goal).is_err(),
        "domain overflow above i128::MAX must fail closed"
    );

    // Assignment budget overflow (`3^16 > 2^24 = MAX_ENUMERATED_ASSIGNMENTS`) fails closed.
    let goal = (0..16)
        .map(|i| format!("v{i} != 0"))
        .collect::<Vec<_>>()
        .join(" and ");
    assert!(
        entails(&[], &goal).is_err(),
        "exceeding MAX_ENUMERATED_ASSIGNMENTS must fail closed"
    );
}
