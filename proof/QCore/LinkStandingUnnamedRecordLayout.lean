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

import QCore.CrossUnitSummary
import QCore.FragmentLinkStanding

/-!
# Card `LINK-STANDING-UNNAMED-RECORD-LAYOUT`: fail-closed cross-unit layout agreement for untagged records and enums

Formalizes the rule 40 cross-unit type and record-layout agreement boundary for
untagged `struct`/`union`/`enum` types (`typedef struct { ... } T;`,
`typedef union { ... } U;`, `typedef enum { ... } E;`, and tagged records
containing unexpanded unnamed members such as `struct { ... } *p`,
`struct { ... } a[N]`, or `enum { ... } e`), paired with:

* `crates/qcore-c-gateway/src/link_call_type.rs` (`tag`, `canonical`,
  `parse_layouts`, `has_unexpanded_unnamed_member`, `agree`),
* `crates/qcore-c-gateway/src/fragment_link_facts.rs` and
  `crates/qcore-c-gateway/src/fragment_link_standing.rs` (`RecordLayout`,
  `FragmentCallSignature::differing_record`, `check_cross_unit_link_standing`),
* `crates/qcore-c-gateway/tests/link_standing_unnamed_record_layout.rs`
  (LLP64-safe positive and negative controls).

## What this module proves

1. **Untagged signature types refuse fail-closed (`renderSignatureType`)**:
   - Any signature naming an untagged record (`typedef struct { ... } T;` /
     `typedef union { ... } U;`) or untagged enum (`typedef enum { ... } E;`),
     directly or under any pointer indirection, renders to `none`
     (`untagged_record_renders_none`, `ptr_to_untagged_record_renders_none`,
     `untagged_enum_renders_none`, `ptr_to_untagged_enum_renders_none`).
   - Consequently `QCore.CrossUnitSummary.typeAgrees` returns `false`, and
     `rule40SignatureAgrees` refuses fail-closed.
2. **Tagged record layout agreement (`taggedLayoutAgrees`)**:
   - Two complete canonical layouts agree iff their canonical digests are equal
     (`tagged_layout_complete_agrees_iff`).
   - Any unprovable layout — whether from multiple differing layouts in one TU
     or from an unexpanded unnamed member (`struct { ... } *p`,
     `struct { ... } a[N]`, `enum { ... } e`) whose unit-local source location
     would be erased by normalization — refuses fail-closed on either side
     (`tagged_layout_unprovable_left_refuses`,
     `tagged_layout_unprovable_right_refuses`).
3. **Structural untagged record & enum agreement (`untaggedLayoutAgrees`,
   `untaggedEnumAgrees`)**:
   - Without a shared tag, an opaque/incomplete untagged record or enum cannot
     be assumed compatible across translation units: agreement holds iff both
     units provide complete, identical canonical layouts or enumerator lists
     (`untagged_layout_agrees_iff`, `untagged_enum_agrees_iff`).
   - Differing, incomplete (opaque), or unprovable (unexpanded unnamed member)
     layouts all refuse fail-closed.
4. **End-to-end rule 40 soundness & bridge to `QCore.CrossUnitSummary`**:
   - `rule40_admitted_implies_render_and_layouts_agree`: whenever
     `rule40SignatureAgrees` admits a call, both sides render to the same
     canonical signature (`typeAgrees = true`) and every named record's layout
     agrees (neither is `.unprovable`, and if both are `.complete` their
     digests match).
   - `untagged_signature_blocks_derived_admission` and
     `unprovable_layout_blocks_derived_admission`: bridge directly to
     `QCore.CrossUnitSummary.standing` and `QCore.CrossUnitSummary.admitted`,
     showing no untagged signature or unprovable layout can ever admit a
     cross-unit summary import.
-/

namespace QCore.LinkStandingUnnamedRecordLayout

open QCore.CrossUnitSummary

/-- Record tag keyword in C (`struct` or `union`). -/
inductive RecordTagKind where
  | structTag
  | unionTag
  deriving DecidableEq, Repr

/-- Identity of a C record type in a function signature. -/
inductive RecordIdentity where
  | tagged (kind : RecordTagKind) (name : String)
  | untagged
  deriving DecidableEq, Repr

/-- Identity of a C enumeration type in a function signature. -/
inductive EnumIdentity where
  | tagged (name : String)
  | untagged
  deriving DecidableEq, Repr

/-- Canonical layout status of a record in one translation unit.
    - `complete digest`: one canonical layout with no unexpanded unnamed
      members (embedded unnamed structs/unions expanded inline by Clang).
    - `incomplete`: forward-declared / opaque in this translation unit.
    - `unprovable`: multiple differing layouts in one TU, or contains an
      unexpanded unnamed record/enum member (`struct { ... } *p`,
      `struct { ... } a[N]`, `enum { ... } e`) whose identity cannot be
      proved equal after location stripping. -/
inductive LayoutState where
  | complete (digest : String)
  | incomplete
  | unprovable
  deriving DecidableEq, Repr

/-- Signature type node as inspected by `link_call_type::canonical`. -/
inductive SignatureType where
  | builtin (name : String)
  | ptr (pointee : SignatureType)
  | record (id : RecordIdentity)
  | enumTy (id : EnumIdentity)
  | unsupported
  deriving DecidableEq, Repr

/-- Canonical rendering of a signature type (`link_call_type::canonical` +
    `tag`). Returns `none` (fail-closed `TYPE_UNAVAILABLE`) for any untagged
    record, untagged enum, or unsupported node, including under pointers. -/
def renderSignatureType : SignatureType → Option String
  | .builtin name => if name.isEmpty then none else some name
  | .ptr pointee =>
    match renderSignatureType pointee with
    | some inner => some s!"ptr({inner})"
    | none => none
  | .record (.tagged .structTag name) =>
    if name.isEmpty then none else some s!"struct {name}"
  | .record (.tagged .unionTag name) =>
    if name.isEmpty then none else some s!"union {name}"
  | .record .untagged => none
  | .enumTy (.tagged name) =>
    if name.isEmpty then none else some s!"enum {name}"
  | .enumTy .untagged => none
  | .unsupported => none

theorem untagged_record_renders_none :
    renderSignatureType (.record .untagged) = none := rfl

theorem ptr_to_untagged_record_renders_none :
    renderSignatureType (.ptr (.record .untagged)) = none := rfl

theorem untagged_enum_renders_none :
    renderSignatureType (.enumTy .untagged) = none := rfl

theorem ptr_to_untagged_enum_renders_none :
    renderSignatureType (.ptr (.enumTy .untagged)) = none := rfl

theorem ptr_of_unrenderable_renders_none (t : SignatureType)
    (h : renderSignatureType t = none) :
    renderSignatureType (.ptr t) = none := by
  simp [renderSignatureType, h]

/-- Rule 40 layout agreement for a tagged record named in a signature
    (`link_call_type::agree` / `FragmentCallSignature::differing_record`).
    An opaque (`incomplete`) tagged record in one unit is compatible with a
    complete tagged record of the same tag in the other unit (C11 6.2.7p1),
    whereas any `unprovable` layout (ambiguous or containing an unexpanded
    unnamed member) or differing complete layouts refuse fail-closed. -/
def taggedLayoutAgrees (caller home : LayoutState) : Bool :=
  match caller, home with
  | .complete l, .complete r => decide (l = r)
  | .unprovable, _ => false
  | _, .unprovable => false
  | .incomplete, _ => true
  | _, .incomplete => true

theorem tagged_layout_complete_agrees_iff (l r : String) :
    taggedLayoutAgrees (.complete l) (.complete r) = true ↔ l = r := by
  simp [taggedLayoutAgrees]

theorem tagged_layout_differs_refuses (l r : String) (h : l ≠ r) :
    taggedLayoutAgrees (.complete l) (.complete r) = false := by
  simp [taggedLayoutAgrees, h]

theorem tagged_layout_unprovable_left_refuses (home : LayoutState) :
    taggedLayoutAgrees .unprovable home = false := by
  cases home <;> rfl

theorem tagged_layout_unprovable_right_refuses (caller : LayoutState) :
    taggedLayoutAgrees caller .unprovable = false := by
  cases caller <;> rfl

theorem tagged_layout_agrees_sound (caller home : LayoutState)
    (h : taggedLayoutAgrees caller home = true) :
    caller ≠ .unprovable ∧ home ≠ .unprovable ∧
      (∀ l r, caller = .complete l → home = .complete r → l = r) := by
  cases caller <;> cases home <;> simp [taggedLayoutAgrees] at h ⊢
  exact h

/-- Structural layout agreement for an untagged record across two translation
    units (C11 6.2.7p1). Because untagged records share no tag identity, an
    opaque (`incomplete`) or `unprovable` (unexpanded unnamed member) layout
    cannot be proved compatible and must refuse fail-closed. -/
def untaggedLayoutAgrees (caller home : LayoutState) : Bool :=
  match caller, home with
  | .complete l, .complete r => decide (l = r)
  | _, _ => false

theorem untagged_layout_agrees_iff (caller home : LayoutState) :
    untaggedLayoutAgrees caller home = true ↔
      ∃ d, caller = .complete d ∧ home = .complete d := by
  cases caller <;> cases home <;> simp [untaggedLayoutAgrees, eq_comm]

theorem untagged_layout_incomplete_left_refuses (home : LayoutState) :
    untaggedLayoutAgrees .incomplete home = false := by
  cases home <;> rfl

theorem untagged_layout_incomplete_right_refuses (caller : LayoutState) :
    untaggedLayoutAgrees caller .incomplete = false := by
  cases caller <;> rfl

theorem untagged_layout_unprovable_left_refuses (home : LayoutState) :
    untaggedLayoutAgrees .unprovable home = false := by
  cases home <;> rfl

theorem untagged_layout_unprovable_right_refuses (caller : LayoutState) :
    untaggedLayoutAgrees caller .unprovable = false := by
  cases caller <;> rfl

theorem untagged_layout_differs_refuses (l r : String) (h : l ≠ r) :
    untaggedLayoutAgrees (.complete l) (.complete r) = false := by
  simp [untaggedLayoutAgrees, h]

/-- Structural enumerator agreement for an untagged enum across two translation
    units (C11 6.2.7p1). An opaque enum (`none`) or differing enumerator lists
    refuse fail-closed. -/
def untaggedEnumAgrees (caller home : Option (List (String × Int))) : Bool :=
  typeAgrees caller home

theorem untagged_enum_agrees_iff (caller home : Option (List (String × Int))) :
    untaggedEnumAgrees caller home = true ↔
      ∃ cs, caller = some cs ∧ home = some cs :=
  typeAgrees_iff caller home

theorem untagged_enum_opaque_left_refuses (home : Option (List (String × Int))) :
    untaggedEnumAgrees none home = false :=
  missing_caller_type_disagrees home

theorem untagged_enum_opaque_right_refuses (caller : Option (List (String × Int))) :
    untaggedEnumAgrees caller none = false := by
  cases caller <;> rfl

theorem untagged_enum_differs_refuses (l r : List (String × Int)) (h : l ≠ r) :
    untaggedEnumAgrees (some l) (some r) = false := by
  simp [untaggedEnumAgrees, typeAgrees, h]

/-- Whether every named record's layout agrees between caller and home units. -/
def allTaggedLayoutsAgree (records : List (LayoutState × LayoutState)) : Bool :=
  records.all (fun p => taggedLayoutAgrees p.1 p.2)

theorem all_tagged_layouts_agree_iff (records : List (LayoutState × LayoutState)) :
    allTaggedLayoutsAgree records = true ↔
      ∀ p ∈ records, taggedLayoutAgrees p.1 p.2 = true := by
  simp [allTaggedLayoutsAgree]

/-- Rule 40 signature + record-layout agreement for a single-parameter
    cross-unit call (`link_call_type::read` + `link_call_type::agree`). -/
def rule40SignatureAgrees (callerTy homeTy : SignatureType)
    (records : List (LayoutState × LayoutState)) : Bool :=
  typeAgrees (renderSignatureType callerTy) (renderSignatureType homeTy) &&
    allTaggedLayoutsAgree records

theorem rule40_refuses_untagged_record_caller (homeTy : SignatureType)
    (records : List (LayoutState × LayoutState)) :
    rule40SignatureAgrees (.record .untagged) homeTy records = false := by
  simp [rule40SignatureAgrees, renderSignatureType, typeAgrees]

theorem rule40_refuses_untagged_record_home (callerTy : SignatureType)
    (records : List (LayoutState × LayoutState)) :
    rule40SignatureAgrees callerTy (.record .untagged) records = false := by
  cases renderSignatureType callerTy <;>
    simp [rule40SignatureAgrees, renderSignatureType, typeAgrees]

theorem rule40_refuses_ptr_untagged_record_caller (homeTy : SignatureType)
    (records : List (LayoutState × LayoutState)) :
    rule40SignatureAgrees (.ptr (.record .untagged)) homeTy records = false := by
  simp [rule40SignatureAgrees, renderSignatureType, typeAgrees]

theorem rule40_refuses_untagged_enum_caller (homeTy : SignatureType)
    (records : List (LayoutState × LayoutState)) :
    rule40SignatureAgrees (.enumTy .untagged) homeTy records = false := by
  simp [rule40SignatureAgrees, renderSignatureType, typeAgrees]

theorem rule40_refuses_untagged_enum_home (callerTy : SignatureType)
    (records : List (LayoutState × LayoutState)) :
    rule40SignatureAgrees callerTy (.enumTy .untagged) records = false := by
  cases renderSignatureType callerTy <;>
    simp [rule40SignatureAgrees, renderSignatureType, typeAgrees]

theorem rule40_refuses_unprovable_record_layout (callerTy homeTy : SignatureType)
    (records : List (LayoutState × LayoutState)) (p : LayoutState × LayoutState)
    (hp : p ∈ records) (hunp : p.1 = .unprovable ∨ p.2 = .unprovable) :
    rule40SignatureAgrees callerTy homeTy records = false := by
  have hfalse : taggedLayoutAgrees p.1 p.2 = false := by
    rcases hunp with h1 | h2
    · rw [h1]; exact tagged_layout_unprovable_left_refuses p.2
    · rw [h2]; exact tagged_layout_unprovable_right_refuses p.1
  have hall : allTaggedLayoutsAgree records = false := by
    cases h : allTaggedLayoutsAgree records
    · rfl
    · have ht := (all_tagged_layouts_agree_iff records).mp h p hp
      rw [hfalse] at ht
      exact absurd ht Bool.false_ne_true
  simp [rule40SignatureAgrees, hall]

/-- Soundness of rule 40 signature and layout admission: admission implies
    both sides render to the same canonical signature via `typeAgrees` and
    every named record has provably compatible layouts (neither `unprovable`,
    and equal canonical digests whenever both units complete it). -/
theorem rule40_admitted_implies_render_and_layouts_agree
    (callerTy homeTy : SignatureType)
    (records : List (LayoutState × LayoutState))
    (h : rule40SignatureAgrees callerTy homeTy records = true) :
    (∃ sig, renderSignatureType callerTy = some sig ∧
            renderSignatureType homeTy = some sig) ∧
      ∀ p ∈ records,
        p.1 ≠ .unprovable ∧ p.2 ≠ .unprovable ∧
          (∀ l r, p.1 = .complete l → p.2 = .complete r → l = r) := by
  simp only [rule40SignatureAgrees, Bool.and_eq_true] at h
  rcases h with ⟨htype, hlay⟩
  refine ⟨(typeAgrees_iff _ _).mp htype, ?_⟩
  intro p hp
  exact tagged_layout_agrees_sound p.1 p.2
    ((all_tagged_layouts_agree_iff records).mp hlay p hp)

/-- Bridge to `QCore.CrossUnitSummary`: when an untagged record or enum causes
    type extraction to fail (`typeAvailable = false`), rule 40 refuses standing
    and blocks cross-unit summary admission. -/
theorem untagged_signature_blocks_derived_admission {σ : Type}
    (definitions : List (CrossUnitSummary.Unit × Name)) (artifactDigest : String)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts) (declared : Name → Option σ)
    (home : Home σ) (source environment : String) (valid : Home σ → Prop)
    (hunavail : (facts home.function home.unit).typeAvailable = false) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home
        source environment valid :=
  derived_refusal_is_not_admitted definitions artifactDigest facts declared home
    source environment valid
    (unavailable_type_refuses (facts home.function home.unit) hunavail)

/-- Bridge to `QCore.CrossUnitSummary`: when differing or unprovable record
    layouts (such as an unexpanded unnamed member) cause type equality to fail
    (`typeEqual = false`), rule 40 refuses standing and blocks cross-unit
    summary admission. -/
theorem unprovable_layout_blocks_derived_admission {σ : Type}
    (definitions : List (CrossUnitSummary.Unit × Name)) (artifactDigest : String)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts) (declared : Name → Option σ)
    (home : Home σ) (source environment : String) (valid : Home σ → Prop)
    (hdiff : (facts home.function home.unit).typeEqual = false) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home
        source environment valid :=
  derived_refusal_is_not_admitted definitions artifactDigest facts declared home
    source environment valid
    (unequal_type_refuses (facts home.function home.unit) hdiff)

end QCore.LinkStandingUnnamedRecordLayout
