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

import QCore.OtelProtoSpanTypeAbsent

/-!
Audit manifest for card `OTEL-PROTO-SPAN-TYPE-ABSENT`.

Verifies zero `sorry` and zero project axioms across:
1. Protobuf descriptor field-table coverage and conformance-gap detection for
   absent `opentelemetry.proto.trace.v1.Span.type` (field 17, string);
2. Fail-closed unknown-field preservation on decode, total wire conservation,
   and non-forgery of known fields;
3. Fail-closed typed lookup refusal and non-emission on encode for absent
   field 17;
4. Conformance discharge discipline (fact, never defect claim) and concrete
   control matrix.
-/

#print axioms QCore.OtelProtoSpanTypeAbsent.vendored_span_lacks_field_17
#print axioms QCore.OtelProtoSpanTypeAbsent.vendored_span_detects_d1_gap
#print axioms QCore.OtelProtoSpanTypeAbsent.regenerated_span_covers_field_17
#print axioms QCore.OtelProtoSpanTypeAbsent.conformance_gap_iff_not_in_table
#print axioms QCore.OtelProtoSpanTypeAbsent.conformance_covered_iff_in_table
#print axioms QCore.OtelProtoSpanTypeAbsent.decode_absent_field_preserved_as_unknown
#print axioms QCore.OtelProtoSpanTypeAbsent.vendored_span_decode_field_17_is_unknown
#print axioms QCore.OtelProtoSpanTypeAbsent.decode_stream_conserves_wire_count
#print axioms QCore.OtelProtoSpanTypeAbsent.decode_stream_known_has_descriptor
#print axioms QCore.OtelProtoSpanTypeAbsent.decode_stream_unknown_lacks_descriptor
#print axioms QCore.OtelProtoSpanTypeAbsent.decode_stream_preserves_absent_wire_field
#print axioms QCore.OtelProtoSpanTypeAbsent.absent_descriptor_lookup_refused
#print axioms QCore.OtelProtoSpanTypeAbsent.vendored_span_type_cannot_be_decoded_as_known
#print axioms QCore.OtelProtoSpanTypeAbsent.absent_descriptor_encode_refused
#print axioms QCore.OtelProtoSpanTypeAbsent.vendored_span_type_cannot_be_emitted
#print axioms QCore.OtelProtoSpanTypeAbsent.encode_emitted_implies_descriptor_present
#print axioms QCore.OtelProtoSpanTypeAbsent.d1_unresolved_is_unknown
#print axioms QCore.OtelProtoSpanTypeAbsent.d1_never_claims_unsafe
#print axioms QCore.OtelProtoSpanTypeAbsent.d1_regenerated_without_field_17_stays_unknown
#print axioms QCore.OtelProtoSpanTypeAbsent.d1_safe_iff_discharged
#print axioms QCore.OtelProtoSpanTypeAbsent.control_otel_proto_span_type_absent_matrix
