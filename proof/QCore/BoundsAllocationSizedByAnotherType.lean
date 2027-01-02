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

import QCore.IndexExtent

/-!
# Bounds allocation sized by another type
(card `BOUNDS-ALLOCATION-SIZED-BY-ANOTHER-TYPE`, gateway rules 11s / 11u)

Formalizes the fail-closed bounds boundary in
`crates/qcore-c-gateway/src/index_extent.rs` (`target`, `value_update`,
`return_extent`, `decide_access`, `analyze_bounds_c11`) for heap allocations
sized by a different type than their pointee (such as Fluent Bit's
`flb_processor_instance *instance = flb_calloc(1, sizeof(struct flb_filter_instance))`
or an under-allocated `malloc(sizeof(struct SmallHeader))` assigned to a larger
record pointer):

1. **Uncontracted heap allocation (`malloc` / `calloc` / `flb_calloc`)**:
   no current contract establishes a byte-size extent for a record pointer
   result, and `return_extent` refuses type-changing `BitCast` (`void * -> T *`).
   Every dereference or member access through the pointer therefore refuses
   fail-closed with `.undecided .missingExtent` (`bounds-missing-extent`),
   never certifying `.inBounds` or `.safe`.
2. **Type-changing pointer conversion (`BitCast`)**:
   in `index_extent.rs::target` and `value_update`, converting a pointer whose
   pointee type differs from the destination type (including `(T *)byte_alloc(...)`
   or `(T *)&other_obj`) drops any established extent and refuses fail-closed
   with `.undecided .missingExtent`, never certifying `.inBounds` or `.safe`.
3. **Matching-type positive controls**:
   a fixed-size automatic array (`T a[N]`), an address of a matching-type object
   (`&obj`), or a same-type `bounds_return_extent` contract (no type-changing
   `BitCast`) establishes a matching extent, certifying `.safe` for in-bounds
   accesses and `.unsafe` for definitely-reached out-of-bounds accesses.
4. **Byte-size discharge boundary (`typedAccessByteCheck`)**:
   formalizes the discharge condition for comparing an established allocation
   byte size against a typed member access `[fieldOffset, fieldOffset + fieldWidth)`
   via `QCore.IndexExtent.byteAccess`: unestablished sizes refuse fail-closed,
   allocations smaller than `fieldOffset + fieldWidth` decide `.outOfBounds`
   (never `.inBounds`), and `.inBounds` implies `fieldOffset + fieldWidth ≤ bytes`.
-/

namespace QCore.BoundsAllocationSizedByAnotherType

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   Describes elementAccess byteAccess boundsVerdict
   element_access_sound byte_access_sound
   safe_only_when_every_obligation_discharges
   unsafe_only_for_a_reachable_violation)

/-! ## Concrete record type IDs and LP64 sizes from `FB-PROCESSOR-INSTANCE-ALLOCATION-SIZE` -/

/-- Nominal type identifier for `struct flb_processor_instance`. -/
def flbProcessorTypeId : Nat := 1

/-- Nominal type identifier for `struct flb_filter_instance`. -/
def flbFilterTypeId : Nat := 2

/-- Nominal type identifier for a smaller record (under-allocation hazard). -/
def smallHeaderTypeId : Nat := 3

/-- Measured LP64 `sizeof(struct flb_processor_instance)` (bytes). -/
def flbProcessorSize : Nat := 152

/-- Measured LP64 `sizeof(struct flb_filter_instance)` (bytes). -/
def flbFilterSize : Nat := 216

/-- Example smaller record size (bytes), strictly less than `flbProcessorSize`. -/
def smallHeaderSize : Nat := 16

/-! ## Allocation and pointer provenance -/

/-- Provenance of a pointer assigned to a local of pointee type `pointeeType`. -/
inductive AllocSource where
  /-- Heap allocation (`malloc` / `calloc` / `flb_calloc`) with no record-typed
      extent contract (even if sized by `sizeof(allocTypeId)`). -/
  | uncontractedHeapAlloc (allocSizeBytes : Option Nat) (allocTypeId : Nat)
  /-- Pointer conversion (`BitCast` / `NoOp`) from `srcType` to `dstType`
      carrying an optional prior extent (`index_extent.rs::target`). -/
  | pointerConversion (sourceExtent : Option Count) (srcType dstType : Nat)
  /-- Fixed-size automatic array `T a[len]` of matching element type. -/
  | fixedAutoArray (len : Nat) (elemType : Nat)
  /-- Address-of a single local object `&obj` of type `objType` (extent 1). -/
  | addressOfObject (objType : Nat)
  /-- Same-type `bounds_return_extent(len, elements)` contract with `NoOp` cast. -/
  | sameTypeContractReturn (len : Nat) (elemType : Nat)
  deriving DecidableEq, Repr

/-- Extent established by `index_extent.rs` (`target`, `value_update`,
`return_extent`) when assigning `src` to a pointer with pointee `pointeeType`. -/
def establishedExtent (src : AllocSource) (pointeeType : Nat) : Option Count :=
  match src with
  | .uncontractedHeapAlloc _ _ => none
  | .pointerConversion ext srcType dstType =>
      if srcType = dstType ∧ dstType = pointeeType then ext else none
  | .fixedAutoArray len elemType =>
      if elemType = pointeeType then some (.const len) else none
  | .addressOfObject objType =>
      if objType = pointeeType then some (.const 1) else none
  | .sameTypeContractReturn len elemType =>
      if elemType = pointeeType then some (.const len) else none

/-! ## Obligations and function-level verdicts -/

/-- A single bounds obligation through a pointer of nominal pointee type. -/
structure Obligation where
  source : AllocSource
  pointeeType : Nat
  index : IndexFact
  reachable : Bool
  deriving DecidableEq, Repr

/-- Core decision of one typed access obligation (`index_extent.rs::decide_access`). -/
def decideObligation (o : Obligation) : Decision :=
  elementAccess (establishedExtent o.source o.pointeeType) o.index

/-- Map a `Decision` and reachability flag to `QCore.IndexExtent.Outcome`. -/
def outcomeOf (d : Decision) (reachable : Bool) : Outcome :=
  match d with
  | .inBounds => .inBounds
  | .outOfBounds => .violation reachable
  | .undecided .missingExtent => .unresolved 0
  | .undecided _ => .unresolved 1

/-- Unheld judgement pair `(actual, hypothetical)` for one obligation. -/
def obligationJudgement (o : Obligation) : Outcome × Outcome :=
  let out := outcomeOf (decideObligation o) o.reachable
  (out, out)

/-- Function-level bounds verdict (`QCore.IndexExtent.boundsVerdict`). -/
def functionVerdict (os : List Obligation) (reasons : Nat) : Verdict :=
  boundsVerdict (os.map obligationJudgement) reasons

/-! ## Fail-closed refusal laws for type-mismatched allocations -/

/-- An uncontracted heap allocation (`malloc` / `calloc` / `flb_calloc`),
regardless of what type's `sizeof` was passed, always refuses with
`missingExtent`. -/
theorem uncontracted_heap_alloc_refuses_missing_extent
    (allocSize : Option Nat) (allocType pointeeType : Nat) (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.uncontractedHeapAlloc allocSize allocType, pointeeType, idx, r⟩ =
      .undecided .missingExtent :=
  rfl

/-- An uncontracted heap allocation is never decided `.inBounds`. -/
theorem uncontracted_heap_alloc_never_in_bounds
    (allocSize : Option Nat) (allocType pointeeType : Nat) (idx : IndexFact) (r : Bool) :
    decideObligation ⟨.uncontractedHeapAlloc allocSize allocType, pointeeType, idx, r⟩ ≠
      .inBounds := by
  simp [decideObligation, establishedExtent, elementAccess]

/-- Any type-changing `BitCast` (`srcType ≠ dstType`), even if the source
pointer carried a known extent (e.g., `byte_alloc` or `&small`), drops the
extent and refuses with `missingExtent`. -/
theorem type_changing_bitcast_refuses_missing_extent
    (ext : Option Count) (srcType dstType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : srcType ≠ dstType) :
    decideObligation ⟨.pointerConversion ext srcType dstType, pointeeType, idx, r⟩ =
      .undecided .missingExtent := by
  simp [decideObligation, establishedExtent, hne, elementAccess]

/-- A type-changing `BitCast` is never decided `.inBounds`. -/
theorem type_changing_bitcast_never_in_bounds
    (ext : Option Count) (srcType dstType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : srcType ≠ dstType) :
    decideObligation ⟨.pointerConversion ext srcType dstType, pointeeType, idx, r⟩ ≠
      .inBounds := by
  rw [type_changing_bitcast_refuses_missing_extent ext srcType dstType pointeeType idx r hne]
  decide

/-- A fixed array of a different element type than `pointeeType` refuses
fail-closed with `missingExtent`. -/
theorem mismatched_fixed_array_refuses_missing_extent
    (len elemType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : elemType ≠ pointeeType) :
    decideObligation ⟨.fixedAutoArray len elemType, pointeeType, idx, r⟩ =
      .undecided .missingExtent := by
  simp [decideObligation, establishedExtent, hne, elementAccess]

/-- Taking the address of a different object type refuses fail-closed. -/
theorem mismatched_address_of_refuses_missing_extent
    (objType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : objType ≠ pointeeType) :
    decideObligation ⟨.addressOfObject objType, pointeeType, idx, r⟩ =
      .undecided .missingExtent := by
  simp [decideObligation, establishedExtent, hne, elementAccess]

/-- A contract-returned extent of a different element type refuses fail-closed. -/
theorem mismatched_contract_return_refuses_missing_extent
    (len elemType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : elemType ≠ pointeeType) :
    decideObligation ⟨.sameTypeContractReturn len elemType, pointeeType, idx, r⟩ =
      .undecided .missingExtent := by
  simp [decideObligation, establishedExtent, hne, elementAccess]

/-! ## Matching-type positive controls and OOB soundness -/

/-- A matching-type fixed automatic array with a proved constant in-bounds index
decides `.inBounds`. -/
theorem matching_fixed_array_in_bounds
    (len ty : Nat) (i : Int) (r : Bool) (hlo : 0 ≤ i) (hhi : i < (len : Int)) :
    decideObligation ⟨.fixedAutoArray len ty, ty, .const i, r⟩ = .inBounds := by
  simp [decideObligation, establishedExtent, elementAccess, QCore.IndexExtent.contained, hlo, hhi]

/-- A matching-type fixed automatic array with an out-of-bounds index decides
`.outOfBounds`. -/
theorem matching_fixed_array_oob_is_out_of_bounds
    (len ty : Nat) (i : Int) (r : Bool) (hoob : (len : Int) ≤ i) :
    decideObligation ⟨.fixedAutoArray len ty, ty, .const i, r⟩ = .outOfBounds := by
  have hnot : ¬ (0 ≤ i ∧ i < (len : Int)) := by omega
  simp [decideObligation, establishedExtent, elementAccess, QCore.IndexExtent.contained, hnot]

/-- Taking the address of a matching-type object decides `.inBounds` at index 0. -/
theorem matching_address_of_in_bounds (ty : Nat) (r : Bool) :
    decideObligation ⟨.addressOfObject ty, ty, .const 0, r⟩ = .inBounds := by
  simp [decideObligation, establishedExtent, elementAccess, QCore.IndexExtent.contained]

/-- A same-type `bounds_return_extent` contract decides `.inBounds` for `0 ≤ i < len`. -/
theorem matching_contract_return_in_bounds
    (len ty : Nat) (i : Int) (r : Bool) (hlo : 0 ≤ i) (hhi : i < (len : Int)) :
    decideObligation ⟨.sameTypeContractReturn len ty, ty, .const i, r⟩ = .inBounds := by
  simp [decideObligation, establishedExtent, elementAccess, QCore.IndexExtent.contained, hlo, hhi]

/-- Whenever `decideObligation` returns `.inBounds`, the index is strictly
within the established extent (backed by `QCore.IndexExtent.element_access_sound`). -/
theorem obligation_in_bounds_sound (env : Nat → Nat) (o : Obligation) (v : Int)
    (h : decideObligation o = .inBounds) (hv : Describes env o.index v) :
    ∃ n, establishedExtent o.source o.pointeeType = some n ∧ 0 ≤ v ∧ v < (n.eval env : Int) := by
  unfold decideObligation at h
  cases hext : establishedExtent o.source o.pointeeType with
  | none =>
      rw [hext] at h
      simp [elementAccess] at h
  | some n =>
      rw [hext] at h
      exact ⟨n, rfl, element_access_sound env n o.index v h hv⟩

/-! ## Function-level verdict theorems -/

/-- Any obligation deciding `.undecided .missingExtent` anywhere in the function
prevents `functionVerdict` from certifying `.safe`. -/
theorem any_missing_extent_blocks_safe (os : List Obligation) (reasons : Nat)
    (o : Obligation) (hmem : o ∈ os) (hmiss : decideObligation o = .undecided .missingExtent) :
    functionVerdict os reasons ≠ .safe := by
  intro hsafe
  have hall := safe_only_when_every_obligation_discharges (os.map obligationJudgement) reasons hsafe
  have hmem_j : obligationJudgement o ∈ os.map obligationJudgement :=
    List.mem_map_of_mem hmem
  have hpair := hall.2 (obligationJudgement o) hmem_j
  simp [obligationJudgement, hmiss, outcomeOf, QCore.IndexExtent.Outcome.clear] at hpair

/-- A single uncontracted heap allocation access yields `.unknown` (never `.safe`). -/
theorem uncontracted_heap_alloc_verdict_unknown
    (allocSize : Option Nat) (allocType pointeeType : Nat) (idx : IndexFact) (r : Bool) :
    functionVerdict [⟨.uncontractedHeapAlloc allocSize allocType, pointeeType, idx, r⟩] 0 =
      .unknown := by
  simp [functionVerdict, obligationJudgement, decideObligation, establishedExtent,
        elementAccess, outcomeOf, boundsVerdict]
  decide

/-- Concrete Fluent Bit case: `flb_processor_instance` allocated via
`flb_calloc(1, sizeof(struct flb_filter_instance))` (216 bytes vs 152 bytes)
stays `.unknown`, never `.safe`. -/
theorem flb_processor_sized_by_filter_stays_unknown :
    functionVerdict
      [⟨.uncontractedHeapAlloc (some flbFilterSize) flbFilterTypeId,
        flbProcessorTypeId, .const 0, true⟩] 0 = .unknown :=
  uncontracted_heap_alloc_verdict_unknown (some flbFilterSize) flbFilterTypeId flbProcessorTypeId
    (.const 0) true

/-- Concrete under-allocation case: `flb_processor_instance` allocated via
`flb_calloc(1, sizeof(struct flb_small_header))` (16 bytes vs 152 bytes)
stays `.unknown`, never `.safe`. -/
theorem flb_processor_sized_by_smaller_type_stays_unknown :
    functionVerdict
      [⟨.uncontractedHeapAlloc (some smallHeaderSize) smallHeaderTypeId,
        flbProcessorTypeId, .const 0, true⟩] 0 = .unknown :=
  uncontracted_heap_alloc_verdict_unknown (some smallHeaderSize) smallHeaderTypeId flbProcessorTypeId
    (.const 0) true

/-- A type-changing `BitCast` access yields `.unknown` (never `.safe`). -/
theorem type_changing_bitcast_verdict_unknown
    (ext : Option Count) (srcType dstType pointeeType : Nat) (idx : IndexFact) (r : Bool)
    (hne : srcType ≠ dstType) :
    functionVerdict [⟨.pointerConversion ext srcType dstType, pointeeType, idx, r⟩] 0 =
      .unknown := by
  simp [functionVerdict, obligationJudgement, decideObligation, establishedExtent, hne,
        elementAccess, outcomeOf, boundsVerdict]
  decide

/-- Positive control: matching-type fixed automatic array access certifies `.safe`. -/
theorem matching_fixed_array_verdict_safe
    (len ty : Nat) (i : Int) (r : Bool) (hlo : 0 ≤ i) (hhi : i < (len : Int)) :
    functionVerdict [⟨.fixedAutoArray len ty, ty, .const i, r⟩] 0 = .safe := by
  simp [functionVerdict, obligationJudgement, matching_fixed_array_in_bounds len ty i r hlo hhi,
        outcomeOf, boundsVerdict]
  decide

/-- Positive control: matching-type `&obj` access certifies `.safe`. -/
theorem matching_address_of_verdict_safe (ty : Nat) (r : Bool) :
    functionVerdict [⟨.addressOfObject ty, ty, .const 0, r⟩] 0 = .safe := by
  simp [functionVerdict, obligationJudgement, matching_address_of_in_bounds ty r,
        outcomeOf, boundsVerdict]
  decide

/-- Positive control: same-type `bounds_return_extent` access certifies `.safe`. -/
theorem matching_contract_return_verdict_safe
    (len ty : Nat) (i : Int) (r : Bool) (hlo : 0 ≤ i) (hhi : i < (len : Int)) :
    functionVerdict [⟨.sameTypeContractReturn len ty, ty, .const i, r⟩] 0 = .safe := by
  simp [functionVerdict, obligationJudgement,
        matching_contract_return_in_bounds len ty i r hlo hhi,
        outcomeOf, boundsVerdict]
  decide

/-- Out-of-bounds access on a matching-type fixed array (definitely reached)
certifies `.unsafe` (never `.safe`). -/
theorem matching_fixed_array_oob_verdict_unsafe
    (len ty : Nat) (i : Int) (hoob : (len : Int) ≤ i) :
    functionVerdict [⟨.fixedAutoArray len ty, ty, .const i, true⟩] 0 = .unsafe := by
  simp [functionVerdict, obligationJudgement,
        matching_fixed_array_oob_is_out_of_bounds len ty i true hoob,
        outcomeOf, boundsVerdict]
  decide

/-! ## Byte-size discharge boundary for typed member accesses -/

/-- Byte-level obligation per typed access (`offset + width <= establishedBytes`)
over `QCore.IndexExtent.byteAccess`:
- when `establishedBytes = none`, refuses fail-closed with `.missingExtent`;
- when `establishedBytes = some bytes`, delegates to `byteAccess`. -/
def typedAccessByteCheck (establishedBytes : Option Nat) (fieldOffset fieldWidth limit : Nat) :
    Decision :=
  match establishedBytes with
  | none => .undecided .missingExtent
  | some bytes => byteAccess bytes (fieldOffset : Int) fieldWidth limit

/-- Unestablished byte size refuses fail-closed. -/
theorem typed_access_unestablished_refuses (off w limit : Nat) :
    typedAccessByteCheck none off w limit = .undecided .missingExtent :=
  rfl

/-- When the established allocation byte size is strictly smaller than
`fieldOffset + fieldWidth` (allocation sized by a smaller type), `typedAccessByteCheck`
decides `.outOfBounds` and never `.inBounds`. -/
theorem typed_access_smaller_alloc_is_out_of_bounds
    (bytes off w limit : Nat) (hw : 0 < w) (hlim : off + w ≤ limit) (hsmall : bytes < off + w) :
    typedAccessByteCheck (some bytes) off w limit = .outOfBounds := by
  unfold typedAccessByteCheck byteAccess
  have hw0 : w ≠ 0 := by omega
  have hoff_nonneg : ¬ ((off : Int) < 0) := by omega
  have htoNat : ((off : Int).toNat) = off := by omega
  have hnot_over : ¬ (off + w > limit) := by omega
  have hnot_le : ¬ (off + w ≤ bytes) := by omega
  simp [hw0, hoff_nonneg, htoNat, hnot_over, hnot_le]

/-- When `0 < fieldWidth`, `fieldOffset + fieldWidth ≤ bytes`, and within
`limit`, `typedAccessByteCheck` decides `.inBounds`. -/
theorem typed_access_sufficient_alloc_is_in_bounds
    (bytes off w limit : Nat) (hw : 0 < w) (hlim : off + w ≤ limit) (hfit : off + w ≤ bytes) :
    typedAccessByteCheck (some bytes) off w limit = .inBounds := by
  unfold typedAccessByteCheck byteAccess
  have hw0 : w ≠ 0 := by omega
  have hoff_nonneg : ¬ ((off : Int) < 0) := by omega
  have htoNat : ((off : Int).toNat) = off := by omega
  have hnot_over : ¬ (off + w > limit) := by omega
  simp [hw0, hoff_nonneg, htoNat, hnot_over, hfit]

/-- Soundness of `typedAccessByteCheck`: `.inBounds` implies `0 < fieldWidth`
and `fieldOffset + fieldWidth ≤ bytes` (no overrun). -/
theorem typed_access_in_bounds_implies_no_overrun
    (bytes off w limit : Nat) (h : typedAccessByteCheck (some bytes) off w limit = .inBounds) :
    0 < w ∧ off + w ≤ bytes := by
  unfold typedAccessByteCheck at h
  have hs := byte_access_sound bytes (off : Int) w limit h
  omega

/-- Concrete check: `flb_processor_instance.config` (offset 144, width 8, end 152)
fits inside `sizeof(struct flb_filter_instance) = 216`. -/
theorem flb_processor_config_fits_in_filter_216 :
    typedAccessByteCheck (some flbFilterSize) 144 8 1000 = .inBounds :=
  typed_access_sufficient_alloc_is_in_bounds flbFilterSize 144 8 1000
    (by decide) (by decide) (by decide)

/-- Concrete check: `flb_processor_instance.config` (offset 144, width 8, end 152)
overruns a smaller 16-byte allocation (`outOfBounds`, never `inBounds`). -/
theorem flb_processor_config_overruns_small_16 :
    typedAccessByteCheck (some smallHeaderSize) 144 8 1000 = .outOfBounds :=
  typed_access_smaller_alloc_is_out_of_bounds smallHeaderSize 144 8 1000
    (by decide) (by decide) (by decide)

end QCore.BoundsAllocationSizedByAnotherType
