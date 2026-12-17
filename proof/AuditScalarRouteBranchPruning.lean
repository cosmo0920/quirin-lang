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
import QCore.ScalarRouteBranchPruning
import QCore.Vectors.ScalarRouteBranchPruningVectors

/-! Audited companion to card FQ-77 (`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`):
the value route's `if`-arm pruning is sound under the stated premise
`AbstractionSound`, which rests on rule 11h's no-asynchronous-modification
premise and constraint 10a's frame premise. `refine_pointer_null`'s decision
table is single-source (`scalar_route_branch_pruning.vectors.json`). -/

#print axioms QCore.ScalarRouteBranchPruning.infeasible_iff
#print axioms QCore.ScalarRouteBranchPruning.only_the_two_must_facts_prune
#print axioms QCore.ScalarRouteBranchPruning.a_volatile_test_prunes_nothing
#print axioms QCore.ScalarRouteBranchPruning.a_test_keeps_one_edge
#print axioms QCore.ScalarRouteBranchPruning.a_pruned_arm_is_never_taken
#print axioms QCore.ScalarRouteBranchPruning.an_unbound_test_is_always_sound
#print axioms QCore.ScalarRouteBranchPruning.every_write_keeps_the_fact_true
#print axioms QCore.ScalarRouteBranchPruning.a_spared_write_that_wrote_breaks_it
#print axioms QCore.ScalarRouteBranchPruning.concrete_reach_is_analysed
#print axioms QCore.ScalarRouteBranchPruning.no_reachable_diagnostic_is_pruned
#print axioms QCore.ScalarRouteBranchPruning.safe_is_sound_under_the_premise
#print axioms QCore.ScalarRouteBranchPruning.the_witness_prunes_the_null_arm
#print axioms QCore.ScalarRouteBranchPruning.the_premise_is_needed
#print axioms QCore.ScalarRouteBranchPruning.the_witness_is_sound_when_the_value_is_non_null
#print axioms QCore.Vectors.ScalarRouteBranchPruningVectors.refine_vectors_hold
