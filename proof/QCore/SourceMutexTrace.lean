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
MUTEX-SOURCE-TRACE-REMAINING-FORMS: a lowering from a source AST of the
`source.mutex.guard.v1` route to its checked trace, and the theorem that the checker
model accepts the trace of every accepted program: `runProgram`, which is
`run`, or `runRanked` where the program declares lock ranks, and the opt-in growth.

The fragment (`Program`) is the statement list of the entry's one
`thread scope`. Each statement is one of

    let p = protected BYTES;             -- any number of payloads
    let m = mutex guards p;              -- any number of mutexes
    let m = mutex rank N guards p;       -- with a declared lock rank
    let f = fact p;                      -- any number of guard-scoped facts
    read p;  write p;  use f;            -- naming no guard
    wait m;                              -- an announced acquisition
    with lock m as g { … }               -- a critical section
    thread scope c { … }                 -- a worker
    thread scope c share p under m { … }

in any order: a declaration may follow a section or a worker. A worker holds
critical sections, statements that name no guard, and workers of its own. A critical
section holds `open`, `close`, `close … unchanged`, `grow`, guarded reads and writes,
borrows, borrow drops, fact assertions, fact uses, waits and further critical
sections, and may end in a typed-error exit, which must then be the last statement of
its task. Programs are unbounded in every list and in both depths of nesting.
`protected TYPE` and a worker created inside a critical section, guard-local or not,
are outside it.

A worker that declares `share p under m` reaches the payload `p` and no other, and
neither does any worker created below it (`a_declared_crossing_bounds_its_subtree`).

`grow g guards p;` puts a further payload under the mutex of the section, from then
on and in every later section. Only the entry may, in an open region, and over a
payload no mutex guards. A write, a growth and a close end the facts about the
payloads they overwrite, and no other: a fact about one payload of a mutex outlives a
write of another, as in the Rust checker, which keeps each fact's interval.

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
  /-- `grow g guards p;` -/
  | grow (payload : ResourceId)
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

/-- What a worker's header says about the payload it reaches. -/
inductive Crossing where
  /-- `thread scope c { … }` -/
  | plain
  /-- `thread scope c share p under m { … }`. It adds no event. -/
  | share (payload : ResourceId) (mutex : MutexId)
  deriving DecidableEq, BEq, Repr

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
  /-- A task this one creates where the block opens and joins where it closes. -/
  | worker (crossing : Crossing) (body : List Item)
  deriving BEq, Repr

/-- The statement is a critical section that raises, or a section inside it does. A
worker's raise ends the worker only. -/
def Item.ends (ranked : Bool) : Item → Bool
  | .locked _ body raises => raises || QCore.SourceMutexTrace.ends ranked body
  | _ => false

inductive Stmt where
  /-- `let p = protected BYTES;` -/
  | payload (bytes : Nat)
  /-- `let m = mutex guards p;` or `let m = mutex rank N guards p;` -/
  | mutex (payload : ResourceId) (rank : Option Nat)
  /-- `let f = fact p;` -/
  | fact (payload : ResourceId)
  | own (item : Item)
  deriving BEq, Repr

/-- A worker of the entry. -/
@[match_pattern] abbrev Stmt.worker (crossing : Crossing) (body : List Item) : Stmt :=
  .own (.worker crossing body)

/-- The entry itself raises here. -/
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

/-- Which mutex guards which payload, latest first. -/
abbrev Guarding := List (MutexId × ResourceId)

/-- What the declared mutexes guard at one point of the program. `pairs` holds the
declared payload of each mutex and the ones it grew over, and `predicates` the
invariant identities a declaration or a growth gave it, both latest first. -/
structure Shape where
  mutexes : Nat := 0
  pairs : Guarding := []
  predicates : List (MutexId × InvariantId) := []
  deriving DecidableEq, Repr

/-- The identity the next declaration or growth gives a mutex's invariant. -/
def Shape.next (S : Shape) : InvariantId := S.predicates.length + 1

/-- Some mutex guards the payload. -/
def Shape.guarded (S : Shape) (r : ResourceId) : Bool := S.pairs.any fun e => e.2 == r

/-- Every invariant identity mutex `m` has had, latest first. -/
def Shape.carried (S : Shape) (m : MutexId) : List InvariantId :=
  (S.predicates.filter fun e => e.1 == m).map Prod.snd

/-- The invariant a close of `m` restores. -/
def Shape.predicate (S : Shape) (m : MutexId) : InvariantId := (S.carried m).headD 0

/-- The payload `m` was declared over. -/
def Shape.declared (S : Shape) (m : MutexId) : Option ResourceId :=
  ((S.pairs.filter fun e => e.1 == m).getLast?).map Prod.snd

/-- `let m = mutex guards r;` -/
def Shape.declare (S : Shape) (r : ResourceId) : Shape :=
  ⟨S.mutexes + 1, (S.mutexes + 1, r) :: S.pairs, (S.mutexes + 1, S.next) :: S.predicates⟩

/-- `grow g guards r;` in a section of `m`. -/
def Shape.grow (S : Shape) (m : MutexId) (r : ResourceId) : Shape :=
  ⟨S.mutexes, (m, r) :: S.pairs, (m, S.next) :: S.predicates⟩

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
a read or a fact use. `wrote` lists the payloads written or grown over since
`open`, and `established` which facts this section asserted and no write, growth or
close has ended. `shape` is what the mutexes guard now.
`enclosing` are the facts that the sections around this one keep established,
`nextGuard` names the next section's guard, and `waiting` lists the acquisitions
announced and not yet performed, by any task. -/
structure Section where
  region : Option Bool
  wrote : List ResourceId
  bound : List Nat
  live : List (Nat × BorrowId)
  nextBorrow : BorrowId
  established : List Nat
  facts : List FactName
  nextFact : FactId
  enclosing : List Nat
  nextGuard : GuardId
  waiting : List (TaskId × MutexId)
  shape : Shape
  deriving DecidableEq, Repr

/-- A statement other than a read or a fact use ends the read-only reading of
the region. -/
def Section.spoil (σ : Section) : Section := { σ with region := σ.region.map fun _ => false }

/-- The established facts about none of these payloads. -/
def Section.apart (σ : Section) (payloads : List ResourceId) : List Nat :=
  σ.established.filter fun f =>
    (denotes σ.facts f).all fun entry => !payloads.contains entry.about

/-- Closing the region ends the established facts about a payload it wrote or grew
over: the ones asserted since. -/
def Section.shut (σ : Section) : Section :=
  { σ with region := none, wrote := [], established := σ.apart σ.wrote }

/-- The announcements still open once `task` has acquired `m`. -/
def acquired (waiting : List (TaskId × MutexId)) (task : TaskId) (m : MutexId) :
    List (TaskId × MutexId) := waiting.filter (· != (task, m))

/-- A nested section of `m` starts closed, with nothing bound. It may rely on what
the sections around it established. -/
def Section.enter (σ : Section) (task : TaskId) (m : MutexId) : Section :=
  { region := none, wrote := [], bound := [], live := [], nextBorrow := σ.nextBorrow
    established := [], facts := σ.facts, nextFact := σ.nextFact
    enclosing := σ.established ++ σ.enclosing, nextGuard := σ.nextGuard + 1
    waiting := acquired σ.waiting task m, shape := σ.shape }

/-- Back in the enclosing section: its own region, borrows and facts are as they
were, except that its region no longer reads as read-only. -/
def Section.resume (σ τ : Section) : Section :=
  { σ.spoil with nextBorrow := τ.nextBorrow, facts := τ.facts, nextFact := τ.nextFact
                 nextGuard := τ.nextGuard, waiting := τ.waiting, shape := τ.shape }

/-- The names a section sees that nothing inside it changes: the payloads declared
so far, the declared lock ranks, and the one payload a declared crossing reaches,
if there is one. -/
structure Names where
  sizes : List Nat
  ranks : RankMap
  payloads : Nat
  reach : Option ResourceId

/-- A payload name, or a refusal: undeclared, or outside the declared crossing. -/
def Names.resolve (names : Names) (r : ResourceId) : Option Footprint :=
  if (1 ≤ r ∧ r ≤ names.payloads) ∧ names.reach.all (· == r) = true then
    some (cell names.sizes r) else none

/-- Lower one plain statement. `none` is a refusal by the lowering. -/
def lowerAct (names : Names) (task : TaskId) (mutex : MutexId) (guard : GuardId) (σ : Section) :
    Act → Option (Section × ProgramEvent)
  | .openRegion => some ({ σ with region := some true }, .openInvariant task guard)
  | .closeRegion => some (σ.shut, .closeInvariant task guard (σ.shape.predicate mutex))
  | .closeUnchanged =>
      if σ.region = some true then some (σ.shut, .closeUnwritten task guard) else none
  | .touch r .read =>
      (names.resolve r).map fun f => (σ, .access task f .read (some guard))
  | .touch r .write =>
      (names.resolve r).map fun f =>
        ({ σ.spoil with wrote := r :: σ.wrote, established := σ.apart [r] },
          .access task f .write (some guard))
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
  | .grow r =>
      (names.resolve r).map fun f =>
        ({ σ.spoil with wrote := r :: σ.wrote, established := σ.apart [r]
                        shape := σ.shape.grow mutex r },
          .growProtection task guard f σ.shape.next)
  | .wait m =>
      if m ∈ ids σ.shape.mutexes then
        some ({ σ.spoil with waiting := (task, m) :: σ.waiting }, .registerWaiter task m)
      else none
  | .waitWith m =>
      if m ∈ ids σ.shape.mutexes then some (σ.spoil, .unsupportedConstruct task) else none

/-- The acceptance rule for one plain statement: open a closed region, close or
write only an open one, reach only the payload this section's mutex guards, and
rely only on a fact this section or one around it established. Only the entry grows
what its mutex guards, in an open region and over a payload no mutex guards. An
announcement is judged at the end of the program (`lower`). -/
def admits (task : TaskId) (mutex : MutexId) (σ : Section) : Act → Bool
  | .openRegion => σ.region.isNone
  | .closeRegion => σ.region.isSome
  | .touch r .read => σ.shape.pairs.contains (mutex, r)
  | .touch r .write => σ.shape.pairs.contains (mutex, r) && σ.region.isSome
  | .borrow _ r => σ.shape.pairs.contains (mutex, r)
  | .assertFact f =>
      (denotes σ.facts f).any fun entry => σ.shape.pairs.contains (mutex, entry.about)
  | .useFact f => σ.established.contains f || σ.enclosing.contains f
  | .grow r => task == 0 && σ.region.isSome && !σ.shape.guarded r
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
def leaving (task : TaskId) (guard : GuardId) (raises : Bool) : ProgramEvent :=
  if raises then .errorExit task guard else .unlock task guard

/-- The borrow name a line binds in its own block. -/
def Line.binds : Line → List Nat
  | .act (.borrow x _) => [x]
  | _ => []

mutual
/-- Every name of the line resolves. This is all that is asked of a nested
section the program states without a rank: `visible` are the borrow names bound
so far, and `bound` the ones of the same block. -/
def Line.resolves (names : Names) (mutexes : Nat) (facts : List FactName) (visible bound : List Nat) :
    Line → Bool
  | .act (.touch r _) | .act (.grow r) => decide (1 ≤ r ∧ r ≤ names.payloads)
  | .act (.borrow x r) => !bound.contains x && decide (1 ≤ r ∧ r ≤ names.payloads)
  | .act (.drop x) => visible.contains x
  | .act (.assertFact f) => (denotes facts f).isSome
  | .act (.useFact f) => (denotes facts f).isSome
  | .act (.wait m) | .act (.waitWith m) => decide (m ∈ ids mutexes)
  | .act _ => true
  | .nested m body _ =>
      decide (m ∈ ids mutexes) && resolves names mutexes facts visible [] body
  termination_by structural line => line
def resolves (names : Names) (mutexes : Nat) (facts : List FactName) (visible bound : List Nat) :
    List Line → Bool
  | [] => true
  | line :: rest => line.resolves names mutexes facts visible bound &&
      resolves names mutexes facts (line.binds ++ visible) (line.binds ++ bound) rest
  termination_by structural body => body
end

mutual
/-- Lower one line of a section over `mutex`, of a task that also holds the
mutexes `held`: the section after it, the events, and acceptance. -/
def lowerLine (names : Names) (task : TaskId) (held : List MutexId) (mutex : MutexId)
    (guard : GuardId) (σ : Section) : Line → Option (Section × List ProgramEvent × Bool)
  | .act act =>
      (lowerAct names task mutex guard σ act).map fun out =>
        (out.1, [out.2], admits task mutex σ act)
  | .nested m body raises =>
      if names.ranks.isEmpty then
        if (Line.nested m body raises).resolves names σ.shape.mutexes σ.facts σ.bound σ.bound then
          some (σ.spoil, [.unsupportedConstruct task], false)
        else none
      else if m ∈ ids σ.shape.mutexes then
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
    (guard : GuardId) (σ : Section) : List Line → Option (Section × List ProgramEvent × Bool)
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
  shape : Shape := {}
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
  ⟨sizes, ranks, n.payloads, reach⟩

/-- A section of `m` starts closed, with nothing bound and no fact established. -/
def Scope.enter (n : Scope) (task : TaskId) (m : MutexId) : Section :=
  ⟨none, [], [], [], n.borrow, [], n.facts, n.fact, [], n.guard + 1,
    acquired n.waiting task m, n.shape⟩

/-- What a section leaves behind. A fact name keeps the identity it denotes. -/
def Scope.leave (n : Scope) (σ : Section) : Scope :=
  { n with guard := σ.nextGuard, borrow := σ.nextBorrow, facts := σ.facts, fact := σ.nextFact
           waiting := σ.waiting, shape := σ.shape }

/-- What a worker may reach, or a refusal, inside a task that may reach `outer`. A
worker that declares no crossing reaches what its creator does. A declared crossing
does not nest, and the mutex it names must be declared over the payload it names: a
payload the mutex grew over is not. -/
def Crossing.reach (n : Scope) (outer : Option ResourceId) :
    Crossing → Option (Option ResourceId)
  | .plain => some outer
  | .share r m => if outer = none ∧ n.shape.declared m = some r then some (some r) else none

mutual
/-- Lower one task statement. Without a guard, only the entry reaches a payload,
and only one no mutex guards yet; no fact is usable. -/
def lowerItem (sizes : List Nat) (ranks : RankMap) (task : TaskId) (reach : Option ResourceId)
    (n : Scope) : Item → Option (Scope × List ProgramEvent × Bool)
  | .bare r kind =>
      ((n.names sizes ranks reach).resolve r).map fun f =>
        (n, [.access task f kind none], task == 0 && !n.shape.guarded r)
  | .useFact f =>
      (denotes n.facts f).map fun entry => (n, [.useFact task entry.current], false)
  | .wait m =>
      if m ∈ ids n.shape.mutexes then
        some ({ n with waiting := (task, m) :: n.waiting }, [.registerWaiter task m], true)
      else none
  | .locked mutex body raises =>
      if mutex ∈ ids n.shape.mutexes then
        match lowerLines (n.names sizes ranks reach) task [] mutex n.guard (n.enter task mutex)
          body with
        | none => none
        | some (σ, events, ok) =>
            if raises && ends (!ranks.isEmpty) body then none else
            some (n.leave σ, .lock task mutex n.guard :: events ++ [leaving task n.guard raises],
              ok && σ.settled)
      else none
  | .worker crossing body =>
      match crossing.reach n reach with
      | none => none
      | some reach' =>
          match lowerItems sizes ranks n.task reach' { n with task := n.task + 1 } body with
          | none => none
          | some (n', events, ok) =>
              some (n', .spawn task n.task :: events ++ [.join task n.task], ok)
  termination_by structural item => item
/-- Lower one task's statements. A raise ends its task, so a statement after a
raising section is refused by the lowering. -/
def lowerItems (sizes : List Nat) (ranks : RankMap) (task : TaskId)
    (reach : Option ResourceId) (n : Scope) : List Item → Option (Scope × List ProgramEvent × Bool)
  | [] => some (n, [], true)
  | item :: rest =>
      match lowerItem sizes ranks task reach n item with
      | none => none
      | some (n', events, ok) =>
          if item.ends (!ranks.isEmpty) && !rest.isEmpty then none else
          match lowerItems sizes ranks task reach n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')
  termination_by structural items => items
end

/-- Lower one statement of the entry. A mutex over a payload another mutex
already guards is stated and refused, and so is one without a rank in a program
that declares ranks. -/
def lowerStmt (sizes : List Nat) (ranks : RankMap) (n : Scope) :
    Stmt → Option (Scope × List ProgramEvent × Bool)
  | .payload _ => some ({ n with payloads := n.payloads + 1 }, [], true)
  | .mutex r _ =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with shape := n.shape.declare r },
          [.createMutex 0 (n.shape.mutexes + 1) [cell sizes r] n.shape.next],
          (ranks.isEmpty || (rankOf ranks (n.shape.mutexes + 1)).isSome) && !n.shape.guarded r)
      else none
  | .fact r =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with factNames := n.factNames + 1, fact := n.fact + 1
                       facts := ⟨n.factNames + 1, r, n.fact⟩ :: n.facts }, [], true)
      else none
  | .own item => lowerItem sizes ranks 0 none n item

/-- Lower the entry's statements, under the same rule for its own raise. -/
def lowerStmts (sizes : List Nat) (ranks : RankMap) (n : Scope) :
    List Stmt → Option (Scope × List ProgramEvent × Bool)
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
def scopeExit (mutexes payloads : Nat) : List ProgramEvent :=
  (ids mutexes).reverse.map (.destroyMutex 0) ++ (ids payloads).reverse.map (.destroy 0)

/-- A lowered program: its whole trace, and whether the fragment accepts it. -/
structure Lowered where
  accepted : Bool
  trace : List ProgramEvent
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

/-! ## The decision: `runProgram`, under the declared ranks -/

/-- Every mutex the trace creates has a declared rank (the Rust checker's R1). -/
def placed (ranks : RankMap) (trace : List ProgramEvent) : Bool :=
  trace.all fun
    | .createMutex _ m _ _ => (rankOf ranks m).isSome
    | _ => true

/-- The checker model's run of a trace under the program's ranks. Without a rank
the discipline is off. -/
def runs (ranks : RankMap) (s : State) (trace : List ProgramEvent) : Option State :=
  if ranks.isEmpty || placed ranks trace then runProgram ranks s trace else none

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

/-- The intervals of `m`: its declared payload, then what it grew over, in order. -/
def Shape.protects (S : Shape) (sizes : List Nat) (m : MutexId) : List Footprint :=
  ((S.pairs.filter fun e => e.1 == m).map fun e => cell sizes e.2).reverse

def mutexRecord (sizes : List Nat) (p : Past) (S : Shape) (held : Held) (m : MutexId) :
    MutexRecord :=
  ⟨m, S.protects sizes m, S.predicate m, S.carried m, 0, held m, p.waiters m, p.released m,
    p.observed m⟩

/-- Who holds payload `r`: the mutex that guards it, or the entry. -/
def owner (L : Guarding) (r : ResourceId) : Custodian :=
  ((L.find? fun e => e.2 == r).map Prod.fst).elim (.task 0) .mutex

def holding (sizes : List Nat) (L : Guarding) (r : ResourceId) : Holding :=
  ⟨owner L r, cell sizes r, fullAccess⟩

/-- The state while the scope is open: the declared mutexes are live, guard what `S`
says, and are held as `held` says. -/
def during (sizes : List Nat) (active : List TaskId) (p : Past) (S : Shape)
    (held : Held) (guards : List GuardRecord) : State :=
  { activeTasks := active, terminalTasks := p.terminal, parents := p.parents
    joinedBy := p.joined
    mutexes := (ids S.mutexes).reverse.map (mutexRecord sizes p S held)
    destroyedMutexes := p.destroyed, mintedMutexes := p.mutexes
    guards := guards, mintedGuards := p.minted
    holdings := (ids sizes.length).map (holding sizes S.pairs)
    custody := (ids sizes.length).map fun r => (r, 0) }

/-- The one guard record of a section. -/
def record (task : TaskId) (mutex : MutexId) (guard : GuardId) (phase : Phase)
    (borrows : List BorrowId) (facts : List (FactId × Footprint)) (written : List Footprint) :
    GuardRecord :=
  ⟨guard, mutex, task, phase, borrows, facts, written⟩

/-- The guard record agrees with what the lowering knows. -/
structure Agrees (sizes : List Nat) (σ : Section) (phase : Phase) (borrows : List BorrowId)
    (facts : List (FactId × Footprint)) (written : List Footprint) : Prop where
  phase : phase = if σ.region.isSome then .opened else .closed
  written : written = σ.wrote.map (cell sizes)
  clean : σ.region ≠ some false → σ.wrote = []
  borrows : borrows = σ.live.map Prod.snd
  below : ∀ entry ∈ σ.live, entry.2 < σ.nextBorrow
  distinct : (σ.live.map Prod.snd).Nodup
  minted : ∀ x ∈ facts, x.1 < σ.nextFact
  denoted : ∀ f entry, denotes σ.facts f = some entry →
    ((∃ q, (entry.current, q) ∈ facts) ↔ f ∈ σ.established)
  about : ∀ f entry, denotes σ.facts f = some entry →
    ∀ q, (entry.current, q) ∈ facts → q = cell sizes entry.about
  named : ∀ entry ∈ σ.facts, entry.current < σ.nextFact

/-- The checker records as waiters exactly the announced acquisitions. -/
structure Waits (mutexes : Nat) (waiting : List (TaskId × MutexId)) (p : Past) : Prop where
  who : ∀ t x, t ∈ p.waiters x ↔ (t, x) ∈ waiting
  known : ∀ e ∈ waiting, e.2 ∈ ids mutexes

def Past.announce (p : Past) (task : TaskId) (m : MutexId) : Past :=
  { p with waiters := fun x => if x = m then task :: p.waiters x else p.waiters x }

/-- What a plain statement adds to the history: `wait m;` announces. -/
def Past.after (p : Past) (task : TaskId) : Act → Past
  | .wait m => p.announce task m
  | _ => p

/-- A task that may act. -/
def Acts (active : List TaskId) (p : Past) (task : TaskId) : Prop :=
  task ∈ active ∧ task ∉ p.terminal

/-- The declarations and growths so far, while every one was accepted: no payload has
two mutexes, and no invariant identity was given twice. -/
structure Wired (sizes : List Nat) (ranks : RankMap) (payloads : Nat) (S : Shape) : Prop where
  single : (S.pairs.map Prod.snd).Nodup
  owned : ∀ e ∈ S.pairs, e.1 ∈ ids S.mutexes
  valid : ∀ e ∈ S.pairs, 1 ≤ e.2 ∧ e.2 ≤ payloads
  stated : ∀ e ∈ S.predicates, e.1 ∈ ids S.mutexes ∧ e.2 < S.next
  fits : payloads ≤ sizes.length
  sized : ∀ bytes ∈ sizes, 0 < bytes
  ranked : ∀ m ∈ ids S.mutexes, (ranks.isEmpty || (rankOf ranks m).isSome) = true

/-- One step under the program's ranks: `step` or `stepGrowProtection`, with the rank
rule at a lock and a declared rank at a creation, both only where the program
declares ranks. -/
def advance (ranks : RankMap) (s : State) : ProgramEvent → Option State
  | .lock task m guard =>
      if ranks.isEmpty || rankAdmits ranks s task m then step s (.lock task m guard) else none
  | .createMutex task m protects invariant =>
      if ranks.isEmpty || (rankOf ranks m).isSome then
        step s (.createMutex task m protects invariant) else none
  | .base e => step s e
  | .growProtection task guard f invariant => stepGrowProtection s task guard f invariant

def go (ranks : RankMap) (s : State) : List ProgramEvent → Option State
  | [] => some s
  | e :: rest => (advance ranks s e).bind fun next => go ranks next rest

private theorem run_cons (ranks : RankMap) (s : State) (e : ProgramEvent)
    (t : List ProgramEvent) :
    go ranks s (e :: t) = (advance ranks s e).bind fun next => go ranks next t := rfl

private theorem go_append (ranks : RankMap) (l r : List ProgramEvent) :
    ∀ s, go ranks s (l ++ r) = (go ranks s l).bind fun next => go ranks next r := by
  induction l with
  | nil => intro s; rfl
  | cons e l ih =>
    intro s
    rw [List.cons_append, run_cons, run_cons]
    cases advance ranks s e with
    | none => rfl
    | some next => exact ih next

private theorem advance_step (ranks : RankMap) (s : State) (e : ProgramEvent) :
    advance ranks s e =
      if ranks.isEmpty || placed ranks [e] then stepProgram ranks s e else none := by
  cases off : ranks.isEmpty with
  | true =>
    cases e with
    | base e => cases e <;> simp [advance, stepProgram, off]
    | growProtection => simp [advance, stepProgram]
  | false =>
    cases e with
    | growProtection => simp [advance, stepProgram, placed]
    | base e =>
      cases e with
      | lock task m guard =>
        simp only [advance, off, placed, stepProgram, stepRanked, step]
        cases rankAdmits ranks s task m <;> cases canLock s task m guard <;> simp
      | createMutex task m protects invariant =>
        simp only [advance, off, placed, stepProgram, stepRanked]
        cases placing : rankOf ranks m <;> simp [placing, Function.comp_def]
      | access task f kind guard =>
        simp [advance, off, placed, stepProgram, stepRanked, Function.comp_def]
      | _ => simp [advance, off, placed, stepProgram, stepRanked, Function.comp_def]

/-- Step by step is the decision. -/
private theorem go_runs (ranks : RankMap) (trace : List ProgramEvent) :
    ∀ s, go ranks s trace = runs ranks s trace := by
  induction trace with
  | nil => intro s; simp [go, runs, placed, runProgram]
  | cons e rest ih =>
    intro s
    have here : placed ranks (e :: rest) = (placed ranks [e] && placed ranks rest) := by
      simp [placed]
    rw [run_cons, advance_step]
    simp only [runs, here, runProgram] at ih ⊢
    simp only [ih]
    cases ranks.isEmpty <;> cases placed ranks [e] <;> cases placed ranks rest <;> simp

private theorem mem_ids {n r : Nat} : r ∈ ids n ↔ 1 ≤ r ∧ r ≤ n := by
  simp only [ids, List.mem_range'_1]; omega

private theorem ids_nodup (n : Nat) : (ids n).Nodup := List.nodup_range'

private theorem ids_succ (n : Nat) : ids (n + 1) = ids n ++ [n + 1] := by
  simp [ids, List.range'_1_concat, Nat.add_comm]

private theorem cell_positive {sizes : List Nat} (sized : ∀ bytes ∈ sizes, 0 < bytes)
    {r : Nat} (low : 1 ≤ r) (high : r ≤ sizes.length) : 0 < extent sizes r := by
  have h : r - 1 < sizes.length := by omega
  rw [extent, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h]
  exact sized _ (List.getElem_mem h)

/-- Two payloads overlap when they are the same. -/
private theorem cell_overlaps {sizes : List Nat} {a b : ResourceId}
    (positive : 0 < extent sizes b) :
    (cell sizes a).overlaps (cell sizes b) = (a == b) := by
  by_cases h : a = b
  · subst h; simp [Footprint.overlaps, cell, positive]
  · have h : (a == b) = false := by simpa using h
    simp [Footprint.overlaps, cell, h]

private theorem cell_contains {sizes : List Nat} {a b : ResourceId} :
    (cell sizes a).contains (cell sizes b) = (a == b) := by
  by_cases h : a = b
  · subst h; simp [Footprint.contains, cell]
  · simp [Footprint.contains, cell, h]

private theorem find_only {l : List Nat} {q : Nat → Bool} {m : Nat} (here : m ∈ l)
    (only : ∀ x ∈ l, q x = (x == m)) : l.find? q = some m := by
  induction l with
  | nil => cases here
  | cons a rest ih =>
    by_cases same : a = m
    · subst same; simp [only a List.mem_cons_self]
    · have there := (List.mem_cons.mp here).resolve_left (Ne.symm same)
      have same : (a == m) = false := by simpa using same
      rw [List.find?_cons, only a List.mem_cons_self, same]
      exact ih there fun x h => only x (List.mem_cons_of_mem _ h)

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

private theorem guarded_once {L : Guarding} (distinct : (L.map Prod.snd).Nodup)
    {m h : MutexId} {r : ResourceId} (one : (m, r) ∈ L) (two : (h, r) ∈ L) : h = m := by
  have a := find_snd distinct one
  have b := find_snd distinct two
  simp only at a b
  exact (Prod.mk.inj (Option.some.inj (b.symm.trans a))).1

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
variable {sizes : List Nat} {active : List TaskId} {p : Past} {S : Shape} {k : Nat}
  {held : Held} {guards : List GuardRecord} {ranks : RankMap}

private theorem acts_act {task : TaskId} (h : Acts active p task) :
    (during sizes active p S held guards).act task = true := by
  simp [State.act, during, h.1, h.2]

private theorem during_guardSat (r : GuardRecord) (out : List GuardRecord)
    (f : GuardRecord → Bool) :
    (during sizes active p S held (r :: out)).guardSat r.id f = f r := by
  simp [State.guardSat, State.guardOf, during]

private theorem during_mutexSat {m : MutexId} (here : m ∈ ids S.mutexes)
    (f : MutexRecord → Bool) :
    (during sizes active p S held guards).mutexSat m f = f (mutexRecord sizes p S held m) := by
  have found := find_only (q := fun x => x == m) (List.mem_reverse.mpr here) fun _ _ => rfl
  simp only [State.mutexSat, State.mutexOf, during, List.find?_map]
  rw [show ((fun r : MutexRecord => r.id == m) ∘ mutexRecord sizes p S held) =
    fun x => x == m from rfl, found]
  rfl

private theorem protects_cell {m : MutexId} {r : ResourceId} :
    ((S.protects sizes m).any fun q => q.contains (cell sizes r)) = S.pairs.contains (m, r) := by
  rw [Bool.eq_iff_iff]
  simp only [Shape.protects, List.any_reverse, List.any_map, List.any_eq_true, List.mem_filter,
    Function.comp, cell_contains, beq_iff_eq, List.contains_iff_mem]
  constructor
  · rintro ⟨⟨_, _⟩, ⟨there, rfl⟩, rfl⟩; exact there
  · intro there; exact ⟨(m, r), ⟨there, rfl⟩, rfl⟩

private theorem protects_overlap {m : MutexId}
    {r : ResourceId} (positive : 0 < extent sizes r) :
    ((S.protects sizes m).any fun q => q.overlaps (cell sizes r)) =
      S.pairs.contains (m, r) := by
  rw [Bool.eq_iff_iff]
  simp only [Shape.protects, List.any_reverse, List.any_map, List.any_eq_true, List.mem_filter,
    Function.comp, cell_overlaps positive, beq_iff_eq, List.contains_iff_mem]
  constructor
  · rintro ⟨⟨_, _⟩, ⟨there, rfl⟩, rfl⟩; exact there
  · intro there; exact ⟨(m, r), ⟨there, rfl⟩, rfl⟩

/-- The protector of a payload is the mutex declared over it, or grown over it. -/
private theorem during_protector (w : Wired sizes ranks k S) {r : ResourceId} (low : 1 ≤ r)
    (high : r ≤ k) :
    (during sizes active p S held guards).protectorOf (cell sizes r) =
      (S.pairs.find? fun e => e.2 == r).map Prod.fst := by
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  have same : ((fun rec : MutexRecord => rec.protects.any
      fun declared => declared.overlaps (cell sizes r)) ∘ mutexRecord sizes p S held) =
        fun m => S.pairs.contains (m, r) := funext fun m => protects_overlap pos
  simp only [State.protectorOf, during, List.find?_map, same]
  cases found : S.pairs.find? fun e => e.2 == r with
  | none =>
    have none : (ids S.mutexes).reverse.find? (fun m => S.pairs.contains (m, r)) = none := by
      rw [List.find?_eq_none]
      intro m _ there
      have := List.find?_eq_none.mp found (m, r) (by simpa using there)
      simp at this
    rw [none]; rfl
  | some e =>
    have there := List.mem_of_find?_eq_some found
    have payload : e.2 = r := by simpa using List.find?_some found
    subst payload
    rw [find_only (List.mem_reverse.mpr (w.owned e there)) fun x _ => ?_]
    · rfl
    · rw [Bool.eq_iff_iff]
      simp only [List.contains_iff_mem, beq_iff_eq]
      exact ⟨fun h => guarded_once w.single there h, fun h => h ▸ there⟩

private theorem protector_iff (w : Wired sizes ranks k S) {m : MutexId} {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ k) :
    (during sizes active p S held guards).protectorOf (cell sizes r) = some m ↔
      (m, r) ∈ S.pairs := by
  rw [during_protector w low high]
  constructor
  · intro h
    obtain ⟨⟨_, _⟩, found, rfl⟩ := Option.map_eq_some_iff.mp h
    have there := List.mem_of_find?_eq_some found
    have payload := List.find?_some found
    simp only [beq_iff_eq] at payload
    exact payload ▸ there
  · intro h; rw [find_snd w.single h]; rfl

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

private theorem mem_apart {σ : Section} {payloads : List ResourceId} {f : Nat}
    {entry : FactName} (found : denotes σ.facts f = some entry) :
    f ∈ σ.apart payloads ↔ f ∈ σ.established ∧ entry.about ∉ payloads := by
  simp [Section.apart, List.mem_filter, found]

/-- Overwriting payloads ends the same facts in the guard record and in the rule. -/
private theorem overwritten {sizes : List Nat} {σ : Section} {phase : Phase}
    {borrows : List BorrowId} {facts : List (FactId × Footprint)} {written : List Footprint}
    (agrees : Agrees sizes σ phase borrows facts written)
    (positive : ∀ f ∈ σ.established, ∀ entry, denotes σ.facts f = some entry →
      0 < extent sizes entry.about) (payloads : List ResourceId) (f : Nat) (entry : FactName)
    (found : denotes σ.facts f = some entry) :
    (∃ q, (entry.current, q) ∈ untouched (payloads.map (cell sizes)) facts) ↔
      f ∈ σ.apart payloads := by
  rw [mem_apart found, ← agrees.denoted f entry found]
  constructor
  · rintro ⟨q, h⟩
    obtain ⟨there, clear⟩ := mem_untouched.mp h
    refine ⟨⟨q, there⟩, fun hit => ?_⟩
    have := clear _ (List.mem_map_of_mem hit)
    rw [agrees.about f entry found q there,
      cell_overlaps (positive f ((agrees.denoted f entry found).mp ⟨q, there⟩) entry found)]
      at this
    simp at this
  · rintro ⟨⟨q, there⟩, away⟩
    refine ⟨q, mem_untouched.mpr ⟨there, fun x hx => ?_⟩⟩
    obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hx
    rw [agrees.about f entry found q there,
      cell_overlaps (positive f ((agrees.denoted f entry found).mp ⟨q, there⟩) entry found)]
    simpa using fun same : r = entry.about => away (same ▸ hr)

/-- What the open sections around this one leave true, whatever this one does.
`out` are their guard records, and `held` their mutexes, innermost first. -/
structure Under (held : List MutexId) (m : MutexId) (guard : GuardId)
    (task : TaskId) (σ : Section) (out : List GuardRecord) : Prop where
  free : m ∉ held
  mutexes : out.map GuardRecord.mutex = held
  holders : ∀ g ∈ out, g.holder = task
  older : ∀ g ∈ out, g.id < guard
  own : guard < σ.nextGuard
  borrows : ∀ g ∈ out, ∀ b ∈ g.borrows, b < σ.nextBorrow
  apart : ∀ g ∈ out, ∀ entry ∈ σ.live, entry.2 ∉ g.borrows
  minted : ∀ g ∈ out, ∀ x ∈ g.facts, x.1 < σ.nextFact
  relies : ∀ f entry, denotes σ.facts f = some entry →
    ((∃ g ∈ out, ∃ q, (entry.current, q) ∈ g.facts) ↔ f ∈ σ.enclosing)
  mine : ∀ f ∈ σ.established, ∀ entry, denotes σ.facts f = some entry →
    (m, entry.about) ∈ σ.shape.pairs
  theirs : ∀ f ∈ σ.enclosing, ∀ entry, denotes σ.facts f = some entry →
    ∃ h ∈ held, (h, entry.about) ∈ σ.shape.pairs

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

private theorem mutexes_congr {sizes : List Nat} {p p' : Past} {S S' : Shape}
    {held held' : Held} {l : List MutexId} {f : MutexRecord → MutexRecord}
    (same : ∀ m ∈ l, f (mutexRecord sizes p S held m) = mutexRecord sizes p' S' held' m) :
    (l.map (mutexRecord sizes p S held)).map f = l.map (mutexRecord sizes p' S' held') := by
  rw [List.map_map]
  exact List.map_congr_left same

/-- An announcement of a declared mutex is always taken. -/
private theorem wait_step {sizes : List Nat} {S : Shape} {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) (standing : p.destroyed = []) {m : MutexId}
    (known : m ∈ ids S.mutexes) {holds : Held} (guards : List GuardRecord) :
    step (during sizes active p S holds guards) (.registerWaiter task m) =
      some (during sizes active (p.announce task m) S holds guards) := by
  have act := acts_act (sizes := sizes) (S := S) (held := holds) (guards := guards) acts
  have msat := during_mutexSat (sizes := sizes) (active := active) (p := p) (held := holds)
    (guards := guards) known
  have can : canRegisterWaiter (during sizes active p S holds guards) task m = true := by
    simp only [canRegisterWaiter, act, msat]
    simp [during, standing]
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.announce task m) (S := S)
    (S' := S) (held := holds) (held' := holds) (l := (ids S.mutexes).reverse)
    (f := fun r => if r.id == m then { r with waiters := task :: r.waiters } else r) (by
    intro x _
    by_cases h : x = m <;> simp [mutexRecord, h, Past.announce])
  simp only [step, can, ite_true, registerWaiterEffect]
  simp only [during, moved]
  rfl

private theorem owner_free {S : Shape} {r : ResourceId} (free : S.guarded r = false) :
    (S.pairs.find? fun e => e.2 == r) = none ∧ owner S.pairs r = .task 0 := by
  have : (S.pairs.find? fun e => e.2 == r) = none := by
    simpa [Shape.guarded, List.find?_eq_none, List.any_eq_false] using free
  exact ⟨this, by simp [owner, this]⟩

private theorem owner_guarded {S : Shape} {r : ResourceId} (guarded : S.guarded r = true) :
    ∃ m, (S.pairs.find? fun e => e.2 == r) = some (m, r) ∧ owner S.pairs r = .mutex m := by
  have some_ : (S.pairs.find? fun e => e.2 == r).isSome = true := by
    simpa [Shape.guarded, List.find?_isSome] using guarded
  obtain ⟨⟨m, r'⟩, found⟩ := Option.isSome_iff_exists.mp some_
  have : r' = r := by simpa using List.find?_some found
  subst this
  exact ⟨m, found, by simp [owner, found]⟩

/-- What parking a payload needs: whole, held by the entry, and under no mutex. -/
private theorem parkable {sizes : List Nat} {S : Shape} {active : List TaskId} {p : Past}
    {held : Held} {guards : List GuardRecord} {r : ResourceId} (inside : r ∈ ids sizes.length)
    (free : S.guarded r = false) :
    (during sizes active p S held guards).parkedOver (cell sizes r) = false ∧
      (during sizes active p S held guards).holdsFull 0 (cell sizes r) = true := by
  have own := (owner_free free).2
  constructor
  · simp only [State.parkedOver, during, List.any_map, List.any_eq_false]
    intro a _
    by_cases h : a = r
    · subst h; simp [holding, own]
    · cases ho : owner S.pairs a <;> simp [holding, ho, cell, Footprint.overlaps, h]
  · simp only [State.holdsFull, during, List.any_map, List.any_eq_true]
    exact ⟨r, inside, by simp [holding, own]⟩

private theorem parked_holdings {sizes : List Nat} {S : Shape} {r : ResourceId}
    (free : S.guarded r = false) (m : MutexId) :
    (((ids sizes.length).map (holding sizes S.pairs)).map fun h =>
        if h.custodian == .task 0 && h.footprint == cell sizes r then
          { h with custodian := .mutex m } else h) =
      (ids sizes.length).map (holding sizes ((m, r) :: S.pairs)) := by
  have own := (owner_free free).2
  rw [List.map_map]
  refine List.map_congr_left fun a _ => ?_
  by_cases h : a = r
  · subst h
    have new : owner ((m, a) :: S.pairs) a = .mutex m := by simp [owner]
    simp [holding, own, new]
  · have other : ¬ cell sizes a = cell sizes r := fun e => h (congrArg (·.resource) e)
    simp [holding, owner, other, Ne.symm h]

private theorem Shape.carried_cons (S : Shape) (n : Nat) (L : Guarding) (m x : MutexId)
    (i : InvariantId) :
    (Shape.mk n L ((m, i) :: S.predicates)).carried x =
      if x = m then i :: S.carried x else S.carried x := by
  by_cases h : x = m
  · subst h; simp [Shape.carried]
  · simp [Shape.carried, h, Ne.symm h]

private theorem Shape.protects_cons (S : Shape) (n : Nat) (P : List (MutexId × InvariantId))
    (sizes : List Nat) (m x : MutexId) (r : ResourceId) :
    (Shape.mk n ((m, r) :: S.pairs) P).protects sizes x =
      if x = m then S.protects sizes x ++ [cell sizes r] else S.protects sizes x := by
  by_cases h : x = m
  · subst h; simp [Shape.protects]
  · simp [Shape.protects, h, Ne.symm h]

private theorem Wired.grow {sizes : List Nat} {ranks : RankMap} {k : Nat} {S : Shape}
    (w : Wired sizes ranks k S) {m : MutexId} (home : m ∈ ids S.mutexes) {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ k) (free : S.guarded r = false) :
    Wired sizes ranks k (S.grow m r) := by
  have apart : ∀ e ∈ S.pairs, e.2 ≠ r := by
    simpa [Shape.guarded, List.any_eq_false] using free
  refine ⟨List.nodup_cons.mpr ⟨fun h => ?_, w.single⟩, List.forall_mem_cons.mpr ⟨home, w.owned⟩,
    List.forall_mem_cons.mpr ⟨⟨low, high⟩, w.valid⟩, List.forall_mem_cons.mpr ⟨⟨home, ?_⟩,
      fun e h => ⟨(w.stated e h).1, ?_⟩⟩, w.fits, w.sized, w.ranked⟩
  · obtain ⟨e, there, same⟩ := List.mem_map.mp h
    exact apart e there same
  · simp [Shape.grow, Shape.next]
  · exact Nat.lt_succ_of_lt (w.stated e h).2

/-- A growth is taken exactly from the entry, in an open region, over a payload that
no mutex guards. -/
private theorem grow_step {sizes : List Nat} {ranks : RankMap} {k : Nat} {S : Shape}
    (w : Wired sizes ranks k S) {active : List TaskId} {p : Past} {task : TaskId}
    (acts : Acts active p task) {m : MutexId} (home : m ∈ ids S.mutexes) {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ k) {holds : Held} {guard : GuardId} {phase : Phase}
    {borrows : List BorrowId} {facts : List (FactId × Footprint)} {written : List Footprint}
    {out : List GuardRecord} (older : ∀ g ∈ out, g.id < guard) :
    stepGrowProtection (during sizes active p S holds
        (record task m guard phase borrows facts written :: out)) task guard (cell sizes r)
        S.next =
      if task == 0 && phase == .opened && !S.guarded r then
        some (during sizes active p (S.grow m r) holds
          (record task m guard phase borrows (untouched [cell sizes r] facts)
            (cell sizes r :: written) :: out))
      else none := by
  have act := acts_act (sizes := sizes) (S := S) (held := holds)
    (guards := record task m guard phase borrows facts written :: out) acts
  have sat := during_guardSat (sizes := sizes) (active := active) (p := p) (S := S)
    (held := holds) (record task m guard phase borrows facts written) out
  have msat := during_mutexSat (sizes := sizes) (active := active) (p := p) (held := holds)
    (guards := record task m guard phase borrows facts written :: out) home
  have prot := during_protector (active := active) (p := p) (held := holds)
    (guards := record task m guard phase borrows facts written :: out) w low high
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  have fresh : S.next ∉ S.carried m := by
    intro h
    obtain ⟨e, there, same⟩ := List.mem_map.mp h
    exact Nat.lt_irrefl _ (same ▸ (w.stated e (List.mem_filter.mp there).1).2)
  simp only [record] at act sat msat prot ⊢
  cases hg : S.guarded r with
  | true =>
    obtain ⟨x, found, _⟩ := owner_guarded hg
    simp [stepGrowProtection, canGrowProtection, prot, found]
  | false =>
    obtain ⟨unparked, full⟩ := parkable (active := active) (p := p) (held := holds)
      (guards := ⟨guard, m, task, phase, borrows, facts, written⟩ :: out)
      (mem_ids.mpr ⟨low, Nat.le_trans high w.fits⟩) hg
    have found := (owner_free hg).1
    by_cases root : task = 0
    · subst root
      by_cases opened : phase = .opened
      · subst opened
        have can : canGrowProtection (during sizes active p S holds
            (⟨guard, m, 0, .opened, borrows, facts, written⟩ :: out)) 0 guard (cell sizes r)
              S.next = true := by
          simp only [canGrowProtection, act, sat, msat, prot, found, unparked, full]
          simp [mutexRecord, fresh, during, cell, Footprint.valid, pos]
        have guardOf : (during sizes active p S holds
            (⟨guard, m, 0, .opened, borrows, facts, written⟩ :: out)).guardOf guard =
              some ⟨guard, m, 0, .opened, borrows, facts, written⟩ := by
          simp [State.guardOf, during]
        have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p) (S := S)
          (S' := S.grow m r) (held := holds) (held' := holds) (l := (ids S.mutexes).reverse)
          (f := fun x => if x.id == m then
            { x with protects := x.protects ++ [cell sizes r], invariant := S.next
                     invariants := S.next :: x.invariants } else x) (by
          intro x _
          by_cases h : x = m <;>
            simp [mutexRecord, h, Shape.grow, Shape.predicate, Shape.carried_cons,
              Shape.protects_cons])
        simp only [stepGrowProtection, can, guardOf, growProtectionEffect, ite_true]
        simp only [during, moved, parked_holdings hg]
        simp [kept_guards older, Shape.grow]
      · simp [stepGrowProtection, canGrowProtection, sat, opened]
    · simp only [stepGrowProtection, canGrowProtection, sat, msat]
      simp [mutexRecord, root, Ne.symm root]

/-- One plain statement: the checker takes the lowered event exactly when the
acceptance rule admits the statement. -/
private theorem act_step {names : Names} {m : MutexId} {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) (standing : p.destroyed = [])
    {held : List MutexId} {out : List GuardRecord} {holds : Held}
    {guard : GuardId} {σ σ' : Section} {phase : Phase} {borrows : List BorrowId}
    {facts : List (FactId × Footprint)} {written : List Footprint}
    (w : Wired names.sizes names.ranks names.payloads σ.shape) (home : m ∈ ids σ.shape.mutexes)
    (agrees : Agrees names.sizes σ phase borrows facts written)
    (under : Under held m guard task σ out)
    {a : Act} {e : ProgramEvent} (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    (admits task m σ a = true → ∃ phase' borrows' facts' written',
      Agrees names.sizes σ' phase' borrows' facts' written' ∧
      Wired names.sizes names.ranks names.payloads σ'.shape ∧
      advance names.ranks (during names.sizes active p σ.shape holds
          (record task m guard phase borrows facts written :: out)) e =
        some (during names.sizes active (p.after task a) σ'.shape holds
          (record task m guard phase' borrows' facts' written' :: out))) ∧
    (admits task m σ a = false →
      advance names.ranks (during names.sizes active p σ.shape holds
          (record task m guard phase borrows facts written :: out)) e = none) := by
  have act := acts_act (sizes := names.sizes) (S := σ.shape) (held := holds)
    (guards := (record task m guard phase borrows facts written :: out)) acts
  have sat := during_guardSat (sizes := names.sizes) (active := active) (p := p)
    (S := σ.shape) (held := holds)
    (record task m guard phase borrows facts written) out
  have keep := kept_guards under.older
  have msat := during_mutexSat (sizes := names.sizes) (active := active) (p := p) (held := holds)
    (guards := (record task m guard phase borrows facts written :: out)) home
  have prot : ∀ r, 1 ≤ r → r ≤ names.payloads →
      ((during names.sizes active p σ.shape holds
        (record task m guard phase borrows facts written :: out)).protectorOf
          (cell names.sizes r) = some m ↔ (m, r) ∈ σ.shape.pairs) :=
    fun r low high => protector_iff w low high
  have cover := fun r => protects_cell (sizes := names.sizes) (S := σ.shape) (m := m) (r := r)
  have positive : ∀ f ∈ σ.established, ∀ entry, denotes σ.facts f = some entry →
      0 < extent names.sizes entry.about := fun f h entry found =>
    have there := w.valid _ (under.mine f h entry found)
    cell_positive w.sized there.1 (Nat.le_trans there.2 w.fits)
  have ends := overwritten agrees positive
  have grows := fun (r : ResourceId) (low : 1 ≤ r) (high : r ≤ names.payloads) =>
    grow_step (holds := holds) (phase := phase) (borrows := borrows) (facts := facts)
      (written := written) w acts home low high under.older
  simp only [record] at act sat msat prot grows ⊢
  obtain ⟨hphase, hwritten, hclean, hborrows, hbelow, hdistinct, hminted, hdenoted, habout,
    hnamed⟩ := agrees
  subst hwritten
  -- What a write, borrow, drop or assertion does to the reading of the region.
  have spoiled : phase = if σ.spoil.region.isSome then .opened else .closed := by
    cases hr : σ.region <;> simp [Section.spoil, hr, hphase]
  have unread : σ.spoil.region ≠ some false → σ.wrote = [] := by
    intro h; apply hclean
    intro hr; simp [Section.spoil, hr] at h
  -- Both closes end the same facts.
  have shut : Agrees names.sizes σ.shut .closed borrows
      (untouched (σ.wrote.map (cell names.sizes)) facts) [] :=
    ⟨by simp [Section.shut], rfl, fun _ => rfl, hborrows, hbelow, hdistinct,
      fun x h => hminted x (mem_untouched.mp h).1, ends σ.wrote,
      fun f entry h q there => habout f entry h q (mem_untouched.mp there).1, hnamed⟩
  -- A write and a growth end the facts about their payload.
  have overwrite : ∀ (r : ResourceId) (S : Shape) (b : Bool), σ.region = some b →
      Agrees names.sizes { σ.spoil with wrote := r :: σ.wrote, established := σ.apart [r], shape := S }
        phase borrows (untouched [cell names.sizes r] facts)
        (cell names.sizes r :: σ.wrote.map (cell names.sizes)) := fun r S b hr =>
    ⟨spoiled, rfl, by simp [Section.spoil, hr], hborrows, hbelow, hdistinct,
      fun x h => hminted x (mem_untouched.mp h).1, ends [r],
      fun f entry h q there => habout f entry h q (mem_untouched.mp there).1, hnamed⟩
  cases a with
  | openRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨.opened, borrows, facts, _, ⟨by simp, rfl, fun _ => hw, hborrows,
        hbelow, hdistinct, hminted, hdenoted, habout, hnamed⟩, w, ?_⟩, by simp [admits, hr]⟩
      simp only [advance, step, canOpen, act, sat]
      simp [hphase, hr, openEffect]
      simp [during, keep, Past.after]
    | some b =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp only [advance, step, canOpen, sat]
      simp [hphase, hr]
  | closeRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp only [advance, step, canClose, sat]
      simp [hphase, hr]
    | some b =>
      refine ⟨fun _ => ⟨_, _, _, _, shut, w, ?_⟩, by simp [admits, hr]⟩
      simp only [advance, step, canClose, act, sat, msat]
      simp [mutexRecord, hphase, hr, closeEffect]
      simp [during, keep, Past.after, Section.shut]
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered
    · rename_i hr
      cases lowered
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨_, _, _, _, shut, w, ?_⟩, by simp [admits]⟩
      simp only [advance, step, canCloseUnwritten, act, sat]
      simp [hphase, hr, hw, closeEffect, GuardRecord.wroteWhileOpen]
      simp [during, keep, Past.after, Section.shut]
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
      by_cases h : (m, r) ∈ σ.shape.pairs
      · refine ⟨fun _ => ⟨phase, borrows, facts, _, ⟨hphase, rfl, hclean, hborrows,
          hbelow, hdistinct, hminted, hdenoted, habout, hnamed⟩, w, ?_⟩, by simp [admits, h]⟩
        simp only [advance, step, canAccessGuarded, act, sat, msat]
        simp only [mutexRecord, cover, hp]
        simp [accessEffect, h]
        simp [during, cell, Footprint.valid, hv, Past.after]
      · refine ⟨by simp [admits, h], fun _ => ?_⟩
        simp only [advance, step, canAccessGuarded, sat]
        simp [hp, h]
    | write =>
      obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      obtain ⟨rfl, low, high⟩ := resolved found
      have hp := prot r low high
      have hv := pos low high
      by_cases h : (m, r) ∈ σ.shape.pairs
      · cases hr : σ.region with
        | none =>
          refine ⟨by simp [admits, hr], fun _ => ?_⟩
          simp only [advance, step, canAccessGuarded, sat]
          simp [hphase, hr]
        | some b =>
          refine ⟨fun _ => ⟨phase, borrows, _, _, overwrite r σ.shape b hr, w, ?_⟩,
            by simp [admits, h, hr]⟩
          simp only [advance, step, canAccessGuarded, act, sat, msat]
          simp only [mutexRecord, cover, hp]
          simp [accessEffect, hphase, hr, h]
          simp [during, cell, Footprint.valid, hv, keep, Past.after, Section.spoil]
      · refine ⟨by simp [admits, h], fun _ => ?_⟩
        simp only [advance, step, canAccessGuarded, sat]
        simp [hp, h]
  | grow r =>
    obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨rfl, low, high⟩ := resolved found
    have stepped := grows r low high
    have rule : (task == 0 && phase == .opened && !σ.shape.guarded r) =
        admits task m σ (.grow r) := by
      rw [hphase]; cases hr : σ.region <;> simp [admits, hr]
    rw [rule] at stepped
    refine ⟨fun h => ?_, fun h => ?_⟩
    · have parts := h
      simp only [admits, Bool.and_eq_true, Bool.not_eq_true'] at parts
      obtain ⟨b, hr⟩ := Option.isSome_iff_exists.mp parts.1.2
      refine ⟨phase, borrows, _, _, overwrite r (σ.shape.grow m r) b hr,
        w.grow home low high parts.2, ?_⟩
      simp only [advance]
      rw [stepped, h]; rfl
    · simp only [advance]
      rw [stepped, h]; rfl
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      obtain ⟨rfl, _, _⟩ := resolved found
      by_cases h : (m, r) ∈ σ.shape.pairs
      · refine ⟨fun _ => ⟨phase, σ.nextBorrow :: borrows, facts, _, ⟨spoiled, rfl,
          unread, by simp [hborrows], ?_, ?_, hminted, hdenoted, habout, hnamed⟩, w, ?_⟩,
          by simp [admits, h]⟩
        · intro entry h
          rcases List.mem_cons.mp h with rfl | h
          · exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (hbelow entry h)
        · refine List.nodup_cons.mpr ⟨fun h => ?_, hdistinct⟩
          obtain ⟨entry, there, same⟩ := List.mem_map.mp h
          exact absurd same (Nat.ne_of_lt (hbelow entry there))
        · simp only [advance, step, canBorrow, act, sat, msat]
          simp only [mutexRecord, cover]
          simp [borrowEffect, h]
          simp [during, keep, Past.after, Section.spoil]
      · refine ⟨by simp [admits, h], fun _ => ?_⟩
        simp only [advance, step, canBorrow, sat, msat]
        simp only [mutexRecord, cover]
        simp [h]
  | drop x =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    have there := List.mem_of_find?_eq_some found
    refine ⟨fun _ => ⟨phase, borrows.erase entry.2, facts, _, ⟨spoiled, rfl, unread, ?_,
      fun e h => hbelow e (List.mem_of_mem_erase h), ?_, hminted, hdenoted, habout, hnamed⟩,
      w, ?_⟩, by simp [admits]⟩
    · rw [hborrows]; exact erase_live there hdistinct
    · rw [← erase_live there hdistinct]; exact hdistinct.erase _
    · have keep := kept_borrows fun g h => under.apart g h entry there
      simp [advance, step, act, endBorrowEffect]
      simp [during, keep, Past.after, Section.spoil]
  | assertFact f =>
    obtain ⟨entry, found, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same
    case isFalse => cases same
    cases same
    by_cases h : (m, entry.about) ∈ σ.shape.pairs
    · refine ⟨fun _ => ⟨phase, borrows, (σ.nextFact, cell names.sizes entry.about) :: facts, _,
        ⟨spoiled, rfl, unread, hborrows, hbelow, hdistinct, ?_, ?_, ?_, ?_⟩, w, ?_⟩,
        by simp [admits, found, h]⟩
      · intro x h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (hminted x h)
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
          simp [Nat.ne_of_lt old, apart, ← hdenoted f' entry' h]
      · intro f' entry' h q there
        simp only [denotes_cons] at h
        split at h
        · cases h
          rcases List.mem_cons.mp there with same | there
          · exact (Prod.mk.inj same).2
          · exact absurd (hminted _ there) (Nat.lt_irrefl _)
        · rcases List.mem_cons.mp there with same | there
          · exact absurd (Prod.mk.inj same).1 (Nat.ne_of_lt (hnamed entry' (denotes_mem h).1))
          · exact habout f' entry' h q there
      · intro e h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (hnamed e h)
      · simp only [advance, step, canBorrow, act, sat, msat]
        simp only [mutexRecord, cover]
        simp [assertFactEffect, h]
        simp [during, keep, Past.after, Section.spoil]
    · refine ⟨by simp [admits, found, h], fun _ => ?_⟩
      simp only [advance, step, canBorrow, sat, msat]
      simp only [mutexRecord, cover]
      simp [h]
  | useFact f =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    have means := hdenoted f entry found
    have around := under.relies f entry found
    have asks : canUseFact (during names.sizes active p σ.shape holds
        (⟨guard, m, task, phase, borrows, facts, σ.wrote.map (cell names.sizes)⟩ :: out)) task
          entry.current = true ↔ f ∈ σ.established ∨ f ∈ σ.enclosing := by
      rw [← means, ← around]
      simp only [canUseFact, act, Bool.true_and]
      simp only [during, List.any_cons, Bool.or_eq_true,
        List.any_eq_true, Bool.and_eq_true, beq_iff_eq, GuardRecord.keeps, Prod.exists,
        exists_and_right, exists_eq_right, beq_self_eq_true, true_and]
      exact or_congr Iff.rfl ⟨fun ⟨g, there, _, q, h⟩ => ⟨g, there, q, h⟩,
        fun ⟨g, there, q, h⟩ => ⟨g, there, under.holders g there, q, h⟩⟩
    refine ⟨fun yes => ⟨phase, borrows, facts, _, ⟨hphase, rfl, hclean, hborrows,
      hbelow, hdistinct, hminted, hdenoted, habout, hnamed⟩, w, ?_⟩, fun no => ?_⟩
    · have can := asks.mpr (by simpa [admits] using yes)
      simp [advance, step, can, Past.after]
    · have cannot := Bool.eq_false_iff.mpr fun h => absurd (asks.mp h) (by simpa [admits] using no)
      simp [advance, step, cannot]
  | wait x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    rename_i known
    exact ⟨fun _ => ⟨phase, borrows, facts, _, ⟨spoiled, rfl, unread, hborrows, hbelow,
      hdistinct, hminted, hdenoted, habout, hnamed⟩, w, wait_step acts standing known _⟩,
      by simp [admits]⟩
  | waitWith x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact ⟨by simp [admits], fun _ => rfl⟩

/-- What some accepted statements do to the names and to what the mutexes guard: a
fact name denotes what it did, or an identity minted since, about a payload that a
mutex outside `busy` guards. No mutex stops guarding a payload. -/
structure Since (busy : List MutexId) (σ τ : Section) : Prop where
  guard : σ.nextGuard ≤ τ.nextGuard
  borrow : σ.nextBorrow ≤ τ.nextBorrow
  fact : σ.nextFact ≤ τ.nextFact
  mutexes : τ.shape.mutexes = σ.shape.mutexes
  pairs : ∀ e ∈ σ.shape.pairs, e ∈ τ.shape.pairs
  names : ∀ f new, denotes τ.facts f = some new → ∃ old, denotes σ.facts f = some old ∧
    old.about = new.about ∧
      (new = old ∨ (σ.nextFact ≤ new.current ∧
        ∃ x, x ∉ busy ∧ (x, new.about) ∈ τ.shape.pairs))

private theorem Since.trans {busy : List MutexId} {a b c : Section}
    (h : Since busy a b) (h' : Since busy b c) : Since busy a c := by
  refine ⟨Nat.le_trans h.guard h'.guard, Nat.le_trans h.borrow h'.borrow,
    Nat.le_trans h.fact h'.fact, h'.mutexes.trans h.mutexes,
    fun e there => h'.pairs e (h.pairs e there), fun f new found => ?_⟩
  obtain ⟨mid, foundMid, about, how⟩ := h'.names f new found
  obtain ⟨old, foundOld, about', how'⟩ := h.names f mid foundMid
  refine ⟨old, foundOld, about'.trans about, ?_⟩
  rcases how with rfl | ⟨later, away⟩
  · exact how'.imp_right fun ⟨later, x, free, there⟩ => ⟨later, x, free, h'.pairs _ there⟩
  · exact .inr ⟨Nat.le_trans h.fact later, away⟩

/-- Which names denote a fact of `P` does not change, where a mutex of `busy`
guards what they are about. -/
private theorem Since.denoted {busy : List MutexId} {σ τ : Section}
    (since : Since busy σ τ) (single : (τ.shape.pairs.map Prod.snd).Nodup)
    {P : FactId → Prop} {E : List Nat}
    (old : ∀ id, P id → id < σ.nextFact)
    (guarded : ∀ f ∈ E, ∀ entry, denotes σ.facts f = some entry →
      ∃ h ∈ busy, (h, entry.about) ∈ σ.shape.pairs)
    (was : ∀ f entry, denotes σ.facts f = some entry → (P entry.current ↔ f ∈ E)) :
    ∀ f entry, denotes τ.facts f = some entry → (P entry.current ↔ f ∈ E) := by
  intro f new found
  obtain ⟨before, foundBefore, about, how⟩ := since.names f new found
  rcases how with rfl | ⟨later, x, free, there⟩
  · exact was f _ foundBefore
  · refine ⟨fun h => absurd (old _ h) (Nat.not_lt.mpr later), fun h => ?_⟩
    obtain ⟨y, busy, guards⟩ := guarded f h before foundBefore
    exact absurd (guarded_once single there (about ▸ since.pairs _ guards) ▸ busy) free

/-- A statement that mints nothing changes nothing for the enclosing sections. A
growth lets them reach no less. -/
private theorem Under.same {held : List MutexId} {m : MutexId}
    {guard : GuardId} {task : TaskId} {σ σ' : Section} {out : List GuardRecord}
    (u : Under held m guard task σ out) (live : ∀ entry ∈ σ'.live, entry ∈ σ.live)
    (established : ∀ f ∈ σ'.established, f ∈ σ.established)
    (enclosing : σ'.enclosing = σ.enclosing) (facts : σ'.facts = σ.facts)
    (nextGuard : σ'.nextGuard = σ.nextGuard) (nextBorrow : σ'.nextBorrow = σ.nextBorrow)
    (nextFact : σ'.nextFact = σ.nextFact) (mutexes : σ'.shape.mutexes = σ.shape.mutexes)
    (pairs : ∀ e ∈ σ.shape.pairs, e ∈ σ'.shape.pairs) :
    Under held m guard task σ' out ∧ Since held σ σ' := by
  constructor
  · exact ⟨u.free, u.mutexes, u.holders, u.older, nextGuard ▸ u.own, nextBorrow ▸ u.borrows,
      fun g h entry there => u.apart g h entry (live entry there), nextFact ▸ u.minted,
      by rw [facts, enclosing]; exact u.relies,
      fun f h => by
        rw [facts]; exact fun entry found => pairs _ (u.mine f (established f h) entry found),
      by
        rw [facts, enclosing]
        exact fun f h entry found =>
          (u.theirs f h entry found).imp fun _ there => ⟨there.1, pairs _ there.2⟩⟩
  · exact ⟨Nat.le_of_eq nextGuard.symm, Nat.le_of_eq nextBorrow.symm,
      Nat.le_of_eq nextFact.symm, mutexes, pairs,
      fun f new found => ⟨new, facts ▸ found, rfl, .inl rfl⟩⟩

private theorem apart_established {σ : Section} {payloads : List ResourceId} :
    ∀ f ∈ σ.apart payloads, f ∈ σ.established := fun _ h => (List.mem_filter.mp h).1

private theorem act_under {names : Names} {m : MutexId}
    {held : List MutexId} {out : List GuardRecord} {task : TaskId} {guard : GuardId}
    {σ σ' : Section} (single : (σ.shape.pairs.map Prod.snd).Nodup)
    (u : Under held m guard task σ out) {a : Act} {e : ProgramEvent}
    (lowered : lowerAct names task m guard σ a = some (σ', e))
    (admitted : admits task m σ a = true) :
    Under held m guard task σ' out ∧ Since held σ σ' := by
  cases a with
  | openRegion =>
    cases lowered
    exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl rfl fun _ h => h
  | closeRegion =>
    cases lowered
    exact u.same (fun _ h => h) apart_established rfl rfl rfl rfl rfl rfl fun _ h => h
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact u.same (fun _ h => h) apart_established rfl rfl rfl rfl rfl rfl fun _ h => h
  | wait x | waitWith x =>
    simp only [lowerAct] at lowered
    split at lowered <;> cases lowered
    exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl rfl fun _ h => h
  | touch r kind =>
    cases kind <;> (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same)
    · exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl rfl fun _ h => h
    · exact u.same (fun _ h => h) apart_established rfl rfl rfl rfl rfl rfl fun _ h => h
  | grow r =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact u.same (fun _ h => h) apart_established rfl rfl rfl rfl rfl rfl
      fun _ h => List.mem_cons_of_mem _ h
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact u.same (fun _ h => h) (fun _ h => h) rfl rfl rfl rfl rfl rfl fun _ h => h
  | drop x =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact u.same (fun _ h => List.mem_of_mem_erase h) (fun _ h => h) rfl rfl rfl rfl rfl rfl
      fun _ h => h
  | borrow x r =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same
      refine ⟨⟨u.free, u.mutexes, u.holders, u.older, u.own,
        fun g h b there => Nat.lt_succ_of_lt (u.borrows g h b there), fun g h entry there => ?_,
        u.minted, u.relies, u.mine, u.theirs⟩,
        ⟨Nat.le_refl _, Nat.le_succ _, Nat.le_refl _, rfl, fun _ h => h, fun f new found =>
          ⟨new, found, rfl, .inl rfl⟩⟩⟩
      rcases List.mem_cons.mp there with rfl | there
      · exact fun h' => Nat.lt_irrefl _ (u.borrows g h _ h')
      · exact u.apart g h entry there
  | assertFact f =>
    obtain ⟨entry, found, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    have here : (m, entry.about) ∈ σ.shape.pairs := by simpa [admits, found] using admitted
    have named := (denotes_mem found).2
    have foreign : f ∉ σ.enclosing := fun h => by
      obtain ⟨x, there, taken⟩ := u.theirs f h entry found
      exact u.free (guarded_once single here taken ▸ there)
    refine ⟨⟨u.free, u.mutexes, u.holders, u.older, u.own, u.borrows, u.apart,
      fun g h x there => Nat.lt_succ_of_lt (u.minted g h x there), ?_, ?_, ?_⟩,
      ⟨Nat.le_refl _, Nat.le_refl _, Nat.le_succ _, rfl, fun _ h => h, ?_⟩⟩
    all_goals simp only [denotes_cons, named]
    · intro f' new h
      split at h
      · rename_i same
        cases h; subst same
        refine ⟨fun ⟨g, there, q, carries⟩ => ?_, fun h => absurd h foreign⟩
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
        exact ⟨entry, found, rfl, .inr ⟨Nat.le_refl _, m, u.free, here⟩⟩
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

private theorem Waits.announce {n : Nat} {waiting : List (TaskId × MutexId)} {p : Past}
    (h : Waits n waiting p) (task : TaskId) {m : MutexId} (known : m ∈ ids n) :
    Waits n ((task, m) :: waiting) (p.announce task m) := by
  refine ⟨fun t x => ?_, List.forall_mem_cons.mpr ⟨known, h.known⟩⟩
  by_cases same : x = m <;> simp [Past.announce, same, h.who]

/-- A plain statement keeps the waiters and the announcements in step. -/
private theorem act_waits {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    {σ σ' : Section} {a : Act} {e : ProgramEvent} {p : Past}
    (lowered : lowerAct names task m guard σ a = some (σ', e))
    (waits : Waits σ.shape.mutexes σ.waiting p) :
    Waits σ'.shape.mutexes σ'.waiting (p.after task a) := by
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
  | drop x | useFact f | grow r =>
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

private theorem Waits.lock {n : Nat} {waiting : List (TaskId × MutexId)} {p : Past}
    (h : Waits n waiting p) (task : TaskId) (m : MutexId) (guard : GuardId) :
    Waits n (acquired waiting task m) (p.lock task m guard) := by
  refine ⟨fun t x => ?_, fun e there => h.known e (List.mem_filter.mp there).1⟩
  by_cases same : x = m <;> simp [Past.lock, acquired, same, h.who]

def Past.release (p : Past) (task : TaskId) (m : MutexId) : Past :=
  { p with released := fun x => if x = m then task :: p.released x else p.released x }

/-- Inside a section: its own guard record, the ones around it, and the held
mutexes agree with what the lowering knows. -/
structure Inside (names : Names) (active : List TaskId) (p : Past) (task : TaskId)
    (held : List MutexId) (m : MutexId) (guard : GuardId) (σ : Section)
    (out : List GuardRecord) (holds : Held) (phase : Phase) (borrows : List BorrowId)
    (facts : List (FactId × Footprint)) (written : List Footprint) : Prop where
  acts : Acts active p task
  wired : Wired names.sizes names.ranks names.payloads σ.shape
  home : m ∈ ids σ.shape.mutexes
  agrees : Agrees names.sizes σ phase borrows facts written
  under : Under held m guard task σ out
  minted : ∀ g ∈ p.minted, g < σ.nextGuard
  standing : p.destroyed = []
  free : ∀ x, x ∉ m :: held → holds x = none
  recent : ∀ x g, holds x = some g → g < σ.nextGuard
  waits : Waits σ.shape.mutexes σ.waiting p

/-- The statements from `σ` to `τ` run exactly when they are accepted, and leave
the sections around them as they were. -/
def Runs (names : Names) (active : List TaskId) (task : TaskId) (held : List MutexId)
    (m : MutexId) (guard : GuardId) (out : List GuardRecord) (holds : Held) (σ τ : Section)
    (p : Past) (phase : Phase) (borrows : List BorrowId) (facts : List (FactId × Footprint))
    (written : List Footprint) (events : List ProgramEvent) (ok : Bool) : Prop :=
  (ok = true → ∃ p' phase' borrows' facts' written', Past.Same p p' ∧
    Inside names active p' task held m guard τ out holds phase' borrows' facts' written' ∧
    Since held σ τ ∧
    go names.ranks (during names.sizes active p σ.shape holds
        (record task m guard phase borrows facts written :: out)) events =
      some (during names.sizes active p' τ.shape holds
        (record task m guard phase' borrows' facts' written' :: out))) ∧
  (ok = false → go names.ranks (during names.sizes active p σ.shape holds
    (record task m guard phase borrows facts written :: out)) events = none)

private theorem lock_step {sizes : List Nat} {S : Shape} {active : List TaskId} {p : Past}
    {task : TaskId}
    (acts : Acts active p task) {m : MutexId} (home : m ∈ ids S.mutexes)
    {guard : GuardId} (fresh : guard ∉ p.minted) (standing : p.destroyed = []) {holds : Held}
    (free : holds m = none) (out : List GuardRecord) :
    step (during sizes active p S holds out) (.lock task m guard) =
      some (during sizes active (p.lock task m guard) S (holds.set m (some guard))
        (record task m guard .closed [] [] [] :: out)) := by
  have act := acts_act (sizes := sizes) (S := S) (held := holds) (guards := out) acts
  have msat := during_mutexSat (sizes := sizes) (active := active) (p := p) (held := holds)
    (guards := out) home
  have can : canLock (during sizes active p S holds out) task m guard = true := by
    simp only [canLock, act, msat]
    simp [during, fresh, standing, mutexRecord, free]
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.lock task m guard)
    (S := S) (S' := S)
    (held := holds) (held' := holds.set m (some guard)) (l := (ids S.mutexes).reverse)
    (f := fun r => if r.id == m then
      { r with holder := some guard, waiters := r.waiters.filter (· != task)
               observed := (r.releasedBy.map (fun x => (task, x))) ++ r.observed }
      else r) (by
    intro x _
    by_cases h : x = m
    · simp [mutexRecord, Held.set, h, Past.lock]
    · simp [mutexRecord, Held.set, h, Past.lock])
  simp only [step, can, ite_true, lockEffect]
  simp only [during, moved]
  rfl

private theorem release_step {sizes : List Nat} {ranks : RankMap} {S : Shape}
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {m : MutexId} {guard : GuardId} {holds : Held} (free : holds m = none)
    (others : ∀ x, holds x ≠ some guard) {out : List GuardRecord}
    (older : ∀ g ∈ out, g.id < guard) (facts : List (FactId × Footprint))
    (written : List Footprint) (raises : Bool) :
    advance ranks (during sizes active p S (holds.set m (some guard))
        (record task m guard .closed [] facts written :: out)) (leaving task guard raises) =
      some (during sizes active (p.release task m) S holds out) := by
  have can : canRelease (during sizes active p S (holds.set m (some guard))
      (record task m guard .closed [] facts written :: out)) task guard = true := by
    have act := acts_act (sizes := sizes) (S := S) (held := holds.set m (some guard))
      (guards := record task m guard .closed [] facts written :: out) acts
    have sat := during_guardSat (sizes := sizes) (active := active) (p := p) (S := S)
      (held := holds.set m (some guard)) (record task m guard .closed [] facts written) out
    simp only [record] at sat act ⊢
    simp only [canRelease, act, sat]
    simp
  have moved := mutexes_congr (sizes := sizes) (p := p) (p' := p.release task m)
    (S := S) (S' := S)
    (held := holds.set m (some guard)) (held' := holds) (l := (ids S.mutexes).reverse)
    (f := fun r => if r.holder == some guard then
      { r with holder := none, releasedBy := task :: r.releasedBy } else r) (by
    intro x _
    by_cases h : x = m
    · simp [mutexRecord, Held.set, h, Past.release, free]
    · simp [mutexRecord, Held.set, h, Past.release, others])
  have rest : out.filter (fun r => r.id != guard) = out :=
    List.filter_eq_self.mpr fun g h => by simpa using Nat.ne_of_lt (older g h)
  cases raises <;>
    (simp only [leaving, advance, step, can, ite_true, releaseEffect, Bool.false_eq_true,
       ite_false]
     simp only [during, moved]
     simp [record, rest, Past.release])

private theorem unsettled_step {sizes : List Nat} {ranks : RankMap} {S : Shape}
    {active : List TaskId} {p : Past} {task : TaskId} {m : MutexId} {guard : GuardId}
    {holds : Held} {out : List GuardRecord} {σ : Section} {phase : Phase}
    {borrows : List BorrowId} {facts : List (FactId × Footprint)} {written : List Footprint}
    (agrees : Agrees sizes σ phase borrows facts written) (unsettled : σ.settled = false)
    (raises : Bool) :
    advance ranks (during sizes active p S holds
      (record task m guard phase borrows facts written :: out)) (leaving task guard raises) =
        none := by
  have cannot : canRelease (during sizes active p S holds
      (record task m guard phase borrows facts written :: out)) task guard = false := by
    have sat := during_guardSat (sizes := sizes) (active := active) (p := p) (S := S)
      (held := holds) (record task m guard phase borrows facts written) out
    have hp := agrees.phase
    have hb := agrees.borrows
    simp only [record] at sat ⊢
    simp only [canRelease, hp, hb]
    cases hr : σ.region <;> cases hl : σ.live <;> simp_all [Section.settled]
  cases raises <;> simp [leaving, advance, step, cannot]

private theorem settled_closed {sizes : List Nat} {σ : Section} {phase : Phase}
    {borrows : List BorrowId} {facts : List (FactId × Footprint)} {written : List Footprint}
    (agrees : Agrees sizes σ phase borrows facts written)
    (settled : σ.settled = true) : phase = .closed ∧ borrows = [] := by
  have hp := agrees.phase
  have hb := agrees.borrows
  cases hr : σ.region <;> cases hl : σ.live <;> simp_all [Section.settled]

/-- A whole section, from the state before its lock to the state after its exit,
given what its body does. -/
private theorem section_run {names : Names} {active : List TaskId}
    {p : Past} {task : TaskId} (acts : Acts active p task) {held : List MutexId}
    {m : MutexId} {S : Shape} (home : m ∈ ids S.mutexes) {guard : GuardId}
    (fresh : guard ∉ p.minted) (standing : p.destroyed = []) {holds : Held}
    (free : holds m = none) (others : ∀ x, holds x ≠ some guard) {out : List GuardRecord}
    (older : ∀ g ∈ out, g.id < guard)
    (rule : (names.ranks.isEmpty || rankAdmits names.ranks
      (during names.sizes active p S holds out) task m) = true)
    {σ τ : Section} (shape : σ.shape = S) {events : List ProgramEvent} {ok : Bool}
    (raises : Bool)
    (body : Runs names active task held m guard out (holds.set m (some guard)) σ τ
      (p.lock task m guard) .closed [] [] [] events ok) :
    ((ok && τ.settled) = true → ∃ p' phase' borrows' facts' written',
      Past.Same p (p'.release task m) ∧
      Inside names active p' task held m guard τ out (holds.set m (some guard)) phase' borrows'
        facts' written' ∧
      Since held σ τ ∧
      go names.ranks (during names.sizes active p S holds out)
          (.lock task m guard :: events ++ [leaving task guard raises]) =
        some (during names.sizes active (p'.release task m) τ.shape holds out)) ∧
    ((ok && τ.settled) = false →
      go names.ranks (during names.sizes active p S holds out)
        (.lock task m guard :: events ++ [leaving task guard raises]) = none) := by
  subst shape
  have locked := lock_step (sizes := names.sizes) acts home fresh standing free out
  have entered : advance names.ranks (during names.sizes active p σ.shape holds out)
      (.lock task m guard) = step (during names.sizes active p σ.shape holds out)
        (.lock task m guard) := by simp only [advance, rule, ite_true]
  rw [List.cons_append, run_cons, entered, locked, Option.bind_some, go_append]
  obtain ⟨good, bad⟩ := body
  cases ok with
  | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
  | true =>
    obtain ⟨p', phase, borrows, facts, written, same, inside, since, ran⟩ := good rfl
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
    {S : Shape} {holds : Held} {guards : List GuardRecord} {task : TaskId}
    (holders : ∀ g ∈ guards, g.holder = task) (ranks : RankMap) (m : MutexId) :
    rankAdmits ranks (during sizes active p S holds guards) task m =
      ordered ranks (guards.map GuardRecord.mutex) m := by
  have all : heldMutexes (during sizes active p S holds guards) task =
      guards.map GuardRecord.mutex := by
    simp only [heldMutexes, during]
    rw [List.filter_eq_self.mpr fun g h => by simpa using holders g h]
  simp only [rankAdmits, ordered, all]
  rfl

mutual
private theorem line_run {names : Names} {active : List TaskId}
    {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId}
      {out : List GuardRecord} {holds : Held} {σ τ : Section} {p : Past} {phase : Phase}
      {borrows : List BorrowId} {facts : List (FactId × Footprint)}
      {written : List Footprint} {events : List ProgramEvent}
      {ok : Bool},
      Inside names active p task held m guard σ out holds phase borrows facts written →
      lowerLine names task held m guard σ line = some (τ, events, ok) →
      Runs names active task held m guard out holds σ τ p phase borrows facts written events ok := by
  match line with
  | .act a =>
    intro held m guard out holds σ τ p phase borrows facts written events ok inside lowered
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨good, bad⟩ := act_step (p := p) (holds := holds) inside.acts
      inside.standing inside.wired inside.home inside.agrees inside.under one
    simp only [Runs, run_cons]
    refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
    obtain ⟨phase', borrows', facts', written', agrees, wired, stepped⟩ := good h
    obtain ⟨under, since⟩ := act_under inside.wired.single inside.under one h
    obtain ⟨same, minted⟩ := after_history p task a
    exact ⟨p.after task a, phase', borrows', facts', written', same,
      ⟨⟨inside.acts.1, same.terminal ▸ inside.acts.2⟩, wired,
        since.mutexes ▸ inside.home, agrees, under,
        fun g h => Nat.lt_of_lt_of_le (inside.minted g (minted ▸ h)) since.guard,
        same.destroyed.trans inside.standing, inside.free,
        fun x g h => Nat.lt_of_lt_of_le (inside.recent x g h) since.guard,
        act_waits one inside.waits⟩,
      since, by rw [stepped]; rfl⟩
  | .nested m' body raises =>
    intro held m guard out holds σ τ p phase borrows facts written events ok inside lowered
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      exact ⟨by simp, fun _ => rfl⟩
    rename_i ranked
    split at lowered
    case isFalse => cases lowered
    rename_i known
    split at lowered
    · cases lowered
    rename_i ρ inner okInner whole
    split at lowered
    · cases lowered
    cases lowered
    have agrees := inside.agrees
    have under := inside.under
    have holders : ∀ g ∈ record task m guard phase borrows facts written :: out,
        g.holder = task := by
      intro g h
      rcases List.mem_cons.mp h with rfl | h
      · rfl
      · exact under.holders g h
    have rule := ordered_admits (sizes := names.sizes) (active := active) (p := p)
      (S := σ.shape) (holds := holds) holders names.ranks m'
    rw [List.map_cons, under.mutexes, show (record task m guard phase borrows facts
      written).mutex = m from rfl] at rule
    cases rises : ordered names.ranks (m :: held) m' with
    | false =>
      refine ⟨by simp, fun _ => ?_⟩
      have refused : advance names.ranks (during names.sizes active p σ.shape holds
          (record task m guard phase borrows facts written :: out)) (.lock task m' σ.nextGuard) =
            none := by simp only [advance, rule, rises]; simp [ranked]
      rw [List.cons_append, run_cons, refused]; rfl
    | true =>
      have free' := ordered_fresh rises
      have older : ∀ g ∈ record task m guard phase borrows facts written :: out,
          g.id < σ.nextGuard := by
        intro g h
        rcases List.mem_cons.mp h with rfl | h
        · exact under.own
        · exact Nat.lt_trans (under.older g h) under.own
      have unheld := inside.free m' free'
      have others : ∀ x, holds x ≠ some σ.nextGuard := fun x h =>
        Nat.lt_irrefl _ (inside.recent x _ h)
      have entered : Inside names active (p.lock task m' σ.nextGuard) task (m :: held) m'
          σ.nextGuard (σ.enter task m') (record task m guard phase borrows facts written :: out)
          (holds.set m' (some σ.nextGuard)) .closed [] [] [] := by
        refine ⟨inside.acts, inside.wired, known, ⟨by simp [Section.enter], rfl, fun _ => rfl,
          rfl, by simp [Section.enter], by simp [Section.enter], by simp,
          by simp [Section.enter], by simp, agrees.named⟩, ⟨free', ?_, holders, older, Nat.lt_succ_self _, ?_, ?_, ?_, ?_, ?_, ?_⟩,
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
        · intro g h x there
          rcases List.mem_cons.mp h with rfl | h
          · exact agrees.minted x there
          · exact under.minted g h x there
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
      obtain ⟨good, bad⟩ := section_run inside.acts known fresh inside.standing unheld
        others older (by rw [rule, rises]; simp) (σ := σ.enter task m') rfl raises
          (lines_run body entered whole)
      simp only [Bool.true_and]
      refine ⟨fun h => ?_, bad⟩
      obtain ⟨p', phase', borrows', facts', written', same, within, since, ran⟩ := good h
      have back : Since (m :: held) σ ρ :=
        ⟨Nat.le_trans (Nat.le_succ _) since.guard, since.borrow, since.fact,
          since.mutexes, since.pairs, since.names⟩
      have grown : σ.nextGuard ≤ ρ.nextGuard := back.guard
      have single := within.wired.single
      refine ⟨p'.release task m', phase, borrows, facts, written, same, ⟨?_, within.wired,
        back.mutexes ▸ inside.home, ?_, ?_, ?_, ?_,
        inside.free, fun x g h => Nat.lt_of_lt_of_le (inside.recent x g h) grown,
        ⟨within.waits.who, within.waits.known⟩⟩, ?_, ran⟩
      · exact ⟨inside.acts.1, by rw [same.terminal]; exact inside.acts.2⟩
      · refine ⟨?_, agrees.written, ?_, agrees.borrows,
          fun entry h => Nat.lt_of_lt_of_le (agrees.below entry h) back.borrow, agrees.distinct,
          fun id h => Nat.lt_of_lt_of_le (agrees.minted id h) back.fact,
          back.denoted single (P := fun id => ∃ q, (id, q) ∈ facts)
            (fun id ⟨q, h⟩ => agrees.minted _ h) (fun f h entry found =>
              ⟨m, List.mem_cons_self, under.mine f h entry found⟩) agrees.denoted,
          fun f new found q there => ?_, within.agrees.named⟩
        · rw [agrees.phase]
          cases hr : σ.region <;> simp [Section.resume, Section.spoil, hr]
        · intro h
          refine agrees.clean fun hr => h ?_
          simp [Section.resume, Section.spoil, hr]
        · obtain ⟨old, foundOld, about, how⟩ := back.names f new found
          rcases how with rfl | ⟨later, _⟩
          · exact agrees.about f _ foundOld q there
          · exact absurd (agrees.minted _ there) (Nat.not_lt.mpr later)
      · refine ⟨under.free, under.mutexes, under.holders, under.older,
          Nat.lt_of_lt_of_le under.own grown,
          fun g h b there => Nat.lt_of_lt_of_le (under.borrows g h b there) back.borrow,
          under.apart,
          fun g h id there => Nat.lt_of_lt_of_le (under.minted g h id there) back.fact,
          back.denoted single (P := fun id => ∃ g ∈ out, ∃ q, (id, q) ∈ g.facts)
            (fun id ⟨g, h, _, there⟩ => under.minted g h _ there)
            (fun f h entry found => by
              obtain ⟨x, there, guards⟩ := under.theirs f h entry found
              exact ⟨x, List.mem_cons_of_mem _ there, guards⟩) under.relies, ?_, ?_⟩
        · intro f h entry found
          obtain ⟨old, foundOld, about, _⟩ := back.names f entry found
          exact about ▸ back.pairs _ (under.mine f h old foundOld)
        · intro f h entry found
          obtain ⟨old, foundOld, about, _⟩ := back.names f entry found
          exact (under.theirs f h old foundOld).imp fun _ there =>
            ⟨there.1, about ▸ back.pairs _ there.2⟩
      · exact within.minted
      · rw [same.destroyed]; exact inside.standing
      · refine ⟨back.guard, back.borrow, back.fact, back.mutexes, back.pairs,
          fun f new found => ?_⟩
        obtain ⟨old, foundOld, about, how⟩ := back.names f new found
        exact ⟨old, foundOld, about, how.imp_right fun ⟨later, x, away, there⟩ =>
          ⟨later, x, fun h => away (List.mem_cons_of_mem _ h), there⟩⟩
private theorem lines_run {names : Names} {active : List TaskId}
    {task : TaskId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId}
      {out : List GuardRecord} {holds : Held} {σ τ : Section} {p : Past} {phase : Phase}
      {borrows : List BorrowId} {facts : List (FactId × Footprint)}
      {written : List Footprint} {events : List ProgramEvent}
      {ok : Bool},
      Inside names active p task held m guard σ out holds phase borrows facts written →
      lowerLines names task held m guard σ body = some (τ, events, ok) →
      Runs names active task held m guard out holds σ τ p phase borrows facts written events ok := by
  match body with
  | [] =>
    intro held m guard out holds σ τ p phase borrows facts written events ok inside lowered
    simp only [lowerLines] at lowered
    cases lowered
    exact ⟨fun _ => ⟨p, phase, borrows, facts, written, ⟨rfl, rfl, rfl, rfl⟩, inside,
      ⟨Nat.le_refl _, Nat.le_refl _, Nat.le_refl _, rfl, fun _ h => h, fun f new found =>
        ⟨new, found, rfl, .inl rfl⟩⟩, rfl⟩, fun h => nomatch h⟩
  | line :: rest =>
    intro held m guard out holds σ τ p phase borrows facts written events ok inside lowered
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
    obtain ⟨good, bad⟩ := line_run line inside here
    simp only [Runs, go_append]
    cases ok₁ with
    | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
    | true =>
      obtain ⟨p₁, phase₁, borrows₁, facts₁, written₁, same₁, inside₁, since₁, ran₁⟩ := good rfl
      obtain ⟨good', bad'⟩ := lines_run rest inside₁ later
      rw [ran₁, Option.bind_some]
      refine ⟨fun h => ?_, fun h => bad' (by simpa using h)⟩
      obtain ⟨p₂, phase₂, borrows₂, facts₂, written₂, same₂, inside₂, since₂, ran₂⟩ :=
        good' (by simpa using h)
      exact ⟨p₂, phase₂, borrows₂, facts₂, written₂, same₁.trans same₂, inside₂,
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
  created : p.mutexes = (ids n.shape.mutexes).reverse
  standing : p.destroyed = []
  facts : ∀ entry ∈ n.facts, entry.current < n.fact
  waits : Waits n.shape.mutexes n.waiting p

/-- A task's own statements declare nothing. A growth changes what the mutexes
guard, not which ones there are, and a worker takes the next task identities. -/
structure Keeps (n n' : Scope) : Prop where
  payloads : n'.payloads = n.payloads
  mutexes : n'.shape.mutexes = n.shape.mutexes
  task : n.task ≤ n'.task

private theorem Keeps.trans {a b c : Scope} (h : Keeps a b) (h' : Keeps b c) : Keeps a c :=
  ⟨h'.payloads.trans h.payloads, h'.mutexes.trans h.mutexes, Nat.le_trans h.task h'.task⟩

/-- What a task's own statements leave of the tasks there were before: none of them
has ended, and each keeps its creator. -/
private structure Kept (k : Nat) (p p' : Past) : Prop where
  terminal : ∀ t < k, t ∈ p'.terminal → t ∈ p.terminal
  parents : ∀ e ∈ p.parents, e ∈ p'.parents

private theorem Kept.same {k : Nat} {p p' : Past} (terminal : p'.terminal = p.terminal)
    (parents : p'.parents = p.parents) : Kept k p p' :=
  ⟨fun _ _ h => terminal ▸ h, fun _ h => parents ▸ h⟩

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

/-- A statement without a guard reaches a payload exactly when the entry runs it
and no mutex guards the payload. -/
private theorem bare_step {sizes : List Nat} {ranks : RankMap} {k : Nat} {S : Shape}
    (w : Wired sizes ranks k S)
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {r : ResourceId} (low : 1 ≤ r) (high : r ≤ k) (kind : AccessKind) :
    step (during sizes active p S idle []) (.access task (cell sizes r) kind none) =
      if (task == 0 && !S.guarded r) then
        some (during sizes active p S idle []) else none := by
  have act := acts_act (sizes := sizes) (S := S) (held := idle) (guards := []) acts
  have prot := during_protector (active := active) (p := p) (held := idle) (guards := []) w
    low high
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  cases hg : S.guarded r with
  | true =>
    obtain ⟨m, found, _⟩ := owner_guarded hg
    simp only [step, canAccessUnguarded, prot, found]
    simp
  | false =>
    obtain ⟨found, own⟩ := owner_free hg
    have share : (during sizes active p S idle []).taskShare task (cell sizes r) =
        if task = 0 then fullAccess else 0 := by
      have := one_share (h := holding sizes S.pairs) (r := r)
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

private theorem act_keeps {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    {σ σ' : Section} {a : Act} {e : ProgramEvent}
    (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    σ'.shape.mutexes = σ.shape.mutexes := by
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
  | drop x | useFact f | grow r =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered; cases same; rfl

mutual
private theorem line_keeps {names : Names} {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List ProgramEvent} {ok : Bool},
      lowerLine names task held m guard σ line = some (σ', events, ok) →
      σ'.shape.mutexes = σ.shape.mutexes := by
  match line with
  | .act a =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact act_keeps one
  | .nested m' body raises =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      rfl
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    have kept := lines_keep body whole
    exact kept
  termination_by structural line
private theorem lines_keep {names : Names} {task : TaskId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List ProgramEvent} {ok : Bool},
      lowerLines names task held m guard σ body = some (σ', events, ok) →
      σ'.shape.mutexes = σ.shape.mutexes := by
  match body with
  | [] =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLines] at lowered
    cases lowered; rfl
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
    exact (lines_keep rest later).trans (line_keeps line first)
  termination_by structural body
end

mutual
private theorem lowerItem_keeps {sizes : List Nat} {ranks : RankMap} (item : Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope} {events : List ProgramEvent}
      {ok : Bool}, lowerItem sizes ranks task reach n item = some (n', events, ok) →
      Keeps n n' := by
  match item with
  | .bare r kind | .useFact f =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact ⟨rfl, rfl, Nat.le_refl _⟩
  | .wait m =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    exact ⟨rfl, rfl, Nat.le_refl _⟩
  | .locked m body raises =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    · split at lowered
      · cases lowered
      rename_i whole
      split at lowered <;> cases lowered
      exact ⟨rfl, lines_keep body whole, Nat.le_refl _⟩
    · cases lowered
  | .worker crossing body =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    have kept := lowerItems_keeps body whole
    exact ⟨kept.payloads, kept.mutexes, Nat.le_of_succ_le kept.task⟩
  termination_by structural item
private theorem lowerItems_keeps {sizes : List Nat} {ranks : RankMap} (items : List Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope} {events : List ProgramEvent}
      {ok : Bool}, lowerItems sizes ranks task reach n items = some (n', events, ok) →
      Keeps n n' := by
  match items with
  | [] =>
    intro task reach n n' events ok lowered
    simp only [lowerItems] at lowered
    cases lowered; exact ⟨rfl, rfl, Nat.le_refl _⟩
  | item :: rest =>
    intro task reach n n' events ok lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i here
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (lowerItem_keeps item here).trans (lowerItems_keeps rest later)
  termination_by structural items
end

mutual
/-- One item: it runs exactly when accepted, and returns to idle mutexes and to the
tasks that were running before. -/
private theorem item_run {sizes : List Nat} {ranks : RankMap} (item : Item) :
    ∀ {active : List TaskId} {task : TaskId} {reach : Option ResourceId} {p : Past}
      {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      Wired sizes ranks n.payloads n.shape → Acts active p task → (∀ t ∈ active, t < n.task) →
      Ahead n p → lowerItem sizes ranks task reach n item = some (n', events, ok) →
      (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.shape ∧ Ahead n' p' ∧
        Kept n.task p p' ∧
        go ranks (during sizes active p n.shape idle []) events =
          some (during sizes active p' n'.shape idle [])) ∧
      (ok = false → go ranks (during sizes active p n.shape idle []) events = none) := by
  match item with
  | .bare r kind =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItem] at lowered
    obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨rfl, low, high⟩ := resolved found
    have stepped : advance ranks (during sizes active p n.shape idle [])
        (.access task (cell (n.names sizes ranks reach).sizes r) kind none) = _ :=
      bare_step w acts low high kind
    refine ⟨fun h => ⟨p, w, ahead, .same rfl rfl, ?_⟩, fun h => ?_⟩
    · rw [run_cons, stepped, h]; rfl
    · rw [run_cons, stepped, h]; rfl
  | .useFact f =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItem] at lowered
    obtain ⟨entry, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    refine ⟨by simp, fun _ => ?_⟩
    simp [go, advance, step, canUseFact, during]
  | .wait m =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    rename_i known
    refine ⟨fun _ => ⟨p.announce task m, w, ⟨ahead.guards, ahead.tasks,
      ahead.positive, ahead.root, ahead.created, ahead.standing, ahead.facts,
      ahead.waits.announce task known⟩, .same rfl rfl, ?_⟩, fun h => nomatch h⟩
    rw [run_cons, show advance ranks _ (.registerWaiter task m) = _ from
      wait_step acts ahead.standing known (holds := idle) []]
    rfl
  | .locked m body raises =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    rename_i known
    split at lowered
    · cases lowered
    rename_i σ inner ok' whole
    split at lowered
    · cases lowered
    cases lowered
    have entered : Inside (n.names sizes ranks reach) active (p.lock task m n.guard) task []
        m n.guard (n.enter task m) [] (idle.set m (some n.guard)) .closed [] [] [] := by
      refine ⟨acts, w, known, ⟨by simp [Scope.enter], rfl, fun _ => rfl, rfl,
        by simp [Scope.enter], by simp [Scope.enter], by simp, by simp [Scope.enter], by simp,
        ahead.facts⟩,
        ⟨by simp, rfl, by simp, by simp, Nat.lt_succ_self _, by simp, by simp, by simp,
          by simp [Scope.enter], by simp [Scope.enter], by simp [Scope.enter]⟩,
        ?_, ahead.standing, ?_, ?_, ahead.waits.lock task m n.guard⟩
      · intro g h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (ahead.guards g h)
      · intro x h
        have apart : x ≠ m := by simpa using h
        simp [Held.set, apart, idle]
      · intro x g h
        simp only [Held.set] at h
        split at h
        · cases h; exact Nat.lt_succ_self _
        · cases h
    have rule : (ranks.isEmpty || rankAdmits ranks (during sizes active p n.shape idle [])
        task m) = true := by
      have := w.ranked _ known
      rw [ordered_admits (by simp)]
      cases h : rankOf ranks m <;> simp_all [ordered]
    obtain ⟨good, bad⟩ := section_run (names := n.names sizes ranks reach) acts known
      (fun h => Nat.lt_irrefl _ (ahead.guards _ h)) ahead.standing (holds := idle) rfl
      (by simp [idle]) (out := []) (by simp) rule (σ := n.enter task m) rfl raises
      (lines_run (names := n.names sizes ranks reach) body entered whole)
    refine ⟨fun h => ?_, bad⟩
    obtain ⟨p', _, _, _, _, same, inside, _, ran⟩ := good h
    exact ⟨p'.release task m, inside.wired, ⟨inside.minted, by rw [same.terminal]; exact ahead.tasks,
      ahead.positive, by rw [same.terminal]; exact ahead.root,
      (same.mutexes.trans ahead.created).trans (by rw [show (n.leave σ).shape.mutexes = _ from lines_keep body whole]; rfl), same.destroyed.trans ahead.standing,
      inside.agrees.named, ⟨inside.waits.who, inside.waits.known⟩⟩, .same same.terminal same.parents, ran⟩
  | .worker crossing body =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    split at lowered
    · cases lowered
    rename_i reach' _ n₁ inner ok₁ whole
    cases lowered
    have creator : task < n.task := young task acts.1
    have unborn : n.task ∉ p.terminal := fun h => Nat.lt_irrefl _ (ahead.tasks _ h)
    have absent : n.task ∉ active := fun h => Nat.lt_irrefl _ (young _ h)
    let q : Past := { p with parents := (n.task, task) :: p.parents }
    have spawned : advance ranks (during sizes active p n.shape idle []) (.spawn task n.task) =
        some (during sizes (n.task :: active) q n.shape idle []) := by
      have can : canSpawn (during sizes active p n.shape idle []) task n.task = true := by
        simp only [canSpawn, acts_act acts]
        simp [during, unborn, absent]
      simp only [advance, step, can, ite_true, spawnEffect]
      rfl
    have acts' : Acts (n.task :: active) q n.task := ⟨List.mem_cons_self, unborn⟩
    have ahead' : Ahead { n with task := n.task + 1 } q :=
      ⟨ahead.guards, fun t h => Nat.lt_succ_of_lt (ahead.tasks t h), Nat.succ_pos _,
        ahead.root, ahead.created, ahead.standing, ahead.facts,
        ⟨ahead.waits.who, ahead.waits.known⟩⟩
    have keeps := lowerItems_keeps body whole
    obtain ⟨good, bad⟩ := items_run body (n := { n with task := n.task + 1 }) w acts'
      (List.forall_mem_cons.mpr
        ⟨Nat.lt_succ_self _, fun t h => Nat.lt_succ_of_lt (young t h)⟩) ahead' whole
    rw [List.cons_append, run_cons, spawned, Option.bind_some, go_append]
    refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
    obtain ⟨p₁, w₁, ahead₁, kept, ran⟩ := good h
    have running : task ∉ p₁.terminal := fun h =>
      acts.2 (kept.terminal task (Nat.lt_succ_of_lt creator) h)
    have running' : n.task ∉ p₁.terminal := fun h =>
      unborn (kept.terminal n.task (Nat.lt_succ_self _) h)
    have mine : (n.task, task) ∈ p₁.parents := kept.parents _ List.mem_cons_self
    refine ⟨{ p₁ with terminal := n.task :: p₁.terminal
                      joined := (n.task, task) :: p₁.joined }, w₁, ⟨ahead₁.guards,
      List.forall_mem_cons.mpr ⟨keeps.task, ahead₁.tasks⟩, ahead₁.positive, ?_,
      ahead₁.created, ahead₁.standing, ahead₁.facts,
      ⟨ahead₁.waits.who, ahead₁.waits.known⟩⟩, ⟨fun t old h => ?_, fun e h =>
        kept.parents e (List.mem_cons_of_mem _ h)⟩, ?_⟩
    · intro h
      rcases List.mem_cons.mp h with h | h
      · exact Nat.ne_of_lt ahead.positive h
      · exact ahead₁.root h
    · rcases List.mem_cons.mp h with rfl | h
      · exact absurd old (Nat.lt_irrefl _)
      · exact kept.terminal t (Nat.lt_succ_of_lt old) h
    · have can : canJoin (during sizes (n.task :: active) p₁ n'.shape idle []) task n.task =
          true := by
        simp [canJoin, State.act, during, acts.1, running, running', mine]
      rw [ran, Option.bind_some]
      simp only [go, advance, step, can, ite_true, joinEffect, Option.bind_some]
      simp [during, mutexRecord]
  termination_by structural item
private theorem items_run {sizes : List Nat} {ranks : RankMap} (items : List Item) :
    ∀ {active : List TaskId} {task : TaskId} {reach : Option ResourceId} {p : Past}
      {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      Wired sizes ranks n.payloads n.shape → Acts active p task → (∀ t ∈ active, t < n.task) →
      Ahead n p → lowerItems sizes ranks task reach n items = some (n', events, ok) →
      (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.shape ∧ Ahead n' p' ∧
        Kept n.task p p' ∧
        go ranks (during sizes active p n.shape idle []) events =
          some (during sizes active p' n'.shape idle [])) ∧
      (ok = false → go ranks (during sizes active p n.shape idle []) events = none) := by
  match items with
  | [] =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItems] at lowered
    cases lowered
    exact ⟨fun _ => ⟨p, w, ahead, .same rfl rfl, rfl⟩, fun h => nomatch h⟩
  | item :: rest =>
    intro active task reach p n n' events ok w acts young ahead lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i n₁ first ok₁ here
    split at lowered
    · cases lowered
    split at lowered
    · cases lowered
    rename_i n₂ more ok₂ later
    cases lowered
    obtain ⟨good, bad⟩ := item_run item w acts young ahead here
    have older := (lowerItem_keeps item here).task
    rw [go_append]
    cases ok₁ with
    | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
    | true =>
      obtain ⟨p₁, w₁, ahead₁, kept, ran⟩ := good rfl
      have acts₁ : Acts active p₁ task :=
        ⟨acts.1, fun h => acts.2 (kept.terminal task (young task acts.1) h)⟩
      obtain ⟨good', bad'⟩ := items_run rest w₁ acts₁
        (fun t h => Nat.lt_of_lt_of_le (young t h) older) ahead₁ later
      rw [ran, Option.bind_some]
      refine ⟨fun h => ?_, fun h => bad' (by simpa using h)⟩
      obtain ⟨p₂, w₂, ahead₂, kept', ran₂⟩ := good' (by simpa using h)
      exact ⟨p₂, w₂, ahead₂, ⟨fun t old h =>
        kept.terminal t old (kept'.terminal t (Nat.lt_of_lt_of_le old older) h),
        fun e h => kept'.parents e (kept.parents e h)⟩, ran₂⟩
  termination_by structural items
end

/-! ## The entry's statements -/

/-- What a statement adds to the declarations. -/
private theorem lowerStmt_counts {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List ProgramEvent} {ok : Bool}
    (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok)) :
    n'.payloads = n.payloads + stmt.size.toList.length ∧
      n'.shape.mutexes = n.shape.mutexes + stmt.guarded.toList.length := by
  cases stmt with
  | payload bytes => cases lowered; exact ⟨rfl, rfl⟩
  | mutex r rank => simp only [lowerStmt] at lowered; split at lowered <;> cases lowered; exact ⟨rfl, rfl⟩
  | fact r => simp only [lowerStmt] at lowered; split at lowered <;> cases lowered; exact ⟨rfl, rfl⟩
  | own item =>
    have keeps := lowerItem_keeps item lowered
    exact ⟨keeps.payloads, by rw [keeps.mutexes]; rfl⟩

private theorem lowerStmts_mutexes {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      lowerStmts sizes ranks n body = some (n', events, ok) →
      n'.shape.mutexes = n.shape.mutexes + (body.filterMap Stmt.guarded).length := by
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
    (w : Wired sizes ranks n.payloads n.shape) {p : Past} (ahead : Ahead n p) {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ n.payloads)
    (ranked : (ranks.isEmpty || (rankOf ranks (n.shape.mutexes + 1)).isSome) = true) :
    (n.shape.guarded r = false → ∃ p',
      Wired sizes ranks n.payloads (n.shape.declare r) ∧
      Ahead { n with shape := n.shape.declare r } p' ∧
      step (during sizes [0] p n.shape idle [])
          (.createMutex 0 (n.shape.mutexes + 1) [cell sizes r] n.shape.next) =
        some (during sizes [0] p' (n.shape.declare r) idle [])) ∧
    (n.shape.guarded r = true →
      step (during sizes [0] p n.shape idle [])
        (.createMutex 0 (n.shape.mutexes + 1) [cell sizes r] n.shape.next) = none) := by
  have inside : r ∈ ids sizes.length := mem_ids.mpr ⟨low, Nat.le_trans high w.fits⟩
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  have wider : ∀ m ∈ ids n.shape.mutexes, m ∈ ids (n.shape.mutexes + 1) := fun m h =>
    ids_succ _ ▸ List.mem_append_left _ h
  have newest : n.shape.mutexes + 1 ∈ ids (n.shape.mutexes + 1) :=
    mem_ids.mpr ⟨Nat.succ_pos _, Nat.le_refl _⟩
  have unborn : ∀ m ∈ ids n.shape.mutexes, m ≠ n.shape.mutexes + 1 := fun m h =>
    Nat.ne_of_lt (Nat.lt_succ_of_le (mem_ids.mp h).2)
  constructor
  · intro free
    have apart : ∀ e ∈ n.shape.pairs, e.2 ≠ r := by
      simpa [Shape.guarded, List.any_eq_false] using free
    let p' : Past := { p with
      mutexes := (n.shape.mutexes + 1) :: p.mutexes
      released := fun x => if x = n.shape.mutexes + 1 then [] else p.released x
      observed := fun x => if x = n.shape.mutexes + 1 then [] else p.observed x }
    refine ⟨p', ⟨List.nodup_cons.mpr ⟨fun h => ?_, w.single⟩,
        List.forall_mem_cons.mpr ⟨newest, fun e h => wider _ (w.owned e h)⟩,
        List.forall_mem_cons.mpr ⟨⟨low, high⟩, w.valid⟩,
        List.forall_mem_cons.mpr ⟨⟨newest, by simp [Shape.declare, Shape.next]⟩, fun e h =>
          ⟨wider _ (w.stated e h).1, Nat.lt_succ_of_lt (w.stated e h).2⟩⟩,
        w.fits, w.sized, fun m h => ?_⟩,
      ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root,
        by simp [p', ahead.created, Shape.declare, ids_succ], ahead.standing, ahead.facts,
        ⟨ahead.waits.who, fun e h => wider _ (ahead.waits.known e h)⟩⟩, ?_⟩
    · obtain ⟨e, there, same⟩ := List.mem_map.mp h
      exact apart e there same
    · rcases List.mem_append.mp (ids_succ _ ▸ h) with h | h
      · exact w.ranked m h
      · cases List.mem_singleton.mp h; exact ranked
    · have act : (during sizes [0] p n.shape idle []).act 0 = true :=
        acts_act ⟨List.mem_singleton.mpr rfl, ahead.root⟩
      obtain ⟨unparked, full⟩ := parkable (active := [0]) (p := p) (held := idle) (guards := [])
        inside free
      have unminted : ¬ (n.shape.mutexes + 1) ∈ p.mutexes := by
        rw [ahead.created, List.mem_reverse]
        exact fun h => unborn _ h rfl
      have can : canCreateMutex (during sizes [0] p n.shape idle []) 0
          (n.shape.mutexes + 1) [cell sizes r] = true := by
        simp only [canCreateMutex, act, List.all_cons, unparked, full]
        simp [during, unminted, Footprint.valid, cell, pos]
      have mutexes : (ids n.shape.mutexes).reverse.map (mutexRecord sizes p n.shape idle) =
          (ids n.shape.mutexes).reverse.map (mutexRecord sizes p' (n.shape.declare r) idle) :=
        List.map_congr_left fun m h => by
          have other := unborn m (List.mem_reverse.mp h)
          simp [mutexRecord, p', other, Shape.declare, Shape.predicate, Shape.carried_cons,
            Shape.protects_cons]
      have holdings : (((ids sizes.length).map (holding sizes n.shape.pairs)).map fun h =>
          if h.custodian == .task 0 && [cell sizes r].contains h.footprint then
            { h with custodian := .mutex (n.shape.mutexes + 1) } else h) =
          (ids sizes.length).map (holding sizes (n.shape.declare r).pairs) := by
        have parked := parked_holdings (sizes := sizes) free (n.shape.mutexes + 1)
        simpa [Shape.declare] using parked
      have unawaited : p.waiters (n.shape.mutexes + 1) = [] :=
        List.eq_nil_iff_forall_not_mem.mpr fun t h =>
          unborn _ (ahead.waits.known _ ((ahead.waits.who t _).mp h)) rfl
      have none : n.shape.carried (n.shape.mutexes + 1) = [] ∧
          n.shape.protects sizes (n.shape.mutexes + 1) = [] := by
        constructor
        · simp only [Shape.carried, List.map_eq_nil_iff, List.filter_eq_nil_iff, beq_iff_eq]
          exact fun e h => unborn _ (w.stated e h).1
        · simp only [Shape.protects, List.reverse_eq_nil_iff, List.map_eq_nil_iff,
            List.filter_eq_nil_iff, beq_iff_eq]
          exact fun e h => unborn _ (w.owned e h)
      have fresh : mutexRecord sizes p' (n.shape.declare r) idle (n.shape.mutexes + 1) =
          ⟨n.shape.mutexes + 1, [cell sizes r], n.shape.next, [n.shape.next], 0, .none, [], [],
            []⟩ := by
        simp [mutexRecord, p', Shape.declare, Shape.predicate, Shape.carried_cons,
          Shape.protects_cons, none, idle, unawaited]
      simp only [step, can, ite_true, createMutexEffect]
      simp only [during, holdings, mutexes]
      simp [show (n.shape.declare r).mutexes = n.shape.mutexes + 1 from rfl, ids_succ, fresh, p']
  · intro taken
    obtain ⟨m, _, own⟩ := owner_guarded taken
    have parked : (during sizes [0] p n.shape idle []).parkedOver (cell sizes r) = true := by
      simp only [State.parkedOver, during, List.any_map, List.any_eq_true]
      exact ⟨r, inside, by simp [holding, own, cell, Footprint.overlaps, pos]⟩
    simp [step, canCreateMutex, parked]

/-- One entry statement, from and back to the entry running alone. -/
private theorem stmt_run {sizes : List Nat} {ranks : RankMap} {p : Past} {n n' : Scope}
    (w : Wired sizes ranks n.payloads n.shape) (ahead : Ahead n p) {stmt : Stmt}
    (room : n.payloads + stmt.size.toList.length ≤ sizes.length) {events : List ProgramEvent}
    {ok : Bool} (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok)) :
    (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.shape ∧ Ahead n' p' ∧
      go ranks (during sizes [0] p n.shape idle []) events =
        some (during sizes [0] p' n'.shape idle [])) ∧
    (ok = false → go ranks (during sizes [0] p n.shape idle []) events = none) := by
  cases stmt with
  | payload bytes =>
    cases lowered
    refine ⟨fun _ => ⟨p, ⟨w.single, w.owned, fun e h => ?_, w.stated, room, w.sized, w.ranked⟩,
      ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root, ahead.created, ahead.standing,
        ahead.facts, ⟨ahead.waits.who, ahead.waits.known⟩⟩, rfl⟩, fun h => nomatch h⟩
    exact ⟨(w.valid e h).1, Nat.le_succ_of_le (w.valid e h).2⟩
  | mutex r rank =>
    simp only [lowerStmt] at lowered
    split at lowered
    · rename_i known
      cases lowered
      cases ranked : ranks.isEmpty || (rankOf ranks (n.shape.mutexes + 1)).isSome with
      | false => exact ⟨by simp, fun _ => by simp [go, advance, ranked]⟩
      | true =>
        obtain ⟨good, bad⟩ := mutex_step w ahead known.1 known.2 ranked
        have plain : advance ranks (during sizes [0] p n.shape idle [])
            (.createMutex 0 (n.shape.mutexes + 1) [cell sizes r] n.shape.next) =
              step (during sizes [0] p n.shape idle [])
                (.createMutex 0 (n.shape.mutexes + 1) [cell sizes r] n.shape.next) := by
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
    obtain ⟨good, bad⟩ := item_run item w ⟨List.mem_singleton.mpr rfl, ahead.root⟩
      (by simpa using ahead.positive) ahead lowered
    refine ⟨fun h => ?_, bad⟩
    obtain ⟨p', w', a, _, r⟩ := good h
    exact ⟨p', w', a, r⟩

private theorem stmts_run {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {p : Past} {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      Wired sizes ranks n.payloads n.shape → Ahead n p →
      n.payloads + (body.filterMap Stmt.size).length ≤ sizes.length →
      lowerStmts sizes ranks n body = some (n', events, ok) →
      (ok = true → ∃ p', Wired sizes ranks n'.payloads n'.shape ∧ Ahead n' p' ∧
        go ranks (during sizes [0] p n.shape idle []) events =
          some (during sizes [0] p' n'.shape idle [])) ∧
      (ok = false → go ranks (during sizes [0] p n.shape idle []) events = none) := by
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

private theorem started {sizes : List Nat} : start sizes = during sizes [0] {} {} idle [] := by
  simp only [start, during]
  rfl

/-- The shape once the latest mutex is destroyed. -/
private def Shape.dropped (S : Shape) (n : Nat) : Shape :=
  ⟨n, S.pairs.filter fun e => e.1 != n + 1, S.predicates⟩

/-- One generation of scope exit goes when nobody still waits for it. Everything it
guards returns to the entry. -/
private theorem destroy_step {sizes : List Nat} (ranks : RankMap) {S : Shape} {n : Nat}
    {p : Past} (latest : S.mutexes = n + 1) (single : (S.pairs.map Prod.snd).Nodup)
    (root : 0 ∉ p.terminal) (unspent : n + 1 ∉ p.destroyed) :
    advance ranks (during sizes [0] p S idle []) (.destroyMutex 0 (n + 1)) =
      if (p.waiters (n + 1)).isEmpty then
        some (during sizes [0] { p with destroyed := (n + 1) :: p.destroyed } (S.dropped n)
          idle [])
      else none := by
  have home : n + 1 ∈ ids S.mutexes := by
    rw [latest]; exact mem_ids.mpr ⟨Nat.succ_pos _, Nat.le_refl _⟩
  let q : Past := { p with destroyed := (n + 1) :: p.destroyed }
  have msat := during_mutexSat (sizes := sizes) (active := [0]) (p := p) (held := idle)
    (guards := []) home
  have can : canDestroyMutex (during sizes [0] p S idle []) 0 (n + 1) =
      (p.waiters (n + 1)).isEmpty := by
    simp only [canDestroyMutex, msat]
    simp [State.act, during, mutexRecord, idle, root, unspent]
  have mutexes : ((ids S.mutexes).reverse.map (mutexRecord sizes p S idle)).filter
      (fun r => r.id != n + 1) = (ids n).reverse.map (mutexRecord sizes q (S.dropped n) idle) := by
    rw [latest, ids_succ, List.reverse_append, List.reverse_singleton, List.singleton_append,
      List.map_cons, List.filter_cons_of_neg (by simp [mutexRecord]), List.filter_eq_self.mpr]
    · refine List.map_congr_left fun m h => ?_
      have other : m ≠ n + 1 :=
        Nat.ne_of_lt (Nat.lt_succ_of_le (mem_ids.mp (List.mem_reverse.mp h)).2)
      have kept : (S.pairs.filter fun e => e.1 != n + 1).filter (fun e => e.1 == m) =
          S.pairs.filter fun e => e.1 == m := by
        rw [List.filter_filter]
        refine List.filter_congr fun e _ => ?_
        by_cases same : e.1 = m <;> simp [same, other]
      simp [mutexRecord, Shape.dropped, Shape.protects, Shape.predicate, Shape.carried, kept, q]
    · intro x h
      obtain ⟨m, hm, rfl⟩ := List.mem_map.mp h
      have := (mem_ids.mp (List.mem_reverse.mp hm)).2
      simpa [mutexRecord] using Nat.ne_of_lt (Nat.lt_succ_of_le this)
  have holdings : (((ids sizes.length).map (holding sizes S.pairs)).map fun h =>
      if h.custodian == .mutex (n + 1) then { h with custodian := .task 0 } else h) =
      (ids sizes.length).map (holding sizes (S.dropped n).pairs) := by
    rw [List.map_map]
    refine List.map_congr_left fun a _ => ?_
    cases found : S.pairs.find? fun e => e.2 == a with
    | none =>
      have gone : ((S.dropped n).pairs.find? fun e => e.2 == a) = none := by
        rw [List.find?_eq_none] at found ⊢
        exact fun e h => found e (List.mem_filter.mp h).1
      simp [holding, owner, found, gone]
    | some e =>
      obtain ⟨m, b⟩ := e
      have there := List.mem_of_find?_eq_some found
      have payload := List.find?_some found
      simp only [beq_iff_eq] at payload
      subst payload
      by_cases same : m = n + 1
      · subst same
        have gone : ((S.dropped n).pairs.find? fun e => e.2 == b) = none := by
          rw [List.find?_eq_none]
          intro e h hit
          obtain ⟨old, kept⟩ := List.mem_filter.mp h
          have hit : e.2 = b := by simpa using hit
          have := guarded_once single there (show (e.1, b) ∈ S.pairs from hit ▸ old)
          simp [this] at kept
        simp [holding, owner, found, gone]
      · have kept : ((S.dropped n).pairs.find? fun e => e.2 == b) = some (m, b) :=
          find_snd (single.sublist ((List.filter_sublist).map _))
            (List.mem_filter.mpr ⟨there, by simpa using same⟩)
        simp [holding, owner, found, kept, same]
  simp only [advance, step, can, destroyMutexEffect]
  split
  · simp only [during, mutexes, holdings]
    rfl
  · rfl

/-- Scope exit destroys the mutexes exactly when no announcement is left open. -/
private theorem mutexes_exit {sizes : List Nat} (ranks : RankMap) (n : Nat) :
    ∀ {p : Past} {S : Shape}, S.mutexes = n → (S.pairs.map Prod.snd).Nodup →
      (∀ e ∈ S.pairs, e.1 ∈ ids n) → 0 ∉ p.terminal → (∀ m ∈ ids n, m ∉ p.destroyed) →
      go ranks (during sizes [0] p S idle []) ((ids n).reverse.map (.destroyMutex 0)) =
        if (ids n).reverse.all fun m => (p.waiters m).isEmpty then
          some (during sizes [0] { p with destroyed := ids n ++ p.destroyed }
            ⟨0, [], S.predicates⟩ idle []) else none := by
  induction n with
  | zero =>
    intro p S latest _ owned _ _
    obtain ⟨_, pairs, _⟩ := S
    cases latest
    cases pairs with
    | nil => rfl
    | cons e _ => exact absurd (owned e List.mem_cons_self) (by simp [ids])
  | succ n ih =>
    intro p S latest single owned root unspent
    have newest : n + 1 ∈ ids (n + 1) := mem_ids.mpr ⟨Nat.succ_pos _, Nat.le_refl _⟩
    rw [ids_succ, List.reverse_append, List.reverse_singleton, List.singleton_append,
      List.map_cons, run_cons, destroy_step ranks latest single root (unspent _ newest),
      List.all_cons]
    cases (p.waiters (n + 1)).isEmpty with
    | false => rfl
    | true =>
      rw [ite_eq_left rfl, Option.bind_some,
        ih (p := { p with destroyed := (n + 1) :: p.destroyed }) (S := S.dropped n) rfl
          (single.sublist ((List.filter_sublist).map _)) (fun e h => by
            obtain ⟨old, kept⟩ := List.mem_filter.mp h
            have := mem_ids.mp (owned e old)
            have other : e.1 ≠ n + 1 := by simpa using kept
            exact mem_ids.mpr ⟨this.1, Nat.le_of_lt_succ (Nat.lt_of_le_of_ne this.2 other)⟩) root (fun m h spent => by
            have low := mem_ids.mp h
            rcases List.mem_cons.mp spent with same | spent
            · omega
            · exact unspent m (mem_ids.mpr ⟨low.1, by omega⟩) spent),
        Bool.true_and, List.append_assoc]
      rfl

private theorem payloads_exit {sizes : List Nat} (ranks : RankMap) {p : Past}
    {P : List (MutexId × InvariantId)}
    (root : 0 ∉ p.terminal) (j : Nat) :
    ∀ {gone : List ResourceId}, (∀ r ∈ gone, j < r) →
      go ranks { during sizes [0] p ⟨0, [], P⟩ idle [] with
            custody := (ids j).map fun r => (r, 0), destroyedResources := gone }
        ((ids j).reverse.map (ProgramEvent.destroy 0)) =
      some { during sizes [0] p ⟨0, [], P⟩ idle [] with
             custody := [], destroyedResources := ids j ++ gone } := by
  induction j with
  | zero => intro gone _; rfl
  | succ j ih =>
    intro gone above
    have unspent : ¬ (j + 1) ∈ gone := fun h => Nat.lt_irrefl _ (above _ h)
    have can : canDestroy { during sizes [0] p ⟨0, [], P⟩ idle [] with
        custody := (ids (j + 1)).map fun r => (r, 0), destroyedResources := gone } 0 (j + 1) =
          true := by
      simp [canDestroy, State.act, during, root, unspent, holding, owner, outstandingOver,
        show ids 0 = [] from rfl, mem_ids]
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
    (w : Wired program.sizes program.ranks n.payloads n.shape) (ahead : Ahead n p)
    (counted : n.shape.mutexes = program.mutexes) :
    (n.waiting.isEmpty = true →
      ∃ final, go program.ranks (during program.sizes [0] p n.shape idle [])
        (scopeExit program.mutexes program.sizes.length) = some final ∧
          Quiescent program final) ∧
    (n.waiting.isEmpty = false →
      go program.ranks (during program.sizes [0] p n.shape idle [])
        (scopeExit program.mutexes program.sizes.length) = none) := by
  have quiet : ((ids program.mutexes).reverse.all fun m => (p.waiters m).isEmpty) =
      n.waiting.isEmpty := by
    rw [Bool.eq_iff_iff, List.all_eq_true]
    constructor
    · intro all
      refine List.isEmpty_iff.mpr (List.eq_nil_iff_forall_not_mem.mpr fun a h => ?_)
      have none := List.isEmpty_iff.mp
        (all a.2 (List.mem_reverse.mpr (counted ▸ ahead.waits.known a h)))
      have waits := (ahead.waits.who a.1 a.2).mpr h
      rw [none] at waits
      cases waits
    · intro none m _
      refine List.isEmpty_iff.mpr (List.eq_nil_iff_forall_not_mem.mpr fun t h => ?_)
      have waits := (ahead.waits.who t m).mp h
      rw [List.isEmpty_iff.mp none] at waits
      cases waits
  rw [scopeExit, go_append, mutexes_exit program.ranks program.mutexes counted w.single
    (counted ▸ w.owned) ahead.root (by simp [ahead.standing]), quiet]
  refine ⟨fun h => ?_, fun h => by rw [h]; rfl⟩
  rw [h, ite_eq_left rfl, Option.bind_some]
  have := payloads_exit (sizes := program.sizes) program.ranks (P := n.shape.predicates)
    (p := { p with destroyed := ids program.mutexes ++ p.destroyed })
    ahead.root program.sizes.length (gone := []) (by simp)
  refine ⟨_, this, rfl, rfl, rfl, rfl, ?_, by simp⟩
  simp [during, ahead.standing]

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
        ⟨List.nodup_nil, by simp, by simp, by simp, Nat.zero_le _, positive, by simp [ids]⟩
        ⟨by simp, by simp, Nat.one_pos, by simp, rfl, rfl, by simp, ⟨by simp, by simp⟩⟩
        (by simp [Program.sizes]) body
      have counted : n.shape.mutexes = program.mutexes := by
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
theorem accepted_program_trace_runs {program : Program} {trace : List ProgramEvent}
    (lowered : lower program = some ⟨true, trace⟩) :
    ∃ final, runs program.ranks (start program.sizes) trace = some final ∧
      Quiescent program final :=
  (lowered_run lowered).1 rfl

/-- The converse: the checker model refuses the trace of every program the
fragment's rule refuses, so the rule is exact on lowered programs. -/
theorem refused_program_trace_is_refused {program : Program} {trace : List ProgramEvent}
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
      (runProgram program.ranks (start program.sizes) out.trace).isSome) = out.accepted := by
  rw [← lowered_trace_runs_exactly_when_accepted lowered]
  have on : program.ranks.isEmpty = false := by simpa using ranked
  simp only [runs, on]
  cases placed program.ranks out.trace <;> simp

/-- And for a program that declares none. -/
theorem unranked_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (unranked : program.ranks = []) (lowered : lower program = some out) :
    (runProgram [] (start program.sizes) out.trace).isSome = out.accepted := by
  rw [← lowered_trace_runs_exactly_when_accepted lowered]
  simp [runs, unranked]

/-- Where the program grows nothing the decision is `run`, or `runRanked` once a rank
is declared, over the checker's own events. -/
theorem trace_without_a_growth_runs_exactly_when_accepted {program : Program} {ok : Bool}
    {events : List Event} (lowered : lower program = some ⟨ok, events.map .base⟩) :
    (if program.ranks.isEmpty then (run (start program.sizes) events).isSome
      else placed program.ranks (events.map .base) &&
        (runRanked program.ranks (start program.sizes) events).isSome) = ok := by
  have decided := lowered_trace_runs_exactly_when_accepted lowered
  simp only [runs, runProgram_base] at decided
  rw [← decided]
  cases program.ranks.isEmpty <;> cases placed program.ranks (events.map .base) <;> simp

/-- Every acquisition an accepted ranked program nests strictly increases in rank:
where the trace takes `m`, each mutex the task holds ranks below it. This is the
discipline's own claim, not freedom from deadlock. -/
theorem accepted_ranked_program_nests_in_rank_order {program : Program}
    {trace : List ProgramEvent} (ranked : program.ranks ≠ [])
    (lowered : lower program = some ⟨true, trace⟩) {pre post : List ProgramEvent} {t : TaskId}
    {m : MutexId} {g : GuardId} (here : trace = pre ++ .lock t m g :: post) :
    ∃ mid, runProgram program.ranks (start program.sizes) pre = some mid ∧
      ∀ h ∈ heldMutexes mid t, ∃ a b, rankOf program.ranks h = some a ∧
        rankOf program.ranks m = some b ∧ a < b := by
  obtain ⟨final, ran, _⟩ := accepted_program_trace_runs lowered
  have on : program.ranks.isEmpty = false := by simpa using ranked
  rw [← go_runs, here, go_append] at ran
  obtain ⟨mid, before, after⟩ := Option.bind_eq_some_iff.mp ran
  rw [go_runs] at before
  refine ⟨mid, ?_, fun h held => ?_⟩
  · simp only [runs] at before
    split at before
    · exact before
    · cases before
  · obtain ⟨next, taken, _⟩ := Option.bind_eq_some_iff.mp (run_cons _ _ _ _ ▸ after)
    simp only [advance, on, Bool.false_or] at taken
    split at taken
    · rename_i admitted
      simp only [rankAdmits] at admitted
      cases top : rankOf program.ranks m with
      | none => simp [top] at admitted
      | some b =>
        rw [top] at admitted
        have below := List.all_eq_true.mp admitted h held
        cases low : rankOf program.ranks h with
        | none => simp [low] at below
        | some a => exact ⟨a, b, rfl, rfl, by simpa [low] using below⟩
    · cases taken

private theorem stepProgram_unranked {ranks : RankMap} {s next : State} {e : ProgramEvent}
    (ran : stepProgram ranks s e = some next) : stepProgram [] s e = some next := by
  cases e with
  | growProtection => exact ran
  | base e =>
    simp only [stepProgram] at ran ⊢
    split at ran
    · simpa using ran
    · obtain ⟨⟨last, edges⟩, one, rfl⟩ := Option.map_eq_some_iff.mp ran
      have := runRanked_refines_run _ _ _ _ _
        (show runRanked ranks s [e] = some (last, edges) by simp [runRanked, one])
      simpa [run] using this

private theorem runs_run {ranks : RankMap} {final : State} {trace : List ProgramEvent} :
    ∀ {s : State}, runProgram ranks s trace = some final →
      runProgram [] s trace = some final := by
  induction trace with
  | nil => intro s ran; exact ran
  | cons e rest ih =>
    intro s ran
    obtain ⟨next, one, later⟩ := Option.bind_eq_some_iff.mp ran
    simp only [runProgram, stepProgram_unranked one, Option.bind_some]
    exact ih later

/-- An accepted program gets the checked profile's certificate, which retires
exactly its declared mutexes and its declared payloads. -/
theorem accepted_program_is_certified {program : Program} {trace : List ProgramEvent}
    (lowered : lower program = some ⟨true, trace⟩) (declaredShape declaredPredicate : Bool) :
    checkProgram (start program.sizes) trace declaredShape declaredPredicate =
      some ⟨.checkedMutexInvariantV1, premises declaredShape declaredPredicate,
        ids program.mutexes, ids program.sizes.length⟩ := by
  obtain ⟨final, ran, quiet⟩ := accepted_program_trace_runs lowered
  simp only [runs] at ran
  split at ran
  · simp [checkProgram, runs_run ran, quiet.destroyedMutexes, quiet.destroyedPayloads]
  · cases ran

/-! ## A raise ends its task -/

private theorem split_exit {A B pre post : List ProgramEvent} {x : ProgramEvent}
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
  | drop x | useFact f | grow r =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same

private theorem single_exit {a : ProgramEvent} {t : TaskId} {g : GuardId} {pre post : List ProgramEvent}
    (here : [a] = pre ++ .errorExit t g :: post) : a = .errorExit t g ∧ post = [] := by
  cases pre with
  | nil => cases here; exact ⟨rfl, rfl⟩
  | cons b pre => simp at here

private theorem alone {α : Type} {b : Bool} {rest : List α} (raised : b = true)
    (kept : ¬(b && !rest.isEmpty) = true) : rest = [] := by
  cases rest <;> simp_all

/-- After a raise the task only unlocks sections it entered before, each named by
the guard its lock minted; `tail` is what the trace holds after that. -/
def Unwinds (task : TaskId) (pre tail post : List ProgramEvent) : Prop :=
  ∃ guards : List GuardId, post = guards.map (.unlock task) ++ tail ∧
    ∀ g ∈ guards, ∃ m, .lock task m g ∈ pre

private theorem Unwinds.after {task : TaskId} {pre tail post : List ProgramEvent} (front : List ProgramEvent)
    (h : Unwinds task pre tail post) : Unwinds task (front ++ pre) tail post := by
  obtain ⟨guards, rfl, locks⟩ := h
  exact ⟨guards, rfl, fun g there =>
    (locks g there).imp fun _ h => List.mem_append_right _ h⟩

private theorem Unwinds.then {task : TaskId} {pre tail post : List ProgramEvent} (more : List ProgramEvent)
    (h : Unwinds task pre tail post) : Unwinds task pre (tail ++ more) (post ++ more) := by
  obtain ⟨guards, rfl, locks⟩ := h
  exact ⟨guards, by simp, locks⟩

/-- One section, given what its body does. -/
private theorem section_exit {task t : TaskId} {m : MutexId} {guard g : GuardId}
    {body : List Line} {events pre post : List ProgramEvent} {ranked raises : Bool}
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
      {events : List ProgramEvent} {ok : Bool},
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
      {events : List ProgramEvent} {ok : Bool},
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

/-- Where the error exit of `t` stands: in `task` itself, or in a worker created below
it, whose creator joins it next. -/
private def Exits (task t : TaskId) (pre post : List ProgramEvent) : Prop :=
  (t = task ∧ Unwinds t pre [] post) ∨
    (t ≠ 0 ∧ ∃ creator rest, Unwinds t pre (.join creator t :: rest) post)

mutual
private theorem item_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    (item : Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope}
      {events pre post : List ProgramEvent} {ok : Bool}, n.task ≠ 0 →
      lowerItem sizes ranks task reach n item = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post →
      (item.ends (!ranks.isEmpty) = true ∧ t = task ∧ Unwinds t pre [] post) ∨
        (t ≠ 0 ∧ ∃ creator rest, Unwinds t pre (.join creator t :: rest) post) := by
  match item with
  | .bare r kind | .useFact f =>
    intro task reach n n' events pre post ok _ lowered here
    simp only [lowerItem] at lowered
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; cases (single_exit here).1
  | .wait m =>
    intro task reach n n' events pre post ok _ lowered here
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    cases (single_exit here).1
  | .locked m body raises =>
    intro task reach n n' events pre post ok _ lowered here
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    rename_i kept
    obtain ⟨rfl, ended, unwinds⟩ := section_exit (lines_exit body whole) kept here
    exact .inl ⟨ended, rfl, unwinds⟩
  | .worker crossing body =>
    intro task reach n n' events pre post ok positive lowered here
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨before, last, _⟩
    · cases pre with
      | nil => cases inner
      | cons a pre =>
        rcases items_exit body (Nat.succ_ne_zero _) whole (List.cons.inj inner).2 with
          ⟨rfl, unwinds⟩ | ⟨child, creator, rest, unwinds⟩
        · exact .inr ⟨positive, task, [], (unwinds.after [a]).then _⟩
        · exact .inr ⟨child, creator, _, (unwinds.after [a]).then _⟩
    · cases (single_exit last).1
  termination_by structural item
private theorem items_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    (items : List Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope}
      {events pre post : List ProgramEvent} {ok : Bool}, n.task ≠ 0 →
      lowerItems sizes ranks task reach n items = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post → Exits task t pre post := by
  match items with
  | [] =>
    intro task reach n n' events pre post ok _ lowered here
    simp only [lowerItems] at lowered
    cases lowered; simp at here
  | item :: rest =>
    intro task reach n n' events pre post ok positive lowered here
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    rename_i kept
    split at lowered <;> cases lowered
    rename_i later
    have positive' := Nat.ne_of_gt
      (Nat.lt_of_lt_of_le (Nat.pos_of_ne_zero positive) (lowerItem_keeps item first).task)
    rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨_, inner, rfl⟩
    · rcases item_exit item positive first inner with
        ⟨ended, same, unwinds⟩ | ⟨child, creator, tail, unwinds⟩
      · cases alone ended kept
        simp only [lowerItems] at later
        cases later
        exact .inl ⟨same, by simpa using unwinds⟩
      · exact .inr ⟨child, creator, _, unwinds.then _⟩
    · rcases items_exit rest positive' later inner with
        ⟨same, unwinds⟩ | ⟨child, creator, tail, unwinds⟩
      · exact .inl ⟨same, unwinds.after _⟩
      · exact .inr ⟨child, creator, tail, unwinds.after _⟩
  termination_by structural items
end

private theorem stmt_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    {n n' : Scope} (positive : n.task ≠ 0) {stmt : Stmt} {events pre post : List ProgramEvent}
    {ok : Bool} (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    (stmt.ends (!ranks.isEmpty) = true ∧ t = 0 ∧ Unwinds t pre [] post) ∨
      (t ≠ 0 ∧ ∃ creator rest, Unwinds t pre (.join creator t :: rest) post) := by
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
  | own item => exact item_exit item positive lowered here

private theorem stmt_task {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List ProgramEvent} {ok : Bool}
    (lowered : lowerStmt sizes ranks n stmt = some (n', events, ok))
    (positive : n.task ≠ 0) : n'.task ≠ 0 := by
  cases stmt with
  | payload bytes => cases lowered; exact positive
  | mutex r rank | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    exact positive
  | own item =>
    exact Nat.ne_of_gt
      (Nat.lt_of_lt_of_le (Nat.pos_of_ne_zero positive) (lowerItem_keeps item lowered).task)

private theorem stmts_exit {sizes : List Nat} {ranks : RankMap} {t : TaskId} {g : GuardId}
    (body : List Stmt) :
    ∀ {n n' : Scope} {events pre post : List ProgramEvent} {ok : Bool}, n.task ≠ 0 →
      lowerStmts sizes ranks n body = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post → Exits 0 t pre post := by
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
        · rcases stmt_exit positive first inner with
            ⟨ended, root, unwinds⟩ | ⟨child, creator, tail, unwinds⟩
          · cases alone ended kept
            cases later
            exact .inl ⟨root, by simpa using unwinds⟩
          · exact .inr ⟨child, creator, _, unwinds.then _⟩
        · rcases ih (stmt_task first positive) later inner with
            ⟨root, unwinds⟩ | ⟨child, creator, tail, unwinds⟩
          · exact .inl ⟨root, unwinds.after _⟩
          · exact .inr ⟨child, creator, tail, unwinds.after _⟩

/-- **Only compiler-emitted cleanup follows a raise.** After an error exit the
trace first unlocks sections the task had entered before, and holds no other event
of that task. After the entry's comes the scope exit of every declared mutex and
payload, and nothing else; after a worker's comes that worker's join by the task that
created it. -/
theorem error_exit_is_followed_by_cleanup_only {program : Program} {out : Lowered}
    (lowered : lower program = some out) {t : TaskId} {g : GuardId} {pre post : List ProgramEvent}
    (here : out.trace = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ Unwinds t pre (scopeExit program.mutexes program.sizes.length) post) ∨
      (t ≠ 0 ∧ ∃ creator rest, Unwinds t pre (.join creator t :: rest) post) := by
  simp only [lower] at lowered
  split at lowered
  · split at lowered <;> cases lowered
    rename_i body
    rcases split_exit here with ⟨_, inner, rfl⟩ | ⟨before, last, _⟩
    · rcases stmts_exit program.body Nat.one_ne_zero body inner with
        ⟨root, unwinds⟩ | ⟨child, creator, rest, unwinds⟩
      · exact .inl ⟨root, unwinds.then _⟩
      · exact .inr ⟨child, creator, _, unwinds.then _⟩
    · have : ProgramEvent.errorExit t g ∈ scopeExit program.mutexes program.sizes.length := by
        rw [last]; simp
      simp [scopeExit] at this
  · cases lowered

/-! ## A declared crossing bounds every task below it -/

/-- The payload interval an event reaches through a guard, or without one. -/
def reached : ProgramEvent → Option Footprint
  | .access _ f _ _ | .borrowUnderGuard _ _ f _ | .assertFact _ _ f _ => some f
  | .growProtection _ _ f _ => some f
  | _ => none

/-- Every payload these events reach is `r`. -/
def ReachOnly (sizes : List Nat) (r : ResourceId) (events : List ProgramEvent) : Prop :=
  ∀ e ∈ events, ∀ f, reached e = some f → f = cell sizes r

private theorem ReachOnly.silent {sizes : List Nat} {r : ResourceId} {e : ProgramEvent}
    (quiet : reached e = none) : ReachOnly sizes r [e] := by
  intro x h f hit
  cases List.mem_singleton.mp h
  rw [quiet] at hit; cases hit

private theorem ReachOnly.append {sizes : List Nat} {r : ResourceId} {a b : List ProgramEvent}
    (h : ReachOnly sizes r a) (h' : ReachOnly sizes r b) : ReachOnly sizes r (a ++ b) :=
  fun e there => (List.mem_append.mp there).elim (h e) (h' e)

private theorem ReachOnly.resolved {names : Names} {r x : ResourceId} {f : Footprint}
    {e : ProgramEvent} (declared : names.reach = some r) (found : names.resolve x = some f)
    (reaches : reached e = some f) : ReachOnly names.sizes r [e] := by
  intro y h g hit
  cases List.mem_singleton.mp h
  rw [reaches] at hit; cases hit
  simp only [Names.resolve, declared, Option.all_some] at found
  split at found
  · rename_i ok
    cases found
    rw [show x = r from (by simpa using ok.2 : r = x).symm]
  · cases found

private theorem act_reach {names : Names} {r : ResourceId} (declared : names.reach = some r)
    {task : TaskId} {m : MutexId} {guard : GuardId} {σ σ' : Section} {a : Act} {e : ProgramEvent}
    (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    ReachOnly names.sizes r [e] := by
  cases a with
  | openRegion | closeRegion => cases lowered; exact .silent rfl
  | closeUnchanged | wait x | waitWith x =>
    simp only [lowerAct] at lowered; split at lowered <;> cases lowered; exact .silent rfl
  | touch x kind =>
    cases kind <;> (obtain ⟨_, found, same⟩ := Option.map_eq_some_iff.mp lowered
                    cases same; exact .resolved declared found rfl)
  | borrow x y =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · obtain ⟨_, found, same⟩ := Option.map_eq_some_iff.mp lowered
      cases same; exact .resolved declared found rfl
  | assertFact f =>
    obtain ⟨entry, _, same⟩ := Option.bind_eq_some_iff.mp lowered
    split at same <;> cases same
    rename_i ok
    intro x h g hit
    cases List.mem_singleton.mp h
    cases hit
    rw [show entry.about = r from (by simpa [declared] using ok : r = entry.about).symm]
  | grow x =>
    obtain ⟨_, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .resolved declared found rfl
  | drop x | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent rfl

private theorem leaving_reach {sizes : List Nat} {r : ResourceId} (task : TaskId)
    (guard : GuardId) (raises : Bool) : ReachOnly sizes r [leaving task guard raises] :=
  .silent (by cases raises <;> rfl)

mutual
private theorem line_reach {names : Names} {r : ResourceId} (declared : names.reach = some r)
    {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List ProgramEvent} {ok : Bool},
      lowerLine names task held m guard σ line = some (σ', events, ok) →
      ReachOnly names.sizes r events := by
  match line with
  | .act a =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    obtain ⟨⟨σ', e⟩, one, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact act_reach declared one
  | .nested m' body raises =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLine] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      exact .silent rfl
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    exact ((ReachOnly.silent (e := .lock task m' _) rfl).append
      (lines_reach declared body whole)).append (leaving_reach task _ raises)
  termination_by structural line
private theorem lines_reach {names : Names} {r : ResourceId} (declared : names.reach = some r)
    {task : TaskId} (body : List Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List ProgramEvent} {ok : Bool},
      lowerLines names task held m guard σ body = some (σ', events, ok) →
      ReachOnly names.sizes r events := by
  match body with
  | [] =>
    intro held m guard σ σ' events ok lowered
    simp only [lowerLines] at lowered
    cases lowered; exact fun _ h => nomatch h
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
    exact (line_reach declared line first).append (lines_reach declared rest later)
  termination_by structural body
end

mutual
private theorem item_reach {sizes : List Nat} {ranks : RankMap} {r : ResourceId} (item : Item) :
    ∀ {task : TaskId} {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      lowerItem sizes ranks task (some r) n item = some (n', events, ok) →
      ReachOnly sizes r events := by
  match item with
  | .bare x kind =>
    intro task n n' events ok lowered
    simp only [lowerItem] at lowered
    obtain ⟨_, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    exact .resolved (names := n.names sizes ranks (some r)) rfl found rfl
  | .useFact f =>
    intro task n n' events ok lowered
    simp only [lowerItem] at lowered
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent rfl
  | .wait m =>
    intro task n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    exact .silent rfl
  | .locked m body raises =>
    intro task n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    exact ((ReachOnly.silent (e := .lock task m _) rfl).append
      (lines_reach (names := n.names sizes ranks (some r)) rfl body whole)).append
      (leaving_reach task _ raises)
  | .worker crossing body =>
    intro task n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    rename_i _ inherited
    split at lowered <;> cases lowered
    rename_i whole
    cases crossing with
    | share x m => simp [Crossing.reach] at inherited
    | plain =>
      cases inherited
      exact ((ReachOnly.silent (e := .spawn task n.task) rfl).append
        (items_reach body whole)).append (.silent rfl)
  termination_by structural item
private theorem items_reach {sizes : List Nat} {ranks : RankMap} {r : ResourceId}
    (items : List Item) :
    ∀ {task : TaskId} {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
      lowerItems sizes ranks task (some r) n items = some (n', events, ok) →
      ReachOnly sizes r events := by
  match items with
  | [] =>
    intro task n n' events ok lowered
    simp only [lowerItems] at lowered
    cases lowered; exact fun _ h => nomatch h
  | item :: rest =>
    intro task n n' events ok lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (item_reach item first).append (items_reach rest later)
  termination_by structural items
end

/-- **A declared crossing bounds every task below it.** What a worker written
`thread scope c share r under m { … }` lowers to, the sections and the workers inside
it at any depth included, reaches the payload `r` and no other: each access, borrow,
fact and growth names it. A trace the checker then refuses is covered too. -/
theorem a_declared_crossing_bounds_its_subtree {sizes : List Nat} {ranks : RankMap}
    {task : TaskId} {reach : Option ResourceId} {n n' : Scope} {r : ResourceId} {m : MutexId}
    {body : List Item} {events : List ProgramEvent} {ok : Bool}
    (lowered : lowerItem sizes ranks task reach n (.worker (.share r m) body) =
      some (n', events, ok)) : ReachOnly sizes r events := by
  simp only [lowerItem] at lowered
  split at lowered
  · cases lowered
  rename_i _ inherited
  split at lowered <;> cases lowered
  rename_i whole
  simp only [Crossing.reach] at inherited
  split at inherited <;> cases inherited
  exact ((ReachOnly.silent (e := .spawn task n.task) rfl).append
    (items_reach body whole)).append (.silent rfl)

/-! ## An announced acquisition is performed -/

/-- `events` performs what `waiting` and its own announcements call for, except
what is still open afterwards in `after`. -/
structure Settles (waiting : List (TaskId × MutexId)) (events : List ProgramEvent)
    (after : List (TaskId × MutexId)) : Prop where
  before : ∀ t m, (t, m) ∈ waiting → (∃ g, .lock t m g ∈ events) ∨ (t, m) ∈ after
  own : ∀ pre t m post, events = pre ++ .registerWaiter t m :: post →
    (∃ g, .lock t m g ∈ post) ∨ (t, m) ∈ after

private theorem Settles.nil (waiting : List (TaskId × MutexId)) : Settles waiting [] waiting :=
  ⟨fun _ _ h => .inr h, fun _ _ _ _ h => by simp at h⟩

/-- Events that announce nothing. -/
private theorem Settles.silent {waiting : List (TaskId × MutexId)} {e : ProgramEvent}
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

private theorem Settles.append {a b c : List (TaskId × MutexId)} {l r : List ProgramEvent}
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
    {σ σ' : Section} {a : Act} {e : ProgramEvent}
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
  | drop x | useFact f | grow r =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent (by simp)

private theorem leaving_settles {waiting : List (TaskId × MutexId)} (task : TaskId)
    (guard : GuardId) (raises : Bool) : Settles waiting [leaving task guard raises] waiting :=
  .silent (by cases raises <;> simp [leaving])

mutual
private theorem line_settles {names : Names} {task : TaskId} (line : Line) :
    ∀ {held : List MutexId} {m : MutexId} {guard : GuardId} {σ σ' : Section}
      {events : List ProgramEvent} {ok : Bool},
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
      {events : List ProgramEvent} {ok : Bool},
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

mutual
private theorem item_settles {sizes : List Nat} {ranks : RankMap} (item : Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope} {events : List ProgramEvent}
      {ok : Bool}, lowerItem sizes ranks task reach n item = some (n', events, ok) →
      Settles n.waiting events n'.waiting := by
  match item with
  | .bare r kind | .useFact f =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact .silent (by simp)
  | .wait m =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    exact .announce _ _ _
  | .locked m body raises =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered
    · cases lowered
    rename_i whole
    split at lowered <;> cases lowered
    exact ((Settles.lock _ task m _).append (lines_settles body whole)).append
      (leaving_settles task _ raises)
  | .worker crossing body =>
    intro task reach n n' events ok lowered
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    exact ((Settles.silent (e := .spawn task n.task) (by simp)).append
      (items_settles body whole)).append (.silent (by simp))
  termination_by structural item
private theorem items_settles {sizes : List Nat} {ranks : RankMap} (items : List Item) :
    ∀ {task : TaskId} {reach : Option ResourceId} {n n' : Scope} {events : List ProgramEvent}
      {ok : Bool}, lowerItems sizes ranks task reach n items = some (n', events, ok) →
      Settles n.waiting events n'.waiting := by
  match items with
  | [] =>
    intro task reach n n' events ok lowered
    simp only [lowerItems] at lowered
    cases lowered; exact .nil _
  | item :: rest =>
    intro task reach n n' events ok lowered
    simp only [lowerItems] at lowered
    split at lowered
    · cases lowered
    rename_i first
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i later
    exact (item_settles item first).append (items_settles rest later)
  termination_by structural items
end

private theorem stmt_settles {sizes : List Nat} {ranks : RankMap} {n n' : Scope} {stmt : Stmt}
    {events : List ProgramEvent} {ok : Bool}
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
  | own item => exact item_settles item lowered

private theorem stmts_settles {sizes : List Nat} {ranks : RankMap} (body : List Stmt) :
    ∀ {n n' : Scope} {events : List ProgramEvent} {ok : Bool},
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
theorem accepted_program_acquires_what_it_announces {program : Program} {trace : List ProgramEvent}
    (lowered : lower program = some ⟨true, trace⟩) {pre post : List ProgramEvent} {t : TaskId}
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
    · have : ProgramEvent.registerWaiter t m ∈ scopeExit program.mutexes program.sizes.length := by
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

/-- `inner` is the body of a worker, or of one created below it at any depth. -/
inductive Within (inner : List Item) : List Item → Prop where
  | here : Within inner inner
  | created (pre : List Item) (crossing : Crossing) {body : List Item} (post : List Item)
      (within : Within inner body) : Within inner (pre ++ .worker crossing body :: post)

private theorem within_refused {sizes : List Nat} {ranks : RankMap} {inner body : List Item}
    (within : Within inner body)
    (refused : ∀ task reach n, lowerItems sizes ranks task reach n inner = none) :
    ∀ task reach n, lowerItems sizes ranks task reach n body = none := by
  induction within with
  | here => exact refused
  | created pre crossing post _ ih =>
    intro task reach
    refine items_with_refused pre fun n => ?_
    simp only [lowerItems, lowerItem, ih]
    cases crossing.reach n reach <;> rfl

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

/-- The same inside a worker, at any depth. -/
theorem worker_statement_after_a_raise_is_refused {program : Program}
    (front back : List Stmt) (crossing : Crossing) {worker : List Item} (pre post : List Item)
    (item next : Item) (within : Within (pre ++ item :: next :: post) worker)
    (body : program.body = front ++ .worker crossing worker :: back)
    (ended : item.ends (!program.ranks.isEmpty) = true) : lower program = none :=
  lower_refused <| by
    rw [body]
    exact stmts_with_refused front fun n => by
      have inner := within_refused (sizes := program.sizes) within fun task reach =>
        items_after_raise pre ended
      simp only [lowerStmts, lowerStmt, lowerItem, inner]
      cases crossing.reach n none <;> rfl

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

/-- The same in a section of a worker, at any depth of workers. -/
theorem worker_enclosing_statement_after_an_inner_raise_is_refused {program : Program}
    (ranked : program.ranks ≠ []) (front back : List Stmt) (crossing : Crossing)
    {worker : List Item} (pre post : List Item) (m : MutexId) (body : List Line) (raises : Bool)
    (within : Within (pre ++ .locked m body raises :: post) worker)
    (whole : program.body = front ++ .worker crossing worker :: back)
    (continued : Continues true body ∨ (raises && ends true body) = true) :
    lower program = none :=
  lower_refused <| by
    rw [whole]
    exact stmts_with_refused front fun n => by
      have inner := within_refused (sizes := program.sizes) (ranks := program.ranks) within
        fun task reach => items_with_refused pre fun n => by
          simp only [lowerItems, continued_item (by simpa using ranked) continued]
      simp only [lowerStmts, lowerStmt, lowerItem, inner]
      cases crossing.reach n none <;> rfl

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

/-- The entry grows a mutex over a second payload. The fact about the first one stays
usable, the close names the invariant the growth stated, and a worker reaches the
grown payload under the same mutex afterwards. A later mutex takes the next identity. -/
theorem growing_program_lowers_to_its_whole_trace :
    lower ⟨[.payload 4, .payload 8, .mutex 1 none, .fact 1,
      .own (.locked 1 (plain [.assertFact 1, .openRegion, .grow 2, .useFact 1, .touch 2 .write,
        .closeRegion, .useFact 1]) false),
      .worker .plain [.locked 1 (plain [.openRegion, .touch 2 .write, .closeRegion]) false],
      .payload 4, .mutex 3 none, .own (.locked 2 (plain [.openRegion, .closeRegion]) false)]⟩ =
      some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .assertFact 0 1 ⟨1, 0, 4⟩ 2,
       .openInvariant 0 1, .growProtection 0 1 ⟨2, 0, 8⟩ 2, .useFact 0 2,
       .access 0 ⟨2, 0, 8⟩ .write (some 1), .closeInvariant 0 1 2, .useFact 0 2, .unlock 0 1,
       .spawn 0 1, .lock 1 1 2, .openInvariant 1 2, .access 1 ⟨2, 0, 8⟩ .write (some 2),
       .closeInvariant 1 2 2, .unlock 1 2, .join 0 1, .createMutex 0 2 [⟨3, 0, 4⟩] 3,
       .lock 0 2 3, .openInvariant 0 3, .closeInvariant 0 3 3, .unlock 0 3, .destroyMutex 0 2,
       .destroyMutex 0 1, .destroy 0 3, .destroy 0 2, .destroy 0 1]⟩ := by
  decide +kernel

/-- Which growths are accepted, over payloads 1 to 3, mutexes 1 and 2 over the first two
with ranks 1 and 2, and a fact about each payload. -/
theorem growths_accepted_and_not :
    let program := fun body : List Stmt => lower ⟨[.payload 4, .payload 8, .payload 2,
      .mutex 1 (some 1), .mutex 2 (some 2), .fact 1, .fact 2, .fact 3] ++ body⟩
    let own := fun acts : List Act => Stmt.own (.locked 1 (plain acts) false)
    let grown := own [.openRegion, .grow 3, .closeRegion]
    -- a fact about another payload outlives the growth and its close; one about the
    -- grown payload lasts until the close, or the next write of it
    ([[own [.assertFact 1, .openRegion, .grow 3, .useFact 1, .closeRegion, .useFact 1]],
      [own [.openRegion, .grow 3, .assertFact 3, .touch 1 .write, .useFact 3, .closeRegion]],
      [own [.openRegion, .grow 3, .closeRegion, .assertFact 3, .openRegion, .touch 1 .write,
        .closeRegion, .useFact 3]],
      [grown, own [.touch 3 .read], .worker .plain [.locked 1 (plain [.touch 3 .read]) false]],
      [grown, .worker (.share 1 1) [.locked 1 (plain [.touch 1 .read]) false]],
      [.own (.locked 1 [.act .openRegion, .nested 2 (plain [.openRegion, .grow 3, .closeRegion])
        false, .act .closeRegion] false), .own (.locked 2 (plain [.touch 3 .read]) false)]] :
        List (List Stmt)).all (fun body => (program body).map Lowered.accepted == some true) ∧
    ([[own [.grow 3]],
      [own [.openRegion, .grow 1, .closeRegion]],
      [own [.openRegion, .grow 2, .closeRegion]],
      [own [.openRegion, .grow 3, .grow 3, .closeRegion]],
      [own [.openRegion, .grow 3]],
      [.worker .plain [.locked 1 (plain [.openRegion, .grow 3, .closeRegion]) false]],
      [own [.openRegion, .grow 3, .assertFact 3, .closeRegion, .useFact 3]],
      [own [.openRegion, .grow 3, .assertFact 3, .touch 3 .write, .useFact 3, .closeRegion]],
      [grown, .own (.bare 3 .read)],
      [grown, .own (.locked 2 (plain [.touch 3 .read]) false)],
      [grown, .mutex 3 (some 3)]] :
        List (List Stmt)).all (fun body => (program body).map Lowered.accepted == some false) ∧
    -- not stated: a growth is no read, names a declared payload, and gives a worker
    -- no payload to share
    ([[own [.openRegion, .grow 3, .closeUnchanged]], [own [.openRegion, .grow 4, .closeRegion]],
      [grown, .worker (.share 3 1) []],
      [.worker (.share 1 1) [.locked 1 (plain [.openRegion, .grow 3, .closeRegion]) false]]] :
        List (List Stmt)).all (fun body => program body == none) := by
  decide +kernel

/-- A worker creates two workers and takes the mutex itself after joining each. The
first one's raise ends that worker only. -/
theorem workers_in_a_worker_lower_to_their_whole_trace :
    lower ⟨[.payload 4, .mutex 1 none,
      .worker (.share 1 1) [
        .worker .plain [.locked 1 (plain [.openRegion, .touch 1 .write, .closeRegion]) true],
        .worker .plain [.worker .plain []],
        .locked 1 (plain [.touch 1 .read]) false]]⟩ =
      some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .spawn 1 2, .lock 2 1 1, .openInvariant 2 1,
       .access 2 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 2 1 1, .errorExit 2 1, .join 1 2,
       .spawn 1 3, .spawn 3 4, .join 3 4, .join 1 3, .lock 1 1 2,
       .access 1 ⟨1, 0, 4⟩ .read (some 2), .unlock 1 2, .join 0 1, .destroyMutex 0 1,
       .destroy 0 1]⟩ := by
  decide +kernel

/-- Which workers inside a worker are accepted, over payloads 1 and 2 under mutexes 1
and 2. -/
theorem workers_in_a_worker_accepted_and_not :
    let program := fun worker : Stmt =>
      lower ⟨[.payload 4, .payload 8, .mutex 1 none, .mutex 2 none, .payload 2, .fact 2, worker]⟩
    let reads := fun r : ResourceId => Item.locked r (plain [.touch r .read]) false
    ([.worker .plain [.worker .plain [reads 1, reads 2]],
      .worker (.share 1 1) [.worker .plain [reads 1]],
      .worker (.share 1 1) [.worker .plain [.locked 2 [] false]],
      .worker .plain [.worker (.share 1 1) [reads 1], reads 2],
      .worker .plain [.worker .plain [.locked 1 [] true], reads 1],
      .worker .plain [.wait 1, .worker .plain [reads 1], reads 1]] :
        List Stmt).all (fun worker => (program worker).map Lowered.accepted == some true) ∧
    -- a worker holds no payload itself, and performs its own announcements
    ([.worker .plain [.worker .plain [.bare 3 .read]],
      .worker .plain [.wait 1, .worker .plain [reads 1]],
      .worker .plain [.worker .plain [.wait 1], reads 1]] :
        List Stmt).all (fun worker => (program worker).map Lowered.accepted == some false) ∧
    -- not stated: a payload the declaration above does not name, at any depth, a
    -- second declaration below one, and a statement after a raise
    ([.worker (.share 1 1) [.worker .plain [reads 2]],
      .worker (.share 1 1) [.worker .plain [.locked 2 (plain [.assertFact 1]) false]],
      .worker (.share 1 1) [.worker .plain [.worker .plain [reads 2]]],
      .worker (.share 1 1) [.worker (.share 1 1) []],
      .worker (.share 1 1) [.worker .plain [.worker (.share 2 2) []]],
      .worker .plain [.worker .plain [.locked 1 [] true, reads 1]]] :
        List Stmt).all (fun worker => program worker == none) := by
  decide +kernel

end QCore.SourceMutexTrace
