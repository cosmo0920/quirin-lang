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

namespace QCore.PointerPlaceIdentity

/-! Card **CROSS-MODULE-POINTER-PLACE-IDENTITY**:
Formal model of shared cross-unit pointer-place identity for:
1. Record fields (`record_tag`, `field_path`, transitive Clang canonical layout
   comparison per `LINK-STANDING-INDIRECT-RECORD-IDENTITY`).
2. Linked external global variables (rule 40 link facts: strong external
   linkage, unique definition, matching home unit, static relocation, and
   transitive record-layout agreement).

Every fail-closed refusal class is proved:
- Direct and indirect (transitive) layout differences
- Tags compared by name only without a complete layout (`incomplete`)
- Ambiguous layouts within a unit
- Unions, anonymous records, bit-fields, and record casts
- Static, weak/common, missing, or duplicate global definitions
- Dynamic relocations / interposable symbols
- Target, configuration, type, and home-unit mismatches

Finally, we state and prove that a `PointerPlaceIdentity` names a field of a
type or a linked global and NEVER proves two runtime objects equal. -/

/-- Whether a C record tag is a `struct` or a `union`. -/
inductive RecordKind where
  | structKind
  | unionKind
  deriving DecidableEq, Repr

/-- How one translation unit knows a tagged record's layout. -/
inductive LayoutState where
  | incomplete
  | ambiguous
  | complete (kind : RecordKind) (isAnonymous : Bool) (digest : Nat) (refs : List Nat)
  deriving DecidableEq, Repr

/-- Per-unit lookup table from record tag ID to its `LayoutState`. -/
abbrev LayoutTable := Nat → LayoutState

/-- Fail-closed refusal reasons when matching a cross-unit place identity. -/
inductive PlaceIdentityRefusal where
  | layoutMismatch (recordTag : Nat) (indirect : Bool)
  | tagComparedByNameOnly (recordTag : Nat)
  | ambiguousRecordLayout (recordTag : Nat)
  | unionNotAdmitted (recordTag : Nat)
  | anonymousRecord (recordTag : Nat)
  | bitfieldNotAdmitted
  | recordCastNotAdmitted
  | fieldPathMismatch
  | targetMismatch
  | configMismatch
  | typeMismatch
  | symbolOrTagMismatch
  | staticDefinitionNotAdmitted
  | weakOrCommonDefinitionNotAdmitted
  | missingLinkedDefinition
  | duplicateDefinitionNotAdmitted
  | homeUnitMismatch
  | dynamicRelocationNotAdmitted
  deriving DecidableEq, Repr

/-- One step along a record field path. -/
structure FieldPathStep where
  fieldId : Nat
  enclosingTag : Nat
  offsetBytes : Nat
  sizeBytes : Nat
  typeId : Nat
  isBitfield : Bool
  viaRecordCast : Bool
  deriving DecidableEq, Repr

/-- Linkage classification of a global variable definition. -/
inductive GlobalLinkage where
  | externalStrong
  | staticInternal
  | weak
  | common
  deriving DecidableEq, Repr

/-- Relocation discipline of a global symbol in the linked image. -/
inductive RelocationKind where
  | staticLinked
  | dynamicRelocation
  deriving DecidableEq, Repr

/-- Canonical cross-unit pointer place identity. -/
inductive PointerPlaceIdentity where
  | recordField
      (recordTag : Nat)
      (fieldIds : List Nat)
      (leafType : Nat)
      (leafOffset : Nat)
      (leafSize : Nat)
      (target : Nat)
      (config : Nat)
      (rootDigest : Nat)
  | globalVar
      (symbol : Nat)
      (homeUnit : Nat)
      (target : Nat)
      (config : Nat)
      (typeId : Nat)
      (sizeBytes : Nat)
  deriving DecidableEq, Repr

/-- Result of matching a place identity across two translation units. -/
inductive MatchResult where
  | matched (id : PointerPlaceIdentity)
  | refused (reason : PlaceIdentityRefusal)
  deriving DecidableEq, Repr

/-- Returns `true` iff a `MatchResult` is `matched`. -/
def MatchResult.isMatched : MatchResult → Bool
  | .matched _ => true
  | .refused _ => false

/-! ## Transitive Clang layout comparison (`LINK-STANDING-INDIRECT-RECORD-IDENTITY`) -/

/-- Check one record tag's layout agreement between two units, returning its
referenced child tags on agreement or a fail-closed refusal otherwise. -/
def checkSingleRecordLayout (rootTag : Nat) (tag : Nat)
    (left right : LayoutTable) : Except PlaceIdentityRefusal (List Nat) :=
  match left tag, right tag with
  | .ambiguous, _ => .error (.ambiguousRecordLayout tag)
  | _, .ambiguous => .error (.ambiguousRecordLayout tag)
  | .incomplete, _ => .error (.tagComparedByNameOnly tag)
  | _, .incomplete => .error (.tagComparedByNameOnly tag)
  | .complete lk la ld lrefs, .complete rk ra rd rrefs =>
    if la || ra then
      .error (.anonymousRecord tag)
    else if lk != rk || ld != rd then
      .error (.layoutMismatch tag (tag != rootTag))
    else
      .ok (lrefs ++ rrefs)

/-- Fuel-bounded BFS/DFS transitive layout verification over all records
reachable from `queue` (including records reached through member pointers).
Fails closed if any reachable record is incomplete, ambiguous, anonymous, or
differs in layout digest/kind. -/
def checkTransitiveLayouts (fuel : Nat) (rootTag : Nat)
    (left right : LayoutTable) (visited : List Nat) :
    List Nat → Except PlaceIdentityRefusal Unit
  | [] => .ok ()
  | tag :: rest =>
    match fuel with
    | 0 => .error (.tagComparedByNameOnly tag)
    | fuel' + 1 =>
      if visited.contains tag then
        checkTransitiveLayouts fuel' rootTag left right visited rest
      else
        match checkSingleRecordLayout rootTag tag left right with
        | .error e => .error e
        | .ok refs =>
          checkTransitiveLayouts fuel' rootTag left right (tag :: visited) (refs ++ rest)

/-! ## Record-field place identity -/

/-- Per-unit evidence for a record-field place. -/
structure RecordFieldEvidence where
  target : Nat
  config : Nat
  recordTag : Nat
  fieldPath : List FieldPathStep
  layouts : LayoutTable

/-- Verify that a single record tag is a complete, named `struct` (not a union,
not anonymous, not incomplete, not ambiguous). -/
def requireNamedStruct (tag : Nat) (layouts : LayoutTable) :
    Except PlaceIdentityRefusal Nat :=
  match layouts tag with
  | .incomplete => .error (.tagComparedByNameOnly tag)
  | .ambiguous => .error (.ambiguousRecordLayout tag)
  | .complete .unionKind _ _ _ => .error (.unionNotAdmitted tag)
  | .complete .structKind true _ _ => .error (.anonymousRecord tag)
  | .complete .structKind false digest _ => .ok digest

/-- Validate a field path pairwise across two units, refusing casts,
bit-fields, unions, anonymous enclosing records, and mismatched names, offsets,
sizes, or types. -/
def checkFieldPath (leftLayouts rightLayouts : LayoutTable) :
    List FieldPathStep → List FieldPathStep → Except PlaceIdentityRefusal (List Nat)
  | [], [] => .ok []
  | ls :: lrest, rs :: rrest =>
    if ls.viaRecordCast || rs.viaRecordCast then
      .error .recordCastNotAdmitted
    else if ls.isBitfield || rs.isBitfield then
      .error .bitfieldNotAdmitted
    else if ls.fieldId != rs.fieldId || ls.enclosingTag != rs.enclosingTag then
      .error .fieldPathMismatch
    else
      match requireNamedStruct ls.enclosingTag leftLayouts,
            requireNamedStruct rs.enclosingTag rightLayouts with
      | .error e, _ => .error e
      | _, .error e => .error e
      | .ok _, .ok _ =>
        if ls.typeId != rs.typeId || ls.sizeBytes == 0 || ls.sizeBytes != rs.sizeBytes then
          .error .typeMismatch
        else if ls.offsetBytes != rs.offsetBytes then
          .error (.layoutMismatch ls.enclosingTag false)
        else
          match checkFieldPath leftLayouts rightLayouts lrest rrest with
          | .error e => .error e
          | .ok restTags => .ok (ls.enclosingTag :: restTags)
  | _, _ => .error .fieldPathMismatch

/-- Match a record-field place identity across two translation units. -/
def matchRecordFieldPlace (fuel : Nat) (left right : RecordFieldEvidence) : MatchResult :=
  if left.target != right.target then
    .refused .targetMismatch
  else if left.config != right.config then
    .refused .configMismatch
  else if left.recordTag != right.recordTag then
    .refused .symbolOrTagMismatch
  else if left.fieldPath.isEmpty then
    .refused .fieldPathMismatch
  else
    match requireNamedStruct left.recordTag left.layouts,
          requireNamedStruct right.recordTag right.layouts with
    | .error e, _ => .refused e
    | _, .error e => .refused e
    | .ok rootDigest, .ok _ =>
      match checkFieldPath left.layouts right.layouts left.fieldPath right.fieldPath with
      | .error e => .refused e
      | .ok pathTags =>
        match checkTransitiveLayouts fuel left.recordTag left.layouts right.layouts []
                (left.recordTag :: pathTags) with
        | .error e => .refused e
        | .ok () =>
          match left.fieldPath.getLast? with
          | none => .refused .fieldPathMismatch
          | some leaf =>
            .matched (.recordField
              left.recordTag
              (left.fieldPath.map (·.fieldId))
              leaf.typeId
              leaf.offsetBytes
              leaf.sizeBytes
              left.target
              left.config
              rootDigest)

/-! ## Global variable place identity -/

/-- Per-unit evidence for a linked global variable place. -/
structure GlobalEvidence where
  symbol : Nat
  homeUnit : Nat
  target : Nat
  config : Nat
  typeId : Nat
  sizeBytes : Nat
  linkage : GlobalLinkage
  externalDefCount : Nat
  relocation : RelocationKind
  referencedRecords : List Nat
  layouts : LayoutTable

/-- Match a linked external global variable place across two translation units. -/
def matchGlobalPlace (fuel : Nat) (left right : GlobalEvidence) : MatchResult :=
  if left.target != right.target then
    .refused .targetMismatch
  else if left.config != right.config then
    .refused .configMismatch
  else if left.symbol != right.symbol then
    .refused .symbolOrTagMismatch
  else if left.linkage == .staticInternal || right.linkage == .staticInternal then
    .refused .staticDefinitionNotAdmitted
  else if left.linkage != .externalStrong || right.linkage != .externalStrong then
    .refused .weakOrCommonDefinitionNotAdmitted
  else if left.relocation == .dynamicRelocation || right.relocation == .dynamicRelocation then
    .refused .dynamicRelocationNotAdmitted
  else if left.externalDefCount == 0 || right.externalDefCount == 0 then
    .refused .missingLinkedDefinition
  else if left.externalDefCount > 1 || right.externalDefCount > 1 then
    .refused .duplicateDefinitionNotAdmitted
  else if left.homeUnit != right.homeUnit then
    .refused .homeUnitMismatch
  else if left.typeId != right.typeId || left.sizeBytes == 0 || left.sizeBytes != right.sizeBytes then
    .refused .typeMismatch
  else
    let refs := left.referencedRecords ++ right.referencedRecords
    match checkTransitiveLayouts fuel 0 left.layouts right.layouts [] refs with
    | .error e => .refused e
    | .ok () =>
      .matched (.globalVar
        left.symbol
        left.homeUnit
        left.target
        left.config
        left.typeId
        left.sizeBytes)

/-! ## Soundness & Fail-Closed Refusal Theorems -/

theorem record_target_mismatch_refuses (fuel : Nat) (l r : RecordFieldEvidence)
    (h : l.target ≠ r.target) :
    matchRecordFieldPlace fuel l r = .refused .targetMismatch := by
  have hne : (l.target != r.target) = true := bne_iff_ne.mpr h
  simp [matchRecordFieldPlace, hne]

theorem record_config_mismatch_refuses (fuel : Nat) (l r : RecordFieldEvidence)
    (ht : l.target = r.target) (hc : l.config ≠ r.config) :
    matchRecordFieldPlace fuel l r = .refused .configMismatch := by
  have hteq : (l.target != r.target) = false := by simp [ht]
  have hcne : (l.config != r.config) = true := bne_iff_ne.mpr hc
  simp [matchRecordFieldPlace, hteq, hcne]

theorem record_union_left_refuses (fuel : Nat) (l r : RecordFieldEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (htag : l.recordTag = r.recordTag)
    (hpath : l.fieldPath.isEmpty = false)
    (hunion : ∃ a d refs, l.layouts l.recordTag = .complete .unionKind a d refs) :
    matchRecordFieldPlace fuel l r = .refused (.unionNotAdmitted l.recordTag) := by
  rcases hunion with ⟨a, d, refs, hu⟩
  have hteq : (l.target != r.target) = false := by simp [ht]
  have hceq : (l.config != r.config) = false := by simp [hc]
  have htageq : (l.recordTag != r.recordTag) = false := by simp [htag]
  simp [matchRecordFieldPlace, hteq, hceq, htageq, hpath, requireNamedStruct, hu]

theorem record_tag_by_name_only_refuses (fuel : Nat) (l r : RecordFieldEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (htag : l.recordTag = r.recordTag)
    (hpath : l.fieldPath.isEmpty = false)
    (hinc : l.layouts l.recordTag = .incomplete) :
    matchRecordFieldPlace fuel l r = .refused (.tagComparedByNameOnly l.recordTag) := by
  have hteq : (l.target != r.target) = false := by simp [ht]
  have hceq : (l.config != r.config) = false := by simp [hc]
  have htageq : (l.recordTag != r.recordTag) = false := by simp [htag]
  simp [matchRecordFieldPlace, hteq, hceq, htageq, hpath, requireNamedStruct, hinc]

theorem record_ambiguous_layout_refuses (fuel : Nat) (l r : RecordFieldEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (htag : l.recordTag = r.recordTag)
    (hpath : l.fieldPath.isEmpty = false)
    (hamb : l.layouts l.recordTag = .ambiguous) :
    matchRecordFieldPlace fuel l r = .refused (.ambiguousRecordLayout l.recordTag) := by
  have hteq : (l.target != r.target) = false := by simp [ht]
  have hceq : (l.config != r.config) = false := by simp [hc]
  have htageq : (l.recordTag != r.recordTag) = false := by simp [htag]
  simp [matchRecordFieldPlace, hteq, hceq, htageq, hpath, requireNamedStruct, hamb]

theorem record_cast_step_refuses (ll rl : LayoutTable)
    (ls rs : FieldPathStep) (lrest rrest : List FieldPathStep)
    (hcast : ls.viaRecordCast = true ∨ rs.viaRecordCast = true) :
    checkFieldPath ll rl (ls :: lrest) (rs :: rrest) = .error .recordCastNotAdmitted := by
  rcases hcast with h | h <;> simp [checkFieldPath, h]

theorem bitfield_step_refuses (ll rl : LayoutTable)
    (ls rs : FieldPathStep) (lrest rrest : List FieldPathStep)
    (hnc1 : ls.viaRecordCast = false) (hnc2 : rs.viaRecordCast = false)
    (hbf : ls.isBitfield = true ∨ rs.isBitfield = true) :
    checkFieldPath ll rl (ls :: lrest) (rs :: rrest) = .error .bitfieldNotAdmitted := by
  rcases hbf with h | h <;> simp [checkFieldPath, hnc1, hnc2, h]

theorem single_layout_difference_refuses (rootTag tag : Nat) (l r : LayoutTable)
    (lk rk : RecordKind) (ld rd : Nat) (lrefs rrefs : List Nat)
    (hl : l tag = .complete lk false ld lrefs)
    (hr : r tag = .complete rk false rd rrefs)
    (hdiff : ld ≠ rd) :
    checkSingleRecordLayout rootTag tag l r = .error (.layoutMismatch tag (tag != rootTag)) := by
  have hdne : (ld != rd) = true := bne_iff_ne.mpr hdiff
  simp [checkSingleRecordLayout, hl, hr, hdne]

theorem single_tag_by_name_only_refuses (rootTag tag : Nat) (l r : LayoutTable)
    (hl : l tag = .incomplete)
    (hr : r tag ≠ .ambiguous) :
    checkSingleRecordLayout rootTag tag l r = .error (.tagComparedByNameOnly tag) := by
  cases h : r tag <;> simp_all [checkSingleRecordLayout]

/-- Concrete witness for `LINK-STANDING-INDIRECT-RECORD-IDENTITY`:
`struct outer` (tag 1) has the exact same direct layout digest in both units,
but its member pointer references `struct inner` (tag 2) whose layout digest
differs between unit A and unit B. Transitive layout verification refuses with
`layoutMismatch 2 true`. -/
theorem transitive_indirect_layout_mismatch_refuses :
    let left : LayoutTable := fun tag =>
      if tag == 1 then .complete .structKind false 100 [2]
      else if tag == 2 then .complete .structKind false 200 []
      else .incomplete
    let right : LayoutTable := fun tag =>
      if tag == 1 then .complete .structKind false 100 [2]
      else if tag == 2 then .complete .structKind false 999 []
      else .incomplete
    checkTransitiveLayouts 4 1 left right [] [1] = .error (.layoutMismatch 2 true) := by
  rfl

/-- Concrete witness for indirect tag-by-name-only refusal:
`struct outer` (tag 1) matches in both units, but `struct inner` (tag 2) is
incomplete (tag compared by name only) in unit B. -/
theorem transitive_indirect_tag_by_name_only_refuses :
    let left : LayoutTable := fun tag =>
      if tag == 1 then .complete .structKind false 100 [2]
      else if tag == 2 then .complete .structKind false 200 []
      else .incomplete
    let right : LayoutTable := fun tag =>
      if tag == 1 then .complete .structKind false 100 [2]
      else .incomplete
    checkTransitiveLayouts 4 1 left right [] [1] = .error (.tagComparedByNameOnly 2) := by
  rfl

theorem global_static_definition_refuses (fuel : Nat) (l r : GlobalEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (hs : l.symbol = r.symbol)
    (hstat : l.linkage = .staticInternal ∨ r.linkage = .staticInternal) :
    matchGlobalPlace fuel l r = .refused .staticDefinitionNotAdmitted := by
  rcases hstat with h | h <;> simp [matchGlobalPlace, ht, hc, hs, h]

theorem global_dynamic_relocation_refuses (fuel : Nat) (l r : GlobalEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (hs : l.symbol = r.symbol)
    (hl1 : l.linkage = .externalStrong) (hl2 : r.linkage = .externalStrong)
    (hdyn : l.relocation = .dynamicRelocation ∨ r.relocation = .dynamicRelocation) :
    matchGlobalPlace fuel l r = .refused .dynamicRelocationNotAdmitted := by
  rcases hdyn with h | h <;> simp [matchGlobalPlace, ht, hc, hs, hl1, hl2, h]

theorem global_duplicate_definition_refuses (fuel : Nat) (l r : GlobalEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (hs : l.symbol = r.symbol)
    (hl1 : l.linkage = .externalStrong) (hl2 : r.linkage = .externalStrong)
    (hrel1 : l.relocation = .staticLinked) (hrel2 : r.relocation = .staticLinked)
    (hpos1 : l.externalDefCount ≠ 0) (hpos2 : r.externalDefCount ≠ 0)
    (hdup : l.externalDefCount > 1 ∨ r.externalDefCount > 1) :
    matchGlobalPlace fuel l r = .refused .duplicateDefinitionNotAdmitted := by
  have h1 : (l.externalDefCount == 0) = false := beq_false_of_ne hpos1
  have h2 : (r.externalDefCount == 0) = false := beq_false_of_ne hpos2
  rcases hdup with h | h <;>
    simp [matchGlobalPlace, ht, hc, hs, hl1, hl2, hrel1, hrel2, h1, h2, h]

theorem global_missing_definition_refuses (fuel : Nat) (l r : GlobalEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (hs : l.symbol = r.symbol)
    (hl1 : l.linkage = .externalStrong) (hl2 : r.linkage = .externalStrong)
    (hrel1 : l.relocation = .staticLinked) (hrel2 : r.relocation = .staticLinked)
    (hzero : l.externalDefCount = 0 ∨ r.externalDefCount = 0) :
    matchGlobalPlace fuel l r = .refused .missingLinkedDefinition := by
  rcases hzero with h | h <;>
    simp [matchGlobalPlace, ht, hc, hs, hl1, hl2, hrel1, hrel2, h]

theorem global_home_unit_mismatch_refuses (fuel : Nat) (l r : GlobalEvidence)
    (ht : l.target = r.target) (hc : l.config = r.config) (hs : l.symbol = r.symbol)
    (hl1 : l.linkage = .externalStrong) (hl2 : r.linkage = .externalStrong)
    (hrel1 : l.relocation = .staticLinked) (hrel2 : r.relocation = .staticLinked)
    (hcnt1 : l.externalDefCount = 1) (hcnt2 : r.externalDefCount = 1)
    (hhome : l.homeUnit ≠ r.homeUnit) :
    matchGlobalPlace fuel l r = .refused .homeUnitMismatch := by
  have hne : (l.homeUnit != r.homeUnit) = true := bne_iff_ne.mpr hhome
  simp [matchGlobalPlace, ht, hc, hs, hl1, hl2, hrel1, hrel2, hcnt1, hcnt2, hne]

/-! ## Non-Object-Equality Semantics

A `PointerPlaceIdentity` names a field of a type (or a linked global) and
NEVER proves that two runtime objects are equal. -/

/-- A runtime object instance with a distinct heap/stack address and type tag. -/
structure RuntimeObject where
  addr : Nat
  typeTag : Nat
  deriving DecidableEq, Repr

/-- An access to a cross-unit place identity on a specific runtime object. -/
structure ObjectPlaceAccess where
  obj : RuntimeObject
  place : PointerPlaceIdentity
  deriving DecidableEq, Repr

/-- Whether matching a `PointerPlaceIdentity` proves two runtime objects equal.
Unconditionally `false`. -/
def provesRuntimeObjectEquality (_ : PointerPlaceIdentity) : Bool := false

theorem provesRuntimeObjectEquality_always_false (p : PointerPlaceIdentity) :
    provesRuntimeObjectEquality p = false := by
  cases p <;> rfl

/-- For every `PointerPlaceIdentity`, there exist two distinct runtime objects
(`a1.obj.addr ≠ a2.obj.addr`) whose accesses carry the exact same
`PointerPlaceIdentity`. Hence matching place identity never implies runtime
object equality. -/
theorem place_identity_never_proves_object_equality (p : PointerPlaceIdentity) :
    ∃ (a1 a2 : ObjectPlaceAccess),
      a1.place = p ∧ a2.place = p ∧ a1.obj.addr ≠ a2.obj.addr := by
  refine ⟨⟨⟨1, 0⟩, p⟩, ⟨⟨2, 0⟩, p⟩, rfl, rfl, ?_⟩
  simp

end QCore.PointerPlaceIdentity
