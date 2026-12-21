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
  a cycle included, and the members of a cycle derive alike. -/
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

end QCore.ScalarCallRecursion
