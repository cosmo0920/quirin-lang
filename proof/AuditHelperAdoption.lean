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

import QCore.HelperAdoption
import QCore.Vectors.HelperAdoptionVectors

/-! Audited companion to card CUSTODY-BREAKAGE-HELPER-ADOPTION: derived
adoption summary for a same-unit helper storing an unrebound formal into a
pointer member of its returned fresh result, withheld from the plain function
map, with call-site field linking and outgoing-link removal on the result's
null edge. -/

#print axioms QCore.HelperAdoption.publish_iff_all_premises
#print axioms QCore.HelperAdoption.null_exit_after_store_always_withholds
#print axioms QCore.HelperAdoption.missing_store_path_always_withholds
#print axioms QCore.HelperAdoption.links_iff_tracked_identity
#print axioms QCore.HelperAdoption.untracked_and_derived_always_refuse
#print axioms QCore.HelperAdoption.adoption_equals_inline_on_nonnull_edge
#print axioms QCore.HelperAdoption.adoption_equals_inline_on_null_edge
#print axioms QCore.HelperAdoption.null_edge_drops_outgoing_link_and_keeps_actual_live
#print axioms QCore.HelperAdoption.member_releasing_destructor_releases_both
#print axioms QCore.HelperAdoption.plain_function_map_never_exposes_adoption
#print axioms QCore.Vectors.HelperAdoptionVectors.body_decision_vectors_hold
#print axioms QCore.Vectors.HelperAdoptionVectors.call_decision_vectors_hold
