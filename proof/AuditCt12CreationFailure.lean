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

import QCore.Ct12CreationFailure

-- Card `CTP-1`: CT12 creation-failure proof leg over `QCore.TaskTraceFailures`.
#print axioms QCore.Ct12CreationFailure.ct12_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct12CreationFailure.ct12_trace_digest
#print axioms QCore.Ct12CreationFailure.ct12_reference_run_discharges_creation_failure
#print axioms QCore.Ct12CreationFailure.discharged_no_child_is_created_or_joined
#print axioms QCore.Ct12CreationFailure.discharged_parent_restores_and_releases_buffer
#print axioms QCore.Ct12CreationFailure.discharged_release_is_unique
#print axioms QCore.Ct12CreationFailure.an_admitted_rendering_is_the_reference_run
#print axioms QCore.Ct12CreationFailure.every_admitted_rendering_discharges_creation_failure
#print axioms QCore.Ct12CreationFailure.a_spawned_child_is_refused
#print axioms QCore.Ct12CreationFailure.a_missing_creation_failure_is_refused
#print axioms QCore.Ct12CreationFailure.a_missing_release_is_refused
#print axioms QCore.Ct12CreationFailure.a_double_release_is_refused
#print axioms QCore.Ct12CreationFailure.a_wrong_restored_payload_is_refused
