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

import QCore.W44ChainClassNotAChain

/-! Audited Lean companion to card **W44-CHAIN-CLASS-NOT-A-CHAIN**
(`crates/qcore-c-gateway/src/indirect_chain_access.rs`). -/

-- Partition and soundness theorems.
#print axioms QCore.W44ChainClassNotAChain.partition_exhaustive
#print axioms QCore.W44ChainClassNotAChain.non_chain_classifies_not_a_chain
#print axioms QCore.W44ChainClassNotAChain.classify_not_a_chain_iff
#print axioms QCore.W44ChainClassNotAChain.partition_disjoint
#print axioms QCore.W44ChainClassNotAChain.non_chain_fails_closed
#print axioms QCore.W44ChainClassNotAChain.admitted_chain_iff

-- Category-specific fail-closed guarantees.
#print axioms QCore.W44ChainClassNotAChain.single_selection_fails_closed
#print axioms QCore.W44ChainClassNotAChain.separate_arrows_fails_closed
#print axioms QCore.W44ChainClassNotAChain.typed_declarator_fails_closed
#print axioms QCore.W44ChainClassNotAChain.pointer_deref_fails_closed
#print axioms QCore.W44ChainClassNotAChain.bare_subscript_fails_closed
#print axioms QCore.W44ChainClassNotAChain.cast_rooted_fails_closed
#print axioms QCore.W44ChainClassNotAChain.arith_or_addr_rooted_fails_closed
#print axioms QCore.W44ChainClassNotAChain.call_rooted_fails_closed
#print axioms QCore.W44ChainClassNotAChain.depth_below_two_not_a_chain
#print axioms QCore.W44ChainClassNotAChain.depth_beyond_limit_refuses
#print axioms QCore.W44ChainClassNotAChain.untyped_root_refuses
#print axioms QCore.W44ChainClassNotAChain.invalid_link_refuses
#print axioms QCore.W44ChainClassNotAChain.disallowed_leaf_refuses
#print axioms QCore.W44ChainClassNotAChain.all_non_chain_list_fails_closed

-- Non-vacuity witnesses.
#print axioms QCore.W44ChainClassNotAChain.witness_admitted_two_hop_chain
#print axioms QCore.W44ChainClassNotAChain.witness_admitted_four_hop_chain
#print axioms QCore.W44ChainClassNotAChain.witness_cast_rooted_refused
#print axioms QCore.W44ChainClassNotAChain.witness_separate_arrows_refused
#print axioms QCore.W44ChainClassNotAChain.witness_pointer_deref_refused
