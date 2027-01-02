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

/-!
# Instance pointer `void *` and cross-type escapes fail closed (card `W47-FIELDS-BY-MEMBER-VOID-ESCAPES`)

Formalizes the fail-closed conformance boundary for
`W47-FIELDS-BY-MEMBER-VOID-ESCAPES` (gateway rules `10p` and `11j`,
`P-INSTANCE-FIELDS-BY-MEMBER`):

1. **Record-view classification (`loop_owner_premises_instance::fields_by_member`).**
   Every non-member use of a tracked record (`struct flb_input_instance` or
   `struct flb_input_collector`) recorded by `typed_dispatch_census` is
   classified without silent drops:
   - Whole-object assignments, copy-initializations, by-value parameters,
     initializer lists, unreadable records, byte-function calls (`memcpy`,
     `memset`, …), and character/byte pointer casts (`char *`, `unsigned char *`,
     `uint8_t *`, …) classify as `ViewClass.violation` and refute
     `P-INSTANCE-FIELDS-BY-MEMBER`.
   - Conversions to `void *` or an integer/non-pointer outside release
     functions (`flb_free`, `free`) and pointer comparisons classify as
     `ViewClass.escape` and are explicitly retained in the residual count.
   - Conversions to another non-character object pointer type (`struct other *`)
     classify as `ViewClass.otherType` and are explicitly retained in the
     residual count.
   - Only `void *` / integer conversions passed directly to a release function
     or used in a comparison classify as `ViewClass.harmless`.

2. **Explicit cast confinement on dispatch paths (`typed_dispatch_census`).**
   Any explicit cast on a dispatch's object path (`cast_on_object_path`) or
   around the called value forces `TypedRecord.unmatched`, preventing
   record-keyed narrowing across a cross-type or `void *` cast.

3. **Strict escape discharge and fail-closed gateway verdicts.**
   Missing record-view reads (`viewsRead = false`), any violation
   (`violations > 0`), any unfollowed `void *` / integer escape
   (`escapes > 0`), or any untied cross-type pointer cast (`otherTypes > 0`)
   fails closed as `AnalysisStatus.unknown` (never `AnalysisStatus.safe`).
   Conversely, a typed non-escaping positive control with complete record-view
   coverage, zero violations, zero escapes, and zero cross-type views
   certifies `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/typed_dispatch_census.rs`
  (`Reader::record_view`, `Reader::call`, `cast_on_object_path`, `TypedRecord`)
* `crates/qcore-c-gateway/src/loop_owner_premises_instance.rs`
  (`FieldsByMember`, `StepB::fields_by_member`, `StepB::head_premises`,
   `StepB::collector_instance_fixed`)
* `crates/qcore-c-gateway/tests/w47_fields_by_member_void_escapes.rs`
-/

namespace QCore.W47FieldsByMemberVoidEscapes

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-! ## 2. Record-view classification (`fields_by_member`) -/

/-- Destination type category of a pointer conversion recorded by
    `typed_dispatch_census::Reader::record_view`. -/
inductive DestType where
  /-- `void *` -/
  | voidPtr
  /-- `char *`, `unsigned char *`, `signed char *`, `uint8_t *`, `int8_t *` -/
  | bytePtr
  /-- Another non-character object pointer (`struct other_ctx *`, etc.). -/
  | otherObjectPtr
  /-- Non-pointer destination (integer cast or `(void) x` discard). -/
  | nonPointer
  deriving DecidableEq, Repr

/-- Context of a pointer conversion (`arg:<callee>`, `compare`, or `value`). -/
inductive ConvContext where
  /-- Passed to a listed release function (`flb_free`, `free`). -/
  | argRelease
  /-- Passed to a listed byte function (`memcpy`, `memset`, `memmove`, …). -/
  | argByteFn
  /-- Passed to any other function (`keep`, `flb_processor_create`, …). -/
  | argOther
  /-- Operand of a pointer comparison (`==`, `!=`, …). -/
  | compare
  /-- Stored into a local, struct `void *` member, or cast as a value. -/
  | value
  deriving DecidableEq, Repr

/-- Non-member record views emitted by `typed_dispatch_census`. -/
inductive RecordViewKind where
  | wholeAssign
  | copyInit
  | byValueParam
  | initList
  | conv (dest : DestType) (ctx : ConvContext)
  | unreadable
  deriving DecidableEq, Repr

/-- Classification bucket of `loop_owner_premises_instance::FieldsByMember`. -/
inductive ViewClass where
  | violation
  | escape
  | otherType
  | harmless
  deriving DecidableEq, Repr

/-- Exact mirror of `StepB::fields_by_member` classification logic. -/
def classifyView : RecordViewKind → ViewClass
  | .wholeAssign => .violation
  | .copyInit => .violation
  | .byValueParam => .violation
  | .initList => .violation
  | .unreadable => .violation
  | .conv dest ctx =>
    match ctx, dest with
    | .argByteFn, _ => .violation
    | _, .bytePtr => .violation
    | .argRelease, .voidPtr => .harmless
    | .argRelease, .nonPointer => .harmless
    | .compare, .voidPtr => .harmless
    | .compare, .nonPointer => .harmless
    | _, .voidPtr => .escape
    | _, .nonPointer => .escape
    | _, .otherObjectPtr => .otherType

theorem classifyView_byte_fn_always_violation (dest : DestType) :
    classifyView (.conv dest .argByteFn) = .violation := by
  cases dest <;> rfl

theorem classifyView_byte_ptr_always_violation (ctx : ConvContext) :
    classifyView (.conv .bytePtr ctx) = .violation := by
  cases ctx <;> rfl

theorem classifyView_void_arg_other_is_escape :
    classifyView (.conv .voidPtr .argOther) = .escape := rfl

theorem classifyView_void_value_is_escape :
    classifyView (.conv .voidPtr .value) = .escape := rfl

theorem classifyView_nonpointer_value_is_escape :
    classifyView (.conv .nonPointer .value) = .escape := rfl

theorem classifyView_other_type_value_is_otherType :
    classifyView (.conv .otherObjectPtr .value) = .otherType := rfl

theorem classifyView_other_type_arg_other_is_otherType :
    classifyView (.conv .otherObjectPtr .argOther) = .otherType := rfl

theorem classifyView_other_type_never_harmless (ctx : ConvContext) :
    classifyView (.conv .otherObjectPtr ctx) ≠ .harmless := by
  cases ctx <;> decide

theorem classifyView_void_release_is_harmless :
    classifyView (.conv .voidPtr .argRelease) = .harmless := rfl

theorem classifyView_void_compare_is_harmless :
    classifyView (.conv .voidPtr .compare) = .harmless := rfl

theorem classifyView_harmless_only_release_or_compare
    (v : RecordViewKind)
    (h : classifyView v = .harmless) :
    ∃ dest ctx,
      v = .conv dest ctx ∧
      (dest = .voidPtr ∨ dest = .nonPointer) ∧
      (ctx = .argRelease ∨ ctx = .compare) := by
  cases v with
  | wholeAssign => cases h
  | copyInit => cases h
  | byValueParam => cases h
  | initList => cases h
  | unreadable => cases h
  | conv dest ctx =>
    cases dest <;> cases ctx <;> simp [classifyView] at h
    · exact ⟨.voidPtr, .argRelease, rfl, Or.inl rfl, Or.inl rfl⟩
    · exact ⟨.voidPtr, .compare, rfl, Or.inl rfl, Or.inr rfl⟩
    · exact ⟨.nonPointer, .argRelease, rfl, Or.inr rfl, Or.inl rfl⟩
    · exact ⟨.nonPointer, .compare, rfl, Or.inr rfl, Or.inr rfl⟩

/-! ## 3. Accumulated `FieldsByMember` state and monotonicity -/

/-- Mirror of `loop_owner_premises_instance::FieldsByMember`. -/
structure FieldsByMemberState where
  viewsRead : Bool
  violations : Nat
  escapes : Nat
  otherTypes : Nat
  harmless : Nat
  deriving DecidableEq, Repr

/-- Update `FieldsByMemberState` with one classified view. -/
def recordViewStep (st : FieldsByMemberState) (v : RecordViewKind) :
    FieldsByMemberState :=
  match classifyView v with
  | .violation => { st with violations := st.violations + 1 }
  | .escape => { st with escapes := st.escapes + 1 }
  | .otherType => { st with otherTypes := st.otherTypes + 1 }
  | .harmless => { st with harmless := st.harmless + 1 }

/-- Fold all recorded non-member views into a `FieldsByMemberState`. -/
def evalRecordViews (viewsRead : Bool) (views : List RecordViewKind) :
    FieldsByMemberState :=
  views.foldl recordViewStep
    { viewsRead := viewsRead, violations := 0, escapes := 0, otherTypes := 0, harmless := 0 }

theorem recordViewStep_preserves_viewsRead
    (st : FieldsByMemberState) (v : RecordViewKind) :
    (recordViewStep st v).viewsRead = st.viewsRead := by
  unfold recordViewStep
  cases classifyView v <;> rfl

theorem recordViewStep_violations_monotone
    (st : FieldsByMemberState) (v : RecordViewKind) :
    st.violations ≤ (recordViewStep st v).violations := by
  unfold recordViewStep
  cases classifyView v <;> simp

theorem recordViewStep_escapes_monotone
    (st : FieldsByMemberState) (v : RecordViewKind) :
    st.escapes ≤ (recordViewStep st v).escapes := by
  unfold recordViewStep
  cases classifyView v <;> simp

theorem recordViewStep_otherTypes_monotone
    (st : FieldsByMemberState) (v : RecordViewKind) :
    st.otherTypes ≤ (recordViewStep st v).otherTypes := by
  unfold recordViewStep
  cases classifyView v <;> simp

theorem recordViewStep_escape_increments
    (st : FieldsByMemberState) (v : RecordViewKind)
    (h : classifyView v = .escape) :
    (recordViewStep st v).escapes = st.escapes + 1 := by
  simp [recordViewStep, h]

theorem recordViewStep_otherType_increments
    (st : FieldsByMemberState) (v : RecordViewKind)
    (h : classifyView v = .otherType) :
    (recordViewStep st v).otherTypes = st.otherTypes + 1 := by
  simp [recordViewStep, h]

theorem recordViewStep_violation_increments
    (st : FieldsByMemberState) (v : RecordViewKind)
    (h : classifyView v = .violation) :
    (recordViewStep st v).violations = st.violations + 1 := by
  simp [recordViewStep, h]

/-! ## 4. Explicit cast confinement on typed dispatch paths (`typed_dispatch_census`) -/

/-- Mirror of `typed_dispatch_census::TypedRecord`. -/
inductive TypedRecord where
  | record (id : Nat)
  | unmatched
  deriving DecidableEq, Repr

/-- Whether an explicit cast stands on the dispatch's object path or around
    the called value (`cast_on_object_path` / `CStyleCastExpr`). -/
inductive ObjectPathCast where
  | clean
  | explicitCastOnPath
  | explicitCastOnCallee
  deriving DecidableEq, Repr

/-- Mirror of `Reader::call`'s fail-closed dispatch record classification. -/
def classifyDispatch (cast : ObjectPathCast) (fieldRec : TypedRecord) : TypedRecord :=
  match cast with
  | .clean => fieldRec
  | .explicitCastOnPath => .unmatched
  | .explicitCastOnCallee => .unmatched

theorem classifyDispatch_cast_on_path_unmatched (fieldRec : TypedRecord) :
    classifyDispatch .explicitCastOnPath fieldRec = .unmatched := rfl

theorem classifyDispatch_cast_on_callee_unmatched (fieldRec : TypedRecord) :
    classifyDispatch .explicitCastOnCallee fieldRec = .unmatched := rfl

theorem classifyDispatch_record_requires_clean_path
    (cast : ObjectPathCast) (fieldRec : TypedRecord) (id : Nat)
    (h : classifyDispatch cast fieldRec = .record id) :
    cast = .clean ∧ fieldRec = .record id := by
  cases cast with
  | clean => exact ⟨rfl, h⟩
  | explicitCastOnPath => cases h
  | explicitCastOnCallee => cases h

/-! ## 5. Premise standing & strict escape-discharge verdict -/

/-- Standing of `P-INSTANCE-FIELDS-BY-MEMBER` in `head_premises`. -/
inductive PremiseStanding where
  | derivedClean
  | narrowedWithResiduals (escapes otherTypes : Nat)
  | refuted
  | underived
  deriving DecidableEq, Repr

/-- Evaluate `P-INSTANCE-FIELDS-BY-MEMBER` from `FieldsByMemberState`. -/
def evaluateFieldsByMember (st : FieldsByMemberState) : PremiseStanding :=
  if !st.viewsRead then
    .underived
  else if st.violations > 0 then
    .refuted
  else if st.escapes = 0 ∧ st.otherTypes = 0 then
    .derivedClean
  else
    .narrowedWithResiduals st.escapes st.otherTypes

/-- Strict fail-closed discharge decision for `W47-FIELDS-BY-MEMBER-VOID-ESCAPES`:
    `Safe` only when record views were read, no violation occurred, and either
    no escape/other-type cast exists or every escape is followed back to its
    own record type and every other-type cast is tied to a non-instance object. -/
def strictEscapeDischarge
    (st : FieldsByMemberState)
    (allEscapesFollowedBack : Bool)
    (otherTypeTiedNonInstance : Bool) : AnalysisStatus :=
  if !st.viewsRead then
    .unknown
  else if st.violations > 0 then
    .unknown
  else if st.escapes > 0 && !allEscapesFollowedBack then
    .unknown
  else if st.otherTypes > 0 && !otherTypeTiedNonInstance then
    .unknown
  else
    .safe

theorem strictEscapeDischarge_unread_unknown
    (st : FieldsByMemberState) (f t : Bool)
    (h : st.viewsRead = false) :
    strictEscapeDischarge st f t = .unknown := by
  simp [strictEscapeDischarge, h]

theorem strictEscapeDischarge_violation_unknown
    (st : FieldsByMemberState) (f t : Bool)
    (h : st.violations > 0) :
    strictEscapeDischarge st f t = .unknown := by
  unfold strictEscapeDischarge
  cases hread : st.viewsRead <;> simp [h]

theorem strictEscapeDischarge_unfollowed_void_escape_unknown
    (st : FieldsByMemberState) (t : Bool)
    (h : st.escapes > 0) :
    strictEscapeDischarge st false t = .unknown := by
  unfold strictEscapeDischarge
  cases hread : st.viewsRead
  · simp
  · by_cases hv : st.violations > 0
    · simp [hv]
    · simp [hv, h]

theorem strictEscapeDischarge_untied_other_type_unknown
    (st : FieldsByMemberState) (f : Bool)
    (h : st.otherTypes > 0) :
    strictEscapeDischarge st f false = .unknown := by
  unfold strictEscapeDischarge
  cases hread : st.viewsRead
  · simp
  · by_cases hv : st.violations > 0
    · simp [hv]
    · by_cases he : st.escapes > 0 && !f
      · simp [hv, he]
      · simp [hv, he, h]

theorem strictEscapeDischarge_clean_positive_control_safe
    (harmless : Nat) (f t : Bool) :
    strictEscapeDischarge
      { viewsRead := true, violations := 0, escapes := 0, otherTypes := 0, harmless := harmless }
      f t = .safe := by
  simp [strictEscapeDischarge]

theorem strictEscapeDischarge_safe_iff
    (st : FieldsByMemberState) (f t : Bool) :
    strictEscapeDischarge st f t = .safe ↔
      st.viewsRead = true ∧
      st.violations = 0 ∧
      (st.escapes = 0 ∨ f = true) ∧
      (st.otherTypes = 0 ∨ t = true) := by
  unfold strictEscapeDischarge
  cases hread : st.viewsRead
  · simp
  · cases hv : st.violations with
    | succ k => simp
    | zero =>
      cases he : st.escapes with
      | zero =>
        cases ho : st.otherTypes with
        | zero => simp
        | succ m =>
          cases t <;> simp
      | succ n =>
        cases f with
        | false => simp
        | true =>
          cases ho : st.otherTypes with
          | zero => simp
          | succ m =>
            cases t <;> simp

/-! ## 6. Per-unit gateway pointer-escape confinement -/

/-- Outcome of an instance pointer in per-unit gateway analysis. -/
inductive PointerFlowOutcome where
  /-- Typed, non-escaping instance pointer with clean custody. -/
  | typedNonEscapingClean
  /-- Instance pointer passed as `void *` to an uncontracted sink. -/
  | voidPtrEscapeUncontracted
  /-- Instance pointer stored into a `void *` struct member without local readback. -/
  | voidMemberStoreNoReadback
  /-- Instance pointer cast to another struct pointer type and passed out. -/
  | crossTypeCastEscape
  /-- Instance pointer cast to `unsigned char *` and accessed bytewise. -/
  | byteViewViolation
  deriving DecidableEq, Repr

/-- Fail-closed gateway verdict for each pointer-flow outcome. -/
def gatewayEscapeVerdict : PointerFlowOutcome → AnalysisStatus
  | .typedNonEscapingClean => .safe
  | .voidPtrEscapeUncontracted => .unknown
  | .voidMemberStoreNoReadback => .unknown
  | .crossTypeCastEscape => .unknown
  | .byteViewViolation => .unknown

theorem gatewayEscapeVerdict_void_escape_never_safe :
    gatewayEscapeVerdict .voidPtrEscapeUncontracted ≠ .safe := by
  decide

theorem gatewayEscapeVerdict_void_member_store_never_safe :
    gatewayEscapeVerdict .voidMemberStoreNoReadback ≠ .safe := by
  decide

theorem gatewayEscapeVerdict_cross_type_cast_never_safe :
    gatewayEscapeVerdict .crossTypeCastEscape ≠ .safe := by
  decide

theorem gatewayEscapeVerdict_byte_view_never_safe :
    gatewayEscapeVerdict .byteViewViolation ≠ .safe := by
  decide

theorem gatewayEscapeVerdict_positive_control_safe :
    gatewayEscapeVerdict .typedNonEscapingClean = .safe := rfl

/-! ## 7. Concrete conformance witness -/

/-- Concrete end-to-end witness for `W47-FIELDS-BY-MEMBER-VOID-ESCAPES`:
    1. A `void *` argument escape + cross-type cast + release call classifies
       1 escape, 1 other-type view, 1 harmless release, 0 violations, and
       fails closed (`unknown`) when unfollowed/untied.
    2. A byte-view cast (`unsigned char *`) or `memcpy` classifies as a
       violation and refutes `P-INSTANCE-FIELDS-BY-MEMBER`.
    3. An explicit cast on a dispatch's object path forces `TypedRecord.unmatched`.
    4. A typed non-escaping positive control with only a harmless release
       certifies `AnalysisStatus.safe`. -/
theorem concrete_w47_fields_by_member_void_escapes_witness :
    let stEscape :=
      evalRecordViews true
        [ .conv .voidPtr .argOther
        , .conv .otherObjectPtr .value
        , .conv .voidPtr .argRelease ]
    let stByteViolation :=
      evalRecordViews true
        [ .conv .bytePtr .value ]
    let stClean :=
      evalRecordViews true
        [ .conv .voidPtr .argRelease
        , .conv .voidPtr .compare ]
    stEscape.violations = 0 ∧
    stEscape.escapes = 1 ∧
    stEscape.otherTypes = 1 ∧
    stEscape.harmless = 1 ∧
    strictEscapeDischarge stEscape false false = .unknown ∧
    evaluateFieldsByMember stByteViolation = .refuted ∧
    strictEscapeDischarge stByteViolation true true = .unknown ∧
    classifyDispatch .explicitCastOnPath (.record 1) = .unmatched ∧
    classifyDispatch .clean (.record 1) = .record 1 ∧
    evaluateFieldsByMember stClean = .derivedClean ∧
    strictEscapeDischarge stClean false false = .safe ∧
    gatewayEscapeVerdict .voidPtrEscapeUncontracted = .unknown ∧
    gatewayEscapeVerdict .crossTypeCastEscape = .unknown ∧
    gatewayEscapeVerdict .typedNonEscapingClean = .safe := by
  decide

end QCore.W47FieldsByMemberVoidEscapes
