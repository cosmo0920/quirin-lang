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

import QCore.TypedActualCastSizeof
import QCore.Vectors.TypedActualCastSizeofVectors

/-! Audited companion to FL-05 (`W44-CALL-ARGUMENT-UNTYPED-ACTUAL`, amending gateway rule 10k):
explicit identity-preserving pointer casts and unevaluated `sizeof` operands in typed call actuals. -/

#print axioms QCore.TypedActualCastSizeof.unevaluated_sizeof_refuses_custody
#print axioms QCore.TypedActualCastSizeof.unevaluated_sizeof_refuses_evaluated_operand
#print axioms QCore.TypedActualCastSizeof.unevaluated_sizeof_refuses_refused_operand
#print axioms QCore.TypedActualCastSizeof.unevaluated_sizeof_refuses_non_sizeof
#print axioms QCore.TypedActualCastSizeof.unevaluated_sizeof_admit_characterization
#print axioms QCore.TypedActualCastSizeof.pointer_cast_refuses_custody
#print axioms QCore.TypedActualCastSizeof.pointer_cast_refuses_volatile_or_atomic
#print axioms QCore.TypedActualCastSizeof.pointer_cast_refuses_other_pointee
#print axioms QCore.TypedActualCastSizeof.pointer_cast_refuses_non_identity_preserving
#print axioms QCore.TypedActualCastSizeof.pointer_cast_admit_characterization
#print axioms QCore.TypedActualCastSizeof.cast_chain_refuses_refused_link
#print axioms QCore.TypedActualCastSizeof.cast_chain_refuses_punned_composition
#print axioms QCore.TypedActualCastSizeof.cast_chain_admit_characterization
#print axioms QCore.Vectors.TypedActualCastSizeofVectors.unevaluated_sizeof_vectors_hold
#print axioms QCore.Vectors.TypedActualCastSizeofVectors.pointer_cast_vectors_hold
#print axioms QCore.Vectors.TypedActualCastSizeofVectors.cast_chain_vectors_hold
