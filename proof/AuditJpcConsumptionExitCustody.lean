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

import QCore.JpcConsumptionExitCustody
#print axioms QCore.JpcConsumptionExitCustody.cyclic_in_body_release_sound
#print axioms QCore.JpcConsumptionExitCustody.cyclic_in_body_absent_edge_sound
#print axioms QCore.JpcConsumptionExitCustody.cyclic_exit_custody_retains_unknown_and_settles_site
#print axioms QCore.JpcConsumptionExitCustody.exit_custody_never_discharged_when_mixed_or_unmodeled
#print axioms QCore.JpcConsumptionExitCustody.unknown_alias_blocks_w4_summary
#print axioms QCore.JpcConsumptionExitCustody.unproved_claim_refuses_release
#print axioms QCore.JpcConsumptionExitCustody.any_site_premise_blocker_refuses_finish_release
#print axioms QCore.JpcConsumptionExitCustody.extra_diagnostic_refuses_finish_release
#print axioms QCore.JpcConsumptionExitCustody.on_cycle_creator_refuses_all_consumers
