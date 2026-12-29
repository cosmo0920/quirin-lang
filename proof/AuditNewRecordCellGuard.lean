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

import QCore.NewRecordCellGuard

/-! Audited companion to NEW-RECORD-CELL-GUARD-NOT-CHECKED (gateway rule 38c):
a new record with a declared cell protocol born from raw memory never holds its
protocol when leaving the body unless its guard is established dead (from zeroed
memory when `zeroIsDead`, or from a store) on every path; an untyped fill resets
the guard even over zeroed memory; a guard test never introduces phantom caller
identities; freeing a new record without letting it leave is admitted. -/

#print axioms QCore.NewRecordCellGuard.unzeroed_new_record_never_holds
#print axioms QCore.NewRecordCellGuard.zeroed_notMinusOne_never_holds
#print axioms QCore.NewRecordCellGuard.zeroed_equalOne_holds
#print axioms QCore.NewRecordCellGuard.zeroed_positive_holds_iff_zero_in_absent
#print axioms QCore.NewRecordCellGuard.new_record_filled_never_holds
#print axioms QCore.NewRecordCellGuard.new_record_dead_store_holds
#print axioms QCore.NewRecordCellGuard.new_record_live_store_breaks
#print axioms QCore.NewRecordCellGuard.new_record_partial_init_join_never_holds
#print axioms QCore.NewRecordCellGuard.new_record_test_does_not_introduce
#print axioms QCore.NewRecordCellGuard.new_record_holds_no_live_cell
