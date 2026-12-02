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

import QCore.HandOffStoredReturnObjectType

/-! Audited companion to HANDOFF-STORED-RETURN-OBJECT-TYPE (gateway rule
12m amended). -/

#print axioms QCore.HandOffStoredReturnObjectType.holds_refl
#print axioms QCore.HandOffStoredReturnObjectType.handoff_holds_is_holds
#print axioms QCore.HandOffStoredReturnObjectType.identical_test_agrees
#print axioms QCore.HandOffStoredReturnObjectType.handoff_admitted_test_agrees
#print axioms QCore.HandOffStoredReturnObjectType.refused_objects_are_refused
#print axioms QCore.HandOffStoredReturnObjectType.rel_toOp
#print axioms QCore.HandOffStoredReturnObjectType.stored_edge_is_returned_edge
#print axioms QCore.HandOffStoredReturnObjectType.operand_signed
#print axioms QCore.HandOffStoredReturnObjectType.a_stored_split_is_sound_per_class
#print axioms QCore.HandOffStoredReturnObjectType.handoff_vectors_hold
#print axioms QCore.HandOffStoredReturnObjectType.shared_admissions_are_kept
