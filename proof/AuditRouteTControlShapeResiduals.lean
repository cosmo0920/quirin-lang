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

import QCore.RouteTControlShapeResiduals

/-! Audited companion to CG09-CONTROL-SHAPE-RESIDUALS (gateway rule 11l(5)). -/

#print axioms QCore.RouteTControlShapeResiduals.acyclic_admission_valid
#print axioms QCore.RouteTControlShapeResiduals.classify_admitted_iff
#print axioms QCore.RouteTControlShapeResiduals.unstructured_always_refused
#print axioms QCore.RouteTControlShapeResiduals.gotoIntoInnerScope_refused
#print axioms QCore.RouteTControlShapeResiduals.gotoSkippingDecl_refused
#print axioms QCore.RouteTControlShapeResiduals.switchTopLevelDecl_refused
#print axioms QCore.RouteTControlShapeResiduals.duffsDeviceNestedCase_refused
#print axioms QCore.RouteTControlShapeResiduals.gnuCaseRange_refused
#print axioms QCore.RouteTControlShapeResiduals.backwardGoto_refused
#print axioms QCore.RouteTControlShapeResiduals.refused_reasons_under_acyclic
#print axioms QCore.RouteTControlShapeResiduals.structured_shapes_admitted_under_acyclic
#print axioms QCore.RouteTControlShapeResiduals.legacy_refuses_all_control_shapes
#print axioms QCore.RouteTControlShapeResiduals.refused_outcome_never_safe
#print axioms QCore.RouteTControlShapeResiduals.unstructured_shape_never_safe
#print axioms QCore.RouteTControlShapeResiduals.checkShapes_admitted_iff
#print axioms QCore.RouteTControlShapeResiduals.any_residual_refuses_function
#print axioms QCore.RouteTControlShapeResiduals.checkSwitchBody_refuses_topLevelDecl
#print axioms QCore.RouteTControlShapeResiduals.checkSwitchBody_refuses_topLevelLabel
#print axioms QCore.RouteTControlShapeResiduals.checkSwitchBody_refuses_nestedCase
#print axioms QCore.RouteTControlShapeResiduals.checkSwitchBody_refuses_gnuRange
#print axioms QCore.RouteTControlShapeResiduals.clean_switch_body_accepted
#print axioms QCore.RouteTControlShapeResiduals.scanGotos_keeps_seen
#print axioms QCore.RouteTControlShapeResiduals.backward_goto_scanner_refuses
#print axioms QCore.RouteTControlShapeResiduals.forward_goto_scanner_accepts
#print axioms QCore.RouteTControlShapeResiduals.exec_goto_into_if_arm_refused
#print axioms QCore.RouteTControlShapeResiduals.exec_goto_skipping_decl_refused
#print axioms QCore.RouteTControlShapeResiduals.exec_forward_goto_enclosing_admitted
