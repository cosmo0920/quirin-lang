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

import QCore.FragmentLinkStanding
import QCore.Vectors.FragmentLinkStandingVectors

/-! Audited companion to gateway rule 110, clause (6)
(`QCore.FragmentLinkStanding`). -/

#print axioms QCore.FragmentLinkStanding.mixed_targets_are_unknown
#print axioms QCore.FragmentLinkStanding.an_unknown_member_makes_the_component_unknown
#print axioms QCore.FragmentLinkStanding.a_known_component_target_is_each_units
#print axioms QCore.FragmentLinkStanding.an_unknown_target_reads_no_varied_declaration
#print axioms QCore.FragmentLinkStanding.a_windows_component_never_reads_a_varied_default
#print axioms QCore.FragmentLinkStanding.a_platform_declaration_is_read_only_in_its_scope
#print axioms QCore.FragmentLinkStanding.without_a_variant_every_target_reads_alike
#print axioms QCore.FragmentLinkStanding.different_targets_refuse
#print axioms QCore.FragmentLinkStanding.enforced_admission_iff
#print axioms QCore.FragmentLinkStanding.a_failed_condition_refuses
#print axioms QCore.FragmentLinkStanding.enforced_admission_is_no_weaker
#print axioms QCore.FragmentLinkStanding.an_admitted_import_reads_the_callers_declarations
#print axioms QCore.FragmentLinkStanding.an_admitted_import_keeps_the_floor
#print axioms QCore.FragmentLinkStanding.derived_admission_iff
#print axioms QCore.FragmentLinkStanding.derived_failed_condition_refuses
#print axioms QCore.FragmentLinkStanding.derived_unverified_artifact_refuses
#print axioms QCore.FragmentLinkStanding.derived_unlinked_caller_refuses
#print axioms QCore.FragmentLinkStanding.derived_unlinked_home_refuses
#print axioms QCore.FragmentLinkStanding.derived_refused_symbol_refuses
#print axioms QCore.FragmentLinkStanding.derived_admitted_import_reads_callers_declarations

#print axioms QCore.Vectors.FragmentLinkStandingVectors.component_target_vectors_hold
#print axioms QCore.Vectors.FragmentLinkStandingVectors.component_target_vectors_count
#print axioms QCore.Vectors.FragmentLinkStandingVectors.declaration_read_vectors_hold
#print axioms QCore.Vectors.FragmentLinkStandingVectors.declaration_read_vectors_count
#print axioms QCore.Vectors.FragmentLinkStandingVectors.standing_vectors_hold
#print axioms QCore.Vectors.FragmentLinkStandingVectors.standing_vectors_count
#print axioms QCore.Vectors.FragmentLinkStandingVectors.standing_derived_vectors_hold
#print axioms QCore.Vectors.FragmentLinkStandingVectors.standing_derived_vectors_count
