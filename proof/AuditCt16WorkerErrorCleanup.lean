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

import QCore.Ct16WorkerErrorCleanup

-- Card `CTP-1` / `PR2-CT16`: CT16 worker-error partial-acquisition cleanup and
-- parent loan return proof leg.
#print axioms QCore.Ct16WorkerErrorCleanup.ct16_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct16WorkerErrorCleanup.ct16_trace_digest
#print axioms QCore.Ct16WorkerErrorCleanup.ct16_reference_run_discharges_worker_error_cleanup
#print axioms QCore.Ct16WorkerErrorCleanup.discharged_worker_cleans_partial_local_before_error
#print axioms QCore.Ct16WorkerErrorCleanup.discharged_parent_joins_before_propagating_error
#print axioms QCore.Ct16WorkerErrorCleanup.discharged_local_buffer_is_released_once_by_worker
#print axioms QCore.Ct16WorkerErrorCleanup.discharged_parent_loan_is_returned_and_parent_buffer_released_once
#print axioms QCore.Ct16WorkerErrorCleanup.discharged_declared_error_is_carried_across_join
#print axioms QCore.Ct16WorkerErrorCleanup.every_admitted_rendering_discharges_worker_error_cleanup
#print axioms QCore.Ct16WorkerErrorCleanup.a_leaked_local_buffer_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_drop_after_worker_error_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_wrong_propagated_error_tag_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_missing_join_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_parent_releasing_workers_local_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_loan_not_returned_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_loan_used_after_worker_error_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_double_return_of_loan_is_refused
#print axioms QCore.Ct16WorkerErrorCleanup.a_parent_write_before_loan_return_is_refused
