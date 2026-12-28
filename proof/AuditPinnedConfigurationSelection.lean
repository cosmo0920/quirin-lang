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

import QCore.PinnedConfigurationSelection
import QCore.Vectors.PinnedConfigurationSelectionVectors

/-! Audit of `QCore.PinnedConfigurationSelection`: card CONF-07
(`CONF-PINNED-ROUTE-CONFIGURATION`) and card
CONF-PINNED-ROUTE-CONFIGURATION-RECORD. -/

#print axioms QCore.PinnedConfigurationSelection.selects_iff
#print axioms QCore.PinnedConfigurationSelection.undeclared_many_refuses
#print axioms QCore.PinnedConfigurationSelection.stale_declaration_refuses
#print axioms QCore.PinnedConfigurationSelection.ambiguous_declaration_refuses
#print axioms QCore.PinnedConfigurationSelection.single_undeclared_is_kept
#print axioms QCore.PinnedConfigurationSelection.choose_eq_some_iff
#print axioms QCore.PinnedConfigurationSelection.choose_perm
#print axioms QCore.PinnedConfigurationSelection.undeclared_two_configurations_refuse
#print axioms QCore.PinnedConfigurationSelection.declared_one_of_two_is_chosen
#print axioms QCore.Vectors.PinnedConfigurationSelectionVectors.decide_configuration_vectors_hold
#print axioms QCore.Vectors.PinnedConfigurationSelectionVectors.decide_configuration_vectors_count
#print axioms QCore.PinnedConfigurationSelection.recorded_is_selected
#print axioms QCore.PinnedConfigurationSelection.unrecorded_selection_iff
#print axioms QCore.PinnedConfigurationSelection.many_selected_is_recorded
#print axioms QCore.PinnedConfigurationSelection.record_names_the_choice
#print axioms QCore.PinnedConfigurationSelection.record_perm
#print axioms QCore.PinnedConfigurationSelection.record_identifies_the_choice
#print axioms QCore.Vectors.PinnedConfigurationSelectionVectors.records_declaration_vectors_hold
#print axioms QCore.Vectors.PinnedConfigurationSelectionVectors.records_declaration_vectors_count
