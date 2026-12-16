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

import QCore.NullConfigurationTravel
import QCore.Vectors.NullConfigurationTravelVectors

/-! Audited companion to NULL-SYSTEM-CONFIGURATION-AMBIGUITY (gateway rule 14v). -/

#print axioms QCore.NullConfigurationTravel.travelExport_exported
#print axioms QCore.NullConfigurationTravel.exported_decision
#print axioms QCore.NullConfigurationTravel.an_exported_summary_is_every_definitions
#print axioms QCore.NullConfigurationTravel.an_exported_definition_is_external
#print axioms QCore.NullConfigurationTravel.disagreeing_summaries_export_nothing
#print axioms QCore.NullConfigurationTravel.distinct_identities_export_nothing
#print axioms QCore.NullConfigurationTravel.internal_definitions_export_nothing
#print axioms QCore.NullConfigurationTravel.a_sole_external_definition_exports
#print axioms QCore.NullConfigurationTravel.one_definition_decides_as_before

#print axioms QCore.Vectors.NullConfigurationTravelVectors.travel_export_vectors_hold
#print axioms QCore.Vectors.NullConfigurationTravelVectors.travel_export_vectors_count
