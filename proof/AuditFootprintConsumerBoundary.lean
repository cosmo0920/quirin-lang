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

import QCore.FootprintConsumerBoundary

/-! Audited Lean companion to card **CG18-FOOTPRINT-CONSUMERS**
(`crates/qcore-core/src/disjoint_footprint.rs`,
`crates/qcore-core/src/footprint_mutex.rs`,
`crates/qcore-c-gateway/src/footprint_connection.rs`,
`crates/qcore-c-gateway/src/may_alias.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

-- Consumer boundary fail-closed theorems (M22, M26, W08, M20).
#print axioms QCore.FootprintConsumerBoundary.missing_consumer_is_fail_closed
#print axioms QCore.FootprintConsumerBoundary.refused_core_evidence_is_fail_closed
#print axioms QCore.FootprintConsumerBoundary.safe_consumer_requires_present_admitted

-- Core footprint disjointness fail-closed boundary.
#print axioms QCore.FootprintConsumerBoundary.unpremised_distinct_formals_never_safe
#print axioms QCore.FootprintConsumerBoundary.overlapping_ranges_never_safe
#print axioms QCore.FootprintConsumerBoundary.shared_bitfield_unit_never_safe
#print axioms QCore.FootprintConsumerBoundary.same_alloc_disjoint_ranges_safe
#print axioms QCore.FootprintConsumerBoundary.fresh_allocations_disjoint_safe

-- Core consumer-specific fail-closed properties.
#print axioms QCore.FootprintConsumerBoundary.m22_punned_view_refused
#print axioms QCore.FootprintConsumerBoundary.m26_cross_alloc_memcpy_without_premise_refused
#print axioms QCore.FootprintConsumerBoundary.w08_underived_mutex_footprint_refused
#print axioms QCore.FootprintConsumerBoundary.m20_summary_generation_has_no_footprint

-- Gateway custody alias boundary.
#print axioms QCore.FootprintConsumerBoundary.may_alias_double_free_stays_non_safe
#print axioms QCore.FootprintConsumerBoundary.may_alias_release_then_borrow_stays_non_safe
#print axioms QCore.FootprintConsumerBoundary.distinct_local_objects_certify_safe
#print axioms QCore.FootprintConsumerBoundary.proved_distinct_or_fresh_certifies_safe

-- Concrete non-vacuity witnesses.
#print axioms QCore.FootprintConsumerBoundary.witness_four_absent_consumers_all_unknown
#print axioms QCore.FootprintConsumerBoundary.witness_core_unpremised_cross_alloc_unknown
#print axioms QCore.FootprintConsumerBoundary.witness_core_overlapping_same_alloc_unknown
#print axioms QCore.FootprintConsumerBoundary.witness_core_disjoint_same_alloc_safe
#print axioms QCore.FootprintConsumerBoundary.witness_core_fresh_cross_alloc_safe
#print axioms QCore.FootprintConsumerBoundary.witness_m26_overlapping_memcpy_refused
#print axioms QCore.FootprintConsumerBoundary.witness_w08_unpremised_two_resources_refused
#print axioms QCore.FootprintConsumerBoundary.witness_gateway_same_base_distinct_fields_safe
#print axioms QCore.FootprintConsumerBoundary.witness_gateway_cross_object_formals_unknown
