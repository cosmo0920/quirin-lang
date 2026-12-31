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

import QCore.TaskTraceWrites
import QCore.ScalarTypes

/-!
# W48-QR-TASK-RECORD-F02 — the F02 alphabet grown by `ObservedOutcome::Record`

Card `W48-QR-TASK-RECORD-CAPTURES` rendered a worker's record result as
`QCORE_TASK_RESULT TASK RECORD N` followed by `N` leaf result lines, and
refused such runs in `reference_trace` (`UnsupportedOutcome`) rather than
flattening them into `N` separate completions of one task. Card
`W48-QR-TASK-RECORD-F02` adds `ObservedOutcome::Record(Vec<ObservedOutcome>)`
to the F02 observable alphabet by CT03's conservativity method.

This module proves:

1. **Wire-format round-trip and single-event collapse.** `renderTrace` renders
   a record completion of `N` leaves as `1 + N` lines (`recordHeader task N`
   followed by `N` leaf lines), and `parseTrace` parses them back into
   **exactly one** `REvent.completed task (.record leaves)` event — never `N`
   separate completions (`render_parse_roundtrip`,
   `record_completion_parses_to_single_event`).
2. **Fail-closed parsing.** Truncated leaf streams (`truncated_record_refused`),
   mismatched task IDs on a leaf line (`mismatched_task_leaf_refused`), and
   nested `RECORD` headers inside a leaf block (`nested_record_leaf_refused`)
   all refuse (`none`).
3. **Conservativity.** The extended F02 relation `rrelate` tracks every owned
   `Buffer` leaf of a `Record` outcome in R4 and R5 (`rbuffersOf`), and on
   every record-free (and fixed-free) trace from the pinned alphabet it agrees
   **exactly** with `QCore.TaskTraceWrites.relate`
   (`record_free_traces_relate_exactly_as_before`).
4. **Non-vacuity.** Concrete runs with scalar records and multi-buffer records
   are admitted, while mutated leaves, unallocated buffer leaves, and premature
   release of a second buffer leaf are refused with the expected violation
   classes.
-/

namespace QCore.TaskRecordF02

open QCore.TaskTraceRelation (Outcome sortNats firstFailure)
open QCore.TaskTraceWrites
open QCore.ScalarTypes (Ty)

/-! ## Extended observable alphabet with `Record` -/

/-- One leaf outcome inside a worker's record result: `i32`, owned `Buffer`,
or a fixed-width scalar. Mirrors the admitted leaves of `ObservedOutcome::Record`. -/
inductive LeafOutcome where
  | i32 (value : Nat)
  | buffer (generation : Nat)
  | fixed (ty : Ty) (value : Int)
  deriving DecidableEq, Repr

/-- The F02 completion outcomes grown by `fixed` and `record`. -/
inductive ROutcome where
  | base (o : Outcome)
  | fixed (ty : Ty) (value : Int)
  | record (leaves : List LeafOutcome)
  deriving DecidableEq, Repr

/-- The F02 observable events with completions carrying `ROutcome`. -/
inductive REvent where
  | allocated (task buffer payload : Nat)
  | allocationFailed (task : Nat)
  | spawned (child worker : Nat)
  | creationFailed (worker : Nat)
  | read (task buffer value : Nat)
  | written (task buffer value : Nat)
  | dropped (task buffer : Nat)
  | loaned (borrower buffer : Nat)
  | returned (borrower buffer : Nat)
  | completed (task : Nat) (outcome : ROutcome)
  | joined (child : Nat)
  deriving DecidableEq, Repr

/-- Embedding of the pinned `Event` alphabet into `REvent`. -/
def embed : Event → REvent
  | .allocated task buffer payload => .allocated task buffer payload
  | .allocationFailed task => .allocationFailed task
  | .spawned child worker => .spawned child worker
  | .creationFailed worker => .creationFailed worker
  | .read task buffer value => .read task buffer value
  | .written task buffer value => .written task buffer value
  | .dropped task buffer => .dropped task buffer
  | .loaned borrower buffer => .loaned borrower buffer
  | .returned borrower buffer => .returned borrower buffer
  | .completed task outcome => .completed task (.base outcome)
  | .joined child => .joined child

theorem embed_injective : Function.Injective embed := by
  intro a b h
  cases a <;> cases b <;> simp only [embed, REvent.allocated.injEq,
    REvent.allocationFailed.injEq, REvent.spawned.injEq, REvent.creationFailed.injEq,
    REvent.read.injEq, REvent.written.injEq, REvent.dropped.injEq, REvent.loaned.injEq,
    REvent.returned.injEq, REvent.completed.injEq, REvent.joined.injEq,
    ROutcome.base.injEq, Event.allocated.injEq, Event.allocationFailed.injEq,
    Event.spawned.injEq, Event.creationFailed.injEq, Event.read.injEq, Event.written.injEq,
    Event.dropped.injEq, Event.loaned.injEq, Event.returned.injEq, Event.completed.injEq,
    Event.joined.injEq, reduceCtorEq] at h ⊢
  all_goals exact h

/-! ## Wire-format rendering and fail-closed parsing -/

/-- A single rendered trace line. `resultLeaf` represents `QCORE_TASK_RESULT TASK <LEAF>`
for a leaf-shaped outcome (`I32`, `BUFFER`, or fixed-width scalar), which is valid
both standalone and inside a `RECORD N` block; `recordHeader` represents
`QCORE_TASK_RESULT TASK RECORD N`; `unitResult` represents `QCORE_TASK_RESULT TASK UNIT`;
`other` represents any non-result `QCORE_*` line; `malformed` represents any
unreadable line. -/
inductive WireLine where
  | allocated (task buffer payload : Nat)
  | allocationFailed (task : Nat)
  | spawned (child worker : Nat)
  | creationFailed (worker : Nat)
  | read (task buffer value : Nat)
  | written (task buffer value : Nat)
  | dropped (task buffer : Nat)
  | loaned (borrower buffer : Nat)
  | returned (borrower buffer : Nat)
  | joined (child : Nat)
  | unitResult (task : Nat)
  | resultLeaf (task : Nat) (leaf : LeafOutcome)
  | recordHeader (task : Nat) (count : Nat)
  | malformed
  deriving DecidableEq, Repr

/-- Render one `REvent` into one or more wire lines. A `record` completion with
`N` leaves renders to `1 + N` lines (`recordHeader task N` followed by `N`
`resultLeaf task` lines). -/
def renderEvent : REvent → List WireLine
  | .allocated task buffer payload => [.allocated task buffer payload]
  | .allocationFailed task => [.allocationFailed task]
  | .spawned child worker => [.spawned child worker]
  | .creationFailed worker => [.creationFailed worker]
  | .read task buffer value => [.read task buffer value]
  | .written task buffer value => [.written task buffer value]
  | .dropped task buffer => [.dropped task buffer]
  | .loaned borrower buffer => [.loaned borrower buffer]
  | .returned borrower buffer => [.returned borrower buffer]
  | .joined child => [.joined child]
  | .completed task (.base .unit) => [.unitResult task]
  | .completed task (.base (.i32 v)) => [.resultLeaf task (.i32 v)]
  | .completed task (.base (.buffer g)) => [.resultLeaf task (.buffer g)]
  | .completed task (.fixed ty v) => [.resultLeaf task (.fixed ty v)]
  | .completed task (.record leaves) =>
      .recordHeader task leaves.length :: leaves.map (.resultLeaf task)

/-- Render a full trace to wire lines. -/
def renderTrace (t : List REvent) : List WireLine :=
  t.flatMap renderEvent

/-- Consume exactly `count` consecutive leaf lines belonging to `task`.
Refuses (`none`) on truncation, mismatched task ID, nested `recordHeader`,
`unitResult`, non-result lines, or `malformed`. -/
def takeLeaves (task : Nat) : Nat → List WireLine → Option (List LeafOutcome × List WireLine)
  | 0, rest => some ([], rest)
  | _ + 1, [] => none
  | n + 1, .resultLeaf t leaf :: rest =>
      if t == task then
        match takeLeaves task n rest with
        | some (leaves, tail) => some (leaf :: leaves, tail)
        | none => none
      else
        none
  | _ + 1, _ :: _ => none

theorem takeLeaves_length_le :
    ∀ (task n : Nat) (lines : List WireLine) (leaves : List LeafOutcome) (tail : List WireLine),
      takeLeaves task n lines = some (leaves, tail) → tail.length ≤ lines.length
  | _, 0, _, _, _, h => by
      simp only [takeLeaves, Option.some.injEq, Prod.mk.injEq] at h
      rcases h with ⟨_, rfl⟩
      exact Nat.le_refl _
  | _, _ + 1, [], _, _, h => by simp [takeLeaves] at h
  | task, n + 1, l :: rest, leaves, tail, h => by
      cases l with
      | resultLeaf t leaf =>
        simp only [takeLeaves] at h
        split at h
        · cases hrec : takeLeaves task n rest with
          | none => simp [hrec] at h
          | some p =>
            simp only [hrec, Option.some.injEq, Prod.mk.injEq] at h
            rcases h with ⟨_, rfl⟩
            have hle := takeLeaves_length_le task n rest p.1 p.2 hrec
            simp only [List.length_cons]
            omega
        · simp at h
      | _ => simp [takeLeaves] at h

/-- Convert a standalone `LeafOutcome` into its `ROutcome`. -/
def leafToOutcome : LeafOutcome → ROutcome
  | .i32 v => .base (.i32 v)
  | .buffer g => .base (.buffer g)
  | .fixed ty v => .fixed ty v

/-- Parse a stream of wire lines into `List REvent`, failing closed (`none`) on
any unreadable line or malformed/truncated/mismatched `RECORD N` block. -/
def parseTrace : List WireLine → Option (List REvent)
  | [] => some []
  | .allocated task buffer payload :: rest =>
      (parseTrace rest).map (.allocated task buffer payload :: ·)
  | .allocationFailed task :: rest =>
      (parseTrace rest).map (.allocationFailed task :: ·)
  | .spawned child worker :: rest =>
      (parseTrace rest).map (.spawned child worker :: ·)
  | .creationFailed worker :: rest =>
      (parseTrace rest).map (.creationFailed worker :: ·)
  | .read task buffer value :: rest =>
      (parseTrace rest).map (.read task buffer value :: ·)
  | .written task buffer value :: rest =>
      (parseTrace rest).map (.written task buffer value :: ·)
  | .dropped task buffer :: rest =>
      (parseTrace rest).map (.dropped task buffer :: ·)
  | .loaned borrower buffer :: rest =>
      (parseTrace rest).map (.loaned borrower buffer :: ·)
  | .returned borrower buffer :: rest =>
      (parseTrace rest).map (.returned borrower buffer :: ·)
  | .joined child :: rest =>
      (parseTrace rest).map (.joined child :: ·)
  | .unitResult task :: rest =>
      (parseTrace rest).map (.completed task (.base .unit) :: ·)
  | .resultLeaf task leaf :: rest =>
      (parseTrace rest).map (.completed task (leafToOutcome leaf) :: ·)
  | .recordHeader task count :: rest =>
      match h : takeLeaves task count rest with
      | some (leaves, tail) =>
          have _ : tail.length < (.recordHeader task count :: rest).length := by
            have := takeLeaves_length_le task count rest leaves tail h
            simp only [List.length_cons]
            omega
          (parseTrace tail).map (.completed task (.record leaves) :: ·)
      | none => none
  | .malformed :: _ => none
termination_by lines => lines.length

theorem takeLeaves_map_append (task : Nat) :
    ∀ (leaves : List LeafOutcome) (tail : List WireLine),
      takeLeaves task leaves.length (leaves.map (.resultLeaf task) ++ tail) = some (leaves, tail)
  | [], tail => rfl
  | leaf :: rest, tail => by
      simp only [List.length_cons, List.map_cons, List.cons_append, takeLeaves, beq_self_eq_true,
        ↓reduceIte, takeLeaves_map_append task rest tail]

/-- **Wire-format round-trip**: rendering any trace (including record outcomes
of any arity `N`) and parsing it back yields the exact original event list. -/
theorem render_parse_roundtrip : ∀ (t : List REvent), parseTrace (renderTrace t) = some t
  | [] => by simp [renderTrace, parseTrace]
  | e :: rest => by
      have ih := render_parse_roundtrip rest
      unfold renderTrace at ih ⊢
      simp only [List.flatMap_cons]
      cases e with
      | completed task o =>
        cases o with
        | base bo =>
          cases bo <;> simp [renderEvent, parseTrace, leafToOutcome, ih]
        | fixed ty v =>
          simp [renderEvent, parseTrace, leafToOutcome, ih]
        | record leaves =>
          simp only [renderEvent, List.cons_append]
          rw [parseTrace]
          split
          · rename_i leaves' tail htake
            rw [takeLeaves_map_append] at htake
            simp only [Option.some.injEq, Prod.mk.injEq] at htake
            rcases htake with ⟨rfl, rfl⟩
            simp [ih]
          · rename_i htake
            rw [takeLeaves_map_append] at htake
            cases htake
      | _ => simp [renderEvent, parseTrace, ih]

/-- **Single-event collapse**: a record completion with `N` leaves renders to
`1 + N` wire lines and parses to **exactly one** `REvent.completed` event
(never `N` separate completions). -/
theorem record_completion_parses_to_single_event (task : Nat) (leaves : List LeafOutcome) :
    (renderEvent (.completed task (.record leaves))).length = 1 + leaves.length ∧
    parseTrace (renderEvent (.completed task (.record leaves))) =
      some [.completed task (.record leaves)] := by
  constructor
  · simp [renderEvent, Nat.add_comm]
  · have h := render_parse_roundtrip [.completed task (.record leaves)]
    simpa [renderTrace] using h

/-- **Fail-closed on truncation**: fewer than `count` leaf lines after
`recordHeader task count` refuses (`none`). -/
theorem takeLeaves_truncated (task : Nat) :
    ∀ (count : Nat) (leaves : List LeafOutcome),
      leaves.length < count →
      takeLeaves task count (leaves.map (.resultLeaf task)) = none
  | 0, _, hlt => by omega
  | _ + 1, [], _ => rfl
  | n + 1, _ :: rest, hlt => by
      simp only [List.map_cons, takeLeaves, beq_self_eq_true, ↓reduceIte]
      have hsub : rest.length < n := by simp only [List.length_cons] at hlt; omega
      rw [takeLeaves_truncated task n rest hsub]

theorem truncated_record_refused (task count : Nat) (leaves : List LeafOutcome)
    (hlt : leaves.length < count) :
    parseTrace (.recordHeader task count :: leaves.map (.resultLeaf task)) = none := by
  rw [parseTrace]
  split
  · rename_i _ _ htake
    rw [takeLeaves_truncated task count leaves hlt] at htake
    cases htake
  · rfl

/-- **Fail-closed on mismatched task ID**: a leaf line bearing `other ≠ task`
inside a `recordHeader task` block refuses (`none`). -/
theorem takeLeaves_mismatched_task (task other : Nat) (hne : other ≠ task)
    (leaf : LeafOutcome) (suffix : List WireLine) :
    ∀ (prefixLeaves : List LeafOutcome) (k : Nat),
      takeLeaves task (prefixLeaves.length + 1 + k)
        (prefixLeaves.map (.resultLeaf task) ++ .resultLeaf other leaf :: suffix) = none
  | [], k => by
      have hbeq : (other == task) = false := beq_false_of_ne hne
      have hlen : ([] : List LeafOutcome).length + 1 + k = k + 1 := by simp [Nat.add_comm]
      rw [hlen]
      simp [takeLeaves, hbeq]
  | _ :: rest, k => by
      have hlen : (rest.length + 1) + 1 + k = (rest.length + 1 + k) + 1 := by omega
      rw [List.length_cons, hlen, List.map_cons, List.cons_append]
      simp only [takeLeaves, beq_self_eq_true, ↓reduceIte]
      rw [takeLeaves_mismatched_task task other hne leaf suffix rest k]

theorem mismatched_task_leaf_refused (task other : Nat) (hne : other ≠ task)
    (prefixLeaves : List LeafOutcome) (k : Nat) (leaf : LeafOutcome) (suffix : List WireLine) :
    parseTrace (.recordHeader task (prefixLeaves.length + 1 + k) ::
      (prefixLeaves.map (.resultLeaf task) ++ .resultLeaf other leaf :: suffix)) = none := by
  rw [parseTrace]
  split
  · rename_i _ _ htake
    rw [takeLeaves_mismatched_task task other hne leaf suffix prefixLeaves k] at htake
    cases htake
  · rfl

/-- **Fail-closed on nested `RECORD`**: a `recordHeader` appearing where a leaf
line is expected refuses (`none`). -/
theorem nested_record_leaf_refused (task k nestedCount : Nat) (rest : List WireLine) :
    parseTrace (.recordHeader task (k + 1) :: .recordHeader task nestedCount :: rest) = none := by
  simp [parseTrace, takeLeaves]

/-! ## Extended F02 relation with multi-buffer record tracking -/

def ractorOf : REvent → Option Nat
  | .allocated task _ _ | .allocationFailed task | .read task _ _ | .written task _ _
  | .dropped task _ | .completed task _ => some task
  | .spawned _ _ | .joined _ | .loaned _ _ | .returned _ _ => some 0
  | .creationFailed _ => none

/-- Every `Buffer` generation mentioned by an `ROutcome`, in leaf order. -/
def outcomeBuffers : ROutcome → List Nat
  | .base (.buffer g) => [g]
  | .record leaves => leaves.filterMap fun
      | .buffer g => some g
      | _ => none
  | _ => []

/-- Every `Buffer` generation mentioned by an `REvent`. -/
def rbuffersOf : REvent → List Nat
  | .allocated _ buffer _ | .read _ buffer _ | .written _ buffer _
  | .dropped _ buffer | .loaned _ buffer | .returned _ buffer => [buffer]
  | .completed _ o => outcomeBuffers o
  | _ => []

def rsubjectOf : REvent → Option Nat
  | .spawned child _ | .joined child => some child
  | .loaned borrower _ | .returned borrower _ => some borrower
  | .allocated task _ _ | .allocationFailed task | .read task _ _ | .written task _ _
  | .dropped task _ | .completed task _ => if task == 0 then none else some task
  | .creationFailed _ => none

def rpositionsFrom (index : Nat) (p : REvent → Bool) : List REvent → List Nat
  | [] => []
  | e :: rest =>
      if p e then index :: rpositionsFrom (index + 1) p rest
      else rpositionsFrom (index + 1) p rest

def rpositions (t : List REvent) (p : REvent → Bool) : List Nat :=
  rpositionsFrom 0 p t

def risAllocationOf (buffer : Nat) : REvent → Bool
  | .allocated _ b _ => b == buffer
  | _ => false

def risReleaseOf (buffer : Nat) : REvent → Bool
  | .dropped _ b => b == buffer
  | _ => false

def risWriteOf (buffer : Nat) : REvent → Bool
  | .written _ b _ => b == buffer
  | _ => false

def risCreationOf (child : Nat) : REvent → Bool
  | .spawned c _ => c == child
  | _ => false

def risJoinOf (child : Nat) : REvent → Bool
  | .joined c => c == child
  | _ => false

def risCompletionOf (child : Nat) : REvent → Bool
  | .completed task _ => task == child
  | _ => false

def risReturn : REvent → Bool
  | .returned _ _ => true
  | _ => false

def risReadBy (borrower buffer : Nat) : REvent → Bool
  | .read task b _ => task == borrower && b == buffer
  | _ => false

def risLoanEventOf (borrower buffer : Nat) : REvent → Bool
  | .loaned br b => br == borrower && b == buffer
  | _ => false

def risReturnEventOf (borrower buffer : Nat) : REvent → Bool
  | .returned br b => br == borrower && b == buffer
  | _ => false

def rmentions (buffer : Nat) (e : REvent) : Bool :=
  (rbuffersOf e).contains buffer

def risAbout (child : Nat) (e : REvent) : Bool :=
  rsubjectOf e == some child

def rpayloadOf (t : List REvent) (buffer : Nat) : Option Nat :=
  match t.filter (risAllocationOf buffer) with
  | .allocated _ _ payload :: _ => some payload
  | _ => none

def restablishedReads (buffer : Nat) (current : Option Nat) : List REvent → Bool
  | [] => true
  | .allocated _ b payload :: rest =>
      if b == buffer then restablishedReads buffer (some payload) rest
      else restablishedReads buffer current rest
  | .written _ b value :: rest =>
      if b == buffer then restablishedReads buffer (some value) rest
      else restablishedReads buffer current rest
  | .read _ b value :: rest =>
      if b == buffer then
        (current == some value) && restablishedReads buffer current rest
      else restablishedReads buffer current rest
  | _ :: rest => restablishedReads buffer current rest

def rbuffers (t : List REvent) : List Nat :=
  sortNats (t.flatMap rbuffersOf)

def rchildren (t : List REvent) : List Nat :=
  sortNats (t.filterMap rsubjectOf)

def rduplicateAllocationFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b => (rpositions t (risAllocationOf b)).length > 1

def runallocatedUseFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b => (rpositions t (risAllocationOf b)).isEmpty

def rallocationOrderFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b =>
    match (rpositions t (risAllocationOf b)).head? with
    | some a => (rpositions t (rmentions b)).any (· < a)
    | none => false

def rpayloadFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b =>
    if t.any (risWriteOf b) then !restablishedReads b none t
    else
      match rpayloadOf t b with
      | some payload => t.any fun
          | .read _ c v => c == b && v != payload
          | _ => false
      | none => false

def rduplicateReleaseFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b => (rpositions t (risReleaseOf b)).length > 1

def rreleaseOrderFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b =>
    match (rpositions t (risReleaseOf b)).head? with
    | some r => (rpositions t (rmentions b)).any (· > r)
    | none => false

def runreleasedBufferFlag (t : List REvent) : Bool :=
  (rbuffers t).any fun b =>
    !(rpositions t (risAllocationOf b)).isEmpty && (rpositions t (risReleaseOf b)).isEmpty

def rduplicateCreationFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c => (rpositions t (risCreationOf c)).length > 1

def runknownChildFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c => (rpositions t (risCreationOf c)).isEmpty

def rcreationOrderFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c =>
    match (rpositions t (risCreationOf c)).head? with
    | some cr => (rpositions t (risAbout c)).any (· < cr)
    | none => false

def rduplicateJoinFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c => (rpositions t (risJoinOf c)).length > 1

def runjoinedChildFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c =>
    !(rpositions t (risCreationOf c)).isEmpty && (rpositions t (risJoinOf c)).isEmpty

def rcompletionOrderFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c =>
    match (rpositions t (risJoinOf c)).head? with
    | some j =>
        let cs := rpositions t (risCompletionOf c)
        cs.length != 1 || cs.headD 0 > j
    | none => false

def ractivityAfterJoinFlag (t : List REvent) : Bool :=
  (rchildren t).any fun c =>
    match (rpositions t (risJoinOf c)).head? with
    | some j => (rpositions t (fun e => risAbout c e && !risReturn e)).any (· > j)
    | none => false

def rloanFlag (t : List REvent) : Bool :=
  t.any fun
    | .loaned borrower buffer =>
        let loan := (rpositions t (risLoanEventOf borrower buffer)).headD 0
        let earlyRead := (rpositions t (risReadBy borrower buffer)).any (· < loan)
        let badReturn := match (rpositions t (risJoinOf borrower)).head? with
          | some j =>
              let rs := rpositions t (risReturnEventOf borrower buffer)
              rs.length != 1 || rs.headD 0 < j
          | none => false
        earlyRead || badReturn
    | _ => false

def rrootResultFlag (t : List REvent) : Bool :=
  (rpositions t fun
    | .completed task _ => task == 0
    | _ => false).length != 1
  || (rpositions t fun
    | .completed task _ => task == 0
    | _ => false).headD 0 + 1 != t.length

def rorderChecks (t : List REvent) : List (Nat × Bool) :=
  [ (5, rduplicateAllocationFlag t), (6, runallocatedUseFlag t),
    (7, rallocationOrderFlag t), (8, rpayloadFlag t),
    (9, rduplicateReleaseFlag t), (10, rreleaseOrderFlag t),
    (11, runreleasedBufferFlag t), (12, rduplicateCreationFlag t),
    (13, runknownChildFlag t), (14, rcreationOrderFlag t),
    (15, rduplicateJoinFlag t), (16, runjoinedChildFlag t),
    (17, rcompletionOrderFlag t), (18, ractivityAfterJoinFlag t),
    (19, rloanFlag t), (20, rrootResultFlag t) ]

def rcheckOrder (t : List REvent) : Nat := firstFailure (rorderChecks t)

def runattributable (t : List REvent) : Bool :=
  t.any fun e => (ractorOf e).isNone

def rhasDuplicate : List REvent → Bool
  | [] => false
  | e :: rest => rest.contains e || rhasDuplicate rest

def rprojection (t : List REvent) (actor : Nat) : List REvent :=
  t.filter fun e => ractorOf e == some actor

def rrelate (reference observed : List REvent) : Nat :=
  if runattributable observed then 1
  else if rhasDuplicate observed then 2
  else if observed.length != reference.length
      || observed.any (fun e => !reference.contains e) then 3
  else if (sortNats (reference.filterMap ractorOf)).any (fun a =>
      rprojection observed a != rprojection reference a) then 4
  else rcheckOrder observed

/-! ## Conservativity: record-free traces relate identically to `TaskTraceWrites.relate` -/

section Conservativity

theorem ractorOf_embed (e : Event) : ractorOf (embed e) = actorOf e := by
  cases e <;> rfl

theorem rsubjectOf_embed (e : Event) : rsubjectOf (embed e) = subjectOf e := by
  cases e <;> rfl

theorem rbuffersOf_embed (e : Event) :
    rbuffersOf (embed e) = (bufferOf e).toList := by
  cases e with
  | completed _ o => cases o <;> rfl
  | _ => rfl

theorem flatMap_rbuffersOf_embed :
    ∀ t : List Event, (t.map embed).flatMap rbuffersOf = t.filterMap bufferOf
  | [] => rfl
  | e :: rest => by
      simp only [List.map_cons, List.flatMap_cons, List.filterMap_cons, rbuffersOf_embed]
      cases h : bufferOf e <;> simp [flatMap_rbuffersOf_embed rest]

theorem rbuffers_embed (t : List Event) :
    rbuffers (t.map embed) = sortNats (t.filterMap bufferOf) := by
  unfold rbuffers
  rw [flatMap_rbuffersOf_embed]

theorem rchildren_embed (t : List Event) :
    rchildren (t.map embed) = sortNats (t.filterMap subjectOf) := by
  unfold rchildren
  congr 1
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.filterMap_cons, rsubjectOf_embed, ih]

theorem rpositionsFrom_embed {p : REvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ (t : List Event) (k : Nat), rpositionsFrom k p (t.map embed) = positionsFrom k q t
  | [], _ => rfl
  | e :: rest, k => by
      simp only [List.map_cons, rpositionsFrom, positionsFrom, h e, rpositionsFrom_embed h rest]

theorem rpositions_embed {p : REvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) (t : List Event) :
    rpositions (t.map embed) p = positions t q :=
  rpositionsFrom_embed h t 0

theorem any_map_embed {p : REvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List Event, (t.map embed).any p = t.any q
  | [] => rfl
  | e :: rest => by simp [List.any_cons, h e, any_map_embed h rest]

theorem any_congr_bool {α} {p q : α → Bool} :
    ∀ {l : List α}, (∀ x ∈ l, p x = q x) → l.any p = l.any q
  | [], _ => rfl
  | a :: rest, h => by
      have ha := h a (List.mem_cons_self ..)
      have hr := any_congr_bool fun x hx => h x (List.mem_cons_of_mem a hx)
      simp [List.any_cons, ha, hr]

theorem rmentions_embed (b : Nat) (e : Event) :
    rmentions b (embed e) = mentions b e := by
  unfold rmentions mentions
  rw [rbuffersOf_embed]
  cases bufferOf e with
  | none => rfl
  | some g =>
      simp only [Option.toList, List.contains_cons, List.contains_nil, Bool.or_false]
      by_cases h : g = b
      · subst h; simp
      · have h1 : (b == g) = false := beq_false_of_ne (Ne.symm h)
        have h2 : (g == b) = false := beq_false_of_ne h
        simp [h1, h2]

theorem rpayloadOf_embed (t : List Event) (b : Nat) :
    rpayloadOf (t.map embed) b = payloadOf t b := by
  unfold rpayloadOf payloadOf
  have hf : (t.map embed).filter (risAllocationOf b) = (t.filter (isAllocationOf b)).map embed := by
    induction t with
    | nil => rfl
    | cons e rest ih =>
      have hpred : risAllocationOf b (embed e) = isAllocationOf b e := by cases e <;> rfl
      cases hq : isAllocationOf b e <;> simp [hpred, hq, ih]
  rw [hf]
  cases t.filter (isAllocationOf b) with
  | nil => rfl
  | cons e _ => cases e <;> rfl

theorem restablishedReads_embed (b : Nat) :
    ∀ (t : List Event) (cur : Option Nat),
      restablishedReads b cur (t.map embed) = establishedReads b cur t
  | [], _ => rfl
  | e :: rest, cur => by
      cases e <;> simp only [List.map_cons, embed, restablishedReads, establishedReads,
        restablishedReads_embed b rest]

theorem risAllocationOf_embed (b : Nat) (e : Event) :
    risAllocationOf b (embed e) = isAllocationOf b e := by cases e <;> rfl
theorem risReleaseOf_embed (b : Nat) (e : Event) :
    risReleaseOf b (embed e) = isReleaseOf b e := by cases e <;> rfl
theorem risWriteOf_embed (b : Nat) (e : Event) :
    risWriteOf b (embed e) = isWriteOf b e := by cases e <;> rfl
theorem risCreationOf_embed (c : Nat) (e : Event) :
    risCreationOf c (embed e) = isCreationOf c e := by cases e <;> rfl
theorem risJoinOf_embed (c : Nat) (e : Event) :
    risJoinOf c (embed e) = isJoinOf c e := by cases e <;> rfl
theorem risCompletionOf_embed (c : Nat) (e : Event) :
    risCompletionOf c (embed e) = isCompletionOf c e := by cases e <;> rfl
theorem risReturn_embed (e : Event) :
    risReturn (embed e) = isReturn e := by cases e <;> rfl
theorem risReadBy_embed (br b : Nat) (e : Event) :
    risReadBy br b (embed e) = isReadBy br b e := by cases e <;> rfl
theorem risLoanEventOf_embed (br b : Nat) (e : Event) :
    risLoanEventOf br b (embed e) = isLoanEventOf br b e := by cases e <;> rfl
theorem risReturnEventOf_embed (br b : Nat) (e : Event) :
    risReturnEventOf br b (embed e) = isReturnEventOf br b e := by cases e <;> rfl
theorem risAbout_embed (c : Nat) (e : Event) :
    risAbout c (embed e) = isAbout c e := by unfold risAbout isAbout; rw [rsubjectOf_embed]

theorem rcheckOrder_embed (t : List Event) :
    rcheckOrder (t.map embed) = checkOrder t := by
  unfold rcheckOrder checkOrder rorderChecks orderChecks
  have h1 : rduplicateAllocationFlag (t.map embed) = duplicateAllocationFlag t := by
    unfold rduplicateAllocationFlag duplicateAllocationFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by rw [rpositions_embed (risAllocationOf_embed b)]
  have h2 : runallocatedUseFlag (t.map embed) = unallocatedUseFlag t := by
    unfold runallocatedUseFlag unallocatedUseFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by rw [rpositions_embed (risAllocationOf_embed b)]
  have h3 : rallocationOrderFlag (t.map embed) = allocationOrderFlag t := by
    unfold rallocationOrderFlag allocationOrderFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by
      rw [rpositions_embed (risAllocationOf_embed b), rpositions_embed (rmentions_embed b)]
      rfl
  have h4 : rpayloadFlag (t.map embed) = payloadFlag t := by
    unfold rpayloadFlag payloadFlag
    rw [rbuffers_embed]
    refine any_congr_bool fun b _ => ?_
    rw [any_map_embed (risWriteOf_embed b), restablishedReads_embed, rpayloadOf_embed]
    by_cases hw : t.any (isWriteOf b) = true
    · simp [hw]
    · simp only [hw, Bool.false_eq_true, ↓reduceIte]
      cases payloadOf t b with
      | none => rfl
      | some p =>
          exact any_map_embed
            (p := fun e => match e with | .read _ c v => c == b && v != p | _ => false)
            (q := fun e => match e with | .read _ c v => c == b && v != p | _ => false)
            (fun e => by cases e <;> rfl) t
  have h5 : rduplicateReleaseFlag (t.map embed) = duplicateReleaseFlag t := by
    unfold rduplicateReleaseFlag duplicateReleaseFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by rw [rpositions_embed (risReleaseOf_embed b)]
  have h6 : rreleaseOrderFlag (t.map embed) = releaseOrderFlag t := by
    unfold rreleaseOrderFlag releaseOrderFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by
      rw [rpositions_embed (risReleaseOf_embed b), rpositions_embed (rmentions_embed b)]
      rfl
  have h7 : runreleasedBufferFlag (t.map embed) = unreleasedBufferFlag t := by
    unfold runreleasedBufferFlag unreleasedBufferFlag
    rw [rbuffers_embed]
    exact any_congr_bool fun b _ => by
      rw [rpositions_embed (risAllocationOf_embed b), rpositions_embed (risReleaseOf_embed b)]
  have h8 : rduplicateCreationFlag (t.map embed) = duplicateCreationFlag t := by
    unfold rduplicateCreationFlag duplicateCreationFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by rw [rpositions_embed (risCreationOf_embed c)]
  have h9 : runknownChildFlag (t.map embed) = unknownChildFlag t := by
    unfold runknownChildFlag unknownChildFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by rw [rpositions_embed (risCreationOf_embed c)]
  have h10 : rcreationOrderFlag (t.map embed) = creationOrderFlag t := by
    unfold rcreationOrderFlag creationOrderFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by
      rw [rpositions_embed (risCreationOf_embed c), rpositions_embed (risAbout_embed c)]
      rfl
  have h11 : rduplicateJoinFlag (t.map embed) = duplicateJoinFlag t := by
    unfold rduplicateJoinFlag duplicateJoinFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by rw [rpositions_embed (risJoinOf_embed c)]
  have h12 : runjoinedChildFlag (t.map embed) = unjoinedChildFlag t := by
    unfold runjoinedChildFlag unjoinedChildFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by
      rw [rpositions_embed (risCreationOf_embed c), rpositions_embed (risJoinOf_embed c)]
  have h13 : rcompletionOrderFlag (t.map embed) = completionOrderFlag t := by
    unfold rcompletionOrderFlag completionOrderFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by
      rw [rpositions_embed (risJoinOf_embed c), rpositions_embed (risCompletionOf_embed c)]
      rfl
  have h14 : ractivityAfterJoinFlag (t.map embed) = activityAfterJoinFlag t := by
    unfold ractivityAfterJoinFlag activityAfterJoinFlag
    rw [rchildren_embed]
    exact any_congr_bool fun c _ => by
      rw [rpositions_embed (risJoinOf_embed c),
        rpositions_embed (p := fun e => risAbout c e && !risReturn e)
          (q := fun e => isAbout c e && !isReturn e)
          (fun e => by rw [risAbout_embed, risReturn_embed])]
      rfl
  have h15 : rloanFlag (t.map embed) = loanFlag t := by
    unfold rloanFlag loanFlag
    refine any_map_embed (fun e => ?_) t
    cases e with
    | loaned br b =>
      simp only [embed,
        rpositions_embed (risLoanEventOf_embed br b) t,
        rpositions_embed (risReadBy_embed br b) t,
        rpositions_embed (risReturnEventOf_embed br b) t,
        rpositions_embed (risJoinOf_embed br) t]
      rfl
    | _ => rfl
  have h16 : rrootResultFlag (t.map embed) = rootResultFlag t := by
    unfold rrootResultFlag rootResultFlag
    rw [rpositions_embed (p := fun e => match e with | .completed task _ => task == 0 | _ => false)
      (q := fun e => match e with | .completed task _ => task == 0 | _ => false)
      (fun e => by cases e <;> rfl), List.length_map]
    rfl
  rw [h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15, h16]

theorem contains_embed (l : List Event) (a : Event) :
    (l.map embed).contains (embed a) = l.contains a := by
  apply Bool.eq_iff_iff.mpr
  simp only [List.contains_iff_mem, List.mem_map]
  constructor
  · rintro ⟨x, hx, hxa⟩
    exact embed_injective hxa ▸ hx
  · intro ha
    exact ⟨a, ha, rfl⟩

theorem rhasDuplicate_embed : ∀ t : List Event, rhasDuplicate (t.map embed) = hasDuplicate t
  | [] => rfl
  | e :: rest => by
      simp only [List.map_cons, rhasDuplicate, hasDuplicate, contains_embed,
        rhasDuplicate_embed rest]

theorem map_embed_eq_iff : ∀ {a b : List Event}, a.map embed = b.map embed ↔ a = b
  | [], [] => by simp
  | [], _ :: _ => by simp
  | _ :: _, [] => by simp
  | x :: xs, y :: ys => by
      simp only [List.map_cons, List.cons.injEq]
      constructor
      · rintro ⟨hxy, hrest⟩
        exact ⟨embed_injective hxy, map_embed_eq_iff.mp hrest⟩
      · rintro ⟨rfl, rfl⟩
        exact ⟨rfl, rfl⟩

theorem rprojection_embed (t : List Event) (a : Nat) :
    rprojection (t.map embed) a = (projection t a).map embed := by
  unfold rprojection projection
  induction t with
  | nil => rfl
  | cons e rest ih =>
      simp only [List.map_cons, List.filter_cons, ractorOf_embed]
      cases h : (actorOf e == some a) <;> simp [ih]

theorem filterMap_ractorOf_embed :
    ∀ t : List Event, (t.map embed).filterMap ractorOf = t.filterMap actorOf
  | [] => rfl
  | e :: rest => by
      simp [List.map_cons, List.filterMap_cons, ractorOf_embed, filterMap_ractorOf_embed rest]

/-- **Conservativity**: on every record-free trace from the pinned alphabet,
`rrelate` agrees identically with `QCore.TaskTraceWrites.relate`. -/
theorem record_free_traces_relate_exactly_as_before (reference observed : List Event) :
    rrelate (reference.map embed) (observed.map embed) = relate reference observed := by
  have hunattr : runattributable (observed.map embed) = unattributable observed :=
    any_map_embed (fun e => by rw [ractorOf_embed]) observed
  have hmissing : (observed.map embed).any (fun e => !(reference.map embed).contains e) =
      observed.any (fun e => !reference.contains e) :=
    any_map_embed (fun e => by rw [contains_embed]) observed
  have hactors : (reference.map embed).filterMap ractorOf = reference.filterMap actorOf :=
    filterMap_ractorOf_embed reference
  have hproj :
      (sortNats (reference.filterMap actorOf)).any (fun a =>
        rprojection (observed.map embed) a != rprojection (reference.map embed) a)
      = (sortNats (reference.filterMap actorOf)).any (fun a =>
        projection observed a != projection reference a) :=
    any_congr_bool fun a _ => by
      rw [rprojection_embed, rprojection_embed]
      have hsame : ((projection observed a).map embed == (projection reference a).map embed)
          = (projection observed a == projection reference a) := by
        apply Bool.eq_iff_iff.mpr
        simp only [beq_iff_eq]
        exact map_embed_eq_iff
      simp only [bne, hsame]
  unfold rrelate relate
  rw [hunattr, rhasDuplicate_embed, List.length_map, List.length_map, hmissing, hactors,
    hproj, rcheckOrder_embed]

end Conservativity

/-! ## Non-vacuity, both directions -/

def scalarRecordRun : List REvent :=
  [ .spawned 1 0
  , .completed 1 (.record [.fixed .i64 40, .fixed .u8 1])
  , .joined 1
  , .completed 0 (.base (.i32 0)) ]

def multiBufferRecordRun : List REvent :=
  [ .allocated 0 1 10
  , .allocated 0 2 20
  , .spawned 1 0
  , .completed 1 (.record [.buffer 2, .buffer 1])
  , .joined 1
  , .dropped 0 1
  , .dropped 0 2
  , .completed 0 (.base (.i32 0)) ]

theorem scalar_record_run_is_admitted :
    rrelate scalarRecordRun scalarRecordRun = 0 := by decide

theorem multi_buffer_record_run_is_admitted :
    rrelate multiBufferRecordRun multiBufferRecordRun = 0 := by decide

theorem mutated_record_leaf_is_refused :
    rrelate scalarRecordRun
      [ .spawned 1 0
      , .completed 1 (.record [.fixed .i64 41, .fixed .u8 1])
      , .joined 1
      , .completed 0 (.base (.i32 0)) ] = 3 := by decide

theorem unallocated_record_buffer_leaf_is_refused :
    rcheckOrder
      [ .spawned 1 0
      , .completed 1 (.record [.i32 7, .buffer 99])
      , .joined 1
      , .completed 0 (.base (.i32 0)) ] = 6 := by decide

theorem early_release_of_second_record_buffer_is_refused :
    rcheckOrder
      [ .allocated 0 1 10
      , .allocated 0 2 20
      , .dropped 0 2
      , .spawned 1 0
      , .completed 1 (.record [.buffer 1, .buffer 2])
      , .joined 1
      , .dropped 0 1
      , .completed 0 (.base (.i32 0)) ] = 10 := by decide

end QCore.TaskRecordF02
