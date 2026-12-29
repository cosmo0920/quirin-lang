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

/-! # A count forwarded through a second call
(card LOOP-SUMMARY-PARAMETER-FORWARDING)

A function passes its own parameter to one that calls nothing. The parameter's
type decides whether it may, never the value, because the function is emitted
once for every value. What the two calls run is the caller with the callee's
steps written in place. This is a model of `bounded_call::BoundedFunction::runs`,
not a refinement of the emitted C. -/

open QCore.ScalarTypes (Ty fits conversionTotal)

/-- `bounded_call::forward_admitted`: the callee's parameter holds every value
of the caller's. -/
def forwardAdmitted (target : Option Width) (source destination : Ty) : Bool :=
  conversionTotal target source destination

private theorem range_nonempty {target : Option Width} {ty : Ty} {low high : Int}
    (known : ty.range target = some (low, high)) : low ≤ high := by
  cases ty <;> cases target with
  | none => simp [Ty.range] at known <;> omega
  | some width =>
    cases width <;>
      simp [Ty.range, ScalarTypes.signedRange, ScalarTypes.unsignedRange] at known <;> omega

/-- An admitted forward passes on every value the caller's parameter can have. -/
theorem forwarded_argument_is_held {target : Option Width} {source destination : Ty}
    {argument : Int} (admitted : forwardAdmitted target source destination = true)
    (held : fits target source argument = true) :
    fits target destination argument = true :=
  (ScalarTypes.convert_value (ScalarTypes.total_conversion_preserves admitted held)).2

/-- Between integer types with known ranges the rule is exact: it admits a
forward precisely when no value of the caller's parameter is lost. -/
theorem forward_admitted_iff {target : Option Width} {source destination : Ty}
    (integerSource : source ≠ .bool) (integerDestination : destination ≠ .bool)
    (knownSource : (source.range target).isSome) :
    forwardAdmitted target source destination = true ↔
      ∀ argument, fits target source argument = true →
        fits target destination argument = true := by
  constructor
  · intro admitted argument held
    exact forwarded_argument_is_held admitted held
  · intro every
    obtain ⟨⟨low, high⟩, known⟩ := Option.isSome_iff_exists.mp knownSource
    have ordered := range_nonempty known
    have least := every low (ScalarTypes.fits_of_bounds known (by omega) ordered)
    have greatest := every high (ScalarTypes.fits_of_bounds known ordered (by omega))
    obtain ⟨first, last, range, below, _⟩ := ScalarTypes.fits_bounds least
    obtain ⟨first', last', range', _, above⟩ := ScalarTypes.fits_bounds greatest
    rw [range] at range'
    cases range'
    simp [forwardAdmitted, conversionTotal, known, range, integerSource,
      integerDestination, below, above]

/-- Fail-closed: one value of the caller's parameter that the callee's cannot
hold refuses the forward, a narrowing and a change of sign alike. -/
theorem lossy_forward_refused {target : Option Width} {source destination : Ty}
    {argument : Int} (held : fits target source argument = true)
    (lost : fits target destination argument = false) :
    forwardAdmitted target source destination = false := by
  cases decision : forwardAdmitted target source destination with
  | false => rfl
  | true =>
    rw [forwarded_argument_is_held decision held] at lost
    contradiction

/-- Fail-closed: with no recorded target neither `isize` nor `usize` is
forwarded, or forwarded to. -/
theorem unrecorded_target_forwards_nothing (other : Ty) :
    forwardAdmitted none .isize other = false ∧
      forwardAdmitted none .usize other = false ∧
      forwardAdmitted none other .isize = false ∧
      forwardAdmitted none other .usize = false := by
  cases other <;> decide

/-- Why a lossy forward is refused and not converted: C's conversion of 256 to
`uint8_t` is 0, and the loop would run no iteration instead of 256. -/
theorem wrapped_forward_changes_the_count :
    iterations (256 % 256) ≠ iterations 256 := by decide

/-- Forwarding is transitive: a widening chain of any length preserves every
value of the outermost parameter (card LOOP-SUMMARY-LONGER-CALL-CHAIN). -/
theorem forward_admitted_trans {target : Option Width} {a b c : Ty}
    (first : forwardAdmitted target a b = true)
    (second : forwardAdmitted target b c = true) :
    forwardAdmitted target a c = true := by
  have nonBoolA : a ≠ .bool := by
    intro h
    subst h
    simp only [forwardAdmitted, conversionTotal] at first
    split at first <;> simp at first
  have nonBoolC : c ≠ .bool := by
    intro h
    subst h
    simp only [forwardAdmitted, conversionTotal] at second
    split at second <;> simp at second
  have knownA : (a.range target).isSome := by
    cases h : a.range target with
    | some _ => rfl
    | none => simp [forwardAdmitted, conversionTotal, h] at first
  rw [forward_admitted_iff nonBoolA nonBoolC knownA]
  intro argument held
  exact forwarded_argument_is_held second (forwarded_argument_is_held first held)

/-- The composed count: an argument the outer call admits runs the inner loop
`iterations argument` times, without overflow in the callee's type, inside the
summary the callee was admitted with. -/
theorem forwarded_count_is_covered {target : Option Width} {source destination : Ty}
    {argument low : Int} {maximum : Nat} {cls : ParameterClass} {body : LoopBody}
    {summary : LoopSummary}
    (held : fits target source argument = true)
    (admitted : forwardAdmitted target source destination = true)
    (range : destination.range target = some (low, (maximum : Int)))
    (known : cls.maximum = some maximum)
    (accepted : summarizeSource body (.parameter cls) = some summary) :
    runStrict maximum argument (iterations argument + 1) 0 =
        .done (iterations argument) ∧
      iterations argument * body.total ≤ summary.total := by
  obtain ⟨_, _, same, _, above⟩ :=
    ScalarTypes.fits_bounds (forwarded_argument_is_held admitted held)
  rw [range] at same
  cases same
  refine ⟨emitted_loop_runs_exact_count _ _ above, ?_⟩
  exact source_maximum_covers_every_count accepted known (by unfold iterations; omega)

/-! The composed trace. -/

/-- A loop bound or a passed argument: the function's own parameter, or a
value. -/
inductive Bound where
  | parameter (index : Nat)
  | value (number : Int)
  deriving DecidableEq, Repr

def Bound.eval (arguments : List Int) : Bound → Int
  | .parameter index => arguments.getD index 0
  | .value number => number

/-- A step of a function that calls nothing. -/
inductive Step where
  | event (event : CustodyEvent)
  | loop (bound : Bound) (body : List CustodyEvent)
  deriving DecidableEq, Repr

/-- The events a step performs and how often it repeats them. -/
def Step.run (arguments : List Int) : Step → List CustodyEvent × Nat
  | .event custody => ([custody], 1)
  | .loop bound body => (body, iterations (bound.eval arguments))

/-- A step of a function that may forward through an acyclic chain of any
length (card LOOP-SUMMARY-LONGER-CALL-CHAIN) and branch on a check-time
condition (card LOOP-SUMMARY-ARM-EMISSION). -/
inductive CallerStep where
  | own (step : Step)
  | call (callee : List CallerStep) (passed : List Bound)
  | branch (condition : Bool) (thenArm elseArm : List CallerStep)
  deriving Repr

mutual
  /-- `bounded_call::BoundedFunction::runs` for one step, through any acyclic
  chain of forwarding calls and branches. -/
  def callerStepRuns (arguments : List Int) : CallerStep → List (List CustodyEvent × Nat)
    | .own step => [step.run arguments]
    | .call callee passed => callerRuns (passed.map (Bound.eval arguments)) callee
    | .branch true thenArm _ => callerRuns arguments thenArm
    | .branch false _ elseArm => callerRuns arguments elseArm

  /-- `bounded_call::BoundedFunction::runs`: each callee runs at the values of
  the arguments it is passed, and each branch runs only its taken arm. -/
  def callerRuns (arguments : List Int) : List CallerStep → List (List CustodyEvent × Nat)
    | [] => []
    | step :: rest => callerStepRuns arguments step ++ callerRuns arguments rest
end

/-- The callee's bound in the caller's terms. -/
def Bound.substitute (passed : List Bound) : Bound → Bound
  | .parameter index => passed.getD index (.value 0)
  | .value number => .value number

def Step.substitute (passed : List Bound) : Step → Step
  | .event custody => .event custody
  | .loop bound body => .loop (bound.substitute passed) body

mutual
  /-- One step with every callee's steps recursively written in place and every
  branch reduced to its taken arm. -/
  def inlineStep : CallerStep → List Step
    | .own step => [step]
    | .call callee passed => (inline callee).map (Step.substitute passed)
    | .branch true thenArm _ => inline thenArm
    | .branch false _ elseArm => inline elseArm

  /-- The caller with every callee's steps recursively written in place of its
  call and every branch reduced to its taken arm. -/
  def inline : List CallerStep → List Step
    | [] => []
    | step :: rest => inlineStep step ++ inline rest
end

theorem substitute_eval (arguments : List Int) (passed : List Bound) (bound : Bound) :
    (bound.substitute passed).eval arguments =
      bound.eval (passed.map (Bound.eval arguments)) := by
  cases bound with
  | value number => rfl
  | parameter index =>
    simp only [Bound.substitute, Bound.eval, List.getD_eq_getElem?_getD, List.getElem?_map]
    cases passed[index]? <;> rfl

mutual
  private theorem forwarded_step_is_inlined (arguments : List Int) :
      ∀ step : CallerStep,
        callerStepRuns arguments step = (inlineStep step).map (Step.run arguments)
    | .own step => rfl
    | .call callee passed => by
      rw [callerStepRuns, inlineStep, List.map_map,
        forwarded_call_is_inlined (passed.map (Bound.eval arguments)) callee]
      apply List.map_congr_left
      intro step _
      cases step with
      | event event => rfl
      | loop bound body =>
        simp only [Step.run, Step.substitute, Function.comp, substitute_eval]
    | .branch true thenArm _ => forwarded_call_is_inlined arguments thenArm
    | .branch false _ elseArm => forwarded_call_is_inlined arguments elseArm

  /-- An acyclic forwarding chain of any length runs what one function with all
  callees' steps in place runs, at every argument: the events, their order and
  every count. The reference trace, the identities and the gates of
  `BoundedCall::new` are functions of these runs. -/
  theorem forwarded_call_is_inlined (arguments : List Int) :
      ∀ steps : List CallerStep,
        callerRuns arguments steps = (inline steps).map (Step.run arguments)
    | [] => rfl
    | step :: rest => by
      rw [callerRuns, inline, List.map_append,
        forwarded_step_is_inlined arguments step,
        forwarded_call_is_inlined arguments rest]
end

/-- The custody events of a call, literals as written. -/
def runsTrace : List (List CustodyEvent × Nat) → List CustodyEvent
  | [] => []
  | (body, count) :: rest => repeatTrace body count ++ runsTrace rest

/-- A function that calls `helper(m)` around its own events, where `helper` is
one loop over its parameter. -/
def forwardingCaller (before after body : List CustodyEvent) : List CallerStep :=
  before.map (.own ∘ .event) ++
    .call [.own (.loop (.parameter 0) body)] [.parameter 0] :: after.map (.own ∘ .event)

private theorem own_events_trace (arguments : List Int) (rest : List CallerStep) :
    ∀ events : List CustodyEvent,
      runsTrace (callerRuns arguments (events.map (.own ∘ .event) ++ rest)) =
        events ++ runsTrace (callerRuns arguments rest)
  | [] => rfl
  | event :: events => by
    have next := own_events_trace arguments rest events
    simp only [List.map_cons, List.cons_append, Function.comp, callerRuns, callerStepRuns,
      Step.run, runsTrace, repeatTrace, List.append_nil, List.nil_append] at next ⊢
    rw [next]

/-- The composed trace: the caller's events around the callee's body, repeated
as often as the outer argument says. -/
theorem forwarded_trace (before after body : List CustodyEvent) (argument : Int) :
    runsTrace (callerRuns [argument] (forwardingCaller before after body)) =
      before ++ (repeatTrace body (iterations argument) ++ after) := by
  have tail := own_events_trace [argument] [] after
  simp only [List.append_nil, callerRuns, runsTrace] at tail
  rw [forwardingCaller, own_events_trace]
  simp [callerRuns, callerStepRuns, Step.run, Bound.eval, runsTrace, tail]

/-- A nested caller: `outer` wraps a call to `middle`, which calls `helper`. -/
def nestedForwardingCaller (outerBefore outerAfter midBefore midAfter body : List CustodyEvent) :
    List CallerStep :=
  outerBefore.map (.own ∘ .event) ++
    .call (forwardingCaller midBefore midAfter body) [.parameter 0] ::
      outerAfter.map (.own ∘ .event)

private theorem runsTrace_append (left right : List (List CustodyEvent × Nat)) :
    runsTrace (left ++ right) = runsTrace left ++ runsTrace right := by
  induction left with
  | nil => rfl
  | cons entry rest ih =>
    cases entry
    simp [runsTrace, ih, List.append_assoc]

/-- The trace of a three-hop forwarding chain is the outer events, around the
middle events, around the inner loop repeated for the outer argument. -/
theorem nested_forwarded_trace
    (outerBefore outerAfter midBefore midAfter body : List CustodyEvent) (argument : Int) :
    runsTrace (callerRuns [argument]
        (nestedForwardingCaller outerBefore outerAfter midBefore midAfter body)) =
      outerBefore ++
        ((midBefore ++ (repeatTrace body (iterations argument) ++ midAfter)) ++ outerAfter) := by
  have tail := own_events_trace [argument] [] outerAfter
  simp only [List.append_nil, callerRuns, runsTrace] at tail
  rw [nestedForwardingCaller, own_events_trace, callerRuns, callerStepRuns, runsTrace_append]
  simp only [List.map_cons, List.map_nil, Bound.eval, List.getD_cons_zero]
  rw [forwarded_trace, tail]

/-- Custody through both calls: when one iteration leaves what the caller holds,
the caller ends as it would around no iteration, at every argument. -/
theorem forwarded_call_preserves_custody {before after body : List CustodyEvent}
    {live held last : List Nat} (argument : Int)
    (starts : replay live before = some held) (identity : replay held body = some held)
    (ends : replay held after = some last) :
    replay live (runsTrace (callerRuns [argument] (forwardingCaller before after body))) =
      some last := by
  rw [forwarded_trace, replay_append, starts]
  simp only [Option.bind_some]
  rw [replay_append, every_count_preserves_custody identity]
  exact ends

/-- The count the vectors bind: how often `helper`'s loop runs in
`forward(argument)`, or `-1` when the argument or the forward is refused. -/
def forwardedCount (source destination : Ty) (argument : Int) : Int :=
  if fits none source argument && forwardAdmitted none source destination then
    match callerRuns [argument] (forwardingCaller [] [] []) with
    | [(_, count)] => count
    | _ => -1
  else -1

/-- What the vectors bind is the outer argument's own count. -/
theorem forwardedCount_eq {source destination : Ty} {argument : Int}
    (held : fits none source argument = true)
    (admitted : forwardAdmitted none source destination = true) :
    forwardedCount source destination argument = iterations argument := by
  simp [forwardedCount, held, admitted, forwardingCaller, callerRuns, callerStepRuns,
    Step.run, Bound.eval]

/-! # A parameter-bounded loop in a branch arm
(card LOOP-SUMMARY-ARM-EMISSION)

A `BoundedFunction` may contain a `Branch` step whose condition is decided at
check time and emitted in C. The reference trace, event count and identity
epochs count only the arm that runs; custody is preserved whenever both arms
leave the same live ledger; and a parameter-bounded loop in either arm is
covered by the joined summary of the branch. -/

/-- `bounded_call::BoundedCall::event_count`: total custody events run. -/
def runsEventCount : List (List CustodyEvent × Nat) → Nat
  | [] => 0
  | (body, count) :: rest => count * body.length + runsEventCount rest

private theorem repeatTrace_length (body : List CustodyEvent) :
    ∀ count, (repeatTrace body count).length = count * body.length
  | 0 => by simp [repeatTrace]
  | count + 1 => by
    simp [repeatTrace, repeatTrace_length body count, Nat.succ_mul, Nat.add_comm]

theorem runsEventCount_append (left right : List (List CustodyEvent × Nat)) :
    runsEventCount (left ++ right) = runsEventCount left + runsEventCount right := by
  induction left with
  | nil => simp [runsEventCount]
  | cons entry rest ih =>
    cases entry
    simp [runsEventCount, ih, Nat.add_assoc]

/-- The event count equals the exact reference trace length. -/
theorem runsEventCount_eq_trace_length :
    ∀ runs : List (List CustodyEvent × Nat),
      runsEventCount runs = (runsTrace runs).length
  | [] => rfl
  | (body, count) :: rest => by
    simp [runsEventCount, runsTrace, repeatTrace_length, runsEventCount_eq_trace_length rest]

/-- A branch step runs exactly the arm selected by its condition. -/
theorem branch_runs_taken_arm (arguments : List Int) (condition : Bool)
    (thenArm elseArm : List CallerStep) :
    callerRuns arguments [.branch condition thenArm elseArm] =
      callerRuns arguments (if condition then thenArm else elseArm) := by
  cases condition <;> simp [callerRuns, callerStepRuns]

/-- Only the arm that runs contributes to the call's event count. -/
theorem branch_event_count_is_taken_arm (arguments : List Int) (condition : Bool)
    (thenArm elseArm : List CallerStep) :
    runsEventCount (callerRuns arguments [.branch condition thenArm elseArm]) =
      runsEventCount (callerRuns arguments (if condition then thenArm else elseArm)) := by
  rw [branch_runs_taken_arm]

/-- Only the arm that runs contributes to the call's reference trace. -/
theorem branch_trace_is_taken_arm (arguments : List Int) (condition : Bool)
    (thenArm elseArm : List CallerStep) :
    runsTrace (callerRuns arguments [.branch condition thenArm elseArm]) =
      runsTrace (callerRuns arguments (if condition then thenArm else elseArm)) := by
  rw [branch_runs_taken_arm]

/-- When an untaken arm holds a loop and the taken arm is empty, the branch
runs zero events whatever the argument. -/
theorem branch_untaken_arm_runs_nothing (arguments : List Int)
    (arm : List CallerStep) :
    runsTrace (callerRuns arguments [.branch false arm []]) = [] ∧
      runsEventCount (callerRuns arguments [.branch false arm []]) = 0 ∧
      runsTrace (callerRuns arguments [.branch true [] arm]) = [] ∧
      runsEventCount (callerRuns arguments [.branch true [] arm]) = 0 := by
  simp [callerRuns, callerStepRuns, runsTrace, runsEventCount]

/-- When both arms leave the same live ledger from `live`, the branch leaves
that ledger for every condition value. -/
theorem branch_preserves_custody {arguments : List Int} {thenArm elseArm : List CallerStep}
    {live after : List Nat} (condition : Bool)
    (thenOk : replay live (runsTrace (callerRuns arguments thenArm)) = some after)
    (elseOk : replay live (runsTrace (callerRuns arguments elseArm)) = some after) :
    replay live (runsTrace (callerRuns arguments [.branch condition thenArm elseArm])) =
      some after := by
  rw [branch_trace_is_taken_arm]
  cases condition with
  | true => exact thenOk
  | false => exact elseOk

/-- A parameter-bounded loop in either arm runs without overflow at an admitted
argument and stays within the branch's joined summary (`max`). -/
theorem branch_loop_count_is_covered
    {signedThen signedElse : Bool} {bitsThen bitsElse : Nat}
    {argThen argElse : Int} {bodyThen bodyElse : LoopBody}
    {summaryThen summaryElse : LoopSummary} (condition : Bool)
    (admittedThen : argumentAdmitted signedThen bitsThen argThen = true)
    (admittedElse : argumentAdmitted signedElse bitsElse argElse = true)
    (acceptedThen : summarizeSource bodyThen
      (.parameter (.integer (typeMaximum signedThen bitsThen))) = some summaryThen)
    (acceptedElse : summarizeSource bodyElse
      (.parameter (.integer (typeMaximum signedElse bitsElse))) = some summaryElse) :
    (if condition then
        runStrict (typeMaximum signedThen bitsThen) argThen (iterations argThen + 1) 0 =
          .done (iterations argThen) ∧
        iterations argThen * bodyThen.total ≤ max summaryThen.total summaryElse.total
      else
        runStrict (typeMaximum signedElse bitsElse) argElse (iterations argElse + 1) 0 =
          .done (iterations argElse) ∧
        iterations argElse * bodyElse.total ≤ max summaryThen.total summaryElse.total) := by
  cases condition with
  | true =>
    obtain ⟨run, covered⟩ := emitted_count_is_covered admittedThen acceptedThen
    exact ⟨run, Nat.le_trans covered (Nat.le_max_left _ _)⟩
  | false =>
    obtain ⟨run, covered⟩ := emitted_count_is_covered admittedElse acceptedElse
    exact ⟨run, Nat.le_trans covered (Nat.le_max_right _ _)⟩

end QCore.SourceLoopEmission
