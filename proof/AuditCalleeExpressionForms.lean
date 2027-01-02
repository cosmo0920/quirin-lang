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

import QCore.CalleeExpressionForms

/-! Audited companion to `W45-CALLEE-EXPRESSION-FORMS`. -/

-- Opaque callee classification theorems.
#print axioms QCore.CalleeExpressionForms.plainName_not_opaque
#print axioms QCore.CalleeExpressionForms.parenDeref_is_opaque
#print axioms QCore.CalleeExpressionForms.conditional_is_opaque
#print axioms QCore.CalleeExpressionForms.callReturned_is_opaque
#print axioms QCore.CalleeExpressionForms.castCallee_is_opaque
#print axioms QCore.CalleeExpressionForms.arraySubscript_is_opaque
#print axioms QCore.CalleeExpressionForms.commaCallee_is_opaque
#print axioms QCore.CalleeExpressionForms.opaque_iff_not_plainName

-- Statement guard (`refuse_opaque_call`) theorems.
#print axioms QCore.CalleeExpressionForms.refuseOpaqueCall_preserves_unknown
#print axioms QCore.CalleeExpressionForms.refuseOpaqueCall_preserves_plainName
#print axioms QCore.CalleeExpressionForms.refuseOpaqueCall_refuses_opaque
#print axioms QCore.CalleeExpressionForms.refuseOpaqueCall_never_admits_noOp_for_opaque

-- Verdict lattice helpers.
#print axioms QCore.CalleeExpressionForms.joinVerdict_unknown_left
#print axioms QCore.CalleeExpressionForms.joinVerdict_unknown_right
#print axioms QCore.CalleeExpressionForms.joinVerdict_safe_safe

-- Position-uniform fail-closed negative controls and positive control.
#print axioms QCore.CalleeExpressionForms.opaque_callee_is_unknown_in_every_position
#print axioms QCore.CalleeExpressionForms.opaque_callee_never_safe_in_every_position
#print axioms QCore.CalleeExpressionForms.parenDeref_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.conditional_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.callReturned_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.castCallee_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.arraySubscript_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.commaCallee_unknown_all_positions
#print axioms QCore.CalleeExpressionForms.uncontracted_plainName_is_unknown
#print axioms QCore.CalleeExpressionForms.direct_contracted_plainName_certifies_safe
#print axioms QCore.CalleeExpressionForms.program_with_opaque_call_never_safe
#print axioms QCore.CalleeExpressionForms.program_with_direct_contracted_call_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.CalleeExpressionForms.concrete_callee_expression_forms_witness
