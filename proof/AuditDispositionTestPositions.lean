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

import QCore.DispositionTestPositions

/-! Audited companion to CG23-DISPOSITION-TEST-POSITIONS (gateway rule 11r). -/

-- Non-admitted positions refuse fail-closed (`relational-untested`).
#print axioms QCore.DispositionTestPositions.whileCond_refuses
#print axioms QCore.DispositionTestPositions.compoundConnective_refuses
#print axioms QCore.DispositionTestPositions.switchSelector_refuses
#print axioms QCore.DispositionTestPositions.interveningStatement_refuses
#print axioms QCore.DispositionTestPositions.untestedCall_refuses
#print axioms QCore.DispositionTestPositions.non_admitted_positions_refuse
#print axioms QCore.DispositionTestPositions.non_admitted_positions_never_instantiate

-- Admitted whole-`if` boundary and edge soundness.
#print axioms QCore.DispositionTestPositions.immediateAssignThenIf_agrees_with_wholeIfCall
#print axioms QCore.DispositionTestPositions.instantiateAt_eq_instantiated_iff
#print axioms QCore.DispositionTestPositions.instantiated_only_at_whole_if_positions
#print axioms QCore.DispositionTestPositions.instantiated_edge_soundness

-- Positive controls on `eq 0 / ne 0`.
#print axioms QCore.DispositionTestPositions.wholeIfCall_eq_zero_instantiates
#print axioms QCore.DispositionTestPositions.immediateAssignThenIf_eq_zero_instantiates

-- Fail-closed function verdict soundness.
#print axioms QCore.DispositionTestPositions.refused_is_sticky
#print axioms QCore.DispositionTestPositions.non_admitted_position_verdict_unknown
#print axioms QCore.DispositionTestPositions.admitted_positions_verdict_safe
