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

import QCore.Ct24CleanupBeforeJoin

-- Card `CTP-8`: CT24 case-bound proof leg ("Cleanup destroys an owner before
-- child join") over `QCore.ReadShare`, `QCore.ErrorRegion`, and
-- `QCore.CleanupTaskComposition`.

#print axioms QCore.Ct24CleanupBeforeJoin.replayFrom_append
#print axioms QCore.Ct24CleanupBeforeJoin.cleanupRelease_while_lent_refuses
#print axioms QCore.Ct24CleanupBeforeJoin.no_admissible_run_contains_cleanup_before_reclaim
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_refusal_digest
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_cleanup_before_join_is_refused
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_cleanup_task_composition_refuses
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_after_join_control_is_admitted
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_independent_owner_control_is_admitted
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_two_resource_independent_cleanup_preserves_loan
#print axioms QCore.Ct24CleanupBeforeJoin.ct24_controls_have_distinct_digests
