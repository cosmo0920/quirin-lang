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

import QCore.BoundsUnsupportedForms

/-! Audited companion to CG16-BOUNDS-UNSUPPORTED-FORMS (gateway rule 11s). -/

#print axioms QCore.BoundsUnsupportedForms.callIndexed_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.commaExpr_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.conditionalExpr_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.assignmentExpr_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.bitwiseOpaque_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.afterLabelReset_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.afterDoWhilePreEntry_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.afterSwitchCase_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.unreadAstForm_write_unsupported_range
#print axioms QCore.BoundsUnsupportedForms.unsupported_range_outcome_not_clear
#print axioms QCore.BoundsUnsupportedForms.any_unsupported_range_prevents_safe
#print axioms QCore.BoundsUnsupportedForms.callIndexed_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.commaExpr_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.conditionalExpr_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.assignmentExpr_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.bitwiseOpaque_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.afterLabelReset_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.afterDoWhilePreEntry_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.afterSwitchCase_write_never_safe
#print axioms QCore.BoundsUnsupportedForms.unread_form_reason_never_safe
#print axioms QCore.BoundsUnsupportedForms.fixedArray_const_write_safe
#print axioms QCore.BoundsUnsupportedForms.fixedArray_loop_write_safe
#print axioms QCore.BoundsUnsupportedForms.safe_function_implies_supported_and_inBounds
#print axioms QCore.BoundsUnsupportedForms.boundary_vectors_hold
