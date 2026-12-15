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

import QCore.SwitchConditional
import QCore.Vectors.SwitchConditionalVectors

/-! Audited companion to card FQ-23 (gateway rule 10za). -/

#print axioms QCore.SwitchConditional.switch_is_its_temporary
#print axioms QCore.SwitchConditional.cond_switch_branches
#print axioms QCore.SwitchConditional.reads_only_control_keeps_store
#print axioms QCore.SwitchConditional.firstIndex_lt
#print axioms QCore.SwitchConditional.dispatch_over_approximates
#print axioms QCore.SwitchConditional.the_decision_fails_closed
#print axioms QCore.SwitchConditional.older_route_first
#print axioms QCore.SwitchConditional.any_refusal_keeps_the_switch_refusal
#print axioms QCore.Vectors.SwitchConditionalVectors.switch_conditional_vectors_hold
#print axioms QCore.Vectors.SwitchConditionalVectors.switch_conditional_vectors_count
