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

import QCore.RelationalStoredReturnObjectType

/-! Audited companion to RELATIONAL-STORED-RETURN-OBJECT-TYPE (gateway rule
11r, (11)). -/

#print axioms QCore.RelationalStoredReturnObjectType.convert_in_range
#print axioms QCore.RelationalStoredReturnObjectType.admitted_range
#print axioms QCore.RelationalStoredReturnObjectType.admitted_conversion_preserves_value
#print axioms QCore.RelationalStoredReturnObjectType.admitted_test_agrees
#print axioms QCore.RelationalStoredReturnObjectType.admitted_class_preserved
#print axioms QCore.RelationalStoredReturnObjectType.refused_int_objects_have_counterexamples
#print axioms QCore.RelationalStoredReturnObjectType.bool_reading_is_unsound
#print axioms QCore.RelationalStoredReturnObjectType.wider_unsigned_is_unsound
#print axioms QCore.RelationalStoredReturnObjectType.object_vectors_hold
#print axioms QCore.RelationalStoredReturnObjectType.declaration_check_is_shared
