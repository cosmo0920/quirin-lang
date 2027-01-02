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

import QCore.FbMblAppendRegionImport

/-! Audited companion to card `FB-MBL-APPEND-REGION-IMPORT`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.FbMblAppendRegionImport.joinVerdict_unknown_never_safe
#print axioms QCore.FbMblAppendRegionImport.joinVerdict_right_unknown_never_safe
#print axioms QCore.FbMblAppendRegionImport.joinVerdict_unsafe_dominates_left
#print axioms QCore.FbMblAppendRegionImport.joinVerdict_unsafe_dominates_right
#print axioms QCore.FbMblAppendRegionImport.joinVerdict_safe_iff

-- Fail-closed budget, path-bound, expression-form, and out-parameter theorems.
#print axioms QCore.FbMblAppendRegionImport.invalid_budget_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.exceeding_node_budget_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.exceeding_operation_budget_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.base_route_t_exceeding_paths_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.unmodeled_expr_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.indeterminate_out_param_stays_unknown
#print axioms QCore.FbMblAppendRegionImport.region_import_bounded_proved_writer_safe
#print axioms QCore.FbMblAppendRegionImport.region_import_bounded_body_written_safe
#print axioms QCore.FbMblAppendRegionImport.region_import_custody_leak_preserved
#print axioms QCore.FbMblAppendRegionImport.safe_implies_all_obligations

-- Pinned Fluent Bit `input_chunk_append_raw` conformance witnesses.
#print axioms QCore.FbMblAppendRegionImport.pinned_append_exceeds_explicit_threshold
#print axioms QCore.FbMblAppendRegionImport.pinned_append_base_route_t_refuses
#print axioms QCore.FbMblAppendRegionImport.pinned_append_verbatim_indeterminate_refuses
#print axioms QCore.FbMblAppendRegionImport.pinned_append_initialized_region_safe
