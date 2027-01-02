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

import QCore.CtxInteriorResultMode

/-! Audited Lean companion to card `CTX-C5-INTERIOR-RESULT-MODE`.

Proves fail-closed interior result custody (`resource_return_interior`):
non-freeable borrowed interior handles (never releasing the parent, always
non-`Safe` on direct release or ownership consumption), invalidation upon
parent release (`UseAfterRelease` on subsequent borrowed use, chained
projection, or release), parent leak detection, and positive controls for
valid borrowed use while the parent is live followed by parent release.
-/

#print axioms QCore.CtxInteriorResultMode.joinVerdict_safe_left
#print axioms QCore.CtxInteriorResultMode.joinVerdict_safe_right
#print axioms QCore.CtxInteriorResultMode.joinVerdict_comm
#print axioms QCore.CtxInteriorResultMode.joinVerdict_assoc
#print axioms QCore.CtxInteriorResultMode.joinVerdict_non_safe_left
#print axioms QCore.CtxInteriorResultMode.joinVerdict_non_safe_right
#print axioms QCore.CtxInteriorResultMode.free_interior_never_safe
#print axioms QCore.CtxInteriorResultMode.free_interior_of_live_parent_is_unsafe
#print axioms QCore.CtxInteriorResultMode.free_interior_of_released_parent_is_unsafe
#print axioms QCore.CtxInteriorResultMode.free_interior_of_formal_parent_is_unknown
#print axioms QCore.CtxInteriorResultMode.consume_interior_never_safe
#print axioms QCore.CtxInteriorResultMode.use_after_parent_release_is_unsafe
#print axioms QCore.CtxInteriorResultMode.use_after_parent_release_never_safe
#print axioms QCore.CtxInteriorResultMode.chained_derive_after_parent_release_is_unsafe
#print axioms QCore.CtxInteriorResultMode.borrow_use_while_parent_live_is_safe
#print axioms QCore.CtxInteriorResultMode.chained_derive_while_parent_live_is_safe
#print axioms QCore.CtxInteriorResultMode.borrow_use_of_formal_parent_is_safe
#print axioms QCore.CtxInteriorResultMode.discard_interior_is_safe
#print axioms QCore.CtxInteriorResultMode.safe_iff_action_characterization
#print axioms QCore.CtxInteriorResultMode.verdict_monotone_step
#print axioms QCore.CtxInteriorResultMode.verdict_monotone_runTrace
#print axioms QCore.CtxInteriorResultMode.free_interior_does_not_release_parent
#print axioms QCore.CtxInteriorResultMode.free_interior_step_never_safe
#print axioms QCore.CtxInteriorResultMode.exitVerdict_non_safe_if_state_non_safe
#print axioms QCore.CtxInteriorResultMode.trace_borrow_while_live_then_free_parent_is_safe
#print axioms QCore.CtxInteriorResultMode.trace_chained_interior_while_live_then_free_parent_is_safe
#print axioms QCore.CtxInteriorResultMode.trace_formal_parent_borrow_use_is_safe
#print axioms QCore.CtxInteriorResultMode.trace_free_interior_then_free_parent_is_unsafe
#print axioms QCore.CtxInteriorResultMode.trace_free_interior_of_formal_parent_is_unknown
#print axioms QCore.CtxInteriorResultMode.trace_free_parent_then_use_interior_is_unsafe
#print axioms QCore.CtxInteriorResultMode.trace_free_parent_then_free_interior_is_unsafe
#print axioms QCore.CtxInteriorResultMode.trace_borrow_interior_leak_parent_is_unsafe
#print axioms QCore.CtxInteriorResultMode.trace_consume_interior_then_free_parent_is_unknown
