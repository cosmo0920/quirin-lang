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

import QCore.ReturnCorrelatedWrite
import QCore.Vectors.ReturnCorrelatedWriteVectors

/-! Audited companion to OUT-PARAM-ON-RETURN-INIT (a return-correlated write, gateway rule 123). -/

#print axioms QCore.ReturnCorrelatedWrite.negRel_sat
#print axioms QCore.ReturnCorrelatedWrite.implies_sound
#print axioms QCore.ReturnCorrelatedWrite.implies_complete
#print axioms QCore.ReturnCorrelatedWrite.discharged_use_is_written
#print axioms QCore.ReturnCorrelatedWrite.a_reaching_unwritten_value_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.exists_outside
#print axioms QCore.ReturnCorrelatedWrite.failure_branch_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.wrong_constant_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.weaker_relation_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.untested_result_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.every_premise_is_needed
#print axioms QCore.ReturnCorrelatedWrite.the_rule_only_removes
#print axioms QCore.ReturnCorrelatedWrite.the_measured_shapes_discharge
#print axioms QCore.ReturnCorrelatedWrite.dischargesArgs_sound
#print axioms QCore.ReturnCorrelatedWrite.narrowed_fact_admitted_sound
#print axioms QCore.ReturnCorrelatedWrite.discharged_counted_use_is_written
#print axioms QCore.ReturnCorrelatedWrite.narrowed_eq_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.narrowed_out_of_range_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.partial_or_mismatched_count_keeps_missing
#print axioms QCore.ReturnCorrelatedWrite.byte_count_measured_shapes_discharge

#print axioms QCore.Vectors.ReturnCorrelatedWriteVectors.discharges_vectors_hold
#print axioms QCore.Vectors.ReturnCorrelatedWriteVectors.implies_vectors_hold
#print axioms QCore.Vectors.ReturnCorrelatedWriteVectors.narrowed_fact_admitted_vectors_hold
#print axioms QCore.Vectors.ReturnCorrelatedWriteVectors.discharges_counted_vectors_hold
