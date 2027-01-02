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

import QCore.UsableRecords

/-!
# Owned-`bytes` record across `.qr` call boundary (card `W48-QR-OWNED-RECORD-ACROSS-CALL`)

Formalizes the fail-closed boundary when a `.qr` record holding an owned
`bytes` field (directly or transitively inside a nested record) attempts to
cross a `.qr` function call (as a parameter or as a return value), compared
against:

* **Plain scalar records** (and nested plain scalar records) crossing a `.qr`
  call by value on `source.scalar-calls.v1`, which carry zero owned leaves and
  therefore conserve custody under by-value copying; and
* **Single-function local records** holding an owned `bytes` field on
  `source.buffer.v1`, which stay within the entry function and are tracked by
  `ownership::FieldPath` without crossing a `.qr` call.

## What is proved

* **Direct and transitive ownership equivalence**
  (`hasOwnedBytes_iff_ownedLeafCount_pos`): `hasOwnedBytes s = true` iff
  `0 < ownedLeafCount s`, across arbitrary record nesting depths.
* **Fail-closed refusal across calls** (`owned_record_never_crosses_call_argument`,
  `owned_record_never_crosses_call_return`, `owned_record_across_call_never_safe`):
  no route (`source.scalar-calls.v1`, `source.resource-calls.v1`, or
  `source.buffer.v1`) admits a record with an owned `bytes` field as a `.qr`
  call argument or call return; every such attempt maps to `V.unknown` (never
  `V.safe`).
* **Nested ownership refusal** (`nested_owned_record_refused_on_scalar_calls`):
  if any field of a record holds an owned `bytes` leaf directly or transitively,
  `source.scalar-calls.v1` refuses it with `Q020`.
* **Custody conservation on admitted calls**
  (`scalar_calls_admitted_implies_zero_owned_leaves`,
  `no_silent_duplication_across_admitted_calls`): any record admitted across a
  `.qr` call has `ownedLeafCount = 0`, so by-value passing or returning can
  never silently duplicate or drop an owned `bytes` handle.
* **Positive controls** (`plain_scalar_record_crosses_scalar_call`,
  `local_owned_record_admitted_on_buffer_route`) and **resource-calls refusal**
  (`resource_calls_refuses_every_record`), plus concrete non-vacuity vectors
  (`concrete_vectors_hold`).

## What this is not

A model of the Rust parser or token stream: that `source_scalar_calls::lower`
refuses every `FieldType::Bytes` declaration with `Q020`, that
`source_resource_calls::lower` refuses record parameters/returns/statements
with `Q020`, and that `source_std_buffer::lower_source_buffer` refuses
non-entry record/buffer constructs and direct calls with `Q051` are pinned by
the standalone conformance suite
`crates/qcore-frontend/tests/qr_owned_record_across_call.rs`.
-/

namespace QCore.QrOwnedRecordAcrossCall

open QCore.VerdictSemigroup (V)

/-- Recursive shape of a `.qr` record or field type. -/
inductive RecordShape where
  | scalar
  | ownedBytes
  | record (fields : List RecordShape)
  deriving Repr

/-- Whether a field or record shape contains an owned `bytes` leaf directly or
transitively through nested records. -/
def hasOwnedBytes : RecordShape → Bool
  | .scalar => false
  | .ownedBytes => true
  | .record fields => hasOwnedBytesList fields
where
  hasOwnedBytesList : List RecordShape → Bool
    | [] => false
    | f :: fs => hasOwnedBytes f || hasOwnedBytesList fs

/-- Number of owned `bytes` leaves inside a field or record shape. -/
def ownedLeafCount : RecordShape → Nat
  | .scalar => 0
  | .ownedBytes => 1
  | .record fields => ownedLeafCountList fields
where
  ownedLeafCountList : List RecordShape → Nat
    | [] => 0
    | f :: fs => ownedLeafCount f + ownedLeafCountList fs

mutual
  theorem hasOwnedBytes_iff_ownedLeafCount_pos (s : RecordShape) :
      hasOwnedBytes s = true ↔ 0 < ownedLeafCount s := by
    cases s with
    | scalar => simp [hasOwnedBytes, ownedLeafCount]
    | ownedBytes => simp [hasOwnedBytes, ownedLeafCount]
    | record fields =>
      simpa [hasOwnedBytes, ownedLeafCount] using
        hasOwnedBytesList_iff_ownedLeafCountList_pos fields

  theorem hasOwnedBytesList_iff_ownedLeafCountList_pos (fs : List RecordShape) :
      hasOwnedBytes.hasOwnedBytesList fs = true ↔
        0 < ownedLeafCount.ownedLeafCountList fs := by
    cases fs with
    | nil => simp [hasOwnedBytes.hasOwnedBytesList, ownedLeafCount.ownedLeafCountList]
    | cons f rest =>
      simp only [hasOwnedBytes.hasOwnedBytesList, ownedLeafCount.ownedLeafCountList,
        Bool.or_eq_true, Nat.add_pos_iff_pos_or_pos]
      rw [hasOwnedBytes_iff_ownedLeafCount_pos f,
        hasOwnedBytesList_iff_ownedLeafCountList_pos rest]
end

/-- If any member field of `fs` contains an owned `bytes` leaf, then
`hasOwnedBytesList fs = true`. -/
theorem mem_hasOwnedBytes_imp_list {f : RecordShape} {fs : List RecordShape}
    (hmem : f ∈ fs) (hown : hasOwnedBytes f = true) :
    hasOwnedBytes.hasOwnedBytesList fs = true := by
  induction fs with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [hasOwnedBytes.hasOwnedBytesList, Bool.or_eq_true]
    cases hmem with
    | head => exact Or.inl hown
    | tail _ htl => exact Or.inr (ih htl)

/-- The `.qr` frontend routes relevant to records and calls. -/
inductive Route where
  /-- `source.scalar-calls.v1`: by-value scalar and plain-scalar-record calls. -/
  | scalarCalls
  /-- `source.resource-calls.v1`: direct calls over `own/borrow/lend<bytes>`, no records. -/
  | resourceCalls
  /-- `source.buffer.v1`: entry-only buffer & record-with-`bytes` route, no `.qr` calls. -/
  | bufferEntryOnly
  deriving DecidableEq, Repr

/-- Where a record value appears relative to `.qr` function call boundaries. -/
inductive BoundaryPosition where
  | callArgument
  | callReturn
  | singleFunctionLocal
  deriving DecidableEq, Repr

/-- Custody annotation mode on a parameter or value use. -/
inductive CustodyMode where
  | byValue
  | own
  | borrow
  | lend
  deriving DecidableEq, Repr

/-- Frontend admission result for a record use on a route. -/
inductive Admission where
  | admitted
  | refused (code : String)
  deriving DecidableEq, Repr

/-- Fail-closed frontend admission gate matching `source_scalar_calls.rs`,
`source_resource_calls.rs`, and `source_std_buffer.rs`. -/
def checkRecordUse (route : Route) (pos : BoundaryPosition)
    (mode : CustodyMode) (shape : RecordShape) : Admission :=
  match route with
  | .scalarCalls =>
    if hasOwnedBytes shape then
      .refused "Q020"
    else if mode == .byValue then
      .admitted
    else
      .refused "Q020"
  | .resourceCalls =>
    .refused "Q020"
  | .bufferEntryOnly =>
    match pos, mode with
    | .singleFunctionLocal, .byValue => .admitted
    | _, _ => .refused "Q051"

/-- Four-value verdict mapping for frontend admission: a refusal is fail-closed
`V.unknown`, never `V.safe`. -/
def verdictOf : Admission → V
  | .admitted => .safe
  | .refused _ => .unknown

/-- Passing a record holding an owned `bytes` field as a `.qr` call argument is
refused on every route. -/
theorem owned_record_never_crosses_call_argument
    (route : Route) (mode : CustodyMode) (shape : RecordShape)
    (hown : hasOwnedBytes shape = true) :
    checkRecordUse route .callArgument mode shape ≠ .admitted := by
  cases route with
  | scalarCalls => simp [checkRecordUse, hown]
  | resourceCalls => simp [checkRecordUse]
  | bufferEntryOnly => simp [checkRecordUse]

/-- Returning a record holding an owned `bytes` field from a `.qr` call is
refused on every route. -/
theorem owned_record_never_crosses_call_return
    (route : Route) (mode : CustodyMode) (shape : RecordShape)
    (hown : hasOwnedBytes shape = true) :
    checkRecordUse route .callReturn mode shape ≠ .admitted := by
  cases route with
  | scalarCalls => simp [checkRecordUse, hown]
  | resourceCalls => simp [checkRecordUse]
  | bufferEntryOnly => simp [checkRecordUse]

/-- Any attempt to pass or return a record holding an owned `bytes` field
across a `.qr` call stays fail-closed `V.unknown` (never `V.safe`). -/
theorem owned_record_across_call_never_safe
    (route : Route) (pos : BoundaryPosition) (mode : CustodyMode) (shape : RecordShape)
    (hcross : pos = .callArgument ∨ pos = .callReturn)
    (hown : hasOwnedBytes shape = true) :
    verdictOf (checkRecordUse route pos mode shape) = .unknown ∧
      verdictOf (checkRecordUse route pos mode shape) ≠ .safe := by
  cases hcross with
  | inl harg =>
    subst harg
    cases route <;> simp [checkRecordUse, verdictOf, hown]
  | inr hret =>
    subst hret
    cases route <;> simp [checkRecordUse, verdictOf, hown]

/-- A record holding an owned `bytes` field transitively inside any nested
field is refused with `Q020` on `source.scalar-calls.v1`. -/
theorem nested_owned_record_refused_on_scalar_calls
    (pos : BoundaryPosition) (mode : CustodyMode)
    (fields : List RecordShape) (f : RecordShape)
    (hmem : f ∈ fields) (hown : hasOwnedBytes f = true) :
    checkRecordUse .scalarCalls pos mode (.record fields) = .refused "Q020" := by
  have hlist : hasOwnedBytes (.record fields) = true :=
    mem_hasOwnedBytes_imp_list hmem hown
  simp [checkRecordUse, hlist]

/-- Every record admitted on `source.scalar-calls.v1` has zero owned `bytes`
leaves and crosses by value only. -/
theorem scalar_calls_admitted_implies_zero_owned_leaves
    (pos : BoundaryPosition) (mode : CustodyMode) (shape : RecordShape)
    (hadm : checkRecordUse .scalarCalls pos mode shape = .admitted) :
    ownedLeafCount shape = 0 ∧ mode = .byValue := by
  unfold checkRecordUse at hadm
  cases hown : hasOwnedBytes shape with
  | true => simp [hown] at hadm
  | false =>
    simp only [hown, Bool.false_eq_true, ↓reduceIte] at hadm
    have hzero : ownedLeafCount shape = 0 := by
      cases hcnt : ownedLeafCount shape with
      | zero => rfl
      | succ n =>
        have hpos : 0 < ownedLeafCount shape := by omega
        have ht : hasOwnedBytes shape = true :=
          (hasOwnedBytes_iff_ownedLeafCount_pos shape).mpr hpos
        rw [hown] at ht
        cases ht
    cases mode <;> simp_all

/-- `source.resource-calls.v1` has no record vocabulary and refuses every
record with `Q020`. -/
theorem resource_calls_refuses_every_record
    (pos : BoundaryPosition) (mode : CustodyMode) (shape : RecordShape) :
    checkRecordUse .resourceCalls pos mode shape = .refused "Q020" := rfl

/-- No silent duplication or drop across any admitted `.qr` call: every record
admitted across a call boundary has zero owned `bytes` leaves, so copying it
across the call leaves the owned-leaf count unchanged (`0 + 0 = 0`). -/
theorem no_silent_duplication_across_admitted_calls
    (route : Route) (pos : BoundaryPosition) (mode : CustodyMode) (shape : RecordShape)
    (hcross : pos = .callArgument ∨ pos = .callReturn)
    (hadm : checkRecordUse route pos mode shape = .admitted) :
    ownedLeafCount shape = 0 ∧
      ownedLeafCount shape + ownedLeafCount shape = ownedLeafCount shape := by
  cases route with
  | scalarCalls =>
    have hzero := (scalar_calls_admitted_implies_zero_owned_leaves pos mode shape hadm).1
    exact ⟨hzero, by omega⟩
  | resourceCalls =>
    simp [checkRecordUse] at hadm
  | bufferEntryOnly =>
    cases hcross with
    | inl h => subst h; simp [checkRecordUse] at hadm
    | inr h => subst h; simp [checkRecordUse] at hadm

/-- Positive control: a plain scalar record (direct or nested) crosses a `.qr`
call by value on `source.scalar-calls.v1`. -/
theorem plain_scalar_record_crosses_scalar_call
    (pos : BoundaryPosition) (shape : RecordShape)
    (hplain : hasOwnedBytes shape = false) :
    checkRecordUse .scalarCalls pos .byValue shape = .admitted ∧
      verdictOf (checkRecordUse .scalarCalls pos .byValue shape) = .safe := by
  simp [checkRecordUse, verdictOf, hplain]

/-- Positive control: a record holding an owned `bytes` field is admitted for
single-function local use on `source.buffer.v1`. -/
theorem local_owned_record_admitted_on_buffer_route (shape : RecordShape) :
    checkRecordUse .bufferEntryOnly .singleFunctionLocal .byValue shape = .admitted ∧
      verdictOf (checkRecordUse .bufferEntryOnly .singleFunctionLocal .byValue shape) = .safe := by
  simp [checkRecordUse, verdictOf]

/-- Non-vacuity vectors covering flat owned records, nested owned records,
plain scalar records, and single-function local owned records. -/
theorem concrete_vectors_hold :
    let flatOwned : RecordShape := .record [.scalar, .ownedBytes]
    let nestedOwned : RecordShape := .record [.scalar, flatOwned]
    let plainNested : RecordShape := .record [.scalar, .record [.scalar, .scalar]]
    checkRecordUse .scalarCalls .callArgument .byValue flatOwned = .refused "Q020" ∧
    checkRecordUse .scalarCalls .callReturn .byValue flatOwned = .refused "Q020" ∧
    checkRecordUse .scalarCalls .callArgument .byValue nestedOwned = .refused "Q020" ∧
    checkRecordUse .resourceCalls .callArgument .own flatOwned = .refused "Q020" ∧
    checkRecordUse .bufferEntryOnly .callArgument .byValue flatOwned = .refused "Q051" ∧
    checkRecordUse .scalarCalls .callArgument .byValue plainNested = .admitted ∧
    checkRecordUse .scalarCalls .callReturn .byValue plainNested = .admitted ∧
    checkRecordUse .bufferEntryOnly .singleFunctionLocal .byValue flatOwned = .admitted := by
  decide

end QCore.QrOwnedRecordAcrossCall
