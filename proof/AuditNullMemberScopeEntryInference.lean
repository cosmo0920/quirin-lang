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

import QCore.NullMemberScopeEntryInference

/-! Audited companion to NULL-MEMBER-SCOPE-ENTRY-INFERENCE (Batch 77). -/

#print axioms QCore.NullMemberScopeEntryInference.foldl_other
#print axioms QCore.NullMemberScopeEntryInference.foldl_dereferenced_of_no_widen
#print axioms QCore.NullMemberScopeEntryInference.dereferenced_path_faults_on_null_entry
#print axioms QCore.NullMemberScopeEntryInference.inferred_entry_necessity
#print axioms QCore.NullMemberScopeEntryInference.inferred_entry_persists_under_stability
#print axioms QCore.NullMemberScopeEntryInference.refuses_without_stability
#print axioms QCore.NullMemberScopeEntryInference.refuses_empty_paths
#print axioms QCore.NullMemberScopeEntryInference.evalPath_prefix_nops_then_invalid
#print axioms QCore.NullMemberScopeEntryInference.refuses_if_any_path_not_dereferenced
#print axioms QCore.NullMemberScopeEntryInference.refuses_when_branch_tests_first
#print axioms QCore.NullMemberScopeEntryInference.refuses_when_branch_stores_first
#print axioms QCore.NullMemberScopeEntryInference.refuses_when_branch_calls_first
#print axioms QCore.NullMemberScopeEntryInference.refuses_when_branch_reassigns_base_first
#print axioms QCore.NullMemberScopeEntryInference.refuses_when_branch_never_derefs
#print axioms QCore.NullMemberScopeEntryInference.call_after_deref_still_infers
#print axioms QCore.NullMemberScopeEntryInference.test_before_deref_completes_with_null_entry
#print axioms QCore.NullMemberScopeEntryInference.store_before_deref_completes_with_null_entry
#print axioms QCore.NullMemberScopeEntryInference.call_before_deref_completes_with_null_entry
