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

import QCore.MayAliasRefinementResiduals

/-! Audited parity for card C02-P-ALIAS-O (may-alias refinement residuals). -/

#print axioms QCore.MayAliasRefinementResiduals.refineEdge_non_distinct_noop
#print axioms QCore.MayAliasRefinementResiduals.refineEdge_equal_edge_preserves_guard
#print axioms QCore.MayAliasRefinementResiduals.refineEdge_else_of_eq_matches_then_of_ne
#print axioms QCore.MayAliasRefinementResiduals.refineEdge_refines_exact_pair_only
#print axioms QCore.MayAliasRefinementResiduals.refineEdge_does_not_refine_unrelated_pair
#print axioms QCore.MayAliasRefinementResiduals.refineEdge_does_not_refine_third_formal
#print axioms QCore.MayAliasRefinementResiduals.rebind_drops_distinct
#print axioms QCore.MayAliasRefinementResiduals.propagateDistinctCopy_invalidates_pair
#print axioms QCore.MayAliasRefinementResiduals.propagateDistinctCopy_preserves_third_distinct
#print axioms QCore.MayAliasRefinementResiduals.join_after_branch_drops_local_distinct
#print axioms QCore.MayAliasRefinementResiduals.unguarded_release_pair_refuses
#print axioms QCore.MayAliasRefinementResiduals.equal_edge_release_pair_refuses
#print axioms QCore.MayAliasRefinementResiduals.unrelated_third_formal_refuses
#print axioms QCore.MayAliasRefinementResiduals.reassigned_copy_after_guard_refuses
#print axioms QCore.MayAliasRefinementResiduals.reassigned_third_after_guard_refuses
#print axioms QCore.MayAliasRefinementResiduals.guarded_ne_release_pair_admits
#print axioms QCore.MayAliasRefinementResiduals.guarded_eq_else_release_pair_admits
