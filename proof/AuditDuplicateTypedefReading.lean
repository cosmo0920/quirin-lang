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

import QCore.DuplicateTypedefReading
import QCore.Vectors.DuplicateTypedefReadingVectors

/-! Audited companion to card FQ-44, gateway rule 12u amended
(`QCore.DuplicateTypedefReading`), extended by card
ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING. -/

#print axioms QCore.DuplicateTypedefReading.a_composed_reading_is_every_recordings_reading
#print axioms QCore.DuplicateTypedefReading.no_recording_refuses
#print axioms QCore.DuplicateTypedefReading.an_unread_recording_refuses
#print axioms QCore.DuplicateTypedefReading.a_shape_recording_refuses
#print axioms QCore.DuplicateTypedefReading.disagreeing_recordings_refuse
#print axioms QCore.DuplicateTypedefReading.agreeing_recordings_compose
#print axioms QCore.DuplicateTypedefReading.the_va_list_pair_composes
#print axioms QCore.DuplicateTypedefReading.a_folded_reading_is_spelled_only_from_a_spelling
#print axioms QCore.DuplicateTypedefReading.a_pointer_to_a_shape_never_composes
#print axioms QCore.DuplicateTypedefReading.the_widening_only_adds
#print axioms QCore.DuplicateTypedefReading.compose_two_composes_only_agreement
#print axioms QCore.DuplicateTypedefReading.compose_two_refuses_every_shape
#print axioms QCore.DuplicateTypedefReading.an_unread_reading_refuses
#print axioms QCore.DuplicateTypedefReading.record_keeps_an_unrecognised_body
#print axioms QCore.DuplicateTypedefReading.an_unrecognised_recording_refuses
#print axioms QCore.DuplicateTypedefReading.a_recognised_list_reads_as_before
#print axioms QCore.DuplicateTypedefReading.recording_only_withdraws
#print axioms QCore.DuplicateTypedefReading.read_shadowed_refuses_every_unrecognised_shadow
#print axioms QCore.DuplicateTypedefReading.read_shadowed_keeps_the_plain_reading

#print axioms QCore.Vectors.DuplicateTypedefReadingVectors.compose_two_vectors_hold
#print axioms QCore.Vectors.DuplicateTypedefReadingVectors.compose_two_vectors_count
#print axioms QCore.Vectors.DuplicateTypedefReadingVectors.read_shadowed_vectors_hold
#print axioms QCore.Vectors.DuplicateTypedefReadingVectors.read_shadowed_vectors_count
