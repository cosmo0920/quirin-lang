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

import QCore.ReturnPositionContractRoute

/-! Card FQ-71 (RETURN-POSITION-PREMISE-CONTRACT-ROUTE): a `Stored`/`Removed`
contract declaration is not a second route to falsifying rule 5b's premise
`TrackedBasesAreBound` while the owner gate and the lexical closure read as they
do. Parameter effects track no place; a chain on a contracted actual is refused;
a `Removed` result binds only a gated destination, and without the gate the
premise breaks.
-/

#print axioms QCore.ReturnPositionContractRoute.a_parameter_effect_tracks_no_place
#print axioms QCore.ReturnPositionContractRoute.a_parameter_effect_preserves_the_premise
#print axioms QCore.ReturnPositionContractRoute.after_parameter_effects_the_answers_agree
#print axioms QCore.ReturnPositionContractRoute.a_chain_on_a_contracted_actual_is_refused
#print axioms QCore.ReturnPositionContractRoute.an_unresolved_member_destination_is_refused
#print axioms QCore.ReturnPositionContractRoute.a_gated_result_bind_preserves_the_premise
#print axioms QCore.ReturnPositionContractRoute.an_ungated_member_bind_breaks_the_premise
