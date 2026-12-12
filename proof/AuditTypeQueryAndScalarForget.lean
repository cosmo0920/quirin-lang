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

import QCore.TypeQueryAndScalarForget
import QCore.Vectors.TypeQueryAndScalarForgetVectors

/-! Audited Lean companion to gateway rule 5a (fixed scalar type queries and
scalar-mutation forgetting). -/

#print axioms QCore.TypeQueryAndScalarForget.unreadable_declarations_refuse_type_query
#print axioms QCore.TypeQueryAndScalarForget.alignof_without_parens_refuses
#print axioms QCore.TypeQueryAndScalarForget.alignof_variable_operand_refuses
#print axioms QCore.TypeQueryAndScalarForget.non_scalar_operand_refuses
#print axioms QCore.TypeQueryAndScalarForget.sizeof_scalar_type_admitted
#print axioms QCore.TypeQueryAndScalarForget.sizeof_declared_scalar_admitted
#print axioms QCore.TypeQueryAndScalarForget.alignof_scalar_type_admitted
#print axioms QCore.TypeQueryAndScalarForget.admitted_query_yields_marker_not_refused
#print axioms QCore.TypeQueryAndScalarForget.multiple_scalar_writes_stay_refused
#print axioms QCore.TypeQueryAndScalarForget.expression_position_mutation_stays_refused
#print axioms QCore.TypeQueryAndScalarForget.non_scalar_mutation_stays_refused
#print axioms QCore.TypeQueryAndScalarForget.every_admitted_scalar_mutation_forgets
#print axioms QCore.TypeQueryAndScalarForget.standalone_scalar_inc_dec_forgets
#print axioms QCore.TypeQueryAndScalarForget.single_scalar_assign_forgets
#print axioms QCore.Vectors.TypeQueryAndScalarForgetVectors.type_query_operand_vectors_hold
#print axioms QCore.Vectors.TypeQueryAndScalarForgetVectors.scalar_mutation_vectors_hold
