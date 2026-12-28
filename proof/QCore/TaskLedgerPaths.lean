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

import QCore.TaskLedger
import QCore.SourceTaskFailures

/-! Card TASK-TRACE-LEDGER-ACCEPTANCE: the ledger steps `check_task_module` takes
on a fragment program.

The checker follows every path of a function, each with its own ledger. For a
worker it opens a ledger that holds the parameter. For the entry it takes both
outcomes of an allocation and of a creation, and for a created child one path
per checked exit of its worker: `childSteps` replays that exit at the creation,
so the child is completed before its handle is bound. `Worker.paths` and
`entryPaths` are those paths for the programs of `QCore.SourceTaskFailures`, the
fragment with failure arms, creator writes and shared read loans.

`Admitted` says of a path that `QCore.TaskLedger` admits every step, that every
join collects the identities the checker recorded, and that nothing is
outstanding at the exit. `QCore.TaskLedgerAcceptance` proves it of every path of
an accepted program.

That `check_task_module` takes these paths is compared by
`task_ledger_paths.vectors.json`, without the queries `use` and `read`; that the
Rust ledger decides like `QCore.TaskLedger.step` by `task_ledger.vectors.json`.
Neither is proved. -/

namespace QCore.TaskLedgerPaths

open QCore.TaskLedger
open QCore.SourceTaskFailures (Finish Reply Worker Ret Code Program State Binding bind)
open QCore.TaskTraceFailures (tagWorkerErrorFailed tagRecoveryFailed)

/-! ## Paths -/

/-- One path of one function: its ledger steps, what the checker recorded that
each join hands back, and the resources that leave with the function's result. -/
structure Path where
  steps : List Step
  collected : List (List Nat)
  kept : List Nat
  deriving DecidableEq, Repr

def before (steps : List Step) (collected : List (List Nat)) (path : Path) : Path :=
  ⟨steps ++ path.steps, collected ++ path.collected, path.kept⟩

def prefixed (steps : List Step) (collected : List (List Nat)) :
    Option (List Path) → Option (List Path) :=
  Option.map (List.map (before steps collected))

/-- The paths of two alternatives; `none` when either has none. -/
def both : Option (List Path) → Option (List Path) → Option (List Path)
  | some a, some b => some (a ++ b)
  | _, _ => none

def gather : List (Option (List Path)) → Option (List Path)
  | [] => none
  | [paths] => paths
  | paths :: rest => both paths (gather rest)

/-! ## A worker's own check -/

/-- The finish of a worker that owns its parameter, resource 1. -/
def finishSteps : Finish → List Step
  | .keep => [.use 0 1]
  | .release => [.use 0 1, .drop 0 1]
  | .yield => [.read 0 1, .use 0 1, .drop 0 1]
  | .raise => [.use 0 1, .drop 0 1]
  | .surrender => [.use 0 1]

/-- The exit hands the parameter back. -/
def returns : Finish → Bool
  | .keep => true
  | .surrender => true
  | _ => false

def keptBy (finish : Finish) (resource : Nat) : List Nat :=
  if returns finish then [resource] else []

/-- A borrowed parameter has a number and no entry in the worker's ledger, so
only an attempted allocation takes steps. -/
def workerPaths : Worker → List Path
  | .leaf reads finish => [owning reads [] finish]
  | .attempt reads _ granted refused =>
      [owning reads scratch granted, owning reads [] refused]
  | .reader _ _ => [⟨[], [], []⟩]
  | .readerAttempt _ _ _ _ => [⟨scratch, [], []⟩, ⟨[], [], []⟩]
where
  /-- The worker's own Buffer, resource 2, allocated and dropped. -/
  scratch : List Step := [.acquire 0 2, .use 0 2, .drop 0 2]
  owning (reads : Nat) (middle : List Step) (finish : Finish) : Path :=
    ⟨.acquire 0 1 :: (List.replicate reads (.read 0 1) ++ (middle ++ finishSteps finish)), [],
      keptBy finish 1⟩

/-! ## The entry's check -/

/-- The exits a creation replays. An outcome that carries custody is taken from
the worker's actual exits; any other declared outcome is assumed possible. -/
def exits (worker : Worker) : List Finish :=
  if worker.tracked then
    if worker.finish false == worker.finish true then [worker.finish false]
    else [worker.finish false, worker.finish true]
  else (if worker.has .yield then .yield else .release) ::
    if worker.has .raise then [.raise] else []

def outcome (exit : Finish) (resource : Nat) : Outcome :=
  match exit with
  | .keep => .buffer resource
  | .release => .unit
  | .yield => .scalar 0
  | .raise => .error tagWorkerErrorFailed
  | .surrender => .errorWithBuffer tagRecoveryFailed resource

/-- One checked exit replayed in the creator's ledger, as child `id`. -/
def childSteps (borrows : Bool) (exit : Finish) (id resource : Nat) : List Step :=
  if borrows then [.complete id (outcome exit resource) []]
  else if returns exit then [.complete id (outcome exit resource) [resource]]
  else [.drop id resource, .complete id (outcome exit resource) []]

/-- What the checker knows of a source name. `held` is a bound error that still
owes its Buffer; `quiet` owes nothing. -/
inductive Slot where
  | quiet
  | owned (resource : Nat)
  | held (resource : Nat)
  | handle (id : Nat) (worker : Worker) (resource share : Nat) (exit : Finish)
  deriving DecidableEq, Repr

def assign (env : Nat → Slot) (x : Nat) (slot : Slot) : Nat → Slot :=
  fun y => if y = x then slot else env y

/-- What a join of this exit binds, in its `Ok` or its `Err` arm. -/
def result (exit : Finish) (resource : Nat) : Slot :=
  match exit with
  | .keep => .owned resource
  | .surrender => .held resource
  | _ => .quiet

/-- The checker also follows the `Err` arm of a normal exit, unless the exit
carries a Buffer or the declared error row does. -/
def alsoFails (worker : Worker) (exit : Finish) : Bool :=
  !exit.fails && !returns exit && !worker.has .surrender

/-- An `Err` arm that only raises. -/
def leaves (scope : Nat) : Option (List Path) := some [⟨[.exitScope 0 scope], [], []⟩]

/-- The paths from a point of the entry's body, in the order the checker reaches
their exits. `next` is its identity counter, shared by resources and creations.
`none` is a program the checker cannot follow. -/
def paths (workers : List Worker) (scope : Nat) (env : Nat → Slot) (next : Nat) :
    Code → Option (List Path)
  | .ret _ => leaves scope
  | .read y x rest =>
      match env x with
      | .owned r =>
          prefixed [.read 0 r] [] (paths workers scope (assign env y .quiet) next rest)
      | _ => none
  | .write y x _ rest =>
      match env x with
      | .owned r => prefixed [.use 0 r] [] (paths workers scope (assign env y .quiet) next rest)
      | _ => none
  | .drop x rest =>
      match env x with
      | .owned r =>
          prefixed [.use 0 r, .drop 0 r] [] (paths workers scope (assign env x .quiet) next rest)
      | _ => none
  | .take y e rest =>
      match env e with
      | .held r => paths workers scope (assign (assign env e .quiet) y (.owned r)) next rest
      | _ => none
  | .alloc x _ e failed rest =>
      both
        (prefixed [.acquire 0 next] []
          (paths workers scope (assign env x (.owned next)) (next + 1) rest))
        (paths workers scope (assign env e .quiet) next failed)
  | .spawn h worker x e failed rest =>
      match workers[worker]?, env x with
      | some code, .owned r =>
          prefixed [.use 0 r, .reserve 0 scope next [r] [] []] []
            (both
              (gather ((exits code).reverse.map fun exit =>
                prefixed (.commit 0 next next next :: childSteps false exit next r) []
                  (paths workers scope
                    (assign (assign env x .quiet) h (.handle next code r 0 exit)) (next + 1) rest)))
              (prefixed [.rollback 0 next] []
                (paths workers scope (assign env e .quiet) (next + 1) failed)))
      | _, _ => none
  | .share h worker x share e failed rest =>
      match workers[worker]?, env x with
      | some code, .owned r =>
          prefixed [.reserve 0 scope next [] [(r, share)] []] []
            (both
              (gather ((exits code).reverse.map fun exit =>
                prefixed (.commit 0 next next next :: childSteps true exit next r) []
                  (paths workers scope
                    (assign env h (.handle next code r share exit)) (next + 1) rest)))
              (prefixed [.rollback 0 next] []
                (paths workers scope (assign env e .quiet) (next + 1) failed)))
      | _, _ => none
  | .join y h rest =>
      match env h with
      | .handle id code r _ exit =>
          prefixed [.join 0 id] [keptBy exit r]
            (if exit.fails then leaves scope
            else
              let ok := paths workers scope (assign (assign env h .quiet) y (result exit r)) next rest
              if code.has .raise && alsoFails code exit then both ok (leaves scope) else ok)
      | _ => none
  | .collect y h e failed rest =>
      match env h with
      | .handle id code r _ exit =>
          prefixed [.join 0 id] [keptBy exit r]
            (if exit.fails then
              paths workers scope (assign (assign env h .quiet) e (result exit r)) next failed
            else
              let ok := paths workers scope (assign (assign env h .quiet) y (result exit r)) next rest
              if alsoFails code exit then
                both ok (paths workers scope (assign (assign env h .quiet) e .quiet) next failed)
              else ok)
      | _ => none

/-- The entry's paths. The one thread scope is open over the whole body. -/
def entryPaths (program : Program) (scope : Nat) : Option (List Path) :=
  prefixed [.enterScope 0 scope] []
    (paths program.workers scope (fun _ => .quiet) 1 program.body)

/-- The function is admitted on this path and leaves nothing behind. -/
def Admitted (l : Ledger) (path : Path) : Prop :=
  ∃ last capsules, replay l path.steps = .ok (last, capsules) ∧
    capsules.map (·.resources) = path.collected ∧ last.settled path.kept = true

/-! ## The decision the shared vectors compare -/

/-- The two authority queries change nothing, and the Rust ledger does not
record them. -/
def changes : Step → Bool
  | .use _ _ => false
  | .read _ _ => false
  | _ => true

def Path.changing (path : Path) : Path := { path with steps := path.steps.filter changes }

inductive Decision where
  | refused
  /-- Every worker's paths, then the entry's, without the authority queries. -/
  | paths (workers : List (List Path)) (entry : List Path)
  deriving DecidableEq, Repr

structure Case where
  workers : List Worker
  body : Code
  deriving DecidableEq, Repr

/-- The entry's scope is numbered 0. -/
def decideCase (row : Case) : Decision :=
  let program : Program := ⟨row.workers, row.body⟩
  if program.accepted then
    match entryPaths program 0 with
    | none => .refused
    | some found =>
        .paths (program.workers.map fun worker => (workerPaths worker).map Path.changing)
          (found.map Path.changing)
  else .refused

end QCore.TaskLedgerPaths
