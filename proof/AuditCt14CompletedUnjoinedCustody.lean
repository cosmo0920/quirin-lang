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

import QCore.Ct14CompletedUnjoinedCustody

-- Card `CTP-6`: CT14 completed-but-unjoined custody proof leg.
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_trace_digest
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_digest_distinct_from_ct01
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_reference_run_discharges_completed_unjoined_custody
#print axioms QCore.Ct14CompletedUnjoinedCustody.discharged_child_completes_before_parent_joins
#print axioms QCore.Ct14CompletedUnjoinedCustody.discharged_no_parent_buffer_access_while_unjoined
#print axioms QCore.Ct14CompletedUnjoinedCustody.discharged_release_is_unique_by_parent
#print axioms QCore.Ct14CompletedUnjoinedCustody.every_admitted_rendering_discharges_completed_unjoined_custody
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_capsule_transfer_succeeds
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_completed_unjoined_parent_has_no_authority
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_completed_unjoined_child_has_no_authority
#print axioms QCore.Ct14CompletedUnjoinedCustody.ct14_explicit_join_restores_parent_authority
#print axioms QCore.Ct14CompletedUnjoinedCustody.parent_read_after_child_completion_before_join_is_refused
#print axioms QCore.Ct14CompletedUnjoinedCustody.parent_drop_after_child_completion_before_join_is_refused
#print axioms QCore.Ct14CompletedUnjoinedCustody.join_before_child_completion_is_refused
#print axioms QCore.Ct14CompletedUnjoinedCustody.missing_join_is_refused
#print axioms QCore.Ct14CompletedUnjoinedCustody.double_release_is_refused
#print axioms QCore.Ct14CompletedUnjoinedCustody.stale_initial_payload_read_is_refused
