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

import QCore.FlexibleExtentBoundary

/-! Audited companion to CG17-FLEXIBLE-EXTENT-UNESTABLISHED (gateway rule 11u). -/

#print axioms QCore.FlexibleExtentBoundary.unestablished_size_refuses
#print axioms QCore.FlexibleExtentBoundary.zero_width_refuses
#print axioms QCore.FlexibleExtentBoundary.below_member_refuses
#print axioms QCore.FlexibleExtentBoundary.admitted_iff
#print axioms QCore.FlexibleExtentBoundary.refused_iff
#print axioms QCore.FlexibleExtentBoundary.admitted_no_overrun
#print axioms QCore.FlexibleExtentBoundary.admitted_exact_bound
#print axioms QCore.FlexibleExtentBoundary.admitted_element_in_bounds
#print axioms QCore.FlexibleExtentBoundary.admitted_zero_elements_at_exact_offset
#print axioms QCore.FlexibleExtentBoundary.admitted_monotone_in_size
#print axioms QCore.FlexibleExtentBoundary.formal_pointer_refuses_size_not_established
#print axioms QCore.FlexibleExtentBoundary.uncontracted_allocation_refuses_size_not_established
#print axioms QCore.FlexibleExtentBoundary.unknown_size_refuses_size_not_established
#print axioms QCore.FlexibleExtentBoundary.missing_offset_query_refuses
#print axioms QCore.FlexibleExtentBoundary.missing_width_query_refuses
#print axioms QCore.FlexibleExtentBoundary.report_unestablished_always_refuses
#print axioms QCore.FlexibleExtentBoundary.report_admitted_no_overrun
#print axioms QCore.FlexibleExtentBoundary.pkt_boundary_vectors_hold
#print axioms QCore.FlexibleExtentBoundary.pkt_i32_boundary_vectors_hold
