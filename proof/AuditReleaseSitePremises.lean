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

import QCore.ReleaseSitePremises
import QCore.Vectors.ReleaseSitePremisesVectors

/-! Audited companion to FQ-65 (RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED,
gateway rule 10b): the seven site premises of a conditional shallow release,
and the census classification that names every refusing one. -/

#print axioms QCore.ReleaseSitePremises.settles_iff_no_blocker
#print axioms QCore.ReleaseSitePremises.each_premise_alone_refuses
#print axioms QCore.ReleaseSitePremises.settling_passes_every_premise
#print axioms QCore.ReleaseSitePremises.mem_blockers_iff
#print axioms QCore.ReleaseSitePremises.blockers_length_le
#print axioms QCore.ReleaseSitePremises.three_way_census_is_insufficient
#print axioms QCore.ReleaseSitePremises.a_single_condition_is_the_sole_blocker
#print axioms QCore.ReleaseSitePremises.naming_alone_cannot_settle_a_nullable_site
#print axioms QCore.ReleaseSitePremises.the_all_pass_gate_settles
#print axioms QCore.Vectors.ReleaseSitePremisesVectors.settles_vectors_hold
#print axioms QCore.Vectors.ReleaseSitePremisesVectors.settles_vectors_count
#print axioms QCore.Vectors.ReleaseSitePremisesVectors.blocks_vectors_hold
#print axioms QCore.Vectors.ReleaseSitePremisesVectors.blocks_vectors_count
