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

import QCore.SourceLoopArm
import QCore.Vectors.SourceLoopArmVectors

-- Card LOOP-SUMMARY-IN-ARM (review row R06): a summarized loop inside a branch
-- arm (`qcore_core::ownership::OwnershipOp::Scope`, `driver/loop_summary.rs`).

-- Names: a loop's names end with it, nothing live is forgotten, and without
-- the scope an acquiring arm never joins an empty one.
#print axioms QCore.SourceLoopArm.join_is_agreement
#print axioms QCore.SourceLoopArm.scope_hides_nothing_live
#print axioms QCore.SourceLoopArm.live_name_refused
#print axioms QCore.SourceLoopArm.unscoped_acquiring_arm_never_joins_empty

-- Balanced loops join at every count, zero included; a conditional leak and a
-- conditional release are refused.
#print axioms QCore.SourceLoopArm.balanced_loop_leaves_the_arm
#print axioms QCore.SourceLoopArm.balanced_loops_join
#print axioms QCore.SourceLoopArm.leaking_loop_arm_refused
#print axioms QCore.SourceLoopArm.release_joins_only_a_release

-- Flow: the join of the arms' summaries.
#print axioms QCore.SourceLoopArm.joined_flow_covers_both
#print axioms QCore.SourceLoopArm.exact_arms_join_iff
#print axioms QCore.SourceLoopArm.one_arm_nonzero_net_refused
#print axioms QCore.SourceLoopArm.maximum_arm_joins_and_covers

-- Copies: which conditions write an acquiring arm once.
#print axioms QCore.SourceLoopArm.copies_count_the_arms
#print axioms QCore.SourceLoopArm.copies_admitted_iff_identities_once

-- The Rust binding (`source_loop_arm.vectors.json`).
#print axioms QCore.SourceLoopArm.armTrace_eq_unroll
#print axioms QCore.Vectors.SourceLoopArmVectors.arms_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopArmVectors.arms_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopArmVectors.maximum_arm_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopArmVectors.maximum_arm_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopArmVectors.copies_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopArmVectors.copies_admitted_vectors_count
