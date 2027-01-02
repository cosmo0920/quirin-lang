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

import QCore.Variadics

/-!
# `va_list` protocol precision for `do { ... } while (0)`

Card **CG26-VA-PROTOCOL-PRECISION**: macro wrappers commonly expand to
`do { ... } while (0)`. Drawing a back-edge from the `while (0)` test node
back to the loop entry causes `va_list_protocol::check` to treat a single-pass
macro body as a looping second pass over `ap` (for example, falsely refusing
`do { cg_vlog(fmt, ap); } while (0);` as a second pass).

When the `DoStmt` controlling expression is a side-effect-free literal zero
integer (`0`, `0u`, `0L`, `0UL`, `0LL`, `0ULL`, `(0)`), its C11 6.8.5.2 test
is always false and the back-edge is unreachable in every concrete execution.
For any other controlling expression (non-zero integer literal, variable, call,
cast, or operator), `isLiteralZero` returns `false` and the back-edge is
retained fail-closed.

This module proves on top of `QCore.Variadics`:

1. `isLiteralZero_refutes_repeat` and `canRepeat_implies_not_literal_zero`:
   omitting the back-edge happens strictly when the controlling expression
   cannot repeat in any concrete execution.
2. `feasible_reach_preserved`: every concretely feasible path in the full
   `DoStmt` graph (with back-edge) is a `Reach` path in `doGraph` (which omits
   the back-edge iff `isLiteralZero cond = true`).
3. `certified_do_while_no_violation` and `certified_do_while_exit_ok`:
   certifying `doGraph` guarantees that no concretely feasible execution hits a
   protocol violation or reaches function exit without `va_end`.
4. Concrete precision and fail-closed refusal theorems:
   - `do { pass(ap); } while (0)` and `do { start; arg; end; } while (0)` are
     certified when `cond = .litZero`;
   - `do { pass(ap); } while (cond)` and `do { start(ap); } while (cond)` retain
     the back-edge and are certified by no assignment;
   - missing `va_end`, double `va_start`, and `va_arg` after `va_end` inside
     `do { ... } while (0)` are certified by no assignment.
-/

namespace QCore.VaProtocolDoWhileZero

open QCore.Variadics

/-! ## Condition classification -/

/-- Abstract classification of a `DoStmt` controlling expression, matching
    `va_list_protocol::is_literal_zero_condition`. -/
inductive DoCond where
  /-- Pure literal zero integer (`0`, `0u`, `0L`, `0UL`, `0LL`, `0ULL`, `(0)`). -/
  | litZero
  /-- Non-zero integer literal (`1`, `2`, ...). -/
  | litNonZero (n : Nat) (hn : n ≠ 0)
  /-- Any non-literal expression (variable, call, operator, cast, ...). -/
  | nonLiteral
  deriving DecidableEq

/-- The Rust predicate `is_literal_zero_condition`. -/
def isLiteralZero : DoCond → Bool
  | .litZero => true
  | .litNonZero _ _ => false
  | .nonLiteral => false

/-- Whether a concrete execution of `do { ... } while (cond)` can take the
    back-edge (`cond != 0`). -/
def canRepeat : DoCond → Prop
  | .litZero => False
  | .litNonZero _ _ => True
  | .nonLiteral => True

theorem isLiteralZero_refutes_repeat (c : DoCond) (h : isLiteralZero c = true) :
    ¬ canRepeat c := by
  cases c with
  | litZero => intro hf; exact hf
  | litNonZero _ _ => simp [isLiteralZero] at h
  | nonLiteral => simp [isLiteralZero] at h

theorem canRepeat_implies_not_literal_zero (c : DoCond) (h : canRepeat c) :
    isLiteralZero c = false := by
  cases c with
  | litZero => exact False.elim h
  | litNonZero _ _ => rfl
  | nonLiteral => rfl

/-! ## Graph construction and feasible concrete reachability -/

/-- Add a single edge `fromNode → toNode` to graph `g`. -/
def addEdge (g : List Node) (fromNode toNode : Nat) : List Node :=
  g.mapIdx fun i node =>
    if i == fromNode then { node with succ := toNode :: node.succ } else node

/-- The `DoStmt` CFG emitted by `va_list_protocol.rs`: starting from `gBase`
    (which contains the loop entry, body, breaks, continues, and test node
    without the back-edge), add the back-edge `test → doEntry` unless
    `isLiteralZero c = true`. -/
def doGraph (c : DoCond) (gBase : List Node) (test doEntry : Nat) : List Node :=
  if isLiteralZero c then gBase else addEdge gBase test doEntry

theorem addEdge_length (g : List Node) (fromNode toNode : Nat) :
    (addEdge g fromNode toNode).length = g.length := by
  simp [addEdge]

theorem nodeAt_addEdge_ops (g : List Node) (fromNode toNode n : Nat) :
    (nodeAt (addEdge g fromNode toNode) n).ops = (nodeAt g n).ops := by
  simp only [nodeAt, addEdge, List.getD_eq_getElem?_getD, List.getElem?_mapIdx]
  cases h : g[n]? with
  | none => rfl
  | some node =>
    simp only [Option.map_some, Option.getD_some]
    split <;> rfl

theorem nodeAt_addEdge_succ_mem (g : List Node) (fromNode toNode n m : Nat)
    (hm : m ∈ (nodeAt g n).succ) :
    m ∈ (nodeAt (addEdge g fromNode toNode) n).succ := by
  simp only [nodeAt, addEdge, List.getD_eq_getElem?_getD, List.getElem?_mapIdx]
  cases h : g[n]? with
  | none =>
    simp [nodeAt, List.getD_eq_getElem?_getD, h] at hm
  | some node =>
    simp only [nodeAt, List.getD_eq_getElem?_getD, h, Option.getD_some] at hm
    simp only [Option.map_some, Option.getD_some]
    split
    · exact List.mem_cons_of_mem toNode hm
    · exact hm

theorem nodeAt_addEdge_back_edge (g : List Node) (fromNode toNode : Nat)
    (hbound : fromNode < g.length) :
    toNode ∈ (nodeAt (addEdge g fromNode toNode) fromNode).succ := by
  simp only [nodeAt, addEdge, List.getD_eq_getElem?_getD, List.getElem?_mapIdx]
  have hsome : g[fromNode]? = some g[fromNode] := List.getElem?_eq_getElem hbound
  rw [hsome]
  simp

/-- Concretely feasible reachability in a `DoStmt` graph:
    - Every edge of `gBase` is concretely feasible;
    - The back-edge `test → doEntry` is concretely feasible only when
      `canRepeat c` holds (and `test < gBase.length`). -/
inductive FeasibleReach (gBase : List Node) (o : Origin) (entry : Nat)
    (c : DoCond) (test doEntry : Nat) : Nat → ListState → Prop
  | init : FeasibleReach gBase o entry c test doEntry entry (initialOne o)
  | baseStep {n m : Nat} {x y : ListState} :
      FeasibleReach gBase o entry c test doEntry n x →
      runOne o (nodeAt gBase n).ops x = some y →
      m ∈ (nodeAt gBase n).succ →
      FeasibleReach gBase o entry c test doEntry m y
  | backEdge {x y : ListState} :
      FeasibleReach gBase o entry c test doEntry test x →
      runOne o (nodeAt gBase test).ops x = some y →
      test < gBase.length →
      canRepeat c →
      FeasibleReach gBase o entry c test doEntry doEntry y

/-- **Soundness of back-edge omission**: every concretely feasible execution
    of the `DoStmt` is represented by a `Reach` path in `doGraph c gBase test
    doEntry`. -/
theorem feasible_reach_preserved (gBase : List Node) (o : Origin) (entry : Nat)
    (c : DoCond) (test doEntry : Nat) {n : Nat} {x : ListState}
    (r : FeasibleReach gBase o entry c test doEntry n x) :
    Reach (doGraph c gBase test doEntry) o entry n x := by
  induction r with
  | init => exact Reach.init
  | @baseStep n m x y _ hrun hm ih =>
    unfold doGraph at ih ⊢
    cases hz : isLiteralZero c
    · simp only [hz, Bool.false_eq_true, ↓reduceIte] at ih ⊢
      exact Reach.next ih
        (by rw [nodeAt_addEdge_ops]; exact hrun)
        (nodeAt_addEdge_succ_mem gBase test doEntry n m hm)
    · simp only [hz, ↓reduceIte] at ih ⊢
      exact Reach.next ih hrun hm
  | @backEdge x y _ hrun hbound hrep ih =>
    have hz : isLiteralZero c = false := canRepeat_implies_not_literal_zero c hrep
    unfold doGraph at ih ⊢
    simp only [hz, Bool.false_eq_true, ↓reduceIte] at ih ⊢
    exact Reach.next ih
      (by rw [nodeAt_addEdge_ops]; exact hrun)
      (nodeAt_addEdge_back_edge gBase test doEntry hbound)

/-- **No violation on feasible paths**: if `doGraph` is certified, no
    concretely feasible execution can fail a `va_list` protocol operation. -/
theorem certified_do_while_no_violation (gBase : List Node) (o : Origin)
    (a : List States) (entry exit : Nat) (c : DoCond) (test doEntry : Nat)
    (ok : certify o (doGraph c gBase test doEntry) a entry exit = true)
    {n : Nat} {x : ListState}
    (r : FeasibleReach gBase o entry c test doEntry n x) :
    ∃ y, runOne o (nodeAt gBase n).ops x = some y := by
  have hr := feasible_reach_preserved gBase o entry c test doEntry r
  obtain ⟨y, hy⟩ := certified_no_violation o (doGraph c gBase test doEntry) a entry exit ok hr
  refine ⟨y, ?_⟩
  unfold doGraph at hy
  cases hz : isLiteralZero c with
  | true =>
    simp only [hz, ↓reduceIte] at hy
    exact hy
  | false =>
    simp only [hz, Bool.false_eq_true, ↓reduceIte] at hy
    rw [nodeAt_addEdge_ops] at hy
    exact hy

/-- **Exit soundness on feasible paths**: if `doGraph` is certified, every
    concretely feasible execution reaching `exit` satisfies `exitOkOne` (no
    missing `va_end`). -/
theorem certified_do_while_exit_ok (gBase : List Node) (o : Origin)
    (a : List States) (entry exit : Nat) (c : DoCond) (test doEntry : Nat)
    (ok : certify o (doGraph c gBase test doEntry) a entry exit = true)
    {x : ListState}
    (r : FeasibleReach gBase o entry c test doEntry exit x) :
    exitOkOne o x = true :=
  certified_exit o (doGraph c gBase test doEntry) a entry exit ok
    (feasible_reach_preserved gBase o entry c test doEntry r)

/-! ## Concrete precision and fail-closed refusal witnesses -/

/-- Base graph for:
    `va_start(ap); do { pass(ap); } while (cond); va_end(ap);`
    Nodes:
    - 0: EXIT
    - 1: entry → 2
    - 2: start → 3 (doEntry)
    - 3: doEntry → 4
    - 4: pass → 5 (test)
    - 5: test → 6 (back-edge 5 → 3 added iff `!isLiteralZero cond`)
    - 6: end → 0 -/
def passInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[.start], [3]⟩, ⟨[], [4]⟩, ⟨[.pass], [5]⟩, ⟨[], [6]⟩, ⟨[.end_], [0]⟩]

def passInDoZeroStates : List States :=
  [ States.single .ended,
    States.single .uninitialised,
    States.single .uninitialised,
    States.single .active,
    States.single .active,
    States.single .passed,
    States.single .passed ]

/-- Precision: `do { pass(ap); } while (0);` is certified when `cond = .litZero`. -/
theorem do_while_zero_pass_certified :
    certify .own (doGraph .litZero passInDoBase 5 3) passInDoZeroStates 1 0 = true := by
  decide

/-- Fail-closed: `do { pass(ap); } while (cond);` retains the back-edge `5 → 3`,
    so `pass` is reachable in state `.passed` (second pass) and no assignment
    certifies it. -/
theorem do_while_cond_pass_reaches_second_pass :
    Reach (doGraph .nonLiteral passInDoBase 5 3) .own 1 4 .passed :=
  Reach.next (n := 3)
    (Reach.next (n := 5)
      (Reach.next (n := 4)
        (Reach.next (n := 3)
          (Reach.next (n := 2)
            (Reach.next (n := 1) Reach.init rfl (by decide))
            rfl (by decide))
          rfl (by decide))
        rfl (by decide))
      rfl (by decide))
    rfl (by decide)

theorem do_while_cond_pass_never_certified (a : List States) :
    certify .own (doGraph .nonLiteral passInDoBase 5 3) a 1 0 = false := by
  cases h : certify .own (doGraph .nonLiteral passInDoBase 5 3) a 1 0 with
  | false => rfl
  | true =>
    obtain ⟨y, hy⟩ :=
      certified_no_violation .own (doGraph .nonLiteral passInDoBase 5 3) a 1 0 h
        do_while_cond_pass_reaches_second_pass
    simp [doGraph, isLiteralZero, addEdge, passInDoBase, nodeAt, runOne, stepOne] at hy

/-- Base graph for:
    `do { va_start(ap); va_arg(ap); va_end(ap); } while (0);`
    Nodes:
    - 0: EXIT
    - 1: entry → 2 (doEntry)
    - 2: doEntry → 3
    - 3: start → 4
    - 4: arg → 5
    - 5: end → 6 (test)
    - 6: test → 0 -/
def startArgEndInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[], [3]⟩, ⟨[.start], [4]⟩, ⟨[.arg], [5]⟩, ⟨[.end_], [6]⟩, ⟨[], [0]⟩]

def startArgEndInDoZeroStates : List States :=
  [ States.single .ended,
    States.single .uninitialised,
    States.single .uninitialised,
    States.single .uninitialised,
    States.single .active,
    States.single .active,
    States.single .ended ]

/-- Precision: `do { va_start(ap); va_arg(ap); va_end(ap); } while (0);` is certified. -/
theorem do_while_zero_start_end_certified :
    certify .own (doGraph .litZero startArgEndInDoBase 6 2) startArgEndInDoZeroStates 1 0 = true := by
  decide

/-- Base graph for:
    `do { va_start(ap); } while (cond); va_end(ap);`
    Nodes:
    - 0: EXIT
    - 1: entry → 2 (doEntry)
    - 2: doEntry → 3
    - 3: start → 4 (test)
    - 4: test → 5 (back-edge 4 → 2 added iff `!isLiteralZero cond`)
    - 5: end → 0 -/
def startInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[], [3]⟩, ⟨[.start], [4]⟩, ⟨[], [5]⟩, ⟨[.end_], [0]⟩]

/-- Fail-closed: `do { va_start(ap); } while (cond); va_end(ap);` retains the
    back-edge `4 → 2`, so `va_start` is reachable in state `.active` and no
    assignment certifies it. -/
theorem do_while_cond_start_reaches_second_start :
    Reach (doGraph .nonLiteral startInDoBase 4 2) .own 1 3 .active :=
  Reach.next (n := 2)
    (Reach.next (n := 4)
      (Reach.next (n := 3)
        (Reach.next (n := 2)
          (Reach.next (n := 1) Reach.init rfl (by decide))
          rfl (by decide))
        rfl (by decide))
      rfl (by decide))
    rfl (by decide)

theorem do_while_cond_start_never_certified (a : List States) :
    certify .own (doGraph .nonLiteral startInDoBase 4 2) a 1 0 = false := by
  cases h : certify .own (doGraph .nonLiteral startInDoBase 4 2) a 1 0 with
  | false => rfl
  | true =>
    obtain ⟨y, hy⟩ :=
      certified_no_violation .own (doGraph .nonLiteral startInDoBase 4 2) a 1 0 h
        do_while_cond_start_reaches_second_start
    simp [doGraph, isLiteralZero, addEdge, startInDoBase, nodeAt, runOne, stepOne] at hy

/-- Base graph for:
    `do { va_start(ap); } while (0);` (missing `va_end`).
    Nodes: 0 EXIT, 1 entry → 2, 2 doEntry → 3, 3 start → 4, 4 test → 0. -/
def missingEndInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[], [3]⟩, ⟨[.start], [4]⟩, ⟨[], [0]⟩]

theorem do_while_zero_missing_end_never_certified (a : List States) :
    certify .own (doGraph .litZero missingEndInDoBase 4 2) a 1 0 = false := by
  cases h : certify .own (doGraph .litZero missingEndInDoBase 4 2) a 1 0 with
  | false => rfl
  | true =>
    have hr : Reach (doGraph .litZero missingEndInDoBase 4 2) .own 1 0 .active :=
      Reach.next (n := 4)
        (Reach.next (n := 3)
          (Reach.next (n := 2)
            (Reach.next (n := 1) Reach.init rfl (by decide))
            rfl (by decide))
          rfl (by decide))
        rfl (by decide)
    have hex := certified_exit .own (doGraph .litZero missingEndInDoBase 4 2) a 1 0 h hr
    simp [exitOkOne] at hex

/-- Base graph for:
    `do { va_start(ap); va_start(ap); va_end(ap); } while (0);` (double `va_start`).
    Nodes: 0 EXIT, 1 entry → 2, 2 doEntry → 3, 3 start → 4, 4 start → 5, 5 end → 6, 6 test → 0. -/
def doubleStartInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[], [3]⟩, ⟨[.start], [4]⟩, ⟨[.start], [5]⟩, ⟨[.end_], [6]⟩, ⟨[], [0]⟩]

theorem do_while_zero_double_start_never_certified (a : List States) :
    certify .own (doGraph .litZero doubleStartInDoBase 6 2) a 1 0 = false := by
  cases h : certify .own (doGraph .litZero doubleStartInDoBase 6 2) a 1 0 with
  | false => rfl
  | true =>
    have hr : Reach (doGraph .litZero doubleStartInDoBase 6 2) .own 1 4 .active :=
      Reach.next (n := 3)
        (Reach.next (n := 2)
          (Reach.next (n := 1) Reach.init rfl (by decide))
          rfl (by decide))
        rfl (by decide)
    obtain ⟨y, hy⟩ :=
      certified_no_violation .own (doGraph .litZero doubleStartInDoBase 6 2) a 1 0 h hr
    simp [doGraph, isLiteralZero, doubleStartInDoBase, nodeAt, runOne, stepOne] at hy

/-- Base graph for:
    `do { va_start(ap); va_end(ap); va_arg(ap); } while (0);` (`va_arg` after `va_end`).
    Nodes: 0 EXIT, 1 entry → 2, 2 doEntry → 3, 3 start → 4, 4 end → 5, 5 arg → 6, 6 test → 0. -/
def useAfterEndInDoBase : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[], [3]⟩, ⟨[.start], [4]⟩, ⟨[.end_], [5]⟩, ⟨[.arg], [6]⟩, ⟨[], [0]⟩]

theorem do_while_zero_use_after_end_never_certified (a : List States) :
    certify .own (doGraph .litZero useAfterEndInDoBase 6 2) a 1 0 = false := by
  cases h : certify .own (doGraph .litZero useAfterEndInDoBase 6 2) a 1 0 with
  | false => rfl
  | true =>
    have hr : Reach (doGraph .litZero useAfterEndInDoBase 6 2) .own 1 5 .ended :=
      Reach.next (n := 4)
        (Reach.next (n := 3)
          (Reach.next (n := 2)
            (Reach.next (n := 1) Reach.init rfl (by decide))
            rfl (by decide))
          rfl (by decide))
        rfl (by decide)
    obtain ⟨y, hy⟩ :=
      certified_no_violation .own (doGraph .litZero useAfterEndInDoBase 6 2) a 1 0 h hr
    simp [doGraph, isLiteralZero, useAfterEndInDoBase, nodeAt, runOne, stepOne] at hy

end QCore.VaProtocolDoWhileZero
