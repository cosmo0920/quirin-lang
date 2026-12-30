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

import QCore.BareConnectiveNullLeaf

/-!
# An acquisition under a test a later test repeats (card CB-2, rule 11qc)

Route G joins an `if`'s arms, so after
`if (r == 1 && n > 0) { p = alloc(); … } if (r == 1) { … p … } return 0;`
the second test's false edge carries `p`'s identity to the exit as possibly
live. Rule 11qc drops it there when:

* G1/G2: both conditions are conjunctions of pure atoms over slots no other
  lvalue designates, so an atom's value is a function of its operands'
  values (`Atom`, `Atom.stable`);
* G3: every conjunct of the second is a conjunct of the first (`entails`);
* G4/G5: each test runs at most once and no operand of the second is written
  between them, so the operands agree at the two tests (`agreeOn`);
* G6: every producer of the site is reached only through the first test's
  true edge.

Then no execution reaching the second test's false edge acquired the site
(`no_acquisition_on_the_false_edge`), and dropping it from that edge's
abstract state keeps every concrete state the edge has
(`dropping_keeps_the_concrete_states`). The refinement only removes sites
(`refine_only_removes`); a declined premise, another edge or another node
leaves the state unchanged (`a_declined_pair_is_the_identity`,
`another_edge_is_the_identity`); and a row's refusal keeps it `Unknown`
whatever the refinement removes (`a_refusal_keeps_unknown`), so the rule
never makes a refused row `Safe`.

A first or second test whose condition rule 5h desugars into a plan (cards
CB2-PLANNED-GUARD-NODES and CB2-PLANNED-NEGATED-DECIDER, through FQ-26's
bare-connective hook) stands in the CFG as plan nodes, not one branch. Over
`QCore.ConditionCallDesugar`'s desugaring (with
`QCore.BareConnectiveNullLeaf.facts`, FQ-26's path facts), the plan's deciding
node's true-exit edge (`trueOnYes = true` for edge 0, `trueOnYes = false` for
edge 1) is taken exactly when the condition holds
(`the_decider_true_edge_is_the_true_exit`) and every false-exit edge 1 only
when it fails (`a_false_exit_edge_is_a_false_exit`), so the path argument
carries over unchanged (`a_planned_pair_keeps_the_path_argument`). The Rust
selection of those nodes is `plannedGuard`, bound by `plannedVectors`.

## What this is not

Not a model of route G. The operand reader, the write reader
(`may_write_names`) and the Clang `volatile` facts are trust boundary 28's;
the token-level operator reader is bound to Rust by `runVectors`
(`crates/qcore-c-gateway/src/correlated_guard.rs`,
`rule_11qc_run_vectors_hold`).
-/

namespace QCore.CorrelatedGuard

/-- Operand values at one point of an execution. -/
abbrev Env := String → Int

/-- A pure atom: its value and the operands it reads. -/
structure Atom where
  name : String
  reads : List String
  eval : Env → Bool

/-- Two environments agree on `xs`. -/
def agreeOn (xs : List String) (e e' : Env) : Prop := ∀ x ∈ xs, e x = e' x

/-- G1: an atom reads its operands and nothing else. -/
def Atom.pure (a : Atom) : Prop := ∀ e e', agreeOn a.reads e e' → a.eval e = a.eval e'

/-- A conjunction's value. -/
def holds (atoms : List Atom) (e : Env) : Bool := atoms.all (fun a => a.eval e)

/-- The operands of a conjunction. -/
def operands (atoms : List Atom) : List String := atoms.flatMap Atom.reads

/-- G3: every conjunct of `second` is a conjunct of `first`. -/
def entails (first second : List Atom) : Prop := ∀ a ∈ second, a ∈ first

theorem Atom.stable (a : Atom) (hp : a.pure) {e e' : Env} (h : agreeOn a.reads e e') :
    a.eval e = a.eval e' := hp e e' h

/-- A conjunction is stable over environments that agree on its operands. -/
theorem holds_stable (atoms : List Atom) (hp : ∀ a ∈ atoms, a.pure) {e e' : Env}
    (h : agreeOn (operands atoms) e e') : holds atoms e = holds atoms e' := by
  unfold holds
  induction atoms with
  | nil => rfl
  | cons a rest ih =>
    simp only [List.all_cons]
    have ha : a.eval e = a.eval e' := by
      apply hp a (by simp)
      intro x hx
      exact h x (by simp [operands, hx])
    have hrest : rest.all (fun a => a.eval e) = rest.all (fun a => a.eval e') := by
      apply ih
      · intro b hb
        exact hp b (by simp [hb])
      · intro x hx
        apply h x
        simp only [operands, List.flatMap_cons, List.mem_append]
        exact Or.inr hx
    rw [ha, hrest]

/-- G3: the first conjunction true implies the second true. -/
theorem entailed_holds {first second : List Atom} (h : entails first second) {e : Env}
    (hf : holds first e = true) : holds second e = true := by
  unfold holds at *
  rw [List.all_eq_true] at *
  intro a ha
  exact hf a (h a ha)

/-- One execution's view of the pair: the environment at each test, whether
the first test was true, and whether the site was acquired. -/
structure Run where
  atFirst : Env
  atSecond : Env
  firstTrue : Bool
  acquired : Bool

/-- The premises, for one execution: the first test's value is its
conjunction's (it ran once), the site is acquired only through its true
edge (G6), and nothing between the tests wrote the second's operands (G4,
G5). -/
structure Premises (first second : List Atom) (r : Run) : Prop where
  firstValue : r.firstTrue = holds first r.atFirst
  onlyUnderFirst : r.acquired = true → r.firstTrue = true
  unchanged : agreeOn (operands second) r.atFirst r.atSecond
  entailed : entails first second
  pure : ∀ a ∈ second, a.pure

/-- The path argument: on the second test's false edge the site was not
acquired. -/
theorem no_acquisition_on_the_false_edge {first second : List Atom} {r : Run}
    (p : Premises first second r) (hfalse : holds second r.atSecond = false) :
    r.acquired = false := by
  cases hacq : r.acquired with
  | false => rfl
  | true =>
    have hft := p.onlyUnderFirst hacq
    rw [p.firstValue] at hft
    have hs := entailed_holds p.entailed hft
    rw [holds_stable second p.pure p.unchanged] at hs
    rw [hs] at hfalse
    cases hfalse

/-- The abstract edge state: the sites that may be live. -/
abbrev Sites := List Nat

/-- Drop `pruned` from an edge's state. -/
def drop (abs pruned : Sites) : Sites := abs.filter (fun s => !pruned.contains s)

/-- The refinement: on the false edge (`1`) of a node with a decided prune
set; the identity otherwise. -/
def refine (decided : Option Sites) (edge : Nat) (abs : Sites) : Sites :=
  match decided with
  | some pruned => if edge = 1 then drop abs pruned else abs
  | none => abs

theorem refine_only_removes (decided : Option Sites) (edge : Nat) (abs : Sites) :
    ∀ s ∈ refine decided edge abs, s ∈ abs := by
  intro s hs
  unfold refine at hs
  cases decided with
  | none => exact hs
  | some pruned =>
    by_cases he : edge = 1
    · simp only [he, ite_true, drop, List.mem_filter] at hs
      exact hs.1
    · simp only [he, ite_false] at hs
      exact hs

theorem a_declined_pair_is_the_identity (edge : Nat) (abs : Sites) :
    refine none edge abs = abs := rfl

theorem another_edge_is_the_identity (pruned abs : Sites) (edge : Nat) (h : edge ≠ 1) :
    refine (some pruned) edge abs = abs := by
  simp [refine, h]

/-- Soundness of the drop: a concrete live set the abstract state covers and
that holds no pruned site (`no_acquisition_on_the_false_edge`, per site) is
covered by the refined state. -/
theorem dropping_keeps_the_concrete_states (concrete abs pruned : Sites)
    (hcover : ∀ s ∈ concrete, s ∈ abs) (hnone : ∀ s ∈ concrete, s ∉ pruned) :
    ∀ s ∈ concrete, s ∈ refine (some pruned) 1 abs := by
  intro s hs
  simp only [refine, ite_true, drop, List.mem_filter]
  refine ⟨hcover s hs, ?_⟩
  simp [hnone s hs]

/-- A row's verdict from its refusals and its live exit sites. -/
inductive Verdict where
  | safe
  | unknown
  | leak
  deriving DecidableEq, Repr

def verdict (refused : Bool) (live : Sites) : Verdict :=
  if refused then .unknown else if live.isEmpty then .safe else .leak

/-- The refinement removes sites, never a refusal: a refused row stays
`Unknown` whatever it removes. -/
theorem a_refusal_keeps_unknown (decided : Option Sites) (edge : Nat) (abs : Sites) :
    verdict true (refine decided edge abs) = .unknown := by
  simp [verdict]

/-- The measured shape: the false edge of `if (resize == 1)` after
`if (resize == 1 && count > 0) { buf = alloc(); }` drops the buffer, and with
no other site and no refusal the leak leaf is gone. -/
theorem measured_shape_drops_the_leak :
    verdict false (refine (some [0]) 1 [0]) = .safe ∧
      verdict false (refine none 1 [0]) = .leak := by
  decide

/-! ## The operator-run reader (bound to Rust)

One maximal run of `=`, `!`, `<`, `>` tokens inside an atom, read left to
right as C's maximal munch forms operators: at most one comparison, then any
number of `!`. A lone `=` (assignment) or a second comparison (`<<`, `<<=`)
declines. -/

/-- One operator token. -/
inductive Op where
  | eq
  | bang
  | lt
  | gt
  deriving DecidableEq, Repr

/-- `readRun compared run`: whether the rest of a run reads, a comparison
already taken when `compared`. Mirrors `read_operator_run`. -/
def readRun : Bool → List Op → Bool
  | _, [] => true
  | compared, .eq :: .eq :: rest
  | compared, .bang :: .eq :: rest
  | compared, .lt :: .eq :: rest
  | compared, .gt :: .eq :: rest => !compared && readRun true rest
  | compared, .bang :: rest => readRun compared rest
  | compared, .lt :: rest
  | compared, .gt :: rest => !compared && readRun true rest
  | _, .eq :: _ => false

/-- The rows the Rust reader is pinned to: a spelling and whether it reads. -/
def runVectors : List (String × List Op × Bool) := [
  ("= =", [.eq, .eq], true),
  ("! =", [.bang, .eq], true),
  ("< =", [.lt, .eq], true),
  ("> =", [.gt, .eq], true),
  ("<", [.lt], true),
  (">", [.gt], true),
  ("!", [.bang], true),
  ("! !", [.bang, .bang], true),
  ("= = !", [.eq, .eq, .bang], true),
  ("=", [.eq], false),
  ("< <", [.lt, .lt], false),
  ("> >", [.gt, .gt], false),
  ("< < =", [.lt, .lt, .eq], false),
  ("= = =", [.eq, .eq, .eq], false),
  ("! = =", [.bang, .eq, .eq], false),
  ("= = < ", [.eq, .eq, .lt], false)
]

def runVectorsAgree : Bool :=
  runVectors.all (fun (_, run, expected) => readRun false run == expected)

theorem run_vectors_hold : runVectorsAgree = true := by decide

/-- A lone `=` never reads: no assignment is an atom. -/
theorem an_assignment_never_reads (rest : List Op) (h : rest.head? ≠ some .eq) :
    readRun false (.eq :: rest) = false := by
  cases rest with
  | nil => rfl
  | cons o tail =>
    cases o with
    | eq => simp at h
    | bang => rfl
    | lt => rfl
    | gt => rfl

/-! ## Planned guards (card CB2-PLANNED-GUARD-NODES, rule 11qc amended)

FQ-26 (rule 5h amended) lowers a call-free connective with a null leaf, such
as `flag == 1 && !nb`, through rule 5h's desugaring: one decision node per
leaf, the connectives as edges (`ConditionCallDesugar.desugar`). The `if`
then has no single branch node. Rule 11qc reads such a plan as a guard only
through two node sets, and the theorems below show that each stands for the
whole condition:

* as the first test, the *decider* `d`: every decision on leaf `d` goes
  straight to the two exits, and no other edge reaches the true exit
  (`guardedBy`). Then an execution decides leaf `d` true exactly when the
  plan leaves by its true exit (`the_decider_true_edge_is_the_true_exit`),
  that is, exactly when C's value of the condition is true
  (`the_decider_true_edge_is_c_true`);
* as the second test, each node `j` whose edge 1 is the false exit
  (`noIsFalse`): deciding leaf `j` false leaves by the false exit
  (`a_false_exit_edge_is_a_false_exit`), so C's value is false
  (`a_false_exit_edge_is_c_false`).

`a_planned_pair_keeps_the_path_argument` composes both with
`no_acquisition_on_the_false_edge`. The tree is the Rust plan graph with
shared targets unfolded (the desugaring's own premise), and one plan node
stands for one leaf; `plannedGuard` is the Rust selection over that graph
(`correlated_guard::planned_guard`), bound by `plannedVectors`
(`rule_11qc_planned_vectors_hold`). The graph-to-tree correspondence of
`plannedGuard`'s premises to `guardedBy` and `noIsFalse` is a review premise
(trust boundary 28). -/

open ConditionCallDesugar
open BareConnectiveNullLeaf (facts)

/-- The node is the true exit. -/
def isExitTrue {α : Type} : Node α → Bool
  | .exitTrue => true
  | _ => false

/-- The node is the false exit. -/
def isExitFalse {α : Type} : Node α → Bool
  | .exitFalse => true
  | _ => false

/-- Leaf `d` decides the whole test on its `trueOnYes` edge: every decision
on it goes to the true exit on `yes` and the false exit on `no` when
`trueOnYes` is `true`, or to the false exit on `yes` and the true exit on
`no` when `trueOnYes` is `false`, and the true exit is reached from nowhere
else. -/
def guardedBy {α : Type} (d : Nat) (trueOnYes : Bool) : Node α → Bool
  | .call _ k => guardedBy d trueOnYes k
  | .decide i yes no =>
      if i = d then
        if trueOnYes then isExitTrue yes && isExitFalse no
        else isExitFalse yes && isExitTrue no
      else guardedBy d trueOnYes yes && guardedBy d trueOnYes no
  | .exitTrue => false
  | .exitFalse => true

/-- Every decision on leaf `j` goes to the false exit on `no`. -/
def noIsFalse {α : Type} (j : Nat) : Node α → Bool
  | .call _ k => noIsFalse j k
  | .decide i yes no =>
      (if i = j then isExitFalse no else true) && noIsFalse j yes && noIsFalse j no
  | .exitTrue => true
  | .exitFalse => true

theorem isExitTrue_run {α : Type} (v : Nat → Bool) (n : Node α) (h : isExitTrue n = true) :
    run v n = ([], true) ∧ facts v n = [] := by
  cases n <;> simp_all [isExitTrue, run, facts]

theorem isExitFalse_run {α : Type} (v : Nat → Bool) (n : Node α) (h : isExitFalse n = true) :
    run v n = ([], false) ∧ facts v n = [] := by
  cases n <;> simp_all [isExitFalse, run, facts]

/-- **The decider's true edge is the true exit.** Under `guardedBy d trueOnYes`,
an execution takes leaf `d`'s `trueOnYes` edge (`yes` when `trueOnYes = true`,
`no` when `trueOnYes = false`) exactly when the plan leaves by its true exit. -/
theorem the_decider_true_edge_is_the_true_exit {α : Type} (v : Nat → Bool) (d : Nat)
    (trueOnYes : Bool) (n : Node α) (hg : guardedBy d trueOnYes n = true) :
    (run v n).2 = true ↔ (d, trueOnYes) ∈ facts v n := by
  induction n with
  | call x k ih =>
      simp only [guardedBy] at hg
      simp only [run, facts]
      exact ih hg
  | decide i yes no ihy ihn =>
      by_cases hi : i = d
      · subst hi
        cases trueOnYes with
        | false =>
            simp only [guardedBy, ite_true, Bool.false_eq_true, ite_false,
              Bool.and_eq_true] at hg
            obtain ⟨hy, hn⟩ := hg
            obtain ⟨ry, fy⟩ := isExitFalse_run v yes hy
            obtain ⟨rn, fn⟩ := isExitTrue_run v no hn
            cases hv : v i <;> simp [run, facts, hv, ry, fy, rn, fn]
        | true =>
            simp only [guardedBy, ite_true, Bool.and_eq_true] at hg
            obtain ⟨hy, hn⟩ := hg
            obtain ⟨ry, fy⟩ := isExitTrue_run v yes hy
            obtain ⟨rn, fn⟩ := isExitFalse_run v no hn
            cases hv : v i <;> simp [run, facts, hv, ry, fy, rn, fn]
      · simp only [guardedBy, hi, ite_false, Bool.and_eq_true] at hg
        obtain ⟨hy, hn⟩ := hg
        have hne : ∀ b, (d, trueOnYes) ≠ (i, b) := by
          intro b h
          exact hi (Prod.mk.inj h).1.symm
        cases hv : v i
        · simp only [run, facts, hv]
          simp only [Bool.false_eq_true, ite_false, List.mem_cons]
          rw [ihn hn]
          constructor
          · intro h; exact Or.inr h
          · intro h
            cases h with
            | inl h => exact absurd h (hne _)
            | inr h => exact h
        · simp only [run, facts, hv, ite_true, List.mem_cons]
          rw [ihy hy]
          constructor
          · intro h; exact Or.inr h
          · intro h
            cases h with
            | inl h => exact absurd h (hne _)
            | inr h => exact h
  | exitTrue => simp [guardedBy] at hg
  | exitFalse => simp [run, facts]

/-- **A false-exit edge is a false exit.** Under `noIsFalse j`, an
execution that decides leaf `j` false leaves by the false exit. -/
theorem a_false_exit_edge_is_a_false_exit {α : Type} (v : Nat → Bool) (j : Nat)
    (n : Node α) (hn : noIsFalse j n = true) (htaken : (j, false) ∈ facts v n) :
    (run v n).2 = false := by
  induction n with
  | call x k ih =>
      simp only [noIsFalse] at hn
      simp only [run, facts] at *
      exact ih hn htaken
  | decide i yes no ihy ihn =>
      simp only [noIsFalse, Bool.and_eq_true] at hn
      obtain ⟨⟨hhere, hy⟩, hno⟩ := hn
      simp only [facts, List.mem_cons] at htaken
      cases htaken with
      | inl h =>
          have hij : j = i := (Prod.mk.inj h).1
          have hvi : v i = false := (Prod.mk.inj h).2.symm
          subst hij
          simp only [ite_true] at hhere
          simp [run, hvi, (isExitFalse_run v no hhere).1]
      | inr h =>
          cases hv : v i
          · simp only [hv, Bool.false_eq_true, ite_false] at h
            simp only [run, hv, Bool.false_eq_true, ite_false]
            exact ihn hno h
          · simp only [hv, ite_true] at h
            simp only [run, hv, ite_true]
            exact ihy hy h
  | exitTrue => simp [facts] at htaken
  | exitFalse => simp [facts] at htaken

/-- Over the desugaring: the decider's true-exit edge is C's value true. -/
theorem the_decider_true_edge_is_c_true {α : Type} (v : Nat → Bool) (d : Nat)
    (trueOnYes : Bool) (c : Cond α) (hg : guardedBy d trueOnYes (desugar c) = true) :
    (d, trueOnYes) ∈ facts v (desugar c) ↔ (eval v c).2 = true := by
  rw [← the_decider_true_edge_is_the_true_exit v d trueOnYes _ hg,
    the_desugaring_is_c_evaluation]

/-- Over the desugaring: a false-exit edge is C's value false. -/
theorem a_false_exit_edge_is_c_false {α : Type} (v : Nat → Bool) (j : Nat) (c : Cond α)
    (hn : noIsFalse j (desugar c) = true) (htaken : (j, false) ∈ facts v (desugar c)) :
    (eval v c).2 = false := by
  rw [← the_desugaring_is_c_evaluation]
  exact a_false_exit_edge_is_a_false_exit v j _ hn htaken

/-- **The path argument over plans.** The first test's condition `cA`
desugared with decider `d` on its `trueOnYes` edge, the second's `cB` with a
false-exit node `j` (either may be a plain test: a one-leaf plan). If the
site is acquired only when the first's decider edge is taken, C's values of
the two conditions are the conjunctions the reader took (G1), G3–G5 hold, and
the execution takes `j`'s false edge at the second test, the site was not
acquired. -/
theorem a_planned_pair_keeps_the_path_argument {α : Type} {first second : List Atom}
    {r : Run} (cA cB : Cond α) (vA vB : Nat → Bool) (d : Nat) (trueOnYes : Bool) (j : Nat)
    (hg : guardedBy d trueOnYes (desugar cA) = true) (hn : noIsFalse j (desugar cB) = true)
    (hA : (eval vA cA).2 = holds first r.atFirst)
    (hB : (eval vB cB).2 = holds second r.atSecond)
    (hfirst : r.firstTrue = decide ((d, trueOnYes) ∈ facts vA (desugar cA)))
    (honly : r.acquired = true → r.firstTrue = true)
    (hun : agreeOn (operands second) r.atFirst r.atSecond)
    (hent : entails first second) (hpure : ∀ a ∈ second, a.pure)
    (htaken : (j, false) ∈ facts vB (desugar cB)) :
    r.acquired = false := by
  have hvalue : r.firstTrue = holds first r.atFirst := by
    rw [hfirst, ← hA]
    have hiff := the_decider_true_edge_is_c_true vA d trueOnYes cA hg
    cases he : (eval vA cA).2
    · rw [he] at hiff
      simp only [Bool.false_eq_true, iff_false] at hiff
      simp [hiff]
    · rw [he] at hiff
      simp only [iff_true] at hiff
      simp [hiff]
  have hfalse : holds second r.atSecond = false := by
    rw [← hB]
    exact a_false_exit_edge_is_c_false vB j cB hn htaken
  exact no_acquisition_on_the_false_edge
    ⟨hvalue, honly, hun, hent, hpure⟩ hfalse

/-- The FQ7 probe's first test `flag == 1 && !nb` (leaves 0 and 1): leaf 1
decides it on `yes` (`trueOnYes = true`), and both leaves' `no` edges are
false exits. -/
theorem the_probe_conjunction_is_a_planned_guard :
    guardedBy 1 true (desugar (.and (.leaf 0 []) (.leaf 1 [])) : Node Unit) = true ∧
      noIsFalse 0 (desugar (.and (.leaf 0 []) (.leaf 1 [])) : Node Unit) = true ∧
      noIsFalse 1 (desugar (.and (.leaf 0 []) (.leaf 1 [])) : Node Unit) = true := by
  decide

/-- A negated last group (`a && !(b)`) reaches the true exit on leaf 1's
`no` edge (`trueOnYes = false`): leaf 1 decides it on edge 1 (not edge 0),
and leaf 0's `no` edge is a false exit while leaf 1's `no` edge is not. -/
theorem a_negated_last_group_is_a_planned_guard :
    guardedBy 1 false (desugar (.and (.leaf 0 []) (.not (.leaf 1 []))) : Node Unit) = true ∧
      guardedBy 1 true (desugar (.and (.leaf 0 []) (.not (.leaf 1 []))) : Node Unit) = false ∧
      noIsFalse 0 (desugar (.and (.leaf 0 []) (.not (.leaf 1 []))) : Node Unit) = true ∧
      noIsFalse 1 (desugar (.and (.leaf 0 []) (.not (.leaf 1 []))) : Node Unit) = false := by
  decide

/-- A disjunction reaches the true exit from both leaves: no decider on
either edge. -/
theorem a_disjunction_has_no_decider :
    guardedBy 0 true (desugar (.or (.leaf 0 []) (.leaf 1 [])) : Node Unit) = false ∧
      guardedBy 0 false (desugar (.or (.leaf 0 []) (.leaf 1 [])) : Node Unit) = false ∧
      guardedBy 1 true (desugar (.or (.leaf 0 []) (.leaf 1 [])) : Node Unit) = false ∧
      guardedBy 1 false (desugar (.or (.leaf 0 []) (.leaf 1 [])) : Node Unit) = false := by
  decide

/-! ### The Rust selection over the plan graph (bound to Rust) -/

/-- One successor of a plan node. -/
inductive Edge where
  | tru
  | fls
  | node (k : Nat)
  deriving DecidableEq, Repr

/-- The list with each element's index, from `k`. -/
def indexed {β : Type} : Nat → List β → List (Nat × β)
  | _, [] => []
  | k, x :: xs => (k, x) :: indexed (k + 1) xs

/-- `correlated_guard::planned_guard`: each node is `(decides, successors)`.
`some (d, trueEdge, falseNodes)` exactly when every node decides and is
two-way, the true exit is the target of exactly one edge `(d, trueEdge)`
(`0` or `1`), and `d`'s other edge is the false exit; `falseNodes` are the
nodes whose edge 1 is the false exit. -/
def plannedGuard (plan : List (Bool × List Edge)) : Option (Nat × Nat × List Nat) :=
  if plan.all (fun n => n.1 && n.2.length == 2) then
    let trues := (indexed 0 plan).flatMap (fun (i, n) =>
      (indexed 0 n.2).filterMap (fun (e, t) => if t = Edge.tru then some (i, e) else none))
    match trues with
    | [(d, e)] =>
        let ok := match plan[d]? with
          | some (_, [Edge.tru, Edge.fls]) => e == 0
          | some (_, [Edge.fls, Edge.tru]) => e == 1
          | _ => false
        if ok then
          some (d, e, (indexed 0 plan).filterMap
            (fun (i, n) => if n.2[1]? = some Edge.fls then some i else none))
        else none
    | _ => none
  else none

/-- The vector encoding: an edge `0` is the true exit, `1` the false exit,
`k + 2` node `k`. -/
def decodeEdge : Nat → Edge
  | 0 => .tru
  | 1 => .fls
  | k + 2 => .node k

/-- A node `[decides, edge, …]`, `decides` being `1` for a decision. -/
def decodeNode : List Nat → Bool × List Edge
  | [] => (false, [])
  | b :: edges => (b == 1, edges.map decodeEdge)

/-- An expected result: `[]` declines, `d :: e :: falseNodes` is the guard
with decider `d`, true-exit edge `e`, and `falseNodes`. -/
def decodeExpected : List Nat → Option (Nat × Nat × List Nat)
  | d :: e :: rest => some (d, e, rest)
  | _ => none

/-- The rows the Rust selection is pinned to: `(plan, expected)`. -/
def plannedVectors : List (List (List Nat) × List Nat) := [
  ([[1, 0, 1], [1, 2, 1]], [0, 0, 0, 1]),
  ([[1, 0, 1]], [0, 0, 0]),
  ([[1, 0, 1], [1, 2, 1], [1, 3, 1]], [0, 0, 0, 1, 2]),
  ([[1, 0, 1], [1, 1, 2]], [0, 0, 0]),
  ([[1, 1, 0], [1, 2, 1]], [0, 1, 1]),
  ([[1, 1, 0]], [0, 1]),
  ([[1, 2, 0], [1, 2, 1]], []),
  ([[1, 0, 1], [1, 0, 2]], []),
  ([[1, 0, 2], [1, 2, 1]], []),
  ([[0, 0, 1], [1, 2, 1]], []),
  ([[1, 0, 1], [1, 2]], []),
  ([[1, 0, 1, 1]], []),
  ([[1, 0, 0]], []),
  ([], [])
]

def plannedVectorsAgree : Bool :=
  plannedVectors.all (fun (plan, expected) =>
    plannedGuard (plan.map decodeNode) == decodeExpected expected)

theorem planned_vectors_hold : plannedVectorsAgree = true := by decide

/-- A node that does not decide (a call, a write, a producer) declines. -/
theorem a_non_deciding_node_declines (plan : List (Bool × List Edge))
    (h : ∃ n ∈ plan, n.1 = false) : plannedGuard plan = none := by
  obtain ⟨n, hn, hf⟩ := h
  have hall : plan.all (fun n => n.1 && n.2.length == 2) = false := by
    rw [List.all_eq_false]
    exact ⟨n, hn, by simp [hf]⟩
  simp [plannedGuard, hall]

end QCore.CorrelatedGuard
