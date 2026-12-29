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

import QCore.SourceLoopIteration
import QCore.SourceLoopSummary

/-! Card LOOP-SUMMARY-IN-ARM (review row R06): a summarized loop inside a
branch arm, or in a continuation hoisted into one.

The branch joins two arms by agreement. Three questions are the card's own:

* **Names.** The ownership join compares every name an arm bound, a released
  one included, so an arm that acquires and releases never equals an arm that
  does neither. `scope` is `OwnershipOp::Scope`: the names a loop bound end with
  it, and one that still holds a resource is refused.
* **Flow.** The arm's flow is the loop's summary, and `joinFlow` is
  `Flow::join_branches`.
* **Copies.** A condition with `&&` or `||` is eliminated by writing an arm in
  several places, and an identity has one acquisition in a function.

This is a model of those rules and of the unrolling. It is not a refinement of
the emitted C. -/

namespace QCore.SourceLoopArm

open QCore.SourceLoopEmission (CustodyEvent)
open QCore.SourceLoopIteration
open QCore.ResearchExtensions (LoopBody LoopSummary)
open QCore.SourceLoopSummary

/-! ## Names

`Ledger.acquired` is read here as the names bound so far: a loop names each
allocation by its identity, and a name is held exactly when it is live. -/

/-- `OwnershipOp::Scope`: run the events, then forget the names they bound. -/
def scope (before : Ledger) (events : List CustodyEvent) : Option Ledger :=
  (replay before events).bind fun after =>
    if ∀ name ∈ after.live, name ∈ before.acquired then
      some ⟨after.live, before.acquired⟩
    else none

/-- The ownership join of two arms that each run a scoped loop. An arm without
one runs no event. -/
def joinLoops (before : Ledger) (thenLoop elseLoop : List CustodyEvent) : Option Ledger :=
  match scope before thenLoop, scope before elseLoop with
  | some left, some right => if left = right then some left else none
  | _, _ => none

/-- The join is agreement: its state is the state both arms reach. -/
theorem join_is_agreement {before joined : Ledger} {thenLoop elseLoop : List CustodyEvent}
    (accepted : joinLoops before thenLoop elseLoop = some joined) :
    scope before thenLoop = some joined ∧ scope before elseLoop = some joined := by
  unfold joinLoops at accepted
  cases left : scope before thenLoop with
  | none => simp [left] at accepted
  | some a =>
    cases right : scope before elseLoop with
    | none => simp [left, right] at accepted
    | some b =>
      by_cases same : a = b
      · subst same
        simp only [left, right, ite_true, Option.some.injEq] at accepted
        subst accepted
        exact ⟨rfl, rfl⟩
      · simp [left, right, same] at accepted

/-- A scope forgets names and never a live resource. -/
theorem scope_hides_nothing_live {before after closed : Ledger} {events : List CustodyEvent}
    (ran : replay before events = some after) (accepted : scope before events = some closed) :
    closed.live = after.live ∧ closed.acquired = before.acquired := by
  simp only [scope, ran, Option.bind_some] at accepted
  split at accepted
  · simp only [Option.some.injEq] at accepted
    subst accepted
    exact ⟨rfl, rfl⟩
  · contradiction

/-- A name bound inside that still holds its resource is refused. -/
theorem live_name_refused {before after : Ledger} {events : List CustodyEvent} {name : Nat}
    (ran : replay before events = some after) (live : name ∈ after.live)
    (own : name ∉ before.acquired) :
    scope before events = none := by
  simp only [scope, ran, Option.bind_some]
  split
  · rename_i outside
    exact absurd (outside name live) own
  · rfl

private theorem names_grow :
    ∀ (events : List CustodyEvent) (start final : Ledger),
      replay start events = some final →
      final.acquired.length = start.acquired.length + (acquires events).length
  | [], start, final, ran => by
    simp only [replay, Option.some.injEq] at ran
    subst ran
    simp [acquires]
  | .acquire taken :: rest, start, final, ran => by
    by_cases before : taken ∈ start.acquired
    · simp [replay, step, before] at ran
    · simp only [replay, step, before, ite_false, Option.bind_some] at ran
      have later := names_grow rest _ final ran
      simp only [List.length_cons, acquires] at later ⊢
      omega
  | .release given_back :: rest, start, final, ran => by
    by_cases held : given_back ∈ start.live
    · simp only [replay, step, held, ite_true, Option.bind_some] at ran
      simpa [acquires] using names_grow rest _ final ran
    · simp [replay, step, held] at ran

/-- Why a scope is needed: without one, an arm that acquires anything never
reaches the state it started from, which is the empty arm's, even when it
releases everything. -/
theorem unscoped_acquiring_arm_never_joins_empty {before after : Ledger}
    {events : List CustodyEvent} (ran : replay before events = some after)
    (acquiring : acquires events ≠ []) : after ≠ before := by
  intro same
  have grown := names_grow events before after ran
  have positive := List.length_pos_iff.mpr acquiring
  rw [same] at grown
  omega

/-- A loop whose body releases what it acquires leaves the arm as it found it,
at every count, zero included. For a parameter-bounded loop the arm is checked
on one iteration, and this is why that decides them all. -/
theorem balanced_loop_leaves_the_arm {body : List CustodyEvent} {taken : List Nat}
    (outer past : List Nat) (bound : ∀ name ∈ outer, name ∈ past)
    (once : replay ⟨[], []⟩ body = some ⟨[], taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) (count : Nat)
    (fresh : ∀ k < count, ∀ site ∈ acquires body, shift k site ∉ past) :
    scope ⟨outer, past⟩ (unroll body count) = some ⟨outer, past⟩ := by
  obtain ⟨acquired, ran⟩ :=
    identity_body_admitted_at_every_count outer past once narrow count fresh
  simp only [scope, ran, Option.bind_some]
  split
  · rfl
  · contradiction

/-- Two arms with such loops join whatever each body and count is, and the
branch leaves the state it found. A count of zero is an arm without the loop. -/
theorem balanced_loops_join {left right : List CustodyEvent} {leftTaken rightTaken : List Nat}
    (outer past : List Nat) (bound : ∀ name ∈ outer, name ∈ past)
    (leftOnce : replay ⟨[], []⟩ left = some ⟨[], leftTaken⟩)
    (rightOnce : replay ⟨[], []⟩ right = some ⟨[], rightTaken⟩)
    (leftNarrow : ∀ site ∈ acquires left, site < stride)
    (rightNarrow : ∀ site ∈ acquires right, site < stride) (m n : Nat)
    (leftFresh : ∀ k < m, ∀ site ∈ acquires left, shift k site ∉ past)
    (rightFresh : ∀ k < n, ∀ site ∈ acquires right, shift k site ∉ past) :
    joinLoops ⟨outer, past⟩ (unroll left m) (unroll right n) = some ⟨outer, past⟩ := by
  unfold joinLoops
  rw [balanced_loop_leaves_the_arm outer past bound leftOnce leftNarrow m leftFresh,
    balanced_loop_leaves_the_arm outer past bound rightOnce rightNarrow n rightFresh]
  simp

private theorem live_after :
    ∀ (events : List CustodyEvent) (start final : Ledger),
      replay start events = some final →
      ∀ name ∈ final.live, name ∈ start.live ∨ name ∈ acquires events
  | [], start, final, ran, name, member => by
    simp only [replay, Option.some.injEq] at ran
    subst ran
    exact .inl member
  | .acquire taken :: rest, start, final, ran, name, member => by
    by_cases before : taken ∈ start.acquired
    · simp [replay, step, before] at ran
    · simp only [replay, step, before, ite_false, Option.bind_some] at ran
      have later := live_after rest _ final ran name member
      simp only [List.mem_cons, acquires] at later ⊢
      rcases later with (same | old) | new
      · exact .inr (.inl same)
      · exact .inl old
      · exact .inr (.inr new)
  | .release given_back :: rest, start, final, ran, name, member => by
    by_cases held : given_back ∈ start.live
    · simp only [replay, step, held, ite_true, Option.bind_some] at ran
      rcases live_after rest _ final ran name member with old | new
      · exact .inl (List.mem_of_mem_erase old)
      · exact .inr (by simpa [acquires] using new)
    · simp [replay, step, held] at ran

/-- The conditional leak: a loop whose body keeps something is refused in either
arm, at every positive count, whatever the other arm does. -/
theorem leaking_loop_arm_refused {body : List CustodyEvent} {leaked taken : List Nat}
    (outer past : List Nat) (leaks : leaked ≠ [])
    (once : replay ⟨[], []⟩ body = some ⟨leaked, taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) (count : Nat)
    (fresh : ∀ k < count + 1, ∀ site ∈ acquires body, shift k site ∉ past)
    (other : List CustodyEvent) :
    joinLoops ⟨outer, past⟩ (unroll body (count + 1)) other = none ∧
      joinLoops ⟨outer, past⟩ other (unroll body (count + 1)) = none := by
  obtain ⟨acquired, ran, _⟩ := unrolled_loop_runs outer past once narrow (count + 1) fresh
  have refused : scope ⟨outer, past⟩ (unroll body (count + 1)) = none := by
    obtain ⟨site, member⟩ := List.exists_mem_of_ne_nil leaked leaks
    have own : site ∈ acquires body := by
      simpa using live_after body _ _ once site member
    exact live_name_refused (name := shift count site) ran
      (by simp only [leftovers, List.mem_append, List.mem_map]
          exact .inl (.inl ⟨site, member, rfl⟩))
      (fresh count (by omega) site own)
  constructor
  · simp [joinLoops, refused]
  · unfold joinLoops
    rw [refused]
    cases scope ⟨outer, past⟩ other <;> rfl

/-- The conditional double release: a loop that releases an outer resource in
one arm only is refused, and in both arms it is admitted, with the release. -/
theorem release_joins_only_a_release {before : Ledger} {resource : Nat}
    (held : resource ∈ before.live) (bound : ∀ name ∈ before.live, name ∈ before.acquired) :
    joinLoops before [.release resource] [] = none ∧
      joinLoops before [] [.release resource] = none ∧
      joinLoops before [.release resource] [.release resource] =
        some ⟨before.live.erase resource, before.acquired⟩ := by
  have released : scope before [.release resource] =
      some ⟨before.live.erase resource, before.acquired⟩ := by
    simp only [scope, replay, step, held, ite_true, Option.bind_some]
    split
    · rfl
    · rename_i outside
      exact absurd (fun name member => bound name (List.mem_of_mem_erase member)) outside
  have empty : scope before [] = some before := by
    simp only [scope, replay, Option.bind_some]
    split
    · rfl
    · contradiction
  have apart : (⟨before.live.erase resource, before.acquired⟩ : Ledger) ≠ before := by
    intro same
    have lengths := congrArg List.length (congrArg Ledger.live same)
    have positive := List.length_pos_of_mem held
    simp only [List.length_erase_of_mem held] at lengths
    omega
  refine ⟨?_, ?_, ?_⟩
  · simp [joinLoops, released, empty, apart]
  · simp [joinLoops, released, empty, apart.symm]
  · simp [joinLoops, released]

/-! ## Flow -/

/-- An arm's flow on one axis. -/
structure ArmFlow where
  net : Int
  peak : Nat
  total : Nat
  requiredEntry : Nat
  deriving DecidableEq, Repr

/-- The flow of an arm that is one summarized loop. -/
def loopFlow (summary : LoopSummary) : ArmFlow :=
  ⟨summary.net, summary.peak, summary.total, summary.requiredEntry⟩

/-- The flow of an empty arm. -/
def emptyFlow : ArmFlow := ⟨0, 0, 0, 0⟩

/-- `Flow::join_branches`. -/
def joinFlow (left right : ArmFlow) : Option ArmFlow :=
  if left.net = right.net then
    some ⟨left.net, max left.peak right.peak, max left.total right.total,
      max left.requiredEntry right.requiredEntry⟩
  else none

/-- The joined flow covers both arms. -/
theorem joined_flow_covers_both {left right joined : ArmFlow}
    (accepted : joinFlow left right = some joined) :
    joined.net = left.net ∧ joined.net = right.net ∧
      left.total ≤ joined.total ∧ right.total ≤ joined.total ∧
      left.peak ≤ joined.peak ∧ right.peak ≤ joined.peak ∧
      left.requiredEntry ≤ joined.requiredEntry ∧
      right.requiredEntry ≤ joined.requiredEntry := by
  unfold joinFlow at accepted
  split at accepted
  · rename_i same
    simp only [Option.some.injEq] at accepted
    subst accepted
    exact ⟨rfl, same, Nat.le_max_left .., Nat.le_max_right .., Nat.le_max_left ..,
      Nat.le_max_right .., Nat.le_max_left .., Nat.le_max_right ..⟩
  · contradiction

/-- Two exact loops join exactly when their whole net changes are equal; the
counts and the bodies may differ. -/
theorem exact_arms_join_iff {left right : LoopBody} {m n : Int} {a b : LoopSummary}
    (first : summarizeSource left (.count m) = some a)
    (second : summarizeSource right (.count n) = some b) :
    (joinFlow (loopFlow a) (loopFlow b)).isSome = true ↔ m * left.net = n * right.net := by
  rw [← source_exact_retains_net first, ← source_exact_retains_net second]
  by_cases same : a.net = b.net <;> simp [joinFlow, loopFlow, same]

/-- One arm's exact loop changes the live count and the other arm is empty: the
flows do not join. -/
theorem one_arm_nonzero_net_refused {body : LoopBody} {count : Int} {summary : LoopSummary}
    (accepted : summarizeSource body (.count count) = some summary)
    (positive : 0 < count) (nonzero : body.net ≠ 0) :
    joinFlow (loopFlow summary) emptyFlow = none := by
  have net := source_exact_retains_net accepted
  have changed : summary.net ≠ 0 := by
    rw [net]
    exact Int.mul_ne_zero (by omega) nonzero
  simp [joinFlow, loopFlow, emptyFlow, changed]

/-- A parameter-bounded loop joins an arm without it, and the joined total
covers every count the loop can run, zero included. -/
theorem maximum_arm_joins_and_covers {body : LoopBody} {cls : ParameterClass}
    {maximum : Nat} {summary : LoopSummary}
    (accepted : summarizeSource body (.parameter cls) = some summary)
    (known : cls.maximum = some maximum) :
    ∃ joined, joinFlow (loopFlow summary) emptyFlow = some joined ∧ joined.net = 0 ∧
      ∀ actual ≤ maximum, actual * body.total ≤ joined.total := by
  have zero := source_maximum_has_zero_net accepted
  refine ⟨⟨summary.net, max summary.peak 0, max summary.total 0, max summary.requiredEntry 0⟩,
    ?_, zero, ?_⟩
  · simp [joinFlow, loopFlow, emptyFlow, zero]
  · intro actual within
    exact Nat.le_trans (source_maximum_covers_every_count accepted known within)
      (Nat.le_max_left ..)

/-! ## Copies of an arm -/

/-- A condition as `build_connective_branch` reads it. -/
inductive Condition where
  | leaf
  | not (operand : Condition)
  | and (left right : Condition)
  | or (left right : Condition)
  deriving DecidableEq, Repr

/-- The identities acquired by the branch the elimination writes, for arms that
acquire `thenArm` and `elseArm`. -/
def eliminate {α : Type} : Condition → List α → List α → List α
  | .leaf, thenArm, elseArm => thenArm ++ elseArm
  | .not operand, thenArm, elseArm => eliminate operand elseArm thenArm
  | .and left right, thenArm, elseArm =>
      eliminate left (eliminate right thenArm elseArm) elseArm
  | .or left right, thenArm, elseArm =>
      eliminate left thenArm (eliminate right thenArm elseArm)

/-- `ConditionTree::arm_copies`. -/
def copies : Condition → Nat × Nat
  | .leaf => (1, 1)
  | .not operand => ((copies operand).2, (copies operand).1)
  | .and left right =>
      ((copies left).1 * (copies right).1,
        (copies left).1 * (copies right).2 + (copies left).2)
  | .or left right =>
      ((copies left).1 + (copies left).2 * (copies right).1,
        (copies left).2 * (copies right).2)

/-- `copies` counts what the elimination writes. -/
theorem copies_count_the_arms (condition : Condition) :
    ∀ (thenArm elseArm : List Nat) (identity : Nat),
      (eliminate condition thenArm elseArm).count identity =
        (copies condition).1 * thenArm.count identity +
          (copies condition).2 * elseArm.count identity := by
  induction condition with
  | leaf => intro thenArm elseArm identity; simp [eliminate, copies]
  | not operand hypothesis =>
    intro thenArm elseArm identity
    simp only [eliminate, copies, hypothesis]
    omega
  | and left right leftIH rightIH =>
    intro thenArm elseArm identity
    simp only [eliminate, copies, leftIH, rightIH, Nat.mul_add, Nat.add_mul, Nat.mul_assoc,
      Nat.add_assoc]
  | or left right leftIH rightIH =>
    intro thenArm elseArm identity
    simp only [eliminate, copies, leftIH, rightIH, Nat.mul_add, Nat.add_mul, Nat.mul_assoc,
      Nat.add_assoc]

/-- Whether arms that acquire, or not, may stand under a condition
(`loop_summary::refuse_repeated_acquisitions`). -/
def copiesAdmitted (condition : Condition) (thenAcquires elseAcquires : Bool) : Bool :=
  (!thenAcquires || (copies condition).1 ≤ 1) && (!elseAcquires || (copies condition).2 ≤ 1)

/-- The refusal is exact: with arms whose identities are distinct, the branch
that is written acquires each identity once exactly when it is admitted. -/
theorem copies_admitted_iff_identities_once (condition : Condition)
    {thenArm elseArm : List Nat} (distinct : (thenArm ++ elseArm).Nodup) :
    copiesAdmitted condition (!thenArm.isEmpty) (!elseArm.isEmpty) = true ↔
      (eliminate condition thenArm elseArm).Nodup := by
  have once := List.nodup_iff_count.mp distinct
  rw [List.nodup_iff_count]
  simp only [copies_count_the_arms]
  simp only [List.count_append] at once
  constructor
  · intro admitted identity
    simp only [copiesAdmitted, Bool.and_eq_true, Bool.or_eq_true, Bool.not_not,
      decide_eq_true_eq] at admitted
    have bounded := once identity
    by_cases inThen : thenArm.count identity = 0
    · by_cases inElse : elseArm.count identity = 0
      · simp [inThen, inElse]
      · have one : elseArm.count identity = 1 := by omega
        rcases admitted.2 with empty | few
        · simp [List.isEmpty_iff.mp empty] at inElse
        · simpa [inThen, one] using few
    · have one : thenArm.count identity = 1 := by omega
      have none : elseArm.count identity = 0 := by omega
      rcases admitted.1 with empty | few
      · simp [List.isEmpty_iff.mp empty] at inThen
      · simpa [none, one] using few
  · intro single
    simp only [copiesAdmitted, Bool.and_eq_true, Bool.or_eq_true, Bool.not_not,
      decide_eq_true_eq]
    constructor
    · cases thenArm with
      | nil => exact .inl rfl
      | cons head tail =>
        right
        have bounded := single head
        have here : 1 ≤ (head :: tail).count head := by simp
        have := Nat.le_mul_of_pos_right (copies condition).1 here
        omega
    · cases elseArm with
      | nil => exact .inl rfl
      | cons head tail =>
        right
        have bounded := single head
        have here : 1 ≤ (head :: tail).count head := by simp
        have := Nat.le_mul_of_pos_right (copies condition).2 here
        omega

/-! ## The source decisions the vectors bind

A function acquires `1`, branches, and returns, releasing `1` last when
`dropAfter`. An arm is one exact loop, or nothing at count zero. -/

/-- The body statement in iteration `k` of a loop whose two sites are `first`
and `first + 1`. -/
def statementEvent (first k : Nat) : BodyStatement → CustodyEvent
  | .acquireFirst => .acquire (shift k first)
  | .dropFirst => .release (shift k first)
  | .acquireSecond => .acquire (shift k (first + 1))
  | .dropSecond => .release (shift k (first + 1))
  | .dropOuter => .release 1

def armTrace (first : Nat) (body : List BodyStatement) : Nat → List CustodyEvent
  | 0 => []
  | count + 1 => armTrace first body count ++ body.map (statementEvent first count)

/-- Whether the function is admitted: each identity is written once, the arms
join, and nothing is live at the return. -/
def armsAdmitted (thenSite : Nat) (thenBody : List BodyStatement) (thenCount : Nat)
    (elseSite : Nat) (elseBody : List BodyStatement) (elseCount : Nat)
    (dropAfter : Bool) : Bool :=
  let thenLoop := armTrace thenSite thenBody thenCount
  let elseLoop := armTrace elseSite elseBody elseCount
  decide (1 :: acquires thenLoop ++ acquires elseLoop).Nodup &&
    match (joinLoops ⟨[1], [1]⟩ thenLoop elseLoop).bind
        (replay · (if dropAfter then [.release 1] else [])) with
    | some ledger => ledger.live.isEmpty
    | none => false

/-- What one iteration does to the live count, step by step. -/
def bodyFlow (body : List BodyStatement) : LoopBody :=
  { net := body.foldl (fun net statement => match statement with
      | .acquireFirst | .acquireSecond => net + 1
      | .dropFirst | .dropSecond | .dropOuter => net - 1) 0
    peak := body.length, total := body.length, requiredEntry := body.length }

/-- Whether a loop bounded by a `u8` parameter is admitted in one arm: its
maximum has a summary, and one iteration leaves the arm as it found it. -/
def maximumArmAdmitted (body : List BodyStatement) : Bool :=
  (summarizeSource (bodyFlow body) (.parameter (.integer 255))).isSome &&
    decide (scope ⟨[1], [1]⟩ (armTrace 2 body 1) = some ⟨[1], [1]⟩)

/-- The bound decision runs the unrolling the theorems above are about. -/
theorem armTrace_eq_unroll (first : Nat) {body : List BodyStatement}
    (own : .dropOuter ∉ body) :
    ∀ count, armTrace first body count = unroll (body.map (statementEvent first 0)) count
  | 0 => rfl
  | count + 1 => by
    rw [armTrace, unroll, armTrace_eq_unroll first own count, List.map_map]
    congr 1
    apply List.map_congr_left
    intro statement member
    cases statement with
    | dropOuter => exact absurd member own
    | _ => simp [statementEvent, rename, shift]

end QCore.SourceLoopArm
