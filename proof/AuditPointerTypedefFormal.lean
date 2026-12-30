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

import QCore.PointerTypedefFormal
import QCore.Vectors.PointerTypedefFormalVectors

/-! Audited companion to card FQ-22 (gateway rule 68a). -/

#print axioms QCore.PointerTypedefFormal.an_agreeing_alias_formal_is_its_pointer_spelling
#print axioms QCore.PointerTypedefFormal.a_disagreeing_alias_reads_nothing
#print axioms QCore.PointerTypedefFormal.a_qualified_formal_reads_nothing
#print axioms QCore.PointerTypedefFormal.a_starred_or_array_formal_reads_nothing
#print axioms QCore.PointerTypedefFormal.a_non_scalar_pointee_reads_nothing
#print axioms QCore.PointerTypedefFormal.an_admitted_reading_is_the_pointer_element
#print axioms QCore.PointerTypedefFormal.the_decision_fails_closed
#print axioms QCore.PointerTypedefFormal.the_decision_is_the_models
#print axioms QCore.PointerTypedefFormal.an_agreeing_alias_declared_type_is_its_pointer_spelling
#print axioms QCore.PointerTypedefFormal.a_disagreeing_alias_declared_type_is_opaque
#print axioms QCore.PointerTypedefFormal.a_qualified_alias_declared_type_is_opaque
#print axioms QCore.PointerTypedefFormal.a_starred_or_array_alias_declared_type_is_opaque
#print axioms QCore.PointerTypedefFormal.a_non_struct_pointee_declared_type_is_opaque
#print axioms QCore.PointerTypedefFormal.an_admitted_declared_type_is_record_pointer
#print axioms QCore.PointerTypedefFormal.record_decision_fails_closed
#print axioms QCore.PointerTypedefFormal.record_decision_is_the_models
#print axioms QCore.PointerTypedefFormal.element_and_record_pointer_are_disjoint
#print axioms QCore.Vectors.PointerTypedefFormalVectors.formal_scalar_element_vectors_hold
#print axioms QCore.Vectors.PointerTypedefFormalVectors.formal_scalar_element_vectors_count
#print axioms QCore.Vectors.PointerTypedefFormalVectors.alias_record_pointer_vectors_hold
#print axioms QCore.Vectors.PointerTypedefFormalVectors.alias_record_pointer_vectors_count
