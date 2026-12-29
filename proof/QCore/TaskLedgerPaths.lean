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
`task_ledger_paths.vectors.json`; that the Rust ledger decides like
`QCore.TaskLedger.step` by `task_ledger.vectors.json`. Neither is proved. -/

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

inductive Decision where
  | refused
  /-- Every worker's paths, then the entry's. -/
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
    | some found => .paths (program.workers.map workerPaths) found
  else .refused

/-! ## Beyond the straight-line fragment (Card TASK-LEDGER-PATHS-BEYOND-FRAGMENT)

Extends ledger-acceptance correspondence beyond `QCore.SourceTaskFailures` to
programs with:
* range write leases (`lease`, disjoint ranges, up to `maxWriters = 2`,
  exclusive from read loans and whole-Buffer access);
* record outcomes (`Outcome.record` carrying scalar, moved-parameter, and
  worker-allocated `Buffer` leaves, unpacked on `join`);
* nested scopes (`enterScope` / `exitScope` stack in the entry, and optional
  worker-local nested scopes);
* failed joins (`joinOrFail` emitting a `failJoin` path whose handle remains
  unconsumed and failed, keeping its scope busy and unclosable);
* worker-allocated `Buffer`s returned directly, in an error, or inside a record. -/

namespace Beyond

open QCore.TaskLedger
open QCore.ScopedTasks (Custodian)

/-! ### Extended program syntax -/

/-- How a worker receives its parameter. -/
inductive ParamMode where
  | owned
  | readLoan
  | writeLease
  deriving DecidableEq, Repr

/-- One leaf of a worker's record outcome. -/
inductive LeafSpec where
  | scalar (value : Int)
  | paramBuffer
  | freshBuffer
  deriving DecidableEq, Repr

/-- The shape of a worker's completion outcome. -/
inductive OutcomeSpec where
  | unit
  | scalar (value : Int)
  | paramBuffer
  | freshBuffer
  | error (label : Nat)
  | errorWithParam (label : Nat)
  | errorWithFresh (label : Nat)
  | record (leaves : List LeafSpec)
  deriving DecidableEq, Repr

/-- A worker in the extended fragment. -/
structure WorkerSpec where
  mode : ParamMode
  nestedScope : Bool
  scratch : Bool
  result : OutcomeSpec
  deriving DecidableEq, Repr

/-- Entry body in the extended fragment. -/
inductive ExtCode where
  | ret
  | alloc (x : Nat) (failed rest : ExtCode)
  | read (x : Nat) (rest : ExtCode)
  | write (x : Nat) (rest : ExtCode)
  | drop (x : Nat) (rest : ExtCode)
  | enterScope (rest : ExtCode)
  | exitScope (rest : ExtCode)
  | spawn (h worker x : Nat) (failed rest : ExtCode)
  | share (h worker x share : Nat) (failed rest : ExtCode)
  | lease (h worker x low high : Nat) (failed rest : ExtCode)
  | join (ys : List Nat) (h : Nat) (rest : ExtCode)
  | joinOrFail (ys : List Nat) (h : Nat) (rest : ExtCode)
  deriving DecidableEq, Repr

structure ExtProgram where
  workers : List WorkerSpec
  body : ExtCode
  deriving DecidableEq, Repr

/-! ### Worker outcomes and instantiation -/

def OutcomeSpec.wellFormed (mode : ParamMode) : OutcomeSpec → Bool
  | .unit => true
  | .scalar _ => true
  | .paramBuffer => mode == .owned
  | .freshBuffer => true
  | .error label => label != 0
  | .errorWithParam label => mode == .owned && label != 0
  | .errorWithFresh label => label != 0
  | .record leaves =>
      if mode == .owned then decide (leaves.count .paramBuffer ≤ 1)
      else decide (leaves.count .paramBuffer = 0)

def WorkerSpec.wellFormed (w : WorkerSpec) : Bool := w.result.wellFormed w.mode

def OutcomeSpec.usesParam : OutcomeSpec → Bool
  | .paramBuffer => true
  | .errorWithParam _ => true
  | .record leaves => leaves.contains .paramBuffer
  | _ => false

def OutcomeSpec.freshCount : OutcomeSpec → Nat
  | .freshBuffer => 1
  | .errorWithFresh _ => 1
  | .record leaves => leaves.count .freshBuffer
  | _ => 0

def instantiateLeaves (paramRes : Nat) : List LeafSpec → Nat → List Leaf × List Nat
  | [], _ => ([], [])
  | .scalar v :: rest, k =>
      let (ls, rs) := instantiateLeaves paramRes rest k
      (.scalar v :: ls, rs)
  | .paramBuffer :: rest, k =>
      let (ls, rs) := instantiateLeaves paramRes rest k
      (.buffer paramRes :: ls, paramRes :: rs)
  | .freshBuffer :: rest, k =>
      let (ls, rs) := instantiateLeaves paramRes rest (k + 1)
      (.buffer k :: ls, k :: rs)

def OutcomeSpec.instantiate (spec : OutcomeSpec) (paramRes freshBase : Nat) :
    Outcome × List Nat :=
  match spec with
  | .unit => (.unit, [])
  | .scalar v => (.scalar v, [])
  | .paramBuffer => (.buffer paramRes, [paramRes])
  | .freshBuffer => (.buffer freshBase, [freshBase])
  | .error label => (.error label, [])
  | .errorWithParam label => (.errorWithBuffer label paramRes, [paramRes])
  | .errorWithFresh label => (.errorWithBuffer label freshBase, [freshBase])
  | .record leaves =>
      let (ls, rs) := instantiateLeaves paramRes leaves freshBase
      (.record ls, rs)

def acquireAll (task : Nat) (rs : List Nat) : List Step :=
  rs.map (.acquire task ·)

/-- A worker's own check path.
Task 0 starts with `TaskLedger.initial`; an owned parameter is resource 1, an
optional worker-local nested scope is scope 1, an optional scratch Buffer is
resource 2, and worker-allocated returned Buffers start at resource 3. -/
def extWorkerPath (w : WorkerSpec) : Path :=
  let freshIds := List.range' 3 w.result.freshCount
  let (_, kept) := w.result.instantiate 1 3
  let paramStep : List Step := if w.mode == .owned then [.acquire 0 1] else []
  let scopeSteps : List Step := if w.nestedScope then [.enterScope 0 1, .exitScope 0 1] else []
  let scratchSteps : List Step := if w.scratch then [.acquire 0 2, .use 0 2, .drop 0 2] else []
  let freshSteps : List Step := acquireAll 0 freshIds
  let dropParam : List Step :=
    if w.mode == .owned && !w.result.usesParam then [.use 0 1, .drop 0 1] else []
  ⟨paramStep ++ scopeSteps ++ scratchSteps ++ freshSteps ++ dropParam, [], kept⟩

/-! ### Child replay in the creator's ledger -/

/-- How many fresh identities a creation consumes:
1 for reservation/child/handle, plus optional child scope, plus optional
scratch Buffer, plus `freshCount` worker-allocated returned Buffers. -/
def childSpan (w : WorkerSpec) : Nat :=
  1 + (if w.nestedScope then 1 else 0) + (if w.scratch then 1 else 0) + w.result.freshCount

def childFreshBase (w : WorkerSpec) (id : Nat) : Nat :=
  id + 1 + (if w.nestedScope then 1 else 0) + (if w.scratch then 1 else 0)

def extChildSteps (w : WorkerSpec) (id paramRes : Nat) : List Step :=
  let scopeId := id + 1
  let scratchId := id + 1 + (if w.nestedScope then 1 else 0)
  let freshBase := childFreshBase w id
  let freshIds := List.range' freshBase w.result.freshCount
  let (out, returned) := w.result.instantiate paramRes freshBase
  let scopeSteps : List Step :=
    if w.nestedScope then [.enterScope id scopeId, .exitScope id scopeId] else []
  let scratchSteps : List Step :=
    if w.scratch then [.acquire id scratchId, .drop id scratchId] else []
  let freshSteps : List Step := acquireAll id freshIds
  let dropParam : List Step :=
    if w.mode == .owned && !w.result.usesParam then [.drop id paramRes] else []
  scopeSteps ++ scratchSteps ++ freshSteps ++ dropParam ++ [.complete id out returned]

/-! ### Static slots, acceptance, and extended paths -/

inductive ExtSlot where
  | quiet
  | owned (resource : Nat)
  | handle (id scope : Nat) (mode : ParamMode) (paramRes share : Nat)
      (range : Range) (returned : List Nat) (outcome : Outcome)
  deriving DecidableEq, Repr

def extAssign (env : Nat → ExtSlot) (x : Nat) (slot : ExtSlot) : Nat → ExtSlot :=
  fun y => if y = x then slot else env y

def extAssignMany (env : Nat → ExtSlot) : List (Nat × Nat) → Nat → ExtSlot
  | [] => env
  | (y, r) :: rest => extAssignMany (extAssign env y (.owned r)) rest

def ExtSlot.loan (r : Nat) : ExtSlot → Option (Holder × Nat)
  | .handle id _ .readLoan target share _ _ _ =>
      if target = r then some (.borrower id, share) else none
  | _ => none

def ExtSlot.lease (r : Nat) : ExtSlot → Option (Holder × Range)
  | .handle id _ .writeLease target _ range _ _ =>
      if target = r then some (.borrower id, range) else none
  | _ => none

def ExtSlot.carries : ExtSlot → List Nat
  | .quiet => []
  | .owned r => [r]
  | .handle _ _ _ _ _ _ returned _ => returned

def ExtSlot.child : ExtSlot → Option Nat
  | .handle id _ _ _ _ _ _ _ => some id
  | _ => none

def ExtSlot.inScope (s : Nat) : ExtSlot → Bool
  | .handle _ hScope _ _ _ _ _ _ => hScope == s
  | _ => false

def extLoans (names : List Nat) (env : Nat → ExtSlot) (r : Nat) : List (Holder × Nat) :=
  names.filterMap fun x => (env x).loan r

def extLeases (names : List Nat) (env : Nat → ExtSlot) (r : Nat) : List (Holder × Range) :=
  names.filterMap fun x => (env x).lease r

def scopeHasHandle (names : List Nat) (env : Nat → ExtSlot) (s : Nat) : Bool :=
  names.any fun x => (env x).inScope s

def allQuiet (names : List Nat) (env : Nat → ExtSlot) : Bool :=
  names.all fun x => env x == .quiet

def listNodup : List Nat → Bool
  | [] => true
  | x :: rest => !rest.contains x && listNodup rest

/-- Static acceptance predicate for `ExtCode`. Checks variable freshness,
ownership, read-loan limits, disjoint write-lease limits, loan/lease mutual
exclusion, scope nesting, and record-unpacking arity without touching `Ledger`. -/
def extAccepts (workers : List WorkerSpec) (names : List Nat) (env : Nat → ExtSlot)
    (scopes : List Nat) (next : Nat) : ExtCode → Bool
  | .ret => scopes.length == 1 && allQuiet names env
  | .alloc x failed rest =>
      !names.contains x &&
        extAccepts workers names env scopes next failed &&
        extAccepts workers (x :: names) (extAssign env x (.owned next)) scopes (next + 1) rest
  | .read x rest =>
      match env x with
      | .owned r => (extLeases names env r).isEmpty && extAccepts workers names env scopes next rest
      | _ => false
  | .write x rest =>
      match env x with
      | .owned r =>
          (extLoans names env r).isEmpty && (extLeases names env r).isEmpty &&
            extAccepts workers names env scopes next rest
      | _ => false
  | .drop x rest =>
      match env x with
      | .owned r =>
          (extLoans names env r).isEmpty && (extLeases names env r).isEmpty &&
            extAccepts workers names (extAssign env x .quiet) scopes next rest
      | _ => false
  | .enterScope rest =>
      extAccepts workers names env (next :: scopes) (next + 1) rest
  | .exitScope rest =>
      match scopes with
      | s :: s' :: tail =>
          !scopeHasHandle names env s &&
            extAccepts workers names env (s' :: tail) next rest
      | _ => false
  | .spawn h worker x failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          !names.contains h && w.mode == .owned &&
            (extLoans names env r).isEmpty && (extLeases names env r).isEmpty &&
            extAccepts workers names env scopes (next + 1) failed &&
            let (out, ret) := w.result.instantiate r (childFreshBase w next)
            extAccepts workers (h :: names)
              (extAssign (extAssign env x .quiet) h
                (.handle next s .owned r 0 ⟨0, 0⟩ ret out))
              scopes (next + childSpan w) rest
      | _, _, _ => false
  | .share h worker x share failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          let curLoans := extLoans names env r
          !names.contains h && w.mode == .readLoan &&
            (extLeases names env r).isEmpty &&
            decide (0 < share) && decide (curLoans.length < maxReaders) &&
            decide (total curLoans + share ≤ fullAuthority) &&
            extAccepts workers names env scopes (next + 1) failed &&
            let (out, ret) := w.result.instantiate r (childFreshBase w next)
            extAccepts workers (h :: names)
              (extAssign env h (.handle next s .readLoan r share ⟨0, 0⟩ ret out))
              scopes (next + childSpan w) rest
      | _, _, _ => false
  | .lease h worker x low high failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          let curLeases := extLeases names env r
          let range : Range := ⟨low, high⟩
          !names.contains h && w.mode == .writeLease &&
            (extLoans names env r).isEmpty &&
            decide (low < high) && decide (curLeases.length < maxWriters) &&
            curLeases.all (fun entry => !entry.2.overlaps range) &&
            extAccepts workers names env scopes (next + 1) failed &&
            let (out, ret) := w.result.instantiate r (childFreshBase w next)
            extAccepts workers (h :: names)
              (extAssign env h (.handle next s .writeLease r 0 range ret out))
              scopes (next + childSpan w) rest
      | _, _, _ => false
  | .join ys h rest =>
      match env h with
      | .handle _ hScope _ _ _ _ ret _ =>
          scopes.contains hScope && decide (ys.length = ret.length) &&
            listNodup ys && ys.all (fun y => !names.contains y) &&
            extAccepts workers (ys ++ names)
              (extAssignMany (extAssign env h .quiet) (ys.zip ret)) scopes next rest
      | _ => false
  | .joinOrFail ys h rest =>
      match env h with
      | .handle _ hScope _ _ _ _ ret _ =>
          scopes.contains hScope && decide (ys.length = ret.length) &&
            listNodup ys && ys.all (fun y => !names.contains y) &&
            extAccepts workers (ys ++ names)
              (extAssignMany (extAssign env h .quiet) (ys.zip ret)) scopes next rest
      | _ => false

def ExtProgram.accepted (p : ExtProgram) (rootScope : Nat := 0) : Bool :=
  p.workers.all WorkerSpec.wellFormed &&
    extAccepts p.workers [] (fun _ => .quiet) [rootScope] (rootScope + 1) p.body

/-- One path in the extended fragment. `failedJoin = none` is a normal exit;
`failedJoin = some (handle, scope)` is an exit aborted by a backend join failure
on `handle` in `scope`. -/
structure ExtPath where
  steps : List Step
  collected : List (List Nat)
  kept : List Nat
  failedJoin : Option (Nat × Nat)
  deriving DecidableEq, Repr

def extBefore (steps : List Step) (collected : List (List Nat)) (path : ExtPath) : ExtPath :=
  ⟨steps ++ path.steps, collected ++ path.collected, path.kept, path.failedJoin⟩

def extPrefixed (steps : List Step) (collected : List (List Nat)) :
    Option (List ExtPath) → Option (List ExtPath) :=
  Option.map (List.map (extBefore steps collected))

def extBoth : Option (List ExtPath) → Option (List ExtPath) → Option (List ExtPath)
  | some a, some b => some (a ++ b)
  | _, _ => none

/-- The ledger paths of an extended entry body. -/
def extPaths (workers : List WorkerSpec) (env : Nat → ExtSlot) (scopes : List Nat) (next : Nat) :
    ExtCode → Option (List ExtPath)
  | .ret =>
      match scopes with
      | [s] => some [⟨[.exitScope 0 s], [], [], none⟩]
      | _ => none
  | .alloc x failed rest =>
      extBoth
        (extPrefixed [.acquire 0 next] []
          (extPaths workers (extAssign env x (.owned next)) scopes (next + 1) rest))
        (extPaths workers env scopes next failed)
  | .read x rest =>
      match env x with
      | .owned r => extPrefixed [.read 0 r] [] (extPaths workers env scopes next rest)
      | _ => none
  | .write x rest =>
      match env x with
      | .owned r => extPrefixed [.use 0 r] [] (extPaths workers env scopes next rest)
      | _ => none
  | .drop x rest =>
      match env x with
      | .owned r =>
          extPrefixed [.use 0 r, .drop 0 r] []
            (extPaths workers (extAssign env x .quiet) scopes next rest)
      | _ => none
  | .enterScope rest =>
      extPrefixed [.enterScope 0 next] []
        (extPaths workers env (next :: scopes) (next + 1) rest)
  | .exitScope rest =>
      match scopes with
      | s :: s' :: tail =>
          extPrefixed [.exitScope 0 s] [] (extPaths workers env (s' :: tail) next rest)
      | _ => none
  | .spawn h worker x failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          let (out, ret) := w.result.instantiate r (childFreshBase w next)
          extPrefixed [.use 0 r, .reserve 0 s next [r] [] []] []
            (extBoth
              (extPrefixed (.commit 0 next next next :: extChildSteps w next r) []
                (extPaths workers
                  (extAssign (extAssign env x .quiet) h
                    (.handle next s .owned r 0 ⟨0, 0⟩ ret out))
                  scopes (next + childSpan w) rest))
              (extPrefixed [.rollback 0 next] []
                (extPaths workers env scopes (next + 1) failed)))
      | _, _, _ => none
  | .share h worker x share failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          let (out, ret) := w.result.instantiate r (childFreshBase w next)
          extPrefixed [.reserve 0 s next [] [(r, share)] []] []
            (extBoth
              (extPrefixed (.commit 0 next next next :: extChildSteps w next r) []
                (extPaths workers
                  (extAssign env h (.handle next s .readLoan r share ⟨0, 0⟩ ret out))
                  scopes (next + childSpan w) rest))
              (extPrefixed [.rollback 0 next] []
                (extPaths workers env scopes (next + 1) failed)))
      | _, _, _ => none
  | .lease h worker x low high failed rest =>
      match scopes, workers[worker]?, env x with
      | s :: _, some w, .owned r =>
          let range : Range := ⟨low, high⟩
          let (out, ret) := w.result.instantiate r (childFreshBase w next)
          extPrefixed [.reserve 0 s next [] [] [(r, range)]] []
            (extBoth
              (extPrefixed (.commit 0 next next next :: extChildSteps w next r) []
                (extPaths workers
                  (extAssign env h (.handle next s .writeLease r 0 range ret out))
                  scopes (next + childSpan w) rest))
              (extPrefixed [.rollback 0 next] []
                (extPaths workers env scopes (next + 1) failed)))
      | _, _, _ => none
  | .join ys h rest =>
      match env h with
      | .handle id _ _ _ _ _ ret _ =>
          extPrefixed [.join 0 id] [ret]
            (extPaths workers (extAssignMany (extAssign env h .quiet) (ys.zip ret))
              scopes next rest)
      | _ => none
  | .joinOrFail ys h rest =>
      match env h with
      | .handle id hScope _ _ _ _ ret _ =>
          extBoth
            (extPrefixed [.join 0 id] [ret]
              (extPaths workers (extAssignMany (extAssign env h .quiet) (ys.zip ret))
                scopes next rest))
            (some [⟨[.failJoin 0 id], [], [], some (id, hScope)⟩])
      | _ => none

def extEntryPaths (p : ExtProgram) (rootScope : Nat := 0) : Option (List ExtPath) :=
  extPrefixed [.enterScope 0 rootScope] []
    (extPaths p.workers (fun _ => .quiet) [rootScope] (rootScope + 1) p.body)

/-- Ledger acceptance for an extended path:
* normal exit (`failedJoin = none`): every step admitted, joins collect what
  was recorded, and nothing is left outstanding (`last.settled path.kept = true`);
* failed-join exit (`failedJoin = some (handle, scope)`): every step up to and
  including `failJoin 0 handle` is admitted, joins so far collected what was
  recorded, re-joining or re-failing `handle` is refused with `.joinFailed handle`,
  `scope` stays busy so `exitScope 0 scope` is never admitted (and returns
  `.scopeBusy scope` when `scope` is innermost), and `last.settled path.kept = false`. -/
def AdmittedBeyond (l : Ledger) (path : ExtPath) : Prop :=
  ∃ last capsules, replay l path.steps = .ok (last, capsules) ∧
    capsules.map (·.resources) = path.collected ∧
    match path.failedJoin with
    | none => last.settled path.kept = true
    | some (handle, scope) =>
        last.join 0 handle = .error (.joinFailed handle) ∧
        last.failJoin 0 handle = .error (.joinFailed handle) ∧
        last.busy scope = true ∧
        (∀ l', last.exitScope 0 scope ≠ .ok l') ∧
        ((last.openScopes 0).head? = some scope →
          last.exitScope 0 scope = .error (.scopeBusy scope)) ∧
        last.settled path.kept = false

def ExtGood (l : Ledger) (found : Option (List ExtPath)) : Prop :=
  ∃ list, found = some list ∧ ∀ path ∈ list, AdmittedBeyond l path

/-! ### Ledger and list helpers -/

def outLoan : List (Holder × Nat) → Resource
  | [] => .live (.task 0)
  | shares => .loaned 0 shares

def outLease : List (Holder × Range) → Resource
  | [] => .live (.task 0)
  | leases => .leased 0 leases

private theorem ite_false_of {p : Prop} [Decidable p] {a b : α} (h : ¬ p) :
    (if p then a else b) = b := by simp [h]

private theorem ite_true_of {p : Prop} [Decidable p] {a b : α} (h : p) :
    (if p then a else b) = a := by simp [h]

private theorem perm_sum {a b : List Nat} (h : a.Perm b) : a.sum = b.sum := by
  induction h with
  | nil => rfl
  | cons x _ ih => simp [ih]
  | swap x y l => simp; omega
  | trans _ _ ih1 ih2 => omega

private theorem give_get (l : Ledger) (rs : List Nat) (c : Custodian) (k : Nat) :
    (l.give rs c).resources.get k =
      if k ∈ rs then some (.live c) else l.resources.get k := by
  induction rs generalizing l with
  | nil => simp [Ledger.give]
  | cons r rest ih =>
    simp only [Ledger.give, List.foldl_cons] at ih ⊢
    rw [ih (l.put r (.live c))]
    simp only [Ledger.put, Table.get_set, List.mem_cons]
    by_cases hr : k ∈ rest
    · simp [hr]
    · by_cases hk : k = r <;> simp [hr, hk]

private theorem give_other_tables (l : Ledger) (rs : List Nat) (c : Custodian) :
    (l.give rs c).tasks = l.tasks ∧ (l.give rs c).scopes = l.scopes ∧
      (l.give rs c).reservations = l.reservations ∧ (l.give rs c).handles = l.handles := by
  induction rs generalizing l with
  | nil => simp [Ledger.give]
  | cons r rest ih =>
    simpa [Ledger.give, Ledger.put] using ih (l.put r (.live c))

private theorem replay_acquireAll {l : Ledger} {task : Nat} {scopes : List Nat}
    (active : l.tasks.get task = some ⟨.active, scopes, none⟩) :
    ∀ {rs : List Nat}, rs.Nodup → (∀ r ∈ rs, l.resources.get r = none) →
      replay l (acquireAll task rs) = .ok (l.give rs (.task task), [])
  | [], _, _ => by simp [acquireAll, replay, Ledger.give]
  | r :: rest, nd, fresh => by
    rw [List.nodup_cons] at nd
    have stepOk : step l (.acquire task r) = .ok (l.put r (.live (.task task)), []) := by
      simp [step, Ledger.acquire, Ledger.active, active, fresh r List.mem_cons_self,
        Bind.bind, Except.bind, Except.map]
    have restFresh : ∀ q ∈ rest, (l.put r (.live (.task task))).resources.get q = none := by
      intro q hq
      have hne : q ≠ r := fun eq => nd.1 (eq ▸ hq)
      simp [Ledger.put, Table.get_set, hne, fresh q (List.mem_cons_of_mem _ hq)]
    have ih := replay_acquireAll (l := l.put r (.live (.task task))) active nd.2 restFresh
    simpa [acquireAll, Ledger.give] using replay_step stepOk ih

private theorem repeated_none_of_nodup {seen rs : List Nat}
    (nd : rs.Nodup) (disj : ∀ r ∈ rs, r ∉ seen) : repeated seen rs = none := by
  induction rs generalizing seen with
  | nil => rfl
  | cons r rest ih =>
    rw [List.nodup_cons] at nd
    have hns : r ∉ seen := disj r List.mem_cons_self
    simp only [repeated, hns, ite_false]
    exact ih nd.2 fun q hq hmem => by
      rcases List.mem_cons.mp hmem with rfl | hmem
      · exact nd.1 hq
      · exact disj q (List.mem_cons_of_mem _ hq) hmem

private theorem unique_of_nodup {rs : List Nat} (nd : rs.Nodup) : unique rs = .ok () := by
  have h := repeated_none_of_nodup (seen := []) nd (by simp)
  simp [unique, h]

private theorem place_perm (entry : Holder × α) (held : List (Holder × α)) :
    (place entry held).Perm (entry :: held) := by
  induction held with
  | nil => exact .refl _
  | cons first rest ih =>
    unfold place
    split
    · exact .refl _
    · exact (ih.cons first).trans (.swap entry first rest)

private theorem place_ne_nil (entry : Holder × α) (held : List (Holder × α)) :
    place entry held ≠ [] := by
  intro h
  have := (place_perm entry held).length_eq
  simp [h] at this

private theorem filter_place [BEq α] [LawfulBEq α] (entry : Holder × α) (held : List (Holder × α))
    (fresh : entry ∉ held) : (place entry held).filter (· != entry) = held := by
  induction held with
  | nil => simp [place]
  | cons first rest ih =>
    have other : first ≠ entry := fun same => fresh (same ▸ List.mem_cons_self)
    have later : entry ∉ rest := fun inside => fresh (List.mem_cons_of_mem _ inside)
    have keep : rest.filter (· != entry) = rest :=
      List.filter_eq_self.mpr fun e inside => by
        simpa using fun same : e = entry => later (same ▸ inside)
    unfold place
    split
    · simp [other, keep]
    · simp [other, ih later]

private theorem outLoan_place (entry : Holder × Nat) (held : List (Holder × Nat)) :
    outLoan (place entry held) = .loaned 0 (place entry held) := by
  cases h : place entry held with
  | nil => exact absurd h (place_ne_nil _ _)
  | cons _ _ => rfl

private theorem outLease_place (entry : Holder × Range) (held : List (Holder × Range)) :
    outLease (place entry held) = .leased 0 (place entry held) := by
  cases h : place entry held with
  | nil => exact absurd h (place_ne_nil _ _)
  | cons _ _ => rfl

private theorem lend_outLoan {l : Ledger} {r s : Nat} {holder : Holder}
    {shares : List (Holder × Nat)}
    (state : l.resources.get r = some (outLoan shares)) (pos : 0 < s)
    (few : shares.length < maxReaders) (enough : total shares + s ≤ fullAuthority)
    (fresh : ∀ entry ∈ shares, entry.1 ≠ holder) :
    l.lend 0 holder (r, s) = .ok (l.put r (outLoan (place (holder, s) shares))) := by
  have valid : ¬ (s = 0 ∨ fullAuthority < s) := by simp only [fullAuthority] at *; omega
  have notMany : ¬ maxReaders ≤ shares.length := by omega
  have within : ¬ fullAuthority < total shares + s := by omega
  have unseen : shares.any (·.1 == holder) = false := by simpa using fresh
  rw [outLoan_place]
  cases shares with
  | nil =>
    simp only [outLoan] at state
    have hnz : ¬ s = 0 := by omega
    have hle : ¬ 2 ≤ 0 := by omega
    have hlt : ¬ 1024 < s := by simp only [fullAuthority] at within; omega
    simp [Ledger.lend, state, maxReaders, fullAuthority, total, hnz, hle, hlt]
  | cons first rest =>
    simp only [outLoan] at state
    simp only [Ledger.lend, valid, state, notMany, within, unseen, ite_false, ite_true]
    simp

private theorem reclaim_outLoan {l : Ledger} {r s : Nat} {holder : Holder}
    {shares : List (Holder × Nat)}
    (state : l.resources.get r = some (outLoan shares)) (inside : (holder, s) ∈ shares) :
    l.reclaim 0 holder (r, s) =
      .ok (l.put r (outLoan (shares.filter (· != (holder, s))))) := by
  cases shares with
  | nil => simp at inside
  | cons first rest =>
    simp only [outLoan] at state
    simp only [Ledger.reclaim, state, inside, and_self, ite_true]
    cases (first :: rest).filter (· != (holder, s)) <;> rfl

private theorem lease_outLease {l : Ledger} {r : Nat} {range : Range} {holder : Holder}
    {leases : List (Holder × Range)}
    (state : l.resources.get r = some (outLease leases)) (nonempty : range.low < range.high)
    (few : leases.length < maxWriters)
    (disj : ∀ entry ∈ leases, entry.2.overlaps range = false)
    (fresh : ∀ entry ∈ leases, entry.1 ≠ holder) :
    l.lease 0 holder (r, range) = .ok (l.put r (outLease (place (holder, range) leases))) := by
  have valid : ¬ range.high ≤ range.low := by omega
  have notMany : ¬ maxWriters ≤ leases.length := by omega
  have noOverlap : leases.find? (fun entry => entry.2.overlaps range) = none := by
    rw [List.find?_eq_none]
    intro entry hmem
    simp [disj entry hmem]
  have unseen : leases.any (·.1 == holder) = false := by simpa using fresh
  rw [outLease_place]
  cases leases with
  | nil =>
    simp only [outLease] at state
    simp [Ledger.lease, valid, state, maxWriters]
  | cons first rest =>
    simp only [outLease] at state
    simp only [Ledger.lease, valid, state, notMany, noOverlap, unseen, ite_false, ite_true]
    simp

private theorem reclaimLease_outLease {l : Ledger} {r : Nat} {range : Range} {holder : Holder}
    {leases : List (Holder × Range)}
    (state : l.resources.get r = some (outLease leases)) (inside : (holder, range) ∈ leases) :
    l.reclaimLease 0 holder (r, range) =
      .ok (l.put r (outLease (leases.filter (· != (holder, range))))) := by
  cases leases with
  | nil => simp at inside
  | cons first rest =>
    simp only [outLease] at state
    simp only [Ledger.reclaimLease, state, inside, and_self, ite_true]
    cases (first :: rest).filter (· != (holder, range)) <;> rfl

private theorem listNodup_iff {xs : List Nat} : listNodup xs = true ↔ xs.Nodup := by
  induction xs with
  | nil => simp [listNodup]
  | cons x rest ih => simp [listNodup, ih]

private theorem instantiateLeaves_props (paramRes : Nat) :
    ∀ (leaves : List LeafSpec) (k : Nat),
      let (ls, rs) := instantiateLeaves paramRes leaves k
      ls.all (· != .other) = true ∧
      (ls.filterMap fun | .buffer r => some r | _ => none) = rs ∧
      (∀ r, r ∈ rs ↔ (r = paramRes ∧ leaves.contains .paramBuffer = true) ∨
        (k ≤ r ∧ r < k + leaves.count .freshBuffer)) ∧
      (paramRes < k → leaves.count .paramBuffer ≤ 1 → rs.Nodup)
  | [], k => by simp [instantiateLeaves]
  | .scalar v :: rest, k => by
    have ih := instantiateLeaves_props paramRes rest k
    rcases h : instantiateLeaves paramRes rest k with ⟨ls, rs⟩
    rw [h] at ih
    obtain ⟨h1, h2, h3, h4⟩ := ih
    simp only [instantiateLeaves, h]
    refine ⟨by simp [h1], by simp [h2], ?_, ?_⟩
    · intro r
      simpa [List.count_cons] using h3 r
    · intro hlt hc
      exact h4 hlt (by simpa [List.count_cons] using hc)
  | .paramBuffer :: rest, k => by
    have ih := instantiateLeaves_props paramRes rest k
    rcases h : instantiateLeaves paramRes rest k with ⟨ls, rs⟩
    rw [h] at ih
    obtain ⟨h1, h2, h3, h4⟩ := ih
    simp only [instantiateLeaves, h]
    refine ⟨by simp [h1], by simp [h2], ?_, ?_⟩
    · intro r
      simp only [List.mem_cons, List.contains_cons, beq_self_eq_true,
        Bool.true_or, and_true, List.count_cons, 
        ]
      rw [h3 r]
      constructor
      · rintro (rfl | ⟨rfl, _⟩ | hrange)
        · exact .inl rfl
        · exact .inl rfl
        · exact .inr hrange
      · rintro (rfl | hrange)
        · exact .inl rfl
        · exact .inr (.inr hrange)
    · intro hlt hc
      have hzero : rest.count .paramBuffer = 0 := by
        simp only [List.count_cons, beq_self_eq_true, ite_true] at hc; omega
      have hnotMem : paramRes ∉ rs := by
        rw [h3 paramRes]
        rintro (⟨_, hcont⟩ | ⟨hle, _⟩)
        · have hmem : LeafSpec.paramBuffer ∈ rest := by simpa using hcont
          have := List.count_pos_iff.mpr hmem
          omega
        · omega
      exact List.nodup_cons.mpr ⟨hnotMem, h4 hlt (by omega)⟩
  | .freshBuffer :: rest, k => by
    have ih := instantiateLeaves_props paramRes rest (k + 1)
    rcases h : instantiateLeaves paramRes rest (k + 1) with ⟨ls, rs⟩
    rw [h] at ih
    obtain ⟨h1, h2, h3, h4⟩ := ih
    simp only [instantiateLeaves, h]
    refine ⟨by simp [h1], by simp [h2], ?_, ?_⟩
    · intro r
      simp only [List.mem_cons, List.contains_cons, 
        List.count_cons, beq_self_eq_true, ite_true]
      rw [h3 r]
      constructor
      · rintro (rfl | hp | hrange)
        · exact .inr (by omega)
        · exact .inl hp
        · exact .inr (by omega)
      · rintro (hp | hrange)
        · exact .inr (.inl hp)
        · by_cases eq : r = k
          · exact .inl eq
          · exact .inr (.inr (by omega))
    · intro hlt hc
      have hnotMem : k ∉ rs := by
        rw [h3 k]
        rintro (⟨heq, _⟩ | ⟨hle, _⟩) <;> omega
      exact List.nodup_cons.mpr ⟨hnotMem, h4 (by omega) (by simpa [List.count_cons] using hc)⟩

private theorem instantiate_props {mode : ParamMode} {spec : OutcomeSpec}
    (wf : spec.wellFormed mode = true) {paramRes freshBase : Nat} (hlt : paramRes < freshBase) :
    let (out, rs) := spec.instantiate paramRes freshBase
    out.emptyLabel = false ∧
    out.names rs = true ∧
    rs.Nodup ∧
    (spec.usesParam = true → mode = .owned) ∧
    (∀ r, r ∈ rs ↔ (r = paramRes ∧ spec.usesParam = true) ∨
      (freshBase ≤ r ∧ r < freshBase + spec.freshCount)) := by
  cases spec with
  | unit => simp [OutcomeSpec.instantiate, Outcome.emptyLabel, Outcome.names,
      OutcomeSpec.usesParam, OutcomeSpec.freshCount]
  | scalar v => simp [OutcomeSpec.instantiate, Outcome.emptyLabel, Outcome.names,
      OutcomeSpec.usesParam, OutcomeSpec.freshCount]
  | paramBuffer =>
    simp only [OutcomeSpec.wellFormed, beq_iff_eq] at wf
    refine ⟨rfl, by simp [Outcome.names], by simp [],
      fun _ => wf, fun r => ?_⟩
    simp only [OutcomeSpec.usesParam, OutcomeSpec.freshCount,
      List.mem_singleton, and_true, Nat.add_zero]
    constructor
    · intro h; exact .inl h
    · rintro (rfl | ⟨_, _⟩); rfl; omega
  | freshBuffer =>
    refine ⟨rfl, by simp [Outcome.names], by simp [],
      by simp [OutcomeSpec.usesParam], fun r => ?_⟩
    simp only [OutcomeSpec.usesParam, OutcomeSpec.freshCount,
      List.mem_singleton, Bool.false_eq_true, and_false, false_or]
    omega
  | error label =>
    simp only [OutcomeSpec.wellFormed, bne_iff_ne] at wf
    simp [OutcomeSpec.instantiate, Outcome.emptyLabel, Outcome.names,
      OutcomeSpec.usesParam, OutcomeSpec.freshCount, wf]
  | errorWithParam label =>
    simp only [OutcomeSpec.wellFormed, Bool.and_eq_true, beq_iff_eq, bne_iff_ne] at wf
    refine ⟨by simp [Outcome.emptyLabel, wf.2],
      by simp [Outcome.names], by simp [],
      fun _ => wf.1, fun r => ?_⟩
    simp only [OutcomeSpec.usesParam, OutcomeSpec.freshCount,
      List.mem_singleton, and_true, Nat.add_zero]
    constructor
    · intro h; exact .inl h
    · rintro (rfl | ⟨_, _⟩); rfl; omega
  | errorWithFresh label =>
    simp only [OutcomeSpec.wellFormed, bne_iff_ne] at wf
    refine ⟨by simp [Outcome.emptyLabel, wf],
      by simp [Outcome.names], by simp [],
      by simp [OutcomeSpec.usesParam], fun r => ?_⟩
    simp only [OutcomeSpec.usesParam, OutcomeSpec.freshCount,
      List.mem_singleton, Bool.false_eq_true, and_false, false_or]
    omega
  | record leaves =>
    have lp := instantiateLeaves_props paramRes leaves freshBase
    rcases h : instantiateLeaves paramRes leaves freshBase with ⟨ls, rs⟩
    rw [h] at lp
    obtain ⟨h1, h2, h3, h4⟩ := lp
    have hcount : leaves.count .paramBuffer ≤ 1 := by
      simp only [OutcomeSpec.wellFormed] at wf
      split at wf <;> simp only [decide_eq_true_eq] at wf <;> omega
    have huse : leaves.contains .paramBuffer = true → mode = .owned := by
      intro hc
      simp only [OutcomeSpec.wellFormed] at wf
      cases hm : mode <;> simp [hm] at wf ⊢
      all_goals
        have hmem : LeafSpec.paramBuffer ∈ leaves := by simpa using hc
        have := List.count_pos_iff.mpr hmem
        omega
    simp only [OutcomeSpec.instantiate, h, Outcome.emptyLabel, Outcome.names,
      OutcomeSpec.usesParam, OutcomeSpec.freshCount, Bool.and_eq_true, beq_iff_eq]
    exact ⟨trivial, ⟨h1, h2.symm⟩, h4 hlt hcount, huse, h3⟩

/-! ### Worker check correspondence -/

/-- Every well-formed worker's own check path is admitted by `TaskLedger` and
leaves only the returned Buffers (moved parameter and/or worker-allocated
fresh Buffers, including record leaves) owned by task 0. -/
theorem ext_worker_path_is_admitted {w : WorkerSpec} (wf : w.wellFormed = true) :
    Admitted TaskLedger.initial (extWorkerPath w) := by
  have ip := instantiate_props wf (paramRes := 1) (freshBase := 3) (by omega)
  rcases hi : w.result.instantiate 1 3 with ⟨out, kept⟩
  rw [hi] at ip
  obtain ⟨_, _, _, huse, hmem⟩ := ip
  -- Step 1: optional param acquire
  let l1 : Ledger := if w.mode == .owned then TaskLedger.initial.put 1 (.live (.task 0))
    else TaskLedger.initial
  have s1 : replay TaskLedger.initial (if w.mode == .owned then [.acquire 0 1] else []) =
      .ok (l1, []) := by
    cases hm : w.mode <;> simp [l1, hm, replay, step, Ledger.acquire, Ledger.active,
      TaskLedger.initial, Table.get, Bind.bind, Except.bind, Except.map]
  have l1_root : l1.tasks.get 0 = some ⟨.active, [], none⟩ := by
    cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put, Table.get]
  have l1_scopes : l1.scopes = [] := by
    cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put]
  have l1_res : ∀ k, l1.resources.get k =
      if w.mode == .owned ∧ k = 1 then some (.live (.task 0)) else none := by
    intro k
    cases hm : w.mode <;> by_cases hk : k = 1 <;>
      simp [l1, hm, hk, TaskLedger.initial, Ledger.put, Table.get, Table.get_set]
  -- Step 2: optional worker-local nested scope enter + exit
  let l2 : Ledger := if w.nestedScope then
      { l1 with scopes := l1.scopes.set 1 ⟨0, none, false⟩ }
    else l1
  have s2 : replay l1 (if w.nestedScope then [.enterScope 0 1, .exitScope 0 1] else []) =
      .ok (l2, []) := by
    cases hs : w.nestedScope
    · simp [l2, hs, replay]
    · have htask : l1.setScopes 0 [] = l1.tasks := by
        cases hm : w.mode <;> simp [l1, hm, Ledger.setScopes, TaskLedger.initial, Ledger.put,
          Table.get, Table.set]
      have hres : l1.reservations = [] := by
        cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put]
      have hhan : l1.handles = [] := by
        cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put]
      simp only [hs, ite_true, l2]
      have hstep1 : step l1 (.enterScope 0 1) =
          .ok ({ l1 with
            scopes := l1.scopes.set 1 ⟨0, none, true⟩
            tasks := l1.setScopes 0 [1] }, []) := by
        simp [step, Ledger.enterScope, Ledger.active, l1_root, l1_scopes, Table.get,
          Ledger.openScopes, Bind.bind, Except.bind, Except.map]
      have hstep2 : step { l1 with
            scopes := l1.scopes.set 1 ⟨0, none, true⟩
            tasks := l1.setScopes 0 [1] } (.exitScope 0 1) =
          .ok ({ l1 with scopes := l1.scopes.set 1 ⟨0, none, false⟩ }, []) := by
        have hget0 : (l1.setScopes 0 [1]).get 0 = some ⟨.active, [1], none⟩ := by
          simp [Ledger.setScopes, l1_root, Table.get_set]
        have hset0 : ({ l1 with
              scopes := l1.scopes.set 1 ⟨0, none, true⟩
              tasks := l1.setScopes 0 [1] } : Ledger).setScopes 0 [] = l1.tasks := by
          cases hm : w.mode <;> simp [l1, hm, Ledger.setScopes, TaskLedger.initial, Ledger.put,
            Table.get, Table.set]
        have hsc : (l1.scopes.set 1 ⟨0, none, true⟩).set 1 ⟨0, none, false⟩ =
            l1.scopes.set 1 ⟨0, none, false⟩ := by
          simp [Table.set, List.filter_filter]
        have hbusy : ({ l1 with
              scopes := l1.scopes.set 1 ⟨0, none, true⟩
              tasks := l1.setScopes 0 [1] } : Ledger).busy 1 = false := by
          simp [Ledger.busy, hres, hhan, Table.any]
        simp [step, Ledger.exitScope, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
          hget0, hset0, hsc, hbusy, Table.get_set, Bind.bind, Except.bind, Except.map]
      exact replay_step (a := []) hstep1 (replay_step (a := []) hstep2 rfl)
  -- Step 3: optional scratch buffer acquire + use + drop
  let l3 : Ledger := if w.scratch then l2.put 2 .dropped else l2
  have l2_root : l2.tasks.get 0 = some ⟨.active, [], none⟩ := by
    cases hs : w.nestedScope <;> simp [l2, hs, l1_root]
  have l2_res : ∀ k, l2.resources.get k = l1.resources.get k := by
    intro k; cases hs : w.nestedScope <;> simp [l2, hs]
  have s3 : replay l2 (if w.scratch then [.acquire 0 2, .use 0 2, .drop 0 2] else []) =
      .ok (l3, []) := by
    cases hsc : w.scratch
    · simp [l3, hsc, replay]
    · simp only [hsc, ite_true, l3]
      have hnone : l2.resources.get 2 = none := by rw [l2_res, l1_res]; simp
      have ha : step l2 (.acquire 0 2) = .ok (l2.put 2 (.live (.task 0)), []) := by
        simp [step, Ledger.acquire, Ledger.active, l2_root, hnone, Bind.bind, Except.bind,
          Except.map]
      have hu : step (l2.put 2 (.live (.task 0))) (.use 0 2) =
          .ok (l2.put 2 (.live (.task 0)), []) := by
        simp [step, Ledger.use, Ledger.active, l2_root, Ledger.put, Table.get_set,
          Bind.bind, Except.bind, Except.map]
      have hd : step (l2.put 2 (.live (.task 0))) (.drop 0 2) = .ok (l2.put 2 .dropped, []) := by
        have huse : (l2.put 2 (.live (.task 0))).use 0 2 = .ok () := by
          simp [Ledger.use, Ledger.active, l2_root, Ledger.put, Table.get_set, Bind.bind, Except.bind]
        have hpp : (l2.put 2 (.live (.task 0))).put 2 .dropped = l2.put 2 .dropped := by
          simp [Ledger.put, Table.set, List.filter_filter]
        simp [step, Ledger.release, huse, hpp, Bind.bind, Except.bind, Except.map]
      exact replay_step (a := []) ha (replay_step (a := []) hu (replay_step (a := []) hd rfl))
  -- Step 4: acquire fresh returned buffers
  let freshIds := List.range' 3 w.result.freshCount
  let l4 : Ledger := l3.give freshIds (.task 0)
  have l3_root : l3.tasks.get 0 = some ⟨.active, [], none⟩ := by
    cases hsc : w.scratch <;> simp [l3, hsc, l2_root, Ledger.put]
  have s4 : replay l3 (acquireAll 0 freshIds) = .ok (l4, []) := by
    refine replay_acquireAll l3_root List.nodup_range' fun r hr => ?_
    rw [List.mem_range'] at hr
    have hr1 : r ≠ 1 := by omega
    have hr2 : r ≠ 2 := by omega
    cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, Table.get_set, hr2, l2_res, l1_res, hr1]
  -- Step 5: optional drop param
  let l5 : Ledger := if w.mode == .owned && !w.result.usesParam then l4.put 1 .dropped else l4
  have l4_root : l4.tasks.get 0 = some ⟨.active, [], none⟩ := by
    rw [(give_other_tables l3 freshIds (.task 0)).1]; exact l3_root
  have s5 : replay l4 (if w.mode == .owned && !w.result.usesParam then [.use 0 1, .drop 0 1] else []) =
      .ok (l5, []) := by
    by_cases hd : (w.mode == .owned && !w.result.usesParam) = true
    · simp only [hd, ite_true, l5]
      have hm : w.mode = .owned := by simp_all
      have h1not : 1 ∉ freshIds := by simp [freshIds, List.mem_range']; omega
      have hget1 : l4.resources.get 1 = some (.live (.task 0)) := by
        rw [give_get]; simp only [h1not, ite_false]
        cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, Table.get_set, l2_res, l1_res, hm]
      have hu : step l4 (.use 0 1) = .ok (l4, []) := by
        simp [step, Ledger.use, Ledger.active, l4_root, hget1, Bind.bind, Except.bind, Except.map]
      have hdrop : step l4 (.drop 0 1) = .ok (l4.put 1 .dropped, []) := by
        simp [step, Ledger.release, Ledger.use, Ledger.active, l4_root, hget1,
          Bind.bind, Except.bind, Except.map]
      exact replay_step (a := []) hu (replay_step (a := []) hdrop rfl)
    · simp only [Bool.not_eq_true] at hd
      simp [hd, l5, replay]
  -- Combine all 5 phases
  have hrun : replay TaskLedger.initial (extWorkerPath w).steps = .ok (l5, []) := by
    unfold extWorkerPath
    simp only []
    exact replay_append (a := []) (replay_append (a := []) (replay_append (a := [])
      (replay_append (a := []) s1 s2) s3) s4) s5
  -- Prove l5.settled kept = true
  have hsettled : l5.settled kept = true := by
    have hscopes : l5.scopes.any (fun _ s => s.active) = false := by
      rw [Table.any_eq_false]
      intro k sc hget
      have hget2 : l2.scopes.get k = some sc := by
        have h4 := (give_other_tables l3 freshIds (.task 0)).2.1
        have h5 : l5.scopes = l4.scopes := by
          dsimp only [l5]; split <;> simp [Ledger.put]
        have h3 : l3.scopes = l2.scopes := by cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put]
        rw [h5, h4, h3] at hget; exact hget
      cases hs : w.nestedScope
      · simp [l2, hs, l1_scopes, Table.get] at hget2
      · simp only [l2, hs, ite_true, l1_scopes, Table.get_set] at hget2
        split at hget2
        · simp only [Option.some.injEq] at hget2; subst hget2; rfl
        · simp [Table.get] at hget2
    have hresv : l5.reservations.any (fun _ r => r.progress == .pending) = false := by
      have h5 : l5.reservations = [] := by
        have h4 := (give_other_tables l3 freshIds (.task 0)).2.2.1
        have h1 : l1.reservations = [] := by
          cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put]
        have h2 : l2.reservations = [] := by cases hs : w.nestedScope <;> simp [l2, hs, h1]
        have h3 : l3.reservations = [] := by
          cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, h2]
        have h54 : l5.reservations = l4.reservations := by dsimp only [l5]; split <;> simp [Ledger.put]
        rw [h54, h4, h3]
      simp [h5, Table.any]
    have hhan : l5.handles.any (fun _ h => !h.consumed) = false := by
      have h5 : l5.handles = [] := by
        have h4 := (give_other_tables l3 freshIds (.task 0)).2.2.2
        have h1 : l1.handles = [] := by
          cases hm : w.mode <;> simp [l1, hm, TaskLedger.initial, Ledger.put]
        have h2 : l2.handles = [] := by cases hs : w.nestedScope <;> simp [l2, hs, h1]
        have h3 : l3.handles = [] := by
          cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, h2]
        have h54 : l5.handles = l4.handles := by dsimp only [l5]; split <;> simp [Ledger.put]
        rw [h54, h4, h3]
      simp [h5, Table.any]
    have htasks : l5.tasks.any (fun t r => t != 0 && r.phase != .joined) = false := by
      rw [Table.any_eq_false]
      intro t rec hget
      have h5 : l5.tasks = TaskLedger.initial.tasks := by
        have h4 := (give_other_tables l3 freshIds (.task 0)).1
        have h1 : l1.tasks = TaskLedger.initial.tasks := by
          cases hm : w.mode <;> simp [l1, hm, Ledger.put]
        have h2 : l2.tasks = TaskLedger.initial.tasks := by
          cases hs : w.nestedScope <;> simp [l2, hs, h1]
        have h3 : l3.tasks = TaskLedger.initial.tasks := by
          cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, h2]
        have h54 : l5.tasks = l4.tasks := by dsimp only [l5]; split <;> simp [Ledger.put]
        rw [h54, h4, h3]
      rw [h5] at hget
      simp only [TaskLedger.initial, Table.get] at hget
      split at hget
      · next ht => simp [ht]
      · simp at hget
    have hres : l5.resources.any (fun r st =>
        st != .dropped && !(st == .live (.task 0) && kept.contains r)) = false := by
      rw [Table.any_eq_false]
      intro r st hget
      by_cases hdrop : st = .dropped
      · simp [hdrop]
      · suffices st = .live (.task 0) ∧ r ∈ kept by
          simp [this.1, this.2]
        by_cases hr1 : r = 1
        · subst hr1
          by_cases hd : (w.mode == .owned && !w.result.usesParam) = true
          · simp [l5, hd, Ledger.put, Table.get_set] at hget
            exact absurd hget.symm hdrop
          · simp only [Bool.not_eq_true] at hd
            have hl5eq : l5 = l4 := by simp [l5, hd]
            rw [hl5eq] at hget
            have h1not : 1 ∉ freshIds := by simp [freshIds, List.mem_range']; omega
            rw [give_get] at hget; simp only [h1not, ite_false] at hget
            cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, Table.get_set, l2_res, l1_res] at hget
            · obtain ⟨hm, rfl⟩ := hget
              have hu : w.result.usesParam = true := by
                cases hu' : w.result.usesParam <;> simp_all
              exact ⟨rfl, (hmem 1).mpr (.inl ⟨rfl, hu⟩)⟩
            · obtain ⟨hm, rfl⟩ := hget
              have hu : w.result.usesParam = true := by
                cases hu' : w.result.usesParam <;> simp_all
              exact ⟨rfl, (hmem 1).mpr (.inl ⟨rfl, hu⟩)⟩
        · have hget4 : l4.resources.get r = some st := by
            by_cases hd : (w.mode == .owned && !w.result.usesParam) = true
            · simp [l5, hd, Ledger.put, Table.get_set, hr1] at hget; exact hget
            · simp [l5, hd] at hget; exact hget
          rw [give_get] at hget4
          by_cases hfr : r ∈ freshIds
          · simp only [hfr, ite_true, Option.some.injEq] at hget4
            rw [List.mem_range'] at hfr
            exact ⟨hget4.symm, (hmem r).mpr (.inr (by omega))⟩
          · simp only [hfr, ite_false] at hget4
            by_cases hr2 : r = 2
            · subst hr2
              cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, Table.get_set, l2_res, l1_res] at hget4
              exact absurd hget4.symm hdrop
            · cases hsc : w.scratch <;> simp [l3, hsc, Ledger.put, Table.get_set, hr2, l2_res, l1_res, hr1] at hget4
    rw [Ledger.settled, hscopes, hresv, hhan, htasks, hres]; rfl
  exact ⟨l5, [], hrun, rfl, by simpa [extWorkerPath, hi] using hsettled⟩

/-! ### Entry invariant (`ExtHolds`) -/

def extHandleOf (hScope id : Nat) (mode : ParamMode) (paramRes share : Nat)
    (range : Range) : Handle :=
  ⟨0, hScope, id, false,
    if mode == .readLoan then [(paramRes, share)] else [],
    if mode == .writeLease then [(paramRes, range)] else [],
    false⟩

/-- Ledger invariant at any point of an extended entry body. -/
structure ExtHolds (names : List Nat) (env : Nat → ExtSlot) (scopes : List Nat)
    (next : Nat) (l : Ledger) : Prop where
  nodup : names.Nodup
  named : ∀ x, env x ≠ .quiet → x ∈ names
  positive : 0 < next
  scopesNonEmpty : scopes ≠ []
  scopesNodup : scopes.Nodup
  scopesBelow : ∀ s ∈ scopes, s < next
  root : l.tasks.get 0 = some ⟨.active, scopes, none⟩
  scopeOpen : ∀ s ∈ scopes, ∃ parent, l.scopes.get s = some ⟨0, parent, true⟩
  scopeClosed : ∀ k record, l.scopes.get k = some record → record.active = true → k ∈ scopes
  freshScope : ∀ k, next ≤ k → l.scopes.get k = none
  freshTask : ∀ k, next ≤ k → l.tasks.get k = none
  freshResource : ∀ k, next ≤ k → l.resources.get k = none
  freshReservation : ∀ k, next ≤ k → l.reservations.get k = none
  freshHandle : ∀ k, next ≤ k → l.handles.get k = none
  resolved : ∀ k record, l.reservations.get k = some record → record.progress ≠ .pending
  handleCreator : ∀ k record, l.handles.get k = some record → record.creator = 0
  handle : ∀ x id hScope mode paramRes share range ret out,
    env x = .handle id hScope mode paramRes share range ret out →
      id ≠ 0 ∧ id < next ∧ hScope ∈ scopes ∧
      l.handles.get id = some (extHandleOf hScope id mode paramRes share range) ∧
      l.tasks.get id = some ⟨.completed, [], some ⟨out, ret⟩⟩ ∧
      ret.Nodup ∧ (∀ r ∈ ret, r < next)
  handleNamed : ∀ k record, l.handles.get k = some record → record.consumed = false →
    ∃ x, (env x).child = some k
  taskNamed : ∀ k record, l.tasks.get k = some record → k ≠ 0 → record.phase ≠ .joined →
    ∃ x, (env x).child = some k
  childOnce : ∀ x y k, (env x).child = some k → (env y).child = some k → x = y
  carriedOnce : ∀ x y r, r ∈ (env x).carries → r ∈ (env y).carries → x = y
  carriedNamed : ∀ r state, l.resources.get r = some state → state ≠ .dropped →
    ∃ x, r ∈ (env x).carries
  ownedState : ∀ x r, env x = .owned r →
    (extLoans names env r ≠ [] ∧ extLeases names env r = [] ∧
      ∃ shares, shares.Perm (extLoans names env r) ∧ l.resources.get r = some (outLoan shares)) ∨
    (extLeases names env r ≠ [] ∧ extLoans names env r = [] ∧
      ∃ leases, leases.Perm (extLeases names env r) ∧ l.resources.get r = some (outLease leases)) ∨
    (extLoans names env r = [] ∧ extLeases names env r = [] ∧
      l.resources.get r = some (.live (.task 0)))
  capsuleState : ∀ x id hScope mode paramRes share range ret out r,
    env x = .handle id hScope mode paramRes share range ret out → r ∈ ret →
      extLoans names env r = [] ∧ extLeases names env r = [] ∧
      l.resources.get r = some (.live (.capsule id))
  loanOwner : ∀ r, extLoans names env r ≠ [] → ∃ x, env x = .owned r
  leaseOwner : ∀ r, extLeases names env r ≠ [] → ∃ x, env x = .owned r

/-! ### Helper lemmas for `extLoans` / `extLeases` / `extAssign` -/

private theorem extAssign_same (env : Nat → ExtSlot) (x : Nat) (slot : ExtSlot) :
    extAssign env x slot x = slot := by simp [extAssign]

private theorem extAssign_other (env : Nat → ExtSlot) {x y : Nat} (slot : ExtSlot) (h : y ≠ x) :
    extAssign env x slot y = env y := by simp [extAssign, h]

private theorem filterMap_congr {f g : α → Option β} {xs : List α}
    (h : ∀ x ∈ xs, f x = g x) : xs.filterMap f = xs.filterMap g := by
  induction xs with
  | nil => rfl
  | cons a rest ih =>
    rw [List.filterMap_cons, List.filterMap_cons, h a List.mem_cons_self,
      ih fun x hx => h x (List.mem_cons_of_mem _ hx)]

private theorem extLoans_assign_other {names : List Nat} {x : Nat} (env : Nat → ExtSlot)
    (slot : ExtSlot) (r : Nat) (hout : x ∉ names) :
    extLoans names (extAssign env x slot) r = extLoans names env r :=
  filterMap_congr fun y hy => by
    rw [extAssign_other env slot (fun eq => hout (by subst eq; exact hy))]

private theorem extLeases_assign_other {names : List Nat} {x : Nat} (env : Nat → ExtSlot)
    (slot : ExtSlot) (r : Nat) (hout : x ∉ names) :
    extLeases names (extAssign env x slot) r = extLeases names env r :=
  filterMap_congr fun y hy => by
    rw [extAssign_other env slot (fun eq => hout (by subst eq; exact hy))]

private theorem extLoans_cons {names : List Nat} {x : Nat} (env : Nat → ExtSlot)
    (slot : ExtSlot) (r : Nat) (hout : x ∉ names) :
    extLoans (x :: names) (extAssign env x slot) r = (slot.loan r).toList ++ extLoans names env r := by
  have rest := extLoans_assign_other env slot r hout
  unfold extLoans at rest ⊢
  rw [List.filterMap_cons, extAssign_same, rest]
  cases slot.loan r <;> rfl

private theorem extLeases_cons {names : List Nat} {x : Nat} (env : Nat → ExtSlot)
    (slot : ExtSlot) (r : Nat) (hout : x ∉ names) :
    extLeases (x :: names) (extAssign env x slot) r =
      (slot.lease r).toList ++ extLeases names env r := by
  have rest := extLeases_assign_other env slot r hout
  unfold extLeases at rest ⊢
  rw [List.filterMap_cons, extAssign_same, rest]
  cases slot.lease r <;> rfl

private theorem extLoans_quiet {names : List Nat} (env : Nat → ExtSlot) (x r : Nat)
    (hnone : (env x).loan r = none) :
    extLoans names (extAssign env x .quiet) r = extLoans names env r :=
  filterMap_congr fun y _ => by
    by_cases h : y = x
    · subst h; rw [extAssign_same, hnone]; rfl
    · rw [extAssign_other env .quiet h]

private theorem extLeases_quiet {names : List Nat} (env : Nat → ExtSlot) (x r : Nat)
    (hnone : (env x).lease r = none) :
    extLeases names (extAssign env x .quiet) r = extLeases names env r :=
  filterMap_congr fun y _ => by
    by_cases h : y = x
    · subst h; rw [extAssign_same, hnone]; rfl
    · rw [extAssign_other env .quiet h]

private theorem extLoans_release {names : List Nat} (nd : names.Nodup) {x : Nat}
    (env : Nat → ExtSlot) (hin : x ∈ names) (r : Nat) :
    (extLoans names env r).Perm
      (((env x).loan r).toList ++ extLoans names (extAssign env x .quiet) r) := by
  induction names with
  | nil => simp at hin
  | cons a rest ih =>
    rw [List.nodup_cons] at nd
    by_cases ha : a = x
    · subst ha
      have same := extLoans_assign_other env .quiet r nd.1
      unfold extLoans at same ⊢
      rw [List.filterMap_cons, List.filterMap_cons, extAssign_same, same]
      cases (env a).loan r <;> simp [ExtSlot.loan]
    · have hrest : x ∈ rest := (List.mem_cons.mp hin).resolve_left (Ne.symm ha)
      have hih := ih nd.2 hrest
      unfold extLoans at hih ⊢
      rw [List.filterMap_cons, List.filterMap_cons, extAssign_other env .quiet ha]
      cases (env a).loan r with
      | none => exact hih
      | some e => exact (hih.cons e).trans List.perm_middle.symm

private theorem extLeases_release {names : List Nat} (nd : names.Nodup) {x : Nat}
    (env : Nat → ExtSlot) (hin : x ∈ names) (r : Nat) :
    (extLeases names env r).Perm
      (((env x).lease r).toList ++ extLeases names (extAssign env x .quiet) r) := by
  induction names with
  | nil => simp at hin
  | cons a rest ih =>
    rw [List.nodup_cons] at nd
    by_cases ha : a = x
    · subst ha
      have same := extLeases_assign_other env .quiet r nd.1
      unfold extLeases at same ⊢
      rw [List.filterMap_cons, List.filterMap_cons, extAssign_same, same]
      cases (env a).lease r <;> simp [ExtSlot.lease]
    · have hrest : x ∈ rest := (List.mem_cons.mp hin).resolve_left (Ne.symm ha)
      have hih := ih nd.2 hrest
      unfold extLeases at hih ⊢
      rw [List.filterMap_cons, List.filterMap_cons, extAssign_other env .quiet ha]
      cases (env a).lease r with
      | none => exact hih
      | some e => exact (hih.cons e).trans List.perm_middle.symm

private theorem ExtHolds.unnamed {names env scopes next l} (h : ExtHolds names env scopes next l)
    {x : Nat} (hx : x ∉ names) : env x = .quiet :=
  Classical.byContradiction fun hne => hx (h.named x hne)

private theorem ExtHolds.noChildResource {names env scopes next l}
    (h : ExtHolds names env scopes next l) {k id : Nat} (hnz : id ≠ 0) :
    l.resources.get k ≠ some (.live (.task id)) := by
  intro hget
  obtain ⟨x, hcar⟩ := h.carriedNamed k _ hget (by simp)
  cases hx : env x with
  | quiet => simp [hx, ExtSlot.carries] at hcar
  | owned r =>
    simp only [hx, ExtSlot.carries, List.mem_singleton] at hcar; subst hcar
    rcases h.ownedState x k hx with ⟨_, _, shares, _, hst⟩ | ⟨_, _, leases, _, hst⟩ | ⟨_, _, hst⟩
    · rw [hget] at hst; cases shares <;> simp [outLoan, hnz] at hst
    · rw [hget] at hst; cases leases <;> simp [outLease, hnz] at hst
    · rw [hget] at hst; simp [hnz] at hst
  | handle hid hsc md pr sh rg ret out =>
    simp only [hx, ExtSlot.carries] at hcar
    have hst := (h.capsuleState x hid hsc md pr sh rg ret out k hx hcar).2.2
    rw [hget] at hst; simp at hst

private theorem ExtHolds.res_below {names env scopes next l}
    (h : ExtHolds names env scopes next l) {r : Nat} {st : Resource}
    (hget : l.resources.get r = some st) : r < next := by
  rcases Nat.lt_or_ge r next with hlt | hge
  · exact hlt
  · simp [h.freshResource r hge] at hget

private theorem ExtHolds.owned_whole {names env scopes next l}
    (h : ExtHolds names env scopes next l) {x r : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = []) (hnw : extLeases names env r = []) :
    l.resources.get r = some (.live (.task 0)) := by
  rcases h.ownedState x r hown with ⟨h1, _⟩ | ⟨h1, _⟩ | ⟨_, _, hst⟩
  · exact absurd hnl h1
  · exact absurd hnw h1
  · exact hst

private theorem ExtHolds.owned_loans {names env scopes next l}
    (h : ExtHolds names env scopes next l) {x r : Nat} (hown : env x = .owned r)
    (hnw : extLeases names env r = []) :
    ∃ shares, shares.Perm (extLoans names env r) ∧ l.resources.get r = some (outLoan shares) := by
  rcases h.ownedState x r hown with ⟨_, _, shares, hp, hst⟩ | ⟨h1, _⟩ | ⟨hnl, _, hst⟩
  · exact ⟨shares, hp, hst⟩
  · exact absurd hnw h1
  · exact ⟨[], by simp [hnl], by simpa [outLoan] using hst⟩

private theorem ExtHolds.owned_leases {names env scopes next l}
    (h : ExtHolds names env scopes next l) {x r : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = []) :
    ∃ leases, leases.Perm (extLeases names env r) ∧ l.resources.get r = some (outLease leases) := by
  rcases h.ownedState x r hown with ⟨h1, _⟩ | ⟨_, _, leases, hp, hst⟩ | ⟨_, hnw, hst⟩
  · exact absurd hnl h1
  · exact ⟨leases, hp, hst⟩
  · exact ⟨[], by simp [hnw], by simpa [outLease] using hst⟩

private theorem ExtHolds.loan_holder_lt {names env scopes next l}
    (h : ExtHolds names env scopes next l) {r : Nat} {e : Holder × Nat}
    (he : e ∈ extLoans names env r) : ∃ id, e.1 = .borrower id ∧ id < next := by
  unfold extLoans at he
  rw [List.mem_filterMap] at he
  obtain ⟨x, _, hloan⟩ := he
  cases hx : env x with
  | handle id hsc mode pr sh rg ret out =>
    cases mode <;> simp only [hx, ExtSlot.loan, reduceCtorEq] at hloan
    split at hloan
    · simp only [Option.some.injEq] at hloan
      subst hloan
      exact ⟨id, rfl, (h.handle x id hsc .readLoan pr sh rg ret out hx).2.1⟩
    · cases hloan
  | _ => simp [hx, ExtSlot.loan] at hloan

private theorem ExtHolds.lease_holder_lt {names env scopes next l}
    (h : ExtHolds names env scopes next l) {r : Nat} {e : Holder × Range}
    (he : e ∈ extLeases names env r) : ∃ id, e.1 = .borrower id ∧ id < next := by
  unfold extLeases at he
  rw [List.mem_filterMap] at he
  obtain ⟨x, _, hlease⟩ := he
  cases hx : env x with
  | handle id hsc mode pr sh rg ret out =>
    cases mode <;> simp only [hx, ExtSlot.lease, reduceCtorEq] at hlease
    split at hlease
    · simp only [Option.some.injEq] at hlease
      subst hlease
      exact ⟨id, rfl, (h.handle x id hsc .writeLease pr sh rg ret out hx).2.1⟩
    · cases hlease
  | _ => simp [hx, ExtSlot.lease] at hlease

private theorem ExtHolds.skip {names env scopes next l} (h : ExtHolds names env scopes next l)
    {next' : Nat} (hle : next ≤ next') : ExtHolds names env scopes next' l where
  nodup := h.nodup
  named := h.named
  positive := by have := h.positive; omega
  scopesNonEmpty := h.scopesNonEmpty
  scopesNodup := h.scopesNodup
  scopesBelow := fun s hs => by have := h.scopesBelow s hs; omega
  root := h.root
  scopeOpen := h.scopeOpen
  scopeClosed := h.scopeClosed
  freshScope := fun k hk => h.freshScope k (by omega)
  freshTask := fun k hk => h.freshTask k (by omega)
  freshResource := fun k hk => h.freshResource k (by omega)
  freshReservation := fun k hk => h.freshReservation k (by omega)
  freshHandle := fun k hk => h.freshHandle k (by omega)
  resolved := h.resolved
  handleCreator := h.handleCreator
  handle := fun x id hsc md pr sh rg ret out hx => by
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle x id hsc md pr sh rg ret out hx
    exact ⟨h1, by omega, h3, h4, h5, h6, fun r hr => by have := h7 r hr; omega⟩
  handleNamed := h.handleNamed
  taskNamed := h.taskNamed
  childOnce := h.childOnce
  carriedOnce := h.carriedOnce
  carriedNamed := h.carriedNamed
  ownedState := h.ownedState
  capsuleState := h.capsuleState
  loanOwner := h.loanOwner
  leaseOwner := h.leaseOwner

private theorem ExtHolds.resolve_resv {names env scopes next l}
    (h : ExtHolds names env scopes next l) {record : Reservation}
    (hsettled : record.progress ≠ .pending) :
    ExtHolds names env scopes (next + 1)
      { l with reservations := l.reservations.set next record } := by
  have hs := h.skip (next' := next + 1) (by omega)
  exact { hs with
    freshReservation := fun k hk => by
      have hne : k ≠ next := by omega
      simp [Table.get_set, hne, h.freshReservation k (by omega)]
    resolved := fun k rec hget => by
      simp only [Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; exact hget ▸ hsettled
      · exact h.resolved k rec hget }

/-! ### Per-statement ledger preservation theorems -/

theorem ExtHolds.atEntry (rootScope : Nat) :
    ∃ l, replay TaskLedger.initial [.enterScope 0 rootScope] = .ok (l, []) ∧
      ExtHolds [] (fun _ => .quiet) [rootScope] (rootScope + 1) l := by
  let l : Ledger :=
    { TaskLedger.initial with
      scopes := TaskLedger.initial.scopes.set rootScope ⟨0, none, true⟩
      tasks := TaskLedger.initial.setScopes 0 [rootScope] }
  refine ⟨l, ?_, ?_⟩
  · simp [replay, step, Ledger.enterScope, Ledger.active, Ledger.openScopes,
      TaskLedger.initial, Table.get, Bind.bind, Except.bind, Except.map, l]
  · refine {
      nodup := List.nodup_nil
      named := fun _ h => absurd rfl h
      positive := by omega
      scopesNonEmpty := by simp
      scopesNodup := by simp
      scopesBelow := fun s hs => by simp at hs; omega
      root := by simp [l, Ledger.setScopes, TaskLedger.initial, Table.get, Table.get_set]
      scopeOpen := fun s hs => by
        simp only [List.mem_singleton] at hs; subst hs
        exact ⟨none, by simp [l, Table.get_set]⟩
      scopeClosed := fun k rec hget _ => by
        simp only [l, TaskLedger.initial, Table.get_set] at hget
        split at hget
        · next hk => simp [hk]
        · simp [Table.get] at hget
      freshScope := fun k hk => by
        have hne : k ≠ rootScope := by omega
        simp [l, TaskLedger.initial, Table.get_set, hne, Table.get]
      freshTask := fun k hk => by
        have hne : k ≠ 0 := by omega
        simp [l, Ledger.setScopes, TaskLedger.initial, Table.get, Table.get_set, hne]
      freshResource := fun k _ => by simp [l, TaskLedger.initial, Table.get]
      freshReservation := fun k _ => by simp [l, TaskLedger.initial, Table.get]
      freshHandle := fun k _ => by simp [l, TaskLedger.initial, Table.get]
      resolved := fun k rec hget => by simp [l, TaskLedger.initial, Table.get] at hget
      handleCreator := fun k rec hget => by simp [l, TaskLedger.initial, Table.get] at hget
      handle := fun _ _ _ _ _ _ _ _ _ h => by cases h
      handleNamed := fun k rec hget => by simp [l, TaskLedger.initial, Table.get] at hget
      taskNamed := fun k rec hget hnz => by
        simp [l, Ledger.setScopes, TaskLedger.initial, Table.get, Table.get_set, hnz] at hget
      childOnce := fun _ _ _ h => by simp [ExtSlot.child] at h
      carriedOnce := fun _ _ _ h => by simp [ExtSlot.carries] at h
      carriedNamed := fun r st hget => by simp [l, TaskLedger.initial, Table.get] at hget
      ownedState := fun _ _ h => by cases h
      capsuleState := fun _ _ _ _ _ _ _ _ _ _ h => by cases h
      loanOwner := fun _ h => by simp [extLoans] at h
      leaseOwner := fun _ h => by simp [extLeases] at h }

theorem ExtHolds.alloc {names env scopes next l} (h : ExtHolds names env scopes next l)
    {x : Nat} (hx : x ∉ names) :
    ∃ m, replay l [.acquire 0 next] = .ok (m, []) ∧
      ExtHolds (x :: names) (extAssign env x (.owned next)) scopes (next + 1) m := by
  let m := l.put next (.live (.task 0))
  have hrun : replay l [.acquire 0 next] = .ok (m, []) := by
    simp [replay, step, Ledger.acquire, Ledger.active, h.root, h.freshResource next (Nat.le_refl _),
      Bind.bind, Except.bind, Except.map, m]
  have hloans : ∀ r, extLoans (x :: names) (extAssign env x (.owned next)) r = extLoans names env r :=
    fun r => by simp [extLoans_cons env (.owned next) r hx, ExtSlot.loan]
  have hleases : ∀ r, extLeases (x :: names) (extAssign env x (.owned next)) r = extLeases names env r :=
    fun r => by simp [extLeases_cons env (.owned next) r hx, ExtSlot.lease]
  have hnoLoanNext : extLoans names env next = [] := by
    by_cases he : extLoans names env next = []
    · exact he
    · obtain ⟨y, hy⟩ := h.loanOwner next he
      rcases h.ownedState y next hy with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource next (Nat.le_refl _)] at hget
  have hnoLeaseNext : extLeases names env next = [] := by
    by_cases he : extLeases names env next = []
    · exact he
    · obtain ⟨y, hy⟩ := h.leaseOwner next he
      rcases h.ownedState y next hy with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource next (Nat.le_refl _)] at hget
  have hnotCar : ∀ y, next ∉ (env y).carries := by
    intro y hcar
    cases hy : env y with
    | quiet => simp [hy, ExtSlot.carries] at hcar
    | owned r =>
      simp only [hy, ExtSlot.carries, List.mem_singleton] at hcar; subst hcar
      rcases h.ownedState y next hy with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource next (Nat.le_refl _)] at hget
    | handle hid hsc md pr sh rg ret out =>
      simp only [hy, ExtSlot.carries] at hcar
      have hget := (h.capsuleState y hid hsc md pr sh rg ret out next hy hcar).2.2
      simp [h.freshResource next (Nat.le_refl _)] at hget
  have hskip := h.skip (next' := next + 1) (by omega)
  refine ⟨m, hrun, {
    nodup := List.nodup_cons.mpr ⟨hx, h.nodup⟩
    named := fun z hne => by
      by_cases hz : z = x
      · exact hz ▸ List.mem_cons_self
      · rw [extAssign_other env _ hz] at hne
        exact List.mem_cons_of_mem _ (h.named z hne)
    positive := hskip.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := hskip.scopesBelow
    root := h.root
    scopeOpen := h.scopeOpen
    scopeClosed := h.scopeClosed
    freshScope := hskip.freshScope
    freshTask := hskip.freshTask
    freshResource := fun k hk => by
      have hne : k ≠ next := by omega
      simp [m, Ledger.put, Table.get_set, hne, h.freshResource k (by omega)]
    freshReservation := hskip.freshReservation
    freshHandle := hskip.freshHandle
    resolved := h.resolved
    handleCreator := h.handleCreator
    handle := fun z id hsc md pr sh rg ret out hz => by
      by_cases hzx : z = x
      · subst hzx; simp [extAssign_same] at hz
      · rw [extAssign_other env _ hzx] at hz
        exact hskip.handle z id hsc md pr sh rg ret out hz
    handleNamed := fun k rec hget hopen => by
      obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
      have hzx : z ≠ x := fun eq => by rw [eq, h.unnamed hx] at hz; simp [ExtSlot.child] at hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    taskNamed := fun k rec hget hnz hph => by
      obtain ⟨z, hz⟩ := h.taskNamed k rec hget hnz hph
      have hzx : z ≠ x := fun eq => by rw [eq, h.unnamed hx] at hz; simp [ExtSlot.child] at hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    childOnce := fun a b k ha hb => by
      have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.child] at ha
      have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.child] at hb
      rw [extAssign_other env _ hax] at ha; rw [extAssign_other env _ hbx] at hb
      exact h.childOnce a b k ha hb
    carriedOnce := fun a b r ha hb => by
      by_cases hax : a = x <;> by_cases hbx : b = x
      · rw [hax, hbx]
      · subst hax
        simp only [extAssign_same, ExtSlot.carries, List.mem_singleton] at ha; subst ha
        rw [extAssign_other env _ hbx] at hb
        exact absurd hb (hnotCar b)
      · subst hbx
        simp only [extAssign_same, ExtSlot.carries, List.mem_singleton] at hb; subst hb
        rw [extAssign_other env _ hax] at ha
        exact absurd ha (hnotCar a)
      · rw [extAssign_other env _ hax] at ha; rw [extAssign_other env _ hbx] at hb
        exact h.carriedOnce a b r ha hb
    carriedNamed := fun r st hget hlive => by
      by_cases hr : r = next
      · subst hr; exact ⟨x, by simp [extAssign_same, ExtSlot.carries]⟩
      · simp only [m, Ledger.put, Table.get_set, hr, ite_false] at hget
        obtain ⟨z, hz⟩ := h.carriedNamed r st hget hlive
        have hzx : z ≠ x := fun eq => by rw [eq, h.unnamed hx] at hz; simp [ExtSlot.carries] at hz
        exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    ownedState := fun z r hz => by
      rw [hloans, hleases]
      by_cases hzx : z = x
      · subst hzx
        simp only [extAssign_same, ExtSlot.owned.injEq] at hz; subst hz
        exact .inr (.inr ⟨hnoLoanNext, hnoLeaseNext, by simp [m, Ledger.put, Table.get_set]⟩)
      · rw [extAssign_other env _ hzx] at hz
        have hrne : r ≠ next := fun eq => hnotCar z (by simp [hz, eq, ExtSlot.carries])
        simpa [m, Ledger.put, Table.get_set, hrne] using h.ownedState z r hz
    capsuleState := fun z id hsc md pr sh rg ret out r hz hr => by
      rw [hloans, hleases]
      have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other env _ hzx] at hz
      have hrne : r ≠ next := fun eq => by subst eq; exact hnotCar z (by simp [hz, ExtSlot.carries, hr])
      simpa [m, Ledger.put, Table.get_set, hrne] using
        h.capsuleState z id hsc md pr sh rg ret out r hz hr
    loanOwner := fun r hne => by
      rw [hloans] at hne
      obtain ⟨z, hz⟩ := h.loanOwner r hne
      have hzx : z ≠ x := fun eq => by rw [eq, h.unnamed hx] at hz; cases hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    leaseOwner := fun r hne => by
      rw [hleases] at hne
      obtain ⟨z, hz⟩ := h.leaseOwner r hne
      have hzx : z ≠ x := fun eq => by rw [eq, h.unnamed hx] at hz; cases hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩ }⟩

theorem ExtHolds.read {names env scopes next l} (h : ExtHolds names env scopes next l)
    {x r : Nat} (hown : env x = .owned r) (hnw : extLeases names env r = []) :
    replay l [.read 0 r] = .ok (l, []) := by
  obtain ⟨shares, hperm, hst⟩ := h.owned_loans hown hnw
  have hok : l.read 0 r = .ok () := by
    cases shares with
    | nil =>
      simp only [outLoan] at hst
      simp [Ledger.read, Ledger.active, h.root, hst, Bind.bind, Except.bind]
    | cons first rest =>
      simp only [outLoan] at hst
      have hall : (first :: rest).all (fun e => e.1 matches .borrower _) = true := by
        refine List.all_eq_true.mpr fun e he => ?_
        obtain ⟨id, hid, _⟩ := h.loan_holder_lt (hperm.mem_iff.mp he)
        simp [hid]
      simp only [Ledger.read, Ledger.active, h.root, hst, Bind.bind, Except.bind, ite_true]
      split
      · rfl
      · split
        · rfl
        · next no => exact absurd ⟨trivial, hall⟩ no
  simp [replay, step, hok, Except.map]

theorem ExtHolds.write {names env scopes next l} (h : ExtHolds names env scopes next l)
    {x r : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = []) (hnw : extLeases names env r = []) :
    replay l [.use 0 r] = .ok (l, []) := by
  have hst := h.owned_whole hown hnl hnw
  simp [replay, step, Ledger.use, Ledger.active, h.root, hst, Bind.bind, Except.bind, Except.map]

theorem ExtHolds.drop {names env scopes next l} (h : ExtHolds names env scopes next l)
    {x r : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = []) (hnw : extLeases names env r = []) :
    ∃ m, replay l [.use 0 r, .drop 0 r] = .ok (m, []) ∧
      ExtHolds names (extAssign env x .quiet) scopes next m := by
  have hst := h.owned_whole hown hnl hnw
  let m := l.put r .dropped
  have huse : l.use 0 r = .ok () := by
    simp [Ledger.use, Ledger.active, h.root, hst, Bind.bind, Except.bind]
  have hrun : replay l [.use 0 r, .drop 0 r] = .ok (m, []) := by
    simp [replay, step, Ledger.release, huse, Bind.bind, Except.bind, Except.map, m]
  have hloans : ∀ k, extLoans names (extAssign env x .quiet) k = extLoans names env k :=
    fun k => extLoans_quiet env x k (by simp [hown, ExtSlot.loan])
  have hleases : ∀ k, extLeases names (extAssign env x .quiet) k = extLeases names env k :=
    fun k => extLeases_quiet env x k (by simp [hown, ExtSlot.lease])
  refine ⟨m, hrun, {
    nodup := h.nodup
    named := fun z hne => by
      by_cases hzx : z = x
      · subst hzx; simp [extAssign_same] at hne
      · rw [extAssign_other env _ hzx] at hne; exact h.named z hne
    positive := h.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := h.scopesBelow
    root := h.root
    scopeOpen := h.scopeOpen
    scopeClosed := h.scopeClosed
    freshScope := h.freshScope
    freshTask := h.freshTask
    freshResource := fun k hk => by
      have hrlt := h.res_below hst
      have hne : k ≠ r := by omega
      simp [m, Ledger.put, Table.get_set, hne, h.freshResource k hk]
    freshReservation := h.freshReservation
    freshHandle := h.freshHandle
    resolved := h.resolved
    handleCreator := h.handleCreator
    handle := fun z id hsc md pr sh rg ret out hz => by
      have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other env _ hzx] at hz
      exact h.handle z id hsc md pr sh rg ret out hz
    handleNamed := fun k rec hget hopen => by
      obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
      have hzx : z ≠ x := fun eq => by rw [eq, hown] at hz; simp [ExtSlot.child] at hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    taskNamed := fun k rec hget hnz hph => by
      obtain ⟨z, hz⟩ := h.taskNamed k rec hget hnz hph
      have hzx : z ≠ x := fun eq => by rw [eq, hown] at hz; simp [ExtSlot.child] at hz
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    childOnce := fun a b k ha hb => by
      have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.child] at ha
      have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.child] at hb
      rw [extAssign_other env _ hax] at ha; rw [extAssign_other env _ hbx] at hb
      exact h.childOnce a b k ha hb
    carriedOnce := fun a b k ha hb => by
      have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.carries] at ha
      have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.carries] at hb
      rw [extAssign_other env _ hax] at ha; rw [extAssign_other env _ hbx] at hb
      exact h.carriedOnce a b k ha hb
    carriedNamed := fun k st hget hlive => by
      by_cases hkr : k = r
      · subst hkr; simp [m, Ledger.put, Table.get_set] at hget; exact absurd hget.symm hlive
      · simp only [m, Ledger.put, Table.get_set, hkr, ite_false] at hget
        obtain ⟨z, hz⟩ := h.carriedNamed k st hget hlive
        have hzx : z ≠ x := fun eq => by
          rw [eq, hown] at hz; simp [ExtSlot.carries] at hz; exact hkr hz
        exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    ownedState := fun z k hz => by
      rw [hloans, hleases]
      have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other env _ hzx] at hz
      have hkr : k ≠ r := fun eq => hzx (h.carriedOnce z x r (by simp [hz, eq, ExtSlot.carries])
        (by simp [hown, ExtSlot.carries]))
      simpa [m, Ledger.put, Table.get_set, hkr] using h.ownedState z k hz
    capsuleState := fun z id hsc md pr sh rg ret out k hz hk => by
      rw [hloans, hleases]
      have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other env _ hzx] at hz
      have hkr : k ≠ r := fun eq => by
        subst eq
        exact hzx (h.carriedOnce z x k (by simp [hz, ExtSlot.carries, hk])
          (by simp [hown, ExtSlot.carries]))
      simpa [m, Ledger.put, Table.get_set, hkr] using
        h.capsuleState z id hsc md pr sh rg ret out k hz hk
    loanOwner := fun k hne => by
      rw [hloans] at hne
      obtain ⟨z, hz⟩ := h.loanOwner k hne
      have hzx : z ≠ x := fun eq => by
        rw [eq, hown, ExtSlot.owned.injEq] at hz; exact hne (hz ▸ hnl)
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩
    leaseOwner := fun k hne => by
      rw [hleases] at hne
      obtain ⟨z, hz⟩ := h.leaseOwner k hne
      have hzx : z ≠ x := fun eq => by
        rw [eq, hown, ExtSlot.owned.injEq] at hz; exact hne (hz ▸ hnw)
      exact ⟨z, by rw [extAssign_other env _ hzx]; exact hz⟩ }⟩

theorem ExtHolds.enterScope {names env scopes next l} (h : ExtHolds names env scopes next l) :
    ∃ m, replay l [.enterScope 0 next] = .ok (m, []) ∧
      ExtHolds names env (next :: scopes) (next + 1) m := by
  let m : Ledger :=
    { l with
      scopes := l.scopes.set next ⟨0, scopes.head?, true⟩
      tasks := l.setScopes 0 (next :: scopes) }
  have hrun : replay l [.enterScope 0 next] = .ok (m, []) := by
    simp [replay, step, Ledger.enterScope, Ledger.active, Ledger.openScopes, h.root,
      h.freshScope next (Nat.le_refl _), Bind.bind, Except.bind, Except.map, m]
  have hnotIn : next ∉ scopes := fun hin => by have := h.scopesBelow next hin; omega
  have hskip := h.skip (next' := next + 1) (by omega)
  have htaskOther : ∀ k, k ≠ 0 → m.tasks.get k = l.tasks.get k := fun k hnz => by
    simp [m, Ledger.setScopes, h.root, Table.get_set, hnz]
  refine ⟨m, hrun, {
    nodup := h.nodup
    named := h.named
    positive := hskip.positive
    scopesNonEmpty := by simp
    scopesNodup := List.nodup_cons.mpr ⟨hnotIn, h.scopesNodup⟩
    scopesBelow := fun s hs => by
      rcases List.mem_cons.mp hs with rfl | hs
      · omega
      · exact hskip.scopesBelow s hs
    root := by simp [m, Ledger.setScopes, h.root, Table.get_set]
    scopeOpen := fun s hs => by
      rcases List.mem_cons.mp hs with rfl | hs
      · exact ⟨scopes.head?, by simp [m, Table.get_set]⟩
      · have hne : s ≠ next := fun eq => hnotIn (eq ▸ hs)
        simpa [m, Table.get_set, hne] using h.scopeOpen s hs
    scopeClosed := fun k rec hget hact => by
      simp only [m, Table.get_set] at hget
      split at hget
      · next hk => exact hk ▸ List.mem_cons_self
      · exact List.mem_cons_of_mem _ (h.scopeClosed k rec hget hact)
    freshScope := fun k hk => by
      have hne : k ≠ next := by omega
      simp [m, Table.get_set, hne, h.freshScope k (by omega)]
    freshTask := fun k hk => by
      have hnz : k ≠ 0 := by have := h.positive; omega
      rw [htaskOther k hnz]; exact hskip.freshTask k hk
    freshResource := hskip.freshResource
    freshReservation := hskip.freshReservation
    freshHandle := hskip.freshHandle
    resolved := h.resolved
    handleCreator := h.handleCreator
    handle := fun x id hsc md pr sh rg ret out hx => by
      obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := hskip.handle x id hsc md pr sh rg ret out hx
      exact ⟨h1, h2, List.mem_cons_of_mem _ h3, h4, by rw [htaskOther id h1]; exact h5, h6, h7⟩
    handleNamed := h.handleNamed
    taskNamed := fun k rec hget hnz hph => by
      rw [htaskOther k hnz] at hget; exact h.taskNamed k rec hget hnz hph
    childOnce := h.childOnce
    carriedOnce := h.carriedOnce
    carriedNamed := h.carriedNamed
    ownedState := h.ownedState
    capsuleState := h.capsuleState
    loanOwner := h.loanOwner
    leaseOwner := h.leaseOwner }⟩

private theorem ExtHolds.not_busy_of_no_handle {names env scopes next l}
    (h : ExtHolds names env scopes next l) {s : Nat}
    (hno : scopeHasHandle names env s = false) : l.busy s = false := by
  have hresv : l.reservations.any (fun _ r => r.scope == s && r.progress == .pending) = false := by
    rw [Table.any_eq_false]
    intro k rec hget
    have hnp := h.resolved k rec hget
    simp [hnp]
  have hhan : l.handles.any (fun _ rec => rec.scope == s && !rec.consumed) = false := by
    rw [Table.any_eq_false]
    intro k rec hget
    cases hcons : rec.consumed
    · obtain ⟨x, hx⟩ := h.handleNamed k rec hget hcons
      cases hslot : env x with
      | handle id hsc md pr sh rg ret out =>
        simp only [hslot, ExtSlot.child, Option.some.injEq] at hx; subst hx
        have hrec := (h.handle x id hsc md pr sh rg ret out hslot).2.2.2.1
        rw [hrec, Option.some.injEq] at hget; subst hget
        have hxin : x ∈ names := h.named x (by simp [hslot])
        have hfalse := List.any_eq_false.mp hno x hxin
        simp [hslot, ExtSlot.inScope, extHandleOf] at hfalse ⊢
        exact hfalse
      | _ => simp [hslot, ExtSlot.child] at hx
    · simp
  simp [Ledger.busy, hresv, hhan]

theorem ExtHolds.exitScope {names env s s' tail next l}
    (h : ExtHolds names env (s :: s' :: tail) next l)
    (hno : scopeHasHandle names env s = false) :
    ∃ m, replay l [.exitScope 0 s] = .ok (m, []) ∧
      ExtHolds names env (s' :: tail) next m := by
  obtain ⟨parent, hsc⟩ := h.scopeOpen s List.mem_cons_self
  have hnb := h.not_busy_of_no_handle hno
  let m : Ledger :=
    { l with
      scopes := l.scopes.set s ⟨0, parent, false⟩
      tasks := l.setScopes 0 (s' :: tail) }
  have hrun : replay l [.exitScope 0 s] = .ok (m, []) := by
    simp [replay, step, Ledger.exitScope, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
      h.root, hsc, hnb, Bind.bind, Except.bind, Except.map, m]
  have hnd := List.nodup_cons.mp h.scopesNodup
  have htaskOther : ∀ k, k ≠ 0 → m.tasks.get k = l.tasks.get k := fun k hnz => by
    simp [m, Ledger.setScopes, h.root, Table.get_set, hnz]
  refine ⟨m, hrun, {
    nodup := h.nodup
    named := h.named
    positive := h.positive
    scopesNonEmpty := by simp
    scopesNodup := hnd.2
    scopesBelow := fun q hq => h.scopesBelow q (List.mem_cons_of_mem _ hq)
    root := by simp [m, Ledger.setScopes, h.root, Table.get_set]
    scopeOpen := fun q hq => by
      have hne : q ≠ s := fun eq => hnd.1 (eq ▸ hq)
      simpa [m, Table.get_set, hne] using h.scopeOpen q (List.mem_cons_of_mem _ hq)
    scopeClosed := fun k rec hget hact => by
      simp only [m, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; cases hact
      · next hne =>
        exact (List.mem_cons.mp (h.scopeClosed k rec hget hact)).resolve_left hne
    freshScope := fun k hk => by
      have hslt := h.scopesBelow s List.mem_cons_self
      have hne : k ≠ s := by omega
      simp [m, Table.get_set, hne, h.freshScope k hk]
    freshTask := fun k hk => by
      have hnz : k ≠ 0 := by have := h.positive; omega
      rw [htaskOther k hnz]; exact h.freshTask k hk
    freshResource := h.freshResource
    freshReservation := h.freshReservation
    freshHandle := h.freshHandle
    resolved := h.resolved
    handleCreator := h.handleCreator
    handle := fun x id hsc md pr sh rg ret out hx => by
      obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle x id hsc md pr sh rg ret out hx
      have hxin : x ∈ names := h.named x (by simp [hx])
      have hfalse := List.any_eq_false.mp hno x hxin
      simp only [hx, ExtSlot.inScope] at hfalse
      have hne : hsc ≠ s := fun eq => by simp [eq] at hfalse
      have hsc' : hsc ∈ s' :: tail := (List.mem_cons.mp h3).resolve_left hne
      exact ⟨h1, h2, hsc', h4, by rw [htaskOther id h1]; exact h5, h6, h7⟩
    handleNamed := h.handleNamed
    taskNamed := fun k rec hget hnz hph => by
      rw [htaskOther k hnz] at hget; exact h.taskNamed k rec hget hnz hph
    childOnce := h.childOnce
    carriedOnce := h.carriedOnce
    carriedNamed := h.carriedNamed
    ownedState := h.ownedState
    capsuleState := h.capsuleState
    loanOwner := h.loanOwner
    leaseOwner := h.leaseOwner }⟩

theorem ExtHolds.close {names env s next l} (h : ExtHolds names env [s] next l)
    (hquiet : allQuiet names env = true) :
    ∃ m, replay l [.exitScope 0 s] = .ok (m, []) ∧ m.settled [] = true := by
  have hallQ : ∀ x, env x = .quiet := fun x => by
    by_cases hin : x ∈ names
    · simpa using List.all_eq_true.mp hquiet x hin
    · exact h.unnamed hin
  have hno : scopeHasHandle names env s = false := by
    refine List.any_eq_false.mpr fun x _ => by simp [hallQ x, ExtSlot.inScope]
  obtain ⟨parent, hsc⟩ := h.scopeOpen s List.mem_cons_self
  have hnb := h.not_busy_of_no_handle hno
  let m : Ledger :=
    { l with
      scopes := l.scopes.set s ⟨0, parent, false⟩
      tasks := l.setScopes 0 [] }
  have hrun : replay l [.exitScope 0 s] = .ok (m, []) := by
    simp [replay, step, Ledger.exitScope, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
      h.root, hsc, hnb, Bind.bind, Except.bind, Except.map, m]
  refine ⟨m, hrun, ?_⟩
  have hscopes : m.scopes.any (fun _ sc => sc.active) = false := by
    rw [Table.any_eq_false]
    intro k rec hget
    simp only [m, Table.get_set] at hget
    split at hget
    · simp only [Option.some.injEq] at hget; subst hget; rfl
    · next hne =>
      cases hact : rec.active
      · rfl
      · have hin := h.scopeClosed k rec hget hact
        simp [hne] at hin
  have hresv : m.reservations.any (fun _ r => r.progress == .pending) = false := by
    rw [Table.any_eq_false]
    intro k rec hget
    simp [h.resolved k rec hget]
  have hhan : m.handles.any (fun _ rec => !rec.consumed) = false := by
    rw [Table.any_eq_false]
    intro k rec hget
    cases hc : rec.consumed
    · obtain ⟨x, hx⟩ := h.handleNamed k rec hget hc
      simp [hallQ x, ExtSlot.child] at hx
    · rfl
  have htasks : m.tasks.any (fun t rec => t != 0 && rec.phase != .joined) = false := by
    rw [Table.any_eq_false]
    intro t rec hget
    by_cases ht : t = 0
    · simp [ht]
    · simp only [m, Ledger.setScopes, h.root, Table.get_set, ht, ite_false] at hget
      cases hp : rec.phase == .joined
      · obtain ⟨x, hx⟩ := h.taskNamed t rec hget ht (by simpa using hp)
        simp [hallQ x, ExtSlot.child] at hx
      · have hpeq : rec.phase = .joined := by simpa using hp
        simp [hpeq]
  have hres : m.resources.any (fun _ st => st != .dropped) = false := by
    rw [Table.any_eq_false]
    intro r st hget
    cases hd : st == .dropped
    · obtain ⟨x, hx⟩ := h.carriedNamed r st hget (by simpa using hd)
      simp [hallQ x, ExtSlot.carries] at hx
    · have hdeq : st = .dropped := by simpa using hd
      simp [hdeq]
  simp [Ledger.settled, hscopes, hresv, hhan, htasks, hres]

/-! ### Child execution helper shared by `spawn`, `share`, and `lease` -/

private theorem replay_childSteps {l : Ledger} {w : WorkerSpec} (wf : w.wellFormed = true)
    {id paramRes : Nat}
    (hidNz : id ≠ 0) (hparamLt : paramRes < childFreshBase w id)
    (hparamNeScratch : w.scratch = true → paramRes ≠ id + 1 + (if w.nestedScope then 1 else 0))
    (htask : l.tasks.get id = some ⟨.active, [], none⟩)
    (hscopeFresh : w.nestedScope = true → l.scopes.get (id + 1) = none)
    (hnoHandleInScope : w.nestedScope = true →
      ∀ k rec, l.handles.get k = some rec → rec.consumed = false → rec.scope ≠ id + 1)
    (hscratchFresh : w.scratch = true →
      l.resources.get (id + 1 + (if w.nestedScope then 1 else 0)) = none)
    (hfreshRes : ∀ r, childFreshBase w id ≤ r → r < id + childSpan w → l.resources.get r = none)
    (hparamState : w.mode = .owned → l.resources.get paramRes = some (.live (.task id)))
    (honlyParam : ∀ k, l.resources.get k = some (.live (.task id)) →
      w.mode = .owned ∧ k = paramRes)
    (hnoPending : ∀ k rec, l.reservations.get k = some rec → rec.progress ≠ .pending)
    (hhandleCreator : ∀ k rec, l.handles.get k = some rec → rec.creator = 0) :
    let (out, ret) := w.result.instantiate paramRes (childFreshBase w id)
    let scratchId := id + 1 + (if w.nestedScope then 1 else 0)
    ∃ m, replay l (extChildSteps w id paramRes) = .ok (m, []) ∧
      (∀ k, m.tasks.get k = if k = id then some ⟨.completed, [], some ⟨out, ret⟩⟩
        else l.tasks.get k) ∧
      (∀ k, m.scopes.get k = if w.nestedScope = true ∧ k = id + 1 then some ⟨id, none, false⟩
        else l.scopes.get k) ∧
      m.reservations = l.reservations ∧
      m.handles = l.handles ∧
      (∀ k, m.resources.get k =
        if k ∈ ret then some (.live (.capsule id))
        else if w.mode = .owned ∧ !w.result.usesParam ∧ k = paramRes then some .dropped
        else if w.scratch = true ∧ k = scratchId then some .dropped
        else l.resources.get k) := by
  have ip := instantiate_props wf hparamLt
  rcases hi : w.result.instantiate paramRes (childFreshBase w id) with ⟨out, ret⟩
  rw [hi] at ip
  obtain ⟨hnonEmpty, hnames, hndRet, huseOwned, hmemRet⟩ := ip
  let scopeId := id + 1
  let scratchId := id + 1 + (if w.nestedScope then 1 else 0)
  let freshBase := childFreshBase w id
  let freshIds := List.range' freshBase w.result.freshCount
  -- Phase 1: optional child nested scope
  let l1 : Ledger := if w.nestedScope then
      { l with
        scopes := l.scopes.set scopeId ⟨id, none, false⟩
        tasks := l.tasks.set id ⟨.active, [], none⟩ }
    else l
  have s1 : replay l (if w.nestedScope then [.enterScope id scopeId, .exitScope id scopeId] else []) =
      .ok (l1, []) := by
    cases hs : w.nestedScope
    · simp [l1, hs, replay]
    · simp only [hs, ite_true, l1]
      have hscFresh := hscopeFresh hs
      have hstep1 : step l (.enterScope id scopeId) =
          .ok ({ l with
            scopes := l.scopes.set scopeId ⟨id, none, true⟩
            tasks := l.setScopes id [scopeId] }, []) := by
        simp [step, Ledger.enterScope, Ledger.active, Ledger.openScopes, htask, scopeId, hscFresh,
          Bind.bind, Except.bind, Except.map]
      have hgetId : (l.setScopes id [scopeId]).get id = some ⟨.active, [scopeId], none⟩ := by
        simp [Ledger.setScopes, htask, Table.get_set]
      have hnb : ({ l with
            scopes := l.scopes.set scopeId ⟨id, none, true⟩
            tasks := l.setScopes id [scopeId] } : Ledger).busy scopeId = false := by
        have hr : l.reservations.any (fun _ r => r.scope == scopeId && r.progress == .pending) = false := by
          rw [Table.any_eq_false]; intro k rec hget; simp [hnoPending k rec hget]
        have hh : l.handles.any (fun _ h => h.scope == scopeId && !h.consumed) = false := by
          rw [Table.any_eq_false]; intro k rec hget
          cases hc : rec.consumed
          · have hne := hnoHandleInScope hs k rec hget hc
            simp [scopeId, hne]
          · simp
        simp [Ledger.busy, hr, hh]
      have hscSet : (l.scopes.set scopeId ⟨id, none, true⟩).set scopeId ⟨id, none, false⟩ =
          l.scopes.set scopeId ⟨id, none, false⟩ := by
        simp [Table.set, List.filter_filter]
      have htaskSet : ({ l with
            scopes := l.scopes.set scopeId ⟨id, none, true⟩
            tasks := l.setScopes id [scopeId] } : Ledger).setScopes id [] =
          l.tasks.set id ⟨.active, [], none⟩ := by
        simp [Ledger.setScopes, htask, Table.set, Table.get, List.filter_filter]
      have hstep2 : step { l with
            scopes := l.scopes.set scopeId ⟨id, none, true⟩
            tasks := l.setScopes id [scopeId] } (.exitScope id scopeId) =
          .ok ({ l with
            scopes := l.scopes.set scopeId ⟨id, none, false⟩
            tasks := l.tasks.set id ⟨.active, [], none⟩ }, []) := by
        have hopen : ({ l with
              scopes := l.scopes.set scopeId ⟨id, none, true⟩
              tasks := l.setScopes id [scopeId] } : Ledger).openScopes id = [scopeId] := by
          simp [Ledger.openScopes, hgetId]
        have hown : ({ l with
              scopes := l.scopes.set scopeId ⟨id, none, true⟩
              tasks := l.setScopes id [scopeId] } : Ledger).ownedScope id scopeId = .ok () := by
          simp [Ledger.ownedScope, Ledger.active, hgetId, Table.get_set, Bind.bind, Except.bind]
        have hexit : ({ l with
              scopes := l.scopes.set scopeId ⟨id, none, true⟩
              tasks := l.setScopes id [scopeId] } : Ledger).exitScope id scopeId =
            .ok { l with
              scopes := l.scopes.set scopeId ⟨id, none, false⟩
              tasks := l.tasks.set id ⟨.active, [], none⟩ } := by
          unfold Ledger.exitScope
          rw [hown, hopen, hnb]
          simp [Table.get_set, hscSet, htaskSet, Bind.bind, Except.bind]
        simp [step, hexit, Except.map]
      exact replay_step (a := []) hstep1 (replay_step (a := []) hstep2 rfl)
  have l1_tasks : ∀ k, l1.tasks.get k = l.tasks.get k := fun k => by
    cases hs : w.nestedScope
    · simp [l1, hs]
    · by_cases hk : k = id
      · subst hk; simp [l1, hs, Table.get_set, htask]
      · simp [l1, hs, Table.get_set, hk]
  have l1_scopes : ∀ k, l1.scopes.get k =
      if w.nestedScope = true ∧ k = scopeId then some ⟨id, none, false⟩ else l.scopes.get k := fun k => by
    cases hs : w.nestedScope
    · simp [l1, hs]
    · by_cases hk : k = scopeId <;> simp [l1, hs, Table.get_set, hk]
  have l1_resv : l1.reservations = l.reservations := by cases hs : w.nestedScope <;> simp [l1, hs]
  have l1_han : l1.handles = l.handles := by cases hs : w.nestedScope <;> simp [l1, hs]
  have l1_res : l1.resources = l.resources := by cases hs : w.nestedScope <;> simp [l1, hs]
  -- Phase 2: optional scratch acquire + drop
  let l2 : Ledger := if w.scratch then l1.put scratchId .dropped else l1
  have s2 : replay l1 (if w.scratch then [.acquire id scratchId, .drop id scratchId] else []) =
      .ok (l2, []) := by
    cases hsc : w.scratch
    · simp [l2, hsc, replay]
    · simp only [hsc, ite_true, l2]
      have hnone : l1.resources.get scratchId = none := by rw [l1_res]; exact hscratchFresh hsc
      have htid : l1.tasks.get id = some ⟨.active, [], none⟩ := by rw [l1_tasks]; exact htask
      have ha : step l1 (.acquire id scratchId) = .ok (l1.put scratchId (.live (.task id)), []) := by
        simp [step, Ledger.acquire, Ledger.active, htid, hnone, Bind.bind, Except.bind, Except.map]
      have hd : step (l1.put scratchId (.live (.task id))) (.drop id scratchId) =
          .ok (l1.put scratchId .dropped, []) := by
        have huse : (l1.put scratchId (.live (.task id))).use id scratchId = .ok () := by
          simp [Ledger.use, Ledger.active, htid, Ledger.put, Table.get_set, Bind.bind, Except.bind]
        have hpp : (l1.put scratchId (.live (.task id))).put scratchId .dropped =
            l1.put scratchId .dropped := by
          simp [Ledger.put, Table.set, List.filter_filter]
        simp [step, Ledger.release, huse, hpp, Bind.bind, Except.bind, Except.map]
      exact replay_step (a := []) ha (replay_step (a := []) hd rfl)
  -- Phase 3: acquire all fresh buffers
  let l3 : Ledger := l2.give freshIds (.task id)
  have l2_tasks : ∀ k, l2.tasks.get k = l.tasks.get k := fun k => by
    cases hsc : w.scratch <;> simp [l2, hsc, Ledger.put, l1_tasks]
  have s3 : replay l2 (acquireAll id freshIds) = .ok (l3, []) := by
    refine replay_acquireAll (by rw [l2_tasks]; exact htask) List.nodup_range' fun r hr => ?_
    obtain ⟨j, hj, rfl⟩ := List.mem_range'.mp hr
    have hge : childFreshBase w id ≤ freshBase + j := by simp only [freshBase]; omega
    have hlt : freshBase + j < id + childSpan w := by
      simp only [childSpan, freshBase, childFreshBase] at hj ⊢; omega
    cases hsc : w.scratch
    · simp [l2, hsc, l1_res, hfreshRes (freshBase + j) hge hlt]
    · have hne : freshBase + j ≠ scratchId := by
        simp only [scratchId, freshBase, childFreshBase, hsc, ite_true]; omega
      simp [l2, hsc, Ledger.put, Table.get_set, hne, l1_res, hfreshRes (freshBase + j) hge hlt]
  -- Phase 4: optional drop param
  let l4 : Ledger := if w.mode == .owned && !w.result.usesParam then l3.put paramRes .dropped else l3
  have l3_tasks : ∀ k, l3.tasks.get k = l.tasks.get k := fun k => by
    rw [(give_other_tables l2 freshIds (.task id)).1]; exact l2_tasks k
  have s4 : replay l3 (if w.mode == .owned && !w.result.usesParam then [.drop id paramRes] else []) =
      .ok (l4, []) := by
    by_cases hdp : (w.mode == .owned && !w.result.usesParam) = true
    · simp only [hdp, ite_true, l4]
      have hm : w.mode = .owned := by simp_all
      have hnotFr : paramRes ∉ freshIds := by
        intro hmem
        dsimp only [freshIds] at hmem
        obtain ⟨j, _, heq⟩ := List.mem_range'.mp hmem
        simp only [freshBase] at heq
        omega
      have hgetP : l3.resources.get paramRes = some (.live (.task id)) := by
        rw [give_get, ite_false_of hnotFr]
        cases hsc : w.scratch
        · simp [l2, hsc, l1_res, hparamState hm]
        · have hne : paramRes ≠ scratchId := by simpa [scratchId] using hparamNeScratch hsc
          simp [l2, hsc, Ledger.put, Table.get_set, hne, l1_res, hparamState hm]
      have htid : l3.tasks.get id = some ⟨.active, [], none⟩ := by rw [l3_tasks]; exact htask
      have hdrop : step l3 (.drop id paramRes) = .ok (l3.put paramRes .dropped, []) := by
        have huse : l3.use id paramRes = .ok () := by
          simp [Ledger.use, Ledger.active, htid, hgetP, Bind.bind, Except.bind]
        simp [step, Ledger.release, huse, Bind.bind, Except.bind, Except.map]
      exact replay_step (a := []) hdrop rfl
    · simp only [Bool.not_eq_true] at hdp; simp [hdp, l4, replay]
  -- Phase 5: complete
  have l4_tasks : ∀ k, l4.tasks.get k = l.tasks.get k := fun k => by
    have h43 : l4.tasks = l3.tasks := by dsimp only [l4]; split <;> simp [Ledger.put]
    rw [h43]; exact l3_tasks k
  have l4_scopes : ∀ k, l4.scopes.get k =
      if w.nestedScope = true ∧ k = scopeId then some ⟨id, none, false⟩ else l.scopes.get k := fun k => by
    have h43 : l4.scopes = l3.scopes := by dsimp only [l4]; split <;> simp [Ledger.put]
    have h3 := (give_other_tables l2 freshIds (.task id)).2.1
    have h2 : l2.scopes = l1.scopes := by cases hsc : w.scratch <;> simp [l2, hsc, Ledger.put]
    rw [h43, h3, h2]; exact l1_scopes k
  have l4_resv : l4.reservations = l.reservations := by
    have h43 : l4.reservations = l3.reservations := by dsimp only [l4]; split <;> simp [Ledger.put]
    have h3 := (give_other_tables l2 freshIds (.task id)).2.2.1
    have h2 : l2.reservations = l1.reservations := by
      cases hsc : w.scratch <;> simp [l2, hsc, Ledger.put]
    rw [h43, h3, h2, l1_resv]
  have l4_han : l4.handles = l.handles := by
    have h43 : l4.handles = l3.handles := by dsimp only [l4]; split <;> simp [Ledger.put]
    have h3 := (give_other_tables l2 freshIds (.task id)).2.2.2
    have h2 : l2.handles = l1.handles := by
      cases hsc : w.scratch <;> simp [l2, hsc, Ledger.put]
    rw [h43, h3, h2, l1_han]
  have l4_res : ∀ k, l4.resources.get k =
      if w.mode = .owned ∧ !w.result.usesParam ∧ k = paramRes then some .dropped
      else if k ∈ freshIds then some (.live (.task id))
      else if w.scratch = true ∧ k = scratchId then some .dropped
      else l.resources.get k := fun k => by
    by_cases hdp : (w.mode == .owned && !w.result.usesParam) = true
    · have hdp' : w.mode = .owned ∧ (!w.result.usesParam) = true := by
        simpa [Bool.and_eq_true, beq_iff_eq] using hdp
      have hl4eq : l4 = l3.put paramRes .dropped := by simp [l4, hdp]
      rw [hl4eq]
      by_cases hkp : k = paramRes
      · subst hkp
        simp [hdp'.1, hdp'.2, Ledger.put, Table.get_set]
      · simp only [Ledger.put, Table.get_set, hkp, ite_false, and_false]
        rw [give_get]
        by_cases hfr : k ∈ freshIds
        · simp [hfr]
        · simp only [hfr, ite_false]
          cases hsc : w.scratch
          · simp [l2, hsc, l1_res]
          · by_cases hks : k = scratchId <;> simp [l2, hsc, Ledger.put, Table.get_set, hks, l1_res]
    · have hdp' : ¬ (w.mode = .owned ∧ (!w.result.usesParam) = true) := by
        simpa [Bool.and_eq_true, beq_iff_eq] using hdp
      have hfalse : ¬ (w.mode = .owned ∧ (!w.result.usesParam) = true ∧ k = paramRes) :=
        fun ⟨a, b, _⟩ => hdp' ⟨a, b⟩
      have hl4eq : l4 = l3 := by simp [l4, hdp]
      rw [hl4eq, ite_false_of hfalse, give_get]
      by_cases hfr : k ∈ freshIds
      · simp [hfr]
      · simp only [hfr, ite_false]
        cases hsc : w.scratch
        · simp [l2, hsc, l1_res]
        · by_cases hks : k = scratchId <;> simp [l2, hsc, Ledger.put, Table.get_set, hks, l1_res]
  have hholdsEx : l4.holdsExactly id ret = true := by
    have h1 : ret.all (fun r => l4.resources.get r == some (.live (.task id))) = true := by
      refine List.all_eq_true.mpr fun r hr => ?_
      rw [hmemRet r] at hr
      rw [l4_res r]
      rcases hr with ⟨rfl, hup⟩ | ⟨hle, hlt⟩
      · have hfr : r ∉ freshIds := by
          simp only [freshIds, List.mem_range']; intro ⟨_, _, eq⟩; simp only [freshBase] at eq; omega
        have hmo := huseOwned hup
        have hns : ¬ (w.scratch = true ∧ r = scratchId) := fun ⟨hsc, eq⟩ =>
          hparamNeScratch hsc (by simpa [scratchId] using eq)
        simp [hup, hfr, hns, hparamState hmo]
      · have hfr : r ∈ freshIds := by
          refine List.mem_range'.mpr ⟨r - freshBase, by simp only [freshBase] at *; omega, by simp only [freshBase] at *; omega⟩
        have hnp : r ≠ paramRes := by omega
        simp [hnp, hfr]
    have h2 : l4.resources.any (fun r st => st == .live (.task id) && !ret.contains r) = false := by
      rw [Table.any_eq_false]
      intro r st hget
      by_cases hst : st = .live (.task id)
      · subst hst
        suffices r ∈ ret by simp [this]
        rw [l4_res r] at hget
        split at hget
        · simp at hget
        · split at hget
          · next hfr =>
            rw [List.mem_range'] at hfr
            exact (hmemRet r).mpr (.inr (by omega))
          · split at hget
            · simp at hget
            · next hndp _ _ =>
              obtain ⟨hmo, rfl⟩ := honlyParam r hget
              have hup : w.result.usesParam = true := by
                cases hu : w.result.usesParam
                · exact absurd ⟨hmo, by simp [hu], rfl⟩ hndp
                · rfl
              exact (hmemRet r).mpr (.inl ⟨rfl, hup⟩)
      · simp [hst]
    rw [Ledger.holdsExactly, h1, h2]; rfl
  have hcanComp : NestedTaskWorkers.canComplete (l4.openScopes id).length
      (l4.reservations.count fun r => r.creator == id && r.progress == .pending)
      (l4.handles.count fun h => h.creator == id && !h.consumed) = true := by
    have ho : l4.openScopes id = [] := by simp [Ledger.openScopes, l4_tasks, htask]
    have hr : l4.reservations.count (fun r => r.creator == id && r.progress == .pending) = 0 := by
      rw [Table.count_eq_zero, l4_resv]; intro k rec hget; simp [hnoPending k rec hget]
    have hh : l4.handles.count (fun h => h.creator == id && !h.consumed) = 0 := by
      rw [Table.count_eq_zero, l4_han]; intro k rec hget
      have hc := hhandleCreator k rec hget
      have hne : (0 == id) = false := by simp [Ne.symm hidNz]
      simp [hc, hne]
    simp [NestedTaskWorkers.canComplete, ho, hr, hh]
  let m : Ledger := (l4.give ret (.capsule id)).setTask id ⟨.completed, [], some ⟨out, ret⟩⟩
  have s5 : step l4 (.complete id out ret) = .ok (m, []) := by
    have ho : l4.openScopes id = [] := by simp [Ledger.openScopes, l4_tasks, htask]
    have hcomp : l4.complete id out ret = .ok m := by
      unfold Ledger.complete
      have hact : l4.active id = .ok () := by simp [Ledger.active, l4_tasks, htask]
      rw [hact, ite_false_of hidNz, ite_false_of (by simp [hnonEmpty]),
        ite_false_of (by simp [hcanComp]), ite_false_of (by simp [hnames]),
        unique_of_nodup hndRet, ite_true_of hholdsEx, ho]
      rfl
    simp [step, hcomp, Except.map]
  have hrun : replay l (extChildSteps w id paramRes) = .ok (m, []) := by
    unfold extChildSteps
    simp only [hi]
    exact replay_append (a := []) (replay_append (a := []) (replay_append (a := [])
      (replay_append (a := []) s1 s2) s3) s4) (replay_step (a := []) s5 rfl)
  refine ⟨m, hrun, ?_, ?_, ?_, ?_, ?_⟩
  · intro k
    simp only [m, Ledger.setTask, Table.get_set]
    by_cases hk : k = id <;> simp [hk, (give_other_tables l4 ret (.capsule id)).1, l4_tasks]
  · intro k
    simp only [m, Ledger.setTask]
    rw [(give_other_tables l4 ret (.capsule id)).2.1]
    exact l4_scopes k
  · simp only [m, Ledger.setTask]
    rw [(give_other_tables l4 ret (.capsule id)).2.2.1, l4_resv]
  · simp only [m, Ledger.setTask]
    rw [(give_other_tables l4 ret (.capsule id)).2.2.2, l4_han]
  · intro k
    simp only [m, Ledger.setTask]
    rw [give_get]
    by_cases hk : k ∈ ret
    · simp [hk]
    · simp only [hk, ite_false]
      rw [l4_res k]
      have hnotFr : k ∉ freshIds := fun hfr => by
        rw [List.mem_range'] at hfr
        exact hk ((hmemRet k).mpr (.inr (by omega)))
      simp only [hnotFr, ite_false]
      rfl

/-! ### `spawn`, `share`, `lease`, `join`, and `failJoin` -/

theorem ExtHolds.spawn {names env s restScopes next l}
    (h : ExtHolds names env (s :: restScopes) next l)
    {x r hName : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = []) (hnw : extLeases names env r = [])
    (hhFresh : hName ∉ names) {w : WorkerSpec} (wf : w.wellFormed = true)
    (hmode : w.mode = .owned) :
    let (out, ret) := w.result.instantiate r (childFreshBase w next)
    ∃ flight, replay l [.use 0 r, .reserve 0 s next [r] [] []] = .ok (flight, []) ∧
      (∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
        ExtHolds names env (s :: restScopes) (next + 1) back) ∧
      (∃ after, replay flight (.commit 0 next next next :: extChildSteps w next r) = .ok (after, []) ∧
        ExtHolds (hName :: names)
          (extAssign (extAssign env x .quiet) hName
            (.handle next s .owned r 0 ⟨0, 0⟩ ret out))
          (s :: restScopes) (next + childSpan w) after) := by
  have hst := h.owned_whole hown hnl hnw
  have hrlt := h.res_below hst
  have hnz : next ≠ 0 := by have := h.positive; omega
  obtain ⟨parent, hsc⟩ := h.scopeOpen s List.mem_cons_self
  have huse : l.use 0 r = .ok () := by
    simp [Ledger.use, Ledger.active, h.root, hst, Bind.bind, Except.bind]
  let flight : Ledger :=
    { l.put r (.live (.reservation next)) with
      reservations := l.reservations.set next ⟨0, s, [r], [], [], .pending⟩ }
  have hstart : replay l [.use 0 r, .reserve 0 s next [r] [] []] = .ok (flight, []) := by
    have hs1 : step l (.use 0 r) = .ok (l, []) := by simp [step, huse, Except.map]
    have hs2 : step l (.reserve 0 s next [r] [] []) = .ok (flight, []) := by
      simp [step, Ledger.reserve, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
        h.root, hsc, h.freshReservation next (Nat.le_refl _), unique, repeated,
        huse, Ledger.give, Ledger.put, List.forM, Bind.bind, Except.bind, Except.map,
        Pure.pure, Except.pure, flight]
    exact replay_step (a := []) hs1 (replay_step (a := []) hs2 rfl)
  -- Rollback branch
  have hback : ∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
      ExtHolds names env (s :: restScopes) (next + 1) back := by
    let back : Ledger :=
      { (flight.put r (.live (.task 0))) with
        reservations := flight.reservations.set next ⟨0, s, [r], [], [], .rolledBack⟩ }
    have hrb : replay flight [.rollback 0 next] = .ok (back, []) := by
      simp [replay, step, Ledger.rollback, Ledger.pending, Ledger.ownedScope, Ledger.active,
        h.root, hsc, Table.get_set, Ledger.give, Ledger.put, Bind.bind, Except.bind, Except.map,
        Pure.pure, Except.pure, flight, back]
    have hresEq : ∀ k, back.resources.get k = l.resources.get k := fun k => by
      by_cases hk : k = r
      · subst hk; simp [back, flight, Ledger.put, Table.get_set, hst]
      · simp [back, flight, Ledger.put, Table.get_set, hk]
    have hresvEq : back.reservations = l.reservations.set next ⟨0, s, [r], [], [], .rolledBack⟩ := by
      simp [back, flight, Table.set, List.filter_filter]
    have hbase := h.resolve_resv (record := ⟨0, s, [r], [], [], .rolledBack⟩) (by simp)
    refine ⟨back, hrb, {
      nodup := hbase.nodup
      named := hbase.named
      positive := hbase.positive
      scopesNonEmpty := hbase.scopesNonEmpty
      scopesNodup := hbase.scopesNodup
      scopesBelow := hbase.scopesBelow
      root := hbase.root
      scopeOpen := hbase.scopeOpen
      scopeClosed := hbase.scopeClosed
      freshScope := hbase.freshScope
      freshTask := hbase.freshTask
      freshResource := fun k hk => by rw [hresEq]; exact hbase.freshResource k hk
      freshReservation := fun k hk => by rw [hresvEq]; exact hbase.freshReservation k hk
      freshHandle := hbase.freshHandle
      resolved := fun k rec hget => by rw [hresvEq] at hget; exact hbase.resolved k rec hget
      handleCreator := hbase.handleCreator
      handle := hbase.handle
      handleNamed := hbase.handleNamed
      taskNamed := hbase.taskNamed
      childOnce := hbase.childOnce
      carriedOnce := hbase.carriedOnce
      carriedNamed := fun k st hget hlive => by rw [hresEq] at hget; exact hbase.carriedNamed k st hget hlive
      ownedState := fun z k hz => by
        simpa [hresEq] using hbase.ownedState z k hz
      capsuleState := fun z id hsc md pr sh rg ret out k hz hk => by
        simpa [hresEq] using hbase.capsuleState z id hsc md pr sh rg ret out k hz hk
      loanOwner := hbase.loanOwner
      leaseOwner := hbase.leaseOwner }⟩
  -- Commit + childSteps branch
  let committed : Ledger :=
    { (flight.put r (.live (.task next))) with
      tasks := flight.tasks.set next ⟨.active, [], none⟩
      handles := flight.handles.set next (extHandleOf s next .owned r 0 ⟨0, 0⟩)
      reservations := flight.reservations.set next ⟨0, s, [r], [], [], .committed next next⟩ }
  have hcommit : step flight (.commit 0 next next next) = .ok (committed, []) := by
    simp [step, Ledger.commit, Ledger.pending, Ledger.ownedScope, Ledger.active,
      h.root, hsc, Table.get_set, h.freshTask next (Nat.le_refl _),
      h.freshHandle next (Nat.le_refl _), Ledger.give, Ledger.put, extHandleOf,
      Bind.bind, Except.bind, Except.map, Pure.pure, Except.pure, flight, committed]
  have hchild := replay_childSteps (l := committed) wf hnz
    (paramRes := r) (by simp only [childFreshBase]; omega)
    (fun _ => by omega)
    (by simp [committed, Table.get_set])
    (fun _ => h.freshScope (next + 1) (by omega))
    (fun _ k rec hget hcons => by
      simp only [committed, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget
        have := h.scopesBelow s List.mem_cons_self; simp [extHandleOf]; omega
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hcons
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret out =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have hrec := h.handle z hid hsc md pr sh rg ret out hslot
          rw [hrec.2.2.2.1, Option.some.injEq] at hget; subst hget
          have := h.scopesBelow hsc hrec.2.2.1; simp [extHandleOf]; omega
        | _ => simp [hslot, ExtSlot.child] at hz)
    (fun hsc => by
      have hne : next + 1 + (if w.nestedScope then 1 else 0) ≠ r := by omega
      have hge : next ≤ next + 1 + (if w.nestedScope then 1 else 0) := by omega
      simp [committed, flight, Ledger.put, Table.get_set, hne, h.freshResource _ hge])
    (fun k hk1 _ => by
      have hne : k ≠ r := by simp only [childFreshBase] at hk1; omega
      simp [committed, flight, Ledger.put, Table.get_set, hne,
        h.freshResource k (by simp only [childFreshBase] at hk1; omega)])
    (fun _ => by simp [committed, flight, Ledger.put, Table.get_set])
    (fun k hget => by
      by_cases hk : k = r
      · exact ⟨hmode, hk⟩
      · simp only [committed, flight, Ledger.put, Table.get_set, hk, ite_false] at hget
        exact absurd hget (h.noChildResource hnz))
    (fun k rec hget => by
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget)
    (fun k rec hget => by
      simp only [committed, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget)
  have ip := instantiate_props wf (paramRes := r) (freshBase := childFreshBase w next)
    (by simp only [childFreshBase]; omega)
  rcases hi : w.result.instantiate r (childFreshBase w next) with ⟨out, ret⟩
  rw [hi] at hchild ip
  obtain ⟨_, _, hndRet, _, hmemRet⟩ := ip
  obtain ⟨after, hchildRun, hA_tasks, hA_scopes, hA_resv, hA_han, hA_res⟩ := hchild
  let env' := extAssign (extAssign env x .quiet) hName
    (.handle next s .owned r 0 ⟨0, 0⟩ ret out)
  have hspanPos : 1 ≤ childSpan w := by unfold childSpan; omega
  have hnextLe : next + 1 ≤ next + childSpan w := by omega
  have hloans' : ∀ k, extLoans (hName :: names) env' k = extLoans names env k := fun k => by
    have h1 := extLoans_cons (extAssign env x .quiet)
      (.handle next s .owned r 0 ⟨0, 0⟩ ret out) k hhFresh
    have h2 := extLoans_quiet (names := names) env x k (by simp [hown, ExtSlot.loan])
    dsimp only [env']; rw [h1, h2]; simp [ExtSlot.loan]
  have hleases' : ∀ k, extLeases (hName :: names) env' k = extLeases names env k := fun k => by
    have h1 := extLeases_cons (extAssign env x .quiet)
      (.handle next s .owned r 0 ⟨0, 0⟩ ret out) k hhFresh
    have h2 := extLeases_quiet (names := names) env x k (by simp [hown, ExtSlot.lease])
    dsimp only [env']; rw [h1, h2]; simp [ExtSlot.lease]
  have hnotCarFresh : ∀ z k, childFreshBase w next ≤ k → k ∉ (env z).carries := by
    intro z k hge hcar
    have hkge : next ≤ k := by simp only [childFreshBase] at hge; omega
    cases hz : env z with
    | quiet => simp [hz, ExtSlot.carries] at hcar
    | owned r0 =>
      simp only [hz, ExtSlot.carries, List.mem_singleton] at hcar; subst hcar
      rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource k hkge] at hget
    | handle hid hsc md pr sh rg ret0 out0 =>
      simp only [hz, ExtSlot.carries] at hcar
      have hget := (h.capsuleState z hid hsc md pr sh rg ret0 out0 k hz hcar).2.2
      simp [h.freshResource k hkge] at hget
  have hnoLoanFresh : ∀ k, childFreshBase w next ≤ k → extLoans names env k = [] := by
    intro k hge
    by_cases he : extLoans names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.loanOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hnoLeaseFresh : ∀ k, childFreshBase w next ≤ k → extLeases names env k = [] := by
    intro k hge
    by_cases he : extLeases names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.leaseOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hretLt : ∀ k ∈ ret, k < next + childSpan w := fun k hk => by
    rcases (hmemRet k).mp hk with ⟨rfl, _⟩ | ⟨_, hlt⟩
    · omega
    · simp only [childFreshBase, childSpan] at hlt ⊢; omega
  have hspanPos : 1 ≤ childSpan w := by unfold childSpan; omega
  have hskip := h.skip (next' := next + childSpan w) (by omega)
  refine ⟨flight, hstart, hback, after, replay_step hcommit hchildRun, {
    nodup := List.nodup_cons.mpr ⟨hhFresh, h.nodup⟩
    named := fun z hne => by
      by_cases hzh : z = hName
      · exact hzh ▸ List.mem_cons_self
      · rw [extAssign_other _ _ hzh] at hne
        by_cases hzx : z = x
        · subst hzx; simp [extAssign_same] at hne
        · rw [extAssign_other _ _ hzx] at hne
          exact List.mem_cons_of_mem _ (h.named z hne)
    positive := hskip.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := hskip.scopesBelow
    root := by rw [hA_tasks 0, ite_false_of (Ne.symm hnz)]; simp [committed, flight, Ledger.put, Table.get_set, Ne.symm hnz, h.root]
    scopeOpen := fun q hq => by
      have hqlt := h.scopesBelow q hq
      have hne : q ≠ next + 1 := by omega
      rw [hA_scopes q, ite_false_of (by simp [hne])]
      exact h.scopeOpen q hq
    scopeClosed := fun k rec hget hact => by
      rw [hA_scopes k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; cases hact
      · exact h.scopeClosed k rec hget hact
    freshScope := fun k hk => by
      have hne : ¬ (w.nestedScope = true ∧ k = next + 1) := by
        rintro ⟨hns, eq⟩; unfold childSpan at hk; simp only [hns, ite_true] at hk; omega
      rw [hA_scopes k, ite_false_of hne]
      exact h.freshScope k (by omega)
    freshTask := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_tasks k, ite_false_of hne]
      simp [committed, flight, Ledger.put, Table.get_set, hne, h.freshTask k (by omega)]
    freshResource := fun k hk => by
      have hnotRet : k ∉ ret := fun hmem => by have := hretLt k hmem; omega
      have hneR : k ≠ r := by omega
      have hneSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨hsc, eq⟩; unfold childSpan at hk; cases w.nestedScope <;> simp [hsc] at hk eq <;> omega
      rw [hA_res k, ite_false_of hnotRet, ite_false_of (by simp [hneR]), ite_false_of hneSc]
      simp [committed, flight, Ledger.put, Table.get_set, hneR, h.freshResource k (by omega)]
    freshReservation := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_resv]; simp [committed, flight, Table.get_set, hne, h.freshReservation k (by omega)]
    freshHandle := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_han]; simp [committed, flight, Ledger.put, Table.get_set, hne, h.freshHandle k (by omega)]
    resolved := fun k rec hget => by
      rw [hA_resv] at hget
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget
    handleCreator := fun k rec hget => by
      rw [hA_han] at hget
      simp only [committed, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget
    handle := fun z id hsc md pr sh rg ret0 out0 hz => by
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        refine ⟨hnz, by omega, List.mem_cons_self, ?_, ?_, hndRet, hretLt⟩
        · rw [hA_han]; simp [committed, Table.get_set]
        · rw [hA_tasks next, ite_true_of rfl]
      · rw [extAssign_other _ _ hzh] at hz
        have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
        rw [extAssign_other _ _ hzx] at hz
        obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle z id hsc md pr sh rg ret0 out0 hz
        have hidNe : id ≠ next := by omega
        refine ⟨h1, by omega, h3, ?_, ?_, h6, fun q hq => by have := h7 q hq; omega⟩
        · rw [hA_han]; simp [committed, flight, Ledger.put, Table.get_set, hidNe, h4]
        · rw [hA_tasks id, ite_false_of hidNe]; simp [committed, flight, Ledger.put, Table.get_set, hidNe, h5]
    handleNamed := fun k rec hget hopen => by
      rw [hA_han] at hget
      simp only [committed, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        have hzx : z ≠ x := fun eq => by rw [eq, hown] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, extAssign_other _ _ hzx, hz]⟩
    taskNamed := fun k rec hget hknz hph => by
      rw [hA_tasks k] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · next hne =>
        simp only [committed, flight, Ledger.put, Table.get_set, hne, ite_false] at hget
        obtain ⟨z, hz⟩ := h.taskNamed k rec hget hknz hph
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        have hzx : z ≠ x := fun eq => by rw [eq, hown] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, extAssign_other _ _ hzx, hz]⟩
    childOnce := fun a b k ha hb => by
      have hOldNe : ∀ z, z ≠ hName → z ≠ x → (env z).child = some k → k ≠ next := by
        intro z _ _ hz
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret0 out0 =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have := (h.handle z hid hsc md pr sh rg ret0 out0 hslot).2.1; omega
        | _ => simp [hslot, ExtSlot.child] at hz
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at ha; subst ha
        rw [extAssign_other _ _ hbh] at hb
        have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.child] at hb
        rw [extAssign_other _ _ hbx] at hb
        exact absurd rfl (hOldNe b hbh hbx hb)
      · subst hbh; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at hb; subst hb
        rw [extAssign_other _ _ hah] at ha
        have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.child] at ha
        rw [extAssign_other _ _ hax] at ha
        exact absurd rfl (hOldNe a hah hax ha)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.child] at ha
        have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.child] at hb
        rw [extAssign_other _ _ hax] at ha; rw [extAssign_other _ _ hbx] at hb
        exact h.childOnce a b k ha hb
    carriedOnce := fun a b k ha hb => by
      have hOldNotRet : ∀ z, z ≠ hName → z ≠ x → k ∈ (env z).carries → k ∉ ret := by
        intro z _ hzx hcar hmem
        rcases (hmemRet k).mp hmem with ⟨heq, _⟩ | ⟨hge, _⟩
        · subst heq; exact hzx (h.carriedOnce z x k hcar (by simp [hown, ExtSlot.carries]))
        · exact hnotCarFresh z k hge hcar
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.carries] at ha
        rw [extAssign_other _ _ hbh] at hb
        have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.carries] at hb
        rw [extAssign_other _ _ hbx] at hb
        exact absurd ha (hOldNotRet b hbh hbx hb)
      · subst hbh; simp only [extAssign_same, ExtSlot.carries] at hb
        rw [extAssign_other _ _ hah] at ha
        have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.carries] at ha
        rw [extAssign_other _ _ hax] at ha
        exact absurd hb (hOldNotRet a hah hax ha)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        have hax : a ≠ x := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.carries] at ha
        have hbx : b ≠ x := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.carries] at hb
        rw [extAssign_other _ _ hax] at ha; rw [extAssign_other _ _ hbx] at hb
        exact h.carriedOnce a b k ha hb
    carriedNamed := fun k st hget hlive => by
      rw [hA_res k] at hget
      by_cases hk : k ∈ ret
      · exact ⟨hName, by simp [extAssign_same, ExtSlot.carries, hk]⟩
      · rw [ite_false_of hk] at hget
        by_cases hdp : w.mode = .owned ∧ (!w.result.usesParam) = true ∧ k = r
        · rw [ite_true_of hdp, Option.some.injEq] at hget; exact absurd hget.symm hlive
        · rw [ite_false_of hdp] at hget
          by_cases hsc : w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)
          · rw [ite_true_of hsc, Option.some.injEq] at hget; exact absurd hget.symm hlive
          · rw [ite_false_of hsc] at hget
            have hkr : k ≠ r := by
              intro eq; subst eq
              cases hup : w.result.usesParam
              · exact hdp ⟨hmode, by simp [hup], rfl⟩
              · exact hk ((hmemRet k).mpr (.inl ⟨rfl, hup⟩))
            simp only [committed, flight, Ledger.put, Table.get_set, hkr, ite_false] at hget
            obtain ⟨z, hz⟩ := h.carriedNamed k st hget hlive
            have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.carries] at hz
            have hzx : z ≠ x := fun eq => by rw [eq, hown] at hz; simp [ExtSlot.carries] at hz; exact hkr hz
            exact ⟨z, by rw [extAssign_other _ _ hzh, extAssign_other _ _ hzx]; exact hz⟩
    ownedState := fun z k hz => by
      rw [hloans', hleases']
      have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other _ _ hzh] at hz
      have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other _ _ hzx] at hz
      have hkr : k ≠ r := fun eq => hzx (h.carriedOnce z x r (by simp [hz, eq, ExtSlot.carries])
        (by simp [hown, ExtSlot.carries]))
      have hknotRet : k ∉ ret := fun hmem => by
        rcases (hmemRet k).mp hmem with ⟨rfl, _⟩ | ⟨hge, _⟩
        · exact hkr rfl
        · exact hnotCarFresh z k hge (by simp [hz, ExtSlot.carries])
      have hklt : k < next := by
        rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
          exact h.res_below hget
      have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨_, eq⟩; omega
      have hresK : after.resources.get k = l.resources.get k := by
        rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hkr]), ite_false_of hnotSc]
        simp [committed, flight, Ledger.put, Table.get_set, hkr]
      simpa [hresK] using h.ownedState z k hz
    capsuleState := fun z id hsc md pr sh rg ret0 out0 k hz hk => by
      rw [hloans', hleases']
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        refine ⟨?_, ?_, by rw [hA_res k, ite_true_of hk]⟩
        · rcases (hmemRet k).mp hk with ⟨rfl, _⟩ | ⟨hge, _⟩
          · exact hnl
          · exact hnoLoanFresh k hge
        · rcases (hmemRet k).mp hk with ⟨rfl, _⟩ | ⟨hge, _⟩
          · exact hnw
          · exact hnoLeaseFresh k hge
      · rw [extAssign_other _ _ hzh] at hz
        have hzx : z ≠ x := fun eq => by rw [eq, extAssign_same] at hz; cases hz
        rw [extAssign_other _ _ hzx] at hz
        have hkr : k ≠ r := fun eq => by
          subst eq
          exact hzx (h.carriedOnce z x k (by simp [hz, ExtSlot.carries, hk])
            (by simp [hown, ExtSlot.carries]))
        have hknotRet : k ∉ ret := fun hmem => by
          rcases (hmemRet k).mp hmem with ⟨rfl, _⟩ | ⟨hge, _⟩
          · exact hkr rfl
          · exact hnotCarFresh z k hge (by simp [hz, ExtSlot.carries, hk])
        have hklt : k < next := (h.handle z id hsc md pr sh rg ret0 out0 hz).2.2.2.2.2.2 k hk
        have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
          rintro ⟨_, eq⟩; omega
        have hresK : after.resources.get k = l.resources.get k := by
          rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hkr]), ite_false_of hnotSc]
          simp [committed, flight, Ledger.put, Table.get_set, hkr]
        simpa [hresK] using h.capsuleState z id hsc md pr sh rg ret0 out0 k hz hk
    loanOwner := fun k hne => by
      rw [hloans'] at hne
      obtain ⟨z, hz⟩ := h.loanOwner k hne
      have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
      have hzx : z ≠ x := fun eq => by
        rw [eq, hown, ExtSlot.owned.injEq] at hz; exact hne (hz ▸ hnl)
      exact ⟨z, by simp [extAssign_other _ _ hzh, extAssign_other _ _ hzx, hz]⟩
    leaseOwner := fun k hne => by
      rw [hleases'] at hne
      obtain ⟨z, hz⟩ := h.leaseOwner k hne
      have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
      have hzx : z ≠ x := fun eq => by
        rw [eq, hown, ExtSlot.owned.injEq] at hz; exact hne (hz ▸ hnw)
      exact ⟨z, by simp [extAssign_other _ _ hzh, extAssign_other _ _ hzx, hz]⟩ }⟩

theorem ExtHolds.share {names env s restScopes next l}
    (h : ExtHolds names env (s :: restScopes) next l)
    {x r hName shareAmt : Nat} (hown : env x = .owned r)
    (hnw : extLeases names env r = [])
    (hpos : 0 < shareAmt) (hfew : (extLoans names env r).length < maxReaders)
    (henough : total (extLoans names env r) + shareAmt ≤ fullAuthority)
    (hhFresh : hName ∉ names) {w : WorkerSpec} (wf : w.wellFormed = true)
    (hmode : w.mode = .readLoan) :
    let (out, ret) := w.result.instantiate r (childFreshBase w next)
    ∃ flight, replay l [.reserve 0 s next [] [(r, shareAmt)] []] = .ok (flight, []) ∧
      (∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
        ExtHolds names env (s :: restScopes) (next + 1) back) ∧
      (∃ after, replay flight (.commit 0 next next next :: extChildSteps w next r) = .ok (after, []) ∧
        ExtHolds (hName :: names)
          (extAssign env hName (.handle next s .readLoan r shareAmt ⟨0, 0⟩ ret out))
          (s :: restScopes) (next + childSpan w) after) := by
  obtain ⟨shares, hperm, hst⟩ := h.owned_loans hown hnw
  have hrlt := h.res_below hst
  have hnz : next ≠ 0 := by have := h.positive; omega
  obtain ⟨parent, hsc⟩ := h.scopeOpen s List.mem_cons_self
  have hlenEq : shares.length = (extLoans names env r).length := hperm.length_eq
  have htotEq : total shares = total (extLoans names env r) := by
    unfold total; exact perm_sum (hperm.map (·.2))
  have hnoPendingHolder : ∀ e ∈ shares, e.1 ≠ .pending next := fun e he => by
    obtain ⟨id, hid, _⟩ := h.loan_holder_lt (hperm.mem_iff.mp he)
    simp [hid]
  have hnoBorrowHolder : ∀ e ∈ shares, e.1 ≠ .borrower next := fun e he => by
    obtain ⟨id, hid, hlt⟩ := h.loan_holder_lt (hperm.mem_iff.mp he)
    simp [hid]; omega
  have hnotInShares : (.pending next, shareAmt) ∉ shares := fun hin =>
    hnoPendingHolder _ hin rfl
  have hlent := lend_outLoan hst hpos (by omega) (by omega) hnoPendingHolder
  let flight : Ledger :=
    { l.put r (outLoan (place (.pending next, shareAmt) shares)) with
      reservations := l.reservations.set next ⟨0, s, [], [(r, shareAmt)], [], .pending⟩ }
  have hstart : replay l [.reserve 0 s next [] [(r, shareAmt)] []] = .ok (flight, []) := by
    simp [replay, step, Ledger.reserve, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
      h.root, hsc, h.freshReservation next (Nat.le_refl _), unique, repeated,
      hlent, Ledger.give, Ledger.put, List.forM, List.foldlM, Bind.bind, Except.bind, Except.map,
      Pure.pure, Except.pure, flight]
  -- Rollback branch
  have hback : ∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
      ExtHolds names env (s :: restScopes) (next + 1) back := by
    have hrecl : flight.reclaim 0 (.pending next) (r, shareAmt) =
        .ok (flight.put r (outLoan shares)) := by
      have hgetF : flight.resources.get r = some (outLoan (place (.pending next, shareAmt) shares)) := by
        simp [flight, Ledger.put, Table.get_set]
      have hmemP : (.pending next, shareAmt) ∈ place (.pending next, shareAmt) shares :=
        (place_perm _ _).mem_iff.mpr List.mem_cons_self
      rw [reclaim_outLoan hgetF hmemP, filter_place _ _ hnotInShares]
    let back : Ledger :=
      { flight.put r (outLoan shares) with
        reservations := flight.reservations.set next ⟨0, s, [], [(r, shareAmt)], [], .rolledBack⟩ }
    have hrb : replay flight [.rollback 0 next] = .ok (back, []) := by
      have hpend : flight.pending 0 next = .ok ⟨0, s, [], [(r, shareAmt)], [], .pending⟩ := by
        simp [Ledger.pending, Ledger.ownedScope, Ledger.active, flight, Ledger.put, h.root, hsc,
          Table.get_set, Bind.bind, Except.bind]
      have hstep : flight.rollback 0 next = .ok back := by
        unfold Ledger.rollback
        rw [hpend]
        simp only [List.foldlM, Bind.bind, Except.bind, hrecl, Pure.pure, Except.pure,
          Ledger.give, back]
        rfl
      simp [replay, step, hstep, Except.map]
    have hresEq : ∀ k, back.resources.get k = l.resources.get k := fun k => by
      by_cases hk : k = r
      · subst hk; simp [back, flight, Ledger.put, Table.get_set, hst]
      · simp [back, flight, Ledger.put, Table.get_set, hk]
    have hresvEq : back.reservations = l.reservations.set next ⟨0, s, [], [(r, shareAmt)], [], .rolledBack⟩ := by
      simp [back, flight, Table.set, List.filter_filter]
    have hbase := h.resolve_resv (record := ⟨0, s, [], [(r, shareAmt)], [], .rolledBack⟩) (by simp)
    refine ⟨back, hrb, {
      nodup := hbase.nodup
      named := hbase.named
      positive := hbase.positive
      scopesNonEmpty := hbase.scopesNonEmpty
      scopesNodup := hbase.scopesNodup
      scopesBelow := hbase.scopesBelow
      root := hbase.root
      scopeOpen := hbase.scopeOpen
      scopeClosed := hbase.scopeClosed
      freshScope := hbase.freshScope
      freshTask := hbase.freshTask
      freshResource := fun k hk => by rw [hresEq]; exact hbase.freshResource k hk
      freshReservation := fun k hk => by rw [hresvEq]; exact hbase.freshReservation k hk
      freshHandle := hbase.freshHandle
      resolved := fun k rec hget => by rw [hresvEq] at hget; exact hbase.resolved k rec hget
      handleCreator := hbase.handleCreator
      handle := hbase.handle
      handleNamed := hbase.handleNamed
      taskNamed := hbase.taskNamed
      childOnce := hbase.childOnce
      carriedOnce := hbase.carriedOnce
      carriedNamed := fun k st hget hlive => by rw [hresEq] at hget; exact hbase.carriedNamed k st hget hlive
      ownedState := fun z k hz => by simpa [hresEq] using hbase.ownedState z k hz
      capsuleState := fun z id hsc md pr sh rg ret out k hz hk => by
        simpa [hresEq] using hbase.capsuleState z id hsc md pr sh rg ret out k hz hk
      loanOwner := hbase.loanOwner
      leaseOwner := hbase.leaseOwner }⟩
  -- Commit + childSteps branch
  let shares' := place (.borrower next, shareAmt) shares
  let born : Ledger :=
    { flight with
      tasks := flight.tasks.set next ⟨.active, [], none⟩
      handles := flight.handles.set next (extHandleOf s next .readLoan r shareAmt ⟨0, 0⟩) }
  have hreclBorn : born.reclaim 0 (.pending next) (r, shareAmt) =
      .ok (born.put r (outLoan shares)) := by
    have hgetB : born.resources.get r = some (outLoan (place (.pending next, shareAmt) shares)) := by
      simp [born, flight, Ledger.put, Table.get_set]
    have hmemP : (.pending next, shareAmt) ∈ place (.pending next, shareAmt) shares :=
      (place_perm _ _).mem_iff.mpr List.mem_cons_self
    rw [reclaim_outLoan hgetB hmemP, filter_place _ _ hnotInShares]
  have hrelend : (born.put r (outLoan shares)).lend 0 (.borrower next) (r, shareAmt) =
      .ok ((born.put r (outLoan shares)).put r (outLoan shares')) :=
    lend_outLoan (by simp [Ledger.put, Table.get_set]) hpos (by omega) (by omega) hnoBorrowHolder
  let committed : Ledger :=
    { (born.put r (outLoan shares)).put r (outLoan shares') with
      reservations := flight.reservations.set next ⟨0, s, [], [(r, shareAmt)], [], .committed next next⟩ }
  have hcommit : step flight (.commit 0 next next next) = .ok (committed, []) := by
    have hpend : flight.pending 0 next = .ok ⟨0, s, [], [(r, shareAmt)], [], .pending⟩ := by
      simp [Ledger.pending, Ledger.ownedScope, Ledger.active, flight, Ledger.put, h.root, hsc,
        Table.get_set, Bind.bind, Except.bind]
    have hstep : flight.commit 0 next next next = .ok committed := by
      unfold Ledger.commit
      rw [hpend]
      have hft : (flight.tasks.get next).isSome = false := by
        simp [flight, Ledger.put, h.freshTask next (Nat.le_refl _)]
      have hfh : (flight.handles.get next).isSome = false := by
        simp [flight, Ledger.put, h.freshHandle next (Nat.le_refl _)]
      simp only [hft, hfh, Bool.false_eq_true, ite_false, Ledger.give, List.foldl_nil, List.foldlM,
        Bind.bind, Except.bind, Pure.pure, Except.pure]
      have hreclBorn' : (Ledger.mk (flight.tasks.set next ⟨.active, [], none⟩)
          flight.scopes flight.reservations
          (flight.handles.set next ⟨0, s, next, false, [(r, shareAmt)], [], false⟩)
          flight.resources).reclaim
          0 (.pending next) (r, shareAmt) = .ok (born.put r (outLoan shares)) := hreclBorn
      rw [hreclBorn']
      simp only []
      rw [hrelend]
      simp only [committed, born, Ledger.put]
    simp [step, hstep, Except.map]
  have hcommRes : ∀ k, committed.resources.get k =
      if k = r then some (outLoan shares') else l.resources.get k := fun k => by
    by_cases hk : k = r <;> simp [committed, born, flight, Ledger.put, Table.get_set, hk]
  have hchild := replay_childSteps (l := committed) wf hnz
    (paramRes := r) (by simp only [childFreshBase]; omega)
    (fun _ => by omega)
    (by simp [committed, born, Ledger.put, Table.get_set])
    (fun _ => h.freshScope (next + 1) (by omega))
    (fun _ k rec hget hcons => by
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget
        have := h.scopesBelow s List.mem_cons_self; simp [extHandleOf]; omega
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hcons
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret out =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have hrec := h.handle z hid hsc md pr sh rg ret out hslot
          rw [hrec.2.2.2.1, Option.some.injEq] at hget; subst hget
          have := h.scopesBelow hsc hrec.2.2.1; simp [extHandleOf]; omega
        | _ => simp [hslot, ExtSlot.child] at hz)
    (fun hsc => by
      have hne : next + 1 + (if w.nestedScope then 1 else 0) ≠ r := by omega
      have hge : next ≤ next + 1 + (if w.nestedScope then 1 else 0) := by omega
      rw [hcommRes, ite_false_of hne]; exact h.freshResource _ hge)
    (fun k hk1 _ => by
      have hne : k ≠ r := by simp only [childFreshBase] at hk1; omega
      rw [hcommRes, ite_false_of hne]; exact h.freshResource k (by simp only [childFreshBase] at hk1; omega))
    (fun hm => by simp [hmode] at hm)
    (fun k hget => by
      rw [hcommRes] at hget
      by_cases hk : k = r
      · rw [ite_true_of hk] at hget; simp [shares', outLoan_place] at hget
      · rw [ite_false_of hk] at hget; exact absurd hget (h.noChildResource hnz))
    (fun k rec hget => by
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget)
    (fun k rec hget => by
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget)
  have ip := instantiate_props wf (paramRes := r) (freshBase := childFreshBase w next)
    (by simp only [childFreshBase]; omega)
  rcases hi : w.result.instantiate r (childFreshBase w next) with ⟨out, ret⟩
  rw [hi] at hchild ip
  obtain ⟨_, _, hndRet, huseOwned, hmemRet⟩ := ip
  have hnoParam : w.result.usesParam = false := by
    cases hu : w.result.usesParam
    · rfl
    · have := huseOwned hu; simp [hmode] at this
  obtain ⟨after, hchildRun, hA_tasks, hA_scopes, hA_resv, hA_han, hA_res⟩ := hchild
  let env' := extAssign env hName (.handle next s .readLoan r shareAmt ⟨0, 0⟩ ret out)
  have hloans' : ∀ k, extLoans (hName :: names) env' k =
      (if k = r then [(.borrower next, shareAmt)] else []) ++ extLoans names env k := fun k => by
    have h1 := extLoans_cons env (.handle next s .readLoan r shareAmt ⟨0, 0⟩ ret out) k hhFresh
    dsimp only [env']; rw [h1]
    by_cases hk : k = r
    · subst hk; simp [ExtSlot.loan]
    · simp [ExtSlot.loan, hk, Ne.symm hk]
  have hleases' : ∀ k, extLeases (hName :: names) env' k = extLeases names env k := fun k => by
    have h1 := extLeases_cons env (.handle next s .readLoan r shareAmt ⟨0, 0⟩ ret out) k hhFresh
    simpa [env', ExtSlot.lease] using h1
  have hnotCarFresh : ∀ z k, childFreshBase w next ≤ k → k ∉ (env z).carries := by
    intro z k hge hcar
    have hkge : next ≤ k := by simp only [childFreshBase] at hge; omega
    cases hz : env z with
    | quiet => simp [hz, ExtSlot.carries] at hcar
    | owned r0 =>
      simp only [hz, ExtSlot.carries, List.mem_singleton] at hcar; subst hcar
      rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource k hkge] at hget
    | handle hid hsc md pr sh rg ret0 out0 =>
      simp only [hz, ExtSlot.carries] at hcar
      have hget := (h.capsuleState z hid hsc md pr sh rg ret0 out0 k hz hcar).2.2
      simp [h.freshResource k hkge] at hget
  have hnoLoanFresh : ∀ k, childFreshBase w next ≤ k → extLoans names env k = [] := by
    intro k hge
    by_cases he : extLoans names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.loanOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hnoLeaseFresh : ∀ k, childFreshBase w next ≤ k → extLeases names env k = [] := by
    intro k hge
    by_cases he : extLeases names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.leaseOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hretRange : ∀ k ∈ ret, childFreshBase w next ≤ k ∧ k < next + childSpan w := fun k hk => by
    rcases (hmemRet k).mp hk with ⟨_, hup⟩ | ⟨hle, hlt⟩
    · simp [hnoParam] at hup
    · exact ⟨hle, by simp only [childFreshBase, childSpan] at hlt ⊢; omega⟩
  have hspanPos : 1 ≤ childSpan w := by unfold childSpan; omega
  have hskip := h.skip (next' := next + childSpan w) (by omega)
  refine ⟨flight, hstart, hback, after, replay_step hcommit hchildRun, {
    nodup := List.nodup_cons.mpr ⟨hhFresh, h.nodup⟩
    named := fun z hne => by
      by_cases hzh : z = hName
      · exact hzh ▸ List.mem_cons_self
      · rw [extAssign_other _ _ hzh] at hne; exact List.mem_cons_of_mem _ (h.named z hne)
    positive := hskip.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := hskip.scopesBelow
    root := by rw [hA_tasks 0, ite_false_of (Ne.symm hnz)]; simp [committed, born, flight, Ledger.put, Table.get_set, Ne.symm hnz, h.root]
    scopeOpen := fun q hq => by
      have hqlt := h.scopesBelow q hq
      have hne : q ≠ next + 1 := by omega
      rw [hA_scopes q, ite_false_of (by simp [hne])]; exact h.scopeOpen q hq
    scopeClosed := fun k rec hget hact => by
      rw [hA_scopes k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; cases hact
      · exact h.scopeClosed k rec hget hact
    freshScope := fun k hk => by
      rw [hA_scopes k, ite_false_of (by intro ⟨hns, eq⟩; simp [childSpan, hns] at hk; omega)]
      exact h.freshScope k (by omega)
    freshTask := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_tasks k, ite_false_of hne]
      simp [committed, born, flight, Ledger.put, Table.get_set, hne, h.freshTask k (by omega)]
    freshResource := fun k hk => by
      have hnotRet : k ∉ ret := fun hmem => by have := (hretRange k hmem).2; omega
      have hneR : k ≠ r := by omega
      have hneSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨hsc, eq⟩; unfold childSpan at hk; cases w.nestedScope <;> simp [hsc] at hk eq <;> omega
      rw [hA_res k, ite_false_of hnotRet, ite_false_of (by simp [hmode]), ite_false_of hneSc, hcommRes, ite_false_of hneR]
      exact h.freshResource k (by omega)
    freshReservation := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_resv]; simp [committed, flight, Table.get_set, hne, h.freshReservation k (by omega)]
    freshHandle := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_han]; simp [committed, born, flight, Ledger.put, Table.get_set, hne, h.freshHandle k (by omega)]
    resolved := fun k rec hget => by
      rw [hA_resv] at hget
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget
    handleCreator := fun k rec hget => by
      rw [hA_han] at hget
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget
    handle := fun z id hsc md pr sh rg ret0 out0 hz => by
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        refine ⟨hnz, by omega, List.mem_cons_self, ?_, ?_, hndRet, fun q hq => (hretRange q hq).2⟩
        · rw [hA_han]; simp [committed, born, Ledger.put, Table.get_set]
        · rw [hA_tasks next, ite_true_of rfl]
      · rw [extAssign_other _ _ hzh] at hz
        obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle z id hsc md pr sh rg ret0 out0 hz
        have hidNe : id ≠ next := by omega
        refine ⟨h1, by omega, h3, ?_, ?_, h6, fun q hq => by have := h7 q hq; omega⟩
        · rw [hA_han]; simp [committed, born, flight, Ledger.put, Table.get_set, hidNe, h4]
        · rw [hA_tasks id, ite_false_of hidNe]; simp [committed, born, flight, Ledger.put, Table.get_set, hidNe, h5]
    handleNamed := fun k rec hget hopen => by
      rw [hA_han] at hget
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    taskNamed := fun k rec hget hknz hph => by
      rw [hA_tasks k] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · next hne =>
        simp only [committed, born, flight, Ledger.put, Table.get_set, hne, ite_false] at hget
        obtain ⟨z, hz⟩ := h.taskNamed k rec hget hknz hph
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    childOnce := fun a b k ha hb => by
      have hOldNe : ∀ z, z ≠ hName → (env z).child = some k → k ≠ next := by
        intro z _ hz
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret0 out0 =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have := (h.handle z hid hsc md pr sh rg ret0 out0 hslot).2.1; omega
        | _ => simp [hslot, ExtSlot.child] at hz
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at ha; subst ha
        rw [extAssign_other _ _ hbh] at hb; exact absurd rfl (hOldNe b hbh hb)
      · subst hbh; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at hb; subst hb
        rw [extAssign_other _ _ hah] at ha; exact absurd rfl (hOldNe a hah ha)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        exact h.childOnce a b k ha hb
    carriedOnce := fun a b k ha hb => by
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.carries] at ha
        rw [extAssign_other _ _ hbh] at hb
        exact absurd hb (hnotCarFresh b k (hretRange k ha).1)
      · subst hbh; simp only [extAssign_same, ExtSlot.carries] at hb
        rw [extAssign_other _ _ hah] at ha
        exact absurd ha (hnotCarFresh a k (hretRange k hb).1)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        exact h.carriedOnce a b k ha hb
    carriedNamed := fun k st hget hlive => by
      rw [hA_res k] at hget
      by_cases hk : k ∈ ret
      · exact ⟨hName, by simp [extAssign_same, ExtSlot.carries, hk]⟩
      · rw [ite_false_of hk, ite_false_of (by simp [hmode])] at hget
        by_cases hsc : w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)
        · rw [ite_true_of hsc, Option.some.injEq] at hget; exact absurd hget.symm hlive
        · rw [ite_false_of hsc, hcommRes] at hget
          by_cases hkr : k = r
          · subst hkr
            have hxh : x ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hown; cases hown
            exact ⟨x, by simp [extAssign_other _ _ hxh, hown, ExtSlot.carries]⟩
          · rw [ite_false_of hkr] at hget
            obtain ⟨z, hz⟩ := h.carriedNamed k st hget hlive
            have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.carries] at hz
            exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    ownedState := fun z k hz => by
      rw [hloans', hleases']
      have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other _ _ hzh] at hz
      have hknotRet : k ∉ ret := fun hmem =>
        hnotCarFresh z k (hretRange k hmem).1 (by simp [hz, ExtSlot.carries])
      have hklt : k < next := by
        rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
          exact h.res_below hget
      have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨_, eq⟩; omega
      by_cases hkr : k = r
      · subst hkr
        refine .inl ⟨by simp, hnw, shares', ?_, ?_⟩
        · simp only [ite_true, List.singleton_append]
          exact (place_perm _ _).trans (hperm.cons _)
        · rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_true_of rfl]
      · have hresK : after.resources.get k = l.resources.get k := by
          rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_false_of hkr]
        simpa [hkr, hresK] using h.ownedState z k hz
    capsuleState := fun z id hsc md pr sh rg ret0 out0 k hz hk => by
      rw [hloans', hleases']
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        have hge := (hretRange k hk).1
        have hkr : k ≠ r := by simp only [childFreshBase] at hge; omega
        exact ⟨by simp [hkr, hnoLoanFresh k hge], hnoLeaseFresh k hge, by rw [hA_res k, ite_true_of hk]⟩
      · rw [extAssign_other _ _ hzh] at hz
        have hknotRet : k ∉ ret := fun hmem =>
          hnotCarFresh z k (hretRange k hmem).1 (by simp [hz, ExtSlot.carries, hk])
        have hklt : k < next := (h.handle z id hsc md pr sh rg ret0 out0 hz).2.2.2.2.2.2 k hk
        have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
          rintro ⟨_, eq⟩; omega
        have hkr : k ≠ r := fun eq => by
          subst eq
          have := h.carriedOnce z x k (by simp [hz, ExtSlot.carries, hk])
            (by simp [hown, ExtSlot.carries])
          subst this; rw [hown] at hz; cases hz
        have hresK : after.resources.get k = l.resources.get k := by
          rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_false_of hkr]
        simpa [hkr, hresK] using h.capsuleState z id hsc md pr sh rg ret0 out0 k hz hk
    loanOwner := fun k hne => by
      rw [hloans'] at hne
      by_cases hkr : k = r
      · subst hkr
        have hxh : x ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hown; cases hown
        exact ⟨x, by simp [extAssign_other _ _ hxh, hown]⟩
      · simp only [hkr, ite_false, List.nil_append] at hne
        obtain ⟨z, hz⟩ := h.loanOwner k hne
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    leaseOwner := fun k hne => by
      rw [hleases'] at hne
      obtain ⟨z, hz⟩ := h.leaseOwner k hne
      have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
      exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩ }⟩

theorem ExtHolds.lease {names env s restScopes next l}
    (h : ExtHolds names env (s :: restScopes) next l)
    {x r hName low high : Nat} (hown : env x = .owned r)
    (hnl : extLoans names env r = [])
    (hnonempty : low < high) (hfew : (extLeases names env r).length < maxWriters)
    (hdisj : (extLeases names env r).all (fun e => !e.2.overlaps ⟨low, high⟩) = true)
    (hhFresh : hName ∉ names) {w : WorkerSpec} (wf : w.wellFormed = true)
    (hmode : w.mode = .writeLease) :
    let range : Range := ⟨low, high⟩
    let (out, ret) := w.result.instantiate r (childFreshBase w next)
    ∃ flight, replay l [.reserve 0 s next [] [] [(r, range)]] = .ok (flight, []) ∧
      (∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
        ExtHolds names env (s :: restScopes) (next + 1) back) ∧
      (∃ after, replay flight (.commit 0 next next next :: extChildSteps w next r) = .ok (after, []) ∧
        ExtHolds (hName :: names)
          (extAssign env hName (.handle next s .writeLease r 0 range ret out))
          (s :: restScopes) (next + childSpan w) after) := by
  let range : Range := ⟨low, high⟩
  obtain ⟨leases, hperm, hst⟩ := h.owned_leases hown hnl
  have hrlt := h.res_below hst
  have hnz : next ≠ 0 := by have := h.positive; omega
  obtain ⟨parent, hsc⟩ := h.scopeOpen s List.mem_cons_self
  have hlenEq : leases.length = (extLeases names env r).length := hperm.length_eq
  have hdisj' : ∀ e ∈ leases, e.2.overlaps range = false := fun e he => by
    have := List.all_eq_true.mp hdisj e (hperm.mem_iff.mp he)
    simpa [range] using this
  have hnoPendingHolder : ∀ e ∈ leases, e.1 ≠ .pending next := fun e he => by
    obtain ⟨id, hid, _⟩ := h.lease_holder_lt (hperm.mem_iff.mp he)
    simp [hid]
  have hnoBorrowHolder : ∀ e ∈ leases, e.1 ≠ .borrower next := fun e he => by
    obtain ⟨id, hid, hlt⟩ := h.lease_holder_lt (hperm.mem_iff.mp he)
    simp [hid]; omega
  have hnotInLeases : (.pending next, range) ∉ leases := fun hin =>
    hnoPendingHolder _ hin rfl
  have hleased := lease_outLease hst hnonempty (by omega) hdisj' hnoPendingHolder
  let flight : Ledger :=
    { l.put r (outLease (place (.pending next, range) leases)) with
      reservations := l.reservations.set next ⟨0, s, [], [], [(r, range)], .pending⟩ }
  have hstart : replay l [.reserve 0 s next [] [] [(r, range)]] = .ok (flight, []) := by
    simp [replay, step, Ledger.reserve, Ledger.ownedScope, Ledger.active, Ledger.openScopes,
      h.root, hsc, h.freshReservation next (Nat.le_refl _), unique, repeated,
      hleased, Ledger.give, Ledger.put, List.forM, List.foldlM, Bind.bind, Except.bind, Except.map,
      Pure.pure, Except.pure, flight]
  -- Rollback branch
  have hback : ∃ back, replay flight [.rollback 0 next] = .ok (back, []) ∧
      ExtHolds names env (s :: restScopes) (next + 1) back := by
    have hrecl : flight.reclaimLease 0 (.pending next) (r, range) =
        .ok (flight.put r (outLease leases)) := by
      have hgetF : flight.resources.get r = some (outLease (place (.pending next, range) leases)) := by
        simp [flight, Ledger.put, Table.get_set]
      have hmemP : (.pending next, range) ∈ place (.pending next, range) leases :=
        (place_perm _ _).mem_iff.mpr List.mem_cons_self
      rw [reclaimLease_outLease hgetF hmemP, filter_place _ _ hnotInLeases]
    let back : Ledger :=
      { flight.put r (outLease leases) with
        reservations := flight.reservations.set next ⟨0, s, [], [], [(r, range)], .rolledBack⟩ }
    have hrb : replay flight [.rollback 0 next] = .ok (back, []) := by
      have hpend : flight.pending 0 next = .ok ⟨0, s, [], [], [(r, range)], .pending⟩ := by
        simp [Ledger.pending, Ledger.ownedScope, Ledger.active, flight, Ledger.put, h.root, hsc,
          Table.get_set, Bind.bind, Except.bind]
      have hstep : flight.rollback 0 next = .ok back := by
        unfold Ledger.rollback
        rw [hpend]
        simp only [List.foldlM, Bind.bind, Except.bind, hrecl, Pure.pure, Except.pure,
          Ledger.give, back]
        rfl
      simp [replay, step, hstep, Except.map]
    have hresEq : ∀ k, back.resources.get k = l.resources.get k := fun k => by
      by_cases hk : k = r
      · subst hk; simp [back, flight, Ledger.put, Table.get_set, hst]
      · simp [back, flight, Ledger.put, Table.get_set, hk]
    have hresvEq : back.reservations = l.reservations.set next ⟨0, s, [], [], [(r, range)], .rolledBack⟩ := by
      simp [back, flight, Table.set, List.filter_filter]
    have hbase := h.resolve_resv (record := ⟨0, s, [], [], [(r, range)], .rolledBack⟩) (by simp)
    refine ⟨back, hrb, {
      nodup := hbase.nodup
      named := hbase.named
      positive := hbase.positive
      scopesNonEmpty := hbase.scopesNonEmpty
      scopesNodup := hbase.scopesNodup
      scopesBelow := hbase.scopesBelow
      root := hbase.root
      scopeOpen := hbase.scopeOpen
      scopeClosed := hbase.scopeClosed
      freshScope := hbase.freshScope
      freshTask := hbase.freshTask
      freshResource := fun k hk => by rw [hresEq]; exact hbase.freshResource k hk
      freshReservation := fun k hk => by rw [hresvEq]; exact hbase.freshReservation k hk
      freshHandle := hbase.freshHandle
      resolved := fun k rec hget => by rw [hresvEq] at hget; exact hbase.resolved k rec hget
      handleCreator := hbase.handleCreator
      handle := hbase.handle
      handleNamed := hbase.handleNamed
      taskNamed := hbase.taskNamed
      childOnce := hbase.childOnce
      carriedOnce := hbase.carriedOnce
      carriedNamed := fun k st hget hlive => by rw [hresEq] at hget; exact hbase.carriedNamed k st hget hlive
      ownedState := fun z k hz => by simpa [hresEq] using hbase.ownedState z k hz
      capsuleState := fun z id hsc md pr sh rg ret out k hz hk => by
        simpa [hresEq] using hbase.capsuleState z id hsc md pr sh rg ret out k hz hk
      loanOwner := hbase.loanOwner
      leaseOwner := hbase.leaseOwner }⟩
  -- Commit + childSteps branch
  let leases' := place (.borrower next, range) leases
  let born : Ledger :=
    { flight with
      tasks := flight.tasks.set next ⟨.active, [], none⟩
      handles := flight.handles.set next (extHandleOf s next .writeLease r 0 range) }
  have hreclBorn : born.reclaimLease 0 (.pending next) (r, range) =
      .ok (born.put r (outLease leases)) := by
    have hgetB : born.resources.get r = some (outLease (place (.pending next, range) leases)) := by
      simp [born, flight, Ledger.put, Table.get_set]
    have hmemP : (.pending next, range) ∈ place (.pending next, range) leases :=
      (place_perm _ _).mem_iff.mpr List.mem_cons_self
    rw [reclaimLease_outLease hgetB hmemP, filter_place _ _ hnotInLeases]
  have hreplease : (born.put r (outLease leases)).lease 0 (.borrower next) (r, range) =
      .ok ((born.put r (outLease leases)).put r (outLease leases')) :=
    lease_outLease (by simp [Ledger.put, Table.get_set]) hnonempty (by omega) hdisj' hnoBorrowHolder
  let committed : Ledger :=
    { (born.put r (outLease leases)).put r (outLease leases') with
      reservations := flight.reservations.set next ⟨0, s, [], [], [(r, range)], .committed next next⟩ }
  have hcommit : step flight (.commit 0 next next next) = .ok (committed, []) := by
    have hpend : flight.pending 0 next = .ok ⟨0, s, [], [], [(r, range)], .pending⟩ := by
      simp [Ledger.pending, Ledger.ownedScope, Ledger.active, flight, Ledger.put, h.root, hsc,
        Table.get_set, Bind.bind, Except.bind]
    have hstep : flight.commit 0 next next next = .ok committed := by
      unfold Ledger.commit
      rw [hpend]
      have hft : (flight.tasks.get next).isSome = false := by
        simp [flight, Ledger.put, h.freshTask next (Nat.le_refl _)]
      have hfh : (flight.handles.get next).isSome = false := by
        simp [flight, Ledger.put, h.freshHandle next (Nat.le_refl _)]
      simp only [hft, hfh, Bool.false_eq_true, ite_false, Ledger.give, List.foldl_nil, List.foldlM,
        Bind.bind, Except.bind, Pure.pure, Except.pure]
      have hreclBorn' : (Ledger.mk (flight.tasks.set next ⟨.active, [], none⟩)
          flight.scopes flight.reservations
          (flight.handles.set next ⟨0, s, next, false, [], [(r, range)], false⟩)
          flight.resources).reclaimLease
          0 (.pending next) (r, range) = .ok (born.put r (outLease leases)) := hreclBorn
      rw [hreclBorn']
      simp only []
      rw [hreplease]
      simp only [committed, born, Ledger.put]
    simp [step, hstep, Except.map]
  have hcommRes : ∀ k, committed.resources.get k =
      if k = r then some (outLease leases') else l.resources.get k := fun k => by
    by_cases hk : k = r <;> simp [committed, born, flight, Ledger.put, Table.get_set, hk]
  have hchild := replay_childSteps (l := committed) wf hnz
    (paramRes := r) (by simp only [childFreshBase]; omega)
    (fun _ => by omega)
    (by simp [committed, born, Ledger.put, Table.get_set])
    (fun _ => h.freshScope (next + 1) (by omega))
    (fun _ k rec hget hcons => by
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget
        have := h.scopesBelow s List.mem_cons_self; simp [extHandleOf]; omega
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hcons
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret out =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have hrec := h.handle z hid hsc md pr sh rg ret out hslot
          rw [hrec.2.2.2.1, Option.some.injEq] at hget; subst hget
          have := h.scopesBelow hsc hrec.2.2.1; simp [extHandleOf]; omega
        | _ => simp [hslot, ExtSlot.child] at hz)
    (fun hsc => by
      have hne : next + 1 + (if w.nestedScope then 1 else 0) ≠ r := by omega
      have hge : next ≤ next + 1 + (if w.nestedScope then 1 else 0) := by omega
      rw [hcommRes, ite_false_of hne]; exact h.freshResource _ hge)
    (fun k hk1 _ => by
      have hne : k ≠ r := by simp only [childFreshBase] at hk1; omega
      rw [hcommRes, ite_false_of hne]; exact h.freshResource k (by simp only [childFreshBase] at hk1; omega))
    (fun hm => by simp [hmode] at hm)
    (fun k hget => by
      rw [hcommRes] at hget
      by_cases hk : k = r
      · rw [ite_true_of hk] at hget; simp [leases', outLease_place] at hget
      · rw [ite_false_of hk] at hget; exact absurd hget (h.noChildResource hnz))
    (fun k rec hget => by
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget)
    (fun k rec hget => by
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget)
  have ip := instantiate_props wf (paramRes := r) (freshBase := childFreshBase w next)
    (by simp only [childFreshBase]; omega)
  rcases hi : w.result.instantiate r (childFreshBase w next) with ⟨out, ret⟩
  rw [hi] at hchild ip
  obtain ⟨_, _, hndRet, huseOwned, hmemRet⟩ := ip
  have hnoParam : w.result.usesParam = false := by
    cases hu : w.result.usesParam
    · rfl
    · have := huseOwned hu; simp [hmode] at this
  obtain ⟨after, hchildRun, hA_tasks, hA_scopes, hA_resv, hA_han, hA_res⟩ := hchild
  let env' := extAssign env hName (.handle next s .writeLease r 0 range ret out)
  have hloans' : ∀ k, extLoans (hName :: names) env' k = extLoans names env k := fun k => by
    have h1 := extLoans_cons env (.handle next s .writeLease r 0 range ret out) k hhFresh
    simpa [env', ExtSlot.loan] using h1
  have hleases' : ∀ k, extLeases (hName :: names) env' k =
      (if k = r then [(.borrower next, range)] else []) ++ extLeases names env k := fun k => by
    have h1 := extLeases_cons env (.handle next s .writeLease r 0 range ret out) k hhFresh
    dsimp only [env']; rw [h1]
    by_cases hk : k = r
    · subst hk; simp [ExtSlot.lease]
    · simp [ExtSlot.lease, hk, Ne.symm hk]
  have hnotCarFresh : ∀ z k, childFreshBase w next ≤ k → k ∉ (env z).carries := by
    intro z k hge hcar
    have hkge : next ≤ k := by simp only [childFreshBase] at hge; omega
    cases hz : env z with
    | quiet => simp [hz, ExtSlot.carries] at hcar
    | owned r0 =>
      simp only [hz, ExtSlot.carries, List.mem_singleton] at hcar; subst hcar
      rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
        simp [h.freshResource k hkge] at hget
    | handle hid hsc md pr sh rg ret0 out0 =>
      simp only [hz, ExtSlot.carries] at hcar
      have hget := (h.capsuleState z hid hsc md pr sh rg ret0 out0 k hz hcar).2.2
      simp [h.freshResource k hkge] at hget
  have hnoLoanFresh : ∀ k, childFreshBase w next ≤ k → extLoans names env k = [] := by
    intro k hge
    by_cases he : extLoans names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.loanOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hnoLeaseFresh : ∀ k, childFreshBase w next ≤ k → extLeases names env k = [] := by
    intro k hge
    by_cases he : extLeases names env k = []
    · exact he
    · obtain ⟨z, hz⟩ := h.leaseOwner k he
      exact absurd (by simp [hz, ExtSlot.carries]) (hnotCarFresh z k hge)
  have hretRange : ∀ k ∈ ret, childFreshBase w next ≤ k ∧ k < next + childSpan w := fun k hk => by
    rcases (hmemRet k).mp hk with ⟨_, hup⟩ | ⟨hle, hlt⟩
    · simp [hnoParam] at hup
    · exact ⟨hle, by simp only [childFreshBase, childSpan] at hlt ⊢; omega⟩
  have hspanPos : 1 ≤ childSpan w := by unfold childSpan; omega
  have hskip := h.skip (next' := next + childSpan w) (by omega)
  refine ⟨flight, hstart, hback, after, replay_step hcommit hchildRun, {
    nodup := List.nodup_cons.mpr ⟨hhFresh, h.nodup⟩
    named := fun z hne => by
      by_cases hzh : z = hName
      · exact hzh ▸ List.mem_cons_self
      · rw [extAssign_other _ _ hzh] at hne; exact List.mem_cons_of_mem _ (h.named z hne)
    positive := hskip.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := hskip.scopesBelow
    root := by rw [hA_tasks 0, ite_false_of (Ne.symm hnz)]; simp [committed, born, flight, Ledger.put, Table.get_set, Ne.symm hnz, h.root]
    scopeOpen := fun q hq => by
      have hqlt := h.scopesBelow q hq
      have hne : q ≠ next + 1 := by omega
      rw [hA_scopes q, ite_false_of (by simp [hne])]; exact h.scopeOpen q hq
    scopeClosed := fun k rec hget hact => by
      rw [hA_scopes k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; cases hact
      · exact h.scopeClosed k rec hget hact
    freshScope := fun k hk => by
      rw [hA_scopes k, ite_false_of (by intro ⟨hns, eq⟩; simp [childSpan, hns] at hk; omega)]
      exact h.freshScope k (by omega)
    freshTask := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_tasks k, ite_false_of hne]
      simp [committed, born, flight, Ledger.put, Table.get_set, hne, h.freshTask k (by omega)]
    freshResource := fun k hk => by
      have hnotRet : k ∉ ret := fun hmem => by have := (hretRange k hmem).2; omega
      have hneR : k ≠ r := by omega
      have hneSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨hsc, eq⟩; unfold childSpan at hk; cases w.nestedScope <;> simp [hsc] at hk eq <;> omega
      rw [hA_res k, ite_false_of hnotRet, ite_false_of (by simp [hmode]), ite_false_of hneSc, hcommRes, ite_false_of hneR]
      exact h.freshResource k (by omega)
    freshReservation := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_resv]; simp [committed, flight, Table.get_set, hne, h.freshReservation k (by omega)]
    freshHandle := fun k hk => by
      have hne : k ≠ next := by omega
      rw [hA_han]; simp [committed, born, flight, Ledger.put, Table.get_set, hne, h.freshHandle k (by omega)]
    resolved := fun k rec hget => by
      rw [hA_resv] at hget
      simp only [committed, flight, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp
      · exact h.resolved k rec hget
    handleCreator := fun k rec hget => by
      rw [hA_han] at hget
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget
    handle := fun z id hsc md pr sh rg ret0 out0 hz => by
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        refine ⟨hnz, by omega, List.mem_cons_self, ?_, ?_, hndRet, fun q hq => (hretRange q hq).2⟩
        · rw [hA_han]; simp [committed, born, Ledger.put, Table.get_set, range]
        · rw [hA_tasks next, ite_true_of rfl]
      · rw [extAssign_other _ _ hzh] at hz
        obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle z id hsc md pr sh rg ret0 out0 hz
        have hidNe : id ≠ next := by omega
        refine ⟨h1, by omega, h3, ?_, ?_, h6, fun q hq => by have := h7 q hq; omega⟩
        · rw [hA_han]; simp [committed, born, flight, Ledger.put, Table.get_set, hidNe, h4]
        · rw [hA_tasks id, ite_false_of hidNe]; simp [committed, born, flight, Ledger.put, Table.get_set, hidNe, h5]
    handleNamed := fun k rec hget hopen => by
      rw [hA_han] at hget
      simp only [committed, born, flight, Ledger.put, Table.get_set] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    taskNamed := fun k rec hget hknz hph => by
      rw [hA_tasks k] at hget
      split at hget
      · next hk => subst hk; exact ⟨hName, by simp [extAssign_same, ExtSlot.child]⟩
      · next hne =>
        simp only [committed, born, flight, Ledger.put, Table.get_set, hne, ite_false] at hget
        obtain ⟨z, hz⟩ := h.taskNamed k rec hget hknz hph
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.child] at hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    childOnce := fun a b k ha hb => by
      have hOldNe : ∀ z, z ≠ hName → (env z).child = some k → k ≠ next := by
        intro z _ hz
        cases hslot : env z with
        | handle hid hsc md pr sh rg ret0 out0 =>
          simp only [hslot, ExtSlot.child, Option.some.injEq] at hz; subst hz
          have := (h.handle z hid hsc md pr sh rg ret0 out0 hslot).2.1; omega
        | _ => simp [hslot, ExtSlot.child] at hz
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at ha; subst ha
        rw [extAssign_other _ _ hbh] at hb; exact absurd rfl (hOldNe b hbh hb)
      · subst hbh; simp only [extAssign_same, ExtSlot.child, Option.some.injEq] at hb; subst hb
        rw [extAssign_other _ _ hah] at ha; exact absurd rfl (hOldNe a hah ha)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        exact h.childOnce a b k ha hb
    carriedOnce := fun a b k ha hb => by
      by_cases hah : a = hName <;> by_cases hbh : b = hName
      · rw [hah, hbh]
      · subst hah; simp only [extAssign_same, ExtSlot.carries] at ha
        rw [extAssign_other _ _ hbh] at hb
        exact absurd hb (hnotCarFresh b k (hretRange k ha).1)
      · subst hbh; simp only [extAssign_same, ExtSlot.carries] at hb
        rw [extAssign_other _ _ hah] at ha
        exact absurd ha (hnotCarFresh a k (hretRange k hb).1)
      · rw [extAssign_other _ _ hah] at ha; rw [extAssign_other _ _ hbh] at hb
        exact h.carriedOnce a b k ha hb
    carriedNamed := fun k st hget hlive => by
      rw [hA_res k] at hget
      by_cases hk : k ∈ ret
      · exact ⟨hName, by simp [extAssign_same, ExtSlot.carries, hk]⟩
      · rw [ite_false_of hk, ite_false_of (by simp [hmode])] at hget
        by_cases hsc : w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)
        · rw [ite_true_of hsc, Option.some.injEq] at hget; exact absurd hget.symm hlive
        · rw [ite_false_of hsc, hcommRes] at hget
          by_cases hkr : k = r
          · subst hkr
            have hxh : x ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hown; cases hown
            exact ⟨x, by simp [extAssign_other _ _ hxh, hown, ExtSlot.carries]⟩
          · rw [ite_false_of hkr] at hget
            obtain ⟨z, hz⟩ := h.carriedNamed k st hget hlive
            have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; simp [ExtSlot.carries] at hz
            exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    ownedState := fun z k hz => by
      rw [hloans', hleases']
      have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
      rw [extAssign_other _ _ hzh] at hz
      have hknotRet : k ∉ ret := fun hmem =>
        hnotCarFresh z k (hretRange k hmem).1 (by simp [hz, ExtSlot.carries])
      have hklt : k < next := by
        rcases h.ownedState z k hz with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
          exact h.res_below hget
      have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
        rintro ⟨_, eq⟩; omega
      by_cases hkr : k = r
      · subst hkr
        refine .inr (.inl ⟨by simp, hnl, leases', ?_, ?_⟩)
        · simp only [ite_true, List.singleton_append]
          exact (place_perm _ _).trans (hperm.cons _)
        · rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_true_of rfl]
      · have hresK : after.resources.get k = l.resources.get k := by
          rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_false_of hkr]
        simpa [hkr, hresK] using h.ownedState z k hz
    capsuleState := fun z id hsc md pr sh rg ret0 out0 k hz hk => by
      rw [hloans', hleases']
      by_cases hzh : z = hName
      · subst hzh
        simp only [extAssign_same, ExtSlot.handle.injEq] at hz
        obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ := hz
        have hge := (hretRange k hk).1
        have hkr : k ≠ r := by simp only [childFreshBase] at hge; omega
        exact ⟨hnoLoanFresh k hge, by simp [hkr, hnoLeaseFresh k hge], by rw [hA_res k, ite_true_of hk]⟩
      · rw [extAssign_other _ _ hzh] at hz
        have hknotRet : k ∉ ret := fun hmem =>
          hnotCarFresh z k (hretRange k hmem).1 (by simp [hz, ExtSlot.carries, hk])
        have hklt : k < next := (h.handle z id hsc md pr sh rg ret0 out0 hz).2.2.2.2.2.2 k hk
        have hnotSc : ¬ (w.scratch = true ∧ k = next + 1 + (if w.nestedScope then 1 else 0)) := by
          rintro ⟨_, eq⟩; omega
        have hkr : k ≠ r := fun eq => by
          subst eq
          have := h.carriedOnce z x k (by simp [hz, ExtSlot.carries, hk])
            (by simp [hown, ExtSlot.carries])
          subst this; rw [hown] at hz; cases hz
        have hresK : after.resources.get k = l.resources.get k := by
          rw [hA_res k, ite_false_of hknotRet, ite_false_of (by simp [hmode]), ite_false_of hnotSc,
            hcommRes, ite_false_of hkr]
        simpa [hkr, hresK] using h.capsuleState z id hsc md pr sh rg ret0 out0 k hz hk
    loanOwner := fun k hne => by
      rw [hloans'] at hne
      obtain ⟨z, hz⟩ := h.loanOwner k hne
      have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
      exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩
    leaseOwner := fun k hne => by
      rw [hleases'] at hne
      by_cases hkr : k = r
      · subst hkr
        have hxh : x ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hown; cases hown
        exact ⟨x, by simp [extAssign_other _ _ hxh, hown]⟩
      · simp only [hkr, ite_false, List.nil_append] at hne
        obtain ⟨z, hz⟩ := h.leaseOwner k hne
        have hzh : z ≠ hName := fun eq => by rw [eq, h.unnamed hhFresh] at hz; cases hz
        exact ⟨z, by simp [extAssign_other _ _ hzh, hz]⟩ }⟩

/-! ### `join` and `failJoin` -/

private theorem extAssignMany_other (env : Nat → ExtSlot) :
    ∀ {pairs : List (Nat × Nat)} {z : Nat}, (∀ p ∈ pairs, z ≠ p.1) →
      extAssignMany env pairs z = env z
  | [], _, _ => rfl
  | (y, r) :: rest, z, hne => by
    have hz : z ≠ y := hne (y, r) List.mem_cons_self
    rw [extAssignMany, extAssignMany_other _ (fun p hp => hne p (List.mem_cons_of_mem _ hp)),
      extAssign_other env _ hz]

private theorem extAssignMany_mem (env : Nat → ExtSlot) :
    ∀ {ys rs : List Nat}, ys.Nodup → ys.length = rs.length →
      ∀ {y r : Nat}, (y, r) ∈ ys.zip rs → extAssignMany env (ys.zip rs) y = .owned r
  | [], _, _, _, _, _, hm => by simp at hm
  | _, [], _, hlen, _, _, hm => by simp at hlen; subst hlen; simp at hm
  | y0 :: ys, r0 :: rs, hnd, hlen, y, r, hm => by
    rw [List.nodup_cons] at hnd
    simp only [List.zip_cons_cons, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · simp only [List.zip_cons_cons, extAssignMany]
      rw [extAssignMany_other _ (fun p hp eq => hnd.1 (by subst eq; exact (List.of_mem_zip hp).1)),
        extAssign_same]
    · simp only [List.zip_cons_cons, extAssignMany]
      exact extAssignMany_mem _ hnd.2 (by simpa using hlen) hm

private theorem extAssignMany_cases (env : Nat → ExtSlot)
    {ys rs : List Nat} (hnd : ys.Nodup) (hlen : ys.length = rs.length) (z : Nat) :
    (∃ r, (z, r) ∈ ys.zip rs ∧ extAssignMany env (ys.zip rs) z = .owned r) ∨
    (z ∉ ys ∧ extAssignMany env (ys.zip rs) z = env z) := by
  by_cases hz : z ∈ ys
  · obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem hz
    have hmem : (ys[i], rs[i]'(by omega)) ∈ ys.zip rs := by
      refine List.mem_iff_getElem.mpr ⟨i, by simp [hlen]; omega, by simp⟩
    exact .inl ⟨rs[i]'(by omega), hmem, extAssignMany_mem env hnd hlen hmem⟩
  · exact .inr ⟨hz, extAssignMany_other env fun p hp eq => hz (by subst eq; exact (List.of_mem_zip hp).1)⟩

private theorem extLoans_assignMany {names ys rs : List Nat} (env : Nat → ExtSlot) (k : Nat)
    (hdisj : ∀ y ∈ ys, y ∉ names) (hnd : ys.Nodup) (hlen : ys.length = rs.length) :
    extLoans (ys ++ names) (extAssignMany env (ys.zip rs)) k = extLoans names env k := by
  have h1 : extLoans names (extAssignMany env (ys.zip rs)) k = extLoans names env k :=
    filterMap_congr fun z hz => by
      rw [extAssignMany_other env (fun p hp eq => hdisj p.1 (List.of_mem_zip hp).1 (by subst eq; exact hz))]
  have h2 : extLoans ys (extAssignMany env (ys.zip rs)) k = [] := by
    unfold extLoans
    rw [List.filterMap_eq_nil_iff]
    intro y hy
    rcases extAssignMany_cases env hnd hlen y with ⟨r, _, heq⟩ | ⟨hnot, _⟩
    · simp [heq, ExtSlot.loan]
    · exact absurd hy hnot
  unfold extLoans at h1 h2 ⊢
  rw [List.filterMap_append, h2, List.nil_append, h1]

private theorem extLeases_assignMany {names ys rs : List Nat} (env : Nat → ExtSlot) (k : Nat)
    (hdisj : ∀ y ∈ ys, y ∉ names) (hnd : ys.Nodup) (hlen : ys.length = rs.length) :
    extLeases (ys ++ names) (extAssignMany env (ys.zip rs)) k = extLeases names env k := by
  have h1 : extLeases names (extAssignMany env (ys.zip rs)) k = extLeases names env k :=
    filterMap_congr fun z hz => by
      rw [extAssignMany_other env (fun p hp eq => hdisj p.1 (List.of_mem_zip hp).1 (by subst eq; exact hz))]
  have h2 : extLeases ys (extAssignMany env (ys.zip rs)) k = [] := by
    unfold extLeases
    rw [List.filterMap_eq_nil_iff]
    intro y hy
    rcases extAssignMany_cases env hnd hlen y with ⟨r, _, heq⟩ | ⟨hnot, _⟩
    · simp [heq, ExtSlot.lease]
    · exact absurd hy hnot
  unfold extLeases at h1 h2 ⊢
  rw [List.filterMap_append, h2, List.nil_append, h1]

private theorem zip_unique_right {ys rs : List Nat} (hndR : rs.Nodup) (hlen : ys.length = rs.length)
    {a b r : Nat} (ha : (a, r) ∈ ys.zip rs) (hb : (b, r) ∈ ys.zip rs) : a = b := by
  induction ys generalizing rs with
  | nil => simp at ha
  | cons y0 ys ih =>
    cases rs with
    | nil => simp at hlen
    | cons r0 rs =>
      rw [List.nodup_cons] at hndR
      simp only [List.zip_cons_cons, List.mem_cons, Prod.mk.injEq] at ha hb
      rcases ha with ⟨rfl, rfl⟩ | ha <;> rcases hb with ⟨rfl, hr⟩ | hb
      · rfl
      · exact absurd (List.of_mem_zip hb).2 hndR.1
      · subst hr; exact absurd (List.of_mem_zip ha).2 hndR.1
      · exact ih hndR.2 (by simpa using hlen) ha hb

private theorem mem_zip_of_mem_right {ys rs : List Nat} (hlen : ys.length = rs.length)
    {r : Nat} (hr : r ∈ rs) : ∃ y, (y, r) ∈ ys.zip rs := by
  obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem hr
  exact ⟨ys[i]'(by omega), List.mem_iff_getElem.mpr ⟨i, by simp [hlen, hi], by simp⟩⟩

private theorem perm_filter_unique [BEq α] [LawfulBEq α] {a : α} {l1 l2 : List α}
    (hperm : l1.Perm (a :: l2)) (hnot : a ∉ l2) : (l1.filter (· != a)).Perm l2 := by
  have h1 : (l1.filter (· != a)).Perm ((a :: l2).filter (· != a)) := hperm.filter _
  have h2 : l2.filter (· != a) = l2 := List.filter_eq_self.mpr fun e he => by
    simpa using fun eq : e = a => hnot (eq ▸ he)
  simpa [h2] using h1

theorem ExtHolds.join {names env scopes next l} (h : ExtHolds names env scopes next l)
    {hName id hScope paramRes shareAmt : Nat} {mode : ParamMode} {range : Range}
    {ret : List Nat} {out : Outcome} {ys : List Nat}
    (hslot : env hName = .handle id hScope mode paramRes shareAmt range ret out)
    (hndYs : ys.Nodup) (hlen : ys.length = ret.length) (hdisj : ∀ y ∈ ys, y ∉ names) :
    ∃ m, replay l [.join 0 id] = .ok (m, [⟨out, ret⟩]) ∧
      ExtHolds (ys ++ names) (extAssignMany (extAssign env hName .quiet) (ys.zip ret))
        scopes next m := by
  obtain ⟨hidNz, hidLt, hscIn, hhan, htask, hndRet, hretLt⟩ :=
    h.handle hName id hScope mode paramRes shareAmt range ret out hslot
  obtain ⟨parent, hscOpen⟩ := h.scopeOpen hScope hscIn
  have hhin : hName ∈ names := h.named hName (by simp [hslot])
  have hjoinable : l.joinable 0 id = .ok (extHandleOf hScope id mode paramRes shareAmt range) := by
    simp [Ledger.joinable, Ledger.ownedScope, Ledger.active, h.root, hhan, hscOpen, extHandleOf,
      Bind.bind, Except.bind]
  -- Reclaim loan or lease
  have hreclaim : ∃ l1,
      ((extHandleOf hScope id mode paramRes shareAmt range).loans.foldlM
        (fun l loan => l.reclaim 0 (.borrower id) loan) l >>= fun lent =>
       (extHandleOf hScope id mode paramRes shareAmt range).leases.foldlM
        (fun l loan => l.reclaimLease 0 (.borrower id) loan) lent) = .ok l1 ∧
      l1.tasks = l.tasks ∧ l1.scopes = l.scopes ∧ l1.reservations = l.reservations ∧
      l1.handles = l.handles ∧
      (∀ k, (mode = .readLoan → k ≠ paramRes) → (mode = .writeLease → k ≠ paramRes) →
        l1.resources.get k = l.resources.get k) ∧
      (mode = .readLoan → ∃ shares',
        shares'.Perm (extLoans names (extAssign env hName .quiet) paramRes) ∧
        l1.resources.get paramRes = some (outLoan shares')) ∧
      (mode = .writeLease → ∃ leases',
        leases'.Perm (extLeases names (extAssign env hName .quiet) paramRes) ∧
        l1.resources.get paramRes = some (outLease leases')) := by
    cases mode with
    | owned =>
      exact ⟨l, by simp [extHandleOf, Bind.bind, Except.bind, Pure.pure, Except.pure],
        rfl, rfl, rfl, rfl, fun _ _ _ => rfl, by simp, by simp⟩
    | readLoan =>
      have hrel := extLoans_release h.nodup env hhin paramRes
      simp only [hslot, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
      have hneLoans : extLoans names env paramRes ≠ [] := by
        intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
      obtain ⟨ox, hox⟩ := h.loanOwner paramRes hneLoans
      have hnw : extLeases names env paramRes = [] := by
        rcases h.ownedState ox paramRes hox with ⟨_, hnw, _⟩ | ⟨_, hnl, _⟩ | ⟨hnl, _⟩
        · exact hnw
        · exact absurd hnl hneLoans
        · exact absurd hnl hneLoans
      obtain ⟨shares, hperm, hst⟩ := h.owned_loans hox hnw
      have hperm' : shares.Perm ((.borrower id, shareAmt) :: extLoans names (extAssign env hName .quiet) paramRes) :=
        hperm.trans hrel
      have hmem : (.borrower id, shareAmt) ∈ shares := hperm'.mem_iff.mpr List.mem_cons_self
      have hnotIn : (.borrower id, shareAmt) ∉ extLoans names (extAssign env hName .quiet) paramRes := by
        intro hin
        unfold extLoans at hin
        rw [List.mem_filterMap] at hin
        obtain ⟨z, _, hz⟩ := hin
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; simp [ExtSlot.loan] at hz
        rw [extAssign_other env .quiet hzh] at hz
        cases hsz : env z with
        | handle hid2 hsc2 md2 pr2 sh2 rg2 ret2 out2 =>
          cases md2 <;> simp only [hsz, ExtSlot.loan, reduceCtorEq] at hz
          split at hz
          · simp only [Option.some.injEq, Prod.mk.injEq, Holder.borrower.injEq] at hz
            exact hzh (h.childOnce z hName id (by simp [hsz, ExtSlot.child, hz.1])
              (by simp [hslot, ExtSlot.child]))
          · cases hz
        | _ => simp [hsz, ExtSlot.loan] at hz
      have hrec := reclaim_outLoan hst hmem
      refine ⟨l.put paramRes (outLoan (shares.filter (· != (.borrower id, shareAmt)))),
        by simp [extHandleOf, List.foldlM, hrec, Bind.bind, Except.bind, Pure.pure, Except.pure],
        rfl, rfl, rfl, rfl,
        fun k hk _ => by simp [Ledger.put, Table.get_set, hk rfl],
        fun _ => ⟨_, perm_filter_unique hperm' hnotIn, by simp [Ledger.put, Table.get_set]⟩,
        by simp⟩
    | writeLease =>
      have hrel := extLeases_release h.nodup env hhin paramRes
      simp only [hslot, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
      have hneLeases : extLeases names env paramRes ≠ [] := by
        intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
      obtain ⟨ox, hox⟩ := h.leaseOwner paramRes hneLeases
      have hnl : extLoans names env paramRes = [] := by
        rcases h.ownedState ox paramRes hox with ⟨_, hnw, _⟩ | ⟨_, hnl, _⟩ | ⟨_, hnw, _⟩
        · exact absurd hnw hneLeases
        · exact hnl
        · exact absurd hnw hneLeases
      obtain ⟨leases, hperm, hst⟩ := h.owned_leases hox hnl
      have hperm' : leases.Perm ((.borrower id, range) :: extLeases names (extAssign env hName .quiet) paramRes) :=
        hperm.trans hrel
      have hmem : (.borrower id, range) ∈ leases := hperm'.mem_iff.mpr List.mem_cons_self
      have hnotIn : (.borrower id, range) ∉ extLeases names (extAssign env hName .quiet) paramRes := by
        intro hin
        unfold extLeases at hin
        rw [List.mem_filterMap] at hin
        obtain ⟨z, _, hz⟩ := hin
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; simp [ExtSlot.lease] at hz
        rw [extAssign_other env .quiet hzh] at hz
        cases hsz : env z with
        | handle hid2 hsc2 md2 pr2 sh2 rg2 ret2 out2 =>
          cases md2 <;> simp only [hsz, ExtSlot.lease, reduceCtorEq] at hz
          split at hz
          · simp only [Option.some.injEq, Prod.mk.injEq, Holder.borrower.injEq] at hz
            exact hzh (h.childOnce z hName id (by simp [hsz, ExtSlot.child, hz.1])
              (by simp [hslot, ExtSlot.child]))
          · cases hz
        | _ => simp [hsz, ExtSlot.lease] at hz
      have hrec := reclaimLease_outLease hst hmem
      refine ⟨l.put paramRes (outLease (leases.filter (· != (.borrower id, range)))),
        by simp [extHandleOf, List.foldlM, hrec, Bind.bind, Except.bind, Pure.pure, Except.pure],
        rfl, rfl, rfl, rfl,
        fun k _ hk => by simp [Ledger.put, Table.get_set, hk rfl],
        by simp,
        fun _ => ⟨_, perm_filter_unique hperm' hnotIn, by simp [Ledger.put, Table.get_set]⟩⟩
  obtain ⟨l1, hreclOk, h1t, h1s, h1rv, h1h, h1other, h1loan, h1lease⟩ := hreclaim
  let moved := (l1.setTask id ⟨.joined, [], none⟩).give ret (.task 0)
  let m : Ledger :=
    { moved with
      handles := moved.handles.set id
        { extHandleOf hScope id mode paramRes shareAmt range with consumed := true } }
  have hrun : replay l [.join 0 id] = .ok (m, [⟨out, ret⟩]) := by
    have hstep : l.join 0 id = .ok (m, ⟨out, ret⟩) := by
      unfold Ledger.join
      rw [hjoinable]
      have hch : (extHandleOf hScope id mode paramRes shareAmt range).child = id := rfl
      simp only [Bind.bind, Except.bind, hch, htask]
      cases hrecl1 : (extHandleOf hScope id mode paramRes shareAmt range).loans.foldlM
          (fun l loan => l.reclaim 0 (.borrower id) loan) l with
      | error e => simp [hrecl1, Bind.bind, Except.bind] at hreclOk
      | ok lent =>
        simp only [hrecl1, Bind.bind, Except.bind] at hreclOk ⊢
        rw [hreclOk]
        rfl
    simp [replay, step, hstep, Except.map]
  let env0 := extAssign env hName .quiet
  let env' := extAssignMany env0 (ys.zip ret)
  have hloans' : ∀ k, extLoans (ys ++ names) env' k = extLoans names env0 k := fun k =>
    extLoans_assignMany env0 k hdisj hndYs hlen
  have hleases' : ∀ k, extLeases (ys ++ names) env' k = extLeases names env0 k := fun k =>
    extLeases_assignMany env0 k hdisj hndYs hlen
  have hloansOther : ∀ k, (mode = .readLoan → k ≠ paramRes) →
      extLoans names env0 k = extLoans names env k := fun k hk =>
    extLoans_quiet env hName k (by cases mode <;> simp [hslot, ExtSlot.loan]; intro eq; exact hk rfl eq.symm)
  have hleasesOther : ∀ k, (mode = .writeLease → k ≠ paramRes) →
      extLeases names env0 k = extLeases names env k := fun k hk =>
    extLeases_quiet env hName k (by cases mode <;> simp [hslot, ExtSlot.lease]; intro eq; exact hk rfl eq.symm)
  have hParamNotRet : (mode = .readLoan ∨ mode = .writeLease) → paramRes ∉ ret := by
    rintro (hm | hm) hmem
    · have hrel := extLoans_release h.nodup env hhin paramRes
      simp only [hslot, hm, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
      have hcap := (h.capsuleState hName id hScope mode paramRes shareAmt range ret out paramRes hslot hmem).1
      rw [hcap] at hrel; have := hrel.length_eq; simp at this
    · have hrel := extLeases_release h.nodup env hhin paramRes
      simp only [hslot, hm, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
      have hcap := (h.capsuleState hName id hScope mode paramRes shareAmt range ret out paramRes hslot hmem).2.1
      rw [hcap] at hrel; have := hrel.length_eq; simp at this
  have hmtasks : ∀ k, m.tasks.get k = if k = id then some ⟨.joined, [], none⟩ else l.tasks.get k := fun k => by
    simp [m, moved, (give_other_tables _ _ _).1, Ledger.setTask, h1t, Table.get_set]
  have hmscopes : m.scopes = l.scopes := by
    simp [m, moved, (give_other_tables _ _ _).2.1, Ledger.setTask, h1s]
  have hmresv : m.reservations = l.reservations := by
    simp [m, moved, (give_other_tables _ _ _).2.2.1, Ledger.setTask, h1rv]
  have hmhan : ∀ k, m.handles.get k =
      if k = id then some { extHandleOf hScope id mode paramRes shareAmt range with consumed := true }
      else l.handles.get k := fun k => by
    simp [m, moved, (give_other_tables _ _ _).2.2.2, Ledger.setTask, h1h, Table.get_set]
  have hmres : ∀ k, m.resources.get k =
      if k ∈ ret then some (.live (.task 0)) else l1.resources.get k := fun k => by
    simp [m, moved, give_get, Ledger.setTask]
  refine ⟨m, hrun, {
    nodup := List.nodup_append.mpr ⟨hndYs, h.nodup, fun a ha b hb eq => hdisj a ha (eq ▸ hb)⟩
    named := fun z hne => by
      rcases extAssignMany_cases env0 hndYs hlen z with ⟨r, hzip, _⟩ | ⟨_, heq⟩
      · exact List.mem_append_left _ (List.of_mem_zip hzip).1
      · rw [heq] at hne; dsimp only [env0] at hne
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hne; exact hne rfl
        rw [extAssign_other env .quiet hzh] at hne
        exact List.mem_append_right _ (h.named z hne)
    positive := h.positive
    scopesNonEmpty := h.scopesNonEmpty
    scopesNodup := h.scopesNodup
    scopesBelow := h.scopesBelow
    root := by rw [hmtasks 0, ite_false_of (Ne.symm hidNz)]; exact h.root
    scopeOpen := by rw [hmscopes]; exact h.scopeOpen
    scopeClosed := by rw [hmscopes]; exact h.scopeClosed
    freshScope := by rw [hmscopes]; exact h.freshScope
    freshTask := fun k hk => by rw [hmtasks k, ite_false_of (by omega)]; exact h.freshTask k hk
    freshResource := fun k hk => by
      have hnotRet : k ∉ ret := fun hmem => by have := hretLt k hmem; omega
      rw [hmres k, ite_false_of hnotRet]
      have hneP : (mode = .readLoan → k ≠ paramRes) ∧ (mode = .writeLease → k ≠ paramRes) := by
        constructor <;> intro hm eq <;> subst eq
        · have hrel := extLoans_release h.nodup env hhin k
          simp only [hslot, hm, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
          have hne : extLoans names env k ≠ [] := by intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
          obtain ⟨ox, hox⟩ := h.loanOwner k hne
          rcases h.ownedState ox k hox with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
            simp [h.freshResource k hk] at hget
        · have hrel := extLeases_release h.nodup env hhin k
          simp only [hslot, hm, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
          have hne : extLeases names env k ≠ [] := by intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
          obtain ⟨ox, hox⟩ := h.leaseOwner k hne
          rcases h.ownedState ox k hox with ⟨_, _, _, _, hget⟩ | ⟨_, _, _, _, hget⟩ | ⟨_, _, hget⟩ <;>
            simp [h.freshResource k hk] at hget
      rw [h1other k hneP.1 hneP.2]; exact h.freshResource k hk
    freshReservation := by rw [hmresv]; exact h.freshReservation
    freshHandle := fun k hk => by rw [hmhan k, ite_false_of (by omega)]; exact h.freshHandle k hk
    resolved := by rw [hmresv]; exact h.resolved
    handleCreator := fun k rec hget => by
      rw [hmhan k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; rfl
      · exact h.handleCreator k rec hget
    handle := fun z hid hsc md pr sh rg ret0 out0 hz => by
      rcases extAssignMany_cases env0 hndYs hlen z with ⟨_, _, heq⟩ | ⟨_, heq⟩
      · rw [heq] at hz; cases hz
      · rw [heq] at hz; dsimp only [env0] at hz
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
        rw [extAssign_other env .quiet hzh] at hz
        have hneId : hid ≠ id := fun eq =>
          hzh (h.childOnce z hName id (by simp [hz, eq, ExtSlot.child]) (by simp [hslot, ExtSlot.child]))
        obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h.handle z hid hsc md pr sh rg ret0 out0 hz
        exact ⟨h1, h2, h3, by rw [hmhan hid, ite_false_of hneId]; exact h4,
          by rw [hmtasks hid, ite_false_of hneId]; exact h5, h6, h7⟩
    handleNamed := fun k rec hget hopen => by
      rw [hmhan k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; simp at hopen
      · next hne =>
        obtain ⟨z, hz⟩ := h.handleNamed k rec hget hopen
        have hzh : z ≠ hName := fun eq => by rw [eq, hslot] at hz; simp [ExtSlot.child] at hz; exact hne hz.symm
        have hznotYs : z ∉ ys := fun hin => hdisj z hin (h.named z fun hq => by simp [hq, ExtSlot.child] at hz)
        exact ⟨z, (by rw [extAssignMany_other env0 (fun p hp eq => hznotYs (by subst eq; exact (List.of_mem_zip hp).1))]; dsimp only [env0]; rw [extAssign_other env .quiet hzh]; exact hz)⟩
    taskNamed := fun k rec hget hknz hph => by
      rw [hmtasks k] at hget
      split at hget
      · simp only [Option.some.injEq] at hget; subst hget; exact absurd rfl hph
      · next hne =>
        obtain ⟨z, hz⟩ := h.taskNamed k rec hget hknz hph
        have hzh : z ≠ hName := fun eq => by rw [eq, hslot] at hz; simp [ExtSlot.child] at hz; exact hne hz.symm
        have hznotYs : z ∉ ys := fun hin => hdisj z hin (h.named z fun hq => by simp [hq, ExtSlot.child] at hz)
        exact ⟨z, (by rw [extAssignMany_other env0 (fun p hp eq => hznotYs (by subst eq; exact (List.of_mem_zip hp).1))]; dsimp only [env0]; rw [extAssign_other env .quiet hzh]; exact hz)⟩
    childOnce := fun a b k ha hb => by
      have hOld : ∀ z, (env' z).child = some k → z ∉ ys ∧ z ≠ hName ∧ (env z).child = some k := by
        intro z hz
        dsimp only [env'] at hz
        rcases extAssignMany_cases env0 hndYs hlen z with ⟨_, _, heq⟩ | ⟨hnot, heq⟩
        · rw [heq] at hz; simp [ExtSlot.child] at hz
        · rw [heq] at hz; dsimp only [env0] at hz
          have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; simp [ExtSlot.child] at hz
          rw [extAssign_other env .quiet hzh] at hz
          exact ⟨hnot, hzh, hz⟩
      exact h.childOnce a b k (hOld a ha).2.2 (hOld b hb).2.2
    carriedOnce := fun a b k ha hb => by
      rcases extAssignMany_cases env0 hndYs hlen a with ⟨ra, hza, hea⟩ | ⟨_, hea⟩ <;>
        rcases extAssignMany_cases env0 hndYs hlen b with ⟨rb, hzb, heb⟩ | ⟨_, heb⟩
      · rw [hea] at ha; rw [heb] at hb
        simp only [ExtSlot.carries, List.mem_singleton] at ha hb; subst ha; subst hb
        exact zip_unique_right hndRet hlen hza hzb
      · rw [hea] at ha; rw [heb] at hb; dsimp only [env0] at hb
        simp only [ExtSlot.carries, List.mem_singleton] at ha; subst ha
        have hbh : b ≠ hName := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.carries] at hb
        rw [extAssign_other env .quiet hbh] at hb
        exact absurd (h.carriedOnce b hName k hb (by simp [hslot, ExtSlot.carries, (List.of_mem_zip hza).2])) hbh
      · rw [hea] at ha; rw [heb] at hb; dsimp only [env0] at ha
        simp only [ExtSlot.carries, List.mem_singleton] at hb; subst hb
        have hah : a ≠ hName := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.carries] at ha
        rw [extAssign_other env .quiet hah] at ha
        exact absurd (h.carriedOnce a hName k ha (by simp [hslot, ExtSlot.carries, (List.of_mem_zip hzb).2])) hah
      · rw [hea] at ha; rw [heb] at hb; dsimp only [env0] at ha hb
        have hah : a ≠ hName := fun eq => by rw [eq, extAssign_same] at ha; simp [ExtSlot.carries] at ha
        have hbh : b ≠ hName := fun eq => by rw [eq, extAssign_same] at hb; simp [ExtSlot.carries] at hb
        rw [extAssign_other env .quiet hah] at ha; rw [extAssign_other env .quiet hbh] at hb
        exact h.carriedOnce a b k ha hb
    carriedNamed := fun k st hget hlive => by
      rw [hmres k] at hget
      by_cases hk : k ∈ ret
      · obtain ⟨y, hzip⟩ := mem_zip_of_mem_right hlen hk
        exact ⟨y, by rw [extAssignMany_mem env0 hndYs hlen hzip]; simp [ExtSlot.carries]⟩
      · rw [ite_false_of hk] at hget
        have hnamed : ∃ z, k ∈ (env z).carries := by
          by_cases hkp : (mode = .readLoan ∨ mode = .writeLease) ∧ k = paramRes
          · rcases hkp with ⟨hm | hm, rfl⟩
            · have hrel := extLoans_release h.nodup env hhin k
              simp only [hslot, hm, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
              have hne : extLoans names env k ≠ [] := by intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
              obtain ⟨ox, hox⟩ := h.loanOwner k hne
              exact ⟨ox, by simp [hox, ExtSlot.carries]⟩
            · have hrel := extLeases_release h.nodup env hhin k
              simp only [hslot, hm, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
              have hne : extLeases names env k ≠ [] := by intro he; rw [he] at hrel; have := hrel.length_eq; simp at this
              obtain ⟨ox, hox⟩ := h.leaseOwner k hne
              exact ⟨ox, by simp [hox, ExtSlot.carries]⟩
          · have h1 : mode = .readLoan → k ≠ paramRes := fun hm eq => hkp ⟨.inl hm, eq⟩
            have h2 : mode = .writeLease → k ≠ paramRes := fun hm eq => hkp ⟨.inr hm, eq⟩
            rw [h1other k h1 h2] at hget
            exact h.carriedNamed k st hget hlive
        obtain ⟨z, hz⟩ := hnamed
        have hzh : z ≠ hName := fun eq => by rw [eq, hslot] at hz; simp [ExtSlot.carries] at hz; exact hk hz
        have hznotYs : z ∉ ys := fun hin => hdisj z hin (h.named z fun hq => by simp [hq, ExtSlot.carries] at hz)
        exact ⟨z, (by rw [extAssignMany_other env0 (fun p hp eq => hznotYs (by subst eq; exact (List.of_mem_zip hp).1))]; dsimp only [env0]; rw [extAssign_other env .quiet hzh]; exact hz)⟩
    ownedState := fun z k hz => by
      rw [hloans', hleases']
      rcases extAssignMany_cases env0 hndYs hlen z with ⟨r, hzip, heq⟩ | ⟨_, heq⟩
      · rw [heq, ExtSlot.owned.injEq] at hz; subst hz
        have hk : r ∈ ret := (List.of_mem_zip hzip).2
        have hcap := h.capsuleState hName id hScope mode paramRes shareAmt range ret out r hslot hk
        have hnl0 : extLoans names env0 r = [] := by
          have hrel := extLoans_release h.nodup env hhin r
          rw [hcap.1] at hrel
          have hlen0 := hrel.length_eq; simp at hlen0
          dsimp only [env0]; exact List.eq_nil_of_length_eq_zero (by omega)
        have hnw0 : extLeases names env0 r = [] := by
          have hrel := extLeases_release h.nodup env hhin r
          rw [hcap.2.1] at hrel
          have hlen0 := hrel.length_eq; simp at hlen0
          dsimp only [env0]; exact List.eq_nil_of_length_eq_zero (by omega)
        exact .inr (.inr ⟨hnl0, hnw0, by rw [hmres r, ite_true_of hk]⟩)
      · rw [heq] at hz; dsimp only [env0] at hz
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
        rw [extAssign_other env .quiet hzh] at hz
        have hknotRet : k ∉ ret := fun hmem =>
          hzh (h.carriedOnce z hName k (by simp [hz, ExtSlot.carries])
            (by simp [hslot, ExtSlot.carries, hmem]))
        rw [hmres k, ite_false_of hknotRet]
        by_cases hkr : mode = .readLoan ∧ k = paramRes
        · obtain ⟨hm, rfl⟩ := hkr
          obtain ⟨shares', hperm', hst'⟩ := h1loan hm
          have hnw0 : extLeases names env0 k = [] := by
            rw [hleasesOther k (by simp [hm])]
            rcases h.ownedState z k hz with ⟨_, hnw, _⟩ | ⟨_, hnl, _⟩ | ⟨_, hnw, _⟩
            · exact hnw
            · have hrel := extLoans_release h.nodup env hhin k
              simp only [hslot, hm, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
              rw [hnl] at hrel; have := hrel.length_eq; simp at this
            · exact hnw
          by_cases he : extLoans names env0 k = []
          · have hsNil : shares' = [] := List.Perm.eq_nil (he ▸ hperm')
            exact .inr (.inr ⟨he, hnw0, by simpa [hsNil, outLoan] using hst'⟩)
          · exact .inl ⟨he, hnw0, shares', hperm', hst'⟩
        · by_cases hkw : mode = .writeLease ∧ k = paramRes
          · obtain ⟨hm, rfl⟩ := hkw
            obtain ⟨leases', hperm', hst'⟩ := h1lease hm
            have hnl0 : extLoans names env0 k = [] := by
              rw [hloansOther k (by simp [hm])]
              rcases h.ownedState z k hz with ⟨_, hnw, _⟩ | ⟨_, hnl, _⟩ | ⟨hnl, _⟩
              · have hrel := extLeases_release h.nodup env hhin k
                simp only [hslot, hm, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
                rw [hnw] at hrel; have := hrel.length_eq; simp at this
              · exact hnl
              · exact hnl
            by_cases he : extLeases names env0 k = []
            · have hlNil : leases' = [] := List.Perm.eq_nil (he ▸ hperm')
              exact .inr (.inr ⟨hnl0, he, by simpa [hlNil, outLease] using hst'⟩)
            · exact .inr (.inl ⟨he, hnl0, leases', hperm', hst'⟩)
          · have h1 : mode = .readLoan → k ≠ paramRes := fun hm eq => hkr ⟨hm, eq⟩
            have h2 : mode = .writeLease → k ≠ paramRes := fun hm eq => hkw ⟨hm, eq⟩
            rw [hloansOther k h1, hleasesOther k h2, h1other k h1 h2]
            exact h.ownedState z k hz
    capsuleState := fun z hid hsc md pr sh rg ret0 out0 k hz hk => by
      rw [hloans', hleases']
      rcases extAssignMany_cases env0 hndYs hlen z with ⟨_, _, heq⟩ | ⟨_, heq⟩
      · rw [heq] at hz; cases hz
      · rw [heq] at hz; dsimp only [env0] at hz
        have hzh : z ≠ hName := fun eq => by rw [eq, extAssign_same] at hz; cases hz
        rw [extAssign_other env .quiet hzh] at hz
        have hknotRet : k ∉ ret := fun hmem =>
          hzh (h.carriedOnce z hName k (by simp [hz, ExtSlot.carries, hk])
            (by simp [hslot, ExtSlot.carries, hmem]))
        have hcap := h.capsuleState z hid hsc md pr sh rg ret0 out0 k hz hk
        have h1 : mode = .readLoan → k ≠ paramRes := fun hm eq => by
          subst eq
          have hrel := extLoans_release h.nodup env hhin k
          simp only [hslot, hm, ExtSlot.loan, ite_true, Option.toList_some, List.singleton_append] at hrel
          rw [hcap.1] at hrel; have := hrel.length_eq; simp at this
        have h2 : mode = .writeLease → k ≠ paramRes := fun hm eq => by
          subst eq
          have hrel := extLeases_release h.nodup env hhin k
          simp only [hslot, hm, ExtSlot.lease, ite_true, Option.toList_some, List.singleton_append] at hrel
          rw [hcap.2.1] at hrel; have := hrel.length_eq; simp at this
        rw [hloansOther k h1, hleasesOther k h2, hmres k, ite_false_of hknotRet, h1other k h1 h2]
        exact hcap
    loanOwner := fun k hne => by
      rw [hloans'] at hne
      have hne0 : extLoans names env k ≠ [] := by
        intro he
        have hrel := extLoans_release h.nodup env hhin k
        rw [he] at hrel; have hlen0 := hrel.length_eq; simp at hlen0
        dsimp only [env0] at hne
        exact hne (List.eq_nil_of_length_eq_zero (by omega))
      obtain ⟨z, hz⟩ := h.loanOwner k hne0
      have hzh : z ≠ hName := fun eq => by rw [eq, hslot] at hz; cases hz
      have hznotYs : z ∉ ys := fun hin => hdisj z hin (h.named z (by simp [hz]))
      exact ⟨z, (by rw [extAssignMany_other env0 (fun p hp eq => hznotYs (by subst eq; exact (List.of_mem_zip hp).1))]; dsimp only [env0]; rw [extAssign_other env .quiet hzh]; exact hz)⟩
    leaseOwner := fun k hne => by
      rw [hleases'] at hne
      have hne0 : extLeases names env k ≠ [] := by
        intro he
        have hrel := extLeases_release h.nodup env hhin k
        rw [he] at hrel; have hlen0 := hrel.length_eq; simp at hlen0
        dsimp only [env0] at hne
        exact hne (List.eq_nil_of_length_eq_zero (by omega))
      obtain ⟨z, hz⟩ := h.leaseOwner k hne0
      have hzh : z ≠ hName := fun eq => by rw [eq, hslot] at hz; cases hz
      have hznotYs : z ∉ ys := fun hin => hdisj z hin (h.named z (by simp [hz]))
      exact ⟨z, (by rw [extAssignMany_other env0 (fun p hp eq => hznotYs (by subst eq; exact (List.of_mem_zip hp).1))]; dsimp only [env0]; rw [extAssign_other env .quiet hzh]; exact hz)⟩ }⟩

theorem ExtHolds.failJoin {names env scopes next l} (h : ExtHolds names env scopes next l)
    {hName id hScope paramRes shareAmt : Nat} {mode : ParamMode} {range : Range}
    {ret : List Nat} {out : Outcome}
    (hslot : env hName = .handle id hScope mode paramRes shareAmt range ret out) :
    AdmittedBeyond l ⟨[.failJoin 0 id], [], [], some (id, hScope)⟩ := by
  obtain ⟨_, _, hscIn, hhan, _, _, _⟩ :=
    h.handle hName id hScope mode paramRes shareAmt range ret out hslot
  obtain ⟨parent, hscOpen⟩ := h.scopeOpen hScope hscIn
  have hjoinable : l.joinable 0 id = .ok (extHandleOf hScope id mode paramRes shareAmt range) := by
    simp [Ledger.joinable, Ledger.ownedScope, Ledger.active, h.root, hhan, hscOpen, extHandleOf,
      Bind.bind, Except.bind]
  let last : Ledger :=
    { l with
      handles := l.handles.set id
        { extHandleOf hScope id mode paramRes shareAmt range with failed := true } }
  have hrun : replay l [.failJoin 0 id] = .ok (last, []) := by
    simp [replay, step, Ledger.failJoin, hjoinable, Bind.bind, Except.bind, Except.map, last]
  have hjoinFail : last.joinable 0 id = .error (.joinFailed id) := by
    simp [Ledger.joinable, Ledger.active, h.root, last, Table.get_set, extHandleOf,
      Bind.bind, Except.bind]
  have hbusy : last.busy hScope = true := by
    have hhanAny : last.handles.any (fun _ rec => rec.scope == hScope && !rec.consumed) = true := by
      have hget : last.handles.get id =
          some { extHandleOf hScope id mode paramRes shareAmt range with failed := true } := by
        simp [last, Table.get_set]
      obtain ⟨entry, hin, heq⟩ := Table.mem_of_get hget
      refine List.any_eq_true.mpr ⟨entry, hin, ?_⟩
      simp [heq, hget, extHandleOf]
    simp [Ledger.busy, hhanAny]
  have hnotSettled : last.settled [] = false := by
    have hhanAny : last.handles.any (fun _ rec => !rec.consumed) = true := by
      have hget : last.handles.get id =
          some { extHandleOf hScope id mode paramRes shareAmt range with failed := true } := by
        simp [last, Table.get_set]
      obtain ⟨entry, hin, heq⟩ := Table.mem_of_get hget
      refine List.any_eq_true.mpr ⟨entry, hin, ?_⟩
      simp [heq, hget, extHandleOf]
    simp [Ledger.settled, hhanAny]
  refine ⟨last, [], hrun, rfl, ?_, ?_, hbusy, ?_, ?_, hnotSettled⟩
  · simp [Ledger.join, hjoinFail, Bind.bind, Except.bind]
  · simp [Ledger.failJoin, hjoinFail, Bind.bind, Except.bind]
  · intro l' hok
    have hown : last.ownedScope 0 hScope = .ok () := by
      simp [Ledger.ownedScope, Ledger.active, last, h.root, hscOpen, Bind.bind, Except.bind]
    unfold Ledger.exitScope at hok
    rw [hown, hbusy] at hok
    simp only [Bind.bind, Except.bind, ite_true] at hok
    split at hok <;> cases hok
  · intro hhead
    simp [Ledger.exitScope, Ledger.ownedScope, Ledger.active, h.root, last, hscOpen,
      hhead, hbusy, Bind.bind, Except.bind]

/-! ### Composition and whole-program correspondence -/

private theorem ExtGood.prefixed {l m : Ledger} {steps : List Step} {caps : List Capsule}
    {collected : List (List Nat)} {found : Option (List ExtPath)}
    (hrun : replay l steps = .ok (m, caps)) (hsame : caps.map (·.resources) = collected)
    (hrest : ExtGood m found) : ExtGood l (extPrefixed steps collected found) := by
  obtain ⟨list, rfl, hall⟩ := hrest
  refine ⟨_, rfl, fun path hin => ?_⟩
  obtain ⟨later, hmem, rfl⟩ := List.mem_map.mp hin
  obtain ⟨last, more, hruns, hmat, hterm⟩ := hall later hmem
  exact ⟨last, caps ++ more, replay_append hrun hruns,
    by simp [extBefore, hsame, hmat], hterm⟩

private theorem ExtGood.both {l : Ledger} {a b : Option (List ExtPath)}
    (h1 : ExtGood l a) (h2 : ExtGood l b) : ExtGood l (extBoth a b) := by
  obtain ⟨p, rfl, hp⟩ := h1
  obtain ⟨q, rfl, hq⟩ := h2
  refine ⟨p ++ q, rfl, fun path hin => ?_⟩
  exact (List.mem_append.mp hin).elim (hp path) (hq path)

/-- Every path from an accepted point of an extended entry body is admitted by
`QCore.TaskLedger` (normal exits settle cleanly; failed-join exits leave the
handle failed and its scope busy and unclosable). -/
theorem ext_accepted_code_is_admitted {workers : List WorkerSpec}
    (wf : workers.all WorkerSpec.wellFormed = true) (code : ExtCode) :
    ∀ {names : List Nat} {env : Nat → ExtSlot} {scopes : List Nat} {next : Nat} {l : Ledger},
      extAccepts workers names env scopes next code = true →
      ExtHolds names env scopes next l →
      ExtGood l (extPaths workers env scopes next code) := by
  induction code with
  | ret =>
    intro names env scopes next l hok h
    simp only [extAccepts, Bool.and_eq_true, beq_iff_eq] at hok
    cases scopes with
    | nil => simp at hok
    | cons s tail =>
      cases tail with
      | nil =>
        obtain ⟨m, hrun, hset⟩ := h.close hok.2
        refine ⟨_, rfl, fun path hin => ?_⟩
        simp only [List.mem_singleton] at hin; subst hin
        exact ⟨m, [], hrun, rfl, hset⟩
      | cons _ _ => simp at hok
  | alloc x failed rest ihf ihr =>
    intro names env scopes next l hok h
    simp only [extAccepts, Bool.and_eq_true, Bool.not_eq_true'] at hok
    obtain ⟨⟨hfresh, hokf⟩, hokr⟩ := hok
    have hx : x ∉ names := by simpa using hfresh
    obtain ⟨m, hrun, hm⟩ := h.alloc hx
    exact (ExtGood.prefixed hrun rfl (ihr hokr hm)).both (ihf hokf h)
  | read x rest ih =>
    intro names env scopes next l hok h
    cases hx : env x with
    | owned r =>
      simp only [extAccepts, hx, Bool.and_eq_true, List.isEmpty_iff] at hok
      simp only [extPaths, hx]
      exact ExtGood.prefixed (h.read hx hok.1) rfl (ih hok.2 h)
    | _ => simp [extAccepts, hx] at hok
  | write x rest ih =>
    intro names env scopes next l hok h
    cases hx : env x with
    | owned r =>
      simp only [extAccepts, hx, Bool.and_eq_true, List.isEmpty_iff] at hok
      simp only [extPaths, hx]
      exact ExtGood.prefixed (h.write hx hok.1.1 hok.1.2) rfl (ih hok.2 h)
    | _ => simp [extAccepts, hx] at hok
  | drop x rest ih =>
    intro names env scopes next l hok h
    cases hx : env x with
    | owned r =>
      simp only [extAccepts, hx, Bool.and_eq_true, List.isEmpty_iff] at hok
      simp only [extPaths, hx]
      obtain ⟨m, hrun, hm⟩ := h.drop hx hok.1.1 hok.1.2
      exact ExtGood.prefixed hrun rfl (ih hok.2 hm)
    | _ => simp [extAccepts, hx] at hok
  | enterScope rest ih =>
    intro names env scopes next l hok h
    simp only [extAccepts] at hok
    obtain ⟨m, hrun, hm⟩ := h.enterScope
    exact ExtGood.prefixed hrun rfl (ih hok hm)
  | exitScope rest ih =>
    intro names env scopes next l hok h
    cases scopes with
    | nil => simp [extAccepts] at hok
    | cons s restSc =>
      cases restSc with
      | nil => simp [extAccepts] at hok
      | cons s' tail =>
        simp only [extAccepts, Bool.and_eq_true, Bool.not_eq_true'] at hok
        simp only [extPaths]
        obtain ⟨m, hrun, hm⟩ := h.exitScope hok.1
        exact ExtGood.prefixed hrun rfl (ih hok.2 hm)
  | spawn hName worker x failed rest ihf ihr =>
    intro names env scopes next l hok h
    cases scopes with
    | nil => simp [extAccepts] at hok
    | cons s restSc =>
      cases hw : workers[worker]? with
      | none => simp [extAccepts, hw] at hok
      | some w =>
        cases hx : env x with
        | owned r =>
          simp only [extAccepts, hw, hx, Bool.and_eq_true, Bool.not_eq_true',
            beq_iff_eq, List.isEmpty_iff] at hok
          obtain ⟨⟨⟨⟨⟨hfresh, hmode⟩, hnl⟩, hnw⟩, hokf⟩, hokr⟩ := hok
          have hhFresh : hName ∉ names := by simpa using hfresh
          have hwf : w.wellFormed = true := List.all_eq_true.mp wf w (List.mem_of_getElem? hw)
          obtain ⟨flight, hstart, ⟨back, hrb, hback⟩, ⟨after, hcom, hafter⟩⟩ :=
            h.spawn hx hnl hnw hhFresh hwf hmode
          simp only [extPaths, hw, hx]
          exact ExtGood.prefixed hstart rfl
            ((ExtGood.prefixed hcom rfl (ihr hokr hafter)).both
              (ExtGood.prefixed hrb rfl (ihf hokf hback)))
        | _ => simp [extAccepts, hw, hx] at hok
  | share hName worker x shareAmt failed rest ihf ihr =>
    intro names env scopes next l hok h
    cases scopes with
    | nil => simp [extAccepts] at hok
    | cons s restSc =>
      cases hw : workers[worker]? with
      | none => simp [extAccepts, hw] at hok
      | some w =>
        cases hx : env x with
        | owned r =>
          simp only [extAccepts, hw, hx, Bool.and_eq_true, Bool.not_eq_true',
            beq_iff_eq, List.isEmpty_iff, decide_eq_true_eq] at hok
          obtain ⟨⟨⟨⟨⟨⟨⟨hfresh, hmode⟩, hnw⟩, hpos⟩, hfew⟩, henough⟩, hokf⟩, hokr⟩ := hok
          have hhFresh : hName ∉ names := by simpa using hfresh
          have hwf : w.wellFormed = true := List.all_eq_true.mp wf w (List.mem_of_getElem? hw)
          obtain ⟨flight, hstart, ⟨back, hrb, hback⟩, ⟨after, hcom, hafter⟩⟩ :=
            h.share hx hnw hpos hfew henough hhFresh hwf hmode
          simp only [extPaths, hw, hx]
          exact ExtGood.prefixed hstart rfl
            ((ExtGood.prefixed hcom rfl (ihr hokr hafter)).both
              (ExtGood.prefixed hrb rfl (ihf hokf hback)))
        | _ => simp [extAccepts, hw, hx] at hok
  | lease hName worker x low high failed rest ihf ihr =>
    intro names env scopes next l hok h
    cases scopes with
    | nil => simp [extAccepts] at hok
    | cons s restSc =>
      cases hw : workers[worker]? with
      | none => simp [extAccepts, hw] at hok
      | some w =>
        cases hx : env x with
        | owned r =>
          simp only [extAccepts, hw, hx, Bool.and_eq_true, Bool.not_eq_true',
            beq_iff_eq, List.isEmpty_iff, decide_eq_true_eq] at hok
          obtain ⟨⟨⟨⟨⟨⟨⟨hfresh, hmode⟩, hnl⟩, hne⟩, hfew⟩, hdisj⟩, hokf⟩, hokr⟩ := hok
          have hhFresh : hName ∉ names := by simpa using hfresh
          have hwf : w.wellFormed = true := List.all_eq_true.mp wf w (List.mem_of_getElem? hw)
          obtain ⟨flight, hstart, ⟨back, hrb, hback⟩, ⟨after, hcom, hafter⟩⟩ :=
            h.lease hx hnl hne hfew hdisj hhFresh hwf hmode
          simp only [extPaths, hw, hx]
          exact ExtGood.prefixed hstart rfl
            ((ExtGood.prefixed hcom rfl (ihr hokr hafter)).both
              (ExtGood.prefixed hrb rfl (ihf hokf hback)))
        | _ => simp [extAccepts, hw, hx] at hok
  | join ys hName rest ih =>
    intro names env scopes next l hok h
    cases hh : env hName with
    | handle id hsc md pr sh rg ret out =>
      simp only [extAccepts, hh, Bool.and_eq_true, decide_eq_true_eq] at hok
      obtain ⟨⟨⟨⟨_, hlen⟩, hnd⟩, hdisj⟩, hokr⟩ := hok
      have hndYs : ys.Nodup := listNodup_iff.mp hnd
      have hdisj' : ∀ y ∈ ys, y ∉ names := fun y hy => by
        simpa using List.all_eq_true.mp hdisj y hy
      obtain ⟨m, hrun, hm⟩ := h.join hh hndYs hlen hdisj'
      simp only [extPaths, hh]
      exact ExtGood.prefixed hrun (by simp) (ih hokr hm)
    | _ => simp [extAccepts, hh] at hok
  | joinOrFail ys hName rest ih =>
    intro names env scopes next l hok h
    cases hh : env hName with
    | handle id hsc md pr sh rg ret out =>
      simp only [extAccepts, hh, Bool.and_eq_true, decide_eq_true_eq] at hok
      obtain ⟨⟨⟨⟨_, hlen⟩, hnd⟩, hdisj⟩, hokr⟩ := hok
      have hndYs : ys.Nodup := listNodup_iff.mp hnd
      have hdisj' : ∀ y ∈ ys, y ∉ names := fun y hy => by
        simpa using List.all_eq_true.mp hdisj y hy
      obtain ⟨m, hrun, hm⟩ := h.join hh hndYs hlen hdisj'
      have hfail := h.failJoin hh
      simp only [extPaths, hh]
      refine (ExtGood.prefixed hrun (by simp) (ih hokr hm)).both ?_
      exact ⟨_, rfl, fun path hin => by simp only [List.mem_singleton] at hin; exact hin ▸ hfail⟩
    | _ => simp [extAccepts, hh] at hok

/-- Main ledger-acceptance correspondence theorem beyond the straight-line
fragment: for every accepted `ExtProgram` (with range write leases, record
outcomes, nested scopes, failed joins, and worker-allocated Buffers):
1. every worker's own check path is `Admitted TaskLedger.initial`;
2. the entry has paths, and every one of them satisfies `AdmittedBeyond`:
   normal exits settle cleanly, and failed-join exits leave the handle failed
   and its scope busy and unclosable. -/
theorem ext_accepted_program_paths_are_admitted {p : ExtProgram} {rootScope : Nat}
    (hacc : p.accepted rootScope = true) :
    (∀ w ∈ p.workers, Admitted TaskLedger.initial (extWorkerPath w)) ∧
    ∃ found, extEntryPaths p rootScope = some found ∧
      ∀ path ∈ found, AdmittedBeyond TaskLedger.initial path := by
  simp only [ExtProgram.accepted, Bool.and_eq_true] at hacc
  refine ⟨fun w hw => ext_worker_path_is_admitted (List.all_eq_true.mp hacc.1 w hw), ?_⟩
  obtain ⟨l, hrun, hholds⟩ := ExtHolds.atEntry rootScope
  exact ExtGood.prefixed hrun rfl (ext_accepted_code_is_admitted hacc.1 p.body hacc.2 hholds)

/-! ### Witness and necessity theorems -/

/-- A single accepted program combining all five extended features:
* nested scope (`enterScope` / `exitScope`),
* two concurrent disjoint range write leases (`0..2` and `2..4`) on one Buffer,
* a worker-allocated fresh `Buffer` returned inside a `record` outcome alongside
  a scalar leaf, unpacked on `join` and dropped by the creator,
* a worker-local nested scope and scratch Buffer,
* a `joinOrFail` on one of the lease holders. -/
def combinedBeyondProgram : ExtProgram :=
  let leaseWorkerWithRecord : WorkerSpec :=
    ⟨.writeLease, true, true, .record [.scalar 7, .freshBuffer]⟩
  let leaseWorkerPlain : WorkerSpec :=
    ⟨.writeLease, false, false, .unit⟩
  ⟨[leaseWorkerWithRecord, leaseWorkerPlain],
    .alloc 0 .ret
      (.enterScope
        (.lease 1 0 0 0 2 (.exitScope (.drop 0 .ret))
          (.lease 2 1 0 2 4 (.join [3] 1 (.drop 3 (.exitScope (.drop 0 .ret))))
            (.joinOrFail [] 2
              (.join [3] 1 (.drop 3 (.exitScope (.drop 0 .ret))))))))⟩

/-- The combined program is accepted and has both normal and failed-join paths. -/
theorem combined_beyond_program_is_admitted :
    combinedBeyondProgram.accepted 0 = true ∧
    (extEntryPaths combinedBeyondProgram 0).isSome = true ∧
    ((extEntryPaths combinedBeyondProgram 0).getD []).any (fun p => p.failedJoin.isSome) = true ∧
    ((extEntryPaths combinedBeyondProgram 0).getD []).any (fun p => p.failedJoin.isNone) = true := by
  decide

/-- The refusal (if any) returned by `replay TaskLedger.initial`. -/
def replayRefusal (steps : List Step) : Option Refusal :=
  match replay TaskLedger.initial steps with
  | .ok _ => none
  | .error r => some r

/-- Overlapping range write leases (`0..3` and `2..4`) are refused by both
`ExtProgram.accepted` and `QCore.TaskLedger` (`.overlappingLeases`). -/
theorem lease_overlapping_is_refused :
    let w : WorkerSpec := ⟨.writeLease, false, false, .unit⟩
    let p : ExtProgram :=
      ⟨[w], .alloc 0 .ret
        (.lease 1 0 0 0 3 (.drop 0 .ret)
          (.lease 2 0 0 2 4 (.join [] 1 (.drop 0 .ret))
            (.join [] 2 (.join [] 1 (.drop 0 .ret)))))⟩
    p.accepted 0 = false ∧
    ((extEntryPaths p 0).getD []).any (fun path =>
      replayRefusal path.steps == some (.overlappingLeases 1 ⟨2, 4⟩ ⟨0, 3⟩)) = true := by
  decide

/-- A third concurrent range write lease on one Buffer is refused by both
`ExtProgram.accepted` and `QCore.TaskLedger` (`.tooManyWriters`). -/
theorem lease_third_writer_is_refused :
    let w : WorkerSpec := ⟨.writeLease, false, false, .unit⟩
    let p : ExtProgram :=
      ⟨[w], .alloc 0 .ret
        (.lease 1 0 0 0 1 (.drop 0 .ret)
          (.lease 2 0 0 1 2 (.join [] 1 (.drop 0 .ret))
            (.lease 3 0 0 2 3 (.join [] 2 (.join [] 1 (.drop 0 .ret)))
              (.join [] 3 (.join [] 2 (.join [] 1 (.drop 0 .ret)))))))⟩
    p.accepted 0 = false ∧
    ((extEntryPaths p 0).getD []).any (fun path =>
      replayRefusal path.steps == some (.tooManyWriters 1)) = true := by
  decide

/-- Dropping a Buffer while a range write lease is out is refused by both
`ExtProgram.accepted` and `QCore.TaskLedger` (`.leaseOutstanding`). -/
theorem lease_owner_drop_is_refused :
    let w : WorkerSpec := ⟨.writeLease, false, false, .unit⟩
    let p : ExtProgram :=
      ⟨[w], .alloc 0 .ret
        (.lease 1 0 0 0 2 (.drop 0 .ret) (.drop 0 (.join [] 1 .ret)))⟩
    p.accepted 0 = false ∧
    ((extEntryPaths p 0).getD []).any (fun path =>
      replayRefusal path.steps == some (.leaseOutstanding 1 [⟨0, 2⟩] [2])) = true := by
  decide

/-- Leasing a Buffer while a read loan is active is refused by both
`ExtProgram.accepted` and `QCore.TaskLedger` (`.loanOutstanding`). -/
theorem lease_under_loan_is_refused :
    let rW : WorkerSpec := ⟨.readLoan, false, false, .unit⟩
    let wW : WorkerSpec := ⟨.writeLease, false, false, .unit⟩
    let p : ExtProgram :=
      ⟨[rW, wW], .alloc 0 .ret
        (.share 1 0 0 512 (.drop 0 .ret)
          (.lease 2 1 0 0 2 (.join [] 1 (.drop 0 .ret))
            (.join [] 2 (.join [] 1 (.drop 0 .ret)))))⟩
    p.accepted 0 = false ∧
    ((extEntryPaths p 0).getD []).any (fun path =>
      replayRefusal path.steps == some (.loanOutstanding 1 512 [2])) = true := by
  decide

/-- Exiting a nested scope while a handle created in that scope is still
unjoined is refused by both `ExtProgram.accepted` and `QCore.TaskLedger`
(`.scopeBusy`). -/
theorem nested_scope_unjoined_exit_is_refused :
    let w : WorkerSpec := ⟨.owned, false, false, .unit⟩
    let p : ExtProgram :=
      ⟨[w], .alloc 0 .ret
        (.enterScope
          (.spawn 1 0 0 (.exitScope (.drop 0 .ret))
            (.exitScope (.join [] 1 .ret))))⟩
    p.accepted 0 = false ∧
    ((extEntryPaths p 0).getD []).any (fun path =>
      replayRefusal path.steps == some (.scopeBusy 2)) = true := by
  decide

/-- A record outcome containing an unsupported `.other` leaf is refused by
`QCore.TaskLedger` with `.completionResourceMismatch`. -/
theorem record_other_leaf_is_refused :
    replayRefusal
      [.enterScope 0 0, .acquire 0 1, .reserve 0 0 2 [1] [] [],
       .commit 0 2 2 2, .drop 2 1, .complete 2 (.record [.other]) []] =
      some .completionResourceMismatch := by
  decide

/-- After a failed join (`failJoin`), re-joining is refused with `.joinFailed`
and closing the handle's scope is refused with `.scopeBusy`. -/
theorem failed_join_blocks_scope_exit :
    let prefixSteps : List Step :=
      [.enterScope 0 0, .acquire 0 1, .reserve 0 0 2 [1] [] [],
       .commit 0 2 2 2, .drop 2 1, .complete 2 .unit [], .failJoin 0 2]
    replayRefusal prefixSteps = none ∧
    replayRefusal (prefixSteps ++ [.join 0 2]) = some (.joinFailed 2) ∧
    replayRefusal (prefixSteps ++ [.exitScope 0 0]) = some (.scopeBusy 0) := by
  decide

end Beyond

end QCore.TaskLedgerPaths
