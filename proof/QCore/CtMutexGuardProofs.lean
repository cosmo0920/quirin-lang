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
import QCore.MutexShareCross

/-!
# CTP-3: Case-bound proofs for the `mutex_guard` route (`CT26`–`CT34`, `CT46`, `CT48`)

Binding route (b): new binding pattern through the checked mutex event list
(`source.mutex.guard.v1` lowered by `qcore_frontend::source_mutex::lower_source_mutex`
onto `CheckedMutexInvariantV1`). Analogous to CT07's ledger binding
(`QCore.Ct07LeaseLedger`), each case's own `case.qr` fixture is lowered through the
real pipeline in `compiler/tests/ct_mutex_guard_proof_leg.rs`, transcribed
total-or-reject into `MutexProgram` below, digest-checked against the Lean-decided
pin (`ct<N>_events_digest`, cross-checked by `compiler/tests/proof_leg_digests.rs`),
and checked against the transcribed `runProgram` decision procedure.

Every general soundness or refusal theorem already lives in
`QCore.Concurrency.MutexInvariant` (and `QCore.MutexShareCross` for CT46); this
module binds each of the 11 case artifacts to those theorems without editing
`MutexInvariant.lean` or weakening any premise.

## Carried premises (constraint 28)

* Faithful source lowering (`source.mutex.guard.v1` → `MutexInvariantProgram`) and
  Rust-to-Lean transcription correspondence remain reviewed premises, not extracted
  theorems.
* `DeclaredFootprintShape` and `InvariantPredicateDeclared` remain premises.
* CT33's lock-rank discipline proves acyclicity of the model's `lockEdges` relation,
  not deadlock freedom (this model has no blocking).
* CT34's native run witnesses bounds and reclamation on its admitted control, not
  mutex protection of the grown region; this module binds the model's W4 refusal
  on `case.qr` and W1–W5 admission on `growth_onto_unprotected.qr`.
* CT46 has no wrapper type and makes no claim about two threads running
  concurrently (the emitted C is serial by construction).
-/

namespace QCore.CtMutexGuardProofs

set_option maxRecDepth 4096

open QCore.Concurrency.MutexInvariant
open QCore.MutexShareCross

/-! ## Program wrapper and execution bridge -/

/-- One event of a lowered `source.mutex.guard.v1` program: either an event of
the base `QCore.Concurrency.MutexInvariant.Event` alphabet, or the opt-in
protection growth `stepGrowProtection` (card `CT34-GROWTH`). -/
inductive ProgramEvent where
  | base (e : Event)
  | growProtection (task : TaskId) (guard : GuardId) (footprint : Footprint)
      (invariant : InvariantId)
  deriving DecidableEq, Repr

/-- The lowered program object transcribed from `MutexInvariantProgram`. -/
structure MutexProgram where
  initialResources : List Footprint
  lockRanks : RankMap
  events : List ProgramEvent
  deriving DecidableEq, Repr

/-- The initial model state for a lowered `source.mutex.guard.v1` module: root
task 0 active, holding `fullAccess` and custody over each declared resource. -/
def initialState (resources : List Footprint) : State :=
  { activeTasks := [0]
    holdings := resources.map (fun f =>
      { custodian := .task 0, footprint := f, share := fullAccess })
    custody := resources.map (fun f => (f.resource, 0)) }

/-- One step of a `MutexProgram`, dispatching to `step`, `stepRanked`, or
`stepGrowProtection` exactly as the Rust checker does. -/
def stepProgram (rs : RankMap) (s : State) : ProgramEvent → Option State
  | .base e =>
      if rs.isEmpty then step s e else (stepRanked rs s e).map Prod.fst
  | .growProtection task guard footprint invariant =>
      stepGrowProtection s task guard footprint invariant

/-- Total-or-reject replay of a `MutexProgram`'s event list. -/
def runProgram (rs : RankMap) (s : State) : List ProgramEvent → Option State
  | [] => some s
  | e :: rest => (stepProgram rs s e).bind (fun next => runProgram rs next rest)

theorem runProgram_append (rs : RankMap) (s : State) (l r : List ProgramEvent) :
    runProgram rs s (l ++ r) = (runProgram rs s l).bind (fun mid => runProgram rs mid r) := by
  induction l generalizing s with
  | nil => rfl
  | cons e rest ih =>
      simp only [List.cons_append, runProgram]
      cases h : stepProgram rs s e with
      | none => rfl
      | some next => exact ih next

theorem runProgram_refused_step {rs : RankMap} {s mid : State}
    {pre post : List ProgramEvent} {bad : ProgramEvent}
    (hpre : runProgram rs s pre = some mid)
    (hbad : stepProgram rs mid bad = none) :
    runProgram rs s (pre ++ bad :: post) = none := by
  rw [runProgram_append, hpre]
  simp [runProgram, hbad]

theorem run_refused_step {s mid : State} {pre post : List Event} {bad : Event}
    (hpre : run s pre = some mid)
    (hbad : step mid bad = none) :
    run s (pre ++ bad :: post) = none := by
  rw [run_append, hpre]
  simp [run, hbad]

theorem runRanked_append (rs : RankMap) (s : State) (l r : List Event) :
    runRanked rs s (l ++ r) =
      (runRanked rs s l).bind (fun p =>
        (runRanked rs p.1 r).map (fun q => (q.1, p.2 ++ q.2))) := by
  induction l generalizing s with
  | nil =>
      simp only [List.nil_append, runRanked, Option.bind_some]
      cases runRanked rs s r <;> rfl
  | cons e rest ih =>
      simp only [List.cons_append, runRanked]
      cases h : stepRanked rs s e with
      | none => rfl
      | some p =>
          cases p with
          | mk next here =>
              simp only [ih next]
              cases runRanked rs next rest with
              | none => rfl
              | some q =>
                  simp only [Option.map_some, Option.bind_some]
                  cases runRanked rs q.1 r with
                  | none => rfl
                  | some u => simp [List.append_assoc]

theorem runRanked_refused_step {rs : RankMap} {s mid : State}
    {edges : List (MutexId × MutexId)} {pre post : List Event} {bad : Event}
    (hpre : runRanked rs s pre = some (mid, edges))
    (hbad : stepRanked rs mid bad = none) :
    runRanked rs s (pre ++ bad :: post) = none := by
  rw [runRanked_append, hpre]
  simp [runRanked, hbad]

/-- Share conservation lifted along an entire admitted `run`. -/
theorem run_preserves_authority :
    ∀ {s final : State} {events : List Event},
      run s events = some final → final.authorityTotal = s.authorityTotal := by
  intro s final events
  induction events generalizing s with
  | nil =>
      intro h
      simp only [run, Option.some.injEq] at h
      exact h ▸ rfl
  | cons e rest ih =>
      intro h
      simp only [run, Option.bind_eq_some_iff] at h
      obtain ⟨mid, hstep, hrest⟩ := h
      have h1 : mid.authorityTotal = s.authorityTotal :=
        parked_authority_is_conserved hstep
      exact (ih hrest).trans h1

/-! ## Digest function (wrapping u64, cross-checked by `proof_leg_digests.rs`) -/

def mixModulus : Nat := 18446744073709551616
def mixSeed : Nat := 1469598103934665603
def mixMul : Nat := 1000003

def mixWord (acc word : Nat) : Nat :=
  (acc * mixMul + word + 1) % mixModulus

def mixWords (acc : Nat) (words : List Nat) : Nat :=
  words.foldl mixWord acc

def encodeFootprint (f : Footprint) : List Nat :=
  [f.resource, f.start, f.stop]

def encodeProgramEvent : ProgramEvent → List Nat
  | .base (.spawn p c) => [1, p, c]
  | .base (.join p c) => [2, p, c]
  | .base (.createMutex t m ps inv) =>
      [3, t, m, inv, ps.length] ++ ps.flatMap encodeFootprint
  | .base (.destroyMutex t m) => [4, t, m]
  | .base (.registerWaiter t m) => [5, t, m]
  | .base (.lock t m g) => [6, t, m, g]
  | .base (.unlock t g) => [7, t, g]
  | .base (.errorExit t g) => [8, t, g]
  | .base (.openInvariant t g) => [9, t, g]
  | .base (.closeInvariant t g inv) => [10, t, g, inv]
  | .base (.closeUnwritten t g) => [11, t, g]
  | .base (.access t f kind g) =>
      [ 12, t, f.resource, f.start, f.stop
      , match kind with | .read => 0 | .write => 1
      , match g with | none => 0 | some gid => gid + 1 ]
  | .base (.borrowUnderGuard t g f b) =>
      [13, t, g, f.resource, f.start, f.stop, b]
  | .base (.endBorrow t b) => [14, t, b]
  | .base (.assertFact t g f fid) =>
      [15, t, g, f.resource, f.start, f.stop, fid]
  | .base (.useFact t fid) => [16, t, fid]
  | .base (.transferCustody s r res via) =>
      [17, s, r, res] ++
        match via with
        | .spawnEdge c => [0, c]
        | .joinEdge c => [1, c]
        | .mutexHandoff m => [2, m]
  | .base (.destroy t res) => [18, t, res]
  | .base (.extendProtection t m f) =>
      [19, t, m, f.resource, f.start, f.stop]
  | .base (.unsupportedConstruct t) => [20, t]
  | .growProtection t g f inv =>
      [21, t, g, f.resource, f.start, f.stop, inv]

def mixProgram (p : MutexProgram) : Nat :=
  let a0 := mixWords mixSeed [100, p.initialResources.length]
  let a1 := p.initialResources.foldl (fun acc f => mixWords acc (encodeFootprint f)) a0
  let a2 := mixWords a1 [200, p.lockRanks.length]
  let a3 := p.lockRanks.foldl (fun acc r => mixWords acc [r.1, r.2]) a2
  let a4 := mixWords a3 [300, p.events.length]
  p.events.foldl (fun acc e => mixWords acc (encodeProgramEvent e)) a4

/-! ## Shared footprints -/

private def fp1 : Footprint := { resource := 1, start := 0, stop := 4 }
private def fp2 : Footprint := { resource := 2, start := 0, stop := 4 }
private def fp3 : Footprint := { resource := 3, start := 0, stop := 4 }

/-! ## CT26 (Accept): Two critical sections use the same mutex for the same payload -/

def ct26Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .openInvariant 0 1
  , .access 0 fp1 .write (some 1)
  , .closeInvariant 0 1 1
  , .unlock 0 1
  , .lock 0 1 2
  , .borrowUnderGuard 0 2 fp1 1
  , .access 0 fp1 .read (some 2)
  , .endBorrow 0 1
  , .unlock 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct26Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct26Events.map ProgramEvent.base }

theorem ct26_events_digest : mixProgram ct26Program = 999107394932924613 := by decide

def ct26Final : State :=
  (run (initialState [fp1]) ct26Events).getD (initialState [fp1])

theorem ct26_run_admitted :
    run (initialState [fp1]) ct26Events = some ct26Final := by decide

theorem ct26_conserves_authority :
    ct26Final.authorityTotal = (initialState [fp1]).authorityTotal :=
  run_preserves_authority ct26_run_admitted

theorem ct26_finishes_quiescent :
    ct26Final.guards = [] ∧ ct26Final.mutexes = [] ∧ ct26Final.destroyedResources = [1] := by
  decide

/-- Control: an unguarded read of `fp1` after mutex 1 is created is refused by
`unguarded_access_to_protected_footprint_is_rejected`. -/
def ct26AfterCreate : State :=
  (run (initialState [fp1]) (ct26Events.take 1)).getD (initialState [fp1])

theorem ct26_unguarded_read_refused :
    step ct26AfterCreate (.access 0 fp1 .read none) = none := by
  have hprot : ct26AfterCreate.protectorOf fp1 = some 1 := by decide
  exact unguarded_access_to_protected_footprint_is_rejected hprot

/-! ## CT27 (Reject): Two different mutex identities allegedly guard the same payload -/

def ct27Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .createMutex 0 2 [fp1] 2
  , .destroyMutex 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct27Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct27Events.map ProgramEvent.base }

theorem ct27_events_digest : mixProgram ct27Program = 2427145948759929792 := by decide

def ct27PreRefusal : State :=
  (run (initialState [fp1]) (ct27Events.take 1)).getD (initialState [fp1])

theorem ct27_prefix_admitted :
    run (initialState [fp1]) (ct27Events.take 1) = some ct27PreRefusal := by decide

theorem ct27_second_mutex_refused :
    step ct27PreRefusal (.createMutex 0 2 [fp1] 2) = none := by
  have hmem : fp1 ∈ [fp1] := List.mem_cons_self
  have hparked : ct27PreRefusal.parkedOver fp1 = true := by decide
  exact footprint_has_at_most_one_protector hmem hparked

theorem ct27_run_refused :
    run (initialState [fp1]) ct27Events = none :=
  run_refused_step ct27_prefix_admitted ct27_second_mutex_refused

/-- Control (`disjoint_payloads.qr`): two mutexes over disjoint footprints run to `some`. -/
def ct27DisjointControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .createMutex 0 2 [fp2] 2
  , .lock 0 1 1
  , .openInvariant 0 1
  , .access 0 fp1 .write (some 1)
  , .closeInvariant 0 1 1
  , .unlock 0 1
  , .lock 0 2 2
  , .openInvariant 0 2
  , .access 0 fp2 .write (some 2)
  , .closeInvariant 0 2 2
  , .unlock 0 2
  , .destroyMutex 0 2
  , .destroyMutex 0 1
  , .destroy 0 2
  , .destroy 0 1 ]

theorem ct27_disjoint_control_admitted :
    (run (initialState [fp1, fp2]) ct27DisjointControlEvents).isSome = true := by decide

/-! ## CT28 (Reject): Guard is moved to a child or unlocked by another thread -/

def ct28Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .spawn 0 1
  , .access 1 fp1 .read (some 1)
  , .join 0 1
  , .unlock 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct28Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct28Events.map ProgramEvent.base }

theorem ct28_events_digest : mixProgram ct28Program = 3408338593977955664 := by decide

def ct28PreRefusal : State :=
  (run (initialState [fp1]) (ct28Events.take 3)).getD (initialState [fp1])

theorem ct28_prefix_admitted :
    run (initialState [fp1]) (ct28Events.take 3) = some ct28PreRefusal := by decide

theorem ct28_child_access_refused :
    step ct28PreRefusal (.access 1 fp1 .read (some 1)) = none := by
  have hlive : ct28PreRefusal.guardOf 1 =
      some { id := 1, mutex := 1, holder := 0, phase := .closed
             borrows := [], facts := [], wroteWhileOpen := false } := by decide
  have hother : (0 : TaskId) ≠ 1 := by decide
  exact (guard_is_not_transferable (f := fp1) (kind := .read) (borrow := 0) (fact := 0)
    (invariant := 0) hlive hother).2.2.2.2.2.1

theorem ct28_run_refused :
    run (initialState [fp1]) ct28Events = none :=
  run_refused_step ct28_prefix_admitted ct28_child_access_refused

/-- Second half of CT28's scenario: unlocking another task's guard is also refused
by `only_holder_can_unlock`. -/
theorem ct28_child_unlock_refused :
    step ct28PreRefusal (.unlock 1 1) = none := by
  have hlive : ct28PreRefusal.guardOf 1 =
      some { id := 1, mutex := 1, holder := 0, phase := .closed
             borrows := [], facts := [], wroteWhileOpen := false } := by decide
  have hother : (0 : TaskId) ≠ 1 := by decide
  exact only_holder_can_unlock hlive hother

/-- Control (`own_acquisition.qr`): child acquires its own guard after spawn. -/
def ct28OwnAcqControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .spawn 0 1
  , .lock 1 1 1
  , .openInvariant 1 1
  , .access 1 fp1 .write (some 1)
  , .closeInvariant 1 1 1
  , .unlock 1 1
  , .join 0 1
  , .lock 0 1 2
  , .access 0 fp1 .read (some 2)
  , .unlock 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct28_own_acquisition_control_admitted :
    (run (initialState [fp1]) ct28OwnAcqControlEvents).isSome = true := by decide

/-! ## CT29 (Reject): Typed error leaves a temporarily broken mutex invariant -/

def ct29Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .openInvariant 0 1
  , .access 0 fp1 .write (some 1)
  , .errorExit 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct29Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct29Events.map ProgramEvent.base }

theorem ct29_events_digest : mixProgram ct29Program = 14093852257028481752 := by decide

def ct29PreRefusal : State :=
  (run (initialState [fp1]) (ct29Events.take 4)).getD (initialState [fp1])

theorem ct29_prefix_admitted :
    run (initialState [fp1]) (ct29Events.take 4) = some ct29PreRefusal := by decide

theorem ct29_error_exit_refused :
    step ct29PreRefusal (.errorExit 0 1) = none := by
  have hlive : ct29PreRefusal.guardOf 1 =
      some { id := 1, mutex := 1, holder := 0, phase := .opened
             borrows := [], facts := [], wroteWhileOpen := true } := by decide
  exact error_exit_requires_closed_invariant hlive rfl

theorem ct29_run_refused :
    run (initialState [fp1]) ct29Events = none :=
  run_refused_step ct29_prefix_admitted ct29_error_exit_refused

/-- Control (`restored.qr`): closing the invariant before the typed error exit admits. -/
def ct29RestoredControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .openInvariant 0 1
  , .access 0 fp1 .write (some 1)
  , .closeInvariant 0 1 1
  , .errorExit 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct29_restored_control_admitted :
    (run (initialState [fp1]) ct29RestoredControlEvents).isSome = true := by decide

/-! ## CT30 (Reject): Guard-derived borrow escapes critical section -/

def ct30Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .borrowUnderGuard 0 1 fp1 1
  , .unlock 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct30Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct30Events.map ProgramEvent.base }

theorem ct30_events_digest : mixProgram ct30Program = 6063228393365410407 := by decide

def ct30PreRefusal : State :=
  (run (initialState [fp1]) (ct30Events.take 3)).getD (initialState [fp1])

theorem ct30_prefix_admitted :
    run (initialState [fp1]) (ct30Events.take 3) = some ct30PreRefusal := by decide

theorem ct30_unlock_with_live_borrow_refused :
    step ct30PreRefusal (.unlock 0 1) = none := by
  have hlive : ct30PreRefusal.guardOf 1 =
      some { id := 1, mutex := 1, holder := 0, phase := .closed
             borrows := [1], facts := [], wroteWhileOpen := false } := by decide
  have hmem : (1 : BorrowId) ∈ ([1] : List BorrowId) := List.mem_cons_self
  exact guard_borrows_die_at_unlock hlive hmem

theorem ct30_run_refused :
    run (initialState [fp1]) ct30Events = none :=
  run_refused_step ct30_prefix_admitted ct30_unlock_with_live_borrow_refused

/-- Control (`released.qr`): ending the borrow before unlock admits. -/
def ct30ReleasedControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .borrowUnderGuard 0 1 fp1 1
  , .access 0 fp1 .read (some 1)
  , .endBorrow 0 1
  , .unlock 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct30_released_control_admitted :
    (run (initialState [fp1]) ct30ReleasedControlEvents).isSome = true := by decide

/-! ## CT31 (Reject): Mutex destroyed with outstanding handle borrower/waiter -/

def ct31Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .spawn 0 1
  , .registerWaiter 1 1
  , .join 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct31Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct31Events.map ProgramEvent.base }

theorem ct31_events_digest : mixProgram ct31Program = 6949562274363697198 := by decide

def ct31PreRefusal : State :=
  (run (initialState [fp1]) (ct31Events.take 4)).getD (initialState [fp1])

theorem ct31_prefix_admitted :
    run (initialState [fp1]) (ct31Events.take 4) = some ct31PreRefusal := by decide

theorem ct31_destroy_with_waiter_refused :
    step ct31PreRefusal (.destroyMutex 0 1) = none := by
  have hlive : ct31PreRefusal.mutexOf 1 =
      some { id := 1, protects := [fp1], invariant := 1, invariants := [1]
             creator := 0, holder := none, waiters := [1]
             releasedBy := [], observed := [] } := by decide
  have hwaiters : ([1] : List TaskId) ≠ [] := by decide
  exact waited_mutex_rejects_destruction hlive hwaiters

theorem ct31_run_refused :
    run (initialState [fp1]) ct31Events = none :=
  run_refused_step ct31_prefix_admitted ct31_destroy_with_waiter_refused

/-- Control (`performed.qr`): child performs the announced lock and unlocks before join. -/
def ct31PerformedControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .spawn 0 1
  , .registerWaiter 1 1
  , .lock 1 1 1
  , .access 1 fp1 .read (some 1)
  , .unlock 1 1
  , .join 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct31_performed_control_admitted :
    (run (initialState [fp1]) ct31PerformedControlEvents).isSome = true := by decide

/-! ## CT32 (Reject): Join while a guard is held -/

def ct32Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .access 0 fp1 .read (some 1)
  , .spawn 0 1
  , .join 0 1
  , .unlock 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct32Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct32Events.map ProgramEvent.base }

theorem ct32_events_digest : mixProgram ct32Program = 4722591694399154071 := by decide

def ct32PreRefusal : State :=
  (run (initialState [fp1]) (ct32Events.take 4)).getD (initialState [fp1])

theorem ct32_prefix_admitted :
    run (initialState [fp1]) (ct32Events.take 4) = some ct32PreRefusal := by decide

theorem ct32_join_while_guard_held_refused :
    step ct32PreRefusal (.join 0 1) = none := by
  let g : GuardRecord :=
    { id := 1, mutex := 1, holder := 0, phase := .closed
      borrows := [], facts := [], wroteWhileOpen := false }
  have hmem : g ∈ ct32PreRefusal.guards := by decide
  exact join_while_holding_a_guard_is_refused hmem rfl

theorem ct32_run_refused :
    run (initialState [fp1]) ct32Events = none :=
  run_refused_step ct32_prefix_admitted ct32_join_while_guard_held_refused

/-- Control (`joined_outside.qr`): child spawned and joined after unlock. -/
def ct32JoinedOutsideControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .access 0 fp1 .read (some 1)
  , .unlock 0 1
  , .spawn 0 1
  , .join 0 1
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct32_joined_outside_control_admitted :
    (run (initialState [fp1]) ct32JoinedOutsideControlEvents).isSome = true := by decide

/-! ## CT33 (Reject): Lock order cycle in optional rank mode -/

def ct33Ranks : RankMap := [(1, 1), (2, 2)]

def ct33Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .createMutex 0 2 [fp2] 2
  , .lock 0 1 1
  , .lock 0 2 2
  , .unlock 0 2
  , .unlock 0 1
  , .lock 0 2 3
  , .lock 0 1 4
  , .unlock 0 4
  , .unlock 0 3
  , .destroyMutex 0 2
  , .destroyMutex 0 1
  , .destroy 0 2
  , .destroy 0 1 ]

def ct33Program : MutexProgram :=
  { initialResources := [fp1, fp2]
    lockRanks := ct33Ranks
    events := ct33Events.map ProgramEvent.base }

theorem ct33_events_digest : mixProgram ct33Program = 7564927226733478397 := by decide

def ct33PrefixResult : State × List (MutexId × MutexId) :=
  (runRanked ct33Ranks (initialState [fp1, fp2]) (ct33Events.take 7)).getD
    (initialState [fp1, fp2], [])

theorem ct33_prefix_admitted :
    runRanked ct33Ranks (initialState [fp1, fp2]) (ct33Events.take 7) =
      some ct33PrefixResult := by decide

theorem ct33_descending_lock_refused :
    stepRanked ct33Ranks ct33PrefixResult.1 (.lock 0 1 4) = none := by
  have hholds : (2 : MutexId) ∈ heldMutexes ct33PrefixResult.1 0 := by decide
  have hflat : rankIncreases ct33Ranks (2, 1) = false := by decide
  have hradm : rankAdmits ct33Ranks ct33PrefixResult.1 0 1 = false :=
    a_non_increasing_acquisition_is_refused ct33Ranks ct33PrefixResult.1 0 1 2 hholds hflat
  simp [stepRanked, hradm]

theorem ct33_run_refused :
    runRanked ct33Ranks (initialState [fp1, fp2]) ct33Events = none :=
  runRanked_refused_step ct33_prefix_admitted ct33_descending_lock_refused

/-- Control (`ascending_nesting.qr`): both sections acquire rank 1 then rank 2;
the run is admitted and its edge relation has no cycle. -/
def ct33AscendingControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .createMutex 0 2 [fp2] 2
  , .lock 0 1 1
  , .lock 0 2 2
  , .unlock 0 2
  , .unlock 0 1
  , .lock 0 1 3
  , .lock 0 2 4
  , .unlock 0 4
  , .unlock 0 3
  , .destroyMutex 0 2
  , .destroyMutex 0 1
  , .destroy 0 2
  , .destroy 0 1 ]

def ct33AscendingResult : State × List (MutexId × MutexId) :=
  (runRanked ct33Ranks (initialState [fp1, fp2]) ct33AscendingControlEvents).getD
    (initialState [fp1, fp2], [])

theorem ct33_ascending_control_admitted :
    runRanked ct33Ranks (initialState [fp1, fp2]) ct33AscendingControlEvents =
      some ct33AscendingResult := by decide

theorem ct33_ascending_control_admits_no_cycle (a : MutexId) (rest : List MutexId)
    (nonempty : rest ≠ []) (walks : isPath ct33AscendingResult.2 (a :: rest) = true) :
    rest.getLast nonempty ≠ a :=
  a_rank_respecting_run_admits_no_cycle ct33Ranks ct33AscendingControlEvents
    (initialState [fp1, fp2]) ct33AscendingResult.1 ct33AscendingResult.2
    ct33_ascending_control_admitted a rest nonempty walks

/-! ## CT34 (Reject): Protected owned graph grows/replaces identities -/

def ct34PrefixEvents : List ProgramEvent :=
  [ .base (.createMutex 0 1 [fp1] 1)
  , .base (.createMutex 0 2 [fp2] 2)
  , .base (.lock 0 1 1)
  , .base (.openInvariant 0 1) ]

def ct34TailEvents : List ProgramEvent :=
  [ .base (.closeInvariant 0 1 3)
  , .base (.unlock 0 1)
  , .base (.destroyMutex 0 2)
  , .base (.destroyMutex 0 1)
  , .base (.destroy 0 3)
  , .base (.destroy 0 2)
  , .base (.destroy 0 1) ]

def ct34Program : MutexProgram :=
  { initialResources := [fp1, fp2, fp3]
    lockRanks := []
    events := ct34PrefixEvents ++ [.growProtection 0 1 fp2 3] ++ ct34TailEvents }

theorem ct34_events_digest : mixProgram ct34Program = 10691955771763149692 := by decide

def ct34PreRefusal : State :=
  (runProgram [] (initialState [fp1, fp2, fp3]) ct34PrefixEvents).getD
    (initialState [fp1, fp2, fp3])

theorem ct34_prefix_admitted :
    runProgram [] (initialState [fp1, fp2, fp3]) ct34PrefixEvents =
      some ct34PreRefusal := by decide

theorem ct34_grow_onto_protected_refused :
    stepGrowProtection ct34PreRefusal 0 1 fp2 3 = none := by
  have htaken : (ct34PreRefusal.protectorOf fp2).isNone = false := by decide
  have hcan : canGrowProtection ct34PreRefusal 0 1 fp2 3 = false :=
    grow_refuses_an_already_protected_interval ct34PreRefusal 0 1 fp2 3 htaken
  exact refused_growth_produces_no_state ct34PreRefusal 0 1 fp2 3 hcan

theorem ct34_run_refused :
    runProgram [] (initialState [fp1, fp2, fp3]) ct34Program.events = none := by
  have hbad : stepProgram [] ct34PreRefusal (.growProtection 0 1 fp2 3) = none :=
    ct34_grow_onto_protected_refused
  have hshape : ct34Program.events =
      ct34PrefixEvents ++ .growProtection 0 1 fp2 3 :: ct34TailEvents := rfl
  rw [hshape]
  exact runProgram_refused_step ct34_prefix_admitted hbad

/-- Control 1 (`growth_onto_unprotected.qr`): growing onto unprotected `fp3` is admitted. -/
theorem ct34_grow_onto_unprotected_control_admitted :
    (runProgram [] (initialState [fp1, fp2, fp3])
      (ct34PrefixEvents ++ [.growProtection 0 1 fp3 3] ++ ct34TailEvents)).isSome = true := by
  decide

/-- Control 2 (`growth_over_own_footprint.qr`): growing onto `fp1` (already protected
by mutex 1 itself) is also refused by `grow_refuses_an_already_protected_interval`. -/
theorem ct34_grow_over_own_footprint_refused :
    stepGrowProtection ct34PreRefusal 0 1 fp1 3 = none := by
  have htaken : (ct34PreRefusal.protectorOf fp1).isNone = false := by decide
  have hcan : canGrowProtection ct34PreRefusal 0 1 fp1 3 = false :=
    grow_refuses_an_already_protected_interval ct34PreRefusal 0 1 fp1 3 htaken
  exact refused_growth_produces_no_state ct34PreRefusal 0 1 fp1 3 hcan

/-! ## CT46 (Accept): Known shared wrapper with non-Sync but Send payload -/

def ct46Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .spawn 0 1
  , .lock 1 1 1
  , .openInvariant 1 1
  , .access 1 fp1 .write (some 1)
  , .closeInvariant 1 1 1
  , .unlock 1 1
  , .join 0 1
  , .lock 0 1 2
  , .access 0 fp1 .read (some 2)
  , .unlock 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct46Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct46Events.map ProgramEvent.base }

theorem ct46_events_digest : mixProgram ct46Program = 1744169200633422751 := by decide

def ct46Final : State :=
  (run (initialState [fp1]) ct46Events).getD (initialState [fp1])

theorem ct46_run_admitted :
    run (initialState [fp1]) ct46Events = some ct46Final := by decide

theorem ct46_conserves_authority :
    ct46Final.authorityTotal = (initialState [fp1]).authorityTotal :=
  run_preserves_authority ct46_run_admitted

/-- Child's write at index 4 holds the mutex protocol, instantiated from
`QCore.MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol`. -/
def ct46BeforeChildWrite : State :=
  (run (initialState [fp1]) (ct46Events.take 4)).getD (initialState [fp1])

theorem ct46_child_write_holds_protocol :
    ∃ guard record, (some 1 : Option GuardId) = some guard ∧
      ct46BeforeChildWrite.guardOf guard = some record ∧
      record.holder = 1 ∧ ct46BeforeChildWrite.protectorOf fp1 = some record.mutex := by
  have hpre : run (initialState [fp1]) (ct46Events.take 4) = some ct46BeforeChildWrite := by decide
  have hprot : ct46BeforeChildWrite.protectorOf fp1 = some 1 := by decide
  have hwhole : run (initialState [fp1])
      (ct46Events.take 4 ++ .access 1 fp1 .write (some 1) :: ct46Events.drop 5) =
      some ct46Final := ct46_run_admitted
  exact everyReachAlongAnAdmittedTraceHoldsTheProtocol hpre hprot hwhole

/-- Creator's read at index 9 holds the mutex protocol, instantiated from
`QCore.MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol`. -/
def ct46BeforeCreatorRead : State :=
  (run (initialState [fp1]) (ct46Events.take 9)).getD (initialState [fp1])

theorem ct46_creator_read_holds_protocol :
    ∃ guard record, (some 2 : Option GuardId) = some guard ∧
      ct46BeforeCreatorRead.guardOf guard = some record ∧
      record.holder = 0 ∧ ct46BeforeCreatorRead.protectorOf fp1 = some record.mutex := by
  have hpre : run (initialState [fp1]) (ct46Events.take 9) = some ct46BeforeCreatorRead := by decide
  have hprot : ct46BeforeCreatorRead.protectorOf fp1 = some 1 := by decide
  have hwhole : run (initialState [fp1])
      (ct46Events.take 9 ++ .access 0 fp1 .read (some 2) :: ct46Events.drop 10) =
      some ct46Final := ct46_run_admitted
  exact everyReachAlongAnAdmittedTraceHoldsTheProtocol hpre hprot hwhole

/-- Control (`unguarded_reach.qr`): child reaching `fp1` without a guard is refused
by `unguarded_access_to_protected_footprint_is_rejected`. -/
def ct46AfterSpawn : State :=
  (run (initialState [fp1]) (ct46Events.take 2)).getD (initialState [fp1])

theorem ct46_unguarded_child_reach_refused :
    step ct46AfterSpawn (.access 1 fp1 .read none) = none := by
  have hprot : ct46AfterSpawn.protectorOf fp1 = some 1 := by decide
  exact unguarded_access_to_protected_footprint_is_rejected hprot

/-! ## CT48 (Reject): Stale heap refinement reused after mutex release/reacquire -/

def ct48Events : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .assertFact 0 1 fp1 2
  , .unlock 0 1
  , .lock 0 1 2
  , .useFact 0 2
  , .unlock 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

def ct48Program : MutexProgram :=
  { initialResources := [fp1]
    lockRanks := []
    events := ct48Events.map ProgramEvent.base }

theorem ct48_events_digest : mixProgram ct48Program = 11750004117811620213 := by decide

def ct48PreRefusal : State :=
  (run (initialState [fp1]) (ct48Events.take 5)).getD (initialState [fp1])

theorem ct48_prefix_admitted :
    run (initialState [fp1]) (ct48Events.take 5) = some ct48PreRefusal := by decide

theorem ct48_stale_fact_refused :
    step ct48PreRefusal (.useFact 0 2) = none := by
  have hno : ∀ g ∈ ct48PreRefusal.guards, ¬ (2 : FactId) ∈ g.facts := by decide
  exact use_fact_requires_a_live_guard hno

theorem ct48_run_refused :
    run (initialState [fp1]) ct48Events = none :=
  run_refused_step ct48_prefix_admitted ct48_stale_fact_refused

/-- Control (`reasserted.qr`): reasserting fact 2 under the second guard admits. -/
def ct48ReassertedControlEvents : List Event :=
  [ .createMutex 0 1 [fp1] 1
  , .lock 0 1 1
  , .assertFact 0 1 fp1 2
  , .unlock 0 1
  , .lock 0 1 2
  , .assertFact 0 2 fp1 2
  , .useFact 0 2
  , .unlock 0 2
  , .destroyMutex 0 1
  , .destroy 0 1 ]

theorem ct48_reasserted_control_admitted :
    (run (initialState [fp1]) ct48ReassertedControlEvents).isSome = true := by decide

end QCore.CtMutexGuardProofs
