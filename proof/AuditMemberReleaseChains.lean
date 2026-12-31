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

import QCore.MemberReleaseChains

/-! Audited Lean companion to card **W45-MEMBER-RELEASE-CHAINS**
(`crates/qcore-c-gateway/src/legacy_member_release.rs`,
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`). -/

#print axioms QCore.MemberReleaseChains.only_nullable_or_guarded_nonnull_admits
#print axioms QCore.MemberReleaseChains.unguarded_nonnull_chain_release_refused
#print axioms QCore.MemberReleaseChains.depth_beyond_limit_refused
#print axioms QCore.MemberReleaseChains.single_selection_not_chain
#print axioms QCore.MemberReleaseChains.invalid_link_refuses_chain
#print axioms QCore.MemberReleaseChains.unguarded_intermediate_link_refused
#print axioms QCore.MemberReleaseChains.union_intermediate_link_refused
#print axioms QCore.MemberReleaseChains.volatile_intermediate_link_refused
#print axioms QCore.MemberReleaseChains.double_release_chain_refused
#print axioms QCore.MemberReleaseChains.use_after_release_leaf_refused
#print axioms QCore.MemberReleaseChains.descendant_use_after_release_refused
#print axioms QCore.MemberReleaseChains.prefix_released_before_leaf_refused
#print axioms QCore.MemberReleaseChains.aliased_prefix_refused
#print axioms QCore.MemberReleaseChains.dangling_leaf_without_nullify_or_cascade_refused
#print axioms QCore.MemberReleaseChains.loop_chain_release_refused
#print axioms QCore.MemberReleaseChains.callee_double_release_refused
#print axioms QCore.MemberReleaseChains.chain_release_rewrite_preserves_tracked_effect
#print axioms QCore.MemberReleaseChains.witness_cascade_release_admitted
#print axioms QCore.MemberReleaseChains.witness_nullify_release_admitted
#print axioms QCore.MemberReleaseChains.witness_unguarded_intermediate_refused
#print axioms QCore.MemberReleaseChains.witness_double_release_refused
