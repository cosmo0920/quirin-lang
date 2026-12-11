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

import QCore.Ct20HandlerSiblingJoin

-- Card `CTP-1`: CT20 in-scope handler sibling-join + rethrow proof leg.
#print axioms QCore.Ct20HandlerSiblingJoin.ct20_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct20HandlerSiblingJoin.ct20_trace_digest
#print axioms QCore.Ct20HandlerSiblingJoin.ct20_reference_run_discharges_handler_sibling_join
#print axioms QCore.Ct20HandlerSiblingJoin.discharged_handler_joins_sibling_and_drops_result_before_rethrow
#print axioms QCore.Ct20HandlerSiblingJoin.discharged_sibling_returns_the_allocated_buffer
#print axioms QCore.Ct20HandlerSiblingJoin.discharged_buffer_is_released_once_by_parent
#print axioms QCore.Ct20HandlerSiblingJoin.every_admitted_rendering_discharges_handler_sibling_join
#print axioms QCore.Ct20HandlerSiblingJoin.an_unjoined_sibling_is_refused
#print axioms QCore.Ct20HandlerSiblingJoin.an_undropped_returned_buffer_is_refused
#print axioms QCore.Ct20HandlerSiblingJoin.a_missing_creation_failure_is_refused
#print axioms QCore.Ct20HandlerSiblingJoin.a_wrong_rethrown_error_is_refused
#print axioms QCore.Ct20HandlerSiblingJoin.a_wrong_returned_generation_is_refused
