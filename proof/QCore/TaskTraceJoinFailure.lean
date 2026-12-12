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

import QCore.TaskTraceFailures

/-!
# CTP-7 — the F02 trace alphabet grown for non-returning backend join failure

`QCore.TaskTraceFailures` transcribes the F02 relation over the pre-CTP-7
alphabet (`FEvent`, `FOutcome`), which models returning runs only. Card `CTP-7`
conservatively extends the alphabet on `CT03-PROOF-ALPHABET` and `CTP-1`'s
method by adding `.joinFailed child`:

1. **Attribution & subject (P2 + P3).** `joinFailed child` is attributed to
   `some 0` (the root task, matching `spawned`, `creationFailed`, `joined`,
   `loaned`, and `returned`) with `subjectOf = some child` and `bufferOf = none`.
   R6 therefore requires `child` to have been spawned before `joinFailed child`.
2. **Terminal abort rule (R10, code 21).** When `joinFailed` is present:
   * it must be unique and final (no further parent steps, no post-abort
     environment reclamation or buffer drop);
   * no root result may be published (`isRootCompletion` is empty);
   * the failed child has neither `joined` (no quiescence) nor `completed`
     (no child result published);
   * live buffers and unjoined children at the abort point are intentionally
     not reclaimed, so R5's `UnreleasedBuffer`, R7's `UnjoinedChild`, and R9's
     `RootResultNotFinal` apply only to `joinFailed`-free (returning) traces.
3. **Conservativity.** `QCore.TaskTraceRelation`, `QCore.TaskTraceWrites`, and
   `QCore.TaskTraceFailures` are untouched. Every `joinFailed`-free trace
   relates identically to `TaskTraceFailures.relate`, and every pre-existing
   trace digest is preserved (`joinFailed` uses the unused residue `12 mod 16`).
4. **Non-vacuity.** The new rule is shown non-vacuous in both directions
   (admitted abort runs vs refused post-abort reclamation, post-abort/pre-abort
   root result, child completion publication, unknown child, post-join failure,
   and actor-order violation).

What this module does **not** establish: anything about native executions,
the correctness of the Rust implementation, or programs outside this profile.
-/

namespace QCore.TaskTraceJoinFailure

open TaskTraceRelation (insertNat sortNats firstFailure mix
  modulus traceSeed traceMul domainSeed domainMul)
open TaskTraceWrites (mem_sortNats)
open TaskTraceFailures (FOutcome encodeOutcome)

abbrev BaseEvent := TaskTraceFailures.FEvent

/-! ## The extended observable alphabet -/

inductive JEvent where
  | allocated (task buffer payload : Nat)
  | allocationFailed (task : Nat)
  | spawned (child worker : Nat)
  | creationFailed (worker : Nat)
  | read (task buffer value : Nat)
  | written (task buffer value : Nat)
  | dropped (task buffer : Nat)
  | loaned (borrower buffer : Nat)
  | returned (borrower buffer : Nat)
  | completed (task : Nat) (outcome : FOutcome)
  | joined (child : Nat)
  | joinFailed (child : Nat)
  deriving DecidableEq, BEq, Repr, Inhabited

deriving instance ReflBEq, LawfulBEq for JEvent

def embed : BaseEvent → JEvent
  | .allocated task buffer payload => .allocated task buffer payload
  | .allocationFailed task => .allocationFailed task
  | .spawned child worker => .spawned child worker
  | .creationFailed worker => .creationFailed worker
  | .read task buffer value => .read task buffer value
  | .written task buffer value => .written task buffer value
  | .dropped task buffer => .dropped task buffer
  | .loaned borrower buffer => .loaned borrower buffer
  | .returned borrower buffer => .returned borrower buffer
  | .completed task outcome => .completed task outcome
  | .joined child => .joined child

def actorOf : JEvent → Option Nat
  | .allocated task _ _ => some task
  | .allocationFailed task => some task
  | .read task _ _ => some task
  | .written task _ _ => some task
  | .dropped task _ => some task
  | .completed task _ => some task
  | .spawned _ _ => some 0
  | .creationFailed _ => some 0
  | .joined _ => some 0
  | .joinFailed _ => some 0
  | .loaned _ _ => some 0
  | .returned _ _ => some 0

def bufferOf : JEvent → Option Nat
  | .allocated _ buffer _ => some buffer
  | .read _ buffer _ => some buffer
  | .written _ buffer _ => some buffer
  | .dropped _ buffer => some buffer
  | .loaned _ buffer => some buffer
  | .returned _ buffer => some buffer
  | .completed _ (.buffer generation) => some generation
  | .completed _ (.errorWithBuffer _ generation) => some generation
  | _ => none

def subjectOf : JEvent → Option Nat
  | .spawned child _ => some child
  | .joined child => some child
  | .joinFailed child => some child
  | .loaned borrower _ => some borrower
  | .returned borrower _ => some borrower
  | .completed task _ => if task == 0 then none else some task
  | .allocated task _ _ => if task == 0 then none else some task
  | .allocationFailed task => if task == 0 then none else some task
  | .read task _ _ => if task == 0 then none else some task
  | .written task _ _ => if task == 0 then none else some task
  | .dropped task _ => if task == 0 then none else some task
  | .creationFailed _ => none

/-! ## Predicates and positions -/

def isJoinFailed : JEvent → Bool
  | .joinFailed _ => true
  | _ => false

def hasJoinFailure (events : List JEvent) : Bool :=
  events.any isJoinFailed

def positionsFrom (index : Nat) (p : JEvent → Bool) : List JEvent → List Nat
  | [] => []
  | event :: rest =>
      if p event then index :: positionsFrom (index + 1) p rest
      else positionsFrom (index + 1) p rest

def positions (events : List JEvent) (p : JEvent → Bool) : List Nat :=
  positionsFrom 0 p events

def isAllocationOf (buffer : Nat) : JEvent → Bool
  | .allocated _ candidate _ => candidate == buffer
  | _ => false

def isReleaseOf (buffer : Nat) : JEvent → Bool
  | .dropped _ candidate => candidate == buffer
  | _ => false

def isWriteOf (buffer : Nat) : JEvent → Bool
  | .written _ candidate _ => candidate == buffer
  | _ => false

def mentions (buffer : Nat) (event : JEvent) : Bool := bufferOf event == some buffer

def isCreationOf (child : Nat) : JEvent → Bool
  | .spawned candidate _ => candidate == child
  | _ => false

def isJoinOf (child : Nat) : JEvent → Bool
  | .joined candidate => candidate == child
  | _ => false

def isCompletionOf (child : Nat) : JEvent → Bool
  | .completed candidate _ => candidate == child
  | _ => false

def isRootCompletion : JEvent → Bool
  | .completed task _ => task == 0
  | _ => false

def isAbout (child : Nat) (event : JEvent) : Bool := subjectOf event == some child

def isReturn : JEvent → Bool
  | .returned _ _ => true
  | _ => false

def isLoanEventOf (borrower buffer : Nat) : JEvent → Bool :=
  (· == .loaned borrower buffer)

def isReturnEventOf (borrower buffer : Nat) : JEvent → Bool :=
  (· == .returned borrower buffer)

def isReadBy (borrower buffer : Nat) : JEvent → Bool
  | .read task candidate _ => task == borrower && candidate == buffer
  | _ => false

def payloadOf (events : List JEvent) (buffer : Nat) : Option Nat :=
  match (events.filter (isAllocationOf buffer)) with
  | .allocated _ _ payload :: _ => some payload
  | _ => none

def establishedReads (buffer : Nat) : Option Nat → List JEvent → Bool
  | _, [] => true
  | current, event :: rest =>
    match event with
    | .allocated _ candidate payload =>
        if candidate == buffer then establishedReads buffer (some payload) rest
        else establishedReads buffer current rest
    | .written _ candidate value =>
        if candidate == buffer then establishedReads buffer (some value) rest
        else establishedReads buffer current rest
    | .read _ candidate value =>
        if candidate == buffer then
          (current == some value) && establishedReads buffer current rest
        else establishedReads buffer current rest
    | _ => establishedReads buffer current rest

/-! ## R4–R10 as named flags -/

def duplicateAllocationFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).length > 1

def unallocatedUseFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).isEmpty

def allocationOrderFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isAllocationOf buffer)).head? with
    | some allocation =>
        (positions events (mentions buffer)).any (fun index => index < allocation)
    | none => false

def payloadFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    if events.any (isWriteOf buffer) then
      !establishedReads buffer none events
    else
      match payloadOf events buffer with
      | some payload => events.any fun event =>
          match event with
          | .read _ candidate value => candidate == buffer && value != payload
          | _ => false
      | none => false

def duplicateReleaseFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isReleaseOf buffer)).length > 1

def releaseOrderFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isReleaseOf buffer)).head? with
    | some release =>
        (positions events (mentions buffer)).any (fun index => index > release)
    | none => false

def unreleasedBufferFlag (events : List JEvent) : Bool :=
  if hasJoinFailure events then false
  else
    (sortNats (events.filterMap bufferOf)).any fun buffer =>
      !(positions events (isAllocationOf buffer)).isEmpty
        && (positions events (isReleaseOf buffer)).isEmpty

def duplicateCreationFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).length > 1

def unknownChildFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).isEmpty

def creationOrderFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isCreationOf child)).head? with
    | some creation =>
        (positions events (isAbout child)).any (fun i => i < creation)
    | none => false

def duplicateJoinFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isJoinOf child)).length > 1

def unjoinedChildFlag (events : List JEvent) : Bool :=
  if hasJoinFailure events then false
  else
    (sortNats (events.filterMap subjectOf)).any fun child =>
      !(positions events (isCreationOf child)).isEmpty
        && (positions events (isJoinOf child)).isEmpty

def completionOrderFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (isCompletionOf child)).length != 1
          || ((positions events (isCompletionOf child)).headD 0) > join
    | none => false

def activityAfterJoinFlag (events : List JEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (fun e => isAbout child e && !isReturn e)).any
          (fun index => index > join)
    | none => false

def loanFlag (events : List JEvent) : Bool :=
  events.any fun event =>
    match event with
    | .loaned borrower buffer =>
        let opened := (positions events (isLoanEventOf borrower buffer)).headD 0
        let reads := positions events (isReadBy borrower buffer)
        let returns := positions events (isReturnEventOf borrower buffer)
        reads.any (fun index => index < opened)
          || (match (positions events (isJoinOf borrower)).head? with
              | some join => returns.length != 1 || (returns.headD 0) < join
              | none => false)
    | _ => false

def rootResultFlag (events : List JEvent) : Bool :=
  if hasJoinFailure events then false
  else
    (positions events isRootCompletion).length != 1
      || ((positions events isRootCompletion).headD 0) + 1 != events.length

def joinFailureNotTerminalFlag (events : List JEvent) : Bool :=
  if !hasJoinFailure events then false
  else
    let sites := positions events isJoinFailed
    sites.length != 1
      || (sites.headD 0) + 1 != events.length
      || !(positions events isRootCompletion).isEmpty
      || match events.find? isJoinFailed with
         | some (.joinFailed child) =>
             !(positions events (isJoinOf child)).isEmpty
               || !(positions events (isCompletionOf child)).isEmpty
         | _ => true

def orderChecks (events : List JEvent) : List (Nat × Bool) :=
  [ (5, duplicateAllocationFlag events)
  , (6, unallocatedUseFlag events)
  , (7, allocationOrderFlag events)
  , (8, payloadFlag events)
  , (9, duplicateReleaseFlag events)
  , (10, releaseOrderFlag events)
  , (11, unreleasedBufferFlag events)
  , (12, duplicateCreationFlag events)
  , (13, unknownChildFlag events)
  , (14, creationOrderFlag events)
  , (15, duplicateJoinFlag events)
  , (16, unjoinedChildFlag events)
  , (17, completionOrderFlag events)
  , (18, activityAfterJoinFlag events)
  , (19, loanFlag events)
  , (20, rootResultFlag events)
  , (21, joinFailureNotTerminalFlag events)
  ]

def checkOrder (events : List JEvent) : Nat :=
  firstFailure (orderChecks events)

/-! ## R1–R3 and the relation -/

def hasDuplicate : List JEvent → Bool
  | [] => false
  | event :: rest => rest.contains event || hasDuplicate rest

def unattributable (events : List JEvent) : Bool :=
  events.any fun event => (actorOf event).isNone

def projection (events : List JEvent) (actor : Nat) : List JEvent :=
  events.filter fun event => actorOf event == some actor

def declare (events : List JEvent) : Nat :=
  if unattributable events then 1
  else if hasDuplicate events then 2
  else checkOrder events

def relate (reference observed : List JEvent) : Nat :=
  if unattributable observed then 1
  else if hasDuplicate observed then 2
  else if observed.length != reference.length
      || observed.any (fun event => !reference.contains event) then 3
  else if (sortNats (reference.filterMap actorOf)).any
      (fun actor => projection observed actor != projection reference actor) then 4
  else checkOrder observed

/-! ## Digests

Every pre-existing `FEvent` keeps its exact encoding (`1..11 mod 16`);
`joinFailed` occupies the unused residue `12 mod 16`, so no existing trace
digest moves. -/

def encodeEvent : JEvent → Nat
  | .allocated task buffer payload => 1 + 16 * (task + 8 * (buffer + 64 * payload))
  | .allocationFailed task => 2 + 16 * task
  | .spawned child worker => 3 + 16 * (child + 8 * worker)
  | .creationFailed worker => 4 + 16 * worker
  | .read task buffer value => 5 + 16 * (task + 8 * (buffer + 64 * value))
  | .written task buffer value => 11 + 16 * (task + 8 * (buffer + 64 * value))
  | .dropped task buffer => 6 + 16 * (task + 8 * buffer)
  | .loaned borrower buffer => 7 + 16 * (borrower + 8 * buffer)
  | .returned borrower buffer => 8 + 16 * (borrower + 8 * buffer)
  | .completed task outcome => 9 + 16 * (task + 8 * encodeOutcome outcome)
  | .joined child => 10 + 16 * child
  | .joinFailed child => 12 + 16 * child

def mixTrace (events : List JEvent) : Nat :=
  events.foldl (fun accumulator event => mix accumulator (encodeEvent event)) traceSeed

def verdictDigest (reference : List JEvent) (traces : List (List JEvent)) : Nat :=
  traces.foldl (fun accumulator trace =>
    (accumulator * domainMul + relate reference trace + 1) % modulus) domainSeed

/-! ## Conservativity across `embed` -/

private theorem embed_beq (a b : BaseEvent) : (embed a == embed b) = (a == b) := by
  cases a with
  | completed t1 o1 =>
    cases b with
    | completed t2 o2 => cases o1 <;> cases o2 <;> rfl
    | _ => rfl
  | _ => cases b <;> rfl

private theorem embed_inj {a b : BaseEvent} (h : embed a = embed b) : a = b := by
  have hb : (embed a == embed b) = true := by rw [h]; simp
  rw [embed_beq] at hb
  exact eq_of_beq hb

private theorem actorOf_embed (e : BaseEvent) :
    actorOf (embed e) = TaskTraceFailures.actorOf e := by
  cases e <;> rfl

private theorem bufferOf_embed (e : BaseEvent) :
    bufferOf (embed e) = TaskTraceFailures.bufferOf e := by
  cases e with
  | completed _ o => cases o <;> rfl
  | _ => rfl

private theorem subjectOf_embed (e : BaseEvent) :
    subjectOf (embed e) = TaskTraceFailures.subjectOf e := by
  cases e <;> rfl

private theorem isJoinFailed_embed (e : BaseEvent) : isJoinFailed (embed e) = false := by
  cases e <;> rfl

private theorem hasJoinFailure_map_embed (t : List BaseEvent) :
    hasJoinFailure (t.map embed) = false := by
  unfold hasJoinFailure
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.any_cons, isJoinFailed_embed, ih]

private theorem any_congr {α} {p q : α → Bool} :
    ∀ {l : List α}, (∀ x ∈ l, p x = q x) → l.any p = l.any q := by
  intro l
  induction l with
  | nil => intro _; rfl
  | cons a rest ih =>
    intro h
    have ha := h a (List.mem_cons_self ..)
    have hr := ih fun x hx => h x (List.mem_cons_of_mem a hx)
    simp [List.any_cons, ha, hr]

private theorem any_map_embed {p : JEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List BaseEvent, (t.map embed).any p = t.any q := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.any_cons, h e, ih]

private theorem filterMap_map_embed {f : JEvent → Option Nat} {g : BaseEvent → Option Nat}
    (h : ∀ e, f (embed e) = g e) :
    ∀ t : List BaseEvent, (t.map embed).filterMap f = t.filterMap g := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.filterMap_cons, h e, ih]

private theorem filter_map_embed {p : JEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List BaseEvent, (t.map embed).filter p = (t.filter q).map embed := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih =>
    cases hq : q e with
    | false => simp [h e, hq, ih]
    | true => simp [h e, hq, ih]

private theorem positionsFrom_map_embed {p : JEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ (t : List BaseEvent) (k : Nat),
      positionsFrom k p (t.map embed) = TaskTraceFailures.positionsFrom k q t := by
  intro t
  induction t with
  | nil => intro k; rfl
  | cons e rest ih =>
    intro k
    simp only [List.map_cons, positionsFrom, TaskTraceFailures.positionsFrom, h e, ih]

private theorem positions_map_embed {p : JEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) (t : List BaseEvent) :
    positions (t.map embed) p = TaskTraceFailures.positions t q :=
  positionsFrom_map_embed h t 0

private theorem establishedReads_map_embed (buffer : Nat) :
    ∀ (t : List BaseEvent) (current : Option Nat),
      establishedReads buffer current (t.map embed)
        = TaskTraceFailures.establishedReads buffer current t := by
  intro t
  induction t with
  | nil => intro current; rfl
  | cons e rest ih =>
    intro current
    cases e <;> simp [embed, establishedReads, TaskTraceFailures.establishedReads, ih]

private theorem payloadOf_map_embed (buffer : Nat) (t : List BaseEvent) :
    payloadOf (t.map embed) buffer = TaskTraceFailures.payloadOf t buffer := by
  unfold payloadOf TaskTraceFailures.payloadOf
  rw [filter_map_embed (q := TaskTraceFailures.isAllocationOf buffer)
      (fun e => by cases e <;> rfl)]
  cases h : t.filter (TaskTraceFailures.isAllocationOf buffer) with
  | nil => rfl
  | cons e rest => cases e <;> rfl

private theorem isAllocationOf_embed (b : Nat) (e : BaseEvent) :
    isAllocationOf b (embed e) = TaskTraceFailures.isAllocationOf b e := by cases e <;> rfl

private theorem isReleaseOf_embed (b : Nat) (e : BaseEvent) :
    isReleaseOf b (embed e) = TaskTraceFailures.isReleaseOf b e := by cases e <;> rfl

private theorem isWriteOf_embed (b : Nat) (e : BaseEvent) :
    isWriteOf b (embed e) = TaskTraceFailures.isWriteOf b e := by cases e <;> rfl

private theorem mentions_embed (b : Nat) (e : BaseEvent) :
    mentions b (embed e) = TaskTraceFailures.mentions b e := by
  simp [mentions, TaskTraceFailures.mentions, bufferOf_embed]

private theorem isCreationOf_embed (c : Nat) (e : BaseEvent) :
    isCreationOf c (embed e) = TaskTraceFailures.isCreationOf c e := by cases e <;> rfl

private theorem isJoinOf_embed (c : Nat) (e : BaseEvent) :
    isJoinOf c (embed e) = TaskTraceFailures.isJoinOf c e := by cases e <;> rfl

private theorem isCompletionOf_embed (c : Nat) (e : BaseEvent) :
    isCompletionOf c (embed e) = TaskTraceFailures.isCompletionOf c e := by cases e <;> rfl

private theorem isAbout_embed (c : Nat) (e : BaseEvent) :
    isAbout c (embed e) = TaskTraceFailures.isAbout c e := by
  simp [isAbout, TaskTraceFailures.isAbout, subjectOf_embed]

private theorem isAboutNonReturn_embed (c : Nat) (e : BaseEvent) :
    (isAbout c (embed e) && !isReturn (embed e))
      = (TaskTraceFailures.isAbout c e && !TaskTraceFailures.isReturn e) := by
  rw [isAbout_embed]
  cases e <;> rfl

private theorem duplicateAllocationFlag_embed (t : List BaseEvent) :
    duplicateAllocationFlag (t.map embed) = TaskTraceFailures.duplicateAllocationFlag t := by
  unfold duplicateAllocationFlag TaskTraceFailures.duplicateAllocationFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b)]

private theorem unallocatedUseFlag_embed (t : List BaseEvent) :
    unallocatedUseFlag (t.map embed) = TaskTraceFailures.unallocatedUseFlag t := by
  unfold unallocatedUseFlag TaskTraceFailures.unallocatedUseFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b)]

private theorem allocationOrderFlag_embed (t : List BaseEvent) :
    allocationOrderFlag (t.map embed) = TaskTraceFailures.allocationOrderFlag t := by
  unfold allocationOrderFlag TaskTraceFailures.allocationOrderFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (mentions_embed b)]
  rfl

private theorem payloadFlag_embed (t : List BaseEvent) :
    payloadFlag (t.map embed) = TaskTraceFailures.payloadFlag t := by
  unfold payloadFlag TaskTraceFailures.payloadFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [any_map_embed (isWriteOf_embed b), establishedReads_map_embed, payloadOf_map_embed]
  cases t.any (TaskTraceFailures.isWriteOf b) with
  | true => rfl
  | false =>
    cases TaskTraceFailures.payloadOf t b with
    | none => rfl
    | some payload =>
      exact any_map_embed
        (q := fun event => match event with
          | .read _ candidate value => candidate == b && value != payload
          | _ => false)
        (fun e => by cases e <;> rfl) t

private theorem duplicateReleaseFlag_embed (t : List BaseEvent) :
    duplicateReleaseFlag (t.map embed) = TaskTraceFailures.duplicateReleaseFlag t := by
  unfold duplicateReleaseFlag TaskTraceFailures.duplicateReleaseFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isReleaseOf_embed b)]

private theorem releaseOrderFlag_embed (t : List BaseEvent) :
    releaseOrderFlag (t.map embed) = TaskTraceFailures.releaseOrderFlag t := by
  unfold releaseOrderFlag TaskTraceFailures.releaseOrderFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isReleaseOf_embed b), positions_map_embed (mentions_embed b)]
  rfl

private theorem unreleasedBufferFlag_embed (t : List BaseEvent) :
    unreleasedBufferFlag (t.map embed) = TaskTraceFailures.unreleasedBufferFlag t := by
  unfold unreleasedBufferFlag TaskTraceFailures.unreleasedBufferFlag
  rw [hasJoinFailure_map_embed]
  simp only [Bool.false_eq_true, ↓reduceIte]
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (isReleaseOf_embed b)]

private theorem duplicateCreationFlag_embed (t : List BaseEvent) :
    duplicateCreationFlag (t.map embed) = TaskTraceFailures.duplicateCreationFlag t := by
  unfold duplicateCreationFlag TaskTraceFailures.duplicateCreationFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c)]

private theorem unknownChildFlag_embed (t : List BaseEvent) :
    unknownChildFlag (t.map embed) = TaskTraceFailures.unknownChildFlag t := by
  unfold unknownChildFlag TaskTraceFailures.unknownChildFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c)]

private theorem creationOrderFlag_embed (t : List BaseEvent) :
    creationOrderFlag (t.map embed) = TaskTraceFailures.creationOrderFlag t := by
  unfold creationOrderFlag TaskTraceFailures.creationOrderFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isAbout_embed c)]
  rfl

private theorem duplicateJoinFlag_embed (t : List BaseEvent) :
    duplicateJoinFlag (t.map embed) = TaskTraceFailures.duplicateJoinFlag t := by
  unfold duplicateJoinFlag TaskTraceFailures.duplicateJoinFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c)]

private theorem unjoinedChildFlag_embed (t : List BaseEvent) :
    unjoinedChildFlag (t.map embed) = TaskTraceFailures.unjoinedChildFlag t := by
  unfold unjoinedChildFlag TaskTraceFailures.unjoinedChildFlag
  rw [hasJoinFailure_map_embed]
  simp only [Bool.false_eq_true, ↓reduceIte]
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isJoinOf_embed c)]

private theorem completionOrderFlag_embed (t : List BaseEvent) :
    completionOrderFlag (t.map embed) = TaskTraceFailures.completionOrderFlag t := by
  unfold completionOrderFlag TaskTraceFailures.completionOrderFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c), positions_map_embed (isCompletionOf_embed c)]
  rfl

private theorem activityAfterJoinFlag_embed (t : List BaseEvent) :
    activityAfterJoinFlag (t.map embed) = TaskTraceFailures.activityAfterJoinFlag t := by
  unfold activityAfterJoinFlag TaskTraceFailures.activityAfterJoinFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c), positions_map_embed (isAboutNonReturn_embed c)]
  rfl

private theorem loanFlag_embed (t : List BaseEvent) :
    loanFlag (t.map embed) = TaskTraceFailures.loanFlag t := by
  unfold loanFlag TaskTraceFailures.loanFlag
  refine any_map_embed (fun e => ?_) t
  cases e with
  | loaned borrower buffer =>
    dsimp only [embed]
    rw [positions_map_embed (p := isLoanEventOf borrower buffer)
          (q := TaskTraceFailures.isLoanEventOf borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isReadBy borrower buffer)
          (q := TaskTraceFailures.isReadBy borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isReturnEventOf borrower buffer)
          (q := TaskTraceFailures.isReturnEventOf borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isJoinOf borrower)
          (q := TaskTraceFailures.isJoinOf borrower)
          (fun e => by cases e <;> rfl)]
    rfl
  | _ => rfl

private theorem rootResultFlag_embed (t : List BaseEvent) :
    rootResultFlag (t.map embed) = TaskTraceFailures.rootResultFlag t := by
  unfold rootResultFlag TaskTraceFailures.rootResultFlag
  rw [hasJoinFailure_map_embed]
  simp only [Bool.false_eq_true, ↓reduceIte]
  rw [positions_map_embed
        (p := isRootCompletion)
        (q := fun event => match event with | .completed task _ => task == 0 | _ => false)
        (fun e => by cases e <;> rfl),
      List.length_map]
  rfl

private theorem joinFailureNotTerminalFlag_embed (t : List BaseEvent) :
    joinFailureNotTerminalFlag (t.map embed) = false := by
  unfold joinFailureNotTerminalFlag
  rw [hasJoinFailure_map_embed]
  rfl

private theorem firstFailure_append_false (xs : List (Nat × Bool)) (k : Nat) :
    firstFailure (xs ++ [(k, false)]) = firstFailure xs := by
  induction xs with
  | nil => rfl
  | cons pair rest ih =>
    cases pair with
    | mk code flag =>
      cases flag with
      | true => rfl
      | false => simp [firstFailure]

private theorem checkOrder_map_embed (t : List BaseEvent) :
    checkOrder (t.map embed) = TaskTraceFailures.checkOrder t := by
  unfold checkOrder orderChecks TaskTraceFailures.checkOrder TaskTraceFailures.orderChecks
  rw [duplicateAllocationFlag_embed, unallocatedUseFlag_embed,
    allocationOrderFlag_embed, payloadFlag_embed, duplicateReleaseFlag_embed,
    releaseOrderFlag_embed, unreleasedBufferFlag_embed,
    duplicateCreationFlag_embed, unknownChildFlag_embed,
    creationOrderFlag_embed, duplicateJoinFlag_embed, unjoinedChildFlag_embed,
    completionOrderFlag_embed, activityAfterJoinFlag_embed, loanFlag_embed,
    rootResultFlag_embed, joinFailureNotTerminalFlag_embed]
  exact firstFailure_append_false (TaskTraceFailures.orderChecks t) 21

private theorem contains_map_embed (r : List BaseEvent) (x : BaseEvent) :
    (r.map embed).contains (embed x) = r.contains x := by
  cases hc : r.contains x with
  | true =>
    have hx : x ∈ r := List.contains_iff_mem.mp hc
    exact List.contains_iff_mem.mpr (List.mem_map.mpr ⟨x, hx, rfl⟩)
  | false =>
    cases hcm : (r.map embed).contains (embed x) with
    | false => rfl
    | true =>
      obtain ⟨a, ha, hae⟩ := List.mem_map.mp (List.contains_iff_mem.mp hcm)
      have hcx : r.contains x = true :=
        List.contains_iff_mem.mpr (embed_inj hae ▸ ha)
      rw [hc] at hcx
      exact absurd hcx (by decide)

private theorem hasDuplicate_map_embed :
    ∀ t : List BaseEvent, hasDuplicate (t.map embed) = TaskTraceFailures.hasDuplicate t := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih =>
    simp only [List.map_cons, hasDuplicate, TaskTraceFailures.hasDuplicate,
      contains_map_embed, ih]

private theorem unattributable_map_embed (t : List BaseEvent) :
    unattributable (t.map embed) = TaskTraceFailures.unattributable t := by
  unfold unattributable TaskTraceFailures.unattributable
  exact any_map_embed (fun e => by rw [actorOf_embed]) t

private theorem projection_map_embed (t : List BaseEvent) (a : Nat) :
    projection (t.map embed) a = (TaskTraceFailures.projection t a).map embed := by
  unfold projection TaskTraceFailures.projection
  exact filter_map_embed (fun e => by rw [actorOf_embed]) t

private theorem mapEmbed_beq :
    ∀ (l1 l2 : List BaseEvent), (l1.map embed == l2.map embed) = (l1 == l2) := by
  intro l1
  induction l1 with
  | nil => intro l2; cases l2 <;> rfl
  | cons a rest ih =>
    intro l2
    cases l2 with
    | nil => rfl
    | cons b bs =>
      simp only [List.map_cons, List.cons_beq_cons, embed_beq, ih]

private theorem mapEmbed_bne (l1 l2 : List BaseEvent) :
    (l1.map embed != l2.map embed) = (l1 != l2) := by
  simp only [bne, mapEmbed_beq]

/-! ## The conservativity theorems -/

theorem declare_agrees_on_embedded (t : List BaseEvent) :
    declare (t.map embed) = TaskTraceFailures.declare t := by
  unfold declare TaskTraceFailures.declare
  rw [unattributable_map_embed, hasDuplicate_map_embed, checkOrder_map_embed]

theorem relate_agrees_on_embedded (reference observed : List BaseEvent) :
    relate (reference.map embed) (observed.map embed)
      = TaskTraceFailures.relate reference observed := by
  have h3 : ((observed.map embed).length != (reference.map embed).length
      || (observed.map embed).any fun event => !(reference.map embed).contains event)
      = (observed.length != reference.length
      || observed.any fun event => !reference.contains event) := by
    rw [List.length_map, List.length_map,
      any_map_embed (fun e => by rw [contains_map_embed]) observed]
  have h4 : ((sortNats ((reference.map embed).filterMap actorOf)).any
      fun actor => projection (observed.map embed) actor
        != projection (reference.map embed) actor)
      = ((sortNats (reference.filterMap TaskTraceFailures.actorOf)).any
      fun actor => TaskTraceFailures.projection observed actor
        != TaskTraceFailures.projection reference actor) := by
    rw [filterMap_map_embed actorOf_embed]
    refine any_congr fun a _ => ?_
    rw [projection_map_embed, projection_map_embed, mapEmbed_bne]
  unfold relate TaskTraceFailures.relate
  rw [unattributable_map_embed, hasDuplicate_map_embed, h3, h4, checkOrder_map_embed]

private theorem encodeEvent_embed (e : BaseEvent) :
    encodeEvent (embed e) = TaskTraceFailures.encodeEvent e := by
  cases e <;> rfl

/-- Every pre-existing trace digest is preserved unconditionally. -/
theorem mixTrace_agrees_on_the_embedded_alphabet (t : List BaseEvent) :
    mixTrace (t.map embed) = TaskTraceFailures.mixTrace t := by
  unfold mixTrace TaskTraceFailures.mixTrace
  suffices h : ∀ (s : List BaseEvent) (accumulator : Nat),
      (s.map embed).foldl (fun a e => mix a (encodeEvent e)) accumulator
        = s.foldl (fun a e => mix a (TaskTraceFailures.encodeEvent e)) accumulator from
    h t traceSeed
  intro s
  induction s with
  | nil => intro accumulator; rfl
  | cons e rest ih =>
    intro accumulator
    simp only [List.map_cons, List.foldl_cons, encodeEvent_embed, ih]

private theorem verdictDigest_map_embed (reference : List BaseEvent) (traces : List (List BaseEvent)) :
    verdictDigest (reference.map embed) (traces.map (·.map embed))
      = TaskTraceFailures.verdictDigest reference traces := by
  unfold verdictDigest TaskTraceFailures.verdictDigest
  suffices h : ∀ (ds : List (List BaseEvent)) (accumulator : Nat),
      (ds.map (·.map embed)).foldl
        (fun a trace => (a * domainMul + relate (reference.map embed) trace + 1) % modulus)
        accumulator
      = ds.foldl
        (fun a trace => (a * domainMul + TaskTraceFailures.relate reference trace + 1) % modulus)
        accumulator from
    h traces domainSeed
  intro ds
  induction ds with
  | nil => intro accumulator; rfl
  | cons d rest ih =>
    intro accumulator
    simp only [List.map_cons, List.foldl_cons, relate_agrees_on_embedded, ih]

/-- The pinned D1 verdict digest transfers onto the extended relation from
`TaskTraceFailures.the_pinned_domain_one_verdicts_are_carried`. -/
theorem the_pinned_domain_one_verdicts_are_carried :
    verdictDigest
      (((TaskTraceRelation.roundTrip.map TaskTraceWrites.embed).map TaskTraceFailures.embed).map embed)
      (((TaskTraceRelation.domainOne.map (·.map TaskTraceWrites.embed)).map (·.map TaskTraceFailures.embed)).map (·.map embed))
      = 6242011289262393457 := by
  rw [verdictDigest_map_embed]
  exact TaskTraceFailures.the_pinned_domain_one_verdicts_are_carried

/-- Every `joinFailed`-free trace of `JEvent` is the image of an `FEvent` trace. -/
theorem join_failure_free_traces_are_embedded :
    ∀ {t : List JEvent}, t.all (fun e => !isJoinFailed e) = true →
      ∃ s : List BaseEvent, t = s.map embed := by
  intro t
  induction t with
  | nil => intro _; exact ⟨[], rfl⟩
  | cons e rest ih =>
    intro h
    have hparts : (!isJoinFailed e) = true ∧ rest.all (fun e => !isJoinFailed e) = true := by
      simpa [List.all_cons] using h
    obtain ⟨s, hs⟩ := ih hparts.2
    cases e with
    | joinFailed _ => simp [isJoinFailed] at hparts
    | allocated task buffer payload => exact ⟨.allocated task buffer payload :: s, by simp [embed, hs]⟩
    | allocationFailed task => exact ⟨.allocationFailed task :: s, by simp [embed, hs]⟩
    | spawned child worker => exact ⟨.spawned child worker :: s, by simp [embed, hs]⟩
    | creationFailed worker => exact ⟨.creationFailed worker :: s, by simp [embed, hs]⟩
    | read task buffer value => exact ⟨.read task buffer value :: s, by simp [embed, hs]⟩
    | written task buffer value => exact ⟨.written task buffer value :: s, by simp [embed, hs]⟩
    | dropped task buffer => exact ⟨.dropped task buffer :: s, by simp [embed, hs]⟩
    | loaned borrower buffer => exact ⟨.loaned borrower buffer :: s, by simp [embed, hs]⟩
    | returned borrower buffer => exact ⟨.returned borrower buffer :: s, by simp [embed, hs]⟩
    | completed task outcome => exact ⟨.completed task outcome :: s, by simp [embed, hs]⟩
    | joined child => exact ⟨.joined child :: s, by simp [embed, hs]⟩

/-- **The card's conservativity statement.** A `joinFailed`-free trace relates
identically under `QCore.TaskTraceFailures.relate`. -/
theorem join_failure_free_traces_relate_exactly_as_before
    {reference observed : List JEvent}
    (href : reference.all (fun e => !isJoinFailed e) = true)
    (hobs : observed.all (fun e => !isJoinFailed e) = true) :
    ∃ r o : List BaseEvent, reference = r.map embed ∧ observed = o.map embed ∧
      relate reference observed = TaskTraceFailures.relate r o := by
  obtain ⟨r, hr⟩ := join_failure_free_traces_are_embedded href
  obtain ⟨o, ho⟩ := join_failure_free_traces_are_embedded hobs
  exact ⟨r, o, hr, ho, by rw [hr, ho, relate_agrees_on_embedded]⟩

/-! ## Non-vacuity of the join-failure rule, in both directions -/

/-- Admitting direction 1: a minimal spawn + join-failure abort is admitted. -/
theorem a_join_failure_run_is_admitted :
    declare [.spawned 1 0, .joinFailed 1] = 0 := by decide

/-- Admitting direction 2: an abort with a live, unreclaimed buffer is admitted. -/
theorem a_join_failure_with_unreclaimed_buffer_is_admitted :
    declare [.allocated 0 1 42, .spawned 1 0, .joinFailed 1] = 0 := by decide

/-- Refusing direction 1: publishing a root result after join failure refuses
with `JoinFailureNotTerminal` (21). -/
theorem a_root_result_after_join_failure_is_refused :
    declare [.spawned 1 0, .joinFailed 1, .completed 0 (.i32 42)] = 21 := by decide

/-- Refusing direction 2: reclaiming/dropping a buffer after join failure refuses
with `JoinFailureNotTerminal` (21). -/
theorem a_reclamation_after_join_failure_is_refused :
    declare [.allocated 0 1 42, .spawned 1 0, .joinFailed 1, .dropped 0 1] = 21 := by decide

/-- Refusing direction 3: publishing a root result before join failure refuses
with `JoinFailureNotTerminal` (21). -/
theorem a_root_result_before_join_failure_is_refused :
    declare [.spawned 1 0, .completed 0 (.i32 42), .joinFailed 1] = 21 := by decide

/-- Refusing direction 4: publishing the failed child's completion before join
failure refuses with `JoinFailureNotTerminal` (21). -/
theorem a_child_completion_before_join_failure_is_refused :
    declare [.spawned 1 0, .completed 1 (.i32 42), .joinFailed 1] = 21 := by decide

/-- Refusing direction 5: join failure on an unspawned child refuses with
`UnknownChild` (13). -/
theorem a_join_failure_for_unknown_child_is_refused :
    declare [.joinFailed 1] = 13 := by decide

/-- Refusing direction 6: join failure after a successful join on the same child
refuses with `ActivityAfterJoin` (18). -/
theorem a_join_failure_after_successful_join_is_refused :
    declare [.spawned 1 0, .completed 1 (.i32 42), .joined 1, .joinFailed 1] = 18 := by decide

/-- Refusing direction 7: reordering `joinFailed` before `spawned` violates
actor 0's program order (`ActorOrder` = 4). -/
theorem reordering_join_failure_before_spawn_is_refused :
    relate [.spawned 1 0, .joinFailed 1] [.joinFailed 1, .spawned 1 0] = 4 := by decide

/-! ## General extraction & closure toolkit for proof legs -/

theorem unattributable_always_false (events : List JEvent) :
    unattributable events = false := by
  unfold unattributable
  induction events with
  | nil => rfl
  | cons e rest ih =>
    have he : (actorOf e).isNone = false := by cases e <;> rfl
    simp [List.any_cons, he, ih]

theorem admitted_traces_have_distinct_occurrences (reference observed : List JEvent)
    (h : relate reference observed = 0) : hasDuplicate observed = false := by
  have hu := unattributable_always_false observed
  by_cases hd : hasDuplicate observed = true
  · simp [relate, hu, hd] at h
  · simpa using hd

theorem admitted_traces_have_same_length (reference observed : List JEvent)
    (h : relate reference observed = 0) : observed.length = reference.length := by
  have hu := unattributable_always_false observed
  have hd := admitted_traces_have_distinct_occurrences reference observed h
  refine Decidable.byContradiction fun hne => ?_
  simp [relate, hu, hd, hne] at h

theorem admitted_traces_subset (reference observed : List JEvent)
    (h : relate reference observed = 0) :
    ∀ e ∈ observed, e ∈ reference := by
  have hu := unattributable_always_false observed
  have hd := admitted_traces_have_distinct_occurrences reference observed h
  have hlen := admitted_traces_have_same_length reference observed h
  have hany : observed.any (fun event => !reference.contains event) = false := by
    by_cases ha : observed.any (fun event => !reference.contains event) = true
    · simp only [relate, hu, hd, hlen, bne_self_eq_false, Bool.false_or, ha,
        Bool.false_eq_true, ite_false, ite_true] at h
      exact absurd h (by decide)
    · simpa using ha
  intro e he
  have hne : (!reference.contains e) = false := by
    have := List.any_eq_false.mp hany e he
    simpa using this
  have hc : reference.contains e = true := by simpa using hne
  exact List.contains_iff_mem.mp hc

theorem admitted_traces_preserve_projection (reference observed : List JEvent)
    (h : relate reference observed = 0) {actor : Nat}
    (hactor : actor ∈ reference.filterMap actorOf) :
    projection observed actor = projection reference actor := by
  have hu := unattributable_always_false observed
  have hd := admitted_traces_have_distinct_occurrences reference observed h
  have hlen := admitted_traces_have_same_length reference observed h
  have hsub := admitted_traces_subset reference observed h
  have hany3 : observed.any (fun event => !reference.contains event) = false := by
    rw [List.any_eq_false]
    intro e he
    simp [hsub e he]
  have hany4 : (sortNats (reference.filterMap actorOf)).any
      (fun a => projection observed a != projection reference a) = false := by
    by_cases ha : (sortNats (reference.filterMap actorOf)).any
        (fun a => projection observed a != projection reference a) = true
    · simp only [relate, hu, hd, hlen, bne_self_eq_false, Bool.false_or, hany3, ha,
        Bool.false_eq_true, ite_false, ite_true] at h
      exact absurd h (by decide)
    · simpa using ha
  have hmem := mem_sortNats hactor
  have hneq := List.any_eq_false.mp hany4 actor hmem
  simpa using hneq

/-- Single-actor closure: if every event of `reference` has actor `0`, then any
admitted rendering of `reference` is literally `reference`. -/
theorem single_actor_admitted_rendering_eq {reference observed : List JEvent}
    (hrel : relate reference observed = 0)
    (hall : ∀ e ∈ reference, actorOf e = some 0)
    (hroot : 0 ∈ reference.filterMap actorOf) :
    observed = reference := by
  have hsub := admitted_traces_subset reference observed hrel
  have hproj := admitted_traces_preserve_projection reference observed hrel hroot
  have hobs_proj : projection observed 0 = observed := by
    unfold projection
    rw [List.filter_eq_self]
    intro e he
    simp [hall e (hsub e he)]
  have href_proj : projection reference 0 = reference := by
    unfold projection
    rw [List.filter_eq_self]
    intro e he
    simp [hall e he]
  rw [hobs_proj, href_proj] at hproj
  exact hproj

end QCore.TaskTraceJoinFailure
