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

import QCore.SourceLoopSummary

/-! Card LOOP-SUMMARY-EMISSION (review row R06): running a parameter-bounded
summarized loop (`qcore_core::bounded_call`).

The emitted loop is `for (T i = 0; i < n; i++) { body }`, with the counter in
the parameter's own type. This file is a model of that loop, not a refinement
of the emitted C: the counter is a number with a maximum, and an increment past
the maximum is an outcome of its own (`overflow`), whatever C would do there.

Three things are stated:

* the strict loop runs exactly `max 0 n` iterations and never overflows, for
  every `n` the type holds, the maximum included; the same loop with `≤`
  overflows at the maximum;
* an argument is admitted exactly when the parameter's type holds it, and the
  count it gives is covered by the summary `source.loop-summary.v1` checked;
* a body that is the identity on the live ledger stays so after any number of
  iterations. -/

namespace QCore.SourceLoopEmission

open QCore.ResearchExtensions
open QCore.SourceLoopSummary
open QCore.ScalarTypes (Width)

/-- What running a loop ends in: it ran `count` iterations, its counter would
exceed the type's maximum, or the given fuel ran out first. -/
inductive RunOutcome where
  | done (count : Nat)
  | overflow
  | outOfFuel
  deriving DecidableEq, Repr

/-- `for (i = start; i < bound; i++)`, counter at most `maximum`. The counter
is also the number of iterations already run, since it starts at zero. -/
def runStrict (maximum : Nat) (bound : Int) : Nat → Nat → RunOutcome
  | 0, _ => .outOfFuel
  | fuel + 1, i =>
    if (i : Int) < bound then
      if i < maximum then runStrict maximum bound fuel (i + 1) else .overflow
    else .done i

/-- The same loop with `i ≤ bound`: the form the emitter must not use. -/
def runInclusive (maximum : Nat) (bound : Int) : Nat → Nat → RunOutcome
  | 0, _ => .outOfFuel
  | fuel + 1, i =>
    if (i : Int) ≤ bound then
      if i < maximum then runInclusive maximum bound fuel (i + 1) else .overflow
    else .done i

/-- `bounded_call::iterations`. -/
def iterations (argument : Int) : Nat := argument.toNat

private theorem runStrict_from (maximum : Nat) (bound : Int)
    (held : bound ≤ (maximum : Int)) :
    ∀ (remaining i : Nat), i + remaining = bound.toNat →
      runStrict maximum bound (remaining + 1) i = .done bound.toNat
  | 0, i, reached => by
    have stop : ¬ (i : Int) < bound := by omega
    have same : i = bound.toNat := by omega
    rw [runStrict, ite_eq_right stop, same]
  | remaining + 1, i, reached => by
    have go : (i : Int) < bound := by omega
    have room : i < maximum := by omega
    rw [runStrict, ite_eq_left go, ite_eq_left room]
    exact runStrict_from maximum bound held remaining (i + 1) (by omega)

/-- The emitted loop runs exactly `max 0 n` iterations and its counter never
overflows, for every bound the type holds. -/
theorem emitted_loop_runs_exact_count (maximum : Nat) (bound : Int)
    (held : bound ≤ (maximum : Int)) :
    runStrict maximum bound (iterations bound + 1) 0 = .done (iterations bound) :=
  runStrict_from maximum bound held (iterations bound) 0 (by simp [iterations])

/-- No amount of fuel makes the emitted loop's counter overflow. -/
theorem emitted_loop_never_overflows (maximum : Nat) (bound : Int)
    (held : bound ≤ (maximum : Int)) :
    ∀ fuel i : Nat, runStrict maximum bound fuel i ≠ .overflow
  | 0, _ => by simp [runStrict]
  | fuel + 1, i => by
    by_cases go : (i : Int) < bound
    · have room : i < maximum := by omega
      rw [runStrict, ite_eq_left go, ite_eq_left room]
      exact emitted_loop_never_overflows maximum bound held fuel (i + 1)
    · simp [runStrict, go]

/-- At the type's maximum the loop runs the maximum number of iterations. -/
theorem emitted_loop_at_maximum (maximum : Nat) :
    runStrict maximum (maximum : Int) (maximum + 1) 0 = .done maximum := by
  have run := emitted_loop_runs_exact_count maximum (maximum : Int) (by omega)
  simpa [iterations] using run

/-- A bound of zero or below runs no iteration. -/
theorem nonpositive_bound_runs_nothing (maximum : Nat) (bound : Int)
    (nonpositive : bound ≤ 0) :
    runStrict maximum bound 1 0 = .done 0 := by
  have stop : ¬ ((0 : Nat) : Int) < bound := by omega
  simp only [runStrict, ite_eq_right stop]

private theorem runInclusive_from (maximum : Nat) :
    ∀ (remaining i : Nat), i + remaining = maximum →
      runInclusive maximum (maximum : Int) (remaining + 1) i = .overflow
  | 0, i, reached => by
    have go : (i : Int) ≤ (maximum : Int) := by omega
    have full : ¬ i < maximum := by omega
    simp only [runInclusive, ite_eq_left go, ite_eq_right full]
  | remaining + 1, i, reached => by
    have go : (i : Int) ≤ (maximum : Int) := by omega
    have room : i < maximum := by omega
    rw [runInclusive, ite_eq_left go, ite_eq_left room]
    exact runInclusive_from maximum remaining (i + 1) (by omega)

/-- Why the comparison is strict: `i ≤ n` overflows the counter at the
type's maximum. -/
theorem inclusive_loop_overflows_at_maximum (maximum : Nat) :
    runInclusive maximum (maximum : Int) (maximum + 1) 0 = .overflow :=
  runInclusive_from maximum maximum 0 (by omega)

/-! The argument. -/

/-- The least value of an integer type of `bits` bits. -/
def typeMinimum (signed : Bool) (bits : Nat) : Int :=
  if signed then -((2 ^ (bits - 1) : Nat) : Int) else 0

/-- The greatest value of an integer type of `bits` bits. -/
def typeMaximum (signed : Bool) (bits : Nat) : Nat :=
  if signed then 2 ^ (bits - 1) - 1 else 2 ^ bits - 1

/-- `bounded_call::argument_admitted` at a fixed-width integer type. -/
def argumentAdmitted (signed : Bool) (bits : Nat) (value : Int) : Bool :=
  decide (typeMinimum signed bits ≤ value ∧ value ≤ (typeMaximum signed bits : Int))

theorem argument_admitted_iff (signed : Bool) (bits : Nat) (value : Int) :
    argumentAdmitted signed bits value = true ↔
      typeMinimum signed bits ≤ value ∧ value ≤ (typeMaximum signed bits : Int) := by
  simp [argumentAdmitted]

/-- Fail-closed: a value above the parameter's maximum is refused. -/
theorem argument_above_maximum_refused (signed : Bool) (bits : Nat) (value : Int)
    (above : (typeMaximum signed bits : Int) < value) :
    argumentAdmitted signed bits value = false := by
  have outside : ¬ (typeMinimum signed bits ≤ value ∧
      value ≤ (typeMaximum signed bits : Int)) := by omega
  simp [argumentAdmitted, outside]

/-- Fail-closed: a value below the parameter's minimum is refused. -/
theorem argument_below_minimum_refused (signed : Bool) (bits : Nat) (value : Int)
    (below : value < typeMinimum signed bits) :
    argumentAdmitted signed bits value = false := by
  have outside : ¬ (typeMinimum signed bits ≤ value ∧
      value ≤ (typeMaximum signed bits : Int)) := by omega
  simp [argumentAdmitted, outside]

/-- An admitted argument runs the emitted loop without overflow, and the count
it runs is covered by the summary the check admitted. -/
theorem emitted_count_is_covered {signed : Bool} {bits : Nat} {argument : Int}
    {body : LoopBody} {summary : LoopSummary}
    (admitted : argumentAdmitted signed bits argument = true)
    (accepted : summarizeSource body
      (.parameter (.integer (typeMaximum signed bits))) = some summary) :
    runStrict (typeMaximum signed bits) argument (iterations argument + 1) 0 =
        .done (iterations argument) ∧
      iterations argument * body.total ≤ summary.total := by
  have held := ((argument_admitted_iff signed bits argument).mp admitted).2
  refine ⟨emitted_loop_runs_exact_count _ _ held, ?_⟩
  exact source_maximum_covers_every_count accepted rfl (by unfold iterations; omega)

/-! `isize` and `usize` (card LOOP-SUMMARY-TARGET-WIDTH). -/

def widthBits : Width → Nat
  | .w32 => 32
  | .w64 => 64

/-- `bounded_call::argument_admitted` at `isize`/`usize`: the recorded width's
range, and nothing with no recorded target. -/
def targetArgumentAdmitted (signed : Bool) : Option Width → Int → Bool
  | none, _ => false
  | some width, value => argumentAdmitted signed (widthBits width) value

/-- The maximum the summary is checked at is the emitted counter type's. -/
theorem width_maximum_is_type_maximum (signed : Bool) (width : Width) :
    widthMaximum signed width = typeMaximum signed (widthBits width) := by
  cases signed <;> cases width <;> decide

/-- Fail-closed: with no recorded target no argument is admitted. -/
theorem unrecorded_target_admits_no_argument (signed : Bool) (value : Int) :
    targetArgumentAdmitted signed none value = false := rfl

/-- `emitted_count_is_covered` at a recorded width: an admitted `isize`/`usize`
argument runs the loop without overflow at that width, inside the summary
checked at the same width. -/
theorem emitted_target_count_is_covered {signed : Bool} {width : Width} {argument : Int}
    {body : LoopBody} {summary : LoopSummary}
    (admitted : targetArgumentAdmitted signed (some width) argument = true)
    (accepted : summarizeSource body
      (.parameter (.targetWidth signed (some width))) = some summary) :
    runStrict (widthMaximum signed width) argument (iterations argument + 1) 0 =
        .done (iterations argument) ∧
      iterations argument * body.total ≤ summary.total := by
  have held := ((argument_admitted_iff signed (widthBits width) argument).mp admitted).2
  rw [← width_maximum_is_type_maximum] at held
  refine ⟨emitted_loop_runs_exact_count _ _ held, ?_⟩
  exact source_maximum_covers_every_count accepted rfl (by unfold iterations; omega)

/-! Custody: what one iteration leaves, every count leaves. -/

/-- One custody event on a live ledger; `none` is a violation. -/
inductive CustodyEvent where
  | acquire (resource : Nat)
  | release (resource : Nat)
  deriving DecidableEq, Repr

def step (live : List Nat) : CustodyEvent → Option (List Nat)
  | .acquire resource => if resource ∈ live then none else some (resource :: live)
  | .release resource => if resource ∈ live then some (live.erase resource) else none

def replay (live : List Nat) : List CustodyEvent → Option (List Nat)
  | [] => some live
  | event :: rest => (step live event).bind (replay · rest)

theorem replay_append (left right : List CustodyEvent) :
    ∀ live, replay live (left ++ right) = (replay live left).bind (replay · right) := by
  induction left with
  | nil => intro live; rfl
  | cons event rest hypothesis =>
    intro live
    simp only [List.cons_append, replay]
    cases step live event with
    | none => rfl
    | some next => exact hypothesis next

/-- The trace of `count` iterations. -/
def repeatTrace (body : List CustodyEvent) : Nat → List CustodyEvent
  | 0 => []
  | count + 1 => body ++ repeatTrace body count

/-- A body that is the identity on custody is so after every count, zero
included, so its identities can be acquired again in the next iteration. -/
theorem every_count_preserves_custody {body : List CustodyEvent} {live : List Nat}
    (identity : replay live body = some live) :
    ∀ count, replay live (repeatTrace body count) = some live
  | 0 => rfl
  | count + 1 => by
    rw [repeatTrace, replay_append, identity]
    exact every_count_preserves_custody identity count

/-- Why the identity is needed: a body that acquires without releasing is a
violation at its second iteration. -/
theorem leaking_body_fails_at_second_iteration (resource : Nat) :
    replay [] (repeatTrace [.acquire resource] 2) = none := by
  simp [repeatTrace, replay, step]

end QCore.SourceLoopEmission
