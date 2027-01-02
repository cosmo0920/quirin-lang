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

import QCore.JoinedProvenanceCycleSites

/-! Audited companion to `JOINED-PROVENANCE-CYCLE-SITES`. -/

-- Cycle-site eligibility filter and soundness preservation.
#print axioms QCore.JoinedProvenanceCycleSites.cycle_site_derives_no_claim
#print axioms QCore.JoinedProvenanceCycleSites.published_claim_weakens_raw
#print axioms QCore.JoinedProvenanceCycleSites.published_claim_is_sound
#print axioms QCore.JoinedProvenanceCycleSites.cycle_site_published_claim_is_vacuously_sound
#print axioms QCore.JoinedProvenanceCycleSites.off_cycle_site_preserves_raw
#print axioms QCore.JoinedProvenanceCycleSites.eligible_site_does_not_admit_cycle_site
#print axioms QCore.JoinedProvenanceCycleSites.acyclic_graph_all_sites_eligible

-- Fail-closed release-site premise gate and acyclic positive control.
#print axioms QCore.JoinedProvenanceCycleSites.missing_joined_fact_refuses_release
#print axioms QCore.JoinedProvenanceCycleSites.missing_joined_fact_never_certifies_safe
#print axioms QCore.JoinedProvenanceCycleSites.cycle_site_never_certifies_safe
#print axioms QCore.JoinedProvenanceCycleSites.acyclic_conditional_alloc_free_certifies_safe

-- Concrete multi-object soundness witnesses.
#print axioms QCore.JoinedProvenanceCycleSites.concrete_loop_overwrite_ptr_free_leaks_earlier_object
#print axioms QCore.JoinedProvenanceCycleSites.concrete_loop_overwrite_flag_free_leaks_earlier_object
#print axioms QCore.JoinedProvenanceCycleSites.concrete_acyclic_conditional_alloc_free_no_leak
