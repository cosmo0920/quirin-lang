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

/-! Card MUTEX-SOURCE-TRACE-FRAGMENT: a lowering from a source AST of the
`source.mutex.guard.v1` route to its checked trace, and the theorem that the
checker model `QCore.Concurrency.MutexInvariant.run` accepts the trace of every
accepted program.

The fragment (`Program`) is one entry whose `thread scope` declares one
protected payload and one mutex over it:

    let buf = protected BYTES;
    <reads and writes of buf>            -- before the mutex exists
    let m = mutex guards buf;
    <any number of: a critical section, a bare access, a leaf worker block>

A worker is a nested `thread scope` holding critical sections and bare accesses.
A critical section is a straight line of `open`, `close`, `close … unchanged`,
guarded reads and writes, borrows and borrow drops, and may end in a typed-error
exit, which must then be the last statement of its task. Programs are unbounded in every list. Facts, waits, growth, ranks, a
second payload or mutex, nested sections, nested workers and guard-local
children are outside it.

`lower` returns the trace of every program the lowering can state, together with
`accepted`, the fragment's own acceptance rule. That rule reads source
statements only (which names are bound, whether the region is open) and never
the checker state, so `lowered_trace_runs_exactly_when_accepted` compares two
separate definitions.

This is a theorem about these Lean definitions. That the Rust lowering and
checker compute `lower` is measured on shared vectors
(`compiler/tests/source_mutex_trace_vectors.rs`), not proved. The model's own
premises (`QCore.MutexInvariant`) stay premises, and nothing here is about the
emitted C or about contention: a trace is one serial order. -/

namespace QCore.SourceMutexTrace

open QCore.Concurrency.MutexInvariant

/-! ## The source fragment -/

/-- One statement of a critical section `with lock m as g { … }`. Borrow names
are the source's own binders. -/
inductive Act where
  /-- `open g;` -/
  | openRegion
  /-- `close g;` -/
  | closeRegion
  /-- `close g unchanged;` -/
  | closeUnchanged
  /-- `read buf with g;` or `write buf with g;` -/
  | touch (kind : AccessKind)
  /-- `let x = borrow buf with g;` -/
  | borrow (x : Nat)
  /-- `drop x;` -/
  | drop (x : Nat)
  deriving DecidableEq, BEq, Repr

/-- One statement of a task: the entry or a worker. -/
inductive Item where
  /-- A critical section; `raises` when it ends in `raise E::V;`. -/
  | locked (body : List Act) (raises : Bool)
  /-- `read buf;` or `write buf;`, naming no guard. -/
  | bare (kind : AccessKind)
  deriving DecidableEq, BEq, Repr

/-- The statement is a critical section that ends in `raise`. -/
def Item.raises : Item → Bool
  | .locked _ raises => raises
  | .bare _ => false

inductive Stmt where
  | own (item : Item)
  /-- `thread scope c { … }`, or `thread scope c share buf under m { … }`. The
  declared crossing adds no event. -/
  | worker (declared : Bool) (body : List Item)
  deriving DecidableEq, BEq, Repr

/-- The entry itself raises here. A worker's raise ends the worker only. -/
def Stmt.raises : Stmt → Bool
  | .own item => item.raises
  | .worker _ _ => false

structure Program where
  bytes : Nat
  /-- Accesses written before the mutex is declared. -/
  before : List AccessKind
  body : List Stmt
  deriving DecidableEq, BEq, Repr

/-! ## The lowering, and the fragment's acceptance rule -/

/-- The first byte length the grammar cannot read. -/
def bytesLimit : Nat := 4294967296

/-- The payload: the whole of resource 1. -/
def payload (bytes : Nat) : Footprint := ⟨1, 0, bytes⟩

/-- What the lowering knows inside a section. `region` is `none` while the
invariant is closed, and otherwise says whether every statement since `open` was
a read. -/
structure Section where
  region : Option Bool
  bound : List Nat
  live : List (Nat × BorrowId)
  nextBorrow : BorrowId
  deriving DecidableEq, Repr

def Section.enter (nextBorrow : BorrowId) : Section := ⟨none, [], [], nextBorrow⟩

/-- A statement other than a read ends the read-only reading of the region. -/
def Section.spoil (σ : Section) : Section := { σ with region := σ.region.map fun _ => false }

/-- Lower one section statement. `none` is a refusal by the lowering. -/
def lowerAct (bytes : Nat) (task : TaskId) (guard : GuardId) (σ : Section) :
    Act → Option (Section × Event)
  | .openRegion => some ({ σ with region := some true }, .openInvariant task guard)
  | .closeRegion => some ({ σ with region := none }, .closeInvariant task guard 1)
  | .closeUnchanged =>
      if σ.region = some true then
        some ({ σ with region := none }, .closeUnwritten task guard)
      else none
  | .touch .read => some (σ, .access task (payload bytes) .read (some guard))
  | .touch .write => some (σ.spoil, .access task (payload bytes) .write (some guard))
  | .borrow x =>
      if x ∈ σ.bound then none
      else some ({ σ.spoil with bound := x :: σ.bound, live := (x, σ.nextBorrow) :: σ.live
                                nextBorrow := σ.nextBorrow + 1 },
        .borrowUnderGuard task guard (payload bytes) σ.nextBorrow)
  | .drop x =>
      match σ.live.find? (fun entry => entry.1 == x) with
      | none => none
      | some entry =>
          some ({ σ.spoil with live := σ.live.erase entry }, .endBorrow task entry.2)

/-- The acceptance rule for one section statement: open a closed region, close or
write only an open one. -/
def admits (σ : Section) : Act → Bool
  | .openRegion => σ.region.isNone
  | .closeRegion => σ.region.isSome
  | .touch .write => σ.region.isSome
  | _ => true

/-- Lower a section body: the final section, the events, and acceptance. -/
def lowerActs (bytes : Nat) (task : TaskId) (guard : GuardId) (σ : Section) :
    List Act → Option (Section × List Event × Bool)
  | [] => some (σ, [], true)
  | act :: rest =>
      match lowerAct bytes task guard σ act with
      | none => none
      | some (σ', event) =>
          match lowerActs bytes task guard σ' rest with
          | none => none
          | some (final, events, ok) => some (final, event :: events, admits σ act && ok)

/-- A section may end with its region closed and every borrow dropped. -/
def Section.settled (σ : Section) : Bool := σ.region.isNone && σ.live.isEmpty

/-- The next fresh identities. -/
structure Fresh where
  guard : GuardId
  borrow : BorrowId
  task : TaskId
  deriving DecidableEq, Repr

def lowerItem (bytes : Nat) (task : TaskId) (n : Fresh) :
    Item → Option (Fresh × List Event × Bool)
  | .bare kind => some (n, [.access task (payload bytes) kind none], false)
  | .locked body raises =>
      match lowerActs bytes task n.guard (Section.enter n.borrow) body with
      | none => none
      | some (σ, events, ok) =>
          some ({ n with guard := n.guard + 1, borrow := σ.nextBorrow },
            .lock task 1 n.guard :: events ++
              [if raises then .errorExit task n.guard else .unlock task n.guard],
            ok && σ.settled)

/-- Lower one task's statements. A raise ends its task, so a statement after a
raising section is refused by the lowering. -/
def lowerItems (bytes : Nat) (task : TaskId) (n : Fresh) :
    List Item → Option (Fresh × List Event × Bool)
  | [] => some (n, [], true)
  | item :: rest =>
      match lowerItem bytes task n item with
      | none => none
      | some (n', events, ok) =>
          if item.raises && !rest.isEmpty then none else
          match lowerItems bytes task n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

def lowerStmt (bytes : Nat) (n : Fresh) : Stmt → Option (Fresh × List Event × Bool)
  | .own item => lowerItem bytes 0 n item
  | .worker _ body =>
      match lowerItems bytes n.task { n with task := n.task + 1 } body with
      | none => none
      | some (n', events, ok) =>
          some (n', .spawn 0 n.task :: events ++ [.join 0 n.task], ok)

/-- Lower the entry's statements, under the same rule for its own raise. -/
def lowerStmts (bytes : Nat) (n : Fresh) : List Stmt → Option (Fresh × List Event × Bool)
  | [] => some (n, [], true)
  | stmt :: rest =>
      match lowerStmt bytes n stmt with
      | none => none
      | some (n', events, ok) =>
          if stmt.raises && !rest.isEmpty then none else
          match lowerStmts bytes n' rest with
          | none => none
          | some (final, more, ok') => some (final, events ++ more, ok && ok')

/-- A lowered program: its whole trace, and whether the fragment accepts it. -/
structure Lowered where
  accepted : Bool
  trace : List Event
  deriving DecidableEq, BEq, Repr

/-- Lower a program, or refuse to state a trace for it. -/
def lower (program : Program) : Option Lowered :=
  if 0 < program.bytes ∧ program.bytes < bytesLimit then
    match lowerStmts program.bytes ⟨1, 1, 1⟩ program.body with
    | none => none
    | some (_, events, ok) =>
        some ⟨ok, program.before.map (fun kind => .access 0 (payload program.bytes) kind none) ++
          .createMutex 0 1 [payload program.bytes] 1 :: events ++
          [.destroyMutex 0 1, .destroy 0 1]⟩
  else none

/-- The authority the entry starts with: the whole payload, and its custody. -/
def start (bytes : Nat) : State :=
  { holdings := [⟨.task 0, payload bytes, fullAccess⟩], custody := [(1, 0)] }

/-- Nothing outstanding: only the entry runs, no guard or mutex is live, and the
payload is destroyed. -/
structure Quiescent (s : State) : Prop where
  tasks : s.activeTasks = [0]
  guards : s.guards = []
  mutexes : s.mutexes = []
  custody : s.custody = []
  destroyedMutex : s.destroyedMutexes = [1]
  destroyedPayload : s.destroyedResources = [1]

/-! ## The checker states a lowered trace passes through -/

/-- The parts of the checker state that only grow. -/
structure Past where
  terminal : List TaskId
  parents : List (TaskId × TaskId)
  joined : List (TaskId × TaskId)
  minted : List GuardId
  released : List TaskId
  observed : List (TaskId × TaskId)

/-- The state while the mutex is live. -/
def during (bytes : Nat) (active : List TaskId) (p : Past) (holder : Option GuardId)
    (guards : List GuardRecord) : State :=
  { activeTasks := active, terminalTasks := p.terminal, parents := p.parents
    joinedBy := p.joined
    mutexes := [⟨1, [payload bytes], 1, [1], 0, holder, [], p.released, p.observed⟩]
    mintedMutexes := [1], guards := guards, mintedGuards := p.minted
    holdings := [⟨.mutex 1, payload bytes, fullAccess⟩], custody := [(1, 0)] }

/-- The one guard record of a section. -/
def record (task : TaskId) (guard : GuardId) (phase : Phase) (borrows : List BorrowId)
    (wrote : Bool) : GuardRecord := ⟨guard, 1, task, phase, borrows, [], wrote⟩

/-- The guard record agrees with what the lowering knows. -/
structure Agrees (σ : Section) (phase : Phase) (borrows : List BorrowId) (wrote : Bool) :
    Prop where
  phase : phase = if σ.region.isSome then .opened else .closed
  clean : σ.region ≠ some false → wrote = false
  borrows : borrows = σ.live.map Prod.snd
  below : ∀ entry ∈ σ.live, entry.2 < σ.nextBorrow
  distinct : (σ.live.map Prod.snd).Nodup

/-- A task that may act. -/
def Acts (active : List TaskId) (p : Past) (task : TaskId) : Prop :=
  task ∈ active ∧ task ∉ p.terminal

private theorem run_cons (s : State) (e : Event) (t : List Event) :
    run s (e :: t) = (step s e).bind fun next => run next t := rfl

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

private theorem acts_act {active : List TaskId} {p : Past} {task : TaskId}
    (h : Acts active p task) (bytes : Nat) (holder : Option GuardId)
    (guards : List GuardRecord) : (during bytes active p holder guards).act task = true := by
  simp [State.act, during, h.1, h.2]

private theorem during_guardSat (bytes : Nat) (active : List TaskId) (p : Past)
    (holder : Option GuardId) (r : GuardRecord) (f : GuardRecord → Bool) :
    (during bytes active p holder [r]).guardSat r.id f = f r := by
  simp [State.guardSat, State.guardOf, during]

private theorem during_record (bytes : Nat) (active : List TaskId) (p : Past)
    (holder : Option GuardId) (task : TaskId) (guard : GuardId) (phase : Phase)
    (borrows : List BorrowId) (wrote : Bool) (f : GuardRecord → Bool) :
    (during bytes active p holder [record task guard phase borrows wrote]).guardSat guard f =
      f (record task guard phase borrows wrote) :=
  during_guardSat bytes active p holder _ f

private theorem during_mutexSat (bytes : Nat) (active : List TaskId) (p : Past)
    (holder : Option GuardId) (guards : List GuardRecord) (f : MutexRecord → Bool) :
    (during bytes active p holder guards).mutexSat 1 f =
      f ⟨1, [payload bytes], 1, [1], 0, holder, [], p.released, p.observed⟩ := by
  simp [State.mutexSat, State.mutexOf, during]

private theorem during_protector {bytes : Nat} (pos : 0 < bytes) (active : List TaskId)
    (p : Past) (holder : Option GuardId) (guards : List GuardRecord) :
    (during bytes active p holder guards).protectorOf (payload bytes) = some 1 := by
  simp [State.protectorOf, during, payload, Footprint.overlaps, pos]

/-! ## One critical section -/

/-- One section statement: the checker takes the lowered event exactly when the
acceptance rule admits the statement. -/
private theorem act_step {bytes : Nat} (pos : 0 < bytes) {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) {guard : GuardId} {σ σ' : Section}
    {phase : Phase} {borrows : List BorrowId} {wrote : Bool}
    (agrees : Agrees σ phase borrows wrote) {a : Act} {e : Event}
    (lowered : lowerAct bytes task guard σ a = some (σ', e)) :
    (admits σ a = true → ∃ phase' borrows' wrote', Agrees σ' phase' borrows' wrote' ∧
      step (during bytes active p (some guard) [record task guard phase borrows wrote]) e =
        some (during bytes active p (some guard)
          [record task guard phase' borrows' wrote'])) ∧
    (admits σ a = false →
      step (during bytes active p (some guard) [record task guard phase borrows wrote]) e =
        none) := by
  have act := acts_act acts bytes (some guard)
  have sat := during_record bytes active p (some guard) task guard
  simp only [record] at sat ⊢
  obtain ⟨hphase, hclean, hborrows, hbelow, hdistinct⟩ := agrees
  cases a with
  | openRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨.opened, borrows, wrote, ⟨by simp, fun _ => hw, hborrows, hbelow,
        hdistinct⟩, ?_⟩, by simp [admits, hr]⟩
      simp [step, canOpen, act, sat, hphase, hr, openEffect]
      simp [during]
    | some b =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp [step, canOpen, sat, hphase, hr]
  | closeRegion =>
    cases lowered
    cases hr : σ.region with
    | none =>
      refine ⟨by simp [admits, hr], fun _ => ?_⟩
      simp [step, canClose, sat, hphase, hr]
    | some b =>
      refine ⟨fun _ => ⟨.closed, borrows, false, ⟨by simp, fun _ => rfl, hborrows, hbelow,
        hdistinct⟩, ?_⟩, by simp [admits, hr]⟩
      simp [step, canClose, act, sat, during_mutexSat, hphase, hr, closeEffect]
      simp [during]
  | closeUnchanged =>
    simp only [lowerAct] at lowered
    split at lowered
    · rename_i hr
      cases lowered
      have hw := hclean (by simp [hr])
      refine ⟨fun _ => ⟨.closed, borrows, false, ⟨by simp, fun _ => rfl, hborrows, hbelow,
        hdistinct⟩, ?_⟩, by simp [admits]⟩
      simp [step, canCloseUnwritten, act, sat, hphase, hr, hw, closeEffect]
      simp [during]
    · cases lowered
  | touch kind =>
    have prot := during_protector pos active p (some guard)
    cases kind with
    | read =>
      cases lowered
      refine ⟨fun _ => ⟨phase, borrows, wrote, ⟨hphase, hclean, hborrows, hbelow,
        hdistinct⟩, ?_⟩, by simp [admits]⟩
      simp [step, canAccessGuarded, act, sat, prot, during_mutexSat, accessEffect]
      simp [during, payload, Footprint.valid, Footprint.contains, pos]
    | write =>
      cases lowered
      cases hr : σ.region with
      | none =>
        refine ⟨by simp [admits, hr], fun _ => ?_⟩
        simp [step, canAccessGuarded, sat, hphase, hr]
      | some b =>
        refine ⟨fun _ => ⟨phase, borrows, true, ⟨by simp [Section.spoil, hr, hphase],
          by simp [Section.spoil, hr], hborrows, hbelow, hdistinct⟩, ?_⟩, by simp [admits, hr]⟩
        simp [step, canAccessGuarded, act, sat, prot, during_mutexSat, accessEffect, hphase, hr]
        simp [during, payload, Footprint.valid, Footprint.contains, pos]
  | borrow x =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · cases lowered
      refine ⟨fun _ => ⟨phase, σ.nextBorrow :: borrows, wrote, ⟨?_, ?_, ?_, ?_, ?_⟩, ?_⟩,
        by simp [admits]⟩
      · cases hr : σ.region <;> simp [Section.spoil, hr, hphase]
      · intro h; apply hclean
        intro hr; simp [Section.spoil, hr] at h
      · simp [hborrows]
      · intro entry h
        rcases List.mem_cons.mp h with rfl | h
        · exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (hbelow entry h)
      · refine List.nodup_cons.mpr ⟨fun h => ?_, hdistinct⟩
        obtain ⟨entry, there, same⟩ := List.mem_map.mp h
        exact absurd same (Nat.ne_of_lt (hbelow entry there))
      · simp [step, canBorrow, act, sat, during_mutexSat, borrowEffect]
        simp [during, payload, Footprint.contains]
  | drop x =>
    simp only [lowerAct] at lowered
    split at lowered
    · cases lowered
    · rename_i entry found
      cases lowered
      have there := List.mem_of_find?_eq_some found
      refine ⟨fun _ => ⟨phase, borrows.erase entry.2, wrote, ⟨?_, ?_, ?_, ?_, ?_⟩, ?_⟩,
        by simp [admits]⟩
      · cases hr : σ.region <;> simp [Section.spoil, hr, hphase]
      · intro h; apply hclean
        intro hr; simp [Section.spoil, hr] at h
      · rw [hborrows]; exact erase_live there hdistinct
      · exact fun e h => hbelow e (List.mem_of_mem_erase h)
      · rw [← erase_live there hdistinct]; exact hdistinct.erase _
      · simp [step, act, endBorrowEffect]
        simp [during]

private theorem acts_run {bytes : Nat} (pos : 0 < bytes) {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) {guard : GuardId} (body : List Act) :
    ∀ {σ final : Section} {phase : Phase} {borrows : List BorrowId} {wrote : Bool}
      {events : List Event} {ok : Bool}, Agrees σ phase borrows wrote →
      lowerActs bytes task guard σ body = some (final, events, ok) →
      (ok = true → ∃ phase' borrows' wrote', Agrees final phase' borrows' wrote' ∧
        run (during bytes active p (some guard) [record task guard phase borrows wrote])
          events = some (during bytes active p (some guard)
            [record task guard phase' borrows' wrote'])) ∧
      (ok = false →
        run (during bytes active p (some guard) [record task guard phase borrows wrote])
          events = none) := by
  induction body with
  | nil =>
    intro σ final phase borrows wrote events ok agrees lowered
    cases lowered
    exact ⟨fun _ => ⟨phase, borrows, wrote, agrees, rfl⟩, fun h => nomatch h⟩
  | cons a rest ih =>
    intro σ final phase borrows wrote events ok agrees lowered
    simp only [lowerActs] at lowered
    split at lowered
    · cases lowered
    · rename_i σ' e first
      split at lowered
      · cases lowered
      · rename_i final' more ok' later
        cases lowered
        obtain ⟨good, bad⟩ := act_step pos acts agrees first
        cases here : admits σ a with
        | false => exact ⟨by simp, fun _ => by rw [run_cons, bad here]; rfl⟩
        | true =>
          obtain ⟨phase', borrows', wrote', agrees', stepped⟩ := good here
          have := ih agrees' later
          rw [run_cons, stepped]
          simpa using this

private theorem enter_agrees (n : BorrowId) : Agrees (Section.enter n) .closed [] false :=
  ⟨by simp [Section.enter], fun _ => rfl, rfl, by simp [Section.enter],
    by simp [Section.enter]⟩

/-! ## Between critical sections -/

/-- Identities the lowering will hand out are fresh in the checker's history. -/
structure Ahead (n : Fresh) (p : Past) : Prop where
  guards : ∀ g ∈ p.minted, g < n.guard
  tasks : ∀ t ∈ p.terminal, t < n.task
  positive : 0 < n.task
  root : 0 ∉ p.terminal

/-- One item: it runs exactly when accepted, and returns to an idle mutex. The
task structure is untouched. -/
private theorem item_run {bytes : Nat} (pos : 0 < bytes) {active : List TaskId} {p : Past}
    {task : TaskId} (acts : Acts active p task) {n n' : Fresh} (ahead : Ahead n p)
    {item : Item} {events : List Event} {ok : Bool}
    (lowered : lowerItem bytes task n item = some (n', events, ok)) :
    (n'.task = n.task) ∧
    (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
      run (during bytes active p none []) events = some (during bytes active p' none [])) ∧
    (ok = false → run (during bytes active p none []) events = none) := by
  cases item with
  | bare kind =>
    cases lowered
    refine ⟨rfl, by simp, fun _ => ?_⟩
    rw [run_cons, unguarded_access_to_protected_footprint_is_rejected
      (during_protector pos active p none [])]
    rfl
  | locked body raises =>
    simp only [lowerItem] at lowered
    split at lowered
    · cases lowered
    · rename_i σ inner ok' whole
      cases lowered
      let q : Past := { p with minted := n.guard :: p.minted
                               observed := p.released.map (fun x => (task, x)) ++ p.observed }
      have fresh : n.guard ∉ p.minted := fun h => Nat.lt_irrefl _ (ahead.guards _ h)
      have locked : step (during bytes active p none []) (.lock task 1 n.guard) =
          some (during bytes active q (some n.guard) [record task n.guard .closed [] false]) := by
        have act := acts_act acts bytes none []
        simp [step, canLock, act, during_mutexSat, lockEffect]
        simp [during, fresh, q, record]
      have qacts : Acts active q task := acts
      obtain ⟨good, bad⟩ := acts_run pos qacts body (enter_agrees n.borrow) whole
      refine ⟨rfl, ?_, ?_⟩
      · intro accepted
        obtain ⟨accepted, settled⟩ := Bool.and_eq_true_iff.mp accepted
        obtain ⟨phase, borrows, wrote, agrees, ran⟩ := good accepted
        obtain ⟨closed, empty⟩ := Bool.and_eq_true_iff.mp settled
        have hphase : phase = .closed := by
          have := agrees.phase
          cases hr : σ.region <;> simp_all
        have hborrows : borrows = [] := by
          have := agrees.borrows
          simp_all
        subst hphase hborrows
        refine ⟨{ q with released := task :: q.released }, ⟨?_, ahead.tasks, ahead.positive,
          ahead.root⟩, rfl, rfl, ?_⟩
        · intro g h
          rcases List.mem_cons.mp h with rfl | h
          · exact Nat.lt_succ_self _
          · exact Nat.lt_succ_of_lt (ahead.guards g h)
        · have released : ∀ e, e = .unlock task n.guard ∨ e = .errorExit task n.guard →
              run (during bytes active q (some n.guard) [record task n.guard .closed [] wrote])
                [e] = some (during bytes active { q with released := task :: q.released }
                  none []) := by
            have act := acts_act qacts bytes (some n.guard)
            have sat := during_record bytes active q (some n.guard) task n.guard
            simp only [record] at sat ⊢
            rintro e (rfl | rfl) <;>
              (simp [run, step, canRelease, act, sat, releaseEffect]; simp [during])
          rw [List.cons_append, run_cons, locked, Option.bind_some, run_append, ran,
            Option.bind_some]
          apply released
          cases raises <;> simp
      · intro refused
        rw [List.cons_append, run_cons, locked, Option.bind_some, run_append]
        cases ok' with
        | false => rw [bad rfl]; rfl
        | true =>
          obtain ⟨phase, borrows, wrote, agrees, ran⟩ := good rfl
          rw [ran, Option.bind_some]
          have sat := during_record bytes active q (some n.guard) task n.guard
          have unsettled : canRelease (during bytes active q (some n.guard)
              [record task n.guard phase borrows wrote]) task n.guard = false := by
            have hp := agrees.phase
            have hb := agrees.borrows
            simp only [record] at sat ⊢
            simp only [canRelease, sat, hp, hb]
            cases hr : σ.region <;> cases hl : σ.live <;>
              simp_all [Section.settled]
          cases raises <;> simp [run, step, unsettled]

private theorem lowerItem_task {bytes : Nat} {task : TaskId} {n n' : Fresh} {item : Item}
    {events : List Event} {ok : Bool}
    (lowered : lowerItem bytes task n item = some (n', events, ok)) : n'.task = n.task := by
  cases item with
  | bare kind => cases lowered; rfl
  | locked body raises =>
    simp only [lowerItem] at lowered
    split at lowered <;> cases lowered
    rfl

private theorem lowerItems_task {bytes : Nat} {task : TaskId} (items : List Item) :
    ∀ {n n' : Fresh} {events : List Event} {ok : Bool},
      lowerItems bytes task n items = some (n', events, ok) → n'.task = n.task := by
  induction items with
  | nil => intro n n' events ok lowered; cases lowered; rfl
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
        exact (ih later).trans (lowerItem_task here)

private theorem items_run {bytes : Nat} (pos : 0 < bytes) {active : List TaskId}
    {task : TaskId} (items : List Item) :
    ∀ {p : Past} {n n' : Fresh} {events : List Event} {ok : Bool}, Acts active p task →
      Ahead n p → lowerItems bytes task n items = some (n', events, ok) →
      n'.task = n.task ∧
      (ok = true → ∃ p', Ahead n' p' ∧ p'.terminal = p.terminal ∧ p'.parents = p.parents ∧
        run (during bytes active p none []) events = some (during bytes active p' none [])) ∧
      (ok = false → run (during bytes active p none []) events = none) := by
  induction items with
  | nil =>
    intro p n n' events ok acts ahead lowered
    cases lowered
    exact ⟨rfl, fun _ => ⟨p, ahead, rfl, rfl, rfl⟩, fun h => nomatch h⟩
  | cons item rest ih =>
    intro p n n' events ok acts ahead lowered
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
        obtain ⟨same, good, bad⟩ := item_run pos acts ahead here
        rw [run_append]
        cases ok₁ with
        | false =>
          have : n'.task = n₁.task := by
            exact lowerItems_task rest later
          exact ⟨this.trans same, by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good rfl
          have acts₁ : Acts active p₁ task := ⟨acts.1, terminal ▸ acts.2⟩
          obtain ⟨same', good', bad'⟩ := ih acts₁ ahead₁ later
          rw [ran, Option.bind_some]
          refine ⟨same'.trans same, fun h => ?_, fun h => bad' (by simpa using h)⟩
          obtain ⟨p₂, ahead₂, t₂, q₂, ran₂⟩ := good' (by simpa using h)
          exact ⟨p₂, ahead₂, t₂.trans terminal, q₂.trans parents, ran₂⟩

/-- One entry statement, from and back to the entry running alone. -/
private theorem stmt_run {bytes : Nat} (pos : 0 < bytes) {p : Past} {n n' : Fresh}
    (ahead : Ahead n p) {stmt : Stmt} {events : List Event} {ok : Bool}
    (lowered : lowerStmt bytes n stmt = some (n', events, ok)) :
    (ok = true → ∃ p', Ahead n' p' ∧
      run (during bytes [0] p none []) events = some (during bytes [0] p' none [])) ∧
    (ok = false → run (during bytes [0] p none []) events = none) := by
  cases stmt with
  | own item =>
    obtain ⟨_, good, bad⟩ := item_run pos ⟨List.mem_singleton.mpr rfl, ahead.root⟩ ahead lowered
    exact ⟨fun h => let ⟨p', a, _, _, r⟩ := good h; ⟨p', a, r⟩, bad⟩
  | worker declared body =>
    simp only [lowerStmt] at lowered
    split at lowered
    · cases lowered
    · rename_i n₁ inner ok₁ whole
      cases lowered
      have nonzero : n.task ≠ 0 := Nat.pos_iff_ne_zero.mp ahead.positive
      have unborn : n.task ∉ p.terminal := fun h => Nat.lt_irrefl _ (ahead.tasks _ h)
      let q : Past := { p with parents := (n.task, 0) :: p.parents }
      have spawned : step (during bytes [0] p none []) (.spawn 0 n.task) =
          some (during bytes [n.task, 0] q none []) := by
        simp [step, canSpawn, State.act, during, spawnEffect, ahead.root, nonzero, unborn, q]
      have acts : Acts [n.task, 0] q n.task := ⟨List.mem_cons_self, unborn⟩
      have ahead' : Ahead { n with task := n.task + 1 } q :=
        ⟨ahead.guards, fun t h => Nat.lt_succ_of_lt (ahead.tasks t h), Nat.succ_pos _,
          ahead.root⟩
      obtain ⟨same, good, bad⟩ := items_run pos body acts ahead' whole
      rw [List.cons_append, run_cons, spawned, Option.bind_some, run_append]
      refine ⟨fun h => ?_, fun h => by rw [bad h]; rfl⟩
      obtain ⟨p₁, ahead₁, terminal, parents, ran⟩ := good h
      refine ⟨{ p₁ with terminal := n.task :: p₁.terminal
                        joined := (n.task, 0) :: p₁.joined }, ⟨ahead₁.guards, ?_,
        ahead₁.positive, ?_⟩, ?_⟩
      · intro t h
        rcases List.mem_cons.mp h with rfl | h
        · rw [same]; exact Nat.lt_succ_self _
        · exact ahead₁.tasks t h
      · intro h
        rcases List.mem_cons.mp h with h | h
        · exact nonzero h.symm
        · exact ahead₁.root h
      · have t₁ : p₁.terminal = p.terminal := terminal
        have q₁ : p₁.parents = (n.task, 0) :: p.parents := parents
        rw [ran, Option.bind_some]
        simp [run, step, canJoin, State.act, during, joinEffect, t₁, q₁, ahead.root, unborn]

private theorem stmts_run {bytes : Nat} (pos : 0 < bytes) (body : List Stmt) :
    ∀ {p : Past} {n n' : Fresh} {events : List Event} {ok : Bool}, Ahead n p →
      lowerStmts bytes n body = some (n', events, ok) →
      (ok = true → ∃ p', run (during bytes [0] p none []) events =
        some (during bytes [0] p' none []) ∧ 0 ∉ p'.terminal) ∧
      (ok = false → run (during bytes [0] p none []) events = none) := by
  induction body with
  | nil =>
    intro p n n' events ok ahead lowered
    cases lowered
    exact ⟨fun _ => ⟨p, rfl, ahead.root⟩, fun h => nomatch h⟩
  | cons stmt rest ih =>
    intro p n n' events ok ahead lowered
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
        obtain ⟨good, bad⟩ := stmt_run pos ahead here
        rw [run_append]
        cases ok₁ with
        | false => exact ⟨by simp, fun _ => by rw [bad rfl]; rfl⟩
        | true =>
          obtain ⟨p₁, ahead₁, ran⟩ := good rfl
          rw [ran, Option.bind_some]
          simpa using ih ahead₁ later

/-! ## The whole program -/

private theorem before_runs {bytes : Nat} (pos : 0 < bytes) (before : List AccessKind) :
    run (start bytes) (before.map fun kind => .access 0 (payload bytes) kind none) =
      some (start bytes) := by
  induction before with
  | nil => rfl
  | cons kind rest ih =>
    have stepped : step (start bytes) (.access 0 (payload bytes) kind none) =
        some (start bytes) := by
      cases kind <;>
        simp [step, canAccessUnguarded, State.act, start, State.protectorOf, State.taskShare,
          payload, Footprint.valid, Footprint.contains, fullAccess, pos]
    rw [List.map_cons, run_cons, stepped, Option.bind_some, ih]

private theorem created {bytes : Nat} (pos : 0 < bytes) :
    step (start bytes) (.createMutex 0 1 [payload bytes] 1) =
      some (during bytes [0] ⟨[], [], [], [], [], []⟩ none []) := by
  simp [step, canCreateMutex, createMutexEffect, State.act, State.parkedOver, State.holdsFull,
    start, during, payload, Footprint.valid, pos]

private theorem scope_exit (bytes : Nat) {p : Past} (root : 0 ∉ p.terminal) :
    ∃ final, run (during bytes [0] p none []) [.destroyMutex 0 1, .destroy 0 1] = some final ∧
      Quiescent final := by
  refine ⟨{ terminalTasks := p.terminal, parents := p.parents, joinedBy := p.joined
            destroyedMutexes := [1], mintedMutexes := [1], mintedGuards := p.minted
            holdings := [⟨.task 0, payload bytes, fullAccess⟩], destroyedResources := [1] },
    ?_, ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩⟩
  simp [run, step, canDestroyMutex, destroyMutexEffect, canDestroy, destroyEffect, State.act,
    State.mutexSat, State.mutexOf, during, outstandingOver, root]

private theorem lowered_run {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (out.accepted = true → ∃ final, run (start program.bytes) out.trace = some final ∧
      Quiescent final) ∧
    (out.accepted = false → run (start program.bytes) out.trace = none) := by
  simp only [lower] at lowered
  split at lowered
  · rename_i sized
    split at lowered
    · cases lowered
    · rename_i n events ok body
      cases lowered
      obtain ⟨good, bad⟩ := stmts_run sized.1 program.body
        (p := ⟨[], [], [], [], [], []⟩)
        ⟨by simp, by simp, Nat.one_pos, by simp⟩ body
      rw [List.append_assoc, run_append, before_runs sized.1, Option.bind_some,
        List.cons_append, run_cons, created sized.1, Option.bind_some, run_append]
      constructor
      · intro h
        obtain ⟨p, ran, root⟩ := good h
        rw [ran, Option.bind_some]
        exact scope_exit program.bytes root
      · intro h
        rw [bad h]; rfl
  · cases lowered

/-- **The source-to-trace theorem.** For every program of the fragment, if the
lowering accepts it, the checker model accepts its whole trace and ends with
nothing outstanding. -/
theorem accepted_program_trace_runs {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) :
    ∃ final, run (start program.bytes) trace = some final ∧ Quiescent final :=
  (lowered_run lowered).1 rfl

/-- The converse: the checker model refuses the trace of every program the
fragment's rule refuses, so the rule is exact on lowered programs. -/
theorem refused_program_trace_is_refused {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨false, trace⟩) :
    run (start program.bytes) trace = none :=
  (lowered_run lowered).2 rfl

theorem lowered_trace_runs_exactly_when_accepted {program : Program} {out : Lowered}
    (lowered : lower program = some out) :
    (run (start program.bytes) out.trace).isSome = out.accepted := by
  obtain ⟨accepted, trace⟩ := out
  cases accepted with
  | true =>
    obtain ⟨final, ran, _⟩ := accepted_program_trace_runs lowered
    simp [ran]
  | false => simp [refused_program_trace_is_refused lowered]

/-- An accepted program gets the checked profile's certificate, which retires
exactly its one mutex and its one payload. -/
theorem accepted_program_is_certified {program : Program} {trace : List Event}
    (lowered : lower program = some ⟨true, trace⟩) (declaredShape declaredPredicate : Bool) :
    check (start program.bytes) trace declaredShape declaredPredicate =
      some ⟨.checkedMutexInvariantV1, premises declaredShape declaredPredicate, [1], [1]⟩ := by
  obtain ⟨final, ran, quiet⟩ := accepted_program_trace_runs lowered
  simp [check, ran, quiet.destroyedMutex, quiet.destroyedPayload]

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

private theorem acts_exit {bytes : Nat} {task : TaskId} {guard : GuardId} (body : List Act) :
    ∀ {σ final : Section} {events : List Event} {ok : Bool},
      lowerActs bytes task guard σ body = some (final, events, ok) →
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
        | touch kind => cases kind <;> cases first
        | _ => simp only [lowerAct] at first <;> (try split at first) <;> cases first
      simp [apart, ih later t g]

private theorem item_exit {bytes : Nat} {task t : TaskId} {g : GuardId} {n n' : Fresh}
    {item : Item} {events pre post : List Event} {ok : Bool}
    (lowered : lowerItem bytes task n item = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    t = task ∧ post = [] ∧ item.raises = true := by
  cases item with
  | bare kind =>
    cases lowered
    cases pre with
    | nil => cases here
    | cons a pre => simp at here
  | locked body raises =>
    simp only [lowerItem] at lowered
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

private theorem items_exit {bytes : Nat} {task t : TaskId} {g : GuardId} (items : List Item) :
    ∀ {n n' : Fresh} {events pre post : List Event} {ok : Bool},
      lowerItems bytes task n items = some (n', events, ok) →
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

private theorem stmt_exit {bytes : Nat} {t : TaskId} {g : GuardId} {n n' : Fresh}
    (positive : n.task ≠ 0) {stmt : Stmt} {events pre post : List Event} {ok : Bool}
    (lowered : lowerStmt bytes n stmt = some (n', events, ok))
    (here : events = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ post = [] ∧ stmt.raises = true) ∨ (t ≠ 0 ∧ post = [.join 0 t]) := by
  cases stmt with
  | own item => exact .inl (item_exit lowered here)
  | worker declared body =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    rename_i whole
    rcases split_exit here with ⟨_, inner, tail⟩ | ⟨before, last⟩
    · cases pre with
      | nil => cases inner
      | cons a pre =>
        obtain ⟨same, ended⟩ := items_exit body whole (List.cons.inj inner).2
        subst same ended
        exact .inr ⟨positive, tail⟩
    · cases before <;> simp at last

private theorem stmt_task {bytes : Nat} {n n' : Fresh} {stmt : Stmt} {events : List Event}
    {ok : Bool} (lowered : lowerStmt bytes n stmt = some (n', events, ok))
    (positive : n.task ≠ 0) : n'.task ≠ 0 := by
  cases stmt with
  | own item => rw [lowerItem_task lowered]; exact positive
  | worker declared body =>
    simp only [lowerStmt] at lowered
    split at lowered <;> cases lowered
    rename_i whole
    rw [lowerItems_task body whole]
    exact Nat.succ_ne_zero _

private theorem stmts_exit {bytes : Nat} {t : TaskId} {g : GuardId} (body : List Stmt) :
    ∀ {n n' : Fresh} {events pre post : List Event} {ok : Bool}, n.task ≠ 0 →
      lowerStmts bytes n body = some (n', events, ok) →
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
entry the trace holds scope exit and nothing else; after a worker's, that
worker's join comes next. -/
theorem error_exit_is_followed_by_cleanup_only {program : Program} {out : Lowered}
    (lowered : lower program = some out) {t : TaskId} {g : GuardId} {pre post : List Event}
    (here : out.trace = pre ++ .errorExit t g :: post) :
    (t = 0 ∧ post = [.destroyMutex 0 1, .destroy 0 1]) ∨
      (t ≠ 0 ∧ ∃ rest, post = .join 0 t :: rest) := by
  simp only [lower] at lowered
  split at lowered
  · split at lowered <;> cases lowered
    rename_i body
    rw [List.append_assoc] at here
    rcases split_exit here with ⟨_, inner, _⟩ | ⟨_, inner⟩
    · have : Event.errorExit t g ∈ program.before.map
          (fun kind => Event.access 0 (payload program.bytes) kind none) := by
        rw [inner]; simp
      simp at this
    · rcases split_exit (A := .createMutex 0 1 [payload program.bytes] 1 :: _) inner with
        ⟨_, inner, tail⟩ | ⟨before, last⟩
      · rename_i pre' _ _
        cases pre' with
        | nil => cases inner
        | cons a pre' =>
          rcases stmts_exit program.body Nat.one_ne_zero body (List.cons.inj inner).2 with
            ⟨root, ended⟩ | ⟨child, rest, joined⟩
          · exact .inl ⟨root, by simp [tail, ended]⟩
          · exact .inr ⟨child, _, by rw [tail, joined]; rfl⟩
      · have : Event.errorExit t g ∈ [Event.destroyMutex 0 1, .destroy 0 1] := by
          rw [last]; simp
        simp at this
  · cases lowered

private theorem items_after_raise {bytes : Nat} {task : TaskId} (pre : List Item) {item next : Item}
    {post : List Item} (raised : item.raises = true) :
    ∀ n, lowerItems bytes task n (pre ++ item :: next :: post) = none := by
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

private theorem stmts_with_refused {bytes : Nat} (pre : List Stmt) {tail : List Stmt}
    (refused : ∀ n, lowerStmts bytes n tail = none) :
    ∀ n, lowerStmts bytes n (pre ++ tail) = none := by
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

/-- A statement of the entry after a section of the entry that raises is
refused, whatever surrounds the two. -/
theorem entry_statement_after_a_raise_is_refused (bytes : Nat) (before : List AccessKind)
    (pre post : List Stmt) (acts : List Act) (next : Stmt) :
    lower ⟨bytes, before, pre ++ .own (.locked acts true) :: next :: post⟩ = none := by
  have refused := stmts_with_refused (bytes := bytes) pre
    (tail := .own (.locked acts true) :: next :: post) (fun n => by
      simp only [lowerStmts]; split <;> simp [Stmt.raises, Item.raises])
  simp [lower, refused]

/-- The same inside a worker. -/
theorem worker_statement_after_a_raise_is_refused (bytes : Nat) (before : List AccessKind)
    (front back : List Stmt) (declared : Bool) (pre post : List Item) (acts : List Act)
    (next : Item) :
    lower ⟨bytes, before,
      front ++ .worker declared (pre ++ .locked acts true :: next :: post) :: back⟩ = none := by
  have refused := stmts_with_refused (bytes := bytes) front
    (tail := .worker declared (pre ++ .locked acts true :: next :: post) :: back) (fun n => by
      simp [lowerStmts, lowerStmt, items_after_raise pre (item := .locked acts true) rfl])
  simp [lower, refused]

/-! ## Named programs -/

/-- The write-then-read guard fixture of `compiler/tests/checked_mutex_guards.rs`. -/
theorem guarded_program_lowers_to_the_recorded_trace :
    lower ⟨4, [], [.own (.locked [.openRegion, .touch .write, .closeRegion, .touch .read]
      false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .lock 0 1 1, .openInvariant 0 1,
       .access 0 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 0 1 1,
       .access 0 ⟨1, 0, 4⟩ .read (some 1), .unlock 0 1, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide

/-- A worker's critical section runs as the worker, under a fresh guard. -/
theorem worker_program_lowers_to_its_own_task :
    lower ⟨4, [], [.worker true [.locked [.openRegion, .touch .write, .closeRegion] false],
      .own (.locked [.touch .read] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .lock 1 1 1, .openInvariant 1 1,
       .access 1 ⟨1, 0, 4⟩ .write (some 1), .closeInvariant 1 1 1, .unlock 1 1, .join 0 1,
       .lock 0 1 2, .access 0 ⟨1, 0, 4⟩ .read (some 2), .unlock 0 2, .destroyMutex 0 1,
       .destroy 0 1]⟩ := by
  decide

/-- A raise ends its own task only: the entry goes on after joining a worker
that raised. -/
theorem entry_continues_after_a_worker_raises :
    lower ⟨4, [], [.worker true [.locked [] true], .own (.locked [] false)]⟩ = some ⟨true,
      [.createMutex 0 1 [⟨1, 0, 4⟩] 1, .spawn 0 1, .lock 1 1 1, .errorExit 1 1, .join 0 1,
       .lock 0 1 2, .unlock 0 2, .destroyMutex 0 1, .destroy 0 1]⟩ := by
  decide

/-- One defect each: the trace is stated and refused. -/
theorem defective_programs_are_not_accepted :
    ([[.own (.locked [.touch .write] false)],
      [.own (.locked [.openRegion, .touch .write] false)],
      [.own (.locked [.openRegion, .touch .write] true)],
      [.own (.locked [.openRegion, .openRegion, .closeRegion] false)],
      [.own (.locked [.closeRegion] false)],
      [.own (.locked [.borrow 0] false)],
      [.own (.bare .read)],
      [.worker true [.bare .write]]] : List (List Stmt)).all
      (fun body => (lower ⟨4, [], body⟩).map Lowered.accepted == some false) = true := by
  decide

/-- One defect each: the lowering states no trace. -/
theorem unstatable_programs_are_refused :
    ([[.own (.locked [.closeUnchanged] false)],
      [.own (.locked [.openRegion, .touch .write, .closeUnchanged] false)],
      [.own (.locked [.borrow 0, .drop 0, .borrow 0, .drop 0] false)],
      [.own (.locked [.drop 0] false)],
      [.own (.locked [.borrow 0, .drop 0, .drop 0] false)],
      [.own (.locked [] true), .own (.locked [] false)]] : List (List Stmt)).all
      (fun body => lower ⟨4, [], body⟩ == none) = true ∧
      lower ⟨0, [], []⟩ = none ∧ lower ⟨bytesLimit, [], []⟩ = none := by
  decide

end QCore.SourceMutexTrace
