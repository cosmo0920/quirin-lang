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

import QCore.ScopedTasks
import QCore.NestedTaskWorkers

/-! Card TASK-TRACE-LEDGER-ACCEPTANCE: `qcore_core::scoped_tasks::ScopedTaskLedger`
as one Lean definition.

`Ledger` has the Rust ledger's five tables: tasks, scopes, reservations, handles
and resources, the last with outstanding read shares and range write leases.
`step` is one operation. Its checks are in the Rust order, so a refused step
names the refusal the Rust ledger returns, with the same operands, and a refused
step has no resulting ledger.

`QCore.TaskLedgerPaths` composes these steps as `check_task_module` does.

What differs from the Rust type, by choice:

* an identity is a natural number, not a `u64`;
* an error label is a number, 0 for the empty one, and a scalar outcome is a
  number without its type: neither carries custody, and the ledger only stores
  them;
* `Leaf.other` stands for every record leaf the ledger refuses.

That the two agree is measured by `task_ledger.vectors.json`, not proved. -/

namespace QCore.TaskLedger

open QCore.ScopedTasks (Custodian Phase)

/-! ## Tables -/

/-- A `BTreeMap` from identities, as its entries. -/
abbrev Table (α : Type) := List (Nat × α)

def Table.get : Table α → Nat → Option α
  | [], _ => none
  | (key, value) :: rest, k => if k = key then some value else Table.get rest k

def Table.set (table : Table α) (k : Nat) (value : α) : Table α :=
  (k, value) :: table.filter (·.1 != k)

/-- Some entry satisfies the test. -/
def Table.any (table : Table α) (test : Nat → α → Bool) : Bool :=
  List.any table fun entry => (table.get entry.1).any (test entry.1)

/-- How many entries satisfy the test. -/
def Table.count (table : Table α) (test : α → Bool) : Nat :=
  (List.filter (fun entry => (table.get entry.1).any test) table).length

/-! ## The ledger's records -/

/-- `ShareHolder`. -/
inductive Holder where
  | borrower (task : Nat)
  | pending (reservation : Nat)
  deriving DecidableEq, Repr

/-- `LeaseRange`: the bytes `low`, …, `high - 1`. -/
structure Range where
  low : Nat
  high : Nat
  deriving DecidableEq, Repr

/-- `ResourceState`. -/
inductive Resource where
  | live (custodian : Custodian)
  | dropped
  | loaned (owner : Nat) (shares : List (Holder × Nat))
  | leased (owner : Nat) (leases : List (Holder × Range))
  deriving DecidableEq, Repr

/-- A leaf of a record outcome. -/
inductive Leaf where
  | scalar (value : Int)
  | buffer (resource : Nat)
  /-- Any leaf that is not a value: the ledger refuses the record. -/
  | other
  deriving DecidableEq, Repr

/-- `TaskOutcome`. -/
inductive Outcome where
  | unit
  | scalar (value : Int)
  | buffer (resource : Nat)
  | error (label : Nat)
  | errorWithBuffer (label resource : Nat)
  | record (leaves : List Leaf)
  | aborted (child : Nat)
  deriving DecidableEq, Repr

/-- `CompletionCapsule`. -/
structure Capsule where
  outcome : Outcome
  resources : List Nat
  deriving DecidableEq, Repr

structure Task where
  phase : Phase
  /-- Its open scopes, innermost first. -/
  scopes : List Nat
  capsule : Option Capsule
  deriving DecidableEq, Repr

structure Scope where
  owner : Nat
  parent : Option Nat
  active : Bool
  deriving DecidableEq, Repr

inductive Progress where
  | pending
  | rolledBack
  | committed (child handle : Nat)
  deriving DecidableEq, Repr

structure Reservation where
  creator : Nat
  scope : Nat
  moves : List Nat
  loans : List (Nat × Nat)
  leases : List (Nat × Range)
  progress : Progress
  deriving DecidableEq, Repr

structure Handle where
  creator : Nat
  scope : Nat
  child : Nat
  consumed : Bool
  loans : List (Nat × Nat)
  leases : List (Nat × Range)
  failed : Bool
  deriving DecidableEq, Repr

structure Ledger where
  tasks : Table Task
  scopes : Table Scope
  reservations : Table Reservation
  handles : Table Handle
  resources : Table Resource
  deriving DecidableEq, Repr

/-- `ScopedTaskLedger::default`: the root task, 0, is active. -/
def initial : Ledger := ⟨[(0, ⟨.active, [], none⟩)], [], [], [], []⟩

/-- `TaskLedgerError`, without the fixed bounds two of its variants repeat. -/
inductive Refusal where
  | unknownTask (task : Nat)
  | inactiveTask (task : Nat)
  | duplicateTask (task : Nat)
  | duplicateResource (resource : Nat)
  | notCustodian (task resource : Nat)
  | duplicateScope (scope : Nat)
  | unknownScope (scope : Nat)
  | closedScope (scope : Nat)
  | wrongScopeOwner (scope : Nat)
  | scopeNotInnermost (scope : Nat)
  | scopeBusy (scope : Nat)
  | duplicateReservation (reservation : Nat)
  | unknownReservation (reservation : Nat)
  | reservationResolved (reservation : Nat)
  | wrongCreator
  | duplicateCapture (resource : Nat)
  | duplicateHandle (handle : Nat)
  | unknownHandle (handle : Nat)
  | handleConsumed (handle : Nat)
  | childNotCompleted (child : Nat)
  | rootCompletion
  | taskBusy (task : Nat)
  | completionResourceMismatch
  | emptyErrorLabel
  | loanOutstanding (resource outstanding : Nat) (borrowers : List Nat)
  | shareExceedsAuthority (resource outstanding requested : Nat)
  | invalidShare (resource requested : Nat)
  | tooManyReaders (resource : Nat)
  | notReadable (task resource : Nat)
  | loanNotOutstanding (resource : Nat)
  | leaseOutstanding (resource : Nat) (ranges : List Range) (holders : List Nat)
  | overlappingLeases (resource : Nat) (requested held : Range)
  | invalidLease (resource : Nat) (requested : Range)
  | tooManyWriters (resource : Nat)
  | leaseNotOutstanding (resource : Nat)
  | joinFailed (handle : Nat)
  deriving DecidableEq, Repr

/-! ## Shares and leases -/

/-- `FULL_READ_AUTHORITY`. -/
def fullAuthority : Nat := 1024

/-- `MAX_READERS`. -/
def maxReaders : Nat := 2

/-- `MAX_WRITERS`. -/
def maxWriters : Nat := 2

/-- The derived order of `ShareHolder`: borrowers first, then by identity. -/
def Holder.before : Holder → Holder → Bool
  | .borrower a, .borrower b => decide (a < b)
  | .borrower _, .pending _ => true
  | .pending _, .borrower _ => false
  | .pending a, .pending b => decide (a < b)

/-- Push and sort; the list is already sorted and the holder is new. -/
def place (entry : Holder × α) : List (Holder × α) → List (Holder × α)
  | [] => [entry]
  | first :: rest =>
      if entry.1.before first.1 then entry :: first :: rest else first :: place entry rest

/-- The committed holders; a pending one may never become one. -/
def committed (held : List (Holder × α)) : List Nat :=
  held.filterMap fun
    | (.borrower task, _) => some task
    | _ => none

def total (shares : List (Holder × Nat)) : Nat := (shares.map (·.2)).sum

/-- `axes_overlap`. -/
def Range.overlaps (a b : Range) : Bool := decide (max a.low b.low < min a.high b.high)

def loansOut (resource : Nat) (shares : List (Holder × Nat)) : Refusal :=
  .loanOutstanding resource (total shares) (committed shares)

def leasesOut (resource : Nat) (leases : List (Holder × Range)) : Refusal :=
  .leaseOutstanding resource (leases.map (·.2)) (committed leases)

/-! ## Checks shared by the operations -/

def Ledger.active (l : Ledger) (task : Nat) : Except Refusal Unit :=
  match l.tasks.get task with
  | none => .error (.unknownTask task)
  | some record => if record.phase = .active then .ok () else .error (.inactiveTask task)

/-- The task's open scopes, innermost first. -/
def Ledger.openScopes (l : Ledger) (task : Nat) : List Nat :=
  match l.tasks.get task with
  | none => []
  | some record => record.scopes

def Ledger.ownedScope (l : Ledger) (task scope : Nat) : Except Refusal Unit := do
  l.active task
  match l.scopes.get scope with
  | none => .error (.unknownScope scope)
  | some record =>
      if record.owner ≠ task then .error (.wrongScopeOwner scope)
      else if record.active then .ok () else .error (.closedScope scope)

/-- An unresolved reservation of this creator, in a scope still open. -/
def Ledger.pending (l : Ledger) (task reservation : Nat) : Except Refusal Reservation := do
  l.active task
  match l.reservations.get reservation with
  | none => .error (.unknownReservation reservation)
  | some record =>
      if record.creator ≠ task then .error .wrongCreator
      else if record.progress ≠ .pending then .error (.reservationResolved reservation)
      else do
        l.ownedScope task record.scope
        .ok record

/-- `use_resource`: whole authority, to write, release or move. -/
def Ledger.use (l : Ledger) (task resource : Nat) : Except Refusal Unit := do
  l.active task
  match l.resources.get resource with
  | some (.loaned _ shares) => .error (loansOut resource shares)
  | some (.leased _ leases) => .error (leasesOut resource leases)
  | some (.live (.task owner)) =>
      if owner = task then .ok () else .error (.notCustodian task resource)
  | _ => .error (.notCustodian task resource)

/-- `read_resource`: the owner reads beside committed borrowers, not beside a
pending share; a leased resource is read by nobody. -/
def Ledger.read (l : Ledger) (task resource : Nat) : Except Refusal Unit := do
  l.active task
  match l.resources.get resource with
  | some (.live (.task owner)) =>
      if owner = task then .ok () else .error (.notReadable task resource)
  | some (.loaned owner shares) =>
      if shares.any (fun entry => entry.1 == .borrower task && decide (0 < entry.2)) then .ok ()
      else if owner = task ∧ shares.all (fun entry => entry.1 matches .borrower _) then .ok ()
      else .error (.notReadable task resource)
  | some (.leased _ leases) => .error (leasesOut resource leases)
  | _ => .error (.notReadable task resource)

def Ledger.put (l : Ledger) (resource : Nat) (state : Resource) : Ledger :=
  { l with resources := l.resources.set resource state }

/-- Every listed resource to one custodian. -/
def Ledger.give (l : Ledger) (resources : List Nat) (custodian : Custodian) : Ledger :=
  resources.foldl (fun l resource => l.put resource (.live custodian)) l

/-- `lend`: one positive share of a resource the creator owns. -/
def Ledger.lend (l : Ledger) (creator : Nat) (holder : Holder) (loan : Nat × Nat) :
    Except Refusal Ledger :=
  let (resource, share) := loan
  if share = 0 ∨ fullAuthority < share then .error (.invalidShare resource share)
  else
    let admit (shares : List (Holder × Nat)) : Except Refusal Ledger :=
      if maxReaders ≤ shares.length then .error (.tooManyReaders resource)
      else if fullAuthority < total shares + share then
        .error (.shareExceedsAuthority resource (total shares) share)
      else if shares.any (·.1 == holder) then .error (.duplicateCapture resource)
      else .ok (l.put resource (.loaned creator (place (holder, share) shares)))
    match l.resources.get resource with
    | some (.live (.task owner)) =>
        if owner = creator then admit [] else .error (.notCustodian creator resource)
    | some (.loaned owner shares) =>
        if owner = creator then admit shares else .error (.notCustodian creator resource)
    | some (.leased owner leases) =>
        if owner = creator then .error (leasesOut resource leases)
        else .error (.notCustodian creator resource)
    | _ => .error (.notCustodian creator resource)

/-- `reclaim`: exactly the recorded share comes back. -/
def Ledger.reclaim (l : Ledger) (owner : Nat) (holder : Holder) (loan : Nat × Nat) :
    Except Refusal Ledger :=
  let (resource, share) := loan
  match l.resources.get resource with
  | some (.loaned recorded shares) =>
      if recorded = owner ∧ (holder, share) ∈ shares then
        match shares.filter (· != (holder, share)) with
        | [] => .ok (l.put resource (.live (.task owner)))
        | remaining => .ok (l.put resource (.loaned owner remaining))
      else .error (.loanNotOutstanding resource)
  | _ => .error (.loanNotOutstanding resource)

/-- `lease`: one nonempty range, disjoint from every range already out. -/
def Ledger.lease (l : Ledger) (creator : Nat) (holder : Holder) (loan : Nat × Range) :
    Except Refusal Ledger :=
  let (resource, range) := loan
  if range.high ≤ range.low then .error (.invalidLease resource range)
  else
    let admit (leases : List (Holder × Range)) : Except Refusal Ledger :=
      if maxWriters ≤ leases.length then .error (.tooManyWriters resource)
      else match leases.find? (fun entry => entry.2.overlaps range) with
        | some (_, held) => .error (.overlappingLeases resource range held)
        | none =>
            if leases.any (·.1 == holder) then .error (.duplicateCapture resource)
            else .ok (l.put resource (.leased creator (place (holder, range) leases)))
    match l.resources.get resource with
    | some (.live (.task owner)) =>
        if owner = creator then admit [] else .error (.notCustodian creator resource)
    | some (.leased owner leases) =>
        if owner = creator then admit leases else .error (.notCustodian creator resource)
    | some (.loaned owner shares) =>
        if owner = creator then .error (loansOut resource shares)
        else .error (.notCustodian creator resource)
    | _ => .error (.notCustodian creator resource)

/-- `reclaim_lease`. -/
def Ledger.reclaimLease (l : Ledger) (owner : Nat) (holder : Holder) (loan : Nat × Range) :
    Except Refusal Ledger :=
  let (resource, range) := loan
  match l.resources.get resource with
  | some (.leased recorded leases) =>
      if recorded = owner ∧ (holder, range) ∈ leases then
        match leases.filter (· != (holder, range)) with
        | [] => .ok (l.put resource (.live (.task owner)))
        | remaining => .ok (l.put resource (.leased owner remaining))
      else .error (.leaseNotOutstanding resource)
  | _ => .error (.leaseNotOutstanding resource)

/-- The first resource that an earlier position already names. -/
def repeated (seen : List Nat) : List Nat → Option Nat
  | [] => none
  | resource :: rest =>
      if resource ∈ seen then some resource else repeated (resource :: seen) rest

def unique (resources : List Nat) : Except Refusal Unit :=
  match repeated [] resources with
  | some resource => .error (.duplicateCapture resource)
  | none => .ok ()

/-! ## Steps -/

/-- One call of the Rust ledger. `use` and `read` change nothing. -/
inductive Step where
  | acquire (task resource : Nat)
  | use (task resource : Nat)
  | read (task resource : Nat)
  | drop (task resource : Nat)
  | enterScope (task scope : Nat)
  | exitScope (task scope : Nat)
  | reserve (creator scope reservation : Nat) (moves : List Nat) (loans : List (Nat × Nat))
      (leases : List (Nat × Range))
  | rollback (creator reservation : Nat)
  | commit (creator reservation child handle : Nat)
  | complete (child : Nat) (outcome : Outcome) (resources : List Nat)
  | join (creator handle : Nat)
  | failJoin (creator handle : Nat)
  deriving DecidableEq, Repr

def Ledger.acquire (l : Ledger) (task resource : Nat) : Except Refusal Ledger := do
  l.active task
  if (l.resources.get resource).isSome then .error (.duplicateResource resource)
  else .ok (l.put resource (.live (.task task)))

def Ledger.release (l : Ledger) (task resource : Nat) : Except Refusal Ledger := do
  l.use task resource
  .ok (l.put resource .dropped)

def Ledger.setScopes (l : Ledger) (task : Nat) (scopes : List Nat) : Table Task :=
  match l.tasks.get task with
  | none => l.tasks
  | some record => l.tasks.set task { record with scopes }

def Ledger.enterScope (l : Ledger) (task scope : Nat) : Except Refusal Ledger := do
  l.active task
  if (l.scopes.get scope).isSome then .error (.duplicateScope scope)
  else .ok { l with
    scopes := l.scopes.set scope ⟨task, (l.openScopes task).head?, true⟩
    tasks := l.setScopes task (scope :: l.openScopes task) }

/-- A pending reservation or an unconsumed handle of this scope. -/
def Ledger.busy (l : Ledger) (scope : Nat) : Bool :=
  l.reservations.any (fun _ r => r.scope == scope && r.progress == .pending) ||
    l.handles.any (fun _ h => h.scope == scope && !h.consumed)

def Ledger.exitScope (l : Ledger) (task scope : Nat) : Except Refusal Ledger := do
  l.ownedScope task scope
  if (l.openScopes task).head? ≠ some scope then .error (.scopeNotInnermost scope)
  else if l.busy scope then .error (.scopeBusy scope)
  else .ok { l with
    scopes := match l.scopes.get scope with
      | none => l.scopes
      | some record => l.scopes.set scope { record with active := false }
    tasks := l.setScopes task (l.openScopes task).tail }

/-- `reserve_with_transfers`. -/
def Ledger.reserve (l : Ledger) (creator scope reservation : Nat) (moves : List Nat)
    (loans : List (Nat × Nat)) (leases : List (Nat × Range)) : Except Refusal Ledger := do
  l.ownedScope creator scope
  if (l.openScopes creator).head? ≠ some scope then .error (.scopeNotInnermost scope)
  else if (l.reservations.get reservation).isSome then .error (.duplicateReservation reservation)
  else do
    unique (moves ++ loans.map (·.1) ++ leases.map (·.1))
    moves.forM fun resource => l.use creator resource
    let lent ← loans.foldlM (fun l loan => l.lend creator (.pending reservation) loan) l
    let leased ← leases.foldlM (fun l loan => l.lease creator (.pending reservation) loan) lent
    let moved := leased.give moves (.reservation reservation)
    .ok { moved with
      reservations := moved.reservations.set reservation
        ⟨creator, scope, moves, loans, leases, .pending⟩ }

def Ledger.rollback (l : Ledger) (creator reservation : Nat) : Except Refusal Ledger := do
  let record ← l.pending creator reservation
  let lent ← record.loans.foldlM
    (fun l loan => l.reclaim creator (.pending reservation) loan) l
  let leased ← record.leases.foldlM
    (fun l loan => l.reclaimLease creator (.pending reservation) loan) lent
  let moved := leased.give record.moves (.task creator)
  .ok { moved with
    reservations := moved.reservations.set reservation { record with progress := .rolledBack } }

def Ledger.commit (l : Ledger) (creator reservation child handle : Nat) :
    Except Refusal Ledger := do
  let record ← l.pending creator reservation
  if (l.tasks.get child).isSome then .error (.duplicateTask child)
  else if (l.handles.get handle).isSome then .error (.duplicateHandle handle)
  else do
    let born := { l with
      tasks := l.tasks.set child ⟨.active, [], none⟩
      handles := l.handles.set handle
        ⟨creator, record.scope, child, false, record.loans, record.leases, false⟩ }
    let moved := born.give record.moves (.task child)
    let lent ← record.loans.foldlM (fun l loan => do
      let back ← l.reclaim creator (.pending reservation) loan
      back.lend creator (.borrower child) loan) moved
    let leased ← record.leases.foldlM (fun l loan => do
      let back ← l.reclaimLease creator (.pending reservation) loan
      back.lease creator (.borrower child) loan) lent
    .ok { leased with
      reservations := leased.reservations.set reservation
        { record with progress := .committed child handle } }

def Outcome.emptyLabel : Outcome → Bool
  | .error label => label == 0
  | .errorWithBuffer label _ => label == 0
  | _ => false

/-- An outcome that names identities names exactly those the completion carries.
Any other outcome says nothing about them. -/
def Outcome.names (outcome : Outcome) (resources : List Nat) : Bool :=
  match outcome with
  | .buffer resource => resources == [resource]
  | .errorWithBuffer _ resource => resources == [resource]
  | .record leaves =>
      leaves.all (· != .other) && resources == leaves.filterMap fun
        | .buffer resource => some resource
        | _ => none
  | _ => true

/-- The listed resources are exactly those the task holds. -/
def Ledger.holdsExactly (l : Ledger) (task : Nat) (resources : List Nat) : Bool :=
  resources.all (fun resource => l.resources.get resource == some (.live (.task task))) &&
    !l.resources.any fun resource state =>
      state == .live (.task task) && !resources.contains resource

def Ledger.setTask (l : Ledger) (task : Nat) (record : Task) : Ledger :=
  { l with tasks := l.tasks.set task record }

def Ledger.complete (l : Ledger) (child : Nat) (outcome : Outcome) (resources : List Nat) :
    Except Refusal Ledger := do
  l.active child
  if child = 0 then .error .rootCompletion
  else if outcome.emptyLabel then .error .emptyErrorLabel
  else if !NestedTaskWorkers.canComplete (l.openScopes child).length
      (l.reservations.count fun r => r.creator == child && r.progress == .pending)
      (l.handles.count fun h => h.creator == child && !h.consumed) then
    .error (.taskBusy child)
  else if !outcome.names resources then .error .completionResourceMismatch
  else do
    unique resources
    if l.holdsExactly child resources then
      .ok ((l.give resources (.capsule child)).setTask child
        ⟨.completed, l.openScopes child, some ⟨outcome, resources⟩⟩)
    else .error .completionResourceMismatch

/-- A handle this task may still join or give up on. -/
def Ledger.joinable (l : Ledger) (creator handle : Nat) : Except Refusal Handle := do
  l.active creator
  match l.handles.get handle with
  | none => .error (.unknownHandle handle)
  | some record =>
      if record.creator ≠ creator then .error .wrongCreator
      else if record.consumed then .error (.handleConsumed handle)
      else if record.failed then .error (.joinFailed handle)
      else do
        l.ownedScope creator record.scope
        .ok record

def Ledger.join (l : Ledger) (creator handle : Nat) : Except Refusal (Ledger × Capsule) := do
  let record ← l.joinable creator handle
  match l.tasks.get record.child with
  | some ⟨.completed, scopes, some capsule⟩ =>
      let lent ← record.loans.foldlM
        (fun l loan => l.reclaim creator (.borrower record.child) loan) l
      let leased ← record.leases.foldlM
        (fun l loan => l.reclaimLease creator (.borrower record.child) loan) lent
      let moved := (leased.setTask record.child ⟨.joined, scopes, none⟩).give capsule.resources
        (.task creator)
      .ok ({ moved with handles := moved.handles.set handle { record with consumed := true } },
        capsule)
  | _ => .error (.childNotCompleted record.child)

/-- `fail_join`: the handle stays out, so its scope never closes. -/
def Ledger.failJoin (l : Ledger) (creator handle : Nat) : Except Refusal Ledger := do
  let record ← l.joinable creator handle
  .ok { l with handles := l.handles.set handle { record with failed := true } }

/-- One step: the next ledger and what a join collected, or the refusal. -/
def step (l : Ledger) (next : Step) : Except Refusal (Ledger × List Capsule) :=
  let quiet (result : Except Refusal Ledger) : Except Refusal (Ledger × List Capsule) :=
    result.map fun l => (l, [])
  match next with
  | .acquire task resource => quiet (l.acquire task resource)
  | .use task resource => quiet ((l.use task resource).map fun _ => l)
  | .read task resource => quiet ((l.read task resource).map fun _ => l)
  | .drop task resource => quiet (l.release task resource)
  | .enterScope task scope => quiet (l.enterScope task scope)
  | .exitScope task scope => quiet (l.exitScope task scope)
  | .reserve creator scope reservation moves loans leases =>
      quiet (l.reserve creator scope reservation moves loans leases)
  | .rollback creator reservation => quiet (l.rollback creator reservation)
  | .commit creator reservation child handle => quiet (l.commit creator reservation child handle)
  | .complete child outcome resources => quiet (l.complete child outcome resources)
  | .join creator handle => (l.join creator handle).map fun (l, capsule) => (l, [capsule])
  | .failJoin creator handle => quiet (l.failJoin creator handle)

/-- Every step is admitted, in order: the last ledger and every capsule. -/
def replay (l : Ledger) : List Step → Except Refusal (Ledger × List Capsule)
  | [] => .ok (l, [])
  | next :: rest =>
      match step l next with
      | .error refusal => .error refusal
      | .ok (after, first) =>
          match replay after rest with
          | .error refusal => .error refusal
          | .ok (last, later) => .ok (last, first ++ later)

/-- Nothing is outstanding: no open scope, pending reservation or unconsumed
handle, every child joined, and every resource dropped but those `kept`, which
the root holds. -/
def Ledger.settled (l : Ledger) (kept : List Nat) : Bool :=
  !l.scopes.any (fun _ scope => scope.active) &&
    !l.reservations.any (fun _ r => r.progress == .pending) &&
    !l.handles.any (fun _ h => !h.consumed) &&
    !l.tasks.any (fun task record => task != 0 && record.phase != .joined) &&
    !l.resources.any (fun resource state =>
      state != .dropped && !(state == .live (.task 0) && kept.contains resource))

/-! ## The decision the shared vectors compare -/

inductive Reply where
  | done
  | collected (capsule : Capsule)
  | refused (refusal : Refusal)
  deriving DecidableEq, Repr

/-- Every step's reply. A refused step leaves the ledger as it was. -/
def serve (l : Ledger) : List Step → List Reply × Ledger
  | [] => ([], l)
  | next :: rest =>
      match step l next with
      | .error refusal =>
          let (replies, last) := serve l rest
          (.refused refusal :: replies, last)
      | .ok (after, collected) =>
          let (replies, last) := serve after rest
          ((match collected with
            | [] => .done
            | capsule :: _ => .collected capsule) :: replies, last)

structure Case where
  steps : List Step
  /-- Identities whose final state is compared. -/
  probes : List Nat
  deriving DecidableEq, Repr

/-- The replies, then each probe as a resource and as a task. -/
structure Decision where
  replies : List Reply
  resources : List (Option Resource)
  tasks : List (Option Phase)
  deriving DecidableEq, Repr

def decideCase (row : Case) : Decision :=
  let (replies, last) := serve initial row.steps
  ⟨replies, row.probes.map last.resources.get,
    row.probes.map fun task => (last.tasks.get task).map (·.phase)⟩

/-! ## Facts about the tables and the replay -/

theorem Table.get_filter (table : Table α) (k q : Nat) (other : q ≠ k) :
    Table.get (table.filter (·.1 != k)) q = Table.get table q := by
  induction table with
  | nil => rfl
  | cons entry rest ih =>
    obtain ⟨key, value⟩ := entry
    by_cases same : key = k
    · subst same
      simp [Table.get, other, ih]
    · simp [same, Table.get, ih]

theorem Table.get_set (table : Table α) (k q : Nat) (value : α) :
    (table.set k value).get q = if q = k then some value else table.get q := by
  unfold Table.set
  by_cases same : q = k
  · simp [Table.get, same]
  · simp [Table.get, same, Table.get_filter]

theorem Table.mem_of_get {table : Table α} {k : Nat} {value : α}
    (found : table.get k = some value) : ∃ entry ∈ table, entry.1 = k := by
  induction table with
  | nil => simp [Table.get] at found
  | cons entry rest ih =>
    obtain ⟨key, held⟩ := entry
    by_cases same : k = key
    · exact ⟨_, List.mem_cons_self, same.symm⟩
    · simp only [Table.get, same, ite_false] at found
      obtain ⟨entry, inside, eq⟩ := ih found
      exact ⟨entry, List.mem_cons_of_mem _ inside, eq⟩

theorem Table.any_eq_false {table : Table α} {test : Nat → α → Bool} :
    table.any test = false ↔ ∀ k value, table.get k = some value → test k value = false := by
  constructor
  · intro none k value found
    obtain ⟨entry, inside, rfl⟩ := Table.mem_of_get found
    have := List.any_eq_false.mp none entry inside
    simpa [found] using this
  · intro quiet
    refine List.any_eq_false.mpr fun entry _ => ?_
    cases found : table.get entry.1 with
    | none => simp
    | some value => simp [quiet _ _ found]

theorem Table.count_eq_zero {table : Table α} {test : α → Bool} :
    table.count test = 0 ↔ ∀ k value, table.get k = some value → test value = false := by
  rw [← Table.any_eq_false (test := fun _ => test)]
  simp [Table.count, Table.any]

/-- Steps run one part after the other. -/
theorem replay_append {l m n : Ledger} {first later : List Step} {a b : List Capsule}
    (one : replay l first = .ok (m, a)) (two : replay m later = .ok (n, b)) :
    replay l (first ++ later) = .ok (n, a ++ b) := by
  induction first generalizing l a with
  | nil =>
    simp only [replay, Except.ok.injEq, Prod.mk.injEq] at one
    obtain ⟨rfl, rfl⟩ := one
    simpa using two
  | cons next rest ih =>
    simp only [List.cons_append, replay] at one ⊢
    cases taken : step l next with
    | error refusal => simp [taken] at one
    | ok result =>
      obtain ⟨after, c⟩ := result
      simp only [taken] at one ⊢
      cases more : replay after rest with
      | error refusal => simp [more] at one
      | ok result =>
        obtain ⟨last, d⟩ := result
        simp only [more, Except.ok.injEq, Prod.mk.injEq] at one
        obtain ⟨rfl, rfl⟩ := one
        simp [ih more]

theorem replay_step {l m n : Ledger} {next : Step} {rest : List Step} {a b : List Capsule}
    (one : step l next = .ok (m, a)) (two : replay m rest = .ok (n, b)) :
    replay l (next :: rest) = .ok (n, a ++ b) := by
  simp [replay, one, two]

end QCore.TaskLedger
