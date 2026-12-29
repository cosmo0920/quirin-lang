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

import QCore.PublishedResult
import QCore.Vectors.PublishedResultVectors

/-! Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (gateway rule 126): a result that a
parameter's member also holds (`resource_result_published`).

An admitted path never reads the member after a null result, never releases
the object twice and never leaves with either lost, for each way the call can
go. The Rust boundary is pinned by `published_result.vectors.json`,
`published_result.rs`'s unit test and
`crates/qcore-c-gateway/tests/published_result.rs`. -/

#print axioms QCore.PublishedResult.an_admitted_step_keeps
#print axioms QCore.PublishedResult.an_admitted_path_from_a_phase_never_faults
#print axioms QCore.PublishedResult.an_admitted_path_never_faults
#print axioms QCore.PublishedResult.the_two_arms_are_admitted
#print axioms QCore.PublishedResult.reading_the_member_after_null_faults
#print axioms QCore.PublishedResult.closing_the_member_after_null_faults
#print axioms QCore.PublishedResult.a_cleared_member_is_still_invalid_after_null
#print axioms QCore.PublishedResult.leaving_after_null_faults
#print axioms QCore.PublishedResult.releasing_the_result_and_the_member_faults
#print axioms QCore.PublishedResult.releasing_the_parent_on_the_live_edge_faults
#print axioms QCore.PublishedResult.an_untested_result_admits_only_its_test
#print axioms QCore.PublishedResult.only_the_release_of_the_parent_ends_the_null_edge

#print axioms QCore.Vectors.PublishedResultVectors.step_vectors_hold
#print axioms QCore.Vectors.PublishedResultVectors.step_vectors_count
#print axioms QCore.Vectors.PublishedResultVectors.path_vectors_hold
#print axioms QCore.Vectors.PublishedResultVectors.path_vectors_count
