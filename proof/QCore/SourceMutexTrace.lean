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

import QCore.MutexInvariant

/-! Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-RAISE-CONTINUES-THE-TRACE,
MUTEX-SOURCE-TRACE-WIDER-FRAGMENT, MUTEX-SOURCE-TRACE-NESTED-FORMS and
MUTEX-SOURCE-TRACE-REMAINING-FORMS: a lowering from a source AST of the `source.mutex.guard.v1` route to its checked trace, and the theorem that the
checker model accepts the trace of every accepted program: `run`, or `runRanked`
where the program declares lock ranks.

The fragment (`Program`) is the statement list of the entry's one
`thread scope`. Each statement is one of

    let p = protected BYTES;             -- any number of payloads
    let m = mutex guards p;              -- any number of mutexes
    let m = mutex rank N guards p;       -- with a declared lock rank
    let f = fact p;                      -- any number of guard-scoped facts
    read p;  write p;  use f;            -- naming no guard
    wait m;                              -- an announced acquisition
    with lock m as g { … }               -- a critical section
    thread scope c { … }                 -- a leaf worker
    thread scope c share p under m { … }

in any order: a declaration may follow a section or a worker. A worker holds
critical sections and statements that name no guard. A critical section holds
`open`, `close`, `close … unchanged`, guarded reads and writes, borrows, borrow
drops, fact assertions, fact uses, waits and further critical sections, and may
end in a typed-error exit, which must then be the last statement of its task.
Programs are unbounded in every list and in the depth of nesting.
`protected TYPE`, growth, nested workers and guard-local children are outside it.

`wait m;` announces an acquisition its task has yet to perform. An accepted
program performs each one afterwards, in the same task: a waiter left at the end
stops the mutex from being destroyed. `wait m with g;`, a condition wait, is the
represented refusal `unsupportedConstruct`.

A program that declares a rank opts into the rank discipline: each mutex must
then have one, and a section may nest where the rank strictly increases. Without
a rank a nested section is the represented refusal `unsupportedConstruct`.

A payload, a mutex or a fact is named by its declaration number, from 1. Binding
one name twice at scope level is therefore not expressible here, and neither is
naming an enclosing section's guard: a statement names its own section's.

`lower` returns the trace of every program the lowering can state, together with
`accepted`, the fragment's own acceptance rule. That rule reads source
statements only (what is declared to guard what, which names are bound, whether
the region is open, which facts were asserted since) and never the checker
state, so `lowered_trace_runs_exactly_when_accepted` compares two separate
definitions.

This is a theorem about these Lean definitions. That the Rust lowering and
checker compute `lower` is measured on shared vectors
(`compiler/tests/source_mutex_trace_vectors.rs`), not proved. The model's own
premises (`QCore.MutexInvariant`) stay premises, and nothing here is about the
emitted C or about contention: a trace is one serial order. -/

namespace QCore.SourceMutexTrace

open QCore.Concurrency.MutexInvariant

/-! ## The source fragment -/

/-- One plain statement of a critical section `with lock m as g { … }`. Borrow names
are the source's own binders; payloads and facts are declaration numbers. -/
inductive Act where
  /-- `open g;` -/
  | openRegion
  /-- `close g;` -/
  | closeRegion
  /-- `close g unchanged;` -/
  | closeUnchanged
  /-- `read p with g;` or `write p with g;` -/
  | touch (payload : ResourceId) (kind : AccessKind)
  /-- `let x = borrow p with g;` -/
  | borrow (x : Nat) (payload : ResourceId)
  /-- `drop x;` -/
  | drop (x : Nat)
  /-- `assert f with g;` -/
  | assertFact (f : Nat)
  /-- `use f;` -/
  | useFact (f : Nat)
  /-- `wait m;`: announce an acquisition this task has yet to perform. -/
  | wait (m : MutexId)
  /-- `wait m with g;`: a condition-variable wait, which the profile refuses. -/
  | waitWith (m : MutexId)
  deriving DecidableEq, BEq, Repr

/-- One line of a critical section: a plain statement, or a nested section. -/
inductive Line where
  | act (act : Act)
  /-- `with lock m as h { … }`; `raises` when it ends in `raise E::V;`. -/
  | nested (mutex : MutexId) (body : List Line) (raises : Bool)
  deriving BEq, Repr

mutual
/-- The line ends its task: it is a section that raises, or whose body does. A
nested section of a program without ranks is never entered. -/
def Line.ends (ranked : Bool) : Line → Bool
  | .act _ => false
  | .nested _ body raises => ranked && (raises || ends ranked body)
  termination_by structural line => line
/-- Some line of the body ends its task. -/
def ends (ranked : Bool) : List Line → Bool
  | [] => false
  | line :: rest => line.ends ranked || ends ranked rest
  termination_by structural body => body
end

/-- One statement of a task: the entry or a worker. -/
inductive Item where
  /-- A critical section of one mutex; `raises` when it ends in `raise E::V;`. -/
  | locked (mutex : MutexId) (body : List Line) (raises : Bool)
  /-- `read p;` or `write p;`, naming no guard. -/
  | bare (payload : ResourceId) (kind : AccessKind)
  /-- `use f;` outside every critical section. -/
  | useFact (f : Nat)
  /-- `wait m;` outside every critical section. -/
  | wait (m : MutexId)
  deriving BEq, Repr

/-- The statement is a critical section that raises, or a section inside it does. -/
def Item.ends (ranked : Bool) : Item → Bool
  | .locked _ body raises => raises || QCore.SourceMutexTrace.ends ranked body
  | _ => false

/-- What a worker's header says about the payload it reaches. -/
inductive Crossing where
  /-- `thread scope c { … }` -/
  | plain
  /-- `thread scope c share p under m { … }`. It adds no event. -/
  | share (payload : ResourceId) (mutex : MutexId)
  deriving DecidableEq, BEq, Repr

inductive Stmt where
  /-- `let p = protected BYTES;` -/
  | payload (bytes : Nat)
  /-- `let m = mutex guards p;` or `let m = mutex rank N guards p;` -/
  | mutex (payload : ResourceId) (rank : Option Nat)
  /-- `let f = fact p;` -/
  | fact (payload : ResourceId)
  | own (item : Item)
  | worker (crossing : Crossing) (body : List Item)
  deriving BEq, Repr

/-- The entry itself raises here. A worker's raise ends the worker only. -/
def Stmt.ends (ranked : Bool) : Stmt → Bool
  | .own item => item.ends ranked
  | _ => false

/-- The byte length a statement declares a payload with. -/
def Stmt.size : Stmt → Option Nat
  | .payload bytes => some bytes
  | _ => none

/-- The payload a statement declares a mutex over. -/
def Stmt.guarded : Stmt → Option ResourceId
  | .mutex r _ => some r
  | _ => none

/-- The rank a mutex declaration states, if it is one and states one. -/
def Stmt.rank : Stmt → Option (Option Nat)
  | .mutex _ rank => some rank
  | _ => none

structure Program where
  body : List Stmt
  deriving BEq, Repr

/-- The byte lengths of the declared payloads, in declaration order. -/
def Program.sizes (program : Program) : List Nat := program.body.filterMap Stmt.size

/-- How many mutexes the program declares. -/
def Program.mutexes (program : Program) : Nat := (program.body.filterMap Stmt.guarded).length

/-- `1, …, n`: the identities of `n` declarations. -/
def ids (n : Nat) : List Nat := List.range' 1 n

/-- The declared lock ranks. Empty when the program declares none, which leaves
the rank discipline off. -/
def Program.ranks (program : Program) : RankMap :=
  ((ids program.mutexes).zip (program.body.filterMap Stmt.rank)).filterMap
    fun entry => entry.2.map fun rank => (entry.1, rank)

/-! ## The lowering, and the fragment's acceptance rule -/

/-- The first byte length, or lock rank, the grammar cannot read. -/
def bytesLimit : Nat := 4294967296

/-- The byte length of payload `r`. -/
def extent (sizes : List Nat) (r : Nat) : Nat := sizes.getD (r - 1) 0

/-- Payload `r`: the whole of resource `r`. -/
def cell (sizes : List Nat) (r : ResourceId) : Footprint := ⟨r, 0, extent sizes r⟩

/-- Which mutex is declared to guard which payload, latest first. -/
abbrev Guarding := List (MutexId × ResourceId)

/-- A fact name: the payload it is about, and the identity it denotes now. -/
structure FactName where
  name : Nat
  about : ResourceId
  current : FactId
  deriving DecidableEq, Repr

/-- What a fact name denotes: the latest entry wins. -/
def denotes (facts : List FactName) (f : Nat) : Option FactName :=
  facts.find? fun entry => entry.name == f

/-- What the lowering knows inside a section. `region` is `none` while the
invariant is closed, and otherwise says whether every statement since `open` was
a read or a fact use. `wrote` says whether a write was since `open`, and
`established` which facts this section asserted and no write or close has ended.
`enclosing` are the facts that the sections around this one keep established,
`nextGuard` names the next section's guard, and `waiting` lists the acquisitions
announced and not yet performed, by any task. -/
structure Section where
  region : Option Bool
  wrote : Bool
  bound : List Nat
  live : List (Nat × BorrowId)
  nextBorrow : BorrowId
  established : List Nat
  facts : List FactName
  nextFact : FactId
  enclosing : List Nat
  nextGuard : GuardId
  waiting : List (TaskId × MutexId)
  deriving DecidableEq, Repr

/-- A statement other than a read or a fact use ends the read-only reading of
the region. -/
def Section.spoil (σ : Section) : Section := { σ with region := σ.region.map fun _ => false }

/-- Closing the region ends the established facts if the region was written: the
ones asserted since the last write. -/
def Section.shut (σ : Section) : Section :=
  { σ with region := none, wrote := false
           established := if σ.wrote then [] else σ.established }

/-- The announcements still open once `task` has acquired `m`. -/
def acquired (waiting : List (TaskId × MutexId)) (task : TaskId) (m : MutexId) :
    List (TaskId × MutexId) := waiting.filter (· != (task, m))

/-- A nested section of `m` starts closed, with nothing bound. It may rely on what
the sections around it established. -/
def Section.enter (σ : Section) (task : TaskId) (m : MutexId) : Section :=
  { region := none, wrote := false, bound := [], live := [], nextBorrow := σ.nextBorrow
    established := [], facts := σ.facts, nextFact := σ.nextFact
    enclosing := σ.established ++ σ.enclosing, nextGuard := σ.nextGuard + 1
    waiting := acquired σ.waiting task m }

/-- Back in the enclosing section: its own region, borrows and facts are as they
were, except that its region no longer reads as read-only. -/
def Section.resume (σ τ : Section) : Section :=
  { σ.spoil with nextBorrow := τ.nextBorrow, facts := τ.facts, nextFact := τ.nextFact
                 nextGuard := τ.nextGuard, waiting := τ.waiting }

/-- The names a section sees: the payloads declared so far, what guards them,
the declared lock ranks, and the one payload a declared crossing reaches, if
there is one. -/
structure Names where
  sizes : List Nat
  ranks : RankMap
  payloads : Nat
  mutexes : Guarding
  reach : Option ResourceId

/-- A payload name, or a refusal: undeclared, or outside the declared crossing. -/
def Names.resolve (names : Names) (r : ResourceId) : Option Footprint :=
  if (1 ≤ r ∧ r ≤ names.payloads) ∧ names.reach.all (· == r) = true then
    some (cell names.sizes r) else none

/-- Lower one plain statement. `none` is a refusal by the lowering. -/
def lowerAct (names : Names) (task : TaskId) (mutex : MutexId) (guard : GuardId) (σ : Section) :
    Act → Option (Section × Event)
  | .openRegion => some ({ σ with region := some true }, .openInvariant task guard)
  | .closeRegion => some (σ.shut, .closeInvariant task guard mutex)
  | .closeUnchanged =>
      if σ.region = some true then some (σ.shut, .closeUnwritten task guard) else none
  | .touch r .read =>
      (names.resolve r).map fun f => (σ, .access task f .read (some guard))
  | .touch r .write =>
      (names.resolve r).map fun f =>
        ({ σ.spoil with wrote := true, established := [] }, .access task f .write (some guard))
  | .borrow x r =>
      if x ∈ σ.bound then none
      else (names.resolve r).map fun f =>
        ({ σ.spoil with bound := x :: σ.bound, live := (x, σ.nextBorrow) :: σ.live
                        nextBorrow := σ.nextBorrow + 1 },
          .borrowUnderGuard task guard f σ.nextBorrow)
  | .drop x =>
      (σ.live.find? fun entry => entry.1 == x).map fun entry =>
        ({ σ.spoil with live := σ.live.erase entry }, .endBorrow task entry.2)
  | .assertFact f =>
      (denotes σ.facts f).bind fun entry =>
        if names.reach.all (· == entry.about) then
          some ({ σ.spoil with established := f :: σ.established
                               facts := { entry with current := σ.nextFact } :: σ.facts
                               nextFact := σ.nextFact + 1 },
            .assertFact task guard (cell names.sizes entry.about) σ.nextFact)
        else none
  | .useFact f =>
      (denotes σ.facts f).map fun entry => (σ, .useFact task entry.current)
  | .wait m =>
      if m ∈ names.mutexes.map Prod.fst then
        some ({ σ.spoil with waiting := (task, m) :: σ.waiting }, .registerWaiter task m)
      else none
  | .waitWith m =>
      if m ∈ names.mutexes.map Prod.fst then some (σ.spoil, .unsupportedConstruct task) else none

/-- The acceptance rule for one plain statement: open a closed region, close or
write only an open one, reach only the payload this section's mutex guards, and
rely only on a fact this section or one around it established. An announcement is
judged at the end of the program (`lower`). -/
def admits (names : Names) (mutex : MutexId) (σ : Section) : Act → Bool
  | .openRegion => σ.region.isNone
  | .closeRegion => σ.region.isSome
  | .touch r .read => names.mutexes.contains (mutex, r)
  | .touch r .write => names.mutexes.contains (mutex, r) && σ.region.isSome
  | .borrow _ r => names.mutexes.contains (mutex, r)
  | .assertFact f =>
      (denotes σ.facts f).any fun entry => names.mutexes.contains (mutex, entry.about)
  | .useFact f => σ.established.contains f || σ.enclosing.contains f
  | .waitWith _ => false
  | _ => true

/-- A section may end with its region closed and every borrow dropped. -/
def Section.settled (σ : Section) : Bool := σ.region.isNone && σ.live.isEmpty

/-- The rule for a nested section: `mutex` has a declared rank, strictly above the
rank of every mutex the task holds. -/
def ordered (ranks : RankMap) (held : List MutexId) (mutex : MutexId) : Bool :=
  match rankOf ranks mutex with
  | none => false
  | some r => held.all fun h =>
      match rankOf ranks h with
      | none => false
      | some hr => decide (hr < r)

/-- How a section ends: its error exit or its unlock. -/
def leaving (task : TaskId) (guard : GuardId) (raises : Bool) : Event :=
  if raises then .errorExit task guard else .unlock task guard

/-- The borrow name a line binds in its own block. -/
def Line.binds : Line → List Nat
  | .act (.borrow x _) => [x]
  | _ => []

mutual
/-- Every name of the line resolves. This is all that is asked of a nested
section the program states without a rank: `visible` are the borrow names bound
so far, and `bound` the ones of the same block. -/
def Line.resolves (names : Names) (facts : List FactName) (visible bound : List Nat) :
    Line → Bool
  | .act (.touch r _) => decide (1 ≤ r ∧ r ≤ names.payloads)
  | .act (.borrow x r) => !bound.contains x && decide (1 ≤ r ∧ r ≤ names.payloads)
  | .act (.drop x) => visible.contains x
  | .act (.assertFact f) => (denotes facts f).isSome
  | .act (.useFact f) => (denotes facts f).isSome
  | .act (.wait m) | .act (.waitWith m) => names.mutexes.any fun e => e.1 == m
  | .act _ => true
  | .nested m body _ =>
      (names.mutexes.any fun e => e.1 == m) && resolves names facts visible [] body
  termination_by structural line => line
def resolves (names : Names) (facts : List FactName) (visible bound : List Nat) :
    List Line → Bool
  | [] => true
  | line :: rest => line.resolves names facts visible bound &&
      resolves names facts (line.binds ++ visible) (line.binds ++ bound) rest
  termination_by structural body => body
end

mutual
/-- Lower one line of a section over `mutex`, of a task that also holds the
mutexes `held`: the section after it, the events, and acceptance. -/
def lowerLine (names : Names) (task : TaskId) (held : List MutexId) (mutex : MutexId)
    (guard : GuardId) (σ : Section) : Line → Option (Section × List Event × Bool)
  | .act act =>
      (lowerAct names task mutex guard σ act).map fun out =>
        (out.1, [out.2], admits names mutex σ act)
  | .nested m body raises =>
      if names.ranks.isEmpty then
        if (Line.nested m body raises).resolves names σ.facts σ.bound σ.bound then
          some (σ.spoil, [.unsupportedConstruct task], false)
        else none
      else if m ∈ names.mutexes.map Prod.fst then
        match lowerLines names task (mutex :: held) m σ.nextGuard (σ.enter task m) body with
        | none => none
        | some (τ, events, ok) =>
            if raises && ends (!names.ranks.isEmpty) body then none else
            some (σ.resume τ,
              .lock task m σ.nextGuard :: events ++ [leaving task σ.nextGuard raises],
              ordered names.ranks (mutex :: held) m && (ok && τ.settled))
      else none
  termination_by structural line => line
/-- Lower a section body. A line that ends the task must be the last one. -/
def lowerLines (names : Names) (task : TaskId) (held : List MutexId) (mutex : MutexId)
    (guard : GuardId) (σ : Section) : List Line → Option (Section × List Event × Bool)
  | [] => some (σ, [], true)
  | line :: rest =>
      match lowerLine names task held mutex guard σ line with
      | none => none
      | some (σ', events, ok) =>
          if line.ends (!names.ranks.isEmpty) && !rest.isEmpty then none else
          match lowerLines names task held mutex guard σ' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')
  termination_by structural body => body
end

/-- What the lowering carries from statement to statement: the declarations so
far, and the next fresh identities. -/
structure Scope where
  payloads : Nat := 0
  mutexes : Guarding := []
  factNames : Nat := 0
  facts : List FactName := []
  fact : FactId := 1
  guard : GuardId := 1
  borrow : BorrowId := 1
  task : TaskId := 1
  /-- The acquisitions announced and not yet performed. -/
  waiting : List (TaskId × MutexId) := []
  deriving DecidableEq, Repr

def Scope.names (n : Scope) (sizes : List Nat) (ranks : RankMap) (reach : Option ResourceId) :
    Names :=
  ⟨sizes, ranks, n.payloads, n.mutexes, reach⟩

/-- Some declared mutex guards the payload. -/
def Scope.guarded (n : Scope) (r : ResourceId) : Bool := n.mutexes.any fun e => e.2 == r

/-- A section of `m` starts closed, with nothing bound and no fact established. -/
def Scope.enter (n : Scope) (task : TaskId) (m : MutexId) : Section :=
  ⟨none, false, [], [], n.borrow, [], n.facts, n.fact, [], n.guard + 1,
    acquired n.waiting task m⟩

/-- What a section leaves behind. A fact name keeps the identity it denotes. -/
def Scope.leave (n : Scope) (σ : Section) : Scope :=
  { n with guard := σ.nextGuard, borrow := σ.nextBorrow, facts := σ.facts, fact := σ.nextFact
           waiting := σ.waiting }

/-- Lower one task statement. Without a guard, only the entry reaches a payload,
and only one no mutex guards yet; no fact is usable. -/
def lowerItem (sizes : List Nat) (ranks : RankMap) (task : TaskId) (reach : Option ResourceId)
    (n : Scope) : Item → Option (Scope × List Event × Bool)
  | .bare r kind =>
      ((n.names sizes ranks reach).resolve r).map fun f =>
        (n, [.access task f kind none], task == 0 && !n.guarded r)
  | .useFact f =>
      (denotes n.facts f).map fun entry => (n, [.useFact task entry.current], false)
  | .wait m =>
      if m ∈ n.mutexes.map Prod.fst then
        some ({ n with waiting := (task, m) :: n.waiting }, [.registerWaiter task m], true)
      else none
  | .locked mutex body raises =>
      if mutex ∈ n.mutexes.map Prod.fst then
        match lowerLines (n.names sizes ranks reach) task [] mutex n.guard (n.enter task mutex)
          body with
        | none => none
        | some (σ, events, ok) =>
            if raises && ends (!ranks.isEmpty) body then none else
            some (n.leave σ, .lock task mutex n.guard :: events ++ [leaving task n.guard raises],
              ok && σ.settled)
      else none

/-- Lower one task's statements. A raise ends its task, so a statement after a
raising section is refused by the lowering. -/
def lowerItems (sizes : List Nat) (ranks : RankMap) (task : TaskId)
    (reach : Option ResourceId) (n : Scope) : List Item → Option (Scope × List Event × Bool)
  | [] => some (n, [], true)
  | item :: rest =>
      match lowerItem sizes ranks task reach n item with
      | none => none
      | some (n', events, ok) =>
          if item.ends (!ranks.isEmpty) && !rest.isEmpty then none else
          match lowerItems sizes ranks task reach n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

/-- What a worker may reach, or a refusal: the mutex a declared crossing names
must be declared to guard the payload it names. -/
def Crossing.reach (n : Scope) : Crossing → Option (Option ResourceId)
  | .plain => some none
  | .share r m => if (m, r) ∈ n.mutexes then some (some r) else none

/-- Lower one statement of the entry. A mutex over a payload another mutex
already guards is stated and refused, and so is one without a rank in a program
that declares ranks. -/
def lowerStmt (sizes : List Nat) (ranks : RankMap) (n : Scope) :
    Stmt → Option (Scope × List Event × Bool)
  | .payload _ => some ({ n with payloads := n.payloads + 1 }, [], true)
  | .mutex r _ =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with mutexes := (n.mutexes.length + 1, r) :: n.mutexes },
          [.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)],
          (ranks.isEmpty || (rankOf ranks (n.mutexes.length + 1)).isSome) && !n.guarded r)
      else none
  | .fact r =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with factNames := n.factNames + 1, fact := n.fact + 1
                       facts := ⟨n.factNames + 1, r, n.fact⟩ :: n.facts }, [], true)
      else none
  | .own item => lowerItem sizes ranks 0 none n item
  | .worker crossing body =>
      match crossing.reach n with
      | none => none
      | some reach =>
          match lowerItems sizes ranks n.task reach { n with task := n.task + 1 } body with
          | none => none
          | some (n', events, ok) =>
              some (n', .spawn 0 n.task :: events ++ [.join 0 n.task], ok)

/-- Lower the entry's statements, under the same rule for its own raise. -/
def lowerStmts (sizes : List Nat) (ranks : RankMap) (n : Scope) :
    List Stmt → Option (Scope × List Event × Bool)
  | [] => some (n, [], true)
  | stmt :: rest =>
      match lowerStmt sizes ranks n stmt with
      | none => none
      | some (n', events, ok) =>
          if stmt.ends (!ranks.isEmpty) && !rest.isEmpty then none else
          match lowerStmts sizes ranks n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

/-- Scope exit: every mutex, then every payload, latest first. -/
def scopeExit (mutexes payloads : Nat) : List Event :=
  (ids mutexes).reverse.map (Event.destroyMutex 0) ++ (ids payloads).reverse.map (Event.destroy 0)

/-- A lowered program: its whole trace, and whether the fragment accepts it. -/
structure Lowered where
  accepted : Bool
  trace : List Event
  deriving DecidableEq, BEq, Repr

/-- Lower a program, or refuse to state a trace for it. An accepted one performs
every acquisition it announced, in the task that announced it. -/
def lower (program : Program) : Option Lowered :=
  if program.sizes.all (fun bytes => decide (0 < bytes ∧ bytes < bytesLimit)) &&
      program.ranks.all (fun entry => decide (entry.2 < bytesLimit)) then
    match lowerStmts program.sizes program.ranks {} program.body with
    | none => none
    | some (n, events, ok) =>
        some ⟨ok && n.waiting.isEmpty, events ++ scopeExit program.mutexes program.sizes.length⟩
  else none

/-- The authority the entry starts with: every payload whole, and its custody. -/
def start (sizes : List Nat) : State :=
  { holdings := (ids sizes.length).map fun r => ⟨.task 0, cell sizes r, fullAccess⟩
    custody := (ids sizes.length).map fun r => (r, 0) }

/-! ## The decision: `run`, or `runRanked` once a rank is declared -/

/-- Every mutex the trace creates has a declared rank (the Rust checker's R1). -/
def placed (ranks : RankMap) (trace : List Event) : Bool :=
  trace.all fun
    | .createMutex _ m _ _ => (rankOf ranks m).isSome
    | _ => true

/-- The checker model's run of a trace under the program's ranks. Without a rank
the discipline is off. -/
def runs (ranks : RankMap) (s : State) (trace : List Event) : Option State :=
  if ranks.isEmpty then run s trace
  else if placed ranks trace then (runRanked ranks s trace).map Prod.fst else none

/-- Nothing outstanding: only the entry runs, no guard or mutex is live, and
every declared mutex and payload is destroyed. -/
structure Quiescent (program : Program) (s : State) : Prop where
  tasks : s.activeTasks = [0]
  guards : s.guards = []
  mutexes : s.mutexes = []
  custody : s.custody = []
  destroyedMutexes : s.destroyedMutexes = ids program.mutexes
  destroyedPayloads : s.destroyedResources = ids program.sizes.length

/-! ## The checker states a lowered trace passes through -/

/-- The parts of the checker state the lowering does not read. -/
structure Past where
  terminal : List TaskId := []
  parents : List (TaskId × TaskId) := []
  joined : List (TaskId × TaskId) := []
  minted : List GuardId := []
  released : MutexId → List TaskId := fun _ => []
  observed : MutexId → List (TaskId × TaskId) := fun _ => []
  waiters : MutexId → List TaskId := fun _ => []
  mutexes : List MutexId := []
  destroyed : List MutexId := []

/-- Which guard holds which mutex. -/
abbrev Held := MutexId → Option GuardId

/-- No mutex is held. -/
def idle : Held := fun _ => none

/-- `m` is held by `guard`, or by nobody; every other mutex is as before. -/
def Held.set (held : Held) (m : MutexId) (guard : Option GuardId) : Held :=
  fun x => if x = m then guard else held x

def mutexRecord (sizes : List Nat) (p : Past) (held : Held)
    (e : MutexId × ResourceId) : MutexRecord :=
  ⟨e.1, [cell sizes e.2], e.1, [e.1], 0, held e.1, p.waiters e.1, p.released e.1, p.observed e.1⟩

/-- Who holds payload `r`: the mutex that guards it, or the entry. -/
def owner (L : Guarding) (r : ResourceId) : Custodian :=
  ((L.find? fun e => e.2 == r).map Prod.fst).elim (.task 0) .mutex

def holding (sizes : List Nat) (L : Guarding) (r : ResourceId) : Holding :=
  ⟨owner L r, cell sizes r, fullAccess⟩

/-- The state while the scope is open: the mutexes of `L` are live, and held as
`held` says. -/
def during (sizes : List Nat) (active : List TaskId) (p : Past) (L : Guarding)
    (held : Held) (guards : List GuardRecord) : State :=
  { activeTasks := active, terminalTasks := p.terminal, parents := p.parents
    joinedBy := p.joined
    mutexes := L.map (mutexRecord sizes p held)
    destroyedMutexes := p.destroyed, mintedMutexes := p.mutexes
    guards := guards, mintedGuards := p.minted
    holdings := (ids sizes.length).map (holding sizes L)
    custody := (ids sizes.length).map fun r => (r, 0) }

/-- The one guard record of a section. -/
def record (task : TaskId) (mutex : MutexId) (guard : GuardId) (phase : Phase)
    (borrows : List BorrowId) (facts : List FactId) (wrote : Bool) : GuardRecord :=
  ⟨guard, mutex, task, phase, borrows, facts, wrote⟩

/-- The guard record agrees with what the lowering knows. -/
structure Agrees (σ : Section) (phase : Phase) (borrows : List BorrowId)
    (facts : List FactId) (wrote : Bool) : Prop where
  phase : phase = if σ.region.isSome then .opened else .closed
  wrote : wrote = σ.wrote
  clean : σ.region ≠ some false → σ.wrote = false
  borrows : borrows = σ.live.map Prod.snd
  below : ∀ entry ∈ σ.live, entry.2 < σ.nextBorrow
  distinct : (σ.live.map Prod.snd).Nodup
  minted : ∀ id ∈ facts, id < σ.nextFact
  denoted : ∀ f entry, denotes σ.facts f = some entry →
    (entry.current ∈ facts ↔ f ∈ σ.established)
  named : ∀ entry ∈ σ.facts, entry.current < σ.nextFact

/-- The checker records as waiters exactly the announced acquisitions. -/
structure Waits (L : Guarding) (waiting : List (TaskId × MutexId)) (p : Past) : Prop where
  who : ∀ t x, t ∈ p.waiters x ↔ (t, x) ∈ waiting
  known : ∀ e ∈ waiting, e.2 ∈ L.map Prod.fst

def Past.announce (p : Past) (task : TaskId) (m : MutexId) : Past :=
  { p with waiters := fun x => if x = m then task :: p.waiters x else p.waiters x }

/-- What a plain statement adds to the history: `wait m;` announces. -/
def Past.after (p : Past) (task : TaskId) : Act → Past
  | .wait m => p.announce task m
  | _ => p

/-- A task that may act. -/
def Acts (active : List TaskId) (p : Past) (task : TaskId) : Prop :=
  task ∈ active ∧ task ∉ p.terminal

/-- The declarations so far, while every one was accepted: mutexes are numbered
in order, and no payload has two. -/
structure Wired (sizes : List Nat) (ranks : RankMap) (payloads : Nat) (L : Guarding) :
    Prop where
  numbered : L.map Prod.fst = (ids L.length).reverse
  single : (L.map Prod.snd).Nodup
  valid : ∀ e ∈ L, 1 ≤ e.2 ∧ e.2 ≤ payloads
  fits : payloads ≤ sizes.length
  sized : ∀ bytes ∈ sizes, 0 < bytes
  ranked : ∀ e ∈ L, (ranks.isEmpty || (rankOf ranks e.1).isSome) = true

/-- One step under the program's ranks: `step`, with the rank rule at a lock and
a declared rank at a creation, both only where the program declares ranks. -/
def advance (ranks : RankMap) (s : State) : Event → Option State
  | .lock task m guard =>
      if ranks.isEmpty || rankAdmits ranks s task m then step s (.lock task m guard) else none
  | .createMutex task m protects invariant =>
      if ranks.isEmpty || (rankOf ranks m).isSome then
        step s (.createMutex task m protects invariant) else none
  | e => step s e

def go (ranks : RankMap) (s : State) : List Event → Option State
  | [] => some s
  | e :: rest => (advance ranks s e).bind fun next => go ranks next rest

private theorem run_cons (ranks : RankMap) (s : State) (e : Event) (t : List Event) :
    go ranks s (e :: t) = (advance ranks s e).bind fun next => go ranks next t := rfl

private theorem go_append (ranks : RankMap) (l r : List Event) :
    ∀ s, go ranks s (l ++ r) = (go ranks s l).bind fun next => go ranks next r := by
  induction l with
  | nil => intro s; rfl
  | cons e l ih =>
    intro s
    rw [List.cons_append, run_cons, run_cons]
    cases advance ranks s e with
    | none => rfl
    | some next => exact ih next

/-- Step by step is the decision: `run`, or `runRanked` over ranked mutexes. -/
private theorem go_runs (ranks : RankMap) (trace : List Event) :
    ∀ s, go ranks s trace = runs ranks s trace := by
  cases off : ranks.isEmpty with
  | true =>
    induction trace with
    | nil => intro s; simp [go, runs, off, run]
    | cons e rest ih =>
      intro s
      have plain : advance ranks s e = step s e := by cases e <;> simp [advance, off]
      rw [run_cons, plain]
      simp only [runs, off, ite_true, run] at ih ⊢
      simp only [ih]
  | false =>
    induction trace with
    | nil => intro s; simp [go, runs, off, placed, runRanked]
    | cons e rest ih =>
      intro s
      have here : placed ranks (e :: rest) = (placed ranks [e] && placed ranks rest) := by
        simp [placed]
      have one : advance ranks s e =
          if placed ranks [e] then (stepRanked ranks s e).map Prod.fst else none := by
        cases e with
        | lock task m guard =>
          simp only [advance, off, placed, stepRanked, step]
          cases rankAdmits ranks s task m <;> cases canLock s task m guard <;> simp
        | createMutex task m protects invariant =>
          simp only [advance, off, placed, stepRanked]
          cases placing : rankOf ranks m <;> simp [placing, Function.comp_def]
        | access task f kind guard => simp [advance, placed, stepRanked, Function.comp_def]
        | _ => simp [advance, placed, stepRanked, Function.comp_def]
      rw [run_cons, one]
      simp only [runs, off, here] at ih ⊢
      cases placed ranks [e] with
      | false => simp
      | true =>
        simp only [ite_true, runRanked, Bool.true_and]
        cases stepRanked ranks s e with
        | none => simp
        | some out =>
          simp only [Option.map_some, Option.bind_some, ih]
          cases placed ranks rest <;> simp [Function.comp_def]

private theorem mem_ids {n r : Nat} : r ∈ ids n ↔ 1 ≤ r ∧ r ≤ n := by
  simp only [ids, List.mem_range'_1]; omega

private theorem ids_nodup (n : Nat) : (ids n).Nodup := List.nodup_range'

private theorem ids_succ (n : Nat) : ids (n + 1) = ids n ++ [n + 1] := by
  simp [ids, List.range'_1_concat, Nat.add_comm]

private theorem Wired.mutexes {sizes : List Nat} {ranks : RankMap} {k : Nat} {L : Guarding}
    (w : Wired sizes ranks k L) : (L.map Prod.fst).Nodup := by
  rw [w.numbered]; exact List.pairwise_reverse.mpr ((ids_nodup _).imp Ne.symm)

private theorem cell_positive {sizes : List Nat} (sized : ∀ bytes ∈ sizes, 0 < bytes)
    {r : Nat} (low : 1 ≤ r) (high : r ≤ sizes.length) : 0 < extent sizes r := by
  have h : r - 1 < sizes.length := by omega
  rw [extent, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h]
  exact sized _ (List.getElem_mem h)

/-- A pair found by its first component, among distinct ones. -/
private theorem find_fst {L : Guarding} (distinct : (L.map Prod.fst).Nodup)
    {e : MutexId × ResourceId} (here : e ∈ L) :
    L.find? (fun x => x.1 == e.1) = some e := by
  induction L with
  | nil => cases here
  | cons a rest ih =>
    have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
    rcases List.mem_cons.mp here with rfl | there
    · simp
    · have apart : a.1 ≠ e.1 := fun h => parts.1 (h ▸ List.mem_map_of_mem there)
      simp [apart, ih parts.2 there]

private theorem find_snd {L : Guarding} (distinct : (L.map Prod.snd).Nodup)
    {e : MutexId × ResourceId} (here : e ∈ L) :
    L.find? (fun x => x.2 == e.2) = some e := by
  induction L with
  | nil => cases here
  | cons a rest ih =>
    have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
    rcases List.mem_cons.mp here with rfl | there
    · simp
    · have apart : a.2 ≠ e.2 := fun h => parts.1 (h ▸ List.mem_map_of_mem there)
      simp [apart, ih parts.2 there]

/-- A mutex guards exactly one payload. -/
private theorem guards_one {L : Guarding} (distinct : (L.map Prod.fst).Nodup)
    {m : MutexId} {r r' : ResourceId} (here : (m, r) ∈ L) : (m, r') ∈ L ↔ r' = r := by
  refine ⟨fun there => ?_, fun h => h ▸ here⟩
  have a := find_fst distinct here
  have b := find_fst distinct there
  simp only at a b
  exact (Prod.mk.inj (Option.some.inj (b.symm.trans a))).2

private theorem erase_live {l : List (Nat × BorrowId)} {entry : Nat × BorrowId}
    (here : entry ∈ l) (distinct : (l.map Prod.snd).Nodup) :
    (l.map Prod.snd).erase entry.2 = (l.erase entry).map Prod.snd := by
  induction l with
  | nil => cases here
  | cons a rest ih =>
    by_cases same : a = entry
    · subst same; simp
    · have there : entry ∈ rest := by
        rcases List.mem_cons.mp here with h | h
        · exact absurd h.symm same
        · exact h
      have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
      have apart : a.2 ≠ entry.2 := fun h =>
        parts.1 (h ▸ List.mem_map_of_mem there)
      rw [List.map_cons, List.erase_cons_tail (by simpa using apart), ih there parts.2,
        List.erase_cons_tail (by simpa using same), List.map_cons]

section State
variable {sizes : List Nat} {active : List TaskId} {p : Past} {L : Guarding} {k : Nat}
  {held : Held} {guards : List GuardRecord} {ranks : RankMap}

private theorem acts_act {task : TaskId} (h : Acts active p task) :
    (during sizes active p L held guards).act task = true := by
  simp [State.act, during, h.1, h.2]

private theorem during_guardSat (r : GuardRecord) (out : List GuardRecord)
    (f : GuardRecord → Bool) :
    (during sizes active p L held (r :: out)).guardSat r.id f = f r := by
  simp [State.guardSat, State.guardOf, during]

private theorem during_mutexSat (w : Wired sizes ranks k L) {e : MutexId × ResourceId}
    (here : e ∈ L) (f : MutexRecord → Bool) :
    (during sizes active p L held guards).mutexSat e.1 f = f (mutexRecord sizes p held e) := by
  have found := find_fst w.mutexes here
  simp only [State.mutexSat, State.mutexOf, during, List.find?_map]
  rw [show ((fun r : MutexRecord => r.id == e.1) ∘ mutexRecord sizes p held) =
    fun x => x.1 == e.1 from rfl, found]
  rfl

/-- The protector of a payload is the mutex declared over it. -/
private theorem during_protector (w : Wired sizes ranks k L) {r : ResourceId} (low : 1 ≤ r)
    (high : r ≤ k) :
    (during sizes active p L held guards).protectorOf (cell sizes r) =
      (L.find? fun e => e.2 == r).map Prod.fst := by
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  have same : ∀ e ∈ L, ((mutexRecord sizes p held e).protects.any
      fun declared => declared.overlaps (cell sizes r)) = (e.2 == r) := by
    intro e _
    by_cases h : e.2 = r
    · subst h; simp [mutexRecord, Footprint.overlaps, cell, pos]
    · have h' : (e.2 == r) = false := by simpa using h
      simp [mutexRecord, Footprint.overlaps, cell, h']
  simp only [State.protectorOf, during, List.find?_map]
  have found : L.find? ((fun rec : MutexRecord => rec.protects.any
      fun declared => declared.overlaps (cell sizes r)) ∘ mutexRecord sizes p held) =
      L.find? fun e => e.2 == r := by
    clear w
    induction L with
    | nil => rfl
    | cons a rest ih =>
      have ha := same a List.mem_cons_self
      simp only [List.find?_cons, Function.comp, ha]
      rw [← ih fun e h => same e (List.mem_cons_of_mem _ h)]
  rw [found]
  cases L.find? fun e => e.2 == r <;> rfl

private theorem protects_cell {e : MutexId × ResourceId} {r : ResourceId} :
    ((mutexRecord sizes p held e).protects.any fun q => q.contains (cell sizes r)) =
      decide (r = e.2) := by
  by_cases h : r = e.2
  · subst h; simp [mutexRecord, Footprint.contains, cell]
  · simp [mutexRecord, Footprint.contains, cell, h, Ne.symm h]

end State

/-! ## One critical section -/

private theorem denotes_cons (facts : List FactName) (entry : FactName) (f : Nat) :
    denotes (entry :: facts) f = if entry.name = f then some entry else denotes facts f := by
  by_cases h : entry.name = f <;> simp [denotes, h]

private theorem denotes_mem {facts : List FactName} {f : Nat} {entry : FactName}
    (found : denotes facts f = some entry) : entry ∈ facts ∧ entry.name = f :=
  ⟨List.mem_of_find?_eq_some found, by simpa using List.find?_some found⟩

private theorem resolved {names : Names} {r : ResourceId} {f : Footprint}
    (found : names.resolve r = some f) :
    f = cell names.sizes r ∧ 1 ≤ r ∧ r ≤ names.payloads := by
  simp only [Names.resolve] at found
  split at found
  · rename_i h; exact ⟨(Option.some.inj found).symm, h.1⟩
  · cases found

/-- What the open sections around this one leave true, whatever this one does.
`out` are their guard records, and `held` their mutexes, innermost first. -/
structure Under (names : Names) (held : List MutexId) (m : MutexId) (guard : GuardId)
    (task : TaskId) (σ : Section) (out : List GuardRecord) : Prop where
  free : m ∉ held
  mutexes : out.map GuardRecord.mutex = held
  holders : ∀ g ∈ out, g.holder = task
  older : ∀ g ∈ out, g.id < guard
  own : guard < σ.nextGuard
  borrows : ∀ g ∈ out, ∀ b ∈ g.borrows, b < σ.nextBorrow
  apart : ∀ g ∈ out, ∀ entry ∈ σ.live, entry.2 ∉ g.borrows
  minted : ∀ g ∈ out, ∀ id ∈ g.facts, id < σ.nextFact
  relies : ∀ f entry, denotes σ.facts f = some entry →
    ((∃ g ∈ out, entry.current ∈ g.facts) ↔ f ∈ σ.enclosing)
  mine : ∀ f ∈ σ.established, ∀ entry, denotes σ.facts f = some entry →
    (m, entry.about) ∈ names.mutexes
  theirs : ∀ f ∈ σ.enclosing, ∀ entry, denotes σ.facts f = some entry →
    ∃ h ∈ held, (h, entry.about) ∈ names.mutexes

private theorem kept_guards {out : List GuardRecord} {guard : GuardId}
    (older : ∀ g ∈ out, g.id < guard) (F : GuardRecord → GuardRecord) :
    out.map (fun g => if g.id = guard then F g else g) = out := by
  conv => rhs; rw [← List.map_id out]
  exact List.map_congr_left fun g h => by simp [Nat.ne_of_lt (older g h)]

private theorem kept_borrows {out : List GuardRecord} {b : BorrowId}
    (apart : ∀ g ∈ out, b ∉ g.borrows) :
    out.map (fun g => { g with borrows := g.borrows.erase b }) = out := by
  conv => rhs; rw [← List.map_id out]
  exact List.map_congr_left fun g h => by
    simp [List.erase_of_not_mem (apart g h)]

private theorem mutexes_congr {sizes : List Nat} {p p' : Past} {held held' : Held}
    {L : Guarding} {f : MutexRecord → MutexRecord}
    (same : ∀ e ∈ L, f (mutexRecord sizes p held e) = mutexRecord sizes p' held' e) :
    (L.map (mutexRecord sizes p held)).map f = L.map (mutexRecord sizes p' held') := by
  rw [List.map_map]
  exact List.map_congr_left same

/-- An announcement of a declared mutex is always taken. -/
private theorem wait_step {sizes : List Nat} {ranks : RankMap} {k : Nat} {L : Guarding}
    (w : Wired sizes ranks k L) {active : List TaskId} {p : Past} {task : TaskId}
    (acts : Acts active p task) (standing : p.destroyed = []) {m : MutexId}
    (known : m ∈ L.map Prod.fst) {holds : Held} (guards : List GuardRecord) :
    step (during sizes active p L holds guards) (.registerWaiter task m) =
      some (during sizes active (p.announce task m) L holds guards) := by
  obtain ⟨⟨m, r₀⟩, declared, rfl⟩ := List.mem_map.mp known
  have act := acts_act (sizes := sizes) (L := L) (held := holds) (guards := guards) acts
  have msat := during_mutexSat (active := active) (p := p) (held := holds) (guards := guards)
    w declared
  have can : canRegisterWaiter (during sizes active p L holds guards) task m = true := by
    simp only [canRegisterWaiter, act, msat]
    simp [during, standing]
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.announce task m)
    (held := holds) (held' := holds) (L := L)
    (f := fun r => if r.id == m then { r with waiters := task :: r.waiters } else r) (by
    intro e _
    by_cases h : e.1 = m <;> simp [mutexRecord, h, Past.announce])
  simp only [step, can, ite_true, registerWaiterEffect]
  simp only [during, moved]
  rfl

/-- One plain statement: the checker takes the lowered event exactly when the
acceptance rule admits the statement. -/
private theorem act_step {names : Names}
    (w : Wired names.sizes names.ranks names.payloads names.mutexes)
    {m : MutexId} {r₀ : ResourceId} (declared : (m, r₀) ∈ names.mutexes)
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    (standing : p.destroyed = []) {held : List MutexId} {out : List GuardRecord} {holds : Held}
    {guard : GuardId} {σ σ' : Section} {phase : Phase} {borrows : List BorrowId}
    {facts : List FactId} {wrote : Bool} (agrees : Agrees σ phase borrows facts wrote)
    (under : Under names held m guard task σ out)
    {a : Act} {e : Event} (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    (admits names m σ a = true → ∃ phase' borrows' facts' wrote',
      Agrees σ' phase' borrows' facts' wrote' ∧
      step (during names.sizes active p names.mutexes holds
          (record task m guard phase borrows facts wrote :: out)) e =
        some (during names.sizes active (p.after task a) names.mutexes holds
          (record task m guard phase' borrows' facts' wrote' :: out))) ∧
    (admits names m σ a = false →
      step (during names.sizes active p names.mutexes holds
          (record task m guard phase borrows facts wrote :: out)) e = none) := by
  have act := acts_act (sizes := names.sizes) (L := names.mutexes) (held := holds)
    (guards := (record task m guard phase borrows facts wrote :: out)) acts
  have sat := during_guardSat (sizes := names.sizes) (active := active) (p := p)
    (L := names.mutexes) (held := holds)
    (record task m guard phase borrows facts wrote) out
  have keep := kept_guards under.older
  have msat := during_mutexSat (active := active) (p := p) (held := holds)
    (guards := (record task m guard phase borrows facts wrote :: out)) w declared
  have only := fun r => guards_one w.mutexes (r' := r) declared
  have prot : ∀ r, 1 ≤ r → r ≤ names.payloads →
      ((during names.sizes active p names.mutexes holds
        (record task m guard phase borrows facts wrote :: out)).protectorOf (cell names.sizes r) =
          some m ↔ r = r₀) := by
    intro r low high
    rw [during_protector w low high, ← only r]
    constructor
    · intro h
      obtain ⟨x, found, same⟩ := Option.map_eq_some_iff.mp h
      have there := List.mem_of_find?_eq_some found
      have payload : x.2 = r := by simpa using List.find?_some found
      cases x; cases same; cases payload; exact there
    · intro h; rw [find_snd w.single h]; rfl
  have cover := fun r => protects_cell (sizes := names.sizes) (p := p)
    (held := holds) (e := (m, r₀)) (r := r)
  simp only [record] at act sat msat prot ⊢
  obtain ⟨hphase, hwrote, hclean, hborrows, hbelow, hdistinct, hminted, hdenoted, hnamed⟩ :=
    agrees
  subst hwrote
  -- What a write, borrow, drop or assertion does to the reading of the region.
  have spoiled : phase = if σ.spoil.region.isSome then .opened else .closed := by
    cases hr : σ.region <;> simp [Section.spoil, hr, hphase]
  have unread : σ.spoil.region ≠ some false → σ.wrote = false := by
    intro h; apply hclean
    intro hr; simp [Section.spoil, hr] at h
  -- Both closes end the same facts.
  have shut : Agrees σ.shut .closed borrows (if σ.wrote then [] else facts) false := by
    refine ⟨by simp [Section.shut], rfl, fun _ => rfl, hborrows, hbelow, hdistinct, ?_, ?_,
      hnamed⟩
    · intro id h; cases hw : σ.wrote <;> simp [hw] at h; exact hminted id h
    · intro f entry h
      cases hw : σ.wrote <;> simp [Section.shut, hw]
      exact hdenoted f entry h
  cases a with
  | openRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨.opened, borrows, facts, σ.wrote, ⟨by simp, rfl, fun _ => hw, hborrows,
        hbelow, hdistinct, hminted, hdenoted, hnamed⟩, ?_⟩, by simp [admits, hr]⟩
      simp only [step, canOpen, act, sat]
      simp [hphase, hr, openEffect]
      simp [during, keep, Past.after]
    | some b =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp only [step, canOpen, sat]
      simp [hphase, hr]
  | closeRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp only [step, canClose, sat]
      simp [hphase, hr]
    | some b =>
      refine ⟨fun _ => ⟨_, _, _, _, shut, ?_⟩, by simp [admits, hr]⟩
      simp only [step, canClose, act, sat, msat]
      simp [mutexRecord, hphase, hr, closeEffect]
      simp [during, keep, Past.after]
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered
    · rename_i hr
      cases lowered
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨_, _, _, _, shut, ?_⟩, by simp [admits]⟩
      simp only [step, canCloseUnwritten, act, sat]
      simp [hphase, hr, hw, closeEffect]
      simp [during, keep, Past.after]
    · cases lowered
  | touch r kind =>
    have pos : ∀ (low : 1 ≤ r) (high : r ≤ names.payloads), 0 < extent names.sizes r :=
      fun low high => cell_positive w.sized low (Nat.le_trans high w.fits)
    cases kind with
    | read =>
      obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      obtain ⟨rfl, low, high⟩ := resolved found
      have hp := prot r low high
      have hv := pos low high
      by_cases h : r = r₀
      · subst h
        refine ⟨fun _ => ⟨phase, borrows, facts, σ.wrote, ⟨hphase, rfl, hclean, hborrows,
          hbelow, hdistinct, hminted, hdenoted, hnamed⟩, ?_⟩, by simp [admits, only]⟩
        simp only [step, canAccessGuarded, act, sat, msat]
        simp [hp, cover, accessEffect]
        simp [during, cell, Footprint.valid, hv, keep, Past.after]
      · refine ⟨by simp [admits, only, h], fun _ => ?_⟩
        simp only [step, canAccessGuarded, sat]
        simp [hp, h]
    | write =>
      obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      obtain ⟨rfl, low, high⟩ := resolved found
      have hp := prot r low high
      have hv := pos low high
      by_cases h : r = r₀
      · subst h
        cases hr : σ.region with
        | none =>
          refine ⟨by simp [admits, hr], fun _ => ?_⟩
          simp only [step, canAccessGuarded, sat]
          simp [hphase, hr]
        | some b =>
          refine ⟨fun _ => ⟨phase, borrows, [], true, ⟨spoiled, rfl,
            by simp [Section.spoil, hr], hborrows, hbelow, hdistinct, by simp, by simp,
            hnamed⟩, ?_⟩, by simp [admits, only, hr]⟩
          simp only [step, canAccessGuarded, act, sat, msat]
          simp only [hp, cover]
          simp [accessEffect, hphase, hr]
          simp [during, cell, Footprint.valid, hv, keep, Past.after]
      · refine ⟨by simp [admits, only, h], fun _ => ?_⟩
        simp only [step, canAccessGuarded, sat]
        simp [hp, h]
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      obtain ⟨rfl, _, _⟩ := resolved found
      by_cases h : r = r₀
      · refine ⟨fun _ => ⟨phase, σ.nextBorrow :: borrows, facts, σ.wrote, ⟨spoiled, rfl,
          unread, by simp [hborrows], ?_, ?_, hminted, hdenoted, hnamed⟩, ?_⟩,
          by simp [admits, only, h]⟩
        · intro entry h
          rcases List.mem_cons.mp h with rfl | h
          · exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (hbelow entry h)
        · refine List.nodup_cons.mpr ⟨fun h => ?_, hdistinct⟩
          obtain ⟨entry, there, same⟩ := List.mem_map.mp h
          exact absurd same (Nat.ne_of_lt (hbelow entry there))
        · simp only [step, canBorrow, act, sat, msat]
          simp [cover, borrowEffect, h]
          simp [during, keep, Past.after]
      · refine ⟨by simp [admits, only, h], fun _ => ?_⟩
        simp only [step, canBorrow, sat, msat]
        simp [cover, h]
  | drop x =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    have there := List.mem_of_find?_eq_some found
    refine ⟨fun _ => ⟨phase, borrows.erase entry.2, facts, σ.wrote, ⟨spoiled, rfl, unread, ?_,
      fun e h => hbelow e (List.mem_of_mem_erase h), ?_, hminted, hdenoted, hnamed⟩, ?_⟩,
      by simp [admits]⟩
    · rw [hborrows]; exact erase_live there hdistinct
    · rw [← erase_live there hdistinct]; exact hdistinct.erase _
    · have keep := kept_borrows fun g h => under.apart g h entry there
      simp [step, act, endBorrowEffect]
      simp [during, keep, Past.after]
  | assertFact f =>
    obtain ⟨entry, found, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same
    case isFalse => cases same
    cases same
    by_cases h : entry.about = r₀
    · refine ⟨fun _ => ⟨phase, borrows, σ.nextFact :: facts, σ.wrote, ⟨spoiled, rfl, unread,
        hborrows, hbelow, hdistinct, ?_, ?_, ?_⟩, ?_⟩, by simp [admits, found, only, h]⟩
      · intro id h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (hminted id h)
      · intro f' entry' h
        have named := (denotes_mem found).2
        simp only [denotes_cons] at h ⊢
        by_cases same : entry.name = f'
        · rw [ite_eq_left same] at h
          cases h
          simp [← same, named]
        · rw [ite_eq_right same] at h
          have old := hnamed entry' (denotes_mem h).1
          have apart : f' ≠ f := fun h => same (named.trans h.symm)
          simp [Nat.ne_of_lt old, apart, hdenoted f' entry' h]
      · intro e h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (hnamed e h)
      · simp only [step, canBorrow, act, sat, msat]
        simp [cover, assertFactEffect, h]
        simp [during, keep, Past.after]
    · refine ⟨by simp [admits, found, only, h], fun _ => ?_⟩
      simp only [step, canBorrow, sat, msat]
      simp [cover, h]
  | useFact f =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    have means := hdenoted f entry found
    have around := under.relies f entry found
    by_cases h : f ∈ σ.established ∨ f ∈ σ.enclosing
    · refine ⟨fun _ => ⟨phase, borrows, facts, σ.wrote, ⟨hphase, rfl, hclean, hborrows,
        hbelow, hdistinct, hminted, hdenoted, hnamed⟩, ?_⟩, fun no => ?_⟩
      case refine_2 => simp only [admits, Bool.or_eq_false_iff] at no; simp_all
      have live : entry.current ∈ facts ∨ ∃ g ∈ out, g.holder = task ∧ entry.current ∈ g.facts :=
        h.imp means.mpr fun h => by
          obtain ⟨g, there, carries⟩ := around.mpr h
          exact ⟨g, there, under.holders g there, carries⟩
      have can : canUseFact (during names.sizes active p names.mutexes holds
          (⟨guard, m, task, phase, borrows, facts, σ.wrote⟩ :: out)) task entry.current =
            true := by
        simp only [canUseFact, act]
        simpa [during] using live
      simp [step, can, Past.after]
    · refine ⟨fun yes => absurd (by simpa [admits] using yes) h, fun _ => ?_⟩
      have dead : ¬(entry.current ∈ facts ∨
          ∃ g ∈ out, g.holder = task ∧ entry.current ∈ g.facts) := fun h' =>
        h (h'.imp means.mp fun ⟨g, there, _, carries⟩ => around.mp ⟨g, there, carries⟩)
      have cannot : canUseFact (during names.sizes active p names.mutexes holds
          (⟨guard, m, task, phase, borrows, facts, σ.wrote⟩ :: out)) task entry.current =
            false := by
        rw [Bool.eq_false_iff]
        intro h'
        simp only [canUseFact, act] at h'
        exact dead (by simpa [during] using h')
      simp [step, cannot]
  | wait x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    rename_i known
    exact ⟨fun _ => ⟨phase, borrows, facts, σ.wrote, ⟨spoiled, rfl, unread, hborrows, hbelow,
      hdistinct, hminted, hdenoted, hnamed⟩, wait_step w acts standing known _⟩,
      by simp [admits]⟩
  | waitWith x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact ⟨by simp [admits], fun _ => rfl⟩

private theorem act_advance {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    {σ σ' : Section} {a : Act} {e : Event} (ranks : RankMap) (s : State)
    (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    advance ranks s e = step s e := by
  cases a with
  | openRegion | closeRegion => cases lowered; rfl
  | closeUnchanged | wait x | waitWith x =>
    simp only [lowerAct] at lowered; split at lowered <;> cases lowered; rfl
  | touch r kind =>
    cases kind <;> (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; rfl)
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; rfl
  | assertFact f =>
    obtain ⟨_, _, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    rfl
  | drop x | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; rfl

/-- What some accepted statements do to the names: a fact name denotes what it
did, or an identity minted since, about a payload that no mutex of `busy`
guards. -/
structure Since (L : Guarding) (busy : List MutexId) (σ τ : Section) : Prop where
  guard : σ.nextGuard ≤ τ.nextGuard
  borrow : σ.nextBorrow ≤ τ.nextBorrow
  fact : σ.nextFact ≤ τ.nextFact
  names : ∀ f new, denotes τ.facts f = some new → ∃ old, denotes σ.facts f = some old ∧
    old.about = new.about ∧
      (new = old ∨ (σ.nextFact ≤ new.current ∧ ∀ h ∈ busy, (h, new.about) ∉ L))

private theorem Since.trans {L : Guarding} {busy : List MutexId} {a b c : Section}
    (h : Since L busy a b) (h' : Since L busy b c) : Since L busy a c := by
  refine ⟨Nat.le_trans h.guard h'.guard, Nat.le_trans h.borrow h'.borrow,
    Nat.le_trans h.fact h'.fact, fun f new found => ?_⟩
  obtain ⟨mid, foundMid, about, how⟩ := h'.names f new found
  obtain ⟨old, foundOld, about', how'⟩ := h.names f mid foundMid
  refine ⟨old, foundOld, about'.trans about, ?_⟩
  rcases how with rfl | ⟨later, away⟩
  · exact how'
  · exact .inr ⟨Nat.le_trans h.fact later, away⟩

/-- Which names denote a fact of `P` does not change, where a mutex of `busy`
guards what they are about. -/
private theorem Since.denoted {L : Guarding} {busy : List MutexId} {σ τ : Section}
    (since : Since L busy σ τ) {P : FactId → Prop} {E : List Nat}
    (old : ∀ id, P id → id < σ.nextFact)
    (guarded : ∀ f ∈ E, ∀ entry, denotes σ.facts f = some entry →
      ∃ h ∈ busy, (h, entry.about) ∈ L)
    (was : ∀ f entry, denotes σ.facts f = some entry → (P entry.current ↔ f ∈ E)) :
    ∀ f entry, denotes τ.facts f = some entry → (P entry.current ↔ f ∈ E) := by
  intro f new found
  obtain ⟨before, foundBefore, about, how⟩ := since.names f new found
  rcases how with rfl | ⟨later, away⟩
  · exact was f _ foundBefore
  · refine ⟨fun h => absurd (old _ h) (Nat.not_lt.mpr later), fun h => ?_⟩
    obtain ⟨x, there, guards⟩ := guarded f h before foundBefore
    exact absurd (about ▸ guards) (away x there)

/-- A statement that mints nothing changes nothing for the enclosing sections. -/
private theorem Under.same {names : Names} {held : List MutexId} {m : MutexId}
    {guard : GuardId} {task : TaskId} {σ σ' : Section} {out : List GuardRecord}
    (u : Under names held m guard task σ out) (live : ∀ entry ∈ σ'.live, entry ∈ σ.live)
    (established : ∀ f ∈ σ'.established, f ∈ σ.established)
    (enclosing : σ'.enclosing = σ.enclosing) (facts : σ'.facts = σ.facts)
    (nextGuard : σ'.nextGuard = σ.nextGuard) (nextBorrow : σ'.nextBorrow = σ.nextBorrow)
    (nextFact : σ'.nextFact = σ.nextFact) :
    Under names held m guard task σ' out ∧ Since names.mutexes held σ σ' := by
  constructor
  · exact ⟨u.free, u.mutexes, u.holders, u.older, nextGuard ▸ u.own, nextBorrow ▸ u.borrows,
      fun g h entry there => u.apart g h entry (live entry there), nextFact ▸ u.minted,
      by rw [facts, enclosing]; exact u.relies,
      fun f h => by rw [facts]; exact u.mine f (established f h),
      by rw [facts, enclosing]; exact u.theirs⟩
  · exact ⟨Nat.le_of_eq nextGuard.symm, Nat.le_of_eq nextBorrow.symm,
      Nat.le_of_eq nextFact.symm, fun f new found => ⟨new, facts ▸ found, rfl, .inl rfl⟩⟩

private theorem guarded_once {L : Guarding} (distinct : (L.map Prod.snd).Nodup)
    {m h : MutexId} {r : ResourceId} (one : (m, r) ∈ L) (two : (h, r) ∈ L) : h = m := by
  have a := find_snd distinct one
  have b := find_snd distinct two
  simp only at a b
  exact (Prod.mk.inj (Option.some.inj (b.symm.trans a))).1

private theorem act_under {names : Names}
    (w : Wired names.sizes names.ranks names.payloads names.mutexes) {m : MutexId}
    {held : List MutexId} {out : List GuardRecord} {task : TaskId} {guard : GuardId}
    {σ σ' : Section} (u : Under names held m guard task σ out) {a : Act} {e : Event}
    (lowered : lowerAct names task m guard σ a = some (σ', e))
    (admitted : admits names m σ a = true) :
    Under names held m guard task σ' out ∧ Since names.mutexes held σ σ' := by
  cases a with
  | openRegion => cases lowered; exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl
  | closeRegion =>
    cases lowered
    refine u.same (fun _ h => h) (fun _ h => ?_) rfl rfl rfl rfl rfl
    cases hw : σ.wrote <;> simp [Section.shut, hw] at h
    exact h
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    refine u.same (fun _ h => h) (fun _ h => ?_) rfl rfl rfl rfl rfl
    cases hw : σ.wrote <;> simp [Section.shut, hw] at h
    exact h
  | wait x | waitWith x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl
  | touch r kind =>
    cases kind <;>
      (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
       cases same
       exact u.same (fun _ h => h) (fun _ h => by simp_all) rfl rfl rfl rfl rfl)
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl
  | drop x =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact u.same (fun _ h => List.mem_of_mem_erase h) (fun _ h => h) rfl rfl rfl rfl rfl
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      refine ⟨⟨u.free, u.mutexes, u.holders, u.older, u.own,
        fun g h b there => Nat.lt_succ_of_lt (u.borrows g h b there), fun g h entry there => ?_,
        u.minted, u.relies, u.mine, u.theirs⟩,
        ⟨Nat.le_refl _, Nat.le_succ _, Nat.le_refl _, fun f new found =>
          ⟨new, found, rfl, .inl rfl⟩⟩⟩
      rcases List.mem_cons.mp there with rfl | there
      · exact fun h' => Nat.lt_irrefl _ (u.borrows g h _ h')
      · exact u.apart g h entry there
  | assertFact f =>
    obtain ⟨entry, found, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    have here : (m, entry.about) ∈ names.mutexes := by simpa [admits, found] using admitted
    have named := (denotes_mem found).2
    have away : ∀ h ∈ held, (h, entry.about) ∉ names.mutexes := fun h there taken =>
      u.free (guarded_once w.single here taken ▸ there)
    have foreign : f ∉ σ.enclosing := fun h => by
      obtain ⟨x, there, taken⟩ := u.theirs f h entry found
      exact away x there taken
    refine ⟨⟨u.free, u.mutexes, u.holders, u.older, u.own, u.borrows, u.apart,
      fun g h id there => Nat.lt_succ_of_lt (u.minted g h id there), ?_, ?_, ?_⟩,
      ⟨Nat.le_refl _, Nat.le_refl _, Nat.le_succ _, ?_⟩⟩
    all_goals simp only [denotes_cons, named]
    · intro f' new h
      split at h
      · rename_i same
        cases h; subst same
        refine ⟨fun ⟨g, there, carries⟩ => ?_, fun h => absurd h foreign⟩
        exact absurd (u.minted g there _ carries) (Nat.lt_irrefl _)
      · exact u.relies f' new h
    · intro f' there new h
      split at h
      · cases h; exact here
      · rename_i apart
        exact u.mine f' ((List.mem_cons.mp there).resolve_left (Ne.symm apart)) new h
    · intro f' there new h
      split at h
      · rename_i same
        exact absurd (same ▸ there) foreign
      · exact u.theirs f' there new h
    · intro f' new h
      split at h
      · rename_i same
        cases h; subst same
        exact ⟨entry, found, rfl, .inr ⟨Nat.le_refl _, away⟩⟩
      · exact ⟨new, h, rfl, .inl rfl⟩

/-! ## A section, and the sections nested in it -/

/-- The parts of the history no section changes. -/
structure Past.Same (p p' : Past) : Prop where
  terminal : p'.terminal = p.terminal
  parents : p'.parents = p.parents
  mutexes : p'.mutexes = p.mutexes
  destroyed : p'.destroyed = p.destroyed

private theorem Past.Same.trans {a b c : Past} (h : Past.Same a b) (h' : Past.Same b c) :
    Past.Same a c :=
  ⟨h'.terminal.trans h.terminal, h'.parents.trans h.parents, h'.mutexes.trans h.mutexes,
    h'.destroyed.trans h.destroyed⟩

private theorem Waits.announce {L : Guarding} {waiting : List (TaskId × MutexId)} {p : Past}
    (h : Waits L waiting p) (task : TaskId) {m : MutexId} (known : m ∈ L.map Prod.fst) :
    Waits L ((task, m) :: waiting) (p.announce task m) := by
  refine ⟨fun t x => ?_, List.forall_mem_cons.mpr ⟨known, h.known⟩⟩
  by_cases same : x = m <;> simp [Past.announce, same, h.who]

/-- A plain statement keeps the waiters and the announcements in step. -/
private theorem act_waits {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    {σ σ' : Section} {a : Act} {e : Event} {p : Past}
    (lowered : lowerAct names task m guard σ a = some (σ', e))
    (waits : Waits names.mutexes σ.waiting p) :
    Waits names.mutexes σ'.waiting (p.after task a) := by
  cases a with
  | openRegion | closeRegion => cases lowered; exact waits
  | wait x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    rename_i known
    exact waits.announce task known
  | closeUnchanged | waitWith x =>
    simp only [lowerAct] at lowered; split at lowered <;> cases lowered; exact waits
  | touch r kind =>
    cases kind <;>
      (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; exact waits)
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; exact waits
  | assertFact f =>
    obtain ⟨_, _, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    exact waits
  | drop x | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; exact waits

private theorem after_history (p : Past) (task : TaskId) (a : Act) :
    Past.Same p (p.after task a) ∧ (p.after task a).minted = p.minted := by
  cases a <;> exact ⟨⟨rfl, rfl, rfl, rfl⟩, rfl⟩

/-- `task` acquires `m`: it observes every release so far, and waits no longer. -/
def Past.lock (p : Past) (task : TaskId) (m : MutexId) (guard : GuardId) : Past :=
  { p with minted := guard :: p.minted
           observed := fun x => if x = m then
             (p.released x).map (fun t => (task, t)) ++ p.observed x else p.observed x
           waiters := fun x => if x = m then (p.waiters x).filter (· != task) else p.waiters x }

private theorem Waits.lock {L : Guarding} {waiting : List (TaskId × MutexId)} {p : Past}
    (h : Waits L waiting p) (task : TaskId) (m : MutexId) (guard : GuardId) :
    Waits L (acquired waiting task m) (p.lock task m guard) := by
  refine ⟨fun t x => ?_, fun e there => h.known e (List.mem_filter.mp there).1⟩
  by_cases same : x = m <;> simp [Past.lock, acquired, same, h.who]

def Past.release (p : Past) (task : TaskId) (m : MutexId) : Past :=
  { p with released := fun x => if x = m then task :: p.released x else p.released x }

/-- Inside a section: its own guard record, the ones around it, and the held
mutexes agree with what the lowering knows. -/
structure Inside (names : Names) (active : List TaskId) (p : Past) (task : TaskId)
    (held : List MutexId) (m : MutexId) (guard : GuardId) (σ : Section)
    (out : List GuardRecord) (holds : Held) (phase : Phase) (borrows : List BorrowId)
    (facts : List FactId) (wrote : Bool) : Prop where
  acts : Acts active p task
  agrees : Agrees σ phase borrows facts wrote
  under : Under names held m guard task σ out
  minted : ∀ g ∈ p.minted, g < σ.nextGuard
  standing : p.destroyed = []
  free : ∀ x, x ∉ m :: held → holds x = none
  recent : ∀ x g, holds x = some g → g < σ.nextGuard
  waits : Waits names.mutexes σ.waiting p

/-- The statements from `σ` to `τ` run exactly when they are accepted, and leave
the sections around them as they were. -/
def Runs (names : Names) (active : List TaskId) (task : TaskId) (held : List MutexId)
    (m : MutexId) (guard : GuardId) (out : List GuardRecord) (holds : Held) (σ τ : Section)
    (p : Past) (phase : Phase) (borrows : List BorrowId) (facts : List FactId) (wrote : Bool)
    (events : List Event) (ok : Bool) : Prop :=
  (ok = true → ∃ p' phase' borrows' facts' wrote', Past.Same p p' ∧
    Inside names active p' task held m guard τ out holds phase' borrows' facts' wrote' ∧
    Since names.mutexes held σ τ ∧
    go names.ranks (during names.sizes active p names.mutexes holds
        (record task m guard phase borrows facts wrote :: out)) events =
      some (during names.sizes active p' names.mutexes holds
        (record task m guard phase' borrows' facts' wrote' :: out))) ∧
  (ok = false → go names.ranks (during names.sizes active p names.mutexes holds
    (record task m guard phase borrows facts wrote :: out)) events = none)

private theorem lock_step {sizes : List Nat} {ranks : RankMap} {k : Nat} {L : Guarding}
    (w : Wired sizes ranks k L) {active : List TaskId} {p : Past} {task : TaskId}
    (acts : Acts active p task) {m : MutexId} {r₀ : ResourceId} (declared : (m, r₀) ∈ L)
    {guard : GuardId} (fresh : guard ∉ p.minted) (standing : p.destroyed = []) {holds : Held}
    (free : holds m = none) (out : List GuardRecord) :
    step (during sizes active p L holds out) (.lock task m guard) =
      some (during sizes active (p.lock task m guard) L (holds.set m (some guard))
        (record task m guard .closed [] [] false :: out)) := by
  have act := acts_act (sizes := sizes) (L := L) (held := holds) (guards := out) acts
  have msat := during_mutexSat (active := active) (p := p) (held := holds) (guards := out)
    w declared
  have can : canLock (during sizes active p L holds out) task m guard = true := by
    simp only [canLock, act, msat]
    simp [during, fresh, standing, mutexRecord, free]
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.lock task m guard)
    (held := holds) (held' := holds.set m (some guard)) (L := L)
    (f := fun r => if r.id == m then
      { r with holder := some guard, waiters := r.waiters.filter (· != task)
               observed := (r.releasedBy.map (fun x => (task, x))) ++ r.observed }
      else r) (by
    intro e _
    by_cases h : e.1 = m
    · simp [mutexRecord, Held.set, h, Past.lock]
    · simp [mutexRecord, Held.set, h, Past.lock])
  simp only [step, can, ite_true, lockEffect]
  simp only [during, moved]
  rfl

private theorem release_step {sizes : List Nat} {ranks : RankMap} {L : Guarding}
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {m : MutexId} {guard : GuardId} {holds : Held} (free : holds m = none)
    (others : ∀ x, holds x ≠ some guard) {out : List GuardRecord}
    (older : ∀ g ∈ out, g.id < guard) (facts : List FactId) (wrote raises : Bool) :
    advance ranks (during sizes active p L (holds.set m (some guard))
        (record task m guard .closed [] facts wrote :: out)) (leaving task guard raises) =
      some (during sizes active (p.release task m) L holds out) := by
  have can : canRelease (during sizes active p L (holds.set m (some guard))
      (record task m guard .closed [] facts wrote :: out)) task guard = true := by
    have act := acts_act (sizes := sizes) (L := L) (held := holds.set m (some guard))
      (guards := record task m guard .closed [] facts wrote :: out) acts
    have sat := during_guardSat (sizes := sizes) (active := active) (p := p) (L := L)
      (held := holds.set m (some guard)) (record task m guard .closed [] facts wrote) out
    simp only [record] at sat act ⊢
    simp only [canRelease, act, sat]
    simp
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.release task m)
    (held := holds.set m (some guard)) (held' := holds) (L := L)
    (f := fun r => if r.holder == some guard then
      { r with holder := none, releasedBy := task :: r.releasedBy } else r) (by
    intro e _
    by_cases h : e.1 = m
    · simp [mutexRecord, Held.set, h, Past.release, free]
    · simp [mutexRecord, Held.set, h, Past.release, others])
  have rest : out.filter (fun r => r.id != guard) = out :=
    List.filter_eq_self.mpr fun g h => by simpa using Nat.ne_of_lt (older g h)
  cases raises <;>
    (simp only [leaving, advance, step, can, ite_true, releaseEffect, Bool.false_eq_true,
       ite_false]
     simp only [during, moved]
     simp [record, rest, Past.release])

private theorem unsettled_step {sizes : List Nat} {ranks : RankMap} {L : Guarding}
    {active : List TaskId} {p : Past} {task : TaskId} {m : MutexId} {guard : GuardId}
    {holds : Held} {out : List GuardRecord} {σ : Section} {phase : Phase}
    {borrows : List BorrowId} {facts : List FactId} {wrote : Bool}
    (agrees : Agrees σ phase borrows facts wrote) (unsettled : σ.settled = false)
    (raises : Bool) :
    advance ranks (during sizes active p L holds
      (record task m guard phase borrows facts wrote :: out)) (leaving task guard raises) =
        none := by
  have cannot : canRelease (during sizes active p L holds
      (record task m guard phase borrows facts wrote :: out)) task guard = false := by
    have sat := during_guardSat (sizes := sizes) (active := active) (p := p) (L := L)
      (held := holds) (record task m guard phase borrows facts wrote) out
    have hp := agrees.phase
    have hb := agrees.borrows
    simp only [record] at sat ⊢
    simp only [canRelease, hp, hb]
    cases hr : σ.region <;> cases hl : σ.live <;> simp_all [Section.settled]
  cases raises <;> simp [leaving, advance, step, cannot]

private theorem settled_closed {σ : Section} {phase : Phase} {borrows : List BorrowId}
    {facts : List FactId} {wrote : Bool} (agrees : Agrees σ phase borrows facts wrote)
    (settled : σ.settled = true) : phase = .closed ∧ borrows = [] := by
  have hp := agrees.phase
  have hb := agrees.borrows
  cases hr : σ.region <;> cases hl : σ.live <;> simp_all [Section.settled]

/-- A whole section, from the state before its lock to the state after its exit,
given what its body does. -/
private theorem section_run {names : Names}
    (w : Wired names.sizes names.ranks names.payloads names.mutexes) {active : List TaskId}
    {p : Past} {task : TaskId} (acts : Acts active p task) {held : List MutexId}
    {m : MutexId} {r₀ : ResourceId} (declared : (m, r₀) ∈ names.mutexes) {guard : GuardId}
    (fresh : guard ∉ p.minted) (standing : p.destroyed = []) {holds : Held}
    (free : holds m = none) (others : ∀ x, holds x ≠ some guard) {out : List GuardRecord}
    (older : ∀ g ∈ out, g.id < guard)
    (rule : (names.ranks.isEmpty || rankAdmits names.ranks
      (during names.sizes active p names.mutexes holds out) task m) = true)
    {σ τ : Section} {events : List Event} {ok : Bool} (raises : Bool)
    (body : Runs names active task held m guard out (holds.set m (some guard)) σ τ
      (p.lock task m guard) .closed [] [] false events ok) :
    ((ok && τ.settled) = true → ∃ p' phase' borrows' facts' wrote',
      Past.Same p (p'.release task m) ∧
      Inside names active p' task held m guard τ out (holds.set m (some guard)) phase' borrows'
        facts' wrote' ∧
      Since names.mutexes held σ τ ∧
      go names.ranks (during names.sizes active p names.mutexes holds out)
          (.lock task m guard :: events ++ [leaving task guard raises]) =
        some (during names.sizes active (p'.release task m) names.mutexes holds out)) ∧
    ((ok && τ.settled) = false →
      go names.ranks (during names.sizes active p names.mutexes holds out)
        (.lock task m guard :: events ++ [leaving task guard raises]) = none) := by
  have locked := lock_step w acts declared fresh standing free out
  have entered : advance names.ranks (during names.sizes active p names.mutexes holds out)
      (.lock task m guard) = step (during names.sizes active p names.mutexes holds out)
        (.lock task m guard) := by simp only [advance, rule, ite_true]
  rw [List.cons_append, run_cons, entered, locked, Option.bind_some, go_append]
  obtain ⟨good, bad⟩ := body
  cases ok with
  | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
  | true =>
    obtain ⟨p', phase, borrows, facts, wrote, same, inside, since, ran⟩ := good rfl
    rw [ran, Option.bind_some, run_cons]
    refine ⟨fun h => ?_, fun h => ?_⟩
    · obtain ⟨rfl, rfl⟩ := settled_closed inside.agrees (by simpa using h)
      refine ⟨p', _, _, _, _, ⟨same.terminal, same.parents, same.mutexes, same.destroyed⟩,
        inside, since, ?_⟩
      rw [release_step inside.acts free others older]; rfl
    · rw [unsettled_step inside.agrees (by simpa using h)]; rfl

private theorem ordered_fresh {ranks : RankMap} {held : List MutexId} {m : MutexId}
    (rule : ordered ranks held m = true) : m ∉ held := by
  intro there
  simp only [ordered] at rule
  cases h : rankOf ranks m with
  | none => simp [h] at rule
  | some r =>
    rw [h] at rule
    have := List.all_eq_true.mp rule m there
    simp [h] at this

/-- The rank rule of the checker reads the held mutexes, which are the ones the
lowering has open. -/
private theorem ordered_admits {sizes : List Nat} {active : List TaskId} {p : Past}
    {L : Guarding} {holds : Held} {guards : List GuardRecord} {task : TaskId}
    (holders : ∀ g ∈ guards, g.holder = task) (ranks : RankMap) (m : MutexId) :
    rankAdmits ranks (during sizes active p L holds guards) task m =
      ordered ranks (guards.map GuardRecord.mutex) m := by
  have all : heldMutexes (during sizes active p L holds guards) task =
      guards.map GuardRecord.mutex := by
    simp only [heldMutexes, during]
    rw [List.filter_eq_self.mpr fun g h => by simpa using holders g h]
  simp only [rankAdmits, ordered, all]
  rfl

mutual
private theorem line_run {names : Names}
    (w : Wired names.sizes names.ranks names.payloads names.mutexes) {active : List TaskId}
    {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {r₀ : ResourceId} {guard : GuardId}
      {out : List GuardRecord} {holds : Held} {σ τ : Section} {p : Past} {phase : Phase}
      {borrows : List BorrowId} {facts : List FactId} {wrote : Bool} {events : List Event}
      {ok : Bool}, (m, r₀) ∈ names.mutexes →
      Inside names active p task held m guard σ out holds phase borrows facts wrote →
      lowerLine names task held m guard σ line = some (τ, events, ok) →
      Runs names active task held m guard out holds σ τ p phase borrows facts wrote events ok := by
  match line with
  | .act a =>
    intro held m r₀ guard out holds σ τ p phase borrows facts wrote events ok declared inside
      lowered
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨good, bad⟩ := act_step (p := p) (holds := holds) w declared inside.acts
      inside.standing inside.agrees inside.under one
    simp only [Runs, run_cons, act_advance _ _ one]
    refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
    obtain ⟨phase', borrows', facts', wrote', agrees, stepped⟩ := good h
    obtain ⟨under, since⟩ := act_under w inside.under one h
    obtain ⟨same, minted⟩ := after_history p task a
    exact ⟨p.after task a, phase', borrows', facts', wrote', same,
      ⟨⟨inside.acts.1, same.terminal ▸ inside.acts.2⟩, agrees, under,
        fun g h => Nat.lt_of_lt_of_le (inside.minted g (minted ▸ h)) since.guard,
        same.destroyed.trans inside.standing, inside.free,
        fun x g h => Nat.lt_of_lt_of_le (inside.recent x g h) since.guard,
        act_waits one inside.waits⟩,
      since, by rw [stepped]; rfl⟩
  | .nested m' body raises =>
    intro held m r₀ guard out holds σ τ p phase borrows facts wrote events ok declared inside
      lowered
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      exact ⟨by simp, fun _ => rfl⟩
    rename_i ranked
    split at lowered
    case isFalse => cases lowered
    rename_i known
    obtain ⟨⟨m', r₁⟩, declared', rfl⟩ := List.mem_map.mp known
    split at lowered
    · cases lowered
    rename_i ρ inner okInner whole
    split at lowered
    · cases lowered
    cases lowered
    have agrees := inside.agrees
    have under := inside.under
    have holders : ∀ g ∈ record task m guard phase borrows facts wrote :: out,
        g.holder = task := by
      intro g h
      rcases List.mem_cons.mp h with rfl | h
      · rfl
      · exact under.holders g h
    have rule := ordered_admits (sizes := names.sizes) (active := active) (p := p)
      (L := names.mutexes) (holds := holds) holders names.ranks m'
    rw [List.map_cons, under.mutexes, show (record task m guard phase borrows facts
      wrote).mutex = m from rfl] at rule
    cases rises : ordered names.ranks (m :: held) m' with
    | false =>
      refine ⟨by simp, fun _ => ?_⟩
      have refused : advance names.ranks (during names.sizes active p names.mutexes holds
          (record task m guard phase borrows facts wrote :: out)) (.lock task m' σ.nextGuard) =
            none := by simp only [advance, rule, rises]; simp [ranked]
      rw [List.cons_append, run_cons, refused]; rfl
    | true =>
      have free' := ordered_fresh rises
      have older : ∀ g ∈ record task m guard phase borrows facts wrote :: out,
          g.id < σ.nextGuard := by
        intro g h
        rcases List.mem_cons.mp h with rfl | h
        · exact under.own
        · exact Nat.lt_trans (under.older g h) under.own
      have unheld := inside.free m' free'
      have others : ∀ x, holds x ≠ some σ.nextGuard := fun x h =>
        Nat.lt_irrefl _ (inside.recent x _ h)
      have entered : Inside names active (p.lock task m' σ.nextGuard) task (m :: held) m'
          σ.nextGuard (σ.enter task m') (record task m guard phase borrows facts wrote :: out)
          (holds.set m' (some σ.nextGuard)) .closed [] [] false := by
        refine ⟨inside.acts, ⟨by simp [Section.enter], rfl, fun _ => rfl, rfl,
          by simp [Section.enter], by simp [Section.enter], by simp, by simp [Section.enter],
          agrees.named⟩, ⟨free', ?_, holders, older, Nat.lt_succ_self _, ?_, ?_, ?_, ?_, ?_, ?_⟩,
          ?_, inside.standing, ?_, ?_, inside.waits.lock task m' σ.nextGuard⟩
        · rw [List.map_cons, under.mutexes]; rfl
        · intro g h b there
          rcases List.mem_cons.mp h with rfl | h
          · have there : b ∈ borrows := there
            rw [agrees.borrows] at there
            obtain ⟨entry, live, rfl⟩ := List.mem_map.mp there
            exact agrees.below entry live
          · exact under.borrows g h b there
        · intro g h entry there; cases there
        · intro g h id there
          rcases List.mem_cons.mp h with rfl | h
          · exact agrees.minted id there
          · exact under.minted g h id there
        · intro f entry found
          have one := agrees.denoted f entry found
          have two := under.relies f entry found
          simp only [Section.enter, List.mem_append, ← one, ← two]
          simp [record]
        · intro f h; cases h
        · intro f h entry found
          rcases List.mem_append.mp h with h | h
          · exact ⟨m, List.mem_cons_self, under.mine f h entry found⟩
          · obtain ⟨x, there, guards⟩ := under.theirs f h entry found
            exact ⟨x, List.mem_cons_of_mem _ there, guards⟩
        · intro g h
          rcases List.mem_cons.mp h with rfl | h
          · exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (inside.minted g h)
        · intro x h
          have apart : x ≠ m' := fun same => h (same ▸ List.mem_cons_self)
          simp only [Held.set, apart, ite_false]
          exact inside.free x fun there => h (List.mem_cons_of_mem _ there)
        · intro x g h
          simp only [Held.set] at h
          split at h
          · cases h; exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (inside.recent x g h)
      have fresh : σ.nextGuard ∉ p.minted := fun h => Nat.lt_irrefl _ (inside.minted _ h)
      obtain ⟨good, bad⟩ := section_run w inside.acts declared' fresh inside.standing unheld
        others older (by rw [rule, rises]; simp) raises (lines_run w body declared' entered whole)
      simp only [Bool.true_and]
      refine ⟨fun h => ?_, bad⟩
      obtain ⟨p', phase', borrows', facts', wrote', same, within, since, ran⟩ := good h
      have back : Since names.mutexes (m :: held) σ ρ :=
        ⟨Nat.le_trans (Nat.le_succ _) since.guard, since.borrow, since.fact, since.names⟩
      have grown : σ.nextGuard ≤ ρ.nextGuard := back.guard
      refine ⟨p'.release task m', phase, borrows, facts, wrote, same, ⟨?_, ?_, ?_, ?_, ?_,
        inside.free, fun x g h => Nat.lt_of_lt_of_le (inside.recent x g h) grown,
        ⟨within.waits.who, within.waits.known⟩⟩, ?_, ran⟩
      · exact ⟨inside.acts.1, by rw [same.terminal]; exact inside.acts.2⟩
      · refine ⟨?_, agrees.wrote, ?_, agrees.borrows,
          fun entry h => Nat.lt_of_lt_of_le (agrees.below entry h) back.borrow, agrees.distinct,
          fun id h => Nat.lt_of_lt_of_le (agrees.minted id h) back.fact,
          back.denoted agrees.minted (fun f h entry found =>
            ⟨m, List.mem_cons_self, under.mine f h entry found⟩) agrees.denoted,
          within.agrees.named⟩
        · rw [agrees.phase]
          cases hr : σ.region <;> simp [Section.resume, Section.spoil, hr]
        · intro h
          refine agrees.clean fun hr => h ?_
          simp [Section.resume, Section.spoil, hr]
      · refine ⟨under.free, under.mutexes, under.holders, under.older,
          Nat.lt_of_lt_of_le under.own grown,
          fun g h b there => Nat.lt_of_lt_of_le (under.borrows g h b there) back.borrow,
          under.apart,
          fun g h id there => Nat.lt_of_lt_of_le (under.minted g h id there) back.fact,
          back.denoted (P := fun id => ∃ g ∈ out, id ∈ g.facts)
            (fun id ⟨g, h, there⟩ => under.minted g h id there)
            (fun f h entry found => by
              obtain ⟨x, there, guards⟩ := under.theirs f h entry found
              exact ⟨x, List.mem_cons_of_mem _ there, guards⟩) under.relies, ?_, ?_⟩
        · intro f h entry found
          obtain ⟨old, foundOld, about, _⟩ := back.names f entry found
          exact about ▸ under.mine f h old foundOld
        · intro f h entry found
          obtain ⟨old, foundOld, about, _⟩ := back.names f entry found
          exact about ▸ under.theirs f h old foundOld
      · exact within.minted
      · rw [same.destroyed]; exact inside.standing
      · refine ⟨back.guard, back.borrow, back.fact, fun f new found => ?_⟩
        obtain ⟨old, foundOld, about, how⟩ := back.names f new found
        exact ⟨old, foundOld, about, how.imp_right fun h =>
          ⟨h.1, fun x there => h.2 x (List.mem_cons_of_mem _ there)⟩⟩
private theorem lines_run {names : Names}
    (w : Wired names.sizes names.ranks names.payloads names.mutexes) {active : List TaskId}
    {task : TaskId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {r₀ : ResourceId} {guard : GuardId}
      {out : List GuardRecord} {holds : Held} {σ τ : Section} {p : Past} {phase : Phase}
      {borrows : List BorrowId} {facts : List FactId} {wrote : Bool} {events : List Event}
      {ok : Bool}, (m, r₀) ∈ names.mutexes →
      Inside names active p task held m guard σ out holds phase borrows facts wrote →
      lowerLines names task held m guard σ body = some (τ, events, ok) →
      Runs names active task held m guard out holds σ τ p phase borrows facts wrote events ok := by
  match body with
  | [] =>
    intro held m r₀ guard out holds σ τ p phase borrows facts wrote events ok _ inside lowered
    simp only [lowerLines] at lowered
    cases lowered
    exact ⟨fun _ => ⟨p, phase, borrows, facts, wrote, ⟨rfl, rfl, rfl, rfl⟩, inside,
      ⟨Nat.le_refl _, Nat.le_refl _, Nat.le_refl _, fun f new found =>
        ⟨new, found, rfl, .inl rfl⟩⟩, rfl⟩, fun h => nomatch h⟩
  | line :: rest =>
    intro held m r₀ guard out holds σ τ p phase borrows facts wrote events ok declared inside
      lowered
    simp only [lowerLines] at lowered
    split at lowered
    · cases lowered
    rename_i σ' first ok₁ here
    split at lowered
    · cases lowered
    split at lowered
    · cases lowered
    rename_i final more ok₂ later
    cases lowered
    obtain ⟨good, bad⟩ := line_run w line declared inside here
    simp only [Runs, go_append]
    cases ok₁ with
    | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
    | true =>
      obtain ⟨p₁, phase₁, borrows₁, facts₁, wrote₁, same₁, inside₁, since₁, ran₁⟩ := good rfl
      obtain ⟨good', bad'⟩ := lines_run w rest declared inside₁ later
      rw [ran₁, Option.bind_some]
      refine ⟨fun h => ?_, fun h => bad' (by simpa using h)⟩
      obtain ⟨p₂, phase₂, borrows₂, facts₂, wrote₂, same₂, inside₂, since₂, ran₂⟩ :=
        good' (by simpa using h)
      exact ⟨p₂, phase₂, borrows₂, facts₂, wrote₂, same₁.trans same₂, inside₂,
        since₁.trans since₂, ran₂⟩
end

/-! ## Between critical sections -/

/-- Identities the lowering will hand out are fresh in the checker's history,
and the checker created exactly the declared mutexes. -/
structure Ahead (n : Scope) (p : Past) : Prop where
  guards : ∀ g ∈ p.minted, g < n.guard
  tasks : ∀ t ∈ p.terminal, t < n.task
  positive : 0 < n.task
  root : 0 ∉ p.terminal
  created : p.mutexes = n.mutexes.map Prod.fst
  standing : p.destroyed = []
  facts : ∀ entry ∈ n.facts, entry.current < n.fact
  waits : Waits n.mutexes n.waiting p

/-- A task's own statements declare nothing. -/
structure Keeps (n n' : Scope) : Prop where
  payloads : n'.payloads = n.payloads
  mutexes : n'.mutexes = n.mutexes
  task : n'.task = n.task

private theorem Keeps.trans {a b c : Scope} (h : Keeps a b) (h' : Keeps b c) : Keeps a c :=
  ⟨h'.payloads.trans h.payloads, h'.mutexes.trans h.mutexes, h'.task.trans h.task⟩

/-- The share sum over distinct holdings, all but one of them filtered out. -/
private theorem one_share {h : Nat → Holding} {q : Holding → Bool} {r : Nat} {l : List Nat}
    (distinct : l.Nodup) (here : r ∈ l) (others : ∀ a ∈ l, a ≠ r → q (h a) = false) :
    (((l.map h).filter q).map fun x => x.share).sum = if q (h r) then (h r).share else 0 := by
  induction l with
  | nil => cases here
  | cons a rest ih =>
    have parts := List.nodup_cons.mp distinct
    by_cases same : a = r
    · subst same
      have none : (rest.map h).filter q = [] := by
        rw [List.filter_eq_nil_iff]
        intro x hx
        obtain ⟨b, hb, rfl⟩ := List.mem_map.mp hx
        rw [others b (List.mem_cons_of_mem _ hb) fun e => parts.1 (e ▸ hb)]
        simp
      cases hq : q (h a) <;> simp [hq, none]
    · have there : r ∈ rest := (List.mem_cons.mp here).resolve_left (Ne.symm same)
      have := ih parts.2 there fun b hb => others b (List.mem_cons_of_mem _ hb)
      simp [others a List.mem_cons_self same, this]

private theorem owner_free {L : Guarding} {r : ResourceId}
    (free : (L.any fun e => e.2 == r) = false) :
    (L.find? fun e => e.2 == r) = none ∧ owner L r = .task 0 := by
  have : (L.find? fun e => e.2 == r) = none := by
    simpa [List.find?_eq_none, List.any_eq_false] using free
  exact ⟨this, by simp [owner, this]⟩

private theorem owner_guarded {L : Guarding} {r : ResourceId}
    (guarded : (L.any fun e => e.2 == r) = true) :
    ∃ m, (L.find? fun e => e.2 == r) = some (m, r) ∧ owner L r = .mutex m := by
  have some_ : (L.find? fun e => e.2 == r).isSome = true := by
    simpa [List.find?_isSome] using guarded
  obtain ⟨⟨m, r'⟩, found⟩ := Option.isSome_iff_exists.mp some_
  have : r' = r := by simpa using List.find?_some found
  subst this
  exact ⟨m, found, by simp [owner, found]⟩

/-- A statement without a guard reaches a payload exactly when the entry runs it
and no mutex guards the payload. -/
private theorem bare_step {sizes : List Nat} {ranks : RankMap} {k : Nat} {L : Guarding}
    (w : Wired sizes ranks k L)
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {r : ResourceId} (low : 1 ≤ r) (high : r ≤ k) (kind : AccessKind) :
    step (during sizes active p L idle []) (.access task (cell sizes r) kind none) =
      if (task == 0 && !(L.any fun e => e.2 == r)) then
        some (during sizes active p L idle []) else none := by
  have act := acts_act (sizes := sizes) (L := L) (held := idle) (guards := []) acts
  have prot := during_protector (active := active) (p := p) (held := idle) (guards := []) w
    low high
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  cases hg : L.any fun e => e.2 == r with
  | true =>
    obtain ⟨m, found, _⟩ := owner_guarded hg
    simp only [step, canAccessUnguarded, prot, found]
    simp
  | false =>
    obtain ⟨found, own⟩ := owner_free hg
    have share : (during sizes active p L idle []).taskShare task (cell sizes r) =
        if task = 0 then fullAccess else 0 := by
      have := one_share (h := holding sizes L) (r := r)
        (q := fun h => h.custodian == .task task && h.footprint.contains (cell sizes r))
        (ids_nodup sizes.length) (mem_ids.mpr ⟨low, Nat.le_trans high w.fits⟩)
        (fun a _ apart => by simp [holding, cell, Footprint.contains, apart])
      simp only [State.taskShare, during]
      rw [this]
      by_cases h : task = 0
      · simp [holding, own, h, cell, Footprint.contains]
      · simp [holding, own, h, Ne.symm h]
    simp only [step, canAccessUnguarded, act, prot, found, share]
    by_cases h : task = 0 <;> cases kind <;>
      simp [h, during, cell, Footprint.valid, pos, fullAccess]

/-- One item: it runs exactly when accepted, and returns to idle mutexes. The
task structure is untouched. -/
private theorem item_run {sizes : List Nat} {ranks : RankMap} {n : Scope}
    (w : Wired sizes ranks n.payloads n.mutexes) {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) {n' : Scope} (ahead : Ahead n p)
    {reach : Option ResourceId} {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem sizes ranks task reach n item = some (n', events, ok)) :
    Keeps n n' ∧
    (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
      go ranks (during sizes active p n.mutexes idle []) events =
        some (during sizes active p' n.mutexes idle [])) ∧
    (ok = false → go ranks (during sizes active p n.mutexes idle []) events = none) := by
  cases item with
  | bare r kind =>
    obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨rfl, low, high⟩ := resolved found
    have stepped : advance ranks (during sizes active p n.mutexes idle [])
        (.access task (cell (n.names sizes ranks reach).sizes r) kind none) = _ :=
      bare_step w acts low high kind
    refine ⟨⟨rfl, rfl, rfl⟩, fun h => ⟨p, ahead, rfl, rfl, ?_⟩, fun h => ?_⟩
    · simp only [Scope.guarded] at h
      rw [run_cons, stepped, h]; rfl
    · simp only [Scope.guarded] at h
      rw [run_cons, stepped, h]; rfl
  | useFact f =>
    obtain ⟨entry, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    refine ⟨⟨rfl, rfl, rfl⟩, by simp, fun _ => ?_⟩
    simp [go, advance, step, canUseFact, during]
  | wait m =>
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    rename_i known
    refine ⟨⟨rfl, rfl, rfl⟩, fun _ => ⟨p.announce task m, ⟨ahead.guards, ahead.tasks,
      ahead.positive, ahead.root, ahead.created, ahead.standing, ahead.facts,
      ahead.waits.announce task known⟩, rfl, rfl, ?_⟩, fun h => nomatch h⟩
    rw [run_cons, show advance ranks _ (.registerWaiter task m) = _ from
      wait_step w acts ahead.standing known (holds := idle) []]
    rfl
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    rename_i known
    obtain ⟨⟨m', r₀⟩, declared, rfl⟩ := List.mem_map.mp known
    split at lowered
    · cases lowered
    rename_i σ inner ok' whole
    split at lowered
    · cases lowered
    cases lowered
    refine ⟨⟨rfl, rfl, rfl⟩, ?_⟩
    have entered : Inside (n.names sizes ranks reach) active (p.lock task m' n.guard) task []
        m' n.guard (n.enter task m') [] (idle.set m' (some n.guard)) .closed [] [] false := by
      refine ⟨acts, ⟨by simp [Scope.enter], rfl, fun _ => rfl, rfl, by simp [Scope.enter],
        by simp [Scope.enter], by simp, by simp [Scope.enter], ahead.facts⟩,
        ⟨by simp, rfl, by simp, by simp, Nat.lt_succ_self _, by simp, by simp, by simp,
          by simp [Scope.enter], by simp [Scope.enter], by simp [Scope.enter]⟩,
        ?_, ahead.standing, ?_, ?_, ahead.waits.lock task m' n.guard⟩
      · intro g h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (ahead.guards g h)
      · intro x h
        have apart : x ≠ m' := by simpa using h
        simp [Held.set, apart, idle]
      · intro x g h
        simp only [Held.set] at h
        split at h
        · cases h; exact Nat.lt_succ_self _
        · cases h
    have rule : (ranks.isEmpty || rankAdmits ranks (during sizes active p n.mutexes idle [])
        task m') = true := by
      have := w.ranked _ declared
      rw [ordered_admits (by simp)]
      cases h : rankOf ranks m' <;> simp_all [ordered]
    obtain ⟨good, bad⟩ := section_run (names := n.names sizes ranks reach) w acts declared
      (fun h => Nat.lt_irrefl _ (ahead.guards _ h)) ahead.standing (holds := idle) rfl
      (by simp [idle]) (out := []) (by simp) rule raises
      (lines_run (names := n.names sizes ranks reach) w body declared entered whole)
    refine ⟨fun h => ?_, bad⟩
    obtain ⟨p', _, _, _, _, same, inside, _, ran⟩ := good h
    exact ⟨p'.release task m', ⟨inside.minted, by rw [same.terminal]; exact ahead.tasks,
      ahead.positive, by rw [same.terminal]; exact ahead.root,
      same.mutexes.trans ahead.created, same.destroyed.trans ahead.standing,
      inside.agrees.named, ⟨inside.waits.who, inside.waits.known⟩⟩, same.terminal, same.parents, ran⟩

private theorem lowerItem_keeps {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId}
    {n n' : Scope} {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem sizes ranks task reach n item = some (n', events, ok)) : Keeps n n' := by
  cases item with
  | bare r kind =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact ⟨rfl, rfl, rfl⟩
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact ⟨rfl, rfl, rfl⟩
  | wait m =>
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    exact ⟨rfl, rfl, rfl⟩
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    · split at lowered
      · cases lowered
      split at lowered <;> cases lowered
      exact ⟨rfl, rfl, rfl⟩
    · cases lowered

private theorem lowerItems_keeps {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId} (items : List Item) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerItems sizes ranks task reach n items = some (n', events, ok) → Keeps n n' := by
  induction items with
  | nil => intro n n' events ok lowered; cases lowered; exact ⟨rfl, rfl, rfl⟩
  | cons item rest ih =>
    intro n n' events ok lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    · rename_i here
      split at lowered
      · cases lowered
      · split at lowered <;> cases lowered
        rename_i later
        exact (lowerItem_keeps here).trans (ih later)

private theorem items_run {sizes : List Nat} {ranks : RankMap} {active : List TaskId}
    {task : TaskId}
    {reach : Option ResourceId} (items : List Item) :
    ∀ {p : Past} {n n' : Scope} {events : List Event} {ok : Bool},
      Wired sizes ranks n.payloads n.mutexes → Acts active p task → Ahead n p →
      lowerItems sizes ranks task reach n items = some (n', events, ok) →
      (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
        go ranks (during sizes active p n.mutexes idle []) events =
          some (during sizes active p' n.mutexes idle [])) ∧
      (ok = false → go ranks (during sizes active p n.mutexes idle []) events = none) := by
  induction items with
  | nil =>
    intro p n n' events ok w acts ahead lowered
    cases lowered
    exact ⟨fun _ => ⟨p, ahead, rfl, rfl, rfl⟩, fun h => nomatch h⟩
  | cons item rest ih =>
    intro p n n' events ok w acts ahead lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    · rename_i n₁ first ok₁ here
      split at lowered
      · cases lowered
      split at lowered
      · cases lowered
      · rename_i n₂ more ok₂ later
        cases lowered
        obtain ⟨keeps, good, bad⟩ := item_run w acts ahead here
        rw [go_append]
        cases ok₁ with
        | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good rfl
          have acts₁ : Acts active p₁ task := ⟨acts.1, terminal ▸ acts.2⟩
          have w₁ : Wired sizes ranks n₁.payloads n₁.mutexes := by
            rw [keeps.payloads, keeps.mutexes]; exact w
          obtain ⟨good', bad'⟩ := ih w₁ acts₁ ahead₁ later
          rw [keeps.mutexes] at good' bad'
          rw [ran, Option.bind_some]
          refine ⟨fun h => ?_, fun h => bad' (by simpa using h)⟩
          obtain ⟨p₂, ahead₂, t₂, q₂, ran₂⟩ := good' (by simpa using h)
          exact ⟨p₂, ahead₂, t₂.trans terminal, q₂.trans parents, ran₂⟩

/-! ## The entry's statements -/

/-- What a statement adds to the declarations. -/
private theorem lowerStmt_counts {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List Event} {ok : Bool}
    (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok)) :
    n'.payloads = n.payloads + stmt.size.toList.length ∧
      n'.mutexes.length = n.mutexes.length + stmt.guarded.toList.length := by
  cases stmt with
  | payload bytes => cases lowered; exact ⟨rfl, rfl⟩
  | mutex r rank => simp only [lowerStmt] at lowered; split at lowered <;> cases lowered; exact ⟨rfl, rfl⟩
  | fact r => simp only [lowerStmt] at lowered; split at lowered <;> cases lowered; exact ⟨rfl, rfl⟩
  | own item =>
    have keeps := lowerItem_keeps lowered
    exact ⟨keeps.payloads, by rw [keeps.mutexes]; rfl⟩
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    have keeps := lowerItems_keeps body whole
    exact ⟨keeps.payloads, by rw [keeps.mutexes]; rfl⟩

private theorem lowerStmts_mutexes {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerStmts sizes ranks n body = some (n', events, ok) →
      n'.mutexes.length = n.mutexes.length + (body.filterMap Stmt.guarded).length := by
  induction body with
  | nil => intro n n' events ok lowered; cases lowered; rfl
  | cons stmt rest ih =>
    intro n n' events ok lowered
    simp only [lowerStmts] at lowered
    split at lowered
    · cases lowered
    · rename_i here
      split at lowered
      · cases lowered
      · split at lowered <;> cases lowered
        rename_i later
        rw [ih later, (lowerStmt_counts here).2]
        cases h : stmt.guarded <;> simp [h]; omega

private theorem own_room {n : Scope} {sizes : List Nat} {stmt : Stmt} {rest : List Stmt}
    (room : n.payloads + ((stmt :: rest).filterMap Stmt.size).length ≤ sizes.length) :
    n.payloads + stmt.size.toList.length + (rest.filterMap Stmt.size).length ≤
      sizes.length := by
  cases h : stmt.size <;> simp [h] at room ⊢ <;> omega

/-- A mutex declaration parks the payload, unless a mutex already guards it. -/
private theorem mutex_step {sizes : List Nat} {ranks : RankMap} {n : Scope}
    (w : Wired sizes ranks n.payloads n.mutexes) {p : Past} (ahead : Ahead n p) {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ n.payloads)
    (ranked : (ranks.isEmpty || (rankOf ranks (n.mutexes.length + 1)).isSome) = true) :
    (n.guarded r = false → ∃ p',
      Wired sizes ranks n.payloads ((n.mutexes.length + 1, r) :: n.mutexes) ∧
      Ahead { n with mutexes := (n.mutexes.length + 1, r) :: n.mutexes } p' ∧
      step (during sizes [0] p n.mutexes idle [])
          (.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)) =
        some (during sizes [0] p' ((n.mutexes.length + 1, r) :: n.mutexes) idle [])) ∧
    (n.guarded r = true →
      step (during sizes [0] p n.mutexes idle [])
        (.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)) =
          none) := by
  have inside : r ∈ ids sizes.length := mem_ids.mpr ⟨low, Nat.le_trans high w.fits⟩
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  have unborn : ∀ e ∈ n.mutexes, e.1 ≠ n.mutexes.length + 1 := by
    intro e h same
    have there : e.1 ∈ n.mutexes.map Prod.fst := List.mem_map_of_mem h
    rw [w.numbered, List.mem_reverse, mem_ids, same] at there
    omega
  constructor
  · intro free
    obtain ⟨_, own⟩ := owner_free free
    have apart : ∀ e ∈ n.mutexes, e.2 ≠ r := by
      simpa [Scope.guarded, List.any_eq_false] using free
    let p' : Past := { p with
      mutexes := (n.mutexes.length + 1) :: p.mutexes
      released := fun x => if x = n.mutexes.length + 1 then [] else p.released x
      observed := fun x => if x = n.mutexes.length + 1 then [] else p.observed x }
    refine ⟨p', ⟨?_, ?_, ?_, w.fits, w.sized, List.forall_mem_cons.mpr ⟨ranked, w.ranked⟩⟩,
      ⟨ahead.guards, ahead.tasks, ahead.positive,
      ahead.root, by simp [p', ahead.created], ahead.standing, ahead.facts,
      ⟨ahead.waits.who, fun e h => List.mem_cons_of_mem _ (ahead.waits.known e h)⟩⟩, ?_⟩
    · simp [ids_succ, w.numbered]
    · refine List.nodup_cons.mpr ⟨fun h => ?_, w.single⟩
      obtain ⟨e, there, same⟩ := List.mem_map.mp h
      exact apart e there same
    · intro e h
      rcases List.mem_cons.mp h with rfl | h
      · exact ⟨low, high⟩
      · exact w.valid e h
    · have act : (during sizes [0] p n.mutexes idle []).act 0 = true :=
        acts_act ⟨List.mem_singleton.mpr rfl, ahead.root⟩
      have unparked : (during sizes [0] p n.mutexes idle []).parkedOver (cell sizes r) =
          false := by
        simp only [State.parkedOver, during, List.any_map, List.any_eq_false]
        intro a _
        by_cases h : a = r
        · subst h; simp [holding, own]
        · cases ho : owner n.mutexes a <;>
            simp [holding, ho, cell, Footprint.overlaps, h]
      have full : (during sizes [0] p n.mutexes idle []).holdsFull 0 (cell sizes r) = true := by
        simp only [State.holdsFull, during, List.any_map, List.any_eq_true]
        exact ⟨r, inside, by simp [holding, own]⟩
      have unminted : ¬ (n.mutexes.length + 1) ∈ p.mutexes := by
        rw [ahead.created]
        intro h
        obtain ⟨e, there, same⟩ := List.mem_map.mp h
        exact unborn e there same
      have can : canCreateMutex (during sizes [0] p n.mutexes idle []) 0
          (n.mutexes.length + 1) [cell sizes r] = true := by
        simp only [canCreateMutex, act, List.all_cons, unparked, full]
        simp [during, unminted, Footprint.valid, cell, pos]
      have mutexes : n.mutexes.map (mutexRecord sizes p idle) =
          n.mutexes.map (mutexRecord sizes p' idle) :=
        List.map_congr_left fun e h => by simp [mutexRecord, p', unborn e h]
      have holdings : (((ids sizes.length).map (holding sizes n.mutexes)).map fun h =>
          if h.custodian == .task 0 && [cell sizes r].contains h.footprint then
            { h with custodian := .mutex (n.mutexes.length + 1) } else h) =
          (ids sizes.length).map
            (holding sizes ((n.mutexes.length + 1, r) :: n.mutexes)) := by
        rw [List.map_map]
        refine List.map_congr_left fun a _ => ?_
        by_cases h : a = r
        · subst h
          have new : owner ((n.mutexes.length + 1, a) :: n.mutexes) a =
              .mutex (n.mutexes.length + 1) := by simp [owner]
          simp [holding, own, new]
        · have other : ¬ cell sizes a = cell sizes r := fun e => h (congrArg (·.resource) e)
          simp [holding, owner, other, Ne.symm h]
      have unawaited : p.waiters (n.mutexes.length + 1) = [] := by
        refine List.eq_nil_iff_forall_not_mem.mpr fun t h => ?_
        obtain ⟨e, there, same⟩ :=
          List.mem_map.mp (ahead.waits.known _ ((ahead.waits.who t _).mp h))
        exact unborn e there same
      simp only [step, can, ite_true, createMutexEffect]
      simp only [during, holdings, mutexes]
      simp [p', mutexRecord, idle, unawaited]
  · intro taken
    obtain ⟨m, _, own⟩ := owner_guarded taken
    have parked : (during sizes [0] p n.mutexes idle []).parkedOver (cell sizes r) = true := by
      simp only [State.parkedOver, during, List.any_map, List.any_eq_true]
      exact ⟨r, inside, by simp [holding, own, cell, Footprint.overlaps, pos]⟩
    simp [step, canCreateMutex, parked]

/-- One entry statement, from and back to the entry running alone. -/
private theorem stmt_run {sizes : List Nat} {ranks : RankMap} {p : Past} {n n' : Scope}
    (w : Wired sizes ranks n.payloads n.mutexes) (ahead : Ahead n p) {stmt : Stmt}
    (room : n.payloads + stmt.size.toList.length ≤ sizes.length) {events : List Event}
    {ok : Bool} (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok)) :
    (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.mutexes ∧ Ahead n' p' ∧
      go ranks (during sizes [0] p n.mutexes idle []) events =
        some (during sizes [0] p' n'.mutexes idle [])) ∧
    (ok = false → go ranks (during sizes [0] p n.mutexes idle []) events = none) := by
  cases stmt with
  | payload bytes =>
    cases lowered
    refine ⟨fun _ => ⟨p, ⟨w.numbered, w.single, fun e h => ?_, room, w.sized, w.ranked⟩,
      ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root, ahead.created, ahead.standing,
        ahead.facts, ⟨ahead.waits.who, ahead.waits.known⟩⟩, rfl⟩, fun h => nomatch h⟩
    exact ⟨(w.valid e h).1, Nat.le_succ_of_le (w.valid e h).2⟩
  | mutex r rank =>
    simp only [lowerStmt] at lowered
    split at lowered
    · rename_i known
      cases lowered
      cases ranked : ranks.isEmpty || (rankOf ranks (n.mutexes.length + 1)).isSome with
      | false => exact ⟨by simp, fun _ => by simp [go, advance, ranked]⟩
      | true =>
        obtain ⟨good, bad⟩ := mutex_step w ahead known.1 known.2 ranked
        have plain : advance ranks (during sizes [0] p n.mutexes idle [])
            (.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)) =
              step (during sizes [0] p n.mutexes idle [])
                (.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)) := by
          simp only [advance, ranked, ite_true]
        refine ⟨fun h => ?_, fun h => ?_⟩
        · obtain ⟨p', w', ahead', stepped⟩ := good (by simpa using h)
          exact ⟨p', w', ahead', by rw [run_cons, plain, stepped]; rfl⟩
        · rw [run_cons, plain, bad (by simpa using h)]; rfl
    · cases lowered
  | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
      refine ⟨fun _ => ⟨p, w, ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root,
        ahead.created, ahead.standing, fun e h => ?_, ⟨ahead.waits.who, ahead.waits.known⟩⟩,
        rfl⟩, fun h => nomatch h⟩
      rcases List.mem_cons.mp h with rfl | h
      · exact Nat.lt_succ_self _
      · exact Nat.lt_succ_of_lt (ahead.facts e h)
    · cases lowered
  | own item =>
    obtain ⟨keeps, good, bad⟩ :=
      item_run w ⟨List.mem_singleton.mpr rfl, ahead.root⟩ ahead lowered
    refine ⟨fun h => ?_, bad⟩
    obtain ⟨p', a, _, _, r⟩ := good h
    rw [keeps.payloads, keeps.mutexes]
    exact ⟨p', w, a, r⟩
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered
    · cases lowered
    · rename_i n₁ inner ok₁ whole
      cases lowered
      have nonzero : n.task ≠ 0 := Nat.pos_iff_ne_zero.mp ahead.positive
      have unborn : n.task ∉ p.terminal := fun h => Nat.lt_irrefl _ (ahead.tasks _ h)
      let q : Past := { p with parents := (n.task, 0) :: p.parents }
      have spawned : advance ranks (during sizes [0] p n.mutexes idle []) (.spawn 0 n.task) =
          some (during sizes [n.task, 0] q n.mutexes idle []) := by
        have can : canSpawn (during sizes [0] p n.mutexes idle []) 0 n.task = true := by
          simp [canSpawn, State.act, during, ahead.root, nonzero, unborn]
        simp only [advance, step, can, ite_true, spawnEffect]
        rfl
      have acts : Acts [n.task, 0] q n.task := ⟨List.mem_cons_self, unborn⟩
      have ahead' : Ahead { n with task := n.task + 1 } q :=
        ⟨ahead.guards, fun t h => Nat.lt_succ_of_lt (ahead.tasks t h), Nat.succ_pos _,
          ahead.root, ahead.created, ahead.standing, ahead.facts,
          ⟨ahead.waits.who, ahead.waits.known⟩⟩
      have keeps := lowerItems_keeps body whole
      obtain ⟨good, bad⟩ := items_run body (n := { n with task := n.task + 1 }) w acts ahead'
        whole
      rw [List.cons_append, run_cons, spawned, Option.bind_some, go_append]
      refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
      obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good h
      refine ⟨{ p₁ with terminal := n.task :: p₁.terminal
                        joined := (n.task, 0) :: p₁.joined }, ?_, ⟨ahead₁.guards, ?_,
        ahead₁.positive, ?_, ahead₁.created, ahead₁.standing, ahead₁.facts,
        ⟨ahead₁.waits.who, ahead₁.waits.known⟩⟩, ?_⟩
      · rw [keeps.payloads, keeps.mutexes]; exact w
      · intro t h
        rcases List.mem_cons.mp h with rfl | h
        · rw [keeps.task]; exact Nat.lt_succ_self _
        · exact ahead₁.tasks t h
      · intro h
        rcases List.mem_cons.mp h with h | h
        · exact nonzero h.symm
        · exact ahead₁.root h
      · have t₁ : p₁.terminal = p.terminal := terminal
        have q₁ : p₁.parents = (n.task, 0) :: p.parents := parents
        have can : canJoin (during sizes [n.task, 0] p₁ n.mutexes idle []) 0 n.task = true := by
          simp [canJoin, State.act, during, t₁, q₁, ahead.root, unborn]
        rw [ran, Option.bind_some, keeps.mutexes]
        simp only [go, advance, step, can, ite_true, joinEffect, Option.bind_some]
        simp [during, mutexRecord]

private theorem stmts_run {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {p : Past} {n n' : Scope} {events : List Event} {ok : Bool},
      Wired sizes ranks n.payloads n.mutexes → Ahead n p →
      n.payloads + (body.filterMap Stmt.size).length ≤ sizes.length →
      lowerStmts sizes ranks n body = some (n', events, ok) →
      (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.mutexes ∧ Ahead n' p' ∧
        go ranks (during sizes [0] p n.mutexes idle []) events =
          some (during sizes [0] p' n'.mutexes idle [])) ∧
      (ok = false → go ranks (during sizes [0] p n.mutexes idle []) events = none) := by
  induction body with
  | nil =>
    intro p n n' events ok w ahead _ lowered
    cases lowered
    exact ⟨fun _ => ⟨p, w, ahead, rfl⟩, fun h => nomatch h⟩
  | cons stmt rest ih =>
    intro p n n' events ok w ahead room lowered
    have room' := own_room room
    simp only [lowerStmts] at lowered
    split at lowered
    · cases lowered
    · rename_i n₁ first ok₁ here
      split at lowered
      · cases lowered
      split at lowered
      · cases lowered
      · rename_i n₂ more ok₂ later
        cases lowered
        obtain ⟨good, bad⟩ := stmt_run w ahead (by omega) here
        have counted := (lowerStmt_counts here).1
        rw [go_append]
        cases ok₁ with
        | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, w₁, ahead₁, ran⟩ := good rfl
          rw [ran, Option.bind_some]
          simpa using ih w₁ ahead₁ (by rw [counted]; exact room') later

/-! ## The whole program -/

private theorem started {sizes : List Nat} : start sizes = during sizes [0] {} [] idle [] := by
  simp only [start, during]
  rfl

/-- One generation of scope exit goes when nobody still waits for it. -/
private theorem destroy_step {sizes : List Nat} (ranks : RankMap) {e : MutexId × ResourceId}
    {rest : Guarding} {p : Past} (distinct : ((e :: rest).map Prod.fst).Nodup)
    (single : ((e :: rest).map Prod.snd).Nodup) (root : 0 ∉ p.terminal)
    (unspent : e.1 ∉ p.destroyed) :
    advance ranks (during sizes [0] p (e :: rest) idle []) (.destroyMutex 0 e.1) =
      if (p.waiters e.1).isEmpty then
        some (during sizes [0] { p with destroyed := e.1 :: p.destroyed } rest idle [])
      else none := by
  have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
  have singles := List.nodup_cons.mp (List.map_cons ▸ single)
  have other : ∀ x ∈ rest, x.1 ≠ e.1 := fun x h same =>
    parts.1 (same ▸ List.mem_map_of_mem h)
  let q : Past := { p with destroyed := e.1 :: p.destroyed }
  have can : canDestroyMutex (during sizes [0] p (e :: rest) idle []) 0 e.1 =
      (p.waiters e.1).isEmpty := by
    simp [canDestroyMutex, State.act, State.mutexSat, State.mutexOf, during, mutexRecord,
      idle, root, unspent]
  have mutexes : ((e :: rest).map (mutexRecord sizes p idle)).filter
      (fun r => r.id != e.1) = rest.map (mutexRecord sizes q idle) := by
    rw [List.map_cons, List.filter_cons_of_neg (by simp [mutexRecord]),
      List.filter_eq_self.mpr]
    · rfl
    · intro x h
      obtain ⟨y, hy, rfl⟩ := List.mem_map.mp h
      simpa [mutexRecord] using other y hy
  have holdings : (((ids sizes.length).map (holding sizes (e :: rest))).map fun h =>
      if h.custodian == .mutex e.1 then { h with custodian := .task 0 } else h) =
      (ids sizes.length).map (holding sizes rest) := by
    rw [List.map_map]
    refine List.map_congr_left fun a _ => ?_
    by_cases h : e.2 = a
    · have free : (rest.any fun x => x.2 == a) = false := by
        rw [List.any_eq_false]
        intro x hx same
        exact singles.1 (h ▸ (by simpa using same : x.2 = a) ▸ List.mem_map_of_mem hx)
      have parked : owner (e :: rest) a = .mutex e.1 := by simp [owner, h]
      simp [holding, (owner_free free).2, parked]
    · have kept : owner (e :: rest) a = owner rest a := by simp [owner, h]
      have foreign : ¬ owner rest a = .mutex e.1 := by
        intro same
        simp only [owner] at same
        cases found : rest.find? fun x => x.2 == a with
        | none => simp [found] at same
        | some x =>
          simp only [found, Option.map_some, Option.elim_some, Custodian.mutex.injEq] at same
          exact other x (List.mem_of_find?_eq_some found) same
      simp [holding, kept, foreign]
  simp only [advance, step, can, destroyMutexEffect]
  split
  · simp only [during, mutexes, holdings]
    rfl
  · rfl

/-- Scope exit destroys the mutexes exactly when no announcement is left open. -/
private theorem mutexes_exit {sizes : List Nat} (ranks : RankMap) (L : Guarding) :
    ∀ {p : Past}, (L.map Prod.fst).Nodup → (L.map Prod.snd).Nodup → 0 ∉ p.terminal →
      (∀ e ∈ L, e.1 ∉ p.destroyed) →
      go ranks (during sizes [0] p L idle []) (L.map fun e => Event.destroyMutex 0 e.1) =
        if L.all fun e => (p.waiters e.1).isEmpty then
          some (during sizes [0] { p with destroyed := (L.map Prod.fst).reverse ++ p.destroyed }
            [] idle []) else none := by
  induction L with
  | nil => intro p _ _ _ _; rfl
  | cons e rest ih =>
    intro p distinct single root unspent
    have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
    have singles := List.nodup_cons.mp (List.map_cons ▸ single)
    rw [List.map_cons, run_cons,
      destroy_step ranks distinct single root (unspent e List.mem_cons_self), List.all_cons]
    cases (p.waiters e.1).isEmpty with
    | false => rfl
    | true =>
      rw [ite_eq_left rfl, Option.bind_some,
        ih (p := { p with destroyed := e.1 :: p.destroyed }) parts.2 singles.2 root (by
          intro x h spent
          rcases List.mem_cons.mp spent with same | spent
          · exact parts.1 (same ▸ List.mem_map_of_mem h)
          · exact unspent x (List.mem_cons_of_mem _ h) spent),
        Bool.true_and, List.map_cons, List.reverse_cons, List.append_assoc]
      rfl

private theorem payloads_exit {sizes : List Nat} (ranks : RankMap) {p : Past}
    (root : 0 ∉ p.terminal) (j : Nat) :
    ∀ {gone : List ResourceId}, (∀ r ∈ gone, j < r) →
      go ranks { during sizes [0] p [] idle [] with
            custody := (ids j).map fun r => (r, 0), destroyedResources := gone }
        ((ids j).reverse.map (Event.destroy 0)) =
      some { during sizes [0] p [] idle [] with
             custody := [], destroyedResources := ids j ++ gone } := by
  induction j with
  | zero => intro gone _; rfl
  | succ j ih =>
    intro gone above
    have unspent : ¬ (j + 1) ∈ gone := fun h => Nat.lt_irrefl _ (above _ h)
    have can : canDestroy { during sizes [0] p [] idle [] with
        custody := (ids (j + 1)).map fun r => (r, 0), destroyedResources := gone } 0 (j + 1) =
          true := by
      simp [canDestroy, State.act, during, root, unspent, holding, owner, outstandingOver,
        mem_ids]
    have left : ((ids (j + 1)).map fun r => (r, 0)).filter
        (fun entry : ResourceId × TaskId => entry.1 != j + 1) =
          (ids j).map fun r => (r, 0) := by
      rw [ids_succ, List.map_append, List.filter_append, List.filter_eq_self.mpr]
      · simp
      · intro x h
        obtain ⟨y, hy, rfl⟩ := List.mem_map.mp h
        have := (mem_ids.mp hy).2
        simpa using Nat.ne_of_lt (Nat.lt_succ_of_le this)
    rw [ids_succ, List.reverse_append, List.reverse_singleton, List.singleton_append,
      List.map_cons, run_cons]
    rw [← ids_succ]
    simp only [advance, step, can, ite_true, destroyEffect, left, Option.bind_some]
    rw [ih (gone := (j + 1) :: gone) (by
      intro r h
      rcases List.mem_cons.mp h with rfl | h
      · exact Nat.lt_succ_self _
      · exact Nat.lt_of_succ_lt (above r h))]
    simp [ids_succ]

/-- Scope exit runs exactly when no announcement is left open. -/
private theorem scope_exit {program : Program} {n : Scope} {p : Past}
    (w : Wired program.sizes program.ranks n.payloads n.mutexes) (ahead : Ahead n p)
    (counted : n.mutexes.length = program.mutexes) :
    (n.waiting.isEmpty = true →
      ∃ final, go program.ranks (during program.sizes [0] p n.mutexes idle [])
        (scopeExit program.mutexes program.sizes.length) = some final ∧
          Quiescent program final) ∧
    (n.waiting.isEmpty = false →
      go program.ranks (during program.sizes [0] p n.mutexes idle [])
        (scopeExit program.mutexes program.sizes.length) = none) := by
  have numbered := w.numbered
  rw [counted] at numbered
  have events : (ids program.mutexes).reverse.map (Event.destroyMutex 0) =
      n.mutexes.map fun e => Event.destroyMutex 0 e.1 := by
    rw [← numbered, List.map_map]; rfl
  have quiet : (n.mutexes.all fun e => (p.waiters e.1).isEmpty) = n.waiting.isEmpty := by
    rw [Bool.eq_iff_iff, List.all_eq_true]
    constructor
    · intro all
      refine List.isEmpty_iff.mpr (List.eq_nil_iff_forall_not_mem.mpr fun a h => ?_)
      obtain ⟨e, there, same⟩ := List.mem_map.mp (ahead.waits.known a h)
      have none := List.isEmpty_iff.mp (all e there)
      have waits := (ahead.waits.who a.1 a.2).mpr h
      rw [← same, none] at waits
      cases waits
    · intro none e _
      refine List.isEmpty_iff.mpr (List.eq_nil_iff_forall_not_mem.mpr fun t h => ?_)
      have waits := (ahead.waits.who t e.1).mp h
      rw [List.isEmpty_iff.mp none] at waits
      cases waits
  rw [scopeExit, events, go_append,
    mutexes_exit program.ranks n.mutexes w.mutexes w.single ahead.root (by simp [ahead.standing]),
    quiet]
  refine ⟨fun h => ?_, fun h => by rw [h]; rfl⟩
  rw [h, ite_eq_left rfl, Option.bind_some]
  have := payloads_exit (sizes := program.sizes) program.ranks
    (p := { p with destroyed := (n.mutexes.map Prod.fst).reverse ++ p.destroyed })
    ahead.root program.sizes.length (gone := []) (by simp)
  refine ⟨_, this, rfl, rfl, rfl, rfl, ?_, by simp⟩
  simp [during, numbered, ahead.standing]

private theorem lowered_run {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (out.accepted = true → ∃ final,
      runs program.ranks (start program.sizes) out.trace = some final ∧
        Quiescent program final) ∧
    (out.accepted = false → runs program.ranks (start program.sizes) out.trace = none) := by
  simp only [lower] at lowered
  split at lowered
  · rename_i sized
    split at lowered
    · cases lowered
    · rename_i n events ok body
      cases lowered
      have sized := (Bool.and_eq_true_iff.mp sized).1
      have positive : ∀ bytes ∈ program.sizes, 0 < bytes := by
        intro bytes h
        have := List.all_eq_true.mp sized bytes h
        simp at this; exact this.1
      obtain ⟨good, bad⟩ := stmts_run (sizes := program.sizes) (ranks := program.ranks) program.body (p := {}) (n := {})
        ⟨rfl, List.nodup_nil, by simp, Nat.zero_le _, positive, by simp⟩
        ⟨by simp, by simp, Nat.one_pos, by simp, rfl, rfl, by simp, ⟨by simp, by simp⟩⟩
        (by simp [Program.sizes]) body
      have counted : n.mutexes.length = program.mutexes := by
        have := lowerStmts_mutexes program.body body
        simpa [Program.mutexes] using this
      rw [← go_runs, started, go_append]
      cases ok with
      | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
      | true =>
        obtain ⟨p, w, ahead, ran⟩ := good rfl
        rw [ran, Option.bind_some]
        simpa using scope_exit w ahead counted
  · cases lowered

/-- **The source-to-trace theorem.** For every program of the fragment, if the
lowering accepts it, the checker model accepts its whole trace under the
program's ranks and ends with nothing outstanding. -/
theorem accepted_program_trace_runs {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) :
    ∃ final, runs program.ranks (start program.sizes) trace = some final ∧
      Quiescent program final :=
  (lowered_run lowered).1 rfl

/-- The converse: the checker model refuses the trace of every program the
fragment's rule refuses, so the rule is exact on lowered programs. -/
theorem refused_program_trace_is_refused {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨false, trace⟩) :
    runs program.ranks (start program.sizes) trace = none :=
  (lowered_run lowered).2 rfl

theorem lowered_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (runs program.ranks (start program.sizes) out.trace).isSome = out.accepted := by
  obtain ⟨accepted, trace⟩ := out
  cases accepted with
  | true =>
    obtain ⟨final, ran, _⟩ := accepted_program_trace_runs lowered
    simp [ran]
  | false => simp [refused_program_trace_is_refused lowered]

/-- The same for a program that declares a rank, with `runs` written out: the
trace runs under the rank discipline, and every mutex it creates has a rank. -/
theorem ranked_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (ranked : program.ranks ≠ []) (lowered : lower program = some out) :
    (placed program.ranks out.trace &&
      (runRanked program.ranks (start program.sizes) out.trace).isSome) = out.accepted := by
  rw [← lowered_trace_runs_exactly_when_accepted lowered]
  have on : program.ranks.isEmpty = false := by simpa using ranked
  simp only [runs, on]
  cases placed program.ranks out.trace <;> simp

/-- And for a program that declares none: plain `run`. -/
theorem unranked_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (unranked : program.ranks = []) (lowered : lower program = some out) :
    (run (start program.sizes) out.trace).isSome = out.accepted := by
  rw [← lowered_trace_runs_exactly_when_accepted lowered]
  simp [runs, unranked]

/-- Every acquisition an accepted ranked program nests strictly increases in
rank. This is the discipline's own claim, not freedom from deadlock. -/
theorem accepted_ranked_program_nests_in_rank_order {program : Program} {trace : List Event}
    (ranked : program.ranks ≠ []) (lowered : lower program = some ⟨true, trace⟩) :
    ∃ final edges, runRanked program.ranks (start program.sizes) trace = some (final, edges) ∧
      Quiescent program final ∧ edges.all (rankIncreases program.ranks) = true := by
  obtain ⟨final, ran, quiet⟩ := accepted_program_trace_runs lowered
  have on : program.ranks.isEmpty = false := by simpa using ranked
  simp only [runs, on, Bool.false_eq_true, ite_false] at ran
  split at ran
  · obtain ⟨⟨last, edges⟩, whole, rfl⟩ := Option.map_eq_some_iff.mp ran
    exact ⟨last, edges, whole, quiet, runRanked_edges_increase_rank _ _ _ _ _ whole⟩
  · cases ran

private theorem runs_run {ranks : RankMap} {s final : State} {trace : List Event}
    (ran : runs ranks s trace = some final) : run s trace = some final := by
  simp only [runs] at ran
  split at ran
  · exact ran
  split at ran
  · obtain ⟨⟨last, edges⟩, whole, rfl⟩ := Option.map_eq_some_iff.mp ran
    exact runRanked_refines_run _ _ _ _ _ whole
  · cases ran

/-- An accepted program gets the checked profile's certificate, which retires
exactly its declared mutexes and its declared payloads. -/
theorem accepted_program_is_certified {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) (declaredShape declaredPredicate : Bool) :
    check (start program.sizes) trace declaredShape declaredPredicate =
      some ⟨.checkedMutexInvariantV1, premises declaredShape declaredPredicate,
        ids program.mutexes, ids program.sizes.length⟩ := by
  obtain ⟨final, ran, quiet⟩ := accepted_program_trace_runs lowered
  simp [check, runs_run ran, quiet.destroyedMutexes, quiet.destroyedPayloads]

/-! ## A raise ends its task -/

private theorem split_exit {A B pre post : List Event} {x : Event}
    (h : A ++ B = pre ++ x :: post) :
    (∃ post', A = pre ++ x :: post' ∧ post = post' ++ B) ∨
      ∃ pre', B = pre' ++ x :: post ∧ pre = A ++ pre' := by
  rcases List.append_eq_append_iff.mp h with ⟨rest, a, b⟩ | ⟨rest, a, b⟩
  · exact .inr ⟨rest, b, a⟩
  · cases rest with
    | nil => exact .inr ⟨[], by simpa using b.symm, by simpa using a.symm⟩
    | cons y rest =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj (List.cons_append ▸ b)
      exact .inl ⟨rest, a, rfl⟩

private theorem act_exit {names : Names} {task t : TaskId} {m : MutexId} {guard g : GuardId}
    {σ σ' : Section} {a : Act} :
    lowerAct names task m guard σ a ≠ some (σ', .errorExit t g) := by
  intro first
  cases a with
  | openRegion | closeRegion => cases first
  | closeUnchanged | wait x | waitWith x =>
    simp only [lowerAct] at first; split at first <;> cases first
  | touch r kind =>
    cases kind <;> (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same)
  | borrow x r =>
    simp only [lowerAct] at first
    split at first
    · cases first
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same
  | assertFact f =>
    obtain ⟨_, _, same⟩ := Option.bind_eq_some_iff.mp first
    split at same <;> cases same
  | drop x | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same

private theorem single_exit {a : Event} {t : TaskId} {g : GuardId} {pre post : List Event}
    (here : [a] = pre ++ .errorExit t g :: post) : a = .errorExit t g ∧ post = [] := by
  cases pre with
  | nil => cases here; exact ⟨rfl, rfl⟩
  | cons b pre => simp at here

private theorem alone {α : Type} {b : Bool} {rest : List α} (raised : b = true)
    (kept : ¬(b && !rest.isEmpty) = true) : rest = [] := by
  cases rest <;> simp_all

/-- After a raise the task only unlocks sections it entered before, each named by
the guard its lock minted; `tail` is what the trace holds after that. -/
def Unwinds (task : TaskId) (pre tail post : List Event) : Prop :=
  ∃ guards : List GuardId, post = guards.map (.unlock task) ++ tail ∧
    ∀ g ∈ guards, ∃ m, .lock task m g ∈ pre

private theorem Unwinds.after {task : TaskId} {pre tail post : List Event} (front : List Event)
    (h : Unwinds task pre tail post) : Unwinds task (front ++ pre) tail post := by
  obtain ⟨guards, rfl, locks⟩ := h
  exact ⟨guards, rfl, fun g there =>
    (locks g there).imp fun _ h => List.mem_append_right _ h⟩

private theorem Unwinds.then {task : TaskId} {pre tail post : List Event} (more : List Event)
    (h : Unwinds task pre tail post) : Unwinds task pre (tail ++ more) (post ++ more) := by
  obtain ⟨guards, rfl, locks⟩ := h
  exact ⟨guards, by simp, locks⟩

/-- One section, given what its body does. -/
private theorem section_exit {task t : TaskId} {m : MutexId} {guard g : GuardId}
    {body : List Line} {events pre post : List Event} {ranked raises : Bool}
    (inner : ∀ pre post, events = pre ++ .errorExit t g :: post →
      t = task ∧ ends ranked body = true ∧ Unwinds task pre [] post)
    (kept : ¬(raises && ends ranked body) = true)
    (here : .lock task m guard :: events ++ [leaving task guard raises] =
      pre ++ .errorExit t g :: post) :
    t = task ∧ (raises || ends ranked body) = true ∧ Unwinds task pre [] post := by
  rcases split_exit here with ⟨post', whole, rfl⟩ | ⟨before, last, _⟩
  · cases pre with
    | nil => cases whole
    | cons a pre =>
      obtain ⟨rfl, rest⟩ := List.cons.inj whole
      obtain ⟨same, ended, guards, rfl, locks⟩ := inner _ _ rest
      have quiet : raises = false := by cases raises <;> simp_all
      subst quiet
      refine ⟨same, by simp [ended], guards ++ [guard], by simp [leaving], fun x there => ?_⟩
      rcases List.mem_append.mp there with there | there
      · exact (locks x there).imp fun _ h => List.mem_cons_of_mem _ h
      · cases List.mem_singleton.mp there
        exact ⟨m, List.mem_cons_self⟩
  · obtain ⟨same, rfl⟩ := single_exit last
    cases raises with
    | false => cases same
    | true => cases same; exact ⟨rfl, rfl, [], rfl, by simp⟩

mutual
private theorem line_exit {names : Names} {task t : TaskId} {g : GuardId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List Event} {ok : Bool},
      lowerLine names task held m guard σ line = some (σ', events, ok) →
      ∀ pre post, events = pre ++ .errorExit t g :: post →
      t = task ∧ line.ends (!names.ranks.isEmpty) = true ∧ Unwinds task pre [] post := by
  match line with
  | .act a =>
    intro held m guard σ σ' events ok lowered pre post here
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    cases (single_exit here).1
    exact absurd one act_exit
  | .nested m' body raises =>
    intro held m guard σ σ' events ok lowered pre post here
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      cases (single_exit here).1
    rename_i on
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    rename_i kept
    obtain ⟨same, ended, unwinds⟩ := section_exit (lines_exit body whole) kept here
    exact ⟨same, by simp only [Line.ends, ended]; simpa using on, unwinds⟩
  termination_by structural line
private theorem lines_exit {names : Names} {task t : TaskId} {g : GuardId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List Event} {ok : Bool},
      lowerLines names task held m guard σ body = some (σ', events, ok) →
      ∀ pre post, events = pre ++ .errorExit t g :: post →
      t = task ∧ ends (!names.ranks.isEmpty) body = true ∧ Unwinds task pre [] post := by
  match body with
  | [] =>
    intro held m guard σ σ' events ok lowered pre post here
    simp only [lowerLines] at lowered
    cases lowered; simp at here
  | line :: rest =>
    intro held m guard σ σ' events ok lowered pre post here
    simp only [lowerLines] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    rename_i kept
    split at lowered <;> cases lowered
    rename_i later
    rcases split_exit here with ⟨_, inner, tail⟩ | ⟨front, inner, rfl⟩
    · obtain ⟨same, ended, unwinds⟩ := line_exit line first _ _ inner
      cases alone ended kept
      simp only [lowerLines] at later
      cases later
      exact ⟨same, by simp [ends, ended], by simpa [tail] using unwinds⟩
    · obtain ⟨same, ended, unwinds⟩ := lines_exit rest later _ _ inner
      exact ⟨same, by simp [ends, ended], unwinds.after _⟩
  termination_by structural body
end

private theorem item_exit {sizes : List Nat} {ranks : RankMap} {task t : TaskId}
    {reach : Option ResourceId} {g : GuardId} {n n' : Scope} {item : Item}
    {events pre post : List Event} {ok : Bool}
    (lowered : lowerItem sizes ranks task reach n item = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    t = task ∧ item.ends (!ranks.isEmpty) = true ∧ Unwinds task pre [] post := by
  cases item with
  | bare r kind =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; cases (single_exit here).1
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; cases (single_exit here).1
  | wait m =>
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    cases (single_exit here).1
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    rename_i kept
    exact section_exit (lines_exit body whole) kept here

private theorem items_exit {sizes : List Nat} {ranks : RankMap} {task t : TaskId}
    {reach : Option ResourceId} {g : GuardId} (items : List Item) :
    ∀ {n n' : Scope} {events pre post : List Event} {ok : Bool},
      lowerItems sizes ranks task reach n items = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post → t = task ∧ Unwinds task pre [] post := by
  induction items with
  | nil => intro n n' events pre post ok lowered here; cases lowered; simp at here
  | cons item rest ih =>
    intro n n' events pre post ok lowered here
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    · rename_i first
      split at lowered
      · cases lowered
      · rename_i kept
        split at lowered <;> cases lowered
        rename_i later
        rcases split_exit here with ⟨_, inner, tail⟩ | ⟨_, inner, rfl⟩
        · obtain ⟨same, ended, unwinds⟩ := item_exit first inner
          cases alone ended kept
          cases later
          exact ⟨same, by simpa [tail] using unwinds⟩
        · obtain ⟨same, unwinds⟩ := ih later inner
          exact ⟨same, unwinds.after _⟩

private theorem stmt_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    {n n' : Scope} (positive : n.task ≠ 0) {stmt : Stmt} {events pre post : List Event}
    {ok : Bool} (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ stmt.ends (!ranks.isEmpty) = true ∧ Unwinds t pre [] post) ∨
      (t ≠ 0 ∧ Unwinds t pre [.join 0 t] post) := by
  cases stmt with
  | payload bytes => cases lowered; simp at here
  | mutex r rank =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    cases (single_exit here).1
  | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    simp at here
  | own item =>
    obtain ⟨rfl, ended, unwinds⟩ := item_exit lowered here
    exact .inl ⟨rfl, ended, unwinds⟩
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨before, last, _⟩
    · cases pre with
      | nil => cases inner
      | cons a pre =>
        obtain ⟨rfl, unwinds⟩ := items_exit body whole (List.cons.inj inner).2
        exact .inr ⟨positive, (unwinds.after [a]).then _⟩
    · cases (single_exit last).1

private theorem stmt_task {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List Event} {ok : Bool}
    (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok))
    (positive : n.task ≠ 0) : n'.task ≠ 0 := by
  cases stmt with
  | payload bytes => cases lowered; exact positive
  | mutex r rank | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    exact positive
  | own item => rw [(lowerItem_keeps lowered).task]; exact positive
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    rw [(lowerItems_keeps body whole).task]
    exact Nat.succ_ne_zero _

private theorem stmts_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    (body : List Stmt) :
    ∀ {n n' : Scope} {events pre post : List Event} {ok : Bool}, n.task ≠ 0 →
      lowerStmts sizes ranks n body = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post →
      (t = 0 ∧ Unwinds t pre [] post) ∨ (t ≠ 0 ∧ ∃ rest, Unwinds t pre (.join 0 t :: rest) post) := by
  induction body with
  | nil => intro n n' events pre post ok _ lowered here; cases lowered; simp at here
  | cons stmt rest ih =>
    intro n n' events pre post ok positive lowered here
    simp only [lowerStmts] at lowered
    split at lowered
    · cases lowered
    · rename_i first
      split at lowered
      · cases lowered
      · rename_i kept
        split at lowered <;> cases lowered
        rename_i later
        rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨_, inner, rfl⟩
        · rcases stmt_exit positive first inner with ⟨root, ended, unwinds⟩ | ⟨child, unwinds⟩
          · cases alone ended kept
            cases later
            exact .inl ⟨root, by simpa using unwinds⟩
          · exact .inr ⟨child, _, unwinds.then _⟩
        · rcases ih (stmt_task first positive) later inner with
            ⟨root, unwinds⟩ | ⟨child, rest, unwinds⟩
          · exact .inl ⟨root, unwinds.after _⟩
          · exact .inr ⟨child, rest, unwinds.after _⟩

/-- **Only compiler-emitted cleanup follows a raise.** After an error exit the
trace first unlocks sections the task had entered before, and holds no other event
of that task. After the entry's comes the scope exit of every declared mutex and
payload, and nothing else; after a worker's comes that worker's join. -/
theorem error_exit_is_followed_by_cleanup_only {program : Program} {out : Lowered}
    (lowered : lower program = some out) {t : TaskId} {g : GuardId} {pre post : List Event}
    (here : out.trace = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ Unwinds t pre (scopeExit program.mutexes program.sizes.length) post) ∨
      (t ≠ 0 ∧ ∃ rest, Unwinds t pre (.join 0 t :: rest) post) := by
  simp only [lower] at lowered
  split at lowered
  · split at lowered <;> cases lowered
    rename_i body
    rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨before, last, _⟩
    · rcases stmts_exit program.body Nat.one_ne_zero body inner with
        ⟨root, unwinds⟩ | ⟨child, rest, unwinds⟩
      · exact .inl ⟨root, unwinds.then _⟩
      · exact .inr ⟨child, _, unwinds.then _⟩
    · have : Event.errorExit t g ∈ scopeExit program.mutexes program.sizes.length := by
        rw [last]; simp
      simp [scopeExit] at this
  · cases lowered

/-! ## An announced acquisition is performed -/

/-- `events` performs what `waiting` and its own announcements call for, except
what is still open afterwards in `after`. -/
structure Settles (waiting : List (TaskId × MutexId)) (events : List Event)
    (after : List (TaskId × MutexId)) : Prop where
  before : ∀ t m, (t, m) ∈ waiting → (∃ g, .lock t m g ∈ events) ∨ (t, m) ∈ after
  own : ∀ pre t m post, events = pre ++ .registerWaiter t m :: post →
    (∃ g, .lock t m g ∈ post) ∨ (t, m) ∈ after

private theorem Settles.nil (waiting : List (TaskId × MutexId)) : Settles waiting [] waiting :=
  ⟨fun _ _ h => .inr h, fun _ _ _ _ h => by simp at h⟩

/-- Events that announce nothing. -/
private theorem Settles.silent {waiting : List (TaskId × MutexId)} {e : Event}
    (quiet : ∀ t m, e ≠ .registerWaiter t m) : Settles waiting [e] waiting :=
  ⟨fun _ _ h => .inr h, fun pre t m post h => by
    cases pre with
    | nil => cases h; exact absurd rfl (quiet t m)
    | cons a pre => simp at h⟩

private theorem Settles.announce (waiting : List (TaskId × MutexId)) (t : TaskId) (m : MutexId) :
    Settles waiting [.registerWaiter t m] ((t, m) :: waiting) :=
  ⟨fun _ _ h => .inr (List.mem_cons_of_mem _ h), fun pre t' m' post h => by
    cases pre with
    | nil => cases h; exact .inr List.mem_cons_self
    | cons a pre => simp at h⟩

private theorem Settles.lock (waiting : List (TaskId × MutexId)) (t : TaskId) (m : MutexId)
    (g : GuardId) : Settles waiting [.lock t m g] (acquired waiting t m) :=
  ⟨fun t' m' h => by
    by_cases same : (t', m') = (t, m)
    · cases same; exact .inl ⟨g, List.mem_cons_self⟩
    · exact .inr (List.mem_filter.mpr ⟨h, by simpa using same⟩), fun pre t' m' post h => by
    cases pre with
    | nil => cases h
    | cons a pre => simp at h⟩

private theorem Settles.append {a b c : List (TaskId × MutexId)} {l r : List Event}
    (h : Settles a l b) (h' : Settles b r c) : Settles a (l ++ r) c := by
  refine ⟨fun t m there => ?_, fun pre t m post here => ?_⟩
  · rcases h.before t m there with ⟨g, done⟩ | still
    · exact .inl ⟨g, List.mem_append_left _ done⟩
    · exact (h'.before t m still).imp_left fun ⟨g, done⟩ => ⟨g, List.mem_append_right _ done⟩
  · rcases split_exit here with ⟨post', inner, rfl⟩ | ⟨pre', inner, _⟩
    · rcases h.own _ t m _ inner with ⟨g, done⟩ | still
      · exact .inl ⟨g, List.mem_append_left _ done⟩
      · exact (h'.before t m still).imp_left fun ⟨g, done⟩ => ⟨g, List.mem_append_right _ done⟩
    · exact h'.own _ t m _ inner

private theorem act_settles {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    {σ σ' : Section} {a : Act} {e : Event}
    (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    Settles σ.waiting [e] σ'.waiting := by
  cases a with
  | openRegion | closeRegion => cases lowered; exact .silent (by simp)
  | wait x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact .announce _ _ _
  | closeUnchanged | waitWith x =>
    simp only [lowerAct] at lowered; split at lowered <;> cases lowered; exact .silent (by simp)
  | touch r kind =>
    cases kind <;> (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
                    cases same; exact .silent (by simp))
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same; exact .silent (by simp)
  | assertFact f =>
    obtain ⟨_, _, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    exact .silent (by simp)
  | drop x | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent (by simp)

private theorem leaving_settles {waiting : List (TaskId × MutexId)} (task : TaskId)
    (guard : GuardId) (raises : Bool) : Settles waiting [leaving task guard raises] waiting :=
  .silent (by cases raises <;> simp [leaving])

mutual
private theorem line_settles {names : Names} {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List Event} {ok : Bool},
      lowerLine names task held m guard σ line = some (σ', events, ok) →
      Settles σ.waiting events σ'.waiting := by
  match line with
  | .act a =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact act_settles one
  | .nested m' body raises =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      exact .silent (by simp)
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    exact ((Settles.lock _ task m' _).append (lines_settles body whole)).append
      (leaving_settles task _ raises)
  termination_by structural line
private theorem lines_settles {names : Names} {task : TaskId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List Event} {ok : Bool},
      lowerLines names task held m guard σ body = some (σ', events, ok) →
      Settles σ.waiting events σ'.waiting := by
  match body with
  | [] =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLines] at lowered
    cases lowered; exact .nil _
  | line :: rest =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLines] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (line_settles line first).append (lines_settles rest later)
  termination_by structural body
end

private theorem item_settles {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId} {n n' : Scope} {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem sizes ranks task reach n item = some (n', events, ok)) :
    Settles n.waiting events n'.waiting := by
  cases item with
  | bare r kind | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent (by simp)
  | wait m =>
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    exact .announce _ _ _
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    exact ((Settles.lock _ task m _).append (lines_settles body whole)).append
      (leaving_settles task _ raises)

private theorem items_settles {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId} (items : List Item) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerItems sizes ranks task reach n items = some (n', events, ok) →
      Settles n.waiting events n'.waiting := by
  induction items with
  | nil => intro n n' events ok lowered; cases lowered; exact .nil _
  | cons item rest ih =>
    intro n n' events ok lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (item_settles first).append (ih later)

private theorem stmt_settles {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List Event} {ok : Bool}
    (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok)) :
    Settles n.waiting events n'.waiting := by
  cases stmt with
  | payload bytes => cases lowered; exact .nil _
  | mutex r rank =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    exact .silent (by simp)
  | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    exact .nil _
  | own item => exact item_settles lowered
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    exact ((Settles.silent (e := .spawn 0 n.task) (by simp)).append
      (items_settles body whole)).append (.silent (by simp))

private theorem stmts_settles {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerStmts sizes ranks n body = some (n', events, ok) →
      Settles n.waiting events n'.waiting := by
  induction body with
  | nil => intro n n' events ok lowered; cases lowered; exact .nil _
  | cons stmt rest ih =>
    intro n n' events ok lowered
    simp only [lowerStmts] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (stmt_settles first).append (ih later)

/-- **An announced acquisition is performed.** In an accepted program every
`wait m;` is followed by a section of `m` in the same task. This is what the
rule's list of open announcements means; it says nothing about how long a real
wait takes, or that it ends. -/
theorem accepted_program_acquires_what_it_announces {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) {pre post : List Event} {t : TaskId}
    {m : MutexId} (here : trace = pre ++ .registerWaiter t m :: post) :
    ∃ g, .lock t m g ∈ post := by
  simp only [lower] at lowered
  split at lowered
  · split at lowered
    · cases lowered
    rename_i n events ok body
    obtain ⟨accepted, rfl⟩ := Lowered.mk.inj (Option.some.inj lowered)
    have none := List.isEmpty_iff.mp (Bool.and_eq_true_iff.mp accepted).2
    rcases split_exit here with ⟨post', inner, rfl⟩ | ⟨before, last, _⟩
    · rcases (stmts_settles program.body body).own _ t m _ inner with ⟨g, done⟩ | still
      · exact ⟨g, List.mem_append_left _ done⟩
      · rw [none] at still; cases still
    · have : Event.registerWaiter t m ∈ scopeExit program.mutexes program.sizes.length := by
        rw [last]; simp
      simp [scopeExit] at this
  · cases lowered

/-! ### No statement after a raise -/

/-- Somewhere in a section's body, at any depth, a statement of the task follows
one that ends it. The section's own `raise` is such a statement. -/
inductive Continues (ranked : Bool) : List Line → Prop where
  | follows (pre : List Line) {line next : Line} (post : List Line)
      (ended : line.ends ranked = true) : Continues ranked (pre ++ line :: next :: post)
  | raises (pre : List Line) (m : MutexId) {body : List Line} (post : List Line)
      (ended : ends ranked body = true) :
      Continues ranked (pre ++ .nested m body true :: post)
  | within (pre : List Line) (m : MutexId) {body : List Line} (raises : Bool)
      (post : List Line) (inner : Continues ranked body) :
      Continues ranked (pre ++ .nested m body raises :: post)

private theorem lines_with_refused {names : Names} {task : TaskId} {held : List MutexId}
    {m : MutexId} {guard : GuardId} (pre : List Line) {tail : List Line}
    (refused : ∀ σ, lowerLines names task held m guard σ tail = none) :
    ∀ σ, lowerLines names task held m guard σ (pre ++ tail) = none := by
  induction pre with
  | nil => exact refused
  | cons a pre ih =>
    intro σ
    simp only [List.cons_append, lowerLines]
    split
    · rfl
    · split
      · rfl
      · simp only [ih]

private theorem continued_lines {names : Names} (ranked : names.ranks.isEmpty = false)
    {task : TaskId} {body : List Line} (continued : Continues true body) :
    ∀ held m guard σ, lowerLines names task held m guard σ body = none := by
  induction continued with
  | follows pre post ended =>
    intro held m guard
    refine lines_with_refused pre fun σ => ?_
    simp only [lowerLines]
    split <;> simp [ranked, ended]
  | raises pre m' post ended =>
    intro held m guard
    refine lines_with_refused pre fun σ => ?_
    simp only [lowerLines, lowerLine, ranked, Bool.false_eq_true, ite_false, Bool.not_false,
      ended, Bool.and_self, ite_true]
    split
    · rfl
    · rename_i h
      split at h
      · split at h <;> cases h
      · cases h
  | within pre m' raises post inner ih =>
    intro held m guard
    refine lines_with_refused pre fun σ => ?_
    simp only [lowerLines, lowerLine, ranked, Bool.false_eq_true, ite_false, ih, ite_self]

private theorem items_with_refused {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId} (pre : List Item) {tail : List Item}
    (refused : ∀ n, lowerItems sizes ranks task reach n tail = none) :
    ∀ n, lowerItems sizes ranks task reach n (pre ++ tail) = none := by
  induction pre with
  | nil => exact refused
  | cons a pre ih =>
    intro n
    simp only [List.cons_append, lowerItems]
    split
    · rfl
    · split
      · rfl
      · simp only [ih]

private theorem items_after_raise {sizes : List Nat} {ranks : RankMap} {task : TaskId}
    {reach : Option ResourceId} (pre : List Item) {item next : Item} {post : List Item}
    (raised : item.ends (!ranks.isEmpty) = true) :
    ∀ n, lowerItems sizes ranks task reach n (pre ++ item :: next :: post) = none :=
  items_with_refused pre fun n => by simp only [lowerItems]; split <;> simp [raised]

private theorem continued_item {sizes : List Nat} {ranks : RankMap}
    (ranked : ranks.isEmpty = false) {task : TaskId} {reach : Option ResourceId} {m : MutexId}
    {body : List Line} {raises : Bool}
    (continued : Continues true body ∨ (raises && ends true body) = true) (n : Scope) :
    lowerItem sizes ranks task reach n (.locked m body raises) = none := by
  simp only [lowerItem]
  split
  · rcases continued with continued | ended
    · rw [continued_lines (names := n.names sizes ranks reach) ranked continued]
    · split
      · rfl
      · simp [ranked, ended]
  · rfl

private theorem stmts_with_refused {sizes : List Nat} {ranks : RankMap} (pre : List Stmt)
    {tail : List Stmt} (refused : ∀ n, lowerStmts sizes ranks n tail = none) :
    ∀ n, lowerStmts sizes ranks n (pre ++ tail) = none := by
  induction pre with
  | nil => exact refused
  | cons a pre ih =>
    intro n
    simp only [List.cons_append, lowerStmts]
    split
    · rfl
    · split
      · rfl
      · simp only [ih]

private theorem lower_refused {program : Program}
    (refused : ∀ n, lowerStmts program.sizes program.ranks n program.body = none) :
    lower program = none := by
  simp only [lower, refused, ite_self]

/-- A statement of the entry after one that ends it is refused, whatever
surrounds the two: a declaration too. The section may raise itself, or hold one
that does at any depth. -/
theorem entry_statement_after_a_raise_is_refused {program : Program} (pre post : List Stmt)
    (stmt next : Stmt) (body : program.body = pre ++ stmt :: next :: post)
    (ended : stmt.ends (!program.ranks.isEmpty) = true) : lower program = none :=
  lower_refused <| by
    rw [body]
    exact stmts_with_refused pre fun n => by simp only [lowerStmts]; split <;> simp [ended]

/-- The same inside a worker. -/
theorem worker_statement_after_a_raise_is_refused {program : Program}
    (front back : List Stmt) (crossing : Crossing) (pre post : List Item) (item next : Item)
    (body : program.body = front ++ .worker crossing (pre ++ item :: next :: post) :: back)
    (ended : item.ends (!program.ranks.isEmpty) = true) : lower program = none :=
  lower_refused <| by
    rw [body]
    exact stmts_with_refused front fun n => by
      have inner := fun task reach =>
        items_after_raise (sizes := program.sizes) (task := task) (reach := reach) pre
          (next := next) (post := post) ended
      simp only [lowerStmts, lowerStmt, inner]
      cases crossing.reach n <;> rfl

/-- **No statement of an enclosing section follows an inner raise.** In a section
of the entry of a ranked program, at any depth of nesting, a statement after a
section that raised is refused, and so is the enclosing section's own `raise`. -/
theorem enclosing_statement_after_an_inner_raise_is_refused {program : Program}
    (ranked : program.ranks ≠ []) (pre post : List Stmt) (m : MutexId) (body : List Line)
    (raises : Bool) (whole : program.body = pre ++ .own (.locked m body raises) :: post)
    (continued : Continues true body ∨ (raises && ends true body) = true) :
    lower program = none :=
  lower_refused <| by
    rw [whole]
    exact stmts_with_refused pre fun n => by
      simp only [lowerStmts, lowerStmt, continued_item (by simpa using ranked) continued]

/-- The same in a section of a worker. -/
theorem worker_enclosing_statement_after_an_inner_raise_is_refused {program : Program}
    (ranked : program.ranks ≠ []) (front back : List Stmt) (crossing : Crossing)
    (pre post : List Item) (m : MutexId) (body : List Line) (raises : Bool)
    (whole : program.body =
      front ++ .worker crossing (pre ++ .locked m body raises :: post) :: back)
    (continued : Continues true body ∨ (raises && ends true body) = true) :
    lower program = none :=
  lower_refused <| by
    rw [whole]
    exact stmts_with_refused front fun n => by
      have inner := fun task reach =>
        items_with_refused (sizes := program.sizes) (ranks := program.ranks) (task := task)
          (reach := reach) pre (tail := .locked m body raises :: post) fun n => by
            simp only [lowerItems, continued_item (by simpa using ranked) continued]
      simp only [lowerStmts, lowerStmt, inner]
      cases crossing.reach n <;> rfl

/-! ## Named programs -/

/-- A section body without a nested section. -/
def plain (acts : List Act) : List Line := acts.map .act

/-- The write-then-read guard fixture of `compiler/tests/checked_mutex_guards.rs`. -/
theorem guarded_program_lowers_to_the_recorded_trace :
    lower ⟨[.payload 4, .mutex 1 none, .own (.locked 1 (plain [.openRegion, .touch 1 .write, .closeRegion,
      .touch 1 .read]) false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .openInvariant 0 1,
       .access 0 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 0 1 1,
       .access 0 ⟨1, 0, 4⟩ .read (some 1), .unlock 0 1, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide +kernel

/-- Two payloads under two mutexes, the second declared after a section: a
worker's section runs as the worker, a close names its own mutex's invariant, and
scope exit retires both mutexes and then both payloads, latest first. -/
theorem two_mutex_program_lowers_to_its_whole_trace :
    lower ⟨[.payload 4, .mutex 1 none, .own (.locked 1 (plain [.touch 1 .read]) false), .payload 8,
      .own (.bare 2 .write), .mutex 2 none,
      .worker (.share 2 2) [.locked 2 (plain [.openRegion, .touch 2 .write, .closeRegion]) false],
      .own (.locked 1 (plain [.touch 1 .read]) false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .access 0 ⟨1, 0, 4⟩ .read (some 1),
       .unlock 0 1, .access 0 ⟨2, 0, 8⟩ .write none, .createMutex 0 2 [⟨2, 0, 8⟩] 2,
       .spawn 0 1, .lock 1 2 2, .openInvariant 1 2, .access 1 ⟨2, 0, 8⟩ .write (some 2),
       .closeInvariant 1 2 2, .unlock 1 2, .join 0 1, .lock 0 1 3,
       .access 0 ⟨1, 0, 4⟩ .read (some 3), .unlock 0 3, .destroyMutex 0 2, .destroyMutex 0 1,
       .destroy 0 2, .destroy 0 1]⟩ := by
  decide +kernel

/-- Each assertion mints a fresh identity, and a use names the latest one. The
declaration's own identity, 1, is never asserted. -/
theorem fact_program_lowers_to_fresh_identities :
    lower ⟨[.payload 4, .mutex 1 none, .fact 1,
      .own (.locked 1 (plain [.assertFact 1, .useFact 1, .assertFact 1, .useFact 1]) false)]⟩ =
      some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .assertFact 0 1 ⟨1, 0, 4⟩ 2, .useFact 0 2,
       .assertFact 0 1 ⟨1, 0, 4⟩ 3, .useFact 0 3, .unlock 0 1, .destroyMutex 0 1,
       .destroy 0 1]⟩ := by
  decide +kernel

/-- A raise ends its own task only: the entry goes on after joining a worker
that raised. -/
theorem entry_continues_after_a_worker_raises :
    lower ⟨[.payload 4, .mutex 1 none, .worker (.share 1 1) [.locked 1 [] true],
      .own (.locked 1 [] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .lock 1 1 1, .errorExit 1 1, .join 0 1,
       .lock 0 1 2, .unlock 0 2, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide +kernel

/-- A fact lasts until its payload is written, a written region closes, or its
section ends, whichever is first. One asserted after a write is usable until the
next write or the close. -/
theorem fact_lifetimes :
    ([[.assertFact 1, .openRegion, .touch 1 .read, .closeUnchanged, .useFact 1],
      [.assertFact 1, .openRegion, .touch 1 .read, .closeRegion, .useFact 1],
      [.openRegion, .touch 1 .write, .assertFact 1, .useFact 1, .closeRegion],
      [.openRegion, .touch 1 .write, .closeRegion, .assertFact 1, .useFact 1]] :
        List (List Act)).all
      (fun acts => (lower ⟨[.payload 4, .mutex 1 none, .fact 1, .own (.locked 1 (plain acts) false)]⟩).map
        Lowered.accepted == some true) = true ∧
    ([[.useFact 1],
      [.assertFact 1, .openRegion, .touch 1 .write, .useFact 1, .closeRegion],
      [.openRegion, .touch 1 .write, .assertFact 1, .touch 1 .write, .useFact 1, .closeRegion],
      [.assertFact 1, .openRegion, .touch 1 .write, .closeRegion, .useFact 1],
      [.openRegion, .touch 1 .write, .assertFact 1, .closeRegion, .useFact 1]] :
        List (List Act)).all
      (fun acts => (lower ⟨[.payload 4, .mutex 1 none, .fact 1, .own (.locked 1 (plain acts) false)]⟩).map
        Lowered.accepted == some false) = true := by
  decide +kernel

/-- One defect each: the trace is stated and refused. Every program declares two
payloads, a mutex over each, and a fact about each. -/
theorem defective_programs_are_not_accepted :
    ([[.own (.locked 1 (plain [.touch 1 .write]) false)],
      [.own (.locked 1 (plain [.openRegion, .touch 1 .write]) false)],
      [.own (.locked 1 (plain [.openRegion, .touch 1 .write]) true)],
      [.own (.locked 1 (plain [.openRegion, .openRegion, .closeRegion]) false)],
      [.own (.locked 1 (plain [.closeRegion]) false)],
      [.own (.locked 1 (plain [.borrow 0 1]) false)],
      [.own (.locked 1 (plain [.touch 2 .read]) false)],
      [.own (.locked 2 (plain [.borrow 0 1, .drop 0]) false)],
      [.own (.locked 1 (plain [.assertFact 2]) false)],
      [.own (.locked 1 (plain [.assertFact 1]) false), .own (.locked 1 (plain [.useFact 1]) false)],
      [.worker .plain [.locked 1 (plain [.assertFact 1]) false], .own (.useFact 1)],
      [.mutex 1 none],
      [.own (.bare 1 .read)],
      [.payload 4, .worker .plain [.bare 3 .read]],
      [.worker (.share 1 1) [.bare 1 .write]]] : List (List Stmt)).all
      (fun body => (lower ⟨[.payload 4, .payload 8, .mutex 1 none, .mutex 2 none, .fact 1, .fact 2] ++
        body⟩).map Lowered.accepted == some false) = true := by
  decide +kernel

/-- One defect each: the lowering states no trace. -/
theorem unstatable_programs_are_refused :
    ([[.own (.locked 1 (plain [.closeUnchanged]) false)],
      [.own (.locked 1 (plain [.openRegion, .touch 1 .write, .closeUnchanged]) false)],
      [.own (.locked 1 (plain [.openRegion, .assertFact 1, .closeUnchanged]) false)],
      [.own (.locked 1 (plain [.borrow 0 1, .drop 0, .borrow 0 1, .drop 0]) false)],
      [.own (.locked 1 (plain [.drop 0]) false)],
      [.own (.locked 1 (plain [.borrow 0 1, .drop 0, .drop 0]) false)],
      [.own (.locked 1 [] true), .own (.locked 1 [] false)],
      [.own (.locked 1 [] true), .payload 4],
      [.own (.locked 3 [] false)],
      [.own (.locked 1 (plain [.touch 3 .read]) false)],
      [.own (.locked 1 (plain [.useFact 3]) false)],
      [.own (.bare 3 .read), .payload 4],
      [.mutex 3 none], [.fact 3], [.payload 0], [.payload bytesLimit],
      [.worker (.share 1 2) []],
      [.worker (.share 1 3) []],
      [.worker (.share 1 1) [.locked 2 (plain [.touch 2 .read]) false]],
      [.worker (.share 1 1) [.locked 2 (plain [.assertFact 2]) false]]] : List (List Stmt)).all
      (fun body => lower ⟨[.payload 4, .payload 8, .mutex 1 none, .mutex 2 none, .fact 1, .fact 2] ++
        body⟩ == none) = true := by
  decide +kernel

/-- A nested section of a ranked program: the inner lock is taken while the outer
is held, the inner section relies on a fact its enclosing guard keeps, and the two
unlock in reverse order. -/
theorem nested_program_lowers_to_its_whole_trace :
    lower ⟨[.payload 4, .payload 8, .mutex 1 (some 1), .mutex 2 (some 5), .fact 1,
      .own (.locked 1 [.act (.assertFact 1), .act .openRegion,
        .nested 2 (plain [.touch 2 .read, .useFact 1]) false, .act (.touch 1 .write),
        .act .closeRegion] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .createMutex 0 2 [⟨2, 0, 8⟩] 2, .lock 0 1 1,
       .assertFact 0 1 ⟨1, 0, 4⟩ 2, .openInvariant 0 1, .lock 0 2 2,
       .access 0 ⟨2, 0, 8⟩ .read (some 2), .useFact 0 2, .unlock 0 2,
       .access 0 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 0 1 1, .unlock 0 1,
       .destroyMutex 0 2, .destroyMutex 0 1, .destroy 0 2, .destroy 0 1]⟩ := by
  decide +kernel

/-- A raise two sections deep releases its own lock; the two sections around it
unlock, and the worker is joined. -/
theorem inner_raise_unwinds_the_enclosing_sections :
    lower ⟨[.payload 4, .payload 4, .payload 4, .mutex 1 (some 1), .mutex 2 (some 2),
      .mutex 3 (some 3),
      .worker .plain [.locked 1 [.nested 2 [.nested 3 [] true] false] false],
      .own (.locked 3 [] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .createMutex 0 2 [⟨2, 0, 4⟩] 2,
       .createMutex 0 3 [⟨3, 0, 4⟩] 3, .spawn 0 1, .lock 1 1 1, .lock 1 2 2, .lock 1 3 3,
       .errorExit 1 3, .unlock 1 2, .unlock 1 1, .join 0 1, .lock 0 3 4, .unlock 0 4,
       .destroyMutex 0 3, .destroyMutex 0 2, .destroyMutex 0 1, .destroy 0 3, .destroy 0 2,
       .destroy 0 1]⟩ := by
  decide +kernel

/-- Without a declared rank a nested section is stated as an unsupported
construct, whatever its body does, and refused. -/
theorem unranked_nested_section_is_unsupported :
    lower ⟨[.payload 4, .payload 4, .mutex 1 none, .mutex 2 none,
      .own (.locked 1 [.nested 2 [] true, .act (.touch 1 .read)] false)]⟩ = some ⟨false,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .createMutex 0 2 [⟨2, 0, 4⟩] 2, .lock 0 1 1,
       .unsupportedConstruct 0, .access 0 ⟨1, 0, 4⟩ .read (some 1), .unlock 0 1,
       .destroyMutex 0 2, .destroyMutex 0 1, .destroy 0 2, .destroy 0 1]⟩ := by
  decide +kernel

/-- Which nestings are accepted, with ranks 1 and 5 on mutexes 1 and 2 over
payloads 1 and 2, and a fact about each. -/
theorem nested_sections_accepted_and_not :
    let program := fun body : List Line => lower ⟨[.payload 4, .payload 8,
      .mutex 1 (some 1), .mutex 2 (some 5), .fact 1, .fact 2, .own (.locked 1 body false)]⟩
    -- an outer fact is usable inside, and still after; the outer region stays open
    ([[.act (.assertFact 1), .nested 2 [] false, .act (.useFact 1)],
      [.act .openRegion, .nested 2 (plain [.openRegion, .touch 2 .write, .closeRegion]) false,
        .act .closeRegion],
      [.act (.borrow 0 1), .nested 2 (plain [.borrow 0 2, .drop 0]) false, .act (.drop 0)]] :
        List (List Line)).all (fun body => (program body).map Lowered.accepted == some true) ∧
    -- an inner fact ends with its section; an outer payload, region or mutex is not
    -- the inner section's; an inner borrow does not outlive its section
    ([[.nested 2 (plain [.assertFact 2]) false, .act (.useFact 2)],
      [.act .openRegion, .act (.touch 1 .write), .act (.assertFact 1), .act (.touch 1 .write),
        .nested 2 (plain [.useFact 1]) false, .act .closeRegion],
      [.nested 2 (plain [.touch 1 .read]) false],
      [.act .openRegion, .nested 2 (plain [.touch 2 .write]) false, .act .closeRegion],
      [.nested 1 [] false],
      [.nested 2 (plain [.borrow 0 2]) false]] :
        List (List Line)).all (fun body => (program body).map Lowered.accepted == some false) ∧
    -- refused by the lowering: a statement after an inner raise, an enclosing
    -- raise after one, a region the nested section made undecidable, an outer
    -- borrow dropped inside
    ([[.nested 2 [] true, .act (.touch 1 .read)],
      [.nested 2 [.nested 2 [] true] true],
      [.act .openRegion, .nested 2 [] false, .act .closeUnchanged],
      [.act (.borrow 0 1), .nested 2 (plain [.drop 0]) false],
      [.nested 3 [] false]] :
        List (List Line)).all (fun body => program body == none) := by
  decide +kernel

/-- The rank rule: a nested mutex ranks strictly above every held one, and a
program that ranks one mutex ranks all. Listed: the two ranks, and acceptance. -/
theorem nesting_follows_the_declared_ranks :
    ([(some 1, some 2, true), (some 0, some 4294967295, true), (some 2, some 2, false),
      (some 2, some 1, false), (some 1, none, false), (none, some 1, false),
      (none, none, false)] : List (Option Nat × Option Nat × Bool)).all
      (fun (a, b, accepted) => (lower ⟨[.payload 4, .payload 8, .mutex 1 a, .mutex 2 b,
        .own (.locked 1 [.nested 2 [] false] false)]⟩).map Lowered.accepted == some accepted) ∧
    lower ⟨[.payload 4, .mutex 1 (some bytesLimit)]⟩ = none := by
  decide +kernel

/-- A worker announces twice and then acquires once, and the entry announces inside
one section what it acquires in the next. -/
theorem waiting_program_lowers_to_its_whole_trace :
    lower ⟨[.payload 4, .mutex 1 none,
      .worker .plain [.wait 1, .wait 1, .locked 1 (plain [.touch 1 .read]) false],
      .own (.locked 1 (plain [.wait 1]) false), .own (.locked 1 [] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .registerWaiter 1 1, .registerWaiter 1 1,
       .lock 1 1 1, .access 1 ⟨1, 0, 4⟩ .read (some 1), .unlock 1 1, .join 0 1,
       .lock 0 1 2, .registerWaiter 0 1, .unlock 0 2, .lock 0 1 3, .unlock 0 3,
       .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide +kernel

/-- Which announcements are accepted: each needs a later section of that mutex in
the same task. A condition-variable wait is stated and refused, and a wait for a
mutex not declared yet is not stated. -/
theorem announcements_accepted_and_not :
    let program := fun body : List Stmt => lower ⟨[.payload 4, .payload 8, .mutex 1 none,
      .mutex 2 none] ++ body⟩
    let take := fun m : MutexId => Item.locked m [] false
    ([[.own (.wait 1), .own (take 1)],
      [.own (.wait 1), .worker .plain [take 1], .own (take 1)],
      [.own (.wait 1), .own (.wait 2), .own (take 2), .own (take 1)],
      [.own (.wait 1), .own (.locked 1 [] true)]] :
        List (List Stmt)).all (fun body => (program body).map Lowered.accepted == some true) ∧
    ([[.own (.wait 1)], [.own (take 1), .own (.wait 1)],
      [.own (.wait 1), .own (take 2)],
      [.own (.wait 1), .worker .plain [take 1]],
      [.worker .plain [.wait 1], .own (take 1)],
      [.own (.locked 1 (plain [.wait 1]) false)],
      [.own (.locked 1 (plain [.waitWith 1]) false)]] :
        List (List Stmt)).all (fun body => (program body).map Lowered.accepted == some false) ∧
    ([[.own (.wait 3), .payload 4, .mutex 3 none, .own (take 3)],
      [.own (.locked 1 (plain [.waitWith 3]) false)],
      [.own (.locked 1 (plain [.openRegion, .wait 2, .closeUnchanged]) false), .own (take 2)]] :
        List (List Stmt)).all (fun body => program body == none) := by
  decide +kernel

end QCore.SourceMutexTrace
