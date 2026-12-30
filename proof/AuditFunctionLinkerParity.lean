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

import QCore.FunctionLinkerParity
import QCore.Vectors.FunctionLinkerParityVectors

/-! Audited companion to gateway rule 110 (`QCore.FunctionLinkerParity`). -/

#print axioms QCore.FunctionLinkerParity.run_fold_never_promotes
#print axioms QCore.FunctionLinkerParity.run_fold_demotes_sensitive_to_at_least_unknown
#print axioms QCore.FunctionLinkerParity.non_verdict_row_is_unknown
#print axioms QCore.FunctionLinkerParity.demoted_safe_or_pending_unit_is_unknown
#print axioms QCore.FunctionLinkerParity.unit_floor_ge_row
#print axioms QCore.FunctionLinkerParity.floored_ge_row
#print axioms QCore.FunctionLinkerParity.floored_ge_typed
#print axioms QCore.FunctionLinkerParity.unprojected_is_at_least_unknown
#print axioms QCore.FunctionLinkerParity.non_safe_exports_no_summary
#print axioms QCore.FunctionLinkerParity.relink_never_promotes
#print axioms QCore.FunctionLinkerParity.relink_ge_row
#print axioms QCore.FunctionLinkerParity.linked_unit_ge_unit_gate
#print axioms QCore.FunctionLinkerParity.derived_relink_without_verified_standing_never_promotes
#print axioms QCore.FunctionLinkerParity.derived_relink_with_undischarged_obligation_never_promotes
#print axioms QCore.FunctionLinkerParity.derived_relink_never_promotes_unsafe
#print axioms QCore.FunctionLinkerParity.derived_relink_promotes_iff_safe
#print axioms QCore.FunctionLinkerParity.derived_unit_verdict_respects_gate_reason
#print axioms QCore.FunctionLinkerParity.derived_unit_verdict_without_verified_standing_respects_gate

#print axioms QCore.Vectors.FunctionLinkerParityVectors.run_fold_vectors_hold
#print axioms QCore.Vectors.FunctionLinkerParityVectors.run_fold_vectors_count
#print axioms QCore.Vectors.FunctionLinkerParityVectors.unit_floor_vectors_hold
#print axioms QCore.Vectors.FunctionLinkerParityVectors.unit_floor_vectors_count
#print axioms QCore.Vectors.FunctionLinkerParityVectors.floored_verdict_vectors_hold
#print axioms QCore.Vectors.FunctionLinkerParityVectors.floored_verdict_vectors_count
#print axioms QCore.Vectors.FunctionLinkerParityVectors.derived_relink_vectors_hold
#print axioms QCore.Vectors.FunctionLinkerParityVectors.derived_relink_vectors_count
