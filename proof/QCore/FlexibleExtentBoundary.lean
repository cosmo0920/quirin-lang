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

import QCore.LayoutExtents

/-!
# Flexible-array extent unestablished boundary (card CG17-FLEXIBLE-EXTENT-UNESTABLISHED)

Formalizes the fail-closed derivation and refusal boundary of gateway rule 11u
(`CG17-LAYOUT-DERIVED-EXTENTS`, implemented in
`crates/qcore-c-gateway/src/layout_extents.rs::flexible_extent` and
`layout_extents.rs::layout_report`):

* `flexibleExtent` derives `(size - memberOffset) / elemWidth` **only** when
  the allocation's byte size is established (`some size`), `elemWidth > 0`, and
  `memberOffset ≤ size`.
* Whenever the allocation size is unestablished (`none`: formal pointer,
  uncontracted allocation, or unknown size), `elemWidth = 0`, or
  `size < memberOffset`, `flexibleExtent` refuses fail-closed.
* Whenever `flexibleExtent` admits `elements count`, the derived count never
  overruns the allocation (`memberOffset + count * elemWidth ≤ size`) and is
  maximal (`size < memberOffset + (count + 1) * elemWidth`).
* In `layout_report`, missing Clang layout queries (`__builtin_offsetof` or
  `sizeof`) also refuse fail-closed with `sizeNotEstablished`.
-/

namespace QCore.FlexibleExtentBoundary

open QCore.LayoutExtents

/-! ## Core `flexibleExtent` refusal and admission boundary -/

/-- When the allocation size is unestablished (`none`), `flexibleExtent`
always refuses fail-closed with `sizeNotEstablished`. -/
theorem unestablished_size_refuses (memberOffset elemWidth : Nat) :
    flexibleExtent none memberOffset elemWidth = .refused .sizeNotEstablished :=
  rfl

/-- When the element width is zero, `flexibleExtent` refuses fail-closed with
`zeroWidth` (preventing division by zero). -/
theorem zero_width_refuses (size memberOffset : Nat) :
    flexibleExtent (some size) memberOffset 0 = .refused .zeroWidth := by
  simp [flexibleExtent]

/-- When the allocation size is strictly smaller than `offsetof(member)` and
element width is positive, `flexibleExtent` refuses fail-closed with
`belowMember` (preventing underflow). -/
theorem below_member_refuses (size memberOffset elemWidth : Nat)
    (hw : elemWidth ≠ 0) (hs : size < memberOffset) :
    flexibleExtent (some size) memberOffset elemWidth = .refused .belowMember := by
  simp [flexibleExtent, hw, hs]

/-- Exact characterization of when `flexibleExtent` admits an element count. -/
theorem admitted_iff (sizeOpt : Option Nat) (memberOffset elemWidth count : Nat) :
    flexibleExtent sizeOpt memberOffset elemWidth = .elements count ↔
      ∃ size, sizeOpt = some size ∧ elemWidth ≠ 0 ∧ memberOffset ≤ size ∧
        count = (size - memberOffset) / elemWidth := by
  cases sizeOpt with
  | none =>
      simp [flexibleExtent]
  | some size =>
      unfold flexibleExtent
      by_cases hw : elemWidth = 0
      · simp [hw]
      · by_cases hs : size < memberOffset
        · have hnot : ¬ memberOffset ≤ size := by omega
          simp [hw, hs, hnot]
        · have hle : memberOffset ≤ size := by omega
          simp [hw, hs, hle, eq_comm]

/-- Exact characterization of when `flexibleExtent` refuses fail-closed. -/
theorem refused_iff (sizeOpt : Option Nat) (memberOffset elemWidth : Nat) :
    (∃ r, flexibleExtent sizeOpt memberOffset elemWidth = .refused r) ↔
      sizeOpt = none ∨ elemWidth = 0 ∨ (∃ size, sizeOpt = some size ∧ size < memberOffset) := by
  cases sizeOpt with
  | none =>
      simp [flexibleExtent]
  | some size =>
      unfold flexibleExtent
      by_cases hw : elemWidth = 0
      · simp [hw]
      · by_cases hs : size < memberOffset
        · simp [hw, hs]
        · simp [hw, hs]

/-- No out-of-bounds overrun: whenever `flexibleExtent` admits `count`
elements, all `count` elements fit within `[memberOffset, size]`. -/
theorem admitted_no_overrun (size memberOffset elemWidth count : Nat)
    (h : flexibleExtent (some size) memberOffset elemWidth = .elements count) :
    memberOffset + count * elemWidth ≤ size := by
  rw [admitted_iff] at h
  obtain ⟨s, hs, _hw, hle, hcount⟩ := h
  injection hs with hs
  subst hs
  subst hcount
  have hmul : (size - memberOffset) / elemWidth * elemWidth ≤ size - memberOffset :=
    Nat.div_mul_le_self _ _
  omega

/-- Admitted extent is both sound (no overrun) and maximal (one additional
element would exceed `size`). -/
theorem admitted_exact_bound (size memberOffset elemWidth count : Nat)
    (h : flexibleExtent (some size) memberOffset elemWidth = .elements count) :
    memberOffset + count * elemWidth ≤ size ∧ size < memberOffset + (count + 1) * elemWidth :=
  ⟨admitted_no_overrun size memberOffset elemWidth count h,
   the_count_is_maximal size memberOffset elemWidth count h⟩

/-- Every valid element index `i < count` lies strictly inside the allocation. -/
theorem admitted_element_in_bounds (size memberOffset elemWidth count i : Nat)
    (h : flexibleExtent (some size) memberOffset elemWidth = .elements count)
    (hi : i < count) :
    memberOffset + (i + 1) * elemWidth ≤ size :=
  every_counted_element_lies_inside size memberOffset elemWidth count i h hi

/-- When `size = memberOffset` and `elemWidth > 0`, exactly zero elements fit. -/
theorem admitted_zero_elements_at_exact_offset (memberOffset elemWidth : Nat)
    (hw : elemWidth ≠ 0) :
    flexibleExtent (some memberOffset) memberOffset elemWidth = .elements 0 := by
  simp [flexibleExtent, hw]

/-- Admitted element counts are monotone in the established allocation size. -/
theorem admitted_monotone_in_size (s1 s2 memberOffset elemWidth c1 c2 : Nat)
    (h1 : flexibleExtent (some s1) memberOffset elemWidth = .elements c1)
    (h2 : flexibleExtent (some s2) memberOffset elemWidth = .elements c2)
    (hle : s1 ≤ s2) :
    c1 ≤ c2 := by
  rw [admitted_iff] at h1 h2
  obtain ⟨s1', hs1, _hw1, _ho1, hc1⟩ := h1
  obtain ⟨s2', hs2, _hw2, _ho2, hc2⟩ := h2
  injection hs1 with hs1
  injection hs2 with hs2
  subst hs1; subst hs2; subst hc1; subst hc2
  exact Nat.div_le_div_right (Nat.sub_le_sub_right hle memberOffset)

/-! ## Allocation-size origin and `layout_report` Clang-query wrapper -/

/-- Provenance of the allocation byte size for a flexible-array access. -/
inductive AllocOrigin where
  /-- Formal pointer parameter with no allocation-size contract. -/
  | formalPointer
  /-- Allocation from an uncontracted allocator. -/
  | uncontractedAllocation
  /-- Dynamic or otherwise unestablished allocation size. -/
  | unknownSize
  /-- Contract-established allocation byte size. -/
  | established (bytes : Nat)
  deriving DecidableEq, Repr

/-- Convert an `AllocOrigin` to the optional byte size passed to
`flexibleExtent`. Only `.established bytes` yields `some bytes`. -/
def AllocOrigin.toSize : AllocOrigin → Option Nat
  | .formalPointer => none
  | .uncontractedAllocation => none
  | .unknownSize => none
  | .established bytes => some bytes

theorem formal_pointer_refuses_size_not_established (memberOffset elemWidth : Nat) :
    flexibleExtent AllocOrigin.formalPointer.toSize memberOffset elemWidth =
      .refused .sizeNotEstablished :=
  rfl

theorem uncontracted_allocation_refuses_size_not_established (memberOffset elemWidth : Nat) :
    flexibleExtent AllocOrigin.uncontractedAllocation.toSize memberOffset elemWidth =
      .refused .sizeNotEstablished :=
  rfl

theorem unknown_size_refuses_size_not_established (memberOffset elemWidth : Nat) :
    flexibleExtent AllocOrigin.unknownSize.toSize memberOffset elemWidth =
      .refused .sizeNotEstablished :=
  rfl

/-- Model of `layout_extents::layout_report`'s flexible-array extent assembly:
missing Clang layout queries (`__builtin_offsetof` or `sizeof`) fail closed to
`sizeNotEstablished`. -/
def reportFlexibleExtent (alloc : AllocOrigin) (offsetQuery widthQuery : Option Nat) :
    FlexExtent :=
  match offsetQuery, widthQuery with
  | some memberOffset, some elemWidth => flexibleExtent alloc.toSize memberOffset elemWidth
  | _, _ => .refused .sizeNotEstablished

theorem missing_offset_query_refuses (alloc : AllocOrigin) (widthQuery : Option Nat) :
    reportFlexibleExtent alloc none widthQuery = .refused .sizeNotEstablished :=
  rfl

theorem missing_width_query_refuses (alloc : AllocOrigin) (offsetQuery : Option Nat) :
    reportFlexibleExtent alloc offsetQuery none = .refused .sizeNotEstablished := by
  cases offsetQuery <;> rfl

theorem report_unestablished_always_refuses (alloc : AllocOrigin)
    (offsetQuery widthQuery : Option Nat) (h : alloc.toSize = none) :
    reportFlexibleExtent alloc offsetQuery widthQuery = .refused .sizeNotEstablished := by
  cases offsetQuery with
  | none => rfl
  | some o =>
      cases widthQuery with
      | none => rfl
      | some w => simp [reportFlexibleExtent, h, flexibleExtent]

theorem report_admitted_no_overrun (alloc : AllocOrigin)
    (offsetQuery widthQuery : Option Nat) (count : Nat)
    (h : reportFlexibleExtent alloc offsetQuery widthQuery = .elements count) :
    ∃ size memberOffset elemWidth,
      alloc = .established size ∧
      offsetQuery = some memberOffset ∧
      widthQuery = some elemWidth ∧
      elemWidth ≠ 0 ∧
      memberOffset + count * elemWidth ≤ size := by
  cases offsetQuery with
  | none => simp [reportFlexibleExtent] at h
  | some o =>
      cases widthQuery with
      | none => simp [reportFlexibleExtent] at h
      | some w =>
          cases alloc with
          | formalPointer => simp [reportFlexibleExtent, AllocOrigin.toSize, flexibleExtent] at h
          | uncontractedAllocation =>
              simp [reportFlexibleExtent, AllocOrigin.toSize, flexibleExtent] at h
          | unknownSize => simp [reportFlexibleExtent, AllocOrigin.toSize, flexibleExtent] at h
          | established s =>
              simp only [reportFlexibleExtent, AllocOrigin.toSize] at h
              have hbound := admitted_no_overrun s o w count h
              rw [admitted_iff] at h
              obtain ⟨s', hs', hw, _hle, _hc⟩ := h
              injection hs' with hs'
              subst hs'
              exact ⟨s, o, w, rfl, rfl, rfl, hw, hbound⟩

/-! ## Concrete struct-layout conformance vectors -/

/-- Conformance vectors for `struct pkt { int len; unsigned char data[]; };`
(Clang layout: `offsetof = 4`, `sizeof(unsigned char) = 1`). -/
def pktBoundaryVectors : List (AllocOrigin × FlexExtent) :=
  [ (.formalPointer, .refused .sizeNotEstablished)
  , (.uncontractedAllocation, .refused .sizeNotEstablished)
  , (.unknownSize, .refused .sizeNotEstablished)
  , (.established 0, .refused .belowMember)
  , (.established 3, .refused .belowMember)
  , (.established 4, .elements 0)
  , (.established 5, .elements 1)
  , (.established 12, .elements 8)
  , (.established 64, .elements 60) ]

theorem pkt_boundary_vectors_hold :
    pktBoundaryVectors.all (fun (alloc, expected) =>
      reportFlexibleExtent alloc (some 4) (some 1) == expected) = true := by
  decide

/-- Conformance vectors for `struct pkt_i32 { int len; int items[]; };`
(Clang layout: `offsetof = 4`, `sizeof(int) = 4`). -/
def pktI32BoundaryVectors : List (AllocOrigin × FlexExtent) :=
  [ (.formalPointer, .refused .sizeNotEstablished)
  , (.uncontractedAllocation, .refused .sizeNotEstablished)
  , (.unknownSize, .refused .sizeNotEstablished)
  , (.established 0, .refused .belowMember)
  , (.established 3, .refused .belowMember)
  , (.established 4, .elements 0)
  , (.established 7, .elements 0)
  , (.established 8, .elements 1)
  , (.established 20, .elements 4)
  , (.established 22, .elements 4)
  , (.established 35, .elements 7) ]

theorem pkt_i32_boundary_vectors_hold :
    pktI32BoundaryVectors.all (fun (alloc, expected) =>
      reportFlexibleExtent alloc (some 4) (some 4) == expected) = true := by
  decide

end QCore.FlexibleExtentBoundary
