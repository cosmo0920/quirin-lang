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

import QCore.FbReturnLinkedElement

/-! Audited companion to `FB-RETURN-LINKED-ELEMENT`. -/

-- Verdict lattice helpers.
#print axioms QCore.FbReturnLinkedElement.joinStatus_safe_left
#print axioms QCore.FbReturnLinkedElement.joinStatus_safe_right
#print axioms QCore.FbReturnLinkedElement.joinStatus_unknown_never_safe
#print axioms QCore.FbReturnLinkedElement.joinStatus_unsafe_never_safe

-- Contract result-mode vocabulary boundary.
#print axioms QCore.FbReturnLinkedElement.returned_linked_mode_not_in_v1
#print axioms QCore.FbReturnLinkedElement.owned_mode_loses_published_link
#print axioms QCore.FbReturnLinkedElement.borrowed_from_forbids_caller_release
#print axioms QCore.FbReturnLinkedElement.no_v1_mode_both_preserves_link_and_permits_release

-- Fail-closed soundness and positive-control theorems.
#print axioms QCore.FbReturnLinkedElement.refused_absorbing
#print axioms QCore.FbReturnLinkedElement.violation_absorbing
#print axioms QCore.FbReturnLinkedElement.publish_then_return_refused
#print axioms QCore.FbReturnLinkedElement.publish_then_return_verdict_unknown
#print axioms QCore.FbReturnLinkedElement.publish_then_return_never_infers_owned
#print axioms QCore.FbReturnLinkedElement.publish_then_return_never_safe_for_any_continuation
#print axioms QCore.FbReturnLinkedElement.partial_publish_then_return_refused
#print axioms QCore.FbReturnLinkedElement.partial_publish_then_return_verdict_unknown
#print axioms QCore.FbReturnLinkedElement.partial_publish_then_return_never_infers_owned
#print axioms QCore.FbReturnLinkedElement.publish_then_free_without_unlink_unsafe
#print axioms QCore.FbReturnLinkedElement.partial_publish_then_free_without_unlink_unsafe
#print axioms QCore.FbReturnLinkedElement.publish_then_unlink_then_free_safe
#print axioms QCore.FbReturnLinkedElement.publish_then_unlink_then_return_safe
#print axioms QCore.FbReturnLinkedElement.publish_then_unlink_then_return_infers_owned
#print axioms QCore.FbReturnLinkedElement.unlinked_return_safe
#print axioms QCore.FbReturnLinkedElement.unlinked_return_infers_owned
#print axioms QCore.FbReturnLinkedElement.caller_of_published_return_creator_never_safe
#print axioms QCore.FbReturnLinkedElement.caller_of_unlinked_creator_can_be_safe

-- Concrete conformance witness.
#print axioms QCore.FbReturnLinkedElement.concrete_fb_return_linked_element_witness
