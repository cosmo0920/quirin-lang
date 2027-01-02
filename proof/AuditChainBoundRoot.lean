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

import QCore.ChainBoundRoot

/-! Audited Lean companion to card **W44-CHAIN-BOUND-ROOT**
(`crates/qcore-c-gateway/src/indirect_chain_access.rs`,
`crates/qcore-c-gateway/src/legacy_null_premise.rs`,
`crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`,
`crates/qcore-c-gateway/src/legacy_condition_desugar.rs`,
`crates/qcore-c-gateway/src/legacy_condition_routes.rs`,
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`,
`crates/qcore-c-gateway/src/legacy_list_iteration.rs`). -/

-- State preservation.
#print axioms QCore.ChainBoundRoot.transfer_preserves_field_links_and_null_members

-- Positive admissions.
#print axioms QCore.ChainBoundRoot.bound_untracked_unbound_root_resolves
#print axioms QCore.ChainBoundRoot.live_tracked_root_with_live_linked_child_resolves

-- Fail-closed refusals.
#print axioms QCore.ChainBoundRoot.unchecked_nullable_root_refuses
#print axioms QCore.ChainBoundRoot.freed_tracked_root_refuses
#print axioms QCore.ChainBoundRoot.unknown_ineligible_root_refuses
#print axioms QCore.ChainBoundRoot.refused_path_bound_untracked_root_refuses
#print axioms QCore.ChainBoundRoot.rooted_place_bound_untracked_root_refuses
#print axioms QCore.ChainBoundRoot.null_intermediate_link_untracked_refuses
#print axioms QCore.ChainBoundRoot.freed_intermediate_child_refuses
#print axioms QCore.ChainBoundRoot.nullable_intermediate_link_tracked_refuses
#print axioms QCore.ChainBoundRoot.unbound_intermediate_link_tracked_refuses
#print axioms QCore.ChainBoundRoot.tracked_root_past_first_link_refuses
#print axioms QCore.ChainBoundRoot.tracked_root_never_premised

-- Non-vacuity witnesses.
#print axioms QCore.ChainBoundRoot.witness_bound_untracked_root_admitted
#print axioms QCore.ChainBoundRoot.witness_bound_untracked_root_after_refusal_refused
#print axioms QCore.ChainBoundRoot.witness_bound_untracked_null_link_refused
#print axioms QCore.ChainBoundRoot.witness_tracked_live_root_and_child_admitted
#print axioms QCore.ChainBoundRoot.witness_tracked_freed_child_refused
