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

import QCore.JpcUniquenessEntryAgreement
#print axioms QCore.JpcUniquenessEntryAgreement.emptyEntry_is_sound
#print axioms QCore.JpcUniquenessEntryAgreement.counterexampleGraph_acyclic
#print axioms QCore.JpcUniquenessEntryAgreement.solForEntry_entry
#print axioms QCore.JpcUniquenessEntryAgreement.solForEntry_is_fixed_point
#print axioms QCore.JpcUniquenessEntryAgreement.solEmpty_is_fixed_point
#print axioms QCore.JpcUniquenessEntryAgreement.solClaiming_is_fixed_point
#print axioms QCore.JpcUniquenessEntryAgreement.solEmpty_ne_solClaiming_at_entry
#print axioms QCore.JpcUniquenessEntryAgreement.solEmpty_ne_solClaiming_at_node1
#print axioms QCore.JpcUniquenessEntryAgreement.uniqueness_fails_without_entry_agreement
#print axioms QCore.JpcUniquenessEntryAgreement.acyclic_unique_given_entry_agreement
#print axioms QCore.JpcUniquenessEntryAgreement.acyclic_unique_funext
#print axioms QCore.JpcUniquenessEntryAgreement.acyclic_solutions_agree_iff_entry_agrees
#print axioms QCore.JpcUniquenessEntryAgreement.two_routes_with_empty_entry_agree
#print axioms QCore.JpcUniquenessEntryAgreement.pinned_empty_entry_sound_with_back_edges_to_entry
