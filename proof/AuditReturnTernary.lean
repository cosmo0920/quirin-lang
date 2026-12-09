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

import QCore.ReturnTernary

/-! Audited companion to R134-2 (gateway rule 114: `return C ? E1 : E2;`). -/
#print axioms QCore.ReturnTernary.desugar_preserves_return_semantics
#print axioms QCore.ReturnTernary.desugar_true_edge_evaluates_only_then
#print axioms QCore.ReturnTernary.desugar_false_edge_evaluates_only_else
#print axioms QCore.ReturnTernary.null_refinement_carried_to_arms
#print axioms QCore.ReturnTernary.null_eq_refinement_carried_to_arms
#print axioms QCore.ReturnTernary.null_refinement_agrees_with_if
#print axioms QCore.ReturnTernary.desugar_arms_discharge_nothing_prior
#print axioms QCore.ReturnTernary.impure_condition_declines
#print axioms QCore.ReturnTernary.unadmitted_condition_declines
#print axioms QCore.ReturnTernary.refused_then_arm_declines
#print axioms QCore.ReturnTernary.refused_else_arm_declines
