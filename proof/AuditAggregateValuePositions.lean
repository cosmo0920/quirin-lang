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

import QCore.AggregateValuePositions

/-! Audited companion to CG14-AGGREGATE-VALUE-POSITIONS (gateway rule 11f). -/

-- Record-value position gating (M08).
#print axioms QCore.AggregateValuePositions.returnByValue_refuses
#print axioms QCore.AggregateValuePositions.passByValue_refuses
#print axioms QCore.AggregateValuePositions.copyFromCall_refuses
#print axioms QCore.AggregateValuePositions.copyFromConditional_refuses
#print axioms QCore.AggregateValuePositions.non_copy_record_positions_refuse
#print axioms QCore.AggregateValuePositions.record_position_admitted_iff
#print axioms QCore.AggregateValuePositions.custody_free_statement_copy_admitted
#print axioms QCore.AggregateValuePositions.pointer_bearing_refused_everywhere
#print axioms QCore.AggregateValuePositions.copy_from_non_place_matches_decideCopy

-- Compound-literal position gating (M10).
#print axioms QCore.AggregateValuePositions.returnedAddress_refuses
#print axioms QCore.AggregateValuePositions.uncontractedCallActual_refuses
#print axioms QCore.AggregateValuePositions.assignedToPointer_refuses
#print axioms QCore.AggregateValuePositions.custodyTakingCallActual_refuses
#print axioms QCore.AggregateValuePositions.non_borrowed_literal_positions_refuse
#print axioms QCore.AggregateValuePositions.literal_position_admitted_iff
#print axioms QCore.AggregateValuePositions.borrowed_literal_actual_admitted
#print axioms QCore.AggregateValuePositions.literal_position_agrees_with_decideLiteral

-- Fail-closed function verdict soundness and positive controls.
#print axioms QCore.AggregateValuePositions.refused_is_sticky
#print axioms QCore.AggregateValuePositions.non_copy_record_verdict_unknown
#print axioms QCore.AggregateValuePositions.non_borrowed_literal_verdict_unknown
#print axioms QCore.AggregateValuePositions.custody_free_copies_verdict_safe
#print axioms QCore.AggregateValuePositions.borrowed_literal_actual_verdict_safe
