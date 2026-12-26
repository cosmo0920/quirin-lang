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

/-! Card CONF-18: recursion on `source.scalar-calls.v1` under a budget rule.

`QCore.ScalarCalls` models the route's admission of an acyclic call graph by
strictly decreasing ranks. This module models what replaces the refusal of a
cycle:

* **The budget rule** (`recursionDecision`, the Rust
  `scalar_calls::recursion_decision`, bound by decision vectors). A module with
  a function in a cycle of its call graph is admitted only when it is
  executable, its closed entry run completed within the route's bounds, and
  that run invoked every recursive function. A library module publishes no
  closed run, so its recursion refuses.
* **The bounded run** (`charge`). The evaluator charges each invocation in
  order: an invocation nested deeper than the depth bound refuses, then one
  beyond the call-count bound refuses. A completed run's invocations are all
  within both bounds, and any run with a deeper or a surplus invocation
  refuses. The run's invocation sequence equals the emitted C's (the C is
  the same deterministic closed program); that correspondence, like the
  frontend-to-IR one, is a review premise, not an extraction theorem.
* **Effect closure over cycles** (`closedCheck`, the Rust `effects_closed`).
  The derived rows are checked closed under every call edge after
  propagation; closure then carries an effect along every call path, around
  a cycle included, and the members of a cycle derive alike.
* **The termination measure** (card SCALAR-CALL-RECURSION-TERMINATION-MEASURE;
  `narrow`, `measuredFrames` and `measuredDecision`, the Rust functions of the
  same names, bound by decision vectors; `sites` and `framesOf`, the Rust
  `scalar_call_measure` walk, bound by review). A function no closed run bounds
  is admitted when a parameter lowered by every self-call, and kept in an
  interval by the guards that dominate it, bounds its nested frames for every
  argument. -/
namespace QCore.ScalarCallRecursion

/-! ## The budget rule -/

inductive Decision where
  | admitted
  | refuseLibrary
  | refuseRun
  | refuseUnreached
  deriving DecidableEq, Repr

/-- `recursive`: a function lies in a cycle of the call graph. `executable`:
the module publishes a closed entry run. `runCompleted`: that run finished
within the bounds without a refusal. `everyRecursiveReached`: it invoked every
recursive function. A library module's run fields are not read. -/
def recursionDecision (recursive executable runCompleted everyRecursiveReached : Bool) :
    Decision :=
  if !executable then (if recursive then .refuseLibrary else .admitted)
  else if !runCompleted then .refuseRun
  else if recursive && !everyRecursiveReached then .refuseUnreached
  else .admitted

/-- An admitted recursive module is executable, its closed run completed within
the bounds, and that run invoked every recursive function. -/
theorem admitted_recursion_is_bounded (executable runCompleted reached : Bool)
    (h : recursionDecision true executable runCompleted reached = .admitted) :
    executable = true ∧ runCompleted = true ∧ reached = true := by
  cases executable <;> cases runCompleted <;> cases reached <;>
    simp [recursionDecision] at h ⊢

/-- A library module's recursion refuses, whatever its run fields say. -/
theorem library_recursion_refused (runCompleted reached : Bool) :
    recursionDecision true false runCompleted reached = .refuseLibrary := by
  simp [recursionDecision]

/-- An executable module whose closed run did not complete is never admitted. -/
theorem incomplete_run_refused (recursive reached : Bool) :
    recursionDecision recursive true false reached = .refuseRun := by
  simp [recursionDecision]

/-- A recursive function the closed run never invoked refuses. -/
theorem unreached_recursion_refused :
    recursionDecision true true true false = .refuseUnreached := by decide

/-- On an acyclic module the rule decides as the route did before: a library
is admitted, and an executable module exactly when its closed run completes. -/
theorem acyclic_decides_as_before (executable runCompleted reached : Bool) :
    recursionDecision false executable runCompleted reached =
      (if executable && !runCompleted then .refuseRun else .admitted) := by
  cases executable <;> cases runCompleted <;> simp [recursionDecision]

/-- Every admission of the rule: acyclic, or bounded as above. -/
theorem admitted_iff (recursive executable runCompleted reached : Bool) :
    recursionDecision recursive executable runCompleted reached = .admitted ↔
      ((executable = false ∧ recursive = false) ∨
       (executable = true ∧ runCompleted = true ∧ (recursive = false ∨ reached = true))) := by
  cases recursive <;> cases executable <;> cases runCompleted <;> cases reached <;>
    simp [recursionDecision]

/-! ## The bounded run -/

/-- The route's bounds: nested call depth 64 and 100000 invocations
(`MAX_DEPTH`, `MAX_CALLS`). -/
def maxDepth : Nat := 64
def maxCalls : Nat := 100000

/-- Charge a run's invocations, given in order by their nesting depth, from
`calls` invocations already made. Each is refused when it is nested deeper than
`depthBound` (checked first, as the evaluator does), then when it would exceed
`callBound`; otherwise it is counted. `some n` is a completed run of `n`
invocations in all. -/
def charge (depthBound callBound : Nat) : Nat → List Nat → Option Nat
  | calls, [] => some calls
  | calls, d :: rest =>
    if depthBound < d then none
    else if callBound < calls + 1 then none
    else charge depthBound callBound (calls + 1) rest

/-- A completed run counted every invocation, and every invocation was within
the depth bound. -/
theorem charge_some_sound (depthBound callBound : Nat) :
    ∀ (trace : List Nat) (calls n : Nat), charge depthBound callBound calls trace = some n →
      n = calls + trace.length ∧ ∀ d ∈ trace, d ≤ depthBound := by
  intro trace
  induction trace with
  | nil =>
    intro calls n h
    simp [charge] at h
    exact ⟨h.symm, by simp⟩
  | cons d rest ih =>
    intro calls n h
    simp only [charge] at h
    split at h
    · contradiction
    · split at h
      · contradiction
      · have ⟨hn, hall⟩ := ih (calls + 1) n h
        refine ⟨by simp [hn]; omega, ?_⟩
        intro x hx
        simp at hx
        rcases hx with hx | hx
        · omega
        · exact hall x hx

/-- A completed run started within the call bound stays within it. -/
theorem charge_some_within_calls (depthBound callBound : Nat) :
    ∀ (trace : List Nat) (calls n : Nat), calls ≤ callBound →
      charge depthBound callBound calls trace = some n → n ≤ callBound := by
  intro trace
  induction trace with
  | nil =>
    intro calls n hc h
    simp [charge] at h
    omega
  | cons d rest ih =>
    intro calls n hc h
    simp only [charge] at h
    split at h
    · contradiction
    · split at h
      · contradiction
      · exact ih (calls + 1) n (by omega) h

/-- Fail-closed: an invocation nested deeper than the bound refuses the run. -/
theorem charge_refuses_deep (depthBound callBound : Nat) :
    ∀ (trace : List Nat) (calls : Nat), (∃ d ∈ trace, depthBound < d) →
      charge depthBound callBound calls trace = none := by
  intro trace
  induction trace with
  | nil => intro calls h; simp at h
  | cons d rest ih =>
    intro calls h
    simp only [charge]
    split
    · rfl
    · split
      · rfl
      · apply ih
        rcases h with ⟨x, hx, hlt⟩
        simp at hx
        rcases hx with hx | hx
        · subst hx; contradiction
        · exact ⟨x, hx, hlt⟩

/-- Fail-closed: a run with more invocations than the bound refuses. -/
theorem charge_refuses_long (depthBound callBound : Nat) :
    ∀ (trace : List Nat) (calls : Nat), calls ≤ callBound → callBound < calls + trace.length →
      charge depthBound callBound calls trace = none := by
  intro trace
  induction trace with
  | nil => intro calls hc h; simp at h; omega
  | cons d rest ih =>
    intro calls hc h
    simp only [charge]
    split
    · rfl
    · split
      · rfl
      · apply ih (calls + 1) (by omega)
        simp at h
        omega

/-- The route's instance: a completed closed run has at most 100000
invocations, each nested at most 64 deep, so the recursion it admits is
bounded. -/
theorem admitted_run_within_route_bounds (trace : List Nat) (n : Nat)
    (h : charge maxDepth maxCalls 0 trace = some n) :
    trace.length ≤ maxCalls ∧ ∀ d ∈ trace, d ≤ maxDepth := by
  have ⟨hn, hall⟩ := charge_some_sound maxDepth maxCalls trace 0 n h
  have hle := charge_some_within_calls maxDepth maxCalls trace 0 n (by decide) h
  exact ⟨by omega, hall⟩

/-- Fail-closed's converse: a run within both bounds completes. -/
theorem charge_completes (depthBound callBound : Nat) :
    ∀ (trace : List Nat) (calls : Nat), (∀ d ∈ trace, d ≤ depthBound) →
      calls + trace.length ≤ callBound →
      charge depthBound callBound calls trace = some (calls + trace.length) := by
  intro trace
  induction trace with
  | nil => intro calls _ _; simp [charge]
  | cons d rest ih =>
    intro calls hall hlen
    simp only [charge]
    have hd : d ≤ depthBound := hall d (by simp)
    simp at hlen
    split
    · omega
    · split
      · omega
      · rw [ih (calls + 1) (fun x hx => hall x (by simp [hx])) (by omega)]
        simp
        omega

/-- The invocations of `sum(k)` entered at nesting `depth` in the controls:
`sum` at `depth`, its `guard` one deeper, then `sum(k-1)` one deeper, down to
`sum(0)`, whose `guard` raises. -/
def sumCalls (depth : Nat) : Nat → List Nat
  | 0 => [depth, depth + 1]
  | k + 1 => [depth, depth + 1] ++ sumCalls (depth + 1) k

/-- `main` at depth 0, then `sum(n)` at depth 1. -/
def sumTrace (n : Nat) : List Nat := 0 :: sumCalls 1 n

theorem sumCalls_length : ∀ (k depth : Nat), (sumCalls depth k).length = 2 * (k + 1) := by
  intro k
  induction k with
  | zero => intro depth; simp [sumCalls]
  | succ k ih => intro depth; simp [sumCalls, ih]; omega

theorem sumCalls_bounded : ∀ (k depth d : Nat), d ∈ sumCalls depth k → d ≤ depth + k + 1 := by
  intro k
  induction k with
  | zero => intro depth d h; simp [sumCalls] at h; omega
  | succ k ih =>
    intro depth d h
    simp [sumCalls] at h
    rcases h with h | h | h
    · omega
    · omega
    · have := ih (depth + 1) d h; omega

theorem sumCalls_deepest : ∀ (k depth : Nat), depth + k + 1 ∈ sumCalls depth k := by
  intro k
  induction k with
  | zero => intro depth; simp [sumCalls]
  | succ k ih =>
    intro depth
    simp only [sumCalls, List.mem_append]
    right
    have := ih (depth + 1)
    have e : depth + 1 + k + 1 = depth + (k + 1) + 1 := by omega
    rw [e] at this
    exact this

/-- `sum(62)` of the controls: `main` at depth 0, `sum` at depths 1..63 and
`guard` at depths 2..64 — every invocation within the bounds, so the run
completes. -/
theorem sum_62_admitted :
    charge maxDepth maxCalls 0 (sumTrace 62) = some (sumTrace 62).length := by
  have := charge_completes maxDepth maxCalls (sumTrace 62) 0
    (by
      intro d hd
      simp only [sumTrace, List.mem_cons] at hd
      rcases hd with hd | hd
      · simp [hd, maxDepth]
      · have := sumCalls_bounded 62 1 d hd; simp [maxDepth]; omega)
    (by simp [sumTrace, sumCalls_length, maxCalls])
  simpa using this

/-- `sum(63)` reaches a `guard` at depth 65 and refuses. -/
theorem sum_63_refused : charge maxDepth maxCalls 0 (sumTrace 63) = none := by
  apply charge_refuses_deep
  refine ⟨65, ?_, by decide⟩
  simp only [sumTrace, List.mem_cons]
  right
  exact sumCalls_deepest 63 1

/-! ## Effect closure over a cyclic call graph -/

/-- Whether an effect predicate (`io`, or one comparison effect) is closed
under every call edge `(caller, callee)`: a caller derives what its callee
derives. -/
def closedCheck (derives : Nat → Bool) (edges : List (Nat × Nat)) : Bool :=
  edges.all (fun e => !derives e.2 || derives e.1)

theorem closedCheck_sound (derives : Nat → Bool) (edges : List (Nat × Nat))
    (h : closedCheck derives edges = true) :
    ∀ e ∈ edges, derives e.2 = true → derives e.1 = true := by
  intro e he hd
  unfold closedCheck at h
  have := List.all_eq_true.mp h e he
  simp [hd] at this
  exact this

/-- A call path: zero or more call edges. -/
inductive Path (edges : List (Nat × Nat)) : Nat → Nat → Prop where
  | refl (a : Nat) : Path edges a a
  | step {a b c : Nat} (h : (a, b) ∈ edges) (rest : Path edges b c) : Path edges a c

/-- A closed row carries a callee's effect back along every call path,
around a cycle included. -/
theorem closed_along_paths (derives : Nat → Bool) (edges : List (Nat × Nat))
    (h : closedCheck derives edges = true) {a c : Nat} (p : Path edges a c)
    (hc : derives c = true) : derives a = true := by
  induction p with
  | refl => exact hc
  | step he _ ih => exact closedCheck_sound derives edges h _ he (ih hc)

/-- The members of a cycle derive alike: each reaches the other. -/
theorem cycle_members_agree (derives : Nat → Bool) (edges : List (Nat × Nat))
    (h : closedCheck derives edges = true) {a b : Nat}
    (hab : Path edges a b) (hba : Path edges b a) : derives a = derives b := by
  cases ha : derives a <;> cases hb : derives b
  · rfl
  · have := closed_along_paths derives edges h hab hb; simp_all
  · have := closed_along_paths derives edges h hba ha; simp_all
  · rfl

/-- A self-call is closed whatever the function derives. -/
theorem self_call_closed (derives : Nat → Bool) (f : Nat) :
    closedCheck derives [(f, f)] = true := by
  cases h : derives f <;> simp [closedCheck, h]

/-- An explicit row that forbids an effect refuses a function that derives it
through a cycle: in the control, `quiet` calls `noisy`, which prints and calls
`quiet`, so a closed `io` reaches `quiet`. -/
theorem io_reaches_through_cycle (derives : Nat → Bool)
    (h : closedCheck derives [(1, 2), (2, 1)] = true) (hnoisy : derives 1 = true) :
    derives 2 = true :=
  closed_along_paths derives _ h (Path.step (by simp) (Path.refl 1)) hnoisy

/-! ## The termination measure

A function entered with unknown arguments. Its body is read through one integer
parameter, the measure: where it calls itself, what it passes for the measure,
and which guards completed before. -/

/-- What a guard function computes from its one parameter `q`: `q + c`,
`q - c`, or a quotient or remainder by `q`. -/
inductive Guard where
  | add (c : Int)
  | sub (c : Int)
  | divisor
  deriving DecidableEq, Repr

/-- The checked operation completes: its result is a value of the type
`[tmin, tmax]`, and a divisor is not zero. -/
def Guard.completes (tmin tmax n : Int) : Guard → Prop
  | .add c => tmin ≤ n + c ∧ n + c ≤ tmax
  | .sub c => tmin ≤ n - c ∧ n - c ≤ tmax
  | .divisor => n ≠ 0

/-- The part of `[low, high]` in which a guard completes. -/
def narrow (g : Guard) (tmin tmax low high : Int) : Int × Int :=
  match g with
  | .add c => (max low (tmin - c), min high (tmax - c))
  | .sub c => (max low (tmin + c), min high (tmax + c))
  | .divisor => (if low = 0 then 1 else low, if high = 0 then -1 else high)

/-- A completed guard's operand is in the narrowed interval. -/
theorem narrow_sound (g : Guard) (tmin tmax low high n : Int)
    (hl : low ≤ n) (hh : n ≤ high) (hg : g.completes tmin tmax n) :
    (narrow g tmin tmax low high).1 ≤ n ∧ n ≤ (narrow g tmin tmax low high).2 := by
  cases g with
  | add c => simp only [Guard.completes] at hg; simp only [narrow]; omega
  | sub c => simp only [Guard.completes] at hg; simp only [narrow]; omega
  | divisor =>
    simp only [Guard.completes] at hg
    simp only [narrow]
    constructor <;> split <;> omega

/-- The nested frames a self-recursion makes at most when each self-call lowers
the measure by at least `step` with the measure in `[low, high]`; `0` refuses a
step that does not decrease, an empty interval, and a decrement that may leave
the type below `tmin`. -/
def measuredFrames (step low high tmin : Int) : Int :=
  if step < 1 ∨ high < low ∨ low - step < tmin then 0
  else (high - low) / step + 2

/-- Fail-closed: a self-call that does not lower the measure has no bound. -/
theorem non_decreasing_refused (step low high tmin : Int) (h : step < 1) :
    measuredFrames step low high tmin = 0 := by
  simp [measuredFrames, h]

/-- Fail-closed: with no lower guard the interval starts at the type's least
value, signed or unsigned, and no decrement is admitted. -/
theorem unguarded_decrement_refused (step high tmin : Int) :
    measuredFrames step tmin high tmin = 0 := by
  unfold measuredFrames
  split
  · rfl
  · omega

/-- What a self-call passes for the measure: the parameter lowered by a
constant, or anything else (a rebound value, another local, an increase). -/
inductive Arg where
  | lowered (step : Int)
  | other
  deriving DecidableEq, Repr

/-- A body, by the events that matter to the measure. `guard g ok err` is a
completed guard's continuation and a raising one's (`g(n)?` has `err = stop`).
A call whose callee does not read the measure is no event. -/
inductive Body where
  | stop
  | call (arg : Arg) (next : Body)
  | guard (g : Guard) (ok err : Body)
  | either (a b : Body)
  deriving Repr

/-- `Calls tmin tmax n b m`: entered with measure `n`, the body may call itself
with measure `m`. An `other` argument may be any value. -/
inductive Calls (tmin tmax n : Int) : Body → Int → Prop where
  | lowered (k : Int) (next : Body) : Calls tmin tmax n (.call (.lowered k) next) (n - k)
  | other (m : Int) (next : Body) : Calls tmin tmax n (.call .other next) m
  | next {a : Arg} {b : Body} {m : Int} (h : Calls tmin tmax n b m) :
      Calls tmin tmax n (.call a b) m
  | ok {g : Guard} {a b : Body} {m : Int} (hg : g.completes tmin tmax n)
      (h : Calls tmin tmax n a m) : Calls tmin tmax n (.guard g a b) m
  | err {g : Guard} {a b : Body} {m : Int} (hg : ¬ g.completes tmin tmax n)
      (h : Calls tmin tmax n b m) : Calls tmin tmax n (.guard g a b) m
  | left {a b : Body} {m : Int} (h : Calls tmin tmax n a m) : Calls tmin tmax n (.either a b) m
  | right {a b : Body} {m : Int} (h : Calls tmin tmax n b m) : Calls tmin tmax n (.either a b) m

/-- One self-call: its decrement and the interval its guards leave the measure. -/
structure Site where
  step : Int
  low : Int
  high : Int
  deriving DecidableEq, Repr

/-- Every self-call with the interval on its path. An `other` argument is a
step of zero, which `measuredFrames` refuses. A guard narrows its completed
continuation only. -/
def sites (tmin tmax : Int) : Body → Int → Int → List Site
  | .stop, _, _ => []
  | .call (.lowered k) next, low, high => ⟨k, low, high⟩ :: sites tmin tmax next low high
  | .call .other next, low, high => ⟨0, low, high⟩ :: sites tmin tmax next low high
  | .guard g ok err, low, high =>
    let inside := narrow g tmin tmax low high
    sites tmin tmax ok inside.1 inside.2 ++ sites tmin tmax err low high
  | .either a b, low, high => sites tmin tmax a low high ++ sites tmin tmax b low high

/-- The least step and the hull of the intervals. -/
def hull : Site → List Site → Site
  | s, [] => s
  | s, t :: rest => hull ⟨min s.step t.step, min s.low t.low, max s.high t.high⟩ rest

/-- The frames over every self-call: each must be sound alone, and the hull
bounds them together. No self-call at all is not a recursion this measures. -/
def framesOf (tmin : Int) : List Site → Int
  | [] => 0
  | s :: rest =>
    if (s :: rest).all (fun t => measuredFrames t.step t.low t.high tmin != 0) then
      let h := hull s rest
      measuredFrames h.step h.low h.high tmin
    else 0

theorem framesOf_cons (tmin : Int) (s : Site) (rest : List Site) :
    framesOf tmin (s :: rest) =
      if (s :: rest).all (fun t => measuredFrames t.step t.low t.high tmin != 0) then
        measuredFrames (hull s rest).step (hull s rest).low (hull s rest).high tmin
      else 0 := rfl

/-- The frames of a body whose measure has the type `[tmin, tmax]`. -/
def bodyFrames (tmin tmax : Int) (b : Body) : Int := framesOf tmin (sites tmin tmax b tmin tmax)

/-- A sound site: its step decreases and its decrement stays in the type. -/
theorem measuredFrames_ne_zero {step low high tmin : Int}
    (h : measuredFrames step low high tmin ≠ 0) :
    1 ≤ step ∧ low ≤ high ∧ tmin ≤ low - step ∧
      measuredFrames step low high tmin = (high - low) / step + 2 := by
  unfold measuredFrames at h ⊢
  split at h
  · contradiction
  · rename_i hn
    simp only [hn, ↓reduceIte, and_true]
    omega

/-- Every self-call the body may make is a site whose interval holds the
measure, unless some site passes something other than a lowered measure. -/
theorem sites_cover (tmin tmax n : Int) (b : Body) (m : Int) (h : Calls tmin tmax n b m) :
    ∀ low high, low ≤ n → n ≤ high →
      ∃ s ∈ sites tmin tmax b low high, s.low ≤ n ∧ n ≤ s.high ∧ (s.step = 0 ∨ m = n - s.step) := by
  induction h with
  | lowered k next =>
    intro low high hl hh
    exact ⟨⟨k, low, high⟩, by simp [sites], hl, hh, Or.inr rfl⟩
  | other m next =>
    intro low high hl hh
    exact ⟨⟨0, low, high⟩, by simp [sites], hl, hh, Or.inl rfl⟩
  | @next a b m _ ih =>
    intro low high hl hh
    obtain ⟨s, hs, rest⟩ := ih low high hl hh
    refine ⟨s, ?_, rest⟩
    cases a <;> simp [sites, hs]
  | @ok g a b m hg _ ih =>
    intro low high hl hh
    have hn := narrow_sound g tmin tmax low high n hl hh hg
    obtain ⟨s, hs, rest⟩ := ih _ _ hn.1 hn.2
    exact ⟨s, by simp [sites, hs], rest⟩
  | @err g a b m _ _ ih =>
    intro low high hl hh
    obtain ⟨s, hs, rest⟩ := ih low high hl hh
    exact ⟨s, by simp [sites, hs], rest⟩
  | @left a b m _ ih =>
    intro low high hl hh
    obtain ⟨s, hs, rest⟩ := ih low high hl hh
    exact ⟨s, by simp [sites, hs], rest⟩
  | @right a b m _ ih =>
    intro low high hl hh
    obtain ⟨s, hs, rest⟩ := ih low high hl hh
    exact ⟨s, by simp [sites, hs], rest⟩

/-- The hull bounds every site it was built from. -/
theorem hull_bounds : ∀ (rest : List Site) (s t : Site), t ∈ s :: rest →
    (hull s rest).step ≤ t.step ∧ (hull s rest).low ≤ t.low ∧ t.high ≤ (hull s rest).high := by
  intro rest
  induction rest with
  | nil => intro s t ht; simp at ht; subst ht; simp [hull]
  | cons u rest ih =>
    intro s t ht
    simp only [hull]
    have key := ih ⟨min s.step u.step, min s.low u.low, max s.high u.high⟩
    simp only [List.mem_cons] at ht
    rcases ht with ht | ht | ht
    · subst ht
      have := key _ (List.mem_cons_self ..)
      simp only at this
      omega
    · subst ht
      have := key _ (List.mem_cons_self ..)
      simp only at this
      omega
    · exact key t (List.mem_cons_of_mem _ ht)

/-- What a measured body guarantees of every self-call, for every argument of
the type: the measure falls by the hull's step, inside its interval, and stays
a value of the type, so the decrement neither wraps nor faults. -/
theorem measured_call (tmin tmax : Int) (b : Body) (h : bodyFrames tmin tmax b ≠ 0) :
    ∃ step low high : Int, 1 ≤ step ∧ low ≤ high ∧
      bodyFrames tmin tmax b = (high - low) / step + 2 ∧
      ∀ n m, tmin ≤ n → n ≤ tmax → Calls tmin tmax n b m →
        low ≤ n ∧ n ≤ high ∧ m ≤ n - step ∧ tmin ≤ m := by
  unfold bodyFrames at h ⊢
  generalize hsites : sites tmin tmax b tmin tmax = l at h ⊢
  cases l with
  | nil => simp [framesOf] at h
  | cons s rest =>
    rw [framesOf_cons] at h ⊢
    split at h
    · rename_i hall
      simp only [hall, ↓reduceIte]
      have hf := measuredFrames_ne_zero h
      refine ⟨(hull s rest).step, (hull s rest).low, (hull s rest).high,
        hf.1, hf.2.1, hf.2.2.2, ?_⟩
      intro n m hl hh hc
      obtain ⟨t, ht, h1, h2, h3⟩ := sites_cover tmin tmax n b m hc tmin tmax hl hh
      rw [hsites] at ht
      have hb := hull_bounds rest s t ht
      have hne : measuredFrames t.step t.low t.high tmin ≠ 0 := by
        have := List.all_eq_true.mp hall t ht
        simpa using this
      have hs := measuredFrames_ne_zero hne
      omega
    · contradiction

/-- `Nested tmin tmax b n r`: entered with measure `n`, the body may be inside
`r` nested self-calls, that is `r + 1` frames. -/
inductive Nested (tmin tmax : Int) (b : Body) : Int → Nat → Prop where
  | here (n : Int) : Nested tmin tmax b n 0
  | deeper {n m : Int} {r : Nat} (h : Calls tmin tmax n b m) (rest : Nested tmin tmax b m r) :
      Nested tmin tmax b n (r + 1)

/-- **The measure bounds the depth.** Entered with any value of the measure's
type, a measured body never nests more frames than its bound. -/
theorem measured_depth (tmin tmax : Int) (b : Body) (h : bodyFrames tmin tmax b ≠ 0)
    (n : Int) (r : Nat) (hl : tmin ≤ n) (hh : n ≤ tmax) (hn : Nested tmin tmax b n r) :
    (r : Int) + 1 ≤ bodyFrames tmin tmax b := by
  obtain ⟨step, low, high, hstep, hlh, hframes, hcall⟩ := measured_call tmin tmax b h
  have descent : ∀ (n : Int) (r : Nat), Nested tmin tmax b n r → tmin ≤ n → n ≤ tmax →
      r = 0 ∨ (n ≤ high ∧ low + ((r : Int) - 1) * step ≤ n) := by
    intro n r hn
    induction hn with
    | here => intro _ _; exact Or.inl rfl
    | @deeper n m r hc _ ih =>
      intro hl hh
      right
      have c := hcall n m hl hh hc
      refine ⟨c.2.1, ?_⟩
      have e : ((r + 1 : Nat) : Int) - 1 = (r : Int) := by omega
      rw [e]
      rcases ih c.2.2.2 (by omega) with hz | ⟨_, hd⟩
      · subst hz; simp; exact c.1
      · have : ((r : Int) - 1) * step = (r : Int) * step - step := by
          rw [Int.sub_mul, Int.one_mul]
        omega
  rw [hframes]
  have hq : 0 ≤ (high - low) / step := Int.ediv_nonneg (by omega) (by omega)
  rcases descent n r hn hl hh with hz | ⟨h1, h2⟩
  · omega
  · have : (r : Int) - 1 ≤ (high - low) / step :=
      (Int.le_ediv_iff_mul_le (by omega)).mpr (by omega)
    omega

/-- **Termination**: no argument of the type starts an endless chain of nested
self-calls. -/
theorem measured_terminates (tmin tmax : Int) (b : Body) (h : bodyFrames tmin tmax b ≠ 0)
    (chain : Nat → Int) (hl : tmin ≤ chain 0) (hh : chain 0 ≤ tmax) :
    ¬ ∀ i, Calls tmin tmax (chain i) b (chain (i + 1)) := by
  intro hall
  have nested : ∀ (r i : Nat), Nested tmin tmax b (chain i) r := by
    intro r
    induction r with
    | zero => intro i; exact .here _
    | succ r ih => intro i; exact .deeper (hall i) (ih (i + 1))
  have := measured_depth tmin tmax b h (chain 0) (bodyFrames tmin tmax b).toNat hl hh (nested _ 0)
  omega

/-- Fail-closed: a self-call that passes anything but the lowered measure
leaves the body unmeasured, whatever guards surround it. -/
theorem other_argument_refused (tmin tmax : Int) (b : Body) (low high : Int)
    (hs : (⟨0, low, high⟩ : Site) ∈ sites tmin tmax b tmin tmax) :
    bodyFrames tmin tmax b = 0 := by
  unfold bodyFrames
  generalize sites tmin tmax b tmin tmax = l at hs
  cases l with
  | nil => rfl
  | cons s rest =>
    rw [framesOf_cons]
    split
    · rename_i hall
      have := List.all_eq_true.mp hall _ hs
      simp [measuredFrames] at this
    · rfl

/-- The controls' library `sum` on `u8`: a cap `n + 193` (raises above 62), the
base case `n - 1` (raises at 0), then `sum(n - 1)`. -/
def cappedSum : Body :=
  .guard (.add 193) (.guard (.sub 1) (.call (.lowered 1) .stop) .stop) .stop

/-- 63 frames of `sum`, its guard the 64th. -/
theorem capped_sum_frames : bodyFrames 0 255 cappedSum = 63 := by decide

/-- Without the cap `sum` terminates, 256 frames deep: the measure is found and
the depth bound refuses it. -/
theorem uncapped_sum_frames :
    bodyFrames 0 255 (.guard (.sub 1) (.call (.lowered 1) .stop) .stop) = 256 := by decide

/-- A guard after the self-call, or on the other arm, does not dominate it. -/
theorem guard_after_call_refused :
    bodyFrames 0 255 (.guard (.add 193) (.call (.lowered 1) (.guard (.sub 1) .stop .stop)) .stop)
      = 0 := by decide

theorem guard_on_other_arm_refused :
    bodyFrames 0 255 (.guard (.add 193) (.guard (.sub 1) .stop (.call (.lowered 1) .stop)) .stop)
      = 0 := by decide

/-- A divisor guard is no base case for a signed measure: a negative one passes
it all the way down. For an unsigned one it is. -/
theorem signed_divisor_guard_refused :
    bodyFrames (-128) 127 (.guard .divisor (.call (.lowered 1) .stop) .stop) = 0 := by decide

theorem unsigned_divisor_guard_measured :
    bodyFrames 0 255 (.guard .divisor (.call (.lowered 5) .stop) .stop) = 0 ∧
    bodyFrames 0 255 (.guard .divisor (.call (.lowered 1) .stop) .stop) = 256 := by decide

/-! ### The depth over the call graph -/

/-- A stack: `k` consecutive frames of `f`, at most its own bound, then a call
of another function. `Stack own edges f n` is a stack of `n` frames whose
outermost is `f`'s. -/
inductive Stack (own : Nat → Nat) (edges : List (Nat × Nat)) : Nat → Nat → Prop where
  | run {f k : Nat} (h : k ≤ own f) : Stack own edges f k
  | enter {f c k n : Nat} (h : k ≤ own f) (he : (f, c) ∈ edges) (hne : f ≠ c)
      (rest : Stack own edges c n) : Stack own edges f (k + n)

/-- A weight that covers a function's own frames above each callee's weight
bounds every stack. The Rust `Depths::of` computes the least such weight and
refuses one over the route's bound. A cycle of several functions has no such
weight when each has a frame, and refuses first. -/
theorem stack_within_weight (own weight : Nat → Nat) (edges : List (Nat × Nat))
    (hown : ∀ f, own f ≤ weight f)
    (hedge : ∀ e ∈ edges, e.1 ≠ e.2 → own e.1 + weight e.2 ≤ weight e.1)
    {f n : Nat} (h : Stack own edges f n) : n ≤ weight f := by
  induction h with
  | run hk => exact Nat.le_trans hk (hown _)
  | enter hk he hne _ ih => have := hedge _ he hne; simp only at this; omega

/-- Mutual recursion has no weight. -/
theorem mutual_has_no_weight (own weight : Nat → Nat) (a b : Nat) (hne : a ≠ b)
    (ha : 1 ≤ own a)
    (hedge : ∀ e ∈ [(a, b), (b, a)], e.1 ≠ e.2 → own e.1 + weight e.2 ≤ weight e.1) : False := by
  have h1 := hedge (a, b) (by simp) hne
  have h2 := hedge (b, a) (by simp) (Ne.symm hne)
  simp only at h1 h2
  omega

/-! ### Its place beside the budget rule -/

/-- A checked measure of every function no closed run bounds admits what the
budget rule refuses for want of a run, and changes nothing else. -/
def measuredDecision (budget : Decision) (measured : Bool) : Decision :=
  match budget, measured with
  | .refuseLibrary, true => .admitted
  | .refuseUnreached, true => .admitted
  | d, _ => d

/-- Without a measure every decision of the budget rule stands. -/
theorem unmeasured_decides_as_budget (d : Decision) : measuredDecision d false = d := by
  cases d <;> rfl

/-- What the budget rule admits stays admitted. -/
theorem budget_admission_kept (measured : Bool) :
    measuredDecision .admitted measured = .admitted := by cases measured <;> rfl

/-- A closed run that refused is never rescued by a measure. -/
theorem measure_never_rescues_a_run (measured : Bool) :
    measuredDecision .refuseRun measured = .refuseRun := by cases measured <;> rfl

/-- An admission is the budget rule's or a measured function's. -/
theorem measured_admission (d : Decision) (measured : Bool)
    (h : measuredDecision d measured = .admitted) : d = .admitted ∨ measured = true := by
  cases d <;> cases measured <;> simp [measuredDecision] at h ⊢

end QCore.ScalarCallRecursion
