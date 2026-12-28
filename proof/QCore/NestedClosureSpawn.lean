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

import QCore.Closures

/-!
# A leaf closure spawned by a named nested worker

Card `CONF-NESTED-WORKERS-CLOSURE-SPAWN`. On a route that admits nested workers
(`ScopedNestedTasksV1` and the composed std-io route) a **named** worker may
spawn a closure, as the entry may. The closure is still a leaf: it spawns
nothing. `QCore.Closures` states what one closure's capture list decides at its
spawn site, for any captured kinds. This module states what the spawning
function adds.

* **Who may spawn** (`spawnedWorkerMaySpawn`, bound to
  `qcore_frontend::source_tasks::spawned_worker_may_spawn` and, over whole
  chains of workers, to the source route by `nested_closure_spawn.vectors.json`).
* **When a closure's parameters are decided.** The task route decides them while
  it lowers the function the spawn stands in, which needs that function's own
  parameters first. Under the rule every such function is named, so one pass over
  the functions decides every spawned closure
  (`leafClosuresAreDecidedInOnePass`), from its own site alone
  (`aClosuresParametersAreItsOwnSites`). A closure no lowered function spawns is
  decided by no number of passes (`aClosureWithNoSiteIsNeverDecided`); the route
  refuses such a module.
* **What a nested site can capture that the entry's cannot.** The entry has no
  parameters, so a loan, a lease or a cell borrow is first captured here. No
  closure mode hands one on (`aWorkersBorrowIsNotHandedOn`). The route's type
  check asks first, so the reason it prints is a type mismatch, not the
  judgment's.
* **The lift changes no task IR**, whoever spawns: a module whose closures are
  replaced by hand-written workers that check lowers to the same IR
  (`everySpawnLowersAsItsTwin`, `aRefusedSpawnRefusesEveryTwin`).

These are statements about transcriptions of the Rust in
`crates/qcore-frontend/src/source_tasks.rs`. They say nothing about the emitted
C or a native schedule; `compiler/tests/nested_task_workers/closures.rs` compares
those.
-/

namespace QCore.NestedClosureSpawn

open QCore.Transferability QCore.Closures

/-! ## Who may spawn -/

/-- Whether a spawned worker may itself spawn: on a route that admits nested
workers, and only as a named worker. -/
def spawnedWorkerMaySpawn (nestedRoute closure : Bool) : Bool := nestedRoute && !closure

theorem spawnedWorkerMaySpawn_iff (nestedRoute closure : Bool) :
    spawnedWorkerMaySpawn nestedRoute closure = true ↔ nestedRoute = true ∧ closure = false := by
  cases nestedRoute <;> cases closure <;> simp [spawnedWorkerMaySpawn]

/-- A closure spawns nothing, on any route. -/
theorem aClosureNeverSpawns (nestedRoute : Bool) :
    spawnedWorkerMaySpawn nestedRoute true = false := by
  cases nestedRoute <;> rfl

/-- How a worker is written. -/
inductive Spelling where
  | named
  | closure
  deriving DecidableEq, Repr

/-- A chain of workers, each spawned by the one before it and the first by the
entry: every worker but the last spawns, so every worker but the last is asked. -/
def chainAdmitted (nestedRoute : Bool) : List Spelling → Bool
  | [] => true
  | [_] => true
  | worker :: next :: rest =>
    spawnedWorkerMaySpawn nestedRoute (worker == .closure) &&
      chainAdmitted nestedRoute (next :: rest)

/-- **A closure is admitted at the end of a chain and nowhere else.** -/
theorem chainAdmitted_iff (workers : List Spelling) :
    chainAdmitted true workers = true ↔ ∀ worker ∈ workers.dropLast, worker = .named := by
  induction workers with
  | nil => simp [chainAdmitted]
  | cons worker tail ih =>
    cases tail with
    | nil => simp [chainAdmitted]
    | cons next rest =>
      cases worker <;>
        simp_all [chainAdmitted, spawnedWorkerMaySpawn]

/-- On a route that keeps the leaf rule only the entry spawns. -/
theorem theLeafRuleAdmitsOneWorker (workers : List Spelling) :
    chainAdmitted false workers = true ↔ workers.length ≤ 1 := by
  match workers with
  | [] => simp [chainAdmitted]
  | [_] => simp [chainAdmitted]
  | _ :: _ :: _ => simp [chainAdmitted, spawnedWorkerMaySpawn]

/-! ## When a closure's parameters are decided -/

/-- One spawn of a closure: the function it stands in, the closure's hidden
worker, and the captures with the kinds their places have there. -/
structure Site where
  creator : Nat
  worker : Nat
  captures : List Capture

/-- A module as the discovery reads it. -/
structure Module where
  isClosure : Nat → Bool
  sites : List Site

/-- The functions whose parameters are known after `n` passes. A named
function's are written. A closure's are known once a function that spawns it has
been lowered, which needs that function's own. -/
def decidedAfter (m : Module) : Nat → Nat → Bool
  | 0, function => !m.isClosure function
  | n + 1, function =>
    decidedAfter m n function ||
      m.sites.any (fun site => site.worker == function && decidedAfter m n site.creator)

/-- What the route asks of every closure that spawns. -/
def Admitted (nestedRoute : Bool) (m : Module) : Prop :=
  ∀ site ∈ m.sites, m.isClosure site.creator = true →
    spawnedWorkerMaySpawn nestedRoute (m.isClosure site.creator) = true

/-- Every closure's spawn site stands in a named function. -/
theorem everySiteStandsInANamedFunction {nestedRoute : Bool} {m : Module}
    (admitted : Admitted nestedRoute m) : ∀ site ∈ m.sites, m.isClosure site.creator = false := by
  intro site member
  cases closure : m.isClosure site.creator with
  | false => rfl
  | true =>
    have asked := admitted site member closure
    rw [closure, aClosureNeverSpawns] at asked
    cases asked

/-- **One pass decides every spawned closure** of an admitted module, whichever
named functions spawn them. -/
theorem leafClosuresAreDecidedInOnePass {nestedRoute : Bool} {m : Module}
    (admitted : Admitted nestedRoute m) : ∀ site ∈ m.sites, decidedAfter m 1 site.worker = true := by
  intro site member
  have named := everySiteStandsInANamedFunction admitted site member
  simp only [decidedAfter, Bool.or_eq_true, List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
  exact Or.inr ⟨site, member, rfl, by simp [named]⟩

/-- **A closure whose site is never lowered is never decided**, however many
passes run: the module is refused, not lowered with a guessed parameter list. -/
theorem aClosureWithNoSiteIsNeverDecided {m : Module} {worker : Nat}
    (closure : m.isClosure worker = true) (unspawned : ∀ site ∈ m.sites, site.worker ≠ worker)
    (n : Nat) : decidedAfter m n worker = false := by
  induction n with
  | zero => simp [decidedAfter, closure]
  | succ n ih =>
    simp only [decidedAfter, ih, Bool.false_or, List.any_eq_false, Bool.and_eq_true, beq_iff_eq,
      not_and]
    intro site member same
    exact absurd same (unspawned site member)

/-- The rule is what makes one pass enough: a closure (2) spawned by a closure
(1) of the entry (0) is decided by the second pass only, and is not admitted. -/
def closureInClosure : Module where
  isClosure := fun function => function != 0
  sites := [⟨0, 1, []⟩, ⟨1, 2, []⟩]

theorem aClosureInAClosureNeedsASecondPass :
    decidedAfter closureInClosure 1 2 = false ∧ decidedAfter closureInClosure 2 2 = true ∧
      ¬ Admitted true closureInClosure := by
  refine ⟨by decide, by decide, ?_⟩
  intro admitted
  have asked := admitted ⟨1, 2, []⟩ (by simp [closureInClosure]) (by decide)
  exact absurd asked (by decide)

/-- The parameters the discovery gives a closure. -/
def parametersOf (sites : List Site) (worker : Nat) : Option (List Crossing) :=
  (sites.find? (fun site => site.worker == worker)).map (fun site => discover site.captures)

/-- **Decided at that site.** A closure is written at one spawn, so no two sites
name one worker; its parameters are then its own site's captures, whatever other
functions capture under the same names. -/
theorem aClosuresParametersAreItsOwnSites (sites : List Site)
    (distinct : sites.Pairwise (fun a b => a.worker ≠ b.worker)) :
    ∀ site ∈ sites, parametersOf sites site.worker = some (discover site.captures) := by
  induction sites with
  | nil => intro site member; cases member
  | cons first rest ih =>
    intro site member
    rw [List.pairwise_cons] at distinct
    cases List.mem_cons.1 member with
    | inl same => subst same; simp [parametersOf]
    | inr later =>
      have other : (first.worker == site.worker) = false := by
        simpa using distinct.1 site later
      have tail := ih distinct.2 site later
      simpa [parametersOf, List.find?_cons, other] using tail

/-! ## What a nested site can capture that the entry's cannot -/

/-- **A worker's borrow is not handed on.** A read loan, a write lease and a cell
borrow are kinds only a worker's parameter has. A closure that captures one is
refused in every mode, against the parameter it would bind and any other. -/
theorem aWorkersBorrowIsNotHandedOn :
    ∀ k ∈ [Kind.readLoan, .writeLease, .stackBorrow], ∀ m ∈ closureModes, ∀ q ∈ allKinds,
      admitsCapture k m q = none := by
  decide

/-! ## The lift changes no task IR -/

/-- One spawn of a worker by any function, with the worker's body. -/
structure Spawn (Body : Type) where
  creator : Nat
  captures : List Capture
  body : Body

/-- Lower every spawn against the parameters `parameters` gives its worker; one
refusal refuses the module. -/
def lowerSpawns {Body IR : Type} (lowerBody : List Crossing → Body → IR)
    (parameters : Spawn Body → List Crossing) :
    List (Spawn Body) → Option (List (Nat × List Transfer × IR))
  | [] => some []
  | spawn :: rest =>
    match lowerModule lowerBody spawn.captures (parameters spawn) spawn.body,
        lowerSpawns lowerBody parameters rest with
    | some lowered, some others => some ((spawn.creator, lowered) :: others)
    | _, _ => none

/-- The closures' own parameters. -/
def lifted {Body : Type} (spawn : Spawn Body) : List Crossing := discover spawn.captures

/-- **A module of closures lowers as its twin does**, at any creators: when the
hand-written workers check, the closures give the same IR spawn by spawn. -/
theorem everySpawnLowersAsItsTwin {Body IR : Type} (lowerBody : List Crossing → Body → IR)
    (twin : Spawn Body → List Crossing) (spawns : List (Spawn Body))
    (modes : ∀ spawn ∈ spawns, ClosureModes spawn.captures)
    (nominal : ∀ spawn ∈ spawns, Nominal spawn.captures (twin spawn))
    (r : List (Nat × List Transfer × IR)) (checked : lowerSpawns lowerBody twin spawns = some r) :
    lowerSpawns lowerBody lifted spawns = some r := by
  induction spawns generalizing r with
  | nil => simpa [lowerSpawns] using checked
  | cons spawn rest ih =>
    simp only [lowerSpawns] at checked ⊢
    cases head : lowerModule lowerBody spawn.captures (twin spawn) spawn.body with
    | none => simp [head] at checked
    | some lowered =>
      cases tail : lowerSpawns lowerBody twin rest with
      | none => simp [head, tail] at checked
      | some others =>
        have first := desugaringPreservesTheTaskIR lowerBody spawn.captures (twin spawn) spawn.body
          lowered (modes spawn (List.mem_cons_self ..)) (nominal spawn (List.mem_cons_self ..)) head
        have later := ih (fun s h => modes s (List.mem_cons_of_mem _ h))
          (fun s h => nominal s (List.mem_cons_of_mem _ h)) others tail
        simpa [lifted, first, later, head, tail] using checked

/-- A module of closures that is refused is refused for every twin. -/
theorem aRefusedSpawnRefusesEveryTwin {Body IR : Type} (lowerBody : List Crossing → Body → IR)
    (twin : Spawn Body → List Crossing) (spawns : List (Spawn Body))
    (modes : ∀ spawn ∈ spawns, ClosureModes spawn.captures)
    (nominal : ∀ spawn ∈ spawns, Nominal spawn.captures (twin spawn))
    (refused : lowerSpawns lowerBody lifted spawns = none) :
    lowerSpawns lowerBody twin spawns = none := by
  cases checked : lowerSpawns lowerBody twin spawns with
  | none => rfl
  | some r =>
    rw [everySpawnLowersAsItsTwin lowerBody twin spawns modes nominal r checked] at refused
    cases refused

end QCore.NestedClosureSpawn
