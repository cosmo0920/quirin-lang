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

import QCore.VoidViewResidualForms

/-! Audited companion to CG12-VIEW-RESIDUAL-FORMS (gateway rule 11j). -/

-- Class 1: char * pointer-arithmetic views.
#print axioms QCore.VoidViewResidualForms.char_ptr_arithmetic_view_refused
#print axioms QCore.VoidViewResidualForms.char_ptr_arithmetic_view_not_safe

-- Class 2: chained assignment as value.
#print axioms QCore.VoidViewResidualForms.chained_assignment_value_refused
#print axioms QCore.VoidViewResidualForms.chained_assignment_value_not_safe

-- Class 3: view over a call result.
#print axioms QCore.VoidViewResidualForms.call_result_view_refused
#print axioms QCore.VoidViewResidualForms.call_result_view_not_safe

-- Class 4: double-pointer residual stores.
#print axioms QCore.VoidViewResidualForms.double_pointer_void_ptr_ptr_pun_refused
#print axioms QCore.VoidViewResidualForms.double_pointer_non_neutral_store_refused
#print axioms QCore.VoidViewResidualForms.double_pointer_store_not_safe

-- Class 5: view over a tracked q_alloc() identity or tracked load.
#print axioms QCore.VoidViewResidualForms.tracked_identity_view_refused
#print axioms QCore.VoidViewResidualForms.tracked_load_view_refused
#print axioms QCore.VoidViewResidualForms.tracked_identity_view_not_safe

-- Unified boundary and positive controls.
#print axioms QCore.VoidViewResidualForms.all_residual_forms_never_safe
#print axioms QCore.VoidViewResidualForms.untracked_formal_view_operational_admitted
#print axioms QCore.VoidViewResidualForms.admitted_view_forms_certify_safe
#print axioms QCore.VoidViewResidualForms.decideViewForm_safe_iff

-- Function-level sticky fail-closed composition.
#print axioms QCore.VoidViewResidualForms.joinVerdict_non_safe_left
#print axioms QCore.VoidViewResidualForms.joinVerdict_non_safe_right
#print axioms QCore.VoidViewResidualForms.foldl_joinVerdict_non_safe
#print axioms QCore.VoidViewResidualForms.functionVerdict_refuses_on_any_residual

-- Conformance vectors.
#print axioms QCore.VoidViewResidualForms.residual_vectors_hold
#print axioms QCore.VoidViewResidualForms.residual_vectors_count
