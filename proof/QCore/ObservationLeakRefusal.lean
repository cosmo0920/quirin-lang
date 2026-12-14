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
# A leak resting on two uncorrelated scalar observations (card CB-5, gateway rule 5h)

Rule 5h's scalar accessor route (`QCore.ScalarAccessorCondition`) observes
`*F() == K` / `*F() != K` without refining either successor, so two
observations of one object (`errno`) are explored independently. A leak
reported on a path that takes `!= K` before the acquisition and `== K` after
it is feasible only if something between the reads stores `K`; no contract in
force states such a store. The gateway (`legacy_observation_leak.rs`)
publishes such a leak as a refusal.

The module proves:

1. **The semantic core**: with the object's value carried from the first read
   through a list of stores to the second, the two reads disagree only if `K`
   is among the stores (`disagreement_needs_a_store_of_K`), and with no store
   they always agree (`no_store_no_disagreement`); one store of `K` realises
   the path (`one_store_of_K_realises_the_path`), so it is not infeasible
   either.
2. **The transition**: a contradiction arises only from an `== K` edge taken
   after a `!= K` fact with no other reference in between
   (`a_contradiction_needs_unequal_then_equal`), is kept
   (`a_contradiction_is_kept`), and any other reference opens the fact
   (`a_reference_opens_the_fact`). The table is bound to Rust
   (`stepVectors`).
3. **Fail-closed publication**: a refused leak is `Unknown`, an unrefused one
   stays `Unsafe`, neither is `Safe`, and a function joined with one is never
   `Safe` (`a_leak_is_never_safe`, `refusal_keeps_the_function_off_safe`);
   the refusal needs every fact (`refusal_needs_every_fact`, `vectors`).

## What this is not

A model of the CFG, of the Clang reading or of the work list: that the
CFG's paths are C's, and that the recorded observation is the source
comparison, are the gateway's (trust boundary 28). Which calls store into
`errno` is not modelled at all (`CUSTODY-BREAKAGE-ERRNO-WRITE-SET`).
-/

namespace QCore.ObservationLeakRefusal

/-- The value the second read sees: the initial value, overwritten by each
    store in order. -/
def after (initial : Nat) : List Nat → Nat
  | [] => initial
  | w :: ws => after w ws

theorem no_store_no_disagreement (x : Nat) : after x [] = x := rfl

theorem disagreement_needs_a_store_of_K (x K : Nat) (ws : List Nat)
    (first : x ≠ K) (second : after x ws = K) : K ∈ ws := by
  induction ws generalizing x with
  | nil => exact absurd second first
  | cons w ws ih =>
    by_cases h : w = K
    · subst h; exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (ih w h second)

theorem one_store_of_K_realises_the_path (x K : Nat) :
    after x [K] = K := rfl

/-- The must fact a path carries about `*F()` against `K`. -/
inductive Fact where
  | open
  | unequal
  | contradicted
  deriving DecidableEq, Repr

/-- One edge. `observed` is `some true` on an `== K` edge, `some false` on a
    `!= K` edge, `none` off any observation of the pair. -/
def step (touches : Bool) (observed : Option Bool) : Fact → Fact
  | .contradicted => .contradicted
  | f =>
    if touches then .open
    else match observed with
      | some true => if f = .unequal then .contradicted else .open
      | some false => .unequal
      | none => f

def code : Fact → Nat
  | .open => 0
  | .unequal => 1
  | .contradicted => 2

def stepVectors : List Nat := [0, 1, 2, 1, 1, 2, 0, 2, 2, 0, 0, 2, 0, 0, 2, 0, 0, 2]

def evaluatedStepVectors : List Nat :=
  [false, true].flatMap fun t =>
  [none, some false, some true].flatMap fun o =>
  [Fact.open, Fact.unequal, Fact.contradicted].map fun f => code (step t o f)

theorem step_vectors_match : evaluatedStepVectors = stepVectors := by decide

theorem a_contradiction_is_kept (t : Bool) (o : Option Bool) :
    step t o .contradicted = .contradicted := rfl

theorem a_reference_opens_the_fact (o : Option Bool) (f : Fact)
    (h : f ≠ .contradicted) : step true o f = .open := by
  cases f <;> simp_all [step]

theorem a_contradiction_needs_unequal_then_equal (t : Bool) (o : Option Bool) (f : Fact)
    (h : step t o f = .contradicted) :
    f = .contradicted ∨ (f = .unequal ∧ t = false ∧ o = some true) := by
  cases f <;> cases t <;> rcases o with _ | _ | _ <;> simp_all [step]

/-- The rule's decision over its three facts. -/
def refuses (reaches guarded reobserved : Bool) : Bool :=
  reaches && guarded && reobserved

def vectors : List Bool := [false, false, false, false, false, false, false, true]

def evaluatedVectors : List Bool :=
  [false, true].flatMap fun a => [false, true].flatMap fun b =>
  [false, true].map fun c => refuses a b c

theorem vectors_match : evaluatedVectors = vectors := by decide

theorem refusal_needs_every_fact (a b c : Bool) (h : refuses a b c = true) :
    a = true ∧ b = true ∧ c = true := by
  simpa [refuses, Bool.and_eq_true, and_assoc] using h

theorem an_unreached_leak_is_kept (b c : Bool) : refuses false b c = false := rfl

/-- The verdict order `Safe < Unknown < Unsafe` (`Pending` plays no part). -/
inductive Verdict where
  | safe
  | unknown
  /-- `Unsafe` (a Lean keyword, so spelled by what it publishes). -/
  | violation
  deriving DecidableEq, Repr

def rank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .violation => 2

def join (a b : Verdict) : Verdict := if rank a ≤ rank b then b else a

/-- What one leak diagnostic contributes. -/
def published (refused : Bool) : Verdict := if refused then .unknown else .violation

theorem a_leak_is_never_safe (r : Bool) : published r ≠ .safe := by
  cases r <;> simp [published]

theorem a_refused_leak_is_unknown : published true = .unknown := rfl

theorem an_unrefused_leak_stays_unsafe (a b c : Bool) (h : refuses a b c = false) :
    published (refuses a b c) = .violation := by
  simp [published, h]

theorem refusal_keeps_the_function_off_safe (v : Verdict) (r : Bool) :
    join v (published r) ≠ .safe := by
  cases v <;> cases r <;> decide

end QCore.ObservationLeakRefusal
