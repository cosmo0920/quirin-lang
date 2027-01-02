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

import QCore.DescriptorW4Summaries

/-! Audited companion to `W43-DESCRIPTOR-W4-SUMMARIES`. -/

-- Resource kind predicates.
#print axioms QCore.DescriptorW4Summaries.heap_isHeap
#print axioms QCore.DescriptorW4Summaries.descriptor_not_isHeap
#print axioms QCore.DescriptorW4Summaries.stream_not_isHeap
#print axioms QCore.DescriptorW4Summaries.dynamicLibrary_not_isHeap

-- W4 heap-only summary inference refusals.
#print axioms QCore.DescriptorW4Summaries.proposeResult_nonHeap_refused
#print axioms QCore.DescriptorW4Summaries.proposeResult_descriptor_refused
#print axioms QCore.DescriptorW4Summaries.outMode_nonHeap_refused
#print axioms QCore.DescriptorW4Summaries.outMode_descriptor_refused
#print axioms QCore.DescriptorW4Summaries.probeFormalRelease_heapProbe_nonHeapRelease_refused
#print axioms QCore.DescriptorW4Summaries.probeFormalRelease_descriptor_refused
#print axioms QCore.DescriptorW4Summaries.probeFormalRelease_dynamicLibrary_refused
#print axioms QCore.DescriptorW4Summaries.proposeReallocated_nonHeap_refused
#print axioms QCore.DescriptorW4Summaries.proposeReallocated_descriptor_refused
#print axioms QCore.DescriptorW4Summaries.w4_descriptor_return_publishes_absent
#print axioms QCore.DescriptorW4Summaries.w4_descriptor_outSlot_publishes_absent
#print axioms QCore.DescriptorW4Summaries.w4_descriptor_release_publishes_absent
#print axioms QCore.DescriptorW4Summaries.w4_untracked_formal_is_inferred_not_declared

-- Kind-exact summary validation.
#print axioms QCore.DescriptorW4Summaries.heap_contract_never_matches_nonHeap_result
#print axioms QCore.DescriptorW4Summaries.heap_contract_never_matches_nonHeap_outSlot
#print axioms QCore.DescriptorW4Summaries.descriptor_contract_matches_descriptor_result
#print axioms QCore.DescriptorW4Summaries.descriptor_contract_matches_descriptor_outSlot

-- Verdict lattice helpers.
#print axioms QCore.DescriptorW4Summaries.joinVerdict_safe_safe
#print axioms QCore.DescriptorW4Summaries.joinVerdict_safe_left
#print axioms QCore.DescriptorW4Summaries.joinVerdict_safe_right
#print axioms QCore.DescriptorW4Summaries.joinVerdict_unknown_never_safe_left
#print axioms QCore.DescriptorW4Summaries.joinVerdict_unknown_never_safe_right
#print axioms QCore.DescriptorW4Summaries.joinVerdict_unsafe_left
#print axioms QCore.DescriptorW4Summaries.joinVerdict_unsafe_right

-- Fail-closed descriptor call-site admissibility.
#print axioms QCore.DescriptorW4Summaries.declared_descriptor_call_is_safe
#print axioms QCore.DescriptorW4Summaries.declared_heap_call_for_descriptor_is_unknown
#print axioms QCore.DescriptorW4Summaries.inferredW4_call_for_descriptor_is_unknown
#print axioms QCore.DescriptorW4Summaries.absent_call_for_descriptor_is_unknown
#print axioms QCore.DescriptorW4Summaries.w4_wrapper_never_safe_for_descriptor
#print axioms QCore.DescriptorW4Summaries.w4_wrapper_never_safe

-- Lifecycle and caller-level composition.
#print axioms QCore.DescriptorW4Summaries.guarded_open_close_is_safe
#print axioms QCore.DescriptorW4Summaries.leaked_descriptor_is_unsafe
#print axioms QCore.DescriptorW4Summaries.unguarded_close_is_unsafe
#print axioms QCore.DescriptorW4Summaries.caller_with_w4_wrapper_never_safe
#print axioms QCore.DescriptorW4Summaries.guarded_caller_with_w4_wrapper_is_unknown
#print axioms QCore.DescriptorW4Summaries.guarded_caller_with_declared_descriptor_is_safe
#print axioms QCore.DescriptorW4Summaries.leaked_caller_never_safe

-- Concrete conformance witness.
#print axioms QCore.DescriptorW4Summaries.concrete_descriptor_w4_summaries_witness
