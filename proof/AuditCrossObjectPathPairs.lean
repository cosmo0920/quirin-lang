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

import QCore.CrossObjectPathPairs

/-! Audited Lean companion to card **CG18-CROSS-OBJECT-PATH-PAIRS**
(`crates/qcore-c-gateway/src/footprint_connection.rs`,
`crates/qcore-c-gateway/src/elaboration.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

-- Cross-object fail-closed refusals (no P-DISTINCT-ALLOCATIONS-DISJOINT).
#print axioms QCore.CrossObjectPathPairs.cross_object_members_disjoint_refuses
#print axioms QCore.CrossObjectPathPairs.unsequenced_write_read_cross_object_refuses
#print axioms QCore.CrossObjectPathPairs.unsequenced_read_write_cross_object_refuses
#print axioms QCore.CrossObjectPathPairs.unsequenced_write_write_cross_object_refuses
#print axioms QCore.CrossObjectPathPairs.unsequenced_cross_object_conflicting_never_safe
#print axioms QCore.CrossObjectPathPairs.unsequenced_cross_object_distinct_fields_refuses
#print axioms QCore.CrossObjectPathPairs.core_without_premise_refuses_cross_allocation
#print axioms QCore.CrossObjectPathPairs.aliasing_witness_for_distinct_bases

-- Positive controls and same-base boundary.
#print axioms QCore.CrossObjectPathPairs.same_base_distinct_struct_fields_admitted
#print axioms QCore.CrossObjectPathPairs.unsequenced_same_base_distinct_fields_safe
#print axioms QCore.CrossObjectPathPairs.same_base_same_field_unsequenced_refuses
#print axioms QCore.CrossObjectPathPairs.sequenced_pair_always_admitted
#print axioms QCore.CrossObjectPathPairs.unsequenced_read_read_admitted

-- Non-vacuity concrete witnesses.
#print axioms QCore.CrossObjectPathPairs.witness_cross_object_same_field_ww_refused
#print axioms QCore.CrossObjectPathPairs.witness_cross_object_distinct_fields_ww_refused
#print axioms QCore.CrossObjectPathPairs.witness_cross_object_wr_refused
#print axioms QCore.CrossObjectPathPairs.witness_same_base_distinct_fields_admitted
#print axioms QCore.CrossObjectPathPairs.witness_sequenced_cross_object_admitted
