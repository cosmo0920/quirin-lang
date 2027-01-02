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

import QCore.BaseTypeCensusFileScopeApproximate

/-! Audited companion to card `BASE-TYPE-CENSUS-FILE-SCOPE-APPROXIMATE`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.BaseTypeCensusFileScopeApproximate.joinVerdict_unknown_never_safe
#print axioms QCore.BaseTypeCensusFileScopeApproximate.joinVerdict_right_unknown_never_safe
#print axioms QCore.BaseTypeCensusFileScopeApproximate.joinVerdict_unsafe_dominates_left
#print axioms QCore.BaseTypeCensusFileScopeApproximate.joinVerdict_unsafe_dominates_right
#print axioms QCore.BaseTypeCensusFileScopeApproximate.joinVerdict_safe_iff

-- File-scope reader subset and one-sided under-reporting properties.
#print axioms QCore.BaseTypeCensusFileScopeApproximate.reader_table_subset_true_objects
#print axioms QCore.BaseTypeCensusFileScopeApproximate.function_prototype_excluded_from_file_scope_table
#print axioms QCore.BaseTypeCensusFileScopeApproximate.inline_tagged_struct_under_reported
#print axioms QCore.BaseTypeCensusFileScopeApproximate.inline_anon_struct_under_reported
#print axioms QCore.BaseTypeCensusFileScopeApproximate.parenthesized_declarator_under_reported
#print axioms QCore.BaseTypeCensusFileScopeApproximate.unreadable_candidate_under_reported

-- One-sided census split and cardinality bounds.
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_never_over_reports_file_scope
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_preserves_true_unknown
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_disagreement_strictly_toward_unknown
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_counts_partition_total
#print axioms QCore.BaseTypeCensusFileScopeApproximate.reader_file_scope_count_le_true
#print axioms QCore.BaseTypeCensusFileScopeApproximate.reader_unknown_count_ge_true
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_total_invariant

-- Fail-closed base-type resolution, verdict soundness, and census independence.
#print axioms QCore.BaseTypeCensusFileScopeApproximate.unreadable_function_never_consults_file_scope
#print axioms QCore.BaseTypeCensusFileScopeApproximate.unreadable_file_scope_resolves_undeclared
#print axioms QCore.BaseTypeCensusFileScopeApproximate.union_file_scope_refused
#print axioms QCore.BaseTypeCensusFileScopeApproximate.conflicting_file_scope_refused
#print axioms QCore.BaseTypeCensusFileScopeApproximate.incomplete_struct_file_scope_refused
#print axioms QCore.BaseTypeCensusFileScopeApproximate.complete_struct_file_scope_resolves
#print axioms QCore.BaseTypeCensusFileScopeApproximate.complete_struct_pointer_file_scope_resolves
#print axioms QCore.BaseTypeCensusFileScopeApproximate.under_reported_file_scope_never_safe
#print axioms QCore.BaseTypeCensusFileScopeApproximate.under_reported_file_scope_preserves_leak
#print axioms QCore.BaseTypeCensusFileScopeApproximate.recognized_complete_file_scope_admits_safe
#print axioms QCore.BaseTypeCensusFileScopeApproximate.recognized_complete_file_scope_preserves_leak
#print axioms QCore.BaseTypeCensusFileScopeApproximate.census_approximation_independent_of_verdict
#print axioms QCore.BaseTypeCensusFileScopeApproximate.control_base_type_census_file_scope_matrix
