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

import QCore.ResourceViewClassification

#print axioms QCore.ResourceViewClassification.classify_table
#print axioms QCore.ResourceViewClassification.malformed_resource_refused
#print axioms QCore.ResourceViewClassification.unclassified_refused
#print axioms QCore.ResourceViewClassification.recorded_view_refused
#print axioms QCore.ResourceViewClassification.excluded_iff
#print axioms QCore.ResourceViewClassification.view_iff
#print axioms QCore.ResourceViewClassification.resource_claim_never_excluded
#print axioms QCore.ResourceViewClassification.check_ok_iff
#print axioms QCore.ResourceViewClassification.check_preserves_views
#print axioms QCore.ResourceViewClassification.check_admits_nothing
#print axioms QCore.ResourceViewClassification.check_refuses_malformed
#print axioms QCore.ResourceViewClassification.check_refuses_unclassified
#print axioms QCore.ResourceViewClassification.check_ok_out_of_view_excluded
