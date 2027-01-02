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

import QCore.W46MetricTraceCallbackPremises

/-! Audited companion to `W46-METRIC-TRACE-CALLBACK-PREMISES`. -/

-- Verdict lattice helpers.
#print axioms QCore.W46MetricTraceCallbackPremises.joinStatus_safe_left
#print axioms QCore.W46MetricTraceCallbackPremises.joinStatus_safe_right
#print axioms QCore.W46MetricTraceCallbackPremises.joinStatus_unknown_never_safe

-- Table entry extraction and decision helpers.
#print axioms QCore.W46MetricTraceCallbackPremises.extractDesignators_openExpr_none
#print axioms QCore.W46MetricTraceCallbackPremises.extractDesignators_designator_mem
#print axioms QCore.W46MetricTraceCallbackPremises.decide_all_identity
#print axioms QCore.W46MetricTraceCallbackPremises.decide_refuses_releases_outside_registry

-- Callback-table soundness and fail-closed refusal theorems.
#print axioms QCore.W46MetricTraceCallbackPremises.decideTable_identity_iff
#print axioms QCore.W46MetricTraceCallbackPremises.table_soundness_preserves_state
#print axioms QCore.W46MetricTraceCallbackPremises.refused_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.missing_table_contract_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.static_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.global_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.non_array_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.uninitialized_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.mutated_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.open_entry_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.empty_handlers_table_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.uncontracted_table_handler_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.effectful_table_handler_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.releasing_table_handler_fails_closed

-- Synchronous callback soundness and fail-closed refusal theorems.
#print axioms QCore.W46MetricTraceCallbackPremises.decideSync_identity_iff
#print axioms QCore.W46MetricTraceCallbackPremises.sync_soundness_preserves_state
#print axioms QCore.W46MetricTraceCallbackPremises.refused_sync_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.missing_sync_contract_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.withdrawn_sync_contract_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.open_sync_callback_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.null_sync_without_default_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.uncontracted_sync_callback_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.effectful_sync_callback_fails_closed
#print axioms QCore.W46MetricTraceCallbackPremises.releasing_sync_callback_fails_closed

-- Positive controls and concrete conformance witness.
#print axioms QCore.W46MetricTraceCallbackPremises.valid_table_certifies_safe
#print axioms QCore.W46MetricTraceCallbackPremises.valid_sync_callback_certifies_safe
#print axioms QCore.W46MetricTraceCallbackPremises.valid_null_default_sync_certifies_safe
#print axioms QCore.W46MetricTraceCallbackPremises.concrete_w46_metric_trace_callback_premises_witness
