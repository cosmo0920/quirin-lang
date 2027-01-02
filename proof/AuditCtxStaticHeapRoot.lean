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

import QCore.CtxStaticHeapRoot

/-! Audited Lean companion to card `CTX-C2-STATIC-HEAP-ROOT`.

Proves fail-closed refusal (`Unknown`, never `Safe`) for publishing into or
foreign-unlinking from `&G->F` (a static pointer to heap-allocated storage)
and other non-admitted container roots without `P-CRR-STATIC-HEAP`, alongside
positive controls for unrebound formal roots (`&h->list`) and static object
roots (`&g_obj.list`).
-/

#print axioms QCore.CtxStaticHeapRoot.joinVerdict_eq_safe_iff
#print axioms QCore.CtxStaticHeapRoot.admitsRoot_iff
#print axioms QCore.CtxStaticHeapRoot.staticPointerHeap_not_admitted
#print axioms QCore.CtxStaticHeapRoot.staticPointerHeap_has_no_premise
#print axioms QCore.CtxStaticHeapRoot.all_static_pointer_forms_refused
#print axioms QCore.CtxStaticHeapRoot.step_preserves_non_safe
#print axioms QCore.CtxStaticHeapRoot.runSteps_preserves_non_safe
#print axioms QCore.CtxStaticHeapRoot.finalize_ne_safe_of_status
#print axioms QCore.CtxStaticHeapRoot.finalize_ne_safe_of_live_site
#print axioms QCore.CtxStaticHeapRoot.publish_into_static_pointer_heap_is_unknown
#print axioms QCore.CtxStaticHeapRoot.publish_into_static_pointer_heap_never_safe
#print axioms QCore.CtxStaticHeapRoot.publish_into_unadmitted_root_never_safe
#print axioms QCore.CtxStaticHeapRoot.publish_into_static_pointer_heap_then_free_never_safe
#print axioms QCore.CtxStaticHeapRoot.foreign_unlink_from_static_pointer_heap_never_safe
#print axioms QCore.CtxStaticHeapRoot.free_after_admitted_publish_is_unsafe
#print axioms QCore.CtxStaticHeapRoot.publish_into_unrebound_formal_certifies_safe
#print axioms QCore.CtxStaticHeapRoot.publish_into_static_object_certifies_safe
#print axioms QCore.CtxStaticHeapRoot.publish_unlink_free_static_object_certifies_safe
#print axioms QCore.CtxStaticHeapRoot.publish_unlink_free_unrebound_formal_certifies_safe
