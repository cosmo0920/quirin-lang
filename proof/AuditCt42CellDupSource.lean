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

import QCore.Ct42CellDupSource

/-! Audited companion to card `CT42-CELL-DUP-SOURCE`. -/

#print axioms QCore.Ct42CellDupSource.shared_open_description_never_disjoint
#print axioms QCore.Ct42CellDupSource.dup_pair_refused_as_shared_cell
#print axioms QCore.Ct42CellDupSource.fdopen_pair_refused_as_shared_cell
#print axioms QCore.Ct42CellDupSource.distinct_open_descriptions_are_disjoint
#print axioms QCore.Ct42CellDupSource.single_name_guarded_open_close_certifies_safe
#print axioms QCore.Ct42CellDupSource.dup_never_certifies_safe
#print axioms QCore.Ct42CellDupSource.fdopen_never_certifies_safe
#print axioms QCore.Ct42CellDupSource.copy_double_close_never_safe
#print axioms QCore.Ct42CellDupSource.copy_leak_never_safe
#print axioms QCore.Ct42CellDupSource.unguarded_single_close_never_safe
#print axioms QCore.Ct42CellDupSource.no_two_name_open_description_source_form_certifies_safe
#print axioms QCore.Ct42CellDupSource.step_preserves_unmodeled_dup
#print axioms QCore.Ct42CellDupSource.run_preserves_unmodeled_dup
#print axioms QCore.Ct42CellDupSource.unmodeled_dup_is_irreversibly_non_safe
#print axioms QCore.Ct42CellDupSource.single_name_trace_certifies_safe
#print axioms QCore.Ct42CellDupSource.copy_double_close_trace_is_unsafe
#print axioms QCore.Ct42CellDupSource.dup_trace_stays_unknown
#print axioms QCore.Ct42CellDupSource.fdopen_trace_stays_unknown
