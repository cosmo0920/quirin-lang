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

import QCore.Ct13SecondCreateFailure

-- Card `CTP-1`: CT13 second-create-failure proof leg over `QCore.TaskTraceFailures`.
#print axioms QCore.Ct13SecondCreateFailure.ct13_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct13SecondCreateFailure.ct13_trace_digest
#print axioms QCore.Ct13SecondCreateFailure.ct13_reference_run_discharges_second_create_failure
#print axioms QCore.Ct13SecondCreateFailure.discharged_parent_order_is_spawn_fail_join_complete
#print axioms QCore.Ct13SecondCreateFailure.discharged_only_first_child_is_created
#print axioms QCore.Ct13SecondCreateFailure.discharged_first_child_completes_and_is_joined
#print axioms QCore.Ct13SecondCreateFailure.every_admitted_rendering_discharges_second_create_failure
#print axioms QCore.Ct13SecondCreateFailure.an_unjoined_first_child_is_refused
#print axioms QCore.Ct13SecondCreateFailure.a_missing_creation_failure_is_refused
#print axioms QCore.Ct13SecondCreateFailure.a_second_spawned_child_is_refused
#print axioms QCore.Ct13SecondCreateFailure.a_wrong_child_result_is_refused
#print axioms QCore.Ct13SecondCreateFailure.a_double_join_is_refused
