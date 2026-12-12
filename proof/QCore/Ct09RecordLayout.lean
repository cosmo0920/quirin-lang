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

import QCore.SourceRecord
import QCore.Ct09RecordFields
import QCore.UnionArmLayout

/-! CT09 C struct layout and designated-initializer separation proof (card
`PR-NATIVE`, discharging `CT09-PROOF-LAYOUT-UNPROVED`).

`QCore.Ct09RecordFields` proves the source-level access half of CT09
(`admitType`, `construct`, `project`). This module proves the C struct layout
and designated-initializer half:

* Given a `RecordLayout` (struct tag, total byte size, alignment, and each
  field's `(name, offset, size)`), `layoutValid` checks that the field list is
  nonempty with distinct names, every field has positive size and fits within
  `[0, totalSize)`, and every pair of distinct fields has disjoint byte ranges.
* Under `layoutValid`, writing one field's byte range preserves every other
  field's byte range (`write_preserves_other_fields`), a designated initializer
  writes each field's range only and leaves every field reading back its own
  supplied bytes regardless of initializer order
  (`designatedInit_writes_each_field_to_its_own_range`,
  `designatedInit_distinct_fields_read_their_own_values`), and no write escapes
  `[0, totalSize)` (`designatedInit_only_writes_within_record`).
* Instantiated on `ct09PointLayout` — Clang's layout of CT09's emitted
  `struct qcore_record_Point` (`f_x` at `[0, 4)`, `f_y` at `[4, 8)`,
  `f_weight` at `[8, 12)`, `sizeof = 12`, `align = 4`, identical across LP64
  and LLP64 because `int32_t` is 4 bytes with 4-byte alignment on both ABIs).

**Trust-boundary premise (constraint 28).** Clang's `-fdump-record-layouts-complete`
report for CT09's emitted C is trusted to match the layout Clang uses when
compiling that C, and the Rust-to-Lean transcription is maintained by review
and cross-checked by `ct09_layout_fingerprint`. -/
namespace QCore.Ct09RecordLayout

open QCore.SourceRecord
open QCore.Ct09RecordFields
open QCore.UnionArmLayout

/-- One direct struct member's byte layout as reported by Clang. -/
structure FieldLayout where
  name : FieldName
  offset : Nat
  size : Nat
  deriving DecidableEq, Repr

/-- A C struct's complete record layout as reported by Clang. -/
structure RecordLayout where
  tag : String
  totalSize : Nat
  align : Nat
  fields : List FieldLayout
  deriving DecidableEq, Repr

/-- The byte range `(offset, size)` occupied by a field. -/
def rangeOf (f : FieldLayout) : Range :=
  (f.offset, f.size)

/-- The C member names declared by a layout, in order. -/
def layoutFieldNames (l : RecordLayout) : List FieldName :=
  l.fields.map FieldLayout.name

/-- A field has positive size and sits within `[0, totalSize)`. -/
def fieldWithin (totalSize : Nat) (f : FieldLayout) : Bool :=
  decide (0 < f.size) && decide (f.offset + f.size ≤ totalSize)

/-- Every pair of distinct fields in the list has disjoint byte ranges. -/
def pairwiseDisjoint : List FieldLayout → Bool
  | [] => true
  | f :: rest =>
    rest.all (fun g => !overlap (rangeOf f) (rangeOf g)) && pairwiseDisjoint rest

/-- Total validity predicate for a Clang-reported C struct layout. -/
def layoutValid (l : RecordLayout) : Bool :=
  !l.fields.isEmpty
    && nodup (layoutFieldNames l)
    && l.fields.all (fieldWithin l.totalSize)
    && pairwiseDisjoint l.fields

/-- Look up a direct member by its C field name. -/
def findField : List FieldLayout → FieldName → Option FieldLayout
  | [], _ => none
  | f :: rest, fname => if f.name = fname then some f else findField rest fname

/-- A designated initializer supply: `(fieldName, byteValues)` pairs. -/
abbrev ByteInit := List (FieldName × (Nat → Nat))

/-- Apply one designated-initializer entry, writing only that field's byte range. -/
def applyFieldInit (l : RecordLayout) (m : Bytes) (entry : FieldName × (Nat → Nat)) : Bytes :=
  match findField l.fields entry.1 with
  | some f => UnionArmLayout.write m (rangeOf f) entry.2
  | none => m

/-- Byte-level semantics of a C designated initializer list over `l`. -/
def designatedInit (l : RecordLayout) (init : ByteInit) (m0 : Bytes) : Bytes :=
  init.foldl (applyFieldInit l) m0

/-! ## Structural lemmas -/

private theorem nodup_cons_elim {x : FieldName} {xs : List FieldName}
    (h : nodup (x :: xs) = true) : x ∉ xs ∧ nodup xs = true := by
  unfold nodup at h
  simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_false_iff_not] at h
  exact h

private theorem findField_mem {fs : List FieldLayout} {fname : FieldName} {f : FieldLayout}
    (h : findField fs fname = some f) : f ∈ fs ∧ f.name = fname := by
  induction fs with
  | nil => simp [findField] at h
  | cons hd tl ih =>
    unfold findField at h
    split at h
    · rename_i heq
      injection h with hf
      subst hf
      exact ⟨List.mem_cons_self .., heq⟩
    · obtain ⟨hmem, hname⟩ := ih h
      exact ⟨List.mem_cons_of_mem _ hmem, hname⟩

private theorem findField_of_mem {fs : List FieldLayout} {f : FieldLayout}
    (hnd : nodup (fs.map FieldLayout.name) = true) (hmem : f ∈ fs) :
    findField fs f.name = some f := by
  induction fs with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [List.map_cons] at hnd
    obtain ⟨hnotin, hnd_tl⟩ := nodup_cons_elim hnd
    cases hmem with
    | head => simp [findField]
    | tail _ htl =>
      have hne : hd.name ≠ f.name := by
        intro heq
        apply hnotin
        rw [heq]
        exact List.mem_map_of_mem htl
      unfold findField
      simp [hne]
      exact ih hnd_tl htl

private theorem pairwiseDisjoint_of_mem {fs : List FieldLayout}
    (hpd : pairwiseDisjoint fs = true) {f g : FieldLayout}
    (hf : f ∈ fs) (hg : g ∈ fs) (hne : f.name ≠ g.name) :
    overlap (rangeOf f) (rangeOf g) = false := by
  induction fs with
  | nil => cases hf
  | cons hd tl ih =>
    unfold pairwiseDisjoint at hpd
    simp only [Bool.and_eq_true] at hpd
    obtain ⟨hall, hpd_tl⟩ := hpd
    cases hf with
    | head =>
      cases hg with
      | head => exact absurd rfl hne
      | tail _ hgt =>
        have h1 := List.all_eq_true.mp hall g hgt
        simpa [Bool.not_eq_true'] using h1
    | tail _ hft =>
      cases hg with
      | head =>
        have h1 := List.all_eq_true.mp hall f hft
        rw [overlap_comm]
        simpa [Bool.not_eq_true'] using h1
      | tail _ hgt => exact ih hpd_tl hft hgt

private theorem layoutValid_parts {l : RecordLayout} (hv : layoutValid l = true) :
    l.fields ≠ []
      ∧ nodup (layoutFieldNames l) = true
      ∧ (∀ f ∈ l.fields, 0 < f.size ∧ f.offset + f.size ≤ l.totalSize)
      ∧ pairwiseDisjoint l.fields = true := by
  unfold layoutValid at hv
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at hv
  refine ⟨hv.1.1.1, hv.1.1.2, ?_, hv.2⟩
  intro f hf
  have h1 := List.all_eq_true.mp hv.1.2 f hf
  unfold fieldWithin at h1
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h1
  exact h1

private theorem read_write_self (m : Bytes) (r : Range) (v : Nat → Nat) :
    UnionArmLayout.read (UnionArmLayout.write m r v) r =
      fun k => if k < r.2 then some (v (r.1 + k)) else none := by
  funext k
  unfold UnionArmLayout.read UnionArmLayout.write
  by_cases hk : k < r.2
  · have hin : r.1 ≤ r.1 + k ∧ r.1 + k < r.1 + r.2 := by omega
    simp [hk, hin]
  · simp [hk]

/-! ## General layout and designated-initializer separation theorems -/

/-- **Writing one field's byte range preserves every other field's read.** -/
theorem write_preserves_other_fields {l : RecordLayout} (hv : layoutValid l = true)
    {f g : FieldLayout} (hf : f ∈ l.fields) (hg : g ∈ l.fields) (hne : f.name ≠ g.name)
    (m : Bytes) (v : Nat → Nat) :
    UnionArmLayout.read (UnionArmLayout.write m (rangeOf f) v) (rangeOf g) =
      UnionArmLayout.read m (rangeOf g) := by
  obtain ⟨-, -, -, hpd⟩ := layoutValid_parts hv
  have hdisj := pairwiseDisjoint_of_mem hpd hf hg hne
  exact a_disjoint_write_never_changes_the_read m (rangeOf f) (rangeOf g) v hdisj

/-- Any designated-initializer suffix that does not mention `f.name` leaves
`f`'s byte range untouched. -/
theorem designatedInit_preserves_unlisted {l : RecordLayout} (hv : layoutValid l = true)
    {f : FieldLayout} (hf : f ∈ l.fields) {init : ByteInit}
    (hnotin : f.name ∉ init.map Prod.fst) (m0 : Bytes) :
    UnionArmLayout.read (designatedInit l init m0) (rangeOf f) =
      UnionArmLayout.read m0 (rangeOf f) := by
  induction init generalizing m0 with
  | nil => rfl
  | cons hd tl ih =>
    simp only [List.map_cons, List.mem_cons, not_or] at hnotin
    obtain ⟨hne_hd, hnotin_tl⟩ := hnotin
    unfold designatedInit
    simp only [List.foldl_cons]
    have htl := ih hnotin_tl (applyFieldInit l m0 hd)
    unfold designatedInit at htl
    rw [htl]
    unfold applyFieldInit
    cases hfind : findField l.fields hd.1 with
    | none => rfl
    | some g =>
      obtain ⟨hg_mem, hg_name⟩ := findField_mem hfind
      have hne : g.name ≠ f.name := by
        rw [hg_name]
        exact fun heq => hne_hd heq.symm
      exact write_preserves_other_fields hv hg_mem hf hne m0 hd.2

/-- **Designated-initializer soundness.** In any valid struct layout, after
running a duplicate-free designated initializer `init`, reading any initialized
field `f` returns the exact bytes supplied for `f`, regardless of initializer
order or the initial memory contents `m0`. -/
theorem designatedInit_writes_each_field_to_its_own_range {l : RecordLayout}
    (hv : layoutValid l = true) {init : ByteInit} (hnd : nodup (init.map Prod.fst) = true)
    {f : FieldLayout} (hf : f ∈ l.fields) {bytes : Nat → Nat}
    (hmem : (f.name, bytes) ∈ init) (m0 : Bytes) :
    UnionArmLayout.read (designatedInit l init m0) (rangeOf f) =
      fun k => if k < f.size then some (bytes (f.offset + k)) else none := by
  induction init generalizing m0 with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [List.map_cons] at hnd
    obtain ⟨hnotin_tl, hnd_tl⟩ := nodup_cons_elim hnd
    unfold designatedInit
    simp only [List.foldl_cons]
    cases hmem with
    | head =>
      have hpres := designatedInit_preserves_unlisted hv hf hnotin_tl (applyFieldInit l m0 (f.name, bytes))
      unfold designatedInit at hpres
      rw [hpres]
      obtain ⟨-, hnd_l, -, -⟩ := layoutValid_parts hv
      have hfind := findField_of_mem hnd_l hf
      simp only [applyFieldInit, hfind]
      exact read_write_self m0 (rangeOf f) bytes
    | tail _ htl =>
      exact ih hnd_tl htl (applyFieldInit l m0 hd)

/-- **Distinct fields read their own values** under a valid layout and
duplicate-free designated initializer. -/
theorem designatedInit_distinct_fields_read_their_own_values {l : RecordLayout}
    (hv : layoutValid l = true) {init : ByteInit} (hnd : nodup (init.map Prod.fst) = true)
    {f1 f2 : FieldLayout} (hf1 : f1 ∈ l.fields) (hf2 : f2 ∈ l.fields)
    {v1 v2 : Nat → Nat} (h1 : (f1.name, v1) ∈ init) (h2 : (f2.name, v2) ∈ init)
    (m0 : Bytes) :
    UnionArmLayout.read (designatedInit l init m0) (rangeOf f1) =
        (fun k => if k < f1.size then some (v1 (f1.offset + k)) else none)
      ∧ UnionArmLayout.read (designatedInit l init m0) (rangeOf f2) =
        (fun k => if k < f2.size then some (v2 (f2.offset + k)) else none) :=
  ⟨designatedInit_writes_each_field_to_its_own_range hv hnd hf1 h1 m0,
   designatedInit_writes_each_field_to_its_own_range hv hnd hf2 h2 m0⟩

/-- **Spatial containment.** A designated initializer over a valid layout never
modifies any byte at or beyond `l.totalSize`. -/
theorem designatedInit_only_writes_within_record {l : RecordLayout}
    (hv : layoutValid l = true) (init : ByteInit) (m0 : Bytes)
    {i : Nat} (hi : l.totalSize ≤ i) :
    designatedInit l init m0 i = m0 i := by
  obtain ⟨-, -, hwithin, -⟩ := layoutValid_parts hv
  induction init generalizing m0 with
  | nil => rfl
  | cons hd tl ih =>
    unfold designatedInit
    simp only [List.foldl_cons]
    have htl := ih (applyFieldInit l m0 hd)
    unfold designatedInit at htl
    rw [htl]
    unfold applyFieldInit
    cases hfind : findField l.fields hd.1 with
    | none => rfl
    | some g =>
      obtain ⟨hg_mem, -⟩ := findField_mem hfind
      obtain ⟨-, hbound⟩ := hwithin g hg_mem
      have hout : ¬ (g.offset ≤ i ∧ i < g.offset + g.size) := by omega
      simp [UnionArmLayout.write, rangeOf, hout]

/-! ## CT09's Clang-reported `struct qcore_record_Point` layout -/

/-- CT09's emitted C struct layout: `struct qcore_record_Point { int32_t f_x;
int32_t f_y; int32_t f_weight; };`. Because `int32_t` is 4 bytes with 4-byte
alignment on both LP64 (Linux/macOS) and LLP64 (Windows), this layout is
identical across both target ABIs. -/
def ct09FieldX : FieldLayout := ⟨"f_x", 0, 4⟩
def ct09FieldY : FieldLayout := ⟨"f_y", 4, 4⟩
def ct09FieldWeight : FieldLayout := ⟨"f_weight", 8, 4⟩

def ct09PointLayout : RecordLayout :=
  { tag := "qcore_record_Point",
    totalSize := 12,
    align := 4,
    fields := [ct09FieldX, ct09FieldY, ct09FieldWeight] }

/-- Fingerprint of a `RecordLayout`, recomputed in Rust from Clang's actual
`-fdump-record-layouts-complete` output on CT09's emitted C. -/
def layoutFingerprint (l : RecordLayout) : Nat :=
  mixNats [mixStr l.tag, l.totalSize, l.align,
    mixNats (l.fields.map fun f => mixNats [mixStr f.name, f.offset, f.size])]

/-- Kernel-checked layout fingerprint cross-checked by `compiler/tests/ctp4_proof_legs.rs`. -/
theorem ct09_layout_fingerprint : layoutFingerprint ct09PointLayout = 9307735255504017746 := by
  decide

/-- CT09's Clang-reported `Point` layout is valid: nonempty, distinct member
names, all positive-size within 12 bytes, pairwise disjoint. -/
theorem ct09_layout_is_valid : layoutValid ct09PointLayout = true := by
  decide

/-- Explicit pairwise disjointness and containment of `f_x`, `f_y`, `f_weight`. -/
theorem ct09_layout_fields_pairwise_disjoint :
    overlap (rangeOf ct09FieldX) (rangeOf ct09FieldY) = false
      ∧ overlap (rangeOf ct09FieldX) (rangeOf ct09FieldWeight) = false
      ∧ overlap (rangeOf ct09FieldY) (rangeOf ct09FieldWeight) = false
      ∧ ct09FieldX.offset + ct09FieldX.size ≤ ct09PointLayout.totalSize
      ∧ ct09FieldY.offset + ct09FieldY.size ≤ ct09PointLayout.totalSize
      ∧ ct09FieldWeight.offset + ct09FieldWeight.size ≤ ct09PointLayout.totalSize := by
  decide

/-- The C member names in `ct09PointLayout` are exactly the `f_`-prefixed
declared field names of `QCore.Ct09RecordFields.ct09Point`. -/
theorem ct09_layout_matches_declared_fields :
    layoutFieldNames ct09PointLayout = (names ct09Point).map (fun n => "f_" ++ n) := by
  rfl

/-- CT09 `p = Point { x: 65, y: 66, weight: 40 }`: for any byte encoding `enc`
of `i32` values (endianness-independent), the designated initializer leaves
`f_x`, `f_y`, `f_weight` each reading back its own encoded bytes. -/
theorem ct09_p_designated_init_reads_own_values (enc : Int → Nat → Nat) (m0 : Bytes) :
    let init : ByteInit := [("f_x", enc 65), ("f_y", enc 66), ("f_weight", enc 40)]
    let m := designatedInit ct09PointLayout init m0
    UnionArmLayout.read m (rangeOf ct09FieldX) = (fun k => if k < 4 then some (enc 65 (0 + k)) else none)
      ∧ UnionArmLayout.read m (rangeOf ct09FieldY) = (fun k => if k < 4 then some (enc 66 (4 + k)) else none)
      ∧ UnionArmLayout.read m (rangeOf ct09FieldWeight) = (fun k => if k < 4 then some (enc 40 (8 + k)) else none) := by
  intro init m
  have hx := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldX) (by decide) (bytes := enc 65) (by simp [init, ct09FieldX]) m0
  have hy := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldY) (by decide) (bytes := enc 66) (by simp [init, ct09FieldY]) m0
  have hw := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldWeight) (by decide) (bytes := enc 40) (by simp [init, ct09FieldWeight]) m0
  exact ⟨hx, hy, hw⟩

/-- CT09 `q = Point { weight: 9, y: 2, x: 1 }`: even in source-reordered supply
order, the designated initializer leaves `f_weight`, `f_x`, `f_y` each reading
back its own encoded bytes. -/
theorem ct09_q_designated_init_reads_own_values (enc : Int → Nat → Nat) (m0 : Bytes) :
    let init : ByteInit := [("f_weight", enc 9), ("f_y", enc 2), ("f_x", enc 1)]
    let m := designatedInit ct09PointLayout init m0
    UnionArmLayout.read m (rangeOf ct09FieldWeight) = (fun k => if k < 4 then some (enc 9 (8 + k)) else none)
      ∧ UnionArmLayout.read m (rangeOf ct09FieldX) = (fun k => if k < 4 then some (enc 1 (0 + k)) else none)
      ∧ UnionArmLayout.read m (rangeOf ct09FieldY) = (fun k => if k < 4 then some (enc 2 (4 + k)) else none) := by
  intro init m
  have hw := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldWeight) (by decide) (bytes := enc 9) (by simp [init, ct09FieldWeight]) m0
  have hx := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldX) (by decide) (bytes := enc 1) (by simp [init, ct09FieldX]) m0
  have hy := designatedInit_writes_each_field_to_its_own_range ct09_layout_is_valid
    (init := init) (by rfl) (f := ct09FieldY) (by decide) (bytes := enc 2) (by simp [init, ct09FieldY]) m0
  exact ⟨hw, hx, hy⟩

/-- No designated initializer on `ct09PointLayout` writes beyond byte 12. -/
theorem ct09_layout_only_writes_within_twelve_bytes (init : ByteInit) (m0 : Bytes)
    {i : Nat} (hi : 12 ≤ i) :
    designatedInit ct09PointLayout init m0 i = m0 i :=
  designatedInit_only_writes_within_record ct09_layout_is_valid init m0 hi

/-! ## Negative controls (refusals) -/

/-- Control: overlapping fields (`f_x` at `[0, 4)`, `f_y` at `[2, 6)`) are refused. -/
theorem overlapping_layout_is_refused :
    layoutValid (RecordLayout.mk "qcore_record_Point" 12 4
      [⟨"f_x", 0, 4⟩, ⟨"f_y", 2, 4⟩, ⟨"f_weight", 8, 4⟩]) = false := by
  decide

/-- Control: a field extending past `totalSize` is refused. -/
theorem out_of_bounds_layout_is_refused :
    layoutValid (RecordLayout.mk "qcore_record_Point" 10 4
      [ct09FieldX, ct09FieldY, ct09FieldWeight]) = false := by
  decide

/-- Control: a zero-size field is refused. -/
theorem zero_size_field_is_refused :
    layoutValid (RecordLayout.mk "qcore_record_Point" 12 4
      [⟨"f_x", 0, 0⟩, ct09FieldY, ct09FieldWeight]) = false := by
  decide

/-- Control: duplicate C member names are refused. -/
theorem duplicate_member_layout_is_refused :
    layoutValid (RecordLayout.mk "qcore_record_Point" 12 4
      [⟨"f_x", 0, 4⟩, ⟨"f_x", 4, 4⟩, ct09FieldWeight]) = false := by
  decide

end QCore.Ct09RecordLayout
