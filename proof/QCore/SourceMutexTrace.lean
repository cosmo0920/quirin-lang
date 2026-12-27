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

/-! Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-RAISE-CONTINUES-THE-TRACE and
MUTEX-SOURCE-TRACE-WIDER-FRAGMENT: a lowering from a source AST of the
`source.mutex.guard.v1` route to its checked trace, and the theorem that the
checker model `QCore.Concurrency.MutexInvariant.run` accepts the trace of every
accepted program.

The fragment (`Program`) is the statement list of the entry's one
`thread scope`. Each statement is one of

    let p = protected BYTES;             -- any number of payloads
    let m = mutex guards p;              -- any number of mutexes
    let f = fact p;                      -- any number of guard-scoped facts
    read p;  write p;  use f;            -- naming no guard
    with lock m as g { … }               -- a critical section
    thread scope c { … }                 -- a leaf worker
    thread scope c share p under m { … }

in any order: a declaration may follow a section or a worker. A worker holds
critical sections and statements that name no guard. A critical section is a
straight line of `open`, `close`, `close … unchanged`, guarded reads and writes,
borrows, borrow drops, fact assertions and fact uses, and may end in a
typed-error exit, which must then be the last statement of its task. Programs
are unbounded in every list. `protected TYPE`, waits, growth, ranks, nested
sections, nested workers and guard-local children are outside it.

A payload, a mutex or a fact is named by its declaration number, from 1. Binding
one name twice at scope level is therefore not expressible here.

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

/-- One statement of a critical section `with lock m as g { … }`. Borrow names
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
  deriving DecidableEq, BEq, Repr

/-- One statement of a task: the entry or a worker. -/
inductive Item where
  /-- A critical section of one mutex; `raises` when it ends in `raise E::V;`. -/
  | locked (mutex : MutexId) (body : List Act) (raises : Bool)
  /-- `read p;` or `write p;`, naming no guard. -/
  | bare (payload : ResourceId) (kind : AccessKind)
  /-- `use f;` outside every critical section. -/
  | useFact (f : Nat)
  deriving DecidableEq, BEq, Repr

/-- The statement is a critical section that ends in `raise`. -/
def Item.raises : Item → Bool
  | .locked _ _ raises => raises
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
  /-- `let m = mutex guards p;` -/
  | mutex (payload : ResourceId)
  /-- `let f = fact p;` -/
  | fact (payload : ResourceId)
  | own (item : Item)
  | worker (crossing : Crossing) (body : List Item)
  deriving DecidableEq, BEq, Repr

/-- The entry itself raises here. A worker's raise ends the worker only. -/
def Stmt.raises : Stmt → Bool
  | .own item => item.raises
  | _ => false

/-- The byte length a statement declares a payload with. -/
def Stmt.size : Stmt → Option Nat
  | .payload bytes => some bytes
  | _ => none

/-- The payload a statement declares a mutex over. -/
def Stmt.guarded : Stmt → Option ResourceId
  | .mutex r => some r
  | _ => none

structure Program where
  body : List Stmt
  deriving DecidableEq, BEq, Repr

/-- The byte lengths of the declared payloads, in declaration order. -/
def Program.sizes (program : Program) : List Nat := program.body.filterMap Stmt.size

/-- How many mutexes the program declares. -/
def Program.mutexes (program : Program) : Nat := (program.body.filterMap Stmt.guarded).length

/-! ## The lowering, and the fragment's acceptance rule -/

/-- The first byte length the grammar cannot read. -/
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
`established` which facts this section asserted and no write or close has ended. -/
structure Section where
  region : Option Bool
  wrote : Bool
  bound : List Nat
  live : List (Nat × BorrowId)
  nextBorrow : BorrowId
  established : List Nat
  facts : List FactName
  nextFact : FactId
  deriving DecidableEq, Repr

/-- A statement other than a read or a fact use ends the read-only reading of
the region. -/
def Section.spoil (σ : Section) : Section := { σ with region := σ.region.map fun _ => false }

/-- Closing the region ends the established facts if the region was written: the
ones asserted since the last write. -/
def Section.shut (σ : Section) : Section :=
  { σ with region := none, wrote := false
           established := if σ.wrote then [] else σ.established }

/-- The names a section sees: the payloads declared so far, what guards them,
and the one payload a declared crossing reaches, if there is one. -/
structure Names where
  sizes : List Nat
  payloads : Nat
  mutexes : Guarding
  reach : Option ResourceId

/-- A payload name, or a refusal: undeclared, or outside the declared crossing. -/
def Names.resolve (names : Names) (r : ResourceId) : Option Footprint :=
  if (1 ≤ r ∧ r ≤ names.payloads) ∧ names.reach.all (· == r) = true then
    some (cell names.sizes r) else none

/-- Lower one section statement. `none` is a refusal by the lowering. -/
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
      (denotes σ.facts f).map fun entry =>
        ({ σ.spoil with established := f :: σ.established
                        facts := { entry with current := σ.nextFact } :: σ.facts
                        nextFact := σ.nextFact + 1 },
          .assertFact task guard (cell names.sizes entry.about) σ.nextFact)
  | .useFact f =>
      (denotes σ.facts f).map fun entry => (σ, .useFact task entry.current)

/-- The acceptance rule for one section statement: open a closed region, close or
write only an open one, reach only the payload this section's mutex guards, and
rely only on a fact this section established. -/
def admits (names : Names) (mutex : MutexId) (σ : Section) : Act → Bool
  | .openRegion => σ.region.isNone
  | .closeRegion => σ.region.isSome
  | .touch r .read => names.mutexes.contains (mutex, r)
  | .touch r .write => names.mutexes.contains (mutex, r) && σ.region.isSome
  | .borrow _ r => names.mutexes.contains (mutex, r)
  | .assertFact f =>
      (denotes σ.facts f).any fun entry => names.mutexes.contains (mutex, entry.about)
  | .useFact f => σ.established.contains f
  | _ => true

/-- Lower a section body: the final section, the events, and acceptance. -/
def lowerActs (names : Names) (task : TaskId) (mutex : MutexId) (guard : GuardId)
    (σ : Section) : List Act → Option (Section × List Event × Bool)
  | [] => some (σ, [], true)
  | act :: rest =>
      match lowerAct names task mutex guard σ act with
      | none => none
      | some (σ', event) =>
          match lowerActs names task mutex guard σ' rest with
          | none => none
          | some (final, events, ok) =>
              some (final, event :: events, admits names mutex σ act && ok)

/-- A section may end with its region closed and every borrow dropped. -/
def Section.settled (σ : Section) : Bool := σ.region.isNone && σ.live.isEmpty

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
  deriving DecidableEq, Repr

def Scope.names (n : Scope) (sizes : List Nat) (reach : Option ResourceId) : Names :=
  ⟨sizes, n.payloads, n.mutexes, reach⟩

/-- Some declared mutex guards the payload. -/
def Scope.guarded (n : Scope) (r : ResourceId) : Bool := n.mutexes.any fun e => e.2 == r

/-- A section starts closed, with nothing bound and no fact established. -/
def Scope.enter (n : Scope) : Section := ⟨none, false, [], [], n.borrow, [], n.facts, n.fact⟩

/-- What a section leaves behind. A fact name keeps the identity it denotes. -/
def Scope.leave (n : Scope) (σ : Section) : Scope :=
  { n with guard := n.guard + 1, borrow := σ.nextBorrow, facts := σ.facts, fact := σ.nextFact }

/-- Lower one task statement. Without a guard, only the entry reaches a payload,
and only one no mutex guards yet; no fact is usable. -/
def lowerItem (sizes : List Nat) (task : TaskId) (reach : Option ResourceId) (n : Scope) :
    Item → Option (Scope × List Event × Bool)
  | .bare r kind =>
      ((n.names sizes reach).resolve r).map fun f =>
        (n, [.access task f kind none], task == 0 && !n.guarded r)
  | .useFact f =>
      (denotes n.facts f).map fun entry => (n, [.useFact task entry.current], false)
  | .locked mutex body raises =>
      if mutex ∈ n.mutexes.map Prod.fst then
        match lowerActs (n.names sizes reach) task mutex n.guard n.enter body with
        | none => none
        | some (σ, events, ok) =>
            some (n.leave σ, .lock task mutex n.guard :: events ++
              [if raises then .errorExit task n.guard else .unlock task n.guard],
              ok && σ.settled)
      else none

/-- Lower one task's statements. A raise ends its task, so a statement after a
raising section is refused by the lowering. -/
def lowerItems (sizes : List Nat) (task : TaskId) (reach : Option ResourceId) (n : Scope) :
    List Item → Option (Scope × List Event × Bool)
  | [] => some (n, [], true)
  | item :: rest =>
      match lowerItem sizes task reach n item with
      | none => none
      | some (n', events, ok) =>
          if item.raises && !rest.isEmpty then none else
          match lowerItems sizes task reach n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

/-- What a worker may reach, or a refusal: the mutex a declared crossing names
must be declared to guard the payload it names. -/
def Crossing.reach (n : Scope) : Crossing → Option (Option ResourceId)
  | .plain => some none
  | .share r m => if (m, r) ∈ n.mutexes then some (some r) else none

/-- Lower one statement of the entry. A mutex over a payload another mutex
already guards is stated and refused. -/
def lowerStmt (sizes : List Nat) (n : Scope) : Stmt → Option (Scope × List Event × Bool)
  | .payload _ => some ({ n with payloads := n.payloads + 1 }, [], true)
  | .mutex r =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with mutexes := (n.mutexes.length + 1, r) :: n.mutexes },
          [.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)],
          !n.guarded r)
      else none
  | .fact r =>
      if 1 ≤ r ∧ r ≤ n.payloads then
        some ({ n with factNames := n.factNames + 1, fact := n.fact + 1
                       facts := ⟨n.factNames + 1, r, n.fact⟩ :: n.facts }, [], true)
      else none
  | .own item => lowerItem sizes 0 none n item
  | .worker crossing body =>
      match crossing.reach n with
      | none => none
      | some reach =>
          match lowerItems sizes n.task reach { n with task := n.task + 1 } body with
          | none => none
          | some (n', events, ok) =>
              some (n', .spawn 0 n.task :: events ++ [.join 0 n.task], ok)

/-- Lower the entry's statements, under the same rule for its own raise. -/
def lowerStmts (sizes : List Nat) (n : Scope) :
    List Stmt → Option (Scope × List Event × Bool)
  | [] => some (n, [], true)
  | stmt :: rest =>
      match lowerStmt sizes n stmt with
      | none => none
      | some (n', events, ok) =>
          if stmt.raises && !rest.isEmpty then none else
          match lowerStmts sizes n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

/-- `1, …, n`: the identities of `n` declarations. -/
def ids (n : Nat) : List Nat := List.range' 1 n

/-- Scope exit: every mutex, then every payload, latest first. -/
def scopeExit (mutexes payloads : Nat) : List Event :=
  (ids mutexes).reverse.map (Event.destroyMutex 0) ++ (ids payloads).reverse.map (Event.destroy 0)

/-- A lowered program: its whole trace, and whether the fragment accepts it. -/
structure Lowered where
  accepted : Bool
  trace : List Event
  deriving DecidableEq, BEq, Repr

/-- Lower a program, or refuse to state a trace for it. -/
def lower (program : Program) : Option Lowered :=
  if program.sizes.all (fun bytes => decide (0 < bytes ∧ bytes < bytesLimit)) then
    match lowerStmts program.sizes {} program.body with
    | none => none
    | some (_, events, ok) =>
        some ⟨ok, events ++ scopeExit program.mutexes program.sizes.length⟩
  else none

/-- The authority the entry starts with: every payload whole, and its custody. -/
def start (sizes : List Nat) : State :=
  { holdings := (ids sizes.length).map fun r => ⟨.task 0, cell sizes r, fullAccess⟩
    custody := (ids sizes.length).map fun r => (r, 0) }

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
  mutexes : List MutexId := []
  destroyed : List MutexId := []

/-- The guard on mutex `m`, when `held` names the one held mutex. -/
def holderOf (held : Option (MutexId × GuardId)) (m : MutexId) : Option GuardId :=
  held.bind fun h => if h.1 = m then some h.2 else none

def mutexRecord (sizes : List Nat) (p : Past) (held : Option (MutexId × GuardId))
    (e : MutexId × ResourceId) : MutexRecord :=
  ⟨e.1, [cell sizes e.2], e.1, [e.1], 0, holderOf held e.1, [], p.released e.1, p.observed e.1⟩

/-- Who holds payload `r`: the mutex that guards it, or the entry. -/
def owner (L : Guarding) (r : ResourceId) : Custodian :=
  ((L.find? fun e => e.2 == r).map Prod.fst).elim (.task 0) .mutex

def holding (sizes : List Nat) (L : Guarding) (r : ResourceId) : Holding :=
  ⟨owner L r, cell sizes r, fullAccess⟩

/-- The state while the scope is open: the mutexes of `L` are live, and at most
one of them is held. -/
def during (sizes : List Nat) (active : List TaskId) (p : Past) (L : Guarding)
    (held : Option (MutexId × GuardId)) (guards : List GuardRecord) : State :=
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

/-- A task that may act. -/
def Acts (active : List TaskId) (p : Past) (task : TaskId) : Prop :=
  task ∈ active ∧ task ∉ p.terminal

/-- The declarations so far, while every one was accepted: mutexes are numbered
in order, and no payload has two. -/
structure Wired (sizes : List Nat) (payloads : Nat) (L : Guarding) : Prop where
  numbered : L.map Prod.fst = (ids L.length).reverse
  single : (L.map Prod.snd).Nodup
  valid : ∀ e ∈ L, 1 ≤ e.2 ∧ e.2 ≤ payloads
  fits : payloads ≤ sizes.length
  sized : ∀ bytes ∈ sizes, 0 < bytes

private theorem run_cons (s : State) (e : Event) (t : List Event) :
    run s (e :: t) = (step s e).bind fun next => run next t := rfl

private theorem mem_ids {n r : Nat} : r ∈ ids n ↔ 1 ≤ r ∧ r ≤ n := by
  simp only [ids, List.mem_range'_1]; omega

private theorem ids_nodup (n : Nat) : (ids n).Nodup := List.nodup_range'

private theorem ids_succ (n : Nat) : ids (n + 1) = ids n ++ [n + 1] := by
  simp [ids, List.range'_1_concat, Nat.add_comm]

private theorem Wired.mutexes {sizes : List Nat} {k : Nat} {L : Guarding}
    (w : Wired sizes k L) : (L.map Prod.fst).Nodup := by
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
  {held : Option (MutexId × GuardId)} {guards : List GuardRecord}

private theorem acts_act {task : TaskId} (h : Acts active p task) :
    (during sizes active p L held guards).act task = true := by
  simp [State.act, during, h.1, h.2]

private theorem during_guardSat (r : GuardRecord) (f : GuardRecord → Bool) :
    (during sizes active p L held [r]).guardSat r.id f = f r := by
  simp [State.guardSat, State.guardOf, during]

private theorem during_mutexSat (w : Wired sizes k L) {e : MutexId × ResourceId}
    (here : e ∈ L) (f : MutexRecord → Bool) :
    (during sizes active p L held guards).mutexSat e.1 f = f (mutexRecord sizes p held e) := by
  have found := find_fst w.mutexes here
  simp only [State.mutexSat, State.mutexOf, during, List.find?_map]
  rw [show ((fun r : MutexRecord => r.id == e.1) ∘ mutexRecord sizes p held) =
    fun x => x.1 == e.1 from rfl, found]
  rfl

/-- The protector of a payload is the mutex declared over it. -/
private theorem during_protector (w : Wired sizes k L) {r : ResourceId} (low : 1 ≤ r)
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

/-- One section statement: the checker takes the lowered event exactly when the
acceptance rule admits the statement. -/
private theorem act_step {names : Names} (w : Wired names.sizes names.payloads names.mutexes)
    {m : MutexId} {r₀ : ResourceId} (declared : (m, r₀) ∈ names.mutexes)
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {guard : GuardId} {σ σ' : Section} {phase : Phase} {borrows : List BorrowId}
    {facts : List FactId} {wrote : Bool} (agrees : Agrees σ phase borrows facts wrote)
    {a : Act} {e : Event} (lowered : lowerAct names task m guard σ a = some (σ', e)) :
    (admits names m σ a = true → ∃ phase' borrows' facts' wrote',
      Agrees σ' phase' borrows' facts' wrote' ∧
      step (during names.sizes active p names.mutexes (some (m, guard))
          [record task m guard phase borrows facts wrote]) e =
        some (during names.sizes active p names.mutexes (some (m, guard))
          [record task m guard phase' borrows' facts' wrote'])) ∧
    (admits names m σ a = false →
      step (during names.sizes active p names.mutexes (some (m, guard))
          [record task m guard phase borrows facts wrote]) e = none) := by
  have act := acts_act (sizes := names.sizes) (L := names.mutexes) (held := some (m, guard))
    (guards := [record task m guard phase borrows facts wrote]) acts
  have sat := during_guardSat (sizes := names.sizes) (active := active) (p := p)
    (L := names.mutexes) (held := some (m, guard))
    (record task m guard phase borrows facts wrote)
  have msat := during_mutexSat (active := active) (p := p) (held := some (m, guard))
    (guards := [record task m guard phase borrows facts wrote]) w declared
  have only := fun r => guards_one w.mutexes (r' := r) declared
  have prot : ∀ r, 1 ≤ r → r ≤ names.payloads →
      ((during names.sizes active p names.mutexes (some (m, guard))
        [record task m guard phase borrows facts wrote]).protectorOf (cell names.sizes r) =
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
    (held := some (m, guard)) (e := (m, r₀)) (r := r)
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
      simp [during]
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
      simp [during]
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered
    · rename_i hr
      cases lowered
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨_, _, _, _, shut, ?_⟩, by simp [admits]⟩
      simp only [step, canCloseUnwritten, act, sat]
      simp [hphase, hr, hw, closeEffect]
      simp [during]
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
        simp [during, cell, Footprint.valid, hv]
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
          simp [during, cell, Footprint.valid, hv]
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
          simp [during]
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
    · simp [step, act, endBorrowEffect]
      simp [during]
  | assertFact f =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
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
        simp [during]
    · refine ⟨by simp [admits, found, only, h], fun _ => ?_⟩
      simp only [step, canBorrow, sat, msat]
      simp [cover, h]
  | useFact f =>
    obtain ⟨entry, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    have means := hdenoted f entry found
    by_cases h : f ∈ σ.established
    · refine ⟨fun _ => ⟨phase, borrows, facts, σ.wrote, ⟨hphase, rfl, hclean, hborrows,
        hbelow, hdistinct, hminted, hdenoted, hnamed⟩, ?_⟩, by simp [admits, h]⟩
      have live := means.mpr h
      simp [step, canUseFact, act]
      simp [during, live]
    · refine ⟨by simp [admits, h], fun _ => ?_⟩
      have dead : entry.current ∉ facts := fun h' => h (means.mp h')
      simp only [step, canUseFact, act]
      simp [during, dead]

private theorem acts_run {names : Names}
    (w : Wired names.sizes names.payloads names.mutexes) {m : MutexId} {r₀ : ResourceId}
    (declared : (m, r₀) ∈ names.mutexes) {active : List TaskId} {p : Past} {task : TaskId}
    (acts : Acts active p task) {guard : GuardId} (body : List Act) :
    ∀ {σ final : Section} {phase : Phase} {borrows : List BorrowId} {facts : List FactId}
      {wrote : Bool} {events : List Event} {ok : Bool}, Agrees σ phase borrows facts wrote →
      lowerActs names task m guard σ body = some (final, events, ok) →
      (ok = true → ∃ phase' borrows' facts' wrote', Agrees final phase' borrows' facts' wrote' ∧
        run (during names.sizes active p names.mutexes (some (m, guard))
            [record task m guard phase borrows facts wrote]) events =
          some (during names.sizes active p names.mutexes (some (m, guard))
            [record task m guard phase' borrows' facts' wrote'])) ∧
      (ok = false →
        run (during names.sizes active p names.mutexes (some (m, guard))
          [record task m guard phase borrows facts wrote]) events = none) := by
  induction body with
  | nil =>
    intro σ final phase borrows facts wrote events ok agrees lowered
    cases lowered
    exact ⟨fun _ => ⟨phase, borrows, facts, wrote, agrees, rfl⟩, fun h => nomatch h⟩
  | cons a rest ih =>
    intro σ final phase borrows facts wrote events ok agrees lowered
    simp only [lowerActs] at lowered
    split at lowered
    · cases lowered
    · rename_i σ' e first
      split at lowered
      · cases lowered
      · rename_i final' more ok' later
        cases lowered
        obtain ⟨good, bad⟩ := act_step w declared acts agrees first
        cases here : admits names m σ a with
        | false => exact ⟨by simp, fun _ => by rw [run_cons, bad here]; rfl⟩
        | true =>
          obtain ⟨phase', borrows', facts', wrote', agrees', stepped⟩ := good here
          have := ih agrees' later
          rw [run_cons, stepped]
          simpa using this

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
private theorem bare_step {sizes : List Nat} {k : Nat} {L : Guarding} (w : Wired sizes k L)
    {active : List TaskId} {p : Past} {task : TaskId} (acts : Acts active p task)
    {r : ResourceId} (low : 1 ≤ r) (high : r ≤ k) (kind : AccessKind) :
    step (during sizes active p L none []) (.access task (cell sizes r) kind none) =
      if (task == 0 && !(L.any fun e => e.2 == r)) then
        some (during sizes active p L none []) else none := by
  have act := acts_act (sizes := sizes) (L := L) (held := none) (guards := []) acts
  have prot := during_protector (active := active) (p := p) (held := none) (guards := []) w
    low high
  have pos := cell_positive w.sized low (Nat.le_trans high w.fits)
  cases hg : L.any fun e => e.2 == r with
  | true =>
    obtain ⟨m, found, _⟩ := owner_guarded hg
    simp only [step, canAccessUnguarded, prot, found]
    simp
  | false =>
    obtain ⟨found, own⟩ := owner_free hg
    have share : (during sizes active p L none []).taskShare task (cell sizes r) =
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

private theorem mutexes_congr {sizes : List Nat} {p p' : Past}
    {held held' : Option (MutexId × GuardId)} {L : Guarding}
    {f : MutexRecord → MutexRecord}
    (same : ∀ e ∈ L, f (mutexRecord sizes p held e) = mutexRecord sizes p' held' e) :
    (L.map (mutexRecord sizes p held)).map f = L.map (mutexRecord sizes p' held') := by
  rw [List.map_map]
  exact List.map_congr_left same

/-- One item: it runs exactly when accepted, and returns to idle mutexes. The
task structure is untouched. -/
private theorem item_run {sizes : List Nat} {n : Scope}
    (w : Wired sizes n.payloads n.mutexes) {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) {n' : Scope} (ahead : Ahead n p)
    {reach : Option ResourceId} {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem sizes task reach n item = some (n', events, ok)) :
    Keeps n n' ∧
    (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
      run (during sizes active p n.mutexes none []) events =
        some (during sizes active p' n.mutexes none [])) ∧
    (ok = false → run (during sizes active p n.mutexes none []) events = none) := by
  cases item with
  | bare r kind =>
    obtain ⟨f, found, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same
    obtain ⟨rfl, low, high⟩ := resolved found
    have stepped : step (during sizes active p n.mutexes none [])
        (.access task (cell (n.names sizes reach).sizes r) kind none) = _ :=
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
    simp [run, step, canUseFact, during]
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    rename_i known
    obtain ⟨⟨m', r₀⟩, declared, rfl⟩ := List.mem_map.mp known
    split at lowered
    · cases lowered
    · rename_i σ inner ok' whole
      cases lowered
      let q : Past := { p with
        minted := n.guard :: p.minted
        observed := fun x => if x = m' then
          (p.released x).map (fun t => (task, t)) ++ p.observed x else p.observed x }
      have fresh : n.guard ∉ p.minted := fun h => Nat.lt_irrefl _ (ahead.guards _ h)
      have locked : step (during sizes active p n.mutexes none []) (.lock task m' n.guard) =
          some (during sizes active q n.mutexes (some (m', n.guard))
            [record task m' n.guard .closed [] [] false]) := by
        have act := acts_act (sizes := sizes) (L := n.mutexes) (held := none) (guards := []) acts
        have msat := during_mutexSat (active := active) (p := p) (held := none) (guards := [])
          w declared
        have can : canLock (during sizes active p n.mutexes none []) task m' n.guard = true := by
          simp only [canLock, act, msat]
          simp [during, fresh, ahead.standing, mutexRecord, holderOf]
        have moved := mutexes_congr (sizes := sizes) (p := p) (p' := q) (held := none)
          (held' := some (m', n.guard)) (L := n.mutexes)
          (f := fun r => if r.id == m' then
            { r with holder := some n.guard, waiters := r.waiters.erase task
                     observed := (r.releasedBy.map (fun x => (task, x))) ++ r.observed }
            else r) (by
          intro e _
          by_cases h : e.1 = m'
          · simp [mutexRecord, holderOf, h, q]
          · simp [mutexRecord, holderOf, h, Ne.symm h, q])
        simp only [step, can, ite_true, lockEffect]
        simp only [during, moved]
        rfl
      have qacts : Acts active q task := acts
      have entered : Agrees n.enter .closed [] [] false :=
        ⟨by simp [Scope.enter], rfl, fun _ => rfl, rfl, by simp [Scope.enter],
          by simp [Scope.enter], by simp, by simp [Scope.enter], ahead.facts⟩
      obtain ⟨good, bad⟩ := acts_run (names := n.names sizes reach) w declared qacts body
        entered whole
      simp only [Scope.names] at good bad
      refine ⟨⟨rfl, rfl, rfl⟩, ?_, ?_⟩
      · intro accepted
        obtain ⟨accepted, settled⟩ := Bool.and_eq_true_iff.mp accepted
        obtain ⟨phase, borrows, facts, wrote, agrees, ran⟩ := good accepted
        obtain ⟨closed, empty⟩ := Bool.and_eq_true_iff.mp settled
        have hphase : phase = .closed := by
          have := agrees.phase
          cases hr : σ.region <;> simp_all
        have hborrows : borrows = [] := by
          have := agrees.borrows
          simp_all
        subst hphase hborrows
        let q' : Past := { q with
          released := fun x => if x = m' then task :: q.released x else q.released x }
        refine ⟨q', ⟨?_, ahead.tasks, ahead.positive,
          ahead.root, ahead.created, ahead.standing, agrees.named⟩, rfl, rfl, ?_⟩
        · intro g h
          rcases List.mem_cons.mp h with rfl | h
          · exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (ahead.guards g h)
        · have released : ∀ e, e = .unlock task n.guard ∨ e = .errorExit task n.guard →
              run (during sizes active q n.mutexes (some (m', n.guard))
                [record task m' n.guard .closed [] facts wrote]) [e] =
                some (during sizes active q' n.mutexes none []) := by
            have can : canRelease (during sizes active q n.mutexes (some (m', n.guard))
                [record task m' n.guard .closed [] facts wrote]) task n.guard = true := by
              have act := acts_act (sizes := sizes) (L := n.mutexes)
                (held := some (m', n.guard))
                (guards := [record task m' n.guard .closed [] facts wrote]) qacts
              have sat := during_guardSat (sizes := sizes) (active := active) (p := q)
                (L := n.mutexes) (held := some (m', n.guard))
                (record task m' n.guard .closed [] facts wrote)
              simp only [record] at sat act ⊢
              simp only [canRelease, act, sat]
              simp
            have moved := mutexes_congr (sizes := sizes) (p := q) (p' := q')
              (held := some (m', n.guard)) (held' := none) (L := n.mutexes)
              (f := fun r => if r.holder == some n.guard then
                { r with holder := none, releasedBy := task :: r.releasedBy } else r) (by
              intro e _
              by_cases h : e.1 = m'
              · simp [mutexRecord, holderOf, h, q', q]
              · simp [mutexRecord, holderOf, h, Ne.symm h, q', q])
            rintro e (rfl | rfl) <;>
              (simp only [run, step, can, ite_true, releaseEffect, Option.bind_some]
               simp only [during, moved]
               simp [record, q'])
          rw [List.cons_append, run_cons, locked, Option.bind_some, run_append, ran,
            Option.bind_some]
          apply released
          cases raises <;> simp
      · intro refused
        rw [List.cons_append, run_cons, locked, Option.bind_some, run_append]
        cases ok' with
        | false => rw [bad rfl]; rfl
        | true =>
          obtain ⟨phase, borrows, facts, wrote, agrees, ran⟩ := good rfl
          rw [ran, Option.bind_some]
          have sat := during_guardSat (sizes := sizes) (active := active) (p := q)
            (L := n.mutexes) (held := some (m', n.guard))
            (record task m' n.guard phase borrows facts wrote)
          have unsettled : canRelease (during sizes active q n.mutexes (some (m', n.guard))
              [record task m' n.guard phase borrows facts wrote]) task n.guard = false := by
            have hp := agrees.phase
            have hb := agrees.borrows
            simp only [record] at sat ⊢
            simp only [canRelease, hp, hb]
            cases hr : σ.region <;> cases hl : σ.live <;>
              simp_all [Section.settled]
          cases raises <;> simp [run, step, unsettled]

private theorem lowerItem_keeps {sizes : List Nat} {task : TaskId} {reach : Option ResourceId}
    {n n' : Scope} {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem sizes task reach n item = some (n', events, ok)) : Keeps n n' := by
  cases item with
  | bare r kind =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact ⟨rfl, rfl, rfl⟩
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; exact ⟨rfl, rfl, rfl⟩
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    · split at lowered <;> cases lowered
      exact ⟨rfl, rfl, rfl⟩
    · cases lowered

private theorem lowerItems_keeps {sizes : List Nat} {task : TaskId}
    {reach : Option ResourceId} (items : List Item) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerItems sizes task reach n items = some (n', events, ok) → Keeps n n' := by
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

private theorem items_run {sizes : List Nat} {active : List TaskId} {task : TaskId}
    {reach : Option ResourceId} (items : List Item) :
    ∀ {p : Past} {n n' : Scope} {events : List Event} {ok : Bool},
      Wired sizes n.payloads n.mutexes → Acts active p task → Ahead n p →
      lowerItems sizes task reach n items = some (n', events, ok) →
      (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
        run (during sizes active p n.mutexes none []) events =
          some (during sizes active p' n.mutexes none [])) ∧
      (ok = false → run (during sizes active p n.mutexes none []) events = none) := by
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
        rw [run_append]
        cases ok₁ with
        | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good rfl
          have acts₁ : Acts active p₁ task := ⟨acts.1, terminal ▸ acts.2⟩
          have w₁ : Wired sizes n₁.payloads n₁.mutexes := by
            rw [keeps.payloads, keeps.mutexes]; exact w
          obtain ⟨good', bad'⟩ := ih w₁ acts₁ ahead₁ later
          rw [keeps.mutexes] at good' bad'
          rw [ran, Option.bind_some]
          refine ⟨fun h => ?_, fun h => bad' (by simpa using h)⟩
          obtain ⟨p₂, ahead₂, t₂, q₂, ran₂⟩ := good' (by simpa using h)
          exact ⟨p₂, ahead₂, t₂.trans terminal, q₂.trans parents, ran₂⟩

/-! ## The entry's statements -/

/-- What a statement adds to the declarations. -/
private theorem lowerStmt_counts {sizes : List Nat} {n n' : Scope} {stmt : Stmt}
    {events : List Event} {ok : Bool}
    (lowered : lowerStmt sizes n stmt = some (n', events, ok)) :
    n'.payloads = n.payloads + stmt.size.toList.length ∧
      n'.mutexes.length = n.mutexes.length + stmt.guarded.toList.length := by
  cases stmt with
  | payload bytes => cases lowered; exact ⟨rfl, rfl⟩
  | mutex r => simp only [lowerStmt] at lowered; split at lowered <;> cases lowered; exact ⟨rfl, rfl⟩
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

private theorem lowerStmts_mutexes {sizes : List Nat} (body : List Stmt) :
    ∀ {n n' : Scope} {events : List Event} {ok : Bool},
      lowerStmts sizes n body = some (n', events, ok) →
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
private theorem mutex_step {sizes : List Nat} {n : Scope}
    (w : Wired sizes n.payloads n.mutexes) {p : Past} (ahead : Ahead n p) {r : ResourceId}
    (low : 1 ≤ r) (high : r ≤ n.payloads) :
    (n.guarded r = false → ∃ p',
      Wired sizes n.payloads ((n.mutexes.length + 1, r) :: n.mutexes) ∧
      Ahead { n with mutexes := (n.mutexes.length + 1, r) :: n.mutexes } p' ∧
      step (during sizes [0] p n.mutexes none [])
          (.createMutex 0 (n.mutexes.length + 1) [cell sizes r] (n.mutexes.length + 1)) =
        some (during sizes [0] p' ((n.mutexes.length + 1, r) :: n.mutexes) none [])) ∧
    (n.guarded r = true →
      step (during sizes [0] p n.mutexes none [])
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
    refine ⟨p', ⟨?_, ?_, ?_, w.fits, w.sized⟩, ⟨ahead.guards, ahead.tasks, ahead.positive,
      ahead.root, by simp [p', ahead.created], ahead.standing, ahead.facts⟩, ?_⟩
    · simp [ids_succ, w.numbered]
    · refine List.nodup_cons.mpr ⟨fun h => ?_, w.single⟩
      obtain ⟨e, there, same⟩ := List.mem_map.mp h
      exact apart e there same
    · intro e h
      rcases List.mem_cons.mp h with rfl | h
      · exact ⟨low, high⟩
      · exact w.valid e h
    · have act : (during sizes [0] p n.mutexes none []).act 0 = true :=
        acts_act ⟨List.mem_singleton.mpr rfl, ahead.root⟩
      have unparked : (during sizes [0] p n.mutexes none []).parkedOver (cell sizes r) =
          false := by
        simp only [State.parkedOver, during, List.any_map, List.any_eq_false]
        intro a _
        by_cases h : a = r
        · subst h; simp [holding, own]
        · cases ho : owner n.mutexes a <;>
            simp [holding, ho, cell, Footprint.overlaps, h]
      have full : (during sizes [0] p n.mutexes none []).holdsFull 0 (cell sizes r) = true := by
        simp only [State.holdsFull, during, List.any_map, List.any_eq_true]
        exact ⟨r, inside, by simp [holding, own]⟩
      have unminted : ¬ (n.mutexes.length + 1) ∈ p.mutexes := by
        rw [ahead.created]
        intro h
        obtain ⟨e, there, same⟩ := List.mem_map.mp h
        exact unborn e there same
      have can : canCreateMutex (during sizes [0] p n.mutexes none []) 0
          (n.mutexes.length + 1) [cell sizes r] = true := by
        simp only [canCreateMutex, act, List.all_cons, unparked, full]
        simp [during, unminted, Footprint.valid, cell, pos]
      have mutexes : n.mutexes.map (mutexRecord sizes p none) =
          n.mutexes.map (mutexRecord sizes p' none) :=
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
      simp only [step, can, ite_true, createMutexEffect]
      simp only [during, holdings, mutexes]
      simp [p', mutexRecord, holderOf]
  · intro taken
    obtain ⟨m, _, own⟩ := owner_guarded taken
    have parked : (during sizes [0] p n.mutexes none []).parkedOver (cell sizes r) = true := by
      simp only [State.parkedOver, during, List.any_map, List.any_eq_true]
      exact ⟨r, inside, by simp [holding, own, cell, Footprint.overlaps, pos]⟩
    simp [step, canCreateMutex, parked]

/-- One entry statement, from and back to the entry running alone. -/
private theorem stmt_run {sizes : List Nat} {p : Past} {n n' : Scope}
    (w : Wired sizes n.payloads n.mutexes) (ahead : Ahead n p) {stmt : Stmt}
    (room : n.payloads + stmt.size.toList.length ≤ sizes.length) {events : List Event}
    {ok : Bool} (lowered : lowerStmt sizes n stmt = some (n', events, ok)) :
    (ok = true → ∃ p', Wired sizes n'.payloads n'.mutexes ∧ Ahead n' p' ∧
      run (during sizes [0] p n.mutexes none []) events =
        some (during sizes [0] p' n'.mutexes none [])) ∧
    (ok = false → run (during sizes [0] p n.mutexes none []) events = none) := by
  cases stmt with
  | payload bytes =>
    cases lowered
    refine ⟨fun _ => ⟨p, ⟨w.numbered, w.single, fun e h => ?_, room, w.sized⟩,
      ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root, ahead.created, ahead.standing,
        ahead.facts⟩, rfl⟩, fun h => nomatch h⟩
    exact ⟨(w.valid e h).1, Nat.le_succ_of_le (w.valid e h).2⟩
  | mutex r =>
    simp only [lowerStmt] at lowered
    split at lowered
    · rename_i known
      cases lowered
      obtain ⟨good, bad⟩ := mutex_step w ahead known.1 known.2
      refine ⟨fun h => ?_, fun h => ?_⟩
      · obtain ⟨p', w', ahead', stepped⟩ := good (by simpa using h)
        exact ⟨p', w', ahead', by rw [run_cons, stepped]; rfl⟩
      · rw [run_cons, bad (by simpa using h)]; rfl
    · cases lowered
  | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
      refine ⟨fun _ => ⟨p, w, ⟨ahead.guards, ahead.tasks, ahead.positive, ahead.root,
        ahead.created, ahead.standing, fun e h => ?_⟩, rfl⟩, fun h => nomatch h⟩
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
      have spawned : step (during sizes [0] p n.mutexes none []) (.spawn 0 n.task) =
          some (during sizes [n.task, 0] q n.mutexes none []) := by
        have can : canSpawn (during sizes [0] p n.mutexes none []) 0 n.task = true := by
          simp [canSpawn, State.act, during, ahead.root, nonzero, unborn]
        simp only [step, can, ite_true, spawnEffect]
        rfl
      have acts : Acts [n.task, 0] q n.task := ⟨List.mem_cons_self, unborn⟩
      have ahead' : Ahead { n with task := n.task + 1 } q :=
        ⟨ahead.guards, fun t h => Nat.lt_succ_of_lt (ahead.tasks t h), Nat.succ_pos _,
          ahead.root, ahead.created, ahead.standing, ahead.facts⟩
      have keeps := lowerItems_keeps body whole
      obtain ⟨good, bad⟩ := items_run body (n := { n with task := n.task + 1 }) w acts ahead'
        whole
      rw [List.cons_append, run_cons, spawned, Option.bind_some, run_append]
      refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
      obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good h
      refine ⟨{ p₁ with terminal := n.task :: p₁.terminal
                        joined := (n.task, 0) :: p₁.joined }, ?_, ⟨ahead₁.guards, ?_,
        ahead₁.positive, ?_, ahead₁.created, ahead₁.standing, ahead₁.facts⟩, ?_⟩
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
        have can : canJoin (during sizes [n.task, 0] p₁ n.mutexes none []) 0 n.task = true := by
          simp [canJoin, State.act, during, t₁, q₁, ahead.root, unborn]
        rw [ran, Option.bind_some, keeps.mutexes]
        simp only [run, step, can, ite_true, joinEffect, Option.bind_some]
        simp [during, mutexRecord]

private theorem stmts_run {sizes : List Nat} (body : List Stmt) :
    ∀ {p : Past} {n n' : Scope} {events : List Event} {ok : Bool},
      Wired sizes n.payloads n.mutexes → Ahead n p →
      n.payloads + (body.filterMap Stmt.size).length ≤ sizes.length →
      lowerStmts sizes n body = some (n', events, ok) →
      (ok = true → ∃ p', Wired sizes n'.payloads n'.mutexes ∧ Ahead n' p' ∧
        run (during sizes [0] p n.mutexes none []) events =
          some (during sizes [0] p' n'.mutexes none [])) ∧
      (ok = false → run (during sizes [0] p n.mutexes none []) events = none) := by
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
        rw [run_append]
        cases ok₁ with
        | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, w₁, ahead₁, ran⟩ := good rfl
          rw [ran, Option.bind_some]
          simpa using ih w₁ ahead₁ (by rw [counted]; exact room') later

/-! ## The whole program -/

private theorem started {sizes : List Nat} : start sizes = during sizes [0] {} [] none [] := by
  simp only [start, during]
  rfl

private theorem mutexes_exit {sizes : List Nat} (L : Guarding) :
    ∀ {p : Past}, (L.map Prod.fst).Nodup → (L.map Prod.snd).Nodup → 0 ∉ p.terminal →
      (∀ e ∈ L, e.1 ∉ p.destroyed) →
      run (during sizes [0] p L none []) (L.map fun e => Event.destroyMutex 0 e.1) =
        some (during sizes [0] { p with destroyed := (L.map Prod.fst).reverse ++ p.destroyed }
          [] none []) := by
  induction L with
  | nil => intro p _ _ _ _; rfl
  | cons e rest ih =>
    intro p distinct single root unspent
    have parts := List.nodup_cons.mp (List.map_cons ▸ distinct)
    have singles := List.nodup_cons.mp (List.map_cons ▸ single)
    have other : ∀ x ∈ rest, x.1 ≠ e.1 := fun x h same =>
      parts.1 (same ▸ List.mem_map_of_mem h)
    let q : Past := { p with destroyed := e.1 :: p.destroyed }
    have stepped : step (during sizes [0] p (e :: rest) none []) (.destroyMutex 0 e.1) =
        some (during sizes [0] q rest none []) := by
      have can : canDestroyMutex (during sizes [0] p (e :: rest) none []) 0 e.1 = true := by
        have unspent := unspent e List.mem_cons_self
        simp [canDestroyMutex, State.act, State.mutexSat, State.mutexOf, during, mutexRecord,
          holderOf, root, unspent]
      have mutexes : ((e :: rest).map (mutexRecord sizes p none)).filter
          (fun r => r.id != e.1) = rest.map (mutexRecord sizes q none) := by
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
      simp only [step, can, ite_true, destroyMutexEffect]
      simp only [during, mutexes, holdings]
      rfl
    rw [List.map_cons, run_cons, stepped, Option.bind_some,
      ih (p := q) parts.2 singles.2 root (by
        intro x h spent
        rcases List.mem_cons.mp spent with same | spent
        · exact other x h same
        · exact unspent x (List.mem_cons_of_mem _ h) spent)]
    simp [q]

private theorem payloads_exit {sizes : List Nat} {p : Past} (root : 0 ∉ p.terminal) (j : Nat) :
    ∀ {gone : List ResourceId}, (∀ r ∈ gone, j < r) →
      run { during sizes [0] p [] none [] with
            custody := (ids j).map fun r => (r, 0), destroyedResources := gone }
        ((ids j).reverse.map (Event.destroy 0)) =
      some { during sizes [0] p [] none [] with
             custody := [], destroyedResources := ids j ++ gone } := by
  induction j with
  | zero => intro gone _; rfl
  | succ j ih =>
    intro gone above
    have unspent : ¬ (j + 1) ∈ gone := fun h => Nat.lt_irrefl _ (above _ h)
    have can : canDestroy { during sizes [0] p [] none [] with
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
    simp only [step, can, ite_true, destroyEffect, left, Option.bind_some]
    rw [ih (gone := (j + 1) :: gone) (by
      intro r h
      rcases List.mem_cons.mp h with rfl | h
      · exact Nat.lt_succ_self _
      · exact Nat.lt_of_succ_lt (above r h))]
    simp [ids_succ]

private theorem scope_exit {program : Program} {n : Scope} {p : Past}
    (w : Wired program.sizes n.payloads n.mutexes) (ahead : Ahead n p)
    (counted : n.mutexes.length = program.mutexes) :
    ∃ final, run (during program.sizes [0] p n.mutexes none [])
      (scopeExit program.mutexes program.sizes.length) = some final ∧
        Quiescent program final := by
  have numbered := w.numbered
  rw [counted] at numbered
  have events : (ids program.mutexes).reverse.map (Event.destroyMutex 0) =
      n.mutexes.map fun e => Event.destroyMutex 0 e.1 := by
    rw [← numbered, List.map_map]; rfl
  rw [scopeExit, events, run_append,
    mutexes_exit n.mutexes w.mutexes w.single ahead.root (by simp [ahead.standing]),
    Option.bind_some]
  have := payloads_exit (sizes := program.sizes)
    (p := { p with destroyed := (n.mutexes.map Prod.fst).reverse ++ p.destroyed })
    ahead.root program.sizes.length (gone := []) (by simp)
  refine ⟨_, this, rfl, rfl, rfl, rfl, ?_, by simp⟩
  simp [during, numbered, ahead.standing]

private theorem lowered_run {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (out.accepted = true → ∃ final, run (start program.sizes) out.trace = some final ∧
      Quiescent program final) ∧
    (out.accepted = false → run (start program.sizes) out.trace = none) := by
  simp only [lower] at lowered
  split at lowered
  · rename_i sized
    split at lowered
    · cases lowered
    · rename_i n events ok body
      cases lowered
      have positive : ∀ bytes ∈ program.sizes, 0 < bytes := by
        intro bytes h
        have := List.all_eq_true.mp sized bytes h
        simp at this; exact this.1
      obtain ⟨good, bad⟩ := stmts_run (sizes := program.sizes) program.body (p := {}) (n := {})
        ⟨rfl, List.nodup_nil, by simp, Nat.zero_le _, positive⟩
        ⟨by simp, by simp, Nat.one_pos, by simp, rfl, rfl, by simp⟩
        (by simp [Program.sizes]) body
      have counted : n.mutexes.length = program.mutexes := by
        have := lowerStmts_mutexes program.body body
        simpa [Program.mutexes] using this
      rw [started, run_append]
      constructor
      · intro h
        obtain ⟨p, w, ahead, ran⟩ := good h
        rw [ran, Option.bind_some]
        exact scope_exit w ahead counted
      · intro h
        rw [bad h]; rfl
  · cases lowered

/-- **The source-to-trace theorem.** For every program of the fragment, if the
lowering accepts it, the checker model accepts its whole trace and ends with
nothing outstanding. -/
theorem accepted_program_trace_runs {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) :
    ∃ final, run (start program.sizes) trace = some final ∧ Quiescent program final :=
  (lowered_run lowered).1 rfl

/-- The converse: the checker model refuses the trace of every program the
fragment's rule refuses, so the rule is exact on lowered programs. -/
theorem refused_program_trace_is_refused {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨false, trace⟩) :
    run (start program.sizes) trace = none :=
  (lowered_run lowered).2 rfl

theorem lowered_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (run (start program.sizes) out.trace).isSome = out.accepted := by
  obtain ⟨accepted, trace⟩ := out
  cases accepted with
  | true =>
    obtain ⟨final, ran, _⟩ := accepted_program_trace_runs lowered
    simp [ran]
  | false => simp [refused_program_trace_is_refused lowered]

/-- An accepted program gets the checked profile's certificate, which retires
exactly its declared mutexes and its declared payloads. -/
theorem accepted_program_is_certified {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) (declaredShape declaredPredicate : Bool) :
    check (start program.sizes) trace declaredShape declaredPredicate =
      some ⟨.checkedMutexInvariantV1, premises declaredShape declaredPredicate,
        ids program.mutexes, ids program.sizes.length⟩ := by
  obtain ⟨final, ran, quiet⟩ := accepted_program_trace_runs lowered
  simp [check, ran, quiet.destroyedMutexes, quiet.destroyedPayloads]

/-! ## A raise ends its task -/

private theorem split_exit {A B pre post : List Event} {x : Event}
    (h : A ++ B = pre ++ x :: post) :
    (∃ post', A = pre ++ x :: post' ∧ post = post' ++ B) ∨ ∃ pre', B = pre' ++ x :: post := by
  rcases List.append_eq_append_iff.mp h with ⟨rest, _, b⟩ | ⟨rest, a, b⟩
  · exact .inr ⟨rest, b⟩
  · cases rest with
    | nil => exact .inr ⟨[], by simpa using b.symm⟩
    | cons y rest =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj (List.cons_append ▸ b)
      exact .inl ⟨rest, a, rfl⟩

private theorem acts_exit {names : Names} {task : TaskId} {m : MutexId} {guard : GuardId}
    (body : List Act) :
    ∀ {σ final : Section} {events : List Event} {ok : Bool},
      lowerActs names task m guard σ body = some (final, events, ok) →
      ∀ t g, Event.errorExit t g ∉ events := by
  induction body with
  | nil => intro σ final events ok lowered; cases lowered; simp
  | cons a rest ih =>
    intro σ final events ok lowered t g
    simp only [lowerActs] at lowered
    split at lowered
    · cases lowered
    · rename_i σ' e first
      split at lowered <;> cases lowered
      rename_i later
      have apart : Event.errorExit t g ≠ e := by
        rintro rfl
        cases a with
        | openRegion | closeRegion => cases first
        | closeUnchanged => simp only [lowerAct] at first; split at first <;> cases first
        | touch r kind =>
          cases kind <;> (obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same)
        | borrow x r =>
          simp only [lowerAct] at first
          split at first
          · cases first
          · obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same
        | drop x | assertFact f | useFact f =>
          obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp first; cases same
      simp [apart, ih later t g]

private theorem single_exit {a : Event} {t : TaskId} {g : GuardId} {pre post : List Event}
    (here : [a] = pre ++ .errorExit t g :: post) : a = .errorExit t g ∧ post = [] := by
  cases pre with
  | nil => cases here; exact ⟨rfl, rfl⟩
  | cons b pre => simp at here

private theorem item_exit {sizes : List Nat} {task t : TaskId} {reach : Option ResourceId}
    {g : GuardId} {n n' : Scope} {item : Item} {events pre post : List Event} {ok : Bool}
    (lowered : lowerItem sizes task reach n item = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    t = task ∧ post = [] ∧ item.raises = true := by
  cases item with
  | bare r kind =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; cases (single_exit here).1
  | useFact f =>
    obtain ⟨_, _, same⟩ := Option.map_eq_some_iff.mp lowered
    cases same; cases (single_exit here).1
  | locked m body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    case isFalse => cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    have none := acts_exit body whole t g
    rcases split_exit here with ⟨_, inner, _⟩ | ⟨before, last⟩
    · cases pre with
      | nil => cases inner
      | cons a pre => exact absurd (by simp [(List.cons.inj inner).2]) none
    · cases before with
      | cons a before => simp at last
      | nil => cases raises <;> simp_all [Item.raises]

private theorem alone {α : Type} {b : Bool} {rest : List α} (raised : b = true)
    (kept : ¬(b && !rest.isEmpty) = true) : rest = [] := by
  cases rest <;> simp_all

private theorem items_exit {sizes : List Nat} {task t : TaskId} {reach : Option ResourceId}
    {g : GuardId} (items : List Item) :
    ∀ {n n' : Scope} {events pre post : List Event} {ok : Bool},
      lowerItems sizes task reach n items = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post → t = task ∧ post = [] := by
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
        rcases split_exit here with ⟨_, inner, tail⟩ | ⟨_, inner⟩
        · obtain ⟨same, ended, raised⟩ := item_exit first inner
          cases alone raised kept
          cases later
          exact ⟨same, by simp [tail, ended]⟩
        · exact ih later inner

private theorem stmt_exit {sizes : List Nat} {t : TaskId} {g : GuardId} {n n' : Scope}
    (positive : n.task ≠ 0) {stmt : Stmt} {events pre post : List Event} {ok : Bool}
    (lowered : lowerStmt sizes n stmt = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ post = [] ∧ stmt.raises = true) ∨ (t ≠ 0 ∧ post = [.join 0 t]) := by
  cases stmt with
  | payload bytes => cases lowered; simp at here
  | mutex r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    cases (single_exit here).1
  | fact r =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    simp at here
  | own item => exact .inl (item_exit lowered here)
  | worker crossing body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    split at lowered <;> cases lowered
    rename_i whole
    rcases split_exit here with ⟨_, inner, tail⟩ | ⟨before, last⟩
    · cases pre with
      | nil => cases inner
      | cons a pre =>
        obtain ⟨same, ended⟩ := items_exit body whole (List.cons.inj inner).2
        subst same ended
        exact .inr ⟨positive, tail⟩
    · cases (single_exit last).1

private theorem stmt_task {sizes : List Nat} {n n' : Scope} {stmt : Stmt}
    {events : List Event} {ok : Bool}
    (lowered : lowerStmt sizes n stmt = some (n', events, ok))
    (positive : n.task ≠ 0) : n'.task ≠ 0 := by
  cases stmt with
  | payload bytes => cases lowered; exact positive
  | mutex r | fact r =>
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

private theorem stmts_exit {sizes : List Nat} {t : TaskId} {g : GuardId} (body : List Stmt) :
    ∀ {n n' : Scope} {events pre post : List Event} {ok : Bool}, n.task ≠ 0 →
      lowerStmts sizes n body = some (n', events, ok) →
      events = pre ++ .errorExit t g :: post →
      (t = 0 ∧ post = []) ∨ (t ≠ 0 ∧ ∃ rest, post = .join 0 t :: rest) := by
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
        rcases split_exit here with ⟨_, inner, tail⟩ | ⟨_, inner⟩
        · rcases stmt_exit positive first inner with ⟨root, ended, raised⟩ | ⟨child, joined⟩
          · cases alone raised kept
            cases later
            exact .inl ⟨root, by simp [tail, ended]⟩
          · exact .inr ⟨child, _, by simp [tail, joined]; rfl⟩
        · exact ih (stmt_task first positive) later inner

/-- **Only compiler-emitted cleanup follows a raise.** After an error exit of the
entry the trace holds the scope exit of every declared mutex and payload, and
nothing else; after a worker's, that worker's join comes next. -/
theorem error_exit_is_followed_by_cleanup_only {program : Program} {out : Lowered}
    (lowered : lower program = some out) {t : TaskId} {g : GuardId} {pre post : List Event}
    (here : out.trace = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ post = scopeExit program.mutexes program.sizes.length) ∨
      (t ≠ 0 ∧ ∃ rest, post = .join 0 t :: rest) := by
  simp only [lower] at lowered
  split at lowered
  · split at lowered <;> cases lowered
    rename_i body
    rcases split_exit here with ⟨_, inner, tail⟩ | ⟨before, last⟩
    · rcases stmts_exit program.body Nat.one_ne_zero body inner with
        ⟨root, ended⟩ | ⟨child, rest, joined⟩
      · exact .inl ⟨root, by simp [tail, ended]⟩
      · exact .inr ⟨child, _, by rw [tail, joined]; rfl⟩
    · have : Event.errorExit t g ∈ scopeExit program.mutexes program.sizes.length := by
        rw [last]; simp
      simp [scopeExit] at this
  · cases lowered

private theorem items_after_raise {sizes : List Nat} {task : TaskId}
    {reach : Option ResourceId} (pre : List Item) {item next : Item} {post : List Item}
    (raised : item.raises = true) :
    ∀ n, lowerItems sizes task reach n (pre ++ item :: next :: post) = none := by
  induction pre with
  | nil => intro n; simp only [List.nil_append, lowerItems]; split <;> simp [raised]
  | cons a pre ih =>
    intro n
    simp only [List.cons_append, lowerItems]
    split
    · rfl
    · split
      · rfl
      · simp only [ih]

private theorem stmts_with_refused {sizes : List Nat} (pre : List Stmt) {tail : List Stmt}
    (refused : ∀ n, lowerStmts sizes n tail = none) :
    ∀ n, lowerStmts sizes n (pre ++ tail) = none := by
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
    (refused : ∀ sizes n, lowerStmts sizes n program.body = none) : lower program = none := by
  simp [lower, refused]

/-- A statement of the entry after a section of the entry that raises is
refused, whatever surrounds the two: a declaration too. -/
theorem entry_statement_after_a_raise_is_refused (pre post : List Stmt) (m : MutexId)
    (acts : List Act) (next : Stmt) :
    lower ⟨pre ++ .own (.locked m acts true) :: next :: post⟩ = none :=
  lower_refused fun _ => stmts_with_refused pre fun n => by
    simp only [lowerStmts]; split <;> simp [Stmt.raises, Item.raises]

/-- The same inside a worker. -/
theorem worker_statement_after_a_raise_is_refused (front back : List Stmt)
    (crossing : Crossing) (pre post : List Item) (m : MutexId) (acts : List Act)
    (next : Item) :
    lower ⟨front ++ .worker crossing (pre ++ .locked m acts true :: next :: post) :: back⟩ =
      none :=
  lower_refused fun _ => stmts_with_refused front fun n => by
    have inner := fun sizes task reach =>
      items_after_raise (sizes := sizes) (task := task) (reach := reach) pre
        (item := .locked m acts true) (next := next) (post := post) rfl
    simp only [lowerStmts, lowerStmt, inner]
    cases crossing.reach n <;> rfl

/-! ## Named programs -/

/-- The write-then-read guard fixture of `compiler/tests/checked_mutex_guards.rs`. -/
theorem guarded_program_lowers_to_the_recorded_trace :
    lower ⟨[.payload 4, .mutex 1, .own (.locked 1 [.openRegion, .touch 1 .write, .closeRegion,
      .touch 1 .read] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .openInvariant 0 1,
       .access 0 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 0 1 1,
       .access 0 ⟨1, 0, 4⟩ .read (some 1), .unlock 0 1, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide

/-- Two payloads under two mutexes, the second declared after a section: a
worker's section runs as the worker, a close names its own mutex's invariant, and
scope exit retires both mutexes and then both payloads, latest first. -/
theorem two_mutex_program_lowers_to_its_whole_trace :
    lower ⟨[.payload 4, .mutex 1, .own (.locked 1 [.touch 1 .read] false), .payload 8,
      .own (.bare 2 .write), .mutex 2,
      .worker (.share 2 2) [.locked 2 [.openRegion, .touch 2 .write, .closeRegion] false],
      .own (.locked 1 [.touch 1 .read] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .access 0 ⟨1, 0, 4⟩ .read (some 1),
       .unlock 0 1, .access 0 ⟨2, 0, 8⟩ .write none, .createMutex 0 2 [⟨2, 0, 8⟩] 2,
       .spawn 0 1, .lock 1 2 2, .openInvariant 1 2, .access 1 ⟨2, 0, 8⟩ .write (some 2),
       .closeInvariant 1 2 2, .unlock 1 2, .join 0 1, .lock 0 1 3,
       .access 0 ⟨1, 0, 4⟩ .read (some 3), .unlock 0 3, .destroyMutex 0 2, .destroyMutex 0 1,
       .destroy 0 2, .destroy 0 1]⟩ := by
  decide

/-- Each assertion mints a fresh identity, and a use names the latest one. The
declaration's own identity, 1, is never asserted. -/
theorem fact_program_lowers_to_fresh_identities :
    lower ⟨[.payload 4, .mutex 1, .fact 1,
      .own (.locked 1 [.assertFact 1, .useFact 1, .assertFact 1, .useFact 1] false)]⟩ =
      some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .assertFact 0 1 ⟨1, 0, 4⟩ 2, .useFact 0 2,
       .assertFact 0 1 ⟨1, 0, 4⟩ 3, .useFact 0 3, .unlock 0 1, .destroyMutex 0 1,
       .destroy 0 1]⟩ := by
  decide

/-- A raise ends its own task only: the entry goes on after joining a worker
that raised. -/
theorem entry_continues_after_a_worker_raises :
    lower ⟨[.payload 4, .mutex 1, .worker (.share 1 1) [.locked 1 [] true],
      .own (.locked 1 [] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .lock 1 1 1, .errorExit 1 1, .join 0 1,
       .lock 0 1 2, .unlock 0 2, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide

/-- A fact lasts until its payload is written, a written region closes, or its
section ends, whichever is first. One asserted after a write is usable until the
next write or the close. -/
theorem fact_lifetimes :
    ([[.assertFact 1, .openRegion, .touch 1 .read, .closeUnchanged, .useFact 1],
      [.assertFact 1, .openRegion, .touch 1 .read, .closeRegion, .useFact 1],
      [.openRegion, .touch 1 .write, .assertFact 1, .useFact 1, .closeRegion],
      [.openRegion, .touch 1 .write, .closeRegion, .assertFact 1, .useFact 1]] :
        List (List Act)).all
      (fun acts => (lower ⟨[.payload 4, .mutex 1, .fact 1, .own (.locked 1 acts false)]⟩).map
        Lowered.accepted == some true) = true ∧
    ([[.useFact 1],
      [.assertFact 1, .openRegion, .touch 1 .write, .useFact 1, .closeRegion],
      [.openRegion, .touch 1 .write, .assertFact 1, .touch 1 .write, .useFact 1, .closeRegion],
      [.assertFact 1, .openRegion, .touch 1 .write, .closeRegion, .useFact 1],
      [.openRegion, .touch 1 .write, .assertFact 1, .closeRegion, .useFact 1]] :
        List (List Act)).all
      (fun acts => (lower ⟨[.payload 4, .mutex 1, .fact 1, .own (.locked 1 acts false)]⟩).map
        Lowered.accepted == some false) = true := by
  decide

/-- One defect each: the trace is stated and refused. Every program declares two
payloads, a mutex over each, and a fact about each. -/
theorem defective_programs_are_not_accepted :
    ([[.own (.locked 1 [.touch 1 .write] false)],
      [.own (.locked 1 [.openRegion, .touch 1 .write] false)],
      [.own (.locked 1 [.openRegion, .touch 1 .write] true)],
      [.own (.locked 1 [.openRegion, .openRegion, .closeRegion] false)],
      [.own (.locked 1 [.closeRegion] false)],
      [.own (.locked 1 [.borrow 0 1] false)],
      [.own (.locked 1 [.touch 2 .read] false)],
      [.own (.locked 2 [.borrow 0 1, .drop 0] false)],
      [.own (.locked 1 [.assertFact 2] false)],
      [.own (.locked 1 [.assertFact 1] false), .own (.locked 1 [.useFact 1] false)],
      [.worker .plain [.locked 1 [.assertFact 1] false], .own (.useFact 1)],
      [.mutex 1],
      [.own (.bare 1 .read)],
      [.payload 4, .worker .plain [.bare 3 .read]],
      [.worker (.share 1 1) [.bare 1 .write]]] : List (List Stmt)).all
      (fun body => (lower ⟨[.payload 4, .payload 8, .mutex 1, .mutex 2, .fact 1, .fact 2] ++
        body⟩).map Lowered.accepted == some false) = true := by
  decide

/-- One defect each: the lowering states no trace. -/
theorem unstatable_programs_are_refused :
    ([[.own (.locked 1 [.closeUnchanged] false)],
      [.own (.locked 1 [.openRegion, .touch 1 .write, .closeUnchanged] false)],
      [.own (.locked 1 [.openRegion, .assertFact 1, .closeUnchanged] false)],
      [.own (.locked 1 [.borrow 0 1, .drop 0, .borrow 0 1, .drop 0] false)],
      [.own (.locked 1 [.drop 0] false)],
      [.own (.locked 1 [.borrow 0 1, .drop 0, .drop 0] false)],
      [.own (.locked 1 [] true), .own (.locked 1 [] false)],
      [.own (.locked 1 [] true), .payload 4],
      [.own (.locked 3 [] false)],
      [.own (.locked 1 [.touch 3 .read] false)],
      [.own (.locked 1 [.useFact 3] false)],
      [.own (.bare 3 .read), .payload 4],
      [.mutex 3], [.fact 3], [.payload 0], [.payload bytesLimit],
      [.worker (.share 1 2) []],
      [.worker (.share 1 3) []],
      [.worker (.share 1 1) [.locked 2 [.touch 2 .read] false]]] : List (List Stmt)).all
      (fun body => lower ⟨[.payload 4, .payload 8, .mutex 1, .mutex 2, .fact 1, .fact 2] ++
        body⟩ == none) = true := by
  decide

end QCore.SourceMutexTrace
