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

import QCore.CtxNextChainFamily

/-! Audited Lean companion to card `CTX-C4-NEXT-CHAIN-FAMILY`.

Proves fail-closed non-Safe handling for unmodeled singly linked `_next` chain
operations (double-pointer head insert `node->next = *head; *head = node;`,
untracked struct head insert `ctx_head->_next = thctx->contexts; thctx->contexts
= ctx_head;`, static/global head insert, missing-link overwrite and shallow
container release under `P-B08-SHALLOW`, whole-chain free loop `while (cur) {
next = cur->next; q_free(cur); cur = next; }`, singly linked traversal, and
member release through an unmodeled chain node), alongside positive controls for
direct owned node allocation, scalar/null-next initialization, and release.
-/

#print axioms QCore.CtxNextChainFamily.joinVerdict_eq_safe_iff
#print axioms QCore.CtxNextChainFamily.step_preserves_non_safe
#print axioms QCore.CtxNextChainFamily.runSteps_preserves_non_safe
#print axioms QCore.CtxNextChainFamily.finalize_ne_safe_of_status
#print axioms QCore.CtxNextChainFamily.finalize_ne_safe_of_live_owned
#print axioms QCore.CtxNextChainFamily.unmodeled_head_insert_double_ptr_never_safe
#print axioms QCore.CtxNextChainFamily.unmodeled_head_insert_untracked_struct_never_safe
#print axioms QCore.CtxNextChainFamily.unmodeled_head_insert_static_head_never_safe
#print axioms QCore.CtxNextChainFamily.owned_container_head_insert_with_link_never_safe
#print axioms QCore.CtxNextChainFamily.missing_link_overwrite_on_owned_container_never_safe
#print axioms QCore.CtxNextChainFamily.shallow_container_free_with_live_child_never_safe
#print axioms QCore.CtxNextChainFamily.whole_chain_free_loop_never_safe
#print axioms QCore.CtxNextChainFamily.next_chain_traversal_never_safe
#print axioms QCore.CtxNextChainFamily.member_release_from_chain_node_never_safe
#print axioms QCore.CtxNextChainFamily.direct_alloc_free_certifies_safe
#print axioms QCore.CtxNextChainFamily.direct_alloc_scalar_clear_next_free_certifies_safe
