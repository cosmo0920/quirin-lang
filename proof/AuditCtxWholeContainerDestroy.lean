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

import QCore.CtxWholeContainerDestroy

/-! Audited Lean companion to card `CTX-C3-WHOLE-CONTAINER-DESTROY`.

Proves fail-closed non-Safe handling for unmodeled whole-container destroy
loops (releasing every element in a container without unlinking before freeing
the container, borrowed-only unlink without element ownership, plain
`mk_list_foreach` element release, static-pointer container teardown
`&server_context->items`, freeing a container with published elements without
draining, freeing a published element without unlinking, and foreign unlink
without release), alongside positive controls for direct single-object
container allocation/release, safe-iteration foreign unlink + release, and
publish/unlink/release.
-/

#print axioms QCore.CtxWholeContainerDestroy.joinVerdict_eq_safe_iff
#print axioms QCore.CtxWholeContainerDestroy.step_preserves_non_safe
#print axioms QCore.CtxWholeContainerDestroy.runSteps_preserves_non_safe
#print axioms QCore.CtxWholeContainerDestroy.finalize_ne_safe_of_status
#print axioms QCore.CtxWholeContainerDestroy.finalize_ne_safe_of_live_owned
#print axioms QCore.CtxWholeContainerDestroy.whole_container_destroy_without_unlink_never_safe
#print axioms QCore.CtxWholeContainerDestroy.whole_container_destroy_borrowed_unlink_never_safe
#print axioms QCore.CtxWholeContainerDestroy.plain_foreach_destroy_never_safe
#print axioms QCore.CtxWholeContainerDestroy.static_pointer_container_destroy_never_safe
#print axioms QCore.CtxWholeContainerDestroy.free_local_container_with_published_element_without_drain_never_safe
#print axioms QCore.CtxWholeContainerDestroy.free_formal_container_with_published_element_without_drain_never_safe
#print axioms QCore.CtxWholeContainerDestroy.free_published_element_without_unlink_is_unsafe
#print axioms QCore.CtxWholeContainerDestroy.foreign_unlink_without_free_leaks_never_safe
#print axioms QCore.CtxWholeContainerDestroy.direct_single_container_alloc_free_certifies_safe
#print axioms QCore.CtxWholeContainerDestroy.safe_foreach_foreign_unlink_and_free_certifies_safe
#print axioms QCore.CtxWholeContainerDestroy.publish_unlink_and_free_element_certifies_safe
