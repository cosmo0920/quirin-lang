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

import QCore.ErrorPayload
import QCore.FloatPayloads

/-! Typed `Buffer<T>` error payloads (card `W48-QR-TYPES-ERROR-PAYLOAD`).

Before this card, `QCore.ErrorPayload` (card T06) proved single-transfer
custody for an owned `i32` Buffer carried inside a tagged error, and
`W48-QR-SCALAR-TYPES-R6` (`QCore.ScalarPayloads`, `QCore.FloatPayloads`) typed
`Buffer<T>` everywhere a Buffer is a value but kept error payloads `i32`-only.

This module lifts the error-payload transfer to every §G02t scalar type
`PTy` (integers, `bool`, `f32`, `f64`, `isize`, `usize`):

* **Per-tag payload type.** Each error tag declares `Option PTy` (`none` for a
  payload-free variant, `some ty` for `V(own<Buffer<T>>)`), defaulting to
  `PTy.int .i32` for plain `own<Buffer>`.
* **Fail-closed refusal on mismatch.** Raising a `Buffer<U>` into a variant
  expecting `Buffer<T>` with `U ≠ T` is refused (`none`); so are raising a
  buffer into a payload-free variant or omitting the buffer on a payload-
  carrying variant.
* **Type preservation across `raise` -> `join` -> `take`.** A raised
  `Buffer<T>` retains its exact payload type `T` through completion, the
  creator's join, and `qcore_error_payload` (`typedTake`).
* **Custody conservation (no leak / no double-drop).** Each admitted transfer
  conserves single-owner custody from `owned child` -> `capsule child` ->
  `inError creator` -> `owned creator` -> `dropped`; taking twice or dropping
  twice is refused, and exiting with an undelivered `inError` payload or an
  undropped `owned` buffer is refused.
* **Conservative `i32` compatibility.** At `defaultPayloadTy = PTy.int .i32`,
  the custody transitions coincide with `QCore.ErrorPayload`. -/
namespace QCore.TypedErrorPayloads

open QCore.ErrorPayload QCore.FloatPayloads

/-- Plain `own<Buffer>` defaults to `i32`, preserving T06 compatibility. -/
def defaultPayloadTy : PTy := .scalar .i32

/-- Per-tag declared error payload type: `none` for a payload-free variant,
`some ty` for `V(own<Buffer<T>>)`. -/
abbrev PayloadRow := Nat → Option PTy

/-- Runtime typing of live Buffer identities: each allocated Buffer carries
its immutable payload type `PTy`. -/
abbrev BufferTypes := Nat → Option PTy

/-- A typed completion outcome carrying an optional owned Buffer and its
checked payload type. -/
inductive TypedOutcome where
  | scalar (value : Nat)
  | error (tag : Nat)
  | errorWithBuffer (tag resource : Nat) (ty : PTy)
  deriving DecidableEq, Repr

/-- Erase the payload type to recover the underlying `QCore.ErrorPayload.Outcome`. -/
def TypedOutcome.erase : TypedOutcome → Outcome
  | .scalar v => .scalar v
  | .error tag => .error tag
  | .errorWithBuffer tag resource _ => .errorWithBuffer tag resource

/-- The typed payload held in a bound error slot after `join` and before `take`. -/
structure BoundError where
  tag : Nat
  payload : Option (Nat × PTy)
  deriving DecidableEq, Repr

/-- The typed Buffer binding produced by `qcore_error_payload` (`typedTake`). -/
structure TakenBuffer where
  resource : Nat
  ty : PTy
  deriving DecidableEq, Repr

/-- Combined state: single-owner custody plus immutable per-buffer payload types. -/
structure TypedState where
  custody : Custody
  types : BufferTypes

/-- Row uniformity: every tag in a function's error row carries either no
payload or the exact same payload type `ty`. -/
def uniformRow (row : PayloadRow) (tags : List Nat) : Prop :=
  (∀ t ∈ tags, row t = none) ∨ (∃ ty, ∀ t ∈ tags, row t = some ty)

/-- Typed raise of an error variant `tag` with an optional moved `resource`.
Refuses fail-closed if:
* the tag's declared payload presence disagrees with `carried`;
* the buffer's actual type disagrees with the tag's declared `PTy`; or
* `QCore.ErrorPayload.complete` refuses the custody inventory. -/
def typedRaise (st : TypedState) (row : PayloadRow) (child tag : Nat)
    (carried : Option Nat) (pool : List Nat) : Option (TypedState × TypedOutcome) :=
  match row tag, carried with
  | none, none =>
    (complete st.custody child (.error tag) pool).map fun c' =>
      ({ st with custody := c' }, .error tag)
  | some expected, some resource =>
    if st.types resource = some expected then
      (complete st.custody child (.errorWithBuffer tag resource) pool).map fun c' =>
        ({ st with custody := c' }, .errorWithBuffer tag resource expected)
    else
      none
  | _, _ => none

/-- Creator's `join` of a typed outcome. Moves custody out of `.capsule child`
into `.inError creator` and binds the error with the exact payload `(resource, ty)`. -/
def typedJoin (st : TypedState) (creator child : Nat) (outcome : TypedOutcome) :
    Option (TypedState × Option BoundError) :=
  (join st.custody creator child outcome.erase).map fun c' =>
    let bound :=
      match outcome with
      | .scalar _ => none
      | .error tag => some { tag := tag, payload := none }
      | .errorWithBuffer tag resource ty => some { tag := tag, payload := some (resource, ty) }
    ({ st with custody := c' }, bound)

/-- `qcore_error_payload(err)`: takes the owned `Buffer<T>` out of a bound
error, preserving its exact `PTy` and clearing the error's payload so a second
take is impossible. -/
def typedTake (st : TypedState) (creator : Nat) (err : BoundError) :
    Option (TypedState × BoundError × TakenBuffer) :=
  match err.payload with
  | none => none
  | some (resource, ty) =>
    (take st.custody resource creator).map fun c' =>
      ({ st with custody := c' },
       { err with payload := none },
       { resource := resource, ty := ty })

/-- Explicit `drop` of a taken `Buffer<T>`, requiring exclusive `.owned`
custody and transitioning to `.dropped`. -/
def typedRelease (st : TypedState) (task : Nat) (buf : TakenBuffer) : Option TypedState :=
  (release st.custody buf.resource task).map fun c' => { st with custody := c' }

/-- Clean exit predicate for a resource: neither undelivered in an error nor
still owned by `task`. -/
def cleanForTask (custody : Custody) (task resource : Nat) : Prop :=
  custody resource ≠ some (.owned task) ∧ custody resource ≠ some (.inError task)

/-! ## 1. Fail-closed refusal on payload type mismatch and arity mismatch -/

/-- **Fail-closed type mismatch.** Raising a `Buffer<U>` into a variant
expecting `Buffer<T>` (`U ≠ T`) is always refused. -/
theorem typedRaise_refuses_type_mismatch
    (st : TypedState) (row : PayloadRow) (child tag resource : Nat)
    (expected actual : PTy) (pool : List Nat)
    (hRow : row tag = some expected)
    (hActual : st.types resource = some actual)
    (hNe : actual ≠ expected) :
    typedRaise st row child tag (some resource) pool = none := by
  have hDiff : st.types resource ≠ some expected := by
    rw [hActual]
    intro hEq
    exact hNe (Option.some.inj hEq)
  simp [typedRaise, hRow, hDiff]

/-- Raising a payload-carrying variant with no buffer is refused. -/
theorem typedRaise_refuses_missing_payload
    (st : TypedState) (row : PayloadRow) (child tag : Nat) (expected : PTy)
    (pool : List Nat) (hRow : row tag = some expected) :
    typedRaise st row child tag none pool = none := by
  simp [typedRaise, hRow]

/-- Raising a payload-free variant with a buffer is refused. -/
theorem typedRaise_refuses_unexpected_payload
    (st : TypedState) (row : PayloadRow) (child tag resource : Nat)
    (pool : List Nat) (hRow : row tag = none) :
    typedRaise st row child tag (some resource) pool = none := by
  simp [typedRaise, hRow]

/-- A uniform payload row assigns every variant the same `PTy`. -/
theorem uniformRow_agrees
    {row : PayloadRow} {tags : List Nat} {t1 t2 : Nat} {ty1 ty2 : PTy}
    (hU : uniformRow row tags) (h1 : t1 ∈ tags) (h2 : t2 ∈ tags)
    (hr1 : row t1 = some ty1) (hr2 : row t2 = some ty2) :
    ty1 = ty2 := by
  rcases hU with hNone | ⟨ty, hAll⟩
  · exfalso
    have := hNone t1 h1
    rw [hr1] at this
    exact Option.some_ne_none _ this
  · have e1 := hAll t1 h1
    have e2 := hAll t2 h2
    rw [hr1] at e1
    rw [hr2] at e2
    exact (Option.some.inj e1).trans (Option.some.inj e2).symm

/-! ## 2. Type preservation across `raise` -> `join` -> `take` -/

/-- `typedRaise` preserves the immutable `BufferTypes` map and tags the outcome
with the exact declared type, matching the buffer's actual type. -/
theorem typedRaise_preserves_type
    {st st1 : TypedState} {row : PayloadRow} {child tag resource : Nat}
    {expected : PTy} {pool : List Nat} {out : TypedOutcome}
    (hRow : row tag = some expected)
    (hRaise : typedRaise st row child tag (some resource) pool = some (st1, out)) :
    st1.types = st.types ∧
    st.types resource = some expected ∧
    out = .errorWithBuffer tag resource expected ∧
    st1.custody resource = some (.capsule child) := by
  simp only [typedRaise, hRow] at hRaise
  split at hRaise
  · rename_i hTy
    cases hComp : complete st.custody child (.errorWithBuffer tag resource) pool with
    | none => simp [hComp] at hRaise
    | some c' =>
      simp only [hComp, Option.map_some, Option.some.injEq, Prod.mk.injEq] at hRaise
      rcases hRaise with ⟨rfl, rfl⟩
      have hCap : c' resource = some (.capsule child) :=
        (completion_parks_exactly_the_carried_identity hComp).1
      exact ⟨rfl, hTy, rfl, hCap⟩
  · simp at hRaise

/-- `typedJoin` preserves the buffer's payload type into the `BoundError` and
transitions custody from `.capsule child` to `.inError creator`. -/
theorem typedJoin_preserves_type
    {st st2 : TypedState} {creator child tag resource : Nat} {ty : PTy}
    {bound : Option BoundError}
    (hJoin : typedJoin st creator child (.errorWithBuffer tag resource ty) = some (st2, bound)) :
    st2.types = st.types ∧
    bound = some { tag := tag, payload := some (resource, ty) } ∧
    st2.custody resource = some (.inError creator) := by
  cases hJ : join st.custody creator child (.errorWithBuffer tag resource) with
  | none => simp [typedJoin, TypedOutcome.erase, hJ] at hJoin
  | some c' =>
    simp only [typedJoin, TypedOutcome.erase, hJ, Option.map_some, Option.some.injEq,
      Prod.mk.injEq] at hJoin
    rcases hJoin with ⟨rfl, rfl⟩
    exact ⟨rfl, rfl, the_join_delivers_a_tagged_payload_into_the_bound_error hJ⟩

/-- `typedTake` preserves the exact payload type `ty` from `BoundError` into
`TakenBuffer`, clears the error's payload, and grants `.owned creator`. -/
theorem typedTake_preserves_type
    {st st3 : TypedState} {creator tag resource : Nat} {ty : PTy}
    {err' : BoundError} {taken : TakenBuffer}
    (hTake : typedTake st creator { tag := tag, payload := some (resource, ty) } =
      some (st3, err', taken)) :
    st3.types = st.types ∧
    err' = { tag := tag, payload := none } ∧
    taken = { resource := resource, ty := ty } ∧
    st3.custody resource = some (.owned creator) := by
  cases hT : take st.custody resource creator with
  | none => simp [typedTake, hT] at hTake
  | some c' =>
    simp only [typedTake, hT, Option.map_some, Option.some.injEq, Prod.mk.injEq] at hTake
    rcases hTake with ⟨rfl, rfl, rfl⟩
    have hExcl : canUseExclusively c' creator resource = true :=
      (taking_a_payload_yields_exclusive_authority hT creator).2 rfl
    simp only [canUseExclusively, decide_eq_true_eq] at hExcl
    exact ⟨rfl, rfl, rfl, hExcl⟩

/-- **End-to-end type preservation (`raise` -> `join` -> `take`).**
Across a full typed error-payload transfer, the creator receives the exact
resource identity at the exact declared (and actual) `PTy`, with exclusive
`.owned creator` custody. -/
theorem raise_join_take_preserves_type
    {st st1 st2 st3 : TypedState} {row : PayloadRow}
    {creator child tag resource : Nat} {expected : PTy} {pool : List Nat}
    {out : TypedOutcome} {bound : BoundError} {err' : BoundError} {taken : TakenBuffer}
    (hRow : row tag = some expected)
    (hRaise : typedRaise st row child tag (some resource) pool = some (st1, out))
    (hJoin : typedJoin st1 creator child out = some (st2, some bound))
    (hTake : typedTake st2 creator bound = some (st3, err', taken)) :
    taken.resource = resource ∧
    taken.ty = expected ∧
    st3.types resource = some expected ∧
    st3.custody resource = some (.owned creator) ∧
    err'.payload = none := by
  rcases typedRaise_preserves_type hRow hRaise with ⟨hT1, hActual, rfl, _⟩
  rcases typedJoin_preserves_type hJoin with ⟨hT2, hB, _⟩
  cases hB
  rcases typedTake_preserves_type hTake with ⟨hT3, rfl, rfl, hOwn⟩
  refine ⟨rfl, rfl, ?_, hOwn, rfl⟩
  rw [hT3, hT2, hT1]
  exact hActual

/-! ## 3. Custody conservation: no double-take, no leak, no double-drop -/

/-- A second `typedTake` on the emptied `BoundError` is always refused. -/
theorem second_typedTake_refused
    (st : TypedState) (creator tag : Nat) :
    typedTake st creator { tag := tag, payload := none } = none := rfl

/-- Exiting while the payload is still undelivered (`inError`) is a leak. -/
theorem no_leak_in_error
    {custody : Custody} {creator resource : Nat}
    (hIn : custody resource = some (.inError creator)) :
    ¬ cleanForTask custody creator resource := by
  intro ⟨_, hNotIn⟩
  exact hNotIn hIn

/-- Exiting while the taken buffer is still owned (`owned`) is a leak. -/
theorem no_leak_while_owned
    {custody : Custody} {creator resource : Nat}
    (hOwn : custody resource = some (.owned creator)) :
    ¬ cleanForTask custody creator resource := by
  intro ⟨hNotOwn, _⟩
  exact hNotOwn hOwn

/-- Dropping the taken buffer transitions custody to `.dropped`, discharging the
creator's custody obligation cleanly. -/
theorem release_discharges_custody
    {st st1 st2 st3 st4 : TypedState} {row : PayloadRow}
    {creator child tag resource : Nat} {expected : PTy} {pool : List Nat}
    {out : TypedOutcome} {bound err' : BoundError} {taken : TakenBuffer}
    (hRow : row tag = some expected)
    (hRaise : typedRaise st row child tag (some resource) pool = some (st1, out))
    (hJoin : typedJoin st1 creator child out = some (st2, some bound))
    (hTake : typedTake st2 creator bound = some (st3, err', taken))
    (hRel : typedRelease st3 creator taken = some st4) :
    st4.custody resource = some .dropped ∧
    cleanForTask st4.custody creator resource := by
  rcases typedRaise_preserves_type hRow hRaise with ⟨_, hActual, rfl, _⟩
  rcases typedJoin_preserves_type hJoin with ⟨_, hB, _⟩
  cases hB
  rcases typedTake_preserves_type hTake with ⟨_, _, rfl, _⟩
  simp only [typedRaise, hRow, hActual, ↓reduceIte] at hRaise
  cases hComp : complete st.custody child (.errorWithBuffer tag resource) pool with
  | none => simp [hComp] at hRaise
  | some c1 =>
    simp only [hComp, Option.map_some, Option.some.injEq, Prod.mk.injEq] at hRaise
    rcases hRaise with ⟨rfl, _⟩
    cases hJ : join c1 creator child (.errorWithBuffer tag resource) with
    | none => simp [typedJoin, TypedOutcome.erase, hJ] at hJoin
    | some c2 =>
      simp only [typedJoin, TypedOutcome.erase, hJ, Option.map_some, Option.some.injEq,
        Prod.mk.injEq] at hJoin
      rcases hJoin with ⟨rfl, _⟩
      cases hT : take c2 resource creator with
      | none => simp [typedTake, hT] at hTake
      | some c3 =>
        simp only [typedTake, hT, Option.map_some, Option.some.injEq, Prod.mk.injEq] at hTake
        rcases hTake with ⟨rfl, _, _⟩
        cases hR : release c3 resource creator with
        | none => simp [typedRelease, hR] at hRel
        | some c4 =>
          simp only [typedRelease, hR, Option.map_some, Option.some.injEq] at hRel
          cases hRel
          have hDrop := (the_admitted_payload_round_trip_ends_released hComp hJ hT hR).1
          refine ⟨hDrop, ?_⟩
          constructor <;> simp [hDrop]

/-- **No double-drop.** Once a taken buffer has been released, a second
`typedRelease` is always refused. -/
theorem no_double_drop
    {st st1 st2 st3 st4 : TypedState} {row : PayloadRow}
    {creator child tag resource : Nat} {expected : PTy} {pool : List Nat}
    {out : TypedOutcome} {bound err' : BoundError} {taken : TakenBuffer}
    (hRow : row tag = some expected)
    (hRaise : typedRaise st row child tag (some resource) pool = some (st1, out))
    (hJoin : typedJoin st1 creator child out = some (st2, some bound))
    (hTake : typedTake st2 creator bound = some (st3, err', taken))
    (hRel : typedRelease st3 creator taken = some st4) :
    typedRelease st4 creator taken = none := by
  have ⟨hRes, _, _, _, _⟩ := raise_join_take_preserves_type hRow hRaise hJoin hTake
  have ⟨hDrop, _⟩ := release_discharges_custody hRow hRaise hJoin hTake hRel
  simp [typedRelease, release, canUseExclusively, hRes, hDrop]

/-! ## 4. Conservative `i32` compatibility -/

/-- At `defaultPayloadTy` (`i32`), `typedRaise` agrees with `ErrorPayload.complete`
on custody. -/
theorem i32_matches_untyped_custody
    (st : TypedState) (row : PayloadRow) (child tag resource : Nat) (pool : List Nat)
    (hRow : row tag = some defaultPayloadTy)
    (hTy : st.types resource = some defaultPayloadTy) :
    (typedRaise st row child tag (some resource) pool).map (fun p => p.1.custody) =
    complete st.custody child (.errorWithBuffer tag resource) pool := by
  simp [typedRaise, hRow, hTy]
  cases complete st.custody child (.errorWithBuffer tag resource) pool <;> rfl

end QCore.TypedErrorPayloads
