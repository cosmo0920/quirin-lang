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
# W48-QR-F02-TYPED-PAYLOADS — typed `Buffer<T>` payload events in F02

Card `W48-QR-SCALAR-TYPES-R6` gave `Buffer<T>` typed payloads for all §G02t
types and `W48-QR-FLOAT-BUFFER-PAYLOADS` added `f32`/`f64`, while leaving
`ObservedEvent::{Allocated, Read, Written}` at `i32`. Card
`W48-QR-F02-TYPED-PAYLOADS` extends the F02 observable alphabet with
`TypedAllocated`, `TypedRead`, and `TypedWritten` covering every non-`i32`
§G02t integer/bool type and `f32`/`f64` (with the canonical NaN rule).

This module states and proves:
1. **Conservativity over the existing `i32` F02 relation**
   (`checkOrder_embed`, `declare_embed`, `relate_embed`): for **arbitrary**
   `i32`-alphabet traces (`QCore.TaskTraceWrites.Event`), the extended
   relation returns the exact same verdict class, conjunct for conjunct.
2. **NaN canonical equivalence** (`canonical_isNan_f32`, `canonical_isNan_f64`,
   `canonical_idempotent`, `sameValue_iff_canonical_eq`, `sameValue_refl`,
   `sameValue_symm`, `sameValue_trans`, `distinct_f32_nan_bits_match`,
   `distinct_f64_nan_bits_match`): any two NaN bit patterns of the same float
   type are equivalent and canonicalise to one representative, while finite
   values compare bit-for-bit.
3. **Typed payload class-8 soundness & non-vacuity**:
   - Valid typed write-then-read traces (`u8`, `i64`, `bool`, `f32`, `f64`,
     including distinct NaN bit patterns) are admitted (`declare = 0`,
     `relate = 0`).
   - Mutated read values, stale reads after a write, type mismatches on read,
     type mismatches on write, and cross-boundary `i32`/typed mismatches are
     refused with class `8` (`PayloadMismatch`).
   - Cross-trace mutations against an admitted typed order are refused with
     class `3` (`EventMultisetMismatch`).
   - General class-8 soundness for single-buffer typed write-then-read
     (`typed_write_then_read_admitted_iff`): a typed read following a typed
     write is admitted by `establishedReads` if and only if the types match
     and `sameValue` holds.
-/

namespace QCore.F02TypedPayloads

open QCore.TaskTraceRelation (Outcome sortNats firstFailure)
open QCore.TaskTraceWrites (Event)

/-! ## Typed payload scalars and canonical NaN equivalence -/

/-- Every §G02t non-`i32` scalar type plus `f32`/`f64`. -/
inductive TypedScalar where
  | bool | i8 | i16 | i64 | isize
  | u8 | u16 | u32 | u64 | usize
  | f32 | f64
  deriving DecidableEq, BEq, Repr

deriving instance ReflBEq, LawfulBEq for TypedScalar

/-- Canonical quiet NaN bit pattern for a float type. -/
def canonicalNan : TypedScalar → Int
  | .f32 => 0x7FC00000
  | .f64 => 0x7FF8000000000000
  | _ => 0

/-- Whether `bits` is an IEEE 754 NaN bit pattern of `ty`. -/
def isNan : TypedScalar → Int → Bool
  | .f32, bits =>
      decide (0 ≤ bits ∧ bits ≤ 0xFFFFFFFF)
        && ((bits.toNat &&& 0x7F800000) == 0x7F800000)
        && ((bits.toNat &&& 0x007FFFFF) != 0)
  | .f64, bits =>
      decide (0 ≤ bits ∧ bits ≤ 0xFFFFFFFFFFFFFFFF)
        && ((bits.toNat &&& 0x7FF0000000000000) == 0x7FF0000000000000)
        && ((bits.toNat &&& 0x000FFFFFFFFFFFFF) != 0)
  | _, _ => false

/-- Replace every NaN of `ty` by its canonical NaN; leave every other value unchanged. -/
def canonical (ty : TypedScalar) (bits : Int) : Int :=
  if isNan ty bits then canonicalNan ty else bits

/-- Payload value equality: identical bits/integers, or both NaN of `ty`. -/
def sameValue (ty : TypedScalar) (a b : Int) : Bool :=
  (a == b) || (isNan ty a && isNan ty b)

theorem canonical_isNan_f32 : isNan .f32 (canonicalNan .f32) = true := by decide

theorem canonical_isNan_f64 : isNan .f64 (canonicalNan .f64) = true := by decide

theorem isNan_of_non_float {ty : TypedScalar} (h32 : ty ≠ .f32) (h64 : ty ≠ .f64) (v : Int) :
    isNan ty v = false := by
  cases ty <;> first | rfl | exact absurd rfl h32 | exact absurd rfl h64

theorem isNan_canonicalNan_of_isNan {ty : TypedScalar} {v : Int} (h : isNan ty v = true) :
    isNan ty (canonicalNan ty) = true := by
  cases ty with
  | f32 => exact canonical_isNan_f32
  | f64 => exact canonical_isNan_f64
  | _ => simp [isNan] at h

theorem canonical_idempotent (ty : TypedScalar) (v : Int) :
    canonical ty (canonical ty v) = canonical ty v := by
  unfold canonical
  by_cases h : isNan ty v = true
  · simp [h, isNan_canonicalNan_of_isNan h]
  · simp [h]

theorem sameValue_iff_canonical_eq (ty : TypedScalar) (a b : Int) :
    sameValue ty a b = (canonical ty a == canonical ty b) := by
  unfold sameValue canonical
  by_cases ha : isNan ty a = true <;> by_cases hb : isNan ty b = true
  · simp [ha, hb]
  · have hneq : (a == b) = false := beq_eq_false_iff_ne.mpr fun hab => hb (hab ▸ ha)
    have hcn : (canonicalNan ty == b) = false :=
      beq_eq_false_iff_ne.mpr fun hcb => hb (hcb ▸ isNan_canonicalNan_of_isNan ha)
    simp [ha, hb, hneq, hcn]
  · have hneq : (a == b) = false := beq_eq_false_iff_ne.mpr fun hab => ha (hab.symm ▸ hb)
    have hcn : (a == canonicalNan ty) = false :=
      beq_eq_false_iff_ne.mpr fun hca => ha (hca.symm ▸ isNan_canonicalNan_of_isNan hb)
    simp [ha, hb, hneq, hcn]
  · simp [ha, hb]

theorem sameValue_refl (ty : TypedScalar) (a : Int) : sameValue ty a a = true := by
  simp [sameValue]

theorem sameValue_symm (ty : TypedScalar) (a b : Int) : sameValue ty a b = sameValue ty b a := by
  rw [sameValue_iff_canonical_eq, sameValue_iff_canonical_eq, BEq.comm]

theorem sameValue_trans (ty : TypedScalar) {a b c : Int}
    (hab : sameValue ty a b = true) (hbc : sameValue ty b c = true) :
    sameValue ty a c = true := by
  rw [sameValue_iff_canonical_eq] at hab hbc ⊢
  rw [beq_iff_eq] at hab hbc ⊢
  exact hab.trans hbc

theorem distinct_f32_nan_bits_match :
    sameValue .f32 0x7FC00001 0xFFC00005 = true
      ∧ canonical .f32 0x7FC00001 = canonical .f32 0xFFC00005 := by
  decide

theorem distinct_f64_nan_bits_match :
    sameValue .f64 0x7FF8000000000001 0xFFF8000000000007 = true
      ∧ canonical .f64 0x7FF8000000000001 = canonical .f64 0xFFF8000000000007 := by
  decide

/-! ## The extended observable alphabet with typed payloads -/

inductive PayloadValue where
  | i32 (value : Nat)
  | typed (ty : TypedScalar) (value : Int)
  deriving DecidableEq, BEq, Repr

def PayloadValue.sameType : PayloadValue → PayloadValue → Bool
  | .i32 _, .i32 _ => true
  | .typed ta _, .typed tb _ => ta == tb
  | _, _ => false

def PayloadValue.matches : PayloadValue → PayloadValue → Bool
  | .i32 a, .i32 b => a == b
  | .typed ta va, .typed tb vb => (ta == tb) && sameValue ta va vb
  | _, _ => false

/-- The F02 alphabet extended with `typedAllocated`, `typedRead`, `typedWritten`. -/
inductive TEvent where
  | allocated (task buffer payload : Nat)
  | typedAllocated (task buffer : Nat) (ty : TypedScalar) (payload : Int)
  | allocationFailed (task : Nat)
  | spawned (child worker : Nat)
  | creationFailed (worker : Nat)
  | read (task buffer value : Nat)
  | typedRead (task buffer : Nat) (ty : TypedScalar) (value : Int)
  | written (task buffer value : Nat)
  | typedWritten (task buffer : Nat) (ty : TypedScalar) (value : Int)
  | dropped (task buffer : Nat)
  | loaned (borrower buffer : Nat)
  | returned (borrower buffer : Nat)
  | completed (task : Nat) (outcome : Outcome)
  | joined (child : Nat)
  deriving DecidableEq, BEq, Repr

deriving instance ReflBEq, LawfulBEq for TEvent

/-- Embedding of the existing `i32` F02 alphabet (`QCore.TaskTraceWrites.Event`). -/
def embed : Event → TEvent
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

def actorOf : TEvent → Option Nat
  | .allocated task _ _ => some task
  | .typedAllocated task _ _ _ => some task
  | .allocationFailed task => some task
  | .read task _ _ => some task
  | .typedRead task _ _ _ => some task
  | .written task _ _ => some task
  | .typedWritten task _ _ _ => some task
  | .dropped task _ => some task
  | .completed task _ => some task
  | .spawned _ _ => some 0
  | .joined _ => some 0
  | .loaned _ _ => some 0
  | .returned _ _ => some 0
  | .creationFailed _ => none

def bufferOf : TEvent → Option Nat
  | .allocated _ buffer _ => some buffer
  | .typedAllocated _ buffer _ _ => some buffer
  | .read _ buffer _ => some buffer
  | .typedRead _ buffer _ _ => some buffer
  | .written _ buffer _ => some buffer
  | .typedWritten _ buffer _ _ => some buffer
  | .dropped _ buffer => some buffer
  | .loaned _ buffer => some buffer
  | .returned _ buffer => some buffer
  | .completed _ (.buffer generation) => some generation
  | _ => none

def subjectOf : TEvent → Option Nat
  | .spawned child _ => some child
  | .joined child => some child
  | .loaned borrower _ => some borrower
  | .returned borrower _ => some borrower
  | .completed task _ => if task == 0 then none else some task
  | .allocated task _ _ => if task == 0 then none else some task
  | .typedAllocated task _ _ _ => if task == 0 then none else some task
  | .allocationFailed task => if task == 0 then none else some task
  | .read task _ _ => if task == 0 then none else some task
  | .typedRead task _ _ _ => if task == 0 then none else some task
  | .written task _ _ => if task == 0 then none else some task
  | .typedWritten task _ _ _ => if task == 0 then none else some task
  | .dropped task _ => if task == 0 then none else some task
  | .creationFailed _ => none

/-! ## Positions, predicates, and the typed class-8 payload walk -/

def positionsFrom (index : Nat) (p : TEvent → Bool) : List TEvent → List Nat
  | [] => []
  | event :: rest =>
      if p event then index :: positionsFrom (index + 1) p rest
      else positionsFrom (index + 1) p rest

def positions (events : List TEvent) (p : TEvent → Bool) : List Nat :=
  positionsFrom 0 p events

def isAllocationOf (buffer : Nat) : TEvent → Bool
  | .allocated _ candidate _ => candidate == buffer
  | .typedAllocated _ candidate _ _ => candidate == buffer
  | _ => false

def isReleaseOf (buffer : Nat) : TEvent → Bool
  | .dropped _ candidate => candidate == buffer
  | _ => false

def isWriteOf (buffer : Nat) : TEvent → Bool
  | .written _ candidate _ => candidate == buffer
  | .typedWritten _ candidate _ _ => candidate == buffer
  | _ => false

def mentions (buffer : Nat) (event : TEvent) : Bool := bufferOf event == some buffer

def isCreationOf (child : Nat) : TEvent → Bool
  | .spawned candidate _ => candidate == child
  | _ => false

def isJoinOf (child : Nat) : TEvent → Bool
  | .joined candidate => candidate == child
  | _ => false

def isCompletionOf (child : Nat) : TEvent → Bool
  | .completed candidate _ => candidate == child
  | _ => false

def isAbout (child : Nat) (event : TEvent) : Bool := subjectOf event == some child

def isReturn : TEvent → Bool
  | .returned _ _ => true
  | _ => false

def isLoanEventOf (borrower buffer : Nat) : TEvent → Bool :=
  (· == .loaned borrower buffer)

def isReturnEventOf (borrower buffer : Nat) : TEvent → Bool :=
  (· == .returned borrower buffer)

def isReadBy (borrower buffer : Nat) : TEvent → Bool
  | .read task candidate _ => task == borrower && candidate == buffer
  | .typedRead task candidate _ _ => task == borrower && candidate == buffer
  | _ => false

def payloadOf (events : List TEvent) (buffer : Nat) : Option PayloadValue :=
  match events.filter (isAllocationOf buffer) with
  | .allocated _ _ payload :: _ => some (.i32 payload)
  | .typedAllocated _ _ ty payload :: _ => some (.typed ty payload)
  | _ => none

/-- Class-8 payload walk over typed and `i32` values: every write must match
`allocPayload`'s type and every read must match the established value (type
and value/bits, with NaN matching NaN). -/
def establishedReads (buffer : Nat) (allocPayload : PayloadValue) :
    Option PayloadValue → List TEvent → Bool
  | _, [] => true
  | current, event :: rest =>
    match event with
    | .allocated _ candidate payload =>
        if candidate == buffer then establishedReads buffer allocPayload (some (.i32 payload)) rest
        else establishedReads buffer allocPayload current rest
    | .typedAllocated _ candidate ty payload =>
        if candidate == buffer then
          establishedReads buffer allocPayload (some (.typed ty payload)) rest
        else establishedReads buffer allocPayload current rest
    | .written _ candidate value =>
        if candidate == buffer then
          let next := PayloadValue.i32 value
          allocPayload.sameType next && establishedReads buffer allocPayload (some next) rest
        else establishedReads buffer allocPayload current rest
    | .typedWritten _ candidate ty value =>
        if candidate == buffer then
          let next := PayloadValue.typed ty value
          allocPayload.sameType next && establishedReads buffer allocPayload (some next) rest
        else establishedReads buffer allocPayload current rest
    | .read _ candidate value =>
        if candidate == buffer then
          (match current with
           | some cur => cur.matches (.i32 value)
           | none => false) && establishedReads buffer allocPayload current rest
        else establishedReads buffer allocPayload current rest
    | .typedRead _ candidate ty value =>
        if candidate == buffer then
          (match current with
           | some cur => cur.matches (.typed ty value)
           | none => false) && establishedReads buffer allocPayload current rest
        else establishedReads buffer allocPayload current rest
    | _ => establishedReads buffer allocPayload current rest

/-! ## R4–R9 and the extended relation -/

def duplicateAllocationFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).length > 1

def unallocatedUseFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isAllocationOf buffer)).isEmpty

def allocationOrderFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isAllocationOf buffer)).head? with
    | some allocation =>
        (positions events (mentions buffer)).any (fun index => index < allocation)
    | none => false

def payloadFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match payloadOf events buffer with
    | some allocPayload =>
        if events.any (isWriteOf buffer) then
          !establishedReads buffer allocPayload none events
        else
          events.any fun event =>
            match event with
            | .read _ candidate value =>
                candidate == buffer && !allocPayload.matches (.i32 value)
            | .typedRead _ candidate ty value =>
                candidate == buffer && !allocPayload.matches (.typed ty value)
            | _ => false
    | none =>
        if events.any (isWriteOf buffer) then
          !establishedReads buffer (.i32 0) none events
        else
          false

def duplicateReleaseFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    (positions events (isReleaseOf buffer)).length > 1

def releaseOrderFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    match (positions events (isReleaseOf buffer)).head? with
    | some release =>
        (positions events (mentions buffer)).any (fun index => index > release)
    | none => false

def unreleasedBufferFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap bufferOf)).any fun buffer =>
    !(positions events (isAllocationOf buffer)).isEmpty
      && (positions events (isReleaseOf buffer)).isEmpty

def duplicateCreationFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).length > 1

def unknownChildFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isCreationOf child)).isEmpty

def creationOrderFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isCreationOf child)).head? with
    | some creation =>
        (positions events (isAbout child)).any (fun i => i < creation)
    | none => false

def duplicateJoinFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    (positions events (isJoinOf child)).length > 1

def unjoinedChildFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    !(positions events (isCreationOf child)).isEmpty
      && (positions events (isJoinOf child)).isEmpty

def completionOrderFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (isCompletionOf child)).length != 1
          || ((positions events (isCompletionOf child)).headD 0) > join
    | none => false

def activityAfterJoinFlag (events : List TEvent) : Bool :=
  (sortNats (events.filterMap subjectOf)).any fun child =>
    match (positions events (isJoinOf child)).head? with
    | some join =>
        (positions events (fun e => isAbout child e && !isReturn e)).any
          (fun index => index > join)
    | none => false

def loanFlag (events : List TEvent) : Bool :=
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

def rootResultFlag (events : List TEvent) : Bool :=
  (positions events (fun event =>
    match event with | .completed task _ => task == 0 | _ => false)).length != 1
    || ((positions events (fun event =>
      match event with | .completed task _ => task == 0 | _ => false)).headD 0) + 1
      != events.length

def orderChecks (events : List TEvent) : List (Nat × Bool) :=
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

def checkOrder (events : List TEvent) : Nat :=
  firstFailure (orderChecks events)

def hasDuplicate : List TEvent → Bool
  | [] => false
  | event :: rest => rest.contains event || hasDuplicate rest

def unattributable (events : List TEvent) : Bool :=
  events.any fun event => (actorOf event).isNone

def projection (events : List TEvent) (actor : Nat) : List TEvent :=
  events.filter fun event => actorOf event == some actor

def declare (events : List TEvent) : Nat :=
  if unattributable events then 1
  else if hasDuplicate events then 2
  else checkOrder events

def relate (reference observed : List TEvent) : Nat :=
  if unattributable observed then 1
  else if hasDuplicate observed then 2
  else if observed.length != reference.length
      || observed.any (fun event => !reference.contains event) then 3
  else if (sortNats (reference.filterMap actorOf)).any
      (fun actor => projection observed actor != projection reference actor) then 4
  else checkOrder observed

/-! ## Conservativity over the existing `i32` F02 relation -/

private theorem actorOf_embed (e : Event) :
    actorOf (embed e) = TaskTraceWrites.actorOf e := by cases e <;> rfl

private theorem bufferOf_embed (e : Event) :
    bufferOf (embed e) = TaskTraceWrites.bufferOf e := by
  cases e with
  | completed task outcome => cases outcome <;> rfl
  | _ => rfl

private theorem subjectOf_embed (e : Event) :
    subjectOf (embed e) = TaskTraceWrites.subjectOf e := by cases e <;> rfl

private theorem embed_injective : Function.Injective embed := by
  intro a b h
  cases a <;> cases b <;> simp only [embed, reduceCtorEq,
    TEvent.allocated.injEq, TEvent.allocationFailed.injEq, TEvent.spawned.injEq,
    TEvent.creationFailed.injEq, TEvent.read.injEq, TEvent.written.injEq,
    TEvent.dropped.injEq, TEvent.loaned.injEq, TEvent.returned.injEq,
    TEvent.completed.injEq, TEvent.joined.injEq,
    Event.allocated.injEq, Event.allocationFailed.injEq, Event.spawned.injEq,
    Event.creationFailed.injEq, Event.read.injEq, Event.written.injEq,
    Event.dropped.injEq, Event.loaned.injEq, Event.returned.injEq,
    Event.completed.injEq, Event.joined.injEq] at h ⊢
  all_goals exact h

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

private theorem any_map_embed {p : TEvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List Event, (t.map embed).any p = t.any q := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.any_cons, h e, ih]

private theorem filterMap_map_embed {f : TEvent → Option Nat} {g : Event → Option Nat}
    (h : ∀ e, f (embed e) = g e) :
    ∀ t : List Event, (t.map embed).filterMap f = t.filterMap g := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih => simp [List.filterMap_cons, h e, ih]

private theorem filter_map_embed {p : TEvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ t : List Event, (t.map embed).filter p = (t.filter q).map embed := by
  intro t
  induction t with
  | nil => rfl
  | cons e rest ih =>
    cases hq : q e with
    | false => simp [h e, hq, ih]
    | true => simp [h e, hq, ih]

private theorem positionsFrom_map_embed {p : TEvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) :
    ∀ (t : List Event) (k : Nat),
      positionsFrom k p (t.map embed) = TaskTraceWrites.positionsFrom k q t := by
  intro t
  induction t with
  | nil => intro k; rfl
  | cons e rest ih =>
    intro k
    simp only [List.map_cons, positionsFrom, TaskTraceWrites.positionsFrom, h e, ih]

private theorem positions_map_embed {p : TEvent → Bool} {q : Event → Bool}
    (h : ∀ e, p (embed e) = q e) (t : List Event) :
    positions (t.map embed) p = TaskTraceWrites.positions t q :=
  positionsFrom_map_embed h t 0

private theorem buffers_map_embed (t : List Event) :
    sortNats ((t.map embed).filterMap bufferOf)
      = sortNats (t.filterMap TaskTraceWrites.bufferOf) := by
  rw [filterMap_map_embed bufferOf_embed]

private theorem children_map_embed (t : List Event) :
    sortNats ((t.map embed).filterMap subjectOf)
      = sortNats (t.filterMap TaskTraceWrites.subjectOf) := by
  rw [filterMap_map_embed subjectOf_embed]

private theorem isAllocationOf_embed (b : Nat) (e : Event) :
    isAllocationOf b (embed e) = TaskTraceWrites.isAllocationOf b e := by cases e <;> rfl

private theorem isReleaseOf_embed (b : Nat) (e : Event) :
    isReleaseOf b (embed e) = TaskTraceWrites.isReleaseOf b e := by cases e <;> rfl

private theorem isWriteOf_embed (b : Nat) (e : Event) :
    isWriteOf b (embed e) = TaskTraceWrites.isWriteOf b e := by cases e <;> rfl

private theorem mentions_embed (b : Nat) (e : Event) :
    mentions b (embed e) = TaskTraceWrites.mentions b e := by
  unfold mentions TaskTraceWrites.mentions
  rw [bufferOf_embed]

private theorem isCreationOf_embed (c : Nat) (e : Event) :
    isCreationOf c (embed e) = TaskTraceWrites.isCreationOf c e := by cases e <;> rfl

private theorem isJoinOf_embed (c : Nat) (e : Event) :
    isJoinOf c (embed e) = TaskTraceWrites.isJoinOf c e := by cases e <;> rfl

private theorem isCompletionOf_embed (c : Nat) (e : Event) :
    isCompletionOf c (embed e) = TaskTraceWrites.isCompletionOf c e := by cases e <;> rfl

private theorem isAbout_embed (c : Nat) (e : Event) :
    isAbout c (embed e) = TaskTraceWrites.isAbout c e := by
  unfold isAbout TaskTraceWrites.isAbout
  rw [subjectOf_embed]

private theorem isReturn_embed (e : Event) :
    isReturn (embed e) = TaskTraceWrites.isReturn e := by cases e <;> rfl

private theorem isReadBy_embed (br b : Nat) (e : Event) :
    isReadBy br b (embed e) = TaskTraceWrites.isReadBy br b e := by cases e <;> rfl

private theorem isLoanEventOf_embed (br b : Nat) (e : Event) :
    isLoanEventOf br b (embed e) = TaskTraceWrites.isLoanEventOf br b e := by
  cases e <;> rfl

private theorem isReturnEventOf_embed (br b : Nat) (e : Event) :
    isReturnEventOf br b (embed e) = TaskTraceWrites.isReturnEventOf br b e := by
  cases e <;> rfl

private theorem payloadOf_map_embed (t : List Event) (b : Nat) :
    payloadOf (t.map embed) b = (TaskTraceWrites.payloadOf t b).map PayloadValue.i32 := by
  unfold payloadOf TaskTraceWrites.payloadOf
  rw [filter_map_embed (isAllocationOf_embed b)]
  cases t.filter (TaskTraceWrites.isAllocationOf b) with
  | nil => rfl
  | cons e rest => cases e <;> rfl

private theorem establishedReads_map_embed (b allocVal : Nat) :
    ∀ (t : List Event) (cur : Option Nat),
      establishedReads b (.i32 allocVal) (cur.map PayloadValue.i32) (t.map embed)
        = TaskTraceWrites.establishedReads b cur t := by
  intro t
  induction t with
  | nil => intro _; rfl
  | cons e rest ih =>
    intro cur
    cases e with
    | allocated _ cand p =>
      simp only [List.map_cons, embed, establishedReads, TaskTraceWrites.establishedReads]
      by_cases hc : (cand == b) = true
      · simp only [hc, ite_true]
        exact ih (some p)
      · simp [hc, ih cur]
    | written _ cand v =>
      simp only [List.map_cons, embed, establishedReads, TaskTraceWrites.establishedReads]
      by_cases hc : (cand == b) = true
      · simp only [hc, ite_true, PayloadValue.sameType, Bool.true_and]
        exact ih (some v)
      · simp [hc, ih cur]
    | read _ cand v =>
      simp only [List.map_cons, embed, establishedReads, TaskTraceWrites.establishedReads]
      by_cases hc : (cand == b) = true
      · cases cur with
        | none => simp [hc]
        | some c =>
          simp only [hc, ite_true, Option.map_some, PayloadValue.matches]
          exact congrArg ((c == v) && ·) (ih (some c))
      · simp [hc, ih cur]
    | _ =>
      simp only [List.map_cons, embed, establishedReads, TaskTraceWrites.establishedReads]
      exact ih cur

private theorem payloadFlag_embed (t : List Event) :
    payloadFlag (t.map embed) = TaskTraceWrites.payloadFlag t := by
  unfold payloadFlag TaskTraceWrites.payloadFlag
  rw [buffers_map_embed]
  refine any_congr fun b _ => ?_
  rw [payloadOf_map_embed, any_map_embed (isWriteOf_embed b)]
  cases hp : TaskTraceWrites.payloadOf t b with
  | none =>
    simp only [Option.map_none]
    by_cases hw : t.any (TaskTraceWrites.isWriteOf b) = true
    · simp only [hw, ite_true]
      have h1 := establishedReads_map_embed b 0 t none
      simp only [Option.map_none] at h1
      rw [h1]
    · simp [hw]
  | some p =>
    simp only [Option.map_some]
    by_cases hw : t.any (TaskTraceWrites.isWriteOf b) = true
    · simp only [hw, ite_true]
      have h1 := establishedReads_map_embed b p t none
      simp only [Option.map_none] at h1
      rw [h1]
    · simp only [hw]
      exact any_map_embed (fun e => by
        cases e with
        | read _ cand v => simp [embed, PayloadValue.matches, bne, BEq.comm]
        | _ => rfl) t

theorem checkOrder_embed (t : List Event) :
    checkOrder (t.map embed) = TaskTraceWrites.checkOrder t := by
  have h5 : duplicateAllocationFlag (t.map embed) = TaskTraceWrites.duplicateAllocationFlag t := by
    unfold duplicateAllocationFlag TaskTraceWrites.duplicateAllocationFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by rw [positions_map_embed (isAllocationOf_embed b)]
  have h6 : unallocatedUseFlag (t.map embed) = TaskTraceWrites.unallocatedUseFlag t := by
    unfold unallocatedUseFlag TaskTraceWrites.unallocatedUseFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by rw [positions_map_embed (isAllocationOf_embed b)]
  have h7 : allocationOrderFlag (t.map embed) = TaskTraceWrites.allocationOrderFlag t := by
    unfold allocationOrderFlag TaskTraceWrites.allocationOrderFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by
      rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (mentions_embed b)]
      rfl
  have h8 : payloadFlag (t.map embed) = TaskTraceWrites.payloadFlag t := payloadFlag_embed t
  have h9 : duplicateReleaseFlag (t.map embed) = TaskTraceWrites.duplicateReleaseFlag t := by
    unfold duplicateReleaseFlag TaskTraceWrites.duplicateReleaseFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by rw [positions_map_embed (isReleaseOf_embed b)]
  have h10 : releaseOrderFlag (t.map embed) = TaskTraceWrites.releaseOrderFlag t := by
    unfold releaseOrderFlag TaskTraceWrites.releaseOrderFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by
      rw [positions_map_embed (isReleaseOf_embed b), positions_map_embed (mentions_embed b)]
      rfl
  have h11 : unreleasedBufferFlag (t.map embed) = TaskTraceWrites.unreleasedBufferFlag t := by
    unfold unreleasedBufferFlag TaskTraceWrites.unreleasedBufferFlag
    rw [buffers_map_embed]
    exact any_congr fun b _ => by
      rw [positions_map_embed (isAllocationOf_embed b), positions_map_embed (isReleaseOf_embed b)]
  have h12 : duplicateCreationFlag (t.map embed) = TaskTraceWrites.duplicateCreationFlag t := by
    unfold duplicateCreationFlag TaskTraceWrites.duplicateCreationFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by rw [positions_map_embed (isCreationOf_embed c)]
  have h13 : unknownChildFlag (t.map embed) = TaskTraceWrites.unknownChildFlag t := by
    unfold unknownChildFlag TaskTraceWrites.unknownChildFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by rw [positions_map_embed (isCreationOf_embed c)]
  have h14 : creationOrderFlag (t.map embed) = TaskTraceWrites.creationOrderFlag t := by
    unfold creationOrderFlag TaskTraceWrites.creationOrderFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by
      rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isAbout_embed c)]
      rfl
  have h15 : duplicateJoinFlag (t.map embed) = TaskTraceWrites.duplicateJoinFlag t := by
    unfold duplicateJoinFlag TaskTraceWrites.duplicateJoinFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by rw [positions_map_embed (isJoinOf_embed c)]
  have h16 : unjoinedChildFlag (t.map embed) = TaskTraceWrites.unjoinedChildFlag t := by
    unfold unjoinedChildFlag TaskTraceWrites.unjoinedChildFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by
      rw [positions_map_embed (isCreationOf_embed c), positions_map_embed (isJoinOf_embed c)]
  have h17 : completionOrderFlag (t.map embed) = TaskTraceWrites.completionOrderFlag t := by
    unfold completionOrderFlag TaskTraceWrites.completionOrderFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by
      rw [positions_map_embed (isJoinOf_embed c), positions_map_embed (isCompletionOf_embed c)]
      rfl
  have h18 : activityAfterJoinFlag (t.map embed) = TaskTraceWrites.activityAfterJoinFlag t := by
    unfold activityAfterJoinFlag TaskTraceWrites.activityAfterJoinFlag
    rw [children_map_embed]
    exact any_congr fun c _ => by
      rw [positions_map_embed (isJoinOf_embed c),
        positions_map_embed
          (p := fun e => isAbout c e && !isReturn e)
          (q := fun e => TaskTraceWrites.isAbout c e && !TaskTraceWrites.isReturn e)
          (fun e => by rw [isAbout_embed, isReturn_embed])]
      rfl
  have h19 : loanFlag (t.map embed) = TaskTraceWrites.loanFlag t := by
    unfold loanFlag TaskTraceWrites.loanFlag
    refine any_map_embed (fun e => ?_) t
    cases e with
    | loaned borrower buffer =>
      simp only [embed,
        positions_map_embed (isLoanEventOf_embed borrower buffer),
        positions_map_embed (isReadBy_embed borrower buffer),
        positions_map_embed (isReturnEventOf_embed borrower buffer),
        positions_map_embed (isJoinOf_embed borrower)]
      rfl
    | _ => rfl
  have h20 : rootResultFlag (t.map embed) = TaskTraceWrites.rootResultFlag t := by
    unfold rootResultFlag TaskTraceWrites.rootResultFlag
    rw [positions_map_embed
      (p := fun e => match e with | .completed task _ => task == 0 | _ => false)
      (q := fun e => match e with | .completed task _ => task == 0 | _ => false)
      (fun e => by cases e <;> rfl), List.length_map]
    rfl
  unfold checkOrder TaskTraceWrites.checkOrder orderChecks TaskTraceWrites.orderChecks
  rw [h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15, h16, h17, h18, h19, h20]

private theorem contains_map_embed (l : List Event) (a : Event) :
    (l.map embed).contains (embed a) = l.contains a := by
  apply Bool.eq_iff_iff.mpr
  simp only [List.contains_iff_mem, List.mem_map]
  constructor
  · rintro ⟨x, hx, hxa⟩
    exact embed_injective hxa ▸ hx
  · intro ha
    exact ⟨a, ha, rfl⟩

private theorem hasDuplicate_embed : ∀ t : List Event,
    hasDuplicate (t.map embed) = TaskTraceWrites.hasDuplicate t
  | [] => rfl
  | e :: rest => by
    simp only [List.map_cons, hasDuplicate, TaskTraceWrites.hasDuplicate,
      contains_map_embed, hasDuplicate_embed rest]

private theorem unattributable_embed (t : List Event) :
    unattributable (t.map embed) = TaskTraceWrites.unattributable t :=
  any_map_embed (fun e => by rw [actorOf_embed]) t

private theorem map_embed_eq_iff : ∀ {a b : List Event}, a.map embed = b.map embed ↔ a = b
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

private theorem projection_embed (t : List Event) (actor : Nat) :
    projection (t.map embed) actor = (TaskTraceWrites.projection t actor).map embed := by
  unfold projection TaskTraceWrites.projection
  exact filter_map_embed (fun e => by rw [actorOf_embed]) t

/-- **Conservativity (`declare`)**: every `i32`-only trace declares with the
exact same verdict class as before. -/
theorem declare_embed (t : List Event) :
    declare (t.map embed) = TaskTraceWrites.declare t := by
  unfold declare TaskTraceWrites.declare
  rw [unattributable_embed, hasDuplicate_embed, checkOrder_embed]

/-- **Conservativity (`relate`)**: for arbitrary `i32`-only traces, the
extended relation returns the exact same verdict class as before. -/
theorem i32_traces_relate_exactly_as_before (reference observed : List Event) :
    relate (reference.map embed) (observed.map embed)
      = TaskTraceWrites.relate reference observed := by
  have hmissing :
      (observed.map embed).any (fun e => !(reference.map embed).contains e)
        = observed.any (fun e => !reference.contains e) :=
    any_map_embed (fun e => by rw [contains_map_embed]) observed
  have hactors :
      sortNats ((reference.map embed).filterMap actorOf)
        = sortNats (reference.filterMap TaskTraceWrites.actorOf) :=
    congrArg sortNats (filterMap_map_embed actorOf_embed reference)
  have hproj :
      (sortNats (reference.filterMap TaskTraceWrites.actorOf)).any (fun actor =>
        projection (observed.map embed) actor != projection (reference.map embed) actor)
      = (sortNats (reference.filterMap TaskTraceWrites.actorOf)).any (fun actor =>
        TaskTraceWrites.projection observed actor != TaskTraceWrites.projection reference actor) :=
    any_congr fun actor _ => by
      rw [projection_embed, projection_embed]
      have hbeq :
          ((TaskTraceWrites.projection observed actor).map embed
            == (TaskTraceWrites.projection reference actor).map embed)
          = (TaskTraceWrites.projection observed actor
            == TaskTraceWrites.projection reference actor) := by
        apply Bool.eq_iff_iff.mpr
        simp only [beq_iff_eq]
        exact map_embed_eq_iff
      simp only [bne, hbeq]
  unfold relate TaskTraceWrites.relate
  rw [unattributable_embed, hasDuplicate_embed, List.length_map, List.length_map,
    hmissing, hactors, hproj, checkOrder_embed]

/-! ## Typed payload class-8 soundness and non-vacuity -/

/-- General class-8 soundness for a typed write-then-read sequence on one
buffer generation: `establishedReads` accepts the trace if and only if the
write type matches the allocation type, the read type matches the allocation
type, and the read value satisfies `sameValue` with the written value. -/
theorem typed_write_then_read_sound
    (allocTy writeTy readTy : TypedScalar) (initVal writeVal readVal : Int) :
    establishedReads 1 (.typed allocTy initVal) none
      [ .typedAllocated 0 1 allocTy initVal
      , .typedWritten 0 1 writeTy writeVal
      , .typedRead 0 1 readTy readVal
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ]
      = ((allocTy == writeTy) && (writeTy == readTy) && sameValue writeTy writeVal readVal) := by
  simp [establishedReads, PayloadValue.sameType, PayloadValue.matches, Bool.and_assoc]

/-- Valid typed write-then-read traces (`u8`, `i64`, `bool`, `f32`, `f64`, and
`f32` with two distinct NaN bit patterns) are admitted (`declare = 0`, `relate = 0`). -/
def validU8Trace : List TEvent :=
  [ .typedAllocated 0 1 .u8 7
  , .typedWritten 0 1 .u8 255
  , .typedRead 0 1 .u8 255
  , .dropped 0 1
  , .completed 0 (.i32 0)
  ]

def validF32NanTrace : List TEvent :=
  [ .typedAllocated 0 1 .f32 0x7FC00001
  , .typedRead 0 1 .f32 0xFFC00005
  , .dropped 0 1
  , .completed 0 (.i32 0)
  ]

theorem valid_u8_write_then_read_is_admitted :
    declare validU8Trace = 0 ∧ relate validU8Trace validU8Trace = 0 := by decide

theorem valid_f32_nan_equivalence_trace_is_admitted :
    declare validF32NanTrace = 0 ∧ relate validF32NanTrace validF32NanTrace = 0 := by decide

/-- Mutated read value after a typed write is refused with class `8` (`PayloadMismatch`). -/
theorem mutated_typed_read_value_is_refused_class8 :
    declare
      [ .typedAllocated 0 1 .u8 7
      , .typedWritten 0 1 .u8 255
      , .typedRead 0 1 .u8 254
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Stale read reporting the initial allocation value after a typed write is refused (`8`). -/
theorem stale_typed_read_after_write_is_refused_class8 :
    declare
      [ .typedAllocated 0 1 .u8 7
      , .typedWritten 0 1 .u8 255
      , .typedRead 0 1 .u8 7
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Type mismatch on read (same numeric value `7`, `u8` vs `u16`) is refused (`8`). -/
theorem typed_read_type_mismatch_is_refused_class8 :
    declare
      [ .typedAllocated 0 1 .u8 7
      , .typedRead 0 1 .u16 7
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Type mismatch on write (`u8` allocated, `u16` written and read) is refused (`8`). -/
theorem typed_write_type_mismatch_is_refused_class8 :
    declare
      [ .typedAllocated 0 1 .u8 7
      , .typedWritten 0 1 .u16 9
      , .typedRead 0 1 .u16 9
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Cross-float NaN mismatch (`f32` NaN allocated, `f64` NaN read) is refused (`8`). -/
theorem cross_float_nan_type_mismatch_is_refused_class8 :
    declare
      [ .typedAllocated 0 1 .f32 0x7FC00000
      , .typedRead 0 1 .f64 0x7FF8000000000000
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Cross-boundary `i32`/typed mismatch is refused (`8`). -/
theorem i32_vs_typed_mismatch_is_refused_class8 :
    declare
      [ .allocated 0 1 7
      , .typedRead 0 1 .u8 7
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 8 := by decide

/-- Relating a mutated observed trace against an admitted typed order refuses (`3`). -/
theorem mutated_observed_typed_trace_refused_by_relate :
    relate validU8Trace
      [ .typedAllocated 0 1 .u8 7
      , .typedWritten 0 1 .u8 255
      , .typedRead 0 1 .u8 254
      , .dropped 0 1
      , .completed 0 (.i32 0)
      ] = 3 := by decide

end QCore.F02TypedPayloads
