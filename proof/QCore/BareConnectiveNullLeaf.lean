-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.ConditionCallDesugar

/-! # A call-free `if`/`while`/`for`/`do`-`while` connective with a null leaf (cards FQ-26, `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS`)

Follow-ups `BARE-CONNECTIVE-NULL-LEAF-REFINEMENT` and
`BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS`. The whole-condition route
admits a call-free connective such as `!p && n` or `p && n` as a
custody-neutral operand: both edges are kept and nothing is refined, so a path
on which `p` is null still carries `p`'s acquisition. Rule 5h (amended) hands
such an `if`, `while`, `for`, or `do`-`while` condition to the existing
desugaring (`QCore.ConditionCallDesugar`): one decision node per leaf, the
connectives as edges. A null leaf's node refines its pointer on each edge; a
neutral leaf's node refines nothing. In a loop, every exit-reaching edge
protected by constraint 5c (`loop_exit_edge`) is retained when infeasible so
the loop's continuation is never orphaned.

This module states the admission the Rust checks (`admit`, bound by
`vectors` to `crates/qcore-c-gateway/src/bare_connective_null_leaf.rs`) and
proves that the refinement is sound for both branches and loops:

* the plan decides exactly the leaves C evaluates, in C's order, each with
  its value (`the_plan_decides_exactly_the_leaves_c_evaluates`);
* every fact an edge records is the leaf's value on that execution
  (`every_edge_fact_holds`), so a null leaf's edge refinement is true of the
  concrete pointer (`a_null_edge_refinement_is_true`): the refinement drops
  no execution, it only drops the infeasible pairing of a null edge with a
  live pointer;
* the plan leaves by C's exit (`the_plan_exit_is_c_value`);
* every premise refuses on its own (`an_unsupported_expression_refuses`,
  `a_whole_test_keeps_its_route`, `an_impure_expression_refuses`,
  `another_node_refuses`, `no_null_leaf_refuses`);
* `switch` is refused while `if`, `while`, `for`, and `do`-`while` are
  admitted (`switch_position_refuses`, `loop_positions_admitted`);
* across every visit to a loop header, the plan records exactly the leaves C
  evaluates on that visit (`every_visit_decides_exactly_c_leaves`), every null
  refinement on every visit is true (`every_visit_null_refinement_is_true`),
  and the loop exits iff C's value is false (`every_visit_exits_iff_c_false`);
* any plan node that can reach `.exitFalse` has at least one exit-reaching
  successor (`decide_unique_exit_edge_reaches_false`), and any false evaluation
  witnesses exit reachability (`false_eval_reaches_exit_false`);
* the branch and loop witnesses (`the_true_exit_of_not_p_and_n_has_p_null`,
  `the_witness_paths`, `the_loop_witness_true_exit_has_p_non_null`,
  `the_loop_witness_two_visits`).

The C reader, the plan's node classification and the Rust-to-Lean
correspondence remain review premises (standing constraint 28); the
fixtures of `crates/qcore-c-gateway/tests/bare_connective_null_leaf.rs`
exercise them on bounded shapes.
-/

namespace QCore.BareConnectiveNullLeaf

open ConditionCallDesugar

/-! ## Admission -/

/-- The plan replaces the neutral reading exactly when the whole expression
was admitted as neutral (`supported`), is no single null or distinct test
(`wholeTest`, which keeps its own route), is lexically pure (no call,
assignment, increment, decrement, comma or brace), every plan node is a null
branch or a neutral one, and at least one is a null branch. -/
def admit (supported wholeTest pure allNullOrNeutral someNull : Bool) : Bool :=
  supported && !wholeTest && pure && allNullOrNeutral && someNull

/-- The admission over every input, `supported` the most significant bit. -/
def vectors : List Bool := [false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true, false, false, false, false, false, false, false, false]

def evaluatedVectors : List Bool :=
  [false, true].flatMap fun a => [false, true].flatMap fun b =>
  [false, true].flatMap fun c => [false, true].flatMap fun d =>
  [false, true].map fun e => admit a b c d e

theorem vectors_match : evaluatedVectors = vectors := by decide

theorem the_admitted_vector : admit true false true true true = true := by decide

theorem an_unsupported_expression_refuses (b c d e : Bool) :
    admit false b c d e = false := by simp [admit]

theorem a_whole_test_keeps_its_route (a c d e : Bool) :
    admit a true c d e = false := by simp [admit]

theorem an_impure_expression_refuses (a b d e : Bool) :
    admit a b false d e = false := by simp [admit]

theorem another_node_refuses (a b c e : Bool) :
    admit a b c false e = false := by simp [admit]

theorem no_null_leaf_refuses (a b c d : Bool) :
    admit a b c d false = false := by simp [admit]

/-! ## Edge facts -/

/-- The facts a path through a plan records: at each decision node, the
leaf and the edge taken. -/
def facts {α : Type} (v : Nat → Bool) : Node α → List (Nat × Bool)
  | .call _ k => facts v k
  | .decide i yes no => (i, v i) :: (if v i then facts v yes else facts v no)
  | .exitTrue => []
  | .exitFalse => []

/-- The leaves C's short-circuit evaluation evaluates, in order, each with
its value. -/
def evalFacts {α : Type} (v : Nat → Bool) : Cond α → List (Nat × Bool)
  | .leaf i _ => [(i, v i)]
  | .and a b =>
      if (eval v a).2 then evalFacts v a ++ evalFacts v b else evalFacts v a
  | .or a b =>
      if (eval v a).2 then evalFacts v a else evalFacts v a ++ evalFacts v b
  | .not a => evalFacts v a
  | .choose c a b =>
      if (eval v c).2 then evalFacts v c ++ evalFacts v a
      else evalFacts v c ++ evalFacts v b

theorem facts_calls {α : Type} (v : Nat → Bool) (calls : List α) (k : Node α) :
    facts v (calls.foldr Node.call k) = facts v k := by
  induction calls with
  | nil => simp [List.foldr]
  | cons x rest ih => simp [List.foldr, facts, ih]

theorem facts_assemble {α : Type} (v : Nat → Bool) (c : Cond α) (t f : Node α) :
    facts v (assemble c t f) =
      evalFacts v c ++ facts v (if (eval v c).2 then t else f) := by
  induction c generalizing t f with
  | leaf i calls =>
      simp only [assemble, facts_calls, evalFacts, eval]
      by_cases h : v i <;> simp [facts, h]
  | and a b iha ihb =>
      simp only [assemble, evalFacts, eval]
      rw [iha]
      by_cases ha : (eval v a).2 <;> simp [ha, ihb, List.append_assoc]
  | or a b iha ihb =>
      simp only [assemble, evalFacts, eval]
      rw [iha]
      by_cases ha : (eval v a).2 <;> simp [ha, ihb, List.append_assoc]
  | not a iha =>
      simp only [assemble, evalFacts, eval]
      rw [iha]
      by_cases ha : (eval v a).2 <;> simp [ha]
  | choose c a b ihc iha ihb =>
      simp only [assemble, evalFacts, eval]
      rw [ihc]
      by_cases hc : (eval v c).2 <;> simp [hc, iha, ihb, List.append_assoc]

/-- **The plan decides exactly the leaves C evaluates**, in C's order, each
with the value C gives it. -/
theorem the_plan_decides_exactly_the_leaves_c_evaluates {α : Type}
    (v : Nat → Bool) (c : Cond α) :
    facts v (desugar c) = evalFacts v c := by
  unfold desugar
  rw [facts_assemble]
  by_cases h : (eval v c).2 <;> simp [h, facts]

/-- The plan leaves by the exit C's value selects. -/
theorem the_plan_exit_is_c_value {α : Type} (v : Nat → Bool) (c : Cond α) :
    (run v (desugar c)).2 = (eval v c).2 := by
  rw [the_desugaring_is_c_evaluation]

theorem facts_hold {α : Type} (v : Nat → Bool) (n : Node α) :
    ∀ fact ∈ facts v n, v fact.1 = fact.2 := by
  induction n with
  | call x k ih => simpa [facts] using ih
  | decide i yes no ihy ihn =>
      intro fact hfact
      simp only [facts, List.mem_cons] at hfact
      rcases hfact with h | h
      · subst h; rfl
      · by_cases hv : v i
        · simp [hv] at h; exact ihy fact h
        · simp [hv] at h; exact ihn fact h
  | exitTrue => simp [facts]
  | exitFalse => simp [facts]

/-- **Every edge fact holds**: the edge a decision node takes is the value
its leaf has on the execution. -/
theorem every_edge_fact_holds {α : Type} (v : Nat → Bool) (c : Cond α)
    (i : Nat) (b : Bool) (h : (i, b) ∈ facts v (desugar c)) : v i = b :=
  facts_hold v (desugar c) (i, b) h

/-! ## Null leaves -/

/-- A leaf of an admitted plan: a null test of a pointer (`trueIsNull`:
the test is true exactly when the pointer is null, as `!p` and `p == 0`;
false for `p` and `p != 0`), or a neutral operand the projection does not
decide. -/
inductive Leaf where
  | null (pointer : Nat) (trueIsNull : Bool)
  | neutral
  deriving DecidableEq, Repr

/-- A leaf's value in a concrete state: a null test reads the pointer's
nullness; a neutral leaf has whatever value the execution gives it. -/
def leafValue (isNull : Nat → Bool) (free : Nat → Bool) (leaves : Nat → Leaf)
    (i : Nat) : Bool :=
  match leaves i with
  | .null p t => isNull p == t
  | .neutral => free i

/-- **A null edge refinement is true.** On every edge a null leaf's node
takes, the pointer's concrete nullness is the one the edge refines it to:
null on the edge whose value is `trueIsNull`, non-null on the other. -/
theorem a_null_edge_refinement_is_true {α : Type} (isNull free : Nat → Bool)
    (leaves : Nat → Leaf) (c : Cond α) (i p : Nat) (t b : Bool)
    (hleaf : leaves i = .null p t)
    (h : (i, b) ∈ facts (leafValue isNull free leaves) (desugar c)) :
    isNull p = (b == t) := by
  have hv := every_edge_fact_holds _ c i b h
  simp only [leafValue, hleaf] at hv
  cases hp : isNull p <;> cases t <;> cases b <;> simp_all

/-- A neutral leaf's edge refines nothing: its fact is only its own value. -/
theorem a_neutral_edge_refines_only_itself {α : Type} (isNull free : Nat → Bool)
    (leaves : Nat → Leaf) (c : Cond α) (i : Nat) (b : Bool)
    (hleaf : leaves i = .neutral)
    (h : (i, b) ∈ facts (leafValue isNull free leaves) (desugar c)) :
    free i = b := by
  have hv := every_edge_fact_holds _ c i b h
  simpa [leafValue, hleaf] using hv

/-- The follow-up's witness leaves: `!p` (leaf 0 over pointer 0) and `n`
(leaf 1, neutral). -/
def witnessLeaves : Nat → Leaf
  | 0 => .null 0 true
  | _ => .neutral

/-- **The witness.** On the true exit of `!p && n`, `p` is null, whatever
`n` and the rest of the state are: the arm `return;` holds no acquisition of
`p`, which the neutral reading could not see. -/
theorem the_true_exit_of_not_p_and_n_has_p_null (isNull free : Nat → Bool)
    (h : (run (leafValue isNull free witnessLeaves)
      (desugar (.and (.leaf 0 ([] : List Unit)) (.leaf 1 [])))).2 = true) :
    isNull 0 = true := by
  rw [the_plan_exit_is_c_value] at h
  simp only [eval, leafValue, witnessLeaves] at h
  cases h0 : isNull 0 <;> simp_all

/-- Non-vacuity: with `p` non-null the plan takes the false exit after
deciding only `!p`; with `p` null and `n` true it decides both leaves and
takes the true exit. -/
theorem the_witness_paths :
    facts (leafValue (fun _ => false) (fun _ => true) witnessLeaves)
        (desugar (.and (.leaf 0 ([] : List Unit)) (.leaf 1 []))) = [(0, false)] ∧
    facts (leafValue (fun _ => true) (fun _ => true) witnessLeaves)
        (desugar (.and (.leaf 0 ([] : List Unit)) (.leaf 1 []))) =
      [(0, true), (1, true)] := by
  decide

/-! ## Loop positions and multi-visit soundness (card `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS`)

A loop's header (`while`, `for`, or `do`-`while`) is the plan's entry: every
back edge and `continue` re-enters it, so each visit evaluates the condition
afresh in that visit's state, records exactly C's evaluated leaf facts for
that visit, and leaves the loop on the visits where C's value is false. -/

/-- Controlling-expression positions where bare-connective null-leaf lowering
is considered: `if`, `while`, `for`, and `do`-`while` are admitted; `switch`
is refused. -/
inductive Position where
  | branch
  | whileLoop
  | forLoop
  | doWhile
  | switch
  deriving DecidableEq, Repr

/-- Whether a controlling-expression position is admitted for bare-connective
null-leaf lowering. -/
def positionAdmitted : Position → Bool
  | .branch => true
  | .whileLoop => true
  | .forLoop => true
  | .doWhile => true
  | .switch => false

theorem switch_position_refuses : positionAdmitted .switch = false := rfl

theorem loop_positions_admitted :
    positionAdmitted .whileLoop = true ∧
    positionAdmitted .forLoop = true ∧
    positionAdmitted .doWhile = true := by
  decide

/-- The per-visit facts recorded across `k` visits to a loop header. -/
def visitFacts {α : Type} (vs : List (Nat → Bool)) (c : Cond α) :
    List (List (Nat × Bool)) :=
  vs.map fun v => facts v (desugar c)

/-- **Every loop visit decides exactly the leaves C evaluates**, in C's order,
each with its value on that visit (cf.
`ConditionCallDesugar.every_visit_re_evaluates_the_condition`). -/
theorem every_visit_decides_exactly_c_leaves {α : Type}
    (vs : List (Nat → Bool)) (c : Cond α) :
    visitFacts vs c = vs.map fun v => evalFacts v c := by
  simp [visitFacts, the_plan_decides_exactly_the_leaves_c_evaluates]

/-- On every visit in a loop execution, every null leaf's edge refinement is
true of that visit's concrete pointer nullness. -/
theorem every_visit_null_refinement_is_true {α : Type}
    (states : List ((Nat → Bool) × (Nat → Bool)))
    (leaves : Nat → Leaf) (c : Cond α)
    (isNull free : Nat → Bool) (i p : Nat) (t b : Bool)
    (_hstate : (isNull, free) ∈ states)
    (hleaf : leaves i = .null p t)
    (hfact : (i, b) ∈ facts (leafValue isNull free leaves) (desugar c)) :
    isNull p = (b == t) :=
  a_null_edge_refinement_is_true isNull free leaves c i p t b hleaf hfact

/-- On every visit, the loop leaves (`exitFalse`) exactly when C's value of
the condition is false. -/
theorem every_visit_exits_iff_c_false {α : Type}
    (vs : List (Nat → Bool)) (c : Cond α) :
    vs.map (fun v => (run v (desugar c)).2 == false) =
      vs.map (fun v => (eval v c).2 == false) := by
  simp [the_plan_exit_is_c_value]

/-- Whether a plan node can reach `.exitFalse` (the loop exit). -/
def canReachFalse {α : Type} : Node α → Bool
  | .call _ k => canReachFalse k
  | .decide _ yes no => canReachFalse yes || canReachFalse no
  | .exitTrue => false
  | .exitFalse => true

/-- Every `decide` node that can reach `.exitFalse` has at least one edge that
can reach `.exitFalse`; when one edge cannot (as in `while (p || n)`), the
other must, and retaining that unique exit-reaching edge as `loop_exit_edge`
(constraint 5c) prevents pruning from orphaning the loop's continuation. -/
theorem decide_unique_exit_edge_reaches_false {α : Type}
    (i : Nat) (yes no : Node α)
    (h : canReachFalse (.decide i yes no) = true) :
    canReachFalse yes = true ∨ canReachFalse no = true := by
  simp only [canReachFalse, Bool.or_eq_true] at h
  exact h

/-- Any execution of `n` that exits via `.exitFalse` witnesses that `n` can
reach `.exitFalse`. -/
theorem false_eval_reaches_exit_false {α : Type} (v : Nat → Bool) (n : Node α)
    (h : (run v n).2 = false) : canReachFalse n = true := by
  induction n with
  | call _ k ih => exact ih h
  | decide i yes no ihy ihn =>
      simp only [run] at h
      by_cases hv : v i
      · simp only [hv, ↓reduceIte] at h
        simp [canReachFalse, ihy h]
      · simp only [hv, Bool.false_eq_true, ↓reduceIte] at h
        simp [canReachFalse, ihn h]
  | exitTrue => simp [run] at h
  | exitFalse => rfl

/-- Loop witness leaves: `p != 0` (leaf 0 over pointer 0, `trueIsNull = false`)
and `n` (leaf 1, neutral). -/
def loopWitnessLeaves : Nat → Leaf
  | 0 => .null 0 false
  | _ => .neutral

/-- **Loop witness.** On the body-entry (`true`) exit of `while (p && n)`, `p`
is non-null, whatever `n` and the rest of the state are. -/
theorem the_loop_witness_true_exit_has_p_non_null (isNull free : Nat → Bool)
    (h : (run (leafValue isNull free loopWitnessLeaves)
      (desugar (.and (.leaf 0 ([] : List Unit)) (.leaf 1 [])))).2 = true) :
    isNull 0 = false := by
  rw [the_plan_exit_is_c_value] at h
  simp only [eval, leafValue, loopWitnessLeaves] at h
  cases h0 : isNull 0 <;> simp_all

/-- Non-vacuity across two visits of `while (p && n)`: visit 1 with `p`
non-null and `n` true enters the body; visit 2 after `p = 0` leaves after
testing only `p`. -/
theorem the_loop_witness_two_visits :
    visitFacts
      [ leafValue (fun _ => false) (fun _ => true) loopWitnessLeaves
      , leafValue (fun _ => true) (fun _ => true) loopWitnessLeaves ]
      (.and (.leaf 0 ([] : List Unit)) (.leaf 1 [])) =
    [ [(0, true), (1, true)], [(0, false)] ] := by
  decide

end QCore.BareConnectiveNullLeaf
