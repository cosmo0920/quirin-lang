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
# Absent `Span.type` (field 17) conformance model (card `OTEL-PROTO-SPAN-TYPE-ABSENT`)

Formalizes conformance difference **D1** of `OTEL-PROTO-AUDIT`:

1. **Protobuf wire-field descriptor coverage**:
   - Upstream `opentelemetry.proto.trace.v1.Span` declares `type` as field `17`
     (`string`, length-delimited wire type, proto3 implicit presence).
   - The vendored `trace.pb-c.c` descriptor table (generated from v1.10.0)
     covers fields `1..16` and has no descriptor entry for field `17`.
   - `checkFieldConformance` detects the absence as `.fieldAbsentInVendored 17`
     if and only if the descriptor table omits field `17`.
2. **Fail-closed unknown-field preservation on decode**:
   - When a wire stream carries a field whose number is absent from the
     vendored descriptor table (specifically field `17`), decoding routes it
     strictly into `unknownFields`, never silently drops it, and never forges
     a known-field entry.
   - Total wire conservation holds: every input wire field appears in either
     `knownFields` or `unknownFields`, with exact length conservation and
     disjointness by descriptor presence.
3. **Fail-closed typed lookup & non-emission on encode**:
   - Looking up a field absent from the descriptor table refuses fail-closed
     with `.absentNotDecodable fieldNum`, even when wire field `17` is present
     in `unknownFields`.
   - Encoding a field absent from the descriptor table refuses fail-closed
     with `.refusedAbsentDescriptor fieldNum`; emission is possible only when
     the descriptor table covers the field number.
4. **Conformance fact vs defect discipline and discharge**:
   - D1 is a recorded conformance fact, never an `Unsafe` upstream defect claim.
   - Unresolved D1 stays `Unknown`; it discharges to `Safe` only when either
     the vendored descriptor table is regenerated with field `17` present or
     Phase B explicitly records field `17` as not decodable.

Corresponds to:
* `docs/reports/otel-proto-audit/README.md` (§3 Conformance difference D1, §6 Phase B)
* `docs/reports/otel-proto-audit/census.json` (`field-absent-in-vendored`, field 17)
* `crates/qcore-c-gateway/tests/otel_proto_span_type_absent.rs`
-/

namespace QCore.OtelProtoSpanTypeAbsent

/-! ## 1. Protobuf wire types, field declarations, and descriptor tables -/

/-- Protobuf wire type tags (proto3 binary encoding). -/
inductive WireType where
  | varint
  | fixed64
  | lengthDelimited
  | fixed32
  deriving DecidableEq, Repr

/-- Proto3 field presence discipline. -/
inductive ProtoPresence where
  | implicit
  | explicit
  | repeated
  deriving DecidableEq, Repr

/-- Upstream `.proto` field declaration. -/
structure ProtoFieldDecl where
  number : Nat
  name : String
  wireType : WireType
  presence : ProtoPresence
  deriving DecidableEq, Repr

/-- Pinned upstream `opentelemetry.proto.trace.v1.Span.type` declaration:
    field number 17, `string` (length-delimited), implicit presence. -/
def spanTypeField : ProtoFieldDecl :=
  { number := 17
    name := "type"
    wireType := .lengthDelimited
    presence := .implicit }

/-- Vendored `trace.pb-c.c` (v1.10.0) descriptor field numbers for `Span`:
    fields 1..16 are present; field 17 is absent. -/
def vendoredSpanFieldNumbers : List Nat :=
  [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]

/-- Regenerated descriptor field numbers for `Span` once field 17 is added. -/
def regeneratedSpanFieldNumbers : List Nat :=
  [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]

/-- Whether a protobuf-c descriptor table contains an entry for `fieldNum`. -/
def hasDescriptor (table : List Nat) (fieldNum : Nat) : Bool :=
  table.contains fieldNum

/-- Result of comparing an upstream field declaration against a vendored
    descriptor table. -/
inductive ConformanceStatus where
  | covered
  | fieldAbsentInVendored (fieldNum : Nat)
  deriving DecidableEq, Repr

/-- Check whether `decl` is covered by `table`. -/
def checkFieldConformance (table : List Nat) (decl : ProtoFieldDecl) : ConformanceStatus :=
  if hasDescriptor table decl.number then
    .covered
  else
    .fieldAbsentInVendored decl.number

theorem vendored_span_lacks_field_17 :
    hasDescriptor vendoredSpanFieldNumbers 17 = false := rfl

theorem vendored_span_detects_d1_gap :
    checkFieldConformance vendoredSpanFieldNumbers spanTypeField =
      .fieldAbsentInVendored 17 := rfl

theorem regenerated_span_covers_field_17 :
    checkFieldConformance regeneratedSpanFieldNumbers spanTypeField = .covered := rfl

theorem conformance_gap_iff_not_in_table (table : List Nat) (decl : ProtoFieldDecl) :
    checkFieldConformance table decl = .fieldAbsentInVendored decl.number ↔
      hasDescriptor table decl.number = false := by
  unfold checkFieldConformance
  cases h : hasDescriptor table decl.number with
  | false => simp
  | true => simp

theorem conformance_covered_iff_in_table (table : List Nat) (decl : ProtoFieldDecl) :
    checkFieldConformance table decl = .covered ↔
      hasDescriptor table decl.number = true := by
  unfold checkFieldConformance
  cases h : hasDescriptor table decl.number with
  | false => simp
  | true => simp

/-! ## 2. Wire-field decode and unknown-field preservation (fail-closed) -/

/-- A raw wire field read from an encoded protobuf stream. -/
structure WireField where
  number : Nat
  wireType : WireType
  payloadLen : Nat
  deriving DecidableEq, Repr

/-- Decoded protobuf-c message partition: fields matched by a descriptor entry
    versus fields preserved verbatim in `base.unknown_fields`. -/
structure DecodedMessage where
  knownFields : List WireField
  unknownFields : List WireField
  deriving DecidableEq, Repr

/-- Empty decoded message prior to unpacking any wire field. -/
def DecodedMessage.empty : DecodedMessage :=
  { knownFields := [], unknownFields := [] }

/-- Unpack a single wire field against `table`.
    Known field numbers populate `knownFields`; absent field numbers are
    preserved in `unknownFields` and never silently dropped or forged. -/
def decodeWireField (table : List Nat) (msg : DecodedMessage) (wf : WireField) :
    DecodedMessage :=
  if hasDescriptor table wf.number then
    { msg with knownFields := wf :: msg.knownFields }
  else
    { msg with unknownFields := wf :: msg.unknownFields }

/-- Unpack a full wire stream into known and unknown fields. -/
def decodeStream (table : List Nat) : List WireField → DecodedMessage
  | [] => DecodedMessage.empty
  | wf :: rest => decodeWireField table (decodeStream table rest) wf

/-- An absent field is preserved in `unknownFields` and leaves `knownFields`
    untouched. -/
theorem decode_absent_field_preserved_as_unknown
    (table : List Nat) (msg : DecodedMessage) (wf : WireField)
    (hAbsent : hasDescriptor table wf.number = false) :
    (decodeWireField table msg wf).knownFields = msg.knownFields ∧
      wf ∈ (decodeWireField table msg wf).unknownFields := by
  simp [decodeWireField, hAbsent]

/-- Specifically, wire field 17 (`Span.type`) unpacked against the vendored
    `Span` descriptor table is preserved in `unknownFields` and never enters
    `knownFields`. -/
theorem vendored_span_decode_field_17_is_unknown
    (msg : DecodedMessage) (wf : WireField) (h17 : wf.number = 17) :
    (decodeWireField vendoredSpanFieldNumbers msg wf).knownFields = msg.knownFields ∧
      wf ∈ (decodeWireField vendoredSpanFieldNumbers msg wf).unknownFields := by
  apply decode_absent_field_preserved_as_unknown
  rw [h17]
  rfl

/-- Total wire conservation: `decodeStream` never silently drops a wire field
    and never fabricates extra fields. -/
theorem decode_stream_conserves_wire_count (table : List Nat) (wire : List WireField) :
    (decodeStream table wire).knownFields.length +
      (decodeStream table wire).unknownFields.length = wire.length := by
  induction wire with
  | nil => rfl
  | cons wf rest ih =>
      simp only [decodeStream, decodeWireField]
      cases hasDescriptor table wf.number with
      | true =>
          simp only [↓reduceIte, List.length_cons]
          omega
      | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, List.length_cons]
          omega

/-- Every field in `knownFields` produced by `decodeStream` has a descriptor in
    `table` (no forged known field). -/
theorem decode_stream_known_has_descriptor
    (table : List Nat) (wire : List WireField) (wf : WireField)
    (hMem : wf ∈ (decodeStream table wire).knownFields) :
    hasDescriptor table wf.number = true := by
  induction wire with
  | nil =>
      simp [decodeStream, DecodedMessage.empty] at hMem
  | cons hd tl ih =>
      simp only [decodeStream, decodeWireField] at hMem
      cases hDesc : hasDescriptor table hd.number with
      | true =>
          simp only [hDesc, ↓reduceIte, List.mem_cons] at hMem
          cases hMem with
          | inl hEq =>
              rw [hEq]
              exact hDesc
          | inr hTl =>
              exact ih hTl
      | false =>
          simp only [hDesc, Bool.false_eq_true, ↓reduceIte] at hMem
          exact ih hMem

/-- Every field in `unknownFields` produced by `decodeStream` lacks a descriptor
    in `table`. -/
theorem decode_stream_unknown_lacks_descriptor
    (table : List Nat) (wire : List WireField) (wf : WireField)
    (hMem : wf ∈ (decodeStream table wire).unknownFields) :
    hasDescriptor table wf.number = false := by
  induction wire with
  | nil =>
      simp [decodeStream, DecodedMessage.empty] at hMem
  | cons hd tl ih =>
      simp only [decodeStream, decodeWireField] at hMem
      cases hDesc : hasDescriptor table hd.number with
      | true =>
          simp only [hDesc, ↓reduceIte] at hMem
          exact ih hMem
      | false =>
          simp only [hDesc, Bool.false_eq_true, ↓reduceIte, List.mem_cons] at hMem
          cases hMem with
          | inl hEq =>
              rw [hEq]
              exact hDesc
          | inr hTl =>
              exact ih hTl

/-- Every absent wire field in the input stream is preserved in `unknownFields`
    and excluded from `knownFields` (no silent drop, no forgery). -/
theorem decode_stream_preserves_absent_wire_field
    (table : List Nat) (wire : List WireField) (wf : WireField)
    (hIn : wf ∈ wire) (hAbsent : hasDescriptor table wf.number = false) :
    wf ∈ (decodeStream table wire).unknownFields ∧
      wf ∉ (decodeStream table wire).knownFields := by
  refine ⟨?_, ?_⟩
  · induction wire with
    | nil => cases hIn
    | cons hd tl ih =>
        simp only [decodeStream, decodeWireField]
        cases hIn with
        | head =>
            simp [hAbsent]
        | tail _ hTl =>
            cases hDesc : hasDescriptor table hd.number with
            | true =>
                simp only [↓reduceIte]
                exact ih hTl
            | false =>
                simp only [Bool.false_eq_true, ↓reduceIte]
                exact List.mem_cons_of_mem hd (ih hTl)
  · intro hKnown
    have hDesc := decode_stream_known_has_descriptor table wire wf hKnown
    rw [hAbsent] at hDesc
    cases hDesc

/-! ## 3. Fail-closed typed lookup and non-emission on encode -/

/-- Result of attempting to read a typed field from a decoded message. -/
inductive LookupOutcome where
  | decoded (wf : WireField)
  | notPresentOnWire
  | absentNotDecodable (fieldNum : Nat)
  deriving DecidableEq, Repr

/-- Typed lookup against `table`: if `fieldNum` is absent from `table`,
    lookup refuses fail-closed as `.absentNotDecodable fieldNum` regardless of
    whether `unknownFields` holds raw bytes for `fieldNum`. -/
def lookupKnownField (table : List Nat) (msg : DecodedMessage) (fieldNum : Nat) :
    LookupOutcome :=
  if hasDescriptor table fieldNum then
    match msg.knownFields.find? (fun wf => wf.number == fieldNum) with
    | some wf => .decoded wf
    | none => .notPresentOnWire
  else
    .absentNotDecodable fieldNum

/-- Result of attempting to emit a wire field through a generated encoder. -/
inductive EncodeOutcome where
  | emitted (wf : WireField)
  | refusedAbsentDescriptor (fieldNum : Nat)
  deriving DecidableEq, Repr

/-- Encode a wire field against `table`: fails closed if `table` has no
    descriptor for `wf.number`. -/
def encodeField (table : List Nat) (wf : WireField) : EncodeOutcome :=
  if hasDescriptor table wf.number then
    .emitted wf
  else
    .refusedAbsentDescriptor wf.number

theorem absent_descriptor_lookup_refused
    (table : List Nat) (msg : DecodedMessage) (fieldNum : Nat)
    (hAbsent : hasDescriptor table fieldNum = false) :
    lookupKnownField table msg fieldNum = .absentNotDecodable fieldNum := by
  simp [lookupKnownField, hAbsent]

theorem vendored_span_type_cannot_be_decoded_as_known (msg : DecodedMessage) :
    lookupKnownField vendoredSpanFieldNumbers msg 17 = .absentNotDecodable 17 :=
  absent_descriptor_lookup_refused vendoredSpanFieldNumbers msg 17 rfl

theorem absent_descriptor_encode_refused
    (table : List Nat) (wf : WireField)
    (hAbsent : hasDescriptor table wf.number = false) :
    encodeField table wf = .refusedAbsentDescriptor wf.number := by
  simp [encodeField, hAbsent]

theorem vendored_span_type_cannot_be_emitted
    (wf : WireField) (h17 : wf.number = 17) :
    encodeField vendoredSpanFieldNumbers wf = .refusedAbsentDescriptor 17 := by
  unfold encodeField
  rw [h17]
  rfl

theorem encode_emitted_implies_descriptor_present
    (table : List Nat) (wf out : WireField)
    (hEmit : encodeField table wf = .emitted out) :
    hasDescriptor table wf.number = true ∧ out = wf := by
  unfold encodeField at hEmit
  cases hDesc : hasDescriptor table wf.number with
  | false =>
      simp [hDesc] at hEmit
  | true =>
      simp [hDesc] at hEmit
      exact ⟨rfl, hEmit.symm⟩

/-! ## 4. Conformance discharge discipline (fact, never defect claim) -/

/-- Discharge basis for conformance difference D1 (`OTEL-PROTO-SPAN-TYPE-ABSENT`). -/
inductive DischargeBasis where
  | unresolved
  | regeneratedProtocol (table : List Nat)
  | phaseBRecordedNotDecodable
  deriving DecidableEq, Repr

/-- Verdict for D1 conformance status. -/
inductive ConformanceVerdict where
  | safe
  | unknown
  | unsafeClaim
  deriving DecidableEq, Repr

/-- Evaluate D1 discharge: unresolved stays `unknown`; a regenerated descriptor
    table discharges only if it covers field 17; Phase B's explicit
    not-decodable basis decision discharges cleanly; D1 never claims `unsafeClaim`. -/
def evaluateD1Discharge : DischargeBasis → ConformanceVerdict
  | .unresolved => .unknown
  | .regeneratedProtocol table =>
      if hasDescriptor table 17 then .safe else .unknown
  | .phaseBRecordedNotDecodable => .safe

theorem d1_unresolved_is_unknown :
    evaluateD1Discharge .unresolved = .unknown := rfl

theorem d1_never_claims_unsafe (basis : DischargeBasis) :
    evaluateD1Discharge basis ≠ .unsafeClaim := by
  cases basis with
  | unresolved => decide
  | phaseBRecordedNotDecodable => decide
  | regeneratedProtocol table =>
      simp only [evaluateD1Discharge]
      cases hasDescriptor table 17 <;> simp

theorem d1_regenerated_without_field_17_stays_unknown
    (table : List Nat) (hAbsent : hasDescriptor table 17 = false) :
    evaluateD1Discharge (.regeneratedProtocol table) = .unknown := by
  simp [evaluateD1Discharge, hAbsent]

theorem d1_safe_iff_discharged (basis : DischargeBasis) :
    evaluateD1Discharge basis = .safe ↔
      basis = .phaseBRecordedNotDecodable ∨
        ∃ table, basis = .regeneratedProtocol table ∧ hasDescriptor table 17 = true := by
  cases basis with
  | unresolved =>
      simp [evaluateD1Discharge]
  | phaseBRecordedNotDecodable =>
      simp [evaluateD1Discharge]
  | regeneratedProtocol table =>
      unfold evaluateD1Discharge
      cases h : hasDescriptor table 17 with
      | false =>
          simp [h]
      | true =>
          simp [h]

/-! ## 5. Concrete decidable control matrix -/

/-- Sample wire fields: known field 1 (`trace_id`, bytes) and absent field 17
    (`type`, string). -/
def sampleTraceIdWire : WireField :=
  { number := 1, wireType := .lengthDelimited, payloadLen := 16 }

def sampleSpanTypeWire : WireField :=
  { number := 17, wireType := .lengthDelimited, payloadLen := 8 }

/-- Concrete decidable control matrix exercising descriptor coverage,
    unknown-field preservation on decode, non-emission on encode, and D1
    discharge verdicts. -/
theorem control_otel_proto_span_type_absent_matrix :
    checkFieldConformance vendoredSpanFieldNumbers spanTypeField = .fieldAbsentInVendored 17 ∧
    checkFieldConformance regeneratedSpanFieldNumbers spanTypeField = .covered ∧
    (decodeStream vendoredSpanFieldNumbers [sampleTraceIdWire, sampleSpanTypeWire]).knownFields =
      [sampleTraceIdWire] ∧
    (decodeStream vendoredSpanFieldNumbers [sampleTraceIdWire, sampleSpanTypeWire]).unknownFields =
      [sampleSpanTypeWire] ∧
    lookupKnownField vendoredSpanFieldNumbers
      (decodeStream vendoredSpanFieldNumbers [sampleTraceIdWire, sampleSpanTypeWire]) 17 =
      .absentNotDecodable 17 ∧
    encodeField vendoredSpanFieldNumbers sampleSpanTypeWire = .refusedAbsentDescriptor 17 ∧
    encodeField vendoredSpanFieldNumbers sampleTraceIdWire = .emitted sampleTraceIdWire ∧
    encodeField regeneratedSpanFieldNumbers sampleSpanTypeWire = .emitted sampleSpanTypeWire ∧
    evaluateD1Discharge .unresolved = .unknown ∧
    evaluateD1Discharge (.regeneratedProtocol vendoredSpanFieldNumbers) = .unknown ∧
    evaluateD1Discharge (.regeneratedProtocol regeneratedSpanFieldNumbers) = .safe ∧
    evaluateD1Discharge .phaseBRecordedNotDecodable = .safe := by
  decide

end QCore.OtelProtoSpanTypeAbsent
