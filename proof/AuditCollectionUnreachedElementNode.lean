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

import QCore.CollectionUnreachedElementNode

/-! Audited Lean companion to card W43-COLLECTION-UNREACHED-ELEMENT-NODE. -/

#print axioms QCore.CollectionUnreachedElementNode.join_safe_left
#print axioms QCore.CollectionUnreachedElementNode.join_safe_right
#print axioms QCore.CollectionUnreachedElementNode.join_eq_safe_iff
#print axioms QCore.CollectionUnreachedElementNode.join_unknown_not_safe_left
#print axioms QCore.CollectionUnreachedElementNode.join_unknown_not_safe_right
#print axioms QCore.CollectionUnreachedElementNode.unreached_element_node_is_refused
#print axioms QCore.CollectionUnreachedElementNode.unreached_element_node_cannot_certify_safe
#print axioms QCore.CollectionUnreachedElementNode.reachable_resolved_element_node_stays_safe
#print axioms QCore.CollectionUnreachedElementNode.reachable_unresolved_element_node_applies_fallback
#print axioms QCore.CollectionUnreachedElementNode.reachable_resolved_collection_body_passes_firewall
#print axioms QCore.CollectionUnreachedElementNode.fail_closed_monotonicity_never_flips_non_safe_to_safe
#print axioms QCore.CollectionUnreachedElementNode.fail_closed_preserves_unsafe
#print axioms QCore.CollectionUnreachedElementNode.graph_unreachable_element_rejected_by_structural_firewall
#print axioms QCore.CollectionUnreachedElementNode.settled_reachable_satisfies_structural_firewall
