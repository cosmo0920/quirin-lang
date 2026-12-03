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

import QCore.SyncRunFacts

/-! Audit of `QCore.SyncRunFacts`: fail-closed run-wide census discharge for
gateway rules 10p (`resource_loop_owner`) and 10q (`resource_thread_sync`). -/

#print axioms QCore.SyncRunFacts.absent_facts_always_refuse_loop_owner
#print axioms QCore.SyncRunFacts.absent_facts_always_refuse_thread_sync
#print axioms QCore.SyncRunFacts.empty_sites_never_discharge
#print axioms QCore.SyncRunFacts.any_non_discharged_site_refuses
#print axioms QCore.SyncRunFacts.discharged_implies_all_sites_discharged
#print axioms QCore.SyncRunFacts.other_premises_not_bypassed
#print axioms QCore.SyncRunFacts.sync_run_facts_vectors_hold
