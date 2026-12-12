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

import QCore.Ct16AllScenarios

-- Card `PR-TASK` / `PR2-CT16`: CT16 remaining executed scenarios on widened
-- `CT16/case.qr` (`worker_typed_error`, `worker_first_allocation_failure`,
-- `creation_failure`, and `parent_allocation_failure`).
#print axioms QCore.Ct16AllScenarios.typed_error_run_is_an_admitted_causal_order
#print axioms QCore.Ct16AllScenarios.typed_error_run_discharges_cleanup
#print axioms QCore.Ct16AllScenarios.typed_error_worker_cleans_both_locals_lifo_before_error
#print axioms QCore.Ct16AllScenarios.typed_error_parent_joins_before_propagating_error
#print axioms QCore.Ct16AllScenarios.typed_error_both_buffers_released_once_by_worker
#print axioms QCore.Ct16AllScenarios.typed_error_parent_loan_returned_and_buffer_released
#print axioms QCore.Ct16AllScenarios.every_admitted_rendering_discharges_typed_error_cleanup
#print axioms QCore.Ct16AllScenarios.typed_error_leaked_second_buffer_is_refused
#print axioms QCore.Ct16AllScenarios.typed_error_leaked_first_buffer_is_refused
#print axioms QCore.Ct16AllScenarios.typed_error_wrong_error_tag_is_refused
#print axioms QCore.Ct16AllScenarios.typed_error_loan_not_returned_is_refused
#print axioms QCore.Ct16AllScenarios.typed_error_loan_used_after_error_is_refused
#print axioms QCore.Ct16AllScenarios.typed_error_double_return_is_refused
#print axioms QCore.Ct16AllScenarios.first_alloc_fail_run_is_an_admitted_causal_order
#print axioms QCore.Ct16AllScenarios.first_alloc_fail_run_discharges
#print axioms QCore.Ct16AllScenarios.every_admitted_rendering_discharges_first_alloc_failure
#print axioms QCore.Ct16AllScenarios.first_alloc_fail_missing_join_is_refused
#print axioms QCore.Ct16AllScenarios.first_alloc_fail_loan_not_returned_is_refused
#print axioms QCore.Ct16AllScenarios.creation_fail_run_is_an_admitted_causal_order
#print axioms QCore.Ct16AllScenarios.creation_fail_run_discharges
#print axioms QCore.Ct16AllScenarios.every_admitted_rendering_discharges_creation_failure
#print axioms QCore.Ct16AllScenarios.creation_fail_with_spurious_join_is_refused
#print axioms QCore.Ct16AllScenarios.creation_fail_leaked_parent_buffer_is_refused
#print axioms QCore.Ct16AllScenarios.parent_alloc_fail_run_is_an_admitted_causal_order
#print axioms QCore.Ct16AllScenarios.parent_alloc_fail_run_discharges
#print axioms QCore.Ct16AllScenarios.every_admitted_rendering_discharges_parent_alloc_failure
