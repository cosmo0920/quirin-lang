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

/-!
# Errno write-set contract vocabulary and observation-leak decision
(card `CUSTODY-BREAKAGE-ERRNO-WRITE-SET`, gateway rule 5h)

Extends `QCore.ObservationLeakRefusal` (card CB-5) with a fail-closed
per-callee `errno` write-set contract vocabulary:

- `unknown` (absent contract, default): fail-closed, classified as `unproven`.
  Neither proves infeasibility (never `Safe`) nor witnesses a store of `K`
  (never `Unsafe`), preserving CB-5's `Unknown` refusal.
- `noStore` (`resource_errno_no_store()`): never stores into `errno` on any
  normal return; classified as `preserves`.
- `noStoreOnSuccess` (`resource_errno_no_store_on_success()`): stores nothing
  on its success arm (when returning a live acquired resource); classified as
  `preserves` ONLY at the acquiring node of the leaked site (`isAcq = true`,
  where the leaked resource being live implies success), and `unproven` at
  every other call site (`isAcq = false`).
- `mayStore ks` (`resource_errno_may_store(K1, ...)`): may store only values
  in `ks`; classified as `mayStoreK` when `K ∈ ks` (opening the observation
  fact so a genuine leak is decided `Unsafe`) and `preserves` when `K ∉ ks`.

## What this is not

A model of the CFG, the Clang AST reader, or the work list: CFG-to-C
correspondence and contract truth remain trust boundary 28 premises.
-/

namespace QCore.ErrnoWriteSet

/-- The value the second read sees: the initial value, overwritten by each
    store in order. -/
def after (initial : Nat) : List Nat → Nat
  | [] => initial
  | w :: ws => after w ws

/-- Whether a call succeeded (producing a live resource) or failed. -/
inductive CallOutcome where
  | success
  | failure
  deriving DecidableEq, Repr

/-- Per-callee declared `errno` write-set contract. -/
inductive WriteSet where
  | unknown
  | noStore
  | noStoreOnSuccess
  | mayStore (ks : List Nat)
  deriving DecidableEq, Repr

/-- What a CFG node may do to `*F()` with respect to literal `K`. -/
inductive NodeEffect where
  | preserves
  | unproven
  | mayStoreK
  deriving DecidableEq, Repr

/-- Semantic permission: whether a call with write-set `ws` and outcome
    `outcome` is permitted to store value `v` into `errno`. -/
def permitsStore (ws : WriteSet) (outcome : CallOutcome) (v : Nat) : Prop :=
  match ws with
  | .unknown => True
  | .noStore => False
  | .noStoreOnSuccess => outcome = .failure
  | .mayStore ks => v ∈ ks

/-- Fail-closed classification of a declared write-set at a CFG call node. -/
def classifyWriteSet (ws : WriteSet) (isAcq : Bool) (K : Nat) : NodeEffect :=
  match ws with
  | .unknown => .unproven
  | .noStore => .preserves
  | .noStoreOnSuccess => if isAcq then .preserves else .unproven
  | .mayStore ks => if ks.contains K then .mayStoreK else .preserves

theorem unknown_is_unproven (isAcq : Bool) (K : Nat) :
    classifyWriteSet .unknown isAcq K = .unproven := rfl

theorem no_store_on_success_non_acq_is_unproven (K : Nat) :
    classifyWriteSet .noStoreOnSuccess false K = .unproven := rfl

theorem preserves_excludes_K (ws : WriteSet) (isAcq : Bool) (K : Nat) (outcome : CallOutcome)
    (hClass : classifyWriteSet ws isAcq K = .preserves)
    (hAcqSuccess : isAcq = true → outcome = .success) :
    ¬ permitsStore ws outcome K := by
  cases ws with
  | unknown => simp [classifyWriteSet] at hClass
  | noStore => simp [permitsStore]
  | noStoreOnSuccess =>
    cases isAcq with
    | false => simp [classifyWriteSet] at hClass
    | true =>
      have hs : outcome = .success := hAcqSuccess rfl
      simp [permitsStore, hs]
  | mayStore ks =>
    simp [classifyWriteSet] at hClass
    exact hClass

theorem may_store_K_permits_and_realises (ws : WriteSet) (isAcq : Bool) (x K : Nat)
    (outcome : CallOutcome)
    (hClass : classifyWriteSet ws isAcq K = .mayStoreK) :
    permitsStore ws outcome K ∧ after x [K] = K := by
  cases ws with
  | unknown => simp [classifyWriteSet] at hClass
  | noStore => simp [classifyWriteSet] at hClass
  | noStoreOnSuccess =>
    cases isAcq <;> simp [classifyWriteSet] at hClass
  | mayStore ks =>
    simp [classifyWriteSet] at hClass
    exact ⟨hClass, rfl⟩

theorem no_store_of_K_infeasible (x K : Nat) (stores : List Nat)
    (hFirst : x ≠ K) (hNoK : ∀ w ∈ stores, w ≠ K) :
    after x stores ≠ K := by
  induction stores generalizing x with
  | nil => exact hFirst
  | cons w ws ih =>
    apply ih w (hNoK w List.mem_cons_self)
    intro u hu
    exact hNoK u (List.mem_cons_of_mem w hu)

/-- The five-state path fact about `*F()` against `K`. -/
inductive Fact where
  | open
  | unequalClean
  | unequalUnproven
  | infeasible
  | refused
  deriving DecidableEq, Repr

/-- One CFG edge transition, bound to Rust `legacy_observation_leak::transition`. -/
def step (effect : NodeEffect) (observed : Option Bool) : Fact → Fact
  | .infeasible => .infeasible
  | .refused => .refused
  | f =>
    match effect, observed with
    | .mayStoreK, _ => .open
    | .unproven, none =>
      match f with
      | .unequalClean | .unequalUnproven => .unequalUnproven
      | .open => .open
      | .infeasible => .infeasible
      | .refused => .refused
    | .unproven, some true =>
      match f with
      | .unequalClean | .unequalUnproven => .refused
      | .open => .open
      | .infeasible => .infeasible
      | .refused => .refused
    | .unproven, some false => .unequalUnproven
    | .preserves, some true =>
      match f with
      | .unequalClean => .infeasible
      | .unequalUnproven => .refused
      | .open => .open
      | .infeasible => .infeasible
      | .refused => .refused
    | .preserves, some false => .unequalClean
    | .preserves, none => f

def factCode : Fact → Nat
  | .open => 0
  | .unequalClean => 1
  | .unequalUnproven => 2
  | .infeasible => 3
  | .refused => 4

def stepVectors : List Nat :=
  [0, 1, 2, 3, 4, 1, 1, 1, 3, 4, 0, 3, 4, 3, 4,
   0, 2, 2, 3, 4, 2, 2, 2, 3, 4, 0, 4, 4, 3, 4,
   0, 0, 0, 3, 4, 0, 0, 0, 3, 4, 0, 0, 0, 3, 4]

def evaluatedStepVectors : List Nat :=
  [NodeEffect.preserves, .unproven, .mayStoreK].flatMap fun e =>
  [none, some false, some true].flatMap fun o =>
  [Fact.open, .unequalClean, .unequalUnproven, .infeasible, .refused].map fun f =>
    factCode (step e o f)

theorem step_vectors_match : evaluatedStepVectors = stepVectors := by decide

theorem infeasible_is_kept (e : NodeEffect) (o : Option Bool) :
    step e o .infeasible = .infeasible := rfl

theorem refused_is_kept (e : NodeEffect) (o : Option Bool) :
    step e o .refused = .refused := rfl

theorem may_store_opens_fact (o : Option Bool) (f : Fact)
    (h1 : f ≠ .infeasible) (h2 : f ≠ .refused) :
    step .mayStoreK o f = .open := by
  cases f <;> simp_all [step]

theorem unproven_prevents_infeasible (o : Option Bool) (f : Fact)
    (h : f ≠ .infeasible) :
    step .unproven o f ≠ .infeasible := by
  cases f <;> rcases o with _ | _ | _ <;> simp_all [step]

theorem infeasible_needs_clean_unequal_then_equal (e : NodeEffect) (o : Option Bool) (f : Fact)
    (h : step e o f = .infeasible) :
    f = .infeasible ∨ (f = .unequalClean ∧ e = .preserves ∧ o = some true) := by
  cases f <;> cases e <;> rcases o with _ | _ | _ <;> simp_all [step]

/-- Three-way decision for one leak diagnostic under an observed pair `(F, K)`. -/
inductive Decision where
  | keep
  | refuse
  | discharge
  deriving DecidableEq, Repr

def decisionCode : Decision → Nat
  | .keep => 0
  | .refuse => 1
  | .discharge => 2

/-- The rule's decision over its four path facts, bound to Rust
    `legacy_observation_leak::decide`. -/
def decide (reaches guarded allInfeasible allContradicted : Bool) : Decision :=
  if !reaches || !guarded || !allContradicted then .keep
  else if allInfeasible then .discharge
  else .refuse

def decideVectors : List Nat :=
  [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2]

def evaluatedDecideVectors : List Nat :=
  [false, true].flatMap fun r =>
  [false, true].flatMap fun g =>
  [false, true].flatMap fun i =>
  [false, true].map fun c =>
    decisionCode (decide r g i c)

theorem decide_vectors_match : evaluatedDecideVectors = decideVectors := by decide

theorem discharge_needs_all_facts (r g i c : Bool)
    (h : decide r g i c = .discharge) :
    r = true ∧ g = true ∧ i = true ∧ c = true := by
  cases r <;> cases g <;> cases i <;> cases c <;> simp_all [decide]

theorem unproven_never_discharges (r g c : Bool) :
    decide r g false c ≠ .discharge := by
  cases r <;> cases g <;> cases c <;> simp [decide]

theorem unreached_is_kept (g i c : Bool) :
    decide false g i c = .keep := rfl

theorem unguarded_is_kept (r i c : Bool) :
    decide r false i c = .keep := by
  cases r <;> rfl

/-- The verdict order `Safe < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | unknown
  | violation
  deriving DecidableEq, Repr

/-- What one leak diagnostic contributes after `decide`. -/
def published : Decision → Verdict
  | .keep => .violation
  | .refuse => .unknown
  | .discharge => .safe

theorem refused_leak_is_unknown : published .refuse = .unknown := rfl

theorem kept_leak_is_unsafe : published .keep = .violation := rfl

theorem discharged_leak_is_safe : published .discharge = .safe := rfl

theorem only_discharge_is_safe (d : Decision) (h : published d = .safe) :
    d = .discharge := by
  cases d <;> simp_all [published]

end QCore.ErrnoWriteSet
