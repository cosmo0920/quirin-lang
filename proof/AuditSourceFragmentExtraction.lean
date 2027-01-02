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

import QCore.SourceFragmentExtraction

/-! Audited parity for card CG29-SOURCE-FRAGMENT-EXTRACTION. -/

#print axioms QCore.SourceFragmentExtraction.matchPublisher_some_iff
#print axioms QCore.SourceFragmentExtraction.matchConsumer_some_iff
#print axioms QCore.SourceFragmentExtraction.extract_ok_implies_closed_shape
#print axioms QCore.SourceFragmentExtraction.publisher_with_loop_refused
#print axioms QCore.SourceFragmentExtraction.consumer_with_loop_refused
#print axioms QCore.SourceFragmentExtraction.mutex_call_in_body_refused
#print axioms QCore.SourceFragmentExtraction.thread_lifecycle_call_in_body_refused
#print axioms QCore.SourceFragmentExtraction.extra_entry_call_refused
#print axioms QCore.SourceFragmentExtraction.extra_flag_or_payload_access_refused
#print axioms QCore.SourceFragmentExtraction.non_unit_bounds_refused
#print axioms QCore.SourceFragmentExtraction.admitted_fragment_is_loop_free_and_bounded
#print axioms QCore.SourceFragmentExtraction.execution_coverage_refuses_loop_fragment
#print axioms QCore.SourceFragmentExtraction.concrete_negative_controls_refused
#print axioms QCore.SourceFragmentExtraction.canonical_release_acquire_admitted
