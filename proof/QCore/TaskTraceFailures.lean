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

/-!
# CTP-1 — the F02 trace alphabet grown for creation failures and typed error outcomes

`QCore.TaskTraceWrites` transcribes the F02 relation over the pre-CTP-1
alphabet: `creationFailed` has `actorOf = none` (unattributable, refused by R1),
and `Outcome` has only `unit`, `i32`, and `buffer` (no typed error or T06
error-with-buffer outcome). Card `CTP-1` extends the alphabet on
`CT03-PROOF-ALPHABET`'s method:

1. **Creation-failure attribution (P3, flat scopes).** `creationFailed worker`
   is attributed to `some 0` (the root task), matching `spawned`, `joined`,
   `loaned`, and `returned`.
2. **Typed error outcomes (`FOutcome.error tag`).** Already present in Rust's
   `ObservedOutcome::Error`, now transcribed into Lean with tag code
   `3 + 4 * (2 * tag)`.
3. **Owned-buffer error payloads (`FOutcome.errorWithBuffer tag buffer`).**
   Added to Rust's `ObservedOutcome` and `reference_trace` (previously refused
   as `UnsupportedOutcome`), with `bufferOf` returning `some buffer` so R4 and
   R5 constrain the carried generation's lifetime, and tag code
   `3 + 4 * (1 + 2 * (tag + 64 * buffer))`.

`QCore.TaskTraceRelation` and `QCore.TaskTraceWrites` are untouched. This
module proves:

* `declare_agrees_on_creation_failure_free_embedded` and
  `relate_agrees_on_creation_failure_free_embedded` — for **arbitrary**
  `creationFailed`-free traces of `TaskTraceWrites.Event`, the extended
  relation and `TaskTraceWrites.relate` return the exact same class.
* `extension_free_traces_relate_exactly_as_before` — conservativity on traces
  of `FEvent` carrying no `creationFailed`, `error`, or `errorWithBuffer`.
* `mixTrace_agrees_on_the_embedded_alphabet` — every pre-existing trace digest
  is preserved by construction and by theorem.
* `the_pinned_domain_one_verdicts_are_carried` — the pinned D1 verdict digest
  `6242011289262393457` transfers from `TaskTraceWrites` with no new kernel
  enumeration.
* Non-vacuity in **both directions** for each of the three extensions:
  `creationFailed` attribution, `error` outcomes, and `errorWithBuffer`
  lifetime tracking.

What this module does **not** establish: anything about native executions,
the correctness of the Rust implementation, or programs outside this profile.
-/

namespace QCore.TaskTraceFailures

open TaskTraceRelation (Outcome insertNat sortNats firstFailure mix
  modulus traceSeed traceMul domainSeed domainMul)
open TaskTraceWrites (mem_sortNats firstFailure_ne_zero)

abbrev BaseEvent := TaskTraceWrites.Event

/-! ## The extended observable alphabet -/

inductive FOutcome where
  | unit
  | i32 (value : Nat)
  | buffer (generation : Nat)
  | error (tag : Nat)
  | errorWithBuffer (tag buffer : Nat)
  deriving DecidableEq, BEq, Repr, Inhabited

deriving instance ReflBEq, LawfulBEq for FOutcome

inductive FEvent where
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
  deriving DecidableEq, BEq, Repr, Inhabited

deriving instance ReflBEq, LawfulBEq for FEvent

/-- Canonical numeric tags for the error variants observed in CT12–CT20. -/
def tagAllocError : Nat := 1
def tagSpawnError : Nat := 2
def tagWorkerErrorFailed : Nat := 3
def tagRecoveryFailed : Nat := 4

def embedOutcome : Outcome → FOutcome
  | .unit => .unit
  | .i32 value => .i32 value
  | .buffer generation => .buffer generation

def embed : BaseEvent → FEvent
  | .allocated task buffer payload => .allocated task buffer payload
  | .allocationFailed task => .allocationFailed task
  | .spawned child worker => .spawned child worker
  | .creationFailed worker => .creationFailed worker
  | .read task buffer value => .read task buffer value
  | .written task buffer value => .written task buffer value
  | .dropped task buffer => .dropped task buffer
  | .loaned borrower buffer => .loaned borrower buffer
  | .returned borrower buffer => .returned borrower buffer
  | .completed task outcome => .completed task (embedOutcome outcome)
  | .joined child => .joined child

/-- P2 + P3 (flat scopes): every creation attempt — successful or failed — is
the root task's action. -/
def actorOf : FEvent → Option Nat
  | .allocated task _ _ => some task
  | .allocationFailed task => some task
  | .read task _ _ => some task
  | .written task _ _ => some task
  | .dropped task _ => some task
  | .completed task _ => some task
  | .spawned _ _ => some 0
  | .creationFailed _ => some 0
  | .joined _ => some 0
  | .loaned _ _ => some 0
  | .returned _ _ => some 0

/-- A completion carrying an owned buffer — either normal return or T06 error
payload — mentions that generation so R4 and R5 constrain its lifetime. -/
def bufferOf : FEvent → Option Nat
  | .allocated _ buffer _ => some buffer
  | .read _ buffer _ => some buffer
  | .written _ buffer _ => some buffer
  | .dropped _ buffer => some buffer
  | .loaned _ buffer => some buffer
  | .returned _ buffer => some buffer
  | .completed _ (.buffer generation) => some generation
  | .completed _ (.errorWithBuffer _ generation) => some generation
  | _ => none

def subjectOf : FEvent → Option Nat
  | .spawned child _ => some child
  | .joined child => some child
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

def isBaseCreationFailed : BaseEvent → Bool
  | .creationFailed _ => true
  | _ => false

def isExtensionEvent : FEvent → Bool
  | .creationFailed _ => true
  | .completed _ (.error _) => true
  | .completed _ (.errorWithBuffer _ _) => true
  | _ => false

def positionsFrom (index : Nat) (p : FEvent → Bool) : List FEvent → List Nat
  | [] => []
  | event :: rest =>
      if p event then index :: positionsFrom (index + 1) p rest
      else positionsFrom (index + 1) p rest

def positions (events : List FEvent) (p : FEvent → Bool) : List Nat :=
  positionsFrom 0 p events

def isAllocationOf (buffer : Nat) : FEvent → Bool
  | .allocated _ candidate _ => candidate == buffer
  | _ => false

def isReleaseOf (buffer : Nat) : FEvent → Bool
  | .dropped _ candidate => candidate == buffer
  | _ => false

def isWriteOf (buffer : Nat) : FEvent → Bool
  | .written _ candidate _ => candidate == buffer
  | _ => false

def mentions (buffer : Nat) (event : FEvent) : Bool := bufferOf event == some buffer

def isCreationOf (child : Nat) : FEvent → Bool
  | .spawned candidate _ => candidate == child
  | _ => false

def isCreationFailure : FEvent → Bool
  | .creationFailed _ => true
  | _ => false

def isJoinOf (child : Nat) : FEvent → Bool
  | .joined candidate => candidate == child
  | _ => false

def isCompletionOf (child : Nat) : FEvent → Bool
  | .completed candidate _ => candidate == child
  | _ => false

def isAbout (child : Nat) (event : FEvent) : Bool := subjectOf event == some child

def isReturn : FEvent → Bool
  | .returned _ _ => true
  | _ => false

def isLoanEventOf (borrower buffer : Nat) : FEvent → Bool :=
  (· == .loaned borrower buffer)

def isReturnEventOf (borrower buffer : Nat) : FEvent → Bool :=
  (· == .returned borrower buffer)

def isReadBy (borrower buffer : Nat) : FEvent → Bool
  | .read task candidate _ => task == borrower && candidate == buffer
  | _ => false

def payloadOf (events : List FEvent) (buffer : Nat) : Option Nat :=
  match (events.filter (isAllocationOf buffer)) with
  | .allocated _ _ payload :: _ => some payload
  | _ => none

def establishedReads (buffer : Nat) : Option Nat → List FEvent → Bool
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

/-! ## R4–R9 as named flags -/

def duplicateAllocationFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).length > 1

def unallocatedUseFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).isEmpty

def allocationOrderFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isAllocationOf buffer)).head? with
    | some allocation =>
        (positions events (mentions buffer)).any (fun index => index < allocation)
    | none => false

def payloadFlag (events : List FEvent) : Bool :=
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

def duplicateReleaseFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isReleaseOf buffer)).length > 1

def releaseOrderFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isReleaseOf buffer)).head? with
    | some release =>
        (positions events (mentions buffer)).any (fun index => index > release)
    | none => false

def unreleasedBufferFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    !(positions events (isAllocationOf buffer)).isEmpty
      && (positions events (isReleaseOf buffer)).isEmpty

def duplicateCreationFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).length > 1

def unknownChildFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).isEmpty

def creationOrderFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isCreationOf child)).head? with
    | some creation =>
        (positions events (isAbout child)).any (fun i => i < creation)
    | none => false

def duplicateJoinFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isJoinOf child)).length > 1

def unjoinedChildFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    !(positions events (isCreationOf child)).isEmpty
      && (positions events (isJoinOf child)).isEmpty

def completionOrderFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (isCompletionOf child)).length != 1
          || ((positions events (isCompletionOf child)).headD 0) > join
    | none => false

def activityAfterJoinFlag (events : List FEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (fun e => isAbout child e && !isReturn e)).any
          (fun index => index > join)
    | none => false

def loanFlag (events : List FEvent) : Bool :=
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

def rootResultFlag (events : List FEvent) : Bool :=
  (positions events (fun event =>
    match event with | .completed task _ => task == 0 | _ => false)).length != 1
    || ((positions events (fun event =>
      match event with | .completed task _ => task == 0 | _ => false)).headD 0) + 1
      != events.length

def orderChecks (events : List FEvent) : List (Nat × Bool) :=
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
  ]

def checkOrder (events : List FEvent) : Nat :=
  firstFailure (orderChecks events)

/-! ## R1–R3 and the relation -/

def hasDuplicate : List FEvent → Bool
  | [] => false
  | event :: rest => rest.contains event || hasDuplicate rest

def unattributable (events : List FEvent) : Bool :=
  events.any fun event => (actorOf event).isNone

def projection (events : List FEvent) (actor : Nat) : List FEvent :=
  events.filter fun event => actorOf event == some actor

def declare (events : List FEvent) : Nat :=
  if unattributable events then 1
  else if hasDuplicate events then 2
  else checkOrder events

def relate (reference observed : List FEvent) : Nat :=
  if unattributable observed then 1
  else if hasDuplicate observed then 2
  else if observed.length != reference.length
      || observed.any (fun event => !reference.contains event) then 3
  else if (sortNats (reference.filterMap actorOf)).any
      (fun actor => projection observed actor != projection reference actor) then 4
  else checkOrder observed

/-! ## Digests

`unit`, `i32`, and `buffer` keep their pinned codes `0`, `1 + 4 * v`, `2 + 4 * b`;
`error` and `errorWithBuffer` occupy the unused residue `3 mod 4` (even vs odd
quotient), so not one existing trace digest moves. -/

def encodeOutcome : FOutcome → Nat
  | .unit => 0
  | .i32 value => 1 + 4 * value
  | .buffer generation => 2 + 4 * generation
  | .error tag => 3 + 4 * (2 * tag)
  | .errorWithBuffer tag buffer => 3 + 4 * (1 + 2 * (tag + 64 * buffer))

def encodeEvent : FEvent → Nat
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

def mixTrace (events : List FEvent) : Nat :=
  events.foldl (fun accumulator event => mix accumulator (encodeEvent event)) traceSeed

def verdictDigest (reference : List FEvent) (traces : List (List FEvent)) : Nat :=
  traces.foldl (fun accumulator trace =>
    (accumulator * domainMul + relate reference trace + 1) % modulus) domainSeed

/-! ## Conservativity across `embed` -/

private theorem embedOutcome_beq (a b : Outcome) :
    (embedOutcome a == embedOutcome b) = (a == b) := by
  cases a <;> cases b <;> rfl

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

private theorem actorOf_embed_of_not_cf {e : BaseEvent}
    (h : isBaseCreationFailed e = false) :
    actorOf (embed e) = TaskTraceWrites.actorOf e := by
  cases e with
  | creationFailed _ => simp [isBaseCreationFailed] at h
  | _ => rfl

private theorem bufferOf_embed (e : BaseEvent) :
    bufferOf (embed e) = TaskTraceWrites.bufferOf e := by
  cases e with
  | completed _ o => cases o <;> rfl
  | _ => rfl

private theorem subjectOf_embed (e : BaseEvent) :
    subjectOf (embed e) = TaskTraceWrites.subjectOf e := by
  cases e <;> rfl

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

private theorem any_map_embed {p : FEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List BaseEvent, (t.map embed).any p = t.any q := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.any_cons, h e, ih]

private theorem any_map_embed_on {p : FEvent → Bool} {q : BaseEvent → Bool} :
    ∀ {t : List BaseEvent}, (∀ e ∈ t, p (embed e) = q e) → (t.map embed).any p = t.any q := by
  intro t
  induction t with
  | nil => intro _; rfl
  | cons e rest ih =>
    intro h
    have he := h e (List.mem_cons_self ..)
    have hr := ih fun x hx => h x (List.mem_cons_of_mem e hx)
    simp [List.any_cons, he, hr]

private theorem filterMap_map_embed {f : FEvent → Option Nat} {g : BaseEvent → Option Nat}
    (h : ∀ e, f (embed e) = g e) :
    ∀ t : List BaseEvent, (t.map embed).filterMap f = t.filterMap g := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.filterMap_cons, h e, ih]

private theorem filterMap_map_embed_on {f : FEvent → Option Nat} {g : BaseEvent → Option Nat} :
    ∀ {t : List BaseEvent}, (∀ e ∈ t, f (embed e) = g e) →
      (t.map embed).filterMap f = t.filterMap g := by
  intro t
  induction t with
  | nil => intro _; rfl
  | cons e rest ih =>
    intro h
    have he := h e (List.mem_cons_self ..)
    have hr := ih fun x hx => h x (List.mem_cons_of_mem e hx)
    simp [List.filterMap_cons, he, hr]

private theorem filter_map_embed_on {p : FEvent → Bool} {q : BaseEvent → Bool} :
    ∀ {t : List BaseEvent}, (∀ e ∈ t, p (embed e) = q e) →
      (t.map embed).filter p = (t.filter q).map embed := by
  intro t
  induction t with
  | nil => intro _; rfl
  | cons e rest ih =>
    intro h
    have he := h e (List.mem_cons_self ..)
    have hr := ih fun x hx => h x (List.mem_cons_of_mem e hx)
    cases hq : q e with
    | false => simp [he, hq, hr]
    | true => simp [he, hq, hr]

private theorem positionsFrom_map_embed {p : FEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ (t : List BaseEvent) (k : Nat),
      positionsFrom k p (t.map embed) = TaskTraceWrites.positionsFrom k q t := by
  intro t
  induction t with
  | nil => intro k; rfl
  | cons e rest ih =>
    intro k
    simp only [List.map_cons, positionsFrom, TaskTraceWrites.positionsFrom, h e, ih]

private theorem positions_map_embed {p : FEvent → Bool} {q : BaseEvent → Bool}
    (h : ∀ e, p (embed e) = q e) (t : List BaseEvent) :
    positions (t.map embed) p = TaskTraceWrites.positions t q :=
  positionsFrom_map_embed h t 0

private theorem establishedReads_map_embed (buffer : Nat) :
    ∀ (t : List BaseEvent) (current : Option Nat),
      establishedReads buffer current (t.map embed)
        = TaskTraceWrites.establishedReads buffer current t := by
  intro t
  induction t with
  | nil => intro current; rfl
  | cons e rest ih =>
    intro current
    cases e <;> simp [embed, establishedReads, TaskTraceWrites.establishedReads, ih]

private theorem payloadOf_map_embed (buffer : Nat) (t : List BaseEvent) :
    payloadOf (t.map embed) buffer = TaskTraceWrites.payloadOf t buffer := by
  unfold payloadOf TaskTraceWrites.payloadOf
  rw [filter_map_embed_on (q := TaskTraceWrites.isAllocationOf buffer)
      (fun e _ => by cases e <;> rfl)]
  cases h : t.filter (TaskTraceWrites.isAllocationOf buffer) with
  | nil => rfl
  | cons e rest => cases e <;> rfl

private theorem isAllocationOf_embed (b : Nat) (e : BaseEvent) :
    isAllocationOf b (embed e) = TaskTraceWrites.isAllocationOf b e := by cases e <;> rfl

private theorem isReleaseOf_embed (b : Nat) (e : BaseEvent) :
    isReleaseOf b (embed e) = TaskTraceWrites.isReleaseOf b e := by cases e <;> rfl

private theorem isWriteOf_embed (b : Nat) (e : BaseEvent) :
    isWriteOf b (embed e) = TaskTraceWrites.isWriteOf b e := by cases e <;> rfl

private theorem mentions_embed (b : Nat) (e : BaseEvent) :
    mentions b (embed e) = TaskTraceWrites.mentions b e := by
  simp [mentions, TaskTraceWrites.mentions, bufferOf_embed]

private theorem isCreationOf_embed (c : Nat) (e : BaseEvent) :
    isCreationOf c (embed e) = TaskTraceWrites.isCreationOf c e := by cases e <;> rfl

private theorem isJoinOf_embed (c : Nat) (e : BaseEvent) :
    isJoinOf c (embed e) = TaskTraceWrites.isJoinOf c e := by cases e <;> rfl

private theorem isCompletionOf_embed (c : Nat) (e : BaseEvent) :
    isCompletionOf c (embed e) = TaskTraceWrites.isCompletionOf c e := by cases e <;> rfl

private theorem isAbout_embed (c : Nat) (e : BaseEvent) :
    isAbout c (embed e) = TaskTraceWrites.isAbout c e := by
  simp [isAbout, TaskTraceWrites.isAbout, subjectOf_embed]

private theorem isAboutNonReturn_embed (c : Nat) (e : BaseEvent) :
    (isAbout c (embed e) && !isReturn (embed e))
      = (TaskTraceWrites.isAbout c e && !TaskTraceWrites.isReturn e) := by
  rw [isAbout_embed]
  cases e <;> rfl

private theorem duplicateAllocationFlag_embed (t : List BaseEvent) :
    duplicateAllocationFlag (t.map embed) = TaskTraceWrites.duplicateAllocationFlag t := by
  unfold duplicateAllocationFlag TaskTraceWrites.duplicateAllocationFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b)]

private theorem unallocatedUseFlag_embed (t : List BaseEvent) :
    unallocatedUseFlag (t.map embed) = TaskTraceWrites.unallocatedUseFlag t := by
  unfold unallocatedUseFlag TaskTraceWrites.unallocatedUseFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b)]

private theorem allocationOrderFlag_embed (t : List BaseEvent) :
    allocationOrderFlag (t.map embed) = TaskTraceWrites.allocationOrderFlag t := by
  unfold allocationOrderFlag TaskTraceWrites.allocationOrderFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (mentions_embed b)]
  rfl

private theorem payloadFlag_embed (t : List BaseEvent) :
    payloadFlag (t.map embed) = TaskTraceWrites.payloadFlag t := by
  unfold payloadFlag TaskTraceWrites.payloadFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [any_map_embed (isWriteOf_embed b), establishedReads_map_embed, payloadOf_map_embed]
  cases t.any (TaskTraceWrites.isWriteOf b) with
  | true => rfl
  | false =>
    cases TaskTraceWrites.payloadOf t b with
    | none => rfl
    | some payload =>
      exact any_map_embed
        (q := fun event => match event with
          | .read _ candidate value => candidate == b && value != payload
          | _ => false)
        (fun e => by cases e <;> rfl) t

private theorem duplicateReleaseFlag_embed (t : List BaseEvent) :
    duplicateReleaseFlag (t.map embed) = TaskTraceWrites.duplicateReleaseFlag t := by
  unfold duplicateReleaseFlag TaskTraceWrites.duplicateReleaseFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isReleaseOf_embed b)]

private theorem releaseOrderFlag_embed (t : List BaseEvent) :
    releaseOrderFlag (t.map embed) = TaskTraceWrites.releaseOrderFlag t := by
  unfold releaseOrderFlag TaskTraceWrites.releaseOrderFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isReleaseOf_embed b), positions_map_embed (mentions_embed b)]
  rfl

private theorem unreleasedBufferFlag_embed (t : List BaseEvent) :
    unreleasedBufferFlag (t.map embed) = TaskTraceWrites.unreleasedBufferFlag t := by
  unfold unreleasedBufferFlag TaskTraceWrites.unreleasedBufferFlag
  rw [filterMap_map_embed bufferOf_embed]
  refine any_congr fun b _ => ?_
  rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (isReleaseOf_embed b)]

private theorem duplicateCreationFlag_embed (t : List BaseEvent) :
    duplicateCreationFlag (t.map embed) = TaskTraceWrites.duplicateCreationFlag t := by
  unfold duplicateCreationFlag TaskTraceWrites.duplicateCreationFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c)]

private theorem unknownChildFlag_embed (t : List BaseEvent) :
    unknownChildFlag (t.map embed) = TaskTraceWrites.unknownChildFlag t := by
  unfold unknownChildFlag TaskTraceWrites.unknownChildFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c)]

private theorem creationOrderFlag_embed (t : List BaseEvent) :
    creationOrderFlag (t.map embed) = TaskTraceWrites.creationOrderFlag t := by
  unfold creationOrderFlag TaskTraceWrites.creationOrderFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isAbout_embed c)]
  rfl

private theorem duplicateJoinFlag_embed (t : List BaseEvent) :
    duplicateJoinFlag (t.map embed) = TaskTraceWrites.duplicateJoinFlag t := by
  unfold duplicateJoinFlag TaskTraceWrites.duplicateJoinFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c)]

private theorem unjoinedChildFlag_embed (t : List BaseEvent) :
    unjoinedChildFlag (t.map embed) = TaskTraceWrites.unjoinedChildFlag t := by
  unfold unjoinedChildFlag TaskTraceWrites.unjoinedChildFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isJoinOf_embed c)]

private theorem completionOrderFlag_embed (t : List BaseEvent) :
    completionOrderFlag (t.map embed) = TaskTraceWrites.completionOrderFlag t := by
  unfold completionOrderFlag TaskTraceWrites.completionOrderFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c), positions_map_embed (isCompletionOf_embed c)]
  rfl

private theorem activityAfterJoinFlag_embed (t : List BaseEvent) :
    activityAfterJoinFlag (t.map embed) = TaskTraceWrites.activityAfterJoinFlag t := by
  unfold activityAfterJoinFlag TaskTraceWrites.activityAfterJoinFlag
  rw [filterMap_map_embed subjectOf_embed]
  refine any_congr fun c _ => ?_
  rw [positions_map_embed (isJoinOf_embed c), positions_map_embed (isAboutNonReturn_embed c)]
  rfl

private theorem loanFlag_embed (t : List BaseEvent) :
    loanFlag (t.map embed) = TaskTraceWrites.loanFlag t := by
  unfold loanFlag TaskTraceWrites.loanFlag
  refine any_map_embed (fun e => ?_) t
  cases e with
  | loaned borrower buffer =>
    dsimp only [embed]
    rw [positions_map_embed (p := isLoanEventOf borrower buffer)
          (q := TaskTraceWrites.isLoanEventOf borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isReadBy borrower buffer)
          (q := TaskTraceWrites.isReadBy borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isReturnEventOf borrower buffer)
          (q := TaskTraceWrites.isReturnEventOf borrower buffer)
          (fun e => by cases e <;> rfl),
        positions_map_embed (p := isJoinOf borrower)
          (q := TaskTraceWrites.isJoinOf borrower)
          (fun e => by cases e <;> rfl)]
    rfl
  | _ => rfl

private theorem rootResultFlag_embed (t : List BaseEvent) :
    rootResultFlag (t.map embed) = TaskTraceWrites.rootResultFlag t := by
  unfold rootResultFlag TaskTraceWrites.rootResultFlag
  rw [positions_map_embed
        (p := fun event => match event with | .completed task _ => task == 0 | _ => false)
        (q := fun event => match event with | .completed task _ => task == 0 | _ => false)
        (fun e => by cases e <;> rfl),
      List.length_map]
  rfl

private theorem checkOrder_map_embed (t : List BaseEvent) :
    checkOrder (t.map embed) = TaskTraceWrites.checkOrder t := by
  unfold checkOrder orderChecks TaskTraceWrites.checkOrder TaskTraceWrites.orderChecks
  rw [duplicateAllocationFlag_embed, unallocatedUseFlag_embed,
    allocationOrderFlag_embed, payloadFlag_embed, duplicateReleaseFlag_embed,
    releaseOrderFlag_embed, unreleasedBufferFlag_embed,
    duplicateCreationFlag_embed, unknownChildFlag_embed,
    creationOrderFlag_embed, duplicateJoinFlag_embed, unjoinedChildFlag_embed,
    completionOrderFlag_embed, activityAfterJoinFlag_embed, loanFlag_embed,
    rootResultFlag_embed]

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
    ∀ t : List BaseEvent, hasDuplicate (t.map embed) = TaskTraceWrites.hasDuplicate t := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih =>
    simp only [List.map_cons, hasDuplicate, TaskTraceWrites.hasDuplicate,
      contains_map_embed, ih]

private theorem unattributable_map_embed_of_not_cf {t : List BaseEvent}
    (h : t.all (fun e => !isBaseCreationFailed e) = true) :
    unattributable (t.map embed) = TaskTraceWrites.unattributable t := by
  unfold unattributable TaskTraceWrites.unattributable
  refine any_map_embed_on fun e he => ?_
  have hcf : isBaseCreationFailed e = false := by
    have := List.all_eq_true.mp h e he
    simpa using this
  rw [actorOf_embed_of_not_cf hcf]

private theorem projection_map_embed_of_not_cf {t : List BaseEvent}
    (h : t.all (fun e => !isBaseCreationFailed e) = true) (a : Nat) :
    projection (t.map embed) a = (TaskTraceWrites.projection t a).map embed := by
  unfold projection TaskTraceWrites.projection
  refine filter_map_embed_on fun e he => ?_
  have hcf : isBaseCreationFailed e = false := by
    have := List.all_eq_true.mp h e he
    simpa using this
  rw [actorOf_embed_of_not_cf hcf]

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

theorem declare_agrees_on_creation_failure_free_embedded
    {t : List BaseEvent} (ht : t.all (fun e => !isBaseCreationFailed e) = true) :
    declare (t.map embed) = TaskTraceWrites.declare t := by
  unfold declare TaskTraceWrites.declare
  rw [unattributable_map_embed_of_not_cf ht, hasDuplicate_map_embed, checkOrder_map_embed]

theorem relate_agrees_on_creation_failure_free_embedded
    {reference observed : List BaseEvent}
    (href : reference.all (fun e => !isBaseCreationFailed e) = true)
    (hobs : observed.all (fun e => !isBaseCreationFailed e) = true) :
    relate (reference.map embed) (observed.map embed)
      = TaskTraceWrites.relate reference observed := by
  have h3 : ((observed.map embed).length != (reference.map embed).length
      || (observed.map embed).any fun event => !(reference.map embed).contains event)
      = (observed.length != reference.length
      || observed.any fun event => !reference.contains event) := by
    rw [List.length_map, List.length_map,
      any_map_embed (fun e => by rw [contains_map_embed]) observed]
  have h4 : ((sortNats ((reference.map embed).filterMap actorOf)).any
      fun actor => projection (observed.map embed) actor
        != projection (reference.map embed) actor)
      = ((sortNats (reference.filterMap TaskTraceWrites.actorOf)).any
      fun actor => TaskTraceWrites.projection observed actor
        != TaskTraceWrites.projection reference actor) := by
    rw [filterMap_map_embed_on fun e he => by
      have hcf : isBaseCreationFailed e = false := by
        simpa using List.all_eq_true.mp href e he
      exact actorOf_embed_of_not_cf hcf]
    refine any_congr fun a _ => ?_
    rw [projection_map_embed_of_not_cf hobs a, projection_map_embed_of_not_cf href a,
      mapEmbed_bne]
  unfold relate TaskTraceWrites.relate
  rw [unattributable_map_embed_of_not_cf hobs, hasDuplicate_map_embed, h3, h4,
    checkOrder_map_embed]

private theorem encodeOutcome_embed (o : Outcome) :
    encodeOutcome (embedOutcome o) = TaskTraceRelation.encodeOutcome o := by
  cases o <;> rfl

private theorem encodeEvent_embed (e : BaseEvent) :
    encodeEvent (embed e) = TaskTraceWrites.encodeEvent e := by
  cases e with
  | completed task o => simp [embed, encodeEvent, TaskTraceWrites.encodeEvent, encodeOutcome_embed]
  | _ => rfl

/-- Every pre-existing trace digest is preserved unconditionally. -/
theorem mixTrace_agrees_on_the_embedded_alphabet (t : List BaseEvent) :
    mixTrace (t.map embed) = TaskTraceWrites.mixTrace t := by
  unfold mixTrace TaskTraceWrites.mixTrace
  suffices h : ∀ (s : List BaseEvent) (accumulator : Nat),
      (s.map embed).foldl (fun a e => mix a (encodeEvent e)) accumulator
        = s.foldl (fun a e => mix a (TaskTraceWrites.encodeEvent e)) accumulator from
    h t traceSeed
  intro s
  induction s with
  | nil => intro accumulator; rfl
  | cons e rest ih =>
    intro accumulator
    simp only [List.map_cons, List.foldl_cons, encodeEvent_embed, ih]

private theorem verdictDigest_map_embed_of_not_cf {reference : List BaseEvent}
    (href : reference.all (fun e => !isBaseCreationFailed e) = true) :
    ∀ {traces : List (List BaseEvent)},
      (∀ tr ∈ traces, tr.all (fun e => !isBaseCreationFailed e) = true) →
      verdictDigest (reference.map embed) (traces.map (·.map embed))
        = TaskTraceWrites.verdictDigest reference traces := by
  intro traces htraces
  unfold verdictDigest TaskTraceWrites.verdictDigest
  suffices h : ∀ (ds : List (List BaseEvent))
      (_ : ∀ tr ∈ ds, tr.all (fun e => !isBaseCreationFailed e) = true)
      (accumulator : Nat),
      (ds.map (·.map embed)).foldl
        (fun a trace => (a * domainMul + relate (reference.map embed) trace + 1) % modulus)
        accumulator
      = ds.foldl
        (fun a trace => (a * domainMul + TaskTraceWrites.relate reference trace + 1) % modulus)
        accumulator from
    h traces htraces domainSeed
  intro ds
  induction ds with
  | nil => intro _ accumulator; rfl
  | cons d rest ih =>
    intro hds accumulator
    have hd := hds d (List.mem_cons_self ..)
    have hrest : ∀ tr ∈ rest, tr.all (fun e => !isBaseCreationFailed e) = true :=
      fun tr htr => hds tr (List.mem_cons_of_mem d htr)
    simp only [List.map_cons, List.foldl_cons,
      relate_agrees_on_creation_failure_free_embedded href hd, ih hrest]

private theorem d1_ref_not_cf :
    (TaskTraceRelation.roundTrip.map TaskTraceWrites.embed).all
      (fun e => !isBaseCreationFailed e) = true := by decide

private theorem d1_traces_not_cf :
    (TaskTraceRelation.domainOne.map (·.map TaskTraceWrites.embed)).all
      (fun tr => tr.all (fun e => !isBaseCreationFailed e)) = true := by decide

/-- The pinned D1 verdict digest transfers onto the extended relation from
`TaskTraceWrites.the_pinned_domain_one_verdicts_are_carried`. -/
theorem the_pinned_domain_one_verdicts_are_carried :
    verdictDigest ((TaskTraceRelation.roundTrip.map TaskTraceWrites.embed).map embed)
      ((TaskTraceRelation.domainOne.map (·.map TaskTraceWrites.embed)).map (·.map embed))
      = 6242011289262393457 := by
  rw [verdictDigest_map_embed_of_not_cf d1_ref_not_cf
        (fun tr htr => List.all_eq_true.mp d1_traces_not_cf tr htr)]
  exact TaskTraceWrites.the_pinned_domain_one_verdicts_are_carried

/-- Every extension-free trace of `FEvent` is the image of a `creationFailed`-free
`TaskTraceWrites.Event` trace. -/
theorem extension_free_traces_are_embedded :
    ∀ {t : List FEvent}, t.all (fun e => !isExtensionEvent e) = true →
      ∃ s : List BaseEvent, t = s.map embed ∧ s.all (fun e => !isBaseCreationFailed e) = true := by
  intro t
  induction t with
  | nil => intro _; exact ⟨[], rfl, rfl⟩
  | cons e rest ih =>
    intro h
    have hparts : (!isExtensionEvent e) = true ∧ rest.all (fun e => !isExtensionEvent e) = true := by
      simpa [List.all_cons] using h
    obtain ⟨s, hs, hcf⟩ := ih hparts.2
    cases e with
    | creationFailed _ => simp [isExtensionEvent] at hparts
    | allocated task buffer payload =>
        exact ⟨.allocated task buffer payload :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | allocationFailed task =>
        exact ⟨.allocationFailed task :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | spawned child worker =>
        exact ⟨.spawned child worker :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | read task buffer value =>
        exact ⟨.read task buffer value :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | written task buffer value =>
        exact ⟨.written task buffer value :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | dropped task buffer =>
        exact ⟨.dropped task buffer :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | loaned borrower buffer =>
        exact ⟨.loaned borrower buffer :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | returned borrower buffer =>
        exact ⟨.returned borrower buffer :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | joined child =>
        exact ⟨.joined child :: s, by simp [embed, hs], by simpa [isBaseCreationFailed] using hcf⟩
    | completed task outcome =>
        cases outcome with
        | unit =>
            exact ⟨.completed task .unit :: s, by simp [embed, embedOutcome, hs], by simpa [isBaseCreationFailed] using hcf⟩
        | i32 value =>
            exact ⟨.completed task (.i32 value) :: s, by simp [embed, embedOutcome, hs], by simpa [isBaseCreationFailed] using hcf⟩
        | buffer gen =>
            exact ⟨.completed task (.buffer gen) :: s, by simp [embed, embedOutcome, hs], by simpa [isBaseCreationFailed] using hcf⟩
        | error _ => simp [isExtensionEvent] at hparts
        | errorWithBuffer _ _ => simp [isExtensionEvent] at hparts

/-- **The card's conservativity statement.** A trace without `creationFailed`,
`error`, or `errorWithBuffer` relates exactly as before under
`QCore.TaskTraceWrites.relate`. -/
theorem extension_free_traces_relate_exactly_as_before
    {reference observed : List FEvent}
    (href : reference.all (fun e => !isExtensionEvent e) = true)
    (hobs : observed.all (fun e => !isExtensionEvent e) = true) :
    ∃ r o : List BaseEvent, reference = r.map embed ∧ observed = o.map embed ∧
      relate reference observed = TaskTraceWrites.relate r o := by
  obtain ⟨r, hr, hrcf⟩ := extension_free_traces_are_embedded href
  obtain ⟨o, ho, hocf⟩ := extension_free_traces_are_embedded hobs
  exact ⟨r, o, hr, ho, by rw [hr, ho, relate_agrees_on_creation_failure_free_embedded hrcf hocf]⟩

/-! ## Non-vacuity of every new rule, in both directions -/

/-- Rule 1 (creation failure attributed to root): admitted on a valid run. -/
theorem a_creation_failure_run_is_admitted :
    declare [.allocated 0 1 42, .creationFailed 0, .read 0 1 42,
      .dropped 0 1, .completed 0 (.i32 42)] = 0 := by decide

/-- Rule 1 (refusing direction): reordering `creationFailed` across another
root event violates actor 0's program order (`ActorOrder` = 4). -/
theorem reordering_a_creation_failure_against_parent_order_is_refused :
    relate
      [.allocated 0 1 42, .creationFailed 0, .read 0 1 42, .dropped 0 1, .completed 0 (.i32 42)]
      [.allocated 0 1 42, .read 0 1 42, .creationFailed 0, .dropped 0 1, .completed 0 (.i32 42)]
      = 4 := by decide

/-- Rule 2 (typed error outcomes): admitted on a valid run. -/
theorem a_typed_error_run_is_admitted :
    declare [.spawned 1 1, .completed 1 (.error tagWorkerErrorFailed),
      .joined 1, .completed 0 (.error tagWorkerErrorFailed)] = 0 := by decide

/-- Rule 2 (refusing direction): a mismatched error tag refuses with
`EventMultisetMismatch` = 3. -/
theorem a_mismatched_error_tag_is_refused :
    relate
      [.spawned 1 1, .completed 1 (.error tagWorkerErrorFailed),
        .joined 1, .completed 0 (.error tagWorkerErrorFailed)]
      [.spawned 1 1, .completed 1 (.error tagAllocError),
        .joined 1, .completed 0 (.error tagWorkerErrorFailed)]
      = 3 := by decide

/-- Rule 3 (error-with-buffer payload): admitted when the carried buffer is
allocated before and released after. -/
theorem an_error_payload_run_is_admitted :
    declare [.allocated 0 1 42, .spawned 1 1,
      .completed 1 (.errorWithBuffer tagRecoveryFailed 1),
      .joined 1, .read 0 1 42, .dropped 0 1, .completed 0 (.i32 42)] = 0 := by decide

/-- Rule 3 (refusing direction 1): omitting the release of a buffer carried in
`errorWithBuffer` refuses with `UnreleasedBuffer` = 11. -/
theorem an_unreleased_error_payload_is_refused :
    declare [.allocated 0 1 42, .spawned 1 1,
      .completed 1 (.errorWithBuffer tagRecoveryFailed 1),
      .joined 1, .read 0 1 42, .completed 0 (.i32 42)] = 11 := by decide

/-- Rule 3 (refusing direction 2): returning `errorWithBuffer` after the
carried buffer was already released refuses with `ReleaseOrder` = 10. -/
theorem an_error_payload_after_release_is_refused :
    declare [.allocated 0 1 42, .dropped 0 1, .spawned 1 1,
      .completed 1 (.errorWithBuffer tagRecoveryFailed 1),
      .joined 1, .completed 0 (.i32 42)] = 10 := by decide

/-! ## General extraction & closure toolkit for proof legs -/

theorem unattributable_always_false (events : List FEvent) :
    unattributable events = false := by
  unfold unattributable
  induction events with
  | nil => rfl
  | cons e rest ih =>
    have he : (actorOf e).isNone = false := by cases e <;> rfl
    simp [List.any_cons, he, ih]

theorem admitted_traces_have_distinct_occurrences (reference observed : List FEvent)
    (h : relate reference observed = 0) : hasDuplicate observed = false := by
  have hu := unattributable_always_false observed
  by_cases hd : hasDuplicate observed = true
  · simp [relate, hu, hd] at h
  · simpa using hd

theorem admitted_traces_have_same_length (reference observed : List FEvent)
    (h : relate reference observed = 0) : observed.length = reference.length := by
  have hu := unattributable_always_false observed
  have hd := admitted_traces_have_distinct_occurrences reference observed h
  refine Decidable.byContradiction fun hne => ?_
  simp [relate, hu, hd, hne] at h

theorem admitted_traces_subset (reference observed : List FEvent)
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

theorem admitted_traces_preserve_projection (reference observed : List FEvent)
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

theorem admitted_traces_satisfy_checkOrder (reference observed : List FEvent)
    (h : relate reference observed = 0) : checkOrder observed = 0 := by
  have hu := unattributable_always_false observed
  have hd := admitted_traces_have_distinct_occurrences reference observed h
  simp only [relate, hu, hd, Bool.false_eq_true, ite_false] at h
  split at h
  · exact absurd h (by decide)
  · split at h
    · exact absurd h (by decide)
    · exact h

theorem countP_congr_on {p q : FEvent → Bool} :
    ∀ {t : List FEvent}, (∀ e ∈ t, p e = q e) → t.countP p = t.countP q := by
  intro t
  induction t with
  | nil => intro _; rfl
  | cons a rest ih =>
    intro h
    have ha := h a (List.mem_cons_self ..)
    have hr := ih fun e he => h e (List.mem_cons_of_mem a he)
    simp [List.countP_cons, ha, hr]

theorem countP_beq_le_one_of_no_duplicates :
    ∀ {t : List FEvent}, hasDuplicate t = false →
      ∀ x : FEvent, t.countP (· == x) ≤ 1 := by
  intro t
  induction t with
  | nil => intro _ x; simp
  | cons a rest ih =>
    intro h x
    have hparts : a ∉ rest ∧ hasDuplicate rest = false := by
      simpa [hasDuplicate, Bool.or_eq_false_iff] using h
    by_cases hax : a = x
    · subst hax
      have hz : rest.countP (· == a) = 0 := by
        rw [List.countP_eq_zero]
        intro e he heq
        exact hparts.1 (eq_of_beq heq ▸ he)
      simp [hz]
    · have hrest := ih hparts.2 x
      have hne : (a == x) = false := by simpa using hax
      simp [hne]
      omega

theorem countP_eq_one_of_unique_witness {reference : List FEvent}
    {p : FEvent → Bool} {x : FEvent} {t : List FEvent}
    (hax : ∀ e ∈ reference, p e = (e == x))
    (hsub : ∀ e ∈ t, e ∈ reference)
    (hdup : hasDuplicate t = false)
    (hmem : x ∈ t) : t.countP p = 1 := by
  have hagree : t.countP p = t.countP (· == x) :=
    countP_congr_on fun e he => hax e (hsub e he)
  have hle := countP_beq_le_one_of_no_duplicates hdup x
  have hge : t.countP (· == x) ≠ 0 := fun hzero =>
    (List.countP_eq_zero.mp hzero x hmem) (by simp)
  omega

theorem mem_of_mem_projection {t : List FEvent} {a : Nat} {x : FEvent}
    (h : x ∈ projection t a) : x ∈ t :=
  (List.mem_filter.mp h).1

theorem sublist_of_projection {t : List FEvent} {a : Nat} :
    (projection t a).Sublist t :=
  List.filter_sublist

/-- Single-actor closure: if every event of `reference` has actor `0`, then any
admitted rendering of `reference` is literally `reference`. -/
theorem single_actor_admitted_rendering_eq {reference observed : List FEvent}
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

end QCore.TaskTraceFailures
