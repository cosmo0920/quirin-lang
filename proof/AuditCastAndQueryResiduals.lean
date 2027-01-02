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

import QCore.CastAndQueryResiduals

/-! Audited companion to CG08-CAST-AND-QUERY-RESIDUALS (gateway rule 11b). -/

#print axioms QCore.CastAndQueryResiduals.joinVerdict_safe_iff
#print axioms QCore.CastAndQueryResiduals.joinVerdict_unknown_left
#print axioms QCore.CastAndQueryResiduals.joinVerdict_unknown_right
#print axioms QCore.CastAndQueryResiduals.tracked_pointer_to_integer_never_safe
#print axioms QCore.CastAndQueryResiduals.integer_to_pointer_custody_never_safe
#print axioms QCore.CastAndQueryResiduals.value_preserving_pointer_cast_custody_safe
#print axioms QCore.CastAndQueryResiduals.scalar_cast_certifies_safe
#print axioms QCore.CastAndQueryResiduals.pointer_to_boolean_carries_no_custody_identity
#print axioms QCore.CastAndQueryResiduals.cast_over_unmodeled_refuses
#print axioms QCore.CastAndQueryResiduals.cast_over_unmodeled_never_safe
#print axioms QCore.CastAndQueryResiduals.refused_table_row_never_safe
#print axioms QCore.CastAndQueryResiduals.unlisted_cast_kind_never_safe
#print axioms QCore.CastAndQueryResiduals.constant_type_query_certifies_safe
#print axioms QCore.CastAndQueryResiduals.vla_sizeof_unevaluated_only_never_safe
#print axioms QCore.CastAndQueryResiduals.vla_sizeof_effectful_never_safe
#print axioms QCore.CastAndQueryResiduals.vla_alignof_never_safe
#print axioms QCore.CastAndQueryResiduals.vla_complex_expr_sizeof_never_safe
#print axioms QCore.CastAndQueryResiduals.decideResidual_safe_iff
#print axioms QCore.CastAndQueryResiduals.refused_residual_never_safe
#print axioms QCore.CastAndQueryResiduals.checkFunctionForms_safe_iff
#print axioms QCore.CastAndQueryResiduals.any_refused_residual_prevents_safe
